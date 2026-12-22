//! *Polish Robo* d'un bout à l'autre dans une seule boucle du client (EXP-067, Garage, G5
//! partie e) : l'aiguilleur (`Adventure`) joue la carte, le Garage, l'établi (le rayon du
//! stylet par les modèles de touche, les frottements, la sortie), puis la carte, avec les
//! touches et le stylet que le jeu a lus ; chaque capture contre l'image du client qu'elle
//! montre, datée comme pour *Customize* ([`crate::garage_cus_flow`]). Les carnets du même film
//! (`garage_polish.keys`, sauvegarde du développeur) : la carte
//! (`traces/menus/garage/polish_map/map_film.log`, `map_film.lua`), le Garage, ses échanges de
//! tampons et ses captures (`traces/menus/garage/polish/`).
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use crate::garage_cus_flow::{FlowFilm, play};

const POLISH: FlowFilm = FlowFilm {
    map: "traces/menus/garage/polish_map/map_film.log",
    game: "traces/menus/garage/polish_map/save_game.bin",
    garage: "traces/menus/garage/polish/garage.log",
    sound: Some("garage_polish"),
    swaps: "traces/menus/garage/polish/garage.log",
    captures: "traces/menus/garage/polish",
};

/// Les mêmes gestes en miroir, en main gauche (*System*, *Lefty* : `garage_films.sh`, M6-c0).
const LEFT: FlowFilm = FlowFilm {
    map: "traces/menus/garage/polish_left/map_film.log",
    game: "traces/menus/garage/polish_left/save_game.bin",
    garage: "traces/menus/garage/polish_left/garage.log",
    sound: None,
    swaps: "traces/menus/garage/polish_left/garage.log",
    captures: "traces/menus/garage/polish_left",
};

/// Lents (10 000 images chacun) : dans la batterie complète (`--include-ignored`).
#[test]
#[ignore]
fn polishing_plays_in_one_loop() {
    check(&POLISH);
}

#[test]
#[ignore]
fn polishing_plays_left_handed() {
    check(&LEFT);
}

fn check(film: &FlowFilm) {
    let Some((same, differ, _, block, _)) = play(film) else {
        return;
    };
    eprintln!("{same} captures identiques, {} différentes", differ.len());
    assert!(same > 5000, "trop peu de captures comparées");
    // décision : les écarts connus de l'établi (`garage_polish_frames` : l'écriture en mémoire
    // vidéo au VBlank suivant, une image, non imitée) ; aucun autre n'est admis.
    assert!(differ.len() <= 11, "captures de Polish Robo différentes");
    // Revenu sur la carte : la saleté, les chiffons et l'usure écrits dans la partie en mémoire
    // sont ceux du jeu (`save_game_end.bin`).
    let end = std::fs::read(
        crate::files::repo_root()
            .join(film.game)
            .with_file_name("save_game_end.bin"),
    )
    .expect("partie de la fin");
    // L'état du directeur de la carte (le carnet vivant de la carte,
    // que le Garage n'écrit pas) mis à part.
    let state = 0x5344; // `hadron_assets` : `map_store::at::STATE`
    let wrong: Vec<usize> = (0..end.len().min(block.len()))
        .filter(|&k| !(state..state + 12).contains(&k) && end[k] != block[k])
        .collect();
    assert!(
        wrong.is_empty(),
        "la partie en mémoire à la fin : {:x?}",
        &wrong[..wrong.len().min(16)]
    );
}
