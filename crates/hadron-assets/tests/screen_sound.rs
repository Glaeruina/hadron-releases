//! Intermède « le son des écrans » : les sons demandés par nos écrans, comparés tour par tour à
//! ceux du jeu (relevé `tools/bizhawk-lua/screens_sound.py` → `traces/sound_screens/<film>/`,
//! lignes `sC` (son commun) et `sU` (son rythmé) de l'outil HadronSound).

use hadron_sim::part_view::{ModelMusic, SoundStep};
use hadron_sim::sound::SoundRequest;

use crate::common::dumped_saved_game;
use crate::files::{repo_root, rom};
use crate::map_walk::{pad_of, setup_with};

/// Le départ des films de la carte (`explo-map.State`) : l'image 1011 de l'émulateur.
const MAP_START: i64 = 1011;

/// Le nom de la musique que demande la maquette des menus sur la fiche `sheet`, avec le
/// diorama porté de la sauvegarde du développeur (`DIO00_2`, celui des films du Garage).
pub(crate) fn model_music_name(sheet: ModelMusic) -> String {
    let rom = rom().expect("ROM");
    let file = match sheet {
        ModelMusic::Worn => "DIO00_2".to_owned(),
        ModelMusic::Parts => "DIO_PARTS".to_owned(),
        ModelMusic::Brush => "DIO_BRUSH".to_owned(),
        // Les lignes de la liste des dioramas sont dans l'ordre de leur catalogue.
        ModelMusic::Line(n) => hadron_assets::diorama_files(rom)[n].clone(),
    };
    hadron_assets::diorama_music(rom, &file).expect("fiche du diorama")
}

/// Un pas de son du Garage tel que le relevé l'écrit : le nom de la musique (`sM`), `push` ou
/// `pop` (`sK`).
/// Les autres demandes (les sons d'ambiance des maquettes) ne sont pas jugées ici (`None`).
fn step_name(step: SoundStep) -> Option<String> {
    Some(match step {
        SoundStep::Music(m) => model_music_name(m),
        SoundStep::Push => "push".to_owned(),
        SoundStep::Pop => "pop".to_owned(),
        SoundStep::Request(_) | SoundStep::Unmount => return None,
    })
}

/// Les empilements de `GameFlowLoop` (`0x0202B774`, `0x0202B790`) : faits par le client autour
/// du Garage, pas par la scène.
const FLOW_STACK_CALLS: [&str; 2] = ["0202B774", "0202B790"];

/// Nos musiques d'une séance du Garage, tour par tour, pour [`music_matches`].
pub(crate) struct MusicLog {
    start: i64,
    end: i64,
    out: Vec<((i64, i64), String)>,
}

impl MusicLog {
    /// La séance créée à l'image `start` (ligne `V`).
    pub(crate) fn new(start: i64) -> Self {
        Self {
            start,
            end: start,
            out: Vec::new(),
        }
    }

    /// Le tour `k`, relevé à l'image `image` (le suivant à `next`, s'il y en a un) : ses
    /// musiques ; le premier tour rend aussi celles de la mise en place.
    pub(crate) fn add(&mut self, k: usize, image: i64, next: Option<i64>, steps: &[SoundStep]) {
        let from = if k == 0 { self.start } else { image };
        self.end = next.unwrap_or(image + 2);
        let names = steps
            .iter()
            .filter_map(|&m| Some(((from, self.end), step_name(m)?)));
        self.out.extend(names);
    }

    /// Le juge, contre le relevé `film`.
    pub(crate) fn check(&self, film: &str, what: &str) {
        if let Some(m) = music_matches(film, (self.start, self.end), &self.out) {
            eprintln!("{what} : {m} musiques identiques au jeu");
        }
    }
}

/// Compare nos pas de son d'une séance du Garage (`ours` : les images de chaque tour,
/// `[début, fin)`, et ses pas) à ceux du relevé `film` (lignes `sM`, `PlaySoundA`, et `sK`, la
/// pile, sauf celle de `GameFlowLoop`) tombés pendant la séance (`span` : du début de son premier tour à la fin du dernier) :
/// mêmes noms, même ordre, même tour. Rend le nombre de musiques ; `None` sans relevé.
pub(crate) fn music_matches(
    film: &str,
    (first, last): (i64, i64),
    ours: &[((i64, i64), String)],
) -> Option<usize> {
    let path = repo_root().join(format!("traces/sound_screens/{film}/sound.log"));
    let text = std::fs::read_to_string(&path).ok()?;
    let game: Vec<(i64, String)> = text
        .lines()
        .filter_map(|line| {
            let f: Vec<&str> = line.split(';').collect();
            let image = f.get(2)?.parse::<i64>().ok()? - MAP_START;
            let kept = f[0] == "sM" || (f[0] == "sK" && !FLOW_STACK_CALLS.contains(f.last()?));
            (kept && (first..=last).contains(&image)).then(|| (image, f[3].to_owned()))
        })
        .collect();
    // La fin d'un tour comprise : un tour qui charge des fichiers déborde sur l'image où le
    // suivant commence (les chargements figent l'ARM9).
    for (k, (((from, to), o), (image, g))) in ours.iter().zip(&game).enumerate() {
        assert!(
            o == g && (from..=to).contains(&image),
            "{film} : musique n° {k} : nous {o:?} au tour des images {from} à {to}, jeu {g:?} \
             à l'image {image}"
        );
    }
    assert_eq!(
        ours.len(),
        game.len(),
        "{film} : nombre de musiques ; jeu {game:?}"
    );
    Some(ours.len())
}

/// Les sons communs et rythmés du relevé `film`, avec leur image (comptée depuis `start`).
fn heard(film: &str, start: i64) -> Option<Vec<(i64, SoundRequest)>> {
    let path = repo_root().join(format!("traces/sound_screens/{film}/sound.log"));
    let Ok(text) = std::fs::read_to_string(&path) else {
        eprintln!("{} absent : test ignoré.", path.display());
        return None;
    };
    let mut out = Vec::new();
    for line in text.lines() {
        let f: Vec<&str> = line.split(';').collect();
        let image = || f[2].parse::<i64>().expect("image") - start;
        let n = |k: usize| f[k].parse::<i64>().expect("nombre");
        match f[0] {
            "sC" => out.push((image(), SoundRequest::Screen(n(3) as u8))),
            "sU" => out.push((
                image(),
                SoundRequest::Cue {
                    mode: n(3) as u8,
                    arc: n(4) as u8,
                    index: n(5) as u16,
                },
            )),
            _ => {}
        }
    }
    Some(out)
}

/// Nos sons, avec les images du tour qui les a demandés : `[début, début du suivant)`.
type Ours = Vec<((i64, i64), SoundRequest)>;

/// La carte rejouée sur le carnet `film` (les icônes permises d'après la sauvegarde
/// relevée) : nos sons. Quand notre carte part, le carnet saute l'écran ouvert (plus de 100
/// images) et la carte revient (`come_back`), comme dans `system_map.rs`.
/// Rend nos sons et les images de chaque tour de la carte (le tour du départ compté pour 2
/// images : le reste du saut est l'écran ouvert).
fn map_sounds(film: &str) -> Option<(Ours, Vec<(i64, i64)>)> {
    let (mut field, tours) = setup_with(film)?;
    field.menu.enabled = dumped_saved_game(rom()?).map_or([true; 7], |s| s.menu_enabled);
    let (mut out, mut windows) = (Vec::new(), Vec::new());
    for pair in tours.windows(2) {
        let (now, next) = (&pair[0], &pair[1]);
        let left = field.tour(next.keys, next.tick.unwrap_or(now.since));
        let gap = next.image - now.image > 100;
        assert_eq!(
            left, gap,
            "{film}, image {} : la carte part / le carnet saute",
            now.image
        );
        let window = (now.image, if gap { now.image + 2 } else { next.image });
        windows.push(window);
        out.extend(field.sounds.iter().map(|&s| (window, s)));
        if left {
            field.come_back(next.keys, 2);
            field.pad = pad_of(next);
        }
    }
    Some((out, windows))
}

/// Compare nos sons de la carte à ceux du relevé `film`, pendant les tours de la carte : mêmes
/// sons, même ordre, demandés pendant le même tour (le jeu peut finir un tour de 2 images dans
/// la seconde) ; rend le nombre de sons.
fn map_matches(tours: &str, film: &str) -> Option<usize> {
    let (ours, windows) = map_sounds(tours)?;
    let game: Vec<_> = heard(film, MAP_START)?
        .into_iter()
        .filter(|&(image, _)| windows.iter().any(|&(a, b)| (a..b).contains(&image)))
        .collect();
    for (k, (&((from, to), o), &(image, g))) in ours.iter().zip(&game).enumerate() {
        assert!(
            o == g && (from..to).contains(&image),
            "{film} : son n° {k} différent : nous {o:?} au tour des images {from} à {to}, jeu \
             {g:?} à l'image {image}"
        );
    }
    assert_eq!(ours.len(), game.len(), "{film} : nombre de sons");
    Some(ours.len())
}

#[test]
fn the_map_sounds_match_the_game() {
    for (tours, film) in [
        ("traces/map/film/map_film.log", "map_walk"),
        ("traces/menus/save/map_film.log", "save"),
        ("traces/menus/exit/map_film.log", "exit"),
        ("traces/menus/exit_save/map_film.log", "exit_save"),
        ("traces/menus/system_map/map_film.log", "system"),
        ("traces/menus/items_map/map_film.log", "items"),
        ("traces/menus/notes_map/map_film.log", "notes"),
        ("traces/menus/battle_map/map_film.log", "battle_data"),
    ] {
        if let Some(n) = map_matches(tours, film) {
            eprintln!("{film} : {n} sons de la carte identiques au jeu");
        }
    }
}

/// La musique de la ville du parc lue dans la table des cartes : celle que le jeu lance en y
/// entrant (`sB` de `AdvMapPlayBgm` dans `title_passages`).
#[test]
fn the_park_town_music_is_read_from_the_map_table() {
    let Some(rom) = rom() else { return };
    assert_eq!(
        hadron_assets::map_music(rom, 0).expect("table des cartes"),
        17
    );
}

/// La musique d'avant le combat (`SEQ_PREBATTLE`, 42), empilée, puis rendue à `request` ; rend
/// l'image du premier son après la demande (jusqu'à 30 images), la musique arrêtée après
/// `stop_after` images si donné.
fn first_sound_after(request: SoundRequest, stop_after: Option<u32>) -> Option<u32> {
    use hadron_sim::sound::Music;
    let rom = rom()?;
    let mut s = hadron_assets::BattleSound::screens(rom).expect("son");
    let mut out = Vec::new();
    s.turn_frames(
        &[SoundRequest::SetLoad(2), SoundRequest::Bgm(42)],
        2,
        &mut out,
    )
    .unwrap();
    let stop = [
        SoundRequest::BgmPush,
        SoundRequest::Music(Music::Stop { fade: 0 }),
    ];
    s.turn_frames(&stop, 2, &mut out).unwrap();
    for _ in 0..20 {
        s.turn_frames(&[], 2, &mut out).unwrap();
    }
    let mut first = None;
    for frame in 0..30 {
        let mut o = Vec::new();
        let requests = match frame {
            0 => vec![request],
            f if Some(f) == stop_after => vec![SoundRequest::Music(Music::Stop { fade: 0 })],
            _ => vec![],
        };
        s.turn_frames(&requests, 1, &mut o).unwrap();
        if first.is_none() && o.iter().any(|p| p[0] != 0 || p[1] != 0) {
            first = Some(frame);
        }
    }
    first
}

/// Défaut 6 de l'essai du jour 1 (EXP-073) : la musique dépilée juste après un KO ne part
/// qu'au bout de 14 images ; arrêtée 12 images plus tard (la scène de fin), elle ne s'entend
/// pas. Témoin : le dépilement ordinaire s'entend dès l'image suivante.
#[test]
fn the_music_resumed_after_a_ko_stays_silent_until_stopped() {
    use hadron_sim::sound::Music;
    if rom().is_none() {
        return;
    }
    let late = SoundRequest::Music(Music::ResumeAfterKo);
    assert_eq!(
        first_sound_after(late, Some(12)),
        None,
        "coupée avant de partir"
    );
    assert_eq!(
        first_sound_after(late, None),
        Some(14),
        "partie après son délai"
    );
    let now = SoundRequest::Music(Music::Resume);
    assert_eq!(
        first_sound_after(now, None),
        Some(1),
        "le dépilement ordinaire"
    );
}
