//! Le présentoir de Battle Data contre le jeu, tour par tour (EXP-067, Battle Data, partie
//! d2e1) : `hadron_sim::part_view::PartView` mené par l'écran (`BattleDataScreen`, rejoué avec
//! la manette du carnet `traces/menus/battle_unlock/battle.log`), contre le relevé de la 3D du
//! même film (`traces/menus/battle_view/unlock/battle_view.log`, `battle_view.lua`) : avant
//! chaque tour, la file de tâches (ligne `Q` : nombre et 8 premiers rappels) et l'état du Robo
//! (ligne `S` : états des pièces, bits, pose, animations), et le son 23 au tour près (carnet de
//! l'écran). Les tours de l'onglet des arènes (le
//! plateau tournant, partie d2e2) ne sont pas jugés.
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use hadron_assets::PartKind;
use hadron_rom::Rom;
use hadron_sim::part_view::{
    Part, PartView, Turntable, body_framing, held_frame, legs_framing, loop_frame, part_framing,
};
use hadron_sim::parts_viewer::{BattleDataScreen, TAB_GENRES};

use crate::common::{dumped_save, system_sessions as sessions};
use crate::files::{rom, trace};

/// La taille compressée (octets lus par tranches) du modèle « hi » de la fiche `sheet` de la
/// pièce `part`.
fn model_size(rom: &Rom, part: Part, sheet: &str) -> u32 {
    let path = match part {
        Part::Body => hadron_assets::hi_body_model_path(rom, sheet),
        Part::Gun => hadron_assets::hi_part_model_path(rom, PartKind::Gun, sheet),
        Part::Bomb => hadron_assets::hi_part_model_path(rom, PartKind::Bomb, sheet),
        Part::Pod => hadron_assets::hi_part_model_path(rom, PartKind::Pod, sheet),
        Part::Legs => hadron_assets::hi_part_model_path(rom, PartKind::Legs, sheet),
    }
    .expect("chemin du modèle");
    rom.file(&path).map_or(0, |f| f.data.len() as u32)
}

/// Les tailles du Robo d'exposition de l'écran de `shown` (`PartViewLoad*Sheets`) : la pièce
/// montrée sur `SP_05` (ou le corps montré) et les pièces vides `*999`.
fn robo_sizes(rom: &Rom, shown: Part, sheet: &str) -> [u32; 5] {
    let empty = ["SP_05", "gun999", "bomb999", "pod999", "leg999"];
    Part::ALL.map(|p| {
        let name = if p == shown { sheet } else { empty[p as usize] };
        model_size(rom, p, name)
    })
}

/// La taille du corps `body` (`perform/body +0x24`).
fn body_size(rom: &Rom, body: &str) -> i32 {
    let sheet = hadron_assets::plain_file(rom, &format!("perform/body/{body}.bin")).expect("fiche");
    i32::from_le_bytes([sheet[0x24], sheet[0x25], sheet[0x26], sheet[0x27]])
}

/// Une caméra relevée (ligne `K`) : œil, point visé, distance, inclinaison et lacet.
type Cam = ([i32; 3], [i32; 3], i32, [u16; 2]);

#[test]
fn the_part_view_follows_the_game() {
    let Some(rom) = rom() else { return };
    let (Some(pads), Some(view)) = (
        trace("traces/menus/battle_unlock/battle.log"),
        trace("traces/menus/battle_view/long/battle_view.log"),
    ) else {
        return;
    };
    let Some(save) = dumped_save() else { return };
    let game = save.game.expect("bloc de partie");
    let rows: Vec<Vec<String>> = TAB_GENRES
        .iter()
        .map(|&g| {
            let mut flags = hadron_assets::part_flags(&game, g).to_vec();
            flags
                .iter_mut()
                .filter(|f| **f != 0)
                .for_each(|f| *f |= 0x0F);
            hadron_assets::catalog_rows(rom, g, &flags)
                .expect("liste")
                .into_iter()
                .map(|r| r.file)
                .collect()
        })
        .collect();
    let counts: [i32; 6] = std::array::from_fn(|k| rows[k].len() as i32);
    // Les tours du relevé de la 3D (première séance) : `Q` puis `S` ; et les caméras (`K`) :
    // leur suite, et les points visés atteints à la fin de chaque transition (le cadrage du
    // gun, de la bombe et du pod vise un os du corps : pris ici dans le relevé, jusqu'au calcul
    // des os, avec le dessin).
    let mut logged: Vec<(i64, Vec<String>, Vec<String>)> = Vec::new();
    let mut cams: Vec<(i64, Cam)> = Vec::new();
    let mut reached: Vec<(i64, [i32; 3])> = Vec::new();
    let mut moving = false;
    let mut players: Vec<(i64, Vec<String>)> = Vec::new();
    let mut tables: Vec<(i64, (u32, u16))> = Vec::new();
    for line in view.lines() {
        let f: Vec<String> = line.split(';').map(str::to_owned).collect();
        let n = |i: usize| f[i].parse::<i32>().unwrap();
        match f[0].as_str() {
            "V" if f.len() == 3 && !logged.is_empty() => break,
            "Q" => logged.push((f[1].parse().unwrap(), f, Vec::new())),
            "S" => logged.last_mut().expect("Q").2 = f,
            "P" => players.push((f[1].parse().unwrap(), f)),
            "T" => {
                let state = (
                    u32::from_str_radix(&f[2], 16).unwrap(),
                    f[3].parse().unwrap(),
                );
                if tables.last().is_none_or(|(_, s)| *s != state) {
                    tables.push((f[1].parse().unwrap(), state));
                }
            }
            "K" => {
                let cam = (
                    [n(3), n(4), n(5)],
                    [n(6), n(7), n(8)],
                    n(12),
                    [n(13) as u16, n(14) as u16],
                );
                let image: i64 = f[1].parse().unwrap();
                let now = f[2] != "0";
                if moving && !now {
                    reached.push((image, cam.1));
                }
                moving = now;
                if cams.last().is_none_or(|(_, c)| *c != cam) {
                    cams.push((image, cam));
                }
            }
            _ => {}
        }
    }
    let pad_text: String = pads
        .lines()
        .filter(|l| !l.starts_with("R;"))
        .map(|l| format!("{l}\n"))
        .collect();
    let (tours, _) = &sessions(&pad_text)[0];
    let mut screen = BattleDataScreen::new(counts, 0, false);
    let mut view = PartView::default();
    let robo_size = body_size(rom, "SP_05");
    let framing = |tab: usize, entry: usize, image: i64| {
        let part = Part::of_screen(TAB_GENRES[tab]).expect("pièce");
        match part {
            Part::Body => body_framing(body_size(rom, &rows[tab][entry])),
            Part::Legs => legs_framing(robo_size),
            _ => {
                let target = reached
                    .iter()
                    .find(|(at, _)| *at > image)
                    .map_or([0; 3], |(_, t)| *t);
                part_framing(part, target)
            }
        }
    };
    let open = |view: &mut PartView, tab: usize, entry: usize, image: i64| {
        let part = Part::of_screen(TAB_GENRES[tab]).expect("pièce");
        view.open(
            part,
            robo_sizes(rom, part, &rows[tab][entry]),
            framing(tab, entry, image),
        );
    };
    // Les bornes du balancement d'une arène (fiche `perform/stage`, `+0x168` et `+0x16A`).
    let bounds = |entry: usize| {
        let sheet =
            hadron_assets::plain_file(rom, &format!("perform/stage/{}.bin", rows[5][entry]))
                .expect("fiche");
        Turntable::bounds_of(
            u16::from_le_bytes([sheet[0x168], sheet[0x169]]),
            i16::from_le_bytes([sheet[0x16A], sheet[0x16B]]),
        )
    };
    open(&mut view, 0, 0, 0);
    let mut our_tables: Vec<(u32, u16)> = Vec::new();
    let mut ours: Vec<Cam> = Vec::new();
    let mut last_part_tour = 0;
    let (mut compared, mut skipped, mut sounds) = (0, 0, 0);
    let mut our_frames: [Vec<i32>; 5] = Default::default();
    for (k, ((image, q, s), tour)) in logged.iter().zip(tours).enumerate() {
        let at = format!("tour {k} (image {image})");
        skipped += usize::from(screen.tab == 5);
        {
            let heads: Vec<String> = (0..8)
                .map(|i| {
                    view.queue
                        .get(i)
                        .map_or("0".to_owned(), |j| format!("{:X}", j.address()))
                })
                .collect();
            assert_eq!(view.queue.len().to_string(), q[10], "{at} : file ({q:?})");
            assert_eq!(heads[..], q[11..19], "{at} : rappels");
            let state: Vec<String> = view.states.iter().map(i32::to_string).collect();
            assert_eq!(state[..], s[2..7], "{at} : états des pièces");
            assert_eq!(format!("{:X}", view.bits), s[7], "{at} : bits");
            assert_eq!(view.pose.to_string(), s[8], "{at} : pose");
            let on: Vec<String> = view
                .anim_on
                .iter()
                .map(|&b| i32::from(b).to_string())
                .collect();
            assert_eq!(on[..], s[9..14], "{at} : animations");
            compared += 1;
        }
        // Le tour : le présentoir (`HubSceneUpdate`), puis l'écran.
        let sound = view.tour(tour.screen[9] as i32).sound;
        {
            let c = &view.camera;
            let cam = (c.eye, c.target, c.distance, [c.angles[0], c.angles[1]]);
            if ours.last() != Some(&cam) {
                ours.push(cam);
            }
            last_part_tour = *image;
        }
        let table = (view.table.flags, view.table.angle as u16);
        if our_tables.last() != Some(&table) {
            our_tables.push(table);
        }
        // Les lecteurs : la suite des images de chacun (pièces prêtes ; la longueur est celle
        // du relevé).
        {
            for part in 0..5 {
                let length = players
                    .iter()
                    .rev()
                    .find(|(at, p)| *at <= *image + 2 && p[10 + 4 * part] != "0")
                    .map_or(0, |(_, p)| p[10 + 4 * part].parse::<i32>().unwrap());
                if view.states[part] & 4 == 0 || !view.anim_on[part] || length == 0 {
                    continue;
                }
                let value = if part == 0 {
                    loop_frame(view.clocks[0], length)
                } else {
                    held_frame(view.clocks[part], length)
                };
                if our_frames[part].last() != Some(&value) {
                    our_frames[part].push(value);
                }
            }
        }
        assert_eq!(sound, tour.sounds.contains(&23), "{at} : son 23");
        sounds += usize::from(sound);
        let t = screen.tour(tour.pad[3], tour.pad[1]);
        if let (Some(row), true) = (t.shown, screen.tab == 5) {
            if t.stepped {
                view.open_arena(bounds(row as usize));
            } else {
                view.swap_arena(bounds(row as usize));
            }
        } else if let Some(row) = t.shown {
            let part = Part::of_screen(screen.genre()).expect("pièce");
            let entry = row as usize;
            if t.stepped {
                open(&mut view, screen.tab, entry, *image);
            } else {
                let size = model_size(rom, part, &rows[screen.tab][entry]);
                view.swap(part, size, framing(screen.tab, entry, *image));
            }
        }
    }
    // Le plateau tournant : la suite de ses états distincts (drapeaux, angle).
    let their_tables: Vec<(u32, u16)> = tables
        .iter()
        .take_while(|(at, _)| *at <= last_part_tour + 2)
        .map(|(_, s)| *s)
        .collect();
    // Le relevé, pris une fois par image, ne voit pas un état qui naît et meurt dans un tour
    // allongé par un chargement (l'angle remis à 0 par le fond d'une arène, décompressé au
    // même tour) : sa suite doit se retrouver dans la nôtre, dans l'ordre, nos états en plus
    // étant rares.
    let mut k = 0;
    for (n, state) in their_tables.iter().enumerate() {
        let skipped_from = k;
        while k < our_tables.len() && our_tables[k] != *state {
            k += 1;
        }
        assert!(
            k < our_tables.len() && k - skipped_from <= 1,
            "plateau, état n° {n} (image {}) : {state:?} ; nous {:?}",
            tables[n].0,
            &our_tables[skipped_from..(skipped_from + 3).min(our_tables.len())]
        );
        k += 1;
    }
    let extra = our_tables.len() - their_tables.len();
    assert!(extra <= 2, "plateau : {extra} états en plus");
    // La caméra : la suite de ses états distincts.
    let theirs: Vec<Cam> = cams
        .iter()
        .take_while(|(at, _)| *at <= last_part_tour)
        .map(|(_, c)| *c)
        .collect();
    // Comme pour le plateau : deux tours finis dans la même image ne laissent au relevé que
    // le second ; la suite relevée doit se retrouver dans la nôtre, dans l'ordre.
    let mut k = 0;
    for (m, cam) in theirs.iter().enumerate() {
        let from = k;
        while k < ours.len() && ours[k] != *cam {
            k += 1;
        }
        assert!(
            k < ours.len() && k - from <= 1,
            "caméra n° {m} (image {}) : {cam:?} ; nous {:?}",
            cams[m].0,
            ours.get(from)
        );
        k += 1;
    }
    let n = theirs.len();
    assert!(ours.len() - n <= 6, "caméras : {} en plus", ours.len() - n);
    // Les lecteurs relevés : la suite des images de chacun, depuis le premier dessin.
    let mut frames_checked = 0;
    for part in 0..5 {
        let mut theirs: Vec<i32> = Vec::new();
        for (at, p) in &players {
            if *at > last_part_tour + 2 {
                break;
            }
            let v: i32 = p[8 + 4 * part].parse().unwrap();
            if theirs.last() != Some(&v) {
                theirs.push(v);
            }
        }
        // Avant le premier dessin, le lecteur relevé passe par des valeurs que notre suite (qui
        // commence au premier dessin) n'a pas : la nôtre doit s'y retrouver telle quelle.
        let ours = &our_frames[part];
        let start = theirs
            .iter()
            .position(|v| Some(v) == ours.first())
            .unwrap_or(0);
        let mut k = 0;
        for &v in &theirs[start..] {
            if k < ours.len() && ours[k] == v {
                k += 1;
            } else if v != 0 {
                // Une valeur relevée qui n'est ni la suivante des nôtres ni un retour à 0 (le
                // départ d'une pose ou d'une animation, avant son premier dessin).
                panic!(
                    "lecteur {part} : n° {k}, nous {:?}, jeu {v} (suite {:?})",
                    ours.get(k),
                    &ours[k.saturating_sub(3)..(k + 3).min(ours.len())]
                );
            }
        }
        assert_eq!(
            k,
            ours.len(),
            "lecteur {part} : {} images sur {}",
            k,
            ours.len()
        );
        frames_checked += ours.len();
    }
    eprintln!(
        "{compared} tours identiques au jeu (file, Robo), {skipped} aux arènes, {sounds} sons 23 ; \
         {n} caméras identiques, {frames_checked} images d'animation identiques, \
         {} états du plateau identiques",
        our_tables.len()
    );
    assert!(compared > 500, "trop peu de tours jugés");
}
