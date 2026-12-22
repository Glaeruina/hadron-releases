//! L'inventaire des partitions de CRA (EXP-057, palier 3, pas 3d1) : chaque commande que le
//! pilote peut atteindre se lit sans erreur, et l'on compte ce que le jeu emploie vraiment
//! (notes liées, tirages, variables, LFO…), pour savoir ce que le séquenceur doit savoir faire.
//!
//! Le parcours suit la partition comme le pilote : depuis le début de chaque musique (`SSEQ`)
//! et de chaque bruitage (`SSAR`), en suivant sauts, appels et pistes ouvertes. Inventaire
//! imprimé avec `-- --nocapture`. Sans ROM : test ignoré.

use std::collections::{BTreeMap, BTreeSet};

use hadron_audio::{Arg, Op, read_command};
use hadron_formats::{read_sequence, read_sequence_archive, read_sound_archive};

use crate::files::rom;

/// Parcourt une partition depuis ses points de départ ; ajoute à `count` ce qu'elle emploie.
fn walk(data: &[u8], starts: &[u32], count: &mut BTreeMap<String, usize>) {
    let mut add = |key: String| *count.entry(key).or_default() += 1;
    // Au départ d'une séquence, un `0xFE` et son masque de pistes (16 bits) sont lus à part
    // (`SND_PrepareSeqArm7`) : la première commande jouée est après.
    let mut todo: Vec<u32> = starts
        .iter()
        .map(|&at| {
            if data[at as usize] == 0xFE {
                at + 3
            } else {
                at
            }
        })
        .collect();
    let mut seen = BTreeSet::new();
    while let Some(at) = todo.pop() {
        if !seen.insert(at) {
            continue;
        }
        let (command, next) = read_command(data, at as usize)
            .unwrap_or_else(|e| panic!("commande illisible à {at:#x} : {e}"));
        let next = next as u32;
        if command.conditional {
            add("préfixe 0xA2 (condition)".into());
        }
        let arg = match command.op {
            Op::Note { length, .. } => Some(length),
            Op::Long { value, .. } | Op::Byte { value, .. } | Op::Word { value, .. } => Some(value),
            Op::Variable { value, .. } => Some(value),
            _ => None,
        };
        match arg {
            Some(Arg::Random { .. }) => add("préfixe 0xA0 (tirage)".into()),
            Some(Arg::Variable(_)) => add("préfixe 0xA1 (variable)".into()),
            _ => {}
        }
        // Le chemin continue après la commande, sauf après un saut, un retour ou une fin
        // inconditionnels.
        let mut goes_on = true;
        match command.op {
            Op::Note { length, .. } => {
                add("notes".into());
                if length == Arg::Value(0) {
                    add("notes de durée 0".into());
                } else {
                    // Ce qui suit une note tenue : une commande qui en change la hauteur
                    // (`C4`) changerait le minuteur d'un canal en cours (`chip_duration`).
                    add(match data[next as usize] {
                        n @ 0x80.. => format!("après une note tenue : {n:02X}"),
                        _ => "après une note tenue : une note".into(),
                    });
                }
            }
            Op::Long { code, .. } => add(format!("{code:02X}")),
            Op::OpenTrack { offset, .. } => {
                add("93 (piste ouverte)".into());
                todo.push(offset);
            }
            Op::Jump(to) => {
                add("94 (saut)".into());
                todo.push(to);
                goes_on = command.conditional;
            }
            Op::Call(to) => {
                add("95 (appel)".into());
                todo.push(to);
            }
            Op::Variable { code, .. } => add(format!("{code:02X} (variable)")),
            Op::Byte { code, value } | Op::Word { code, value } => {
                add(format!("{code:02X}"));
                // Les réglages dont la valeur décide d'un comportement du séquenceur.
                let interesting = matches!(
                    (code, value),
                    (0xC7, Arg::Value(0)) | (0xC8, Arg::Value(1)) | (0xCE, Arg::Value(1))
                ) || (matches!(code, 0xC4 | 0xCA | 0xE3)
                    && value != Arg::Value(0));
                if interesting {
                    add(format!("{code:02X} = {value:?}"));
                }
            }
            Op::LoopEnd => add("FC (fin de boucle)".into()),
            Op::Return => {
                add("FD (retour)".into());
                goes_on = command.conditional;
            }
            Op::End => {
                add("FF (fin)".into());
                goes_on = command.conditional;
            }
            Op::Nothing(code) => add(format!("{code:02X} (sans effet)")),
        }
        if goes_on {
            todo.push(next);
        }
    }
}

#[test]
fn every_reachable_command_of_the_game_reads() {
    let Some(rom) = rom() else { return };
    let sdat = rom.file("music/sound_data.sdat").expect("archive son").data;
    let archive = read_sound_archive(sdat).expect("sommaire lisible");

    let mut music = BTreeMap::new();
    for seq in archive.sequences.iter().flatten() {
        let data =
            read_sequence(archive.file(sdat, seq.info.file).expect("fichier")).expect("SSEQ");
        walk(data, &[0], &mut music);
    }
    let mut effects = BTreeMap::new();
    for arc in archive.sequence_archives.iter().flatten() {
        let ssar = read_sequence_archive(archive.file(sdat, arc.info.file).expect("fichier"))
            .expect("SSAR");
        let starts: Vec<u32> = ssar.sequences.iter().map(|s| s.offset).collect();
        walk(ssar.data, &starts, &mut effects);
    }
    println!("musiques : {music:#?}");
    println!("bruitages : {effects:#?}");
    // Ce que CRA emploie [CRA][CONFIRMÉ EXP-057, pas 3d1] : ni tirage, ni variable, ni
    // condition, ni boucle, ni note liée, ni portamento, ni glissement ; le LFO n'est jamais
    // allumé (0xCA vaut toujours 0) ; chaque piste de musique coupe « attendre la note »
    // (0xC7 0) ; les bruitages gardent ce mode, et presque toutes leurs notes durent 0 : la
    // piste attend la fin de son canal.
    // Rien ne change la hauteur d'une note en cours : les musiques n'ont pas de `C4`, et les
    // deux notes tenues des bruitages sont suivies de leur fin (minuteur fixe, `chip_duration`).
    let expect = |pairs: &[(&str, usize)]| -> BTreeMap<String, usize> {
        pairs.iter().map(|&(k, n)| (k.to_string(), n)).collect()
    };
    assert_eq!(
        music,
        expect(&[
            ("80", 23283),
            ("81", 363),
            ("93 (piste ouverte)", 309),
            ("94 (saut)", 304),
            ("95 (appel)", 6360),
            ("C0", 347),
            ("C1", 363),
            ("C7", 362),
            ("C7 = Value(0)", 362),
            ("CA", 8),
            ("E1", 53),
            ("FD (retour)", 1213),
            ("FF (fin)", 58),
            ("après une note tenue : 80", 22490),
            ("après une note tenue : 81", 2),
            ("après une note tenue : C0", 5),
            ("après une note tenue : une note", 11704),
            ("notes", 34201),
        ])
    );
    assert_eq!(
        effects,
        expect(&[
            ("80", 2),
            ("81", 299),
            ("93 (piste ouverte)", 66),
            ("C0", 66),
            ("C4", 31),
            ("C4 = Value(10)", 3),
            ("C4 = Value(20)", 26),
            ("C4 = Value(30)", 2),
            ("FF (fin)", 299),
            ("après une note tenue : FF", 2),
            ("notes", 299),
            ("notes de durée 0", 297),
        ])
    );
}
