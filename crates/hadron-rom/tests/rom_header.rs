//! Test d'intégration sur la vraie ROM USA (`rom/cra-usa.nds`).
//!
//! La ROM n'est pas dans le dépôt : si elle est absente, le test l'annonce et
//! se termine sans rien vérifier.
//! Valeurs attendues : relevés de l'étape 0.4, `docs/re/rom-identity.md` (EXP-001).

use hadron_rom::{CpuBinary, Header, Region};

use crate::files::rom_path;

#[test]
fn usa_rom_header_matches_manual_reading() {
    let path = rom_path();
    let Ok(rom) = std::fs::read(&path) else {
        eprintln!("ROM absente ({}) : test ignoré.", path.display());
        return;
    };

    let header = Header::try_from(rom.as_slice()).expect("en-tête lisible");

    assert_eq!(header.title, "CUSTOM ROBO");
    assert_eq!(header.game_code, "ACLE");
    assert_eq!(header.maker_code, "01");
    assert_eq!(header.unit_code, 0);
    assert_eq!(header.device_capacity, 9);
    assert_eq!(header.capacity_bytes(), rom.len() as u64);
    assert_eq!(header.rom_version, 0);
    assert_eq!(
        header.arm9,
        CpuBinary {
            rom_offset: 0x4000,
            entry_address: 0x0200_0800,
            ram_address: 0x0200_0000,
            size: 0xC_C7D8,
        }
    );
    assert_eq!(
        header.arm7,
        CpuBinary {
            rom_offset: 0x21_4600,
            entry_address: 0x0238_0000,
            ram_address: 0x0238_0000,
            size: 0x2_89C0,
        }
    );
    assert_eq!(
        header.fnt,
        Region {
            offset: 0x23_D000,
            size: 0x1_6414
        }
    );
    assert_eq!(
        header.fat,
        Region {
            offset: 0x25_3600,
            size: 0xABD0
        }
    );
    assert_eq!(
        header.arm9_overlays,
        Region {
            offset: 0xD_0800,
            size: 0xA0
        }
    );
    assert_eq!(header.arm7_overlays, Region { offset: 0, size: 0 });
    assert_eq!(header.banner_offset, 0x25_E200);
    assert_eq!(header.used_rom_size, 0x3F5_B600);
    assert_eq!(header.header_crc16, 0x6D5E);
}

/// Les blocs recopiés au démarrage (EXP-068, partie g3) : l'ITCM (le décodeur vidéo VX) et la
/// DTCM (ses tables), aux tailles de la liste des autoloads ; la DTCM porte la table des
/// couleurs en `0xB40` (0 puis 1 tous les 8, `docs/re/formats/vx.md`).
#[test]
fn arm9_autoloads_are_itcm_then_dtcm() {
    let Some(rom) = crate::files::rom() else {
        return;
    };
    assert_eq!(
        rom.arm9_autoload(0x01FF_8000).map(<[u8]>::len),
        Some(0x6580)
    );
    let dtcm = rom.arm9_autoload(0x027E_0000).expect("DTCM");
    assert_eq!(dtcm.len(), 0x1040);
    assert_eq!(
        &dtcm[0xB40..0xB50],
        &[0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 1, 1, 1, 1]
    );
    assert_eq!(rom.arm9_autoload(0x0200_0000), None);
}
