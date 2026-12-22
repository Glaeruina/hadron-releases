//! Le menu de pause dessiné contre le jeu (EXP-064, partie c) : le film « pause » (combat contre
//! l'IA du jeu dans `stage001`, quatre pauses) rejoué en boucle fermée par la recette du banc,
//! et, aux images relevées par `tools/bizhawk-lua/pause_film2d.lua`, la mémoire du moteur 2D du
//! haut comparée à celle du jeu.
//!
//! Image : le jeu a pris des photos de son « mille-feuille » 2D pendant les pauses ; on rejoue
//! le même combat, et à chaque photo on vérifie que nos feuilles sont les mêmes : le fond du
//! tableau (BG3 : visible, carte, loupe), les sprites (OAM : le texte, les cellules du menu,
//! le reste du HUD), la mémoire des sprites (tuiles du menu copiées, lettres écrites), la
//! mémoire des fonds et les couleurs du menu. Notre moteur 2D étant déjà jugé au pixel près,
//! une mémoire identique donne un écran identique.
//!
//! Pour un tour parti à l'image F, le relevé de la fin de F + 2 (règle d'EXP-038) ; un tour
//! du jeu dure parfois une seule image, et la règle glisse d'un tour : chaque relevé est comparé
//! aux trois derniers tours partis au plus tard à son image − 2, le meilleur retenu (comme
//! `cube_frames.rs`).
//!
//! Sans ROM, film ou relevé, le test l'annonce et s'arrête.

use std::path::Path;

use crate::assets_common::{Bytes, hex};
use crate::files::{repo_root, rom, trace};
use hadron_client::setup::{Fight, Setup, load_fight};
use hadron_sim::training::launch::Launch;
use hadron_sim::{Buttons, Rand};

const FILM: &str = "traces/pause_film2d/launch_film_stage001_ai_pause.log";
const DUMPS: &str = "traces/pause_film2d";

#[derive(Default)]
struct Tour<'a> {
    image: i64,
    ai: Option<&'a [&'a str]>,
    start: Vec<&'a [&'a str]>,
    read: Option<Buttons>,
}

fn tours<'a>(lines: &'a [Vec<&'a str>]) -> Vec<Tour<'a>> {
    let mut out: Vec<Tour> = Vec::new();
    let mut ai = None;
    for f in lines.iter().filter(|f| f.len() > 3 && f[1] == "pause") {
        match f[0] {
            "AI" => ai = Some(&f[..]),
            "T" => out.push(Tour {
                image: f[2].parse().expect("image du tour"),
                ai: ai.take(),
                ..Tour::default()
            }),
            "R" if f[3] == "T" => {
                if let Some(t) = out.last_mut() {
                    t.start.push(&f[5..]);
                }
            }
            "K" => {
                if let Some(t) = out.last_mut() {
                    t.read = Some(Buttons::from_bits(hex(f[3]) as u16));
                }
            }
            _ => {}
        }
    }
    out
}

/// Un relevé du jeu : registres du haut, OAM du haut, mémoires des sprites et des fonds du haut,
/// palettes.
struct Dump {
    regs: Vec<u8>,
    oam: Vec<u8>,
    obj: Vec<u8>,
    bg: Vec<u8>,
    pal: Vec<u8>,
}

fn read_dump(dir: &Path) -> Option<Dump> {
    let read = |name: &str| std::fs::read(dir.join(name)).ok();
    Some(Dump {
        regs: read("regs_A.bin")?,
        oam: read("oam.bin")?,
        obj: read("obj_a.bin")?,
        bg: read("bg_a.bin")?,
        pal: read("pal.bin")?,
    })
}

fn u16_at(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([b[at], b[at + 1]])
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

/// Les écarts d'un relevé, par genre (le premier seulement, et leur nombre).
#[derive(Default)]
struct Gaps {
    first: std::collections::BTreeMap<&'static str, String>,
    count: std::collections::BTreeMap<&'static str, usize>,
}

impl Gaps {
    fn add(&mut self, kind: &'static str, what: String) {
        *self.count.entry(kind).or_default() += 1;
        self.first.entry(kind).or_insert(what);
    }
}

#[test]
fn the_pause_menu_is_drawn_like_the_game() {
    let (Some(rom), Some(film)) = (rom(), trace(FILM)) else {
        return;
    };
    let dumps_root = repo_root().join(DUMPS);
    let lines: Vec<Vec<&str>> = film.lines().map(|l| l.split(';').collect()).collect();
    let tours = tours(&lines);
    let intro = lines
        .iter()
        .filter(|f| f.len() > 3 && f[0] == "#" && f[1] == "pause")
        .find_map(|f| {
            f[3].strip_prefix("intro ")?
                .split(" -> ")
                .nth(1)?
                .parse()
                .ok()
        })
        .unwrap_or(0);
    let setup = Setup {
        arena: "stage001".to_owned(),
        foe_ai: Some("cmd002".to_owned()),
        cannon_intro: Some(intro),
        ..Setup::default()
    };
    let Fight {
        params,
        arena,
        launch_data,
        software,
        ..
    } = load_fight(rom, &setup).expect("combat");
    let mut scene = software.expect("scène logicielle");
    let mut training = params
        .duel()
        .with_terrain(arena.terrain.clone())
        .with_arena(arena.motion.clone())
        .with_poser(arena.poser.clone());
    let mut launch = Some(Launch::start(
        launch_data.expect("arène à cube"),
        &mut training,
    ));
    let first = tours
        .iter()
        .position(|t| t.ai.is_some())
        .expect("lignes AI");
    let (mut compared, mut shown, mut checked) = (0, 0, 0);
    let mut gaps = Gaps::default();
    // Les états des derniers tours : (image de départ, ce que le haut montrait).
    let mut recent: Vec<(i64, Top)> = Vec::new();
    let mut dumps: Vec<i64> = std::fs::read_dir(&dumps_root)
        .map(|d| {
            d.filter_map(|e| {
                e.ok()?
                    .file_name()
                    .to_str()?
                    .strip_prefix("pause_")?
                    .parse()
                    .ok()
            })
            .collect()
        })
        .unwrap_or_default();
    dumps.sort_unstable();
    for (k, tour) in tours.iter().enumerate().skip(first) {
        let Some(ai) = tour.ai else { continue };
        if k == first {
            training.rand = Rand::from_seed(hex(ai[3]));
        }
        match &mut launch {
            Some(l) => l.tick(&mut training),
            None => {
                training.tick();
            }
        }
        if launch.as_ref().is_some_and(Launch::done) {
            launch = None;
        }
        scene.update_hud_with(&training, launch.as_ref());
        training.read_input(tour.read.unwrap_or(Buttons::NONE), false);
        // La place des deux Robos au début du tour suivant : la boucle fermée tient.
        if let Some(next) = tours.get(k + 1).filter(|n| n.start.len() == 2)
            && launch.is_none()
        {
            let foe = training.foe.as_ref().expect("adversaire");
            let ours = [
                training.mover.walker.position.raw(),
                foe.mover.walker.position.raw(),
            ];
            for (i, place) in ours.into_iter().enumerate() {
                let game = Bytes::robo(next.start[i]).vec(0x70).raw();
                assert_eq!(place, game, "Robo {i}, tour {k} (image {})", tour.image);
                checked += 1;
            }
        }
        recent.push((tour.image, Top::of(&scene, &training)));
        if recent.len() > 3 {
            recent.remove(0);
        }
        // Les relevés que ce tour est le dernier à pouvoir expliquer (le tour suivant part
        // après leur image − 2).
        let next_image = tours.get(k + 1).map_or(i64::MAX, |t| t.image);
        for &n in dumps
            .iter()
            .filter(|&&n| n - 2 >= tour.image && n - 2 < next_image)
        {
            let Some(dump) = read_dump(&dumps_root.join(format!("pause_{n}"))) else {
                continue;
            };
            compared += 1;
            let best = recent
                .iter()
                .rev()
                .map(|(_, top)| {
                    let mut g = Gaps::default();
                    let mut s = 0;
                    compare(top, &dump, n, &mut g, &mut s);
                    (g, s)
                })
                .min_by_key(|(g, _)| g.count.values().sum::<usize>())
                .expect("un tour");
            shown += best.1;
            for (kind, count) in best.0.count {
                *gaps.count.entry(kind).or_default() += count;
                gaps.first.entry(kind).or_insert(best.0.first[kind].clone());
            }
        }
    }
    eprintln!(
        "pause : {compared} relevés comparés ({shown} avec BG3 visible), {checked} places de Robos identiques"
    );
    for (kind, count) in &gaps.count {
        eprintln!("  {kind} : {count} écarts ; premier : {}", gaps.first[kind]);
    }
    assert!(compared > 0, "aucun relevé dans {DUMPS}");
    assert!(gaps.count.is_empty(), "menu de pause : écarts");
}

/// Ce que le haut montrait après un tour : registres, OAM, palettes, mémoires.
struct Top {
    regs: hadron_raster::engine2d::Registers,
    oam: [[u16; 4]; 128],
    pal: Vec<u8>,
    bg: Vec<u8>,
    obj: Vec<u8>,
}

impl Top {
    fn of(
        scene: &hadron_client::software::SoftwareScene,
        training: &hadron_sim::training::Training,
    ) -> Self {
        let (pal, bg, obj) = scene.top_memory().expect("moteur du haut");
        Top {
            regs: scene.top_registers(training).expect("moteur du haut"),
            oam: scene.top_oam().expect("OAM du haut").entries,
            pal: pal.to_vec(),
            bg: bg[..0x2400].to_vec(),
            obj: obj.to_vec(),
        }
    }
}

fn compare(top: &Top, dump: &Dump, n: i64, gaps: &mut Gaps, shown: &mut usize) {
    let (regs, pal, bg, obj) = (&top.regs, &top.pal, &top.bg, &top.obj);

    // BG3 : visible, puis sa carte et sa loupe.
    let game_visible = u32_at(&dump.regs, 0) & (1 << 11) != 0;
    let ours_visible = regs.dispcnt & (1 << 11) != 0;
    if game_visible != ours_visible {
        gaps.add(
            "BG3 visible",
            format!("image {n} : nous {ours_visible}, jeu {game_visible}"),
        );
    } else if game_visible {
        *shown += 1;
        let a = regs.affine[1];
        let ours = (
            regs.bgcnt[3],
            [a.pa as u16, a.pb as u16, a.pc as u16, a.pd as u16],
            (a.x as u32) & 0x0FFF_FFFF,
            (a.y as u32) & 0x0FFF_FFFF,
        );
        let game = (
            u16_at(&dump.regs, 0x0E),
            [0x30, 0x32, 0x34, 0x36].map(|o| u16_at(&dump.regs, o)),
            u32_at(&dump.regs, 0x38) & 0x0FFF_FFFF,
            u32_at(&dump.regs, 0x3C) & 0x0FFF_FFFF,
        );
        if ours != game {
            gaps.add(
                "BG3",
                format!("image {n} :\n    nous {ours:X?}\n    jeu  {game:X?}"),
            );
        }
    }

    // L'OAM du haut, cases 0 à 125 : une case cachée ne compare que son attribut 0.
    for i in 0..126 {
        let game = [0, 2, 4].map(|o| u16_at(&dump.oam, 8 * i + o));
        let ours = [top.oam[i][0], top.oam[i][1], top.oam[i][2]];
        // Une case cachée : attribut 0 = `0x00C0` (y = 192), le seul mot récrit.
        let hidden = |a0: u16| a0 == 0x00C0;
        let same = if hidden(game[0]) || hidden(ours[0]) {
            game[0] == ours[0]
        } else {
            game == ours
        };
        if !same {
            let kind = if i < 40 { "OAM texte" } else { "OAM HUD" };
            gaps.add(
                kind,
                format!("image {n}, case {i} : nous {ours:04X?}, jeu {game:04X?}"),
            );
        }
    }

    // La mémoire des sprites du haut (16 Kio). `PAUSE_DUMP=1` : la nôtre écrite dans
    // `out/hadron/pause/ours_<image>.bin` à chaque écart, pour l'examiner.
    if let Some(at) = (0..obj.len().min(dump.obj.len())).find(|&i| obj[i] != dump.obj[i]) {
        if std::env::var("PAUSE_DUMP").is_ok() {
            let dir = repo_root().join("out/hadron/pause");
            let _ = std::fs::create_dir_all(&dir);
            let _ = std::fs::write(dir.join(format!("ours_{n}.bin")), obj);
        }
        let diff = (0..obj.len().min(dump.obj.len()))
            .filter(|&i| obj[i] != dump.obj[i])
            .count();
        gaps.add(
            "mémoire des sprites",
            format!(
                "image {n} : {diff} octets, le premier en {at:#06X} (tuile {})",
                at / 32
            ),
        );
    }
    // La mémoire des fonds du menu (tuiles et deux cartes, 0 à 0x2400).
    if let Some(at) = (0..0x2400).find(|&i| bg[i] != dump.bg[i]) {
        gaps.add(
            "mémoire des fonds",
            format!("image {n} : premier écart en {at:#06X}"),
        );
    }
    // Les couleurs du menu : fonds 128 à 255, sprites n° 14.
    if pal[0x100..0x200] != dump.pal[0x100..0x200] || pal[0x3C0..0x3E0] != dump.pal[0x3C0..0x3E0] {
        gaps.add("palettes", format!("image {n}"));
    }
}
