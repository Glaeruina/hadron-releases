//! Ce que la carte lit dans la sauvegarde (étape 11.2, partie b1, EXP-066) : les valeurs que
//! la fiche du bas montrait dans le film d'EXP-065, retrouvées dans la sauvegarde du relevé.

use hadron_assets::{DirtLevels, Loadout, SavedGame, part_index};
use hadron_formats::PartFamily;

use crate::common::{developer_name, dumped_saved_game};
use crate::files::rom;

/// Le catalogue redonne les cases de saleté relevées depuis EXP-007 et EXP-032 : celles des
/// pièces de départ (`0x020CB708` + table + rang × taille de case).
#[test]
fn the_catalog_finds_the_dirt_cases_already_seen() {
    let Some(rom) = rom() else { return };
    let cases = [
        (PartFamily::Body, "SP_07", 0, 0x18, 0x020C_B768),
        (PartFamily::Gun, "gun001", 0x570, 4, 0x020C_BCCC),
        (PartFamily::Bomb, "bomb001", 0x66C, 4, 0x020C_BDB0),
        (PartFamily::Pod, "pod001", 0x740, 4, 0x020C_BE90),
        (PartFamily::Legs, "leg001", 0x820, 8, 0x020C_BF48),
    ];
    for (family, name, table, size, seen) in cases {
        let index = part_index(rom, family, name).expect(name);
        assert_eq!(0x020C_B708 + table + size * index, seen, "{name}");
    }
    // `gun999` (le factice) y est, en dernier ; un nom inventé, non.
    assert_eq!(part_index(rom, PartFamily::Gun, "gun999"), Some(62));
    assert_eq!(part_index(rom, PartFamily::Gun, "gun500"), None);
}

#[test]
fn the_map_reads_what_the_panel_showed() {
    let Some(rom) = rom() else { return };
    let (Some(saved), Some(mine)) = (dumped_saved_game(rom), developer_name(rom)) else {
        return;
    };
    // Les valeurs de la fiche du bas du film d'EXP-065 (relevé de la mémoire).
    let expected = SavedGame {
        player: (mine, 2241, 49),
        loadout: Loadout {
            body: "SP_07".to_owned(),
            gun: "gun008".to_owned(),
            bomb: "bomb005".to_owned(),
            pod: "pod026".to_owned(),
            legs: "leg002".to_owned(),
        },
        dirt: DirtLevels {
            body: [2; 7],
            ..DirtLevels::CLEAN
        },
        menu_enabled: [true; 7],
        panel_stage: 1,
    };
    assert_eq!(saved, expected);
}

/// La partie neuve (étape 11.2, partie b2) contre celle que le jeu fabrique sur une puce vierge
/// (`tools/bizhawk-lua/save_new.lua`) : les deux blocs entiers.
#[test]
fn a_new_game_is_the_one_the_game_makes() {
    let Some(rom) = rom() else { return };
    let dir = crate::files::repo_root().join("traces/save/new");
    let (Ok(system), Ok(game)) = (
        std::fs::read(dir.join("system.bin")),
        std::fs::read(dir.join("game.bin")),
    ) else {
        eprintln!("traces/save/new absent : test ignoré.");
        return;
    };
    let blank = hadron_formats::Save {
        system: None,
        game: None,
        records: None,
        broken: false,
    };
    let save = hadron_assets::complete_save(rom, blank).expect("partie neuve");
    let ours = save.system.as_ref().expect("bloc système");
    assert_eq!(
        hadron_formats::write_to_vec(ours).unwrap(),
        system,
        "bloc système"
    );

    let ours = hadron_formats::write_to_vec(save.game.as_ref().expect("bloc de partie")).unwrap();
    assert_eq!(ours.len(), game.len());
    // Les octets différents seulement (place, nous, le jeu) : lisible quand ça échoue.
    let differ: Vec<(String, u8, u8)> = (0..game.len())
        .filter(|&i| ours[i] != game[i])
        .map(|i| (format!("{i:#X}"), ours[i], game[i]))
        .collect();
    assert!(differ.is_empty(), "bloc de partie : {differ:?}");

    // Ce que la carte en montre : pas de bouton, les entrées 0, 3 et 4 grises.
    let saved = hadron_assets::read_saved_game(rom, &save).expect("résumé");
    let kit = ["SP_07", "gun001", "bomb001", "pod001", "leg001"];
    assert_eq!(saved.player, ("ABCDEFABCDEF".to_owned(), 0, 0));
    assert_eq!(saved.loadout.body, kit[0]);
    assert_eq!(
        [
            &saved.loadout.gun,
            &saved.loadout.bomb,
            &saved.loadout.pod,
            &saved.loadout.legs
        ],
        [kit[1], kit[2], kit[3], kit[4]]
    );
    assert_eq!(saved.dirt, DirtLevels::CLEAN);
    assert_eq!(saved.panel_stage, 0);
    assert_eq!(
        saved.menu_enabled,
        [false, true, true, false, false, true, true]
    );
}

/// Le système seul (options réglées, pas de partie) : le jeu garde les options, mais la partie
/// neuve repose le nom par défaut (`SaveGameBlockInitNew` → `PlayerNameSet`).
#[test]
fn a_lone_system_block_keeps_its_options_not_its_name() {
    let Some(rom) = rom() else { return };
    let Some(mut save) = crate::common::dumped_save() else {
        return;
    };
    save.game = None;
    let mut system = save.system.clone().expect("bloc système");
    system.camera_option = 7;
    save.system = Some(system);
    let save = hadron_assets::complete_save(rom, save).expect("partie neuve");
    let system = save.system.expect("bloc système");
    assert_eq!(system.camera_option, 7);
    assert_eq!(system.player_name(), "ABCDEFABCDEF");
    assert!(save.game.is_some());
}

/// Le titre du joueur (`PlayRecordTitleMsgId`) : ses quatre branches. Le film de Notes ne montre
/// que la première (« Rising Star », compteur sous 10, EXP-067).
#[test]
fn the_player_title_follows_the_counter_and_the_table() {
    let Some(rom) = rom() else { return };
    // Une fiche n° 2 (bloc E600 + 0x290) : compteur, rang (+0x26C), colonne (+0x270).
    let records = |count: i16, rank: i32, column: i32| {
        let mut block = vec![0u8; 0xCD4];
        block[0x290..0x292].copy_from_slice(&count.to_le_bytes());
        block[0x290 + 0x26C..0x290 + 0x270].copy_from_slice(&rank.to_le_bytes());
        block[0x290 + 0x270..0x290 + 0x274].copy_from_slice(&column.to_le_bytes());
        block
    };
    let title = |b: Vec<u8>| hadron_assets::player_title_message(rom, Some(&b));
    assert_eq!(title(records(9, 3, 2)), 0x2E, "moins de 10");
    assert_eq!(title(records(1050, 3, 2)), 0x30, "de 1000 à 1100");
    let cell = title(records(500, 3, 2));
    assert_ne!(cell, 0x2E);
    // Un rang hors de la table compte comme le rang 0 ; une colonne hors de 0 à 3, comme 1.
    assert_eq!(title(records(500, 99, 1)), title(records(500, 0, 7)));
    // Un compteur négatif, comparé sans signe, est très grand : la table.
    assert_eq!(title(records(-1, 3, 2)), cell);
    // Sans bloc E600 : compteur nul.
    assert_eq!(hadron_assets::player_title_message(rom, None), 0x2E);
}

/// Ce qui débloque Notes, lu dans la sauvegarde du relevé de la carte (le départ des films de
/// Notes) : le jour et les variables 0x38, 0x3B, 0x3C notés au départ de chaque séance (ligne
/// `L` du carnet, lue dans la mémoire du jeu) ; les objets ITM27 et ITM08 non possédés (le film
/// ne montre ni *Movies* ni *Mission Battle* débloqués).
#[test]
fn the_notes_progress_is_read_from_the_save() {
    let Some(rom) = rom() else { return };
    let Some(save) = crate::common::dumped_save() else {
        return;
    };
    let progress = hadron_assets::notes_progress(rom, &save);
    let path = crate::files::repo_root().join(crate::common::NOTES_LOGS[0]);
    let Ok(text) = std::fs::read_to_string(&path) else {
        eprintln!("{} absent : test ignoré.", path.display());
        return;
    };
    let (sessions, _) = crate::common::notes_sessions(&text);
    assert!(!sessions.is_empty());
    for session in &sessions {
        let [day, v38, v3b, v3c] = session.progress.expect("ligne L");
        let read = (
            i64::from(progress.day),
            i64::from(progress.var_38),
            i64::from(progress.var_3b),
            i64::from(progress.var_3c),
        );
        assert_eq!(read, (day, v38, v3b, v3c), "jour et variables");
    }
    assert!(!progress.itm27 && !progress.itm08, "objets non possédés");
    // Témoin : les objets possédés de cette partie (drapeaux 0x0F) se lisent possédés ; le
    // catalogue saute des numéros (ITM08 en ligne 7, ITM27 en ligne 24), d'où la recherche par
    // nom.
    let game = save.game.as_ref().expect("partie");
    for owned in ["ITM04", "ITM09", "ITM10", "ITM14", "ITM26"] {
        assert!(
            hadron_assets::item_owned(rom, game, owned),
            "{owned} possédé"
        );
    }
    assert!(
        !hadron_assets::item_owned(rom, game, "ITM07"),
        "ITM07 : pas au catalogue"
    );
}
