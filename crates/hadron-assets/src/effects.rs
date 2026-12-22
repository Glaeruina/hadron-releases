//! Ce que la simulation doit savoir des modèles d'effets du Robo : la longueur de leur
//! animation (EXP-046, [effects.md]).
//!
//! Image : le jeu fait tourner l'image de chaque effet en boucle sur la longueur de son
//! animation ; la simulation n'ouvre pas de fichiers (ADR-0001), on lui donne donc ces
//! longueurs toutes prêtes.
//!
//! [effects.md]: ../../../docs/re/systems/effects.md

use hadron_formats::{read_animations, read_mat_color_animations, read_tex_srt_animations};
use hadron_rom::Rom;
use hadron_sim::effects::{ChargeLengths, EffectLengths};

use crate::plain_file;

/// Le modèle (`model_lo/effect/<nom>`) de chaque genre d'effet de la liste, dans l'ordre de
/// `EffectKind::raw` (le genre 4, `KABE_HIT`, est à part) `[CRA][code lu :
/// LoadRoboEffectNames, RoboEffectSpawn]`.
pub const EFFECT_MODELS: [Option<&str>; 6] = [
    Some("GUN_FIRE"),
    Some("HIDAN"),
    Some("OVER_LOAD"),
    Some("GUN_KABE_HIT"),
    None,
    Some("SB_OFF"),
];

/// Le modèle de la case `KABE_HIT`.
pub const WALL_HIT_MODEL: &str = "KABE_HIT";

/// Le modèle du halo de charge (`E + 0x5A0`, dessiné hors de la liste par `ChargeEffect`).
pub const CHARGE_MODEL: &str = "charge";

/// Le nombre d'images de l'animation de texture (`.nsbtalz`) de l'effet `name`.
pub(crate) fn texture_length(rom: &Rom, name: &str) -> Option<u16> {
    let bytes = plain_file(rom, &format!("model_lo/effect/{name}.nsbtalz")).ok()?;
    Some(read_tex_srt_animations(&bytes).ok()?.first()?.frame_count)
}

/// Le nombre d'images de l'animation de squelette (`.nsbcalz`) de l'effet `name`.
fn skeleton_length(rom: &Rom, name: &str) -> Option<u16> {
    let bytes = plain_file(rom, &format!("model_lo/effect/{name}.nsbcalz")).ok()?;
    Some(read_animations(&bytes).ok()?.first()?.frame_count)
}

/// Les longueurs d'animation des effets, comme `UpdateRoboEffects` les lit : celle de
/// l'animation de texture si l'objet de rendu en a une, sinon celle du squelette ; pour
/// `KABE_HIT`, celle de la texture seulement `[CRA][code lu]`. Un fichier absent ou illisible
/// donne `None` (l'image ne reboucle pas).
pub fn load_effect_lengths(rom: &Rom) -> EffectLengths {
    EffectLengths {
        kinds: EFFECT_MODELS.map(|name| {
            let name = name?;
            texture_length(rom, name).or_else(|| skeleton_length(rom, name))
        }),
        wall: texture_length(rom, WALL_HIT_MODEL),
        charge: load_charge_lengths(rom),
    }
}

/// Le nombre d'images de l'animation de matériau (`.nsbmalz`) de l'effet `name`.
fn material_length(rom: &Rom, name: &str) -> Option<u16> {
    let bytes = plain_file(rom, &format!("model_lo/effect/{name}.nsbmalz")).ok()?;
    Some(read_mat_color_animations(&bytes).ok()?.first()?.frame_count)
}

/// Les longueurs des deux horloges du halo de charge : son animation de matériau (case
/// `+0x6C`) et celle de son squelette (`+0x64`) `[CRA][code lu : LoadRoboEffectNames,
/// ChargeEffect]`. Un fichier absent ou illisible donne 0 (l'horloge reste à 0).
pub fn load_charge_lengths(rom: &Rom) -> ChargeLengths {
    ChargeLengths {
        material: material_length(rom, CHARGE_MODEL).unwrap_or(0),
        skeleton: skeleton_length(rom, CHARGE_MODEL).unwrap_or(0),
    }
}
