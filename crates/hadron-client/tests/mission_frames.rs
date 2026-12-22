//! 12.5, M4 (EXP-073) : les combats de mission dessinés contre les captures du jeu.
//!
//! Relevé : `teleport_fight.sh` (`traces/teleport/mis_*/fight/`) : le carnet du combat
//! (`garage.log`), l'écran d'avant-combat (`npc_film.log`), les touches (`screens.log`) et une
//! capture par image ; la graine d'après le combat par `teleport_seed.sh`
//! (`traces/teleport/mis_*/seed/`).
//!
//! Image : comme les combats du jour 1 (`day1_fight_frames`), la cassette de la mission est
//! rejouée dans la séance de combat du client, réglée en mission (le match en mode 4, le
//! verdict sous conditions, le panneau de fin aux deux grands mots, le menu de pause à trois
//! lignes) ; chaque capture du jeu est comparée à l'image que nous montrions à ce moment-là.
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use crate::day1_fight_frames::{Help, LOAD_DMA, StoryFight, judge, replay};

/// Une plage de captures encore fausses (première, dernière, raison).
type Known = (i64, i64, &'static str);

/// Un relevé : son nom, sa mission (dossier, groupe et rang depuis 0 dans la table des sujets,
/// aide du relevé), ses restes connus.
pub(crate) struct Released {
    pub(crate) name: &'static str,
    pub(crate) fight: StoryFight,
    pub(crate) known: &'static [Known],
}

const fn released(
    name: &'static str,
    dir: &'static str,
    (group, rank): (i32, i32),
    help: Help,
    known: &'static [Known],
) -> Released {
    Released {
        name,
        fight: StoryFight {
            dir,
            commander: "",
            rules: "",
            help,
            mission: Some((group, rank)),
        },
        known,
    }
}

/// `sub_time60` (groupe 3), `sub_gun002` (groupe 1), `sub_combo001` (groupe 4).
const TIME: (i32, i32) = (3, 0);
const GUN: (i32, i32) = (1, 0);
const COMBO: (i32, i32) = (4, 0);
/// `sub_perfect` (groupe 3, la dernière) : nos PV à 1.
const PERFECT: (i32, i32) = (3, 15);

/// Les relevés : les sept de M1 et M3, les quatre de M4, celui de M5, *Perfect*, les réglages de
/// *System* et les fiches de l'adversaire (M6-c0).
pub(crate) const RELEASES: [Released; 15] = [
    // Gagnée, le panneau sauté par A.
    released(
        "mis_time",
        "traces/teleport/mis_time/fight/",
        TIME,
        Help::FoeOneHp,
        &[],
    ),
    // Les fiches de l'adversaire (page *Enemy*) : le gun, la bombe, le pod, les jambes.
    released(
        "enemy_sheets",
        "traces/teleport/enemy_sheets/fight/",
        TIME,
        Help::FoeOneHp,
        &[],
    ),
    // Quittée par le menu de pause, avec les réglages de *System* : les touches en TYPE-B, la
    // caméra REAR ; Select deux fois.
    released(
        "mis_options",
        "traces/teleport/mis_options/fight/",
        TIME,
        Help::FoeOneHp,
        &[],
    ),
    // Gagnée avec le pistolet imposé.
    released(
        "mis_gun",
        "traces/teleport/mis_gun/fight/",
        GUN,
        Help::FoeOneHp,
        &[(2749, 2749, LOAD_DMA)],
    ),
    // Gagnée : le combo de 180 fait, puis l'adversaire à 1 PV.
    released(
        "mis_combo",
        "traces/teleport/mis_combo/fight/",
        COMBO,
        Help::FoeOneHpAfterCombo(180),
        &[],
    ),
    // KO sans combo : notre Robo debout, « DEFEAT », « MISSION FAILED ».
    released(
        "mis_combo_failed",
        "traces/teleport/mis_combo_failed/fight/",
        COMBO,
        Help::FoeOneHp,
        &[],
    ),
    // Notre KO, le panneau sauté par A, *TRY AGAIN? Yes*.
    released(
        "mis_time_lost",
        "traces/teleport/mis_time_lost/fight/",
        TIME,
        Help::OursOneHp,
        &[],
    ),
    // Le temps écoulé (nos PV gardés) : « TIME UP », notre Robo debout, « MISSION FAILED ».
    released(
        "mis_time_up",
        "traces/teleport/mis_time_up/fight/",
        TIME,
        Help::KeepOurs,
        &[],
    ),
    // Notre KO, rien de sauté, puis B à *TRY AGAIN?* (No).
    released(
        "mis_time_no",
        "traces/teleport/mis_time_no/fight/",
        TIME,
        Help::OursOneHp,
        &[],
    ),
    // Gagnée après le menu de pause : *View Objective?*, B, *Quit* et sa confirmation, B.
    released(
        "mis_pause",
        "traces/teleport/mis_pause/fight/",
        TIME,
        Help::FoeOneHp,
        &[],
    ),
    // L'écran d'avant-combat laissé ouvert : *Garage* (la liste du pistolet), *Enemy*, *Battle*.
    released(
        "mis_ready",
        "traces/teleport/mis_ready/fight/",
        GUN,
        Help::FoeOneHp,
        &[(4745, 4745, LOAD_DMA)],
    ),
    // Gagnée, le panneau de fin laissé partir seul (aucune touche avant sa fin).
    released(
        "mis_time_slow",
        "traces/teleport/mis_time_slow/fight/",
        TIME,
        Help::FoeOneHp,
        &[],
    ),
    // Notre KO, le panneau de fin laissé se dérouler jusqu'à *TRY AGAIN?*.
    released(
        "mis_time_lost_slow",
        "traces/teleport/mis_time_lost_slow/fight/",
        TIME,
        Help::OursOneHp,
        &[],
    ),
    // M5 : le Garage d'avant-combat, la liste du pistolet parcourue dans ses douze onglets (les
    // pistolets interdits montrés « ??? », A sans effet), puis *Battle*.
    released(
        "mis_garage",
        "traces/teleport/mis_garage/fight/",
        GUN,
        Help::FoeOneHp,
        &[(6142, 6142, LOAD_DMA)],
    ),
    // M6-c0 : *Perfect*, perdue au premier coup (1 PV au départ) ; la jauge de Fusion montrée
    // éteinte (débloquée, interdite aux missions).
    released(
        "mis_perfect",
        "traces/teleport/mis_perfect/fight/",
        PERFECT,
        Help::FoeOneHp,
        &[],
    ),
];

/// Diagnostic : le compte d'une mission (`HADRON_MISSION=mis_time`), sans rien exiger.
#[test]
#[ignore = "diagnostic du dessin des missions"]
fn a_mission_diagnostic() {
    if let Ok(name) = std::env::var("HADRON_MISSION") {
        let r = RELEASES
            .iter()
            .find(|r| r.name == name)
            .expect("mission inconnue");
        replay(&r.fight, 0, None);
    }
}

/// Les missions relevées, de la page *Enemy* d'entrée à la sortie de la scène de fin :
/// chaque capture identique à notre dessin, hors des restes nommés.
#[test]
#[ignore = "lent (≈ 1 min) : --include-ignored à la clôture d'une étape"]
fn the_missions_look_like_the_game() {
    crate::par::films(RELEASES.len(), |k| {
        let r = &RELEASES[k];
        judge(&r.fight, 0, r.known);
        Some((0, Vec::<()>::new(), 0))
    });
}

/// Témoin : la mission décalée d'une image ne ressemble plus au jeu (le juge voit bien les
/// images).
#[test]
#[ignore = "lent (≈ 15 s) : --include-ignored à la clôture d'une étape"]
#[should_panic(expected = "images différentes")]
fn a_one_frame_shift_breaks_a_mission() {
    if replay(&RELEASES[0].fight, 0, None).is_none() {
        panic!("images différentes (ROM ou relevé absents : témoin sans objet)");
    }
    judge(&RELEASES[0].fight, 1, &[]);
}
