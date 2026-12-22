//! Les recettes de dessin des 62 corps (Phase 9, EXP-038) : chaque morceau du modèle est
//! dessiné une fois, juste après un os, et l'exécuteur de la recette
//! (`hadron_sim::pose::draw_matrices`) rend une matrice par morceau.
//!
//! Sans ROM, le test l'annonce et s'arrête.

use hadron_assets::{body_model_path, load_body_clips, load_body_rig, plain_file, sheet_names};
use hadron_sim::pose::draw_matrices;

use crate::files::rom;

#[test]
fn every_body_draws_each_piece_once() {
    let Some(rom) = rom() else {
        return;
    };
    let bodies = sheet_names(rom, "body");
    assert_eq!(bodies.len(), 62);
    for body in &bodies {
        let rig = load_body_rig(rom, body).unwrap_or_else(|e| panic!("{body} : {e}"));
        let model_path = body_model_path(rom, body).expect("modèle");
        let model = hadron_formats::read_models(&plain_file(rom, &model_path).expect("fichier"))
            .expect("modèle lisible")
            .remove(0);
        // Chaque morceau une fois, dans n'importe quel ordre.
        let mut pieces: Vec<u8> = rig.draws.iter().map(|d| d.piece).collect();
        pieces.sort_unstable();
        let expected: Vec<u8> = (0..model.pieces.len() as u8).collect();
        assert_eq!(pieces, expected, "{body}");
        // La première animation du corps, image 0 : une matrice par morceau.
        let clips = load_body_clips(rom, body).expect("animations");
        let clip = clips.iter().flatten().next().expect("une animation");
        let drawn = draw_matrices(
            &rig,
            clip,
            0,
            hadron_fx::Vec3::ZERO,
            [4096, 0, 0, 0, 4096, 0, 0, 0, 4096],
            4096,
            false,
        );
        assert_eq!(drawn.len(), rig.draws.len(), "{body}");
    }
    eprintln!("{} corps : recettes jouées", bodies.len());
}
