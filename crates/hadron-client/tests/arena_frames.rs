//! Notre scène dessinée par la puce imitée (`hadron_client::software`), contre le jeu, dans
//! d'autres arènes que celle du garage (Phase 9, EXP-038, palier 4).
//!
//! Image : `software_frames.rs` a montré que notre dessin est celui du jeu au pixel près dans
//! l'arène de test. Ici, on tourne le même petit film (les jambes Standard : marche, sauts,
//! airdash) dans d'autres décors, et on compare chaque image à la capture de BizHawk.
//!
//! Films : `tools/bizhawk-lua/arena_shots.lua` (option `ARENAS` de `pickup_film.lua`) : le garage
//! charge une autre arène (nom de la fiche réécrit au vol), son lancement depuis le cube compris ;
//! le film commence une fois les deux Robos sortis (caméra du combat : mode 4, ou 6 dans une
//! rue), l'IA de l'adversaire muette. Captures `traces/shots/leg_leg001_<arène>_<image>.png`.
//!
//! Pour chaque arène : le film est rejoué par notre simulation (on vérifie au passage que notre
//! Robo et notre caméra restent ceux du jeu, pas par pas) ; chaque pas est dessiné par
//! `SoftwareScene`, préparée comme dans le client (`load_fight`), puis comparé à la capture la
//! plus proche (le dessin d'un pas commencé à l'image N est à l'écran aux images N + 3 et
//! N + 4, EXP-038), en couleurs de la puce (6 bits par canal). Chaque écart est classé :
//! - **fond 2D** : là où notre pixel n'est pas entièrement opaque (le fond 2D et les bords
//!   anticrénelés mélangés par la 2D ne sont pas imités) ;
//! - **HUD 2D** : sur un de nos pixels opaques, un pixel du jeu aux trois canaux pairs (la 2D
//!   n'a que 5 bits par canal, `c5 << 1` dans les captures `[DS][CONFIRMÉ EXP-038]` pour
//!   BizHawk) : sans doute le HUD posé par-dessus la 3D (un écart de la 3D y tombe aussi une
//!   fois sur huit) ;
//! - **texture animée** (arènes de [`SCROLLING`]) : un écart sur un pixel que changent nos
//!   matériaux à texture animée (tapis, lave : leur texture défile, chez nous aussi depuis
//!   EXP-047) ;
//! - **autre** : le reste, un écart de la 3D.
//!
//! Le test n'échoue que sur des écarts « autre » nets et non expliqués (voir [`KNOWN`]) ; il
//! imprime les chiffres. Planches (jeu | nous | écarts) dans `CARGO_TARGET_TMPDIR`.
//!
//! Calage : l'état du jeu au début du film (poussée du sol, réacteurs, interrupteur, horloges
//! du décor) vient de l'en-tête de départ du relevé (`#;départ`, [`Start`] ; intermède
//! « ménage et optimisation », palier 4) ; avant le film, notre scène dessine 30 fois à vide
//! pour que le décor qui s'efface atteigne son alpha (les Robos y sont restés immobiles).
//!
//! Variables : `HADRON_ARENA_ONLY=stage013` (une seule arène), `HADRON_ARENA_DEBUG=1` (décor
//! qui s'efface, rayon de la caméra, animation, regard, réaction et PV de notre Robo, pas par
//! pas).
//!
//! Écran entier (EXP-040, palier B) : pour les images dont l'état 2D du jeu a été relevé
//! (`traces/probe2d/leg_leg001_<arène>_<N>/`, `tools/bizhawk-lua/probe2d.lua`), notre image 3D
//! du pas qui tombe sur la capture N + 1 est posée par notre moteur 2D A
//! (`hadron_raster::engine2d`) sur le fond et le HUD du jeu, et l'écran du haut entier est
//! comparé à la capture du relevé (voir [`full_top_screen`]).
//!
//! Sans ROM ou sans film, l'arène est sautée.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use hadron_client::film::film_training;
use hadron_client::setup::{Fight, Setup, load_fight};
use hadron_client::software::{DrawList, SoftwareScene};
use hadron_difftest::{Film, Start};
use hadron_raster::engine2d::{Engine, Memory, Registers, Unit};
use hadron_raster::render::Image;
use hadron_sim::training::ArenaGate;

use crate::assets_common::par_map;

use crate::files::{repo_root, rom};

/// Les films : l'arène, et ce qui la distingue. Les quatre premières : EXP-038, palier 4 ; les
/// suivantes : les arènes à textures ou matériaux animés (EXP-047, relevé 2 : `arena_shots.lua`
/// en 5 instances), avec leurs animations du décor (squelette, visibilité, texture, matériau).
const FILMS: [(&str, &str); 24] = [
    ("stage030", "rue, sans cube, faces penchées"),
    ("stage009", "lave, lancement depuis le cube"),
    ("stage013", "glace et caisses de glace, cube"),
    ("stage015", "tapis et muret mobile (décor animé), cube"),
    ("stage017", "squelette, texture et matériau animés"),
    ("stage022", "texture et matériau animés"),
    ("stage024", "texture animée, tapis"),
    ("stage025", "squelette et texture animés"),
    (
        "stage027",
        "squelette, visibilité et texture animés, piliers de feu",
    ),
    ("stage028", "squelette et texture animés"),
    ("stage032", "squelette et texture animés"),
    (
        "stage033",
        "squelette, visibilité et texture animés, rivière et bûches",
    ),
    ("stage034", "squelette et texture animés, dangers montants"),
    ("stage036", "squelette et texture animés"),
    ("stage040", "texture animée"),
    ("stage043", "squelette et texture animés"),
    ("stage044", "squelette et texture animés"),
    ("stage045", "squelette et texture animés"),
    ("stage046", "texture animée"),
    ("stage014", "bloc qui descend (msh_push)"),
    ("stage035", "blocs msh_push"),
    ("stage042", "blocs msh_push"),
    // Objets du décor qui tournent en avançant (rotation animée des collisions).
    (
        "stage011",
        "squelette animé, objets qui tournent en avançant",
    ),
    (
        "stage012",
        "squelette animé, objets qui tournent en avançant",
    ),
];

/// Les arènes à blocs `msh_push` (`hadron stages`, familles d'os).
fn has_lifts(arena: &str) -> bool {
    matches!(arena, "stage014" | "stage035" | "stage042")
}

/// Les écarts « autre » compris, par arène : (première image de la capture, dernière, raison).
/// Un pas dont la capture tombe dans un de ces intervalles n'est pas compté contre le test.
/// (`stage043`, captures 5766 à 5770 : notre Robo frappé par l'acide, dessiné tourné ; c'était
/// le regard au départ du DOWN de lave, corrigé dans EXP-052.)
const KNOWN: &[(&str, u32, u32, &str)] = &[(
    "stage030",
    4545,
    4551,
    "sans doute `KABE_HIT` : notre Robo rebondit en l'air contre un mur à l'image 4542 \
         (élan x de −8 143 à +4 072) ; le jeu dessine 4 pas une traînée jaune verticale à côté \
         de lui, effet que `software` ne dessine pas (comme dans `software_frames`)",
)];

/// Les arènes dont des textures défilent à l'écran, et leurs matériaux animés : l'animation
/// de matrice de texture du décor (`stg.nsbta`) nomme, dans `stage015`, `mat_belt1` (les
/// tapis : flèches et bords qui défilent) et `mat_dmg1` (la lave au bout des tapis) `[CRA]`
/// (noms lus dans le fichier). Chaque pas est dessiné une seconde fois sans les morceaux de ces
/// matériaux ; les pixels qui changent forment le masque (classe « texture animée », comptée à
/// part). Depuis EXP-047 (palier 1), ces textures défilent aussi chez nous, à l'horloge du
/// décor : plus aucun écart de cette classe sur les pas propres (731 808 pixels avant) ; le
/// masque reste pour mesurer.
const SCROLLING: &[(&str, &[&str])] = &[("stage015", &["mat_belt1", "mat_dmg1"])];

/// Au-delà de ce nombre de pixels « autre » sur un pas propre, l'écart est « net ».
const SHARP: usize = 30;

/// Le chemin du film et le début du chemin de ses captures.
fn paths(arena: &str) -> (String, String) {
    (
        format!("traces/shots/leg_leg001_{arena}.log"),
        format!("traces/shots/leg_leg001_{arena}_"),
    )
}

/// Nos PV dans le jeu (`S + 0x34`) à l'entrée de notre `UpdateRobo`, par image (lignes
/// `Hp;image;nous;lui` de `pickup_film.lua`, EXP-052) ; vide pour un film plus ancien.
fn game_hp(text: &str) -> BTreeMap<u32, i32> {
    text.lines()
        .filter_map(|line| {
            let mut f = line.split(';');
            if f.next()? != "Hp" {
                return None;
            }
            Some((f.next()?.parse().ok()?, f.next()?.parse().ok()?))
        })
        .collect()
}

/// La comparaison d'une image à une capture.
#[derive(Clone, Copy, Debug, Default)]
struct PixelReport {
    /// Nos pixels 3D (alpha > 0), dont identiques ; nos pixels opaques, dont identiques.
    lit: usize,
    lit_same: usize,
    opaque: usize,
    opaque_same: usize,
    /// Écarts classés : fond 2D, HUD 2D, texture animée, autre.
    background: usize,
    hud: usize,
    scrolled: usize,
    other: usize,
    /// Le rectangle des écarts « autre » (x0, y0, x1, y1), s'il y en a.
    other_box: Option<[usize; 4]>,
}

impl PixelReport {
    fn add(&mut self, r: &PixelReport) {
        self.lit += r.lit;
        self.lit_same += r.lit_same;
        self.opaque += r.opaque;
        self.opaque_same += r.opaque_same;
        self.background += r.background;
        self.hud += r.hud;
        self.scrolled += r.scrolled;
        self.other += r.other;
    }
}

/// L'écart d'un pixel, en crans de 6 bits (le plus grand des trois canaux).
fn delta(g: &[u8], o: &[u8]) -> u8 {
    (0..3)
        .map(|c| (g[c] >> 2).abs_diff(o[c] >> 2))
        .max()
        .unwrap_or(0)
}

/// La classe de l'écart du pixel `i` : 0 identique, 1 fond 2D, 2 HUD 2D, 3 autre, 4 texture
/// animée (`mask` : le masque des textures animées, s'il y en a).
fn class(game: &[u8], ours: &[u8], mask: Option<&[bool]>, i: usize) -> u8 {
    let (g, o) = (&game[4 * i..4 * i + 3], &ours[4 * i..4 * i + 3]);
    if delta(g, o) == 0 {
        0
    } else if ours[4 * i + 3] != 255 {
        1
    } else if g.iter().all(|c| (c >> 2) & 1 == 0) {
        2
    } else if mask.is_some_and(|m| m[i]) {
        4
    } else {
        3
    }
}

fn pixels(game: &[u8], ours: &[u8], mask: Option<&[bool]>) -> PixelReport {
    let mut r = PixelReport::default();
    for i in 0..256 * 192 {
        let alpha = ours[4 * i + 3];
        let k = class(game, ours, mask, i);
        if alpha != 0 {
            r.lit += 1;
            r.lit_same += usize::from(k == 0);
        }
        if alpha == 255 {
            r.opaque += 1;
            r.opaque_same += usize::from(k == 0);
        }
        match k {
            1 => r.background += 1,
            2 => r.hud += 1,
            4 => r.scrolled += 1,
            3 => {
                r.other += 1;
                let (x, y) = (i % 256, i / 256);
                let b = r.other_box.get_or_insert([x, y, x, y]);
                *b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)];
            }
            _ => {}
        }
    }
    r
}

/// Une planche : jeu | nous | écarts (gris : identique ; bleu : fond 2D ; jaune : HUD 2D ;
/// violet : texture animée ; rouge : autre).
fn sheet(game: &[u8], ours: &[u8], mask: Option<&[bool]>) -> Vec<u8> {
    let mut out = vec![0u8; 3 * 256 * 192 * 4];
    for i in 0..256 * 192 {
        let (g, o) = (&game[4 * i..4 * i + 3], &ours[4 * i..4 * i + 3]);
        let diff = match class(game, ours, mask, i) {
            0 => {
                let grey = ((u16::from(g[0]) + u16::from(g[1]) + u16::from(g[2])) / 9) as u8;
                [grey; 3]
            }
            1 => [0, 0, 160],
            2 => [200, 180, 0],
            4 => [150, 0, 150],
            _ => [255, 0, 0],
        };
        let (x, y) = (i % 256, i / 256);
        for (panel, px) in [[g[0], g[1], g[2]], [o[0], o[1], o[2]], diff]
            .iter()
            .enumerate()
        {
            let j = 4 * (y * 768 + panel * 256 + x);
            out[j..j + 3].copy_from_slice(px);
            out[j + 3] = 255;
        }
    }
    out
}

fn save_sheet(path: &Path, game: &[u8], ours: &[u8], mask: Option<&[bool]>) {
    image::save_buffer(
        path,
        &sheet(game, ours, mask),
        768,
        192,
        image::ExtendedColorType::Rgba8,
    )
    .expect("planche");
}

/// Un gros plan de la planche autour du rectangle `b` (bordé de 8 pixels), agrandi 4 fois :
/// jeu | nous | écarts, côte à côte.
fn save_zoom(path: &Path, game: &[u8], ours: &[u8], mask: Option<&[bool]>, b: [usize; 4]) {
    let full = sheet(game, ours, mask);
    let (x0, y0) = (b[0].saturating_sub(8), b[1].saturating_sub(8));
    let (x1, y1) = ((b[2] + 9).min(256), (b[3] + 9).min(192));
    let (w, h, k) = (x1 - x0, y1 - y0, 4);
    let width = 3 * w * k + 8;
    let mut out = vec![255u8; width * h * k * 4];
    for panel in 0..3 {
        for y in 0..h * k {
            for x in 0..w * k {
                let src = 4 * ((y0 + y / k) * 768 + panel * 256 + x0 + x / k);
                let dst = 4 * (y * width + panel * (w * k + 4) + x);
                out[dst..dst + 4].copy_from_slice(&full[src..src + 4]);
            }
        }
    }
    image::save_buffer(
        path,
        &out,
        width as u32,
        (h * k) as u32,
        image::ExtendedColorType::Rgba8,
    )
    .expect("gros plan");
}

/// Pour chaque pas du film, dans l'ordre : l'image de son début (la ligne `C` de notre
/// caméra qui l'ouvre) et son image `Td`, la première ligne `Td;image` qui suit (le tour entre
/// dans `ArenaAnimStep` : le processeur a fini d'envoyer son dessin ; intermède, palier 4).
/// Rangé par rang et non par image : deux pas peuvent commencer à la même image
/// (`stage032`, image 5155 : le jeu rattrape un retard).
fn drawn_frames(text: &str) -> Vec<(u32, Option<u32>)> {
    let ours = hadron_difftest::our_camera(text);
    let mut drawn: Vec<(u32, Option<u32>)> = Vec::new();
    for line in text.lines() {
        let mut f = line.split(';');
        match (f.next(), f.next(), f.next()) {
            (Some("C"), Some(frame), camera) if camera == ours => {
                drawn.push((frame.parse().expect("image"), None));
            }
            (Some("Td"), Some(frame), _) => {
                if let Some((_, td @ None)) = drawn.last_mut() {
                    *td = frame.parse().ok();
                }
            }
            _ => {}
        }
    }
    drawn
}

/// L'image du premier tour de la phase 5, s'il y en a un.
fn first_fight(text: &str) -> Option<u32> {
    text.lines().find_map(|l| {
        let f: Vec<&str> = l.split(';').collect();
        (f.len() == 4 && f[0] == "Ph" && f[3] == "5")
            .then(|| f[1].parse().ok())
            .flatten()
    })
}

/// L'écran du haut entier comparé à la capture (EXP-040, palier B) : identiques, puis écarts
/// sur notre 3D opaque, sur notre 3D d'alpha 1 à 30, sur la 2D seule.
#[derive(Clone, Debug, Default)]
struct ScreenReport {
    same: usize,
    opaque3d: usize,
    partial3d: usize,
    only2d: usize,
    /// La planche (jeu | nous | écarts), 768 × 192 RGBA.
    sheet: Vec<u8>,
}

/// Notre image 3D `image3d` posée par notre moteur 2D A sur l'état 2D du jeu relevé à la fin
/// de l'image `shot_frame − 1` (le relevé `traces/probe2d/leg_leg001_<arène>_<N>/`, s'il
/// existe), comparée pixel par pixel à l'écran du haut de sa capture (`shot.png`, image N + 1).
/// Avec la planche (jeu | nous | écarts : gris identique, rouge sur notre 3D opaque, orange
/// sur notre 3D partielle, bleu sur la 2D seule).
fn full_top_screen(
    root: &Path,
    arena: &str,
    shot_frame: u32,
    image3d: &Image,
) -> Option<ScreenReport> {
    let dir = root.join(format!(
        "traces/probe2d/leg_leg001_{arena}_{}",
        shot_frame.checked_sub(1)?
    ));
    let read = |name: &str| std::fs::read(dir.join(name)).ok();
    let shot = image::open(dir.join("shot.png"))
        .ok()?
        .to_rgba8()
        .into_raw();
    let (pal, oam) = (read("pal.bin")?, read("oam.bin")?);
    let (bg, obj) = (read("bg_a.bin")?, read("obj_a.bin")?);
    let engine = Engine {
        unit: Unit::A,
        enabled: true,
        registers: Registers::from_bytes(Unit::A, &read("regs_A.bin")?),
        memory: Memory {
            palette: pal.get(..0x400)?,
            oam: oam.get(..0x400)?,
            bg_vram: &bg,
            obj_vram: &obj,
            bg_ext_palettes: &[],
            obj_ext_palettes: &[],
        },
        layer3d: Some(image3d),
    };
    let ours = engine.draw().to_rgba8();
    let mut r = ScreenReport::default();
    let mut out = vec![0u8; 3 * 256 * 192 * 4];
    for i in 0..256 * 192 {
        let (g, o) = (&shot[4 * i..4 * i + 3], &ours[4 * i..4 * i + 3]);
        let diff = if g == o {
            r.same += 1;
            let grey = ((u16::from(g[0]) + u16::from(g[1]) + u16::from(g[2])) / 9) as u8;
            [grey; 3]
        } else {
            match (image3d.pixels[i] >> 24) & 0x1F {
                31 => {
                    r.opaque3d += 1;
                    [255, 0, 0]
                }
                0 => {
                    r.only2d += 1;
                    [0, 80, 255]
                }
                _ => {
                    r.partial3d += 1;
                    [255, 160, 0]
                }
            }
        };
        let (x, y) = (i % 256, i / 256);
        for (panel, px) in [[g[0], g[1], g[2]], [o[0], o[1], o[2]], diff]
            .iter()
            .enumerate()
        {
            let j = 4 * (y * 768 + panel * 256 + x);
            out[j..j + 3].copy_from_slice(px);
            out[j + 3] = 255;
        }
    }
    r.sheet = out;
    Some(r)
}

/// Le HUD d'un pas : OAM du haut, OAM du bas, écran du bas (RGBA).
type Hud = ([[u16; 4]; 128], [[u16; 4]; 128], Vec<u8>);

/// Notre HUD contre l'état 2D relevé (`oam.bin` : 128 cases du haut puis 128 du bas) et la
/// capture du bas : `None` s'il est identique, sinon ce qui diffère. En haut, les cases servies
/// hors OBJ tournés (« START Back »), dans l'ordre ; en bas, les 63 cases du HUD (attribut 0
/// seul pour les vides) et l'écran entier.
fn hud_matches(hud: &Hud, oam: &[u8], bottom_shot: &[u8]) -> Option<String> {
    let entry = |base: usize, i: usize| -> [u16; 3] {
        std::array::from_fn(|k| {
            let at = base + 8 * i + 2 * k;
            u16::from_le_bytes([oam[at], oam[at + 1]])
        })
    };
    let labels = |e: &dyn Fn(usize) -> [u16; 3]| -> Vec<[u16; 3]> {
        (40..126)
            .map(e)
            .filter(|w| w[0] != 0x00C0 && w[0] & 0x300 != 0x300)
            .collect()
    };
    let (top, bottom, image) = hud;
    let ours = labels(&|i| [top[i][0], top[i][1], top[i][2]]);
    let theirs = labels(&|i| entry(0, i));
    if ours != theirs {
        return Some(format!(
            "étiquettes : {} cases chez nous, {} dans le jeu",
            ours.len(),
            theirs.len()
        ));
    }
    for (i, ours) in bottom.iter().enumerate().take(67).skip(4) {
        let game = entry(1024, i);
        let same = if game[0] == 0x00C0 {
            ours[0] == 0x00C0
        } else {
            ours[..3] == game
        };
        if !same {
            return Some(format!(
                "OAM du bas, case {i} : nous {:04X?}, jeu {game:04X?}",
                &ours[..3]
            ));
        }
    }
    let differ = (0..256 * 192)
        .filter(|&i| image[4 * i..4 * i + 3] != bottom_shot[4 * i..4 * i + 3])
        .count();
    (differ != 0).then(|| format!("écran du bas : {differ} pixels"))
}

/// Le bilan d'une arène.
#[derive(Default)]
struct ArenaReport {
    steps: usize,
    /// Premier pas où notre Robo ou notre caméra quitte ceux du jeu (image), et combien.
    first_sim_gap: Option<u32>,
    sim_gaps: usize,
    camera_gaps: usize,
    /// Pas dont nos PV sont comparés à ceux du jeu (lignes `Hp`, EXP-052), et ceux qui
    /// diffèrent.
    hp_checked: usize,
    hp_gaps: usize,
    shots: usize,
    total: PixelReport,
    /// Pas propres (simulation identique, sans réacteurs) : nombre, sans aucun écart « autre ».
    clean: usize,
    clean_no_other: usize,
    clean_total: PixelReport,
    /// Pas propres à écart « autre » net, non expliqué : (autre, image du pas, capture, boîte).
    sharp: Vec<(usize, u32, u32, Option<[usize; 4]>)>,
    /// Pas avec les réacteurs : nombre, pixels « autre ».
    jets: (usize, usize),
    /// Pas dessinés avec un bloc `msh_push` en route (EXP-047, palier 3).
    lift_steps: usize,
    /// Pas expliqués par [`KNOWN`] : nombre, pixels « autre ».
    known: (usize, usize),
}

/// Le masque des textures animées ([`SCROLLING`]) : les pixels de `image` (le dessin de
/// `list`) qui changent quand on dessine la même liste sans les morceaux de l'arène faits des
/// matériaux `materials` (dernier mot du nom du bloc).
fn scroll_mask(
    scene: &mut SoftwareScene,
    list: &DrawList,
    image: &[u8],
    materials: &[&str],
) -> Vec<bool> {
    let animated = |k: usize| {
        list.blocks.iter().any(|b| {
            b.range.contains(&k)
                && b.label.starts_with("arène")
                && b.label
                    .rsplit(' ')
                    .next()
                    .is_some_and(|m| materials.contains(&m))
        })
    };
    let bare = DrawList {
        polygons: list
            .polygons
            .iter()
            .enumerate()
            .filter(|&(k, _)| !animated(k))
            .map(|(_, a)| a.clone())
            .collect(),
        ..DrawList::default()
    };
    let without = scene.render(&bare).to_rgba8();
    // Un pixel = 4 octets (RGBA) : on compare les pixels entiers.
    let (ours, bare) = (image.as_chunks::<4>().0, without.as_chunks::<4>().0);
    ours.iter().zip(bare).map(|(a, b)| a != b).collect()
}

/// Notre liste porte-t-elle les réacteurs (image de leur animation pas encore connue) ?
fn has_jets(list: &DrawList) -> bool {
    list.blocks.iter().any(|b| b.label.contains("JET_"))
}

fn check_arena(root: &Path, rom: &hadron_rom::Rom, arena: &str, what: &str) -> Option<ArenaReport> {
    let (film_path, shots) = paths(arena);
    let Ok(text) = std::fs::read_to_string(root.join(&film_path)) else {
        eprintln!("{film_path} absent : {arena} sauté.");
        return None;
    };
    let film = match Film::parse(&text) {
        Ok(film) => film,
        Err(error) => panic!("{film_path} illisible : {error}"),
    };
    let game_hp = game_hp(&text);
    let setup = Setup {
        arena: arena.to_owned(),
        ..Setup::default()
    };
    let Fight {
        arena: stage,
        params,
        software,
        ..
    } = load_fight(rom, &setup).expect("combat");
    let mut scene: Box<SoftwareScene> = software.expect("scène logicielle");
    // Relevés pris depuis le garage, nom de l'arène réécrit : partie d'entraînement.
    scene.set_training();
    let mut training = film_training(&film, &params)
        .with_terrain(stage.terrain.clone())
        .with_arena(stage.motion.clone())
        .with_poser(stage.poser.clone());
    // La caméra de l'arène (EXP-036) : bornes du lacet, pas de vue REAR dans une rue
    // (`film_training` garde celles du garage).
    training.camera_params = params.venue.camera_params();
    training.rear_view = !params.venue.street;
    let fight_from = first_fight(&text);
    // L'état du jeu au début du premier pas (poussée du sol, réacteurs, interrupteur, horloges
    // du décor) : l'en-tête de départ du relevé (intermède « ménage et optimisation », palier 4).
    let start = Start::find(&text)
        .unwrap_or_else(|e| panic!("{film_path} : {e}"))
        .unwrap_or_else(|| {
            panic!("{film_path} : pas d'en-tête de départ (relevé d'avant le palier 4 de l'intermède : à refaire)")
        });
    start.apply(&mut training);
    if let Some(decor) = &training.arena.decor {
        eprintln!(
            "{arena} : décor animé, {} tours de combat avant le film, image {} sur {}",
            start.fight_turns, decor.frame, decor.clip.frame_count
        );
    }

    let scrolling = SCROLLING
        .iter()
        .find(|(a, _)| *a == arena)
        .map(|&(_, materials)| materials);
    let mut report = ArenaReport::default();
    let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let known = |shot: u32| {
        KNOWN
            .iter()
            .find(|(a, from, to, _)| *a == arena && (*from..=*to).contains(&shot))
    };
    let mut worst: Vec<(usize, u32, u32)> = Vec::new();
    // L'écran entier aux images relevées en 2D : capture → (pas retenu, bilan). Deux pas
    // peuvent viser la même capture : on garde celui qui lui ressemble le plus.
    let mut screens: BTreeMap<u32, (u32, ScreenReport)> = BTreeMap::new();
    let mut huds: BTreeMap<u32, Hud> = BTreeMap::new();
    let drawn = drawn_frames(&text);
    let mut next = 0;
    // Avant le film, les deux Robos sont restés immobiles au moins 30 pas (attente du script) :
    // le décor qui s'efface a eu le temps d'atteindre son alpha cible (±1 par dessin, 13
    // dessins de 31 à 18). Nos dessins partent de 31 : on les fait tourner à vide d'abord.
    // (Le film part en plein combat : pas des tours d'ouverture, où rien ne s'efface.)
    let steps = std::mem::replace(&mut training.steps, 1);
    for _ in 0..30 {
        scene.draw_list(&training);
    }
    training.steps = steps;
    let debug = std::env::var_os("HADRON_ARENA_DEBUG").is_some();
    if debug {
        let names: Vec<&str> = stage
            .terrain
            .world
            .objects
            .iter()
            .map(|o| o.name.as_str())
            .collect();
        eprintln!("{arena} : objets des collisions {names:?}");
    }
    while next < film.steps.len() {
        if training.arena_gate == ArenaGate::Closed
            && fight_from.is_some_and(|f| f <= film.steps[next].frame)
        {
            training.arena_gate = ArenaGate::OpensNextTurn;
        }
        if !film.play_tick(next, &mut training) {
            continue;
        }
        let step = film.steps[next].frame;
        let index = next;
        report.steps += 1;
        // Notre Robo et notre caméra à la fin du pas, contre le début du pas suivant du jeu.
        let mut sim_ok = true;
        if let (Some(game), Some(next_step)) =
            (film.game_ours.get(next + 1), film.steps.get(next + 1))
        {
            if training.mover.walker.position != *game {
                sim_ok = false;
                report.sim_gaps += 1;
            }
            let (ours, theirs) = (&training.camera, &next_step.camera);
            if ours.eye != theirs.eye || ours.target != theirs.target {
                sim_ok = false;
                report.camera_gaps += 1;
            }
            // Nos PV à la fin du tour (garage compris), contre ceux du jeu à l'entrée de notre
            // `UpdateRobo` du pas suivant (une image après sa ligne `C`, en général).
            let until = film.steps.get(next + 2).map_or(u32::MAX, |s| s.frame);
            if let Some((_, &hp)) = game_hp.range(next_step.frame..until).next() {
                report.hp_checked += 1;
                if training.health.hp != hp {
                    report.hp_gaps += 1;
                    eprintln!(
                        "{arena} : PV au pas {step} : nous {}, jeu {hp}",
                        training.health.hp
                    );
                }
            }
            if !sim_ok && report.first_sim_gap.is_none() {
                report.first_sim_gap = Some(step);
                eprintln!(
                    "{arena} : premier écart de la simulation au pas {next} (image {step}) : \
                     notre Robo {:?}, jeu {:?} ; œil {:?}, jeu {:?}",
                    training.mover.walker.position.raw(),
                    game.raw(),
                    ours.eye.raw(),
                    theirs.eye.raw()
                );
            }
        }
        let fade_before = scene.fade;
        let list = scene.draw_list(&training);
        let jets = has_jets(&list);
        if training
            .arena
            .lifts
            .iter()
            .any(|l| l.armed && l.counter >= 0)
        {
            report.lift_steps += 1;
        }
        if debug {
            let hit = training.terrain.as_ref().and_then(|t| {
                let hit = t
                    .world
                    .cast_ray(training.camera.eye, training.mover.walker.position)?;
                Some((hit.object, t.world.objects[hit.object].name.clone()))
            });
            eprintln!(
                "{arena} pas {step} : décor effacé {fade_before:?} → {:?}, rayon {hit:?}",
                scene.fade
            );
            // Notre Robo à la fin du pas : son animation, son regard, sa réaction, ses PV
            // (EXP-052 : le regard faux au départ d'un DOWN de lave).
            let a = &training.animator;
            eprintln!(
                "   animation {} horloge {} ; regard {:?} ; réaction {:?} ; PV {}",
                a.state,
                a.clock,
                a.look.raw(),
                training.mover.reaction,
                training.health.hp
            );
        }
        let image3d = scene.render(&list);
        let image = image3d.to_rgba8();
        // Le HUD de ce pas (étiquettes, écran du bas), gardé pour les captures relevées en 2D.
        scene.update_hud(&training);
        huds.insert(
            step,
            (
                scene.top_oam().expect("OAM du haut").entries,
                scene.bottom_oam().expect("OAM du bas").entries,
                scene.bottom_image().expect("écran du bas").to_vec(),
            ),
        );
        let scroll_mask =
            scrolling.map(|materials| scroll_mask(&mut scene, &list, &image, materials));
        let scroll_mask = scroll_mask.as_deref();
        next += 1;

        // La capture qui montre ce pas. Règle mesurée sur les 24 arènes (8 618 captures,
        // intermède, palier 4 ; H-061 réfutée) : le dessin se voit à partir de Td + 2 ou de
        // Td + 3 (Td : l'image où le tour entre dans `ArenaAnimStep`), pendant une ou deux
        // images ; l'une de ces deux captures le montre toujours, donc les deux doivent exister.
        // Pas de ligne Td ou capture manquante (fin du film : le dessin des derniers pas n'est
        // pas capturé) : pas comparé.
        let Some(&(start, td)) = drawn.get(index) else {
            continue;
        };
        assert_eq!(
            start, step,
            "{arena} : lignes Td hors d'ordre au pas {index}"
        );
        let Some(td) = td else {
            continue;
        };
        let shot_path = |frame: u32| root.join(format!("{shots}{frame}.png"));
        if !shot_path(td + 2).exists() || !shot_path(td + 3).exists() {
            continue;
        }
        let best = [td + 2, td + 3]
            .into_iter()
            .filter_map(|frame| {
                let shot = image::open(shot_path(frame)).ok()?.to_rgba8().into_raw();
                let r = pixels(&shot, &image, scroll_mask);
                Some((r, frame, shot))
            })
            .max_by_key(|(r, _, _)| r.opaque_same);
        let Some((r, shot_frame, shot)) = best else {
            continue;
        };
        report.shots += 1;
        report.total.add(&r);
        // L'écran entier : chaque capture relevée en 2D où ce pas peut être à l'écran (Td + 2
        // à Td + 4 : la 1re image, ou la 2de quand le dessin dure deux images).
        for capture in td + 2..=td + 4 {
            if let Some(full) = full_top_screen(root, arena, capture, &image3d)
                && screens
                    .get(&capture)
                    .is_none_or(|(_, b)| full.same > b.same)
            {
                screens.insert(capture, (step, full));
            }
        }
        // (Les pas avec les réacteurs sont comptés à part, mais comparés comme les autres
        // depuis EXP-050.)
        let clean = sim_ok && report.first_sim_gap.is_none();
        if jets {
            report.jets.0 += 1;
            report.jets.1 += r.other;
        } else if known(shot_frame).is_some() {
            report.known.0 += 1;
            report.known.1 += r.other;
        } else if clean {
            report.clean += 1;
            report.clean_no_other += usize::from(r.other == 0);
            report.clean_total.add(&r);
            if r.other > SHARP {
                report.sharp.push((r.other, step, shot_frame, r.other_box));
            }
        }
        worst.push((r.other, step, shot_frame));
        if step % 40 == 0 {
            save_sheet(
                &out.join(format!("arena-{arena}-{step}-{shot_frame}.png")),
                &shot,
                &image,
                scroll_mask,
            );
        }
        if r.other > SHARP {
            save_sheet(
                &out.join(format!("arena-{arena}-autre-{step}-{shot_frame}.png")),
                &shot,
                &image,
                scroll_mask,
            );
            if let Some(b) = r.other_box {
                save_zoom(
                    &out.join(format!("arena-{arena}-zoom-{step}-{shot_frame}.png")),
                    &shot,
                    &image,
                    scroll_mask,
                    b,
                );
            }
        }
    }
    worst.sort_unstable_by(|a, b| b.cmp(a));
    for (shot_frame, (step, s)) in &screens {
        let sheet = out.join(format!("arena-{arena}-ecran-{shot_frame}.png"));
        image::save_buffer(&sheet, &s.sheet, 768, 192, image::ExtendedColorType::Rgba8)
            .expect("planche");
        eprintln!(
            "   écran du haut entier, capture {shot_frame} (pas {step} : notre 3D + notre 2D) : \
             {} / 49 152 identiques ({:.3} %) ; écarts sur notre 3D opaque {}, 3D partielle \
             {}, 2D seule {}",
            s.same,
            100.0 * s.same as f64 / 49_152.0,
            s.opaque3d,
            s.partial3d,
            s.only2d
        );
    }
    // Aux images relevées en 2D, l'écran du haut entier doit être celui du jeu (EXP-040,
    // palier B : 10 / 10 dans `stage030` et `stage009`).
    // (Sauf aux captures d'un écart connu, `KNOWN`.)
    for (shot_frame, (_, s)) in screens.iter().filter(|(shot, _)| known(**shot).is_none()) {
        assert_eq!(
            s.same, 49_152,
            "{arena} : écran du haut entier de la capture {shot_frame} différent du jeu"
        );
    }
    // Et notre HUD (EXP-040, palier C) : étiquettes du haut, OAM et écran du bas, contre l'état
    // 2D relevé, au pas de la 3D (ou au pas d'avant : raté de cadence du jeu, voir
    // `top_screen.rs`). « START Back » est mis de côté : son horloge n'est pas calée ici.
    for (shot_frame, (step, _)) in &screens {
        let dir = root.join(format!(
            "traces/probe2d/leg_leg001_{arena}_{}",
            shot_frame - 1
        ));
        let (Ok(oam), Ok(shot)) = (
            std::fs::read(dir.join("oam.bin")),
            image::open(dir.join("shot.png")),
        ) else {
            continue;
        };
        let shot = shot.to_rgba8().into_raw();
        let matches = |hud: &Hud| hud_matches(hud, &oam, &shot[256 * 192 * 4..]);
        let chosen = huds
            .range(..=*step)
            .rev()
            .take(2)
            .find(|(_, hud)| matches(hud).is_none());
        match chosen {
            Some((hud_step, _)) => eprintln!(
                "   HUD de la capture {shot_frame} : identique au jeu (pas {hud_step}, 3D du pas {step})"
            ),
            None => panic!(
                "{arena} : HUD de la capture {shot_frame} différent du jeu : {}",
                huds.get(step).and_then(matches).unwrap_or_default()
            ),
        }
    }

    let pct = |a: usize, b: usize| 100.0 * a as f64 / b.max(1) as f64;
    let t = &report.total;
    eprintln!("== {arena} ({what}) : {} pas rejoués", report.steps);
    eprintln!(
        "   simulation : {} pas où notre Robo diffère du jeu, {} où notre caméra diffère ; \
         premier écart : {:?}",
        report.sim_gaps, report.camera_gaps, report.first_sim_gap
    );
    if report.hp_checked > 0 {
        eprintln!(
            "   PV : {} pas comparés, {} différents",
            report.hp_checked, report.hp_gaps
        );
    }
    eprintln!(
        "   {} images : pixels 3D {} / {} identiques ({:.2} %), opaques {} / {} ({:.2} %) ; \
         écarts : fond 2D {}, HUD 2D {}, texture animée {}, autre {}",
        report.shots,
        t.lit_same,
        t.lit,
        pct(t.lit_same, t.lit),
        t.opaque_same,
        t.opaque,
        pct(t.opaque_same, t.opaque),
        t.background,
        t.hud,
        t.scrolled,
        t.other
    );
    let c = &report.clean_total;
    eprintln!(
        "   pas propres : {} ({} sans écart « autre ») ; opaques {:.3} % identiques ; \
         HUD 2D {}, texture animée {}, autre {} ; réacteurs : {} pas, {} « autre » ; \
         expliqués : {} pas, {} « autre »",
        report.clean,
        report.clean_no_other,
        pct(c.opaque_same, c.opaque),
        c.hud,
        c.scrolled,
        c.other,
        report.jets.0,
        report.jets.1,
        report.known.0,
        report.known.1
    );
    if has_lifts(arena) {
        eprintln!("   blocs en route : {} pas", report.lift_steps);
    }
    for (_, from, to, why) in KNOWN.iter().filter(|k| k.0 == arena) {
        eprintln!("   expliqué (captures {from} à {to}) : {why}");
    }
    eprintln!(
        "   pires pas (autre, pas, capture) : {:?}",
        &worst[..worst.len().min(8)]
    );
    if !report.sharp.is_empty() {
        eprintln!(
            "   écarts nets non expliqués (autre, pas, capture, boîte x0 y0 x1 y1) : {:?}",
            &report.sharp[..report.sharp.len().min(12)]
        );
    }
    Some(report)
}

// Lent (≈ 1 min 30 en debug) : lancé à la clôture d'une étape, `cargo test -- --include-ignored`.
#[test]
#[ignore = "lent : les arènes de FILMS rejouées et dessinées ; --include-ignored à la clôture"]
fn our_scene_draws_like_the_game_in_other_arenas() {
    let root = repo_root();
    let Some(rom) = rom() else {
        return;
    };
    let only = std::env::var("HADRON_ARENA_ONLY").ok();
    let films: Vec<(&str, &str)> = FILMS
        .into_iter()
        .filter(|(arena, _)| only.as_deref().is_none_or(|o| o == *arena))
        .collect();
    // Les arènes sont indépendantes : rejouées sur tous les fils à la fois. Les messages de
    // deux arènes peuvent se mêler ; le détail d'une seule : `HADRON_ARENA_ONLY`.
    let results = par_map(&films, |(arena, what)| check_arena(&root, rom, arena, what));
    let reports: BTreeMap<&str, ArenaReport> = films
        .iter()
        .zip(results)
        .filter_map(|(&(arena, _), r)| Some((arena, r?)))
        .collect();
    eprintln!(
        "planches : {}",
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).display()
    );
    for (arena, r) in &reports {
        assert!(r.shots > 0, "{arena} : aucune capture comparée");
        assert_eq!(r.hp_gaps, 0, "{arena} : nos PV quittent ceux du jeu");
        assert!(
            r.sharp.is_empty(),
            "{arena} : {} pas propres à écart « autre » net (premier : {:?})",
            r.sharp.len(),
            r.sharp.first()
        );
    }
}
