//! La vitrine de *Customize* contre le jeu (EXP-067, Garage, G2 parties d5b et d5d) : les
//! séances de `garage_customize.keys` (carnets `garage.log` de `garage_film.lua`) rejouées par
//! `hadron_sim::garage::Garage`, et la caméra des menus relevée à chaque image par
//! `garage_cus_view.lua` (`garage_cus_view.log`, lignes `K`), sur le même film ; à chaque tour,
//! la file de tâches (`Q`) et l'état du Robo (`S` : pièces, bits, pose, animations).
//!
//! Les cadrages du corps et des jambes viennent des tailles des corps ; les points visés du
//! gun, de la bombe et du pod (un os du corps posé, calculé par le client avec les modèles)
//! sont pris où la caméra du jeu arrive, comme le juge de Battle Data : leur calcul est jugé
//! avec le dessin (d5d).
//!
//! Sans le relevé ou la ROM, le test l'annonce et s'arrête.

use hadron_sim::adventure::Pad;
use hadron_sim::garage::{Garage, Touch};

use crate::common::{dumped_save, dumped_saved_game};
use crate::files::{rom, trace};
use crate::garage_customize::{GarageTour, log_parts, parse};

/// (carnet de la logique, relevé de la vitrine) du même film.
const FILMS: [(&str, &str); 2] = [
    (
        "traces/menus/garage/customize/garage.log",
        "traces/menus/garage/cus_view/garage_cus_view.log",
    ),
    (
        "traces/menus/garage/customize_unlock/garage.log",
        "traces/menus/garage/cus_view_unlock/garage_cus_view.log",
    ),
];

/// Une caméra : œil, point visé, distance, inclinaison et lacet.
type Cam = ([i32; 3], [i32; 3], i32, [u16; 2]);

/// Le Garage rejoué sur les tours `tours` ; `each` voit le Garage et le tour après chaque tour.
fn replay(
    mut garage: Garage,
    tours: &[GarageTour],
    mut each: impl FnMut(&Garage, &GarageTour, bool),
) {
    let mut pad = Pad::default();
    for (k, tour) in tours.iter().enumerate() {
        let frames = tour.t[10] as u16;
        let before = if k == 0 {
            frames
        } else {
            tours[k - 1].t[10] as u16
        };
        pad.read(tour.pad[3], before);
        let p = &tour.touch;
        let touch = Touch {
            was_down: p[2] == 1,
            down: p[6] == 1,
            x: p[4] as i32,
            y: p[5] as i32,
        };
        let was = garage.in_list;
        garage.tour(&mut pad, touch, i32::from(frames));
        each(&garage, tour, !was && garage.in_list);
    }
}

/// Le film `(log_path, view_path)` rejoué, les pièces retouchées par `tweak` : le nombre de
/// caméras identiques au jeu, ou le premier écart ; `None` sans ROM ni relevé.
fn judge(
    (log_path, view_path): (&str, &str),
    tweak: impl Fn(&mut hadron_sim::garage::Parts),
) -> Option<Result<usize, String>> {
    let rom = rom()?;
    let (saved, save) = (dumped_saved_game(rom)?, dumped_save()?);
    let game = save.game.as_ref().expect("partie");
    {
        let (text, view) = (trace(log_path)?, trace(view_path)?);
        let log = parse(&text);
        let mut parts = log_parts(rom, game, &saved.loadout, &log, log_path);
        tweak(&mut parts);
        // La caméra relevée : ses états distincts, et les points visés atteints (la fin de
        // chaque transition).
        let mut cams: Vec<(i64, Cam)> = Vec::new();
        let mut reached: Vec<(i64, [i32; 3])> = Vec::new();
        let mut moving = false;
        // Entre le début d'un tour (`C`, la logique : la transition fait son pas, l'œil compris)
        // et son dessin (`Q`, après `GarageDraw3D`, qui remet l'œil sur son orbite), une fin
        // d'image ne tombe que dans un tour allongé par un chargement : sa photo est celle d'un
        // milieu de tour, que l'écran ne montre jamais `[CRA][code lu ; CONFIRMÉ EXP-067 G2 d5b]`.
        let mut mid_tour = false;
        for line in view.lines() {
            let f: Vec<&str> = line.split(';').collect();
            match f[0] {
                "C" => mid_tour = true,
                "Q" => mid_tour = false,
                _ => {}
            }
            if f[0] != "K" || mid_tour {
                continue;
            }
            let n = |i: usize| f[i].parse::<i32>().expect("nombre");
            let image: i64 = f[1].parse().expect("image");
            let cam = (
                [n(3), n(4), n(5)],
                [n(6), n(7), n(8)],
                n(12),
                [n(13) as u16, n(14) as u16],
            );
            let now = f[2] != "0";
            if moving && !now {
                reached.push((image, cam.1));
            }
            moving = now;
            if cams.last().is_none_or(|(_, c)| *c != cam) {
                cams.push((image, cam));
            }
        }
        let (tours, _) = log.sessions.first().expect("séance");
        let start = Garage::from_map(-16, [0; 5]);
        // 1re passe : l'ouverture de la première liste de chaque gun, bombe et pod, et le
        // point visé que la caméra du jeu atteint ensuite.
        let mut opened: Vec<(usize, i64)> = Vec::new();
        replay(
            start.clone().with_parts(parts.clone(), tours[0].rand),
            tours,
            |g, t, open| {
                if open {
                    opened.push((g.list.slot, t.image));
                }
            },
        );
        for slot in 1..4 {
            let &(_, at) = opened.iter().find(|(s, _)| *s == slot).expect("liste");
            parts.aims[slot - 1] = vec![reached.iter().find(|(r, _)| *r > at).expect("cadrage").1];
        }
        // L'état du Robo au dessin de chaque tour (ligne `S`, à l'entrée de `HubSceneUpdate`,
        // après la logique) : les 5 états des pièces, les bits, la pose, les 5 animations.
        let robo: Vec<Vec<&str>> = view
            .lines()
            .filter(|l| l.starts_with("S;"))
            .map(|l| l.split(';').skip(2).collect())
            .collect();
        // La file au même moment (ligne `Q`) : le nombre de tâches, puis les 8 premières.
        let queues: Vec<Vec<&str>> = view
            .lines()
            .filter(|l| l.starts_with("Q;"))
            .map(|l| l.split(';').skip(10).collect())
            .collect();
        // 2e passe : notre caméra et notre Robo après chaque tour.
        let mut ours: Vec<Cam> = Vec::new();
        let mut tour_no = 0;
        let mut robo_error = None;
        replay(start.with_parts(parts, tours[0].rand), tours, |g, t, _| {
            let c = &g.view.camera;
            let cam = (c.eye, c.target, c.distance, [c.angles[0], c.angles[1]]);
            if ours.last() != Some(&cam) {
                ours.push(cam);
            }
            let v = &g.view;
            let mut state: Vec<String> = v.states.iter().map(i32::to_string).collect();
            state.push(format!("{:X}", v.bits));
            state.push(v.pose.to_string());
            state.extend(v.anim_on.iter().map(|&b| i32::from(b).to_string()));
            let mut queue = vec![v.queue.len().to_string()];
            queue.extend(v.queue.iter().take(8).map(|j| format!("{:X}", j.address())));
            if let Some(theirs) = queues.get(tour_no)
                && robo_error.is_none()
                && theirs[..queue.len()] != queue[..]
            {
                robo_error = Some(format!(
                    "{view_path}, tour {tour_no} (image {}) : file {theirs:?} ; nous {queue:?}",
                    t.image
                ));
            }
            if let Some(theirs) = robo.get(tour_no)
                && robo_error.is_none()
                && theirs[..12] != state[..]
            {
                robo_error = Some(format!(
                    "{view_path}, tour {tour_no} (image {}) : Robo {theirs:?} ; nous {state:?}",
                    t.image
                ));
            }
            tour_no += 1;
        });
        if let Some(e) = robo_error {
            return Some(Err(e));
        }
        // La suite relevée (une fois par image) doit se retrouver dans la nôtre, dans l'ordre :
        // deux tours finis dans la même image ne laissent au relevé que le second.
        let mut k = 0;
        for (m, (at, cam)) in cams.iter().enumerate() {
            let from = k;
            while k < ours.len() && ours[k] != *cam {
                k += 1;
            }
            if k >= ours.len() || k - from > 1 {
                return Some(Err(format!(
                    "{view_path} : caméra n° {m} (image {at}) : {cam:?} ; nous {:?}",
                    ours.get(from)
                )));
            }
            k += 1;
        }
        let extra = ours.len() - cams.len();
        eprintln!(
            "{view_path} : {tour_no} tours identiques au jeu (file, Robo), {} caméras identiques              ({} listes ouvertes ; {extra} en plus)",
            cams.len(),
            opened.len()
        );
        if extra > 6 {
            return Some(Err(format!("{view_path} : {extra} caméras en plus")));
        }
        Some(Ok(cams.len()))
    }
}

#[test]
fn the_showcase_camera_follows_the_game() {
    for film in FILMS {
        match judge(film, |_| {}) {
            None => {
                eprintln!("ROM ou relevé absent : test ignoré.");
                return;
            }
            Some(result) => {
                result.unwrap();
            }
        }
    }
}

/// Le témoin : chaque corps essayé cadré comme le corps porté (la règle que suggère le film
/// de la sauvegarde du développeur, où les corps essayés sont « ??? ») ; le film tout
/// débloqué doit s'écarter du jeu.
#[test]
fn a_body_framed_like_the_equipped_one_is_seen() {
    let witness = judge(FILMS[1], |parts| {
        let size = parts.catalogs[0].lines[parts.equipped[0]].body_size;
        for line in &mut parts.catalogs[0].lines {
            line.body_size = size;
        }
    });
    if let Some(result) = witness {
        assert!(result.is_err(), "le témoin passe");
    }
}
