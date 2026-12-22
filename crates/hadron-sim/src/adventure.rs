//! La marche sur une carte de l'aventure (Phase 11, étape 11.1, EXP-065 ; fiche
//! `docs/re/systems/adventure-map.md`).
//!
//! Image : la carte est un damier de cases de 8 pixels. Certaines cases sont des murs (la
//! feuille `attr` de la carte). Les personnages glissent d'une case à l'autre, 4 pixels par
//! tour en courant ; ils ne changent de direction et ne s'arrêtent que pile sur une case. Avant
//! chaque pas, on regarde le bord avant de leur boîte : un mur ou un autre personnage les
//! arrête, ou les fait glisser de côté s'il ne bloque qu'à moitié. La caméra suit le joueur,
//! sans sortir de la carte.
//!
//! En vrai : positions en virgule fixe 20.12 (`fx32`), une case = `0x8000`. Un tour
//! ([`Field::tour`]) = ce que fait `AdvFieldActorsUpdate` une fois par tour d'`AdvDirectorRun`
//! `[CRA][code lu]`. Pas de diagonale, course toujours posée pour le joueur
//! `[CRA][CONFIRMÉ EXP-065]`.
//!
//! Les scripts, le groupe et ses suiveurs, les portes, les passages : les modules voisins.

use std::sync::Arc;

use crate::Rand;
use crate::fade::{STEP_EIGHTH, ScreenFade};
use crate::sound::{FOOTSTEP, SoundRequest};

/// Les sons communs de la carte (`SoundCommonSePlay(1, n)`) `[CRA][code lu ; relevé de
/// l'intermède « le son des écrans »]`.
pub mod sounds {
    /// `SE_DECIDEB` : A sur une icône de la roue, ou un choix des questions.
    pub const OK: u8 = 7;
    /// `SE_CANCELB` : B dans les questions.
    pub const BACK: u8 = 8;
    /// `SE_CURMOVB` : le curseur des questions qui bouge.
    pub const MOVE: u8 = 9;
    /// `SE_MENUOPEN`, `SE_MENUCLOSE`, `SE_MENUROTATE` : la roue.
    pub const MENU_OPEN: u8 = 11;
    pub const MENU_CLOSE: u8 = 12;
    pub const MENU_ROTATE: u8 = 13;
    /// `SE_SAVEOK` : « Save complete. ».
    pub const SAVE_OK: u8 = 39;
    /// « Unable to save. ».
    pub const SAVE_FAILED: u8 = 40;
}

mod bg_scroll;
mod camera_pan;
mod dialog;
pub mod director;
mod doors;
mod enter;
mod menu;
mod mosaic;
pub mod pal_fade;
mod passage;
mod portrait;
mod portrait_anim;
pub mod scene;
mod scene_play;
pub mod vm;
mod win_rect;
pub use bg_scroll::BgScroll;
pub use camera_pan::{CameraPan, PanPoint};
pub use dialog::{
    ChoiceList, DEFAULT_SPEAKER, Dialog, DialogAnims, DialogDraws, GAME_BLOCK_WRITE_TOURS, NameTag,
    Window, step,
};
pub use director::{ActorSheet, Program};
pub use doors::{DOOR_KINDS, Door, MapCell};
pub use enter::Approach;
pub use menu::{IconFade, Menu, Pad, WheelPose};
pub use mosaic::Mosaic;
pub use pal_fade::{PalFadeLevel, PalFades};
pub use passage::{Arrival, MapWarp};
pub use portrait::{Darken, Portrait, PortraitKey};
pub use portrait_anim::{
    PortraitAnim, PortraitData, PortraitMulti, PortraitNode, PortraitSequence,
};
pub use scene::{Battle, Op, Script, Toward, Typer};
pub use scene_play::Spark;
pub use win_rect::WinRect;
// `Route`, `RouteStep` et `SceneState` sont définis plus bas dans ce module.

/// Une case de la grille, en `fx32` (8 pixels).
const CELL: i32 = 0x8000;
/// Vitesse de marche, et de course (toujours, pour le joueur), en `fx32` par tour.
const WALK_SPEED: i32 = 0x2000;
const RUN_SPEED: i32 = 0x4000;

/// Les touches du jeu (`g_pad`) que lit la marche `[CRA][CONFIRMÉ EXP-065]`.
pub mod keys {
    pub const RIGHT: u16 = 0x10;
    pub const LEFT: u16 = 0x20;
    pub const UP: u16 = 0x40;
    pub const DOWN: u16 = 0x80;
    pub const Y: u16 = 0x800;
    pub const A: u16 = 0x1;
    pub const B: u16 = 0x2;
    pub const X: u16 = 0x400;
    pub const R: u16 = 0x100;
    pub const L: u16 = 0x200;
    pub const START: u16 = 0x8;
}

/// Les bits de direction d'un personnage (`+0x9A`).
mod bits {
    pub const UP: u8 = 1;
    pub const DOWN: u8 = 2;
    pub const RIGHT: u8 = 4;
    pub const LEFT: u8 = 8;
    pub const RUN: u8 = 0x10;
    pub const Y: u8 = 0x20;
    pub const DIRECTIONS: u8 = UP | DOWN | RIGHT | LEFT;
}

/// Les boîtes des personnages, en cases (x, y, largeur, hauteur), comptées depuis
/// (x − 16, y − 32) pixels : table de l'overlay 3 en `0x0215696C`, choisie par `+0xA0`
/// `[CRA][code lu]`. La n° 0, celle du héros : 16 × 16 pixels posés au-dessus des pieds.
pub const HIT_RECTS: [[i32; 4]; 4] = [[1, 2, 2, 2], [1, 0, 2, 4], [0, 2, 4, 2], [0, 0, 4, 4]];

/// La grille des murs d'une carte : les numéros de tuile de son écran `attr.NSCR`, dans l'ordre
/// du fichier (quatre blocs de 32 × 32 cases pour une carte de 512 × 512).
#[derive(Clone, Debug)]
pub struct Grid {
    entries: Vec<u16>,
}

impl Grid {
    pub fn new(entries: Vec<u16>) -> Self {
        Self { entries }
    }

    /// Écrit l'entrée de la case (x, y) (en cases de 8 pixels, `BgMapTileOffset`) : les murs
    /// d'une porte (`AdvDoorSetCollision`) ; hors de la carte, rien (EXP-072).
    pub fn set_cell(&mut self, x: i32, y: i32, value: u16) {
        if !(0..64).contains(&x) || !(0..64).contains(&y) {
            return;
        }
        let block = usize::from(x > 31) + 2 * usize::from(y > 31);
        let at = block * 0x400 + (y as usize % 32) * 32 + x as usize % 32;
        if let Some(e) = self.entries.get_mut(at) {
            *e = value;
        }
    }

    /// Le numéro de tuile (10 bits) sous le pixel (x, y) ; 0 hors de 0..=512
    /// (`MapBgTileIdAtPixel`, `BgMapTileOffset`). Les numéros 1 et 2 sont des murs, 3 marque les
    /// coins des bornes de la caméra.
    pub fn tile_at(&self, x: i32, y: i32) -> u16 {
        if !(0..=512).contains(&x) || !(0..=512).contains(&y) {
            return 0;
        }
        let (mut cx, mut cy) = (x / 8, y / 8);
        let mut block = 0;
        if cx > 31 {
            cx -= 32;
            block += 1;
        }
        if cy > 31 {
            cy -= 32;
            block += 2;
        }
        // x ou y = 512 tombe une case plus loin que la carte, comme dans le jeu ; au-delà du
        // tableau (le coin 512, 512), le jeu lirait la mémoire suivante.
        // Ici 0 au-delà de la carte. Sans effet : le coin est hors d'atteinte, la caméra et les
        // personnages restant dans les bornes de la carte `[CRA][code lu]`.
        let at = (block * 0x400 + cx + cy * 32) as usize;
        self.entries.get(at).map_or(0, |e| e & 0x3FF)
    }

    /// Les bornes de la caméra : la première case de valeur 3 (coin haut gauche), puis la
    /// seconde + 8 pixels (coin bas droit), cherchées ligne par ligne (`AdvMapLoad`) ; sinon
    /// toute la carte.
    pub fn camera_bounds(&self) -> [i32; 4] {
        let mut bounds = [0, 0, 512, 512];
        let mut found = 0;
        for y in (0..512).step_by(8) {
            for x in (0..512).step_by(8) {
                if self.tile_at(x, y) == 3 {
                    if found == 0 {
                        bounds[0] = x;
                        bounds[1] = y;
                    } else {
                        bounds[2] = x + 8;
                        bounds[3] = y + 8;
                    }
                    found += 1;
                    if found == 2 {
                        return bounds;
                    }
                }
            }
        }
        bounds
    }
}

/// Un personnage dans la photo du départ ([`Field::stored_actors`]) : lui, et la séquence de
/// son chibi (allumée ou non), s'il en a un.
pub type StoredActor = (Actor, Option<(usize, bool)>);

/// Un personnage de la carte (`AdvActor`, 0x1F0 octets ; les champs que lit la marche).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Actor {
    /// Son numéro (`+0x62`) : il ne se heurte pas à lui-même.
    pub index: u8,
    /// Le côté de son portrait (`+0x60`, `AdvPortraitPrepareSpeaker`) : 0 aucun encore, 1 ou 2.
    pub portrait_side: u8,
    /// Vu à l'écran par `ActorWaitIdle` (`+0xDB`) : sorti ensuite de l'écran, il ne se fait plus
    /// attendre (genre 10).
    pub seen: bool,
    /// Présent sur la carte (`+0x61`), avec un sprite (`+0x1D8` non nul).
    pub present: bool,
    pub has_sprite: bool,
    /// Marche librement (`+0x63`) ; va vers une cible (`+0x64`).
    pub free: u8,
    pub to_target: u8,
    /// Solide (`+0x65`).
    pub solid: bool,
    /// Position et déplacement du tour (`fx32`, pixels).
    pub x: i32,
    pub y: i32,
    pub vel_x: i32,
    pub vel_y: i32,
    /// Vitesse (`+0x88`).
    pub walk_speed: i32,
    /// Orientation 0 bas, 1 gauche, 2 droite, 3 haut (`+0x8C`) et la précédente (`+0x90`).
    pub facing: i32,
    pub prev_facing: i32,
    /// Directions demandées (`+0x9A`), orientation + 1 retenue (`+0x9B`), `+0x9C`.
    pub move_bits: u8,
    pub facing_plus1: i8,
    pub blocked_mark: u8,
    /// Boîte (`+0xA0`), poussable (`+0xA9`) et son drapeau (`+0xA8`).
    pub rect: usize,
    pub pushable: bool,
    pub push_ready: bool,
    /// Ordre de marche (`+0xAC`) : 0 arrêt, 1 à 4 haut droite gauche bas en marchant, 5 à 8
    /// en courant.
    pub move_order: i32,
    /// Meneur suivi (`+0x84`, 0xFF aucun), son suiveur (`+0x85`, 0xFF aucun), mode des scripts
    /// (`+0xD8`), `+0xDD`.
    pub leader: u8,
    pub follower: u8,
    pub mode: u8,
    pub unstick: bool,
    /// Animation retenue par un script (`+0x1EC`).
    pub anim_held: bool,
    /// Le sprite doit changer de séquence (appel d'`AdvActorUpdateWalkAnim` dans ce tour).
    pub anim_changed: bool,
    /// Les 5 dernières cases traversées (x, y en `fx32`, la plus ancienne d'abord, `+0xB0`), que
    /// suivent les suiveurs ; rangées avec la partie (EXP-067, Save).
    pub trail: [i32; 10],
    /// Se tourne vers celui qui lui parle (`+0x99` : 0 non, 1 oui, 2 oui et reprend son
    /// orientation à la fin de la scène).
    pub talk_turn: u8,
    /// Le trajet imposé par un script (EXP-070).
    pub route: Route,
    /// Le nom (`+4`, celui de sa fiche `perform/actor`, `ActorSpawn` 0x10) ; vide : aucun
    /// (EXP-072).
    pub name: String,
    /// La cible d'une marche seule (`+0x78`, `+0x7C`, `fx32`), quand `to_target` est levé :
    /// l'entrée sur une carte par un passage (EXP-072).
    pub target: [i32; 2],
    /// Les séquences du chibi à garder (`+0x1DC`, `ActorSpawn`) (EXP-072).
    pub chibi_mask: u32,
    /// Arrivé sur sa cible à ce pas (`+0x80`, `AdvActorMoveStep`) : les portes ne le voient
    /// pas (EXP-072).
    pub arrived: bool,
    /// Un `ActorAnim` reçu sans sprite ou absent (`+0x1E0`) : séquence, mode, délai ; rejoué au
    /// chargement des sprites (EXP-072).
    pub deferred_anim: Option<(i32, u8, i32)>,
}

/// Un pas d'un trajet imposé (`+0xE8`, 0x18 octets ; genre 0x27 : aller à une case ; genre
/// 0x28 : attendre tourné).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RouteStep {
    /// La case visée (× 8 px), l'orientation imposée (5 : aucune ; 4 : vers le personnage
    /// `toward`), la vitesse (`fx32` par tour).
    pub x: i32,
    pub y: i32,
    pub facing: i32,
    pub speed: i32,
    /// Genre 0x28 : la durée (`+0x10`, tours × 2) ; `None` : genre 0x27.
    pub turn: Option<i32>,
    /// Le personnage à regarder (`+0x14`), pour l'orientation 4.
    pub toward: usize,
}

/// Le trajet imposé d'un personnage (`AdvActorScriptPathStep`) : ses pas (`+0xE8`, compte
/// `+0xDA`), le pas courant (`+0xD9`), l'orientation imposée (`+0x94` si `+0x98`), un pas déjà
/// franchi (`+0xDC`), le compteur de fin (`+0xDE`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Route {
    pub steps: Vec<RouteStep>,
    pub step: usize,
    pub forced_facing: i32,
    pub forced: bool,
    pub passed: bool,
    pub wait: i32,
}

impl Actor {
    fn aligned(&self) -> bool {
        (self.x >> 12) % 8 == 0 && (self.y >> 12) % 8 == 0
    }

    /// La boîte en pixels (x, y, largeur, hauteur) autour de sa place (`AdvActorHitRect`, mode 1).
    fn rect_px(&self) -> [i32; 4] {
        let [rx, ry, rw, rh] = HIT_RECTS[self.rect];
        [
            (self.x >> 12) + rx * 8 - 16,
            (self.y >> 12) + ry * 8 - 32,
            rw * 8,
            rh * 8,
        ]
    }

    /// L'orientation tirée de l'ordre de marche (`AdvActorFaceMoveDir`) ; vrai si elle change.
    fn face_move_dir(&mut self) -> bool {
        let facing = match self.move_order {
            2 | 6 => 2,
            3 | 7 => 1,
            4 | 8 => 0,
            1 | 5 => 3,
            _ => self.facing,
        };
        let changed = facing != self.facing;
        if changed {
            self.prev_facing = self.facing;
            self.facing = facing;
        }
        changed
    }

    /// L'ordre de marche qui correspond à la vitesse actuelle, en gardant la course.
    fn order_from_velocity(&self) -> i32 {
        let run = if self.move_order > 4 { 4 } else { 0 };
        let dir = match (self.vel_x.signum(), self.vel_y.signum()) {
            (1, _) => 2,
            (-1, _) => 3,
            (0, -1) => 1,
            (0, 1) => 4,
            _ => 0,
        };
        run + dir
    }
}

/// Le bout de case (`fx32`) entre `pos` et le bord de case suivant dans le sens `sign`.
fn cell_edge(pos: i32, sign: i32) -> i32 {
    ((pos >> 15) + i32::from(sign > 0)) << 15
}

/// Une page d'une séquence de chibi (NANR) : la cellule, sa durée en images, et sa translation
/// (les séquences de genre « Translation » : `bed_down` du héros ; (0, 0) sinon), ajoutée à la
/// place du chibi au dessin (`AdvChibiSpriteDrawStream` : `anim + 0x44`, `+ 0x46`)
/// `[CRA][code lu ; CONFIRMÉ EXP-073]` (l'OAM relevée à l'image 3 271 : le héros couché).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Page {
    pub cell: u16,
    pub duration: u16,
    pub offset: (i16, i16),
}

/// Une séquence de chibi : ses pages, et si elle boucle (depuis `loop_start`) ou s'arrête sur
/// sa dernière page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Track {
    pub pages: Vec<Page>,
    pub looping: bool,
    pub loop_start: usize,
}

/// Les fichiers chibi dont le sprite qui porte le nom tourne toujours à la vitesse 1,0
/// (`AdvChibiSpritesAnimStep`).
pub const FIXED_SPEED_FILES: [&str; 4] = ["deka", "james", "robo", "boss"];

/// L'animation d'un sprite chibi (sprite de 0x1A0 octets en `D + 0xC0C8`, son lecteur en
/// `+0x188`) : comme le lecteur de la NitroSystem, `fx32` (`0x1000` = une image).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Chibi {
    /// Les séquences de son fichier (`chibi/<nom>`), partagées entre homonymes.
    pub tracks: Arc<[Track]>,
    /// `deka`, `james`, `robo`, `boss` : toujours à la vitesse 1,0 (le sprite porte ce nom :
    /// celui qui a chargé le fichier, ou un homonyme qui garde le nom d'un chargement d'avant).
    pub fixed_speed: bool,
    /// Le fichier du sprite est l'un de [`FIXED_SPEED_FILES`], qu'il en porte le nom ou non.
    pub fixed_file: bool,
    /// La séquence (`+8`), la page, le temps sur la page, la vitesse, allumé.
    pub sequence: usize,
    pub page: usize,
    pub time: i32,
    pub speed: i32,
    pub active: bool,
    /// Jouée une seule fois même si la séquence boucle (`ActorAnim`, mode 2 : `play_mode` 1).
    pub once: bool,
}

impl Chibi {
    /// `AdvActorSetChibiAnim` : la séquence `sequence` depuis sa première page (temps 0,
    /// vitesse 1,0, allumée), si elle existe.
    fn restart(&mut self, sequence: i32) {
        let Ok(sequence) = usize::try_from(sequence) else {
            return;
        };
        if sequence < self.tracks.len() {
            self.sequence = sequence;
            self.page = 0;
            self.time = 0;
            self.speed = 0x1000;
            self.active = true;
        }
    }

    /// `AnimCellStep(lecteur, pas)` : le temps avance de |vitesse × pas| ; chaque page écoulée
    /// passe à la suivante ; au-delà de la dernière, une séquence en boucle repart de
    /// `loop_start` avec un temps nul, les autres s'éteignent sur leur dernière page.
    pub fn step(&mut self, by: i32) {
        if !self.active {
            return;
        }
        let track = &self.tracks[self.sequence];
        self.time += ((i64::from(self.speed) * i64::from(by) + 0x800) >> 12) as i32;
        loop {
            let duration = i32::from(track.pages[self.page].duration) << 12;
            if !self.active || self.time < duration {
                break;
            }
            self.time -= duration;
            self.page += 1;
            if self.page >= track.pages.len() {
                if track.looping && !self.once {
                    self.page = track.loop_start;
                    self.time = 0;
                } else {
                    self.active = false;
                    self.page = track.pages.len() - 1;
                }
            }
        }
    }
}

/// La caméra de l'aventure (`AdvCameraUpdate`, en suivi) : coin haut gauche, en pixels.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Camera {
    /// Bornes (min x, min y, max x, max y) en pixels (`D + 0x49F4`).
    pub bounds: [i32; 4],
    /// Le coin haut gauche de l'écran du haut sur la carte (`D + 0x49E4`).
    pub x: i32,
    pub y: i32,
}

impl Camera {
    /// Suit la place `(x, y)` (`fx32`) : l'écran centré dessus, puis borné à la carte
    /// (`AdvCameraClamp`, comparaisons comprises).
    pub fn follow(&mut self, x: i32, y: i32) {
        let mut at = [x - (128 << 12), y - (96 << 12)];
        let [min_x, min_y, max_x, max_y] = self.bounds;
        clamp_axis(&mut at[0], min_x, max_x - 256);
        clamp_axis(&mut at[1], min_y, max_y - 192);
        self.x = at[0] >> 12;
        self.y = at[1] >> 12;
    }
}

/// Une borne d'`AdvCameraClamp`. Le jeu compare `max − écran` en `fx32` au minimum **en pixels**
/// pour savoir si la carte est plus petite que l'écran : recopié tel quel.
fn clamp_axis(at: &mut i32, min: i32, max_minus_screen: i32) {
    let (low, high) = (min << 12, max_minus_screen << 12);
    if *at < low {
        *at = low;
    } else if *at > high {
        *at = if high - min <= 0 { low } else { high };
    }
}

/// La carte en jeu : la grille, les personnages, la caméra.
#[derive(Clone, Debug)]
pub struct Field {
    pub grid: Grid,
    pub actors: Vec<Actor>,
    /// Le personnage joué (`D + 0x2D0`) et celui que suit la caméra (`D + 0x4A10`).
    pub player: usize,
    /// Le n° du personnage joué au dernier rangement de la carte (`g_mapStoredPlayer`,
    /// `AdvDirectorStateStore` : au départ vers un combat, un film, un écran) : les portes d'une
    /// carte chargée ensuite se posent d'après la place du personnage de **ce** n° dans la
    /// nouvelle table (`AdvDoorsInitAtPos`, pas 5) `[CRA][code lu ; CONFIRMÉ EXP-073]` (la
    /// porte de `player_passage`, image 4 101 : le n° 4 de la chambre, absent du couloir).
    pub stored_player: usize,
    /// Le portrait dessiné au dernier tour (`AdvPortraitDraw`, avant `AdvPortraitAnimStep`) :
    /// la multicellule montrée, et la séquence et la page de chaque animation.
    pub portrait_shown: Option<(usize, Vec<(usize, usize)>)>,
    pub followed: usize,
    pub camera: Camera,
    /// Les sprites chibi chargés, par numéro (celui du personnage, `+0x62`) ; chargés aussi
    /// pour des personnages absents de la carte, ils s'animent quand même.
    pub chibis: Vec<Option<Chibi>>,
    /// Le générateur aléatoire du jeu (`g_rand`), que tirent les poses de repos.
    pub rand: Rand,
    /// Les chibis dessinés à ce tour, dans l'ordre du dessin (le premier passe devant) : fixé
    /// par [`Field::tour`] avant l'avance des animations.
    pub shown: Vec<Shown>,
    /// L'état du directeur (`D + 0x1CC`) : 0 la carte, 0xD le menu, 0xE les questions du menu
    /// (Save), 5 et 6 la fenêtre du message qui s'ouvre et se ferme, 0x10 à 0x12 la liste de
    /// choix.
    pub state: i32,
    /// Le menu de la carte, et la manette telle que le jeu l'a lue à la fin du tour d'avant.
    pub menu: Menu,
    pub pad: Pad,
    /// La pose de la roue à ce tour, si elle se montre.
    pub wheel: Option<WheelPose>,
    /// X ou B a ouvert ou fermé le menu à ce tour (`CommanderPanelToggleInput`) : le bouton du
    /// bas rejoue alors sa séquence.
    pub toggled: bool,
    /// Les fondus du directeur : `fade_a` (`D + 0x109C`, le moteur A, l'écran du bas) et
    /// `fade_b` (`D + 0x10CC`, l'écran du haut).
    pub fades: [ScreenFade; 2],
    /// L'écran demandé par A sur une icône permise (`0x020CEC0C`, [`SCREENS`]) : la carte
    /// s'éteint, puis s'arrête.
    pub leaving: Option<u8>,
    /// La photo des personnages prise au tour où la carte part (`AdvActorsSnapshotStore`, par
    /// `AdvDirectorStateStore`, juste après le pas du script et avant celui des personnages) :
    /// chacun, et la séquence de son chibi (allumée ou non). La carte tourne encore pendant son
    /// fondu de sortie, mais c'est cette photo que le retour reprend `[CRA][code lu : AdvDirectorRun ;
    /// CONFIRMÉ EXP-073 : le policier qui tourne de police_ent, surv_quit]`.
    pub stored_actors: Option<Vec<StoredActor>>,
    /// Les questions du menu et la fenêtre du message (Save, EXP-067).
    pub dialog: Dialog,
    /// Les sons demandés à ce tour, dans l'ordre du jeu (vidés au début de [`Field::tour`]).
    pub sounds: Vec<SoundRequest>,
    /// Le compteur des pas (`0x0216719C`, `AdvLeaderFootstepSe`) : un pas quand il est
    /// multiple de 8, remis à 0 à l'arrêt.
    pub footsteps: i32,
    /// Les scènes des PNJ et la partition en cours (EXP-070).
    pub scene: SceneState,
    /// Le passage franchi pour entrer (`D + 0x370`), d'où l'arrivée est calculée (EXP-072).
    pub crossed: Option<Approach>,
    /// Les passages de la carte, et s'ils sont permis (`D + 0x1A6`) (EXP-072).
    pub warps: Vec<MapWarp>,
    pub warps_enabled: bool,
    /// La carte visée par un passage franchi, et l'arrivée (`D + 0x1A0`, `D + 0x370`).
    pub next_map: Option<(usize, Approach)>,
    /// La carte nommée par `ChangeMap` (`D + 0x1A0`, `MapTableFindByName`), sans passage franchi
    /// (EXP-073) : la table des cartes la résout.
    pub named_map: Option<String>,
    /// Le tour en cours est celui qui a fini le chargement (sa tête ne rend pas l'état 0).
    pub just_entered: bool,
    /// Les cellules animées de la carte et ses portes (EXP-072).
    pub cells: Vec<MapCell>,
    pub doors: Vec<Door>,
    /// Le compteur de la mer (`D + 0x2F8`) : +2 par tour, de 0 à 78 ; l'écran n° compteur / 10
    /// de la mer est posé quand il est multiple de 10 (`MapBgAnimUploadFrame`, EXP-072).
    pub sea_clock: i32,
    /// Le n° de la carte dans la table (`D + 0x1A0`, `MapGetCurrentId`, EXP-072).
    pub map: usize,
    /// L'entrée vient de demander la musique de la carte (`AdvMapPlayBgm`, la variable 0x1D
    /// nulle) : le client la passe au son.
    pub entry_music: bool,
    /// La luminosité gardée par l'écran d'avant est le blanc (`GetSavedBrightnessA` = +16) :
    /// [`Field::come_back`] entre alors depuis le blanc (EXP-073 : le retour du rêve).
    pub saved_white: bool,
}

/// Ce que la carte garde pour les scènes des PNJ (EXP-070, EXP-071).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SceneState {
    /// Le script du jour pour la carte (sans lui, aucun déclencheur : la carte seule).
    pub program: Option<Program>,
    /// Les variables de partie (`GameVarGet`, bloc de partie `+0x2F24`, 256 mots).
    pub vars: Vec<i32>,
    /// L'argent de la partie (`SaveMoneyGet`), pour les opérandes de genre 4.
    pub money: i32,
    /// La saleté des pièces possédées (`PartDirtScore` sur les cinq familles, nom « ALL » :
    /// la somme des niveaux au-dessus de 1), que teste `PartDirt` (EXP-071).
    pub dirt: i32,
    /// L'état de chaque sujet de combat par (groupe, rang dans le groupe), que range
    /// `SubjectBattle` en mode 1 (EXP-072 ; calculé depuis la partie à l'entrée de la carte).
    pub subjects: std::collections::HashMap<(i32, i32), i32>,
    /// Le compteur de chaque pièce des catalogues (genre, nom), que `PartGive` lit (mode 2) et
    /// change : le nombre possédé pour les dioramas et les objets, 1 ou 0 sinon (EXP-072 ; lu
    /// dans la partie à l'entrée de la carte).
    pub part_counts: std::collections::HashMap<(u32, String), i32>,
    /// La case d'arrivée (x, y) de chaque passage de la carte (`MapTableFindReturnWarp`), que
    /// lisent les opérandes 8 et 9 (EXP-072 ; posée à l'entrée de la carte).
    pub passages: Vec<Option<(i32, i32)>>,
    /// Les valeurs système tirées de la partie (`AdvScriptSystemValue`, que lit `SystemValueGet`) :
    /// pièces possédées par famille, missions réussies, classe, records, drapeaux de l'arcade,
    /// compteur `+0xB24` ; calculées à l'entrée de la carte (`hadron_assets::system_values`).
    /// `SystemFlagSet` y écrit le compteur (0x3E) et les drapeaux de l'arcade (0xFB à 0x104),
    /// rendus au bloc de partie quand la carte est rangée.
    pub system: std::collections::HashMap<u16, i32>,
    /// Les passages d'arrivée de la carte, dans l'ordre de ses passages (`+0x138` du contexte),
    /// que visent `ActorMove` de genres 2 et 3 (EXP-073).
    pub arrivals: Vec<passage::Arrival>,
    /// La musique demandée par le script (`AdvScriptCmdBgm`, EXP-073) : le drapeau `D + 0x2FD`
    /// (1 ou 0, 3 ou 2 pendant `D + 0x1C4`) et la séquence `D + 0x300` (−1 : arrêtée).
    pub music_flag: u8,
    pub music_seq: i32,
    /// Les événements automatiques du chargement en cours (`D + 0x1C4`, posé par
    /// `AdvScriptRunAutoEvents`) : `Bgm` y pose le drapeau de la musique à 3 ou 2.
    pub auto_events: bool,
    /// La musique de la carte (table des cartes `+0x14`), que jouent `Bgm` « CURRENT » et
    /// l'entrée.
    pub map_music: i32,
    /// Le nom, le fichier et la musique de chaque carte de la table, que lit
    /// `AdvMapBgmStopIfChanged`.
    pub map_musics: Vec<(Vec<u8>, String, i32)>,
    /// Les bandes de cinémascope montrées (`[D + 0x10FC] + 0`, `AdvScriptCmdCinescoBars`).
    pub bars: bool,
    /// L'animation des bandes en cours, et son compteur (`[D + 0x10FC] + 4` et `+ 8`).
    pub bars_anim: Option<i32>,
    /// Les zones d'`AreaTrigger` franchies (`D + 0x1B0`, n° de déclencheur ; `None` : le −1
    /// du jeu, vide).
    pub areas: [Option<usize>; 4],
    /// La scène en cours.
    pub script: Option<Script>,
    /// Le portrait des répliques (`D + 0x374` à `+0x38A`, EXP-073).
    pub portrait: Portrait,
    /// Le suivi et le parcours de la caméra (`AdvCameraCtx`, EXP-073).
    pub pan: CameraPan,
    /// L'ordre du groupe du joueur (`D + 0x1100`, `AdvPartyRecordOrder` : les n° de script de
    /// la tête puis de ses suiveurs, 10 au plus) et sa tête (`D + 0x110A`, n° du tableau de la
    /// carte), qui franchit les passages (EXP-073).
    pub party_order: Vec<u8>,
    pub party_head: usize,
    /// Le jour posé par `SetDay` (`0x020D0828`, EXP-073) : la scène se recharge sur son script
    /// (0 : celui de la partie).
    pub day: u16,
    /// Le compteur de l'annonce du combat sur la carte (`D + 0x14370`, état 0x23) et ses
    /// particules (`D + 0x130B0`, 60 places).
    pub battle_intro: i32,
    pub sparks: Vec<Spark>,
    /// Le rectangle de fenêtre de l'écran du haut (`D + 0x990`, `WindowRect`).
    pub win_rect: WinRect,
    /// La secousse de la fenêtre des répliques (`D + 0x9E0`, le code `08 "L"` du texte).
    pub bg_scroll: BgScroll,
    /// Le tangage de la carte (les trajets n° 1, 2 et 4 de `D + 0x9E0`, qui avancent ensemble :
    /// les fonds 1 et 2 et les sprites), que remplit `BgScrollPreset` ; et le préréglage retenu
    /// (`0x020D0908` : sa durée par étape ; `0x020D0910` non nul), rejoué au retour d'un écran.
    pub map_scroll: BgScroll,
    pub scroll_kept: Option<i32>,
    /// Pas d'entrée en fondu au chargement suivant (`D + 0xE40`, posé par `ScreenFade` de durée
    /// 0, levé par les autres).
    pub no_entry_fade: bool,
    /// L'interlocuteur (`D + 0x1130`), son orientation (`+0x1134`) et son mode (`+0x1138`).
    pub interlocutor: Option<(usize, i32, u8)>,
    /// Le jeton des répliques (`D + 0x1C8`) : monte de 1 par tour jusqu'à 60, remis à 0
    /// pendant l'entrée en fondu de l'écran du haut.
    pub token: i32,
    /// La mosaïque de l'écran du haut (`D + 0x954`).
    pub mosaic: Mosaic,
    /// Les fondus de palette (`D + 0x894`, la commande `PalFade`).
    pub pal_fades: PalFades,
    /// L'annonce d'une pièce obtenue (`PartGive`, état 0x24).
    pub part_get: scene::PartGet,
    /// Les pièces données par le script (genre, nom, nombre), dans l'ordre : le client les range
    /// dans la partie (`OwnedPartsAddByName`).
    pub gifts: Vec<(u32, String, i32)>,
    /// Les niveaux posés par `PartDirt` mode 1 à toutes les pièces (« ALL »), dans l'ordre : le
    /// client les écrit dans la partie (`DirtSetLevelByPartName`, `hadron_assets::store_dirt_level`).
    pub dirt_sets: Vec<i32>,
    /// L'argent posé par le script (`SetVar` de destination 4, `D + 0x110B` levé) : le client
    /// le rend à la partie, puis baisse le drapeau.
    pub money_set: bool,
    /// La jauge de Fusion pure gardée (`ModeRatingGet`, 0 à 256 : la variable 0x1C), et si le
    /// script l'a changée.
    pub gauge: i32,
    pub gauge_set: bool,
    /// La mer qui défile seule (`Bg3AutoScroll`, `D + 0x2FC`) : le décalage du fond 3 du haut
    /// (`D + 0x49EC`, fx32 ; −1 pixel par tour) et celui que le tour dessine (la valeur d'avant
    /// son pas, divisée vers zéro, `AdvCameraUpdate`) `[CRA][code lu ; EXP-073]`.
    pub sea_auto: bool,
    pub sea_x: i32,
    pub sea_draw_x: i32,
    /// Le prix du nettoyage (`cmn001 + 0x6F4` : facteur, minimum, maximum ; `PartDirtPrice`).
    pub clean_price: [i32; 3],
    /// L'expérience, le niveau et la classe de la partie (variables 0x17 à 0x19, que
    /// `AdvScriptResolveOperand` recalcule à chaque lecture par `ExpToClassLevel`) ; `None` sans
    /// partie ou au-delà du dernier seuil.
    pub class_vars: Option<[i32; 3]>,
    /// La boutique demandée par `ShopOpen` (genre `0x021671F0` : 1 objets, sinon pièces ; nom
    /// de fiche `0x021671E0`), que le client ouvre à la sortie vers l'état 6 (EXP-073).
    pub shop: Option<(u8, String)>,
    /// Le concours de nettoyage demandé par `BrushBattle` (12.5) : la liste `perform/brush` et
    /// les deux variables où `GameFlowLoop` (état `0x2E`) rangera le rang et le gain.
    pub brush: Option<BrushRequest>,
    /// L'arcade demandée par `ArcadeRun` (12.5) : la variable où `GameFlowLoop` (état `0xC`)
    /// rangera son résultat (0 : sorti sans jouer ; le n° du parcours + 1 : fini ; −1 : perdu).
    pub arcade: Option<i32>,
    /// La survie demandée par `SurvivalBattle` (12.5) : les variables où `GameFlowLoop` (état
    /// `0x30`) rangera ce qu'elle rend.
    pub survive: Option<SurviveRequest>,
    /// Le code de chaque commande qui agit, passée au directeur pendant ce tour (vidé au début
    /// de [`Field::tour`]) : ce que relève `story_film.lua` (`SC`, hors déclencheurs).
    pub played: Vec<u8>,
    /// Les 16 premiers octets de chacune de ces commandes (lignes `SC` de `story_film.lua`).
    pub played_bytes: Vec<[u8; 16]>,
}

/// La demande du concours de nettoyage (`AdvScriptCmdBrushBattle`, commande `0x3A`) `[CRA][code lu]` :
/// le nom de la liste `perform/brush` (`+0xC`), la variable du rang (`+4`) et celle du gain (`+8`),
/// retenues ensemble en `0x021671D8`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BrushRequest {
    pub list: String,
    pub rank_var: i32,
    pub gain_var: i32,
}

/// Les écrans des icônes 0 à 4 de la roue (`AdvMainMenuWheelInput`, état du jeu `0x020CEC0C`) :
/// Garage 4, Notes 7, Items 10, Battle Data 9, System 8 `[CRA][code lu]`.
pub const SCREENS: [u8; 5] = [4, 7, 10, 9, 8];
/// Le code de sortie d'un combat lancé par une partition (`BattleStart` : `0x020CEC0C` = 1).
pub const BATTLE: u8 = 1;
/// Le code de sortie d'une mission (`SubjectBattle` mode 0 : `0x020CEC0C` = `0x15`).
pub const MISSION: u8 = 0x15;
/// Le code de sortie d'une boutique (`ShopOpen` : `0x020CEC0C` = 6, cas 6 de `GameFlowLoop`).
pub const SHOP: u8 = 6;
/// Le code de sortie du concours de nettoyage (`BrushBattle` : `0x020CEC0C` = `0x2E`).
pub const BRUSH: u8 = 0x2E;
/// Le code de sortie de l'arcade (`ArcadeRun` : `0x020CEC0C` = `0xC`).
pub const ARCADE: u8 = 0xC;
/// Le code de sortie de la survie (`SurvivalBattle` : `0x020CEC0C` = `0x30`).
pub const SURVIVE: u8 = 0x30;

/// Le code de sortie du combat libre de la borne (`StartRequest11` : `0x020CEC0C` = `0x2F`).
pub const KIOSK: u8 = 0x2F;

/// Le code de sortie du générique de fin (`PlayMovie 6` : `0x020CEC0C` = `0x13`,
/// `EndingCreditsRun`).
pub const CREDITS: u8 = 0x13;

/// Le code de sortie de l'écran « à suivre » (`PlayMovie 7` : `0x020CEC0C` = `0x14`,
/// `ToBeContinuedScreenRun`).
pub const TO_BE_CONTINUED: u8 = 0x14;

/// Ce que `SurvivalBattle` (0x43) retient : les variables du résultat (2 après un combat perdu,
/// 0 sinon), de la récompense (centimes) et des victoires `[CRA][code lu ; CONFIRMÉ EXP-073]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SurviveRequest {
    pub result_var: i32,
    pub money_var: i32,
    pub wins_var: i32,
}
/// Le code de sortie d'Exit to Title (`0x020CEC0C` = `0x16`, l'écran-titre).
pub const EXIT_TO_TITLE: u8 = 0x16;

/// Un chibi dessiné à un tour (`AdvChibiSpritesDrawSorted`) : son sprite, sa place à l'écran
/// (coin d'origine de la cellule), la cellule de sa page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shown {
    pub sprite: usize,
    pub x: i32,
    pub y: i32,
    pub cell: u16,
}

/// `MATH_QSort` du NitroSDK (`0x02097CC0`), recopié pas à pas : tri rapide sans récursion,
/// pivot au milieu échangé avec le premier, plus petit côté traité d'abord. L'ordre des égaux en
/// dépend : le comparateur des sprites ne rend jamais « égal ». `greater(a, b)` : a > b.
pub fn math_qsort<T: Copy>(items: &mut [T], greater: impl Fn(&T, &T) -> bool) {
    if items.len() < 2 {
        return;
    }
    let mut stack = vec![(0usize, items.len() - 1)];
    while let Some(&(lo, hi)) = stack.last() {
        stack.pop();
        if hi - lo == 1 {
            if greater(&items[lo], &items[hi]) {
                items.swap(lo, hi);
            }
            continue;
        }
        items.swap(lo, lo + (hi - lo) / 2);
        let (mut i, mut j) = (lo + 1, hi);
        loop {
            while i < hi && !greater(&items[i], &items[lo]) {
                i += 1;
            }
            while greater(&items[j], &items[lo]) {
                j -= 1;
            }
            if j <= i {
                break;
            }
            items.swap(i, j);
            i += 1;
            j -= 1;
            if i > j {
                break;
            }
        }
        items.swap(lo, j);
        let left = (lo + 1 < j).then(|| (lo, j - 1));
        let right = (j + 1 < hi).then(|| (j + 1, hi));
        // Le côté le plus court est empilé en dernier : traité d'abord.
        let (first, second) = if hi - j < j - lo {
            (left, right)
        } else {
            (right, left)
        };
        stack.extend(first);
        stack.extend(second);
    }
}

impl Field {
    /// `AdvMapPlayBgm`, le choix de la musique d'entrée : celle de la carte (`map_music`), sauf si le script
    /// en retient une (`D + 0x2FD` non nul) ou si l'état de la carte était rangé (`stored`,
    /// `g_mapStateStored` : un retour) ; alors la dernière retenue (`D + 0x300`), et le drapeau 2
    /// remis à 0. La musique choisie est retenue à son tour `[CRA][code lu ; CONFIRMÉ EXP-073 :
    /// relevé du son du jour 1, images 2 104 et 3 250]`.
    pub fn entry_bgm(&mut self, stored: bool, map_music: i32) -> i32 {
        let s = &mut self.scene;
        let seq = if s.music_flag == 0 && !stored {
            map_music
        } else {
            if s.music_flag == 2 {
                s.music_flag = 0;
            }
            s.music_seq
        };
        s.music_seq = seq;
        seq
    }

    /// La place à l'écran du sprite de chaque personnage (`AdvActorsSpriteScreenPos`) : sa
    /// place moins la caméra (ramenée à −128..640 par tour de 512) ; trop loin, (0, 256).
    fn screen_pos(&self, a: &Actor, margin: i32) -> (i32, i32) {
        let wrap = |c: i32| {
            let r = c % 0x200;
            if r < -0x80 {
                r + 0x200
            } else if r > 0x280 {
                r - 0x200
            } else {
                r
            }
        };
        // `AdvActorsSpriteScreenPos` : la caméra plus le trajet n° 4 (le tangage de la carte).
        let (sway_x, sway_y) = self.scene.map_scroll.pixels();
        let x = (a.x >> 12) - wrap(self.camera.x + sway_x);
        let y = (a.y >> 12) - wrap(self.camera.y + sway_y);
        if !(-7 - margin..=0x107 + margin).contains(&x) || !(1..=0xDF).contains(&y) {
            (0, 0x100)
        } else {
            (x, y)
        }
    }

    /// Les chibis à dessiner (`AdvActorSpritesSortByDepth`, `AdvChibiSpritesDrawSorted`) : les
    /// personnages présents triés par y à l'écran (`MATH_QSort`), les égaux départagés par la
    /// priorité du sprite (`+4`, son numéro ici), puis dessinés du dernier au premier.
    pub fn compute_shown(&self) -> Vec<Shown> {
        self.compute_shown_with(0)
    }

    /// Comme [`Self::compute_shown`], les personnages gardés jusqu'à `margin` pixels hors des
    /// bords gauche et droit de l'écran : la carte au large (13.5, amélioration PC), qui montre
    /// `margin` pixels de plus de chaque côté. Le jeu, lui, prend 0.
    pub fn compute_shown_with(&self, margin: i32) -> Vec<Shown> {
        let mut list: Vec<(usize, i32, i32)> = self
            .actors
            .iter()
            .filter(|a| a.present && a.has_sprite)
            .map(|a| {
                let (x, y) = self.screen_pos(a, margin);
                (usize::from(a.index), x, y)
            })
            .collect();
        math_qsort(&mut list, |a, b| b.2 < a.2);
        for i in 0..list.len().saturating_sub(1) {
            let mut j = i + 1;
            while j < list.len() && list[i].2 == list[j].2 {
                // Priorité `+4` (signée) : la plus grande remonte.
                if list[i].0 < list[j].0 {
                    list.swap(i, j);
                }
                j += 1;
            }
        }
        list.iter()
            .rev()
            .filter_map(|&(sprite, x, y)| {
                let chibi = self.chibis.get(sprite)?.as_ref()?;
                let page = chibi.tracks[chibi.sequence].pages[chibi.page];
                Some(Shown {
                    sprite,
                    x: x + i32::from(page.offset.0),
                    y: y + i32::from(page.offset.1),
                    cell: page.cell,
                })
            })
            .collect()
    }

    /// `AdvLeaderFootstepSe`, à chaque tour où les deux fondus sont au repos, avant l'état du
    /// directeur `[CRA][code lu]` : le personnage n° 0 (`D + 0x4C88`) présent et en marche, un
    /// pas quand le compteur est multiple de 8 (il repart alors de 0), puis le compteur monte ;
    /// à l'arrêt, il repart de 0. Le premier pas part donc au premier tour de marche.
    // Le niveau `0x02167198` que la fonction monte et baisse n'est lu nulle part : pas suivi.
    /// Les deux premiers tours d'un changement de carte, le fondu de sortie fini : `AdvDirectorRun`
    /// passe encore par les pas (les fondus au repos), avant de défaire la carte `[CRA][hypothèse
    /// vérifiée EXP-073 : relevé du son du jour 1, images 4 054, 8 928, 30 778 et 31 238]`.
    pub fn loading_footstep(&mut self) {
        self.sounds.clear();
        self.footstep();
    }

    fn footstep(&mut self) {
        let a = &self.actors[0];
        if a.move_order != 0 && a.present {
            if self.footsteps % 8 == 0 {
                self.footsteps = 0;
                self.sounds.push(FOOTSTEP);
            }
            self.footsteps += 1;
        } else {
            self.footsteps = 0;
        }
    }

    /// Un tour d'`AdvDirectorRun` : X ou B pour le menu (`CommanderPanelToggleInput`), l'état
    /// du directeur (0 : la croix fait marcher, ou le menu s'ouvre ; 0xD : la roue), la marche
    /// (`AdvFieldActorsUpdate`), la roue et les chibis (`AdvDirectorFrameDraw`), et pour finir
    /// la lecture de la manette (`ReadPad`, dans `FrameEnd`) : `keys` tenues, `frames` images
    /// depuis la lecture d'avant (2 quand le jeu n'est pas en retard).
    ///
    /// Rend vrai au tour où la carte s'arrête (un écran demandé, les deux fondus de sortie
    /// arrivés à −16) : ce tour-là ne dessine pas ; la carte reprendra par [`Field::come_back`].
    pub fn tour(&mut self, keys: u16, frames: u16) -> bool {
        let p = self.player;
        self.toggled = false;
        self.sounds.clear();
        self.scene.played.clear();
        self.scene.played_bytes.clear();
        // La tâche d'écriture de la sauvegarde avance au début de chaque tour (`FrameStart`).
        self.dialog.backup_step();
        self.dialog.draws = DialogDraws::default();
        // `AdvDirectorMapLoadStates` : la fin d'une entrée.
        self.entry_states();
        // `MosaicAnimStep` et `WinRectAnimStep`, au début du tour (avant les états du
        // directeur).
        self.scene.mosaic.step();
        // Le rectangle écrit WIN0 par-dessus les fenêtres d'une réplique.
        if self.scene.win_rect.step() {
            self.dialog.talk_windows = false;
        }
        // `BgScrollPathStep`, avant la frappe : un motif posé par le texte n'avance qu'au tour
        // suivant `[CRA][CONFIRMÉ EXP-073 : sonde, image 27 121]`.
        self.scene.bg_scroll.step();
        self.scene.map_scroll.step();
        // X ou B : seulement le joueur pile sur une case, et la variable 0x1B non nulle (au
        // début de l'histoire, le menu est interdit ; sans variables, aucun script : permis) ;
        // ils n'agissent que sur la carte, ou menu ouvert une fois la roue arrivée, le joueur
        // immobile `[CRA][code lu : CommanderPanelToggleInput]`.
        let pen = self.pad.pen.take();
        if self.actors[p].aligned() && self.scene.vars.get(0x1B) != Some(&0) {
            // Le stylet posé sur le bouton « Open Menu », en haut à droite : comme X.
            if pen.is_some_and(|(x, y)| x > 0x9F && y < 0x11) {
                self.pad.pressed |= keys::X;
                self.pad.held |= keys::X;
            }
            let a = &self.actors[p];
            let allowed = (self.state == 0 || (self.state == 0xD && self.menu.radius == 0))
                && a.vel_x == 0
                && a.vel_y == 0
                && a.free != 0;
            let pad = &self.pad;
            let toggle = (pad.pressed & keys::X != 0 && pad.held == keys::X)
                || (pad.pressed & keys::B != 0 && self.menu.flag == 1);
            self.toggled = toggle && allowed;
            if self.toggled {
                self.menu.flag = if self.menu.flag == 1 { 2 } else { 1 };
            }
        }
        // `AdvDirectorRun` ne répartit les états que les deux fondus au repos (pendant une sortie
        // ou une entrée, la carte vit sans eux) `[CRA][code lu ; CONFIRMÉ EXP-067]`.
        let fading = self.fades.iter().any(|f| f.active) && self.state != 0x23;
        if !fading {
            self.footstep();
        }
        match if fading { -1 } else { self.state } {
            0 => {
                // `AdvScriptPollTriggers` d'abord : un PNJ à qui l'on parle lance sa partition,
                // jouée dans le même tour (EXP-070).
                let a = &self.actors[p];
                if (a.free != 0 || a.to_target == 0) && self.poll_triggers() {
                    self.state = 0xC;
                    self.run_script();
                } else {
                    self.actors[p].move_bits = 0;
                    if self.actors[p].mode == 0 {
                        if self.menu.flag == 1 {
                            // `AdvMenuIconsResetPalettes` relit `AdvMainMenuItemEnabled` à chaque
                            // ouverture : la variable 0x1B a pu changer depuis le chargement
                            // (entrées 0, 3, 4), et les objets possédés (entrée 2, *Items*)
                            // `[CRA][code lu]`. Sans variables chargées (aucun script), celles
                            // de la sauvegarde restent.
                            if let Some(&v) = self.scene.vars.get(0x1B) {
                                for k in [0, 3, 4] {
                                    self.menu.enabled[k] = v > 0;
                                }
                                self.menu.enabled[2] = self
                                    .scene
                                    .part_counts
                                    .iter()
                                    .any(|((genre, _), &n)| *genre == 14 && n > 0);
                            }
                            self.menu.open();
                            self.state = 0xD;
                            self.sounds.push(SoundRequest::Screen(sounds::MENU_OPEN));
                        } else {
                            let k = self.pad.held;
                            let mut b = bits::RUN;
                            for (key, bit) in [
                                (keys::UP, bits::UP),
                                (keys::DOWN, bits::DOWN),
                                (keys::RIGHT, bits::RIGHT),
                                (keys::LEFT, bits::LEFT),
                                (keys::Y, bits::Y),
                            ] {
                                if k & key != 0 {
                                    b |= bit;
                                }
                            }
                            self.actors[p].move_bits = b;
                        }
                    }
                }
            }
            0xC => self.run_script(),
            7 => self.type_step(),
            0x24 => self.part_get_state(),
            0x23 => self.battle_intro_state(),
            0xD => {
                self.state = self.menu.wheel_input(&mut self.pad, &mut self.sounds);
                if self.state == 0xE {
                    self.dialog.save_step = step::NONE;
                }
                // A sur une icône permise : l'état rangé (`AdvDirectorStateStore`), l'écran
                // demandé.
                if let Some(c) = self.menu.picked {
                    let c = c as usize;
                    if c < SCREENS.len() && self.menu.enabled[c] {
                        self.leaving = Some(SCREENS[c]);
                    }
                }
            }
            0xE => {
                let pressed = self.pad.pressed;
                let (next, brighten, exit) =
                    self.dialog
                        .save_step(pressed, &mut self.menu.choice, &mut self.sounds);
                if brighten {
                    self.menu.icon_fade.start(true);
                }
                if exit {
                    // Exit to Title : le code de sortie 0x16 (l'écran-titre), sans état rangé ;
                    // la roue n'attend plus de questions.
                    self.leaving = Some(EXIT_TO_TITLE);
                    self.menu.after_close = 0;
                }
                if next == 0xD {
                    // `AdvMainMenuLabelDraw`, la marque d'ouverture ; la roue n'attend plus
                    // de questions.
                    self.menu.label = Some(self.menu.choice);
                    self.menu.open_mark = 1;
                    self.menu.after_close = 0;
                }
                self.state = next;
            }
            5 | 6 => {
                let (back, speaker) = self.dialog_return();
                self.state = self.dialog.window_step(self.state, back, &speaker);
            }
            0x10..=0x15 => {
                let (back, _) = self.dialog_return();
                // `AdvMsgMenuChoiceStep` : B ne répond qu'aux questions du menu (l'icône choisie
                // `0x0216718C` à 5 *Save*, 6 *Exit to Title*, 8 la seconde question), jamais à
                // celles d'une partition `[CRA][code lu ; CONFIRMÉ EXP-073 : B pendant la
                // question du vendeur de dioramas]`.
                let cancelable = matches!(self.menu.choice, 5 | 6 | 8);
                self.state = self.dialog.choice_step(
                    self.state,
                    self.pad.held,
                    self.pad.pressed,
                    &mut self.sounds,
                    back,
                    cancelable,
                );
                if self.state == 0xC {
                    self.choice_closed();
                }
            }
            _ => {}
        }
        // `AdvDirectorRun` : la carte part à ce tour (l'état du jeu vient de changer) : l'état du
        // directeur rangé aussitôt, avant le pas des personnages.
        if self.leaving.is_some() && self.stored_actors.is_none() {
            self.stored_actors = Some(
                self.actors
                    .iter()
                    .map(|a| {
                        let chibi = self
                            .chibis
                            .get(usize::from(a.index))
                            .and_then(Option::as_ref);
                        (a.clone(), chibi.map(|c| (c.sequence, c.active)))
                    })
                    .collect(),
            );
        }
        // `AdvPortraitTransitionStep`, puis `AdvNameTagUpdate`, avant les personnages.
        let SceneState {
            portrait,
            program,
            pal_fades,
            ..
        } = &mut self.scene;
        portrait.step(|name| program.as_ref()?.portraits.get(name).cloned());
        // `AdvPalFadesStep`, puis `AdvMapDarkenStep`.
        pal_fades.step(portrait.darken.request);
        portrait.darken.step();
        self.dialog.name_tag_update();
        // L'annonce du combat fige les personnages.
        if self.state != 0x23 {
            self.actors_update();
        }
        self.scene.portrait.apply_mouth();
        // `BgEffectStepBoth(2)` et `AdvLowerPanelWindowUpdate`.
        self.scene.part_get.window_step();
        self.menu.icon_fade.step();
        // `AdvDirectorRun` : un écran demandé, les deux sorties relancées à chaque tour ; quand
        // elles sont toutes deux au but, un dernier pas, `FrameEnd(1)` (la manette lue) et la
        // carte s'arrête, sans dessin `[CRA][code lu ; CONFIRMÉ EXP-067]`.
        if self.leaving.is_some() {
            let a = self.fades[0].start(true, false, STEP_EIGHTH);
            let b = self.fades[1].start(true, false, STEP_EIGHTH);
            if !a && !b {
                self.fades.iter_mut().for_each(|f| _ = f.step());
                self.pad.read(keys, frames);
                // `AdvDirectorStateStore`, au départ.
                self.stored_player = self.player;
                return true;
            }
        }
        // Le jeton des répliques (`D + 0x1C8`), avant le pas des fondus.
        let f = &self.fades[1];
        if !f.active || f.out {
            if self.scene.token < 60 {
                self.scene.token += 1;
            }
        } else {
            self.scene.token = 0;
        }
        self.fades.iter_mut().for_each(|f| _ = f.step());
        self.frame_draw(keys, frames);
        false
    }

    /// `AdvScriptLoadDay` depuis un état rangé lu dans la puce : le lecteur posé sur la commande
    /// `pc` (décalage dans le code), sa pile `calls` (décalages, 0 : case libre) et le dernier
    /// déclencheur parti `cursor` ; la scène reprend là où l'état a été rangé (après « à suivre »,
    /// la scène d'arrivée de la chambre, juste après son `PlayMovie`) `[CRA][code lu ; CONFIRMÉ :
    /// relevé after_look]`.
    pub fn resume_stored_script(&mut self, pc: u32, calls: [u32; 8], cursor: usize) {
        let Some(p) = self.scene.program.as_mut() else {
            return;
        };
        p.vm.pc = Some(pc);
        p.vm.calls = calls;
        p.cursor = Some(cursor);
        self.scene.script = Some(Script::new(DEFAULT_SPEAKER));
    }

    /// La carte reprise au retour d'un écran (`AdvDirectorInit` depuis l'état rangé, puis le
    /// départ d'`AdvDirectorRun`) `[CRA][code lu ; CONFIRMÉ EXP-067]` : personnages, caméra,
    /// état du directeur et menu gardés (la roue ouverte, l'icône choisie, son étiquette) ; les
    /// chibis rechargés repartent de leur première page ; un premier dessin (`keys` : les
    /// touches que lit sa fin d'image, `frames` ses images) ; puis les entrées en fondu des deux
    /// écrans, depuis le noir, ou le blanc si la luminosité gardée l'est ([`Field::saved_white`]).
    pub fn come_back(&mut self, keys: u16, frames: u16) {
        self.leaving = None;
        // `AdvActorsSnapshotRestore` : les personnages repris de la photo du départ (ce que le
        // fondu de sortie a fait depuis est perdu) : la case, les orientations, les ordres, le
        // mode, le trajet imposé (son pas, son attente, son orientation), la séquence du chibi.
        if let Some(stored) = self.stored_actors.take()
            && stored.len() == self.actors.len()
        {
            for (a, (s, chibi)) in self.actors.iter_mut().zip(stored) {
                (a.x, a.y) = ((s.x >> 15) << 15, (s.y >> 15) << 15);
                (a.facing, a.prev_facing, a.facing_plus1) =
                    (s.facing, s.prev_facing, s.facing_plus1);
                (a.move_bits, a.move_order, a.blocked_mark) =
                    (s.move_bits, s.move_order, s.blocked_mark);
                (a.present, a.free, a.solid) = (s.present, s.free, s.solid);
                (a.pushable, a.push_ready, a.talk_turn) = (s.pushable, s.push_ready, s.talk_turn);
                (a.leader, a.mode, a.trail) = (s.leader, s.mode, s.trail);
                a.route = s.route;
                if let (Some((sequence, active)), Some(Some(c))) =
                    (chibi, self.chibis.get_mut(usize::from(a.index)))
                {
                    (c.sequence, c.active) = (sequence, active);
                }
            }
        }
        // Ce que la photo ne garde pas repart comme `AdvActorSetup` le pose.
        for a in &mut self.actors {
            a.to_target = 0;
            a.unstick = false;
            a.seen = false;
            a.route.passed = false;
        }
        // Le groupe relevé (`AdvPartyRecordOrder`), puis les variables de l'arrivée
        // (`AdvActorsPlaceAtArrival`, `AdvMapPlayBgm`).
        self.record_party_order();
        if let Some(v) = self.scene.vars.get_mut(0x14) {
            *v = 0;
        }
        self.entry_vars_done();
        // `AdvDirectorInit` : `MosaicAnimInit` (les fonds sans mosaïque) ; les bandes de
        // cinémascope rechargées (`AdvCinescoLoad`), cachées : l'état rangé ne les garde pas.
        self.scene.mosaic = Mosaic::default();
        self.scene.bars = false;
        self.scene.bars_anim = None;
        // `AdvScriptLoadDay` (appelé par `AdvDirectorInit`, état rangé ou non) : le personnage
        // retenu et son orientation à −1 ; `End` ne le retourne donc plus `[CRA][code lu ;
        // CONFIRMÉ EXP-073 : sonde held_probe.lua, l'écriture à 0x02142F78, image 4 957]`.
        self.scene.interlocutor = None;
        // Le parcours de la caméra oublié (le suivi, son centre et le personnage suivi sont
        // gardés par l'état rangé).
        self.scene.pan.clear();
        // `AdvDirectorInit` efface le directeur : l'entrée en fondu a lieu, le rectangle de
        // fenêtre couvre l'écran (`WinRectAnimInit`).
        self.scene.no_entry_fade = false;
        self.scene.win_rect = WinRect::default();
        // `BgScrollPathInit` : les trajets effacés.
        self.scene.bg_scroll = BgScroll::default();
        // Le préréglage retenu rejoué, sans boucle (`AdvBgScrollPresetStart`, puis
        // `BgScrollPathSetLoop(0)`) `[CRA][code lu]`.
        self.scene.map_scroll = BgScroll::default();
        if let Some(frames) = self.scene.scroll_kept {
            self.scene.map_scroll.preset(&bg_scroll::SWAY, frames);
        }
        self.scene.battle_intro = 0;
        // Le portrait éteint ; le dernier côté donné est gardé par l'état rangé (`+0x38A`).
        self.scene.portrait = Portrait {
            side: self.scene.portrait.side,
            ..Portrait::default()
        };
        // `AdvScriptLoadDay` : le fichier du script rechargé (les `Condition` oublient leur
        // résultat) ; le lecteur, sa pile et les déclencheurs passés repris de l'état rangé.
        if let Some(p) = self.scene.program.as_mut() {
            p.reload();
        }
        self.dialog.talk_windows = false;
        self.menu.picked = None;
        if self.state == 0xD {
            self.menu.label = Some(self.menu.choice);
        }
        for chibi in self.chibis.iter_mut().flatten() {
            chibi.page = 0;
            chibi.time = 0;
        }
        // `AdvDirectorInit` efface le directeur, les noms des sprites avec ;
        // `AdvActorsLoadChibiSprites` les relie : seul le premier personnage d'un fichier en
        // reprend le nom (la vitesse fixe), ses homonymes n'en ont plus, même s'ils gardaient
        // celui d'une carte d'avant `[CRA][code lu ; CONFIRMÉ : relevé movie18, image 5 986]`.
        let mut loaded: Vec<Arc<[Track]>> = Vec::new();
        for a in &self.actors {
            if let Some(Some(c)) = self.chibis.get_mut(usize::from(a.index)) {
                let own = !loaded.iter().any(|t| Arc::ptr_eq(t, &c.tracks));
                c.fixed_speed = own && c.fixed_file;
                loaded.push(c.tracks.clone());
            }
        }
        // La carte rechargée (`AdvMapLoad`) : ses cellules animées repartent de leur première
        // page `[CRA][hypothèse vérifiée EXP-073 : les captures du pont du bateau après le film]`.
        for cell in &mut self.cells {
            cell.player.page = 0;
            cell.player.time = 0;
        }
        self.cells_restore();
        // Le genre d'une porte n'est pas rangé : celle du poste de police (genre 5) demande
        // ensuite le contact, comme les autres `[CRA][code lu]`.
        for d in &mut self.doors {
            d.kind = 0;
        }
        // Les portes reposées d'après la place du joueur, 3 cases plus bas s'il ne regarde pas
        // vers le haut `[CRA][code lu : AdvDirectorInit]`.
        if let Some(a) = self.actors.get(self.player) {
            let down = if a.facing == 3 { 0 } else { 3 };
            self.doors_init_at(a.x >> 15, (a.y >> 15) + down);
        }
        self.fades = [ScreenFade::new(0), ScreenFade::new(1)];
        // Le dernier fondu de palette du script rejoué (`AdvPalFadeGroupStart`), juste avant le
        // premier dessin.
        self.scene.pal_fades.come_back();
        self.frame_draw(keys, frames);
        // La fiche effacée : le compteur de la mer vaut 0 au premier tour de la reprise (le
        // premier dessin ne l'avance pas) `[CRA][hypothèse vérifiée EXP-073 : les captures du
        // pont du bateau après le film, les 40 valeurs essayées]`.
        self.sea_clock = 0;
        // `AdvDirectorRun` : l'écran du bas entre en fondu, celui du haut par
        // `AdvSceneFadeInStart`.
        let white = std::mem::take(&mut self.saved_white);
        self.fades[0].start(false, white, STEP_EIGHTH);
        self.scene_fade_in(white);
    }

    /// `AdvDirectorFrameDraw` : la roue (si elle se montre), l'OAM du tour faite avec les pages
    /// d'avant ce pas, la manette lue, puis l'avance des animations.
    pub(super) fn frame_draw(&mut self, keys: u16, frames: u16) {
        let choice = self.menu.choice;
        self.wheel = (self.state == 0xD || self.state == 0xE || matches!(choice, 5 | 6 | 8))
            .then(|| self.menu.wheel_step());
        if !self.cells_control_step() {
            self.state = 0xC;
        }
        self.shown = self.compute_shown();
        // Ce que `AdvPortraitDraw` dessine à ce tour, avant l'avance de l'animation.
        self.portrait_shown = self.scene.portrait.anim.as_ref().map(PortraitAnim::shown);
        self.pad.read(keys, frames);
        // `AdvPortraitAnimStep`, après `FrameEnd`.
        if let Some(a) = self.scene.portrait.anim.as_mut() {
            a.tick();
        }
        // La carte tout à fait noire (l'annonce du combat, niveau `+0x393` à 0) : ni les chibis,
        // ni les cellules, ni la mer n'avancent.
        if self.scene.portrait.darken.level != 0 {
            self.anim_step();
            self.cells_step();
            self.sea_clock = (self.sea_clock + 2) % 80;
        }
    }

    /// `AdvFieldActorsUpdate`, sans le passage vers une autre carte : chaque personnage présent
    /// avec un sprite fait son pas, puis la caméra suit le personnage suivi.
    pub fn actors_update(&mut self) {
        // `AdvDoorsClearTriggers`.
        for d in &mut self.doors {
            d.triggered = false;
        }
        self.cross_warps();
        let p = self.player;
        for i in 0..self.actors.len() {
            if !(self.actors[i].has_sprite && self.actors[i].present) {
                continue;
            }
            self.actors[i].anim_changed = false;
            self.grid_walk_update(i);
            self.move_step(i);
            let a = &self.actors[i];
            if i == p && a.vel_x == 0 && a.vel_y == 0 && self.blocked(i) {
                self.actors[i].unstick = true;
            }
            self.doors_check_actor(i);
        }
        self.doors_animate();
        self.camera_update();
    }

    /// `AdvActorGridWalkUpdate` : sur une case, l'ordre de marche tiré des directions ; entre
    /// deux cases, la vitesse bridée pour finir pile sur la case.
    fn grid_walk_update(&mut self, i: usize) {
        // Suivi (`AdvActorFollowStep`) ; le trajet imposé par un script
        // (`AdvActorScriptPathStep`), sans animation retenue.
        self.follow_step(i);
        if self.actors[i].anim_held {
            self.actors[i].move_bits = 0;
        } else {
            self.route_step(i);
        }
        let a = &mut self.actors[i];
        let b = a.move_bits;
        let any = b & bits::DIRECTIONS != 0;
        if a.aligned() {
            if any {
                if b & (bits::RIGHT | bits::LEFT) == 0 {
                    a.blocked_mark = 0;
                    if b & bits::UP != 0 {
                        a.facing_plus1 = 4;
                    } else if b & bits::DOWN != 0 {
                        a.facing_plus1 = 1;
                    }
                } else if b & (bits::UP | bits::DOWN) == 0 {
                    a.blocked_mark = 0;
                    if b & bits::RIGHT != 0 {
                        a.facing_plus1 = 3;
                    } else if b & bits::LEFT != 0 {
                        a.facing_plus1 = 2;
                    }
                }
                // Une seule direction : la verticale d'abord si le personnage regarde en haut
                // ou en bas, ou vient de retenir une verticale.
                let vertical_first = ((a.facing == 0 || a.facing == 3) && a.facing_plus1 == 0)
                    || a.facing_plus1 == 4
                    || a.facing_plus1 == 1;
                let order = |bit: u8| b & bit != 0;
                let pick = if vertical_first {
                    [
                        (bits::UP, 1),
                        (bits::DOWN, 4),
                        (bits::RIGHT, 2),
                        (bits::LEFT, 3),
                    ]
                } else {
                    [
                        (bits::RIGHT, 2),
                        (bits::LEFT, 3),
                        (bits::UP, 1),
                        (bits::DOWN, 4),
                    ]
                };
                if let Some(&(_, o)) = pick.iter().find(|(bit, _)| order(*bit)) {
                    a.move_order = o;
                }
                if a.mode == 0 {
                    let run = b & bits::RUN != 0;
                    if run {
                        a.move_order += 4;
                    }
                    if a.free != 0 || a.to_target != 0 {
                        a.walk_speed = if run { RUN_SPEED } else { WALK_SPEED };
                    }
                }
            } else if a.move_order != 0 {
                a.x &= !0xFFF;
                a.y &= !0xFFF;
                a.facing_plus1 = 0;
                a.move_order = 0;
            }
        } else if a.move_order != 0
            || (a.vel_x < 0 && b & bits::RIGHT != 0)
            || (a.vel_y < 0 && b & bits::DOWN != 0)
            || (a.vel_x > 0 && b & bits::LEFT != 0)
            || (a.vel_y > 0 && b & bits::UP != 0)
        {
            // Entre deux cases : le prochain bord de case dans le sens de la marche ; si la
            // vitesse le dépasserait, elle est réduite pour s'y arrêter (sauf si la croix
            // continue dans ce sens).
            let (sx, sy) = (a.vel_x.signum(), a.vel_y.signum());
            let (mut tx, mut ty) = (cell_edge(a.x, sx), cell_edge(a.y, sy));
            // Une marche seule vise sa cible, et la serre axe par axe dès qu'elle est à moins
            // d'un pas sur l'un des deux (EXP-072).
            let mut any = any;
            if a.free == 0 && a.to_target != 0 {
                (tx, ty) = (a.target[0], a.target[1]);
                if (tx - a.x).abs() < a.walk_speed || (ty - a.y).abs() < a.walk_speed {
                    any = false;
                }
            }
            if any {
                let horizontal = a.facing == 1 || a.facing == 2;
                let dist = if horizontal {
                    sx * (tx - a.x)
                } else {
                    sy * (ty - a.y)
                }
                .abs();
                if dist < a.walk_speed {
                    let held = match a.facing {
                        0 => bits::DOWN,
                        1 => bits::LEFT,
                        2 => bits::RIGHT,
                        _ => bits::UP,
                    };
                    if b & held == 0 {
                        a.walk_speed = dist;
                    }
                }
            } else {
                if sx != 0 && (tx - a.x).abs() < a.walk_speed {
                    a.walk_speed = sx * (tx - a.x);
                }
                if sy != 0 && (ty - a.y).abs() < a.walk_speed {
                    a.walk_speed = sy * (ty - a.y);
                }
            }
        }
    }

    /// `AdvActorMoveStep` : la vitesse tirée de l'ordre de marche, les obstacles (autres
    /// personnages, puis murs, avec glissement), le pas.
    fn move_step(&mut self, i: usize) {
        let (old_vx, old_vy) = (self.actors[i].vel_x, self.actors[i].vel_y);
        let a = &mut self.actors[i];
        a.vel_x = 0;
        a.vel_y = 0;
        let s = a.walk_speed;
        match a.move_order {
            1 | 5 => a.vel_y = -s,
            2 | 6 => a.vel_x = s,
            3 | 7 => a.vel_x = -s,
            4 | 8 => a.vel_y = s,
            _ => {}
        }
        let changed;
        if self.actors[i].move_order == 0 {
            changed = self.actors[i].face_move_dir();
        } else {
            let mut blocked = false;
            let mut wall = 0;
            if self.actors[i].free != 0 && self.actors[i].mode == 0 {
                blocked = self.blocked(i);
                if blocked && self.actors[i].aligned() {
                    // Un personnage devant : tourner dans le sens que demande aussi la croix.
                    let a = &mut self.actors[i];
                    let b = a.move_bits;
                    if a.vel_y == 0 {
                        if a.vel_x != 0 {
                            if b & bits::DOWN != 0 {
                                a.vel_y += a.vel_x.abs();
                                a.vel_x = 0;
                            } else if b & bits::UP != 0 {
                                a.vel_y -= a.vel_x.abs();
                                a.vel_x = 0;
                            }
                        }
                    } else if b & bits::RIGHT != 0 {
                        a.vel_x += a.vel_y.abs();
                        a.vel_y = 0;
                    } else if b & bits::LEFT != 0 {
                        a.vel_x -= a.vel_y.abs();
                        a.vel_y = 0;
                    }
                    if self.actors[i].vel_x != 0 || self.actors[i].vel_y != 0 {
                        blocked = self.blocked(i);
                        if !blocked {
                            self.actors[i].move_order = self.actors[i].order_from_velocity();
                        }
                    }
                }
                wall = self.map_collide(i);
                if self.actors[i].aligned() && wall != 0 && wall < 3 {
                    // Un mur à moitié : glisser de côté (1 : vers + , 2 : vers −).
                    let a = &mut self.actors[i];
                    let sign = if wall == 2 { -1 } else { 1 };
                    if a.vel_x == 0 {
                        if a.vel_y != 0 {
                            a.vel_x += sign * a.vel_y.abs();
                            a.vel_y = 0;
                        }
                    } else {
                        a.vel_y += sign * a.vel_x.abs();
                        a.vel_x = 0;
                    }
                    wall = self.map_collide(i);
                    if wall == 0 {
                        self.actors[i].move_order = self.actors[i].order_from_velocity();
                        blocked = self.blocked(i);
                    }
                }
            }
            changed = self.actors[i].face_move_dir();
            let a = &mut self.actors[i];
            if wall == 0 && !blocked {
                if a.pushable && !a.push_ready {
                    a.move_bits = 0;
                    a.push_ready = true;
                }
            } else if a.aligned() {
                a.vel_x = 0;
                a.vel_y = 0;
                a.move_order = 0;
            } else {
                // Bloqué entre deux cases : finir le pas jusqu'au bord de la case.
                let (sx, sy) = (a.vel_x.signum(), a.vel_y.signum());
                if sx != 0 {
                    let to = cell_edge(a.x, sx) - a.x;
                    if to.abs() < a.walk_speed {
                        a.vel_x = sx * to;
                        if to < 0 {
                            a.vel_x = -a.vel_x;
                        }
                    }
                }
                if sy != 0 {
                    let to = cell_edge(a.y, sy) - a.y;
                    if to.abs() < a.walk_speed {
                        a.vel_y = sy * to;
                        if to < 0 {
                            a.vel_y = -a.vel_y;
                        }
                    }
                }
            }
        }
        let a = &mut self.actors[i];
        a.x += a.vel_x;
        a.y += a.vel_y;
        // La traîne (`AdvActorMoveStep`) : la case du personnage, comptée en avant s'il avance
        // vers la droite ou le bas entre deux cases ; si elle n'est pas la dernière retenue, la
        // traîne glisse d'un cran et la retient `[CRA][code lu ; CONFIRMÉ EXP-067]`.
        let ahead = |v: i32, p: i32| i32::from(v > 0 && (p >> 12) % 8 != 0);
        let cell = (
            (a.x >> 15) + ahead(a.vel_x, a.x),
            (a.y >> 15) + ahead(a.vel_y, a.y),
        );
        if (a.trail[8] >> 15, a.trail[9] >> 15) != cell {
            a.trail.copy_within(2.., 0);
            a.trail[8] = cell.0 << 15;
            a.trail[9] = cell.1 << 15;
        }
        // Pile sur sa cible, une marche seule finit : le personnage redevient libre (genre 2 :
        // il disparaît, une sortie) (EXP-072).
        a.arrived = false;
        if a.to_target != 0 && a.target == [a.x, a.y] {
            if a.to_target == 2 {
                a.present = false;
            }
            let (vx, vy) = (a.vel_x, a.vel_y);
            a.vel_x = 0;
            a.vel_y = 0;
            if self.blocked(i) {
                self.actors[i].unstick = true;
            }
            let a = &mut self.actors[i];
            a.vel_x = vx;
            a.vel_y = vy;
            a.to_target = 0;
            a.free = 1;
            a.move_bits = 0;
            a.arrived = true;
        }
        let a = &self.actors[i];
        if a.vel_x != old_vx || a.vel_y != old_vy || changed {
            self.actors[i].anim_changed = true;
            self.update_walk_anim(i);
        }
    }

    /// `AdvActorFollowStep` : un personnage qui ne marche pas librement prend ses directions
    /// vers sa cible (`to_target` ; `AdvActorFlagMoveDirs`, seuil 0 : toute distance non
    /// nulle) `[CRA][code lu ; EXP-072]`.
    fn follow_step(&mut self, i: usize) {
        let a = &self.actors[i];
        if a.free != 0 {
            return;
        }
        let (mut dx, mut dy, mut speed) = (0, 0, 0);
        let mut run = None;
        if a.to_target != 0 {
            // Vers sa cible (l'entrée par un passage).
            dx = a.target[0] - a.x;
            dy = a.target[1] - a.y;
        } else if let Some(l) = self.actors.get(usize::from(a.leader)) {
            // `AdvActorFollowStep` : vers la deuxième place mémorisée du meneur (`+0xB8`), sauf
            // sur un axe où le meneur est à moins d'une case, ou de l'autre côté.
            dx = l.trail[2] - a.x;
            dy = l.trail[3] - a.y;
            let (lx, ly) = (l.x - a.x, l.y - a.y);
            if lx.abs() < 0x8000 || (dx >= 0 && lx <= 0) || (dx <= 0 && lx >= 0) {
                dx = 0;
            }
            if ly.abs() < 0x8000 || (dy >= 0 && ly <= 0) || (dy <= 0 && ly >= 0) {
                dy = 0;
            }
            // Tout près (une case et demie au plus) : sur la même ligne, pas de pas de côté.
            if lx.abs() + ly.abs() < 0x18001 {
                if ly == 0 {
                    dx = 0;
                }
                if lx == 0 {
                    dy = 0;
                }
            }
            if dx != 0 || dy != 0 {
                // Les deux axes : celui de l'orientation du meneur.
                if dx != 0 && dy != 0 {
                    match l.facing {
                        0 | 3 => dy = 0,
                        1 | 2 => dx = 0,
                        _ => {}
                    }
                }
                // Sa vitesse, au moins 2 px par tour s'il marche librement ; il court s'il court.
                speed = l.walk_speed;
                if speed == 0 || (speed < 0x2000 && l.free != 0 && l.mode == 0) {
                    speed = 0x2000;
                }
                run = Some(l.move_bits & bits::RUN != 0);
            }
        }
        let a = &mut self.actors[i];
        a.move_bits = 0;
        if let Some(run) = run {
            a.walk_speed = speed;
            if run {
                a.move_bits |= bits::RUN;
            }
        }
        // `AdvActorFlagMoveDirs`.
        for (hit, bit) in [
            (dy < 0 && speed <= dy.abs(), bits::UP),
            (dy > 0 && speed <= dy.abs(), bits::DOWN),
            (dx > 0 && speed <= dx.abs(), bits::RIGHT),
            (dx < 0 && speed <= dx.abs(), bits::LEFT),
        ] {
            if hit {
                a.move_bits |= bit;
            }
        }
    }

    /// `AdvActorUpdateWalkAnim` : la séquence du chibi selon l'orientation, + 4 en marchant,
    /// + 8 en courant (vitesse > 2,0) ; elle repart toujours de sa première page.
    ///
    /// L'orientation imposée par un trajet (`+0x94` si `+0x98`) remplace la sienne.
    fn update_walk_anim(&mut self, i: usize) {
        let a = &self.actors[i];
        let gait = match (a.move_order, a.walk_speed > WALK_SPEED) {
            (0, _) => 0,
            (_, true) => 8,
            (_, false) => 4,
        };
        let facing = if a.route.forced {
            a.route.forced_facing
        } else {
            a.facing
        };
        let sequence = facing + gait;
        if let Some(Some(chibi)) = self.chibis.get_mut(usize::from(a.index)) {
            chibi.restart(sequence);
        }
    }

    /// `AdvChibiSpritesAnimStep` (fin du tour, après l'envoi de l'OAM) : pour chaque sprite
    /// chargé, dans l'ordre des numéros, une vitesse tirée au hasard quand une pose de repos
    /// (séquences 0 à 3) repart de sa première page, 1,0 sur les autres pages, 1,0 toujours
    /// pour `deka`, `james`, `robo` et `boss` (après le tirage) ; puis l'avance de 2,0.
    fn anim_step(&mut self) {
        for chibi in self.chibis.iter_mut().flatten() {
            if chibi.active {
                if chibi.page == 0 && chibi.time == 0 && chibi.sequence < 4 {
                    chibi.speed = i32::from(self.rand.draw(0x1800)) + 0x400;
                } else if chibi.page != 0 {
                    chibi.speed = 0x1000;
                }
                if chibi.fixed_speed {
                    chibi.speed = 0x1000;
                }
            }
            chibi.step(0x2000);
        }
    }

    /// `AdvActorBlockedByActors` pour le personnage n° `i`.
    fn blocked(&mut self, i: usize) -> bool {
        let mut a = self.actors[i].clone();
        let r = self.blocked_by_actors(&mut a);
        self.actors[i].unstick = a.unstick;
        r
    }

    /// `AdvActorBlockedByActors` : la boîte de `a`, avancée de sa vitesse et étendue aux cases
    /// entières, touche-t-elle celle d'un autre personnage solide ? `a` peut être une copie
    /// déplacée (`AdvActorCanSidestep`) ; seul son `+0xDD` change.
    fn blocked_by_actors(&self, a: &mut Actor) -> bool {
        if !a.solid {
            a.unstick = false;
            return false;
        }
        let [mut l, mut t, mut w, mut h] = a.rect_px();
        l += (a.vel_x + 0x800) >> 12;
        t += (a.vel_y + 0x800) >> 12;
        snap(&mut l, &mut w);
        snap(&mut t, &mut h);
        for (k, o) in self.actors.iter().enumerate() {
            if k == usize::from(a.index)
                || !a.has_sprite
                || !o.has_sprite
                || !o.present
                || a.leader != 0xFF
                || o.leader != 0xFF
                || !(o.push_ready || o.pushable)
            {
                continue;
            }
            let [mut ol, mut ot, mut ow, mut oh] = o.rect_px();
            snap(&mut ol, &mut ow);
            snap(&mut ot, &mut oh);
            if l < ol + ow && ol < l + w && t < ot + oh && ot < t + h {
                // La poussée d'un personnage poussable (`+0xA9`) n'est pas faite ici : le jeu
                // n'écrit jamais ce drapeau qu'à 0 (`0x02131BC0`) `[CRA][code lu]`.
                return !a.unstick;
            }
        }
        a.unstick = false;
        false
    }

    /// `AdvActorMapCollide` : 0 libre, 1 ou 2 glisser de côté (vers + ou −), 3 bloqué.
    fn map_collide(&mut self, i: usize) -> i32 {
        let a = &self.actors[i];
        let probe = |v: i32| if v < 0 { v } else { v.signum() << 15 };
        let (px, py) = (probe(a.vel_x), probe(a.vel_y));
        if !a.has_sprite || (px == 0 && py == 0) {
            return 0;
        }
        let [rx, ry, rw, rh] = HIT_RECTS[a.rect];
        let (x0, y0) = (
            (a.x >> 12) + (px >> 12) - 16 + rx * 8,
            (a.y >> 12) + (py >> 12) - 32 + ry * 8,
        );
        // Le bord avant, élargi d'une boîte de chaque côté : 3 × n cases.
        let (mut x, mut y, step, n);
        if px == 0 {
            x = x0 - rw * 8;
            y = y0;
            if py > 0 {
                y += rh * 8;
                if y % 8 == 0 {
                    y -= 8;
                }
            }
            step = (8, 0);
            n = rw;
        } else {
            x = x0;
            y = y0 - rh * 8;
            if px > 0 {
                x += rw * 8;
                if x % 8 == 0 {
                    x -= 8;
                }
            }
            step = (0, 8);
            n = rh;
        }
        let cells: Vec<u16> = (0..3 * n)
            .map(|k| self.grid.tile_at(x + step.0 * k, y + step.1 * k))
            .collect();
        let solid = |from: i32| {
            cells[from as usize..(from + n) as usize]
                .iter()
                .filter(|&&c| c == 1 || c == 2)
                .count()
        };
        if solid(n) == 0 {
            return 0;
        }
        // Libre en glissant d'une boîte vers − (fenêtre n − 1) ou vers + (fenêtre n + 1) ?
        let mut r = 3;
        if solid(n - 1) == 0 {
            r = if self.can_sidestep(i, 2) { 2 } else { 3 };
        } else if solid(n + 1) == 0 {
            r = if self.can_sidestep(i, 1) { 1 } else { 3 };
        }
        if r == 3 {
            let a = &mut self.actors[i];
            a.blocked_mark = 2;
            let b = a.move_bits;
            match a.facing_plus1 {
                4 | 1 => {
                    if b & bits::RIGHT != 0 {
                        r = 1;
                    } else if b & bits::LEFT != 0 {
                        r = 2;
                    }
                }
                2 | 3 => {
                    if b & bits::UP != 0 {
                        r = 2;
                    } else if b & bits::DOWN != 0 {
                        r = 1;
                    }
                }
                _ => {}
            }
        }
        r
    }

    /// `AdvActorCanSidestep` : une copie arrêtée, décalée d'une case de côté (1 : vers +,
    /// 2 : vers −) puis d'une case en avant, touche-t-elle un personnage ?
    fn can_sidestep(&self, i: usize, side: i32) -> bool {
        let mut c = self.actors[i].clone();
        c.vel_x = 0;
        c.vel_y = 0;
        let shift = if side == 1 { CELL } else { -CELL };
        match c.facing_plus1 {
            4 | 1 => {
                c.x += shift;
                if self.blocked_by_actors(&mut c) {
                    return false;
                }
                c.y += if c.facing_plus1 == 1 { CELL } else { -CELL };
                !self.blocked_by_actors(&mut c)
            }
            2 | 3 => {
                c.y += shift;
                if self.blocked_by_actors(&mut c) {
                    return false;
                }
                c.x += if c.facing_plus1 == 3 { CELL } else { -CELL };
                !self.blocked_by_actors(&mut c)
            }
            _ => false,
        }
    }
}

/// Étend un côté de boîte aux cases entières : un bord hors grille ajoute une case et le
/// début est ramené au bord de sa case (reste tronqué vers zéro, comme `Div32Signed`).
fn snap(start: &mut i32, len: &mut i32) {
    let rem = *start % 8;
    if rem != 0 {
        *len += 8;
    }
    *start -= rem;
}

/// La classe (0 à 15) et le niveau (1 à 9) d'une expérience (`ExpToClassLevel`)
/// `[CRA][code lu ; CONFIRMÉ EXP-065]` : on ajoute les seuils de la table classe par classe,
/// niveau par niveau ; le premier total qui dépasse l'expérience donne la classe et le niveau.
/// Au-delà du dernier total : `None` (le jeu laisse alors ses sorties telles quelles ;
/// l'expérience est bornée à 9 999, sous le dernier total).
pub fn class_level(exp: i32, thresholds: &[[i32; 9]; 16]) -> Option<(usize, u8)> {
    let mut total = 0;
    for (class, levels) in thresholds.iter().enumerate() {
        for (level, step) in levels.iter().enumerate() {
            total += step;
            if exp < total {
                return Some((class, level as u8 + 1));
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    #[test]
    fn class_level_adds_the_thresholds_in_order() {
        let mut table = [[0; 9]; 16];
        for (c, row) in table.iter_mut().enumerate() {
            *row = [8 + c as i32; 9];
        }
        assert_eq!(super::class_level(0, &table), Some((0, 1)));
        assert_eq!(super::class_level(49, &table), Some((0, 7)));
        assert_eq!(super::class_level(72, &table), Some((1, 1)));
        assert_eq!(super::class_level(i32::MAX, &table), None);
    }
    use super::*;

    fn open_grid() -> Grid {
        Grid::new(vec![0; 4096])
    }

    fn hero(x: i32, y: i32) -> Actor {
        Actor {
            present: true,
            has_sprite: true,
            free: 1,
            solid: true,
            x: x << 12,
            y: y << 12,
            walk_speed: 0x1000,
            leader: 0xFF,
            follower: 0xFF,
            push_ready: true,
            ..Actor::default()
        }
    }

    fn field(actors: Vec<Actor>, grid: Grid) -> Field {
        Field {
            grid,
            actors,
            player: 0,
            stored_player: 0,
            portrait_shown: None,
            followed: 0,
            camera: Camera {
                bounds: [0, 0, 512, 512],
                x: 0,
                y: 0,
            },
            chibis: Vec::new(),
            rand: Rand::from_seed(0),
            shown: Vec::new(),
            state: 0,
            menu: Menu::default(),
            pad: Pad::default(),
            wheel: None,
            toggled: false,
            fades: [ScreenFade::lit(0), ScreenFade::lit(1)],
            leaving: None,
            stored_actors: None,
            dialog: Dialog::default(),
            sounds: Vec::new(),
            footsteps: 0,
            scene: SceneState::default(),
            crossed: None,
            warps: Vec::new(),
            warps_enabled: true,
            next_map: None,
            named_map: None,
            just_entered: false,
            cells: Vec::new(),
            doors: Vec::new(),
            sea_clock: 0,
            map: 0,
            entry_music: false,
            saved_white: false,
        }
    }

    /// Un tour avec la croix `k` déjà lue par la manette (lue à la fin du tour d'avant).
    fn walk(f: &mut Field, k: u16) {
        f.pad.read(k, 2);
        f.tour(k, 2);
    }

    #[test]
    fn walks_four_pixels_per_tour_and_stops_on_a_cell() {
        let mut f = field(vec![hero(272, 232)], open_grid());
        walk(&mut f, keys::RIGHT);
        assert_eq!(f.actors[0].x >> 12, 276);
        walk(&mut f, 0);
        assert_eq!(f.actors[0].x >> 12, 280);
        walk(&mut f, 0);
        assert_eq!((f.actors[0].x >> 12, f.actors[0].move_order), (280, 0));
    }

    /// Le menu : interdit tant que la variable 0x1B vaut 0 ; ensuite X, ou le stylet posé sur
    /// « Open Menu » en haut à droite de l'écran du bas (et nulle part ailleurs).
    #[test]
    fn the_menu_waits_for_the_story_then_opens_by_x_or_pen() {
        let opened = |unlocked: i32, key: u16, pen: Option<(i32, i32)>| {
            let mut f = field(vec![hero(272, 232)], open_grid());
            f.scene.vars = vec![0; 0x100];
            f.scene.vars[0x1B] = unlocked;
            f.pad.read(key, 2);
            f.pad.pen = pen;
            f.tour(key, 2);
            f.menu.flag == 1
        };
        assert!(!opened(0, keys::X, None), "interdit au début de l'histoire");
        assert!(!opened(0, 0, Some((0xA0, 0x10))));
        assert!(opened(1, keys::X, None));
        assert!(opened(1, 0, Some((0xA0, 0x10))));
        assert!(!opened(1, 0, Some((0x9F, 0x10))));
        assert!(!opened(1, 0, Some((0xA0, 0x11))));
    }

    #[test]
    fn no_diagonal() {
        let mut f = field(vec![hero(272, 232)], open_grid());
        walk(&mut f, keys::RIGHT | keys::UP);
        assert_eq!((f.actors[0].x >> 12, f.actors[0].y >> 12), (272, 228));
    }

    #[test]
    fn a_wall_stops_the_hero() {
        // Un mur sur toute la rangée y = 240 à 247 : boîte au-dessus des pieds, arrêt à y = 240.
        let mut entries = vec![0u16; 4096];
        for cx in 0..32 {
            entries[cx + 30 * 32] = 1;
        }
        let mut f = field(vec![hero(32, 224)], Grid::new(entries));
        for _ in 0..10 {
            walk(&mut f, keys::DOWN);
        }
        assert_eq!(f.actors[0].y >> 12, 240);
    }

    #[test]
    fn camera_is_centered_then_clamped() {
        let mut c = Camera {
            bounds: [0, 0, 464, 512],
            x: 0,
            y: 0,
        };
        c.follow(272 << 12, 232 << 12);
        assert_eq!((c.x, c.y), (144, 136));
        c.follow(408 << 12, 432 << 12);
        assert_eq!((c.x, c.y), (208, 320));
    }

    #[test]
    fn x_opens_the_wheel_and_b_closes_it() {
        let mut f = field(vec![hero(272, 232)], open_grid());
        walk(&mut f, keys::X);
        assert_eq!((f.state, f.menu.flag, f.menu.radius), (0xD, 1, 0x58000));
        // B pendant l'ouverture : ignoré tant que le rayon n'est pas revenu à 0.
        walk(&mut f, keys::B);
        assert_eq!(f.menu.flag, 1);
        for _ in 0..12 {
            walk(&mut f, 0);
        }
        assert_eq!(f.menu.radius, 0);
        // B une fois la roue arrivée : la fermeture part dans le même tour (la roue avance en
        // fin de tour) ; l'état revient à 0 quand le rayon passe au-dessus de −0x28000.
        walk(&mut f, keys::B);
        assert_eq!(f.menu.radius, -0x58000);
        for _ in 0..7 {
            walk(&mut f, 0);
        }
        assert_eq!(f.state, 0xD);
        walk(&mut f, 0);
        assert_eq!(f.state, 0);
    }

    #[test]
    fn x_while_walking_does_not_open() {
        let mut f = field(vec![hero(272, 232)], open_grid());
        walk(&mut f, keys::RIGHT);
        walk(&mut f, keys::RIGHT | keys::X);
        assert_eq!(f.state, 0);
    }
}
