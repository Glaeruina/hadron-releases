//! Le fond 2D d'une arène, chargé depuis la ROM comme le jeu le range en mémoire vidéo
//! (EXP-040, préparation du palier C) : comparé octet par octet à la mémoire 2D relevée
//! (`tools/bizhawk-lua/probe2d.lua`) dans trois arènes.
//!
//! Image : le jeu recopie trois fichiers de l'archive `stage/BG_stageNNN.lz` dans la mémoire
//! du moteur 2D du haut : les tuiles à l'adresse `0x4000`, la carte à `0x3000`, et 256
//! couleurs (128 du fond, 128 du cadre du HUD). `load_stage_background` fait pareil ; on
//! compare à ce que la console avait en mémoire.
//!
//! Sans ROM ou sans relevé, le test l'annonce et s'arrête.

use hadron_assets::{BACKGROUND_MAP_AT, BACKGROUND_TILES_AT, load_stage_background};

use crate::files::rom;

/// Les relevés : (dossier, arène).
const PROBES: [(&str, &str); 3] = [
    ("leg_leg001_4440", "stage018"),
    ("leg_leg001_stage030_4454", "stage030"),
    ("leg_leg001_stage009_5449", "stage009"),
];

#[test]
fn stage_background_is_stored_like_the_game() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../");
    let Some(rom) = rom() else {
        return;
    };
    for (probe, stage) in PROBES {
        let dir = format!("{root}traces/probe2d/{probe}");
        let (Ok(vram), Ok(pal)) = (
            std::fs::read(format!("{dir}/bg_a.bin")),
            std::fs::read(format!("{dir}/pal.bin")),
        ) else {
            eprintln!("{dir} absent : arène sautée.");
            continue;
        };
        let bg = load_stage_background(rom, stage).expect("fond");
        let at = |start: usize, len: usize| &vram[start..start + len];
        assert_eq!(
            at(BACKGROUND_TILES_AT, bg.tiles.len()),
            &bg.tiles[..],
            "{stage} : tuiles"
        );
        assert_eq!(
            at(BACKGROUND_MAP_AT, bg.map.len()),
            &bg.map[..],
            "{stage} : carte"
        );
        let colors: Vec<u8> = bg.palette.iter().flat_map(|c| c.to_le_bytes()).collect();
        assert_eq!(&pal[..512], &colors[..], "{stage} : palette des fonds");
        eprintln!(
            "{stage} ({}) : {} octets de tuiles, {} de carte, 256 couleurs identiques au jeu",
            bg.name,
            bg.tiles.len(),
            bg.map.len()
        );
    }
}
