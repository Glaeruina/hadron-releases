//! Save sur la carte contre le jeu (EXP-067, Save, partie c) : le film de Save (`save.keys`,
//! depuis `explo-map.State`, le départ de `map_walk.rs`) relevé par `map_film.lua`
//! (`traces/menus/save/`). Chaque tour est rejoué par `hadron_sim::adventure` : A sur l'icône
//! Save, la fenêtre du message qui se déplie, la plaque de l'orateur, la liste *Yes* / *No*,
//! les trois réponses (*No*, B, *Yes*), l'écriture de la sauvegarde, « Save complete. », le
//! retour à la roue.
//!
//! Image : le jeu a tenu son carnet pendant qu'on lui répondait ; on refait chaque tour et on
//! vérifie chaque ligne, y compris l'étape de Save et la plaque du nom.
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use hadron_sim::adventure::{Field, Menu};
use hadron_sim::cell_anim::CellSequence;

use crate::common::dumped_saved_game;
use crate::files::rom;
use crate::map_walk::{Tour, anim_lines, menu_of, pad_of, player_line, setup_with};

const FILM: &str = "traces/menus/save/map_film.log";
/// Le second film (`save_walk.keys`) : on marche, puis *Yes* tout de suite.
const FILM_WALK: &str = "traces/menus/save_walk/map_film.log";

/// Nos questions dans l'ordre de la ligne `Q`.
fn dialog_line(field: &Field) -> Vec<i64> {
    let d = &field.dialog;
    vec![
        d.save_step.into(),
        i64::from(d.window.closed),
        d.name_tag.mode.into(),
        i64::from(d.name_tag.request),
        d.name_tag.name.bytes().next().unwrap_or(0).into(),
    ]
}

/// Ce que nous montrons après un tour, comparé à la ligne du tour suivant ; l'écart en clair.
fn compare(field: &Field, now: &Tour, next: &Tour) -> Result<(), String> {
    // L'étiquette, l'icône validée et les icônes permises ne sont pas dans la ligne `M`.
    let menu = Menu {
        label: None,
        picked: None,
        enabled: [false; 7],
        ..field.menu.clone()
    };
    let checks = [
        ("état", field.state == next.state),
        ("questions", dialog_line(field) == next.dialog),
        ("menu", menu == menu_of(next)),
        ("manette", field.pad == pad_of(next)),
        (
            "joueur",
            player_line(&field.actors[field.player]) == next.player,
        ),
        ("caméra", (field.camera.x, field.camera.y) == next.camera),
        ("générateur", field.rand.state() == next.rand),
        ("chibis", anim_lines(field) == next.anims),
    ];
    match checks.iter().find(|(_, ok)| !ok) {
        None => Ok(()),
        Some((what, _)) => Err(format!(
            "après le tour de l'image {} (état {}) : {what} différent ; état nous {} jeu {} ; \
             questions nous {:?} jeu {:?} ; menu nous {menu:?} jeu {:?}",
            now.image,
            now.state,
            field.state,
            next.state,
            dialog_line(field),
            next.dialog,
            menu_of(next)
        )),
    }
}

/// Ce que le film a parcouru.
#[derive(Debug, Default)]
struct Seen {
    tours: usize,
    /// Les réponses lues par la liste, dans l'ordre.
    answers: Vec<i32>,
    /// Les tours où l'écriture a été demandée, et ceux passés à l'attendre.
    writes: usize,
    waiting: usize,
    /// La carte s'arrête au tour qui suit le dernier du carnet (Exit to Title).
    leaves: bool,
}

/// Rejoue le carnet : ce que le film a parcouru, ou le premier écart.
fn replay(mut field: Field, tours: &[Tour]) -> Result<Seen, String> {
    let mut seen = Seen::default();
    for pair in tours.windows(2) {
        let (now, next) = (&pair[0], &pair[1]);
        // La manette lue à la fin du tour compte `FramesSinceLastTick` tel que le note le
        // début du tour **suivant** : le film `save_walk` a un tour d'une image (53 → 54), où la
        // valeur notée au début du tour courant (2) ne colle pas, celle du suivant (1) si.
        let frames = next.tick.expect("ligne F");
        let before = field.state;
        if field.tour(next.keys, frames) {
            return Err(format!("image {} : la carte s'arrête", now.image));
        }
        if (before == 0x12 && field.state == 0x11) || (before == 0x15 && field.state == 0x14) {
            seen.answers.push(field.dialog.save_step);
        }
        seen.writes += usize::from(field.dialog.write_requested);
        seen.waiting += usize::from(field.dialog.save_step == 50);
        compare(&field, now, next)?;
        seen.tours += 1;
    }
    // Le tour d'après le carnet : celui où la carte s'arrête, si elle part.
    let last = tours.last().expect("tours");
    seen.leaves = field.leaving.is_some() && field.tour(0, last.tick.expect("ligne F"));
    Ok(seen)
}

/// La carte du départ, les icônes permises d'après la sauvegarde relevée.
fn start(film: &str) -> Option<(Field, Vec<Tour>)> {
    let (mut field, tours) = setup_with(film)?;
    let rom = rom().expect("ROM");
    field.menu.enabled = dumped_saved_game(rom).map_or([true; 7], |s| s.menu_enabled);
    assert!(
        tours.iter().all(|t| t.dialog.len() == 5),
        "ligne Q à chaque tour"
    );
    Some((field, tours))
}

#[test]
fn saving_on_the_map_matches_the_game_tour_by_tour() {
    let Some((field, tours)) = start(FILM) else {
        return;
    };
    let seen = replay(field, &tours).unwrap_or_else(|e| panic!("{e}"));
    eprintln!(
        "{} tours de la carte identiques au jeu ; réponses {:?} ; {} écriture, {} tours d'attente",
        seen.tours, seen.answers, seen.writes, seen.waiting
    );
    assert_eq!(seen.answers, [2, 0xFFFF, 1], "No, B, Yes");
    assert_eq!(seen.writes, 1);
    assert_eq!(seen.waiting, 176);
}

/// Le juge voit l'attente de la plaque : une plaque d'une seule page laisse la fenêtre
/// s'ouvrir plus tôt, et le film s'écarte.
#[test]
fn the_film_sees_the_name_tag_wait() {
    let Some((mut field, tours)) = start(FILM) else {
        return;
    };
    let mut anims = (*field.dialog.anims).clone();
    anims.plate = CellSequence {
        durations: vec![1],
        ..anims.plate
    };
    field.dialog.anims = anims.into();
    let e = replay(field, &tours).expect_err("une plaque trop courte devrait s'écarter");
    eprintln!("plaque d'une page : {e}");
}

#[test]
fn saving_after_a_walk_matches_the_game_tour_by_tour() {
    let Some((field, tours)) = start(FILM_WALK) else {
        return;
    };
    let seen = replay(field, &tours).unwrap_or_else(|e| panic!("{e}"));
    eprintln!(
        "après la marche : {} tours identiques au jeu ; réponses {:?}",
        seen.tours, seen.answers
    );
    assert_eq!(seen.answers, [1], "Yes");
    assert_eq!((seen.writes, seen.waiting), (1, 176));
}

/// Le bloc de partie écrit (partie e1) : rejoué jusqu'au rangement de la carte, notre état
/// rangé (`hadron_assets::store_map_state`) posé dans le bloc relevé en mémoire au départ du
/// film, puis comparé au bloc que le jeu a écrit sur la puce (`chip_end.sav`, ses deux copies) :
/// identique hors temps de jeu ; le temps de jeu du jeu posé, identique octet pour octet, CRC
/// compris (`write_block`).
fn written_block_matches(film: &str, dir: &str) {
    let Some((mut field, tours)) = start(film) else {
        return;
    };
    let root = crate::files::repo_root().join(dir);
    let (Ok(mut block), Ok(chip)) = (
        std::fs::read(root.join("save_game.bin")),
        std::fs::read(root.join("chip_end.sav")),
    ) else {
        eprintln!("{dir} : bloc ou puce absents : test ignoré.");
        return;
    };
    let mut stored = false;
    for pair in tours.windows(2) {
        field.tour(pair[1].keys, pair[1].tick.expect("ligne F"));
        if field.dialog.store_requested {
            hadron_assets::store_map_state(&mut block, &field, 0);
            stored = true;
        }
        if field.dialog.write_requested {
            break;
        }
    }
    assert!(stored, "la carte rangée avant l'écriture");
    let game = &chip[0x200..0x200 + 0x56B8];
    assert_eq!(&chip[0x5F00..0x5F00 + 0x56B8], game, "deux copies");
    let differ: Vec<usize> = (0x28..0x56B4).filter(|&k| block[k] != game[k]).collect();
    assert!(
        differ.is_empty() && block[..0x20] == game[..0x20],
        "{dir} : {} octets différents hors temps de jeu, dès {:X?}",
        differ.len(),
        &differ[..differ.len().min(12)]
    );
    // Le temps de jeu du jeu posé : le bloc scellé est celui de la puce, CRC compris.
    let ticks = u64::from_le_bytes(game[0x20..0x28].try_into().expect("8 octets"))
        - u64::from_le_bytes(block[0x20..0x28].try_into().expect("8 octets"));
    hadron_assets::add_play_time(&mut block, ticks);
    let mut ours = chip.clone();
    let sealed = hadron_formats::write_block(&mut ours, hadron_formats::BlockKind::Game, &block)
        .expect("bloc de partie");
    assert_eq!(sealed, game, "bloc scellé");
    assert_eq!(ours, chip, "puce entière");
    eprintln!(
        "{dir} : bloc de partie écrit identique à celui du jeu ({ticks} tics de jeu ajoutés)"
    );
}

#[test]
fn the_game_block_written_matches_the_chip() {
    written_block_matches(FILM, "traces/menus/save");
}

#[test]
fn the_game_block_written_after_a_walk_matches_the_chip() {
    written_block_matches(FILM_WALK, "traces/menus/save_walk");
}

/// La partie reprise (partie e2) : la carte que le jeu a rangée sur la puce, reprise par
/// `restore_map_state` dans la carte du départ, redonne chaque personnage tel que notre
/// simulation l'avait au rangement (place, orientations, drapeaux, traîne, séquence du chibi),
/// le personnage suivi et la caméra.
fn restored_field_matches(film: &str, dir: &str) {
    let Some((mut field, tours)) = start(film) else {
        return;
    };
    let Ok(chip) = std::fs::read(crate::files::repo_root().join(dir).join("chip_end.sav")) else {
        eprintln!("{dir} : puce absente : test ignoré.");
        return;
    };
    let mut at_store = None;
    for pair in tours.windows(2) {
        field.tour(pair[1].keys, pair[1].tick.expect("ligne F"));
        if field.dialog.store_requested {
            at_store = Some(field.clone());
            break;
        }
    }
    let stored = at_store.expect("la carte rangée");
    let (mut resumed, _) = start(film).expect("départ");
    // Le chemin du client : la puce lue (`read_save`), le bloc de partie remis en octets.
    let game = hadron_formats::read_save(&chip)
        .expect("puce")
        .game
        .expect("bloc de partie");
    let bytes = game.to_bytes();
    assert_eq!(bytes, &chip[0x200..0x200 + 0x56B8], "GameBlock::to_bytes");
    assert!(
        hadron_assets::restore_map_state(&bytes, &mut resumed),
        "état rangé de la ville du parc"
    );
    // Le chemin du client (EXP-072 e) : la carte rangée montée par le script du jour, puis
    // reprise ; mêmes personnages, mêmes séquences que la photo reprise.
    let rom = rom().expect("ROM");
    let started = hadron_assets::start_map(rom, &bytes, "Player")
        .expect("carte de départ")
        .field;
    assert_eq!(started.map, 0, "{dir} : la carte rangée");
    assert_eq!(
        started.actors.len(),
        stored.actors.len(),
        "{dir} : personnages"
    );
    // La fenêtre du message, comme la photo (essai du 2026-12-04 : sans ses animations, elle
    // restait vide et bloquait la carte).
    assert_eq!(started.dialog, resumed.dialog, "{dir} : fenêtre du message");
    // Deux tuples : Rust ne compare (et n'affiche) d'office que les tuples de 12 au plus.
    let kept = |a: &hadron_sim::adventure::Actor| {
        (
            (
                a.index,
                a.leader,
                a.move_order,
                a.move_bits,
                a.free,
                a.solid,
                a.push_ready,
            ),
            (
                a.present,
                a.facing,
                a.prev_facing,
                a.facing_plus1,
                a.blocked_mark,
                a.anim_held,
            ),
            (a.x, a.y, a.trail, a.mode),
        )
    };
    let sequences = |f: &Field| {
        f.chibis
            .iter()
            .map(|c| c.as_ref().map(|c| (c.sequence, c.active)))
            .collect::<Vec<_>>()
    };
    for (path, field) in [("photo", &resumed), ("start_map", &started)] {
        for (i, (r, s)) in field.actors.iter().zip(&stored.actors).enumerate() {
            assert_eq!(kept(r), kept(s), "{dir}, {path} : personnage {i}");
            assert_eq!(r.walk_speed, 0x1000, "vitesse de marche remise à 1,0");
        }
        assert_eq!(
            sequences(field),
            sequences(&stored),
            "{dir}, {path} : séquences des chibis"
        );
        assert_eq!(
            (field.player, field.followed, field.state),
            (stored.player, stored.followed, 0),
            "{dir}, {path}"
        );
    }
    let hero = &resumed.actors[resumed.player];
    eprintln!(
        "{dir} : partie reprise, héros en case ({}, {}), caméra ({}, {})",
        hero.x >> 15,
        hero.y >> 15,
        resumed.camera.x,
        resumed.camera.y
    );
}

#[test]
fn the_saved_map_is_resumed() {
    restored_field_matches(FILM, "traces/menus/save");
}

#[test]
fn the_saved_map_is_resumed_after_a_walk() {
    restored_field_matches(FILM_WALK, "traces/menus/save_walk");
}

/// Exit to Title (partie c) : le film `exit.keys` (quatre séances : « Quit without saving. »
/// puis *No* ; la liste annulée ; la seconde question annulée ; « Quit without saving. » puis
/// *Yes*) et `exit_save.keys` (« Save and quit. ») rejoués tour par tour ; à la fin, la carte
/// part vers l'écran-titre (code `0x16`) et s'arrête au tour d'après le carnet.
#[test]
fn exit_to_title_matches_the_game_tour_by_tour() {
    for (film, answers, writes) in [
        (
            "traces/menus/exit/map_film.log",
            vec![2, 2, 0xFFFF, 2, 0xFFFF, 2, 1],
            0,
        ),
        ("traces/menus/exit_save/map_film.log", vec![1], 1),
    ] {
        let Some((field, tours)) = start(film) else {
            return;
        };
        let seen = replay(field, &tours).unwrap_or_else(|e| panic!("{film} : {e}"));
        eprintln!(
            "{film} : {} tours identiques au jeu ; réponses {:?} ; {} écriture ; la carte part : {}",
            seen.tours, seen.answers, seen.writes, seen.leaves
        );
        assert_eq!(seen.answers, answers, "{film} : réponses");
        assert_eq!(seen.writes, writes, "{film} : écritures");
        assert!(seen.leaves, "{film} : la carte part vers l'écran-titre");
    }
}

#[test]
fn the_game_block_written_by_save_and_quit_matches_the_chip() {
    written_block_matches(
        "traces/menus/exit_save/map_film.log",
        "traces/menus/exit_save",
    );
}

/// Tous les blocs de partie des relevés (`save_game*.bin`, puces) : l'état rangé par la console,
/// repris par [`hadron_assets::start_map`] puis rangé de nouveau, redonne les mêmes octets.
#[test]
fn every_stored_map_survives_a_reload() {
    let Some(rom) = rom() else { return };
    let mut blocks = Vec::new();
    let mut dirs = vec![crate::files::repo_root().join("traces")];
    while let Some(dir) = dirs.pop() {
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            if entry.file_type().is_ok_and(|t| t.is_dir()) {
                dirs.push(path);
            } else if name.starts_with("save_game") && name.ends_with(".bin") {
                blocks.extend(std::fs::read(&path).ok().map(|b| (path, b)));
            } else if name.ends_with(".sav") || name.ends_with(".SaveRAM") {
                let chip = std::fs::read(&path).unwrap_or_default();
                if let Ok(Some(game)) = hadron_formats::read_save(&chip).map(|s| s.game) {
                    blocks.push((path, game.to_bytes()));
                }
            }
        }
    }
    blocks.sort();
    let table = hadron_assets::map_table(rom).expect("table des cartes");
    let mut seen = std::collections::HashSet::new();
    blocks.retain_mut(|(_, block)| {
        // Une photo prise sur la carte : l'état rangé du dernier départ, déjà repris. Passées :
        // celles d'avant toute carte, et celles d'un changement de carte en cours (la carte
        // visée n'est pas la carte rangée).
        let kept = block.len() == 0x56B8 && block[0x5348] != 0;
        kept && block[0x372C..0x3730] == block[0x3730..0x3734] && {
            block[0x3728] = 1;
            seen.insert(block[0x3324..0x5434].to_vec())
        }
    });
    let check = |(path, block): &(std::path::PathBuf, Vec<u8>)| {
        let field = match hadron_assets::start_field(rom, &table, block, "Player") {
            Ok(field) => field,
            Err(e) => return Some(format!("{} : {e}", path.display())),
        };
        let mut ours = vec![0u8; 0x56B8];
        hadron_assets::store_map_state(&mut ours, &field, field.state);
        let gaps = crate::common::stored::stored_gaps(&ours, block, true);
        (!gaps.is_empty()).then(|| format!("{} : {gaps:?}", path.display()))
    };
    // Huit fils : une reprise lit tout le script d'une carte (≈ 0,7 s).
    let bad: Vec<String> = std::thread::scope(|scope| {
        let threads: Vec<_> = blocks
            .chunks(blocks.len().div_ceil(8).max(1))
            .map(|part| scope.spawn(|| part.iter().filter_map(check).collect::<Vec<_>>()))
            .collect();
        threads
            .into_iter()
            .flat_map(|t| t.join().unwrap_or_else(|e| std::panic::resume_unwind(e)))
            .collect()
    });
    eprintln!(
        "{} états rangés repris puis rangés de nouveau, {} écarts",
        blocks.len(),
        bad.len()
    );
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// Une partie écrite par notre client avant le 2026-12-11 (aucun nom dans l'état rangé) s'ouvre
/// encore : la carte rangée, ses personnages par le script, le héros avec son sprite.
#[test]
fn a_game_saved_without_names_still_opens() {
    let Some(rom) = rom() else { return };
    let path = crate::files::repo_root().join("traces/menus/save/chip_end.sav");
    let Ok(chip) = std::fs::read(path) else {
        return;
    };
    let mut block = chip[0x200..0x200 + 0x56B8].to_vec();
    for actor in 0..0x3C {
        block[0x38F9 + 0x6C * actor] = 0;
    }
    let table = hadron_assets::map_table(rom).expect("table des cartes");
    let field = hadron_assets::start_field(rom, &table, &block, "Player").expect("carte");
    assert_eq!(field.map, 0);
    assert!(!field.actors[field.player].name.is_empty(), "le héros");
    assert!(field.chibis[0].is_some(), "son sprite");
}
