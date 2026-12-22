//! 12.5, M5 (EXP-073) : la mission dans la boucle du client (`--game`).
//!
//! Relevé : `teleport_fight.sh` (`traces/teleport/mis_*/fight/`) : la photo de départ, le carnet
//! de la carte (`map_film.log`), celui de la séance de combat et une capture par image.
//!
//! Image : jusqu'ici deux juges regardaient chacun sa moitié : la carte seule (`teleport_scenes`)
//! avec un résultat posé à la main, la séance de combat seule (`mission_frames`). Celui-ci ne
//! pose plus rien : une seule boucle (`Adventure`, celle de `--game`) part de la photo, parle au
//! guide, sort en mission, joue la séance, revient sur la carte et range le résultat ; à la fin,
//! notre partie est comparée à celle du jeu.
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use hadron_client::adventure_flow::{Adventure, ItemsAssets, Step, SystemAssets};
use hadron_client::map_scene::MapScene;

use crate::assets_common::director::{dumped_film_save, resume_map};
use crate::day1_map_frames::{start, tours};
use crate::files::{repo_root, rom, shared_rom, trace};
use crate::fingerprint::fingerprint;
use crate::mission_frames::{RELEASES, Released};
use crate::shop_flow::captured;

/// Ce que la boucle a montré : les tours de carte identiques (état du directeur et générateur),
/// les images de la carte identiques et comparées, les images fausses (carte, séance), et les
/// octets de notre partie qui diffèrent de la dernière photo de celle du jeu.
struct Tally {
    map_tours: usize,
    same: usize,
    total: usize,
    map_bads: Vec<i64>,
    fight_same: usize,
    fight_bads: Vec<i64>,
    block_bads: Vec<usize>,
    /// L'image du premier tour de chargement d'une carte (entrée à pied dans une autre) : avant
    /// elle, la carte de la photo, dont les cellules animées ne sont pas dans la photo.
    entered: Option<i64>,
}

/// La dernière photo du bloc de partie du relevé (`blocks.log`, lignes `D;image;game;hexa`).
pub(crate) fn last_game_photo(dir: &str) -> Option<Vec<u8>> {
    let blocks = trace(format!("{dir}/blocks.log"))?;
    let hex = blocks.lines().rev().find_map(|l| {
        let f: Vec<&str> = l.split(';').collect();
        (f.len() == 4 && f[0] == "D" && f[2] == "game").then_some(f[3])
    })?;
    Some(
        (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).expect("hexa"))
            .collect(),
    )
}

/// Ce qui n'est pas comparé dans le bloc de partie : les variables d'origine des scripts
/// (`ScriptTempVarSet`, bloc + `0x3324`, 256 mots : la simulation les tient à part) et l'état
/// rangé de la carte (`hadron_assets::map_store` : de `g_mapStateStored` à la fin des champs du
/// directeur, puis le personnage retenu, son orientation et son mode, que `AdvDirectorStateStore`
/// range aussi : `0x020D08E4` à `0x020D08EF` ; le concours de nettoyage part en tenant MANB).
pub(crate) const MAP_STATE: std::ops::Range<usize> = 0x3324..0x5408;

/// Des octets en plages (première, dernière).
pub(crate) fn byte_runs(bytes: &[usize]) -> Vec<(usize, usize)> {
    let mut out: Vec<(usize, usize)> = Vec::new();
    for &b in bytes {
        match out.last_mut() {
            Some(r) if r.1 + 1 == b => r.1 = b,
            _ => out.push((b, b)),
        }
    }
    out
}

/// Le compteur du clignotement de la jauge pleine de la carte à la photo de départ du relevé
/// `dir` (le panneau dessinait déjà pendant l'arrivée) : la couleur 15 qu'il blanchit se lit en
/// (31, 358) des captures ; à la première image où elle est au plus blanc (le compteur à 31),
/// on remonte au compte de départ, un pas par tour dessiné (`MapScene::set_soul_blink`).
/// `None` : jauge jamais pleine sur les captures.
fn blink_phase(dir: &str, ts: &[crate::day1_map_frames::Tour]) -> Option<i32> {
    let white = |g: i64| {
        let path = repo_root().join(format!("{dir}/{g:05}.png"));
        let img = image::open(path).ok()?.to_rgb8();
        Some(img.get_pixel(31, 358 - 192 + 192).0 == [251, 251, 251])
    };
    let peak = (2..400).find(|&g| white(g) == Some(true))?;
    // Le tour dessiné dont les images couvrent la crête (le dessin du tour n se voit dès le
    // départ du suivant + 2).
    let d = (0..ts.len().saturating_sub(2)).find(|&n| {
        let (a, b) = (start(ts, n + 1) + 2, start(ts, n + 2) + 2);
        (a..b).contains(&peak)
    })? as i32;
    // Les valeurs du compteur après chaque pas : 1 à 31, puis −30 à 0 (62 pas).
    let value = |p: i32| {
        let p = p.rem_euclid(62);
        if p <= 30 { p + 1 } else { p - 61 }
    };
    // Au pas d (0 : le premier dessin), le compteur vaut 31 (position 30) ; avant le premier
    // pas, la position d'avant.
    Some(value(30 - d - 1))
}

/// Joue le relevé `r` entier dans la boucle du client ; `None` sans ROM ni relevé.
fn play(r: &Released) -> Option<Tally> {
    let (rom, shared) = (rom()?, shared_rom()?);
    let dir = r.fight.dir.trim_end_matches('/');
    let (Some(save), Some(film)) = (dumped_film_save(dir), trace(format!("{dir}/map_film.log")))
    else {
        eprintln!("{dir} absent : test ignoré.");
        return None;
    };
    let saved = hadron_assets::read_saved_game(rom, &save).expect("partie");
    let (mut map, _) = resume_map(rom, dir, &saved.player.0)?;
    let block = std::fs::read(repo_root().join(dir).join("game.bin")).expect("partie en mémoire");
    // L'argent et la saleté de la partie, comme les juges des scènes téléportées.
    map.field.scene.money = i32::from_le_bytes(block[0x18..0x1C].try_into().unwrap());
    map.field.scene.dirt = hadron_assets::owned_dirt(&block);
    let mut scene = MapScene::new(map, &saved);
    scene.load_map(rom).expect("carte posée");
    scene.assume_running();
    let pose = hadron_assets::plain_file(rom, hadron_client::garage_robo::POSE_FILE).expect("pose");
    let mut robo =
        hadron_client::garage_robo::ShownRobo::load(rom, &saved.loadout, &saved.dirt, &pose)
            .expect("Robo de la fiche");
    scene.show_robo(&mut robo);
    let garage = hadron_client::garage_scene::GarageAssets::load(&shared, &save).expect("Garage");
    let mut flow = Adventure::new(
        scene,
        save.system.clone().expect("bloc système"),
        SystemAssets::load(rom).expect("System"),
    )
    .with_items(ItemsAssets::load(rom).expect("Items"))
    .with_parts(hadron_client::part_get::PartsAssets::load(rom).expect("pièces"))
    .with_garage(garage)
    .with_free_battle(
        shared.clone(),
        saved.loadout.clone(),
        Some(std::sync::Arc::new(save.clone())),
    )
    .with_game(block)
    .with_maps(shared)
    .already_started();

    let ts = tours(&film[film.find("\nT;").expect("premier tour") + 1..]);
    if let Some(counter) = blink_phase(dir, &ts) {
        flow.map.set_soul_blink(counter);
    }
    let mut tally = Tally {
        map_tours: 0,
        same: 0,
        total: 0,
        map_bads: Vec::new(),
        fight_same: 0,
        fight_bads: Vec::new(),
        block_bads: Vec::new(),
        entered: None,
    };
    // Les dessins de la carte, comme le juge du jour 1 (`day1_flow`) : rang du tour dont la tête
    // suit, empreinte, première image à part, première image selon la durée du tour.
    let mut drawn: Vec<(usize, u64, Option<u64>, bool)> = Vec::new();
    let (mut loading, mut fought) = (0, 0);
    let mut n = 0;
    while n + 1 < ts.len() {
        let (now, next) = (&ts[n], &ts[n + 1]);
        let frames = next.tick.unwrap_or(now.since);
        let field = &flow.map.field;
        let is_loading = field.loading().is_some()
            || field.loading_named().is_some()
            || field.loading_day().is_some();
        flow.tour(next.keys, frames);
        match flow.step {
            Step::Map => {
                // Les six tours de chargement ne dessinent pas ; le septième entre et joue.
                loading = if is_loading { loading + 1 } else { 0 };
                // (Le dessin d'un tour se voit dès le départ du suivant + 2 : celui d'avant le
                // chargement, jusqu'au départ du tour d'après + 2.)
                if is_loading {
                    tally.entered.get_or_insert(start(&ts, n + 1) + 2);
                }
                if (1..=6).contains(&loading) {
                    n += 1;
                    continue;
                }
                loading = 0;
                let (top, bottom) = flow.screens_at(false);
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
            // La carte est sortie en mission : la séance jouée par la boucle, sous le juge des
            // combats (la logique tour par tour, chaque image).
            Step::FreeBattleStart => {
                fought += 1;
                let t = crate::day1_fight_frames::replay(&r.fight, 0, Some(&mut flow))
                    .expect("relevé du combat");
                assert!(t.logic > 0, "{} : aucun tour de combat comparé", r.name);
                tally.fight_same += t.same;
                tally.fight_bads.extend(
                    t.differ
                        .iter()
                        .filter(|n| !r.known.iter().any(|k| (k.0..=k.1).contains(n))),
                );
                assert_eq!(
                    flow.step,
                    Step::Map,
                    "{} : la carte après la mission",
                    r.name
                );
            }
            other => panic!(
                "{} : tour {n} (image {}) : étape inattendue {other:?}",
                r.name, now.image
            ),
        }
        assert_eq!(
            (flow.map.field.state, flow.map.field.rand.state()),
            (next.state, next.rand),
            "{} : après le tour {n} (image {}) : l'état et le générateur de la carte (jeu : tête \
             de l'image {})",
            r.name,
            now.image,
            next.image
        );
        tally.map_tours += 1;
        n += 1;
    }
    assert_eq!(fought, 1, "{} : une mission jouée", r.name);
    // Les images de la carte : le dessin d'un tour se voit dès le départ du suivant + 2 ; sa
    // dernière image peut montrer la première du tour d'après.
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
                tally.map_bads.push(g);
            }
        }
    }
    // La partie : la nôtre, à la fin de la boucle, contre la dernière photo de celle du jeu.
    // Les variables de la carte, dont notre carte tient une copie, rendues au bloc comme quand
    // la carte est rangée ; l'état rangé de la carte lui-même (`AdvDirectorStateStore`, que le
    // jeu écrit en sortant vers la mission : scripts en cours compris) n'est pas comparé.
    let mut ours = flow.game.as_ref().expect("partie").0.clone();
    hadron_assets::store_map_state(&mut ours, &flow.map.field, 0);
    let theirs = last_game_photo(dir).expect("photo de la partie");
    if std::env::var("HADRON_DUMP_GAME").is_ok() {
        let out = repo_root().join("target/tmp/mission_flow");
        std::fs::create_dir_all(&out).expect("dossier");
        std::fs::write(out.join(format!("{}.bin", r.name)), &ours).expect("écriture");
        std::fs::write(out.join(format!("{}_game.bin", r.name)), &theirs).expect("écriture");
    }
    tally.block_bads = (0..ours.len().min(theirs.len()))
        .filter(|i| !MAP_STATE.contains(i))
        .filter(|&i| ours[i] != theirs[i])
        .collect();
    eprintln!(
        "{} : {} tours de carte identiques ; carte {} images sur {} (écarts {:?}) ; séance {} \
         images identiques (écarts {:?}) ; partie : {} octets différents {:X?}",
        r.name,
        tally.map_tours,
        tally.same,
        tally.total,
        &tally.map_bads[..tally.map_bads.len().min(20)],
        tally.fight_same,
        &tally.fight_bads[..tally.fight_bads.len().min(20)],
        tally.block_bads.len(),
        byte_runs(&tally.block_bads),
    );
    Some(tally)
}

/// Diagnostic : une mission dans la boucle (`HADRON_MISSION=mis_time`, ou `all`), sans rien exiger du
/// dessin ni de la partie.
#[test]
#[ignore = "diagnostic de la mission dans la boucle"]
fn a_mission_loop_diagnostic() {
    match std::env::var("HADRON_MISSION").as_deref() {
        Ok("all") => {
            crate::par::films(RELEASES.len(), |k| {
                play(&RELEASES[k]);
                Some((0, Vec::<()>::new(), 0))
            });
        }
        Ok(name) => {
            let r = RELEASES
                .iter()
                .find(|r| r.name == name)
                .expect("mission inconnue");
            play(r);
        }
        Err(_) => {}
    }
}

/// Les missions relevées, chacune dans une seule boucle du client : la carte et la séance
/// identiques au jeu (hors des restes nommés de `mission_frames`), la partie rangée comme le jeu.
#[test]
#[ignore = "lent : --include-ignored à la clôture d'une étape"]
fn the_missions_play_in_one_loop() {
    crate::par::films(RELEASES.len(), |k| {
        let r = &RELEASES[k];
        let t = play(r)?;
        assert!(t.total > 500, "{} : trop peu d'images de carte", r.name);
        assert_eq!(t.same, t.total, "{} : carte {:?}", r.name, t.map_bads);
        assert!(
            t.fight_bads.is_empty(),
            "{} : séance {:?}",
            r.name,
            t.fight_bads
        );
        assert!(
            t.block_bads.is_empty(),
            "{} : partie {:X?}",
            r.name,
            t.block_bads
        );
        Some((0, Vec::<()>::new(), 0))
    });
}

/// L'après-jeu, AJ3 : Dennis, le rival de la cour de l'école (jour 21, `sub093`, 40 guns posés
/// par `HADRON_POKE`), dans une seule boucle du client : la carte, la question, le combat, le
/// retour et la partie identiques au jeu.
#[test]
#[ignore = "lent : --include-ignored à la clôture d'une étape"]
fn the_after_game_rival_plays_in_one_loop() {
    let r = Released {
        name: "boss_gun",
        fight: crate::day1_fight_frames::battle("traces/teleport/boss_gun/fight/", "sub093"),
        known: &[(3234, 3234, crate::day1_fight_frames::LOAD_DMA)],
    };
    let Some(t) = play(&r) else {
        return;
    };
    assert!(t.total > 1500, "trop peu d'images de carte : {}", t.total);
    assert_eq!(t.same, t.total, "carte {:?}", t.map_bads);
    assert!(t.fight_bads.is_empty(), "séance {:?}", t.fight_bads);
    assert!(t.block_bads.is_empty(), "partie {:X?}", t.block_bads);
}

/// Témoin : `mis_time` jouée avec l'aide d'un autre relevé (nos PV à 1 au lieu de ceux de
/// l'adversaire) : le combat joué par la boucle s'écarte du jeu (le juge regarde bien la séance
/// que la boucle a montée).
#[test]
#[ignore = "lent (≈ 15 s) : --include-ignored à la clôture d'une étape"]
#[should_panic(expected = "la logique s'écarte du jeu")]
fn another_help_breaks_the_mission_loop() {
    use crate::day1_fight_frames::{Help, StoryFight};
    let witness = Released {
        name: "mis_time (témoin)",
        fight: StoryFight {
            dir: "traces/teleport/mis_time/fight/",
            commander: "",
            rules: "",
            help: Help::OursOneHp,
            mission: Some((3, 0)),
        },
        known: &[],
    };
    if play(&witness).is_none() {
        panic!("la logique s'écarte du jeu (ROM ou relevé absents : témoin sans objet)");
    }
}

/// La silhouette de la fusion change de page toutes les 40 images : le jeu écrit `BG0CNT` en
/// plein balayage de l'écran du bas, à une ligne qui suit son temps de calcul (88 à 106 dans
/// `hadron_lv4`) ; l'image de la bascule montre le haut de l'ancienne page, le bas de la
/// nouvelle (non imité : temps de la console).
pub(crate) const SILHOUETTE_TEAR: &str =
    "silhouette de la fusion : BG0CNT écrit en plein balayage (temps de calcul de la console)";
/// L'arrivée de l'écran d'avant-combat montré avec sa jauge : le cadre du titre une image plus
/// tôt chez nous, la réplique une lettre plus loin dans le jeu. Relevé (M6-c0, `HADRON_PEEK` du
/// compteur de balayages de chaque tour, `FrameTickState`) : un tour de chargement de 10
/// balayages (1 325), puis deux tours de 2 balayages chacun **dans deux images consécutives**
/// (1 328, 1 329) : la console a fait deux tours pendant une seule image ; les comptes du carnet
/// (`RT`, 10, 2, 2, 3) sont donc justes, l'écart vient de ce que l'écran montre à ces images.
// décision : minutage de la console (où le chargement finit dans l'image), non imité par le
// client (deux images par tour) ; le juge le nomme.
pub(crate) const READY_ARRIVAL: &str =
    "arrivée de l'avant-combat à jauge : deux tours dans une image (minutage du chargement)";
/// La première image de la scène de fin d'une défaite : le bas encore blanc dans le jeu, déjà
/// levé d'un cran chez nous ; le haut identique. Relevé (M6-c0, compteur de balayages de chaque
/// tour, `FrameTickState`) : les tours de la scène partent aux images 4 944 (après le
/// chargement), 4 945, 4 946, 4 948 ; le carnet (lignes `Z` : 4 943, 4 945, 4 947) place notre
/// premier pas une image trop tôt.
// décision : minutage de la console (où le chargement finit dans l'image), non imité par le
// client ; le juge le nomme.
pub(crate) const END_WHITE: &str =
    "scène de fin, première image : le bas encore blanc dans le jeu (minutage du chargement)";

/// M6-b, b4 (EXP-074) : Hadron au sous-sol (`sub119`, jour 21, la Fusion débloquée), joué sans
/// aide dans une seule boucle du client : la carte et sa jauge, l'écran d'avant-combat, le
/// combat (notre Fusion touchée), la fin, le retour et la partie identiques au jeu.
#[test]
#[ignore = "lent : --include-ignored à la clôture d'une étape"]
fn the_basement_hadron_plays_in_one_loop() {
    use crate::day1_fight_frames::{Help, StoryFight};
    let r = Released {
        name: "hadron_lv4",
        fight: StoryFight {
            dir: "traces/teleport/hadron_lv4/fight/",
            commander: "sub119",
            rules: "sys_battle",
            help: Help::None,
            mission: None,
        },
        known: &[
            (1328, 1328, READY_ARRIVAL),
            (1330, 1330, READY_ARRIVAL),
            (2322, 2322, SILHOUETTE_TEAR),
            (2362, 2362, SILHOUETTE_TEAR),
            (2402, 2402, SILHOUETTE_TEAR),
            (2442, 2442, SILHOUETTE_TEAR),
            (2482, 2482, SILHOUETTE_TEAR),
            (2521, 2521, SILHOUETTE_TEAR),
            (2561, 2561, SILHOUETTE_TEAR),
            (2601, 2601, SILHOUETTE_TEAR),
            (2641, 2641, SILHOUETTE_TEAR),
            (2680, 2680, SILHOUETTE_TEAR),
            (2720, 2720, SILHOUETTE_TEAR),
            (2760, 2760, SILHOUETTE_TEAR),
            (2800, 2800, SILHOUETTE_TEAR),
            (2839, 2839, SILHOUETTE_TEAR),
            (2879, 2879, SILHOUETTE_TEAR),
            (2919, 2919, SILHOUETTE_TEAR),
            (2959, 2959, SILHOUETTE_TEAR),
            (2999, 2999, SILHOUETTE_TEAR),
            (3039, 3039, SILHOUETTE_TEAR),
            (3078, 3078, SILHOUETTE_TEAR),
            (3117, 3117, SILHOUETTE_TEAR),
            (3157, 3157, SILHOUETTE_TEAR),
            (3197, 3197, SILHOUETTE_TEAR),
            (3201, 3201, SILHOUETTE_TEAR),
            (4944, 4944, END_WHITE),
        ],
    };
    let Some(t) = play(&r) else {
        return;
    };
    // Parti de `s_sta_Lv3`, entré à pied dans `s_sta_Lv4` : la carte de la photo n'est pas
    // jugée (ses cellules animées ne sont pas dans la photo, comme pour les rivaux).
    let entered = t.entered.expect("entré à pied");
    let after: Vec<i64> = t
        .map_bads
        .iter()
        .copied()
        .filter(|&g| g >= entered)
        .collect();
    assert!(t.total > 500, "trop peu d'images de carte : {}", t.total);
    assert!(after.is_empty(), "carte {after:?}");
    assert!(t.fight_bads.is_empty(), "séance {:?}", t.fight_bads);
    assert!(t.block_bads.is_empty(), "partie {:X?}", t.block_bads);
}

/// Une image d'un tour de trois images (console ralentie) : le dessin d'un tour plus tard.
pub(crate) const SLOW_TOUR: &str = "tour de trois images de la console (ralentie)";
/// La première image du combat après son chargement : le bas encore noir dans le jeu (défaut
/// de la console, comme `LOAD_DMA`).
pub(crate) const FIGHT_START_LOAD: &str =
    "première image du combat : le bas encore noir dans le jeu (chargement)";

/// Un combat du jour 18 : l'adversaire, ses règles, l'aide, l'image où sa séance commence, ses
/// restes nommés.
type BossFight = (
    &'static str,
    &'static str,
    crate::day1_fight_frames::Help,
    i64,
    &'static [(i64, i64, &'static str)],
);

/// M6-b, b4 (EXP-074) : les trois combats du jour 18 (`hadron18`), séance par séance : `cmd117`
/// (à 1 PV), `cmd099` (Hadron en Fusion automatique) et `cmd118` (les deux Robos automatiques),
/// la jauge gardée lue dans la partie d'avant chaque combat ; la logique et chaque image.
#[test]
#[ignore = "lent : --include-ignored à la clôture d'une étape"]
fn the_day_eighteen_bosses_look_like_the_game() {
    use crate::day1_fight_frames::{Help, StoryFight, replay_from};
    const DIR: &str = "traces/teleport/hadron18/fight/";
    // La séance commence après chaque trou du carnet de la carte (images 4 252, 10 648, 20 439).
    // Les règles : la variable 0x33 du script, `sys_battle1` (sans reprise) sauf pour
    // `cmd118`, `sys_battle` (le jeu y pose « TRY AGAIN? »).
    let fights: [BossFight; 3] = [
        (
            "cmd117",
            "sys_battle1",
            Help::FoeOneHp,
            4252,
            &[
                (5467, 5467, SLOW_TOUR),
                (5775, 5775, crate::day1_fight_frames::LOAD_DMA),
            ],
        ),
        (
            "cmd099",
            "sys_battle1",
            Help::None,
            10648,
            &[
                (11203, 11203, FIGHT_START_LOAD),
                (13267, 13267, crate::day1_fight_frames::LOAD_DMA),
            ],
        ),
        (
            "cmd118",
            "sys_battle",
            Help::None,
            20439,
            &[
                (21747, 21747, SILHOUETTE_TEAR),
                (22241, 22241, SLOW_TOUR),
                (21741, 21741, SILHOUETTE_TEAR),
                (21786, 21786, SILHOUETTE_TEAR),
                (21826, 21826, SILHOUETTE_TEAR),
                (21866, 21866, SILHOUETTE_TEAR),
                (21906, 21906, SILHOUETTE_TEAR),
                (21946, 21946, SILHOUETTE_TEAR),
                (21986, 21986, SILHOUETTE_TEAR),
                (22024, 22024, SILHOUETTE_TEAR),
                (22064, 22064, SILHOUETTE_TEAR),
                (22104, 22104, SILHOUETTE_TEAR),
                (22144, 22144, SILHOUETTE_TEAR),
                (22184, 22184, SILHOUETTE_TEAR),
                (22224, 22224, SILHOUETTE_TEAR),
                (22265, 22265, SILHOUETTE_TEAR),
                (22305, 22305, SILHOUETTE_TEAR),
                (22345, 22345, SILHOUETTE_TEAR),
                (22385, 22385, SILHOUETTE_TEAR),
                (22425, 22425, SILHOUETTE_TEAR),
                (22465, 22465, SILHOUETTE_TEAR),
                (22505, 22505, SILHOUETTE_TEAR),
                (22545, 22545, SILHOUETTE_TEAR),
                (22585, 22585, SILHOUETTE_TEAR),
                (22625, 22625, SILHOUETTE_TEAR),
                (22665, 22665, SILHOUETTE_TEAR),
                (22705, 22705, SILHOUETTE_TEAR),
                (22745, 22745, SILHOUETTE_TEAR),
                (22785, 22785, SILHOUETTE_TEAR),
                (22825, 22825, SILHOUETTE_TEAR),
                (22865, 22865, SILHOUETTE_TEAR),
                (22902, 22902, SILHOUETTE_TEAR),
                (22942, 22942, SILHOUETTE_TEAR),
                (22982, 22982, SILHOUETTE_TEAR),
                (23022, 23022, SILHOUETTE_TEAR),
                (23062, 23062, SILHOUETTE_TEAR),
                (23101, 23101, SILHOUETTE_TEAR),
                (23141, 23141, SILHOUETTE_TEAR),
                (23181, 23181, SILHOUETTE_TEAR),
                (23221, 23221, SILHOUETTE_TEAR),
                (23261, 23261, SILHOUETTE_TEAR),
                (23301, 23301, SILHOUETTE_TEAR),
                (23341, 23341, SILHOUETTE_TEAR),
                (23381, 23381, SILHOUETTE_TEAR),
                (23421, 23421, SILHOUETTE_TEAR),
                (23461, 23461, SILHOUETTE_TEAR),
                (23501, 23501, SILHOUETTE_TEAR),
                (23540, 23540, SILHOUETTE_TEAR),
                (23580, 23580, SILHOUETTE_TEAR),
                (23620, 23620, SILHOUETTE_TEAR),
                (23660, 23660, SILHOUETTE_TEAR),
                (23975, 23975, SILHOUETTE_TEAR),
                (23700, 23700, SILHOUETTE_TEAR),
                (23740, 23740, SILHOUETTE_TEAR),
                (23780, 23780, SILHOUETTE_TEAR),
                (23818, 23818, SILHOUETTE_TEAR),
                (23858, 23858, SILHOUETTE_TEAR),
                (23974, 23974, crate::day1_fight_frames::LOAD_DMA),
            ],
        ),
    ];
    let mut failed = Vec::new();
    for (commander, rules, help, from, known) in fights {
        let f = StoryFight {
            dir: DIR,
            commander,
            rules,
            help,
            mission: None,
        };
        let Some(t) = replay_from(&f, 0, None, from) else {
            return;
        };
        let unknown: Vec<i64> = t
            .differ
            .iter()
            .copied()
            .filter(|n| !known.iter().any(|k| (k.0..=k.1).contains(n)))
            .collect();
        eprintln!(
            "{commander} : {} tours de logique, {} images identiques, écarts {:?}",
            t.logic,
            t.same,
            byte_runs(&unknown.iter().map(|&n| n as usize).collect::<Vec<_>>())
        );
        assert!(t.logic > 0, "{commander} : rien de comparé");
        if !unknown.is_empty() {
            failed.push(commander);
        }
    }
    assert!(failed.is_empty(), "images différentes : {failed:?}");
}

/// M6-c0, lot c (EXP-074) : le combat du jour 8 contre `cmd046` (`air_fusion`), notre corps
/// `LT_01` : notre Fusion touchée pendant l'élan d'un vol, la Fusion de l'adversaire jusqu'à son
/// `SB_OFF` ; la logique et chaque image de la séance.
#[test]
#[ignore = "lent : --include-ignored à la clôture d'une étape"]
fn the_fusion_touched_in_flight_looks_like_the_game() {
    use crate::day1_fight_frames::{Help, StoryFight, replay_from};
    let f = StoryFight {
        dir: "traces/teleport/air_fusion/fight/",
        commander: "cmd046",
        rules: "sys_battle",
        help: Help::None,
        mission: None,
    };
    let known: &[(i64, i64, &str)] = &[
        (1949, 1949, SILHOUETTE_TEAR),
        (1973, 1973, SILHOUETTE_TEAR),
        (2012, 2012, SILHOUETTE_TEAR),
        (2052, 2052, SILHOUETTE_TEAR),
        (2090, 2090, SILHOUETTE_TEAR),
        (2130, 2130, SILHOUETTE_TEAR),
        (2169, 2169, SILHOUETTE_TEAR),
        (2208, 2208, SILHOUETTE_TEAR),
        (2248, 2248, SILHOUETTE_TEAR),
        (2288, 2288, SILHOUETTE_TEAR),
        (2328, 2328, SILHOUETTE_TEAR),
        (2368, 2368, SILHOUETTE_TEAR),
        (2407, 2407, SILHOUETTE_TEAR),
        (2447, 2447, SILHOUETTE_TEAR),
        (2487, 2487, SILHOUETTE_TEAR),
        (2527, 2527, SILHOUETTE_TEAR),
        (2567, 2567, SILHOUETTE_TEAR),
        (2607, 2607, SILHOUETTE_TEAR),
        (2647, 2647, SILHOUETTE_TEAR),
        (2687, 2687, SILHOUETTE_TEAR),
        (2726, 2726, SILHOUETTE_TEAR),
        (2766, 2766, SILHOUETTE_TEAR),
        (2806, 2806, SILHOUETTE_TEAR),
        (2844, 2844, SILHOUETTE_TEAR),
        (7870, 7870, crate::day1_fight_frames::LOAD_DMA),
    ];
    let Some(t) = replay_from(&f, 0, None, 0) else {
        return;
    };
    let unknown: Vec<usize> = t
        .differ
        .iter()
        .filter(|n| !known.iter().any(|k| (k.0..=k.1).contains(n)))
        .map(|&n| n as usize)
        .collect();
    eprintln!(
        "air_fusion : {} tours de logique, {} images identiques, écarts {:?}",
        t.logic,
        t.same,
        byte_runs(&unknown)
    );
    assert!(t.logic > 1000, "trop peu de tours : {}", t.logic);
    assert!(unknown.is_empty(), "images différentes");
}
