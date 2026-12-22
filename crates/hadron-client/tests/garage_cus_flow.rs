//! Le film de *Customize* d'un bout à l'autre dans une seule boucle du client (EXP-067, Garage,
//! G2 partie e) : l'aiguilleur (`Adventure`) joue la carte, le Garage (ses listes, sa vitrine,
//! ses poses, *Random Select*), puis la carte, avec les touches que le jeu a lues. Les carnets
//! du même film (`garage_customize.keys`, sauvegarde du développeur) : la carte
//! (`traces/menus/garage/cus_map/map_film.log`, `map_film.lua`), le Garage
//! (`traces/menus/garage/customize/garage.log`) et ses échanges de tampons 3D
//! (`traces/menus/garage/swap_customize/calls.log`, lignes `W`).
//!
//! Puis chaque capture (`customize/<image>.png`) contre l'image du client qu'elle montre : sa 2D
//! est celle du dernier tour fini (`R`) au plus tard deux images avant, sa 3D celle du dernier
//! tour dont l'échange a pris effet au plus tard deux images avant ; le même tour : sa seconde
//! image ; la 3D d'un tour de plus : la première image de ce tour (la 2D d'avant, la nouvelle
//! 3D). Toute autre combinaison vient d'un échange en retard (un tour de chargement : le calcul
//! de la console, non imité) : non jugée, comme les trois premiers tours de chaque séance.
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use hadron_client::adventure_flow::{Adventure, Step, SystemAssets};
use hadron_client::garage_scene::{GarageAssets, GarageSession};
use hadron_client::map_scene::MapScene;
use hadron_sim::adventure::Pad;

use crate::files::{repo_root, rom, trace};
use crate::garage_flow::{GarageTour, garage_line, garage_tours};
use crate::sound_judge::SoundJudge;
use crate::system_flow::{Event, map_events, our_line, pad_of};

/// Les relevés d'un film du Garage joué depuis la carte : le carnet de la carte, la partie en
/// mémoire au départ, le carnet du Garage, ses échanges de tampons 3D (lignes `V` et `W`), ses
/// captures.
pub struct FlowFilm {
    pub map: &'static str,
    pub game: &'static str,
    pub garage: &'static str,
    pub swaps: &'static str,
    pub captures: &'static str,
    /// Le relevé du son du même film (`traces/sound_screens/<nom>/`), s'il a été fait.
    pub sound: Option<&'static str>,
}

const CUSTOMIZE: FlowFilm = FlowFilm {
    map: "traces/menus/garage/cus_map/map_film.log",
    game: "traces/menus/garage/cus_map/save_game.bin",
    garage: "traces/menus/garage/customize/garage.log",
    swaps: "traces/menus/garage/swap_customize/calls.log",
    captures: "traces/menus/garage/customize",
    sound: Some("garage_customize"),
};

/// L'image où prend effet l'échange 3D de chaque tour, dans l'ordre des tours (le premier
/// échange de chaque séance, celui de la création, ôté).
pub fn swap_effects(text: &str) -> Vec<i64> {
    let (mut out, mut first) = (Vec::new(), false);
    for line in text.lines() {
        let f: Vec<&str> = line.split(';').collect();
        match f[0] {
            "V" => first = true,
            "W" if first => first = false,
            "W" => {
                let (image, line): (i64, i64) = (f[1].parse().unwrap(), f[2].parse().unwrap());
                out.push(image + i64::from(line >= 192));
            }
            _ => {}
        }
    }
    out
}

/// Le bilan d'une boucle : captures identiques, différentes, non jugées ; la partie en mémoire
/// à la fin ; le témoin : les captures qui diffèrent quand la seconde image d'un tour est
/// montrée à la place de la première (compté dans le même passage).
pub type FlowResult = (usize, Vec<i64>, usize, Vec<u8>, usize);

/// La boucle jouée, jugée, et son témoin (voir [`FlowResult`]).
pub fn play(film: &FlowFilm) -> Option<FlowResult> {
    let rom = rom()?;
    let (map_text, garage_text, swap_text) =
        (trace(film.map)?, trace(film.garage)?, trace(film.swaps)?);
    let saved = crate::assets_common::dumped_saved_game(rom)?;
    let save = crate::assets_common::dumped_save()?;
    let shared = crate::files::shared_rom()?;
    let Ok(game) = std::fs::read(repo_root().join(film.game)) else {
        eprintln!("{} absent : test ignoré.", film.game);
        return None;
    };
    let tours = garage_tours(&garage_text);
    // Un échange par tour, sauf au dernier de chaque séance (la sortie : jamais montré).
    let mut swaps = Vec::new();
    for session in swap_text.split("\nV;").skip(1) {
        let first = swaps.len();
        swaps.extend(swap_effects(&format!("V;{session}")));
        let last = tours[first + 1..].iter().position(|t| t.rank == 0);
        let end = last.map_or(tours.len(), |n| first + 1 + n);
        assert!(
            swaps.len() == end || swaps.len() + 1 == end,
            "un échange par tour"
        );
        swaps.resize(end, tours[end - 1].image + 1);
    }
    assert_eq!(swaps.len(), tours.len(), "un échange par tour");
    let sessions = tours.iter().filter(|t| t.rank == 0).count();
    let mut events: Vec<(Event, Option<usize>)> = map_events(&map_text)
        .into_iter()
        .map(|e| (e, None))
        .collect();
    for (k, t) in tours.iter().enumerate() {
        events.push((
            Event {
                image: t.image,
                system: true,
                keys: t.g[3],
                frames: u16::try_from(t.t[10]).expect("images"),
                pad: pad_of(&t.g),
                line: t.t[..10].to_vec(),
            },
            Some(k),
        ));
    }
    events.sort_by_key(|(e, _)| e.image);

    // Les réglages du film, notés à côté de sa partie (la main gauche : `garage_films.sh`).
    let system = repo_root()
        .join(film.game)
        .with_file_name("save_system.bin");
    let block = std::fs::read(system)
        .ok()
        .and_then(|b| hadron_formats::SystemBlock::from_bytes(&b).ok())
        .or(save.system.clone())
        .expect("bloc système");
    let configs = hadron_assets::key_configs(rom).expect("configurations des touches");
    let town = hadron_assets::load_explo_map(rom).expect("ville du parc");
    let system = SystemAssets::load(rom).expect("images de System");
    let mut garage = GarageAssets::load(&shared, &save).expect("Garage");
    // La partie en mémoire au départ du film (celle de `diorama_list` a été changée dans
    // l'émulateur : tous les dioramas possédés), pas celle de la sauvegarde.
    garage
        .reload(&game)
        .expect("Garage d'après la partie du film");
    let mut flow = Adventure::new(MapScene::new(town, &saved), block, system)
        .with_garage(garage)
        .with_game(game)
        .with_map_music(hadron_assets::map_music(rom, 0).expect("musique de la carte"))
        .already_started()
        .with_sound(
            hadron_assets::BattleSound::screens(rom).expect("son du jeu"),
            crate::files::shared_rom().expect("ROM"),
        );
    let images: Vec<i64> = events.iter().map(|(e, _)| e.image).collect();
    let mut sound = SoundJudge::default();

    let mut captures = Captures::new(film.captures, tours[0].image);
    let (mut checked, mut passages) = (0, Vec::new());
    for (k, (e, garage_tour)) in events.iter().enumerate() {
        if flow.step == Step::MapReturn {
            passages.push((flow.step, e.image));
            flow.tour(e.keys, 2);
            sound.add_before(&images, k, &mut flow);
            // décision : la manette lue pendant un chargement de la console, avec des durées
            // d'image que nous n'imitons pas ; ses compteurs sont repris du carnet.
            flow.map.field.pad.counters = e.pad.counters;
        }
        if flow.step == Step::GarageStart {
            passages.push((flow.step, e.image));
        }
        let at = format!(
            "tour de l'image {} ({})",
            e.image,
            if e.system { "Garage" } else { "carte" }
        );
        assert_eq!(
            matches!(flow.step, Step::GarageStart | Step::Garage),
            e.system,
            "{at} : la scène qui joue"
        );
        let pad = &flow.map.field.pad;
        if e.system {
            let keys = |p: &Pad| (p.pressed, p.released, p.held);
            assert_eq!(keys(pad), keys(&e.pad), "{at} : touches");
            if let (Some(session), Some(i)) = (flow.garage.as_ref(), *garage_tour) {
                let game = usize::from(tours[i].g[0] & 0xFF);
                assert_eq!(
                    session.garage.key_config(),
                    game,
                    "{at} : touches de la main"
                );
                assert_eq!(garage_line(&flow), e.line, "{at} : scène du Garage");
            }
        } else {
            assert_eq!(*pad, e.pad, "{at} : manette");
            assert_eq!(our_line(&flow), e.line, "{at} : état");
        }
        if let Some(i) = *garage_tour {
            let p = &tours[i].p;
            flow.touching = p[6] == 1;
            flow.touch_at = (p[4] as i32, p[5] as i32);
            flow.touch_delta = Some(((p[4] - p[0]) as i32, (p[5] - p[1]) as i32));
        }
        let next = events.get(k + 1);
        // Les touches lues à la fin de ce tour sont celles du jeu, déjà traduites par la
        // configuration que le tour suivant a notée (`g_pad + 0`) : rendues à la manette.
        let keys = next.map_or(0, |(n, i)| {
            let config = i.map_or(0, |i| usize::from(tours[i].g[0] & 0xFF));
            configs[config].pad_buttons(n.keys)
        });
        let opening = flow.step == Step::GarageStart;
        flow.tour(keys, e.frames);
        if opening {
            sound.add_around(&images, k, &mut flow);
        } else {
            sound.add_at(&images, k, false, &mut flow);
        }
        if let Some(i) = *garage_tour
            && let Some(session) = flow.garage.as_ref()
        {
            captures.after_tour(i, session, &tours, &swaps);
        }
        checked += 1;
    }
    eprintln!("{checked} tours dans une seule boucle, identiques au jeu ; passages {passages:?}");
    if let Some(n) = film.sound.and_then(|s| sound.check(s, 1011)) {
        eprintln!("{n} demandes de son identiques au jeu");
    }
    // Un aller par séance, un retour par séance finie.
    let back = passages.len() - sessions;
    assert!(back == sessions || back + 1 == sessions, "passages");
    captures.report();
    let shot = |frame: i64| captures.shot(frame);
    // Revenu sur la carte : l'écran du bas (la fiche et son Robo, refait d'après la partie que
    // le Garage a écrite) contre les captures de la fin du film, s'il y en a.
    if let Some((last, None)) = events.last() {
        let ours = flow.map.bottom();
        for frame in last.image..last.image + 4 {
            if let Some(shot) = shot(frame) {
                let n = ours
                    .chunks(4)
                    .zip(shot[256 * 192 * 4..].chunks(4))
                    .filter(|(a, b)| a != b)
                    .count();
                eprintln!("carte revenue, image {frame} : écran du bas, {n} pixels différents");
                // La fiche du bas montre le Robo que le Garage a laissé (pièces, saleté) ;
                // témoin : sans la fiche refaite, 6 335 pixels (Polish) et 5 467 (Customize).
                assert_eq!(n, 0, "carte revenue, image {frame} : la fiche du bas");
            }
        }
    }
    let block = flow.game.map(|(block, _)| block).unwrap_or_default();
    Some((
        captures.same,
        captures.differ,
        captures.late,
        block,
        captures.seconds_differ,
    ))
}

/// Les deux images des derniers tours du Garage : rang, première, seconde.
type Shown = (usize, (Vec<u8>, Vec<u8>), (Vec<u8>, Vec<u8>));

/// Le juge des captures d'un film du Garage, tour après tour : chaque capture contre l'image du
/// client qu'elle montre (voir l'en-tête du fichier) ; le bilan.
pub struct Captures {
    dir: &'static str,
    shown: std::collections::VecDeque<Shown>,
    /// L'image de la prochaine capture à juger, le premier tour de la séance.
    frame: i64,
    first_tour: usize,
    pub same: usize,
    pub differ: Vec<i64>,
    pub late: usize,
    /// Le témoin : les captures qui diffèrent quand la seconde image d'un tour est montrée
    /// à la place de la première.
    pub seconds_differ: usize,
}

impl Captures {
    /// Les captures du dossier `dir`, à partir de l'image `first`.
    pub fn new(dir: &'static str, first: i64) -> Self {
        Self {
            dir,
            shown: std::collections::VecDeque::new(),
            frame: first,
            first_tour: 0,
            same: 0,
            differ: Vec::new(),
            late: 0,
            seconds_differ: 0,
        }
    }

    /// La capture de l'image `frame` (RGBA, les deux écrans), si elle existe.
    pub fn shot(&self, frame: i64) -> Option<Vec<u8>> {
        hadron_raster::zone!("test : lecture d'une capture");
        Some(
            image::open(repo_root().join(self.dir).join(format!("{frame:05}.png")))
                .ok()?
                .to_rgba8()
                .into_raw(),
        )
    }

    /// Après le tour `i` du carnet (`tours`, échanges `swaps`) joué par `session` : juge les
    /// captures dont la 2D et la 3D sont faites.
    pub fn after_tour(
        &mut self,
        i: usize,
        session: &GarageSession,
        tours: &[GarageTour],
        swaps: &[i64],
    ) {
        let same_as = |images: &(Vec<u8>, Vec<u8>), shot: &[u8]| {
            images.0[..] == shot[..256 * 192 * 4] && images.1[..] == shot[256 * 192 * 4..]
        };
        self.shown
            .push_back((i, session.images(true), session.images(false)));
        if self.shown.len() > 4 {
            self.shown.pop_front();
        }
        // Les images dont la 2D et la 3D sont faites : jusqu'à l'effet de l'échange du tour
        // suivant (exclu) ; la séance finie, jusqu'à son dernier tour.
        let limit = match tours.get(i + 1).filter(|n| n.rank > 0) {
            Some(n) => swaps.get(i + 1).map_or(n.image + 1, |e| e + 1),
            None => tours[i].image + 1,
        };
        while self.frame <= limit {
            let frame = self.frame;
            // La 2D : le dernier tour fini (`R`) au plus tard à frame − 2 ; la 3D : le
            // dernier dont l'échange a pris effet au plus tard à frame − 2.
            let last = |at: &dyn Fn(usize) -> Option<i64>| {
                (self.first_tour..=i)
                    .rev()
                    .find(|&k| at(k).is_some_and(|v| v <= frame - 2))
            };
            let k2 = last(&|k| tours[k].r);
            let k3 = last(&|k| swaps.get(k).copied());
            let pick = match (k2, k3) {
                (Some(a), Some(b)) if a == b => Some((b, false)),
                (Some(a), Some(b)) if a + 1 == b => Some((b, true)),
                _ => None,
            };
            let found = pick
                .and_then(|(k, first)| self.shown.iter().find(|s| s.0 == k).map(|s| (first, s)));
            let loaded = k2.is_some_and(|k| tours[k].rank >= 3);
            match (found, self.shot(frame)) {
                (Some((first, s)), Some(shot)) if loaded => {
                    let expected = if first { &s.1 } else { &s.2 };
                    let same = same_as(expected, &shot);
                    // Le témoin : la seconde image ; la même que le juge s'il la montre déjà.
                    if !(if first { same_as(&s.2, &shot) } else { same }) {
                        self.seconds_differ += 1;
                    }
                    if same {
                        self.same += 1;
                    } else {
                        if self.differ.len()
                            < std::env::var("HADRON_SHOW").map_or(12, |v| v.parse().unwrap_or(12))
                        {
                            let count = |a: &[u8], b: &[u8]| {
                                a.chunks(4).zip(b.chunks(4)).filter(|(x, y)| x != y).count()
                            };
                            eprintln!(
                                "image {frame} ({:?}) : haut {}, bas {}",
                                pick,
                                count(&expected.0, &shot[..256 * 192 * 4]),
                                count(&expected.1, &shot[256 * 192 * 4..])
                            );
                            // `HADRON_DUMP=<dossier>` : nos deux écrans, pour les regarder.
                            if let Ok(out) = std::env::var("HADRON_DUMP") {
                                let ours = [&expected.0[..], &expected.1[..]].concat();
                                let path = format!("{out}/{frame:05}_nous.png");
                                image::save_buffer(&path, &ours, 256, 384, image::ColorType::Rgba8)
                                    .expect("image écrite");
                            }
                        }
                        self.differ.push(frame);
                    }
                }
                (None, _) if loaded => self.late += 1,
                _ => {}
            }
            self.frame += 1;
        }
        if tours.get(i + 1).is_none_or(|n| n.rank == 0) {
            // La séance finie : la suivante repart de son premier tour.
            self.first_tour = i + 1;
            self.frame = tours.get(i + 1).map_or(i64::MAX, |n| n.image);
            self.shown.clear();
        }
    }

    pub fn report(&self) {
        eprintln!(
            "captures du Garage : {} identiques, {} différentes {:?} ; {} non jugées (un échange en retard : le chargement de la console)",
            self.same,
            self.differ.len(),
            &self.differ[..self.differ.len().min(20)],
            self.late
        );
    }
}

#[test]
#[ignore = "lent (≈ 81 s dans la batterie complète, le juge et son témoin) : --include-ignored à la clôture d'une étape"]
fn customize_plays_in_one_loop() {
    let Some((same, differ, _, _, seconds_differ)) = play(&CUSTOMIZE) else {
        return;
    };
    assert!(same > 5000, "trop peu de captures comparées");
    assert!(differ.is_empty(), "captures de Customize différentes");
    // Le témoin, dans le même passage : la seconde image d'un tour montrée à la place de la
    // première fait échouer plus de mille captures.
    eprintln!("témoin, secondes images : {seconds_differ} captures différentes");
    assert!(seconds_differ > 500, "le témoin passe");
}
