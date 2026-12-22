//! Les pièces mobiles d'une arène contre le jeu (EXP-036, palier 3) : le muret de `stage015`
//! (`msh_obj1`, objet 4), qui suit l'animation du décor, photographié à chaque tour par le
//! relevé 11 (`traces/launch_film_stage015_tapis.log`, lignes `Q` : les 74 mots de l'objet au
//! début du tour).
//!
//! `ArenaMotion` est rejoué tour par tour : l'interrupteur s'ouvre au tour qui suit le
//! premier tour de la phase 5 (lignes `T`) ; à chaque début de tour (avant que les pièces
//! avancent pendant ce tour), la translation de l'objet (`+0x74`) et celle du pas d'avant
//! (inverse d'avant, `+0x11C`, au signe près) sont comparées au jeu.
//!
//! Sans ROM ou sans relevé, le test l'annonce et s'arrête.

use hadron_fx::Vec3;

use crate::files::{repo_root, rom, trace};

#[test]
fn the_moving_wall_follows_the_decor_animation() {
    let Some(rom) = rom() else {
        return;
    };
    let Some(text) = trace("traces/launch_film_stage015_tapis.log") else {
        return;
    };
    let layout = hadron_assets::load_stage(rom, "stage015").expect("fiche");
    let mut world =
        hadron_assets::load_collision_world(rom, layout.collision.as_deref().expect("collisions"))
            .expect("monde");
    let mut motion =
        hadron_assets::load_arena_motion(rom, &layout.model, layout.belt_speed, &world)
            .expect("ce qui bouge");
    let decor = motion.decor.as_ref().expect("décor animé");
    assert_eq!(decor.glides.len(), 1, "un seul objet suit le décor");
    let object = decor.glides[0].object;
    assert_eq!(world.objects[object].name, "msh_obj1");
    // Le relevé désigne l'objet par son numéro d'os (`LAUNCH_FILM_OBJECT` = 4).
    assert_eq!(world.objects[object].bone, 4, "l'objet suivi par le relevé");

    // L'interrupteur, comme `Training::step_arena` : fermé ; au premier tour de la phase 5, il
    // « s'ouvre au tour suivant » ; ouvert ensuite.
    #[derive(PartialEq)]
    enum Gate {
        Closed,
        OpensNextTurn,
        Open,
    }
    let mut gate = Gate::Closed;
    let mut checked = 0;
    // Le pas des pièces du tour en cours, à faire après la photo du début du tour.
    let mut pending: Option<bool> = None;
    for f in text.lines().map(|l| l.split(';').collect::<Vec<_>>()) {
        match f[0] {
            "T" => {
                // Un tour : les pièces avancent (avant les Robos).
                if f[4] == "5" && gate == Gate::Closed {
                    gate = Gate::OpensNextTurn;
                }
                let counting = gate == Gate::Open;
                if gate == Gate::OpensNextTurn {
                    gate = Gate::Open;
                }
                pending = Some(counting);
            }
            "Q" => {
                let w: Vec<i32> = f[4..].iter().map(|v| v.parse().expect("mot")).collect();
                let game = Vec3::from_raw([w[0x74 / 4], w[0x78 / 4], w[0x7C / 4]]);
                let before = Vec3::from_raw([-w[0x11C / 4], -w[0x120 / 4], -w[0x124 / 4]]);
                let ours = &world.objects[object];
                assert_eq!(
                    (ours.offset, ours.previous),
                    (game, before),
                    "image {} : translation du muret",
                    f[2]
                );
                checked += 1;
                // La photo est prise au début du tour : les pièces avancent ensuite.
                if let Some(counting) = pending.take() {
                    motion.advance(counting);
                    motion.apply(&mut world);
                }
            }
            _ => {}
        }
    }
    eprintln!("{checked} tours : le muret identique au jeu");
    assert!(checked > 500, "trop peu de tours comparés");
}

/// La bûche de `stage033` (`msh_obj9`) contre le jeu, tour par tour (EXP-036, relevé 14 :
/// `traces/log_visibility.log`). Lignes `E;n;image;visible` : le jeu écrit le mot `+0x00` de
/// la bûche (un tour, avant sa position et avant les Robos) ; lignes `V;image;+0x00;+0x74;
/// +0x78;+0x7C` : l'état de la bûche au début de chaque image.
///
/// Le premier tour du relevé (juste après la sortie des Robos) réécrit l'image 0 ; le tour
/// `k` écrit l'image `k`. Après chaque écriture, le mot `+0x00` (la case de visibilité,
/// réduite à son bit : 0 = éteinte) et la translation doivent être ceux du jeu.
#[test]
fn the_log_goes_out_with_the_decor_visibility() {
    let Some(rom) = rom() else {
        return;
    };
    let Some(text) = trace("traces/log_visibility.log") else {
        return;
    };
    let layout = hadron_assets::load_stage(rom, "stage033").expect("fiche");
    let mut world =
        hadron_assets::load_collision_world(rom, layout.collision.as_deref().expect("collisions"))
            .expect("monde");
    let mut motion =
        hadron_assets::load_arena_motion(rom, &layout.model, layout.belt_speed, &world)
            .expect("ce qui bouge");
    let decor = motion.decor.as_ref().expect("décor animé");
    assert!(decor.visibility.is_some(), "stg.nsbva lue");
    let object = decor.glides[0].object;
    assert_eq!(world.objects[object].name, "msh_obj9");

    let lines: Vec<Vec<&str>> = text.lines().map(|l| l.split(';').collect()).collect();
    // L'état au début de chaque image : (mot +0x00, translation).
    let states: std::collections::HashMap<u32, (u32, Vec3)> = lines
        .iter()
        .filter(|f| f[0] == "V")
        .map(|f| {
            let n = |i: usize| f[i].parse::<i64>().expect("nombre");
            let image = n(1) as u32;
            let at = Vec3::from_raw([n(3) as i32, n(4) as i32, n(5) as i32]);
            (image, (n(2) as u32, at))
        })
        .collect();
    let writes: Vec<u32> = lines
        .iter()
        .filter(|f| f[0] == "E" && f[3] == "visible")
        .map(|f| f[2].parse().expect("image"))
        .collect();

    let (mut checked, mut out) = (0, 0);
    for (turn, image) in writes.iter().enumerate() {
        if turn > 0 {
            motion.advance(true);
        }
        motion.apply(&mut world);
        // L'état du jeu au début de l'image suivante : ce tour est fini.
        let Some(&(shown, at)) = states.get(&(image + 1)) else {
            continue;
        };
        let ours = &world.objects[object];
        assert_eq!(
            (ours.shown, ours.offset),
            (shown, at),
            "tour {turn} (image {image}) : visibilité et place de la bûche"
        );
        out += usize::from(shown == 0);
        checked += 1;
    }
    eprintln!("{checked} tours : la bûche identique au jeu ({out} tours éteinte)");
    assert!(checked > 500, "trop peu de tours comparés");
    assert!(out > 100, "la bûche doit s'éteindre pendant le relevé");
}

/// Les objets de collision `bones` (numéros d'objet du jeu = numéros d'os) de l'arène `arena`,
/// contre les photos d'un relevé de `pillar_probe.lua` (`traces/<file>`) : lignes
/// `S;n;objet;+0x00;+0x74;+0x78;+0x7C`, prises quand le tour `n` commence à écrire, donc
/// telles que le tour `n − 1` les a laissées (les tours du jeu ne tombent pas pile sur les
/// images : une photo par image attraperait des tours à moitié écrits). Comme pour la bûche :
/// le `k`-ième tour (depuis 0) écrit l'image `k` de l'animation du décor ; mot `+0x00`
/// (visibilité) et translation comparés au jeu. Rend (photos comparées, photos « allumé »),
/// ou `None` sans ROM ou sans relevé.
fn check_decor_photos(arena: &str, file: &str, bones: &[usize]) -> Option<(usize, usize)> {
    let root = repo_root();
    let rom = rom()?;
    let Ok(text) = std::fs::read_to_string(root.join("traces").join(file)) else {
        eprintln!("traces/{file} absent : test ignoré.");
        return None;
    };
    let layout = hadron_assets::load_stage(rom, arena).expect("fiche");
    let mut world =
        hadron_assets::load_collision_world(rom, layout.collision.as_deref().expect("collisions"))
            .expect("monde");
    let mut motion =
        hadron_assets::load_arena_motion(rom, &layout.model, layout.belt_speed, &world)
            .expect("ce qui bouge");
    // Les objets du jeu sont numérotés par os : on retrouve les nôtres par ce numéro.
    let objects: Vec<(usize, usize)> = bones
        .iter()
        .map(|&bone| {
            let object = world
                .objects
                .iter()
                .position(|o| o.bone == bone)
                .expect("objet");
            assert!(
                world.objects[object].is_dmg(),
                "{arena} : objet {bone} dangereux"
            );
            (bone, object)
        })
        .collect();

    let lines: Vec<Vec<&str>> = text.lines().map(|l| l.split(';').collect()).collect();
    // Les photos, par (numéro du tour qui écrit, objet du jeu) : (mot +0x00, translation).
    let photos: std::collections::HashMap<(usize, usize), (u32, Vec3)> = lines
        .iter()
        .filter(|f| f[0] == "S")
        .map(|f| {
            let n = |i: usize| f[i].parse::<i64>().expect("nombre");
            let at = Vec3::from_raw([n(4) as i32, n(5) as i32, n(6) as i32]);
            ((n(1) as usize, n(2) as usize), (n(3) as u32, at))
        })
        .collect();
    let turns = lines.iter().filter(|f| f[0] == "E").count();

    let (mut checked, mut lit) = (0, 0);
    for turn in 0..turns {
        if turn > 0 {
            motion.advance(true);
        }
        motion.apply(&mut world);
        for &(bone, object) in &objects {
            // Le tour `turn` est le n° `turn + 1` ; sa photo est prise au n° `turn + 2`.
            let Some(&(shown, at)) = photos.get(&(turn + 2, bone)) else {
                continue;
            };
            let ours = &world.objects[object];
            assert_eq!(
                (ours.shown, ours.offset),
                (shown, at),
                "{arena}, tour {turn} : objet {bone}"
            );
            lit += usize::from(shown != 0);
            checked += 1;
        }
    }
    Some((checked, lit))
}

/// Les piliers de feu de `stage027` (`msh_dmg1` à `msh_dmg3`, objets du jeu 2 à 4), EXP-036
/// relevé 17 (`traces/pillar_probe.log`) : place = celle de l'os du **dessin** (−44 au repos),
/// visibilité de `stg.nsbva`.
#[test]
fn the_fire_pillars_follow_the_decor() {
    let Some((checked, lit)) = check_decor_photos("stage027", "pillar_probe.log", &[2, 3, 4])
    else {
        return;
    };
    eprintln!("{checked} photos : les piliers identiques au jeu ({lit} allumés)");
    assert!(checked > 5000, "trop peu de tours comparés");
    assert!(lit > 100, "les piliers doivent s'allumer pendant le relevé");
}

/// Les `msh_dmg` qui montent et descendent : la lave de `stage034` (objet 2, 300 × 300, de 0 à
/// 8) et les trois de `stage035` (objets 2 à 4, de −20 à 0), EXP-036 relevé 19
/// (`traces/dmg_probe_<arène>.log`, `dmg_probe.lua`) ; sans animation de visibilité : mot
/// `+0x00` à 1.
#[test]
fn the_rising_dangers_follow_the_decor() {
    for (arena, bones) in [("stage034", &[2][..]), ("stage035", &[2, 3, 4][..])] {
        let file = format!("dmg_probe_{arena}.log");
        let Some((checked, lit)) = check_decor_photos(arena, &file, bones) else {
            continue;
        };
        eprintln!("{arena} : {checked} photos identiques au jeu");
        assert!(checked > 1900, "{arena} : trop peu de tours comparés");
        assert_eq!(lit, checked, "{arena} : toujours allumés");
    }
}

/// La partition du son du décor (EXP-057, pas 2d4) : film `attente` de `stage016` (relevé
/// `sound_film.lua`, aucune touche après la sortie). L'arène seule avance tour par tour
/// (lignes `T`), l'interrupteur ouvert au 2ᵉ tour de la phase 5 comme dans le jeu (EXP-036) ;
/// à chaque tour, les départs et les arrêts du son 7 (`SE_OBJMOV_PL`) sont ceux du jeu.
#[test]
fn the_decor_plays_its_score() {
    use hadron_sim::sound::{SoundRequest, StageSound};
    let Some(rom) = rom() else {
        return;
    };
    let Some(text) = trace("traces/launch_film_stage016_son.log") else {
        return;
    };
    let layout = hadron_assets::load_stage(rom, "stage016").expect("fiche");
    let world =
        hadron_assets::load_collision_world(rom, layout.collision.as_deref().expect("collisions"))
            .expect("monde");
    let mut motion =
        hadron_assets::load_arena_motion(rom, &layout.model, layout.belt_speed, &world)
            .expect("ce qui bouge")
            .with_decor_cues(layout.decor_cues);
    // Les tours du film, et les sons du décor de chacun (lignes `sA` et `sX` de la case 7).
    let mut turns: Vec<(i32, Vec<SoundRequest>)> = Vec::new();
    for f in text.lines().map(|l| l.split(';').collect::<Vec<_>>()) {
        match f[0] {
            "T" => turns.push((f[4].parse().expect("phase"), Vec::new())),
            "sA" if f[4] == "7" => {
                let turn = turns.last_mut().expect("son avant le premier tour");
                turn.1.push(SoundRequest::Stage(StageSound::Decor));
            }
            "sX" if f[3] == "StageSeStop" && f[5] == "7" => {
                let turn = turns.last_mut().expect("son avant le premier tour");
                turn.1.push(SoundRequest::StageStop {
                    sound: StageSound::Decor,
                    fade: f[6].parse().expect("fondu"),
                });
            }
            _ => {}
        }
    }
    let (mut fighting, mut heard) = (0, 0);
    for (k, (phase, game)) in turns.iter().enumerate() {
        // Le décor ne compte qu'à partir du 2ᵉ tour de la phase 5.
        let counting = *phase == 5 && fighting > 0;
        if *phase == 5 {
            fighting += 1;
        }
        motion.advance(counting);
        assert_eq!(motion.sounds, *game, "tour {k} : sons du décor");
        heard += game.len();
    }
    eprintln!("stage016 : {heard} sons du décor sur {fighting} tours de combat, comme le jeu");
    assert_eq!(heard, 8, "4 départs et 4 arrêts");
}
