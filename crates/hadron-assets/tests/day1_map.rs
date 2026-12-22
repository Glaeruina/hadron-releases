//! 12.4, jour 1, partie c2 (EXP-073) : la carte du jour 1 rejouée contre le jeu, tour par tour.
//!
//! Départ : celui de c1 (`new_game_map`, le générateur relevé à l'entrée d'`AdvDirectorInit`).
//! Puis chaque tour du carnet de la carte du relevé du jour 1 (`map_film.log`) est rejoué avec
//! les touches que le jeu a lues ; après chaque tour, l'état, la manette, le joueur, la caméra,
//! le générateur et les chibis sont comparés à la tête du tour suivant. Un trou dans les images
//! (un combat, un film) : la carte rangée puis reprise (`come_back`).
//!
//! Image : le jeu a tenu son carnet pendant tout le jour 1 ; on refait chaque tour.
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use hadron_formats::Save;
use hadron_sim::Rand;

use crate::common::items_view::{keys_at, read_keys};
use crate::files::{rom, trace};
use crate::map_walk::tours;
use crate::npc_scene::{come_back, compare};

const PROBE: &str = "traces/story/day1/rename/out/rename_probe.log";
const FILM: &str = "traces/story/day1/releve/map_film.log";
const SCRIPT: &str = "traces/story/day1/releve/story_film.log";
/// Le film des touches, image par image (pour les lectures de la manette du pas 6).
const KEYS: &str = "traces/story/day1.keys";

/// Rejoue le jour 1, le générateur décalé de `shift` au tour 100 (0 : aucun ; le retour du
/// rêve, au premier tour, recale le générateur sur le relevé, d'où ce tour-là) : les
/// tours identiques d'affilée, le nombre de tours, le premier écart. `None` sans ROM ni relevé.
fn replay(shift: u32) -> Option<(usize, usize, Option<String>)> {
    let rom = rom()?;
    let (Some(probe), Some(film), Some(script), Some(keys)) =
        (trace(PROBE), trace(FILM), trace(SCRIPT), trace(KEYS))
    else {
        eprintln!("relevés du jour 1 absents : test ignoré.");
        return None;
    };
    let d: Vec<&str> = probe
        .lines()
        .find(|l| l.starts_with("D;"))
        .expect("ligne D de la sonde")
        .split(';')
        .collect();
    let seed = u32::from_str_radix(d[2], 16).expect("générateur");
    let save = hadron_assets::complete_save(
        rom,
        Save {
            system: None,
            game: None,
            records: None,
            broken: false,
        },
    )
    .expect("partie neuve");
    let mut block = save.game.expect("bloc de partie").to_bytes();
    let mut field = hadron_assets::new_game_map(rom, &mut block, "Player", Rand::from_seed(seed))
        .expect("départ du jour 1")
        .field;

    // Les commandes passées au directeur à chaque image (`SC`), hors déclencheurs (0 à 4).
    let mut commands: std::collections::HashMap<i64, Vec<String>> = Default::default();
    for l in script.lines() {
        let f: Vec<&str> = l.split(';').collect();
        if f[0] == "SC" && f[2].parse::<u8>().expect("code") > 4 {
            commands
                .entry(f[1].parse().expect("image"))
                .or_default()
                .push(f[3].to_owned());
        }
    }
    let keys = read_keys(&keys);
    let ts = tours(&film[film.find("\nT;").expect("premier tour") + 1..]);
    let mut same = 0;
    let mut error = None;
    let table = hadron_assets::map_table(rom).expect("table des cartes");
    let mut n = 0;
    while n + 1 < ts.len() {
        let (now, next) = (&ts[n], &ts[n + 1]);
        if shift != 0 && n == 100 {
            field.rand = Rand::from_seed(field.rand.state().wrapping_add(shift));
        }
        // Le changement de carte : les pas 0 à 5 ne font que lire la manette ; le pas 6 monte
        // la carte, puis finit son tour (comme `map_visit.rs`).
        if field.loading().is_some()
            || field.loading_named().is_some()
            || field.loading_day().is_some()
        {
            for j in n..(n + 6).min(ts.len() - 1) {
                field
                    .pad
                    .read(ts[j + 1].keys, ts[j].tick.unwrap_or(ts[j].since));
                same += 1;
            }
            n += 6;
            if n + 1 >= ts.len() {
                break;
            }
            hadron_assets::pass_to_map(rom, &table, &block, "Player", &mut field).expect("passage");
            // Le pas 6 attend l'horloge (`FrameEnd(1)` en boucle jusqu'à 480 000) : une lecture
            // de la manette de plus, avec les touches de l'image d'avant la fin du tour (un
            // retard de la console, que le client n'imite pas).
            let next = &ts[n + 1];
            field.pad.read(keys_at(&keys, next.image - 1).0, 1);
            continue;
        }
        // Le compteur d'images du jeu (`FramesSinceLastTick`), plutôt que l'écart des images :
        // après un trou, l'écart compte le combat.
        let frames = next.tick.unwrap_or(now.since);
        // L'annonce d'une pièce qui charge sa fiche (un tour long) lit la manette pendant le
        // chargement : une lecture de plus, avec les touches du début du chargement (deux
        // images après le début du tour ; un retard de la console, que le client n'imite pas).
        if now.state == 0x24 && (5..=100).contains(&(next.image - now.image)) {
            field.pad.read(keys_at(&keys, now.image + 2).0, 1);
        }
        let stopped = field.tour(next.keys, frames);
        // Les commandes des images du tour (un tour lent en couvre plus de deux ; un trou, un
        // combat ou un film : seulement les deux premières).
        let end = if next.image - now.image > 100 {
            now.image + 2
        } else {
            next.image
        };
        let game: Vec<&str> = (now.image..end)
            .filter_map(|i| commands.get(&i))
            .flatten()
            .map(String::as_str)
            .collect();
        let codes: Vec<u8> = game
            .iter()
            .map(|c| u8::from_str_radix(&c[..2], 16).expect("code"))
            .collect();
        if field.scene.played != codes {
            error = Some(format!(
                "commandes du tour de l'image {} (tour {n}) : nous {:02X?}, jeu {game:?}",
                now.image, field.scene.played
            ));
            break;
        }
        // Un trou de plus de 100 images : un combat ou un film ; ce tour-là arrête la carte.
        if next.image - now.image > 100 {
            if !stopped {
                error = Some(format!(
                    "tour {n} (image {}) : la carte ne s'arrête pas",
                    now.image
                ));
                break;
            }
            // Le résultat posé au retour (`GameFlowLoop`) : rien pour un film ; 0 pour le rêve
            // (la boucle n° 2 n'en rend pas) ; 1 pour les combats du jour, tous gagnés
            // (`day1_fights`) `[CRA][CONFIRMÉ EXP-073]` (la variable 0x72 des photos).
            let result = match field.scene.script.as_ref().and_then(|s| s.battle.as_ref()) {
                Some(b) if b.rules != hadron_assets::DREAM_RULES => 1,
                _ => 0,
            };
            let back = come_back(&field, next, result);
            let Some(back) = back else {
                error = Some(format!(
                    "retour (tour {n}, image {}) : générateur introuvable",
                    next.image
                ));
                break;
            };
            field = back;
        }
        if let Err(e) = compare(&field, now, next) {
            error = Some(format!("{e} (tour {n})"));
            break;
        }
        same += 1;
        n += 1;
    }
    Some((same, ts.len() - 1, error))
}

#[test]
fn day_one_map_matches_the_game_tour_by_tour() {
    let Some((same, total, error)) = replay(0) else {
        return;
    };
    eprintln!("jour 1 : {same} tours identiques sur {total}");
    assert!(
        error.is_none(),
        "premier écart : {}",
        error.unwrap_or_default()
    );
    assert_eq!(same, total);
}

/// Témoin : le générateur décalé d'un cran au tour 100, le jour s'écarte vite du jeu (le juge
/// voit bien le hasard).
#[test]
fn a_shifted_generator_breaks_day_one() {
    let Some((same, _, error)) = replay(1) else {
        return;
    };
    assert!(
        error.is_some() && same < 1000,
        "témoin : {same} tours identiques"
    );
}
