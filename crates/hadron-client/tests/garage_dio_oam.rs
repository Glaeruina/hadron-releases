//! Les sprites de *View Diorama* et de *Pose Robo* contre le jeu (EXP-067, Garage, G6 partie
//! d2) : aux états relevés pendant ces écrans, l'OAM du bas (le second gestionnaire de
//! `GaragePoseObjDraw`), les trois films rejoués tour par tour par la simulation (comme le juge
//! de la logique : l'os saisi, la place et la base du Robo lus dans le film).
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use hadron_client::garage_dio::DioDraw;
use hadron_client::hud2d::Oam;
use hadron_sim::adventure::Pad;
use hadron_sim::garage::{Garage, Touch};

use std::sync::Arc;

use crate::battle_data_top::{hidden, read_bytes};
use crate::files::{repo_root, rom};
use crate::items_replay::game_oam;

const FILMS: [&str; 3] = ["diorama", "diorama_list", "diorama_pose"];

/// La police et les deux questions (`msg_system` `0xB8` « Reset pose? », `0xC6` « Reset
/// camera? »).
pub struct Texts {
    pub font: hadron_formats::Font,
    pub questions: [String; 2],
    pub system: Vec<String>,
}

impl Texts {
    pub fn load(rom: &hadron_rom::Rom) -> Self {
        let font = hadron_formats::read_font(
            &hadron_assets::plain_file(rom, hadron_assets::END_FONT).expect("police"),
        )
        .expect("police");
        let system = hadron_formats::read_messages(
            &hadron_assets::plain_file(rom, "msg/msg_system.cbmg").expect("messages"),
        )
        .expect("messages");
        Self {
            font,
            questions: [system[0xB8].text.clone(), system[0xC6].text.clone()],
            system: system.into_iter().map(|m| m.text).collect(),
        }
    }
}

/// Un tour du carnet.
#[derive(Default)]
pub struct DioTour {
    pub image: i64,
    pub flushed: Option<i64>,
    pub frames: i32,
    pub held: u16,
    pub touch: Vec<i64>,
    pub rand: u32,
    pub watch: Vec<(String, Vec<u8>)>,
}

/// Le carnet : le départ, les drapeaux, les séances.
pub fn read_dio_log(text: &str) -> (i64, Vec<Vec<u8>>, Vec<Vec<DioTour>>) {
    let (mut base, mut flags, mut sessions) = (0, Vec::new(), Vec::new());
    let mut cur: Option<Vec<DioTour>> = None;
    for line in text.lines() {
        let f: Vec<&str> = line.split(';').collect();
        let last = cur.as_mut().and_then(|s| s.last_mut());
        match (f[0], last) {
            ("#", _) if f.get(1) == Some(&"départ") => base = f[2].parse().unwrap(),
            ("D", _) => flags.push(
                f[2..]
                    .iter()
                    .map(|v| u8::from_str_radix(v, 16).unwrap())
                    .collect(),
            ),
            ("V", _) => cur = Some(Vec::new()),
            ("T", _) => cur.as_mut().unwrap().push(DioTour {
                image: f[1].parse().unwrap(),
                frames: f[f.len() - 1].parse().unwrap(),
                ..DioTour::default()
            }),
            ("G", Some(t)) => t.held = u16::from_str_radix(f[4], 16).unwrap(),
            ("P", Some(t)) => t.touch = f[1..].iter().map(|v| v.parse().unwrap()).collect(),
            ("N", Some(t)) => t.rand = u32::from_str_radix(f[1], 16).unwrap(),
            ("R", Some(t)) => {
                if t.flushed.is_none() {
                    t.flushed = Some(f[1].parse().unwrap());
                }
            }
            ("DW", Some(t)) => t.watch.push((
                f[2].to_owned(),
                (0..f[3].len())
                    .step_by(2)
                    .map(|k| u8::from_str_radix(&f[3][k..k + 2], 16).unwrap())
                    .collect(),
            )),
            ("E", _) => sessions.push(cur.take().unwrap()),
            _ => {}
        }
    }
    (base, flags, sessions)
}

/// Le chercheur du film : l'os saisi et le point saisi.
pub struct FilmPicker(pub Option<(usize, [i32; 3])>);

impl hadron_sim::garage::polish::Picker for FilmPicker {
    fn pick(&mut self, _: &hadron_sim::garage::polish::Polish, _: i32, _: i32) -> Option<u16> {
        None
    }
    fn pick_pose(
        &mut self,
        _: &hadron_sim::garage::pose_robo::PoseRobo,
        _: &hadron_sim::garage::pose_edit::GestureCam,
        _: i32,
        _: i32,
    ) -> Option<(usize, [i32; 3])> {
        self.0.take()
    }
}

pub fn film_grab(t: &DioTour) -> Option<(usize, [i32; 3])> {
    let (_, b) = t.watch.iter().find(|(z, _)| z == "pose")?;
    let w = |k: usize| i32::from_le_bytes(b[k..k + 4].try_into().unwrap());
    (w(0) & 0x8008 == 0x8008).then(|| (w(0x34) as usize, [w(0x38), w(0x3C), w(0x40)]))
}

pub fn words3(b: &[u8], at: usize) -> [i32; 3] {
    std::array::from_fn(|i| i32::from_le_bytes(b[at + 4 * i..at + 4 * i + 4].try_into().unwrap()))
}

/// Un tour rejoué : sa fin d'image ; si un écran de *Diorama* est ouvert, l'OAM des deux
/// écrans (haut, bas) ; la mémoire des sprites des deux moteurs (B, A).
pub struct Shot {
    pub end: i64,
    pub oam: Option<(Oam, Oam)>,
    pub obj: (Arc<Vec<u8>>, Arc<Vec<u8>>),
    /// Le défilement de BG1 du bas (`BG1HOFS`).
    pub bg1: u16,
}

/// Une séance rejouée par la simulation : `each` reçoit le Garage à la fin de chaque tour, et
/// ce tour du carnet. L'os saisi et le point saisi, la place et la base du Robo sont lus dans
/// le film (comme le juge de la logique).
pub fn replay_with(
    parts: &hadron_sim::garage::Parts,
    input: &hadron_sim::garage::PoseInput,
    tours: &[DioTour],
    mut each: impl FnMut(&Garage, &DioTour),
) {
    let mut garage = Garage::from_map(-16, [0; 5]).with_parts(parts.clone(), tours[0].rand);
    garage.enter(input.clone());
    let mut pad = Pad::default();
    for k in 0..tours.len() {
        let t = &tours[k];
        for u in tours.get(k + 1).into_iter().chain([t]) {
            if let Some((_, b)) = u.watch.iter().find(|(z, _)| z == "robo") {
                garage.robo_place = words3(b, 0);
                break;
            }
        }
        for u in tours.get(k + 1).into_iter().chain([t]) {
            if let Some((_, b)) = u.watch.iter().find(|(z, _)| z == "j0") {
                garage.robo_base = words3(b, 0xDC);
                break;
            }
        }
        let before = if k == 0 {
            t.frames
        } else {
            tours[k - 1].frames
        };
        pad.read(t.held, before as u16);
        let p = &t.touch;
        let touch = Touch {
            was_down: p[2] == 1,
            down: p[6] == 1,
            x: p[4] as i32,
            y: p[5] as i32,
        };
        let mut picker = FilmPicker(tours.get(k + 1).and_then(film_grab));
        garage.tour_picking(&mut pad, touch, (0, 0), t.frames, &mut picker);
        each(&garage, t);
    }
}

/// Une séance rejouée, tour par tour.
pub fn replay(
    parts: &hadron_sim::garage::Parts,
    input: &hadron_sim::garage::PoseInput,
    tours: &[DioTour],
    art: &hadron_assets::PoseObjArt,
    texts: &Texts,
) -> Vec<Shot> {
    let mut out = Vec::new();
    let mut draw = DioDraw::default();
    let mut obj_a = vec![0u8; 0x20000];
    let mut shared = Arc::new(obj_a.clone());
    let mut obj_b = vec![0u8; 0x20000];
    let mut shared_b = Arc::new(obj_b.clone());
    replay_with(parts, input, tours, |garage, t| {
        if garage.dio.is_none() {
            draw = DioDraw::default();
        }
        let oam = garage.dio.as_ref().map(|d| {
            let questions = (texts.questions[0].as_str(), texts.questions[1].as_str());
            if draw.update_text(d, garage.state, &mut obj_a, &texts.font, questions) {
                shared = Arc::new(obj_a.clone());
            }
            let mut oam = Oam::default();
            oam.begin(0, 0x20);
            draw.draw_bottom(d, art, &mut oam, t.frames);
            oam.finish();
            draw.text.build_oam(&mut oam);
            if draw.update_top_text(d, &mut obj_b, &texts.font, &texts.system) {
                shared_b = Arc::new(obj_b.clone());
            }
            let mut top = Oam::default();
            top.begin(0, 0x30);
            draw.draw_top(d, art, &mut top);
            top.finish();
            draw.top_text.build_oam(&mut top);
            (top, oam)
        });
        out.push(Shot {
            end: t.flushed.unwrap_or(t.image),
            oam,
            obj: (shared_b.clone(), shared.clone()),
            bg1: garage.view.bg1_scroll,
        });
    });
    out
}

#[test]
fn the_diorama_sprites_are_drawn_like_the_game() {
    let Some(rom) = rom() else { return };
    let art = hadron_assets::load_pose_obj(rom).expect("sprites de la pose");
    let texts = Texts::load(rom);
    let Some(input) = crate::garage_dio_input::pose_input(rom) else {
        return;
    };
    let (mut judged, mut bad, mut bad_scroll) = (0, [0, 0], 0);
    for film in FILMS {
        let dir = repo_root().join("traces/menus/garage").join(film);
        let Ok(text) = std::fs::read_to_string(dir.join("garage.log")) else {
            eprintln!("{} absent : test ignoré.", dir.display());
            return;
        };
        let (base, flags, sessions) = read_dio_log(&text);
        let (mut parts, _) =
            crate::garage_cus_oam::film_parts(rom, &flags[..6.min(flags.len())], false);
        crate::garage_dio_input::film_dioramas(rom, &mut parts, film);
        for tours in &sessions {
            let shots = replay(&parts, &input, tours, &art, &texts);
            for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
                let name = e.file_name().into_string().unwrap_or_default();
                let Some(n) = name
                    .strip_prefix("garage_")
                    .and_then(|n| n.parse::<i64>().ok())
                else {
                    continue;
                };
                let n = n - base;
                let Some(Shot {
                    oam: Some(ours),
                    obj,
                    bg1,
                    ..
                }) = shots.iter().rev().find(|s| s.end < n)
                else {
                    continue;
                };
                let oam = std::fs::read(e.path().join("oam.bin")).expect("OAM relevée");
                let shown = |x: &[[u16; 4]; 128]| -> Vec<[u16; 3]> {
                    x.iter()
                        .filter(|e| !hidden(&e[..]))
                        .map(|e| [e[0], e[1], e[2]])
                        .collect()
                };
                judged += 1;
                let regs = std::fs::read(e.path().join("regs_A.bin")).expect("registres");
                let hofs = u16::from_le_bytes([regs[0x14], regs[0x15]]);
                if hofs != *bg1 {
                    bad_scroll += 1;
                    eprintln!("{film} {n} : BG1HOFS jeu {hofs}, nous {bg1}");
                }
                // Le haut (moteur B, textes dès la case `0x30`), le bas (moteur A, dès `0x20`).
                for (k, (top, ours, ours_obj, file, text)) in [
                    (true, &ours.0, &obj.0, "obj_b.bin", 0x30..0x80),
                    (false, &ours.1, &obj.1, "obj_a.bin", 0x20..0x80),
                ]
                .into_iter()
                .enumerate()
                {
                    let game = game_oam(&oam, top);
                    let (g, o) = (shown(&game), shown(&ours.entries));
                    let vram = std::fs::read(e.path().join(file)).expect("mémoire des sprites");
                    let tiles: Vec<_> = read_bytes(&game, text)
                        .into_iter()
                        .filter(|r| vram.get(r.clone()) != ours_obj.get(r.clone()))
                        .collect();
                    if g != o || !tiles.is_empty() {
                        bad[k] += 1;
                        if bad[k] <= 4 {
                            eprintln!(
                                "{film} {n} {} : tuiles du texte {:x?}\n   jeu {g:x?}\n   nous {o:x?}",
                                if top { "haut" } else { "bas" },
                                &tiles[..tiles.len().min(3)]
                            );
                        }
                    }
                }
            }
        }
    }
    eprintln!(
        "{judged} états de Diorama : OAM du haut identique sur {}, du bas sur {}",
        judged - bad[0],
        judged - bad[1]
    );
    assert!(judged > 20, "assez d'états jugés");
    assert_eq!(bad, [0, 0], "OAM différente du jeu");
    assert_eq!(bad_scroll, 0, "défilement de BG1 différent du jeu");
}
