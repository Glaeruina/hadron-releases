//! Le juge du lecteur des scripts (EXP-071, 12.2 a ; l'ancienne 12.1 c) : la scène de `boyc`,
//! lue dans le vrai script (`day002`, la ville du parc, le jour de la sauvegarde du
//! développeur), doit tendre au directeur la même suite de commandes que la partition écrite à
//! la main en 11.4 (relevée dans les films d'EXP-070, recopiée ici en numéros), pour *Yes*,
//! *No* et les trois résultats du combat. Puis (12.2 b) la table des personnages : les
//! apparitions des événements du chargement, dans l'ordre, sont les 21 chibis du relevé de la
//! carte.
//!
//! Image : on fait lire au lecteur la vraie partition, et on note chaque note qu'il nous tend ;
//! la liste doit être celle qu'on avait recopiée à l'oreille.
//!
//! Sans ROM ni sauvegarde, le test l'annonce et s'arrête.

use std::sync::Arc;

use hadron_assets::{explo_map_chibis, game_var_at, load_script, spawn_order};
use hadron_sim::adventure::vm::{Stop, Vm, World};

use crate::files::{repo_root, rom};

/// Le jour de la sauvegarde du développeur (les variables 0x32 et 0x33 de `boyc` y sont posées
/// par `day002`, EXP-070).
const DAY: u32 = 2;
/// Le groupe de déclencheurs du combat libre de `boyc`.
const EVENT: &str = "event/eve_freebattle01";

/// Les variables de partie de la sauvegarde.
struct Vars([i32; 256]);

impl World for Vars {
    fn var(&mut self, n: i32) -> i32 {
        // Les variables calculées à chaque lecture (`AdvScriptResolveOperand`) : 0xE le nombre
        // de personnages de l'équipe (`AdvPartyCount`) : le héros seul, dans la ville du parc.
        if n == 0xE {
            self.0[0xE] = 1;
        }
        self.0[n as usize]
    }
    fn set_var(&mut self, n: i32, value: i32) {
        self.0[n as usize] = value;
    }
    fn draw(&mut self, _below: i32) -> i32 {
        panic!("tirage inattendu : la scène ne tire qu'avec une équipe de plus d'un personnage");
    }
    // La place de `boyc` (le personnage 7 du groupe) : lue par la bibliothèque, sans effet sur
    // la suite des commandes (seulement sur leurs opérandes).
    fn actor_cell(&mut self, _actor: i32) -> Option<(i32, i32)> {
        Some((0, 0))
    }
    fn money(&mut self) -> i32 {
        panic!("argent demandé dans la scène de boyc");
    }
}

/// Les variables de la sauvegarde du développeur ; `None` (et un message) sans fichier.
fn saved_vars() -> Option<Vars> {
    let path = repo_root().join("rom/cra-usa.sav");
    let Ok(bytes) = std::fs::read(&path) else {
        eprintln!("{} absent : test ignoré.", path.display());
        return None;
    };
    let game = hadron_formats::read_save(&bytes).ok()?.game?;
    let mut vars = [0; 256];
    for (n, v) in vars.iter_mut().enumerate() {
        let b = game.bytes(game_var_at(n), 4);
        *v = i32::from_le_bytes([b[0], b[1], b[2], b[3]]);
    }
    Some(Vars(vars))
}

/// Ce que le lecteur tend au directeur, du `TalkTrigger` de `boyc` à la fin : les numéros des
/// commandes (0x36 pour un `SetVarYield`). Le directeur factice répond `answer` à la question
/// et pose `result` dans la variable 0x72 au départ du combat.
fn played(code: Arc<[u8]>, start: u32, mut vars: Vars, answer: i32, result: i32) -> Vec<u8> {
    let mut vm = Vm::new(code, start);
    let mut out = Vec::new();
    loop {
        match vm.run(&mut vars) {
            Stop::Act(at) => {
                let code = vm.code_at(at);
                out.push(code);
                match code {
                    // `Choice` : la réponse dans la variable +4.
                    0x1D => vars.set_var(vm.word(at, 4), answer),
                    // `BattleStart` : le résultat du combat, posé par `GameFlowLoop`.
                    0x2D => vars.set_var(0x72, result),
                    _ => {}
                }
                vm.advance();
            }
            Stop::Yield => out.push(0x36),
            Stop::Ended => return out,
            other => panic!("arrêt inattendu : {other:?}"),
        }
    }
}

#[test]
fn boyc_plays_the_hand_written_score() {
    let (Some(rom), Some(vars)) = (rom(), saved_vars()) else {
        return;
    };
    let (path, script) = load_script(rom, DAY, "all_map000").expect("script");
    // Le premier `TalkTrigger` du groupe de l'événement (après son `Label`).
    let group = script
        .triggers
        .iter()
        .position(|t| t.label() == Some(EVENT))
        .expect("Label de l'événement");
    let start = script.triggers[group..]
        .iter()
        .find(|t| t.code == 3)
        .expect("TalkTrigger de boyc")
        .target;
    let code: Arc<[u8]> = Arc::from(script.code);
    // La partition à la main de 11.4, en numéros de commandes : la scène jusqu'au combat
    // (`SetVarYield` ×2, `SystemValueGet`, `ActorFace`, `Talk`, `Choice`, la marche du héros,
    // le cube, `SePlay`, `Wait`, `CinescoBars`, la réponse, `BattleStart`), la branche *No*.
    let scene = [
        0x36, 0x36, 0x37, 0x23, 0x1A, 0x1D, 0x26, 0x27, 0x27, 0x29, 0x2A, 0x23, 0x23, 0x20, 0x14,
        0x20, 0x20, 0x34, 0x20, 0x20, 0x2C, 0x0A, 0x1A, 0x2D,
    ];
    let no = [0x36, 0x36, 0x37, 0x23, 0x1A, 0x1D, 0x0A, 0x20, 0x64];
    assert_eq!(
        played(code.clone(), start, Vars(vars.0), 2, 0),
        no,
        "{path} : No"
    );
    // *Yes* (1) : la scène jusqu'au combat, puis le retour selon le résultat (0 *Quit*, 1
    // victoire, 2 défaite) : `Wait`, les deux poses, puis…
    let cube_off: &[u8] = &[0x20, 0x12];
    for result in 0..=2 {
        let after: Vec<u8> = match result {
            0 => [cube_off, &[0x20]].concat(),
            1 => [cube_off, &[0x1A, 0x20]].concat(),
            _ => [
                &[0x1A, 0x3B, 0x2C, 0x09, 0x2C][..],
                cube_off,
                &[0x20, 0x3B, 0x09],
            ]
            .concat(),
        };
        let yes = [&scene[..], &[0x2C, 0x20, 0x20], &after, &[0x64]].concat();
        let read = played(code.clone(), start, Vars(vars.0), 1, result);
        assert_eq!(read, yes, "{path} : Yes, résultat {result}");
    }
}

/// La table des personnages (`D + 0x1D0`) : les apparitions des événements du chargement
/// (priorités 3 à 0), dans l'ordre, nomment les 21 personnages du relevé de la ville du parc
/// (leur nom de chibi en minuscules), et donnent les numéros lus dans le code (0 → 0 le héros,
/// 7 → 20 `boyc`, 0x42 → 1 le cube).
#[test]
fn spawns_name_the_park_town_actors_in_order() {
    let (Some(rom), Some(vars)) = (rom(), saved_vars()) else {
        return;
    };
    let (path, script) = load_script(rom, DAY, "all_map000").expect("script");
    let order = spawn_order(&script, &vars.0);
    let names: Vec<String> = order.iter().map(|(_, n)| n.to_lowercase()).collect();
    let chibis: Vec<&str> = explo_map_chibis().collect();
    assert_eq!(names, chibis, "{path} : apparitions");
    let rank = |n: u8| order.iter().position(|(m, _)| *m == n);
    assert_eq!((rank(0), rank(7), rank(0x42)), (Some(0), Some(20), Some(1)));
    // Témoin : sans la variable 6 (le jour), les combats libres du jour ne s'ouvrent pas.
    let mut other = vars.0;
    other[6] = 0;
    assert_ne!(spawn_order(&script, &other).len(), order.len(), "témoin");
}
