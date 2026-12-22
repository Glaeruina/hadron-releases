//! Le pod contre le jeu (EXP-030, `tools/bizhawk-lua/pod_trace.lua` → `traces/pod_trace.log`).
//!
//! Rejoué **sans souffleur** : on part de l'objet pod du jeu à la première entrée
//! d'`UpdatePod`, puis on n'applique que les lancers (lignes `A`, [`Pod::launch`]) et les pas
//! ([`Pod::step`], avec les deux Robos de la ligne `C`). À chaque entrée et à chaque sortie,
//! l'objet entier (en-tête, trois cases, explosions et boules) doit être celui du jeu, et les
//! coups déposés dans les boîtes aux lettres des deux Robos aussi.
//!
//! Sans ROM ou sans trace, le test l'annonce et se termine sans rien vérifier.

use hadron_assets::{load_collision_world, load_pod_params};
use hadron_fx::{Fx32, Vec3};
use hadron_sim::bomb::{Sphere, Victims};
use hadron_sim::hit::{Blow, HitParams, Mailbox};
use hadron_sim::pod::{Pod, PodParams, PodState, PodSurroundings};

use crate::files::{repo_root, rom, trace};

const ARENA_COLLISION: &str = "stage/stage018_HIT.lz/stg.nsbmd";

/// La boîte aux lettres de notre Robo (`S + 0x304 + 0x70`) et celle de l'adversaire.
const OWN_MAILBOX: &str = "021C05BC";
const FOE_MAILBOX: &str = "021C4088";

fn num(f: &str) -> i32 {
    f.parse().expect("nombre")
}

/// L'objet pod d'une ligne `I` (mots après 9 champs) ou `O` (après 3 champs).
fn pod_at(f: &[&str]) -> Pod {
    let skip = if f[0] == "I" { 9 } else { 3 };
    let bytes: Vec<u8> = f[skip..]
        .iter()
        .flat_map(|w| num(w).to_le_bytes())
        .collect();
    Pod::from_memory(&bytes)
}

/// Les deux Robos d'une ligne `C` : centres et rayons (`GetHitSphere`), puis notre attaque.
fn surroundings(c: &[&str]) -> (PodSurroundings, i32) {
    let sphere = |i: usize| Sphere {
        center: Vec3::from_raw([num(c[i]), num(c[i + 1]), num(c[i + 2])]),
        radius: Fx32::from_raw(num(c[i + 3])),
    };
    (
        PodSurroundings {
            own: sphere(2),
            foe: sphere(6),
        },
        num(c[10]),
    )
}

/// Un coup tel qu'`AddHit` le reçoit (ligne `H`, format de `bomb_trace.lua`).
fn blow_of(h: &[&str]) -> (Blow, HitParams) {
    let w: Vec<i32> = h[5..13].iter().map(|v| num(v)).collect();
    let lo = |x: i32| x as u16;
    let hi = |x: i32| (x >> 16) as u16;
    let hit = HitParams {
        damage: lo(w[0]) as i16,
        hit_1a: hi(w[0]) as i16,
        hit_1c: w[1],
        hit_20: lo(w[2]),
        hitstun: hi(w[2]),
        hit_24: lo(w[3]),
        hit_28: w[4],
        hit_2c: lo(w[5]),
        hit_2e: hi(w[5]),
    };
    let blow = Blow {
        kind: num(h[13]) as i16,
        direction: Vec3::from_raw([num(h[14]), num(h[15]), num(h[16])]),
        attack: num(h[4]),
        scale: num(h[17]) as u16,
        class: num(h[18]) as u8,
    };
    (blow, hit)
}

/// Compare deux objets ; le premier écart est rendu en `Err`, case par case.
fn same(ours: &Pod, game: &Pod, at: &str) -> Result<(), String> {
    if ours == game {
        return Ok(());
    }
    for (i, (a, b)) in ours.slots.iter().zip(&game.slots).enumerate() {
        if a != b {
            return Err(format!("case {i}, {at}\n nous : {a:?}\n jeu  : {b:?}"));
        }
    }
    Err(format!(
        "en-tête, {at}\n nous : {} en vol, {} lancers, charge {}, {:?}\n jeu  : {} en vol, {} \
         lancers, charge {}, {:?}",
        ours.in_flight,
        ours.launches,
        ours.charge,
        ours.last_direction,
        game.in_flight,
        game.launches,
        game.charge,
        game.last_direction
    ))
}

#[derive(Default, Debug)]
struct Tally {
    launches: usize,
    refused: usize,
    steps: usize,
    flying: usize,
    blasting: usize,
    blows: usize,
}

/// Rejoue le relevé ; le premier écart est rendu en `Err`.
fn replay(
    lines: &[Vec<&str>],
    params: &PodParams,
    world: &hadron_sim::collision::CollisionWorld,
) -> Result<Tally, String> {
    let mut ours: Option<Pod> = None;
    let mut tally = Tally::default();
    let mut k = 0;
    while k < lines.len() {
        let f = &lines[k];
        let at = format!("image {}", f.get(1).unwrap_or(&"?"));
        match f[0] {
            "A" => {
                // Un lancer, pendant le pas du Robo, avant le pas du pod. Le centre du lanceur :
                // celui du pas **précédent** (ligne `C` d'avant) : `LaunchPod` est appelé dans
                // `UpdateRobo` avant que le centre (`S + 0x308`) soit recalculé ; celui d'après
                // a déjà bougé avec le geste du lancer (6,59 au lieu de 6,23).
                if let Some(pod) = ours.as_mut() {
                    let c = lines[..k]
                        .iter()
                        .rev()
                        .find(|l| l[0] == "C")
                        .expect("ligne C");
                    let (around, _) = surroundings(c);
                    let direction = Vec3::from_raw([num(f[2]), num(f[3]), num(f[4])]);
                    pod.charge = num(f[6]) as u16;
                    if !pod.launch(
                        params,
                        direction,
                        num(f[5]) != 0,
                        around.own.center,
                        &mut Vec::new(),
                    ) {
                        tally.refused += 1;
                    }
                    tally.launches += 1;
                }
            }
            "I" => {
                let game = pod_at(f);
                match ours.as_mut() {
                    None => ours = Some(game),
                    Some(pod) => {
                        // La charge est écrite hors du pod (par le Robo, L tenu), entre deux pas.
                        pod.charge = game.charge;
                        pod.aim = game.aim;
                        same(pod, &game, &format!("entrée, {at}"))?;
                    }
                }
            }
            "C" => {
                let (around, attack) = surroundings(f);
                let pod = ours.as_mut().expect("une entrée avant le pas");
                for slot in &pod.slots {
                    match slot.state {
                        PodState::Flying => tally.flying += 1,
                        PodState::Blasting => tally.blasting += 1,
                        PodState::Free => {}
                    }
                }
                let (mut own_box, mut foe_box) = (Mailbox::default(), Mailbox::default());
                own_box.open = 1;
                foe_box.open = 1;
                let mut victims = Victims {
                    attack,
                    own: &mut own_box,
                    foe: &mut foe_box,
                };
                pod.step(params, &around, world, &mut victims, &mut Vec::new());
                // Les coups du jeu pendant ce pas (lignes `H` jusqu'à la sortie).
                let (mut own_game, mut foe_game) = (Mailbox::default(), Mailbox::default());
                own_game.open = 1;
                foe_game.open = 1;
                let mut j = k + 1;
                while lines[j][0] != "O" {
                    let h = &lines[j];
                    if h[0] == "H" {
                        let (blow, hit) = blow_of(h);
                        match h[3] {
                            OWN_MAILBOX => own_game.add(&blow, &hit),
                            FOE_MAILBOX => foe_game.add(&blow, &hit),
                            other => panic!("boîte inconnue {other}, {at}"),
                        }
                        tally.blows += 1;
                    }
                    j += 1;
                }
                if (own_box, foe_box) != (own_game, foe_game) {
                    return Err(format!(
                        "boîtes aux lettres, {at}\n nous : {own_box:?}\n        {foe_box:?}\n \
                         jeu  : {own_game:?}\n        {foe_game:?}"
                    ));
                }
                same(pod, &pod_at(&lines[j]), &format!("sortie, {at}"))?;
                tally.steps += 1;
                k = j;
            }
            _ => {}
        }
        k += 1;
    }
    Ok(tally)
}

/// Les scènes de `pod_trace.lua` : le relevé 2, puis celles du relevé 3.
const SCENES: [&str; 11] = [
    "pod_trace.log",
    "pod_standard.log",
    "pod_virage.log",
    "pod_mur.log",
    "pod_rebond.log",
    "pod_air.log",
    "pod_seeker.log",
    "pod_sidway.log",
    "pod_wall.log",
    "pod_refle.log",
    "pod_charge.log",
];

/// Le pod d'une scène : la ligne `#;scène;nom;pod` (le relevé 2 d'origine n'en a pas :
/// `pod001`).
fn scene_pod<'a>(lines: &[Vec<&'a str>]) -> &'a str {
    lines
        .iter()
        .find(|l| l[0] == "#" && l[1] == "scène")
        .map_or("pod001", |l| l[3])
}

#[test]
fn every_scene_replays_like_the_game() {
    let root = repo_root();
    let Some(rom) = rom() else {
        return;
    };
    let world = load_collision_world(rom, ARENA_COLLISION).expect("arène");
    let mut failures = Vec::new();
    for file in SCENES {
        let Ok(text) = std::fs::read_to_string(root.join("traces").join(file)) else {
            eprintln!("{file} absent : scène ignorée.");
            continue;
        };
        let lines: Vec<Vec<&str>> = text.lines().map(|l| l.split(';').collect()).collect();
        let pod = scene_pod(&lines);
        let params = load_pod_params(rom, &format!("perform/pod/{pod}.bin")).expect("fiche du pod");
        match replay(&lines, &params, &world) {
            Ok(tally) => eprintln!("{file} ({pod}) : {tally:?}"),
            Err(e) => failures.push(format!("{file} ({pod}) : {e}")),
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

/// Le relevé 2 en particulier : quatre lancers, trois coups ; et un témoin.
#[test]
fn the_pod_replays_like_the_game() {
    let (Some(text), Some(rom)) = (trace("traces/pod_trace.log"), rom()) else {
        return;
    };
    let params = load_pod_params(rom, "perform/pod/pod001.bin").expect("fiche pod001");
    let world = load_collision_world(rom, ARENA_COLLISION).expect("arène");
    let lines: Vec<Vec<&str>> = text.lines().map(|l| l.split(';').collect()).collect();

    let tally = replay(&lines, &params, &world).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(tally.launches, 4, "quatre lancers dans le relevé");
    assert!(tally.blows >= 3, "trois coups au moins");

    // Témoin : une vitesse rapide à peine différente ne tombe plus juste.
    let wrong = PodParams {
        speed: [params.speed[0], params.speed[1] + Fx32::from_raw(1)],
        ..params
    };
    assert!(replay(&lines, &wrong, &world).is_err(), "témoin");
}
