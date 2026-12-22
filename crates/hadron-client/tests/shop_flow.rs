//! Les deux boutiques dans la boucle du client (12.4, jour 2, partie d4, EXP-073) : chaque film
//! du développeur rejoué entier par `Adventure`, depuis sa photo de départ (la carte reprise en
//! pleine marche : `resume_map`) : la carte, le vendeur et sa question, `ShopOpen`, la boutique,
//! le retour à la carte ; la partie à la fin du film, puis chaque image contre la capture.
//!
//! Image : la même console, mais tout passe par notre boucle : on ne pose plus la boutique à la
//! main, c'est le script du vendeur qui l'ouvre, et c'est la boutique qui rend la carte.

use hadron_client::adventure_flow::{Adventure, ShopAssets, ShopSession, Step, SystemAssets};
use hadron_client::enhancements::WidePart;
use hadron_client::map_scene::MapScene;
use hadron_sim::adventure::Pad;

use crate::assets_common::director::{dumped_film_save, resume_map};
use crate::files::{hex_bytes, repo_root, rom, shared_rom, trace};
use crate::fingerprint::fingerprint;

/// Un tour de la boutique au carnet (`shop_film.lua` : lignes `P` des pièces, `I` des
/// dioramas) : image, état, durée lue au début du tour, argent, manette.
struct ShopTour {
    /// La boutique de pièces (lignes `P`).
    parts: bool,
    image: i64,
    state: u8,
    /// Le rayon (ou la case), la ligne, le haut de la liste (champs 3 à 5).
    place: [u8; 3],
    frames: u8,
    money: u32,
    pad: Pad,
    /// Parti en retard : la ligne de balayage à son entrée (`V`) est dans l'image (< 192).
    late: bool,
}

fn shop_tours(log: &str) -> Vec<ShopTour> {
    let mut out: Vec<ShopTour> = Vec::new();
    for l in log.lines() {
        if let Some(line) = l.strip_prefix("V;") {
            if let Some(t) = out.last_mut() {
                let v: u16 = line.split(';').nth(1).expect("ligne").parse().expect(l);
                t.late = v < 192;
            }
            continue;
        }
        if !(l.starts_with("P;") || l.starts_with("I;")) {
            continue;
        }
        out.push({
            let f: Vec<&str> = l.split(';').collect();
            let raw = hex_bytes(f[15]);
            let half = |at: usize| u16::from_le_bytes([raw[at], raw[at + 1]]);
            let mut pad = Pad {
                pressed: half(2),
                released: half(4),
                held: half(6),
                ..Pad::default()
            };
            for (k, c) in pad.counters.iter_mut().enumerate() {
                *c = half(8 + 2 * k);
            }
            ShopTour {
                parts: f[0] == "P",
                image: f[1].parse().expect(l),
                state: f[2].parse().expect(l),
                place: std::array::from_fn(|k| f[3 + k].parse().expect(l)),
                frames: f[if f[0] == "P" { 11 } else { 8 }].parse().expect(l),
                money: f[14].parse().expect(l),
                pad,
                late: false,
            }
        });
    }
    out
}

/// L'image où le tour `k` de la séance a vraiment commencé (la règle du juge d2) : dans une
/// liste de la boutique de pièces (état 3), une image plus tôt quand le compte du jeu (la durée
/// relue au tour suivant) dit que le carnet l'a noté en retard ; le décalage reste 0 ou 1.
fn dated(session: &[ShopTour], k: usize) -> i64 {
    let mut late = 0;
    for i in 2..=k.min(session.len().saturating_sub(2)) {
        let gap = session[i].image - session[i - 1].image;
        late = if session[i].parts && session[i].state == 3 {
            (late + gap - i64::from(session[i + 1].frames)).clamp(0, 1)
        } else {
            0
        };
    }
    let correct = k >= 2 && k + 1 < session.len();
    session[k].image - if correct { late } else { 0 }
}

/// L'empreinte de la capture de l'image `frame` (haut puis bas).
pub(crate) fn captured(dir: &str, frame: i64) -> Option<u64> {
    let path = repo_root().join(format!("{dir}/{frame:05}.png"));
    let c = image::open(path).ok()?.to_rgba8().into_raw();
    Some(fingerprint(&c[..256 * 192 * 4], &c[256 * 192 * 4..]))
}

/// Diagnostic (`HADRON_PAIR=<image>`) : nos deux écrans à côté de la capture de cette image,
/// dans `out/shop_flow_<image>.png`, si `image` tombe dans `from..to`.
pub(crate) fn save_pair(dir: &str, from: i64, to: i64, ours: impl Fn(i64) -> (Vec<u8>, Vec<u8>)) {
    let Some(g) = std::env::var("HADRON_PAIR")
        .ok()
        .and_then(|v| v.parse::<i64>().ok())
    else {
        return;
    };
    if !(from..to).contains(&g) {
        return;
    }
    let path = repo_root().join(format!("{dir}/{g:05}.png"));
    let Ok(c) = image::open(path) else { return };
    let c = c.to_rgba8().into_raw();
    let (top, bottom) = ours(g);
    let o = [top, bottom].concat();
    let mut pair = Vec::with_capacity(512 * 384 * 4);
    for y in 0..384 {
        pair.extend_from_slice(&o[y * 1024..(y + 1) * 1024]);
        pair.extend_from_slice(&c[y * 1024..(y + 1) * 1024]);
    }
    let out = repo_root().join(format!("out/shop_flow_{g}.png"));
    image::save_buffer(&out, &pair, 512, 384, image::ColorType::Rgba8).ok();
    let n = o
        .chunks(4)
        .zip(c.chunks(4))
        .filter(|(a, b)| a[..3] != b[..3])
        .count();
    eprintln!(
        "paire de l'image {g} ({n} pixels différents) : {}",
        out.display()
    );
    let firsts: Vec<(usize, usize, &[u8], &[u8])> = o
        .chunks(4)
        .zip(c.chunks(4))
        .enumerate()
        .filter(|(_, (a, b))| a[..3] != b[..3])
        .take(6)
        .map(|(i, (a, b))| (i % 256, i / 256, &a[..3], &b[..3]))
        .collect();
    eprintln!("  premiers pixels (x, y, nous, jeu) : {firsts:?}");
}

/// L'état, la place (boutique de pièces : rayon, ligne, haut ; dioramas : la case) et l'argent
/// de la boutique ouverte, comme le carnet.
fn shop_page(flow: &Adventure) -> Option<(u8, [u8; 3], u32)> {
    match flow.shop.as_ref()? {
        ShopSession::Parts(s) => {
            let p = &s.scene.shop;
            Some((p.state, [p.shelf, p.cursor, p.top], p.money))
        }
        ShopSession::Items(s) => {
            let p = &s.scene.shop;
            Some((p.state, [p.cursor, 0, 0], p.money))
        }
    }
}

/// Les tours des entraînements (`garage_film.lua`) : pour chaque combat (ligne `M`), les touches
/// tenues lues par chaque tour (`K`, puis `J`).
fn trial_tours(text: &str) -> Vec<Vec<u16>> {
    let mut out: Vec<Vec<u16>> = Vec::new();
    for line in text.lines() {
        let f: Vec<&str> = line.split(';').collect();
        match f[0] {
            "M" => out.push(Vec::new()),
            "K" => {
                if let Some(fight) = out.last_mut() {
                    fight.push(0);
                }
            }
            // Une lecture avant le premier tour du combat (après `MatchStart`) : ignorée.
            "J" => {
                if let Some(t) = out.last_mut().and_then(|f| f.last_mut()) {
                    *t = u16::from_str_radix(f[2], 16).expect("hexa");
                }
            }
            _ => {}
        }
    }
    out
}

/// Ce qui est compté : tours de logique, images identiques, images comparées, premiers écarts.
#[derive(Default, Debug)]
struct Tally {
    map_tours: usize,
    shop_tours: usize,
    map_same: usize,
    map_total: usize,
    shop_same: usize,
    shop_total: usize,
    /// Les secondes images d'un tour de deux images identiques sans l'avance de la 3D (le tour
    /// a fini après sa première image : retard de la console, compté à part comme le juge d2).
    shop_tardy: usize,
    /// Les secondes images d'un tour parti en retard (ligne < 192) : identiques à la première
    /// du tour suivant (retard de la console, mesuré : `V` et `MASTER_BRIGHT`).
    shop_late: usize,

    bads: Vec<i64>,
}

fn judge(dir: &str, sessions_expected: usize, talked: bool) -> Option<Tally> {
    let (rom, shared) = (rom()?, shared_rom()?);
    let (Some(save), Some(film), Some(log)) = (
        dumped_film_save(dir),
        trace(format!("{dir}/map_film.log")),
        trace(format!("{dir}/shop_film.log")),
    ) else {
        eprintln!("{dir} absent : test ignoré.");
        return None;
    };
    let saved = hadron_assets::read_saved_game(rom, &save).expect("partie");
    let (start, full) = resume_map(rom, dir, &saved.player.0)?;
    let mut scene = MapScene::new(start, &saved);
    scene.load_map(rom).expect("carte posée");
    // La photo prise après une réplique depuis le chargement de la carte : ses palettes sont
    // passées par l'assombrissement, et la réplique a posé ses fenêtres (`AdvScriptCmdTalk` :
    // la dernière colonne se voit) ; le directeur n'en garde pas trace : vu sur la première
    // capture (la colonne x = 255, la teinte de la palette).
    if talked {
        scene.assume_darkened();
        scene.field.dialog.talk_windows = true;
    }
    let pose = hadron_assets::plain_file(rom, hadron_client::garage_robo::POSE_FILE).expect("pose");
    let mut robo =
        hadron_client::garage_robo::ShownRobo::load(rom, &saved.loadout, &saved.dirt, &pose)
            .expect("Robo de la fiche");
    scene.show_robo(&mut robo);
    let block = save.game.as_ref().expect("partie").to_bytes();
    let mut flow = Adventure::new(
        scene,
        save.system.clone().expect("bloc système"),
        SystemAssets::load(rom).expect("System"),
    )
    .with_game(block)
    .with_maps(shared.clone())
    .with_shops(ShopAssets::load(shared).expect("boutiques"))
    .already_started();

    let ts = crate::day1_map_frames::tours(&film[film.find("\nT;").expect("premier tour") + 1..]);
    let shop = shop_tours(&log);
    // Les entraînements (`garage_film.lua`, même film, dossier `<film>-garage`).
    let trials = trace(format!(
        "{}-garage/shots/garage.log",
        dir.trim_end_matches("/shots")
    ))
    .map(|t| trial_tours(&t))
    .unwrap_or_default();
    let mut fought = 0;
    // Les séances : un trou de plus de 30 images dans le carnet (la carte entre deux) sépare deux
    // boutiques.
    let mut sessions: Vec<&[ShopTour]> = Vec::new();
    let mut from = 0;
    for k in 1..=shop.len() {
        if k == shop.len() || shop[k].image - shop[k - 1].image > 30 {
            sessions.push(&shop[from..k]);
            from = k;
        }
    }
    assert_eq!(sessions.len(), sessions_expected, "séances de boutique");
    let mut tally = Tally::default();
    // Les dessins de la carte (rang du tour dont la tête suit, empreinte, première image à part,
    // première image selon la durée) et ceux de la boutique (image du tour, deux empreintes).
    let mut drawn: Vec<(usize, u64, Option<u64>, bool)> = Vec::new();
    // (date, première image, seconde, parti en retard).
    let mut shop_drawn: Vec<(i64, u64, u64, bool)> = Vec::new();
    let mut opened = 0;
    let mut n = 0;
    while n + 1 < ts.len() {
        let (now, next) = (&ts[n], &ts[n + 1]);
        // La durée que lira le premier tour d'une boutique qui s'ouvrirait (le chargement).
        flow.shop_first_frames = sessions.get(opened).map(|s| s[0].frames);
        flow.tour(next.keys, next.tick.unwrap_or(now.since));
        match flow.step {
            Step::Map => {
                let (top, bottom) = flow.screens_at(false);
                let at = crate::day1_map_frames::start(&ts, n + 1) + 2;
                save_pair(dir, at - 2, at + 3, |_| (top.clone(), bottom.clone()));
                let first = flow.has_first_image().then(|| {
                    let (t, b) = flow.screens_at(true);
                    fingerprint(&t, &b)
                });
                drawn.push((
                    n + 1,
                    fingerprint(&top, &bottom),
                    first,
                    flow.announcer.first_image_depends_on_timing(),
                ));
            }
            Step::ShopStart => loop {
                let session = sessions.get(opened).expect("une boutique de trop");
                opened += 1;
                for (j, t) in session.iter().enumerate() {
                    let after = session.get(j + 1);
                    // Les touches que lit la fin du tour : celles que tient le tour suivant ;
                    // sa durée : celle que mesure son `FrameStart` (lue par le tour suivant).
                    flow.tour(
                        after.map_or(0, |a| a.pad.held),
                        u16::from(after.map_or(2, |a| a.frames)),
                    );
                    if let Some(a) = after {
                        let place = if a.parts { a.place } else { [a.place[0], 0, 0] };
                        assert_eq!(
                            shop_page(&flow),
                            Some((a.state, place, a.money)),
                            "boutique {opened}, après le tour {j} (image {}) : état, place, argent",
                            t.image
                        );
                        tally.shop_tours += 1;
                    }
                    let (t1, b1) = flow.screens_at(true);
                    let (t2, b2) = flow.screens_at(false);
                    let end = after.map_or(t.image + 4, |a| a.image + 2);
                    save_pair(dir, t.image + 2, end, |g| {
                        if g == t.image + 2 {
                            (t1.clone(), b1.clone())
                        } else {
                            (t2.clone(), b2.clone())
                        }
                    });
                    shop_drawn.push((
                        dated(session, j),
                        fingerprint(&t1, &b1),
                        fingerprint(&t2, &b2),
                        t.late,
                    ));
                }
                if flow.step == Step::TrialStart {
                    // *Test Fire* : chaque tour lit les touches tenues (`J`), deux images ; le
                    // combat quitté (Start) au dernier tour relevé, la boutique rouverte.
                    let fight = trials.get(fought).expect("un entraînement de trop");
                    fought += 1;
                    for (k, &held) in fight.iter().enumerate() {
                        assert!(
                            matches!(flow.step, Step::TrialStart | Step::Trial),
                            "entraînement {fought}, tour {k} : l'étape {:?}",
                            flow.step
                        );
                        flow.tour(held, 2);
                    }
                    assert_eq!(
                        flow.step,
                        Step::ShopStart,
                        "la boutique après l'entraînement {fought}"
                    );
                    flow.shop_first_frames = sessions.get(opened).map(|s| s[0].frames);
                    eprintln!(
                        "boutique {opened} : {} tours, puis l'entraînement {fought} ({} tours)",
                        session.len(),
                        fight.len()
                    );
                    continue;
                }
                assert_eq!(
                    flow.step,
                    Step::MapReturn,
                    "la carte après la boutique {opened}"
                );
                // `come_back` : la carte reprise, son premier dessin.
                flow.tour(next.keys, 2);
                eprintln!(
                    "boutique {opened} (images {} à {}) : {} tours, la carte reprise",
                    session[0].image,
                    session[session.len() - 1].image,
                    session.len()
                );
                break;
            },
            other => panic!(
                "tour {n} (image {}) : étape inattendue {other:?}",
                now.image
            ),
        }
        // Les animations des chibis (lignes `A`).
        if let Some(t) = full.iter().find(|t| t.image == next.image) {
            assert_eq!(
                crate::assets_common::director::anim_lines(&flow.map.field),
                t.anims,
                "après le tour {n} (image {}) : les chibis",
                now.image
            );
        }
        assert_eq!(
            (flow.map.field.state, flow.map.field.rand.state()),
            (next.state, next.rand),
            "après le tour {n} (image {}) : l'état et le générateur de la carte (jeu : image {})",
            now.image,
            next.image
        );
        tally.map_tours += 1;
        n += 1;
    }
    assert_eq!(opened, sessions_expected, "boutiques ouvertes");
    assert_eq!(fought, trials.len(), "entraînements joués");
    // La partie à la fin du film : l'argent, les pièces et les dioramas possédés et vus.
    if let Ok(end) = std::fs::read(repo_root().join(dir).join("game_end.bin")) {
        let (block, _) = flow.game.as_ref().expect("partie");
        let differ: Vec<usize> = (0x18..0x216)
            .filter(|&i| !(0x1C..0x28).contains(&i) && block[i] != end[i])
            .collect();
        assert!(
            differ.is_empty(),
            "partie à la fin : octets différents {differ:x?}"
        );
    }
    // La carte, comme `day1_flow` : le dessin d'un tour se voit dès le départ du suivant + 2.
    let start = |k: usize| crate::day1_map_frames::start(&ts, k);
    for w in drawn.windows(2) {
        let (from, to) = (start(w[0].0) + 2, start(w[1].0) + 2);
        if to - from > 100 {
            continue;
        }
        for g in from..to {
            let Some(game) = captured(dir, g) else {
                continue;
            };
            tally.map_total += 1;
            let expected = match w[1].2 {
                Some(first) if g == to - 1 && to - from > 1 => first,
                _ => w[0].1,
            };
            let lagging = w[1].3 && g == to - 1 && game == w[0].1;
            if game == expected || lagging {
                tally.map_same += 1;
            } else if tally.bads.len() < 20 {
                tally.bads.push(g);
            }
        }
    }
    // La boutique, comme ses juges (d1 à d3) : la première image d'un tour à son image + 2, la
    // seconde ensuite (tour de deux images), jusqu'à la première du tour suivant.
    for w in shop_drawn.windows(2) {
        let (from, to) = (w[0].0 + 2, w[1].0 + 2);
        if to - from > 8 {
            continue;
        }
        for g in from..to {
            let Some(game) = captured(dir, g) else {
                continue;
            };
            tally.shop_total += 1;
            // Un tour plus long que deux images a fini son travail à sa dernière : sa 3D paraît
            // avec sa 2D (comme les juges d2 et d3).
            let ours = if g == from || w[1].0 - w[0].0 != 2 {
                w[0].1
            } else {
                w[0].2
            };
            if game == ours {
                tally.shop_same += 1;
            } else if g != from && w[0].3 && game == w[1].1 {
                // Un tour parti en retard (ligne < 192) : ce que le tour suivant envoie à son
                // début (OAM, luminosité) paraît déjà à sa seconde image.
                tally.shop_late += 1;
            } else if ours == w[0].2 && game == w[0].1 {
                tally.shop_tardy += 1;
            } else if tally.bads.len() < 40 {
                tally.bads.push(g);
            }
        }
    }
    eprintln!("{dir} : {tally:?}");
    Some(tally)
}

#[test]
#[ignore = "lent (≈ 30 s) : --include-ignored à la clôture d'une étape"]
fn the_parts_shop_film_plays_in_one_loop() {
    let Some(t) = judge("traces/shop/boutique-pieces/shots", 1, true) else {
        return;
    };
    assert_eq!(t.map_same, t.map_total, "la carte : {t:?}");
    assert!(
        t.map_total > 800 && t.shop_tours > 2000,
        "trop peu comparé : {t:?}"
    );
    // Cliquet (2026-12-06) : 4 205 images identiques, 53 tardives (la 3D avec sa 2D), 9 de tours
    // partis en retard (ligne < 192 : la première image du tour suivant) ; les 8 autres, les deux
    // ouvertures d'arène (le fond en cours de transfert depuis la cartouche, non imité).
    assert!(
        t.shop_same >= 4205 && t.shop_same + t.shop_tardy + t.shop_late >= 4267,
        "la boutique : {t:?}"
    );
}

/// La boutique du sous-sol (`shop007`) : les icônes des noms (tête de mort, diamant) dans les
/// listes et dans la vitrine, un achat, une pièce déjà possédée (M6-c0, lot g).
#[test]
#[ignore = "lent (≈ 30 s) : --include-ignored à la clôture d'une étape"]
fn the_basement_shop_film_plays_in_one_loop() {
    let Some(t) = judge("traces/teleport/icons_shop/releve", 1, false) else {
        return;
    };
    // La carte n'est pas jugée ici : la photo de départ, prise dans la salle, ne garde pas les
    // cellules animées des pupitres, et l'argent posé en mémoire n'est dessiné qu'au retour
    // (méthode des relevés du sous-sol : apres-jeu.md).
    assert!(t.shop_tours > 2000, "trop peu comparé : {t:?}");
    // Cliquet (2026-12-11) : 3 830 identiques, 208 tardives, 6 de tours partis en retard ; les 12
    // autres : des tours irréguliers du rayon des corps (8, chargements des modèles) et
    // l'ouverture d'une arène (4, le fond en cours de transfert), non imités.
    assert!(
        t.shop_same >= 3830 && t.shop_same + t.shop_tardy + t.shop_late >= 4044,
        "la boutique : {t:?}"
    );
}

#[test]
#[ignore = "lent (≈ 25 s) : --include-ignored à la clôture d'une étape"]
fn the_diorama_shop_film_plays_in_one_loop() {
    let Some(t) = judge("traces/shop/boutique-dioramas/shots", 2, false) else {
        return;
    };
    assert_eq!(t.map_same, t.map_total, "la carte : {t:?}");
    assert!(
        t.map_total > 1000 && t.shop_tours > 1200,
        "trop peu comparé : {t:?}"
    );
    // Cliquet (2026-12-06) : toutes les images (les 75 restes de d3 corrigés : le défilement du
    // fond de la maquette écrit au retour de balayage suivant).
    assert_eq!(t.shop_same, t.shop_total, "la boutique : {t:?}");
}

#[test]
#[ignore = "lent (≈ 30 s) : --include-ignored à la clôture d'une étape"]
fn the_test_fire_film_plays_in_one_loop() {
    let Some(t) = judge("traces/shop/boutique-testfire/shots", 4, true) else {
        return;
    };
    assert_eq!(t.map_same, t.map_total, "la carte : {t:?}");
    assert!(t.shop_tours > 900, "trop peu comparé : {t:?}");
    // Cliquet (2026-12-06) : 1 838 identiques, 16 tardives, 18 de tours partis en retard ; les 5
    // autres : l'ouverture d'arène (4, le fond en cours de transfert) et un tour d'une image
    // après un tour en retard (1 433).
    assert!(
        t.shop_same >= 1838 && t.shop_same + t.shop_tardy + t.shop_late >= 1872,
        "la boutique : {t:?}"
    );
}

/// 13.6 : les boutiques au large par la boucle du client : leur HUD sur l'image élargie, la souris,
/// un achat payé sur la partie. Témoin : le réglage éteint, les deux écrans de la DS et une souris
/// sans effet.
#[test]
fn the_shops_have_their_wide_hud() {
    use hadron_client::adventure_flow::ShopSession;
    use hadron_client::garage_hud::{ShopValues, ShopView};
    use hadron_sim::garage::Pick;
    let (Some(rom), Some(shared)) = (rom(), shared_rom()) else {
        return;
    };
    let (Some(saved), Some(save)) = (
        crate::assets_common::dumped_saved_game(rom),
        crate::assets_common::dumped_save(),
    ) else {
        return;
    };
    let town = hadron_assets::load_explo_map(rom).expect("ville du parc");
    let mut game = save.game.clone().expect("partie");
    game.money = 4202;
    let assets = ShopAssets::load(shared).expect("boutiques");
    let parts = hadron_client::parts_shop_scene::PartsShopSession::open(
        rom,
        &assets.parts,
        &game,
        "shop002",
    )
    .expect("boutique de pièces");
    let mut flow = Adventure::new(
        MapScene::new(town, &saved),
        save.system.clone().expect("bloc système"),
        SystemAssets::load(rom).expect("System"),
    )
    .with_game(game.to_bytes())
    .with_shops(assets)
    .already_started();
    flow.enhancements.widescreen = true;
    flow.enhancements.resolution = 2;
    flow.shop = Some(ShopSession::Parts(Box::new(parts)));
    flow.step = Step::Shop;
    let tours = |flow: &mut Adventure, key: u16, pick: Option<Pick>, n: usize| {
        flow.garage_pick = pick;
        for k in 0..n {
            flow.tour(if k == 0 { key } else { 0 }, 2);
        }
    };
    let shop = |flow: &Adventure| -> Option<ShopValues> { flow.garage_hud()?.shop };
    let shelf = |flow: &Adventure| match shop(flow).expect("boutique").view {
        ShopView::Shelves { shelf, .. } => Some(shelf),
        _ => None,
    };
    tours(&mut flow, 0, None, 60);
    assert_eq!(shelf(&flow), Some(0), "les rayons");
    let wide = |flow: &Adventure| flow.screens_hd(false).0.0.len() == 342 * 192 * 4;
    assert!(wide(&flow), "le décor sur toute la largeur");
    flow.enhancements.ds_screens = [WidePart::Shops].into();
    tours(&mut flow, 0, Some(Pick::Entry(3)), 5);
    assert!(shop(&flow).is_none() && !wide(&flow), "le témoin");
    flow.enhancements.ds_screens.clear();
    assert_eq!(
        shelf(&flow),
        Some(0),
        "la souris sans effet, réglage éteint"
    );
    // Les guns désignés, ouverts ; le premier acheté.
    for n in [5, 90] {
        tours(&mut flow, 0, Some(Pick::Entry(1)), n);
    }
    let ShopView::List(list) = shop(&flow).expect("boutique").view else {
        panic!("la liste des guns");
    };
    crate::notes_flow::show_on_the_gpu(&mut flow, 4);
    let (_, [top, bottom]) = flow.screens_hd(false);
    assert!(top.is_some_and(|r| r.back_wide.is_some()) && bottom.is_none());
    tours(&mut flow, 0, Some(Pick::Line(0)), 5);
    assert!(shop(&flow).is_some_and(|s| s.question.is_some()));
    tours(&mut flow, 0, Some(Pick::Entry(0)), 60);
    let block = &flow.game.as_ref().expect("partie").0;
    let money = i32::from_le_bytes(block[0x18..0x1C].try_into().expect("argent"));
    assert_eq!(
        money,
        4202 - list.rows[0].price as i32,
        "payé sur la partie"
    );
}

/// Fabrique les sauvegardes d'essai des deux boutiques, `out/essai-boutique.sav` et
/// `out/essai-dioramas.sav` (jamais versionnées) : une copie de celle du développeur
/// (`rom/cra-usa.sav`, intouchée) dont la carte rangée est celle de la photo de départ du relevé de
/// chaque boutique, avec 300 $ : `--game --no-title` y reprend, dans la boutique.
#[test]
#[ignore = "fabrique les sauvegardes d'essai du développeur"]
fn make_the_shop_trial_saves() {
    let Some(rom) = rom() else {
        return;
    };
    for (dir, name) in [
        ("traces/shop/boutique-pieces/shots", "boutique"),
        ("traces/shop/boutique-dioramas/shots", "dioramas"),
    ] {
        let Some(save) = dumped_film_save(dir) else {
            eprintln!("{dir} absent : rien de fabriqué.");
            continue;
        };
        let saved = hadron_assets::read_saved_game(rom, &save).expect("partie");
        let (map, _) = resume_map(rom, dir, &saved.player.0).expect("carte de la photo");
        let mut block = save.game.as_ref().expect("partie").to_bytes();
        hadron_assets::store_map_state(&mut block, &map.field, 0);
        hadron_assets::store_money(&mut block, 30_000);
        // Une partie en cours (`+0x14`).
        block[0x14..0x18].copy_from_slice(&1i32.to_le_bytes());
        let mut chip = std::fs::read(repo_root().join("rom/cra-usa.sav")).expect("sauvegarde");
        hadron_formats::write_block(&mut chip, hadron_formats::BlockKind::Game, &block)
            .expect("bloc de partie");
        let out = repo_root().join(format!("out/essai-{name}.sav"));
        std::fs::write(&out, &chip).expect("écriture");
        let read = hadron_formats::read_save(&chip).expect("sauvegarde relue");
        let game = read.game.expect("bloc de partie relu");
        assert_eq!(game.money, 30_000);
        let place = hadron_assets::stored_map(&game.to_bytes());
        eprintln!("{} : fabriquée, carte {place:?}", out.display());
    }
}
