//! Tests d'intégration des tables des overlays sur la vraie ROM USA.
//!
//! Valeurs attendues : relevé à la main de `y9.bin` (extraction ndstool, EXP-002),
//! entrée par entrée. Oracle des octets : `extracted/ndstool/overlay/overlay_000N.bin`.
//! Sans ROM ou sans extraction, le test l'annonce et se termine sans rien vérifier.

use hadron_rom::Overlay;

use crate::files::{repo_root, rom};

/// Une entrée de la ROM USA : (ID, adresse RAM, taille, BSS, début et fin des
/// constructeurs statiques). L'ID de fichier est égal à l'ID, les indicateurs sont à 0.
fn expected(id: u32, ram: u32, size: u32, bss: u32, sinit: u32) -> Overlay {
    Overlay {
        id,
        ram_address: ram,
        ram_size: size,
        bss_size: bss,
        static_init_start: sinit,
        static_init_end: sinit + 4,
        file_id: id,
        flags: 0,
    }
}

#[test]
fn arm9_table_matches_manual_reading() {
    let Some(rom) = rom() else { return };
    assert_eq!(
        rom.arm9_overlays(),
        &[
            expected(0, 0x020E_2740, 0x3_5760, 0x180, 0x0211_5EB8),
            expected(1, 0x020E_2740, 0x2_9700, 0x2700, 0x0210_ABA8),
            expected(2, 0x020E_2740, 0x2_80C0, 0x3A0, 0x0210_9C7C),
            expected(3, 0x0211_8020, 0x4_F160, 0x80, 0x0215_7800),
            expected(4, 0x0211_8020, 0x6_D7A0, 0x53A0, 0x0218_0D0C),
        ]
    );
}

#[test]
fn arm7_has_no_overlay() {
    let Some(rom) = rom() else { return };
    // `y7.bin` fait 0 octet chez ndstool.
    assert!(rom.arm7_overlays().is_empty());
}

/// Les octets de chaque overlay sont ceux de ndstool, et ils ne sont pas compressés :
/// leur taille dans la ROM est exactement la taille copiée en RAM.
#[test]
fn overlay_data_matches_ndstool() {
    let Some(rom) = rom() else { return };
    let dir = repo_root().join("extracted/ndstool/overlay");
    if !dir.exists() {
        eprintln!(
            "Extraction ndstool absente ({}) : test ignoré.",
            dir.display()
        );
        return;
    }

    for overlay in rom.arm9_overlays() {
        let ours = rom
            .overlay_data(overlay)
            .expect("fichier présent dans la FAT");
        let theirs = std::fs::read(dir.join(format!("overlay_{:04}.bin", overlay.id)))
            .expect("overlay extrait par ndstool");
        assert_eq!(ours, theirs.as_slice(), "overlay {} différent", overlay.id);
        assert!(!overlay.is_compressed());
        assert_eq!(ours.len(), overlay.ram_size as usize);
    }
}
