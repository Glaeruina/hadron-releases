//! La scène du PNJ de combat libre contre le jeu (EXP-070, 11.4) : les deux films de la ville
//! du parc (`npc_win.keys`, `npc_lose.keys`, depuis `explo-map.State`, le départ de
//! `map_walk.rs`) relevés par `npc_film.lua` (`traces/npc/win/`, `traces/npc/lose/`). Chaque
//! tour de la carte est rejoué par `hadron_sim::adventure` : la marche jusqu'à `boyc`, A, la
//! réplique, la question, *No* puis *Yes*, la marche du héros, le cube, la réponse, jusqu'au
//! départ du combat. Depuis 12.2 b (EXP-071), la scène est jouée depuis le vrai script du jour
//! de la sauvegarde (`load_program`).
//!
//! Image : le jeu a tenu son carnet pendant la scène ; on refait chaque tour et on vérifie chaque
//! ligne.
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use hadron_assets::{PARK_TOWN, game_day, game_vars, load_program};
use hadron_sim::adventure::Field;

use crate::files::{repo_root, rom};
use crate::map_walk::{Tour, anim_lines, pad_of, player_line, setup_with};

const LOSE: &str = "traces/npc/lose/map_film.log";
const WIN: &str = "traces/npc/win/map_film.log";
/// Le combat quitté par *Quit*, *Yes* (aucun combat), puis une seconde conversation.
const QUIT: &str = "traces/npc/quit/map_film.log";

/// Ce que nous montrons après un tour, comparé à la ligne du tour suivant ; l'écart en clair.
pub(crate) fn compare(field: &Field, now: &Tour, next: &Tour) -> Result<(), String> {
    let checks = [
        ("état", field.state == next.state),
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
        Some((what, _)) => {
            let anims = anim_lines(field);
            let chibi = anims
                .iter()
                .zip(&next.anims)
                .find(|(o, g)| o != g)
                .map(|(o, g)| format!("chibi nous {o:?} jeu {g:?}"))
                .unwrap_or_default();
            Err(format!(
                "après le tour de l'image {} (état {}) : {what} différent ; état nous {} jeu {} ; \
                 joueur nous {:?} jeu {:?} ; {chibi} ; manette nous {:?} jeu {:?}",
                now.image,
                now.state,
                field.state,
                next.state,
                player_line(&field.actors[field.player]),
                next.player,
                field.pad,
                pad_of(next),
            ))
        }
    }
}

/// Le retour du combat : l'état de la carte rangé puis repris (`AdvDirectorStateStore`,
/// `AdvDirectorInit`), le résultat dans sa variable (rien après *Quit*), le premier dessin
/// (`come_back`) ; le script reprend après `BattleStart`. Le
/// générateur a servi pendant le combat : il repart de l'état relevé au premier tour, remonté
/// du nombre de tirages du premier dessin (cherché : celui qui y ramène exactement).
pub(crate) fn come_back(field: &Field, next: &Tour, result: i32) -> Option<Field> {
    // L'entrée depuis le blanc : le niveau relevé de `fade_b` au premier tour, positif.
    let white = next.fades.get(5).is_some_and(|&l| l > 0);
    crate::common::map_return::come_back_to(
        field,
        (next.rand, next.keys, white, pad_of(next)),
        result,
    )
}

/// Un film rejoué : ses tours identiques, les combats demandés, les pièces données.
type Replayed = (usize, Vec<String>, Vec<(u32, String, i32)>);

/// Rejoue la carte, le départ vers le combat (un trou dans les images du carnet), puis le
/// retour (`come_back`, le résultat du combat : `result`, la variable 0x72) ; rend le nombre de
/// tours identiques, ou le premier écart.
fn replay(film: &str, result: i32, dirt: i32, witness: bool) -> Option<Result<Replayed, String>> {
    let (mut field, tours) = setup_with(film)?;
    let rom = rom()?;
    // Le script du jour de la sauvegarde du développeur, ses variables.
    let save = std::fs::read(repo_root().join("rom/cra-usa.sav")).ok()?;
    let game = hadron_formats::read_save(&save).ok()?.game?.to_bytes();
    let mut vars = game_vars(&game);
    if witness {
        // Témoin : le jour effacé, la `Condition` de `boyc` ne s'ouvre plus.
        vars[6] = 0;
    }
    let program = load_program(rom, game_day(&game), PARK_TOWN, &vars, "Player").expect("script");
    field.scene.program = Some(program);
    field.scene.vars = vars;
    field.scene.dirt = dirt;
    field.scene.token = 60;
    let mut battles = Vec::new();
    for (n, pair) in tours.windows(2).enumerate() {
        let (now, next) = (&pair[0], &pair[1]);
        // Un trou de plus de 100 images : le combat (un tour de chargement en dure une dizaine).
        if next.image - now.image > 100 {
            let Some(back) = come_back(&field, next, result) else {
                return Some(Err(format!("retour : générateur introuvable (tour {n})")));
            };
            field = back;
            if let Err(e) = compare(&field, now, next) {
                return Some(Err(format!("retour : {e} (tour {n})")));
            }
            continue;
        }
        // Un tour qui charge un écran (l'annonce d'une pièce, 12.2 d) fait avancer le compteur
        // d'images pendant son chargement : sa manette compte déjà la durée relevée au tour
        // suivant (un retard de la console, que le client n'imite pas).
        let frames = match next.tick {
            Some(t) if t > 4 => t,
            _ => now.since,
        };
        field.tour(next.keys, frames);
        // Les combats demandés par les scènes, dans l'ordre (l'adversaire de `BattleStart`).
        if let Some(b) = field.scene.script.as_ref().and_then(|s| s.battle.as_ref())
            && battles.last() != Some(&b.commander)
        {
            battles.push(b.commander.clone());
        }
        if let Err(e) = compare(&field, now, next) {
            return Some(Err(format!("{e} (tour {n})")));
        }
    }
    Some(Ok((tours.len() - 1, battles, field.scene.gifts.clone())))
}

#[test]
fn the_npc_scene_matches_the_game_tour_by_tour() {
    for (film, outcome) in [(LOSE, 2), (WIN, 1), (QUIT, 0)] {
        let Some(result) = replay(film, outcome, 1, false) else {
            eprintln!("ROM ou relevé {film} absent : test sauté");
            return;
        };
        match result {
            Ok((n, ..)) => eprintln!("{film} : {n} tours identiques (aller et retour)"),
            Err(e) => panic!("{film} : {e}"),
        }
    }
    let witness = replay(LOSE, 2, 1, true).expect("relevé");
    assert!(
        witness.is_err(),
        "témoin : sans le jour, la scène ne doit pas partir"
    );
}

/// 12.2 c (EXP-071) : les treize habitants de la ville du parc au jour 2, puis `girlb` et sa
/// commande `PartDirt` (pièces sales : `npc_talks.keys`).
const TALKS: &str = "traces/npc/talks/map_film.log";
/// `girlb`, toutes les pièces propres (`npc_clean.lua`) : *No*, puis *Yes* et la mise en scène
/// de son combat jusqu'à `BattleStart`.
const CLEAN: &str = "traces/npc/clean/map_film.log";

#[test]
fn the_town_talks_match_the_game_tour_by_tour() {
    // La saleté : celle de la sauvegarde (1) pour le premier film ; 0 pour le second
    // (`npc_clean.lua`). Le combat de `girlb` (`cmd119`, lu dans la variable 0x32) seulement dans
    // le second.
    for (film, dirt, fights) in [(TALKS, 1, &[][..]), (CLEAN, 0, &["cmd119"][..])] {
        let Some(result) = replay(film, 0, dirt, false) else {
            eprintln!("ROM ou relevé {film} absent : test sauté");
            return;
        };
        match result {
            Ok((n, battles, gifts)) => {
                assert!(gifts.is_empty(), "{film} : aucune pièce donnée");
                eprintln!("{film} : {n} tours identiques, combats {battles:?}");
                assert_eq!(battles, fights, "{film} : combats demandés");
            }
            Err(e) => panic!("{film} : {e}"),
        }
    }
    // Témoin : les pièces sales, `girlb` prend l'autre branche (une seule réplique, pas de
    // question).
    let witness = replay(CLEAN, 0, 1, false).expect("relevé");
    assert!(
        witness.is_err(),
        "témoin : pièces sales, le second film doit diverger"
    );
}

/// 12.2 d (EXP-071) : `girlb` propre, *Yes*, la victoire contre `cmd119` (Amy à 1 PV), le retour
/// et sa récompense (`PartGive` « ITM05 », l'état 0x24).
const REWARD: &str = "traces/npc/reward/map_film.log";

#[test]
fn girlb_reward_matches_the_game_tour_by_tour() {
    let Some(result) = replay(REWARD, 1, 0, false) else {
        eprintln!("ROM ou relevé {REWARD} absent : test sauté");
        return;
    };
    match result {
        Ok((n, battles, gifts)) => {
            eprintln!("{REWARD} : {n} tours identiques, combats {battles:?}, dons {gifts:?}");
            assert_eq!(battles, ["cmd119"], "le combat de girlb");
            // La récompense : un Super Cloth (`ITM05`, genre 0xE : les objets).
            assert_eq!(
                gifts,
                [(0xE, "ITM05".to_owned(), 1)],
                "la récompense de girlb"
            );
            // Rangée dans la partie : les tables des pièces possédées (`+0xE4` à `+0x1E5` :
            // pièces, objets, dioramas) comme le jeu les a laissées à la fin du film.
            let dir = repo_root().join("traces/npc/reward");
            let (Ok(mut block), Ok(end)) = (
                std::fs::read(dir.join("save_game.bin")),
                std::fs::read(dir.join("save_game_end.bin")),
            ) else {
                return;
            };
            let rom = rom().expect("ROM");
            for (genre, name, n) in &gifts {
                assert!(hadron_assets::give_part(rom, &mut block, *genre, name, *n));
            }
            assert_eq!(block[0x29..0x1E6], end[0x29..0x1E6], "pièces possédées");
            // Témoin : sans le don, les tables diffèrent.
            let before = std::fs::read(dir.join("save_game.bin")).expect("bloc");
            assert_ne!(before[0x29..0x1E6], end[0x29..0x1E6], "témoin");
        }
        Err(e) => panic!("{REWARD} : {e}"),
    }
}

/// Le barème des gains de la victoire contre Amy (12.2 d) : la classe de `cmd119` (4), et un
/// « PERFECT » donnent les 20,00 $ et 26 d'expérience que la partie a gagnés dans le relevé
/// (`GM` : 2 241 → 4 241, 49 → 75). Témoin : la classe de `boyc` (1) donne autre chose.
#[test]
fn girlb_battle_pays_like_the_game() {
    let Some(rom) = rom() else { return };
    let class = hadron_assets::commander_reward_class(rom, "cmd119").expect("fiche");
    assert_eq!(class, 4);
    let fight = hadron_sim::rewards::Fight {
        hp_1000: 1000,
        duration: 400,
        best_combo: 0,
        parts: 0,
        illegal: false,
    };
    let pay = |class| {
        let r = hadron_sim::rewards::victory(
            &hadron_assets::load_reward_tables(rom, class).expect("barème"),
            &fight,
        );
        (r.cash, r.exp)
    };
    assert_eq!(pay(class), (2000, 26));
    assert_ne!(pay(1), (2000, 26), "témoin");
}
