//! Le film de la défaite d'un bout à l'autre dans une seule boucle du client (EXP-070, 11.4,
//! point 1) : l'aiguilleur (`Adventure`) joue la carte, la page *Enemy* d'entrée (mode 4),
//! l'écran d'avant-combat, le bouton *Enemy* (mode 3), l'écran, le bouton *Garage* (mode 2),
//! l'écran, le combat, sa scène de fin (*TRY AGAIN? Yes*), l'écran, le second combat, sa fin
//! (*No*) et la carte, avec les touches que le jeu a lues. Les carnets du même film
//! (`traces/npc/lose/`) : la carte (`map_film.log`), le Garage et les combats (`garage.log` :
//! lignes `V`, `T`, `G`, `P`, `R`, `W` ; `M`, `K`, `J`, `Z`, `Y`), l'écran d'avant-combat
//! (`npc_film.log` : `RQ`, `RT`, `RG`), les touches du film pour la scène de fin (`screens.log`,
//! lignes `K`).
//!
//! Image : rejouer la cassette du jeu dans notre magnétoscope, et vérifier à chaque tour que la
//! même scène passe ; puis comparer chaque photo du jeu à l'image que nous montrions.
//!
//! La graine de chaque combat (`UpperLoopSeed`) n'est pas lue : elle est remontée d'un tirage
//! depuis le générateur du premier tour (comme `npc_fight`).
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use hadron_client::adventure_flow::{Adventure, Step, SystemAssets};
use hadron_client::map_scene::MapScene;

use crate::files::{repo_root, rom, shared_rom, trace};
use crate::system_flow::map_events;

const DIR: &str = "traces/npc/lose";

/// La scène d'un tour du jeu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Scene {
    Map,
    /// Le Garage d'avant-combat : son mode.
    Garage(u8),
    Ready,
    /// Le combat (lancement, combat, KO) puis sa scène de fin.
    Fight,
    Ending,
}

/// Un tour du jeu : son image de départ, sa scène, les touches que la boucle reçoit à ce tour,
/// le stylet (Garage).
pub(crate) struct Ev {
    pub(crate) image: i64,
    pub(crate) scene: Scene,
    /// Selon la scène : les touches que le tour lit à son départ (carte, Garage, combat :
    /// données à la boucle au tour d'avant, qui les lit à sa fin), ou celles qu'il lit tout de
    /// suite (écran d'avant-combat, scène de fin : données au tour même).
    pub(crate) reads: u16,
    /// Les images du tour (`FramesSinceLastTick` : carte, Garage, écran d'avant-combat ; 2
    /// ailleurs).
    pub(crate) frames: u16,
    pub(crate) touch: Option<[i64; 9]>,
    /// Garage, combat, scène de fin : la fin d'image du tour (`R`, `Z` : sa 2D) et l'effet de
    /// son échange de tampons (`W`, `Y` : l'image, + 1 si l'écriture tombe dans le retour de
    /// balayage, ligne 192 ou plus : sa 3D).
    pub(crate) two_d: Option<i64>,
    pub(crate) three_d: Option<i64>,
}

/// Les deux écrans d'une image (haut, bas), en RGBA.
type Pair = (Vec<u8>, Vec<u8>);

/// Un dessin de la boucle, montré à partir de la capture `from` (jusqu'au dessin suivant).
struct Shown {
    from: i64,
    scene: Scene,
    images: Pair,
    /// Garage, écran d'avant-combat : un tour de chargement ou irrégulier de la console (non
    /// imité : les copies au VBlank tombent à d'autres images).
    irregular: bool,
}

/// Range `s` parmi les dessins en attente, dans l'ordre de `from`.
fn insert(shown: &mut Vec<Shown>, s: Shown) {
    let at = shown.partition_point(|x| x.from <= s.from);
    shown.insert(at, s);
}

/// Les captures jugées d'une scène : identiques, et les autres (image, pixels faux en haut, en
/// bas).
#[derive(Default)]
struct Tally {
    same: usize,
    /// Les écarts nommés et bornés : leur nom, leur nombre.
    named: std::collections::BTreeMap<&'static str, usize>,
    differ: Vec<(i64, usize, usize)>,
}

/// Les pixels différents (couleur seule).
fn differing(a: &[u8], b: &[u8]) -> usize {
    a.chunks(4)
        .zip(b.chunks(4))
        .filter(|(x, y)| x[..3] != y[..3])
        .count()
}

/// Les images d'une liste en morceaux consécutifs : (première, dernière, pixels faux au plus).
fn runs(differ: &[(i64, usize, usize)]) -> Vec<(i64, i64, usize)> {
    let mut out: Vec<(i64, i64, usize)> = Vec::new();
    for &(n, t, b) in differ {
        match out.last_mut() {
            Some(r) if r.1 + 1 == n => {
                r.1 = n;
                r.2 = r.2.max(t + b);
            }
            _ => out.push((n, n, t + b)),
        }
    }
    out
}

/// Le générateur remonté d'un tirage (l'inverse de `Rand::draw`).
pub(crate) fn rand_back(state: u32) -> u32 {
    let m: u32 = 0x5D58_8B65;
    let mut inv: u32 = m;
    for _ in 0..5 {
        inv = inv.wrapping_mul(2u32.wrapping_sub(m.wrapping_mul(inv)));
    }
    state.wrapping_sub(0x0026_9EC3).wrapping_mul(inv)
}

/// Les touches du film (`screens.log`, lignes `K` : à partir de cette image, ces touches), en
/// bits de la manette.
pub(crate) fn film_keys(text: &str) -> Vec<(i64, u16)> {
    let bit = |name: &str| match name {
        "A" => 1,
        "B" => 2,
        "Select" => 4,
        "Start" => 8,
        "Right" => 0x10,
        "Left" => 0x20,
        "Up" => 0x40,
        "Down" => 0x80,
        "R" => 0x100,
        "L" => 0x200,
        _ => 0,
    };
    text.lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split(';').collect();
            (f[0] == "K").then(|| {
                let keys = f[2].split(',').map(bit).fold(0, |a, b| a | b);
                (f[1].parse().expect("image"), keys)
            })
        })
        .collect()
}

/// Les tours du film, dans l'ordre, et la graine de chaque combat.
pub(crate) fn events(map: &str, garage: &str, ready: &str, screens: &str) -> (Vec<Ev>, Vec<u32>) {
    let mut out: Vec<Ev> = map_events(map)
        .into_iter()
        .map(|e| Ev {
            image: e.image,
            scene: Scene::Map,
            reads: e.keys,
            frames: e.frames,
            touch: None,
            two_d: None,
            three_d: None,
        })
        .collect();
    let hex = |v: &str| u32::from_str_radix(v, 16).expect("hexa");
    let mut seeds = Vec::new();
    // Le Garage (lignes `T` des séances `V` … `E`) et les combats (`K`, `J`).
    let (mut mode, mut fight_held) = (None, 0);
    // La dernière image `K` de chaque combat, et les fins d'image `Z` de chacun.
    let mut last_k: Vec<i64> = Vec::new();
    let mut zs: Vec<(usize, i64, Option<i64>)> = Vec::new();
    // Le dernier échange de tampons (`Y`) d'avant une fin d'image (scène de fin).
    let mut swap = None;
    for line in garage.lines() {
        let f: Vec<&str> = line.split(';').collect();
        let image = || f[1].parse::<i64>().expect("image");
        let effect = || image() + i64::from(f[2].parse::<i64>().expect("ligne") >= 192);
        match f[0] {
            "V" => mode = Some(f[3].parse().expect("mode")),
            "E" => mode = None,
            "T" => out.push(Ev {
                image: f[1].parse().expect("image"),
                scene: Scene::Garage(mode.expect("séance")),
                reads: 0,
                frames: f[f.len() - 1].parse().expect("images"),
                touch: None,
                two_d: None,
                three_d: None,
            }),
            "G" if mode.is_some() => {
                out.last_mut().expect("tour").reads = hex(f[4]) as u16;
            }
            "P" if mode.is_some() => {
                let mut p = [0; 9];
                for (k, v) in f[1..].iter().enumerate().take(9) {
                    p[k] = v.parse().expect("stylet");
                }
                out.last_mut().expect("tour").touch = Some(p);
            }
            "M" => {
                fight_held = 0;
                last_k.push(i64::MIN);
            }
            "K" => {
                let image = f[1].parse().expect("image");
                let last = last_k.last_mut().expect("combat");
                if *last == i64::MIN {
                    seeds.push(rand_back(hex(f[4])));
                }
                *last = image;
                out.push(Ev {
                    image,
                    scene: Scene::Fight,
                    reads: fight_held,
                    frames: 2,
                    touch: None,
                    two_d: None,
                    three_d: None,
                });
            }
            "J" => fight_held = hex(f[2]) as u16,
            "R" | "W" if mode.is_some() => {
                let t = out.last_mut().expect("tour");
                if f[0] == "R" {
                    t.two_d.get_or_insert(image());
                } else {
                    t.three_d.get_or_insert(effect());
                }
            }
            "Z" if !last_k.is_empty() => {
                let z = image();
                zs.push((last_k.len() - 1, z, swap.take()));
                if let Some(t) = out.last_mut().filter(|t| t.scene == Scene::Fight) {
                    t.two_d.get_or_insert(z);
                }
            }
            "Y" if !last_k.is_empty() => {
                swap = Some(effect());
                if let Some(t) = out.last_mut().filter(|t| t.scene == Scene::Fight) {
                    t.three_d.get_or_insert(effect());
                }
            }
            _ => {}
        }
    }
    // La scène de fin : les fins d'image d'après celle du dernier tour de combat (deux images
    // après lui) ; chacune précède le départ d'un tour, qui lit la manette à cette image
    // (mesuré : l'appui sur A et la croix, le fondu de sortie des deux fins). Le tour va
    // jusqu'à la fin d'image suivante : deux images, une seule au rattrapage après le
    // chargement ou à la dérive de l'horloge de la console (EXP-073).
    for (k, &(n, z, swap)) in zs.iter().enumerate() {
        let next = zs.get(k + 1).filter(|x| x.0 == n).map(|x| x.1);
        if z > last_k[n] + 2 {
            out.push(Ev {
                image: z + 1,
                scene: Scene::Ending,
                reads: 0,
                frames: next.map_or(2, |next| (next - z) as u16),
                touch: None,
                two_d: Some(z),
                three_d: swap,
            });
        }
    }
    // L'écran d'avant-combat : la touche appuyée de chaque tour (`RG`, mot haut).
    for line in ready.lines() {
        let f: Vec<&str> = line.split(';').collect();
        match f[0] {
            "RT" => out.push(Ev {
                image: f[1].parse().expect("image"),
                scene: Scene::Ready,
                reads: 0,
                frames: f[13].parse().expect("images"),
                touch: None,
                two_d: None,
                three_d: None,
            }),
            "RG" => out.last_mut().expect("tour").reads = (hex(f[1]) >> 16) as u16,
            _ => {}
        }
    }
    out.sort_by_key(|e| e.image);
    // Les fins d'image qui suivent l'écran ou la carte d'après la scène de fin : pas des tours
    // de la scène
    // (après un trou : le chargement de la suite).
    let mut previous = (Scene::Map, 0);
    out.retain(|e| {
        let keep = e.scene != Scene::Ending
            || match previous {
                (Scene::Fight, _) => true,
                (Scene::Ending, image) => e.image - image <= 4,
                _ => false,
            };
        if keep {
            previous = (e.scene, e.image);
        }
        keep
    });
    let keys = film_keys(screens);
    let held_at = |image: i64| {
        keys.iter()
            .rev()
            .find(|(i, _)| *i <= image)
            .map_or(0, |&(_, k)| k)
    };
    for e in out.iter_mut().filter(|e| e.scene == Scene::Ending) {
        e.reads = held_at(e.image);
    }
    (out, seeds)
}

/// La scène que la boucle joue au prochain tour.
fn playing(flow: &Adventure) -> Scene {
    if flow.step == Step::FreeBattleStart {
        return Scene::Garage(4);
    }
    let Some(s) = flow.free_battle.as_ref() else {
        return Scene::Map;
    };
    if let Some(mode) = s.garage_mode() {
        return Scene::Garage(mode);
    }
    if s.at_ready_screen() {
        return Scene::Ready;
    }
    match s.training.bout.phase {
        hadron_sim::bout::Phase::Over(_) => Scene::Ending,
        _ => Scene::Fight,
    }
}

#[test]
#[ignore = "lent (≈ 98 s dans la batterie complète) : --include-ignored à la clôture d'une étape"]
fn the_whole_lose_film_plays_in_one_loop() {
    judge_film(
        DIR,
        Some("traces/npc/rand_lose/rand_seed.log"),
        None,
        false,
        13,
        &KNOWN,
    );
}

/// Les treize habitants de la ville du parc au jour 2, puis `girlb` et `PartDirt` (EXP-071,
/// 12.2 c) : la carte seule, ses répliques comprises, d'un bout à l'autre du film.
#[test]
#[ignore = "lent (≈ 38 s dans la batterie complète) : --include-ignored à la clôture d'une étape"]
fn the_town_talks_play_in_one_loop() {
    judge_film("traces/npc/talks", None, None, false, 1, &[]);
}

/// `girlb`, toutes les pièces propres (`npc_clean.lua`, EXP-071, 12.2 c) : *No*, puis *Yes*, la
/// mise en scène de son combat, la page *Enemy* d'entrée et ce qui suit.
#[test]
fn girlb_clean_plays_in_one_loop() {
    judge_film("traces/npc/clean", None, Some(0), false, 4, &CLEAN_KNOWN);
}

/// La récompense de `girlb` (EXP-071, 12.2 d) : *Yes*, le combat contre Amy (à 1 PV), sa fin
/// dans `stage002` (le panneau sauté par A), le retour, l'annonce du Super Cloth.
#[test]
#[ignore = "lent (≈ 39 s dans la batterie complète) : --include-ignored à la clôture d'une étape"]
fn girlb_reward_plays_in_one_loop() {
    judge_film(
        "traces/npc/reward",
        Some("traces/npc/rand_reward/rand_seed.log"),
        Some(0),
        true,
        6,
        &REWARD_KNOWN,
    );
}

/// Le film du dossier `dir` dans une seule boucle du client : `reseed`, le relevé des graines
/// posées après les combats (`rand_seed.lua`) ; `passages`, le nombre de scènes enchaînées ;
/// `dirt`, la saleté des pièces imposée (celle de la sauvegarde sinon) ; `foe_one_hp` :
/// l'adversaire à 1 PV (`HADRON_ONE_HP=foe`), sinon nous ; `known`, les plages de captures
/// encore fausses.
fn judge_film(
    dir: &str,
    reseed: Option<&str>,
    dirt: Option<i32>,
    foe_one_hp: bool,
    passages: usize,
    known: &[(i64, i64, &str)],
) {
    let (Some(rom), Some(shared)) = (rom(), shared_rom()) else {
        return;
    };
    let (Some(map_text), Some(garage_text), Some(ready_text), Some(screens_text)) = (
        trace(format!("{dir}/map_film.log")),
        trace(format!("{dir}/garage.log")),
        trace(format!("{dir}/npc_film.log")),
        trace(format!("{dir}/screens.log")),
    ) else {
        return;
    };
    let (Some(saved), Some(mut save)) = (
        crate::assets_common::dumped_saved_game(rom),
        crate::assets_common::dumped_save(),
    ) else {
        return;
    };
    // Les pièces propres (`npc_clean.lua`) : chaque niveau de saleté au-dessus de 1 ramené à 1,
    // comme le relevé l'a fait dans la mémoire du jeu, après que la carte a chargé le Robo de
    // sa fiche (resté sale) : seuls le Garage et le combat le voient propre.
    if dirt == Some(0) {
        let mut block = save.game.as_ref().expect("partie").to_bytes();
        // (Les lignes des catalogues : `PartCatalogCount`.)
        for (family, lines) in hadron_formats::PartFamily::ALL
            .into_iter()
            .zip([58, 63, 53, 56, 27])
        {
            let (table, size, count, levels) = family.dirt_layout();
            for line in 0..lines {
                let at = table + size * line + levels;
                for b in &mut block[at..at + count] {
                    if *b as i8 > 1 {
                        *b = 1;
                    }
                }
            }
        }
        save.game = Some(hadron_formats::GameBlock::from_bytes(&block).expect("partie"));
    }
    let (events, seeds) = events(&map_text, &garage_text, &ready_text, &screens_text);
    // Le générateur relevé après chaque tour de la carte (ligne `R` qui suit la ligne `T`).
    let mut map_rands = std::collections::HashMap::new();
    let mut image = None;
    for line in map_text.lines() {
        let f: Vec<&str> = line.split(';').collect();
        match f[0] {
            "T" => image = f[1].parse::<i64>().ok(),
            "R" => {
                if let Some(i) = image.take() {
                    map_rands.insert(i, u32::from_str_radix(f[1], 16).expect("générateur"));
                }
            }
            _ => {}
        }
    }
    // `RandSeed(ReadTickCounter())` au retour de `BattleFlowLoop` (relevé `rand_seed.lua` du même
    // film : lignes `S` appelées depuis `0x02016E28`).
    let seed_text = match reseed {
        Some(path) => {
            let Some(text) = trace(path) else {
                return;
            };
            text
        }
        None => String::new(),
    };
    let reseeds: Vec<u32> = seed_text
        .lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split(';').collect();
            (f[0] == "S" && f[3] == "02016E28")
                .then(|| u32::from_str_radix(f[2], 16).expect("graine"))
        })
        .collect();
    // (Un film d'un seul combat n'a pas de second combat à comparer.)
    if reseed.is_some() && seeds.len() > 1 {
        assert_eq!(
            reseeds.first(),
            seeds.get(1),
            "la graine du second combat : la resemée"
        );
    }
    eprintln!(
        "{} tours ; graines des combats {seeds:08X?} ; resemées {reseeds:08X?}",
        events.len()
    );

    let mut town = hadron_assets::load_explo_map(rom).expect("ville du parc");
    // Le script du jour de la partie (EXP-071, 12.2 b), comme `map_app`.
    let day = save.game.as_ref().expect("partie").to_bytes();
    hadron_assets::install_day_script(rom, &mut town.field, &day, &saved.player.0)
        .expect("script du jour");
    town.field.scene.token = 60;
    if let Some(d) = dirt {
        town.field.scene.dirt = d;
    }
    let block = save.system.clone().expect("bloc système");
    let system = SystemAssets::load(rom).expect("images de System");
    let garage = hadron_client::garage_scene::GarageAssets::load(&shared, &save).expect("Garage");
    // Le Robo de la fiche du bas, posé comme `map_app`.
    let mut map = MapScene::new(town, &saved);
    let pose = hadron_assets::plain_file(rom, hadron_client::garage_robo::POSE_FILE).expect("pose");
    let mut robo =
        hadron_client::garage_robo::ShownRobo::load(rom, &saved.loadout, &saved.dirt, &pose)
            .expect("Robo de la fiche");
    map.show_robo(&mut robo);
    let items = hadron_client::adventure_flow::ItemsAssets::load(rom).expect("Items");
    let mut flow = Adventure::new(map, block, system)
        .with_items(items)
        .with_garage(garage)
        .with_free_battle(
            shared,
            saved.loadout.clone(),
            Some(std::sync::Arc::new(save.clone())),
        )
        .with_game(save.game.as_ref().expect("partie").to_bytes())
        .already_started();

    // Les fins d'image des tours de la vue seule (modes 3 et 4).
    // Les tours d'une seule image de la scène de fin (deux fins d'image `Z` à une image
    // l'une de l'autre) : des retards de la console, non imités.
    let late_endings: Vec<i64> = events
        .windows(2)
        .filter(|w| w[0].scene == Scene::Ending && w[1].scene == Scene::Ending)
        .filter(|w| w[1].image - w[0].image == 1)
        .map(|w| w[1].image)
        .collect();
    // Les dessins en attente de leurs captures, dans l'ordre de `from` ; la prochaine capture.
    let mut shown: Vec<Shown> = Vec::new();
    let mut frame = 1;
    let mut tallies: std::collections::BTreeMap<String, Tally> = Default::default();
    let mut seeded = false;
    let mut dbg_end: Vec<(i64, Vec<u8>)> = Vec::new();
    let mut transitions = Vec::new();
    let mut our_lists: Vec<(i64, hadron_client::software::DrawList)> = Vec::new();
    for (k, e) in events.iter().enumerate() {
        if flow.step == Step::MapReturn {
            flow.tour(e.reads, e.frames);
        }
        // Le jeu charge la scène de fin pendant son blanc tenu (la console figée : aucun tour au
        // carnet) ; notre client, qui ne fige pas, tient ce blanc en tours : joués ici.
        if e.scene == Scene::Ending
            && let Some(p) = k.checked_sub(1).map(|p| &events[p])
            && p.scene == Scene::Fight
        {
            let n = (e.image - p.image - 2) / 2;
            // Ce qu'ils montrent, à la suite du dernier tour de combat (ses images une et deux).
            let z = p.two_d.unwrap_or(p.image + 2);
            for i in 0..n {
                flow.tour(0, 2);
                for (first, from) in [(true, z + 2 + 2 * i + 2), (false, z + 2 + 2 * i + 3)] {
                    insert(
                        &mut shown,
                        Shown {
                            from,
                            scene: Scene::Ending,
                            images: flow.screens_at(first),
                            irregular: false,
                        },
                    );
                }
            }
            eprintln!("image {} : {n} tours du blanc de la scène de fin", e.image);
        }
        // Sans relevé des graines (`rand_seed.lua`) : celle du retour, consommée au début de la
        // scène de fin, poussée au premier tour du combat ; remontée du générateur relevé au
        // premier tour de la carte qui suit, comme `npc_scene` (le nombre de tirages
        // du retour essayé de 0 à 63 sur une copie de la carte endormie, le résultat posé comme
        // le client : 1 si l'adversaire était à 1 PV, sinon 2).
        if reseed.is_none()
            && e.scene == Scene::Fight
            && k.checked_sub(1)
                .is_some_and(|p| events[p].scene != Scene::Fight)
            && let Some(back) = events[k..].iter().find(|n| n.scene == Scene::Map)
            && let Some(&target) = map_rands.get(&back.image)
        {
            let result_var = flow
                .map
                .field
                .scene
                .script
                .as_ref()
                .and_then(|s| s.battle.as_ref())
                .and_then(|b| usize::try_from(b.result_var).ok());
            let seed = (0..64)
                .map(|n| (0..n).fold(target, |s, _| rand_back(s)))
                .find(|&seed| {
                    let mut f = flow.map.field.clone();
                    let mut block = vec![0u8; 0x56B8];
                    hadron_assets::store_map_state(&mut block, &f, 0xC);
                    hadron_assets::restore_map_state(&block, &mut f);
                    if let Some(v) = result_var.and_then(|v| f.scene.vars.get_mut(v)) {
                        *v = if foe_one_hp { 1 } else { 2 };
                    }
                    f.rand = hadron_sim::Rand::from_seed(seed);
                    f.come_back(back.reads, 2);
                    f.rand.state() == target
                })
                .expect("graine du retour : générateur introuvable");
            if let Some(s) = flow.free_battle.as_mut() {
                s.reseeds.push_back(seed);
            }
        }
        let ours = playing(&flow);
        let same = match (ours, e.scene) {
            // Les tours du KO (phase 6 du jeu) : la fin a déjà commencé chez nous.
            (Scene::Ending, Scene::Fight) => true,
            (a, b) => a == b,
        };
        assert!(
            same,
            "tour {k}, image {} : le jeu joue {:?}, nous {ours:?} ; passages {transitions:?}",
            e.image, e.scene
        );
        if transitions.last().map(|t: &(Scene, i64)| t.0) != Some(e.scene) {
            transitions.push((e.scene, e.image));
        }
        // Les graines posées après les combats (le compteur de la console), dès que la séance
        // existe ; le premier combat part du générateur de la carte : celui du jeu.
        if !seeded && let Some(s) = flow.free_battle.as_mut() {
            // (Un film qui s'arrête avant le combat n'a pas de graine.)
            if let Some(&seed) = seeds.first() {
                assert_eq!(s.rand.state(), seed, "graine du premier combat : la carte");
            }
            s.reseeds.extend(reseeds.iter().copied());
            s.set_one_hp(hadron_sim::training::OneHp {
                ours: !foe_one_hp,
                foe: foe_one_hp,
            });
            seeded = true;
        }
        if let Some(p) = e.touch {
            flow.touching = p[6] == 1;
            flow.touch_at = (p[4] as i32, p[5] as i32);
        }
        let feed = match e.scene {
            Scene::Ready | Scene::Ending => e.reads,
            _ => match events.get(k + 1) {
                Some(n) if !matches!(n.scene, Scene::Ready | Scene::Ending) => n.reads,
                _ => 0,
            },
        };
        flow.tour(feed, e.frames);
        // `FB_POLYS` : nos listes de polygones des tours de combat, gardées pour la comparaison.
        if e.scene == Scene::Fight
            && std::env::var("FB_POLYS").is_ok()
            && let Some(list) = flow.free_battle.as_ref().and_then(|s| s.last_list.clone())
        {
            our_lists.push((e.image, list));
        }

        // Ce que le tour montre, et à partir de quelle capture (la règle de chaque scène, celle
        // de son juge) :
        // - carte : le dessin du tour, dès la deuxième image après le départ du tour suivant
        //   (`system_map_frames`) ;
        // - écran d'avant-combat : dès le départ du tour suivant (`ready_frames`), la 3D du tour
        //   d'avant, puis la sienne ;
        // - Garage : sa première image deux images après son échange 3D, sa seconde deux images
        //   après sa fin d'image (`npc_garage_frames`) ;
        // - scène de fin : voir plus bas ;
        // - combat : de même, mais la séance montre le dessin du tour d'avant (un tour de retard,
        //   comme l'entraînement).
        let next_image = events.get(k + 1).map_or(e.image + 2, |n| n.image);
        // Le dernier tour d'une scène (un chargement suit) : son dessin vient comme si le tour
        // suivant partait deux images après lui.
        let next_tour = match events.get(k + 1) {
            Some(n) if n.scene == e.scene => n.image,
            _ => e.image + 2,
        };
        // Les tours de chargement d'une séance du Garage (les trois premiers, comme
        // `npc_garage_frames`) ; un tour de l'écran d'avant-combat irrégulier, ou suivi d'un tour
        // irrégulier (`ready_frames`).
        let loading = |k: usize| {
            k < 3
                || events[k.saturating_sub(3)..k]
                    .iter()
                    .any(|p| p.scene != events[k].scene)
        };
        let irregular = match e.scene {
            Scene::Garage(_) => loading(k),
            Scene::Ready => {
                e.frames != 2
                    || events
                        .get(k + 1)
                        .is_some_and(|n| n.scene == e.scene && n.frames != 2)
            }
            _ => false,
        };
        let mut dates: Vec<(i64, bool, Scene)> = Vec::new();
        match e.scene {
            Scene::Map => {
                // L'annonce d'une pièce obtenue : son objet en 3D paraît une image avant la 2D.
                if flow.has_first_image() {
                    dates.push((next_tour + 1, true, e.scene));
                }
                dates.push((next_tour + 2, false, e.scene));
            }
            // (sa 3D à la seconde image : celle du tour.)
            Scene::Ready => {
                dates.push((next_tour, true, e.scene));
                dates.push((next_tour + 1, false, e.scene));
            }
            // (sa 3D dès son échange, d'ordinaire une image avant sa 2D : la première image.)
            Scene::Garage(_) => {
                let two_d = e.two_d.unwrap_or(next_tour);
                if let Some(d) = e.three_d.filter(|&d| d < two_d) {
                    dates.push((d + 2, true, e.scene));
                }
                dates.push((two_d + 2, false, e.scene));
            }
            // La scène de fin avance image par image : chacune de ses deux images se voit à
            // l'image qui suit.
            // Le premier tour après le chargement, celui du rattrapage (trois pas en trois
            // images, EXP-071 : relevés end_reward et end_lose), se voit deux images plus tôt ;
            // le blanc que nous avons tenu en tours s'arrête là.
            Scene::Ending => {
                let first = k
                    .checked_sub(1)
                    .is_some_and(|p| events[p].scene != Scene::Ending);
                let at = e.image + 1 - 2 * i64::from(first);
                if first {
                    shown.retain(|s| s.from < at);
                }
                dates.push((at, true, e.scene));
                dates.push((at + 1, false, e.scene));
            }
            Scene::Fight => {
                if let Some(p) = k.checked_sub(1).map(|p| &events[p])
                    && p.scene == Scene::Fight
                {
                    if let Some(d) = p.three_d {
                        dates.push((d + 2, true, e.scene));
                    }
                    if let Some(d) = p.two_d {
                        dates.push((d + 2, false, e.scene));
                    }
                }
            }
        }
        // Le dernier tour de combat avant la scène de fin montre aussi la propre image du tour du
        // verdict (la fin du fondu ; la seconde, au blanc), à ses propres dates (EXP-073).
        if e.scene == Scene::Fight
            && events.get(k + 1).is_some_and(|n| n.scene == Scene::Ending)
            && let Some(session) = flow.free_battle.as_ref()
        {
            for (d, first) in [(e.three_d, true), (e.two_d, false)] {
                if let (Some(d), Some(images)) = (d, session.exit_images(first)) {
                    insert(
                        &mut shown,
                        Shown {
                            from: d + 2,
                            scene: e.scene,
                            images,
                            irregular: false,
                        },
                    );
                }
            }
        }
        for (from, first, scene) in dates {
            // La première image d'un tour du Garage montre la 2D du tour d'avant : un tour de
            // chargement, s'il en était un.
            let irregular = irregular
                || (first && matches!(scene, Scene::Garage(_)) && k > 0 && loading(k - 1));
            if scene == Scene::Ending
                && ((5040..5110).contains(&from) || (7280..7345).contains(&from))
            {
                dbg_end.push((from, flow.screens_at(first).1));
            }
            let images = flow.screens_at(first);
            insert(
                &mut shown,
                Shown {
                    from,
                    scene,
                    images,
                    irregular,
                },
            );
        }
        // Les captures d'avant le départ du tour suivant : aucun dessin à venir ne les touche.
        while frame < next_image {
            let n = frame;
            frame += 1;
            let Some(at) = shown.iter().rposition(|s| s.from <= n) else {
                continue;
            };
            shown.drain(..at);
            let s = &shown[0];
            let path = repo_root().join(dir).join(format!("{n:05}.png"));
            let Ok(capture) = image::open(path) else {
                continue;
            };
            let capture = capture.to_rgba8().into_raw();
            let (top, bottom) = capture.split_at(256 * 192 * 4);
            let (t, b) = (differing(&s.images.0, top), differing(&s.images.1, bottom));
            let tally = tallies.entry(format!("{:?}", s.scene)).or_default();
            let named = if t + b == 0 {
                None
            } else if s.irregular {
                Some("tour de chargement ou irrégulier de la console")
            } else if s.scene == Scene::Ending
                && t == 0
                && b <= 1000
                && late_endings.iter().any(|&l| (l..=l + 60).contains(&n))
            {
                // Le curseur de TRY AGAIN? perd une image à un tour d'une seule image
                // (`Retry::late`, relevé 8) ; notre client, qui ne prend pas de retard, non.
                Some("scène de fin : le curseur après un tour d'une image de la console")
            } else {
                Some("")
            };
            if named.is_none() {
                tally.same += 1;
            } else if let Some(name) = named.filter(|n| !n.is_empty()) {
                *tally.named.entry(name).or_default() += 1;
            } else {
                tally.differ.push((n, t, b));
            }
            // `FB_DUMP=<dossier>;<image>,…` : notre image de ces captures, à côté de la capture.
            if let Ok(v) = std::env::var("FB_DUMP")
                && let Some((dir, list)) = v.split_once(';')
                && list.split(',').any(|x| x == n.to_string())
            {
                // Nous, le jeu, les écarts en rouge.
                let mut px = Vec::with_capacity(768 * 384 * 4);
                // Le cadre des écarts : (x, y) mini et maxi.
                let mut frame_box = (usize::MAX, usize::MAX, 0, 0);
                for y in 0..384 {
                    let ours = if y < 192 {
                        &s.images.0[y * 1024..y * 1024 + 1024]
                    } else {
                        &s.images.1[(y - 192) * 1024..(y - 192) * 1024 + 1024]
                    };
                    let game = &capture[y * 1024..y * 1024 + 1024];
                    px.extend_from_slice(ours);
                    px.extend_from_slice(game);
                    for (x, (a, b)) in ours.chunks(4).zip(game.chunks(4)).enumerate() {
                        px.extend_from_slice(if a[..3] == b[..3] {
                            &[0, 0, 0, 255]
                        } else {
                            frame_box = (
                                frame_box.0.min(x),
                                frame_box.1.min(y),
                                frame_box.2.max(x),
                                frame_box.3.max(y),
                            );
                            &[255, 0, 0, 255]
                        });
                    }
                }
                eprintln!("image {n} ({:?}) : écarts dans {frame_box:?}", s.scene);
                if let Ok(z) = std::env::var("FB_ZOOM") {
                    let v: Vec<usize> = z.split(',').map(|x| x.parse().expect("n")).collect();
                    let (x0, y0, w, h) = (v[0], v[1], v[2], v[3]);
                    let mut zp = Vec::new();
                    for y in 0..h * 4 {
                        for side in 0..2 {
                            for x in 0..w * 4 {
                                let (sx, sy) = (x0 + x / 4, y0 + y / 4);
                                let k = (sy * 256 + sx) * 4;
                                let src: &[u8] = if side == 1 {
                                    &capture
                                } else if sy < 192 {
                                    &s.images.0
                                } else {
                                    &s.images.1
                                };
                                let k = if side == 0 && sy >= 192 {
                                    k - 192 * 1024
                                } else {
                                    k
                                };
                                zp.extend_from_slice(&src[k..k + 4]);
                            }
                        }
                    }
                    image::RgbaImage::from_raw((w * 8) as u32, (h * 4) as u32, zp)
                        .expect("image")
                        .save(format!("{dir}/zoom_{n}.png"))
                        .expect("écriture");
                }
                image::RgbaImage::from_raw(768, 384, px)
                    .expect("image")
                    .save(format!("{dir}/fb_{n}.png"))
                    .expect("écriture");
            }
        }
    }
    for n in (5040..5100).chain(7290..7340) {
        let Ok(c) = image::open(repo_root().join(dir).join(format!("{n:05}.png"))) else {
            continue;
        };
        let c = c.to_rgba8().into_raw();
        let b = &c[256 * 192 * 4..];
        let m: Vec<i64> = dbg_end
            .iter()
            .filter(|(_, x)| differing(x, b) == 0)
            .map(|(f, _)| *f - n)
            .collect();
        eprintln!("DBG {n} : {m:?}");
    }
    // `FB_POLYS=<carnet>` : chaque liste relevée du jeu contre nos listes des tours voisins.
    if let Ok(path) = std::env::var("FB_POLYS") {
        let game = crate::polys::read_game(
            &std::fs::read_to_string(repo_root().join(path)).expect("carnet"),
        );
        for (&n, list) in &game {
            for (image, ours) in our_lists.iter().filter(|(i, _)| (n - 8..=n).contains(i)) {
                let r = crate::polys::compare(n, list, ours);
                eprintln!(
                    "POLYS {n} (tour {image}) : {} / {} identiques, {} à nous ; manquent {:?} ; en trop {:?}",
                    r.identical, r.game, r.ours, r.missing, r.extra
                );
                for (name, attr, g, o, same) in &r.blocks {
                    if same != g || o != g {
                        eprintln!("    {name} {attr:08X} : jeu {g}, nous {o}, identiques {same}");
                    }
                }
                for e in r.errors.iter().take(6) {
                    eprintln!("    {e}");
                }
            }
        }
    }
    eprintln!("passages : {transitions:?}");
    for (scene, tally) in &tallies {
        eprintln!(
            "{scene} : {} captures identiques, nommées {:?}, {} différentes ; morceaux (première, dernière, pixels) : {:?}",
            tally.same,
            tally.named,
            tally.differ.len(),
            runs(&tally.differ)
        );
    }
    // (Un film qui finit sur la carte : le client y est revenu.)
    if events.last().map(|e| e.scene) == Some(Scene::Map) {
        assert_eq!(flow.step, Step::Map, "retour sur la carte");
    }
    assert_eq!(transitions.len(), passages, "les passages du film");
    // décision : cliquet (2026-12-02) : les captures encore fausses, rangées par plages nommées
    // (les transferts du chargement de la console) ; une capture fausse hors de ces plages fait
    // échouer le juge. Les plages ne doivent que rétrécir.
    let unknown: Vec<(i64, usize, usize)> = tallies
        .values()
        .flat_map(|t| t.differ.iter().copied())
        .filter(|(n, ..)| !known.iter().any(|k| (k.0..=k.1).contains(n)))
        .collect();
    let same: usize = tallies.values().map(|t| t.same).sum();
    let named: usize = tallies.values().flat_map(|t| t.named.values()).sum();
    let known: usize = tallies.values().map(|t| t.differ.len()).sum::<usize>() - unknown.len();
    eprintln!(
        "{same} captures identiques, {named} aux écarts nommés, {known} dans les plages connues"
    );
    assert!(
        unknown.is_empty(),
        "captures fausses hors des plages connues (image, haut, bas) : {unknown:?}"
    );
}

/// Les plages de captures encore fausses (première, dernière, raison) : `[INCONNU]` tant
/// qu'aucune mesure ne l'explique.
const KNOWN: [(i64, i64, &str); 8] = [
    // La carte.
    (1289, 1289, "passage carte → page Enemy (chargement)"),
    (1335, 1335, "passage carte → page Enemy (chargement)"),
    // L'écran d'avant-combat et le Garage d'avant-combat.
    (1636, 1636, "passage écran → Garage (chargement)"),
    (2275, 2275, "passage écran → Garage (chargement)"),
    // Les combats.
    (
        3250,
        3258,
        "chargement d'entrée du combat (fondu décalé, EXP-068)",
    ),
    (
        5430,
        5439,
        "chargement d'entrée du combat (fondu décalé, EXP-068)",
    ),
    // Les premiers pas après le chargement : une image (exception notée dans
    // `Ending::screens`).
    (
        4829,
        4829,
        "les premiers pas après le chargement, une image plus tôt",
    ),
    (
        7062,
        7062,
        "les premiers pas après le chargement, une image plus tôt",
    ),
];

/// Les plages encore fausses du film de `girlb` propre (voir [`KNOWN`]).
const CLEAN_KNOWN: [(i64, i64, &str); 1] =
    [(1611, 1611, "passage carte → page Enemy (chargement)")];

/// Les plages encore fausses du film de la récompense de `girlb` (12.2 d : à réduire avec d3).
const REWARD_KNOWN: [(i64, i64, &str); 3] = [
    (1051, 1051, "passage carte → page Enemy (chargement)"),
    (
        2460,
        2460,
        "les premiers pas après le chargement (le rattrapage : trois pas en trois images, le tour 2459 → 2460 d'une seule image) : la 3D de 2460 et quelques pixels ; la luminosité juste (registres relevés) [INCONNU]",
    ),
    (
        2702,
        2703,
        "le dernier pas du fondu du grand mot relancé par le saut : le jeu tient BLDALPHA 0x011E jusqu'à 2702, nous passons au plein un pas plus tôt [INCONNU]",
    ),
];
