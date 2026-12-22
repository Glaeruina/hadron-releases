//! Le sommaire de l'archive son (`music/sound_data.sdat`) sur la vraie ROM USA (EXP-057, palier 1).
//!
//! On retrouve l'inventaire d'EXP-009 (53 séquences, 5 archives de séquences, 319 banques,
//! 57 archives d'ondes, 12 lecteurs dont 3 remplis, 434 fichiers), chaque fiche renvoie vers
//! un fichier qui a la bonne signature, et chaque banque vers des archives d'ondes qui
//! existent. L'inventaire s'imprime avec `-- --nocapture`. Sans ROM : test ignoré.

use hadron_formats::read_sound_archive;

use crate::files::rom;

#[test]
fn the_sound_archive_matches_exp_009() {
    let Some(rom) = rom() else { return };
    let sdat = rom.file("music/sound_data.sdat").expect("archive son").data;
    let archive = read_sound_archive(sdat).expect("sommaire lisible");

    assert_eq!(archive.sequences.len(), 53);
    assert_eq!(archive.sequence_archives.len(), 5);
    assert_eq!(archive.banks.len(), 319);
    assert_eq!(archive.wave_archives.len(), 57);
    assert_eq!(archive.players.len(), 12);
    assert_eq!(archive.players.iter().flatten().count(), 3);
    assert_eq!(archive.file_count(), 434);

    // Chaque fiche renvoie vers un fichier de la bonne sorte (sa signature).
    let magic = |file: u16| &archive.file(sdat, file).expect("fichier dans l'archive")[..4];
    for seq in archive.sequences.iter().flatten() {
        assert_eq!(magic(seq.info.file), b"SSEQ", "{:?}", seq.name);
        assert!(
            archive.banks[seq.info.bank as usize].is_some(),
            "{:?} : banque",
            seq.name
        );
        assert!(
            archive.players[seq.info.player as usize].is_some(),
            "{:?} : lecteur",
            seq.name
        );
    }
    for arc in archive.sequence_archives.iter().flatten() {
        assert_eq!(magic(arc.info.file), b"SSAR", "{:?}", arc.name);
    }
    for bank in archive.banks.iter().flatten() {
        assert_eq!(magic(bank.info.file), b"SBNK", "{:?}", bank.name);
        for &wave in bank.info.wave_archives.iter().filter(|&&w| w != 0xFFFF) {
            assert!(
                archive.wave_archives[wave as usize].is_some(),
                "{:?} : onde {wave}",
                bank.name
            );
        }
    }
    for wave in archive.wave_archives.iter().flatten() {
        assert_eq!(magic(wave.info.file), b"SWAR", "{:?}", wave.name);
    }

    // L'inventaire, pour la fiche du format.
    for (n, seq) in archive.sequences.iter().enumerate() {
        if let Some(seq) = seq {
            let s = &seq.info;
            println!(
                "SEQ {n:2} {:<24} fichier {:3} banque {:3} volume {:3} priorités {}/{} lecteur {}",
                seq.name.as_deref().unwrap_or("?"),
                s.file,
                s.bank,
                s.volume,
                s.channel_priority,
                s.player_priority,
                s.player
            );
        }
    }
    for (n, arc) in archive.sequence_archives.iter().enumerate() {
        if let Some(arc) = arc {
            let names: Vec<_> = arc
                .info
                .names
                .iter()
                .map(|x| x.as_deref().unwrap_or("?"))
                .collect();
            println!(
                "SSAR {n} {:<16} fichier {:3} {} séquences : {}",
                arc.name.as_deref().unwrap_or("?"),
                arc.info.file,
                names.len(),
                names.join(" ")
            );
        }
    }
    for (n, player) in archive.players.iter().enumerate() {
        if let Some(p) = player {
            println!(
                "PLAYER {n} {:<16} séquences {} canaux {:04X} tas {}",
                p.name.as_deref().unwrap_or("?"),
                p.info.max_sequences,
                p.info.channel_mask,
                p.info.heap_size
            );
        }
    }
}

/// Les 53 partitions `SSEQ` et les 5 boîtes de bruitages `SSAR` se lisent : chaque partition
/// commence par l'ordre `FE` (réserver des pistes), chaque boîte a autant de bruitages que le
/// catalogue a de noms, et chaque bruitage commence dans la partition, avec une banque et un
/// lecteur qui existent.
#[test]
fn sequences_and_sequence_archives_read() {
    use std::collections::BTreeMap;

    use hadron_formats::{read_sequence, read_sequence_archive};

    let Some(rom) = rom() else { return };
    let sdat = rom.file("music/sound_data.sdat").expect("archive son").data;
    let archive = read_sound_archive(sdat).expect("sommaire lisible");

    for seq in archive.sequences.iter().flatten() {
        let bytes = archive.file(sdat, seq.info.file).expect("fichier");
        let data = read_sequence(bytes).expect("SSEQ lisible");
        assert_eq!(data.first(), Some(&0xFE), "{:?}", seq.name);
    }

    let mut players = BTreeMap::new();
    for arc in archive.sequence_archives.iter().flatten() {
        let bytes = archive.file(sdat, arc.info.file).expect("fichier");
        let boxed = read_sequence_archive(bytes).expect("SSAR lisible");
        assert_eq!(
            boxed.sequences.len(),
            arc.info.names.len(),
            "{:?}",
            arc.name
        );
        for (s, name) in boxed.sequences.iter().zip(&arc.info.names) {
            assert!((s.offset as usize) < boxed.data.len(), "{name:?} : début");
            assert!(
                archive.banks[s.bank as usize].is_some(),
                "{name:?} : banque"
            );
            assert!(
                archive.players[s.player as usize].is_some(),
                "{name:?} : lecteur"
            );
            *players.entry((arc.name.clone(), s.player)).or_insert(0) += 1;
        }
    }
    println!("bruitages par boîte et par lecteur : {players:?}");
}

/// Les 319 banques se lisent, et chaque son a des valeurs plausibles : son archive d'ondes
/// existe dans la fiche de la banque, notes et réglages sur 7 bits (relâche : 7 bits ou
/// `0xFF`), zones des claviers partagés croissantes. L'inventaire des sortes s'imprime.
#[test]
fn banks_read() {
    use std::collections::BTreeMap;

    use hadron_formats::{Instrument, Sound, Source, read_bank};

    let Some(rom) = rom() else { return };
    let sdat = rom.file("music/sound_data.sdat").expect("archive son").data;
    let archive = read_sound_archive(sdat).expect("sommaire lisible");

    let mut kinds: BTreeMap<&str, usize> = BTreeMap::new();
    let mut releases: BTreeMap<u8, usize> = BTreeMap::new();
    for entry in archive.banks.iter().flatten() {
        let bank = read_bank(archive.file(sdat, entry.info.file).expect("fichier"))
            .unwrap_or_else(|e| panic!("{:?} : {e}", entry.name));
        let mut check = |sound: &Sound, kinds: &mut BTreeMap<&str, usize>| {
            let kind = match sound.source {
                Source::Pcm { archive: a, .. } => {
                    let slot = entry.info.wave_archives.get(a as usize).copied();
                    assert!(
                        slot.is_some_and(|w| w != 0xFFFF),
                        "{:?} : archive {a}",
                        entry.name
                    );
                    "échantillon"
                }
                Source::Psg { duty } => {
                    assert!(duty < 8, "{:?} : rapport {duty}", entry.name);
                    "onde carrée"
                }
                Source::Noise => "bruit",
                Source::DirectPcm { .. } => "adresse directe",
            };
            *kinds.entry(kind).or_default() += 1;
            for value in [
                sound.base_key,
                sound.attack,
                sound.decay,
                sound.sustain,
                sound.pan,
            ] {
                assert!(value < 128, "{:?} : {sound:?}", entry.name);
            }
            assert!(
                sound.release < 128 || sound.release == 0xFF,
                "{:?}",
                entry.name
            );
            *releases.entry(sound.release).or_default() += 1;
        };
        for instrument in &bank.instruments {
            match instrument {
                Instrument::Empty => *kinds.entry("vide").or_default() += 1,
                Instrument::Single(sound) => check(sound, &mut kinds),
                Instrument::DrumSet { sounds, .. } => {
                    *kinds.entry("batterie").or_default() += 1;
                    sounds.iter().flatten().for_each(|s| check(s, &mut kinds));
                }
                Instrument::KeySplit { zones } => {
                    *kinds.entry("clavier partagé").or_default() += 1;
                    assert!(
                        zones.windows(2).all(|w| w[0].0 < w[1].0),
                        "{:?}",
                        entry.name
                    );
                    zones
                        .iter()
                        .filter_map(|z| z.1.as_ref())
                        .for_each(|s| check(s, &mut kinds));
                }
            }
        }
    }
    println!("sortes : {kinds:?}");
    println!("relâches 0xFF : {:?}", releases.get(&0xFF));
}

/// Les 57 archives d'ondes se lisent ; chaque son d'instrument vise une onde qui existe ;
/// chaque onde ADPCM se décode jusqu'au bout. Inventaire (codages, boucles, fréquences,
/// rapport minuteur / fréquence) imprimé.
#[test]
fn wave_archives_read() {
    use std::collections::BTreeMap;

    use hadron_formats::{
        AdpcmState, Instrument, Source, WaveFormat, read_bank, read_wave_archive,
    };

    let Some(rom) = rom() else { return };
    let sdat = rom.file("music/sound_data.sdat").expect("archive son").data;
    let archive = read_sound_archive(sdat).expect("sommaire lisible");

    let mut waves = Vec::new();
    let mut formats: BTreeMap<(WaveFormat, bool), usize> = BTreeMap::new();
    let mut rates: BTreeMap<u16, usize> = BTreeMap::new();
    let (mut timer_ok, mut header_index_big) = (0, 0);
    for entry in &archive.wave_archives {
        let Some(entry) = entry else {
            waves.push(Vec::new());
            continue;
        };
        let list = read_wave_archive(archive.file(sdat, entry.info.file).expect("fichier"))
            .unwrap_or_else(|e| panic!("{:?} : {e}", entry.name));
        for wave in &list {
            *formats.entry((wave.format, wave.looped)).or_default() += 1;
            *rates.entry(wave.rate).or_default() += 1;
            // Minuteur = horloge de la puce (33 513 982 / 2 Hz) divisée par la fréquence ; sinon
            // 1 de moins, et seulement pour les deux fréquences relevées (H-064).
            let expected = (16_756_991 / wave.rate as u32) as u16;
            match wave.timer == expected {
                true => timer_ok += 1,
                false => assert!(
                    wave.timer == expected - 1 && matches!(wave.rate, 12003 | 24007),
                    "{:?} : fréquence {} minuteur {}",
                    entry.name,
                    wave.rate,
                    wave.timer
                ),
            }
            if wave.format == WaveFormat::Adpcm {
                let head = u32::from_le_bytes(wave.data[..4].try_into().unwrap());
                header_index_big += usize::from((head >> 16) & 0x7F > 88);
                let mut state = AdpcmState::from_header(head);
                for byte in &wave.data[4..] {
                    state.step(byte & 0xF);
                    state.step(byte >> 4);
                }
            }
        }
        waves.push(list.iter().map(|w| w.data.len()).collect());
    }

    // Chaque son d'instrument vise une onde existante de l'archive choisie.
    for entry in archive.banks.iter().flatten() {
        let bank = read_bank(archive.file(sdat, entry.info.file).unwrap()).unwrap();
        let mut sounds = Vec::new();
        for instrument in &bank.instruments {
            match instrument {
                Instrument::Single(s) => sounds.push(s),
                Instrument::DrumSet { sounds: d, .. } => sounds.extend(d.iter().flatten()),
                Instrument::KeySplit { zones } => {
                    sounds.extend(zones.iter().filter_map(|z| z.1.as_ref()))
                }
                Instrument::Empty => {}
            }
        }
        for sound in sounds {
            if let Source::Pcm { wave, archive: a } = sound.source {
                let swar = entry.info.wave_archives[a as usize] as usize;
                assert!(
                    (wave as usize) < waves[swar].len(),
                    "{:?} : onde {wave}",
                    entry.name
                );
            }
        }
    }

    let total: usize = formats.values().sum();
    println!("ondes : {total} ; codages (codage, boucle) : {formats:?}");
    println!("minuteur = 16 756 991 / fréquence : {timer_ok} sur {total}");
    assert_eq!(total - timer_ok, 6, "les 6 ondes de H-064");
    assert_eq!(
        header_index_big, 0,
        "aucun index ADPCM de départ au-delà de 88"
    );
    println!("en-têtes ADPCM à index > 88 : {header_index_big}");
    println!("fréquences : {rates:?}");
}
