//! Des cas que le jeu sait traiter et que notre simulation laisse de côté, prouvés absents de
//! la ROM (M6-c0, étape 3). Chaque test parcourt **toutes** les fiches ; s'il échoue, le cas
//! existe et il faut l'écrire. Sans ROM : tests ignorés.

use hadron_assets::{
    approach, load_ai_profile, load_stage, map_table, return_warp, sheet_names, stage_names,
};

use crate::files::rom;

/// Le mode de visée des bombes de l'IA va de 0 à 4 dans les 323 fiches `commander` : la
/// direction non initialisée d'un autre mode (`hadron_sim::ai::weapons`) n'arrive jamais
/// `[CRA][CONFIRMÉ, ce test]`.
#[test]
fn every_bomb_aim_mode_is_known() {
    let Some(rom) = rom() else { return };
    let names = sheet_names(rom, "commander");
    assert_eq!(names.len(), 323, "fiches commander");
    for name in &names {
        let profile = load_ai_profile(rom, name).expect(name);
        assert!(
            (0..=4).contains(&profile.bomb.aim_mode),
            "{name} : mode {}",
            profile.bomb.aim_mode
        );
    }
}

/// Aucune case de la partition du décor ne tombe au premier tour du combat (compteur 1, soit
/// `0x1000`), le seul où le jeu compare et pas nous (`hadron_sim::arena`) ; la plus petite est
/// 117 images `[CRA][CONFIRMÉ, ce test]`.
#[test]
fn no_decor_cue_falls_on_the_first_tour() {
    let Some(rom) = rom() else { return };
    let mut smallest = i32::MAX;
    for name in stage_names(rom) {
        let stage = load_stage(rom, &name).expect(&name);
        let cues = stage.decor_cues;
        for &cue in cues.starts.iter().chain(&cues.stops).filter(|&&c| c > 0) {
            assert!(cue > 0x1000, "{name} : case {cue:#x}");
            smallest = smallest.min(cue);
        }
    }
    assert_eq!(smallest >> 12, 117, "la plus petite case");
}

/// Chaque arrivée d'une carte a un passage de la même carte à moins de 100 cases (Manhattan,
/// `MapTableFindNearestWarp`) : l'adresse nulle que lirait le jeu sinon n'est jamais lue
/// (`hadron_sim::adventure::scene_play`) `[CRA][CONFIRMÉ, ce test]`.
#[test]
fn every_arrival_has_a_warp_nearby() {
    let Some(rom) = rom() else { return };
    let table = map_table(rom).expect("table des cartes");
    let mut arrivals = 0;
    for (id, map) in table.iter().enumerate() {
        for k in 0..map.warps.len() {
            let Some((s, j)) = return_warp(&table, id, k) else {
                continue;
            };
            let a = approach(&table[s].warps[j]);
            let nearest = map
                .warps
                .iter()
                .map(|w| (w.y() - a.y).abs() + (w.x() - a.x).abs())
                .min();
            assert!(
                nearest.is_some_and(|d| d < 100),
                "carte {id}, passage {k} : {nearest:?}"
            );
            arrivals += 1;
        }
    }
    assert!(arrivals > 100, "{arrivals} arrivées seulement");
}

/// Les balises (`1A`, longueur, groupe, code sur deux octets) des messages du fichier `path`, aux
/// rangs `only` (tous si vide).
fn tags(rom: &hadron_rom::Rom, path: &str, only: &[usize]) -> Vec<(usize, [u8; 3])> {
    let bytes = hadron_assets::plain_file(rom, path).expect(path);
    let mut out = Vec::new();
    for (n, m) in hadron_formats::read_messages(&bytes)
        .expect(path)
        .iter()
        .enumerate()
        .filter(|(n, _)| only.is_empty() || only.contains(n))
    {
        let mut k = 0;
        while k < m.raw.len() && m.raw[k] != 0 {
            if m.raw[k] != 0x1A {
                k += 1;
                continue;
            }
            out.push((n, [m.raw[k + 2], m.raw[k + 3], m.raw[k + 4]]));
            k += usize::from(m.raw[k + 1]).max(2);
        }
    }
    out
}

/// Les messages que développe `expand_message_codes` (noms de pièces, générique, les messages
/// de `msg_system` que montre l'arcade) n'ont que des balises qu'elle dessine : les icônes 0, 2
/// et 0x47 du groupe 0. Et ceux de `msg/advice.cbmg` (Notes) n'ont que le texte-argument
/// `(1, 0x13)` `[CRA][CONFIRMÉ, ce test]`.
#[test]
fn every_expanded_message_has_only_drawn_tags() {
    let Some(rom) = rom() else { return };
    let names = tags(rom, hadron_assets::PARTS_NAME_FILE, &[]);
    assert_eq!(names.len(), 63, "balises des noms de pièces");
    for (n, tag) in names {
        assert!(matches!(tag, [0, 0, 0 | 2 | 0x47]), "nom {n} : {tag:02X?}");
    }
    assert_eq!(tags(rom, "msg/msg_credit.cbmg", &[]), []);
    // Les rangs que lit `arcade_scene` (`ArcadeArtSet::message`).
    let arcade = [0, 2, 4, 6, 7, 0x138, 0x139];
    assert_eq!(tags(rom, "msg/msg_system.cbmg", &arcade), []);
    let advice = tags(rom, "msg/advice.cbmg", &[]);
    assert_eq!(advice.len(), 5, "balises de Notes");
    assert!(
        advice.iter().all(|(_, t)| *t == [1, 0, 0x13]),
        "{advice:02X?}"
    );
}

/// Aucune touche vide dans les trois onglets du clavier du nom (USA) : la recherche d'une
/// touche pleine (`skip_empty`, `0x020F3230`) ne part jamais `[CRA][CONFIRMÉ, ce test]`.
#[test]
fn the_name_keyboard_has_no_empty_key() {
    let Some(rom) = rom() else { return };
    let tables = hadron_assets::rename_tables(rom).expect("touches du clavier");
    for (tab, rows) in tables.keys.iter().enumerate() {
        for (row, keys) in rows.iter().enumerate() {
            for (col, &key) in keys.iter().enumerate() {
                assert_ne!(key, 0, "onglet {tab}, ligne {row}, colonne {col}");
            }
        }
    }
}

/// Chaque `Bgm` (0x33) de chaque script nomme « STOP », « CURRENT » ou une musique de la table
/// (`ScriptBgmNameToSeq`) de n° positif : le cas « nom inconnu » (−1, que le jeu joue après
/// `SoundSetLoad(2)`) n'arrive jamais (`hadron_sim::adventure::scene_play`)
/// `[CRA][CONFIRMÉ, ce test]`.
#[test]
fn every_script_music_is_known() {
    let Some(rom) = rom() else { return };
    let mut seen = std::collections::BTreeMap::<String, usize>::new();
    for (path, script) in hadron_assets::all_scripts(rom).expect("scripts") {
        for command in script.commands() {
            let command = command.expect(&path);
            if command.code != 0x33 {
                continue;
            }
            let raw = &command.bytes[8..];
            let end = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
            let name = String::from_utf8_lossy(&raw[..end]).into_owned();
            assert!(
                matches!(name.as_str(), "STOP" | "CURRENT")
                    || hadron_sim::adventure::director::bgm_seq(&name) >= 0,
                "{path} @{:#x} : « {name} »",
                command.at
            );
            *seen.entry(name).or_default() += 1;
        }
    }
    println!("{seen:?}");
    assert!(seen.len() > 10, "{} noms seulement", seen.len());
}

/// Les 17 `ActorRouteTurn` (0x28) de genre 7 (« vers un personnage ») visent un n° écrit en
/// clair que le même script fait apparaître (`ActorSpawn`, 0x0F et 0x10) : la cible 0xFF, que
/// le jeu suivrait hors du tableau des personnages (`0x0213EFC8`), n'arrive pas
/// (`hadron_sim::adventure::scene_play`) `[CRA][CONFIRMÉ, ce test]`.
#[test]
fn every_turn_toward_an_actor_names_a_spawned_one() {
    let Some(rom) = rom() else { return };
    let mut turns = 0;
    for (path, script) in hadron_assets::all_scripts(rom).expect("scripts") {
        let commands: Vec<_> = script.commands().map(|c| c.expect(&path)).collect();
        let spawned: std::collections::BTreeSet<u8> = commands
            .iter()
            .filter(|c| matches!(c.code, 0x0F | 0x10))
            .map(|c| c.bytes[2])
            .collect();
        for c in commands
            .iter()
            .filter(|c| c.code == 0x28 && c.bytes[3] == 7)
        {
            turns += 1;
            assert!(
                spawned.contains(&c.bytes[5]),
                "{path} @{:#x} : {:02X?}",
                c.at,
                c.bytes
            );
        }
    }
    assert_eq!(turns, 17, "tournés vers un personnage");
}

/// Chaque arène a des repères : le relevé de l'IA, fait avant chaque pensée, en trouve donc un
/// plus proche (sauf s'ils étaient tous bloqués à la fois), et le choix d'un repère sans repère
/// proche (`hadron_sim::ai::navigation`, le jeu lirait hors des tableaux) n'arrive pas
/// `[CRA][CONFIRMÉ, ce test]`.
#[test]
fn every_arena_has_waypoints() {
    let Some(rom) = rom() else { return };
    let mut fewest = usize::MAX;
    for name in stage_names(rom) {
        let stage = load_stage(rom, &name).expect(&name);
        // Sans monde des collisions, pas de combat (les fiches d'essai).
        let Some(collision) = &stage.collision else {
            println!("{name} : sans collisions");
            continue;
        };
        let waypoints =
            hadron_assets::load_waypoints(rom, &name, &stage.model, collision).expect(&name);
        assert!(!waypoints.is_empty(), "{name} : aucun repère");
        fewest = fewest.min(waypoints.len());
    }
    println!("le moins de repères : {fewest}");
}

/// La réserve des numéros de polygone du Garage (62 casiers, `PolyIdPoolAssignModel`) ne se
/// remplit jamais : au plus un décor et cinq pièces y sont montés à la fois (le montage démonte
/// d'abord), et la somme des plus grands nombres de matériaux de chaque famille y tient. Le cas
/// « réserve pleine » de `hadron_client::poly_ids` n'arrive donc pas `[CRA][CONFIRMÉ, ce test]`.
#[test]
fn the_garage_never_fills_the_polygon_numbers() {
    let Some(rom) = rom() else { return };
    let materials = |path: &str| {
        let bytes = hadron_assets::plain_file(rom, path).expect(path);
        let models = hadron_formats::read_models(&bytes).expect(path);
        models.first().map_or(0, |m| m.materials.len())
    };
    let mut total = 0;
    for family in [
        "body_parts",
        "gun_parts",
        "bomb_parts",
        "pod_parts",
        "leg_parts",
    ] {
        let prefix = format!("model_hi/{family}/");
        let most = rom
            .files()
            .filter(|f| f.path.starts_with(&prefix) && f.path.ends_with(".nsbmdlz"))
            .map(|f| materials(f.path))
            .max()
            .expect(family);
        println!("{family} : {most}");
        total += most;
    }
    let floor = rom
        .files()
        .filter(|f| f.path.starts_with("diorama/") && f.path.ends_with(".lz"))
        .filter_map(|f| {
            let path = format!("{}/dio.nsbmd", f.path);
            hadron_assets::plain_file(rom, &path)
                .ok()
                .map(|_| materials(&path))
        })
        .max()
        .expect("dioramas");
    println!("décor : {floor}");
    total += floor;
    assert!(total <= 62, "{total} matériaux au plus");
}

/// Les formes que les scripts emploient, là où le directeur n'a écrit que celles-là ; chaque
/// règle tient sur les 2 262 scripts `[CRA][CONFIRMÉ, ce test]` :
/// - `PalFade` (0x3C) : les groupes 0 et 2 seulement (`pal_fade`, `map_scene::repaint`) ;
/// - `BgScrollPreset` (0x3F) : le groupe 1 et le préréglage 11 seulement (`bg_scroll`) ;
/// - `SystemValueGet` (0x37) : jamais les n° 0x14 ni 0x33 (`system_values`) ;
/// - `PartDirt` mode 1 (0x39) : « ALL », niveau 0 ou 1 en clair ;
/// - `MapCellObjSet` (0x1F) : genres 0 à 5, et 1 et 5 sans page de saut (−1 en clair) (`doors`).
#[test]
fn every_script_command_form_is_one_we_play() {
    let Some(rom) = rom() else { return };
    let mut counts = std::collections::BTreeMap::<u8, usize>::new();
    for (path, script) in hadron_assets::all_scripts(rom).expect("scripts") {
        for c in script.commands() {
            let c = c.expect(&path);
            let b = c.bytes;
            let word = |at: usize| i32::from_le_bytes(b[at..at + 4].try_into().expect("4"));
            let ok = match c.code {
                0x3C => matches!(b[2], 0 | 2),
                0x3F => (b[2], b[3]) == (1, 0x0B),
                0x37 => !matches!(u16::from_le_bytes([b[2], b[3]]), 0x14 | 0x33),
                0x39 if b[2] == 1 => {
                    &b[4..8] == b"ALL\0" && b[0xF] == 0 && (0..=1).contains(&word(0x10))
                }
                0x1F => b[2] <= 5 && (!matches!(b[2], 1 | 5) || (b[6] == 0 && word(0xC) == -1)),
                _ => continue,
            };
            assert!(ok, "{path} @{:#x} : {b:02X?}", c.at);
            *counts.entry(c.code).or_default() += 1;
        }
    }
    println!("{counts:X?}");
    assert_eq!(
        counts.len(),
        5,
        "les cinq commandes employées : {counts:X?}"
    );
}
