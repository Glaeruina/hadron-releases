//! Le Robo de la fiche du bas de la carte contre le jeu (EXP-065, partie e2b) : le relevé
//! `tools/bizhawk-lua/map_robo.lua` a recopié la scène du Robo montré (`traces/map/robo/
//! scene_20.bin`, adresse `0x0220A520`) et ce que la puce 3D dessine.
//!
//! e2b1 : le squelette articulé du garage (`hadron_client::garage_robo`) : nos 20 nœuds
//! (matrice locale, échelle, rotation de la pose, matrice de dessin) contre ceux du jeu
//! (Robo en `+0x19C`, nœuds de 0x1F0 octets en `+0x6C`).
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use hadron_client::garage_robo::{self, JOINTS};

use crate::files::{repo_root, rom};

const DIR: &str = "traces/map/robo";
/// Le Robo de la fiche d'équipement n° 0 du relevé (`SaveLoadoutRecordGet(0)`).
const BODY: &str = "SP_07";

fn words<const N: usize>(bytes: &[u8], at: usize) -> [i32; N] {
    std::array::from_fn(|i| {
        let a = at + 4 * i;
        i32::from_le_bytes([bytes[a], bytes[a + 1], bytes[a + 2], bytes[a + 3]])
    })
}

#[test]
fn the_garage_skeleton_matches_the_game() {
    let Some(rom) = rom() else { return };
    let Ok(scene) = std::fs::read(repo_root().join(DIR).join("scene_20.bin")) else {
        eprintln!("{DIR}/scene_20.bin absent : test ignoré.");
        return;
    };
    let path = hadron_assets::hi_body_model_path(rom, BODY).expect("chemin du corps");
    let bytes = hadron_assets::plain_file(rom, &path).expect("modèle du corps");
    let body = hadron_formats::read_models(&bytes)
        .expect("modèle")
        .remove(0);
    let pose = hadron_assets::plain_file(rom, garage_robo::POSE_FILE).expect("pose");

    let joints = garage_robo::rest_joints(&body);
    let rotations = garage_robo::pose_rotations(&pose);
    let placement = words::<12>(&scene, 0x19C + 0x275C);
    let draw = garage_robo::draw_matrices(&joints, &rotations, &placement);
    let mut differ = 0;
    for k in 0..20 {
        let node = 0x19C + 0x6C + 0x1F0 * k;
        let checks = [
            (
                "locale",
                joints[k].local.to_vec(),
                words::<12>(&scene, node + 0x4C).to_vec(),
            ),
            (
                "échelle",
                joints[k].scale.to_vec(),
                words::<3>(&scene, node + 0x40).to_vec(),
            ),
            (
                "rotation",
                rotations[k].to_vec(),
                words::<9>(&scene, node + 0x8C).to_vec(),
            ),
            (
                "dessin",
                draw[k].to_vec(),
                words::<12>(&scene, node + 0xB8).to_vec(),
            ),
        ];
        for (what, ours, game) in checks {
            if ours != game {
                differ += 1;
                eprintln!(
                    "nœud {k} ({}) {what} : nous {ours:?}, jeu {game:?}",
                    JOINTS[k]
                );
            }
        }
    }
    assert_eq!(differ, 0, "squelette différent du jeu");
    eprintln!("20 nœuds identiques au jeu (locale, échelle, rotation, matrice de dessin)");
}

#[test]
fn the_shown_robo_draws_like_the_game() {
    use crate::end_frames::texture_bytes;
    use crate::polys::{compare, read_game};
    use hadron_client::garage_robo::{ShownRobo, menu_camera};

    let Some(rom) = rom() else { return };
    let root = repo_root().join(DIR);
    let (Ok(scene), Ok(log)) = (
        std::fs::read(root.join("scene_20.bin")),
        std::fs::read_to_string(root.join("map_robo.log")),
    ) else {
        return;
    };
    // La caméra : œil, point visé, haut (`+0x3500` : +4, +0x10, +0x1C).
    let sheet = hadron_assets::plain_file(rom, "perform/body/SP_07.bin").expect("fiche");
    let size = hadron_fx::Fx32::from_raw(words::<1>(&sheet, 0x24)[0]);
    let camera = menu_camera(size, BODY);
    let ours = [camera.eye.raw(), camera.target.raw(), camera.up.raw()];
    let game = [
        words::<3>(&scene, 0x3504),
        words::<3>(&scene, 0x3510),
        words::<3>(&scene, 0x351C),
    ];
    assert_eq!(ours, game, "caméra (œil, point visé, haut)");

    // Le Robo et sa saleté : lus dans la sauvegarde du relevé (EXP-066), chaque pièce à son
    // rang dans le catalogue.
    let Some(saved) = crate::assets_common::dumped_saved_game(rom) else {
        return;
    };
    let (loadout, dirt) = (saved.loadout, saved.dirt);
    eprintln!("saleté {dirt:?}");
    let pose = hadron_assets::plain_file(rom, hadron_client::garage_robo::POSE_FILE).expect("pose");
    let robo = ShownRobo::load(rom, &loadout, &dirt, &pose).expect("Robo");
    let list = robo.draw_list();
    let game = read_game(&log);
    let (mut total, mut textures) = ((0, 0), (0, 0));
    for (&frame, polys) in &game {
        let r = compare(frame, polys, &list);
        eprintln!(
            "relevé {frame} : {} identiques sur {} (nous : {})",
            r.identical, r.game, r.ours
        );
        for (block, attr, g, o, same) in &r.blocks {
            if same != g || g != o {
                eprintln!("  {block} {attr:08X} : jeu {g}, nous {o}, identiques {same}");
            }
        }
        for e in r.errors.iter().take(10) {
            eprintln!("  {e}");
        }
        total = (total.0 + r.identical, total.1 + r.game);
        // Le contenu de chaque texture employée : la nôtre à nos adresses, celle du jeu aux
        // siennes (`vram/<N>_tex.bin`, `_pal.bin`) ; la saleté s'y voit.
        let (Ok(tex), Ok(pal)) = (
            std::fs::read(root.join(format!("vram/{frame}_tex.bin"))),
            std::fs::read(root.join(format!("vram/{frame}_pal.bin"))),
        ) else {
            continue;
        };
        let ours = robo.video_memory();
        for &((gt, gp), (ot, op)) in &r.textures {
            textures.1 += 1;
            if texture_bytes(&tex, &pal, gt, gp)
                == texture_bytes(&ours.textures, &ours.palettes, ot, op)
            {
                textures.0 += 1;
            } else {
                eprintln!("  texture {gt:08X} du jeu : contenu différent du nôtre");
            }
        }
    }
    eprintln!(
        "{} polygones identiques au jeu sur {} ; {} textures identiques sur {}",
        total.0, total.1, textures.0, textures.1
    );
    assert!(total.1 > 0 && textures.1 > 0, "aucun relevé");
    assert_eq!(total.0, total.1, "polygones différents du jeu");
    assert_eq!(textures.0, textures.1, "textures différentes du jeu");
}
