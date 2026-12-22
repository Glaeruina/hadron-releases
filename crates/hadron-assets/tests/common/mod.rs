//! Ce que les tests du lancement (EXP-034) partagent : lire un dé, un Robo et une caméra du
//! jeu dans les lignes des relevés, et comparer. Aussi : répartir un balayage sur tous les
//! fils ([`par_map`]).
//!
//! Chaque test n'en prend qu'une partie : le reste serait signalé comme inutilisé, d'où
//! l'autorisation ci-dessous (limitée à ce module de tests).
#![allow(dead_code)]

pub mod director;
pub mod fight_log;
pub mod items_view;
pub mod kiosk_log;
pub mod map_return;
pub mod movie_log;
pub mod rivals;
pub mod stored;

use hadron_fx::{Angle, Fx32, Matrix33, Vec3};
use hadron_sim::camera::{Camera, CameraParams, CameraView, Subject};
use hadron_sim::die::Die;
use hadron_sim::rider::Rider;

pub fn hex(s: &str) -> u32 {
    u32::from_str_radix(s, 16).expect("hexadécimal")
}

// --- Les balayages sur tous les fils (intermède, palier 3) -------------------------------

/// Applique `work` à chaque élément de `items`, sur tous les cœurs de la machine ; les
/// résultats reviennent dans l'ordre de `items`. Une panique dans `work` est relancée telle
/// quelle, une fois tous les fils arrêtés.
pub fn par_map<T: Sync, R: Send>(items: &[T], work: impl Fn(&T) -> R + Sync) -> Vec<R> {
    use std::sync::atomic::{AtomicUsize, Ordering};
    // Le rang du prochain élément à prendre : un fil qui a fini prend le suivant.
    let next = AtomicUsize::new(0);
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    let mut done: Vec<(usize, R)> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..threads.min(items.len()))
            .map(|_| {
                scope.spawn(|| {
                    let mut mine = Vec::new();
                    loop {
                        let i = next.fetch_add(1, Ordering::Relaxed);
                        let Some(item) = items.get(i) else { break mine };
                        mine.push((i, work(item)));
                    }
                })
            })
            .collect();
        workers
            .into_iter()
            .flat_map(|w| {
                w.join()
                    .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
            })
            .collect()
    });
    done.sort_unstable_by_key(|(i, _)| *i);
    done.into_iter().map(|(_, r)| r).collect()
}

#[test]
fn par_map_keeps_the_order() {
    let items: Vec<u32> = (0..1000).collect();
    let doubled: Vec<u32> = items.iter().map(|x| 2 * x).collect();
    assert_eq!(par_map(&items, |x| 2 * x), doubled);
    assert!(par_map(&[] as &[u32], |x| *x).is_empty());
}

// --- Le dé (`0x1EC` octets, lignes `D`) -------------------------------------------------

/// Le dé du jeu, en octets.
pub struct Dump(Vec<u8>);

impl Dump {
    pub fn parse(words: &[&str]) -> Self {
        Self(words.iter().flat_map(|w| hex(w).to_le_bytes()).collect())
    }
    pub fn u8(&self, at: usize) -> u8 {
        self.0[at]
    }
    pub fn u16(&self, at: usize) -> u16 {
        u16::from_le_bytes([self.0[at], self.0[at + 1]])
    }
    pub fn i32(&self, at: usize) -> i32 {
        i32::from_le_bytes(self.0[at..at + 4].try_into().expect("4 octets"))
    }
    pub fn vec(&self, at: usize) -> Vec3 {
        Vec3::from_raw([self.i32(at), self.i32(at + 4), self.i32(at + 8)])
    }
    pub fn matrix(&self, at: usize) -> Matrix33 {
        Matrix33(std::array::from_fn(|i| self.i32(at + 4 * i)))
    }
}

/// Les écarts entre notre dé et celui du jeu : (champ, nous, jeu). La place de repos n'est
/// comparée qu'avant le tir (après, le canon disparaît en flottants : affichage).
pub fn die_differences(d: &Die, g: &Dump) -> Vec<(&'static str, String, String)> {
    let mut out = Vec::new();
    let mut check = |name: &'static str, ours: String, game: String| {
        if ours != game {
            out.push((name, ours, game));
        }
    };
    let f = |v: &dyn std::fmt::Debug| format!("{v:?}");
    check("position +0x00", f(&d.position), f(&g.vec(0x00)));
    if g.i32(0xD8) < 4 {
        check("repos +0x0C", f(&d.rest), f(&g.vec(0x0C)));
    }
    check("vitesse +0x18", f(&d.velocity), f(&g.vec(0x18)));
    check(
        "amorti +0x24",
        f(&d.damping.to_bits()),
        f(&(g.i32(0x24) as u32)),
    );
    check(
        "angles +0x28 +0x2C",
        f(&d.tilt_angles),
        f(&[g.u16(0x28), g.u16(0x2C)]),
    );
    check(
        "+0x2A +0x2E",
        f(&d.tilt_pads),
        f(&[g.u16(0x2A), g.u16(0x2E)]),
    );
    check(
        "rotation +0x30 +0x34",
        f(&d.spin.map(f32::to_bits)),
        f(&[g.i32(0x30) as u32, g.i32(0x34) as u32]),
    );
    check(
        "échelle +0x38",
        f(&d.scale),
        f(&[g.i32(0x38), g.i32(0x3C), g.i32(0x40)]),
    );
    check("rayon +0x44", f(&d.radius), f(&g.i32(0x44)));
    check("cible +0x48", f(&d.scale_target), f(&g.i32(0x48)));
    check("joueur +0x4C", f(&d.flags), f(&g.u8(0x4C)));
    check("face +0x4D", f(&d.face), f(&(g.u8(0x4D) as i8)));
    check("inclinaison +0x50", f(&d.tilt), f(&g.matrix(0x50)));
    check("façon +0x74", f(&d.turning), f(&g.u8(0x74)));
    check("rebonds +0x75", f(&d.bounces), f(&g.u8(0x75)));
    check("+0x76", f(&d.pad_76), f(&[g.u8(0x76), g.u8(0x77)]));
    check("puissant +0x78", f(&d.boosted), f(&g.i32(0x78)));
    check("orientation +0x7C", f(&d.orientation), f(&g.matrix(0x7C)));
    check("base +0xA0", f(&d.base), f(&g.matrix(0xA0)));
    check("axe +0xC4", f(&d.axis), f(&g.vec(0xC4)));
    check("angle +0xD0", f(&d.spin_angle), f(&g.u16(0xD0)));
    check("minuteur +0xD4", f(&d.timer), f(&g.u16(0xD4)));
    check("attente +0xD6", f(&d.wait), f(&g.u16(0xD6)));
    check("mode +0xD8", f(&d.mode), f(&g.i32(0xD8)));
    check("actif +0xDC", f(&i32::from(d.active)), f(&g.i32(0xDC)));
    check("normale +0xE4", f(&d.normal), f(&g.vec(0xE4)));
    out
}

// --- Le Robo (lignes `R` : `S + 0x000..0x140`, `+0x2F0..0x380`, `+0x3A90..0x3AD0`) ------

/// Les décalages des mots d'une ligne `R`, dans l'ordre du relevé.
fn robo_offsets() -> Vec<usize> {
    (0x000..0x140)
        .step_by(4)
        .chain((0x2F0..0x380).step_by(4))
        .chain((0x3A90..0x3AD0).step_by(4))
        .collect()
}

/// Un objet du jeu, en octets, adressé par son décalage d'origine.
pub struct Bytes(std::collections::BTreeMap<usize, u8>);

impl Bytes {
    pub fn robo(words: &[&str]) -> Self {
        let mut map = std::collections::BTreeMap::new();
        for (off, w) in robo_offsets().into_iter().zip(words) {
            for (i, b) in hex(w).to_le_bytes().into_iter().enumerate() {
                map.insert(off + i, b);
            }
        }
        Self(map)
    }
    pub fn die(words: &[&str]) -> Self {
        let mut map = std::collections::BTreeMap::new();
        for (k, w) in words.iter().enumerate() {
            for (i, b) in hex(w).to_le_bytes().into_iter().enumerate() {
                map.insert(4 * k + i, b);
            }
        }
        Self(map)
    }
    pub fn u8(&self, at: usize) -> u8 {
        self.0[&at]
    }
    pub fn u16(&self, at: usize) -> u16 {
        u16::from_le_bytes([self.u8(at), self.u8(at + 1)])
    }
    pub fn i32(&self, at: usize) -> i32 {
        i32::from_le_bytes([
            self.u8(at),
            self.u8(at + 1),
            self.u8(at + 2),
            self.u8(at + 3),
        ])
    }
    pub fn vec(&self, at: usize) -> Vec3 {
        Vec3::from_raw([self.i32(at), self.i32(at + 4), self.i32(at + 8)])
    }
    pub fn matrix(&self, at: usize) -> Matrix33 {
        Matrix33(std::array::from_fn(|i| self.i32(at + 4 * i)))
    }
}

/// Le Robo du jeu, vu comme un [`Rider`].
pub fn rider_from(g: &Bytes) -> Rider {
    Rider {
        ground_flag: g.u8(1),
        aboard: g.u8(2) as i8,
        position: g.vec(0x70),
        previous: g.vec(0x88),
        direction: g.vec(0x94),
        look: g.vec(0xF4),
        rotation: g.matrix(0x104),
        state: g.i32(0x48),
        dice_animation: g.i32(0x4C),
        animation_state: g.i32(0x54),
        clock: g.i32(0x5C),
        boost: g.i32(0x60),
        held_before: g.u16(0x16),
        marker: g.u16(0x28) as i16,
        skip: g.u16(0x376) as i16,
        center: g.vec(0x308),
        pelvis: g.vec(0x314),
    }
}

/// Le dé du jeu, réduit aux champs que le Robo lit (position, rayon, orientation, face, mode).
pub fn die_from(g: &Bytes) -> Die {
    let mut die = Die::new(0, Fx32::from_raw(0x3800));
    die.position = g.vec(0x00);
    die.radius = g.i32(0x44);
    die.orientation = g.matrix(0x7C);
    die.face = g.u8(0x4D) as i8;
    die.mode = g.i32(0xD8);
    die
}

// --- La caméra (lignes `C` et `E` : 38 mots décimaux de la fiche) ------------------------

/// Premier mot de la fiche dans une ligne `C` (entrée) et dans une ligne `E` (sortie).
pub const C_WORDS: usize = 19;
pub const E_WORDS: usize = 4;

pub fn camera_words(f: &[&str], from: usize) -> Vec<i32> {
    f[from..from + 38]
        .iter()
        .map(|w| w.parse::<i64>().expect("nombre") as i32)
        .collect()
}

fn vec3(w: &[i32], offset: usize) -> Vec3 {
    let i = offset / 4;
    Vec3::from_raw([w[i], w[i + 1], w[i + 2]])
}

fn half(w: &[i32], offset: usize) -> u16 {
    let word = w[offset / 4] as u32;
    if offset.is_multiple_of(4) {
        word as u16
    } else {
        (word >> 16) as u16
    }
}

/// La caméra du jeu, depuis les 38 mots de sa fiche.
pub fn camera_from(w: &[i32]) -> Camera {
    Camera {
        eye: vec3(w, 0x14),
        target: vec3(w, 0x20),
        pitch: Angle::from_raw(half(w, 0x78)),
        angle: Angle::from_raw(half(w, 0x72)),
        yaw: Angle::from_raw(half(w, 0x76)),
        yaw_speed: half(w, 0x88) as i16,
        distance: Fx32::from_raw(w[0x6C / 4]),
        view: CameraView::Overhead,
        fade: Fx32::from_raw(w[0x90 / 4]),
        clock: Fx32::from_raw(w[0x8C / 4]),
    }
}

/// Les réglages d'une caméra, depuis une ligne `C` (mots de la fiche et bornes du lacet).
pub fn camera_params(f: &[&str]) -> CameraParams {
    let w = camera_words(f, C_WORDS);
    CameraParams {
        fov_sin: Fx32::from_raw(w[0]),
        fov_cos: Fx32::from_raw(w[1]),
        margin: Fx32::from_raw(w[0x94 / 4]),
        yaw_max: f[7].parse().expect("borne"),
        yaw_min: f[8].parse().expect("borne"),
    }
}

/// Ce que les modes écrivent : œil, point visé, angle, lacet, vitesse du lacet, horloge,
/// `cam + 0x6C`.
pub fn camera_observed(c: &Camera) -> [i32; 11] {
    let [ex, ey, ez] = c.eye.raw();
    let [tx, ty, tz] = c.target.raw();
    [
        ex,
        ey,
        ez,
        tx,
        ty,
        tz,
        i32::from(c.angle.raw()),
        i32::from(c.yaw.raw()),
        i32::from(c.yaw_speed),
        c.clock.raw(),
        c.distance.raw(),
    ]
}

/// Un Robo d'une ligne `C`, à partir du champ `from` : pieds (x, y, z) et hauteur visée.
pub fn subject(f: &[&str], from: usize) -> Subject {
    let n = |i: usize| f[from + i].parse::<i32>().expect("nombre");
    Subject {
        position: Vec3::from_raw([n(0), n(1), n(2)]),
        height: Fx32::from_raw(n(3)),
    }
}

/// La partie **en mémoire** au départ des vrais combats relevés (`save_dump.lua` depuis
/// `vrai-combat-depart.State`, EXP-066 : `traces/save/vrai-combat-depart/game.bin`) ; `None` (et
/// un message) si elle manque. Ses compteurs de saleté sont ceux d'EXP-063 (corps 3 275,
/// pistolet 3 553, bombe 3 317, pod 3 311, jambes 3 265, tous au niveau 1) : partis propres, le
/// pistolet puis le corps s'assombrissaient trop tard.
pub fn combat_save() -> Option<hadron_formats::Save> {
    let path = crate::files::repo_root().join("traces/save/vrai-combat-depart/game.bin");
    let Ok(bytes) = std::fs::read(&path) else {
        eprintln!("{} absent : test ignoré.", path.display());
        return None;
    };
    let game = hadron_formats::read_exact(&bytes, bytes.len()).expect("bloc de partie");
    Some(hadron_formats::Save {
        system: None,
        game: Some(game),
        records: None,
        broken: false,
    })
}

/// Pose la saleté de départ de la sauvegarde [`combat_save`] sur notre Robo équipé de
/// `loadout`, comme le client ([`hadron_assets::StartDirt`]) ; `None` si la sauvegarde manque.
pub fn apply_save_dirt(
    rom: &hadron_rom::Rom,
    training: &mut hadron_sim::training::Training,
    loadout: &hadron_assets::Loadout,
) -> Option<()> {
    let save = combat_save()?;
    if let Some(fusion) = training.fusion.as_mut() {
        hadron_assets::StartDirt::of(rom, save.game.as_ref()?, loadout).apply(fusion);
    }
    Some(())
}

/// La sauvegarde du relevé de la carte (`traces/save/sram.bin`, `save_dump.lua` depuis
/// `explo-map.State`, EXP-066) ; `None` (et un message) si elle manque.
pub fn dumped_save() -> Option<hadron_formats::Save> {
    let path = crate::files::repo_root().join("traces/save/sram.bin");
    let Ok(bytes) = std::fs::read(&path) else {
        eprintln!("{} absent : test ignoré.", path.display());
        return None;
    };
    Some(hadron_formats::read_save(&bytes).expect("sauvegarde lisible"))
}

/// Le nom du joueur de la sauvegarde du développeur (`rom/cra-usa.sav`, non versionnée) : celui que
/// les films tapent et que les relevés montrent, lu là pour que le dépôt ne le contienne pas.
pub fn developer_name(rom: &hadron_rom::Rom) -> Option<String> {
    let bytes = std::fs::read(crate::files::repo_root().join("rom/cra-usa.sav")).ok()?;
    let save = hadron_formats::read_save(&bytes).expect("sauvegarde lisible");
    Some(
        hadron_assets::read_saved_game(rom, &save)
            .expect("partie")
            .player
            .0,
    )
}

/// Le résumé de la sauvegarde du relevé de la carte, pour la carte.
pub fn dumped_saved_game(rom: &hadron_rom::Rom) -> Option<hadron_assets::SavedGame> {
    Some(hadron_assets::read_saved_game(rom, &dumped_save()?).expect("partie de la sauvegarde"))
}

/// Le carnet des tours de l'écran System (`system_film.lua`, EXP-067, partie c).
pub const SYSTEM_TOURS_LOG: &str = "traces/menus/system_tours/system_film.log";

/// Un tour relevé : son image, l'écran, les fondus, la manette, les sons demandés avant lui.
#[derive(Default)]
pub struct SystemTour {
    pub image: i64,
    pub screen: Vec<i64>,
    pub fades: Vec<Vec<i64>>,
    pub pad: Vec<u16>,
    pub sounds: Vec<u8>,
    /// L'image de sa fin d'image (`FrameEnd`, après l'attente des VBlank : ligne `R`).
    pub frame_end: i64,
}

/// Les séances du carnet : leurs tours, et l'image de leur fin.
pub fn system_sessions(text: &str) -> Vec<(Vec<SystemTour>, i64)> {
    let mut out = Vec::new();
    let mut tours: Vec<SystemTour> = Vec::new();
    let mut sounds = Vec::new();
    for line in text.lines() {
        let f: Vec<&str> = line.split(';').collect();
        let num = |i: usize| -> i64 { f[i].parse().expect("nombre") };
        match f[0] {
            "T" => tours.push(SystemTour {
                image: num(1),
                screen: (2..f.len()).map(num).collect(),
                sounds: std::mem::take(&mut sounds),
                ..SystemTour::default()
            }),
            "F" => tours
                .last_mut()
                .expect("tour")
                .fades
                .push((1..f.len()).map(num).collect()),
            "G" => {
                tours.last_mut().expect("tour").pad = f[1..]
                    .iter()
                    .map(|v| u16::from_str_radix(v, 16).expect("hex"))
                    .collect();
            }
            "S" => sounds.push(f[3].parse().expect("son")),
            "R" => tours.last_mut().expect("tour").frame_end = num(1),
            "E" => out.push((std::mem::take(&mut tours), num(1))),
            _ => {}
        }
    }
    out
}

/// Les carnets des trois films de Notes (EXP-067, partie c).
pub const NOTES_LOGS: [&str; 3] = [
    "traces/menus/notes/notes.log",
    "traces/menus/notes_unlock/notes.log",
    "traces/menus/notes_quick/notes.log",
];

/// Un tour relevé : son image, ses champs `T`, la manette (`G`), les sons et pages avant lui.
#[derive(Default)]
pub struct NotesTour {
    pub image: i64,
    /// L'image de sa fin d'image (`FrameEnd`, ligne `R` qui suit), 0 si absente.
    pub frame_end: i64,
    pub t: Vec<i64>,
    pub pad: Vec<u16>,
    pub sounds: Vec<u8>,
    pub cues: Vec<(u8, u8, u8)>,
}

/// Une séance : la mémoire de départ (`A`), la partie lue par la liste (`L`), ses tours, sa
/// sortie (`E`).
#[derive(Default)]
pub struct NotesSession {
    pub start: Vec<i64>,
    pub progress: Option<[i64; 4]>,
    pub tours: Vec<NotesTour>,
    pub exit: Option<i64>,
    /// L'image de la sortie (ligne `E` : l'entrée d'`AdviceScreenFree`).
    pub exit_image: i64,
}

fn notes_numbers(fields: &[&str]) -> Vec<i64> {
    fields.iter().map(|f| f.parse().expect("nombre")).collect()
}

/// Le carnet rangé en séances ; vrai si le relevé débloquait les entrées.
pub fn notes_sessions(text: &str) -> (Vec<NotesSession>, bool) {
    let mut out: Vec<NotesSession> = Vec::new();
    let mut unlock = false;
    let (mut sounds, mut cues) = (Vec::new(), Vec::new());
    for line in text.lines() {
        let f: Vec<&str> = line.split(';').collect();
        match f[0] {
            "#" if f.get(1) == Some(&"départ") => unlock = f.get(4) == Some(&"1"),
            "A" => out.push(NotesSession {
                start: notes_numbers(&f[2..]),
                ..NotesSession::default()
            }),
            "L" => {
                let s = out.last_mut().expect("séance");
                if s.progress.is_none() {
                    let v = notes_numbers(&f[2..6]);
                    s.progress = Some([v[0], v[1], v[2], v[3]]);
                }
            }
            "S" => sounds.push(f[3].parse().expect("son")),
            "C" => cues.push((
                f[2].parse().expect("son"),
                f[3].parse().expect("son"),
                f[4].parse().expect("son"),
            )),
            // Le dernier tour d'image d'`AdviceScreenFree`, après la sortie : sans logique.
            "T" if out.last().is_some_and(|s| s.exit.is_some()) => {}
            "T" => out.last_mut().expect("séance").tours.push(NotesTour {
                image: f[1].parse().expect("image"),
                t: notes_numbers(&f[2..]),
                sounds: std::mem::take(&mut sounds),
                cues: std::mem::take(&mut cues),
                ..NotesTour::default()
            }),
            "G" if out.last().is_some_and(|s| s.exit.is_some()) => {}
            "G" => {
                let tour = out
                    .last_mut()
                    .and_then(|s| s.tours.last_mut())
                    .expect("tour");
                tour.pad = f[1..]
                    .iter()
                    .map(|h| u16::from_str_radix(h, 16).expect("hex"))
                    .collect();
            }
            "R" => {
                if let Some(tour) = out
                    .last_mut()
                    .filter(|s| s.exit.is_none())
                    .and_then(|s| s.tours.last_mut())
                    .filter(|t| t.frame_end == 0)
                {
                    tour.frame_end = f[1].parse().expect("image");
                }
            }
            "E" => {
                let s = out.last_mut().expect("séance");
                s.exit = Some(f[2].parse().expect("code"));
                s.exit_image = f[1].parse().expect("image");
            }
            _ => {}
        }
    }
    (out, unlock)
}

/// La mémoire de l'écran depuis les 27 mots de la ligne `A`.
pub fn notes_state(w: &[i64]) -> hadron_sim::notes::AdviceState {
    let a = |k: usize| w[k] as i32;
    hadron_sim::notes::AdviceState {
        exit_value: a(0),
        level: a(1),
        list: [a(2), a(3), a(4), a(5)],
        chosen: [6, 7, 8, 9].map(|k| w[k] as u32),
        cursor: [a(12), a(13), a(14), a(15)],
        scroll: [a(16), a(17), a(18), a(19)],
        tabs: [a(20), a(22), a(24)],
        first_fc: a(26),
    }
}

/// Ce que la liste lit de la partie dans une séance : la ligne `L` du relevé, ou ce que
/// `notes_film.lua` écrit quand il débloque (`HADRON_UNLOCK=1`).
pub fn notes_progress(session: &NotesSession, unlock: bool) -> hadron_sim::notes::Progress {
    use hadron_sim::notes::Progress;
    if unlock {
        return Progress {
            day: 1000,
            var_38: 1,
            var_3b: 0x5555_5555,
            var_3c: 0x5555_5555,
            itm27: true,
            itm08: true,
        };
    }
    let [day, var_38, var_3b, var_3c] = session.progress.expect("ligne L");
    Progress {
        day: day as i32,
        var_38: var_38 as u32,
        var_3b: var_3b as u32,
        var_3c: var_3c as u32,
        ..Progress::default()
    }
}

/// L'écran dans l'ordre de la ligne `T` (sans le stylet, une entrée, ni `FramesSinceLastTick`).
pub fn notes_screen_line(s: &hadron_sim::notes::NotesScreen) -> Vec<i64> {
    let st = &s.state;
    let mut v = vec![i64::from(st.level)];
    for a in [&st.list, &st.cursor, &st.scroll] {
        v.extend(a.iter().map(|&x| i64::from(x)));
    }
    v.extend(st.tabs.iter().map(|&x| i64::from(x)));
    v.extend([s.shown, s.portrait, s.page, s.pages].map(i64::from));
    let l = &s.list;
    v.extend([l.count, l.visible, l.cursor, l.top, l.held_tours].map(i64::from));
    v.push(i64::from(s.se_flags));
    v
}

/// La ligne `T` relevée dans le même ordre.
pub fn notes_traced_line(t: &[i64]) -> Vec<i64> {
    let mut v = t[..20].to_vec();
    v.extend_from_slice(&t[21..27]);
    v
}

// L'écran-titre (EXP-068, partie d) : les états 2D des films `title_film.lua`.

/// Les films, depuis l'allumage (l'image de l'émulateur au départ du script : 1).
pub const TITLE_BASE: i64 = 1;
const TITLE_FILMS: [&str; 3] = [
    "traces/menus/title",
    "traces/menus/title_new",
    "traces/menus/title_press",
];

/// Les états relevés pendant une séance de l'écran-titre (de son premier tour, ligne `T`, à
/// sa fin, ligne `E`, ou à la fin du film).
pub fn title_states() -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    for film in TITLE_FILMS {
        let dir = crate::files::repo_root().join(film);
        let Ok(log) = std::fs::read_to_string(dir.join("title.log")) else {
            continue;
        };
        let mut sessions: Vec<(i64, i64)> = Vec::new();
        let mut open = false;
        for line in log.lines() {
            let f: Vec<&str> = line.split(';').collect();
            let image = || f[1].parse::<i64>().expect("image");
            match f[0] {
                "V" => open = true,
                "T" if open => {
                    sessions.push((image(), i64::MAX));
                    open = false;
                }
                "E" => sessions.last_mut().expect("séance").1 = image(),
                _ => {}
            }
        }
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut states: Vec<(i64, std::path::PathBuf)> = entries
            .flatten()
            .filter_map(|e| {
                let name = e.file_name().into_string().ok()?;
                let n: i64 = name.strip_prefix("title_")?.parse().ok()?;
                Some((n - TITLE_BASE, e.path()))
            })
            .filter(|(n, _)| sessions.iter().any(|&(a, e)| *n >= a && *n < e))
            .collect();
        states.sort();
        out.extend(states.into_iter().map(|(_, p)| p));
    }
    out
}
