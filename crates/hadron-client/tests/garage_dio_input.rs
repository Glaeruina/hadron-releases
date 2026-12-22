//! Ce que les juges de G6 (*Diorama*) donnent à la simulation : l'entrée de la pose (la fiche
//! d'équipement 0 de la sauvegarde relevée, le corps porté, les poses par défaut) et les
//! dioramas débloqués du film de la liste (`HADRON_DIORAMAS=1`).

use crate::files::repo_root;

/// L'entrée de la pose, d'après la sauvegarde relevée (`traces/save/sram.bin`).
pub fn pose_input(rom: &hadron_rom::Rom) -> Option<hadron_sim::garage::PoseInput> {
    let bytes = std::fs::read(repo_root().join("traces/save/sram.bin")).ok()?;
    let save = hadron_formats::read_save(&bytes).expect("sauvegarde");
    let saved = hadron_assets::read_saved_game(rom, &save).expect("partie");
    let game = save.game.as_ref().expect("bloc de partie");
    let parts = hadron_assets::garage_parts(rom, game, &saved.loadout).expect("pièces du Garage");
    Some(
        hadron_assets::pose_input(rom, game, &saved.loadout.body, &parts.dioramas)
            .expect("entrée de la pose"),
    )
}

/// Le film de la liste : tous les dioramas possédés, sauf les décors internes (`DIO_*`).
pub fn film_dioramas(_rom: &hadron_rom::Rom, parts: &mut hadron_sim::garage::Parts, film: &str) {
    if film == "diorama_list" {
        parts.diorama_counts.resize(parts.dioramas.lines.len(), 0);
        for (line, count) in parts
            .dioramas
            .lines
            .iter_mut()
            .zip(&mut parts.diorama_counts)
        {
            if !line.file.starts_with("DIO_") {
                line.flags = 0x0F;
                *count = 1;
            }
        }
    }
}
