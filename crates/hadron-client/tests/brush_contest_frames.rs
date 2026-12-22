//! 12.5, B4 : les deux écrans du concours de nettoyage contre les captures de BizHawk.
//!
//! Les trois concours des films du développeur (`traces/brush/<film>/shots/<image>.png`, une
//! capture par image) rejoués tour par tour depuis le carnet de la scène
//! (`traces/brush/<film>-brush/shots/brush_film.log`, le même film rejoué) : la scène
//! (`BrushScene` : le fondu, l'établi), puis les écrans (`BrushContestScreens`), comparés pixel
//! par pixel. La 2D d'un tour se voit `LAG` images après l'image où il commence, sa 3D `LAG_3D`
//! images plus tard. Le rayon : la tache où le film est allé (comme le juge de *Polish Robo*).
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use hadron_client::brush_contest::BrushContestScreens;
use hadron_client::garage_polish::PolishArt;
use hadron_difftest::{BrushTour, read_brush_log};
use hadron_rom::Rom;
use hadron_sim::Rand;
use hadron_sim::adventure::Pad;
use hadron_sim::garage::Touch;
use hadron_sim::garage::brush_scene::BrushScene;
use hadron_sim::garage::polish::{NONE, Picker, Polish};

use crate::files::{repo_root, rom};

const LAG: i64 = 4;
/// La 3D : une image avant la 2D (comme au Garage, G5).
const LAG_3D: i64 = -1;
const FILMS: [&str; 3] = ["brush-rapide", "brush-lent", "brush-abandon"];

struct FilmPicker(Option<u16>);

impl Picker for FilmPicker {
    fn pick(&mut self, _: &Polish, _: i32, _: i32) -> Option<u16> {
        self.0
    }
}

/// Le bilan d'un film : captures comparées, écarts (image, haut, bas).
type Verdict = (usize, Vec<(i64, usize, usize)>);

/// Le concours d'un film rejoué tour par tour : la scène et ses écrans.
struct Replay {
    tours: Vec<BrushTour>,
    scene: BrushScene,
    screens: BrushContestScreens,
    pad: Pad,
    rand: Rand,
    next: usize,
}

impl Replay {
    /// Le carnet `traces/brush/<relevé>/shots/brush_film.log` (la partie de départ à côté).
    fn open(rom: &Rom, art: &PolishArt, releve: &str) -> Option<Self> {
        let dir = repo_root().join(format!("traces/brush/{releve}/shots"));
        let log = std::fs::read_to_string(dir.join("brush_film.log")).ok()?;
        let block = std::fs::read(dir.join("save_game.bin")).ok()?;
        let (tours, _) = read_brush_log(&log);
        let q = log.lines().find(|l| l.starts_with("Q;"))?;
        let picked: usize = q.split(';').nth(3)?.parse().ok()?;
        let lines = hadron_assets::load_brush_list(rom, "bsh010").expect("liste");
        let line = &lines[picked % lines.len()];
        let (loadout, _) = hadron_assets::load_commander_robo(rom, &line.commander).expect("Robo");
        let sheet = hadron_assets::polish_sheet(rom, &loadout.body).expect("fiche du corps");
        let rules = hadron_assets::polish_rules(rom).expect("règles");
        let cloths =
            hadron_assets::cloth_lines(rom).map(|l| i32::from(block[0xA5 + 0x1E + l] as i8));
        let wear = i32::from_le_bytes(block[0x2E84..0x2E88].try_into().expect("usure"));
        let mut rand = Rand::from_seed(tours[0].rand);
        let scene = BrushScene::open(Polish::open(
            rules,
            &sheet,
            &hadron_assets::brush_levels(line),
            (cloths, wear),
            None,
            false,
            &mut rand,
        ));
        let screens = BrushContestScreens::open(rom, art, &loadout, &scene.polish).expect("écrans");
        Some(Self {
            tours,
            scene,
            screens,
            pad: Pad::default(),
            rand,
            next: 0,
        })
    }

    /// Le tour suivant (la scène, puis ses écrans) ; faux quand la scène se ferme.
    fn step(&mut self, rom: &Rom, art: &PolishArt) -> bool {
        let k = self.next;
        let tour = &self.tours[k];
        let before = if k == 0 {
            tour.frames
        } else {
            self.tours[k - 1].frames
        };
        self.pad.read(tour.pad[3], before as u16);
        let (was_down, down, x, y, delta) = tour.stylus();
        let touch = Touch {
            was_down,
            down,
            x,
            y,
        };
        let target = match self.tours.get(k + 1).map(|t| &t.polish) {
            Some(b) if tour.polish[0] == 1 && b[0] == 2 => Some(b[1] as u16),
            _ => Some(NONE),
        };
        self.scene
            .update(&self.pad, touch, delta, tour.frames, &mut self.rand);
        if self.scene.exit {
            return false;
        }
        self.scene
            .draw(touch, &mut self.rand, &mut FilmPicker(target));
        self.screens
            .after_tour(rom, art, &self.scene.polish, tour.frames)
            .expect("tour");
        self.next += 1;
        true
    }
}

fn judge_film(
    rom: &Rom,
    art: &PolishArt,
    name: &str,
    (lag, lag3d): (i64, i64),
    quiet: bool,
) -> Option<Verdict> {
    let dir = repo_root().join("traces/brush");
    let mut replay = Replay::open(rom, art, &format!("{name}-brush"))?;
    let count = |a: &[u8], b: &[u8]| a.chunks(4).zip(b.chunks(4)).filter(|(x, y)| x != y).count();
    let (mut compared, mut bad) = (0, Vec::new());
    let mut shown: Option<(Vec<u8>, Vec<u8>)> = None;
    // La 3D montrée, et les 2D en attente (image où elles se voient, écrans, luminosité).
    let mut scene3d = None;
    let mut pending = std::collections::VecDeque::new();
    let mut pending2d = std::collections::VecDeque::new();
    let mut screens2d = None;
    // Le tour est calculé dès que sa 2D ou sa 3D se voit.
    let ahead = lag.min(lag + lag3d);
    let first = replay.tours[0].image + lag;
    let last = replay.tours[replay.tours.len() - 1].image + lag;
    for frame in first + ahead - lag..last + lag3d.max(0) {
        let mut changed = false;
        while replay.next < replay.tours.len() && replay.tours[replay.next].image + ahead <= frame {
            let image = replay.tours[replay.next].image;
            if !replay.step(rom, art) {
                break;
            }
            let (scene, screens) = (&replay.scene, &mut replay.screens);
            pending2d.push_back((image + lag, screens.screens.clone(), scene.brightness()));
            if let Some(old) = screens.view.render_stale(&scene.polish) {
                pending.push_back((image + lag + lag3d, old));
                pending.push_back((image + lag + lag3d + 1, screens.view.render(&scene.polish)));
            } else {
                pending.push_back((image + lag + lag3d, screens.view.render(&scene.polish)));
            }
            changed = true;
        }
        while pending2d.front().is_some_and(|p| p.0 <= frame) {
            screens2d = pending2d.pop_front().map(|p| (p.1, p.2));
            changed = true;
        }
        while pending.front().is_some_and(|p| p.0 <= frame) {
            scene3d = pending.pop_front().map(|p| p.1);
            changed = true;
        }
        if let (true, Some((s, b)), Some(d3)) = (changed, screens2d.as_ref(), scene3d.as_ref()) {
            shown = Some((s.top_image(*b), s.bottom_image(*b, d3).0));
        }
        let (Some((ours_top, ours_bottom)), Ok(capture)) = (
            shown.as_ref(),
            image::open(dir.join(format!("{name}/shots/{frame:05}.png"))),
        ) else {
            continue;
        };
        let capture = capture.to_rgba8().into_raw();
        let (top, bottom) = capture.split_at(256 * 192 * 4);
        compared += 1;
        let (t, b) = (count(ours_top, top), count(ours_bottom, bottom));
        if let Ok(out) = std::env::var("HADRON_DUMP") {
            // `HADRON_DUMP=dossier;film;images` : le jeu, nous, les écarts en rouge.
            let f: Vec<&str> = out.split(';').collect();
            if f[1] == name && f[2].split(',').any(|v| v == frame.to_string()) {
                let mut both = image::RgbaImage::new(768, 384);
                for y in 0..384u32 {
                    let ours = if y < 192 {
                        &ours_top[(y as usize) * 1024..]
                    } else {
                        &ours_bottom[(y as usize - 192) * 1024..]
                    };
                    for x in 0..256u32 {
                        let i = 4 * (y as usize * 256 + x as usize);
                        let o = 4 * x as usize;
                        both.put_pixel(x, y, image::Rgba(capture[i..i + 4].try_into().unwrap()));
                        both.put_pixel(256 + x, y, image::Rgba(ours[o..o + 4].try_into().unwrap()));
                        let same = capture[i..i + 4] == ours[o..o + 4];
                        let g = (capture[i] / 3).saturating_add(capture[i + 1] / 3);
                        let px = if same {
                            [g, g, g, 255]
                        } else {
                            [255, 0, 0, 255]
                        };
                        both.put_pixel(512 + x, y, image::Rgba(px));
                    }
                }
                both.save(format!("{}/{name}_{frame}.png", f[0]))
                    .expect("écriture");
                for (k, (g, o)) in bottom
                    .chunks(4)
                    .zip(ours_bottom.chunks(4))
                    .enumerate()
                    .filter(|(_, (g, o))| g != o)
                    .take(std::env::var("HADRON_PIXELS").map_or(1, |v| v.parse().unwrap()))
                {
                    {
                        eprintln!(
                            "{name} {frame} : bas ({}, {}) jeu {g:?}, nous {o:?}",
                            k % 256,
                            k / 256
                        );
                    }
                }
            }
        }
        if t + b > 0 {
            if !quiet && bad.len() < 60 {
                eprintln!("{name}, image {frame} : haut {t}, bas {b}");
            }
            bad.push((frame, t, b));
        }
    }
    Some((compared, bad))
}

/// Lent (trois films, 5 300 captures, ≈ 30 s) : dans la batterie complète (`--include-ignored`).
#[test]
#[ignore]
fn the_brush_contest_screens_match_the_captures() {
    let Some(rom) = rom() else { return };
    let art = PolishArt::load(rom).expect("art");
    let (mut compared, mut bad, mut witness) = (0, 0, 0);
    for name in FILMS {
        let Some((n, off)) = judge_film(rom, &art, name, (LAG, LAG_3D), false) else {
            eprintln!("traces/brush/{name} absent : test ignoré.");
            return;
        };
        eprintln!(
            "{name} : {n} captures ; différentes : {} (haut {}, bas {})",
            off.len(),
            off.iter().filter(|m| m.1 > 0).count(),
            off.iter().filter(|m| m.2 > 0).count()
        );
        compared += n;
        bad += off.len();
        // Le témoin : une image de retard de plus doit se voir.
        witness += judge_film(rom, &art, name, (LAG + 1, LAG_3D), true).map_or(0, |v| v.1.len());
    }
    eprintln!("{compared} captures, {bad} différentes ; témoin (retard + 1) : {witness}");
    // décision : 43 captures restent différentes, toutes d'une image et bornées : 14 au
    // chargement de l'écran (la console fige, puis verse les textures de saleté par tranches :
    // le Robo en partie noir, non imité, comme les autres défauts de la console), 5 d'une seule
    // ligne (un registre écrit pendant le balayage), 24 où la brosse ou la 3D a une image d'écart
    // pendant un mouvement rapide (le stylet relu à chaque image ?). À imiter si l'on veut 0.
    assert!(bad <= 43, "écrans différents des captures");
    assert!(witness > 1000, "le juge ne voit pas un retard d'une image");
}

/// La 3D du concours contre la puce du jeu : les relevés `HADRON_GPU` de `brush_film.lua` sur
/// `brush-lent` (`traces/brush/brush-lent-brush-gpu/shots/`, huit images ; `SV_01`, dont les os
/// `msh_*` ont une rotation de repos que la pose de l'établi remplace) ; pour chaque relevé, la
/// liste du meilleur des tours commencés de 1 à 6 images plus tôt.
#[test]
fn the_brush_contest_robo_polygons_match_the_game() {
    let Some(rom) = rom() else { return };
    let art = PolishArt::load(rom).expect("art");
    let dir = repo_root().join("traces/brush/brush-lent-brush-gpu/shots");
    let (Some(mut replay), Ok(log)) = (
        Replay::open(rom, &art, "brush-lent-brush-gpu"),
        std::fs::read_to_string(dir.join("brush_gpu.log")),
    ) else {
        eprintln!("traces/brush/brush-lent-brush-gpu absent : test ignoré.");
        return;
    };
    let game = crate::polys::read_game(&log);
    let mut lists = Vec::new();
    while replay.next < replay.tours.len() {
        let image = replay.tours[replay.next].image;
        if !replay.step(rom, &art) {
            break;
        }
        if game.keys().any(|&g| (1..=6).contains(&(g - image))) {
            lists.push((image, replay.screens.view.draw_list(&replay.scene.polish)));
        }
    }
    let (mut same, mut total) = (0, 0);
    for (&g, polys) in &game {
        let (i, r) = lists
            .iter()
            .filter(|(i, _)| (1..=6).contains(&(g - i)))
            .map(|(i, list)| (i, crate::polys::compare(g, polys, list)))
            .max_by_key(|(_, r)| r.identical)
            .expect("un tour");
        eprintln!(
            "relevé {g} (tour de l'image {i}) : {} identiques sur {} (nous : {})",
            r.identical, r.game, r.ours
        );
        for b in r.blocks.iter().filter(|b| b.4 != b.2) {
            eprintln!("  bloc {} : {} identiques sur {}", b.0, b.4, b.2);
        }
        same += r.identical;
        total += r.game;
    }
    assert_eq!(game.len(), 8, "relevés de la puce");
    assert_eq!(same, total, "polygones différents du jeu");
}
