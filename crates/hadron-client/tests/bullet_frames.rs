//! Les balles et leurs traînées dessinées par notre puce imitée, contre le jeu (Phase 9,
//! sous-étape 5, EXP-046, pas 1c et 1d).
//!
//! Image : on rejoue le film « pistolet » du balayage (EXP-037 : un tir au sol, un tir en l'air)
//! et, à chaque image relevée dans BizHawk, on compare notre liste de polygones à la table de
//! melonDS, polygone par polygone (module `polys`, comme `software_frames.rs`), puis notre
//! image à la capture de l'écran suivant. On regarde surtout les blocs des balles (modèles
//! `BLT_…`, numéros 5 à 14) et de leurs traînées (numéro 31).
//!
//! Deux jeux de relevés :
//! - `traces/probe/bullets/` (`tools/bizhawk-lua/bullet_draw.lua`, pas 1c) : `GU_BASIC` sans
//!   traînée, `GU_V_LASER` et `GU_DRAGON` à traînée ; test rapide ;
//! - `traces/probe/bullet_sweep/` (`tools/bizhawk-lua/bullet_sweep.lua`, pas 1d) : toutes les
//!   fiches de pistolet ; test du balayage (`--include-ignored`), `HADRON_BULLET_ONLY=gun017`
//!   pour une seule fiche.
//!
//! Décalage : le relevé de la fin de l'image N montre le pas noté N − 1 à N − 4 (selon la
//! parité du film) ; le test garde le meilleur.
//!
//! Pas encore dessinés par `software` : les effets du Robo (étoile du canon, éclat de la
//! touche : quadrilatères `001F0083`). Un relevé qui en a un est mis à part (la traînée qui suit
//! l'effet hérite de ses coordonnées de texture) ; tous les autres doivent être identiques.
//!
//! Sans ROM ou sans relevé, le test l'annonce et s'arrête. Planches (jeu | nous | écarts) dans
//! `CARGO_TARGET_TMPDIR`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use hadron_assets::Venue;
use hadron_client::film::film_training;
use hadron_client::setup::{Fight, Setup, load_fight};
use hadron_client::software::{DrawList, SoftwareScene};
use hadron_difftest::Film;
use hadron_sim::training::Fusion;

use crate::assets_common::par_map;
use crate::polys;

use polys::{Poly, compare, read_game};

use crate::files::{repo_root, rom};

/// Le compteur des réacteurs (`objet + 0x04`, + 1 à chaque `UpdateRobo` depuis la création
/// du Robo) au départ des films du garage, à 5 près (seul `compteur mod 5` compte : l'image de
/// la boucle) : tous partent de la même sauvegarde d'état et font les mêmes pas avant le film
/// `[CRA][mesuré EXP-050]` (2 : les 3 808 polygones de réacteurs des balayages identiques au
/// jeu ; 0, 1, 3 ou 4 : 64 sur 160 dans `bomb033`).
const GARAGE_JETS_COUNTER: u16 = 2;

/// Les pistolets du relevé du pas 1c : fichiers des fiches.
const PROBED: [&str; 3] = ["gun001", "gun017", "gun009"];

/// Les relevés compris mais pas encore reproduits : (fiche, image du relevé, raison). Ils sont
/// mis à part comme ceux à effet du Robo.
const KNOWN: &[(&str, i64, &str)] = &[
    (
        "gun026",
        4641,
        "`GU_CATCH` : notre Robo dans l'état 19 ; sa place simulée est celle du jeu (ligne `I` \
         du relevé), mais le jeu le dessine, ombre comprise, environ 1 pixel à côté (arène \
         identique) : règle du dessin dans cet état `[INCONNU]`, hors des balles",
    ),
    (
        "pod023",
        4769,
        "`PO_YAJUE` : notre Robo dans l'état 7 (voir l'image 4789)",
    ),
    (
        "pod023",
        4789,
        "`PO_YAJUE` : notre Robo sort de l'état 7 (pas 4781 à 4786), une des animations jamais \
         relevées que la Phase 8 a reportées (états 7, 14, 15, 18, 21) ; sa place simulée est \
         celle du jeu (ligne `I`), seul son dessin diffère ; hors des pods",
    ),
];

/// Le genre d'un polygone du jeu, d'après ses attributs : balle (numéro 5 à 14), traînée
/// (numéro 31), et ce que `software` ne reproduit pas encore (sous-étape 5) : effet du Robo
/// (numéro 0, opaque : étoile du canon, éclat de la touche, `KABE_HIT` ; les masques d'ombre,
/// numéro 0 aussi, ont l'alpha 15), réacteurs (`011F00C3` : image de leur animation
/// `[CRA][CONFIRMÉ EXP-050]`), Robo invulnérable (pièce de Robo `01xx0083` à alpha < 31 : le corps entier
/// à l'alpha 16, mesuré ici ; l'ombre, numéro 1 aussi, est `010F00F0`) ; le reste.
fn kind(p: &Poly) -> &'static str {
    kind_of(p.attr)
}

/// [`kind`] d'après les seuls attributs.
fn kind_of(attr: u32) -> &'static str {
    let id = (attr >> 24) & 0x3F;
    let alpha = (attr >> 16) & 0x1F;
    match id {
        5..=14 => "balle",
        // La traînée (numéro 31) est sans lampe ; les matériaux d'une explosion (numéros 31 +
        // matériau + case, `DrawBombs`) en ont.
        31 if attr & 0xF == 0 => "traînée",
        // Le halo de charge (`ChargeEffect`, `0x020F06C8`), numéro 50 et alpha qui varie :
        // `BM_CHARGE`, `PO_CHARGE`, `PO_VIOLENT` ; dessiné par `EffectLooks::draw_charge`.
        50 => "charge",
        31..=63 => "explosion",
        // Le masque d'ombre a aussi le numéro 0, mais le mode 3 (ombre). `KABE_HIT` (deux
        // faces, `001F00C3`, pas encore dessiné) ; les effets de la liste du Robo (`GUN_FIRE`,
        // `HIDAN`, `GUN_KABE_HIT`… : `…0083`), dessinés et comparés depuis le carnet.
        0 if attr & 0xFF == 0xC3 => "kabe_hit",
        0 if (attr >> 4) & 3 != 3 => "effet",
        1 if attr & 0xFF == 0xC3 => "réacteurs",
        1 if attr & 0xFF == 0x83 && alpha < 31 => "invulnérable",
        _ => "reste",
    }
}

/// Un polygone que `software` ne reproduit pas encore (voir [`kind`]) : le relevé qui en a un
/// est mis à part.
fn set_aside(p: &Poly) -> bool {
    matches!(kind(p), "kabe_hit")
}

/// Ce que donne la comparaison d'une fiche.
#[derive(Default)]
struct GunResult {
    /// Relevés comparés ; propres (rien de mis à part, voir `set_aside`) ; dont entièrement identiques.
    frames: usize,
    clean: usize,
    clean_same: usize,
    /// Par genre : polygones du jeu, à nous, identiques (blocs appariés).
    by_kind: BTreeMap<&'static str, (usize, usize, usize)>,
    /// Captures comparées ; écarts de la 3D sur les relevés propres, sur ceux mis à part.
    shots: usize,
    clean_odd: usize,
    effect_odd: usize,
    /// Les premiers écarts (texte).
    errors: Vec<String>,
    /// Écran entier : captures qui montrent la 2D du même tour que la 3D (les autres, celle du
    /// tour d'avant).
    same_2d: usize,
}

#[test]
fn bullets_draw_like_the_game() {
    let Some(rom) = rom() else { return };
    let mut compared = 0;
    for gun in PROBED {
        if let Some(r) = check_sheet(rom, "traces/probe/bullets", "gun", gun, true) {
            compared += r.frames;
            assert_eq!(
                r.clean_same, r.clean,
                "{gun} : listes différentes sur les relevés propres"
            );
            assert_eq!(
                r.clean_odd, 0,
                "{gun} : écarts de la 3D à l'écran sur les relevés propres"
            );
        }
    }
    assert!(compared > 0, "aucun relevé comparé");
}

/// Les débris d'une caisse qui casse (EXP-047, palier 4) : la scène `dragon_caisse`
/// (`GU_DRAGON` contre la caisse du garage) relevée une image sur deux pendant les tirs au sol
/// (`debris_draw.lua`) ; la caisse cassée disparaît du décor et ses débris jouent.
#[test]
#[ignore = "lent (≈ 18 s dans la batterie complète) : --include-ignored à la clôture d'une étape"]
fn debris_draw_like_the_game() {
    let Some(rom) = rom() else { return };
    let Some(r) = check_sheet(rom, "traces/probe/debris", "gun", "gun009", true) else {
        return;
    };
    assert!(r.frames > 0, "aucun relevé comparé");
    assert_eq!(
        r.clean_same, r.clean,
        "débris : listes différentes sur les relevés propres"
    );
    assert_eq!(
        r.clean_odd, 0,
        "débris : écarts de la 3D à l'écran sur les relevés propres"
    );
}

/// La lueur rouge de l'attaque chargée (EXP-049) : la scène `charge_loin` (`SP_07`, X hors de
/// portée) relevée une image sur deux (`charge_draw.lua`).
#[test]
fn charge_glow_draws_like_the_game() {
    let Some(rom) = rom() else { return };
    let Some(r) = check_sheet(rom, "traces/probe/charge", "gun", "gun001", true) else {
        return;
    };
    assert!(r.frames > 0, "aucun relevé comparé");
    assert_eq!(
        r.clean_same, r.clean,
        "charge : listes différentes sur les relevés propres"
    );
    assert_eq!(
        r.clean_odd, 0,
        "charge : écarts de la 3D à l'écran sur les relevés propres"
    );
}

/// La Fusion pure au dessin (EXP-051, palier 1) : la scène `fusion` (`SP_07`, toute la fusion
/// puis l'après-fusion) relevée par `fusion_draw.lua` ; comparée à partir de la fin de la scène
/// de transformation (le théâtre : palier 2).
#[test]
#[ignore = "lent (≈ 18 s dans la batterie complète) : --include-ignored à la clôture d'une étape"]
fn fusion_draws_like_the_game() {
    let Some(rom) = rom() else { return };
    let options = Options {
        fusion: true,
        from: FUSION_ARENA_FROM,
        ..Options::default()
    };
    let Some(r) = check_sheet_with(rom, "traces/probe/fusion", "gun", "gun001", true, options)
    else {
        return;
    };
    assert!(r.frames > 0, "aucun relevé comparé");
    assert_eq!(
        r.clean_same, r.clean,
        "fusion : listes différentes sur les relevés propres"
    );
    assert_eq!(
        r.clean_odd, 0,
        "fusion : écarts de la 3D à l'écran sur les relevés propres"
    );
}

/// La scène de transformation de la Fusion pure (EXP-051, palier 2) : les relevés 4447 à 4579
/// de `fusion_draw.lua` (fondu d'entrée, théâtre, sortie), listes de polygones comparées ; les
/// captures, elles, attendent la 2D de la scène (pas 2c).
#[test]
fn fusion_scene_draws_like_the_game() {
    let Some(rom) = rom() else { return };
    let options = Options {
        fusion: true,
        from: 4447,
        to: FUSION_ARENA_FROM - 1,
        full: false,
    };
    let Some(r) = check_sheet_with(rom, "traces/probe/fusion", "gun", "gun001", true, options)
    else {
        return;
    };
    assert!(r.frames > 0, "aucun relevé comparé");
    assert_eq!(
        r.clean_same, r.clean,
        "scène : listes différentes sur les relevés propres"
    );
}

/// La scène de la Fusion pure aux deux écrans entiers (EXP-051, pas 2c) : en haut 3D, fond,
/// HUD, luminosité ; en bas le HUD du bas ; contre les captures de `fusion_draw.lua`, du pas
/// qui touche l'écran au retour dans l'arène.
#[test]
#[ignore = "lent (≈ 23 s dans la batterie complète) : --include-ignored à la clôture d'une étape"]
fn fusion_scene_screens_like_the_game() {
    let Some(rom) = rom() else { return };
    let options = Options {
        fusion: true,
        from: 4447,
        to: FUSION_ARENA_FROM,
        full: true,
    };
    let Some(r) = check_sheet_with(rom, "traces/probe/fusion", "gun", "gun001", true, options)
    else {
        return;
    };
    assert!(r.shots > 0, "aucune capture comparée");
    eprintln!(
        "   2D du même tour que la 3D sur {} captures sur {}",
        r.same_2d, r.shots
    );
    assert_eq!(r.clean_odd, 0, "scène : écarts à l'écran du haut");
}

/// Le départ de l'horloge de « START Back » (image, modulo 80) : celui de `top_screen.rs`.
const START_BACK_ORIGIN: i64 = 45;

/// Le premier relevé de `fusion_draw.lua` comparé au palier 1 : le film reprend l'arène à
/// l'image 4577 (« B 1 ») ; le relevé 4580 a sa liste identique au jeu, mais sa capture (4581)
/// est encore assombrie par la fin du fondu de sortie de la scène (luminosité de l'écran, non
/// rendue ici : palier 2).
const FUSION_ARENA_FROM: i64 = 4588;

/// Le balayage de toutes les fiches de pistolet (pas 1d).
#[test]
#[ignore = "balayage : lancer avec --include-ignored"]
fn every_gun_draws_like_the_game() {
    sweep("traces/probe/bullet_sweep", &["gun"]);
}

/// Les bombes et les pods de deux fiches types (palier 2, pas 2c), sur le relevé du balayage.
#[test]
#[ignore = "lent (≈ 15 s dans la batterie complète) : --include-ignored à la clôture d'une étape"]
fn bombs_and_pods_draw_like_the_game() {
    let Some(rom) = rom() else { return };
    let mut compared = 0;
    for (family, sheet) in [("bomb", "bomb001"), ("pod", "pod001")] {
        if let Some(r) = check_sheet(rom, "traces/probe/projectile_sweep", family, sheet, true) {
            compared += r.frames;
            assert_eq!(
                r.clean_same, r.clean,
                "{sheet} : listes différentes sur les relevés propres"
            );
            assert_eq!(
                r.clean_odd, 0,
                "{sheet} : écarts de la 3D à l'écran sur les relevés propres"
            );
        }
    }
    if compared == 0 {
        eprintln!("relevé des bombes et des pods absent : test ignoré.");
    }
}

/// Le balayage de toutes les fiches de bombe et de pod (palier 2).
#[test]
#[ignore = "balayage : lancer avec --include-ignored"]
fn every_bomb_and_pod_draws_like_the_game() {
    sweep("traces/probe/projectile_sweep", &["bomb", "pod"]);
}

/// Compare toutes les fiches des familles `families` relevées dans `dir` ; échoue si une fiche
/// a un écart sur ses relevés propres. `HADRON_BULLET_ONLY=<fiche>` : une seule fiche.
fn sweep(dir: &str, families: &[&str]) {
    let Some(rom) = rom() else { return };
    let root = repo_root();
    let Ok(entries) = std::fs::read_dir(root.join(dir)) else {
        eprintln!("{dir} absent : test ignoré.");
        return;
    };
    let only = std::env::var("HADRON_BULLET_ONLY").ok();
    // Les films : `<famille>_<fiche>.log` (sans `_vertices`).
    let mut sheets: Vec<(String, String)> = entries
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter_map(|n| {
            let stem = n.strip_suffix(".log")?;
            let (family, sheet) = stem.split_once('_')?;
            (families.contains(&family) && !sheet.ends_with("_vertices"))
                .then(|| (family.to_owned(), sheet.to_owned()))
        })
        .filter(|(_, s)| only.as_deref().is_none_or(|o| o == s))
        .collect();
    sheets.sort();
    // Les fiches sont indépendantes : contrôlées sur tous les fils à la fois. Les messages de
    // deux fiches peuvent se mêler ; le détail d'une seule : `HADRON_BULLET_ONLY`.
    let results = par_map(&sheets, |(family, sheet)| {
        check_sheet(rom, dir, family, sheet, false)
    });
    let mut failures = Vec::new();
    let mut totals: BTreeMap<&str, (usize, usize, usize)> = BTreeMap::new();
    let (mut frames, mut clean, mut clean_same) = (0, 0, 0);
    for ((_, gun), r) in sheets.iter().zip(results) {
        let Some(r) = r else {
            continue;
        };
        frames += r.frames;
        clean += r.clean;
        clean_same += r.clean_same;
        for (k, (g, o, s)) in &r.by_kind {
            let t = totals.entry(k).or_default();
            t.0 += g;
            t.1 += o;
            t.2 += s;
        }
        if r.clean_same != r.clean || r.clean_odd != 0 {
            failures.push(format!(
                "{gun} : {} / {} relevés propres identiques, {} écarts de la 3D ; {:?}",
                r.clean_same,
                r.clean,
                r.clean_odd,
                r.errors.first()
            ));
        }
    }
    eprintln!(
        "balayage : {} fiches, {frames} relevés, {clean} propres, dont {clean_same} \
         entièrement identiques",
        sheets.len()
    );
    for (k, (g, o, s)) in &totals {
        eprintln!("   {k:<8} jeu {g:>7}  nous {o:>7}  identiques {s:>7}");
    }
    for f in &failures {
        eprintln!("   {f}");
    }
    assert!(
        failures.is_empty(),
        "{} fiches avec des écarts",
        failures.len()
    );
}

/// Rejoue le film `dir/<family>_<sheet>.log`, notre Robo équipé de la fiche `sheet` (pistolet,
/// bombe ou pod selon `family`), et compare chaque relevé de `…_vertices.log` et chaque
/// capture `…_<N + 1>.png`. `verbose` : imprime le détail. `None` si le film ou le relevé
/// manque.
fn check_sheet(
    rom: &hadron_rom::Rom,
    dir: &str,
    family: &str,
    sheet: &str,
    verbose: bool,
) -> Option<GunResult> {
    check_sheet_with(rom, dir, family, sheet, verbose, Options::default())
}

/// Les réglages d'une comparaison : la Fusion pure permise et la jauge pleine au départ du
/// film (scène `fusion`, saleté coupée comme dans l'arène de test : `[S + 0x32C]` = 0) ; les
/// relevés comparés à partir de l'image `from`.
#[derive(Clone, Copy)]
struct Options {
    fusion: bool,
    from: i64,
    /// La dernière image comparée (comprise).
    to: i64,
    /// Les captures comparées à l'écran du haut entier (3D, fond, HUD, luminosité :
    /// `SoftwareScene::screen_of`), et non à la 3D seule.
    full: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            fusion: false,
            from: i64::MIN,
            to: i64::MAX,
            full: false,
        }
    }
}

/// [`check_sheet`] avec ses réglages.
fn check_sheet_with(
    rom: &hadron_rom::Rom,
    dir: &str,
    family: &str,
    sheet: &str,
    verbose: bool,
    options: Options,
) -> Option<GunResult> {
    let root = repo_root();
    let gun = &format!("{family}_{sheet}");
    let film_path = format!("{dir}/{gun}.log");
    let vertex_path = format!("{dir}/{gun}_vertices.log");
    let (Ok(film_text), Ok(vertex_text)) = (
        std::fs::read_to_string(root.join(&film_path)),
        std::fs::read_to_string(root.join(&vertex_path)),
    ) else {
        eprintln!("{film_path} ou {vertex_path} absent : {gun} sauté.");
        return None;
    };
    let mut setup = Setup::default();
    match family {
        "gun" => setup.loadout.gun = sheet.to_owned(),
        "bomb" => setup.loadout.bomb = sheet.to_owned(),
        "pod" => setup.loadout.pod = sheet.to_owned(),
        _ => panic!("famille inconnue : {family}"),
    }
    let Fight {
        mut actors,
        arena,
        params,
        ..
    } = load_fight(rom, &setup).expect("combat");
    let venue = Venue::load(rom, &setup.arena).expect("lieu");
    let mut scene = SoftwareScene::load(rom, &venue, &setup.loadout).expect("scène");
    let film = Film::parse(&film_text).expect("film lisible");
    // Sur un polygone sans texture, les coordonnées de texture n'ont aucun effet à l'écran ; la
    // puce y note celles du dernier `TEXCOORD` envoyé, parfois par un effet du Robo caché ou
    // hors champ (pas encore dessiné, sans polygone dans la liste : traînées de `gun033`,
    // `gun040`, `gun046` à l'image 4489). Elles sont effacées des deux côtés avant la
    // comparaison.
    let mut game = read_game(&vertex_text);
    for list in game.values_mut() {
        for p in list.iter_mut().filter(|p| p.tex == 0) {
            for v in &mut p.vertices {
                v.st = [0, 0];
            }
        }
    }

    // Le film rejoué ; à chaque pas, notre liste, avec l'image notée du pas. Deux pas peuvent
    // porter la même image (le jeu rattrape une image en retard : deux pas notés 4618 dans le
    // film de `gun002`) : on les garde tous, dans l'ordre.
    let mut ours: Vec<(i64, DrawList)> = Vec::new();
    // Avec `options.full` : l'écran du haut entier de chaque liste de `ours`, au même rang,
    // deux fois : la 2D (HUD, fond, luminosité) du tour d'avant, puis celle du même tour. Un
    // tour dure deux images ; la 2D arrive à l'écran une image après la 3D : la première image
    // montre encore la 2D du tour d'avant (`Training::shown_fade`, EXP-051).
    let mut screens: Vec<[Vec<u8>; 2]> = Vec::new();
    let mut previous: Option<hadron_sim::training::Training> = None;
    let mut training = film_training(&film, &params)
        .with_terrain(arena.terrain.clone())
        .with_arena(arena.motion.clone())
        .with_poser(arena.poser.clone());
    // L'horloge de « START Back », calée comme dans `top_screen.rs` (même sauvegarde d'état :
    // allumé de 4448 à 4487 et de 4528 à 4567 dans `fusion_top.lua`, EXP-051).
    let first = i64::from(film.steps[0].frame);
    scene.set_start_back_clock((first - START_BACK_ORIGIN).rem_euclid(80) as u32);
    if options.fusion {
        // Jauge pleine et permise (le relevé la force ainsi avant le film, EXP-032).
        training = training.with_fusion(Fusion {
            dirt: None,
            soul: hadron_sim::soul::Soul::new(params.fusion.soul.max, 1, 256),
            // Le HUD du garage ne montre pas la jauge (`H + 0xA8` = 0, EXP-051).
            hud: false,
            ..params.fusion
        });
    }
    // Le compteur des réacteurs au départ du film (voir [`GARAGE_JETS_COUNTER`]).
    training.jets.counter = GARAGE_JETS_COUNTER;
    if let Some(foe) = training.foe.as_mut() {
        foe.jets.counter = GARAGE_JETS_COUNTER;
    }
    let mut next = 0;
    while next < film.steps.len() {
        let enemy_before = training.target;
        // Le tour du pas, puis les tours de la scène de la Fusion pure joués entre deux lectures
        // du pas : chacun dessiné dès qu'il est joué, noté à son image (EXP-051).
        let played = film.play_tick_observed(next, &mut training, |t, frame| {
            let mut list = scene.draw_list(t);
            if options.full {
                // La 2D du tour d'avant (HUD pas encore avancé), puis celle de ce tour ; chacune
                // avec son écran du bas, sous l'écran du haut (comme les captures).
                let mut late = scene.screen_with_held_hud(previous.as_ref().unwrap_or(t), &list);
                late.extend_from_slice(scene.bottom_image().unwrap_or(&[0; 256 * 192 * 4]));
                let mut same = scene.screen_of(t, None, &list);
                same.extend_from_slice(scene.bottom_image().unwrap_or(&[0; 256 * 192 * 4]));
                screens.push([late, same]);
                previous = Some(t.clone());
            }
            clear_untextured(&mut list);
            if std::env::var_os("HADRON_BULLET_DEBUG").is_some() {
                let stage = t.theatre;
                eprintln!(
                    "   tour de scène {frame} : {:?}",
                    stage.map(|s| (s.shown_turn, s.shown.map(|x| x.1 >> 12)))
                );
            }
            ours.push((i64::from(frame), list));
        });
        hadron_client::animation::puppets_step(&mut actors, &training, enemy_before);
        if !played {
            continue;
        }
        if std::env::var_os("HADRON_BULLET_DEBUG").is_some() {
            eprintln!(
                "   pas {} : fondu {} théâtre {:?}",
                film.steps[next].frame,
                training.scene_fading,
                training.theatre.map(|s| s.shown_turn)
            );
            eprintln!(
                "   pas {} : nous {:?} état {} peinture {:?}",
                film.steps[next].frame,
                training.mover.walker.position.raw(),
                training.animator.state,
                training.paint[0].lights
            );
        }
        next += 1;
    }

    let mut r = GunResult::default();
    let mut missing: BTreeMap<String, usize> = BTreeMap::new();
    let mut extra: BTreeMap<String, usize> = BTreeMap::new();
    // Le pas montré par chaque relevé (image du relevé → rang du pas dans `ours`, relevé
    // propre).
    let mut shown: BTreeMap<i64, (usize, bool)> = BTreeMap::new();
    // Les pas notés entre les images `from` et `to` (comprises) : leurs rangs.
    let steps_between = |from: i64, to: i64| {
        ours.iter()
            .enumerate()
            .filter(move |(_, (f, _))| (from..=to).contains(f))
            .map(|(i, _)| i)
    };
    for (&frame, list) in game.range(options.from..=options.to) {
        // Selon la parité du film, la liste relevée est celle d'un pas noté N − 1 à N − 4
        // (vérifié image par image avec `HADRON_BULLET_DEBUG`).
        let best = steps_between(frame - 4, frame - 1)
            .map(|i| (i, compare(frame, list, &ours[i].1)))
            .max_by_key(|(_, report)| report.identical);
        let Some((step, report)) = best else { continue };
        r.frames += 1;
        // Mis à part d'un côté ou de l'autre (nos réacteurs peuvent être de trop).
        let is_clean = !list.iter().any(set_aside)
            && !ours[step]
                .1
                .polygons
                .iter()
                .any(|a| set_aside(&polys::as_poly(a)))
            && !KNOWN.iter().any(|&(g, f, _)| g == sheet && f == frame);
        shown.insert(frame, (step, is_clean));
        if is_clean {
            r.clean += 1;
            r.clean_same +=
                usize::from(report.identical == report.game && report.game == report.ours);
        }
        if std::env::var_os("HADRON_BULLET_DEBUG").is_some() {
            let by_delay: Vec<(i64, usize)> = steps_between(frame - 6, frame)
                .map(|i| {
                    (
                        frame - ours[i].0,
                        compare(frame, list, &ours[i].1).identical,
                    )
                })
                .collect();
            eprintln!(
                "   {frame} : {} / {} identiques (par décalage {by_delay:?})",
                report.identical, report.game
            );
        }
        for p in list {
            r.by_kind.entry(kind(p)).or_default().0 += 1;
        }
        for (block, attr, g, o, same) in &report.blocks {
            // Les attributs d'un bloc apparié arrivent sans leur alpha (`polys::compare`) :
            // classé comme opaque (un bloc de Robo invulnérable compte avec le reste).
            let k = kind_of(attr | 0x001F_0000);
            let e = r.by_kind.entry(k).or_default();
            e.1 += o;
            e.2 += same;
            if is_clean && same < g.min(o) && r.errors.len() < 6 {
                r.errors
                    .push(format!("{frame} {block} : {same} identiques sur {g} / {o}"));
            }
        }
        for m in report.missing {
            *missing.entry(m).or_default() += 1;
        }
        for x in report.extra {
            // Avec `HADRON_BULLET_DEBUG`, chaque bloc en trop avec l'image de son relevé.
            let key = if std::env::var_os("HADRON_BULLET_DEBUG").is_some() {
                format!("{frame} {x}")
            } else {
                x
            };
            *extra.entry(key).or_default() += 1;
        }
        if is_clean {
            for e in report.errors {
                if r.errors.len() < 12 {
                    r.errors.push(e);
                }
            }
        }
    }

    // Les images : la liste du pas montré par le relevé N, rendue, contre la capture N + 1
    // (l'écran que décrit le relevé), en couleurs de la puce (6 bits par canal).
    let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    for (&frame, &(step, is_clean)) in &shown {
        let path = root.join(format!("{dir}/{gun}_{}.png", frame + 1));
        let Ok(shot) = image::open(&path) else {
            continue;
        };
        let shot = shot.to_rgba8().into_raw();
        let image = if options.full {
            // La 2D du tour d'avant ou celle du tour : celle qui colle le mieux à la capture
            // (l'image exacte où la 2D bascule, dans les deux images d'un tour, est l'affaire
            // de la présentation : palier 3). Le choix est compté.
            let [late, same] = &screens[step];
            let use_same = screen_differences(&shot, same) < screen_differences(&shot, late);
            r.same_2d += usize::from(use_same);
            if use_same { same.clone() } else { late.clone() }
        } else {
            scene.render(&ours[step].1).to_rgba8()
        };
        let odd = if options.full {
            screen_differences(&shot, &image)
        } else {
            odd_differences(&shot, &image)
        };
        if odd > 0 && std::env::var_os("HADRON_BULLET_DEBUG").is_some() {
            // Le premier écart : place, couleur du jeu, la nôtre (6 bits).
            let rows = if options.full { 384 } else { 192 };
            let first = (0..256 * rows).find(|&i| {
                let (g, o) = (&shot[4 * i..4 * i + 3], &image[4 * i..4 * i + 3]);
                (options.full || image[4 * i + 3] == 255)
                    && (0..3).any(|c| g[c] >> 2 != o[c] >> 2)
                    && (options.full || g.iter().any(|c| (c >> 2) & 1 == 1))
            });
            if let Some(i) = first {
                let six = |px: &[u8]| [px[0] >> 2, px[1] >> 2, px[2] >> 2];
                eprintln!(
                    "   capture {} : {odd} écarts ; le premier en ({}, {}) : jeu {:?} nous {:?}",
                    frame + 1,
                    i % 256,
                    i / 256,
                    six(&shot[4 * i..4 * i + 3]),
                    six(&image[4 * i..4 * i + 3])
                );
            }
        }
        r.shots += 1;
        if is_clean {
            r.clean_odd += odd;
        } else {
            r.effect_odd += odd;
        }
        if verbose || (is_clean && odd > 0) {
            save_sheet(&out, gun, frame + 1, &shot, &image);
        }
    }

    if verbose || r.clean_same != r.clean || r.clean_odd != 0 {
        eprintln!(
            "== {gun} : {} relevés comparés, {} propres, dont {} entièrement \
             identiques",
            r.frames, r.clean, r.clean_same
        );
        for (k, (g, o, s)) in &r.by_kind {
            eprintln!("   {k:<8} jeu {g:>6}  nous {o:>6}  identiques {s:>6}");
        }
        eprintln!("   blocs du jeu sans pareil chez nous : {missing:?}");
        eprintln!("   blocs à nous sans pareil dans le jeu : {extra:?}");
        for e in &r.errors {
            eprintln!("   {e}");
        }
        eprintln!(
            "   {} captures : écarts de la 3D {} sur les relevés propres, {} sur ceux mis à part ; \
             planches : {}",
            r.shots,
            r.clean_odd,
            r.effect_odd,
            out.display()
        );
    }
    Some(r)
}

/// Efface les coordonnées de texture de nos polygones sans texture (voir `check_sheet_with`).
fn clear_untextured(list: &mut DrawList) {
    for a in list
        .polygons
        .iter_mut()
        .filter(|a| a.polygon.tex_param == 0)
    {
        for v in &mut a.vertices {
            v.tex = [0, 0];
        }
    }
}

/// Les écarts sur les deux écrans entiers (6 bits par canal), 2D comprise.
fn screen_differences(game: &[u8], ours: &[u8]) -> usize {
    (0..256 * 384)
        .filter(|&i| (0..3).any(|c| game[4 * i + c] >> 2 != ours[4 * i + c] >> 2))
        .count()
}

/// Les écarts sur nos pixels opaques dont la couleur du jeu a un canal de 6 bits impair
/// (donc vient de la 3D, pas de la 2D) `[DS][CONFIRMÉ EXP-038]`.
fn odd_differences(game: &[u8], ours: &[u8]) -> usize {
    (0..256 * 192)
        .filter(|&i| {
            let (g, o) = (&game[4 * i..4 * i + 3], &ours[4 * i..4 * i + 3]);
            ours[4 * i + 3] == 255
                && (0..3).any(|c| g[c] >> 2 != o[c] >> 2)
                && g.iter().any(|c| (c >> 2) & 1 == 1)
        })
        .count()
}

/// Écrit une planche : jeu | nous | écarts (gris : identique ; rouge : écart).
fn save_sheet(out: &Path, gun: &str, shot_frame: i64, game: &[u8], ours: &[u8]) {
    let mut sheet = vec![0u8; 3 * 256 * 192 * 4];
    for i in 0..256 * 192 {
        let (g, o) = (&game[4 * i..4 * i + 3], &ours[4 * i..4 * i + 3]);
        let same = (0..3).all(|c| g[c] >> 2 == o[c] >> 2);
        let grey = ((u16::from(g[0]) + u16::from(g[1]) + u16::from(g[2])) / 9) as u8;
        let diff = if same { [grey; 3] } else { [220, 0, 0] };
        let (x, y) = (i % 256, i / 256);
        for (panel, px) in [[g[0], g[1], g[2]], [o[0], o[1], o[2]], diff]
            .iter()
            .enumerate()
        {
            let j = 4 * (y * 768 + panel * 256 + x);
            sheet[j..j + 3].copy_from_slice(px);
            sheet[j + 3] = 255;
        }
    }
    image::save_buffer(
        out.join(format!("balles-{gun}-{shot_frame}.png")),
        &sheet,
        768,
        192,
        image::ExtendedColorType::Rgba8,
    )
    .expect("planche");
}

/// Les tirs de l'adversaire sont dessinés avec **ses** pièces : une bombe et un pod de
/// l'adversaire entier de `cmd045` (`BB_01`, `bomb054`, `pod054`), posés en vol devant lui,
/// arrivent dans la liste du dessin fidèle sous son nom, avec les modèles de ses fiches (le
/// pod : celui du joueur 2).
#[test]
fn foe_shots_use_its_parts() {
    use hadron_formats::{BOMB_SIZE, Bomb as BombSheet, POD_SIZE, Pod as PodSheet, text};
    use hadron_sim::bomb::ShellState;
    use hadron_sim::pod::PodState;

    let Some(rom) = crate::files::rom() else {
        return;
    };
    let setup = Setup {
        foe_ai: Some("cmd045".to_owned()),
        foe_whole: true,
        ..Setup::default()
    };
    let Fight {
        params, software, ..
    } = load_fight(rom, &setup).expect("combat");
    let mut scene = software.expect("scène logicielle");
    let mut training = params.duel();
    let foe = training.foe.as_mut().expect("adversaire");
    let mut at = foe.mover.walker.position;
    at.y += hadron_fx::Fx32::from_int(3);
    let forward = hadron_fx::Vec3::new(
        hadron_fx::Fx32::ZERO,
        hadron_fx::Fx32::ZERO,
        hadron_fx::Fx32::ONE,
    );
    let shell = &mut foe.bomb.as_mut().expect("bombe").bomb.shells[0];
    (shell.state, shell.position, shell.direction, shell.size) =
        (ShellState::Flying, at, forward, 0x100);
    let slot = &mut foe.pod.as_mut().expect("pod").pod.slots[0];
    (slot.state, slot.position, slot.direction, slot.size) = (PodState::Flying, at, forward, 0x100);
    let list = scene.draw_list(&training);
    let labels: Vec<&str> = list.blocks.iter().map(|b| b.label.as_str()).collect();
    let bomb: BombSheet =
        hadron_assets::read_sheet(rom, "perform/bomb/bomb054.bin", BOMB_SIZE).expect("bomb054");
    let pod: PodSheet =
        hadron_assets::read_sheet(rom, "perform/pod/pod054.bin", POD_SIZE).expect("pod054");
    for model in [bomb.shell_model_name(), text(&pod.model_2p)] {
        assert!(
            labels
                .iter()
                .any(|l| l.starts_with("adversaire : ") && l.contains(model.as_str())),
            "{model} absent : {labels:#?}"
        );
    }
}
