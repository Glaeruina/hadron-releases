//! Le film de *Load / Save Garage Data* d'un bout à l'autre dans une seule boucle du client
//! (EXP-067, Garage, G4 partie e) : l'aiguilleur (`Adventure`) joue la carte, le Garage (ses
//! listes de tiroirs, la question de *Load*, le clavier de *Save*), puis la carte, avec les
//! touches que le jeu a lues ; chaque capture contre l'image du client qu'elle montre, datée
//! comme pour *Customize* ([`crate::garage_cus_flow`]). Les carnets du même film
//! (`garage_data.keys`, sauvegarde du développeur) : la carte
//! (`traces/menus/garage/data_map/map_film.log`, `map_film.lua`), le Garage, ses échanges de
//! tampons 3D et ses captures (`traces/menus/garage/data/`).
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use crate::garage_cus_flow::{FlowFilm, play};

const DATA: FlowFilm = FlowFilm {
    map: "traces/menus/garage/data_map/map_film.log",
    game: "traces/menus/garage/data_map/save_game.bin",
    garage: "traces/menus/garage/data/garage.log",
    sound: Some("garage_data"),
    swaps: "traces/menus/garage/data/garage.log",
    captures: "traces/menus/garage/data",
};

#[test]
#[ignore = "lent (≈ 103 s dans la batterie complète, le juge et son témoin) : --include-ignored à la clôture d'une étape"]
fn load_and_save_play_in_one_loop() {
    let Some((same, differ, _, block, seconds_differ)) = play(&DATA) else {
        return;
    };
    assert!(same > 5000, "trop peu de captures comparées");
    assert!(differ.is_empty(), "captures de Load / Save différentes");
    // Le témoin, dans le même passage : la seconde image d'un tour montrée à la place de la
    // première.
    eprintln!("témoin, secondes images : {seconds_differ} captures différentes");
    assert!(seconds_differ > 500, "le témoin passe");
    // Revenu sur la carte : les fiches d'équipement et les noms des tiroirs de la partie en
    // mémoire sont ceux du jeu (`save_game_end.bin`, relu à la fin du film de la carte).
    let end = std::fs::read(
        crate::files::repo_root().join("traces/menus/garage/data_map/save_game_end.bin"),
    )
    .expect("partie de la fin");
    let span = |b: &[u8]| {
        [
            b[0xB28..0xB28 + 9 * 0x3D0].to_vec(),
            b[0x2D78..0x2D78 + 200].to_vec(),
        ]
    };
    assert_eq!(span(&block), span(&end), "la partie en mémoire à la fin");
}

/// Un tiroir rangé et renommé, écrit dans la partie (`store_garage`) : le Garage relu d'après
/// cette partie (`GarageAssets::reload`, sa prochaine ouverture) le retrouve, et le Robo porté.
#[test]
fn a_stored_drawer_survives_the_next_opening() {
    let (Some(shared), Some(save)) = (
        crate::files::shared_rom(),
        crate::assets_common::dumped_save(),
    ) else {
        return;
    };
    let mut assets =
        hadron_client::garage_scene::GarageAssets::load(&shared, &save).expect("Garage");
    let mut parts = assets.parts.clone();
    // Le Robo porté rangé dans le tiroir 3, renommé, puis un autre corps posé.
    parts.drawers[2] = parts.equipped;
    parts.stored[2] = true;
    parts.drawer_names[2] = b"Hadron".to_vec();
    // Une autre pièce possédée, du premier genre qui en a une.
    let (slot, other) = (0..5)
        .find_map(|slot| {
            (0..parts.catalogs[slot].lines.len())
                .find(|&k| k != parts.equipped[slot] && parts.catalogs[slot].lines[k].owned())
                .map(|k| (slot, k))
        })
        .expect("une autre pièce possédée");
    let worn = parts.equipped;
    parts.equipped[slot] = other;
    let mut block = save.game.as_ref().expect("partie").to_bytes();
    hadron_assets::store_garage(&mut block, &parts);
    assets.reload(&block).expect("relu");
    assert_eq!(assets.parts.drawers[2], worn, "le tiroir 3");
    assert_eq!(assets.parts.drawer_names[2], b"Hadron".to_vec(), "son nom");
    assert_eq!(assets.parts.equipped[slot], other, "la pièce portée");
    // Témoin : sans l'écriture, le Garage relu garde l'ancien tiroir.
    let mut fresh =
        hadron_client::garage_scene::GarageAssets::load(&shared, &save).expect("Garage");
    fresh
        .reload(&save.game.as_ref().expect("partie").to_bytes())
        .expect("relu");
    assert_ne!(fresh.parts.drawer_names[2], b"Hadron".to_vec(), "témoin");
}
