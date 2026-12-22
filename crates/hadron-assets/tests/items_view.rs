//! L'objet en 3D de l'écran Items contre le jeu (EXP-067, partie b) : la simulation
//! (`hadron_sim::item_view`) rejoue les trois relevés de `items_view.lua` (film du
//! développeur, tous les objets, caméra libre et animations) ; à la fin de chaque tour, la vue
//! de l'objet (drapeaux, état des animations, angles, matrice, lecteurs d'animation) et la
//! caméra (œil, point visé, haut, distance, angles) doivent être celles du jeu.
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use hadron_sim::item_view::ItemScene;

use crate::common::items_view::{FILMS, Replay, camera_lines, item_lines, replay, replay_with};

/// Les champs d'une ligne `I` comparés à la scène, en texte : (nom, jeu, nous).
fn item_differences(s: &ItemScene, f: &[&str]) -> Vec<(String, String, String)> {
    let v = &s.view;
    let num = |i: usize| f[i].parse::<i64>().unwrap_or(i64::MIN);
    let mut out = Vec::new();
    let mut check = |name: &str, game: i64, ours: i64| {
        if game != ours {
            out.push((name.to_owned(), game.to_string(), ours.to_string()));
        }
    };
    check(
        "drapeaux",
        i64::from_str_radix(f[3], 16).unwrap_or(-1),
        i64::from(v.flags),
    );
    check("+4", num(4), i64::from(v.started));
    check("état", num(5), i64::from(v.anim_state));
    check("tangage", num(6), i64::from(v.pitch));
    check("lacet", num(7), i64::from(v.yaw));
    for k in 0..9 {
        check(
            &format!("matrice {k}"),
            num(8 + k),
            i64::from(v.rotation[k]),
        );
    }
    // Les lecteurs : seulement quand les animations sont liées (genres 1 et 2) ; sinon le jeu
    // garde les pointeurs de l'objet d'avant, qui ne servent pas.
    if v.anims_attached {
        for (i, p) in v.players.iter().enumerate() {
            let at = 18 + 5 * i;
            check(
                &format!("lecteur {i} lié"),
                i64::from(f[at] != "0"),
                i64::from(p.bound),
            );
            if p.bound {
                check(
                    &format!("lecteur {i} image"),
                    num(at + 1),
                    i64::from(p.frame),
                );
                let flags = i64::from_str_radix(f[at + 2], 16).unwrap_or(-1);
                check(&format!("lecteur {i} drapeaux"), flags, i64::from(p.flags));
                check(
                    &format!("lecteur {i} longueur"),
                    num(at + 3),
                    i64::from(p.length),
                );
            }
        }
    }
    out
}

/// Les champs d'une ligne `K` comparés à la caméra.
fn camera_differences(s: &ItemScene, f: &[&str]) -> Vec<(String, String, String)> {
    let c = &s.camera;
    let num = |i: usize| f[i].parse::<i64>().unwrap_or(i64::MIN);
    let ours: Vec<i64> = c
        .eye
        .iter()
        .chain(&c.target)
        .chain(&c.up)
        .map(|&v| i64::from(v))
        .chain([i64::from(c.distance)])
        .chain(c.angles.iter().map(|&a| i64::from(a)))
        .collect();
    let names = [
        "œil x", "œil y", "œil z", "visé x", "visé y", "visé z", "haut x", "haut y", "haut z",
        "distance", "angle 0", "angle 1", "angle 2", "angle 3",
    ];
    (0..14)
        .filter(|&k| num(3 + k) != ours[k])
        .map(|k| {
            (
                names[k].to_owned(),
                f[3 + k].to_owned(),
                ours[k].to_string(),
            )
        })
        .collect()
}

/// Compare un relevé rejoué au jeu : (tours comparés, tours différents, tours où le jeu montre
/// une animation en lecture ou un objet tourné). `quiet` : sans messages.
fn judge(dir: &str, r: &Replay, quiet: bool) -> (usize, usize, usize) {
    let (items, cams) = (item_lines(&r.log), camera_lines(&r.log));
    let (mut compared, mut differ, mut moving) = (0, 0, 0);
    for ticks in &r.sessions {
        for (n, t) in ticks.iter().enumerate() {
            let Some(end) = t.end else { continue };
            let (Some(i), Some(k)) = (items.get(&end), cams.get(&end)) else {
                continue;
            };
            compared += 1;
            let v = &t.after.view;
            if v.yaw != 0 || v.pitch != 0 || v.players.iter().any(|p| p.flags & 2 != 0) {
                moving += 1;
            }
            let mut d = item_differences(&t.after, i);
            d.extend(camera_differences(&t.after, k));
            // Écart connu : au premier tour d'une séance, le jeu garde l'œil par défaut
            // (0 ; 10,0 ; 37,0) alors que la distance est déjà cadrée ; il ne le calcule
            // qu'au 2ᵉ tour `[INCONNU]` (relevé : les 4 séances). L'objet n'est dessiné
            // qu'au 6ᵉ tour : rien ne se voit.
            if n == 0 {
                d.retain(|(name, _, _)| !name.starts_with("œil"));
            }
            if !d.is_empty() {
                differ += 1;
                if differ <= 12 && !quiet {
                    eprintln!("{dir}, tour {} (image {end}) : {d:?}", t.frame);
                }
            }
        }
    }
    (compared, differ, moving)
}

#[test]
fn the_item_view_follows_the_game_tour_by_tour() {
    let (mut total, mut seen) = ((0, 0, 0), std::collections::BTreeSet::new());
    for (dir, keys) in FILMS {
        let Some(r) = replay(dir, keys) else {
            eprintln!("{dir} : relevé ou ROM absent, film sauté.");
            continue;
        };
        for t in r.sessions.iter().flatten() {
            if let Some(s) = t.after.sheet() {
                seen.insert(s.name.clone());
            }
        }
        let (compared, differ, moving) = judge(dir, &r, false);
        eprintln!("{dir} : {compared} tours comparés ({moving} en mouvement), {differ} différents");
        assert!(compared > 0, "{dir} : aucun tour comparé");
        total = (total.0 + compared, total.1 + differ, total.2 + moving);
    }
    if total.0 == 0 {
        return;
    }
    eprintln!(
        "{} tours ({} en mouvement), {} différents ; {} objets vus : {seen:?}",
        total.0,
        total.2,
        total.1,
        seen.len()
    );
    assert_eq!(total.1, 0, "vue de l'objet différente du jeu");
}

/// Le témoin : les touches lues une image trop tôt ou trop tard, la simulation doit différer
/// du jeu (le juge voit le minutage des touches).
#[test]
fn a_shifted_pad_is_seen_by_the_judge() {
    let (dir, keys) = FILMS[2];
    for lag in [0, 2, 3] {
        let Some(r) = replay_with(dir, keys, lag) else {
            return;
        };
        let (compared, differ, _) = judge(dir, &r, true);
        eprintln!("décalage {lag} : {differ} tours différents sur {compared}");
        assert!(differ > 0, "décalage {lag} : aucune différence");
    }
}
