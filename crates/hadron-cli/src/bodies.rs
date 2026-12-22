//! `hadron bodies` : l'inventaire des corps (Phase 8, sous-étape 1).
//!
//! Image : avant d'habiller 62 mannequins, on les mesure tous, et on note ceux qui sortent du
//! rang. Pour chaque fiche `perform/body/<corps>.bin`, on affiche une ligne :
//! - le modèle nommé en tête de la fiche (H-019), et si `model_lo/body_parts/` le contient ;
//! - l'échelle du dessin (`body + 0x244`, `Body::model_scale`) ;
//! - le squelette : nombre d'os, hauteur de repos du bassin, os cherchés par le jeu absents ;
//! - la table d'animations : cases remplies, cases différentes de `SP_07`, animations
//!   illisibles ou dont le nombre de pistes ne colle pas au squelette.

use std::collections::HashMap;

use anyhow::Context;
use hadron_formats::{BODY_SIZE, Body, Model, fx_to_f32, read_animations, read_exact, read_models};
use hadron_rom::Rom;

/// Les os que le jeu cherche par leur nom dans le corps (`0x020FAA84`) `[CRA]` (code lu,
/// `docs/re/systems/robo-assembly.md`).
const SEARCHED_BONES: [&str; 9] = [
    "jnt_base",
    "jnt_hijiL",
    "jnt_hijiR",
    "jnt_hizaL",
    "jnt_hizaR",
    "jnt_senaka",
    "jnt_kataR",
    "jnt_kataL",
    "jnt_kubi",
];

/// Le corps qui sert de référence : celui de notre Robo, étudié aux Phases 5 à 7.
const REFERENCE: &str = "SP_07";

/// Ce qu'on sait d'une animation une fois lue : son nombre de pistes, ou pourquoi elle ne
/// s'est pas lue.
/// (nombre de pistes, interpolée : bit 0 des options, EXP-025).
type AnimationInfo = Result<(usize, bool), String>;

pub fn run(rom: &Rom) -> anyhow::Result<()> {
    // Les noms courts des corps, tirés des fichiers de fiches, dans l'ordre alphabétique.
    let mut names: Vec<String> = rom
        .files()
        .filter_map(|f| f.path.strip_prefix("perform/body/")?.strip_suffix(".bin"))
        .map(str::to_owned)
        .collect();
    names.sort();

    let reference = motion_table(rom, REFERENCE)?;
    // Les noms des os de la référence, dans l'ordre du modèle.
    let reference_bones: Vec<String> =
        first_model(rom, &format!("model_lo/body_parts/{REFERENCE}.nsbmdlz"))
            .context("modèle de la référence")?
            .bones
            .into_iter()
            .map(|b| b.name)
            .collect();
    // Une animation est partagée par des dizaines de corps : on la lit une seule fois.
    let mut animations: HashMap<String, AnimationInfo> = HashMap::new();

    println!(
        "{:<6} {:<9} {:<4} {:>7} {:>3} {:>7}  {:<14} {:>5}  différences de table avec {REFERENCE}",
        "corps", "modèle", "lo", "0x244", "os", "bassin", "os absents", "cases"
    );
    for name in &names {
        let path = format!("perform/body/{name}.bin");
        let bytes = crate::plain_file(rom, &path)?;
        let body: Body = read_exact(&bytes, BODY_SIZE).with_context(|| path.clone())?;

        // Le modèle `model_lo` : le nom de tête sans le `_H` final (`SP_11_H` → `SP_11`).
        let head = body.model_name();
        let lo_name = head.strip_suffix("_H").unwrap_or(&head).to_owned();
        let model = first_model(rom, &format!("model_lo/body_parts/{lo_name}.nsbmdlz"));
        let (lo, bones, pelvis, missing) = match &model {
            Some(model) => {
                let pelvis = model
                    .bones
                    .first()
                    .and_then(|b| b.translation)
                    .map_or(0.0, |t| fx_to_f32(t[1]));
                let missing: Vec<&str> = SEARCHED_BONES
                    .iter()
                    .copied()
                    .filter(|wanted| model.bones.iter().all(|b| b.name != *wanted))
                    .map(|n| n.trim_start_matches("jnt_"))
                    .collect();
                let mut missing = missing.join(",");
                // Même squelette que la référence, os par os et dans le même ordre ?
                if !model
                    .bones
                    .iter()
                    .map(|b| &b.name)
                    .eq(reference_bones.iter())
                {
                    missing.push_str(" ordre≠");
                }
                ("oui", model.bones.len(), pelvis, missing)
            }
            None => ("NON", 0, 0.0, String::new()),
        };

        // La table d'animations, comparée case par case à celle de la référence.
        let table = motion_table(rom, name)?;
        let filled = table.iter().filter(|n| !n.is_empty()).count();
        let mut notes = Vec::new();
        for (slot, anim) in table.iter().enumerate() {
            if reference.get(slot) != Some(anim) {
                notes.push(format!(
                    "{slot}:{}",
                    if anim.is_empty() { "-" } else { anim }
                ));
            }
            if anim.is_empty() {
                continue;
            }
            let info = animations
                .entry(anim.clone())
                .or_insert_with(|| read_animation(rom, anim));
            match info {
                Err(why) => notes.push(format!("[{slot} illisible : {why}]")),
                Ok((tracks, _)) if *tracks != bones && model.is_some() => {
                    notes.push(format!("[{slot} : {tracks} pistes]"))
                }
                Ok(_) => {}
            }
        }
        if table.len() != reference.len() {
            notes.push(format!("[{} cases]", table.len()));
        }

        println!(
            "{name:<6} {head:<9} {lo:<4} {:>7.4} {bones:>3} {pelvis:>7.4}  {missing:<14} {filled:>5}  {}",
            fx_to_f32(body.model_scale),
            notes.join(" ")
        );
    }
    // Les animations qui n'interpolent pas entre leurs images (EXP-025, relevé 9).
    let mut stepped: Vec<&String> = animations
        .iter()
        .filter(|(_, info)| matches!(info, Ok((_, false))))
        .map(|(name, _)| name)
        .collect();
    stepped.sort();
    println!(
        "\n{} animations sur {} sans interpolation : {}",
        stepped.len(),
        animations.len(),
        stepped
            .iter()
            .map(|s| s.as_str())
            .collect::<Vec<_>>()
            .join(" ")
    );
    Ok(())
}

/// Les noms de la table `perform/body_motion_lo/<corps>.bin`.
fn motion_table(rom: &Rom, name: &str) -> anyhow::Result<Vec<String>> {
    hadron_assets::body_motion_names(rom, name).with_context(|| format!("table de {name}"))
}

/// Le premier modèle d'un fichier, ou `None` s'il manque ou ne se lit pas.
fn first_model(rom: &Rom, path: &str) -> Option<Model> {
    let bytes = crate::plain_file(rom, path).ok()?;
    read_models(&bytes).ok()?.into_iter().next()
}

/// Lit `model_lo/body_motion/<nom>.nsbcalz` et rend le nombre de pistes de sa première
/// animation.
fn read_animation(rom: &Rom, name: &str) -> AnimationInfo {
    let path = format!("model_lo/body_motion/{name}.nsbcalz");
    let bytes = crate::plain_file(rom, &path).map_err(|e| e.to_string())?;
    let animations = read_animations(&bytes).map_err(|e| e.to_string())?;
    animations
        .first()
        .map(|a| (a.tracks.len(), a.options & 1 != 0))
        .ok_or_else(|| "vide".to_owned())
}
