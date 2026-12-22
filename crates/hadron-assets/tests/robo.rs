//! `hadron-assets` sur la vraie ROM : le raccourci « matrice × sommet au repos » doit redonner
//! exactement les sommets placés directement par le programme du modèle, à chaque image.
//! Sans ROM, le test l'annonce et s'arrête.

use hadron_formats::{AnimationPlayer, fx_to_f32, read_animations, read_models};

use crate::files::rom;

const MODEL: &str = "model_lo/body_parts/BB_01.nsbmdlz";
const ANIMATION: &str = "model_lo/body_motion/NRM_RUN_BB.nsbcalz";

#[test]
fn skinning_matrices_reproduce_the_program() {
    let Some(rom) = rom() else {
        return;
    };
    let scene = hadron_assets::load_robo(rom, MODEL, &[ANIMATION]).expect("scène");

    assert_eq!(scene.textures.len(), 1);
    assert_eq!(scene.animations.len(), 1);
    let animation = &scene.animations[0];
    assert_eq!(animation.frames.len(), 25);

    // La référence : le programme du modèle, exécuté avec la pose de chaque image.
    let model_bytes = hadron_assets::plain_file(rom, MODEL).unwrap();
    let model = &read_models(&model_bytes).unwrap()[0];
    let vertices: usize = scene.parts.iter().map(|p| p.vertices.len()).sum();
    assert_eq!(
        vertices,
        usize::from(model.vertex_count),
        "sommets (en-tête du modèle)"
    );
    let animation_bytes = hadron_assets::plain_file(rom, ANIMATION).unwrap();
    let source = &read_animations(&animation_bytes).unwrap()[0];
    let player = AnimationPlayer::new(source, &animation_bytes).unwrap();

    let mut worst = 0.0f32;
    for (frame, matrices) in animation.frames.iter().enumerate() {
        let draws =
            model.draw_calls_with(|i, bone| player.bone_transform(i, bone, frame as u16).unwrap());
        for (draw, part) in draws.iter().zip(&scene.parts) {
            let expected = model.pieces[draw.piece]
                .primitives
                .iter()
                .flat_map(|p| &p.vertices)
                .map(|v| {
                    draw.matrix
                        .apply(v.position.map(|c| f64::from(fx_to_f32(c))))
                });
            for (vertex, expected) in part.vertices.iter().zip(expected) {
                // Ce que fera la carte graphique : matrice (colonne par colonne) × position.
                let m = &matrices[vertex.joint as usize];
                let p = vertex.position;
                let ours: [f32; 3] = std::array::from_fn(|r| {
                    m[r] * p[0] + m[4 + r] * p[1] + m[8 + r] * p[2] + m[12 + r]
                });
                for k in 0..3 {
                    worst = worst.max((ours[k] - expected[k] as f32).abs());
                }
            }
        }
    }
    eprintln!("BB_01 / NRM_RUN_BB : 25 images, plus grand écart {worst:.1e}");

    // Le cadrage couvre la course, qui descend bien plus bas que la pose de repos.
    let (min, max) = scene.bounds();
    eprintln!("boîte, toutes poses : {min:.2?} → {max:.2?}");
    assert!(
        min[1] < 1.0 && max[1] > 15.0,
        "hauteur {} → {}",
        min[1],
        max[1]
    );
    assert!(worst < 1e-4, "écart {worst}");
}

/// Le Robo du développeur tel que le combat le charge (`tools/bizhawk-lua/load_trace.lua`) :
/// corps et pièces de `model_lo`, accrochés par H-035.
///
/// Au repos, rien ne passe sous le sol et les pieds (les jambes, accrochées aux genoux du
/// corps) le touchent exactement : un indice fort pour H-035. En garde (`NRM_STANCE`, commune
/// à plusieurs corps), le bassin descend à 4,52 au lieu de 7,44 et les pieds passent 2,6 sous
/// le sol : le jeu adapte ces animations au corps d'une façon encore inconnue (H-036).
#[test]
fn assembled_robo_stands_on_the_ground() {
    let Some(rom) = rom() else {
        return;
    };
    use hadron_assets::PartKind;
    let parts = [
        (PartKind::Legs, "model_lo/leg_parts/LLG_STANDARD.nsbmdlz"),
        (PartKind::Gun, "model_lo/gun_parts/LGU_BASIC.nsbmdlz"),
        (PartKind::Bomb, "model_lo/bomb_parts/LBM_STANDARD.nsbmdlz"),
        (PartKind::Pod, "model_lo/pod_parts/LPO_STANDARD.nsbmdlz"),
    ];
    let scene = hadron_assets::load_assembled_robo(
        rom,
        "model_lo/body_parts/SP_07.nsbmdlz",
        &parts,
        &["model_lo/body_motion/NRM_STANCE.nsbcalz"],
    )
    .expect("Robo assemblé");
    // 7 morceaux du corps, 2 des jambes, 1 pour chaque autre pièce.
    assert_eq!(scene.parts.len(), 7 + 2 + 1 + 1 + 1);
    assert_eq!(scene.textures.len(), 5, "une image par modèle");

    let lowest = |pose: Option<&Vec<[f32; 16]>>| {
        scene
            .parts
            .iter()
            .flat_map(|p| &p.vertices)
            .map(|v| {
                let [x, y, z] = v.position;
                match pose {
                    None => y,
                    Some(m) => {
                        let m = &m[v.joint as usize];
                        m[1] * x + m[5] * y + m[9] * z + m[13]
                    }
                }
            })
            .fold(f32::MAX, f32::min)
    };
    let rest = lowest(None);
    let stance = lowest(Some(&scene.animations[0].frames[0]));
    eprintln!("point le plus bas : {rest:.3} au repos, {stance:.3} en garde (H-036)");
    // Correction du jeu (0x020F4D80, H-036) : le Robo entier remonte de
    // y × (bassin au repos / 5,1875 − 1). En garde, le pied avant touche alors le sol ; la
    // pointe du pied arrière reste un peu dessous (≈ −0,6, garde de combat).
    let y = scene.animations[0].root_heights[0];
    let lift = y * (scene.rest_root_height / 5.1875 - 1.0);
    eprintln!(
        "bassin animé {y:.3}, remonté de {lift:.3} : plus bas {:.3}",
        stance + lift
    );
    assert!(
        (y - 4.523).abs() < 0.001,
        "bassin de NRM_STANCE, image 0 : {y}"
    );
    assert!(
        rest.abs() < 0.01,
        "au repos, les pieds touchent le sol : {rest}"
    );
}
