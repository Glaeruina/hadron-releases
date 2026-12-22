//! La carte des boutiques rejouée contre le jeu (12.4, jour 2, partie d4, EXP-073) : depuis la
//! photo de départ des films du développeur (`shop_releve.lua` : `director.bin`, la partie en
//! mémoire), chaque tour de la carte jusqu'à la boutique : la marche, le vendeur, la question,
//! puis `ShopOpen` au même tour que le jeu, avec sa fiche.
//!
//! Image : on reprend la partie là où la photo l'a figée, on rejoue les touches du film, et la
//! carte doit suivre le carnet du jeu tour par tour jusqu'à ce que la boutique s'ouvre.

use crate::common::director::{dumped_film_save, resume_map};
use crate::files::rom;
use crate::map_walk::{replay, step};

/// Les tours de la carte d'avant la boutique (le carnet reprend après son rechargement).
fn judge(dir: &str, sheet: &str, genre: u8) {
    let Some(rom) = rom() else { return };
    let Some(save) = dumped_film_save(dir) else {
        eprintln!("{dir} : sauvegarde absente, test ignoré.");
        return;
    };
    let saved = hadron_assets::read_saved_game(rom, &save).expect("partie");
    let Some((start, tours)) = resume_map(rom, dir, &saved.player.0) else {
        return;
    };
    // Le dernier tour de la carte avant la boutique : le carnet saute ensuite son absence.
    let end = tours
        .windows(2)
        .position(|w| w[1].image - w[0].image > 8)
        .expect("la boutique")
        + 1;
    match replay(start.field.clone(), &tours[..end]) {
        Ok(n) => eprintln!("{dir} : {n} tours de la carte identiques au jeu"),
        Err(e) => panic!("{dir} : {e}"),
    }
    let mut field = start.field;
    let mut opened = None;
    for (k, pair) in tours[..end].windows(2).enumerate() {
        step(&mut field, &pair[0], &pair[1]);
        if opened.is_none() && field.leaving == Some(hadron_sim::adventure::SHOP) {
            opened = Some(k);
        }
    }
    let k = opened.expect("ShopOpen jamais joué");
    eprintln!("ShopOpen après le tour {k} (image {})", tours[k].image);
    assert_eq!(
        field.scene.shop,
        Some((genre, sheet.to_owned())),
        "la boutique demandée"
    );
}

#[test]
fn the_parts_shop_map_replays() {
    judge("traces/shop/boutique-pieces/shots", "shop002", 0);
}

/// La boutique de dioramas : la carte jusqu'à la première séance (la seconde suit un retour de
/// boutique, jugé par la boucle du client).
#[test]
fn the_diorama_shop_map_replays() {
    judge("traces/shop/boutique-dioramas/shots", "shop100", 1);
}
