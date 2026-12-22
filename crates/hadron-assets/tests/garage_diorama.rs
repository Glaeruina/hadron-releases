//! La colonne *Diorama* contre le jeu, tour par tour (EXP-067, Garage, G6 partie c) : les
//! carnets de `tools/bizhawk-lua/garage_film.lua` sur `garage_diorama.keys` (la sauvegarde du
//! développeur) et `garage_diorama_list.keys` (tous les dioramas possédés, `HADRON_DIORAMAS=1`).
//!
//! Chaque séance est rejouée par `hadron_sim::garage::Garage`. Avant chaque tour : la scène
//! (`T`), le générateur (`N`) et la manette (`G`) ; pendant le tour : les sons (`S`) ; à la fin
//! de la séance, les luminosités (`B`).
//!
//! Sans le relevé ou la ROM, le test l'annonce et s'arrête.

use hadron_sim::adventure::Pad;
use hadron_sim::garage::{Garage, Touch};

use crate::common::dumped_saved_game;
use crate::files::{rom, trace};
use crate::garage_customize::{GarageTour, changes, log_parts, parse, scene_line};
use crate::screen_sound::MusicLog;

/// Les carnets des deux films.
pub const LOGS: [&str; 3] = [
    "traces/menus/garage/diorama/garage.log",
    "traces/menus/garage/diorama_list/garage.log",
    "traces/menus/garage/diorama_pose/garage.log",
];

/// Les films de M6-c0, lot f (`garage_films.sh`, EXP-074) : les membres poussés contre le corps
/// (la contrainte), puis la pose spéciale de `LT_01` (tout débloqué) et de `SP_03` (porté d'office).
pub const POSE_LOGS: [&str; 5] = [
    "traces/menus/garage/drawers/garage.log",
    "traces/menus/garage/limits_a/garage.log",
    "traces/menus/garage/limits_b/garage.log",
    "traces/menus/garage/special/garage.log",
    "traces/menus/garage/special_jm/garage.log",
];

#[test]
fn diorama_follows_the_game() {
    for log_path in LOGS {
        follow(log_path);
    }
}

#[test]
fn limits_and_special_poses_follow_the_game() {
    for log_path in POSE_LOGS {
        follow(log_path);
    }
}

fn follow(log_path: &'static str) {
    let Some(rom) = rom() else { return };
    let Some(saved) = dumped_saved_game(rom) else {
        return;
    };
    let Some(save) = crate::common::dumped_save() else {
        return;
    };
    let game = save.game.as_ref().expect("partie");
    {
        let Some(text) = trace(log_path) else { return };
        // Un film fini dans le Garage : sa dernière séance, coupée à son dernier tour entier.
        let open = text.rfind("\nV;") > text.rfind("\nE;");
        let text = match text.rfind("\nT;").filter(|_| open) {
            Some(end) => format!("{}\nE;0", &text[..end]),
            None => text,
        };
        let log = parse(&text);
        let mut parts = log_parts(rom, game, &saved.loadout, &log, log_path);
        // `HADRON_DIORAMAS=1` : tous possédés, sauf les décors internes (`DIO_*`).
        if log_path.contains("diorama_list") || log_path.contains("drawers") {
            for line in &mut parts.dioramas.lines {
                if !line.file.starts_with("DIO_") {
                    line.flags = 0x0F;
                }
            }
        }
        let mut input = hadron_assets::pose_input(rom, game, &saved.loadout.body, &parts.dioramas)
            .expect("entrée de la pose");
        let mut compared = 0;
        let mut cams = 0;
        let mut bones = 0;
        for (n, (tours, bright)) in log.sessions.iter().enumerate() {
            let mut garage = Garage::from_map(-16, [0; 5]).with_parts(parts.clone(), tours[0].rand);
            garage.enter(input.clone());
            let mut body = parts.equipped[0];
            let played = play_session(
                &mut garage,
                tours,
                &format!("{log_path}, séance {n}"),
                !open || n + 1 < log.sessions.len(),
                &mut |_, tour, garage| {
                    // Un autre corps porté : son squelette, comme le client après le tour.
                    if garage.parts.equipped[0] != body {
                        body = garage.parts.equipped[0];
                        let file = &garage.parts.catalogs[0].lines[body].file;
                        let input = hadron_assets::pose_input(rom, game, file, &parts.dioramas);
                        garage.change_body(input.expect("entrée de la pose"));
                    }
                    let p = &tour.touch;
                    let touch = Touch {
                        was_down: p[2] == 1,
                        down: p[6] == 1,
                        x: p[4] as i32,
                        y: p[5] as i32,
                    };
                    (tour.pad[3], touch)
                },
            );
            compared += played.compared;
            cams += played.cams;
            bones += played.bones;
            // Le relevé du son a rejoué le premier film (la sauvegarde du développeur), et la
            // séance n'a pas été coupée avant sa fin.
            if log_path == LOGS[0] && played.steps.len() == tours.len() {
                let mut music = MusicLog::new(log.starts[n]);
                for (k, (tour, steps)) in tours.iter().zip(&played.steps).enumerate() {
                    music.add(k, tour.image, tours.get(k + 1).map(|t| t.image), steps);
                }
                music.check("garage_diorama", &format!("{log_path}, séance {n}"));
            }
            let shown = played.shown;
            // La séance suivante du film repart de ce que celle-ci a rangé.
            if let (Some(i), Some(decor)) = (&garage.pose_input, garage.decor()) {
                input = hadron_sim::garage::PoseInput { decor, ..i.clone() };
                parts.equipped = garage.parts.equipped;
                parts.diorama = garage.parts.diorama;
            }
            // La fiche d'équipement 0 écrite à la sortie : notre écriture sur le bloc de départ
            // du film, contre le bloc relevé à la fin (`map_film.lua`).
            let dir = std::path::Path::new(log_path).parent().expect("dossier");
            let start = trace_bytes(&dir.join("save_game.bin"));
            let end = trace_bytes(&dir.join("save_game_end.bin"));
            if let (Some(start), Some(end), Some(w)) = (start, end, garage.decor()) {
                let mut ours = start.clone();
                hadron_assets::store_decor(&mut ours, 0, &w, &garage.parts.dioramas);
                let range = 0xB28..0xB28 + 0x3D0;
                // Les noms des cinq pièces (+4 à +0x2B) : pas écrits par `store_decor`.
                let names = 0xB28 + 4..0xB28 + 0x2C;
                let last = !open && n + 1 == log.sessions.len();
                let wrong: Vec<String> = range
                    .clone()
                    .filter(|&k| last && ours[k] != end[k] && !names.contains(&k))
                    .map(|k| {
                        format!(
                            "+{:#X} : {:02X} au lieu de {:02X}",
                            k - 0xB28,
                            ours[k],
                            end[k]
                        )
                    })
                    .collect();
                assert!(
                    wrong.is_empty(),
                    "{log_path} : la fiche d'équipement, {wrong:?}"
                );
                let written = range.filter(|&k| start[k] != end[k]).count();
                eprintln!("{log_path} : fiche d'équipement identique ({written} octets écrits)");
            }
            let game_b = changes(bright.iter().copied());
            let ours_b = changes(shown);
            let n_b = game_b.len().min(ours_b.len());
            assert_eq!(ours_b[..n_b], game_b[..n_b], "{log_path} : luminosités");
        }
        eprintln!(
            "{log_path} : {compared} tours identiques au jeu, dont {cams} de la caméra et {bones} des os"
        );
    }
}

/// Ce qu'une séance a jugé : les tours, ceux de la caméra et des os, les luminosités montrées.
pub struct Played {
    pub compared: usize,
    pub cams: usize,
    pub bones: usize,
    pub shown: Vec<i32>,
    /// Les pas de son de chaque tour rejoué (musiques des maquettes, pile).
    pub steps: Vec<Vec<hadron_sim::part_view::SoundStep>>,
}

/// Rejoue la séance `tours` sur `garage`, tour par tour contre le carnet : scène, caméra et os
/// de *Diorama*, saisies, générateur, touches, sons, sortie. `input` donne la manette (mot brut)
/// et le stylet de chaque tour : ceux du carnet, ou ceux d'un enregistrement (démos, G7) ; `closed` :
/// la séance va jusqu'à la sortie du Garage.
pub fn play_session(
    garage: &mut Garage,
    tours: &[GarageTour],
    label: &str,
    closed: bool,
    input: &mut dyn FnMut(usize, &GarageTour, &mut Garage) -> (u16, Touch),
) -> Played {
    let mut compared = 0;
    let mut cams = 0;
    let mut bones = 0;
    let mut joints: Vec<Vec<u8>> = vec![Vec::new(); 20];
    let mut balls: Vec<Vec<u8>> = vec![Vec::new(); 4];
    let mut pad = Pad::default();
    let mut shown = vec![garage.fade.brightness()];
    let mut cam: Vec<u8> = Vec::new();
    let mut steps = Vec::new();
    for (k, tour) in tours.iter().enumerate() {
        let at = format!("{label}, tour {k} (image {})", tour.image);
        if let Ok(r) = std::env::var("HADRON_DEBUG") {
            let (a, b) = r.split_once('-').expect("a-b");
            if (a.parse().unwrap()..=b.parse().unwrap()).contains(&tour.image) {
                eprintln!(
                    "{} jeu {:?} nous {:?}",
                    tour.image,
                    &tour.t[2..6],
                    &scene_line(garage)[2..6]
                );
            }
        }
        assert_eq!(scene_line(garage), tour.t[..10], "{at} : scène");
        if let Some((_, b)) = tour.watch.iter().find(|(z, _)| z == "cam") {
            cam = b.clone();
        }
        // La base du Robo (la translation de la matrice de dessin de l'os 0) telle que
        // le dessin de ce tour la laisse : relevée au début du tour suivant.
        for t in tours.get(k + 1).into_iter().chain([tour]) {
            if let Some((_, b)) = t.watch.iter().find(|(z, _)| z == "robo") {
                garage.robo_place = std::array::from_fn(|i| {
                    i32::from_le_bytes(b[4 * i..4 * i + 4].try_into().expect("mot"))
                });
                break;
            }
        }
        for t in tours.get(k + 1).into_iter().chain([tour]) {
            if let Some((_, b)) = t.watch.iter().find(|(z, _)| z == "j0") {
                garage.robo_base = std::array::from_fn(|i| {
                    i32::from_le_bytes(b[0xDC + 4 * i..0xE0 + 4 * i].try_into().expect("mot"))
                });
                break;
            }
        }
        if let Some(d) = garage.dio.as_ref() {
            assert_eq!(cam_words(&d.cam), film_cam(&cam), "{at} : caméra");
            cams += 1;
        }
        for (z, b) in &tour.watch {
            if let Some(n) = z.strip_prefix('j').and_then(|n| n.parse::<usize>().ok()) {
                joints[n] = b.clone();
            }
        }
        if let (Some(d), Some((_, b))) = (
            garage.dio.as_ref(),
            tour.watch.iter().find(|(z, _)| z == "pose"),
        ) && let Some(g) = d.grab.as_ref()
        {
            let w = |k: usize| i32::from_le_bytes(b[k..k + 4].try_into().expect("mot"));
            assert_eq!(
                (g.handle, g.aim, g.plane),
                (
                    w(4) as usize,
                    [w(0x44), w(0x48), w(0x4C)],
                    [w(0x50), w(0x54), w(0x58)]
                ),
                "{at} : geste"
            );
        }
        // Les rotules : leur matrice, puis leur repos et leur quart de tour (chargés à l'ouverture).
        for (z, b) in &tour.watch {
            if let Some(n) = z.strip_prefix("ball").and_then(|n| n.parse::<usize>().ok()) {
                balls[n] = b.clone();
            }
        }
        if let (Some(_), Some(r), Some(i)) = (&garage.dio, &garage.pose_robo, &garage.pose_input) {
            for (n, b) in balls.iter().enumerate().filter(|(_, b)| !b.is_empty()) {
                let m = |at: usize| -> [i32; 12] {
                    std::array::from_fn(|k| {
                        i32::from_le_bytes(b[at + 4 * k..at + 4 * k + 4].try_into().expect("mot"))
                    })
                };
                if m(0x60) == [0; 12] {
                    continue;
                }
                assert_eq!(i.sockets[n].rest, m(0x60), "{at} : repos de la rotule {n}");
                assert_eq!(
                    i.sockets[n].turn,
                    m(0x90),
                    "{at} : quart de tour de la rotule {n}"
                );
                assert_eq!(r.sockets[n], m(0), "{at} : rotule {n}");
            }
        }
        // Dans une liste, le Robo du jeu porte le corps essayé : seule la vitrine le montre ;
        // à l'établi, il est sur l'autre socle.
        let menu = !garage.in_list && garage.polish.is_none();
        if let Some(r) = garage.pose_robo.as_ref().filter(|_| menu) {
            for (n, j) in joints.iter().enumerate() {
                if j.is_empty() || r.bones[n].flags & 1 == 0 {
                    continue;
                }
                assert_eq!(bone_words(&r.bones[n]), film_bone(j), "{at} : os {n}");
            }
            bones += 1;
        }
        assert_eq!(garage.rand.state(), tour.rand, "{at} : générateur");
        let frames = tour.t[10] as u16;
        let before = if k == 0 {
            frames
        } else {
            tours[k - 1].t[10] as u16
        };
        let (word, touch) = input(k, tour, garage);
        pad.read(word, before);
        assert_eq!(
            [pad.pressed, pad.released, pad.held],
            tour.pad[1..4],
            "{at} : touches"
        );
        // L'os saisi et le point d'impact, d'après le tour suivant du film.
        let mut picker = FilmPicker(tours.get(k + 1).and_then(film_grab));
        let ours = garage.tour_picking(&mut pad, touch, (0, 0), i32::from(frames), &mut picker);
        assert_eq!(ours.sounds, tour.sounds, "{at} : sons");
        let last = closed && k == tours.len() - 1;
        assert_eq!(ours.done, last, "{at} : sortie");
        steps.push(ours.music);
        shown.push(garage.fade.brightness());
        compared += 1;
    }
    Played {
        compared,
        cams,
        bones,
        shown,
        steps,
    }
}

/// La caméra comparée : œil, point visé, haut, rotation, distance, puis les 3 angles.
fn cam_words(c: &hadron_sim::garage::diorama::Cam) -> Vec<i64> {
    let mut v: Vec<i64> = vec![
        i64::from(c.ctrl_mode),
        i64::from(c.cam_mode),
        i64::from(c.latch.is_some()),
    ];
    v.extend(
        c.eye
            .iter()
            .chain(&c.target)
            .chain(&c.up)
            .chain(&c.rot)
            .map(|&x| i64::from(x)),
    );
    v.push(i64::from(c.distance));
    v.extend(c.angles[..3].iter().map(|&a| i64::from(a)));
    v
}

/// La même, lue dans la zone `cam` du carnet (contrôleur `+0x10` à `+0x64`).
fn film_cam(b: &[u8]) -> Vec<i64> {
    let w = |k: usize| i64::from(i32::from_le_bytes(b[k..k + 4].try_into().expect("mot")));
    let h = |k: usize| i64::from(u16::from_le_bytes(b[k..k + 2].try_into().expect("demi")));
    let mut v: Vec<i64> = vec![w(0), w(4), w(8)];
    v.extend((0..19).map(|i| w(0x10 + 4 * i)));
    // Le 4e angle : un reste de pile du jeu pendant la rotation au stylet
    // (`RotTweenLerpAngles` n'en mélange que trois), jamais lu.
    v.extend((0..3).map(|i| h(0x5C + 2 * i)));
    v
}

/// Un os comparé : rotation, angles, matrice de dessin, dernière bonne pose de la contrainte.
fn bone_words(b: &hadron_sim::garage::pose_robo::Bone) -> Vec<i64> {
    let mut v: Vec<i64> = b.rot.iter().map(|&x| i64::from(x)).collect();
    v.extend(b.angles.iter().map(|&a| i64::from(a)));
    v.extend(b.draw.iter().map(|&x| i64::from(x)));
    v.extend(b.good_rot.iter().map(|&x| i64::from(x)));
    v.extend(b.good_angles.iter().map(|&a| i64::from(a)));
    v
}

/// Le même, lu dans la zone `j<n>` du carnet (`+0x8C`, `+0xB0`, `+0xB8`, `+0x17C`, `+0x1A0`).
fn film_bone(b: &[u8]) -> Vec<i64> {
    let w = |k: usize| i64::from(i32::from_le_bytes(b[k..k + 4].try_into().expect("mot")));
    let h = |k: usize| i64::from(u16::from_le_bytes(b[k..k + 2].try_into().expect("demi")));
    let mut v: Vec<i64> = (0..9).map(|i| w(0x8C + 4 * i)).collect();
    v.extend((0..4).map(|i| h(0xB0 + 2 * i)));
    v.extend((0..12).map(|i| w(0xB8 + 4 * i)));
    v.extend((0..9).map(|i| w(0x17C + 4 * i)));
    v.extend((0..4).map(|i| h(0x1A0 + 2 * i)));
    v
}

/// Le chercheur du film : l'os saisi (`+0x130`) et le point saisi (`+0x134`).
struct FilmPicker(Option<(usize, [i32; 3])>);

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

/// La saisie que montre un tour du film : un geste qui commence (`+0xFC`, bits `0x8008`).
fn film_grab(t: &crate::garage_customize::GarageTour) -> Option<(usize, [i32; 3])> {
    let (_, b) = t.watch.iter().find(|(z, _)| z == "pose")?;
    let w = |k: usize| i32::from_le_bytes(b[k..k + 4].try_into().expect("mot"));
    if w(0) & 0x8008 != 0x8008 {
        return None;
    }
    Some((w(0x34) as usize, [w(0x38), w(0x3C), w(0x40)]))
}

/// Un fichier binaire des relevés (absent : `None`).
fn trace_bytes(path: &std::path::Path) -> Option<Vec<u8>> {
    std::fs::read(crate::files::repo_root().join(path)).ok()
}
