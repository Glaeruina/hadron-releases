//! Les tables du pilote et ses calculs de volume, de minuteur et de panoramique (EXP-057,
//! palier 3, pas 3e1), contre la ROM, le BIOS de BizHawk et le relevé du vrai combat de
//! `stage001` (`driver_film.lua`).
//!
//! Le relevé donne, pour chaque canal en marche et à chaque tour, ses champs d'entrée
//! (vélocité, enveloppe, volume, note, hauteur, panoramiques) et ce que le pilote en a tiré
//! pour les registres : on recalcule ce dernier avec nos fonctions. Sans ROM, sans copie du
//! BIOS ou sans relevé : la partie concernée est ignorée.

use hadron_audio::tables::{
    DriverTables, channel_timer, channel_volume, pitch_table, volume_table,
};

use crate::files::{hex_bytes, repo_root, rom, trace};

fn tables() -> Option<DriverTables> {
    Some(DriverTables::from_arm7(rom()?.arm7_data()).expect("tables du pilote"))
}

#[test]
fn the_driver_tables_read_from_the_rom() {
    let Some(t) = tables() else { return };
    // Décibels : la case 0 est le silence, puis de −722 à 0 sans jamais redescendre.
    assert_eq!(t.decibels[0], -32768);
    assert_eq!(t.decibels[127], 0);
    assert!(t.decibels[1..].windows(2).all(|w| w[0] <= w[1]));
    // Sinus : un quart de période, de 0 à 127.
    assert_eq!((t.sine[0], t.sine[32]), (0, 127));
    assert!(t.sine.windows(2).all(|w| w[0] <= w[1]));
    // Attaque : rangée de la valeur 127 (la plus lente : facteur 0) à 109.
    assert_eq!(t.attack_factor(127), 0);
    assert_eq!(t.attack_factor(108), 147);
}

#[test]
fn our_bios_tables_are_those_of_bizhawk() {
    // La zone « ARM7 BIOS » de BizHawk, copiée par driver_film.lua (le freebios de DraStic).
    let Ok(bios) = std::fs::read(repo_root().join("traces/audio/arm7_bios.bin")) else {
        eprintln!("traces/audio/arm7_bios.bin absent : test ignoré.");
        return;
    };
    // Les hauteurs en 0x16A0, les volumes en 0x1CB4 (trouvés le 2026-11-23, pas 3e1).
    let pitch: Vec<u16> = bios[0x16A0..0x16A0 + 1536]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|p| u16::from_le_bytes(*p))
        .collect();
    assert_eq!(pitch.as_slice(), pitch_table().as_slice());
    assert_eq!(&bios[0x1CB4..0x1CB4 + 724], volume_table().as_slice());
}

#[test]
fn volume_timer_and_pan_of_every_channel_match_the_driver() {
    let Some(t) = tables() else { return };
    let Some(log) = trace("traces/launch_film_stage001_pilote.log") else {
        return;
    };
    let (mut checked, mut releasing) = (0, 0);
    for line in log.lines().filter(|l| l.starts_with("aD;")) {
        let f: Vec<&str> = line.split(';').collect();
        if f[4] != "C" {
            continue;
        }
        let c = hex_bytes(f[6]);
        let i16_at = |at: usize| i16::from_le_bytes([c[at], c[at + 1]]);
        let u16_at = |at: usize| u16::from_le_bytes([c[at], c[at + 1]]);
        let i32_at = |at: usize| i32::from_le_bytes([c[at], c[at + 1], c[at + 2], c[at + 3]]);
        // Seulement les canaux en marche (un canal libéré garde ses anciennes valeurs).
        if c[3] & 1 == 0 {
            continue;
        }
        let at = format!("tour {}, canal {}", f[3], f[5]);
        // CRA n'allume jamais le LFO, ni de glissement (pas 3d1).
        assert_eq!((c[0x2A], i16_at(0x32)), (0, 0), "{at} : LFO ou glissement");
        // Volume : vélocité + enveloppe + volume de la piste + atténuation.
        let db = i32::from(t.decibels[usize::from(c[9])])
            + (i32_at(0x10) >> 7)
            + i32::from(i16_at(0x0C))
            + i32::from(i16_at(0x06));
        assert_eq!(
            channel_volume(db),
            u16_at(0x24),
            "{at} : volume ({db} dixièmes de dB)"
        );
        // Minuteur : celui de l'onde, décalé de (note − note de base) × 64 + hauteur de la piste.
        let pitch = (i32::from(c[8]) - i32::from(c[5])) * 64 + i32::from(i16_at(0x0E));
        assert_eq!(
            channel_timer(u16_at(0x3C), pitch),
            u16_at(0x26),
            "{at} : minuteur (hauteur {pitch})"
        );
        // Panoramique : celui de l'instrument, ramené par la portée, + celui de la piste + 64.
        let mut pan = i32::from(c[0x0A] as i8);
        if c[4] != 127 {
            pan = (pan * i32::from(c[4]) + 64) >> 7;
        }
        let pan = (pan + i32::from(c[0x0B] as i8) + 64).clamp(0, 127);
        assert_eq!(pan, i32::from(c[0x23]), "{at} : panoramique");
        checked += 1;
        releasing += usize::from(c[2] == 3);
    }
    println!("{checked} états de canaux vérifiés, dont {releasing} en relâche");
    assert!(checked > 10_000, "trop peu de canaux vérifiés : {checked}");
}
