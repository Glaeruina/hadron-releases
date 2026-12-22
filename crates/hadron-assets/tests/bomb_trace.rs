//! La bombe contre le jeu (EXP-028, `tools/bizhawk-lua/bomb_trace.lua` →
//! `traces/bomb_trace.log`), étape par étape.
//!
//! La visée (relevé 2) : à chaque début de visée (ligne `A`, mode 0), le curseur que le jeu
//! pose (`bombe + 0x30`, lu à l'entrée d'`UpdateBomb` du même pas) doit être celui que calcule
//! [`aim_point`] depuis le point de départ (`bombe + 0x3C`, à la sortie du pas précédent), la
//! position de l'adversaire (ligne `A`), la fiche `bomb001` (bloc au sol) et le monde des
//! collisions de `stage018`.
//!
//! Sans ROM ou sans trace, le test l'annonce et se termine sans rien vérifier.

use hadron_assets::{
    CLEAN, load_bomb_attack, load_bomb_params, load_collision_world, load_hit_radius, plain_file,
};
use hadron_formats::{BOMB_SIZE, Bomb, read_exact};
use hadron_fx::{Fx32, Vec3};
use hadron_sim::bomb::{
    AimParams, ArcParams, Bomb as BombObject, BombCall, BombParams, SHELL_SLOTS, Sphere,
    Surroundings, Victims, aim_point, arc_position, arc_steps, blast_radius, blast_reaches,
};
use hadron_sim::collision::CollisionWorld;
use hadron_sim::hit::{Blow, HitParams, Mailbox};

use crate::files::{repo_root, rom, trace};

const ARENA_COLLISION: &str = "stage/stage018_HIT.lz/stg.nsbmd";

/// Les mots de l'objet bombe d'une ligne `I` (après 6 champs) ou `O` (après 3 champs).
fn words(f: &[&str]) -> Vec<i32> {
    let skip = if f[0] == "I" { 6 } else { 3 };
    f[skip..].iter().map(|w| w.parse().expect("mot")).collect()
}

/// Le vecteur rangé à `offset` dans l'objet bombe.
fn vec_at(w: &[i32], offset: usize) -> Vec3 {
    Vec3::from_raw([w[offset / 4], w[offset / 4 + 1], w[offset / 4 + 2]])
}

#[test]
fn the_aim_cursor_matches_the_game() {
    let Some(text) = trace("traces/bomb_trace.log") else {
        return;
    };
    let Some(rom) = rom() else {
        return;
    };
    let sheet: Bomb = read_exact(
        &plain_file(rom, "perform/bomb/bomb001.bin").expect("fiche"),
        BOMB_SIZE,
    )
    .expect("fiche lisible");
    let params = AimParams {
        lead: sheet.ground.lead,
        lock_on: sheet.ground.lock_on != 0,
    };
    let world = load_collision_world(rom, ARENA_COLLISION).expect("arène");

    let lines: Vec<Vec<&str>> = text.lines().map(|l| l.split(';').collect()).collect();
    let mut checked = 0;
    for (k, a) in lines.iter().enumerate() {
        // Début de la visée au sol : mode 0 (`r2`).
        if a[0] != "A" || a[4] != "00000000" {
            continue;
        }
        let n = |i: usize| a[i].parse::<i32>().expect("nombre");
        let target = Vec3::from_raw([n(9), n(10), n(11)]);
        // L'objet avant l'appel : la dernière sortie d'`UpdateBomb` ; après : l'entrée suivante.
        let before = lines[..k]
            .iter()
            .rev()
            .find(|f| f[0] == "O")
            .expect("sortie avant");
        let after = lines[k..]
            .iter()
            .find(|f| f[0] == "I")
            .expect("entrée après");
        let start = vec_at(&words(before), 0x3C);
        let game = vec_at(&words(after), 0x30);
        assert_eq!(
            aim_point(start, target, &params, &world),
            game,
            "curseur de la visée, image {}",
            a[1]
        );
        // Témoin : une fraction à peine différente (1/256 de plus) ne tombe plus juste.
        let wrong = AimParams {
            lead: params.lead + 1,
            ..params
        };
        assert_ne!(aim_point(start, target, &wrong, &world), game, "témoin");
        checked += 1;
    }
    eprintln!("bomb_trace : {checked} curseurs identiques au jeu");
    assert_eq!(checked, 2, "deux débuts de visée dans le relevé");
}

/// Le vol (relevé 4) : pour chaque pas d'arc de la première case (phase 1, `bombe + 0x50`),
/// la position (`bombe + 0x64` = case `+0x14`) doit être celle que calcule [`arc_position`]
/// depuis le départ (`+0x7C`), la cible (`+0x88`), `N` (`+0x60`) et le pas (`+0x5C`) ; `N`
/// doit valoir [`arc_steps`] avec la vitesse de la fiche ; la direction (`+0x70`) est le
/// déplacement du pas, normalisé.
#[test]
fn the_flight_matches_the_game() {
    let (Some(text), Some(rom)) = (trace("traces/bomb_trace.log"), rom()) else {
        return;
    };
    let sheet: Bomb = read_exact(
        &plain_file(rom, "perform/bomb/bomb001.bin").expect("fiche"),
        BOMB_SIZE,
    )
    .expect("fiche lisible");
    let block = &sheet.ground;
    let arc = ArcParams {
        lift: Fx32::from_raw(block.shells[0].arc_lift),
        sway: Fx32::from_raw(block.shells[0].arc_sway),
    };
    let speed = Fx32::from_raw(block.speed);

    let mut checked = 0;
    let mut previous: Option<Vec3> = None;
    for line in text.lines().filter(|l| l.starts_with("O;")) {
        let f: Vec<&str> = line.split(';').collect();
        let w = words(&f);
        let phase = w[0x50 / 4] & 0xFFFF;
        let step = (w[0x5C / 4] & 0xFFFF) as u16;
        if phase != 1 || step == 0 {
            previous = None;
            continue;
        }
        let start = vec_at(&w, 0x7C);
        let target = vec_at(&w, 0x88);
        let steps = Fx32::from_raw(w[0x60 / 4]);
        assert_eq!(arc_steps(start, target, speed), steps, "N, image {}", f[1]);
        let position = arc_position(start, target, steps, step, &arc);
        assert_eq!(position, vec_at(&w, 0x64), "position, image {}", f[1]);
        // La direction : le déplacement de ce pas, normalisé (départ du pas 1 : le départ).
        let from = previous.unwrap_or(start);
        assert_eq!(
            (position - from).normalize_or_up(),
            vec_at(&w, 0x70),
            "direction, image {}",
            f[1]
        );
        previous = Some(position);
        checked += 1;
    }
    eprintln!("bomb_trace : {checked} pas d'arc identiques au jeu");
    assert!(checked >= 14, "deux vols d'au moins 7 pas");

    // La fusée de proximité, au premier vol (l'adversaire immobile ; son centre, celui de la
    // première ligne `Q`) : l'obus reste à 10,0 ou plus de lui aux pas 1 à 8, puis explose au
    // pas 9 en passant dessous (`0x020EB9A8` : distance < `fiche + 0x90`).
    let q = text.lines().find(|l| l.starts_with("Q;")).expect("ligne Q");
    let q: Vec<i32> = q
        .split(';')
        .skip(4)
        .take(3)
        .map(|v| v.parse().unwrap())
        .collect();
    let foe = Vec3::from_raw([q[0], q[1], q[2]]);
    let fuse = Fx32::from_raw(sheet.fuse_radius);
    let mut armed_steps = 0;
    for line in text.lines().filter(|l| l.starts_with("O;")) {
        let f: Vec<&str> = line.split(';').collect();
        let w = words(&f);
        let frame: u32 = f[1].parse().unwrap();
        if !(4454..=4470).contains(&frame) {
            continue;
        }
        let phase = w[0x50 / 4] & 0xFFFF;
        let near = (foe - vec_at(&w, 0x64)).length() < fuse;
        assert_eq!(near, phase == 3, "fusée de proximité, image {frame}");
        armed_steps += 1;
    }
    assert_eq!(armed_steps, 9, "les 9 pas du premier vol");
}

/// L'explosion (relevé 5) : à chaque test de touche d'une boule (lignes `Q`, l'adversaire puis
/// le lanceur), le rayon de la boule doit être [`blast_radius`] de son âge, et [`blast_reaches`]
/// doit dire « touché » exactement quand le jeu appelle `AddHit` juste après (ligne `H` venant
/// de `0x020EA604` pour l'adversaire, `0x020EA718` pour le lanceur), si ce Robo n'avait pas
/// déjà été touché par cette boule.
#[test]
fn the_blast_matches_the_game() {
    let (Some(text), Some(rom)) = (trace("traces/bomb_trace.log"), rom()) else {
        return;
    };
    let params = load_bomb_params(rom, "perform/bomb/bomb001.bin")
        .expect("fiche")
        .ground
        .blast;

    let lines: Vec<Vec<&str>> = text.lines().map(|l| l.split(';').collect()).collect();
    let (mut tests, mut hits) = (0, 0);
    for (k, q) in lines.iter().enumerate() {
        if q[0] != "Q" {
            continue;
        }
        let n = |i: usize| q[i].parse::<i32>().expect("nombre");
        let who = n(2);
        let robot_radius = Fx32::from_raw(n(3));
        let center = Vec3::from_raw([n(4), n(5), n(6)]);
        let age = n(7) as u16;
        let radius = Fx32::from_raw(n(8));
        let ball = Vec3::from_raw([n(9), n(10), n(11)]);
        let already = n(12) & who != 0;
        assert_eq!(
            blast_radius(age, 256, &params),
            radius,
            "rayon, image {}",
            q[1]
        );
        // Le jeu a-t-il appelé `AddHit` pour ce Robo avant le test suivant ?
        let caller = if who == 1 { "020EA604" } else { "020EA718" };
        let game_hit = lines[k + 1..]
            .iter()
            .take_while(|f| f[0] != "Q")
            .any(|f| f[0] == "H" && f[2] == caller);
        let ours = !already && blast_reaches(ball, radius, center, robot_radius, params.height);
        assert_eq!(ours, game_hit, "touche (Robo {who}), image {}", q[1]);
        tests += 1;
        hits += usize::from(ours);
    }
    eprintln!("bomb_trace : {tests} tests de boule identiques au jeu, {hits} coups");
    assert!(tests > 30 && hits == 2, "{tests} tests, {hits} coups");
}

// ---- L'objet bombe assemblé, contre les 8 scènes (relevés 6 et 7) ----------------------------

/// Les scènes de `bomb_trace.lua` (relevé 6), chacune dans son fichier.
/// Un coup tel qu'`AddHit` le reçoit (ligne `H`, relevé 8) : attaque `[sp]`, fiche du coup
/// (8 mots en `[r3]`), genre `r1`, direction `[r2]`, facteur `[sp + 4]`, type `[sp + 8]`.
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

const SCENES: [&str; 15] = [
    "bomb_trace.log",
    "bomb_mur.log",
    "bomb_sway.log",
    "bomb_lock_on.log",
    "bomb_gemini.log",
    "bomb_wave.log",
    "bomb_mine.log",
    "bomb_wall.log",
    "bomb_self.log",
    "bomb_straight.log",
    "bomb_smash.log",
    "bomb_nagamitu.log",
    "bomb_charge.log",
    "bomb_croix.log",
    "bomb_recharge.log",
];

/// La boîte aux lettres de notre Robo (`S + 0x304 + 0x70`) et celle de l'adversaire.
const OWN_MAILBOX: &str = "021C05BC";
const FOE_MAILBOX: &str = "021C4088";

/// Les octets de l'objet bombe d'une ligne `I` ou `O`, dans l'ordre de la mémoire.
fn object_bytes(f: &[&str]) -> Vec<u8> {
    words(f).iter().flat_map(|w| w.to_le_bytes()).collect()
}

/// L'objet bombe entier, tel que le relevé le donne.
fn bomb_at(f: &[&str]) -> BombObject {
    BombObject::from_memory(&object_bytes(f))
}

/// Compare notre objet à celui du jeu, case par case puis l'en-tête (messages plus courts) ;
/// le premier écart est rendu en `Err`.
fn same(ours: &BombObject, game: &BombObject, at: &str) -> Result<(), String> {
    for i in 0..SHELL_SLOTS {
        if ours.shells[i] != game.shells[i] {
            return Err(format!(
                "case {i}, {at}\n nous : {:?}\n jeu  : {:?}",
                ours.shells[i], game.shells[i]
            ));
        }
    }
    if ours != game {
        // L'en-tête seul (les cases sont déjà comparées).
        let header = |b: &BombObject| {
            format!(
                "lancés {} attente {} lancer {} horloge {} visée {} décompte {} charge {} \
                 recharge {} recul {:?} curseur {:?} départ {:?}",
                b.fired,
                b.shell_wait,
                b.throwing,
                b.clock,
                b.aiming,
                b.cooldown,
                b.charge,
                b.last_cooldown,
                b.recoil,
                b.cursor,
                b.start
            )
        };
        return Err(format!(
            "en-tête, {at}\n nous : {}\n jeu  : {}",
            header(ours),
            header(game)
        ));
    }
    Ok(())
}

fn num(f: &str) -> i32 {
    f.parse::<i64>().expect("nombre") as i32
}

/// Les entrées d'un pas (ligne `R`, relevé 7).
fn surroundings(r: &[&str], own_radius: Fx32, foe_radius: Fx32) -> Surroundings {
    let v = |i: usize| Vec3::from_raw([num(r[i]), num(r[i + 1]), num(r[i + 2])]);
    Surroundings {
        own: Sphere {
            center: v(4),
            radius: own_radius,
        },
        foe: Sphere {
            center: v(7),
            radius: foe_radius,
        },
        foe_position: v(10),
        airborne: num(r[2]) != 0,
        cursor_push: v(13),
        cursor_speed: Fx32::from_raw(num(r[3])),
    }
}

/// L'objet bombe assemblé (relevé 7) : chaque scène rejouée d'un bout à l'autre, **sans jamais
/// relire l'objet du jeu** après la première entrée d'`UpdateBomb`. À chaque appel du Robo
/// (ligne `A`), [`BombObject::call`] ; le point de départ (`+0x3C`, écrit hors de la bombe) est
/// pris à l'entrée suivante (`I`), où tout l'objet doit être celui du jeu ; puis
/// [`BombObject::step`] avec les entrées de la ligne `R`, et tout l'objet doit être celui de la
/// sortie (`O`). Les coups déposés pendant le pas doivent être ceux du jeu (lignes `H` : qui,
/// combien, quels dégâts de base, quelle attaque).
///
/// Témoin : la scène `standard` rejouée avec une vitesse d'obus faussée de 1/4096 échoue.
#[test]
fn every_scene_matches_the_game() {
    let root = repo_root();
    let Some(rom) = rom() else {
        return;
    };
    let bench = Bench {
        world: load_collision_world(rom, ARENA_COLLISION).expect("arène"),
        own_radius: load_hit_radius(rom, "perform/body/SP_07.bin").expect("rayon"),
        foe_radius: load_hit_radius(rom, "perform/body/SP_05.bin").expect("rayon"),
        attack: load_bomb_attack(rom, "perform/body/SP_07.bin", CLEAN).expect("attaque"),
    };

    let mut played = 0;
    for scene in SCENES {
        let Ok(text) = std::fs::read_to_string(root.join("traces").join(scene)) else {
            eprintln!("traces/{scene} absent : scène ignorée.");
            continue;
        };
        let lines: Vec<Vec<&str>> = text.lines().map(|l| l.split(';').collect()).collect();
        // `#;scène;<nom>;<bombe>` : la fiche équipée.
        let bomb_name = lines[0][3];
        let params =
            load_bomb_params(rom, &format!("perform/bomb/{bomb_name}.bin")).expect("fiche");
        let tally = replay(&lines, &params, &bench).unwrap_or_else(|e| panic!("{scene} : {e}"));
        eprintln!(
            "{scene} ({bomb_name}) : {} pas, {} appels, {} remises à zéro, {} coups identiques au jeu",
            tally.steps, tally.calls, tally.aborts, tally.blows
        );
        assert!(tally.steps > 90, "{scene} : {} pas", tally.steps);
        if played == 0 {
            let mut wrong = params;
            wrong.ground.speed += Fx32::from_raw(1);
            let witness = replay(&lines, &wrong, &bench)
                .err()
                .expect("témoin : doit échouer");
            eprintln!("témoin : {}", witness.lines().next().unwrap_or_default());
        }
        played += 1;
    }
    eprintln!("bomb_trace : {played} scènes rejouées");
}

/// Ce qui ne change pas d'une scène à l'autre.
struct Bench {
    world: CollisionWorld,
    own_radius: Fx32,
    foe_radius: Fx32,
    attack: i32,
}

/// Ce qu'une scène rejouée a vérifié.
#[derive(Default)]
struct Tally {
    steps: usize,
    calls: usize,
    aborts: usize,
    blows: i32,
}

/// Rejoue une scène (voir [`every_scene_matches_the_game`]) ; le premier écart est rendu en
/// `Err`.
fn replay(lines: &[Vec<&str>], params: &BombParams, bench: &Bench) -> Result<Tally, String> {
    let mut ours: Option<BombObject> = None;
    let mut around: Option<Surroundings> = None;
    let mut tally = Tally::default();
    let mut k = 0;
    while k < lines.len() {
        let f = &lines[k];
        let at = format!("image {}", f.get(1).unwrap_or(&"?"));
        match f[0] {
            "A" => {
                // Un appel du Robo, entre la sortie d'un pas et l'entrée du suivant.
                if let (Some(bomb), Some(prev)) = (ours.as_mut(), around.as_ref()) {
                    let mode = u32::from_str_radix(f[4], 16).expect("mode");
                    let call = match mode {
                        0 | 1 => BombCall::Aim { air: mode == 1 },
                        _ => BombCall::Throw { air: mode == 3 },
                    };
                    // La position de l'adversaire passée par le Robo (`[r3]`).
                    let here = Surroundings {
                        foe_position: Vec3::from_raw([num(f[9]), num(f[10]), num(f[11])]),
                        ..*prev
                    };
                    bomb.call(call, params, &here, &bench.world, &mut Vec::new());
                    tally.calls += 1;
                }
            }
            // Le Robo touché remet sa bombe à zéro (relevé 8, appel venu de `0x020F8878`).
            "Z" if f[2] == "020F887C" => {
                if let Some(bomb) = ours.as_mut() {
                    bomb.abort();
                    tally.aborts += 1;
                }
            }
            "I" => {
                let game = bomb_at(f);
                match ours.as_mut() {
                    None => ours = Some(game),
                    Some(bomb) => {
                        // Le point de départ est écrit hors de la bombe, entre deux pas.
                        bomb.start = game.start;
                        same(bomb, &game, &format!("entrée, {at}"))?;
                    }
                }
            }
            "R" => {
                let here = surroundings(f, bench.own_radius, bench.foe_radius);
                around = Some(here);
                let bomb = ours.as_mut().expect("une entrée avant le pas");
                let (mut own_box, mut foe_box) = (Mailbox::default(), Mailbox::default());
                own_box.open = 1;
                foe_box.open = 1;
                let mut victims = Victims {
                    attack: bench.attack,
                    own: &mut own_box,
                    foe: &mut foe_box,
                };
                bomb.step(params, &here, &bench.world, &mut victims, &mut Vec::new());
                // Les coups du jeu pendant ce pas (lignes `H` jusqu'à la sortie), déposés dans
                // deux boîtes neuves avec `AddHit` tel qu'Hadron l'écrit (vérifié par EXP-020).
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
                same(bomb, &bomb_at(&lines[j]), &format!("sortie, {at}"))?;
                tally.steps += 1;
                k = j;
            }
            _ => {}
        }
        k += 1;
    }
    Ok(tally)
}
