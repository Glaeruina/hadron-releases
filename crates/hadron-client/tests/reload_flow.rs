//! `SaveLoadAllOnBoot` (Phase 12, reste 1 avant M6) : `Main` relit la puce avant chaque
//! écran-titre ; ce que la partie n'a pas enregistré est perdu.
//!
//! Le film `reload_quit.keys` (depuis l'allumage, avec la partie de `rom/cra-usa.sav`) : Story,
//! quelques pas, un autre gun posé au Garage, *Exit to Title* sans sauver, Story de nouveau ; le
//! héros revient là où la partie l'a rangé, le Robo de la fiche avec son ancien gun. Relevés :
//! les captures, une par image (`FILMS=reload_quit:4600 HADRON_RELEVE_DIR=traces/reload sh
//! tools/bizhawk-lua/dataclear_releve.sh`), puis, dans une autre course du même film, les graines
//! de `Main` et le début de chaque tour de la carte (`rand_seed.lua` → `map_tours.lua`, sortie
//! `traces/reload/reload_quit/seed/` ; lancement comme `dataclear_releve.sh`, avec
//! `HADRON_NEXT=map_tours.lua HADRON_FRAMES=4600`, `--lua=rand_seed.lua`).
//!
//! L'après-jeu (Phase 12, reste 2) : le film `after_look.keys`, depuis l'allumage avec la puce
//! `traces/afterplay/after21.sav` (`rom/cra-usa.sav` et le bloc de partie écrit par « à suivre »,
//! *Yes*, au relevé `tobe21_yes` : état 2, jour 21, la chambre rangée) : Story reprend la chambre,
//! libre ; « à suivre » ne revient pas. Mêmes relevés, `HADRON_RELEVE_DIR=traces/afterplay
//! HADRON_RELEVE_SAVE=traces/afterplay/after21.sav`.
//!
//! La boucle de `--game` rejoue le film (chaque tour lit à sa fin les touches de l'image
//! suivante ; les images de chargement de la console ne sont pas imitées : nos touches suivent
//! notre horloge) ; chaque tour de la carte est comparé à la capture du tour de même rang du jeu.
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use hadron_client::adventure_flow::{Adventure, Step, SystemAssets, TitleAssets, resumed_map};

use crate::assets_common::items_view::{keys_at, read_keys};
use crate::files::{repo_root, rom, shared_rom};

/// Un film relevé depuis l'allumage : son dossier (`shots/`, `seed/`), ses touches, la puce de
/// départ, sa durée en images.
struct Film {
    dir: &'static str,
    keys: &'static str,
    save: &'static str,
    frames: i64,
}

const RELOAD: Film = Film {
    dir: "traces/reload/reload_quit",
    keys: "reload_quit",
    save: "rom/cra-usa.sav",
    frames: 4600,
};

const AFTER: Film = Film {
    dir: "traces/afterplay/after_look",
    keys: "after_look",
    save: "traces/afterplay/after21.sav",
    frames: 5000,
};

fn capture(film: &Film, frame: i64) -> Option<Vec<u8>> {
    let path = repo_root().join(format!("{}/shots/{frame:05}.png", film.dir));
    Some(image::open(path).ok()?.to_rgba8().into_raw())
}

/// La boucle de `--game` lancée sur la puce du film, comme `map_app` : la carte de la partie,
/// l'écran-titre (logos et film d'abord) ; `None` sans ROM ni sauvegarde.
fn flow(film: &Film) -> Option<Adventure> {
    let rom = rom()?;
    let bytes = std::fs::read(repo_root().join(film.save)).ok()?;
    let save = hadron_assets::complete_save(rom, hadron_formats::read_save(&bytes).ok()?).ok()?;
    let saved = hadron_assets::read_saved_game(rom, &save).expect("partie");
    let block = save.game.as_ref().expect("bloc de partie").to_bytes();
    let scene = resumed_map(rom, &block, &saved).expect("carte de la partie");
    let map = scene.field.map;
    let system = save.system.clone().expect("bloc système");
    let shared = shared_rom()?;
    Some(
        Adventure::new(scene, system, SystemAssets::load(rom).expect("System"))
            .with_title(TitleAssets::load(rom).expect("écran-titre"))
            .with_game(block)
            .with_garage(
                hadron_client::garage_scene::GarageAssets::load(&shared, &save).expect("Garage"),
            )
            .with_map_music(hadron_assets::map_music(rom, map as u32).expect("musique"))
            .with_maps(shared),
    )
}

/// Les graines de `Main` après chaque écran-titre (`RandSeed` appelé de `0x02000EBC`), relevées
/// par `rand_seed.lua` pendant le même film (`<dossier>/seed/`).
fn main_seeds(film: &Film) -> Vec<u32> {
    let path = repo_root().join(format!("{}/seed/rand_seed.log", film.dir));
    std::fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .filter(|l| l.starts_with("S;") && l.ends_with(";02000EBC"))
        .filter_map(|l| u32::from_str_radix(l.split(';').nth(2)?, 16).ok())
        .collect()
}

/// Les tours de la carte du jeu (`map_tours.lua`, même dossier) : pour chaque séance de carte,
/// l'image où commence chacun de ses tours (deux images en général, une de temps en temps).
fn game_visits(film: &Film) -> Vec<Vec<i64>> {
    let path = repo_root().join(format!("{}/seed/map_tours.log", film.dir));
    let starts: Vec<i64> = std::fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.strip_prefix("T;")?.parse().ok())
        .collect();
    let mut visits: Vec<Vec<i64>> = Vec::new();
    for (k, &t) in starts.iter().enumerate() {
        // Plus de 50 images sans tour : le titre est passé entre deux séances.
        if k == 0 || t - starts[k - 1] > 50 {
            visits.push(Vec::new());
        }
        visits.last_mut().expect("séance").push(t);
    }
    visits
}

/// Le film rejoué par la boucle : pour chaque séance de carte, les deux écrans après chacun de ses
/// tours ; après chaque écran-titre,
/// la graine relevée de `Main` (`seeds`). Sur la carte, nos touches suivent les tours du jeu
/// (`game`) : la console charge plus longtemps que nous, et le générateur avance à chaque tour.
fn replay(film: &Film, mut flow: Adventure, seeds: &[u32], game: &[Vec<i64>]) -> Vec<Vec<Vec<u8>>> {
    let keys = read_keys(
        &std::fs::read_to_string(repo_root().join(format!("tools/bizhawk-lua/{}.keys", film.keys)))
            .expect("touches"),
    );
    let (mut g, mut was_map, mut visits) = (0i64, false, Vec::<Vec<Vec<u8>>>::new());
    let (mut titles, mut was_title, mut shift) = (0, false, 0);
    while g < film.frames {
        let frames = i64::from(flow.frames_per_tour());
        let on_title = flow.step == Step::Title;
        titles += usize::from(on_title && !was_title);
        was_title = on_title;
        flow.new_game_seed = seeds.get(titles.max(1) - 1).copied();
        // Sur la carte, notre tour n° i lit à sa fin les touches que le jeu lit au début de son
        // tour n° i + 2 ;
        // ailleurs, l'horloge reprise depuis le dernier tour calé.
        let at = match (
            flow.step == Step::Map,
            visits.last(),
            game.get(visits.len().max(1) - 1),
        ) {
            (true, Some(ours), Some(theirs)) if ours.len() + 2 < theirs.len() => {
                let at = theirs[ours.len() + 1] - 1;
                shift = at - (g + frames);
                at
            }
            _ => g + shift + frames,
        };
        flow.tour(keys_at(&keys, at).0, frames as u16);
        g += frames;
        let on_map = flow.step == Step::Map;
        if on_map && !was_map {
            visits.push(Vec::new());
        }
        was_map = on_map;
        if let (true, Some(visit)) = (on_map, visits.last_mut()) {
            let (top, bottom) = flow.screens();
            visit.push([top, bottom].concat());
        }
    }
    visits
}

/// Nos tours d'une séance contre les captures : notre tour i est vu à la capture de l'image
/// `game[i + o] + k` ; `o` (les tours de chargement du jeu) et `k` sont ceux qui égalent le plus
/// de captures sur les 100 premiers tours. Rend le nombre de tours jugés, `o`, `k` et les tours
/// différents.
fn judge(film: &Film, ours: &[Vec<u8>], game: &[i64]) -> (usize, usize, i64, Vec<usize>) {
    let n = ours.len().min(game.len() - 20);
    let bad_until = |o: usize, k: i64, n: usize| -> Vec<usize> {
        (0..n)
            .filter(|&i| capture(film, game[i + o] + k).is_none_or(|c| c != ours[i]))
            .collect()
    };
    let bad = |o, k| bad_until(o, k, n.min(100));
    let (o, k) = (0..20)
        .flat_map(|o| (0..4).map(move |k| (o, k)))
        .min_by_key(|&(o, k)| bad(o, k).len())
        .expect("calage");
    (n, o, k, bad_until(o, k, n))
}

/// Le film rejoué et chacune de ses séances de carte jugée contre les captures ; rend nos
/// séances (`None` sans ROM ni relevé). `titles` : les écrans-titres passés, `visits` : les
/// séances de carte.
fn check(film: &Film, titles: usize, visits: usize) -> Option<Vec<Vec<Vec<u8>>>> {
    if capture(film, 1).is_none() {
        eprintln!("{} absent : test ignoré.", film.dir);
        return None;
    }
    let flow = flow(film)?;
    let (seeds, game) = (main_seeds(film), game_visits(film));
    assert_eq!(seeds.len(), titles, "graines de Main relevées");
    assert_eq!(game.len(), visits, "séances de carte relevées");
    let ours = replay(film, flow, &seeds, &game);
    assert_eq!(ours.len(), visits, "nos séances de carte");
    for (v, (ours, game)) in ours.iter().zip(&game).enumerate() {
        let (n, o, k, bad) = judge(film, ours, game);
        eprintln!(
            "séance {} : {n} tours, calés sur le tour {o} du jeu, captures + {k} ; {} différents {:?}",
            v + 1,
            bad.len(),
            &bad[..bad.len().min(20)]
        );
        // Diagnostic : la première image différente, la nôtre puis celle du jeu.
        if let Some(&i) = bad.first() {
            let dir = repo_root().join("target/tmp/reload");
            std::fs::create_dir_all(&dir).expect("dossier");
            let theirs = capture(film, game[i + o] + k).unwrap_or_default();
            for (name, img) in [("ours", &ours[i]), ("game", &theirs)] {
                let path = dir.join(format!("{}_visit{}_{i}_{name}.png", film.keys, v + 1));
                image::save_buffer(path, img, 256, 384, image::ColorType::Rgba8).expect("image");
            }
        }
        assert!(bad.is_empty(), "séance {} : la carte diffère du jeu", v + 1);
    }
    Some(ours)
}

#[test]
#[ignore = "juge de SaveLoadAllOnBoot (captures, ≈ 1 min)"]
fn quitting_without_saving_loses_the_steps() {
    let Some(ours) = check(&RELOAD, 2, 3) else {
        return;
    };
    // Témoin : avant Exit to Title (les pas faits, l'autre gun posé), la carte n'était pas celle
    // de la reprise.
    assert_ne!(
        ours[1][100], ours[2][100],
        "les pas et le gun ne changent rien"
    );
}

/// L'après-jeu : la partie d'état 2 écrite par « à suivre » ; Story reprend la chambre du jour 21.
#[test]
#[ignore = "juge de l'après-jeu (captures, ≈ 1 min)"]
fn story_resumes_the_after_game_in_the_room() {
    check(&AFTER, 1, 1);
}
