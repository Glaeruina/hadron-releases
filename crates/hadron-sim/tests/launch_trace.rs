//! Le canon du lancement contre le jeu (EXP-034, palier 2) : les dix scènes du relevé 1
//! (`tools/bizhawk-lua/cube_probe.lua` : intro, A pendant l'intro ou le canon, croix dans les
//! quatre sens, A dans le dé).
//!
//! Le relevé donne, à l'entrée de chaque appel du gestionnaire des dés (`0x020EE770`), ses
//! deux touches (lignes `I`) et les mots de `M` qui ont changé depuis l'appel précédent
//! (lignes `Z`, puis `O`). Le test ne donne au canon **que** les touches, et la décision de
//! l'arbitre (le minuteur de 75 tours, quand la phase vaut 1 et l'état 3) ; avant chaque
//! appel, chaque champ du canon doit valoir le mot du jeu. Comparés jusqu'au tir (état 5) :
//! état, compteur d'appels, minuteur, décompte et seuil, durée, touches des deux joueurs,
//! visées, écrasement, puissance, chance, vitesse de rotation et tir puissant des dés.
//! Pas comparés : le mode des dés (le dé le fait vivre lui-même, palier 3), le canon affiché
//! (`M + 0` à `0x2F`).
//!
//! Journal local (hors dépôt) : `traces/cube_probe.log` ; sans lui, le test l'annonce et
//! s'arrête.

use std::collections::BTreeMap;
use std::path::PathBuf;

use hadron_sim::Buttons;
use hadron_sim::launch::{BOOSTED_POWER, CANNON_TURNS, Launcher, Stage};

/// Tailles des corps (`body + 0x248`) : `SP_07` (3,5), `TF_01` (6,0).
const SIZES: [hadron_fx::Fx32; 2] = [
    hadron_fx::Fx32::from_raw(0x3800),
    hadron_fx::Fx32::from_raw(0x6000),
];

fn hex(s: &str) -> u32 {
    u32::from_str_radix(s, 16).expect("hexadécimal")
}

/// Les mots de `M`, par décalage.
type Words = BTreeMap<u32, u32>;

fn word(m: &Words, at: u32) -> u32 {
    m[&(at & !3)]
}
fn half(m: &Words, at: u32) -> u16 {
    (word(m, at) >> (8 * (at & 3))) as u16
}

/// Les écarts entre le canon et les mots du jeu : (champ, nous, jeu).
fn differences(l: &Launcher, m: &Words) -> Vec<(String, i64, i64)> {
    let mut out = Vec::new();
    let mut check = |name: String, ours: i64, game: i64| {
        if ours != game {
            out.push((name, ours, game));
        }
    };
    check(
        "état".into(),
        l.stage.code().into(),
        i64::from(word(m, 0x454)),
    );
    check("appels".into(), l.calls.into(), half(m, 0x448).into());
    check("minuteur".into(), l.ticks.into(), half(m, 0x44A).into());
    check("décompte".into(), l.countdown.into(), half(m, 0x44C).into());
    check("seuil".into(), l.threshold.into(), half(m, 0x44E).into());
    check("durée".into(), l.duration.into(), half(m, 0x450).into());
    for p in 0..2u32 {
        let k = &l.keys[p as usize];
        let at = |base: u32| base + 2 * p;
        check(
            format!("tenues {p}"),
            k.held.bits().into(),
            half(m, at(0x45A)).into(),
        );
        check(
            format!("avant {p}"),
            k.previous.bits().into(),
            half(m, at(0x45E)).into(),
        );
        check(
            format!("appuyées {p}"),
            k.pressed.bits().into(),
            half(m, at(0x462)).into(),
        );
        check(
            format!("relâchées {p}"),
            k.released.bits().into(),
            half(m, at(0x466)).into(),
        );
        let b = &l.barrels[p as usize];
        let base = 0x30 + 0x20 * p;
        check(
            format!("haut-bas {p}"),
            b.pitch.into(),
            half(m, base).into(),
        );
        check(
            format!("gauche-droite {p}"),
            b.yaw.into(),
            half(m, base + 4).into(),
        );
        for i in 0..3 {
            check(
                format!("écrasement {p}.{i}"),
                b.squash[i as usize].into(),
                i64::from(word(m, base + 0xC + 4 * i) as i32),
            );
        }
        check(
            format!("puissance {p}"),
            b.power.into(),
            i64::from(word(m, base + 0x18) as i32),
        );
        check(
            format!("chance {p}"),
            i64::from(b.boost_open),
            i64::from(word(m, base + 0x1C)),
        );
        let ours = &l.dice[p as usize];
        let die = 0x70 + 0x1EC * p;
        check(
            format!("rotation {p}"),
            ours.spin[0].to_bits().into(),
            word(m, die + 0x30).into(),
        );
        check(
            format!("puissant {p}"),
            ours.boosted.into(),
            i64::from(word(m, die + 0x78) as i32),
        );
    }
    out
}

/// Rejoue une scène ; rend (appels comparés, canon final).
///
/// Ordre du journal pour un appel : `I` (ses touches), puis ses `Z` / `O` (l'état de `M` à
/// l'entrée de l'appel). L'appel est donc joué quand arrive la ligne suivante qui n'est ni `Z`
/// ni `O` : on compare d'abord, puis on joue.
fn replay(scene: &str, lines: &[Vec<&str>]) -> (usize, Launcher) {
    let mut m = Words::new();
    let mut launcher = Launcher::new(SIZES);
    let mut phase = -1;
    let mut compared = 0;
    // Les touches de l'appel en attente, et la phase de son tour.
    let mut pending: Option<([Buttons; 2], i32)> = None;
    for f in lines.iter().filter(|f| f[1] == scene) {
        match f[0] {
            "Z" => {
                for (k, w) in f[4..].iter().enumerate() {
                    m.insert(4 * k as u32, hex(w));
                }
                continue;
            }
            "O" => {
                m.insert(hex(f[3]), hex(f[4]));
                continue;
            }
            _ => {}
        }
        if let Some((touches, turn_phase)) = pending.take()
            && launcher.stage != Stage::Fired
        {
            let gaps = differences(&launcher, &m);
            assert!(
                gaps.is_empty(),
                "{scene} : appel {} (état {:?}) différent du jeu : {gaps:?}",
                launcher.calls,
                launcher.stage
            );
            compared += 1;
            launcher.update(
                touches,
                None,
                &mut hadron_sim::Rand::from_seed(0),
                &mut Vec::new(),
            );
            // La phase 1 de l'arbitre lance le minuteur dès que les dés sont à l'état 3.
            if turn_phase == 1 && launcher.stage == Stage::Free {
                launcher.start_cannon(CANNON_TURNS);
            }
        }
        match f[0] {
            "T" => phase = f[4].parse::<i32>().expect("phase"),
            "I" => {
                let touches = [
                    Buttons::from_bits(hex(f[4]) as u16),
                    Buttons::from_bits(hex(f[5]) as u16),
                ];
                pending = Some((touches, phase));
            }
            _ => {}
        }
    }
    (compared, launcher)
}

/// Les quatorze scènes, du premier appel du gestionnaire jusqu'au tir ; dans les scènes
/// « chance », A est appuyé quand le minuteur vaut 67 (trop tôt), 68 ou 75.
#[test]
fn the_cannon_follows_the_game() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../traces/cube_probe.log");
    let Ok(text) = std::fs::read_to_string(&path) else {
        eprintln!("{} absent : test ignoré.", path.display());
        return;
    };
    let lines: Vec<Vec<&str>> = text.lines().map(|l| l.split(';').collect()).collect();
    let mut scenes: Vec<&str> = Vec::new();
    for f in &lines {
        if f.len() > 1 && !scenes.contains(&f[1]) {
            scenes.push(f[1]);
        }
    }
    assert_eq!(scenes.len(), 14, "scènes : {scenes:?}");
    for scene in scenes {
        let (compared, launcher) = replay(scene, &lines);
        let power = launcher.barrels[0].power;
        eprintln!("{scene} : {compared} appels identiques au jeu, puissance {power:#X}");
        assert_eq!(launcher.stage, Stage::Fired, "{scene} : pas de tir");
        let boosted = matches!(scene, "chance_68" | "chance_75");
        assert_eq!(
            power == BOOSTED_POWER,
            boosted,
            "{scene} : puissance {power:#X}"
        );
    }
}

/// Le gestionnaire au début du combat : [`Launcher::new`] contre le premier appel du jeu
/// (déjà vérifié par le test ci-dessus ; ici, les valeurs en clair).
#[test]
fn the_launcher_starts_like_the_game() {
    let l = Launcher::new(SIZES);
    assert_eq!((l.countdown, l.threshold), (120, 90));
    assert_eq!((l.barrels[0].pitch, l.barrels[1].yaw), (8000, 8000));
    assert_eq!(l.barrels[0].power, 0x4000);
}
