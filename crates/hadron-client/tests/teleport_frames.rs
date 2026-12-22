//! Le dessin des scènes relevées par téléportation (12.4 par commande, EXP-073) : depuis la photo
//! de départ de `teleport.sh`, chaque tour du carnet rejoué par la scène de la carte du client
//! (`MapScene`), qui dessine les deux écrans, et chaque capture du jeu comparée à notre dessin
//! du tour visible.
//!
//! Image : le juge de la logique (`hadron-assets`, `teleport_scenes`) vérifie que les acteurs
//! disent le bon texte au bon moment ; celui-ci regarde la scène, image par image.
//!
//! Comme le juge du jour 1 (`day1_map_frames`) : les changements de carte (6 tours de manette,
//! puis la carte posée), les films (un trou dans les images : la carte rangée puis reprise).
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use hadron_client::map_scene::MapScene;
use hadron_client::part_get::{AnnounceAssets, Announcer, PartsAssets};

use crate::assets_common::director::{dumped_film_save, resume_map, tint_pal_fades};
use crate::assets_common::items_view::{keys_at, read_keys};
use crate::assets_common::map_return::come_back_to;
use crate::day1_map_frames::{pad_of, start, tours};
use crate::files::{repo_root, rom, trace};
use crate::fingerprint::fingerprint;
use crate::shop_flow::captured;

/// Les images identiques, les images comparées, les premières images différentes.
#[derive(Debug, Default)]
struct Tally {
    same: usize,
    total: usize,
    bads: Vec<i64>,
    /// L'image du premier changement de carte (un relevé entré à pied), s'il y en a un.
    entered: Option<i64>,
}

/// Des images en plages (« 4-25 28-35 »), pour lire d'un coup d'œil où sont les écarts.
fn ranges(images: &[i64]) -> String {
    let mut out: Vec<(i64, i64)> = Vec::new();
    for &g in images {
        match out.last_mut() {
            Some((_, to)) if *to + 1 == g => *to = g,
            _ => out.push((g, g)),
        }
    }
    out.iter()
        .map(|&(a, b)| {
            if a == b {
                a.to_string()
            } else {
                format!("{a}-{b}")
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Rejoue et dessine la scène du dossier `dir` ; `None` sans ROM ni relevé. `tint` : le banc
/// d'essai de `PalFade` (le script de la carte où l'on entre réécrit comme dans le relevé).
fn judge(dir: &str, tint: Option<u8>) -> Option<Tally> {
    let rom = rom()?;
    let (Some(save), Some(film), Some(keys)) = (
        dumped_film_save(dir),
        trace(format!("{dir}/map_film.log")),
        trace(format!("{dir}/../play/play.keys")),
    ) else {
        eprintln!("{dir} absent : test ignoré.");
        return None;
    };
    let saved = hadron_assets::read_saved_game(rom, &save).expect("partie");
    let (mut map, _) = resume_map(rom, dir, &saved.player.0)?;
    let block = std::fs::read(repo_root().join(dir).join("game.bin")).expect("partie en mémoire");
    // L'argent et la saleté de la partie, comme le juge de la logique.
    map.field.scene.money = i32::from_le_bytes(block[0x18..0x1C].try_into().unwrap());
    map.field.scene.dirt = hadron_assets::owned_dirt(&block);
    let mut scene = MapScene::new(map, &saved);
    // L'argent et l'expérience posés en mémoire par un relevé (`HADRON_POKE` : les rivaux ELSA et
    // MUSOH, le repas) : la fiche du bas, dessinée avant, montre encore ceux de la partie sans poke.
    if (dir.contains("/rival_") || dir.contains("/meal/"))
        && let Ok(b) = std::fs::read(repo_root().join(crate::assets_common::rivals::BASE_GAME))
    {
        let word = |at: usize| u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]]);
        scene.set_stats(word(0x18), word(0x1C) as i32);
    }
    scene.load_map(rom).expect("carte posée");
    // La photo est prise en pleine carte : le chargement est loin.
    scene.assume_running();
    let pose = hadron_assets::plain_file(rom, hadron_client::garage_robo::POSE_FILE).expect("pose");
    let mut robo =
        hadron_client::garage_robo::ShownRobo::load(rom, &saved.loadout, &saved.dirt, &pose)
            .expect("Robo de la fiche");
    scene.show_robo(&mut robo);
    let keys = read_keys(&keys);
    let ts = tours(&film[film.find("\nT;").expect("premier tour") + 1..]);
    let table = hadron_assets::map_table(rom).expect("table des cartes");
    let items = hadron_client::adventure_flow::ItemsAssets::load(rom).expect("Items");
    let parts = PartsAssets::load(rom).expect("pièces");
    let assets = AnnounceAssets {
        items: Some(&items),
        parts: Some(&parts),
        rom: Some(rom),
    };
    let mut announcer = Announcer::default();
    let polys_log = std::env::var("HADRON_POLYS").ok();
    let mut our_lists: Vec<(i64, hadron_client::software::DrawList)> = Vec::new();
    // (image, argent, expérience) à chaque changement (`story_film.lua`, lignes `GM`).
    let stats: Vec<(i64, u32, u32)> = trace(format!("{dir}/story_film.log"))
        .unwrap_or_default()
        .lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split(';').collect();
            (f[0] == "GM" && f.len() == 4)
                .then(|| Some((f[1].parse().ok()?, f[2].parse().ok()?, f[3].parse().ok()?)))?
        })
        .collect();
    // Chaque dessin : le rang du tour dont la tête suit, l'empreinte de nos écrans, celle de la
    // première image du tour si elle diffère, et si celle-ci dépend de la durée du tour.
    let mut drawn: Vec<(usize, u64, Option<u64>, bool)> = Vec::new();
    let mut entered = None;
    let mut n = 0;
    while n + 1 < ts.len() {
        let field = &mut scene.field;
        if field.loading().is_some()
            || field.loading_named().is_some()
            || field.loading_day().is_some()
        {
            for j in n..(n + 6).min(ts.len() - 1) {
                field
                    .pad
                    .read(ts[j + 1].keys, ts[j].tick.unwrap_or(ts[j].since));
            }
            n += 6;
            if n + 1 >= ts.len() {
                break;
            }
            hadron_assets::pass_to_map(rom, &table, &block, &saved.player.0, field)
                .expect("passage");
            entered.get_or_insert(ts[n].image);
            if let Some(mode) = tint {
                tint_pal_fades(field, mode);
            }
            field.pad.read(keys_at(&keys, ts[n + 1].image - 1).0, 1);
            scene.load_map(rom).expect("carte posée");
            continue;
        }
        let (now, next) = (&ts[n], &ts[n + 1]);
        let frames = next.tick.unwrap_or(now.since);
        let before = announcer.before(&scene);
        let pad = (scene.field.pad.pressed, scene.field.pad.held);
        // Le chargement d'une annonce de pièce lit la manette au milieu du trou, 4 images avant sa
        // fin, puis à la fin ; un tour long la relit à sa fin (`teleport_scenes::announce_read`,
        // `map_walk::step` : le juge de la logique).
        let announce = (now.state == 0x24 && next.image - now.image >= 12)
            .then(|| keys_at(&keys, next.image - 4).0);
        let stopped = scene.tour_with(announce.unwrap_or(next.keys), frames);
        // La fiche qui s'ouvre au bout du chargement voit la lecture du milieu du trou (A
        // appuyé là complète sa description : rival_cat_yes, image 3 414).
        let pad = match announce {
            Some(_) => (scene.field.pad.pressed, scene.field.pad.held),
            None => pad,
        };
        if announce.is_some() {
            // Les compteurs avancés de `FramesSinceLastTick` (`teleport_scenes::announce_read`).
            scene.field.pad.read(next.keys, next.tick.unwrap_or(0));
        } else if next.image - now.image >= 20 {
            scene.field.pad.read(next.keys, 0);
        }
        let announcing = announcer.announce.is_some();
        announcer.tour(&mut scene, assets, pad, i32::from(frames), before);
        if let Some(hadron_client::part_get::Announce::Dio(a)) = &announcer.announce
            && let Some(list) = &a.last_list
            && polys_log.is_some()
        {
            our_lists.push((next.image, list.clone()));
        }
        // La vue du Robo revenue après une annonce : la fiche relue (`CommanderPanelLoad`,
        // `CommanderPanelStatsTextDraw`), avec l'argent et l'expérience de la partie en mémoire
        // (le poke d'un relevé de rival, que la fiche dessinée avant ne montrait pas : le cadeau
        // du président, AJ6).
        if announcing && announcer.announce.is_none() && dir.contains("/rival_") {
            // La dernière expérience relevée (ligne `GM`, après un combat), sinon la photo.
            let exp = stats.iter().rev().find(|s| s.0 <= next.image).map_or_else(
                || i32::from_le_bytes(block[0x1C..0x20].try_into().unwrap()),
                |s| s.2 as i32,
            );
            scene.set_stats(scene.field.scene.money as u32, exp);
        }
        if next.image - now.image > 100 {
            assert!(stopped, "image {} : la carte s'arrête", now.image);
            let white = next.fades.get(5).is_some_and(|&l| l > 0);
            // Le résultat posé au retour : 1 pour un combat (gagné), rien pour un film.
            let won = scene
                .field
                .scene
                .script
                .as_ref()
                .is_some_and(|s| s.battle.is_some());
            scene.field = come_back_to(
                &scene.field,
                (next.rand, next.keys, white, pad_of(next)),
                i32::from(won),
            )
            .expect("générateur du retour");
            scene.came_back();
            // La saleté du combat sur le Robo de la fiche (`--game` la suit, M5) : celle de la
            // partie de la fin du relevé.
            // décision (outil des juges) : un seul combat par relevé de rival ; plusieurs
            // demanderaient de relire la partie après chacun.
            if won
                && let Some(end) = std::fs::read(repo_root().join(dir).join("save_game_end.bin"))
                    .ok()
                    .and_then(|b| hadron_formats::GameBlock::from_bytes(&b).ok())
            {
                let save = hadron_formats::Save {
                    game: Some(end),
                    ..save.clone()
                };
                let end = hadron_assets::read_saved_game(rom, &save).expect("partie de la fin");
                robo = hadron_client::garage_robo::ShownRobo::load(
                    rom,
                    &end.loadout,
                    &end.dirt,
                    &pose,
                )
                .expect("Robo de la fiche");
                scene.show_robo(&mut robo);
            }
            // Les gains du combat sur la fiche du bas : l'argent et l'expérience de la partie
            // (lignes `GM` du relevé) à la reprise, moins ceux d'avant le combat.
            let stats = |image: i64| stats.iter().rev().find(|s| s.0 <= image).copied();
            if let (Some(before), Some(after)) = (stats(now.image), stats(next.image)) {
                scene.add_gains(
                    after.1.saturating_sub(before.1),
                    after.2.saturating_sub(before.2),
                );
                // La fiche relue au retour (`CommanderPanelLoad`) : l'argent de la partie, gains
                // compris, que la carte tient aussi (le don d'ELSA le retire ensuite).
                scene.set_stats(after.1, after.2 as i32);
                scene.field.scene.money = after.1 as i32;
            }
        }
        assert_eq!(
            (scene.field.state, scene.field.rand.state()),
            (next.state, next.rand),
            "après le tour de l'image {} : l'état et le générateur",
            now.image
        );
        let (top, bottom) = announcer.screens(&scene, false);
        // Diagnostic (`HADRON_PAIR=<image>,…`) : nos deux écrans de ces images dans
        // `out/teleport_<image>.png`, à poser à côté de la capture.
        if std::env::var("HADRON_PAIR")
            .is_ok_and(|v| v.split(',').any(|a| a.parse() == Ok(next.image + 2)))
        {
            let both = [top.clone(), bottom.clone()].concat();
            let path = repo_root().join(format!("out/teleport_{}.png", next.image + 2));
            image::save_buffer(path, &both, 256, 384, image::ColorType::Rgba8).unwrap();
        }
        let first = announcer.has_first_image().then(|| {
            let (top, bottom) = announcer.screens(&scene, true);
            // Diagnostic : la première image de ce tour, dans `out/teleport_<image>_first.png`.
            if std::env::var("HADRON_PAIR")
                .is_ok_and(|v| v.split(',').any(|a| a.parse() == Ok(next.image + 2)))
            {
                let both = [top.clone(), bottom.clone()].concat();
                let path = repo_root().join(format!("out/teleport_{}_first.png", next.image + 2));
                image::save_buffer(path, &both, 256, 384, image::ColorType::Rgba8).unwrap();
            }
            fingerprint(&top, &bottom)
        });
        drawn.push((
            n + 1,
            fingerprint(&top, &bottom),
            first,
            announcer.first_image_depends_on_timing(),
        ));
        n += 1;
    }
    // Diagnostic (`HADRON_POLYS=<carnet de npc_launch_draw.lua>`) : chaque liste relevée de la
    // maquette d'une annonce, comparée à nos listes des tours voisins (image de fin du tour).
    if let Some(path) = &polys_log {
        let text = std::fs::read_to_string(repo_root().join(path)).expect("carnet de la puce");
        for (&g, polys) in &crate::polys::read_game(&text) {
            for (end, list) in our_lists
                .iter()
                .filter(|(e, _)| (g - 8..=g + 4).contains(e))
            {
                let r = crate::polys::compare(g, polys, list);
                eprintln!(
                    "relevé {g}, notre tour fini à {end} : {} identiques sur {} (à nous {}) ; manquants {:?} en trop {:?}",
                    r.identical, r.game, r.ours, r.missing, r.extra
                );
                for e in r.errors.iter().take(3) {
                    eprintln!("  {e}");
                }
            }
        }
    }
    // Comme `day1_map_frames` : le dessin d'un tour se voit dès le départ du suivant + 2, et sa
    // dernière image montre déjà la première image du tour d'après.
    let mut tally = Tally {
        entered,
        ..Tally::default()
    };
    for w in drawn.windows(2) {
        let (from, to) = (start(&ts, w[0].0) + 2, start(&ts, w[1].0) + 2);
        if to - from > 100 {
            continue;
        }
        for g in from..to {
            let Some(game) = captured(dir, g) else {
                continue;
            };
            tally.total += 1;
            let expected = match w[1].2 {
                Some(first) if g == to - 1 && to - from > 1 => first,
                _ => w[0].1,
            };
            if game == expected || (w[1].3 && g == to - 1 && game == w[0].1) {
                tally.same += 1;
            } else {
                tally.bads.push(g);
            }
        }
    }
    eprintln!(
        "{dir} : {} sur {} ; différentes : {}",
        tally.same,
        tally.total,
        ranges(&tally.bads)
    );
    Some(tally)
}

/// La chambre de l'hôtel au jour 16 : l'entrée par le couloir, `PalFade` au noir puis le retour
/// (la carte, la mer et les chibis teints ; ni le portrait ni le texte).
#[test]
fn the_hotel_room_fade_draws() {
    let Some(tally) = judge("traces/teleport/hotel16/releve", None) else {
        return;
    };
    assert!(tally.total > 1000, "trop peu d'images : {}", tally.total);
    assert_eq!(
        tally.same,
        tally.total,
        "images différentes : {}",
        ranges(&tally.bads)
    );
}

/// Le banc d'essai de `PalFade` : la même scène dans les quatre autres teintes, que le jeu a
/// jouées lui-même cran par cran (le mode réécrit dans son script) : `PaletteBlend` vers le
/// blanc, le gris, le sépia et le négatif, jugé sur les 40 crans de l'aller et les 7 du retour.
#[test]
#[ignore = "lent (≈ 16 s dans la batterie complète) : --include-ignored à la clôture d'une étape"]
fn the_tinted_hotel_fades_draw() {
    for (name, mode) in [("white", 1), ("gray", 3), ("sepia", 4), ("negative", 5)] {
        let dir = format!("traces/teleport/hotel16_{name}/releve");
        let Some(tally) = judge(&dir, Some(mode)) else {
            continue;
        };
        assert!(tally.total > 1000, "{name} : trop peu d'images");
        assert_eq!(tally.same, tally.total, "{name} : {}", ranges(&tally.bads));
    }
}

/// Le pont du bateau au jour 0 : le tangage de la carte (`BgScrollPreset` : les fonds 1 et 2 et
/// les sprites montent et descendent, la mer et le texte non).
#[test]
fn the_ship_deck_sway_draws() {
    let Some(tally) = judge("traces/teleport/ship_deck0/releve", None) else {
        return;
    };
    assert!(tally.total > 1000, "trop peu d'images : {}", tally.total);
    assert_eq!(
        tally.same,
        tally.total,
        "images différentes : {}",
        ranges(&tally.bads)
    );
}

/// `neo_labo_A` au jour 12 : `PortraitShow` (le portrait de l'adversaire posé par le script,
/// sans réplique), puis l'annonce du combat.
#[test]
fn the_labo_portrait_show_draws() {
    let Some(tally) = judge("traces/teleport/labo12/releve", None) else {
        return;
    };
    assert!(tally.total > 800, "trop peu d'images : {}", tally.total);
    assert_eq!(
        tally.same,
        tally.total,
        "images différentes : {}",
        ranges(&tally.bads)
    );
}

/// Les scènes du nettoyeur ANDRO, du vendeur de chiffons, de l'échange de MANB et de Saki sur
/// le pont : le prix écrit dans la réplique, l'argent de la fiche réécrit, la mer reprise de la
/// photo, puis le retour du film (les cellules animées et la mer repartent). Le pont garde une
/// image de reste (1 082 : le chargement du film fige la console).
#[test]
#[ignore = "lent (≈ 15 s dans la batterie complète) : --include-ignored à la clôture d'une étape"]
fn the_talk_scenes_draw() {
    for (name, rest) in [
        ("andro", 0),
        ("andro_cloth", 0),
        ("manb_trade", 0),
        ("meal", 0),
        ("sell_dio", 0),
        ("ship_deck15", 1),
    ] {
        let Some(tally) = judge(&format!("traces/teleport/{name}/releve"), None) else {
            continue;
        };
        assert!(tally.total > 500, "{name} : trop peu d'images");
        assert!(
            tally.bads.len() <= rest,
            "{name} : images différentes : {}",
            ranges(&tally.bads)
        );
    }
}

/// IBUKI au jour 7 : les répliques du perroquet (une balise de son en tête, `08 E` : le code lu
/// seul, la première lettre retardée) et le « Hmm... » à bouche fermée (`08 K0`).
#[test]
#[ignore = "lent (≈ 16 s) : --include-ignored à la clôture d'une étape"]
fn the_ibuki_scene_draws() {
    let Some(tally) = judge("traces/teleport/ibuki7/releve", None) else {
        return;
    };
    assert!(tally.total > 6000, "trop peu d'images : {}", tally.total);
    assert_eq!(
        tally.same,
        tally.total,
        "images différentes : {}",
        ranges(&tally.bads)
    );
}

/// La scène du labo jouée jusqu'après son combat (12.5, M0) : la carte reprise, les gains du
/// combat sur la fiche du bas (l'argent, l'expérience, l'insigne de la classe), la suite.
#[test]
#[ignore = "lent (≈ 10 s) : --include-ignored à la clôture d'une étape"]
fn the_labo_scene_draws_across_its_fight() {
    let Some(tally) = judge("traces/teleport/labo12_fight/releve", None) else {
        return;
    };
    assert!(tally.total > 3500, "trop peu d'images : {}", tally.total);
    assert_eq!(
        tally.same,
        tally.total,
        "images différentes : {}",
        ranges(&tally.bads)
    );
}

/// Le jour 18 (`movie18`) joué jusqu'après le combat de boss : la carte reprise, l'homonyme de
/// `boss` à la vitesse tirée au sort (la liaison des sprites rechargés).
#[test]
#[ignore = "lent (≈ 15 s) : --include-ignored à la clôture d'une étape"]
fn the_boss_scene_draws_across_its_fight() {
    let Some(tally) = judge("traces/teleport/movie18/releve", None) else {
        return;
    };
    assert!(tally.total > 6000, "trop peu d'images : {}", tally.total);
    assert_eq!(
        tally.same,
        tally.total,
        "images différentes : {}",
        ranges(&tally.bads)
    );
}

/// L'après-jeu, AJ3 : Dennis, le rival de la cour de l'école, au jour 21 ; le combat accepté
/// (les gains et la saleté du combat sur la fiche du bas), puis le refus.
#[test]
#[ignore = "lent : --include-ignored à la clôture d'une étape"]
fn the_after_game_rival_draws() {
    for (dir, at_least) in [
        ("traces/teleport/boss_gun/releve", 1700),
        ("traces/teleport/boss_gun_refused/releve", 750),
    ] {
        let Some(tally) = judge(dir, None) else {
            return;
        };
        assert!(
            tally.total > at_least,
            "{dir} : trop peu d'images : {}",
            tally.total
        );
        assert_eq!(
            tally.same,
            tally.total,
            "{dir} : images différentes : {}",
            ranges(&tally.bads)
        );
    }
}

/// AJ3 : les autres rivaux (`rival_releve.sh`, la liste de `teleport_scenes::RIVALS`), le refus
/// et l'acceptation : chaque image de la carte identique au jeu.
#[test]
#[ignore = "lent : --include-ignored à la clôture d'une étape"]
fn the_after_game_rivals_draw() {
    let names = crate::assets_common::rivals::RIVALS;
    crate::par::films(2 * names.len(), |k| {
        let dir = format!(
            "traces/teleport/rival_{}_{}/releve",
            names[k / 2],
            ["no", "yes"][k % 2]
        );
        // Diagnostic (`HADRON_RIVAL=lunax_yes`) : un seul relevé.
        if std::env::var("HADRON_RIVAL").is_ok_and(|r| !dir.contains(&format!("rival_{r}/"))) {
            return Some((0, Vec::<()>::new(), 0));
        }
        let mut tally = judge(&dir, None)?;
        // Entré à pied (`HADRON_RIVAL_FROM`) : la carte voisine de la photo, dont les cellules
        // animées ne sont pas dans la photo, n'est pas comparée ; la carte du rival, si.
        let from = tally.entered.unwrap_or(0);
        // Et les restes nommés du relevé (`rivals::KNOWN`).
        let name = format!("{}_{}", names[k / 2], ["no", "yes"][k % 2]);
        let known = |g: i64| {
            crate::assets_common::rivals::KNOWN
                .iter()
                .any(|r| r.0 == name && (r.1..=r.2).contains(&g))
        };
        let before = tally.bads.iter().filter(|&&g| g < from || known(g)).count();
        tally.bads.retain(|&g| g >= from && !known(g));
        assert!(
            tally.total > 200,
            "{dir} : trop peu d'images : {}",
            tally.total
        );
        assert_eq!(
            tally.same,
            tally.total - before,
            "{dir} : images différentes : {}",
            ranges(&tally.bads)
        );
        Some((0, Vec::<()>::new(), 0))
    });
}

/// Diagnostic : le compte d'une autre scène téléportée (`HADRON_SCENE=andro` ; `HADRON_TINT` :
/// le mode d'un relevé du banc d'essai de `PalFade`).
#[test]
#[ignore = "diagnostic du dessin des scènes téléportées"]
fn a_teleported_scene_diagnostic() {
    if let Ok(name) = std::env::var("HADRON_SCENE") {
        let tint = std::env::var("HADRON_TINT")
            .ok()
            .and_then(|v| v.parse().ok());
        judge(&format!("traces/teleport/{name}/releve"), tint);
    }
}
