//! Le pistolet contre le jeu (EXP-019, relevé 4, `tools/bizhawk-lua/gun_trace.lua`).
//!
//! À chaque pas, on reconstruit l'objet pistolet tel qu'il est à l'entrée d'`UpdateGun`
//! (lignes `I` : en-tête, 10 cases, générateur, canon, point visé, centre de notre corps), on
//! fait un pas de [`Gun::step`] avec les réglages lus dans la ROM et le monde de `stage018`,
//! et on compare avec la sortie (lignes `O`) : en-tête, **chaque case de balle** (12 mots :
//! état, phase, âges, position, direction…) et l'état du générateur. Le début du tir
//! ([`Gun::start`], ligne `T`) mène de la sortie d'un pas à l'entrée du suivant.
//!
//! La touche (EXP-020, relevés 1 et 2 : `hit_probe.lua`, `hit_film.lua`) : la cible est le
//! `SP_05` de l'arène de test (rayon lu dans la ROM, comparé à celui que le jeu lit : ligne
//! `G`), notre ligne de vue et l'ouverture de sa boîte aux lettres viennent aussi de `G`. Après
//! chaque pas, la boîte aux lettres doit contenir exactement les coups que le jeu y a déposés
//! (lignes `H`, entrée d'`AddHit`), et ses 8 premiers mots ce que le Robo touché y lit (lignes
//! `E`). Les relevés plus anciens sont rejoués avec la même cible : aucune balle n'y touche.
//!
//! Puis les PV (EXP-020, palier 2) : après chaque retrait relevé (`E`), les PV de la cible au
//! pas suivant (ligne `Y`) valent ses PV moins [`damage`] de notre boîte, avec la défense de
//! `SP_05` lue dans la ROM.
//!
//! Sans ROM ou sans `traces/gun_trace.log`, le test l'annonce et se termine.

use std::collections::BTreeMap;

use hadron_assets::{
    CLEAN, load_collision_world, load_defense, load_gun_attack, load_gun_params, load_hit_radius,
};
use hadron_fx::{Fx32, Vec3};
use hadron_sim::Rand;
use hadron_sim::collision::CollisionWorld;
use hadron_sim::gun::{
    Aim, BULLET_SLOTS, Bullet, BulletState, Gun, GunParams, ShotKind, Strike, TRAIL_POINTS,
};
use hadron_sim::hit::{Blow, HitParams, Mailbox, damage};

use crate::files::{repo_root, rom};

/// Adresse de la fiche `gun001` en mémoire dans ce relevé (relevé 1, ligne `F` : même départ,
/// même déroulement) : les cases de balle pointent sur `fiche + 0xAC` (sol) ou `+ 0x150` (air).
const SHEET: i32 = 0x0221_7264;

/// Notre attaque effective au pistolet (`SP_07` : `(261 × 307) >> 8`, EXP-007).
const ATTACK: i32 = 312;

/// Un pas tel que le relevé le décrit.
struct Snapshot {
    rand: u32,
    gun: Gun,
    aim: Aim,
}

fn n(f: &str) -> i32 {
    f.parse::<i64>().expect("nombre") as i32
}

/// Des mots de 32 bits en octets, dans l'ordre de la mémoire (petit-boutiste).
fn bytes_of(words: &[&str]) -> Vec<u8> {
    words.iter().flat_map(|w| n(w).to_le_bytes()).collect()
}

fn i16_at(b: &[u8], o: usize) -> i16 {
    i16::from_le_bytes([b[o], b[o + 1]])
}

fn i32_at(b: &[u8], o: usize) -> i32 {
    i32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}

fn vec_at(b: &[u8], o: usize) -> Vec3 {
    Vec3::from_raw([i32_at(b, o), i32_at(b, o + 4), i32_at(b, o + 8)])
}

/// Une case de balle d'après ses 12 premiers mots (sans la traînée, que le relevé ne note pas).
fn bullet(words: &[&str]) -> Bullet {
    let b = bytes_of(words);
    let kind = match i32_at(&b, 0x00) {
        0 => None,
        p if p == SHEET + 0xAC => Some(ShotKind::Ground),
        p if p == SHEET + 0x150 => Some(ShotKind::Air),
        p => panic!("bloc inattendu : {p:#X}"),
    };
    let state = match b[0x05] {
        0 => BulletState::Free,
        1 => BulletState::Flying,
        2 => BulletState::Stopped,
        s => panic!("état inattendu : {s}"),
    };
    Bullet {
        kind,
        slot: b[0x04],
        state,
        phase: b[0x06],
        age: b[0x07],
        index_in_volley: b[0x08],
        has_hit: b[0x09],
        life: i16_at(&b, 0x0A),
        shot_number: i32_at(&b, 0x0C) as u32,
        airborne: i32_at(&b, 0x10),
        stopped_for: i32_at(&b, 0x14),
        position: vec_at(&b, 0x18),
        direction: vec_at(&b, 0x24),
        ..Bullet::default()
    }
}

/// Une ligne `I` ou `O` : générateur, 16 mots d'en-tête, canon, visé, nous, 10 cases × 12 mots.
fn snapshot(f: &[&str]) -> Snapshot {
    let h = bytes_of(&f[3..19]);
    let point = |k: usize| Vec3::from_raw([n(f[k]), n(f[k + 1]), n(f[k + 2])]);
    let mut gun = Gun {
        shot_number: h[0x03],
        kind: ShotKind::from_raw(i16_at(&h, 0x04)),
        volleys_done: i16_at(&h, 0x06) as u16,
        since_volley: i16_at(&h, 0x08),
        timer: i16_at(&h, 0x0A),
        hit_mark: i32_at(&h, 0x10),
        recovery: i32_at(&h, 0x14),
        fired: i32_at(&h, 0x18),
        recoil: vec_at(&h, 0x24),
        ..Gun::default()
    };
    for (slot, case) in gun.bullets.iter_mut().enumerate() {
        let start = 28 + 12 * slot;
        *case = bullet(&f[start..start + 12]);
    }
    Snapshot {
        rand: n(f[2]) as u32,
        gun,
        aim: Aim {
            muzzle: point(19),
            target: point(22),
            own_center: point(25),
        },
    }
}

/// La fiche du coup d'après ses 6 premiers mots en mémoire (`[r3]` à l'entrée d'`AddHit`).
fn hit_params(words: &[&str]) -> HitParams {
    let b = bytes_of(words);
    let u16_at = |o: usize| u16::from_le_bytes([b[o], b[o + 1]]);
    HitParams {
        damage: i16_at(&b, 0x00),
        hit_1a: i16_at(&b, 0x02),
        hit_1c: i32_at(&b, 0x04),
        hit_20: u16_at(0x08),
        hitstun: u16_at(0x0A),
        hit_24: u16_at(0x0C),
        hit_28: i32_at(&b, 0x10),
        hit_2c: u16_at(0x14),
        hit_2e: u16_at(0x16),
    }
}

/// Une ligne `H` : `H;image;appelant;coup;genre;attaque;facteur;type;vecteur(3);fiche(8)`.
fn blow(f: &[&str]) -> (Blow, HitParams) {
    let blow = Blow {
        kind: n(f[4]) as i16,
        attack: n(f[5]),
        scale: n(f[6]) as u16,
        class: n(f[7]) as u8,
        direction: Vec3::from_raw([n(f[8]), n(f[9]), n(f[10])]),
    };
    (blow, hit_params(&f[11..17]))
}

/// Les 8 premiers mots de la boîte aux lettres, dans l'ordre de la mémoire.
fn mailbox_words(m: &Mailbox) -> [i32; 8] {
    let [dx, dy, dz] = m.direction.raw();
    let word = |lo: u16, hi: u16| (u32::from(lo) | (u32::from(hi) << 16)) as i32;
    [
        word(u16::from(m.open), m.kind as u16),
        dx,
        dy,
        dz,
        m.count,
        i32::from(m.class),
        word(m.damage as u16, m.hit_1a as u16),
        m.hit_1c,
    ]
}

/// Le pistolet sans les traînées, que le relevé ne note pas.
fn without_trails(gun: &Gun) -> Gun {
    let mut gun = gun.clone();
    for case in &mut gun.bullets {
        case.trail = Bullet::default().trail;
    }
    gun
}

#[test]
fn gun_and_bullets_match_the_game() {
    let root = repo_root();
    let Some(rom) = rom() else {
        return;
    };
    let params = load_gun_params(rom, "perform/gun/gun001.bin", "perform/body/SP_07.bin")
        .expect("fiches lisibles");
    let world = load_collision_world(rom, "stage/stage018_HIT.lz/stg.nsbmd").expect("monde");
    // La cible de l'arène de test : un `SP_05`.
    let radius = load_hit_radius(rom, "perform/body/SP_05.bin").expect("fiche du corps");
    assert_eq!(radius.raw(), 15_155);
    // Notre attaque, calculée depuis la ROM : celle que le jeu passe à `AddHit`.
    let attack = load_gun_attack(rom, "perform/body/SP_07.bin", CLEAN).expect("fiches");
    assert_eq!(attack, ATTACK);
    // Sa défense : `(256 × 256 >> 8 × 256) >> 8` = 256.
    let defense = load_defense(rom, "perform/body/SP_05.bin", CLEAN).expect("fiches");
    assert_eq!(defense, 256);
    let replay = |path: &str| replay(&root.join(path), &params, &world, radius, defense);

    // Relevé 4 : un tir au repos.
    if let Some(replayed) = replay("traces/gun_trace.log") {
        assert_eq!(replayed.steps, 51);
        assert_eq!(replayed.volleys, [4442, 4454, 4466], "pas des salves");
        assert_eq!(replayed.starts, 1);
    }
    // Relevé 5 (`shot_film.lua`) : tirs au repos, en marchant, en l'air (annulé à
    // l'atterrissage), B tenu.
    if let Some(replayed) = replay("traces/shot_film.log") {
        assert_eq!(replayed.steps, 294);
        assert_eq!(replayed.starts, 6);
    }
    // Relevé 7 (`flight_film.lua`) : scènes montées en déplaçant les Robos. Ont joué : le
    // changement de phase (au sol et en l'air), l'arrêt contre un mur lointain, la cible
    // passée derrière la balle (plus de virage), le canon dans un muret et dans la caisse
    // (balles nées arrêtées, libérées dans le même pas).
    if let Some(replayed) = replay("traces/flight_film.log") {
        assert_eq!(replayed.steps, 507);
        assert_eq!(replayed.starts, 6);
        assert_eq!(replayed.volleys.len(), 12, "4 tirs de 3 salves");
    }
    // Aucune touche dans les relevés d'avant la sous-étape 3 (vérifié dans `replay`).
    //
    // EXP-020, relevé 1 (`hit_probe.lua`) : trois salves sur l'adversaire, trois touches.
    if let Some(replayed) = replay("traces/hit_probe.log") {
        assert_eq!(replayed.hits, [4580, 4594, 4606]);
        assert_eq!(replayed.removed, [(4580, 31), (4594, 31), (4606, 31)]);
    }
    // EXP-020, relevé 2 (`hit_film.lua`) : touches contre le décor (4486), de loin, à bout
    // portant, en l'air ; certaines sur une cible à terre (coup déposé, PV intacts).
    if let Some(replayed) = replay("traces/hit_film.log") {
        assert_eq!(replayed.hits[0], 4486, "touche contre le décor");
        assert_eq!(replayed.hits.len(), 12);
        // 10 retraits de 31 (1000 → 690) ; deux coups déposés sans retrait : le retrait n'a
        // lieu que si la cible peut perdre des PV (réaction, sous-étape 4). À 4812 elle est à
        // terre (`S + 4` = 10) ; à 5095 elle est debout, relevée peu avant : invulnérable
        // après le relevé (`S + 9` : 60 pas posés à la fin du DOWN) `[CRA][CONFIRMÉ EXP-022]`.
        assert_eq!(replayed.removed.len(), 10);
        assert!(replayed.removed.iter().all(|&(_, d)| d == 31));
        assert_eq!(replayed.kept, [(4812, 10), (5095, 0)]);
    }
}

/// Ce qu'un relevé a fait jouer.
struct Replayed {
    steps: usize,
    volleys: Vec<u32>,
    starts: usize,
    /// Les pas où au moins un coup a été déposé.
    hits: Vec<u32>,
    /// Les retraits de PV : (pas, PV retirés).
    removed: Vec<(u32, i32)>,
    /// Les coups déposés sans retrait : (pas, `S + 4` de la cible).
    kept: Vec<(u32, i32)>,
}

/// Rejoue un relevé pas à pas (`None` s'il est absent) ; échoue au premier écart.
fn replay(
    path: &std::path::Path,
    params: &GunParams,
    world: &CollisionWorld,
    radius: Fx32,
    defense: u16,
) -> Option<Replayed> {
    let Ok(text) = std::fs::read_to_string(path) else {
        eprintln!("{} absent : relevé ignoré.", path.display());
        return None;
    };
    let mut inputs = BTreeMap::new();
    let mut outputs = BTreeMap::new();
    let mut starts = Vec::new();
    let mut sight = BTreeMap::new();
    let mut blows = BTreeMap::<u32, Vec<(Blow, HitParams)>>::new();
    let mut read = BTreeMap::new();
    // La cible à l'entrée de son `UpdateRobo` : (`S + 4`, PV).
    let mut foe = BTreeMap::new();
    for line in text.lines() {
        let f: Vec<&str> = line.split(';').collect();
        let Some(frame) = f.get(1).and_then(|s| s.parse::<u32>().ok()) else {
            continue;
        };
        match f[0] {
            "I" => {
                inputs.insert(frame, snapshot(&f));
            }
            "O" => {
                outputs.insert(frame, snapshot(&f));
            }
            "T" => starts.push((frame, n(f[2]) as i16)),
            // `G;image;ligne de vue;rayon;boîte ouverte;cible`
            "G" => {
                assert_eq!(n(f[3]), radius.raw(), "rayon lu par le jeu, image {frame}");
                sight.insert(frame, (n(f[2]) != 0, n(f[4]) as u8));
            }
            "H" => blows.entry(frame).or_default().push(blow(&f)),
            "E" => {
                let words: Vec<i32> = f[4..13].iter().map(|w| n(w)).collect();
                read.insert(frame, words);
            }
            // Le même retrait au format du relevé 1 (`hit_probe.lua`) :
            // `D;image;S;coup;coup − S;r5;r6;r14;8 mots;PV` (17 champs ; les films ont aussi
            // des lignes `D`, celles de la caméra, bien plus longues).
            "D" if f.len() == 17 => {
                let words: Vec<i32> = f[8..17].iter().map(|w| n(w)).collect();
                read.insert(frame, words);
            }
            // `Y;image;qui;état;S + 4;position (3);PV`
            "Y" if f[2] == "2" => {
                foe.insert(frame, (n(f[4]), n(f[8])));
            }
            _ => {}
        }
    }

    let mut volleys = Vec::new();
    let mut hits = Vec::new();
    let mut removed = Vec::new();
    let mut kept = Vec::new();
    let mut seen = BTreeMap::<&str, usize>::new();
    // Nos traînées, d'un pas à l'autre (le relevé ne les note pas ; elles ne dépendent que des
    // positions, et la touche ne lit que des points écrits par la balle elle-même).
    let mut trails = [[Vec3::ZERO; TRAIL_POINTS]; BULLET_SLOTS];
    for (frame, input) in &inputs {
        let mut gun = input.gun.clone();
        for (case, trail) in gun.bullets.iter_mut().zip(&trails) {
            case.trail = *trail;
        }
        let mut rand = Rand::from_seed(input.rand);
        // Les relevés d'avant la touche n'ont pas de ligne `G` : vue et boîte ouverte.
        let (in_sight, open) = sight.get(frame).copied().unwrap_or((true, 1));
        // La boîte de la cible, telle que son Robo l'a laissée en la vidant au pas précédent.
        let empty = Mailbox {
            open,
            ..Mailbox::default()
        };
        let mut mailbox = empty;
        let mut strike = Strike {
            radius,
            in_sight,
            attack: ATTACK,
            mailbox: &mut mailbox,
            crate_hits: &[],
        };
        if gun.step(params, &input.aim, world, &mut rand, Some(&mut strike)) {
            volleys.push(*frame);
        }
        for (trail, case) in trails.iter_mut().zip(&gun.bullets) {
            *trail = case.trail;
        }
        // La boîte aux lettres : les coups déposés par le jeu, puis ce que la cible y lit.
        let mut expected = empty;
        for (blow, hit) in blows.get(frame).into_iter().flatten() {
            assert_eq!(blow.attack, ATTACK, "attaque, image {frame}");
            expected.add(blow, hit);
        }
        assert_eq!(mailbox, expected, "boîte aux lettres, image {frame}");
        if let Some(words) = read.get(frame) {
            assert_eq!(
                mailbox_words(&mailbox).as_slice(),
                &words[..8],
                "coup lu, image {frame}"
            );
            // Les PV : ceux du pas suivant de la cible.
            let (hp_before, taken) = (words[8], damage(&mailbox, defense));
            let (_, &(_, hp_after)) = foe.range(frame + 1..).next().expect("pas suivant");
            assert_eq!(
                hp_after,
                hp_before - taken,
                "PV après le coup, image {frame}"
            );
            removed.push((*frame, taken));
        } else if blows.contains_key(frame) {
            kept.push((*frame, foe[frame].0));
        }
        if blows.contains_key(frame) {
            hits.push(*frame);
        }
        let game = &outputs[frame];
        // Case par case d'abord, pour un message d'erreur précis.
        let ours = without_trails(&gun);
        for slot in 0..BULLET_SLOTS {
            assert_eq!(
                ours.bullets[slot], game.gun.bullets[slot],
                "case {slot}, image {frame}"
            );
            match ours.bullets[slot].state {
                BulletState::Flying => *seen.entry("balle en vol").or_default() += 1,
                BulletState::Stopped => *seen.entry("balle arrêtée").or_default() += 1,
                BulletState::Free => {}
            }
        }
        // `crate_hits`, `effects` et `sounds` n'existent pas dans la mémoire du jeu (nos coups
        // aux caisses, nos effets nés et nos sons demandés, rendus à l'appelant) : on les écarte
        // de la comparaison.
        let ours_in_memory = Gun {
            crate_hits: Vec::new(),
            effects: Vec::new(),
            sounds: Vec::new(),
            ..ours.clone()
        };
        assert_eq!(ours_in_memory, game.gun, "en-tête, image {frame}");
        assert_eq!(rand.state(), game.rand, "générateur, image {frame}");
    }
    eprintln!(
        "{} : {} pas, salves {volleys:?}, cases (pas × case) {seen:?}, touches {hits:?}",
        path.display(),
        inputs.len()
    );

    // Le début (ou l'annulation) du tir : de la sortie du pas précédent à l'entrée de ce pas.
    // Le pas précédent est en général 2 images plus tôt, parfois 1 (pas en retard, EXP-008).
    for &(frame, mode) in &starts {
        let (_, previous) = outputs
            .range(..frame)
            .next_back()
            .expect("un pas avant le tir");
        let mut gun = previous.gun.clone();
        gun.start(ShotKind::from_raw(mode), params);
        assert_eq!(
            gun, inputs[&frame].gun,
            "début du tir (mode {mode}), image {frame}"
        );
    }
    assert_eq!(
        hits.len(),
        blows.len(),
        "chaque coup du relevé tombe sur un pas rejoué"
    );
    Some(Replayed {
        steps: inputs.len(),
        volleys,
        starts: starts.len(),
        hits,
        removed,
        kept,
    })
}
