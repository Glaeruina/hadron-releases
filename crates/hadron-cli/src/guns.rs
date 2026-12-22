//! `hadron guns` : l'inventaire des pistolets (Phase 8, sous-étape 2, pas 1).
//!
//! Image : avant d'essayer 74 pistolets un par un dans l'émulateur, on les pose tous sur la
//! table et on note ce que chacun fait **que le Basic Gun ne fait pas**. Notre simulation
//! (`hadron_sim::gun`) suit déjà tous les champs décodés, mais seul le Basic Gun a été comparé
//! au jeu (EXP-019, EXP-020) : chaque « trait » ci-dessous est un chemin du code jamais vérifié.
//! On range ensuite les pistolets par **famille** (même ensemble de traits) : un film par
//! famille suffira à vérifier tous ses membres.

use std::collections::BTreeMap;
use std::fmt;

use anyhow::Context;
use hadron_formats::{GUN_SIZE, Gun, Shot, fx_to_f32, read_exact};
use hadron_rom::Rom;

/// Le pistolet de référence : celui de notre Robo, étudié en Phase 7.
const REFERENCE: &str = "GU_BASIC";

/// Un chemin du code de tir que le Basic Gun n'emprunte pas. L'ordre de la liste est l'ordre
/// d'affichage (`Ord` dérivé : on peut ranger des traits dans un `BTreeMap`).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Trait {
    /// Plusieurs balles par salve (`per_volley` > 1) : l'éventail (`fan_base`, `fan_step`).
    Fan,
    /// Dispersion au hasard non nulle (`spread`).
    Spread,
    /// Direction de départ tournée (`yaw_offset`, `pitch_offset`).
    Offset,
    /// Visée de départ sans la hauteur (`keep_height` = 0).
    Flat,
    /// Une phase vise notre propre Robo (`track_self`).
    TrackSelf,
    /// Une balle arrêtée reste en place un moment (`stop_time` > 0) : la traînée est testée.
    Linger,
    /// Une phase active à vitesse nulle : la balle s'arrête en vol (mine, piège ?).
    Still,
    /// Trois phases actives (le Basic Gun en a deux).
    ThreePhases,
    /// La balle peut tourner vers une cible derrière elle (`homing_front_only` = 0).
    TurnsBack,
}

impl Trait {
    /// Tous les traits, dans l'ordre d'affichage.
    const ALL: [Trait; 9] = [
        Trait::Fan,
        Trait::Spread,
        Trait::Offset,
        Trait::Flat,
        Trait::TrackSelf,
        Trait::Linger,
        Trait::Still,
        Trait::ThreePhases,
        Trait::TurnsBack,
    ];

    /// Le trait est-il présent dans ce bloc de tir ? (`TurnsBack` est un champ de l'en-tête :
    /// il est traité à part.)
    fn in_shot(self, shot: &Shot) -> bool {
        // Les phases jouées : une durée nulle veut dire « phase sautée » (EXP-019, code lu).
        let mut active = shot.ranges.iter().filter(|r| r.duration != 0);
        match self {
            Trait::Fan => shot.per_volley > 1,
            Trait::Spread => shot.spread != 0,
            Trait::Offset => shot.yaw_offset != 0 || shot.pitch_offset != 0,
            Trait::Flat => shot.keep_height == 0,
            Trait::TrackSelf => active.any(|r| r.track_self != 0),
            Trait::Linger => active.any(|r| r.stop_time != 0),
            Trait::Still => active.any(|r| r.speed == 0),
            Trait::ThreePhases => active.count() == 3,
            Trait::TurnsBack => false,
        }
    }
}

/// Le nom court affiché (en français, comme la documentation).
impl fmt::Display for Trait {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Trait::Fan => "éventail",
            Trait::Spread => "dispersion",
            Trait::Offset => "décalé",
            Trait::Flat => "à-plat",
            Trait::TrackSelf => "vers-soi",
            Trait::Linger => "reste",
            Trait::Still => "immobile",
            Trait::ThreePhases => "3-phases",
            Trait::TurnsBack => "vise-derrière",
        })
    }
}

/// Où un trait apparaît : au sol, en l'air, ou les deux (affiché `:s`, `:a`, rien).
fn where_found(t: Trait, gun: &Gun) -> Option<&'static str> {
    if t == Trait::TurnsBack {
        return (gun.homing_front_only == 0).then_some("");
    }
    match (t.in_shot(&gun.ground), t.in_shot(&gun.air)) {
        (true, true) => Some(""),
        (true, false) => Some(":s"),
        (false, true) => Some(":a"),
        (false, false) => None,
    }
}

/// Un bloc de tir en une colonne : `salves×balles/phases`, par exemple `3×1/2`.
fn shape(shot: &Shot) -> String {
    let phases = shot.ranges.iter().filter(|r| r.duration != 0).count();
    format!("{}×{}/{}", shot.volleys, shot.per_volley, phases)
}

pub fn run(rom: &Rom) -> anyhow::Result<()> {
    // Les fiches, dans l'ordre des fichiers (`gun001.bin`, `gun002.bin`…).
    let mut paths: Vec<&str> = rom
        .files()
        .map(|f| f.path)
        .filter(|p| p.starts_with("perform/gun/") && p.ends_with(".bin"))
        .collect();
    paths.sort();

    // (fichier, octets bruts, fiche lue) : les octets servent à repérer les fiches identiques.
    let mut guns: Vec<(String, Vec<u8>, Gun)> = Vec::new();
    for path in &paths {
        let bytes = crate::plain_file(rom, path)?;
        let gun: Gun = read_exact(&bytes, GUN_SIZE).with_context(|| path.to_string())?;
        let file = path
            .trim_start_matches("perform/gun/")
            .trim_end_matches(".bin");
        guns.push((file.to_owned(), bytes, gun));
    }
    let reference = guns
        .iter()
        .find(|(_, _, g)| g.name() == REFERENCE)
        .map(|(_, _, g)| g.clone())
        .context("pas de fiche GU_BASIC")?;

    println!(
        "{:<7} {:<14} {:<3} {:>7} {:>7}  {:>4} {:>5} {:>4}  traits absents du {REFERENCE}",
        "fiche", "nom", "lo", "sol", "air", "+0c", "+04", "+0a"
    );
    // Famille = ensemble de traits (sans le côté sol / air) → les noms de ses membres.
    let mut families: BTreeMap<Vec<Trait>, Vec<String>> = BTreeMap::new();
    for (file, _, gun) in &guns {
        // Le modèle : le second nom de la fiche (`LGU_BASIC`) dans `model_lo/gun_parts/`.
        let model = format!("model_lo/gun_parts/{}.nsbmdlz", gun.model_name());
        let lo = if rom.files().any(|f| f.path == model) {
            "oui"
        } else {
            "non"
        };

        let mut traits = Vec::new();
        let mut shown = Vec::new();
        for t in Trait::ALL {
            if let Some(side) = where_found(t, gun) {
                traits.push(t);
                shown.push(format!("{t}{side}"));
            }
        }

        // Les champs non décodés, comparés au Basic Gun (bloc au sol, phase 0) : une étoile
        // marque une valeur différente.
        let star = |differs: bool| if differs { "*" } else { " " };
        let (g, r) = (&gun.ground, &reference.ground);
        println!(
            "{file:<7} {:<14} {lo:<3} {:>7} {:>7}  {:>3}{} {:>4.1}{} {:>3}{}  {}",
            gun.name(),
            shape(&gun.ground),
            shape(&gun.air),
            g.soil,
            star(g.soil != r.soil),
            fx_to_f32(g.ranges[0].bullet_scale),
            star(g.ranges[0].bullet_scale != r.ranges[0].bullet_scale),
            g.ranges[0].field_0a,
            star(g.ranges[0].field_0a != r.ranges[0].field_0a),
            shown.join(" "),
        );
        families.entry(traits).or_default().push(gun.name());
    }

    // Combien de pistolets empruntent chaque chemin.
    println!();
    for t in Trait::ALL {
        let users: Vec<String> = guns
            .iter()
            .filter(|(_, _, g)| where_found(t, g).is_some())
            .map(|(_, _, g)| g.name())
            .collect();
        println!(
            "{:<14} {:>2} : {}",
            t.to_string(),
            users.len(),
            sample(&users)
        );
    }

    // Les familles, de la plus simple (un seul chemin neuf : un film facile à lire) à la plus
    // chargée ; à nombre de traits égal, la plus peuplée d'abord.
    let mut families: Vec<(Vec<Trait>, Vec<String>)> = families.into_iter().collect();
    families.sort_by_key(|(traits, members)| (traits.len(), std::cmp::Reverse(members.len())));
    println!("\n{} familles (même ensemble de traits) :", families.len());
    for (traits, members) in &families {
        let label: Vec<String> = traits.iter().map(Trait::to_string).collect();
        let label = if label.is_empty() {
            "(comme le Basic Gun)".to_owned()
        } else {
            label.join(" ")
        };
        println!("{:>2}  {label:<40} {}", members.len(), sample(members));
    }

    // Les fiches identiques octet pour octet (des copies : un film vaut pour toutes). Une ligne
    // par groupe : on ne part que de la première fiche du groupe.
    println!();
    for (i, (file, bytes, gun)) in guns.iter().enumerate() {
        if guns[..i].iter().any(|(_, b, _)| b == bytes) {
            continue; // déjà affichée avec une fiche plus haut
        }
        let twins: Vec<&str> = guns[i + 1..]
            .iter()
            .filter(|(_, b, _)| b == bytes)
            .map(|(f, _, _)| f.as_str())
            .collect();
        if !twins.is_empty() {
            println!("copies : {file} ({}) = {}", gun.name(), twins.join(", "));
        }
    }
    Ok(())
}

/// Les six premiers noms d'une liste, puis le nombre de ceux qu'on n'affiche pas.
fn sample(names: &[String]) -> String {
    let shown = names.iter().take(6).cloned().collect::<Vec<_>>().join(" ");
    match names.len().saturating_sub(6) {
        0 => shown,
        rest => format!("{shown} … (+{rest})"),
    }
}
