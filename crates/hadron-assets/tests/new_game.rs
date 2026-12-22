//! 12.4, jour 1, partie c1 (EXP-073) : le départ d'une partie neuve, après l'écran du nom.
//!
//! Le jeu passe au jour 1, tire v0xC et v0xD, joue les événements automatiques du script
//! `director` (qui mènent à la chambre, `ChangeMap`), puis monte la carte : tout cela pendant
//! `AdvDirectorInit` (images 2 044 à 2 104 du relevé). Notre `new_game_map`, parti du bloc d'une
//! partie neuve et du générateur relevé à l'entrée d'`AdvDirectorInit` (`rename_probe.lua`,
//! ligne `D`), doit donner les variables du premier tour (ligne `T` de la sonde) et la tête du
//! premier tour du carnet de la carte (`map_film.log` du relevé du jour 1 : état, héros,
//! caméra, générateur, chibis).
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use hadron_formats::Save;
use hadron_sim::Rand;

use crate::files::{rom, trace};
use crate::map_walk::{anim_lines, player_line, tours};

const PROBE: &str = "traces/story/day1/rename/out/rename_probe.log";
const FILM: &str = "traces/story/day1/releve/map_film.log";

#[test]
fn the_new_game_starts_day_one_like_the_game() {
    let Some(rom) = rom() else { return };
    let (Some(probe), Some(film)) = (trace(PROBE), trace(FILM)) else {
        eprintln!("relevés du départ du jour 1 absents : test ignoré.");
        return;
    };
    let field_of = |tag: &str| -> Vec<String> {
        let line = probe
            .lines()
            .find(|l| l.starts_with(tag))
            .unwrap_or_else(|| panic!("ligne {tag} de la sonde"));
        line.split(';').map(str::to_owned).collect()
    };
    let d = field_of("D;");
    let t = field_of("T;");
    let seed = u32::from_str_radix(&d[2], 16).expect("générateur");
    // Le premier tour du carnet de la carte : du premier `T;` au suivant.
    let first = film.find("\nT;").expect("premier tour") + 1;
    let second = film[first + 2..]
        .find("\nT;")
        .map_or(film.len(), |k| first + 2 + k + 1);
    let head = &tours(&film[first..second])[0];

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
    let start = hadron_assets::new_game_map(rom, &mut block, "Player", Rand::from_seed(seed))
        .expect("départ du jour 1");
    let field = &start.field;

    // Les variables 6, 7, 8, 9, 0xC, 0xD, 0x84 au premier tour.
    let vars = hadron_assets::game_vars(&block);
    let ours: Vec<String> = [6, 7, 8, 9, 0xC, 0xD, 0x84]
        .iter()
        .map(|&n| vars[n].to_string())
        .collect();
    assert_eq!(ours.join(","), t[6], "variables 6 à 9, 0xC, 0xD, 0x84");
    assert_eq!(hadron_assets::game_day(&block), 1, "le jour");

    assert_eq!(field.state, head.state, "état du directeur");
    assert_eq!(
        player_line(&field.actors[field.player]),
        head.player,
        "le héros"
    );
    assert_eq!((field.camera.x, field.camera.y), head.camera, "la caméra");
    assert_eq!(
        field.rand.state(),
        head.rand,
        "le générateur ({:08X} jeu {:08X})",
        field.rand.state(),
        head.rand
    );
    assert_eq!(anim_lines(field), head.anims, "les chibis");
}
