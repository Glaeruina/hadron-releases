//! Ce que l'archive son de CRA ne contient pas (M6-c0, étape 3) : des cas que le pilote sait
//! jouer et que notre lecteur laisse de côté. Chaque test parcourt **toute** l'archive ; s'il
//! échoue, le cas existe et il faut l'écrire. Sans ROM : tests ignorés.

use hadron_formats::{
    Instrument, Source, WaveFormat, read_bank, read_sequence_archive, read_sound_archive,
    read_wave_archive,
};

use crate::files::rom;

/// Aucun instrument d'aucune banque ne joue l'onde carrée (type 2) ni le bruit (type 3) de la
/// puce : `chip.rs` peut les taire `[CRA][CONFIRMÉ, ce test]`.
#[test]
fn no_instrument_plays_the_square_waves_or_the_noise() {
    let Some(rom) = rom() else { return };
    let sdat = rom.file("music/sound_data.sdat").expect("archive son").data;
    let archive = read_sound_archive(sdat).expect("sommaire lisible");
    let mut sounds = 0;
    for bank in archive.banks.iter().flatten() {
        let data = archive.file(sdat, bank.info.file).expect("fichier");
        for instrument in read_bank(data).expect("SBNK").instruments {
            let list: Vec<_> = match instrument {
                Instrument::Empty => vec![],
                Instrument::Single(s) => vec![s],
                Instrument::DrumSet { sounds, .. } => sounds.into_iter().flatten().collect(),
                Instrument::KeySplit { zones } => zones.into_iter().filter_map(|z| z.1).collect(),
            };
            for s in list {
                sounds += 1;
                assert!(
                    matches!(s.source, Source::Pcm { .. }),
                    "{:?} : {:?}",
                    bank.name,
                    s.source
                );
            }
        }
    }
    assert!(sounds > 0, "aucun son lu : le test ne prouverait rien");
}

/// Toutes les ondes de toutes les archives sont en ADPCM : la durée des PCM 8 et 16 bits
/// (`chip_duration`), jamais relevée, n'est jamais employée `[CRA][CONFIRMÉ, ce test]`.
#[test]
fn every_wave_is_adpcm() {
    let Some(rom) = rom() else { return };
    let sdat = rom.file("music/sound_data.sdat").expect("archive son").data;
    let archive = read_sound_archive(sdat).expect("sommaire lisible");
    let mut waves = 0;
    for swar in archive.wave_archives.iter().flatten() {
        let data = archive.file(sdat, swar.info.file).expect("fichier");
        for (n, wave) in read_wave_archive(data).expect("SWAR").iter().enumerate() {
            waves += 1;
            assert_eq!(wave.format, WaveFormat::Adpcm, "{:?} n° {n}", swar.name);
        }
    }
    assert!(waves > 0, "aucune onde lue : le test ne prouverait rien");
}

/// Le volume de chaque musique et de chaque bruitage tient dans la table des décibels (0 à
/// 127) : les autres volumes du lecteur sont 127, 0x68 (les groupes) ou un fondu vers 0 ou 127.
/// `Nitro::db` ne lit donc jamais après la table `[CRA][CONFIRMÉ, ce test]`.
#[test]
fn every_volume_of_the_archive_fits_the_decibel_table() {
    let Some(rom) = rom() else { return };
    let sdat = rom.file("music/sound_data.sdat").expect("archive son").data;
    let archive = read_sound_archive(sdat).expect("sommaire lisible");
    for seq in archive.sequences.iter().flatten() {
        assert!(
            seq.info.volume <= 127,
            "{:?} : {}",
            seq.name,
            seq.info.volume
        );
    }
    for arc in archive.sequence_archives.iter().flatten() {
        let ssar = read_sequence_archive(archive.file(sdat, arc.info.file).expect("fichier"))
            .expect("SSAR");
        for (n, s) in ssar.sequences.iter().enumerate() {
            assert!(s.volume <= 127, "{:?} n° {n} : {}", arc.name, s.volume);
        }
    }
}
