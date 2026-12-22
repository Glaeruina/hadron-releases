//! Plusieurs corps équipés dans l'arène de test, notre Robo au repos (EXP-025, relevé 2,
//! `tools/bizhawk-lua/bodies_trace.lua` → `traces/bodies_trace.log`), contre Hadron :
//! - le modèle chargé est celui que nomme la fiche (H-019) ;
//! - le bloc de réglages `S + 0x39F8..0x3A2B` est celui que calcule `robo_tuning` avec les
//!   Standard Legs (H-032, H-033) ;
//! - la hauteur visée `[S + 0x324]` (point visé par la caméra, hauteur de la bulle) et le
//!   bassin de repos `[S + 0x3A34]` valent la hauteur de repos de `jnt_base` du modèle, sans
//!   l'échelle du corps.
//!
//! Sans ROM ou sans trace, le test l'annonce et se termine sans rien vérifier.

use std::collections::BTreeMap;

use hadron_assets::{body_model_path, load_body_rig, load_tuning};
use hadron_fx::Fx32;
use hadron_sim::tuning::RoboTuning;

use crate::files::{repo_root, rom};

const LEGS: &str = "perform/leg/leg001.bin";

/// Les mots relevés d'un corps : décalage → mot (lignes `F;corps;décalage;mot`).
type Words = BTreeMap<u32, u32>;

/// Ce que la trace dit d'un corps.
#[derive(Default)]
struct Traced {
    model: Option<String>,
    words: Words,
}

fn read_trace() -> Option<BTreeMap<String, Traced>> {
    let path = repo_root().join("traces/bodies_trace.log");
    let Ok(text) = std::fs::read_to_string(&path) else {
        eprintln!("trace absente ({}) : test ignoré.", path.display());
        return None;
    };
    let hex = |s: &str| u32::from_str_radix(s, 16).expect("hexadécimal");
    let mut bodies: BTreeMap<String, Traced> = BTreeMap::new();
    for line in text.lines() {
        let f: Vec<&str> = line.split(';').collect();
        match f[0] {
            // Le premier modèle de corps chargé est le nôtre ; le second, celui de l'adversaire.
            "L" => {
                let traced = bodies.entry(f[1].to_owned()).or_default();
                traced.model.get_or_insert_with(|| f[2].to_owned());
            }
            "F" => {
                bodies
                    .entry(f[1].to_owned())
                    .or_default()
                    .words
                    .insert(hex(f[2]), hex(f[3]));
            }
            _ => {}
        }
    }
    Some(bodies)
}

/// Le bloc relu champ par champ, avec la taille et le signe que le jeu utilise (même découpage
/// que `tests/tuning.rs`).
fn traced_tuning(words: &Words) -> RoboTuning {
    let word = |offset: u32| words[&offset] as i32;
    let half = |offset: u32| (words[&(offset & !3)] >> (8 * (offset & 2))) as u16;
    let fx = |offset: u32| Fx32::from_raw(word(offset));
    RoboTuning {
        ground_max_speed: fx(0x39F8),
        ground_accel: fx(0x3A00),
        max_turn: half(0x3A04) as i16,
        value_3a06: half(0x3A06) as i16,
        jump_height: fx(0x3A08),
        jump_pushes: half(0x3A0C) as i16,
        air_max_speed: half(0x3A0E),
        air_accel: fx(0x3A10),
        max_landing_lag: half(0x3A14) as i16,
        gravity_factor: half(0x3A16),
        airdash_prep: half(0x3A18) as i16,
        airdash_lag_bonus: half(0x3A1A) as i16,
        value_3a1c: fx(0x3A1C),
        airdash_steps: half(0x3A20),
        airdash_speed: fx(0x3A24),
        airdash_count: half(0x3A28) as i16,
        extra_count: half(0x3A2A) as i16,
    }
}

/// Ce que `legs_trace.lua` dit d'une fiche de jambes équipée : le nom demandé par le jeu
/// (catégorie 11, le nôtre d'abord), les modèles chargés (les nôtres d'abord), les mots relevés.
#[derive(Default)]
struct TracedLeg {
    requested: Vec<String>,
    models: Vec<String>,
    words: Words,
}

/// Toutes les jambes équipées tour à tour (EXP-027, relevé 1, `tools/bizhawk-lua/legs_trace.lua`
/// → `traces/legs_trace.log`), notre Robo `SP_07` au repos : le jeu demande la fiche écrite
/// dans la table des noms, charge le modèle `LLG_…` (second nom) et le réacteur `JET_…` (nom
/// d'effet), et son bloc de réglages est celui que calcule `robo_tuning` avec ces jambes.
#[test]
fn every_leg_matches_the_game_at_rest() {
    let path = repo_root().join("traces/legs_trace.log");
    let Ok(text) = std::fs::read_to_string(&path) else {
        eprintln!("trace absente ({}) : test ignoré.", path.display());
        return;
    };
    let Some(rom) = rom() else {
        return;
    };
    let hex = |s: &str| u32::from_str_radix(s, 16).expect("hexadécimal");
    let mut legs: BTreeMap<String, TracedLeg> = BTreeMap::new();
    for line in text.lines() {
        let f: Vec<&str> = line.split(';').collect();
        let traced = legs.entry(f[1].to_owned()).or_default();
        match f[0] {
            "L" => traced.requested.push(f[2].to_owned()),
            "M" => traced.models.push(f[2].to_owned()),
            "F" => {
                traced.words.insert(hex(f[2]), hex(f[3]));
            }
            _ => {}
        }
    }
    assert_eq!(legs.len(), 30, "fiches relevées");

    for (leg, traced) in &legs {
        let sheet = format!("perform/leg/{leg}.bin");
        // La fiche demandée par le jeu pour notre Robo est celle de la table des noms.
        assert_eq!(
            traced.requested.first(),
            Some(leg),
            "{leg} : fiche demandée"
        );
        // Les modèles : `LLG_<second nom>`, puis le réacteur `JET_<effet>` et son animation.
        let bytes = hadron_assets::plain_file(rom, &sheet).expect("fiche");
        let parsed: hadron_formats::Leg =
            hadron_formats::read_exact(&bytes, hadron_formats::LEG_SIZE).expect("fiche lisible");
        let model = format!("model_lo/leg_parts/{}.nsbmdlz", parsed.model_name());
        let jet = format!("model_lo/leg_parts/{}", parsed.effect_name());
        assert_eq!(
            traced.models.get(..3),
            Some(&[model, format!("{jet}.nsbmdlz"), format!("{jet}.nsbcalz")][..]),
            "{leg} : modèles chargés"
        );
        // Le bloc de réglages, champ par champ (H-032, H-033).
        let (tuning, _) = load_tuning(rom, "perform/body/SP_07.bin", &sheet).expect("fiches");
        assert_eq!(tuning, traced_tuning(&traced.words), "{leg} : réglages");
    }
}

#[test]
fn other_bodies_match_the_game_at_rest() {
    let Some(bodies) = read_trace() else { return };
    let Some(rom) = rom() else {
        return;
    };
    assert!(bodies.len() >= 7, "{} corps relevés", bodies.len());

    for (body, traced) in &bodies {
        // H-019 : le modèle chargé est celui que nomme la fiche (SP_12 → SP_11).
        assert_eq!(
            traced.model.as_deref(),
            Some(body_model_path(rom, body).unwrap().as_str()),
            "{body} : modèle chargé"
        );

        // H-032 / H-033 : le bloc de réglages, champ par champ.
        let (tuning, _) =
            load_tuning(rom, &format!("perform/body/{body}.bin"), LEGS).expect("fiches");
        assert_eq!(tuning, traced_tuning(&traced.words), "{body} : réglages");

        // Hauteur visée et bassin de repos : la hauteur de repos de `jnt_base`, sans l'échelle.
        let pelvis = load_body_rig(rom, body).unwrap().pelvis_rest_height as u32;
        assert_eq!(traced.words[&0x324], pelvis, "{body} : [S + 0x324]");
        assert_eq!(traced.words[&0x3A34], pelvis, "{body} : [S + 0x3A34]");
    }
}
