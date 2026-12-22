//! Ce que le lancement depuis le cube lit dans la ROM pour son affichage (EXP-053) : les
//! tables de flottants des apparitions du canon, rangées dans l'overlay 2, et la longueur de
//! l'animation de texture de la traînée des dés.
//!
//! Image : le jeu garde dans son programme quatre petites listes de 30 nombres (« à ce tour,
//! le canon fait telle taille »). Nous ne les recopions pas dans notre code : nous allons les
//! lire dans la ROM au lancement, à leur adresse (ADR-0008).

use hadron_fx::Fx32;
use hadron_rom::Rom;
use hadron_sim::launch::{INTRO_TABLE_LEN, IntroTables};
use hadron_sim::training::launch::{LaunchBody, LaunchData};

use crate::AssetError;
use crate::training::body_sheet;
use crate::venue::Venue;

/// L'overlay du combat, qui contient le gestionnaire des cubes.
const COMBAT_OVERLAY: u32 = 2;
/// Les quatre tables (adresses en mémoire, overlay 2 chargé) : échelle du « pop »
/// (`0x021097E8`), fraction du chemin de la chute (`0x02109860`), échelle y de la chute
/// (`0x021098D8`), échelle x et z de la chute (`0x02109950`) `[CRA][code lu ; CONFIRMÉ
/// EXP-053]`.
const POP_AT: u32 = 0x0210_97E8;
const DROP_PATH_AT: u32 = 0x0210_9860;
const DROP_Y_AT: u32 = 0x0210_98D8;
const DROP_XZ_AT: u32 = 0x0210_9950;

/// Le modèle de la traînée des dés (`X + 0x85C`, `0x020ECBD4`).
pub const TRAIL_MODEL: &str = "GUN_FIRE";

/// Les tables des apparitions du canon, lues dans l'overlay 2.
pub fn load_cannon_intro(rom: &Rom) -> Result<IntroTables, AssetError> {
    let missing = || AssetError::MissingFile(format!("overlay {COMBAT_OVERLAY}"));
    let overlay = rom
        .arm9_overlays()
        .iter()
        .find(|o| o.id == COMBAT_OVERLAY)
        .ok_or_else(missing)?;
    // L'overlay 2 n'est pas compressé dans la ROM (`hadron overlays`).
    if overlay.is_compressed() {
        return Err(missing());
    }
    let code = rom.overlay_data(overlay).ok_or_else(missing)?;
    let table = |at: u32| -> Result<[f32; INTRO_TABLE_LEN], AssetError> {
        let start = at
            .checked_sub(overlay.ram_address)
            .map(|o| o as usize)
            .ok_or_else(missing)?;
        let bytes = code
            .get(start..start + 4 * INTRO_TABLE_LEN)
            .ok_or_else(missing)?;
        Ok(std::array::from_fn(|i| {
            let w = [0, 1, 2, 3].map(|k| bytes[4 * i + k]);
            f32::from_bits(u32::from_le_bytes(w))
        }))
    };
    Ok(IntroTables {
        pop: table(POP_AT)?,
        drop_path: table(DROP_PATH_AT)?,
        drop_y: table(DROP_Y_AT)?,
        drop_xz: table(DROP_XZ_AT)?,
    })
}

/// La longueur de l'animation de texture de la traînée (`GUN_FIRE.nsbtalz`), en images ;
/// `None` si le fichier manque ou se lit mal.
pub fn load_trail_frames(rom: &Rom) -> Option<i32> {
    crate::effects::texture_length(rom, TRAIL_MODEL).map(i32::from)
}

fn load_body(rom: &Rom, body: &str) -> Result<LaunchBody, AssetError> {
    let sheet = body_sheet(body);
    let bytes = crate::plain_file(rom, &sheet)?;
    let i32_at =
        |at: usize| i32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]);
    Ok(LaunchBody {
        rig: crate::load_body_rig(rom, body)?,
        clips: crate::load_body_clips(rom, body)?,
        scale: crate::load_model_scale(rom, &sheet)?,
        marker: i16::from_le_bytes([bytes[0x184], bytes[0x185]]),
        size: Fx32::from_raw(i32_at(0x248)),
    })
}

/// Le lancement du lieu `venue` (le trajet de l'intro de son arène), notre corps `our_body`
/// contre celui de l'adversaire.
pub fn load_launch(rom: &Rom, venue: &Venue, our_body: &str) -> Result<LaunchData, AssetError> {
    Ok(LaunchData {
        // La caméra de l'intro que nomme la fiche de l'arène ; sans elle, pas de lancement.
        intro: crate::load_intro_path(
            rom,
            venue
                .intro
                .as_deref()
                .ok_or_else(|| AssetError::MissingFile(format!("{} : intro", venue.name)))?,
        )?,
        cannon: crate::load_cannon_rig(rom)?,
        bodies: [load_body(rom, our_body)?, load_body(rom, &venue.foe_body)?],
        site: venue
            .launch
            .ok_or_else(|| AssetError::MissingFile(format!("{} : pas de lancement", venue.name)))?,
        intro_tables: crate::load_cannon_intro(rom)?,
        trail_frames: crate::load_trail_frames(rom),
        cannon_intro: None,
        foe_profile: Some(crate::load_ai_profile(rom, &venue.foe_profile)?),
        foe_charge: Some(crate::load_charge_params(
            rom,
            &crate::body_sheet(&venue.foe_body),
            0,
        )?),
    })
}
