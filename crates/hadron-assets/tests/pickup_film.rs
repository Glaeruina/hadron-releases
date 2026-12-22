//! Les films « de ramassage » (intermède rattrapage L0, point 3,
//! `tools/bizhawk-lua/pickup_film.lua`) rejoués dans le client **sans souffleur** : aucun
//! point de visée n'est pris au jeu, l'adversaire est simulé (IA muette dans le jeu, manette
//! vide chez nous). À chaque pas, le client doit être le jeu :
//!
//! - l'adversaire (comme `react_film.rs`) : position, élan, réaction, PV, animation ;
//! - le centre de son corps (le point visé du pas suivant) ;
//! - notre Robo, et notre pistolet (en-tête, dix cases ; comme `shot_film.rs`) ;
//! - notre caméra (fiche de la ligne `C` du pas suivant).
//!
//! Chaque film vise des branches jamais parcourues : `vue` (la caisse cache l'adversaire :
//! sa ligne de vue `S₂ + 0`), `reprise` (B pendant la reprise et pendant un airdash), `mur`
//! (l'adversaire poussé contre le mur), `rear` (la limite à 45° du mode 5).
//!
//! Sans ROM ou sans relevé, le test l'annonce et s'arrête.

use hadron_sim::sound::{RoboSound, SoundRequest, StageSound};
use std::path::PathBuf;
use std::sync::Arc;

use hadron_assets::Venue;
use hadron_assets::{BattleSound, Loadout};
use hadron_assets::{
    CLEAN, gun_model_path, load_bomb_attack, load_bomb_params, load_charge_params, load_hit_radius,
    load_pod_attack, load_pod_params,
};
use hadron_assets::{OUR_BODY, OUR_BOMB, OUR_GUN, OUR_POD, body_sheet};
use hadron_assets::{load_body_poser, load_our_params, load_terrain};
use hadron_audio::game::{NitroCall, handles};
use hadron_audio::nitro::Handle;
use hadron_difftest::{Film, FoeStart};
use hadron_fx::Vec3;
use hadron_sim::bomb::Bomb;
use hadron_sim::camera::CameraView;
use hadron_sim::effects::RoboEffects;
use hadron_sim::gun::EffectBirth;
use hadron_sim::pod::Pod;
use hadron_sim::training::Fusion;

use crate::common::par_map;
use crate::gun_view::{GunView, view, view_of_line};

use crate::files::{repo_root, rom, rom_path, trace};

/// Ce qu'un film a parcouru.
#[derive(Debug, Default)]
struct Report {
    /// Pas comparés (adversaire, notre Robo, pistolet).
    steps: usize,
    /// Centres de l'adversaire comparés.
    centers: usize,
    /// Caméras comparées, dont en vue REAR.
    cameras: usize,
    rear: usize,
    /// Pas où le pistolet tire une salve.
    volleys: usize,
    /// Pas qui lisent B tout juste appuyé pendant la reprise (au sol, reprise restante > 0)
    /// ou pendant un airdash : le jeu l'y ignore.
    b_in_lag: usize,
    b_in_airdash: usize,
    /// Ligne de vue de l'adversaire (`S₂ + 0`) : pas notés, cachés, et accords avec la nôtre
    /// selon deux calages : la ligne `R` du même pas, ou celle du pas suivant.
    sight_noted: usize,
    sight_hidden: usize,
    sight_same_step: usize,
    sight_next_step: usize,
    /// L'ordre des Robos (`#;ordre` : `u16 [S + 0x1A]`, `u16 [S₂ + 0x1A]`).
    order: Option<(u16, u16)>,
    /// La plus petite abscisse de l'adversaire (x, en 1/4096).
    foe_min_x: i32,
    /// Coups déposés par le jeu dans une boîte aux lettres (lignes `H`, entrée d'`AddHit`).
    hits: usize,
    /// Les PV les plus bas de l'adversaire dans notre simulation.
    foe_min_hp: i32,
    /// Avec une bombe (EXP-028) : objets bombe comparés, pas de visée (`S + 4` = 2), pas de
    /// pivot pendant la visée (états 9 et 10), appels faits à la bombe.
    bombs: usize,
    aiming: usize,
    pivots: usize,
    /// Pas de visée en l'air (état 22).
    aiming_aloft: usize,
    /// Avec un pod (EXP-030) : objets pod comparés, entrées en geste (`S + 4` = 4 : 4 par
    /// geste, minuteur 3, 2, 1 puis 0), dont en l'air (état 24 : 3 par geste).
    pods: usize,
    podding: usize,
    podding_aloft: usize,
    /// Salves tirées alors que les 10 cases de balles étaient toutes occupées au pas d'avant
    /// (dans le jeu) : la plus vieille a été reprise.
    full_volleys: usize,
    /// L'attaque chargée (EXP-031) : pas comparés en sous-état 8, dont en phase 1 (la ruée).
    charging: usize,
    rushing: usize,
    /// La Fusion pure (EXP-032) : pas où la jauge et les multiplicateurs sont comparés, dont
    /// en fusion (état 3), et tours de scène joués.
    souls: usize,
    boosted: usize,
    /// Les caisses à la fin du film (EXP-036, relevé 20) : (numéro d'os, PV, mot `+0x00`).
    crates: Vec<(usize, i32, u32)>,
    /// Le carnet des effets (EXP-046, relevé `effects_probe.lua`) : carnets comparés (un par
    /// Robo et par pas), effets vivants comparés, `KABE_HIT` en cours comparés, et les
    /// naissances du relevé par appel (adresse de l'appel de `RoboEffectSpawn`).
    effect_books: usize,
    effect_nodes: usize,
    wall_hits: usize,
    births: std::collections::BTreeMap<String, usize>,
    /// Le carnet des sons (EXP-057, relevé `sound_probe.lua`) : demandes comparées.
    sounds: usize,
    /// Les départs de NitroSystem qui en suivent (palier 5, partie 5a), comparés aux lignes `S`.
    starts: usize,
}

/// Le nom d'une de nos poignées dans les relevés : `1:18` (Robo 1, case 18), `stage`.
fn case_label(handle: Handle) -> String {
    (0..2)
        .find_map(|r| {
            (0..31)
                .find(|&c| handles::robo(r, c) == handle)
                .map(|c| format!("{}:{c}", r + 1))
        })
        .unwrap_or_else(|| "stage".to_owned())
}

/// Un départ de NitroSystem relevé (ligne `S`) : la case (`1:18` pour le pupitre du Robo 1,
/// `stage` pour la table de l'arène), puis groupe, priorité, archive, rang.
type Start = (String, [i32; 4]);

/// Les cases du pupitre jamais branchées (`RoboSeTableCreate`) : le jeu y appuie sans que rien
/// ne parte ; la simulation ne les note pas (EXP-057, pas 2c), le relevé les écarte.
const UNBOUND_CASES: [u8; 3] = [11, 16, 25];

/// Le relevé des sons d'une scène (`traces/probe/sound/<scène>_sound.log`, lignes `R`), rangé
/// par pas : (Robo, case) dans l'ordre du jeu. Une demande va au dernier pas du film commencé
/// à son image ou avant (`frames`, l'image de la ligne `C` de chaque pas) : les tours de la
/// scène de la Fusion pure, joués entre deux pas, vont au pas qui les précède. Les images
/// d'entrée d'`UpdateRobo` ne suffisent pas : pendant le fondu qui ouvre la scène, les pas
/// n'en ont pas.
///
/// Rend aussi, rangés de même, les départs que NitroSystem a faits (lignes `S`).
fn sound_log(text: &str, frames: &[i64]) -> (Vec<Vec<SoundRequest>>, Vec<Vec<Start>>) {
    let mut steps = vec![Vec::new(); frames.len()];
    let mut starts = vec![Vec::new(); frames.len()];
    // Le pas d'une image : le dernier commencé à cette image ou avant, hors du film sinon.
    let step_of = |image: i64| {
        frames
            .iter()
            .rposition(|&m| m <= image)
            .filter(|&i| i + 1 < frames.len())
    };
    for line in text.lines() {
        let f: Vec<&str> = line.split(';').collect();
        let number = |s: &str| -> u8 { s.parse().expect("case") };
        if f[0] == "S"
            && let Some(i) = step_of(f[1].parse().expect("image"))
        {
            // La table de l'arène est notée par l'adresse de sa poignée.
            let case = if f[2].contains(':') { f[2] } else { "stage" };
            let n = |k: usize| -> i32 { f[k].parse().expect("argument") };
            // r1 groupe, r2 (banque, toujours −1), r3 priorité, archive, rang.
            starts[i].push((case.to_owned(), [n(3), n(5), n(6), n(7)]));
            continue;
        }
        let request = match f[0] {
            // Une case d'un pupitre (les cases jamais branchées ne sont pas notées).
            "R" if !UNBOUND_CASES.contains(&number(f[3])) => SoundRequest::Play {
                robo: match f[2] {
                    "1" => 0,
                    "2" => 1,
                    other => panic!("pupitre d'un objet inconnu : {other}"),
                },
                sound: RoboSound::from_case(number(f[3])).expect("case branchée"),
            },
            // La table de l'arène : un son, un arrêt.
            "A" => SoundRequest::Stage(StageSound::from_case(number(f[3])).expect("case")),
            "X" if f[2] == "StageSeStop" => SoundRequest::StageStop {
                sound: StageSound::from_case(number(f[4])).expect("case"),
                fade: f[5].parse().expect("fondu"),
            },
            _ => continue,
        };
        if let Some(i) = step_of(f[1].parse().expect("image")) {
            steps[i].push(request);
        }
    }
    (steps, starts)
}

/// Le relevé des effets d'une scène (`traces/probe/effects/<scène>_effects.log`), rangé par pas
/// du film : pour chaque Robo (0 = nous, 1 = l'adversaire), le carnet dessiné à ce pas et les
/// effets nés ensuite dans son pistolet.
struct EffectsLog {
    /// Le carnet après la mise à jour du pas (ligne `E`, ce qui est dessiné) : notre
    /// `Training::effects` à la fin du tour.
    drawn: [Vec<Option<RoboEffects>>; 2],
    /// Les effets nés ensuite dans le pistolet du même Robo (lignes `N` des appels 12 à 16,
    /// dans l'ordre) : notre `Training::fresh_effects` à la fin du tour.
    fresh: [Vec<Vec<EffectBirth>>; 2],
    /// Les naissances du relevé, par appel.
    births: std::collections::BTreeMap<String, usize>,
}

/// Les adresses des appels de `RoboEffectSpawn` dans `UpdateGun` (appels 12 à 16) : leurs
/// effets naissent après la mise à jour du pas de leur Robo (`docs/re/systems/effects.md` §2).
const GUN_CALLS: [&str; 5] = ["020FCA24", "020FCAEC", "020FD024", "020FD414", "020FD950"];

/// Les appels attendus dans une partie à une console (7, 8, 10, 11, 12 à 16, 17) ; les appels 1
/// à 6 rejouent un Robo distant (jeu sans fil `[HYPOTHÈSE, hors d'atteinte : le jeu sans fil est hors du projet]`).
const LOCAL_CALLS: [&str; 10] = [
    "020F7A94", "020F7AC8", "020F9124", "020FC098", "020FCA24", "020FCAEC", "020FD024", "020FD414",
    "020FD950", "02101A1C",
];

impl EffectsLog {
    /// Lit le relevé `text` ; `images[k][i]` = l'image de l'entrée de l'`UpdateRobo` du Robo
    /// `k` au pas `i` du film (lignes `X` et `R;…;2`), pour caler les lignes du relevé sur les
    /// pas : deux pas peuvent porter la même image, on avance donc dans l'ordre.
    fn parse(text: &str, images: &[Vec<Option<i64>>; 2]) -> Self {
        use hadron_sim::effects::{Effect, EffectKind, WallHit};
        let n = images[0].len();
        let mut drawn: [Vec<Option<RoboEffects>>; 2] = [vec![None; n], vec![None; n]];
        let mut fresh: [Vec<Vec<EffectBirth>>; 2] = [vec![Vec::new(); n], vec![Vec::new(); n]];
        let mut births = std::collections::BTreeMap::new();
        // Le dernier pas calé de chaque Robo (ses naissances du pistolet y vont), et d'où
        // reprendre la recherche.
        let mut last: [Option<usize>; 2] = [None, None];
        let mut cursor = [0usize; 2];
        let vec3 = |s: &str| {
            let w: Vec<i32> = s.split(',').map(|v| v.parse().expect("nombre")).collect();
            Vec3::from_raw([w[0], w[1], w[2]])
        };
        for line in text.lines() {
            let f: Vec<&str> = line.split(';').collect();
            let robo = |field: &str| match field {
                "1" => 0,
                "2" => 1,
                other => panic!("effets d'un objet inconnu : {other}"),
            };
            match f[0] {
                "E" => {
                    let k = robo(f[2]);
                    let image: i64 = f[1].parse().expect("image");
                    let Some(i) = (cursor[k]..n).find(|&i| images[k][i] == Some(image)) else {
                        // Hors du film (après son dernier pas) : rien à comparer.
                        continue;
                    };
                    cursor[k] = i + 1;
                    last[k] = Some(i);
                    // Les nœuds, de la tête à la queue, puis la case KABE_HIT (dernier champ).
                    let count: usize = f[4].parse().expect("nombre de nœuds");
                    let list = f[7..7 + count]
                        .iter()
                        .map(|node| {
                            let w: Vec<i32> =
                                node.split(',').map(|v| v.parse().expect("champ")).collect();
                            Effect {
                                kind: EffectKind::from_raw(w[1] as u32).expect("genre"),
                                life: w[2] as i16,
                                frame: hadron_fx::Fx32::from_raw(w[3]),
                                scale: hadron_fx::Fx32::from_raw(w[4]),
                                position: Vec3::from_raw([w[5], w[6], w[7]]),
                            }
                        })
                        .collect();
                    let w: Vec<i32> = f[7 + count]
                        .split(',')
                        .map(|v| v.parse().expect("champ"))
                        .collect();
                    // L'échelle de la case vaut 8,0 dès la première naissance (0 avant).
                    assert!(
                        w[2] == 0 || w[2] == WallHit::SCALE.raw(),
                        "échelle de KABE_HIT {}",
                        w[2]
                    );
                    let wall = WallHit {
                        life: w[0] as i16,
                        frame: hadron_fx::Fx32::from_raw(w[1]),
                        position: Vec3::from_raw([w[3], w[4], w[5]]),
                        direction: Vec3::from_raw([w[6], w[7], w[8]]),
                    };
                    drawn[k][i] = Some(RoboEffects { list, wall });
                }
                "N" => {
                    let k = robo(f[2]);
                    assert!(
                        LOCAL_CALLS.contains(&f[3]),
                        "naissance par l'appel {} (Robo distant ?)",
                        f[3]
                    );
                    *births.entry(f[3].to_owned()).or_insert(0) += 1;
                    if !GUN_CALLS.contains(&f[3]) {
                        continue;
                    }
                    // Une naissance du pistolet : au pas calé de son Robo (qu'elle réussisse ou
                    // non : la réserve est vérifiée quand elle entre dans le carnet).
                    let i = last[k].expect("naissance du pistolet avant le premier pas");
                    let kind = EffectKind::from_raw(f[4].parse().expect("genre")).expect("genre");
                    fresh[k][i].push(EffectBirth {
                        kind,
                        position: vec3(f[6]),
                    });
                }
                "Ex" => panic!("dessin des effets sans mise à jour (tours impairs du KO)"),
                _ => {}
            }
        }
        Self {
            drawn,
            fresh,
            births,
        }
    }
}

/// Ce qu'une scène ajoute au rejeu : le relevé des effets à comparer, le pistolet de
/// l'adversaire (fiche) quand il tire par sa manette.
#[derive(Default)]
struct Extra<'a> {
    effects: Option<&'a str>,
    foe_gun: Option<&'a str>,
}

/// Rejoue `traces/pickup_<name>.log`, notre Robo armé du Basic Gun.
fn replay(name: &str) -> Option<Report> {
    replay_armed(name, OUR_GUN)
}

/// Rejoue `traces/pickup_<name>.log`, notre Robo armé du pistolet `gun`.
fn replay_armed(name: &str, gun: &str) -> Option<Report> {
    replay_with(name, gun, None, None)
}

/// Rejoue `traces/pickup_<name>.log`, notre Robo armé du pistolet `gun` (nom de fichier de sa
/// fiche, EXP-026) : ses réglages de tir, et le bout du canon de son modèle ; et de la bombe
/// `bomb` s'il y en a une (EXP-028 : son point de départ pris au film, lignes `J`), et du pod
/// `pod` s'il y en a un (EXP-030 : lignes `U` et `u`).
fn replay_with(name: &str, gun: &str, bomb: Option<&str>, pod: Option<&str>) -> Option<Report> {
    replay_body(name, OUR_BODY, gun, bomb, pod, false)
}

/// Comme [`replay_with`], notre Robo au corps `body` (EXP-031 : `equip_body.lua`, champ `body`
/// des scènes) : ses réglages, sa pose, sa bulle, son attaque chargée.
fn replay_body(
    name: &str,
    body: &str,
    gun: &str,
    bomb: Option<&str>,
    pod: Option<&str>,
    fusion: bool,
) -> Option<Report> {
    let loadout = Loadout {
        gun: gun.to_owned(),
        bomb: bomb.unwrap_or(OUR_BOMB).to_owned(),
        pod: pod.unwrap_or(OUR_POD).to_owned(),
        ..Loadout::new(body)
    };
    let path = format!("traces/pickup_{name}.log");
    replay_scene(&path, name, &loadout, bomb.is_some(), pod.is_some(), fusion)
}

/// Rejoue le film `path` (relatif à la racine du dépôt), notre Robo équipé de `loadout` (ses
/// jambes comprises : EXP-037) ; avec `bomb` et `pod`, notre bombe et notre pod sont simulés et
/// comparés à chaque pas (sinon, seulement notre Robo, notre pistolet et l'adversaire).
fn replay_scene(
    path: &str,
    name: &str,
    loadout: &Loadout,
    bomb: bool,
    pod: bool,
    fusion: bool,
) -> Option<Report> {
    replay_scene_with(path, name, loadout, bomb, pod, fusion, &Extra::default())
}

/// [`replay_scene`], avec ce qu'ajoute `extra` : le carnet des effets des deux Robos comparé à
/// chaque pas au relevé `extra.effects` (EXP-046) ; l'adversaire armé du pistolet
/// `extra.foe_gun`, qui tire quand sa manette du film appuie sur B.
fn replay_scene_with(
    path: &str,
    name: &str,
    loadout: &Loadout,
    bomb: bool,
    pod: bool,
    fusion: bool,
    extra: &Extra<'_>,
) -> Option<Report> {
    let root = repo_root();
    let rom = rom()?;
    let Ok(text) = std::fs::read_to_string(root.join(path)) else {
        eprintln!("{path} absent : test ignoré.");
        return None;
    };
    let body = loadout.body.as_str();
    // Tout l'équipement d'un coup : déplacements selon les jambes, pistolet, bombe, pod.
    let params = load_our_params(rom, &Venue::garage(), loadout).expect("réglages");
    let gun_model = gun_model_path(rom, &loadout.gun).expect("modèle du pistolet");
    let poser = load_body_poser(rom, body, &gun_model).expect("pose");
    let mut film = Film::parse(&text).expect("film lisible");
    let game_aims: Vec<_> = film.steps.iter().map(|s| s.aim).collect();
    // Sans souffleur : les points de visée du jeu effacés.
    for step in &mut film.steps {
        step.aim = None;
        step.bomb_start = None;
    }
    let mut foe = film
        .foe(params.foe.clone())
        .expect("film à adversaire simulé");
    // L'adversaire armé (EXP-046, scène `surcharge`) : le pistolet de la fiche, porté par son
    // corps ; il tire quand sa manette du film appuie sur B (lignes `k`).
    if let Some(gun) = extra.foe_gun {
        let venue = Venue::garage();
        foe.params.gun = hadron_assets::load_gun_params(
            rom,
            &hadron_assets::gun_sheet(gun),
            &body_sheet(&venue.foe_body),
        )
        .expect("pistolet de l'adversaire");
        // Le bout de son canon : celui du modèle de la fiche (`LGU_DUMMY` pour `gun999`), pas
        // le `LGU_BASIC` que le client lui dessine.
        let model = gun_model_path(rom, gun).expect("modèle du pistolet de l'adversaire");
        foe.params.poser =
            Arc::new(load_body_poser(rom, &venue.foe_body, &model).expect("pose de l'adversaire"));
        foe = foe.posed();
        foe.gun = Some(hadron_sim::gun::Gun::default());
    }

    // Par pas du film (ouvert par la ligne `C` de notre caméra, à partir du mode 4) : l'entrée
    // de l'`UpdateRobo` de l'adversaire (`R`), sa ligne de vue (`S₂ + 0`, 1ᵉʳ champ de `R`),
    // la sortie de notre pistolet (`O`).
    let n = film.steps.len();
    let mut entries: Vec<Option<FoeStart>> = vec![None; n];
    let mut foe_sight: Vec<Option<bool>> = vec![None; n];
    let mut outputs: Vec<Option<GunView>> = vec![None; n];
    // Notre Robo à l'entrée de son `UpdateRobo` (`X`) et notre bombe à la sortie
    // d'`UpdateBomb` (`j`).
    let mut ours_in: Vec<Option<Vec<i32>>> = vec![None; n];
    // L'attaque chargée à l'entrée de notre `UpdateRobo` (`G`, EXP-031) : phase, « a déjà
    // touché », `S + 9`, pas d'arrêt, direction.
    let mut charges_in: Vec<Option<Vec<i32>>> = vec![None; n];
    // La jauge de la Fusion pure et les multiplicateurs à l'entrée de notre `UpdateRobo`
    // (`V`, EXP-032) : les 15 mots de `S + 0x2C8`, puis les 5 de `S + 0xAA0`.
    let mut souls_in: Vec<Option<Vec<i32>>> = vec![None; n];
    let mut bombs_out: Vec<Option<Bomb>> = vec![None; n];
    let mut first_bomb: Option<Bomb> = None;
    // L'image de l'entrée de l'`UpdateRobo` de chaque Robo à chaque pas (`X`, `R;…;2`) : de
    // quoi caler le relevé des effets (EXP-046).
    let mut images: [Vec<Option<i64>>; 2] = [vec![None; n], vec![None; n]];
    // Notre pod à la sortie d'`UpdatePod` (`u`), et au début du film (`U`).
    let mut pods_out: Vec<Option<Pod>> = vec![None; n];
    let mut first_pod: Option<Pod> = None;
    let mut report = Report {
        foe_min_x: i32::MAX,
        foe_min_hp: i32::MAX,
        ..Report::default()
    };
    let mut our_cam: Option<String> = None;
    let mut step: Option<usize> = None;
    for line in text.lines() {
        let f: Vec<&str> = line.split(';').collect();
        match f[0] {
            "#" if f.get(1) == Some(&"ordre") => {
                report.order = Some((f[2].parse().expect("u16"), f[3].parse().expect("u16")));
            }
            "C" if f.len() >= 52 => {
                // Notre caméra : la même règle que le lecteur de films (`film::our_camera`).
                let cam = our_cam.get_or_insert_with(|| {
                    hadron_difftest::our_camera(&text)
                        .unwrap_or(f[2])
                        .to_string()
                });
                if f[2] != cam.as_str() {
                    continue;
                }
                match step {
                    Some(i) => step = Some(i + 1),
                    None if f[3] == "4" => step = Some(0),
                    None => {}
                }
            }
            "R" if f.get(2) == Some(&"2") => {
                if let Some(i) = step.filter(|&i| i < n) {
                    entries[i] = FoeStart::parse(&f[3..]);
                    foe_sight[i] = Some(f[3] != "0");
                    images[1][i] = f[1].parse().ok();
                }
            }
            "O" => {
                if let Some(i) = step.filter(|&i| i < n) {
                    outputs[i] = Some(view_of_line(&f));
                }
            }
            "H" => report.hits += 1,
            "X" => {
                if let Some(i) = step.filter(|&i| i < n) {
                    ours_in[i] = Some(f[1..].iter().map(|v| v.parse().expect("nombre")).collect());
                    images[0][i] = f[1].parse().ok();
                }
            }
            "V" => {
                if let Some(i) = step.filter(|&i| i < n) {
                    souls_in[i] = Some(f[2..].iter().map(|v| v.parse().expect("nombre")).collect());
                }
            }
            "G" => {
                if let Some(i) = step.filter(|&i| i < n) {
                    charges_in[i] =
                        Some(f[2..9].iter().map(|v| v.parse().expect("nombre")).collect());
                }
            }
            "j" | "J" => {
                let bytes: Vec<u8> = f[2..]
                    .iter()
                    .flat_map(|v| (v.parse::<i64>().expect("mot") as i32).to_le_bytes())
                    .collect();
                let object = Bomb::from_memory(&bytes);
                match (f[0], step.filter(|&i| i < n)) {
                    ("j", Some(i)) => bombs_out[i] = Some(object),
                    ("J", Some(0)) => first_bomb = Some(object),
                    _ => {}
                }
            }
            "u" | "U" => {
                let bytes: Vec<u8> = f[2..]
                    .iter()
                    .flat_map(|v| (v.parse::<i64>().expect("mot") as i32).to_le_bytes())
                    .collect();
                let object = Pod::from_memory(&bytes);
                match (f[0], step.filter(|&i| i < n)) {
                    ("u", Some(i)) => pods_out[i] = Some(object),
                    ("U", Some(0)) => first_pod = Some(object),
                    _ => {}
                }
            }
            _ => {}
        }
    }

    // Le relevé des effets, calé sur les pas (EXP-046).
    let effects_log = match extra.effects {
        Some(path) => {
            let Ok(text) = std::fs::read_to_string(root.join(path)) else {
                eprintln!("{path} absent : test ignoré.");
                return None;
            };
            let log = EffectsLog::parse(&text, &images);
            report.births = log.births.clone();
            Some(log)
        }
        None => None,
    };

    // Le relevé des sons, calé sur les pas (EXP-057), s'il existe pour cette scène.
    let sounds_log =
        std::fs::read_to_string(root.join(format!("traces/probe/sound/{name}_sound.log")))
            .ok()
            .map(|text| {
                let frames: Vec<i64> = film.steps.iter().map(|s| i64::from(s.frame)).collect();
                sound_log(&text, &frames)
            });
    // Le son du combat (palier 5, partie 5a) : les pupitres branchés par les noms des fiches ;
    // l'adversaire du garage porte ses pièces factices, ou le pistolet de la scène.
    let mut foe_loadout = Venue::garage().foe_loadout();
    if let Some(gun) = extra.foe_gun {
        foe_loadout.gun = gun.to_owned();
    }
    let mut battle = sounds_log.as_ref().map(|_| {
        BattleSound::new(rom, [loadout, &foe_loadout], "stage018").expect("son du combat")
    });
    // Ses points (pas 5b) : la chaîne entière tourne, sans erreur, sur toute la scène.
    let (mut points, mut turns) = (Vec::new(), 0u64);

    let mut t = film
        .start(params.mover)
        .with_effect_lengths(params.effect_lengths)
        .with_gun(params.gun, params.duel)
        .with_terrain(Arc::new(
            load_terrain(rom, &Venue::garage(), body).expect("arène"),
        ))
        .with_poser(Arc::new(poser))
        .with_simulated(foe)
        // Notre Robo touchable, comme dans le jeu : une explosion de notre bombe ou de notre pod
        // teste aussi son lanceur (`0x020EA714`, bit 1 de `[boule + 2]`) et peut le toucher
        // `[CRA][CONFIRMÉ EXP-037]` (balayage : `bomb043`, `bomb050`, `pod035`, `pod053` ; un
        // `AddHit` sur `S + 0x374`). Sans réglages de réaction, ce coup tombait dans une boîte
        // jetée.
        .with_hits(params.react)
        // Les hauteurs visées : celle de notre corps (la caméra la suit), celle de l'adversaire.
        .with_heights(params.heights.0, params.heights.1)
        // L'attaque chargée de notre corps (EXP-031) : toujours là, comme dans le jeu.
        .with_charge(load_charge_params(rom, &body_sheet(body), CLEAN).expect("attaque"))
        // Et celle en l'air, pour les corps à `body + 0x1FA` = 2 (`UG_05`, EXP-037).
        .with_air_charge(
            hadron_assets::load_air_charge_params(rom, &body_sheet(body), CLEAN)
                .expect("attaque en l'air"),
        );
    // La Fusion pure (EXP-032) : jauge forcée pleine et autorisée avant le film, saleté
    // coupée dans l'arène de test (`[S + 0x32C]` = 0).
    if fusion {
        t = t.with_fusion(Fusion {
            dirt: None,
            ..params.fusion
        });
    }
    if bomb {
        let bomb = &loadout.bomb;
        let sheet = body_sheet(body);
        t = t.with_bomb(
            load_bomb_params(rom, &format!("perform/bomb/{bomb}.bin")).expect("bombe"),
            load_bomb_attack(rom, &sheet, CLEAN).expect("attaque"),
            load_hit_radius(rom, &sheet).expect("rayon"),
        );
        // La bombe du jeu au début du film (son horloge compte depuis le début du combat).
        if let (Some(arm), Some(start)) = (
            t.armament.as_mut().and_then(|a| a.bomb.as_mut()),
            first_bomb.clone(),
        ) {
            arm.bomb = start;
        }
    }
    if pod {
        let pod = &loadout.pod;
        let sheet = body_sheet(body);
        t = t.with_pod(
            load_pod_params(rom, &format!("perform/pod/{pod}.bin")).expect("pod"),
            load_pod_attack(rom, &sheet, CLEAN).expect("attaque"),
            load_hit_radius(rom, &sheet).expect("rayon"),
        );
        // Le pod du jeu au début du film.
        if let (Some(arm), Some(start)) = (
            t.armament.as_mut().and_then(|a| a.pod.as_mut()),
            first_pod.clone(),
        ) {
            arm.pod = start;
        }
    }

    for i in 0..n - 1 {
        // La manette que ce pas va lire, et ce que fait notre Robo à son début.
        if t.pad.pressed.contains(hadron_sim::Buttons::B) {
            let v = &t.mover.vertical;
            report.b_in_lag += usize::from(!v.airborne && v.landing_lag > 0);
            report.b_in_airdash += usize::from(t.mover.airdash.is_some());
        }
        // Le pas, puis les tours de scène qui le suivent : leurs sons s'additionnent (chaque
        // tour vide `Training::sounds`). Ces scènes n'ont pas de KO (tours sans pas du film).
        let mut heard = Vec::new();
        // Chaque tour passe aussi son carnet au son du combat.
        while !film.play_tick_observed(i, &mut t, |t, _| {
            heard.extend_from_slice(&t.sounds);
            if let Some(battle) = battle.as_mut() {
                battle.turn(&t.sounds, &mut points).expect("son du tour");
                turns += 1;
            }
        }) {}
        let at = format!("{name}, pas {} du film", i + 1);
        // Les sons demandés pendant le pas, par les deux Robos, dans l'ordre du jeu (EXP-057).
        if let (Some((log, starts)), Some(battle)) = (&sounds_log, battle.as_mut()) {
            let image = images[0][i].unwrap_or_default();
            assert_eq!(heard, log[i], "{at} (image {image}) : sons demandés");
            report.sounds += heard.len();
            // Les départs de NitroSystem : la case, et ce que les fiches y ont branché.
            let ours: Vec<Start> = battle
                .game
                .take_calls()
                .into_iter()
                .filter_map(|call| match call {
                    NitroCall::StartArchived {
                        handle,
                        group,
                        priority,
                        arc,
                        index,
                    } => Some((case_label(handle), [group, priority, arc, index])),
                    _ => None,
                })
                .collect();
            assert_eq!(
                ours, starts[i],
                "{at} (image {image}) : départs de NitroSystem"
            );
            report.starts += ours.len();
        }
        // Le carnet des effets des deux Robos à la fin du pas (EXP-046) : liste (genre, durée,
        // image, échelle, place, du plus récent au plus ancien) et case `KABE_HIT`.
        if let Some(log) = &effects_log {
            for (k, who) in ["notre Robo", "l'adversaire"].iter().enumerate() {
                if let Some(game) = &log.drawn[k][i] {
                    let image = images[k][i].unwrap_or_default();
                    assert_eq!(
                        t.effects[k].list, game.list,
                        "{at} (image {image}) : effets de {who}"
                    );
                    assert_eq!(
                        t.effects[k].wall, game.wall,
                        "{at} (image {image}) : KABE_HIT de {who}"
                    );
                    assert_eq!(
                        t.fresh_effects[k], log.fresh[k][i],
                        "{at} (image {image}) : effets nés dans le pistolet de {who}"
                    );
                    report.effect_books += 1;
                    report.effect_nodes += game.list.len();
                    report.wall_hits += usize::from(game.wall.life > 0);
                }
            }
        }
        // Notre Robo et notre pistolet.
        assert_eq!(
            t.ours().raw(),
            film.game_ours[i + 1].raw(),
            "{at} : notre Robo"
        );
        // Sa vitesse au sol (`S + 0x68`, 13ᵉ champ de la ligne `X` du pas suivant ; EXP-037).
        if let Some(x) = &ours_in[i + 1] {
            assert_eq!(
                t.mover.walker.speed.raw(),
                x[12],
                "{at} : notre vitesse au sol"
            );
        }
        let gun = &t.armament.as_ref().expect("armé").gun;
        if let Some(game_gun) = &outputs[i] {
            assert_eq!(view(gun), *game_gun, "{at} : notre pistolet");
            if gun.recoil != hadron_fx::Vec3::ZERO {
                report.volleys += 1;
                let full = |v: &GunView| v.6.iter().all(|case| case.0 != 0);
                if i > 0 && outputs[i - 1].as_ref().is_some_and(full) {
                    report.full_volleys += 1;
                }
            }
        }
        // Notre Robo côté visée (entrée de son `UpdateRobo` du pas suivant : `S + 4`,
        // `S + 0x24`, état, horloge, regard, pivot, orientation), puis notre bombe (sortie
        // d'`UpdateBomb` de ce pas). La cause avant l'effet (EXP-037) : la pose du Robo donne
        // le point de départ de la bombe (case 30), même au repos ; comparer d'abord la bombe
        // signalait l'effet au lieu de la cause.
        if bomb {
            let arm = t
                .armament
                .as_ref()
                .and_then(|a| a.bomb.as_ref())
                .expect("bombe");
            if let Some(x) = &ours_in[i + 1] {
                let a = &t.animator;
                let sub = if t.mover.bombing.is_some() { 2 } else { x[16] };
                let ours = (
                    sub,
                    i32::from(t.mover.countdown()),
                    a.state,
                    a.clock,
                    a.look.raw(),
                    i32::from(a.turn),
                    a.rotation,
                );
                let game = (
                    x[16],
                    x[15],
                    x[14],
                    x[18],
                    [x[19], x[20], x[21]],
                    x[22],
                    std::array::from_fn(|k| x[24 + k]),
                );
                assert_eq!(
                    ours, game,
                    "{at} : notre Robo ((S+4, S+0x24, état, horloge, regard, pivot, orientation))"
                );
                report.aiming += usize::from(x[16] == 2);
                report.pivots += usize::from(x[14] == 9 || x[14] == 10);
                report.aiming_aloft += usize::from(x[16] == 2 && x[14] == 22);
            }
            if let Some(game) = &bombs_out[i] {
                assert_eq!(&arm.bomb, game, "{at} : notre bombe");
                report.bombs += 1;
            }
        }
        // Notre pod (sortie d'`UpdatePod` de ce pas : la charge et la croix gardée, écrites par
        // le Robo, comprises) et notre Robo côté geste (entrée de son `UpdateRobo` du pas
        // suivant : `S + 4`, `S + 0x24`, état, horloge, regard, pivot, orientation).
        if pod {
            let arm = t
                .armament
                .as_ref()
                .and_then(|a| a.pod.as_ref())
                .expect("pod");
            if let Some(game) = &pods_out[i] {
                assert_eq!(&arm.pod, game, "{at} : notre pod");
                report.pods += 1;
            }
            if let Some(x) = &ours_in[i + 1] {
                let a = &t.animator;
                let sub = if t.mover.podding.is_some() {
                    4
                } else if x[16] == 4 {
                    0
                } else {
                    x[16]
                };
                let ours = (
                    sub,
                    i32::from(t.mover.countdown()),
                    a.state,
                    a.clock,
                    a.look.raw(),
                    i32::from(a.turn),
                    a.rotation,
                );
                let game = (
                    x[16],
                    x[15],
                    x[14],
                    x[18],
                    [x[19], x[20], x[21]],
                    x[22],
                    std::array::from_fn(|k| x[24 + k]),
                );
                assert_eq!(
                    ours, game,
                    "{at} : notre Robo ((S+4, S+0x24, état, horloge, regard, pivot, orientation))"
                );
                report.podding += usize::from(x[16] == 4);
                report.podding_aloft += usize::from(x[16] == 4 && x[14] == 24);
            }
        }
        // Notre attaque chargée (EXP-031) : notre Robo à l'entrée de son `UpdateRobo` du pas
        // suivant, pendant l'attaque et au pas qui la suit (sous-état, `S + 0x24`, état,
        // horloge, regard, pivot, orientation ; phase, « a déjà touché », arrêt, direction).
        if let (Some(x), Some(g)) = (&ours_in[i + 1], &charges_in[i + 1])
            && (x[16] == 8
                || t.mover.charging.is_some()
                || ours_in[i].as_ref().is_some_and(|p| p[16] == 8))
        {
            let a = &t.animator;
            let sub = if t.mover.charging.is_some() {
                8
            } else if x[16] == 8 {
                0
            } else {
                x[16]
            };
            let ours = (
                sub,
                i32::from(t.mover.countdown()),
                a.state,
                a.clock,
                a.look.raw(),
                i32::from(a.turn),
                a.rotation,
            );
            let game = (
                x[16],
                x[15],
                x[14],
                x[18],
                [x[19], x[20], x[21]],
                x[22],
                std::array::from_fn(|k| x[24 + k]),
            );
            assert_eq!(
                ours, game,
                "{at} : notre Robo ((S+4, S+0x24, état, horloge, regard, pivot, orientation))"
            );
            if let Some(c) = &t.mover.charging {
                let ours = (
                    i32::from(c.phase),
                    i32::from(c.struck),
                    i32::from(c.stop),
                    c.heading.raw(),
                );
                let game = (g[0], g[1], g[3], [g[4], g[5], g[6]]);
                assert_eq!(
                    ours, game,
                    "{at} : notre attaque ((phase, a touché, arrêt, direction))"
                );
                report.charging += 1;
                report.rushing += usize::from(c.phase == 1);
            }
        }
        // La Fusion pure (EXP-032) : la jauge et les multiplicateurs, puis notre animation
        // (rendue telle quelle après la scène), à l'entrée de notre `UpdateRobo` suivant.
        if let (true, Some(v), Some(x)) = (fusion, &souls_in[i + 1], &ours_in[i + 1]) {
            let f = t.fusion.expect("fusion");
            let s = f.soul;
            let ours = (
                i32::from(s.paused),
                i32::from(s.automatic),
                s.state.raw(),
                s.gauge,
                i32::from(s.mode),
                s.max,
                s.scene_turn,
                i32::from(s.allowed),
                s.after,
            );
            let game = (v[0], v[1], v[2], v[3], v[4], v[5], v[6], v[8], v[9]);
            assert_eq!(ours, game, "{at} : notre jauge");
            let armament = t.armament.as_ref().expect("armé");
            let charge = armament.charge.expect("attaque chargée");
            assert_eq!(
                (armament.duel.attack, i32::from(charge.damage)),
                (v[15], v[18]),
                "{at} : nos multiplicateurs (pistolet, attaque chargée)"
            );
            let a = &t.animator;
            let ours = (
                a.state,
                a.clock,
                a.look.raw(),
                i32::from(a.turn),
                a.rotation,
            );
            let game = (
                x[14],
                x[18],
                [x[19], x[20], x[21]],
                x[22],
                std::array::from_fn(|k| x[24 + k]),
            );
            assert_eq!(
                ours, game,
                "{at} : notre animation (état, horloge, regard, pivot, orientation)"
            );
            report.souls += 1;
            report.boosted += usize::from(v[2] == 3);
        }
        // Notre caméra.
        assert_eq!(t.camera, film.steps[i + 1].camera, "{at} : notre caméra");
        report.cameras += 1;
        if t.camera.view == CameraView::Rear {
            report.rear += 1;
        }
        // L'adversaire.
        let foe = t.foe.as_ref().expect("adversaire");
        if let Some(game) = entries[i + 1] {
            let shown = |m: &hadron_sim::walk::Mover| {
                let w = &m.walker;
                let (state, total) = m.reaction.map_or((0, m.vertical.landing_total), |r| {
                    (r.state(), r.timer().total)
                });
                (
                    w.position.raw(),
                    w.velocity.raw(),
                    w.flag,
                    state,
                    m.countdown(),
                    total,
                )
            };
            let health = |h: &hadron_sim::react::Health| (h.hp, h.wear, h.guard, h.from_front);
            let anim = |a: &hadron_sim::animation::Animator| {
                (a.state, a.clock, a.playing, a.look.raw(), a.rotation)
            };
            assert_eq!(
                (shown(&foe.mover), health(&foe.health)),
                (shown(&game.mover), health(&game.health)),
                "{at} : adversaire ((position, élan, drapeau, état, S+0x24, S+0x22), \
                 (PV, usure, invulnérabilité, de face))"
            );
            assert_eq!(
                anim(&foe.animator),
                anim(&game.animator),
                "{at} : animation de l'adversaire"
            );
            report.steps += 1;
        }
        report.foe_min_x = report.foe_min_x.min(foe.mover.walker.position.x.raw());
        report.foe_min_hp = report.foe_min_hp.min(foe.health.hp);
        if let Some(game_aim) = game_aims[i + 1] {
            assert_eq!(
                foe.center().map(|c| c.raw()),
                Some(game_aim.target.raw()),
                "{at} : centre de l'adversaire"
            );
            report.centers += 1;
        }
        // Sa ligne de vue : notée à l'entrée de son `UpdateRobo`, après le nôtre.
        if let Some(theirs) = foe_sight[i] {
            report.sight_noted += 1;
            report.sight_hidden += usize::from(!theirs);
            report.sight_same_step += usize::from(theirs == t.sees);
        }
        if let Some(theirs) = foe_sight[i + 1] {
            report.sight_next_step += usize::from(theirs == t.sees);
        }
    }
    if let Some(terrain) = &t.terrain {
        report.crates = terrain
            .world
            .objects
            .iter()
            .filter(|o| o.is_wbox())
            .map(|o| (o.bone, o.hp, o.shown))
            .collect();
    }
    eprintln!("{name} : {report:?}");
    // Le son de la scène : un point tous les 1 024 cycles, et pas du silence dès qu'un son
    // est parti.
    if battle.is_some() {
        let cycles = turns * 2 * hadron_audio::clock::FRAME_CYCLES;
        assert_eq!(points.len() as u64, cycles / 1024, "{name} : points du son");
        if report.starts > 0 {
            assert!(
                points.iter().any(|p| *p != points[0]),
                "{name} : son muet malgré {} départs",
                report.starts
            );
        }
    }
    Some(report)
}

/// Les scènes du relevé des effets (EXP-046, `effects_probe.lua`) : (nom, pistolet, bombe et
/// pod simulés, Fusion pure, pistolet de l'adversaire).
const EFFECT_SCENES: [(&str, &str, bool, bool, Option<&str>); 11] = [
    ("gun_gun001", "gun001", true, false, None),
    ("gun_gun017", "gun017", true, false, None),
    ("laser_vol", "gun017", false, false, None),
    ("laser_arret", "gun017", false, false, None),
    ("dragon_caisse", "gun009", false, false, None),
    ("canon_caisse", OUR_GUN, false, false, None),
    ("charge", OUR_GUN, false, false, None),
    ("charge_loin", OUR_GUN, false, false, None),
    ("kabe", OUR_GUN, false, false, None),
    ("surcharge", "gun023", false, false, Some("gun999")),
    ("fusion", OUR_GUN, false, true, None),
];

/// Rejoue la scène `name` du relevé des effets (`traces/probe/effects/<name>.log`), le carnet
/// des effets des deux Robos comparé à chaque pas à `<name>_effects.log`.
fn replay_effects(
    name: &str,
    gun: &str,
    parts: bool,
    fusion: bool,
    foe_gun: Option<&str>,
) -> Option<Report> {
    let loadout = Loadout {
        gun: gun.to_owned(),
        ..Loadout::default()
    };
    let path = format!("traces/probe/effects/{name}.log");
    let effects = format!("traces/probe/effects/{name}_effects.log");
    let extra = Extra {
        effects: Some(&effects),
        foe_gun,
    };
    replay_scene_with(&path, name, &loadout, parts, parts, fusion, &extra)
}

/// Le carnet des effets des deux Robos (EXP-046) : à chaque pas de chacune des onze scènes du
/// relevé, nos deux carnets (liste et case `KABE_HIT`) sont ceux du jeu, et tout le reste du
/// rejeu aussi (notre Robo, notre pistolet, l'adversaire, la caméra). Chaque scène est jugée à
/// part : le premier écart de chacune est imprimé.
#[test]
fn the_effects_films_replay() {
    use std::panic::{AssertUnwindSafe, catch_unwind};
    let mut failures = Vec::new();
    let mut births = std::collections::BTreeMap::new();
    for (name, gun, parts, fusion, foe_gun) in EFFECT_SCENES {
        let outcome = catch_unwind(AssertUnwindSafe(|| {
            replay_effects(name, gun, parts, fusion, foe_gun)
        }));
        match outcome {
            Ok(None) => return,
            Ok(Some(r)) => {
                eprintln!(
                    "{name} : {} carnets, {} effets, {} KABE_HIT en cours ; naissances {:?}",
                    r.effect_books, r.effect_nodes, r.wall_hits, r.births
                );
                for (call, count) in r.births {
                    *births.entry(call).or_insert(0) += count;
                }
            }
            Err(payload) => {
                let message = payload
                    .downcast_ref::<String>()
                    .cloned()
                    .or_else(|| payload.downcast_ref::<&str>().map(|s| (*s).to_owned()))
                    .unwrap_or_default();
                failures.push(format!("{name} : {message}"));
            }
        }
    }
    for f in &failures {
        eprintln!("ÉCART {f}");
    }
    assert!(failures.is_empty(), "{} scènes divergent", failures.len());
    eprintln!("naissances du relevé : {births:?}");
}

/// La Fusion pure (EXP-032, relevé 6) : le stylet au sol (scène, trois tirs, marche, saut,
/// toute la fusion, l'après-fusion) et en plein saut (Robo figé en l'air pendant la scène).
/// Notre jauge, nos multiplicateurs, notre animation, notre caméra (y compris ses pas pendant
/// le fondu au noir), l'adversaire et ses PV, à chaque pas, sans souffleur.
/// La caméra de la scène de la Fusion pure (mode 8, EXP-032 relevé 6) : à chaque tour de la
/// chronologie, la 3ᵉ fiche de caméra du film (ligne `D`, sortie d'`UpdateCamera`) a l'œil et
/// le point visé de [`Camera::scene`](hadron_sim::camera::Camera::scene).
#[test]
fn the_fusion_scene_camera_is_fixed() {
    let Some(text) = trace("traces/pickup_fusion.log") else {
        return;
    };
    // Les fiches en mode 8 (lignes `C` : appel en mode 8), puis leurs sorties (lignes `D`).
    let scene_cams: std::collections::BTreeSet<&str> = text
        .lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split(';').collect();
            (f[0] == "C" && f.get(3) == Some(&"8")).then(|| f[2])
        })
        .collect();
    let ours = hadron_sim::camera::Camera::scene(&Film::parse(&text).expect("film").camera);
    let mut turns = 0;
    for line in text.lines() {
        let f: Vec<&str> = line.split(';').collect();
        if f[0] != "D" || !scene_cams.contains(f[2]) {
            continue;
        }
        let w: Vec<i32> = f[3..].iter().map(|v| v.parse().expect("mot")).collect();
        let eye = hadron_fx::Vec3::from_raw([w[5], w[6], w[7]]);
        let target = hadron_fx::Vec3::from_raw([w[8], w[9], w[10]]);
        assert_eq!((eye, target), (ours.eye, ours.target), "image {}", f[1]);
        assert_eq!(&w[0..5], &[1380, 3857, 5461, 4096, 4_505_600], "objectif");
        turns += 1;
    }
    assert_eq!(turns, 47);
}

#[test]
fn the_fusion_films_replay() {
    let Some(r) = replay_body("fusion", OUR_BODY, OUR_GUN, None, None, true) else {
        return;
    };
    // 658 pas, dont 451 de fusion (450 → 0, puis la fin) ; 7 pas de caméra de plus pendant le
    // fondu au noir de la scène ; six balles (47 et 47 par salve…).
    assert_eq!((r.souls, r.boosted, r.cameras), (658, 451, 665), "{r:?}");
    assert_eq!(r.foe_min_hp, 784, "{r:?}");
    let Some(r) = replay_body("fusion_air", OUR_BODY, OUR_GUN, None, None, true) else {
        return;
    };
    assert_eq!((r.souls, r.boosted), (91, 77), "{r:?}");
}

/// L'attaque chargée de `SP_07` (EXP-031, relevé 2) : à portée (touche, coup de genre 5,
/// DOWN de l'adversaire), hors de portée (les trois phases entières), adversaire qui marche
/// de côté (la direction le suit), X en plein saut (rien). Notre Robo, l'adversaire (sa
/// réaction et ses PV), la caméra, à chaque pas, sans souffleur.
#[test]
fn the_charge_films_replay() {
    let Some(r) = replay("charge") else {
        return;
    };
    // 1 + 1 + 7 pas jusqu'à la touche, 1 + 13 de fin, 1 pas de sortie.
    assert!(r.charging >= 20, "{r:?}");
    assert_eq!(r.foe_min_hp, 1000 - 161, "{r:?}");
    let Some(r) = replay("charge_loin") else {
        return;
    };
    // Pas après lesquels l'attaque est en cours : l'entrée, l'élan, le changement, 7 de ruée,
    // le changement, 13 de fin (le pas qui finit ne compte pas).
    assert_eq!(r.charging, 1 + 1 + 1 + 7 + 1 + 13, "{r:?}");
    assert_eq!(r.rushing, 1 + 7, "{r:?}");
    assert_eq!(r.foe_min_hp, 1000, "{r:?}");
    let Some(r) = replay("charge_cote") else {
        return;
    };
    assert!(r.charging >= 20, "{r:?}");
    let Some(r) = replay("charge_air") else {
        return;
    };
    assert_eq!(r.charging, 0, "{r:?}");
}

/// L'attaque chargée d'autres corps (EXP-031, relevé 3) : chacun ouvre un chemin que `SP_07`
/// ne prend pas (drapeaux par phase, `0x272`, angles vers le haut ou l'arrière, phase de 0 pas,
/// boule décalée, virage large ou nul, projection vers le bas).
#[test]
fn the_charge_films_of_other_bodies_replay() {
    for body in [
        "SF_01", "WS_03", "UG_04", "LT_01", "FO_01", "LR_01", "MG_02", "SV_02", "SP_01", "AB_02",
    ] {
        let name = format!("charge_{}", body.to_lowercase().replace('_', ""));
        let Some(r) = replay_body(&name, body, OUR_GUN, None, None, false) else {
            return;
        };
        assert!(r.charging > 0, "{body} : {r:?}");
    }
}

/// Bilan de la Phase 9, point 3 (EXP-057) : deux doubles sauts d'`AB_02` (corps de type 1),
/// sur place puis en avançant ; notre Robo identique au jeu, et ses sons (dont la case 10, le
/// double saut, jamais relevée avant) au pas où le jeu les demande.
#[test]
fn the_double_jump_film_replays() {
    let Some(report) = replay_body("double_saut", "AB_02", OUR_GUN, None, None, false) else {
        return;
    };
    assert_eq!(report.sounds, 6, "{report:?}");
}

/// La visée de la bombe au sol (EXP-028, côté Robo, pas 1) : `BM_STANDARD`, un R bref, puis
/// un R tenu avec la croix (le curseur poussé sur le côté, le Robo pivote). Notre Robo (sous-état,
/// délai, animation, regard), notre bombe entière, le pistolet, l'adversaire et la caméra
/// identiques au jeu à chaque pas.
#[test]
fn the_bomb_film_replays() {
    let Some(report) = replay_with("bombe", OUR_GUN, Some("bomb001"), None) else {
        return;
    };
    assert!(report.bombs > 150, "{report:?}");
    assert!(report.aiming >= 14 && report.pivots == 3, "{report:?}");
}

/// La visée de la bombe en l'air (EXP-028, côté Robo, pas 3) : un saut avec R bref près du
/// sommet ; puis un saut avec R tenu et la croix, le Robo atterrissant en pleine visée (il
/// finit la visée au sol et lance avec le bloc au sol). Tout identique au jeu à chaque pas.
#[test]
fn the_air_bomb_film_replays() {
    let Some(report) = replay_with("bombe_air", OUR_GUN, Some("bomb001"), None) else {
        return;
    };
    assert!(report.bombs > 150, "{report:?}");
    assert!(
        report.aiming_aloft >= 15 && report.aiming >= 20,
        "{report:?}"
    );
}

/// Le pod au sol (EXP-030, côté Robo) : `PO_STANDARD`, L à l'arrêt, deux L de plus (le 3ᵉ
/// refusé par le Robo), L en marchant (le Robo glisse), L avec Gauche (le pod part selon la
/// croix). Notre Robo (sous-état, minuteur, animation, regard), notre pod entier, le pistolet,
/// l'adversaire et la caméra identiques au jeu à chaque pas.
#[test]
fn the_pod_film_replays() {
    let Some(r) = replay_with("pod", OUR_GUN, None, Some("pod001")) else {
        return;
    };
    assert!(r.pods > 250, "{r:?}");
    // 4 gestes (le 3ᵉ L refusé), de 4 entrées chacun.
    assert_eq!(r.podding, 4 * 4, "{r:?}");
}

/// Le pod en l'air (EXP-030) : un grand saut, L ; le Robo descend de 0,75 par pas pendant son
/// geste (état 24).
#[test]
fn the_air_pod_film_replays() {
    let Some(r) = replay_with("pod_air", OUR_GUN, None, Some("pod001")) else {
        return;
    };
    assert!(r.pods > 100, "{r:?}");
    assert_eq!(r.podding_aloft, 3, "{r:?}");
}

/// Le pod à charge (EXP-030) : `PO_CHARGE`, L tenu 40 images puis 10 ; la charge monte d'un
/// cran par pas, le geste part au relâchement.
#[test]
fn the_charged_pod_film_replays() {
    let Some(r) = replay_with("pod_charge", OUR_GUN, None, Some("pod054")) else {
        return;
    };
    assert!(r.pods > 200, "{r:?}");
    assert_eq!(r.podding, 2 * 4, "{r:?}");
}

/// La case de balle la plus vieille réutilisée (revue de la sous-étape 2) : `GU_TRAP` (balles
/// quasi immobiles 75 pas), B martelé ; des salves partent alors que les 10 cases sont
/// occupées, le pistolet reprend la plus vieille. Tout identique au jeu à chaque pas.
#[test]
fn the_oldest_bullet_slot_film_replays() {
    let Some(r) = replay_armed("vieille", "gun023") else {
        return;
    };
    assert!(r.full_volleys > 0, "{r:?}");
}

/// La caisse cache l'adversaire : le client garde le jeu pas après pas ; sa ligne de vue
/// est-elle la nôtre ? Et c'est bien notre Robo qui a le plus petit `u16 [S + 0x1A]`.
#[test]
fn the_sight_film_replays() {
    let Some(r) = replay("vue") else { return };
    assert_eq!(r.order, Some((0, 1)), "ordre des Robos");
    assert!(r.sight_hidden > 50, "adversaire caché assez longtemps");
    // Sa ligne de vue est celle que notre pas vient de calculer (ligne `R` du même pas) ; le
    // calage « pas suivant » rate les trois bascules.
    assert_eq!(
        r.sight_same_step, r.sight_noted,
        "ligne de vue de l'adversaire"
    );
    assert!(r.sight_next_step < r.sight_noted);
    assert!(r.steps > 150);
}

/// B pendant la reprise d'un saut ou d'un airdash, B à plusieurs moments d'un airdash : le
/// jeu l'ignore dans les deux cas ; seul l'appui tombé après la fin d'un airdash tire (une
/// rafale de trois salves).
#[test]
fn the_landing_and_airdash_shots_replay() {
    let Some(r) = replay("reprise") else { return };
    assert!(r.b_in_lag >= 4, "B lu pendant des reprises");
    assert!(r.b_in_airdash >= 2, "B lu pendant des airdashes");
    assert_eq!(r.volleys, 3, "un seul tir");
    assert!(r.steps > 500);
}

/// L'adversaire posé contre le mur gauche, poussé à la marche.
#[test]
fn the_wall_push_film_replays() {
    let Some(r) = replay("mur") else { return };
    assert!(r.steps > 70);
    // Notre Robo bute à −76,04 contre ce mur (même bulle que l'adversaire) : la poussée l'a
    // enfoncé plus loin, le décor ne l'arrête pas (EXP-021).
    assert!(r.foe_min_x < -311_460, "adversaire poussé dans le mur");
}

/// `GU_SNIPER` (`gun005`, EXP-026) : à 140, 60 et 30 de l'adversaire, un tir au sol et un en
/// l'air ; la balle touche en phase 2, 1, puis 0 (trois phases de vol, dégâts de chaque phase,
/// bout du canon de `LGU_SNIPER`). Pour chaque film : deux salves, deux coups, des PV perdus.
#[test]
fn the_sniper_films_replay() {
    for name in ["sniper", "sniper_mi", "sniper_pres"] {
        let Some(r) = replay_armed(name, "gun005") else {
            return;
        };
        assert_eq!(r.volleys, 2, "{name} : deux tirs d'une salve");
        assert_eq!(r.hits, 2, "{name} : deux coups");
        assert!(r.foe_min_hp < 1000, "{name} : PV perdus");
        assert!(r.steps > 150, "{name} : film entier");
    }
}

/// `GU_FLARECAN` (`gun055`, EXP-026) : 2 salves de 5 balles par tir. Les 5 balles volent
/// groupées pendant la phase 0 et s'écartent en étoile en phase 1 ; la 3ᵉ phase (durée 0)
/// est sautée : la balle disparaît d'elle-même. Loin (140) : aucun coup, les balles finissent
/// seules (ou contre la caisse) ; près (30) : les 5 balles de chaque salve touchent ensemble.
#[test]
fn the_flarecan_films_replay() {
    for (name, hits) in [("flarecan", 0), ("flarecan_pres", 20)] {
        let Some(r) = replay_armed(name, "gun055") else {
            return;
        };
        assert_eq!(r.volleys, 4, "{name} : deux tirs de deux salves");
        assert_eq!(r.hits, hits, "{name} : coups");
        assert!(r.steps > 150, "{name} : film entier");
    }
}

/// `GU_DRAGON` (`gun009`, EXP-026) : balle lente à traînée (`stop_time` = 20, gélules de 5
/// positions). À 60, elle touche l'adversaire, puis reste 22 pas avant de libérer sa case.
///
/// Le film `dragon_caisse` : les balles s'arrêtent contre la caisse entre les Robos ; la 2ᵉ
/// la **casse**, et au tour suivant la caisse sort des collisions : la ligne de vue passe,
/// l'adversaire pivote (EXP-026 relevé 4). PV de la caisse comme le jeu (EXP-036 relevé 20,
/// `traces/crate_probe.log`) : 210 − 146 = 64, puis − 134 = −70 (dégâts de la phase où chaque
/// balle s'arrête × attaque), mot `+0x00` à 0 ; l'autre caisse intacte.
#[test]
fn the_dragon_films_replay() {
    let Some(r) = replay_armed("dragon", "gun009") else {
        return;
    };
    assert_eq!(r.volleys, 2, "deux tirs d'une salve");
    assert_eq!(r.hits, 2, "deux coups");
    assert!(r.steps > 150, "film entier");
    let Some(r) = replay_armed("dragon_caisse", "gun009") else {
        return;
    };
    assert!(r.steps > 150, "film entier");
    assert_eq!(
        r.crates,
        [(8, -70, 0), (9, 210, 1)],
        "caisses (os, PV, mot +0x00)"
    );
}

/// `GU_V_LASER` (`gun017`, EXP-026, relevé 5) : deux rayons en V à longue traînée
/// (`stop_time` = 38), l'adversaire piloté par une manette (lignes `k`) :
///
/// - `laser_vol` (à 30) : la **traînée en vol** touche, la tête étant à 6,75 du centre de
///   l'adversaire, au-delà de `rayon + nez` (5,2) ;
/// - `laser_arret` (à 50) : le rayon s'arrête contre le muret, puis l'adversaire marche
///   (manette) **dans le rayon arrêté**, qui le touche.
#[test]
fn the_laser_films_replay() {
    for name in ["laser_vol", "laser_arret"] {
        let Some(r) = replay_armed(name, "gun017") else {
            return;
        };
        assert_eq!(r.volleys, 1, "{name} : un tir d'une salve");
        assert_eq!(r.hits, 1, "{name} : un coup");
        assert!(r.steps > 90, "{name} : film entier");
    }
}

/// « Vise derrière » (`homing_front_only` = 0, EXP-026, relevé 6) :
///
/// - `stun` : `GU_STUN` (`gun006`) à 14, balles qui touchent à bout portant dès leur naissance ;
/// - `arc_pres` : `GU_ARC_LEFT` (`gun011`) à 20 ; la balle part à 30° sur le côté et dépasse
///   l'adversaire : il est **derrière elle** (32 pas), et elle fait demi-tour vers lui.
#[test]
fn the_turn_back_films_replay() {
    for (name, gun, volleys, hits) in [("stun", "gun006", 4, 4), ("arc_pres", "gun011", 4, 0)] {
        let Some(r) = replay_armed(name, gun) else {
            return;
        };
        assert_eq!(r.volleys, volleys, "{name} : salves");
        assert_eq!(r.hits, hits, "{name} : coups");
        assert!(r.steps > 150, "{name} : film entier");
    }
}

/// `GU_RAYDARK` (`gun061`, EXP-026, relevé 6) : la **dispersion au hasard** d'amplitude non
/// nulle (≈ 35° au sol, 5° en l'air ; deux tirages du générateur par balle), 5 salves par
/// tir. À 25, les 10 balles touchent dès leur premier pas, à des points différents ; à 45,
/// elles font leur vol dévié : certaines touchent, d'autres finissent seules.
#[test]
fn the_raydark_films_replay() {
    for (name, hits) in [("raydark", 10), ("raydark_loin", 6)] {
        let Some(r) = replay_armed(name, "gun061") else {
            return;
        };
        assert_eq!(r.volleys, 10, "{name} : deux tirs de cinq salves");
        assert_eq!(r.hits, hits, "{name} : coups");
        assert!(r.steps > 150, "{name} : film entier");
    }
}

/// `GU_FREEDA` (`gun036`) et `GU_FANG` (`gun031`), EXP-026, relevé 7 : éventail autour de
/// l'horizontale, visée à plat, balle immobile qui se tourne vers notre Robo (`track_self`),
/// départ décalé vers le haut, éventail au début de la phase 1.
#[test]
fn the_freeda_and_fang_films_replay() {
    for (name, gun, volleys, hits) in [("freeda", "gun036", 7, 14), ("fang", "gun031", 10, 10)] {
        let Some(r) = replay_armed(name, gun) else {
            return;
        };
        assert_eq!(r.volleys, volleys, "{name} : salves");
        assert_eq!(r.hits, hits, "{name} : coups");
        assert!(r.steps > 150, "{name} : film entier");
    }
}

/// `GU_SPIKE_R` (`gun056`, EXP-026, relevé 8) : départ tourné de 55° sur le côté
/// (`yaw_offset`, de chaque côté selon le bloc), 8 balles par salve, dispersion au début de
/// la phase 2.
#[test]
fn the_spike_film_replays() {
    let Some(r) = replay_armed("spike", "gun056") else {
        return;
    };
    assert_eq!(r.volleys, 2, "deux tirs d'une salve");
    assert_eq!(r.hits, 7, "coups");
    assert!(r.steps > 150, "film entier");
}

/// Vue REAR, sauts tout près de l'adversaire : la limite à 45° du mode 5.
#[test]
fn the_rear_film_replays() {
    let Some(r) = replay("rear") else { return };
    assert!(r.rear > 100, "vue REAR");
}

/// Les fiches dont le film du balayage diverge, avec la raison connue (EXP-037, tri avec le
/// développeur). Toute autre divergence fait échouer le test.
const SWEEP_KNOWN: &[(&str, &str)] = &[];

/// Les états d'animation jamais joués avant EXP-037 (8.1) : le balayage note s'il les croise.
const NEVER_PLAYED: [i32; 6] = [7, 14, 15, 18, 21, 25];

/// EXP-037 (validation de la Phase 8) : le balayage. Chaque film de `traces/sweep/`
/// (`<famille>_<fiche>.log`, `sweep_film.lua`) est rejoué sans souffleur, notre Robo équipé de
/// la fiche (les autres pièces : celles des relevés), bombe et pod simulés et comparés à chaque
/// pas. Une divergence n'arrête pas le balayage : le premier écart de chaque film devient son
/// verdict. Rapport dans `target/tmp/sweep_report.txt`.
// Lent (≈ 1 min 30 en debug) : lancé à la clôture d'une étape, `cargo test -- --include-ignored`.
#[test]
#[ignore = "lent : 274 films du balayage ; --include-ignored à la clôture"]
fn the_sweep_films_replay() {
    use std::collections::BTreeSet;
    use std::fmt::Write as _;
    use std::panic::{AssertUnwindSafe, catch_unwind};

    let root = repo_root();
    let Ok(dir) = std::fs::read_dir(root.join("traces/sweep")) else {
        eprintln!("traces/sweep absent : test ignoré.");
        return;
    };
    // `HADRON_SWEEP=gun` : une seule famille (pendant qu'un balayage écrit encore les autres).
    let only = std::env::var("HADRON_SWEEP").ok();
    let mut files: Vec<String> = dir
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .filter(|name| name.ends_with(".log"))
        .filter(|name| {
            only.as_ref()
                .is_none_or(|family| name.starts_with(&format!("{family}_")))
        })
        .collect();
    files.sort();
    if !rom_path().exists() {
        eprintln!("ROM absente : test ignoré.");
        return;
    }
    // Les films sont indépendants : rejoués sur tous les fils à la fois. Chacun rend les états
    // d'animation du jeu qu'il contient et son verdict (pas comparés, ou le message du premier
    // écart) ; ou rien s'il n'a pas sa ligne de fin (BizHawk l'écrit encore, ou s'est arrêté
    // avant) : compté à part, pas jugé.
    let swept = par_map(&files, |file| {
        let stem = file.trim_end_matches(".log");
        let (family, sheet) = stem.split_once('_').expect("nom <famille>_<fiche>");
        let mut loadout = Loadout::default();
        let slot = match family {
            "body" => &mut loadout.body,
            "gun" => &mut loadout.gun,
            "bomb" => &mut loadout.bomb,
            "pod" => &mut loadout.pod,
            "leg" => &mut loadout.legs,
            other => panic!("{file} : famille inconnue {other}"),
        };
        *slot = sheet.to_owned();
        let path = format!("traces/sweep/{file}");
        let text = std::fs::read_to_string(root.join(&path)).unwrap_or_default();
        if !text.lines().any(|l| l.starts_with("#;fin;")) {
            return None;
        }
        // Les états d'animation du jeu (lignes `X`, 15ᵉ champ après l'étiquette).
        let states: BTreeSet<i32> = text
            .lines()
            .filter(|l| l.starts_with("X;"))
            .filter_map(|line| line.split(';').nth(15)?.parse().ok())
            .collect();
        // `catch_unwind` : un `assert_eq!` qui échoue (une « panique ») est rattrapé ici, au
        // lieu d'arrêter tout le test ; son message dit le pas et ce qui diffère.
        let outcome = catch_unwind(AssertUnwindSafe(|| {
            replay_scene(&path, stem, &loadout, true, true, false)
        }));
        let verdict = match outcome {
            Ok(Some(report)) => Ok(report.steps),
            // La ROM a été vue au départ : seul un fichier disparu en route mène ici.
            Ok(None) => Err("rejeu impossible : ROM ou film absent".to_owned()),
            Err(payload) => Err(payload
                .downcast_ref::<String>()
                .cloned()
                .or_else(|| payload.downcast_ref::<&str>().map(|s| (*s).to_owned()))
                .unwrap_or_else(|| "panique sans message".to_owned())),
        };
        Some((states, verdict))
    });
    let mut unfinished = Vec::new();
    // (fiche, verdict : pas comparés, ou le message du premier écart).
    let mut verdicts: Vec<(String, Result<usize, String>)> = Vec::new();
    let mut states: BTreeSet<i32> = BTreeSet::new();
    for (file, outcome) in files.iter().zip(swept) {
        let stem = file.trim_end_matches(".log").to_owned();
        match outcome {
            None => unfinished.push(stem),
            Some((seen, verdict)) => {
                states.extend(seen);
                verdicts.push((stem, verdict));
            }
        }
    }

    // Le rapport : par famille, identiques et divergents ; puis chaque divergence (sa première
    // ligne) ; puis les états d'animation.
    let mut report = String::new();
    for family in ["body", "gun", "bomb", "pod", "leg"] {
        let mine: Vec<_> = verdicts
            .iter()
            .filter(|(s, _)| s.starts_with(&format!("{family}_")))
            .collect();
        let same = mine.iter().filter(|(_, v)| v.is_ok()).count();
        writeln!(report, "{family} : {same} identiques sur {}", mine.len()).unwrap();
    }
    for (sheet, verdict) in &verdicts {
        if let Err(message) = verdict {
            let first = message.lines().next().unwrap_or_default();
            writeln!(report, "  {sheet} : {first}").unwrap();
        }
    }
    let seen: Vec<_> = NEVER_PLAYED.iter().filter(|s| states.contains(s)).collect();
    writeln!(report, "états d'animation rencontrés : {states:?}").unwrap();
    writeln!(report, "dont jamais joués avant : {seen:?}").unwrap();
    if !unfinished.is_empty() {
        writeln!(report, "inachevés (pas jugés) : {unfinished:?}").unwrap();
    }
    let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("sweep_report.txt");
    std::fs::write(&out, &report).expect("rapport");
    eprintln!("{report}rapport → {}", out.display());

    let divergent: BTreeSet<&str> = verdicts
        .iter()
        .filter(|(_, v)| v.is_err())
        .map(|(s, _)| s.as_str())
        .collect();
    // Les divergences connues des films jugés seulement (une famille, films finis).
    let judged: BTreeSet<&str> = verdicts.iter().map(|(s, _)| s.as_str()).collect();
    let known: BTreeSet<&str> = SWEEP_KNOWN
        .iter()
        .map(|(s, _)| *s)
        .filter(|s| judged.contains(s))
        .collect();
    assert_eq!(
        divergent, known,
        "divergences du balayage (voir le rapport)"
    );
}
