//! La scène de fin dessinée par la puce imitée (`hadron_client::ending`) contre le jeu
//! (Phase 9, EXP-041, pas B3b) : polygone par polygone.
//!
//! Image : le relevé `tools/bizhawk-lua/end_draw.lua` a recopié, à quelques pas de la scène
//! de fin (victoire parfaite et défaite, `stage001`, notre `SP_07` aux pièces Standard), ce
//! que la puce 3D allait dessiner. Nous rejouons la caméra et la pose de fin pas à pas
//! (`hadron_sim::ending`, déjà identiques au jeu : `end_camera.rs`), et à chaque relevé nous
//! envoyons la scène à notre puce ; la liste rangée doit être celle du jeu : mêmes réglages,
//! mêmes coins (place, profondeur, couleur, coordonnées de texture). Puis le contenu de chaque
//! texture (texels et couleurs employées), dans notre mémoire vidéo et dans celle du jeu
//! (`traces/end_draw/vram/`) : c'est là que se voit la saleté (variantes `_HD`).
//!
//! Enfin l'écran du haut entier (pas B3c) : `EndScene::frame` (3D sur le fond de l'arène, avec
//! la luminosité et le mélange relevés, lignes `B`, et le grand mot de la fin dès que le
//! mélange s'allume, palier C) contre la capture, pixel par pixel ; exigé identique une fois
//! les textures chargées (pas 30). Planches (jeu | nous | écarts) dans `CARGO_TARGET_TMPDIR`.
//!
//! Le relevé de la fin de l'image N montre le pas commencé à N − 2 ou N − 3 : le test essaie
//! les deux et garde le meilleur.
//!
//! Sans ROM ou sans relevé, le test l'annonce et s'arrête.

use crate::polys;

use std::collections::BTreeMap;

use hadron_assets::DirtLevels;
use hadron_assets::Loadout;
use hadron_assets::Venue;
use hadron_client::ending::{EndScene, TopEffects};
use hadron_fx::{Fx32, Vec3};
use hadron_sim::ending::{EndCamera, EndPose, Framing, Word};
use polys::{ListReport, compare, read_game};

use crate::files::rom;

/// Le premier pas relevé où la mémoire vidéo du jeu est complète (30) : aux pas 2 et 3, le
/// jeu charge encore les textures du Robo (12 textures sur 16 encore vides en victoire, 3 en
/// défaite) ; le moment exact où elles arrivent reste à mesurer (B3c, l'image).
const LOADED: usize = 30;

/// Une scène du relevé : son nom, défaite ou non, la case de sa pose, son rail. La victoire
/// du relevé a tiré `WIN_SP07` (case 1 ; fichier chargé à l'image 4411,
/// `traces/end_draw/end_draw_film.log`) ; la défaite joue `DOWN_M` (case 3).
const SCENES: [(&str, bool, usize, &str, Word); 2] = [
    ("parfaite", false, 1, "stage001_WIN", Word::Perfect),
    ("defaite", true, 3, "stageXXX_DOW", Word::Defeat),
];

/// Les lignes d'une scène du relevé (de son `#;scène;nom` à la suivante).
fn section<'a>(log: &'a str, name: &str) -> Vec<&'a str> {
    let mut inside = false;
    let mut out = Vec::new();
    for line in log.lines() {
        if let Some(rest) = line.strip_prefix("#;scène;") {
            inside = rest == name;
            continue;
        }
        if inside {
            out.push(line);
        }
    }
    out
}

/// Les niveaux de saleté d'une ligne `D` (`D;image;scène;pas;corps(12 u16);pistolet(2);
/// bombe(2);pod(2);jambes(4)`) : les octets de niveau qui suivent les compteurs.
fn dirt_of(line: &str) -> DirtLevels {
    let f: Vec<&str> = line.split(';').collect();
    let words = |i: usize| -> Vec<u16> { f[i].split(',').map(|v| v.parse().unwrap()).collect() };
    let lo = |w: u16| (w & 0xFF) as u8;
    let hi = |w: u16| (w >> 8) as u8;
    let body = words(4);
    let level = |i: usize| lo(words(i)[1]);
    let legs = words(8);
    DirtLevels {
        body: [
            lo(body[8]),
            hi(body[8]),
            lo(body[9]),
            hi(body[9]),
            lo(body[10]),
            hi(body[10]),
            lo(body[11]),
        ],
        gun: level(5),
        bomb: level(6),
        pod: level(7),
        legs: [lo(legs[2]), hi(legs[2])],
    }
}

/// La place du Robo de fin : rayon vertical au centre de l'arène (`end_camera.rs`, H-057).
fn spot(world: &hadron_sim::collision::CollisionWorld) -> Vec3 {
    let top = Fx32::from_int(500);
    let hit = world
        .cast_ray(
            Vec3::new(Fx32::ZERO, top, Fx32::ZERO),
            Vec3::new(Fx32::ZERO, -top, Fx32::ZERO),
        )
        .expect("sol au centre");
    Vec3::new(Fx32::ZERO, top - hit.distance, Fx32::ZERO)
}

#[test]
fn the_end_scene_draws_like_the_game() {
    check_end_scene("traces/end_draw", &SCENES);
}

/// H-058 (EXP-066, partie c2) : la victoire parfaite du relevé `end_dirt.lua`, nos pièces salies
/// chacune à un autre niveau (corps 2, 3, 4, 1, 4, 2, 3 ; pistolet 3, bombe 4, pod 2 ; jambes 2
/// et 4) : chaque texture du jeu doit être celle que donne `DirtLevels::of_texture`.
#[test]
fn each_dirt_counter_picks_its_texture() {
    // Cette victoire-là a tiré `WIN_SF` (case 0 ; fichier chargé à l'image 4411,
    // `traces/end_dirt/end_draw_film.log`).
    check_end_scene(
        "traces/end_dirt",
        &[("parfaite", false, 0, "stage001_WIN", Word::Perfect)],
    );
}

/// Le juge d'un relevé `end_draw.lua` rangé dans `dir` (depuis la racine du dépôt), pour les
/// scènes `scenes`.
fn check_end_scene(dir: &str, scenes: &[(&str, bool, usize, &str, Word)]) {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../");
    let log_path = format!("{root}{dir}/end_draw.log");
    let (Some(rom), Ok(log)) = (rom(), std::fs::read_to_string(&log_path)) else {
        eprintln!("{dir}/end_draw.log absent : test ignoré.");
        return;
    };
    let venue = Venue::load(rom, "stage001").expect("lieu");
    let loadout = Loadout::default();
    let body = hadron_assets::plain_file(rom, "perform/body/SP_07.bin").expect("fiche");
    let size = Fx32::from_raw(i32::from_le_bytes([
        body[0x24], body[0x25], body[0x26], body[0x27],
    ]));
    let framing = Framing::of(size);
    let world = hadron_assets::load_collision_world(rom, &venue.collision).expect("collisions");
    let place = spot(&world);

    let (mut identical, mut total) = (0, 0);
    let (mut same_textures, mut textures) = (0, 0);
    let (mut same_screens, mut screens) = (0, 0);
    for &(name, defeat, slot, rail_name, word) in scenes {
        let lines = section(&log, name);
        let dirt = dirt_of(
            lines
                .iter()
                .find(|l| l.starts_with("D;"))
                .expect("ligne de saleté"),
        );
        eprintln!("== {name} : saleté {dirt:?}");
        let mut scene = EndScene::load(rom, &venue, &loadout, &dirt).expect("scène");
        assert!(scene.select_pose(slot), "pose de la case {slot}");
        let rail = hadron_assets::load_intro_path(rom, rail_name).expect("rail");
        // Les pas de la scène : image où chacun commence (lignes `K`).
        let starts: BTreeMap<i64, usize> = lines
            .iter()
            .filter(|l| l.starts_with("K;"))
            .map(|l| {
                let f: Vec<&str> = l.split(';').collect();
                (f[1].parse().unwrap(), f[3].parse().unwrap())
            })
            .collect();
        let last = starts.values().copied().max().unwrap_or(0);
        // La caméra et la pose après s pas : celles du dessin du pas s.
        let mut camera = EndCamera::new(defeat, place, framing);
        let mut pose = EndPose::default();
        let mut states = vec![(camera, pose)];
        for _ in 0..last {
            camera.step(&rail);
            pose.step(&camera, scene.length());
            states.push((camera, pose));
        }
        let game = read_game(&lines.join("\n"));
        for (&frame, polys) in &game {
            let candidates: Vec<(usize, ListReport)> = [2, 3]
                .iter()
                .filter_map(|d| starts.get(&(frame - d)))
                .map(|&s| {
                    let (camera, pose) = &states[s];
                    let list = scene.draw_list(camera, pose);
                    (s, compare(frame, polys, &list))
                })
                .collect();
            let Some((s, best)) = candidates.into_iter().max_by_key(|(_, r)| r.identical) else {
                eprintln!("  relevé {frame} : aucun pas commencé à N − 2 ou N − 3");
                continue;
            };
            eprintln!(
                "  relevé {frame} (pas {s}) : {} identiques sur {} (nous : {})",
                best.identical, best.game, best.ours
            );
            for (block, attr, g, o, same) in &best.blocks {
                if same != g || g != o {
                    eprintln!("    {block} {attr:08X} : jeu {g}, nous {o}, identiques {same}");
                }
            }
            for m in &best.missing {
                eprintln!("    manque chez nous : {m}");
            }
            for e in &best.extra {
                eprintln!("    en trop chez nous : {e}");
            }
            for e in &best.errors {
                eprintln!("    {e}");
            }
            identical += best.identical;
            total += best.game;
            // L'écran du haut entier (pas B3c) : notre 3D posée sur le fond par notre moteur 2D,
            // avec la luminosité maître relevée à la fin de N (ligne `B`), contre la capture
            // de l'image N + 1 (l'écran que montre la liste relevée à la fin de N).
            let shot = format!("{root}{dir}/{name}_{}.png", frame + 1);
            if let Ok(capture) = image::open(&shot) {
                let capture = capture.to_rgba8().into_raw();
                let list = scene.draw_list(&states[s].0, &states[s].1);
                let image3d = scene.render(&list);
                let (camera, pose) = &states[s];
                // Le grand mot est posé dès que le jeu allume le mélange pour lui.
                let effects = effects_of(&lines, frame);
                let shown = (effects.bldcnt != 0).then_some(word);
                let screen = scene.frame(camera, pose, effects, shown);
                let top = &capture[..256 * 192 * 4];
                let r = pixels(top, &screen, &image3d);
                eprintln!(
                    "    écran {} : {} pixels identiques sur {} ; écarts sur notre 3D opaque {}, \
                     ailleurs {}",
                    frame + 1,
                    r.same,
                    256 * 192,
                    r.on_3d,
                    r.elsewhere
                );
                // Textures chargées et grand mot invisible : l'écran doit être celui du jeu.
                if s >= LOADED {
                    screens += 1;
                    if r.same == 256 * 192 {
                        same_screens += 1;
                    }
                }
                let sheet = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!(
                    "end_{}_{name}_{}.png",
                    dir.replace('/', "_"),
                    frame + 1
                ));
                image::save_buffer(
                    &sheet,
                    &plate(top, &screen, &image3d),
                    768,
                    192,
                    image::ExtendedColorType::Rgba8,
                )
                .expect("planche");
            }
            // Le contenu des textures et des palettes : celui de notre mémoire vidéo à nos
            // adresses, contre celui du jeu à ses adresses (`vram/<N>_tex.bin`, `_pal.bin`).
            // Aux tout premiers pas (2 et 3), le jeu n'a pas fini de charger ses textures
            // (texels encore nuls, sous le blanc du fondu) : comparé à partir de LOADED.
            let vram_dir = format!("{root}{dir}/vram/{frame}");
            if s < LOADED {
                continue;
            }
            if let (Ok(tex), Ok(pal)) = (
                std::fs::read(format!("{vram_dir}_tex.bin")),
                std::fs::read(format!("{vram_dir}_pal.bin")),
            ) {
                let ours = scene.video_memory();
                for &((gt, gp), (ot, op)) in &best.textures {
                    textures += 1;
                    let g = texture_bytes(&tex, &pal, gt, gp);
                    let o = texture_bytes(&ours.textures, &ours.palettes, ot, op);
                    if g == o {
                        same_textures += 1;
                    } else {
                        eprintln!("    texture {gt:08X} du jeu : contenu différent du nôtre");
                    }
                }
            }
        }
    }
    eprintln!("{identical} polygones identiques au jeu sur {total}");
    eprintln!("{same_textures} textures identiques au jeu sur {textures}");
    eprintln!("{same_screens} écrans du haut identiques au jeu sur {screens} (grand mot compris)");
    assert!(total > 0, "aucun relevé comparé");
    assert_eq!(identical, total, "polygones différents du jeu");
    assert_eq!(same_textures, textures, "textures différentes du jeu");
    assert!(screens > 0, "aucun écran comparé");
    assert_eq!(same_screens, screens, "écrans différents du jeu");
}

/// Les texels et les couleurs d'une texture lus dans une mémoire vidéo de texture `tex` et de
/// palettes `pal` (mots `TEXIMAGE_PARAM` `param` et `PLTT_BASE` `palette`) : `(texels,
/// couleurs)` `[DS][SOURCE GBATEK]` (le format 4×4 compressé, que CRA n'emploie pas, est
/// laissé de côté).
pub(crate) fn texture_bytes(
    tex: &[u8],
    pal: &[u8],
    param: u32,
    palette: u32,
) -> (Vec<u8>, Vec<u8>) {
    let at = ((param & 0xFFFF) << 3) as usize;
    let texels = (8usize << ((param >> 20) & 7)) * (8usize << ((param >> 23) & 7));
    // Par format : taille des texels en octets, nombre de couleurs, pas de `PLTT_BASE`.
    let (size, colors, step) = match (param >> 26) & 7 {
        1 => (texels, 32, 16),     // A3I5
        2 => (texels / 4, 4, 8),   // 4 couleurs
        3 => (texels / 2, 16, 16), // 16 couleurs
        4 => (texels, 256, 16),    // 256 couleurs
        6 => (texels, 8, 16),      // A5I3
        7 => (texels * 2, 0, 16),  // couleurs directes
        _ => (0, 0, 16),           // sans texture
    };
    let texels = tex.get(at..at + size).unwrap_or_default().to_vec();
    // Seules les couleurs employées par les texels comptent : le jeu range les palettes
    // tronquées des variantes de saleté les unes derrière les autres (EXP-041, relevé 5).
    let index = |b: u8| -> Vec<usize> {
        match (param >> 26) & 7 {
            1 => vec![usize::from(b & 0x1F)],
            2 => (0..4).map(|k| usize::from((b >> (2 * k)) & 3)).collect(),
            3 => vec![usize::from(b & 0xF), usize::from(b >> 4)],
            6 => vec![usize::from(b & 7)],
            _ => vec![usize::from(b)],
        }
    };
    let used = if colors == 0 {
        0
    } else {
        texels
            .iter()
            .flat_map(|&b| index(b))
            .max()
            .map_or(0, |m| m + 1)
    };
    let p = palette as usize * step;
    let colors = pal.get(p..p + 2 * used).unwrap_or_default().to_vec();
    (texels, colors)
}

/// La comparaison d'un écran à une capture, en couleurs de la puce (6 bits par canal).
#[derive(Clone, Copy, Debug, Default)]
struct PixelReport {
    /// Pixels identiques.
    same: usize,
    /// Écarts sur un pixel où notre 3D couvre entièrement (alpha 31) ; ailleurs (fond 2D, bords
    /// mélangés, mots de la fin posés en 2D).
    on_3d: usize,
    elsewhere: usize,
}

/// Le même pixel en 6 bits par canal.
fn same_pixel(g: &[u8], o: &[u8]) -> bool {
    (0..3).all(|c| g[c] >> 2 == o[c] >> 2)
}

/// Notre 3D couvre entièrement le pixel `i` (alpha 31 de la puce).
fn opaque_3d(image3d: &hadron_raster::render::Image, i: usize) -> bool {
    (image3d.pixels[i] >> 24) & 0x1F == 31
}

fn pixels(game: &[u8], ours: &[u8], image3d: &hadron_raster::render::Image) -> PixelReport {
    let mut r = PixelReport::default();
    for i in 0..256 * 192 {
        if same_pixel(&game[4 * i..], &ours[4 * i..]) {
            r.same += 1;
        } else if opaque_3d(image3d, i) {
            r.on_3d += 1;
        } else {
            r.elsewhere += 1;
        }
    }
    r
}

/// Une planche : jeu | nous | écarts (gris : identique ; rouge : écart sur notre 3D opaque ;
/// bleu : écart ailleurs).
fn plate(game: &[u8], ours: &[u8], image3d: &hadron_raster::render::Image) -> Vec<u8> {
    let mut out = vec![0u8; 3 * 256 * 192 * 4];
    for y in 0..192 {
        for x in 0..256 {
            let i = y * 256 + x;
            let (g, o) = (&game[4 * i..4 * i + 4], &ours[4 * i..4 * i + 4]);
            let row = 4 * (y * 768 + x);
            out[row..row + 3].copy_from_slice(&g[..3]);
            out[row + 1024..row + 1027].copy_from_slice(&o[..3]);
            let mark: [u8; 3] = match (same_pixel(g, o), opaque_3d(image3d, i)) {
                (true, _) => [g[0] / 3, g[1] / 3, g[2] / 3],
                (false, true) => [255, 0, 0],
                (false, false) => [0, 80, 255],
            };
            out[row + 2048..row + 2051].copy_from_slice(&mark);
            for k in [3, 1027, 2051] {
                out[row + k] = 255;
            }
        }
    }
    out
}

/// Les réglages de l'écran du haut relevés à la fin de l'image `frame` (ligne
/// `B;N;VRAMCNT;DISP3DCNT;DISPCNT;BG0CNT;BLDCNT;BLDALPHA;MASTER_BRIGHT`), tous à 0 sinon.
fn effects_of(lines: &[&str], frame: i64) -> TopEffects {
    let key = format!("B;{frame};");
    let Some(line) = lines.iter().find(|l| l.starts_with(&key)) else {
        return TopEffects::default();
    };
    let f: Vec<&str> = line.split(';').collect();
    let hex = |i: usize| {
        f.get(i)
            .and_then(|v| u16::from_str_radix(v, 16).ok())
            .unwrap_or(0)
    };
    TopEffects {
        master_bright: hex(8),
        bldcnt: hex(6),
        bldalpha: hex(7),
    }
}
