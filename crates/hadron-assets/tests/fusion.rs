//! La Fusion pure de bout en bout dans `Training` (Phase 8, sous-étape 4, EXP-032) : toucher,
//! scène, fusion, fin, boue, rinçage.
//!
//! Ce n'est pas une comparaison avec un film du jeu : on vérifie le **branchement** des
//! morceaux déjà vérifiés au bit près (jauge, saleté, scène) avec les chiffres des relevés
//! (`SP_07`, Standard Legs, pièces propres au départ). Sans ROM, le test l'annonce et s'arrête.

use std::sync::Arc;

use hadron_assets::Loadout;
use hadron_assets::Venue;
use hadron_assets::{OUR_BODY, load_our_params, load_poser, load_terrain};
use hadron_sim::Buttons;
use hadron_sim::bout::Phase;
use hadron_sim::soul::{STAGE_STATE, SoulState, Stage};
use hadron_sim::training::Training;

use crate::files::{rom, trace};

fn training() -> Option<Training> {
    let rom = rom()?;
    let params = load_our_params(rom, &Venue::garage(), &Loadout::new(OUR_BODY)).expect("réglages");
    let terrain = Arc::new(load_terrain(rom, &Venue::garage(), OUR_BODY).expect("arène"));
    Some(params.training().with_terrain(terrain))
}

/// Un tour de boucle, puis la lecture (stylet posé ou non) ; rend `true` s'il a fait un pas.
fn turn(t: &mut Training, touching: bool) -> bool {
    let stepped = t.tick();
    t.read_input(Buttons::NONE, touching);
    stepped
}

fn state(t: &Training) -> SoulState {
    t.fusion.expect("fusion").soul.state
}

#[test]
fn fusion_from_touch_to_clean() {
    let Some(mut t) = training() else { return };
    for _ in 0..10 {
        turn(&mut t, false);
    }
    // Au départ (client) : jauge pleine et autorisée, multiplicateurs propres (EXP-007).
    assert_eq!(t.fusion.expect("fusion").soul.gauge, 450);
    assert_eq!(t.armament.as_ref().expect("armé").duel.attack, 312);

    // Le stylet posé deux lectures : un seul « vient de toucher ».
    turn(&mut t, true);
    turn(&mut t, true);
    assert_eq!(
        state(&t),
        SoulState::Scene,
        "la scène commence au pas du toucher"
    );
    assert!(matches!(t.bout.phase, Phase::Scene { robo: 0 }));

    // La scène : 54 tours sans pas, Robo immobile (relevé 5).
    let frozen = t.mover.walker.position;
    let mut scene = 0;
    while matches!(t.bout.phase, Phase::Scene { .. }) {
        assert!(!turn(&mut t, false));
        scene += 1;
    }
    assert_eq!(scene, 54);
    assert_eq!(t.mover.walker.position, frozen);
    assert_eq!(state(&t), SoulState::Boosted);

    // La fusion : attaques ×1,8 et défense ×0,75 dès le premier pas (relevé 1).
    assert!(turn(&mut t, false));
    assert_eq!(t.armament.as_ref().expect("armé").duel.attack, 470);
    assert_eq!(t.react, None, "notre Robo n'est pas touchable ici");
    let mut boosted = 1;
    while state(&t) == SoulState::Boosted {
        turn(&mut t, false);
        boosted += 1;
    }
    // 450 → 0, puis le pas qui passe sous 0 (relevé 1 : 447 pas entre 4711 et 5604, plus
    // ceux d'avant et d'après).
    assert_eq!(boosted, 451);

    // La fin : le pas d'après, la boue (niveau 4 partout, relevé 2).
    turn(&mut t, false);
    let fusion = t.fusion.expect("fusion");
    let dirt = fusion.dirt.expect("saleté active");
    assert_eq!(dirt.body.level, 4);
    assert_eq!(dirt.body.counters[0], 15000);
    assert_eq!(t.armament.as_ref().expect("armé").duel.attack, 250);
    assert_eq!(t.params.walk.max_speed.raw(), 6691);
    assert_eq!(t.params.airdash.dash_speed.raw(), 19680);

    // Tenue (180 pas), puis rinçage (30 pas de 500), puis propre.
    let mut after = 0;
    while t.fusion.expect("fusion").soul.after != 0 {
        turn(&mut t, false);
        after += 1;
    }
    // 210 pas d'après-fusion (relevé 2), moins celui déjà fait juste au-dessus.
    assert_eq!(after, 209);
    let fusion = t.fusion.expect("fusion");
    assert_eq!(fusion.dirt.expect("saleté").body.level, 1);
    assert_eq!(t.armament.as_ref().expect("armé").duel.attack, 312);
    assert_eq!(t.params.walk.max_speed.raw(), 8356);
    // La jauge est vide : un nouveau toucher ne fait rien.
    turn(&mut t, true);
    turn(&mut t, false);
    assert_eq!(state(&t), SoulState::Idle);
}

/// Le Robo sur le théâtre de la scène contre le jeu (EXP-032, relevé 7 :
/// `tools/bizhawk-lua/soul_pose.lua`) : à chaque dessin de la chronologie (lignes `Q`, entrée
/// de `0x020F4CC0`), la place passée, l'image de `SB_M`, l'orientation, et le bassin que le
/// dessin précédent a rangé en `S + 0x318`. Sans ROM ou sans relevé, le test s'arrête.
#[test]
fn stage_matches_the_game() {
    let Some(rom) = rom() else {
        return;
    };
    let Some(text) = trace("traces/soul_pose.log") else {
        return;
    };
    let poser = load_poser(rom, OUR_BODY).expect("pose");
    let clip = poser.clips[STAGE_STATE].as_ref().expect("SB_M");
    let n = |v: &str| v.parse::<i32>().expect("nombre");
    // Les dessins entre l'état 2 et l'état 3 de la jauge.
    let mut scene = false;
    let mut draws = Vec::new();
    for line in text.lines() {
        let f: Vec<&str> = line.split(';').collect();
        match f[0] {
            "E" => scene = f[4] == "2",
            "Q" if scene => draws.push(f[1..].iter().map(|v| n(v)).collect::<Vec<i32>>()),
            _ => {}
        }
    }
    let mut stage = Stage::start(0);
    let mut pelvis = None;
    for q in &draws {
        // q : image, compteur, place (3), orientation (9), image d'animation, S+0x318, S+0x324.
        let at = format!("dessin de l'image {} (compteur {})", q[0], q[1]);
        assert_eq!(stage.position.raw(), [q[2], q[3], q[4]], "{at} : place");
        assert_eq!(
            stage.rotation(),
            std::array::from_fn(|k| q[5 + k]),
            "{at} : orientation"
        );
        assert_eq!(stage.frame, q[14], "{at} : image de SB_M");
        if let Some(previous) = pelvis {
            assert_eq!(previous, q[15], "{at} : bassin du dessin précédent");
        }
        let height =
            hadron_sim::pose::pelvis_height(&poser.rig, clip, stage.frame, poser.body_scale);
        stage.after_draw(
            q[1],
            clip.frame_count,
            height,
            hadron_fx::Fx32::from_raw(q[16]),
            false,
        );
        pelvis = Some(height);
    }
    assert_eq!(draws.len(), 47);
}

/// La couleur de saleté maximale (`c1` d'`ApplyPartTint`, EXP-051) lue dans toutes les fiches de
/// corps et de pièces : trois couleurs de la puce (0 à 31), comme `c0` (25, 25, 25) ; une
/// adresse fausse donnerait des octets quelconques.
#[test]
fn dirt_colors_are_chip_colors() {
    let Some(rom) = rom() else {
        return;
    };
    let default = hadron_assets::load_dirt_colors(rom, &Loadout::new(OUR_BODY)).expect("fiches");
    eprintln!("SP_07 et ses pièces de départ : {default:?}");
    let mut seen = 0;
    let mut colors = std::collections::BTreeMap::new();
    for (folder, at) in [
        ("body", 0x24C),
        ("gun", 0xA8),
        ("bomb", 0x94),
        ("pod", 0xFC),
        ("leg", 0xC4),
    ] {
        let prefix = format!("perform/{folder}/");
        let paths: Vec<String> = rom
            .files()
            .filter(|f| f.path.starts_with(&prefix) && f.path.ends_with(".bin"))
            .map(|f| f.path.to_owned())
            .collect();
        for path in paths {
            let sheet = hadron_assets::plain_file(rom, &path).expect("fiche");
            let c = &sheet[at..at + 3];
            assert!(c.iter().all(|&v| v <= 31), "{path} : {c:?}");
            *colors.entry((folder, [c[0], c[1], c[2]])).or_insert(0) += 1;
            seen += 1;
        }
    }
    eprintln!("{seen} fiches lues ; couleurs (dossier, c1) → nombre : {colors:?}");
    assert!(seen > 200, "trop peu de fiches : {seen}");
}
