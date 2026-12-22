//! Les tuiles du « KO » contre le jeu (EXP-042, palier C, relevé 2 : `banner_ko.lua`, deux
//! copies de la VRAM des sprites du haut, au départ du KO et 10 images plus tard).
//!
//! Image : au départ du KO, le jeu demande qu'on recopie les dessins du KO sur l'étagère de
//! READY (à partir de la tuile 0x11C) ; la copie est faite un peu plus tard (au VBlank). Mais
//! l'étagère ne fait que 16 Kio : la fin de la copie tombe dans le vide. Notre copie
//! (`copy_ko_tiles`), faite sur la mémoire d'avant, doit donner exactement la mémoire d'après.
//!
//! Sans ROM ou sans relevé, le test l'annonce et s'arrête.

use hadron_assets::TOP_OBJ_VRAM_SIZE;

use crate::files::{rom, trace};

#[test]
fn the_ko_tiles_land_over_ready() {
    let (Some(rom), Some(text)) = (rom(), trace("traces/banner/banner_ko.log")) else {
        return;
    };
    let ko = hadron_assets::load_ko_sprites(rom).expect("KO");
    let dumps: Vec<Vec<u8>> = text
        .lines()
        .filter_map(|l| l.strip_prefix("V;"))
        .map(|l| {
            let hex = l.split(';').nth(1).expect("octets");
            (0..hex.len() / 2)
                .map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).expect("hex"))
                .collect()
        })
        .collect();
    assert_eq!(dumps.len(), 4, "deux copies par scène, deux scènes");
    for pair in dumps.chunks(2) {
        let (before, after) = (&pair[0], &pair[1]);
        // 16 Kio de mémoire, rien au-delà (lu 0), le tout répété tous les 32 Kio.
        assert_eq!(after[..0x8000], after[0x8000..], "miroir de 32 Kio");
        assert!(
            after[TOP_OBJ_VRAM_SIZE..0x8000].iter().all(|&b| b == 0),
            "rien au-delà de 16 Kio"
        );
        let mut ours = before[..TOP_OBJ_VRAM_SIZE].to_vec();
        hadron_assets::copy_ko_tiles(&mut ours, &ko);
        assert_eq!(
            ours,
            after[..TOP_OBJ_VRAM_SIZE],
            "mémoire après la copie du KO"
        );
    }
}
