//! Le Garage, son menu (`GarageSceneRun`, état 0 ; EXP-067, Garage, G1 partie c).
//!
//! Image : un carrousel de cinq colonnes (*Customize*, *Diorama*, *Polish*, *Load/Save*,
//! *Exit*). Gauche et droite tournent le carrousel et ferment la liste de la colonne ; quand on
//! lâche, la liste se déplie sous l'icône (6 tours) ; haut et bas y choisissent une entrée ;
//! A la lance, B quitte. Un fondu de 5 tours ouvre et ferme le Garage ; tant qu'une tâche est en
//! cours (un fondu), les touches ne comptent pas.
//!
//! Ici, seule la logique du menu ; les écrans qu'ouvrent les entrées (G2 à G6) seront ajoutés
//! à cette même scène. Fiche : `docs/re/systems/garage-menu.md`.

pub mod brush_scene;
pub mod customize;
pub mod dio_sprites;
pub mod diorama;
pub mod polish;
pub mod pose_edit;
pub mod pose_limit;
pub mod pose_robo;
pub mod skeleton;
pub mod special;
pub mod top;

use crate::adventure::{Pad, keys};
use crate::bg_effect::{BgEffects, state as fx};
use crate::part_view::{
    Framing, Job, ModelMusic, Part, PartView, SoundStep, body_framing, legs_framing, part_framing,
};
use crate::rand::Rand;
use crate::rename::{Outcome, RenameScreen, RenameTables};
use customize::{PartList, Picked, SlotCatalog, TouchRepeat, act};
use top::{ColumnLook, TopObj};

/// Les sons communs demandés (`SoundCommonSePlay(1, n)`) `[CRA][CONFIRMÉ EXP-067]`.
pub mod sounds {
    /// A sur une entrée (et *Test Fire*, *Random Select*).
    pub const OK: u8 = 7;
    /// B : sortie.
    pub const BACK: u8 = 8;
    /// Une colonne ou une entrée qui change.
    pub const MOVE: u8 = 9;
    /// Une pièce essayée prête dans la vitrine (`EndRoboPartsMarkReady`).
    pub const PART_READY: u8 = 23;
}

/// La répétition d'une flèche tenue dans les menus (`PadMenuLeft` … : `PadKeyPressedOrRepeat`
/// avec `PadRepeatIntervalMenu` = 8 et `PadRepeatDelayMenu` = 20) : premier coup à 28 images de
/// tenue, puis toutes les 8.
const REPEAT: (u16, u16) = (8, 20);

/// La durée des fondus de la table `0x02114C00` utilisés par le menu, en tours.
const FADE_TOURS: i32 = 5;

/// Les drapeaux du mode d'entrée (`GarageScene + 8`, `GarageApplyModeFlags`).
pub mod flags {
    /// *Test Fire* permis (bouton R).
    pub const TEST_FIRE: u32 = 0x40;
    /// *Random Select* permis (bouton L).
    pub const RANDOM: u32 = 0x8000;
    /// Le mode 1, celui de la carte `[CONFIRMÉ EXP-067 G1 a]`.
    pub const FROM_MAP: u32 = TEST_FIRE | RANDOM;
    /// Start lance le combat (`GarageTopInputStartBattle`) : le mode 2, le bouton *Garage* de
    /// l'écran d'avant-combat `[CRA][code lu]`.
    pub const START_BATTLE: u32 = 0x20;
    /// Le mode 3 (le Robo de l'adversaire, sans édition) et le mode 4 (le Robo montré) `[CRA][code
    /// lu ; CONFIRMÉ EXP-070]`.
    pub const ENEMY: u32 = 0x10000;
    pub const SHOWN: u32 = 0x20000;
}

/// Les genres de colonnes (`GarageMenuColumn + 0`).
pub mod kinds {
    pub const CUSTOMIZE: u8 = 0;
    pub const DIORAMA: u8 = 2;
    pub const POLISH: u8 = 4;
    pub const DATA: u8 = 6;
    pub const EXIT: u8 = 8;
}

/// Une colonne : son genre, les étiquettes de ses entrées (les cellules de `obj_m_256` :
/// `sub_body` … `sub_leg`, `sub_pose`, `sub_diorama`, `sub_brush`, `sub_load`, `sub_save`,
/// `sub_exit`) et leur nombre.
pub type Column = ColumnLook;

/// Les colonnes du mode 1 (`GarageMenuBuildColumns` sans drapeau particulier ;
/// `GarageMenuKind4Allowed` vrai hors modes 2 et 5 ; *Save Garage Data* présent hors modes 5 et
/// 6) `[CRA][code lu ; CONFIRMÉ EXP-067 G1 a]`.
pub const MAP_COLUMNS: [Column; 5] = [
    Column {
        kind: kinds::CUSTOMIZE,
        labels: [0xC, 0xE, 0x10, 0x12, 0x14],
        entries: 5,
    },
    Column {
        kind: kinds::DIORAMA,
        labels: [0x16, 0x18, 0x1A, 0x7FFF, 0x7FFF],
        entries: 3,
    },
    Column {
        kind: kinds::POLISH,
        labels: [0x1C, 0x7FFF, 0x7FFF, 0x7FFF, 0x7FFF],
        entries: 1,
    },
    Column {
        kind: kinds::DATA,
        labels: [0x20, 0x1E, 0x7FFF, 0x7FFF, 0x7FFF],
        entries: 2,
    },
    Column {
        kind: kinds::EXIT,
        labels: [0x22, 0x7FFF, 0x7FFF, 0x7FFF, 0x7FFF],
        entries: 1,
    },
];

/// Les icônes des colonnes, une fois descendues (table `0x02115E88`) : centres en pixels de
/// l'écran du bas. Le stylet les touche à ±16 pixels (droite et bas exclus).
const ICONS: [(i32, i32); 5] = [(20, 16), (60, 16), (100, 16), (140, 16), (180, 16)];

/// Le fondu de luminosité des deux écrans (`BrightLerp`, `+0x13414`) : de `start` à `target`
/// (20.12) en `duration` tours ; la luminosité écrite est `value >> 12`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Fade {
    pub active: bool,
    pub value: i32,
    pub time: i32,
    pub duration: i32,
    pub start: i32,
    pub target: i32,
    /// Ce qui suit la fin (le rappel de la table `0x02114C00`).
    pub end: Option<FadeEnd>,
}

/// Ce que fait la fin d'un fondu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FadeEnd {
    /// Une sortie : le code (`+0x10`) posé.
    Exit(u32),
    /// Mode 3 (`0x1E`) : la fiche de la pièce de l'adversaire fermée, retour au menu.
    ViewOnlyBack,
    /// `0x020E4EE0` (n° `0x17`) : un diorama choisi, retour au menu.
    DioramaChosen,
    /// `GarageFadeEndOpen…List` (n° 7 à `0xB`) : la liste de l'emplacement ouverte.
    OpenList(usize),
    /// `GarageFadeEndEquip…` (n° `0x12` à `0x16`) : la pièce posée, retour au menu.
    Equip(usize),
    /// `GarageFadeEndReload…` (n° `0x18` à `0x1C`) : la pièce portée rechargée, retour au menu.
    Back(usize),
    /// `GarageFadeEndOpenLoadList`, `…SaveList` (n° `0x21`, `0x1F`) : la liste des tiroirs
    /// (genre 6 ou 7) ouverte.
    OpenData(u8),
    /// `GarageFadeEndLoadListBack`, `…SaveListBack` (n° `0x23`, `0x20`) : le Robo mis de côté
    /// remis, retour au menu.
    DataBack,
    /// `GarageFadeEndLoadSlot` (n° `0x22`) : le tiroir chargé, retour au menu.
    LoadSlot,
    /// `GarageFadeEndOpenRename` (n° `0x24`) : le clavier.
    OpenRename,
    /// `GarageFadeEndSaveSlot` (n° `0x25`) : le Robo rangé dans le tiroir, retour au menu.
    SaveSlot,
    /// `GarageFadeEndRenameBack` (n° `0x26`) : la liste revient.
    RenameBack,
    /// La fin du fondu n° `0x2C` (le Robo rechargé à l'ouverture du clavier) : un verrou du
    /// clavier levé (`0x020E4754`).
    RenameUnlock,
    /// `0x020E4724` (n° `0x2D`) : *Polish Robo* ouvert depuis le menu (état 6), le fondu n°
    /// `0x2B`, une tâche rendue.
    OpenPolish,
    /// `0x020E46FC` (n° `0x2E`) : *Polish* ouvert depuis la liste (état 7), le fondu n° `0x2B`.
    OpenPolishFromList,
    /// `0x020E46D4` (n° `0x2F`) : l'établi fermé, retour au menu, le fondu n° `0x29`.
    PolishBack,
    /// `0x020E46AC` (n° `0x30`) : l'établi fermé, retour à la liste, le fondu n° `0x29`.
    PolishBackToList,
}

/// Ce qu'un appel différé de 10 images lance (`GarageScheduleDelayedCall`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Delayed {
    /// `GarageDelayedFadeOpen…List` : le menu sort, le fondu n° 7 + emplacement.
    OpenList(usize),
    /// `GarageDelayedFadeEquip…` : le fondu n° `0x12` + emplacement.
    Equip(usize),
    /// `GarageDelayedFadeReload…` : le fondu n° `0x18` + emplacement.
    Back(usize),
    /// `GarageDelayedFadeToTestArena` (le menu) : le fondu n° 2, sortie `0x20000000`.
    TestFire,
    /// `0x0210B9F8` (une liste, l'action `0x8D`) : le fondu n° 3, sortie `0x40000000` (la
    /// reprise).
    TestFireResume,
    /// `GarageDelayedFadeOpenLoadList`, `…SaveList` : le menu sort, le fondu n° `0x21` ou
    /// `0x1F`.
    OpenData(u8),
    /// `GarageDelayedOpenLoadQuestion` : l'état 16, la question.
    LoadQuestion,
    /// `GarageDelayedFadeOpenRename` : le fondu n° `0x24`.
    OpenRename,
    /// `GarageDelayedFadeLoadListBack`, `…SaveListBack` : le fondu n° `0x23` ou `0x20`.
    DataBack,
    /// `GarageDataConfirmEnd` : la question fermée (No) ou le fondu n° `0x22` (Yes).
    QuestionEnd,
    /// *Polish Robo* (le menu) : le menu sort, le fondu n° `0x2D`.
    Polish,
    /// *Polish* d'une liste (l'action `0x8C`) : le fondu n° `0x2E`.
    PolishFromList,
    /// `GarageDelayedOpenView`, `…OpenPose` : l'état 1 ou 2, le menu sort, puis l'écran dans
    /// 10 images (un appel qui en arme un autre : sa tâche reste).
    OpenDio(diorama::Screen),
    /// `GarageDelayedViewEvent`, `…PoseEvent` : une tâche rendue, puis `GarageDioEvent(2 ou 1)`.
    DioEvent(diorama::Screen),
    /// `0x0210BE5C` : la sortie de *View* ou de *Pose* : icônes rangées, caméra ramenée, puis
    /// `0x0210BD7C` dans 10 images.
    DioExit,
    /// `0x0210BD7C` : une tâche rendue, l'écran du haut refait, le menu revient.
    DioExitEnd,
    /// `0x0210BC24` : un diorama choisi, le fondu n° `0x17`.
    DioramaChosen,
    /// La réponse à la question (`0x0210C2D8`, `0x0210C1E4` : *Yes* ; `0x0210C288`,
    /// `0x0210C194` : *No*) : le cadre fermé, l'état d'avant.
    Answer(bool),
    /// `GarageDelayedSpecialPose` : la transformation du corps, ou son retour.
    SpecialPose,
}

/// Ce que le Garage rend en partant à l'entraînement, et ce qu'il relit en revenant
/// (`GarageRequest` : `+0x44`, `+0x48`, `+0x4C` à `+0x58`, les noms en `+0x1C`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TestFireExit {
    pub column: i32,
    pub entry: i32,
    /// La liste à reprendre (résultat 7) : l'emplacement et la ligne du catalogue essayée.
    pub resume: Option<(usize, usize)>,
    /// Les lignes du catalogue des cinq pièces du combat : les portées, la pièce essayée à la
    /// place de celle de son genre.
    pub lines: [usize; 5],
}

/// Les codes de sortie de l'entraînement (`GarageFadeEndExitTest`, `GarageFadeEndExitResume`).
pub mod exits {
    pub const TEST_FIRE: u32 = 0x2000_0000;
    pub const TEST_FIRE_RESUME: u32 = 0x4000_0000;
    /// Start au mode 2 (`GarageFadeEndExitBattle`, fondu n° 4, résultat 8) : le combat, sans
    /// repasser par l'écran d'avant-combat `[CRA][code lu]`.
    pub const BATTLE: u32 = 0x8000_0000;
    /// Une démo (mode 7) dont le délai est passé (fondu 5, résultat 9).
    pub const DEMO_TIMEOUT: u32 = 0x0200_0000;
    /// Une démo coupée par une vraie touche ou le vrai stylet (fondu 6, résultat 10).
    pub const DEMO_CUT: u32 = 0x0400_0000;
}

/// La minuterie d'une démo du Garage (mode 7, `GarageIdleTimeoutCheck`) `[CRA][code lu ;
/// CONFIRMÉ EXP-067 G7]`. L'appelant pose `now` (les tics de la console) et `live` (une vraie
/// touche A, B, Start ou le vrai stylet) avant chaque tour.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DemoClock {
    /// Le délai en ms (demande `+0x64` : 45 000 ou 100 000).
    pub delay_ms: u64,
    /// Les tics lus à la création (`+0x144B4`).
    pub start: u64,
    pub now: u64,
    pub live: bool,
    /// Le fondu de fin lancé (`+0x144BC`) : plus aucune vérification.
    pub ended: bool,
}

impl DemoClock {
    /// Les ms écoulées : tics × 64 / 33 514 (`0x82EA`), division entière.
    pub fn elapsed_ms(&self) -> u64 {
        self.now.wrapping_sub(self.start).wrapping_mul(64) / 0x82EA
    }
}

/// Ce que la liste a fait à un tour, pour son dessin (l'objet `GarageCusObj`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListEvent {
    /// `GarageCusObjShow(1)` (et le texte de la pièce) : à l'ouverture, puis à la fin de
    /// l'effet de fond.
    Show,
    /// `GaragePartListOnRowChanged` : le curseur et les cadres replacés.
    Row,
    /// Un autre onglet (après sa ligne) : la barre redessinée, les icônes de rang ; la flèche
    /// qui réagit (`Some(gauche, appui neuf)`), aucune au stylet sur la barre.
    Tab(Option<(bool, bool)>),
    /// Le bouton *Confirm* pressé (une pièce posée), le bouton *Back* pressé, le bouton
    /// *Polish* pressé (l'établi va s'ouvrir).
    Confirm,
    Back,
    Polish,
    /// L'icône *Test Fire* du coin pressée (`0x0210F3E4(0x800)`).
    TestFire,
    /// *Load* : l'écran de la liste caché pour la question (`GarageCusObjShow(0)`).
    Hide,
    /// La question montrée, fin de l'ouverture de BG3 (`GarageCusChoiceButtonsShow`,
    /// `GarageLoadConfirmMsgShow`, le curseur sur Yes).
    Question,
    /// Le choix basculé (vrai : Yes) : la surbrillance et le curseur.
    Choice(bool),
    /// La réponse (vrai : Yes) : le bouton choisi et le curseur pulsent.
    Answer(bool),
    /// No : la question cachée (`GarageCusChoiceButtonsShow(0)`, texte effacé).
    QuestionClosed,
}

/// L'attente des appels différés, en images.
const DELAY_FRAMES: i32 = 10;

/// Les pièces que le Garage connaît : le catalogue de chaque genre et la ligne portée.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Parts {
    pub catalogs: [SlotCatalog; 5],
    pub equipped: [usize; 5],
    /// Les dioramas (catégorie 13, liste de genre 5) et la ligne du diorama porté (fiche
    /// d'équipement `+0x2C`) `[CRA][code lu ; CONFIRMÉ EXP-067 G6 a]`.
    pub dioramas: SlotCatalog,
    pub diorama: usize,
    /// Le cadrage de chaque diorama dans sa liste (`ViewCamFrameByKind(…, 13)` : fiche
    /// `perform/diorama` `+0x1F4` la distance, `+0x1F8` la hauteur visée).
    pub diorama_frames: Vec<(i32, i32)>,
    /// Le nombre possédé de chaque diorama (les 62 octets qui suivent ses drapeaux), montré
    /// « ×NN » dans la liste.
    pub diorama_counts: Vec<u8>,
    /// Le modèle de remplacement de chaque genre (`SP_05`, `gun999`…), montré pour une pièce
    /// « ??? » : tailles du modèle et de l'archive de salissure.
    pub placeholders: [(u32, u32); 5],
    /// Les pièces de base de *POSE* (X : `gun998`, `bomb998`, `pod998`, `leg998`) : la taille
    /// de leur modèle et de leur archive de salissure.
    pub base_parts: [(u32, u32); 4],
    /// La taille du corps de remplacement (`SP_05`, `perform/body +0x24`).
    pub placeholder_body_size: i32,
    /// Les 8 tiroirs de *Load / Save Garage Data* (fiches d'équipement 1 à 8 du bloc de
    /// partie) : la ligne du catalogue de chacune des cinq pièces, et leurs noms (25 octets,
    /// `0x020CE260`) `[CRA][code lu ; CONFIRMÉ EXP-067 G4 a]`.
    pub drawers: [[usize; 5]; 8],
    pub drawer_names: [Vec<u8>; 8],
    /// La fiche de décor de chaque tiroir, appliquée avec ses pièces.
    pub drawer_decors: Vec<Decor>,
    /// Les tiroirs où le Robo a été rangé depuis la lecture de la partie (`GarageFadeEndSaveSlot`
    /// y recopie toute la fiche, pas seulement les pièces) : à réécrire dans le bloc de partie.
    pub stored: [bool; 8],
    /// Les touches du clavier et les mots interdits (`msg_nameinput`).
    pub rename: RenameTables,
    /// Les points visés du cadrage du gun, de la bombe et du pod sur le corps porté (l'os
    /// visé posé, [`hadron_sim::part_view::part_framing`]), **à chaque image de la pose** du
    /// genre : la tâche de cadrage lit l'os à l'image où en est l'animation du corps
    /// (`EndRoboJointRestPos` : le corps joué à blanc tel quel) `[CRA][CONFIRMÉ EXP-067 G3 e]`.
    /// Calculés par l'appelant, qui a les modèles (et les recalcule quand le corps porté change).
    pub aims: [Vec<[i32; 3]>; 3],
    /// *Polish Robo* (G5) : les nombres des chiffons *Normal*, *Super*, *Dirty* (objets ITM04 à
    /// ITM06 de la partie), l'usure du *Super* (mot `+0x2E84`), les règles de `cmn001` et la
    /// main au Garage (option 5 : gauche).
    pub cloths: [i32; 3],
    pub wear: i32,
    pub polish_rules: polish::Rules,
    pub left_hand: bool,
    /// Les sons d'ambiance de la maquette de chaque ligne de `dioramas` (aucun : muette).
    pub ambients: Vec<Option<crate::part_view::Ambient>>,
}

impl Parts {
    /// Les tailles du modèle montré pour la ligne `line` de l'emplacement `slot` et de son
    /// archive de salissure.
    pub(crate) fn shown_size(&self, slot: usize, line: usize) -> (u32, u32) {
        let l = &self.catalogs[slot].lines[line];
        if l.flags & 2 != 0 {
            (l.size, l.dirt)
        } else {
            self.placeholders[slot]
        }
    }

    /// Le cadrage de la vitrine pour la ligne `line` de l'emplacement `slot`
    /// (`PartViewJob*CamFrame`, `PartViewCamTweenToFraming`) `[CRA][CONFIRMÉ EXP-067 G2 d5b]` :
    /// un corps d'après sa taille (celle de `SP_05` pour un corps « ??? »), les jambes d'après
    /// celle du corps porté, le gun, la bombe et le pod d'après leur point visé.
    pub fn framing(&self, slot: usize, line: usize) -> Framing {
        let body_size = |line: usize| {
            let l = &self.catalogs[0].lines[line];
            if l.flags & 2 != 0 {
                l.body_size
            } else {
                self.placeholder_body_size
            }
        };
        match slot {
            0 => body_framing(body_size(line)),
            4 => legs_framing(body_size(self.equipped[0])),
            _ => part_framing(
                Part::ALL[slot],
                self.aims[slot - 1].first().copied().unwrap_or_default(),
            ),
        }
    }

    /// Les points visés de chaque image de la pose pour l'emplacement `slot` (vide pour le corps
    /// et les jambes, cadrés d'après des tailles).
    pub fn aim_frames(&self, slot: usize) -> Vec<[i32; 3]> {
        match slot {
            1..=3 => self.aims[slot - 1].clone(),
            _ => Vec::new(),
        }
    }

    /// Les tailles des modèles de l'équipement et de leurs archives de salissure.
    /// Le cadrage de la maquette du diorama `line` dans sa liste : distance et hauteur de sa
    /// fiche, angles (`0x1000`, 0), le champ des pièces.
    pub fn diorama_framing(&self, line: usize) -> crate::part_view::Framing {
        let (distance, height) = self.diorama_frames.get(line).copied().unwrap_or((0, 0));
        crate::part_view::Framing {
            target: [0, height, 0],
            distance,
            angles: [0x1000, 0, 0, 0],
            lens: crate::part_view::PART_LENS,
        }
    }

    pub fn equipped_sizes(&self) -> ([u32; 5], [u32; 5]) {
        let s: [(u32, u32); 5] = std::array::from_fn(|k| self.shown_size(k, self.equipped[k]));
        (s.map(|v| v.0), s.map(|v| v.1))
    }
}

impl Fade {
    /// `BrightnessLerpStep` : rend vrai au tour qui finit (le tour d'après la dernière valeur).
    pub(crate) fn step(&mut self) -> bool {
        if !self.active {
            return false;
        }
        self.time += 1;
        let over = self.time > self.duration;
        self.time = self.time.min(self.duration);
        // Poids = temps / durée (division vers zéro), chaque produit arrondi.
        let w = (self.time << 12) / self.duration;
        let part = |v: i32, k: i32| ((i64::from(v) * i64::from(k) + 0x800) >> 12) as i32;
        self.value = part(self.start, 0x1000 - w) + part(self.target, w);
        if over {
            self.active = false;
        }
        over
    }

    /// La luminosité écrite sur les deux écrans (`SetBrightnessA` et `B`) : −16 noir, 0 normale.
    pub fn brightness(&self) -> i32 {
        self.value >> 12
    }
}

/// Le stylet tel que le jeu le garde (`TouchState`, `0x020C85CC`) : le relevé d'avant et le
/// courant, chacun posé ou non à (x, y).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Touch {
    pub was_down: bool,
    pub down: bool,
    pub x: i32,
    pub y: i32,
}

/// L'état du stylet en entier (`TouchState`) : le relevé d'avant et le courant, chacun
/// `[x, y, posé, validité]` (`TouchSample`) ; pour les relevés rejoués des démos.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TouchState {
    pub prev: [u16; 4],
    pub cur: [u16; 4],
}

impl TouchState {
    /// `TouchStateUpdate` : range le relevé `new` `[CRA][code lu ; CONFIRMÉ EXP-067 G7]`.
    /// Un stylet qui se lève garde la dernière place ; un relevé posé mais invalide (validité
    /// non nulle) est ignoré.
    pub fn update(&mut self, new: [u16; 4]) {
        let down = |s: &[u16; 4]| s[2] == 1;
        if !down(&new) && down(&self.cur) {
            // Le lever : le courant prend la place d'avant, puis devient l'ancien ; le neuf
            // garde la place du courant.
            let lifted = [self.cur[0], self.cur[1], new[2], new[3]];
            self.prev = [self.prev[0], self.prev[1], self.cur[2], self.cur[3]];
            self.cur = lifted;
        } else if !down(&new) || new[3] == 0 {
            self.prev = self.cur;
            self.cur = new;
            if !down(&self.cur) || self.cur[3] != 0 {
                self.cur[..2].copy_from_slice(&self.prev[..2]);
            }
            if down(&self.cur) && !down(&self.prev) {
                self.prev[..2].copy_from_slice(&self.cur[..2]);
            }
        }
    }

    /// Ce que lit le Garage.
    pub fn touch(&self) -> Touch {
        Touch {
            was_down: self.prev[2] == 1,
            down: self.cur[2] == 1,
            x: i32::from(self.cur[0]),
            y: i32::from(self.cur[1]),
        }
    }
}

impl Touch {
    /// `ReadTouchState` : le stylet vient d'être posé.
    pub fn pressed(&self) -> bool {
        self.down && !self.was_down
    }
}

/// Ce qu'une entrée demande quand A la lance (ou le stylet), et que le menu ne fait pas
/// lui-même : un écran des morceaux G2 à G6.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Request {
    /// L'entrée `entry` de la colonne de genre `kind` (appel différé de 10 images dans le
    /// jeu) ; celles de *Customize* sont faites par le Garage.
    Entry { kind: u8, entry: i32 },
    /// R : *Test Fire* (G3).
    TestFire,
    /// L + A, + haut, + bas : *Random Select* (G2), avec le critère du tirage (4, `0x1C`, `0x18`).
    Random(u8),
}

/// Ce qu'un tour a fait.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tour {
    /// Les sons demandés, dans l'ordre.
    pub sounds: Vec<u8>,
    /// Une demande pour un autre écran.
    pub request: Option<Request>,
    /// Le Garage est fini à ce tour (`GarageTryBuildExitResult`) : code de sortie posé.
    pub done: bool,
    /// Une colonne a été montrée à ce tour (`GarageTopMenuShowColumn`) : ses textes réécrits.
    pub column_shown: bool,
    /// Les tirages de *Random Select* rendus, dans l'ordre.
    pub draws: Vec<u16>,
    /// Ce que la liste a fait, dans l'ordre.
    pub list: Vec<ListEvent>,
    /// Les pas de son (musiques des maquettes, pile), dans l'ordre ; au premier tour, aussi
    /// ceux de la mise en place.
    pub music: Vec<SoundStep>,
}

/// Amélioration PC (13.6) : ce que la souris désigne dans le menu ou une liste. Désigner ce qui
/// est déjà choisi le valide (A), comme toucher la ligne courante d'une liste de la DS.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pick {
    /// Une colonne du menu ; une entrée de la colonne ouverte.
    Column(i32),
    Entry(i32),
    /// Une ligne du catalogue de la liste ouverte (un tiroir, de 0 à 7).
    Line(usize),
    /// La molette : des entrées ou des lignes plus bas (négatif : plus haut).
    Step(i32),
}

/// La scène du Garage (`GarageScene`, `0x144C0` octets) : ce qui compte pour la logique du menu.
#[derive(Clone, Debug)]
pub struct Garage {
    /// Les drapeaux du mode (`+8`).
    pub flags: u32,
    /// Le code de sortie (`+0x10`) : `0x10000000` sortie ordinaire.
    pub exit_code: u32,
    /// Prêt (`+0x14`) : plus aucune tâche en cours, les touches sont lues.
    pub ready: bool,
    /// Les tâches en cours (`+0x18`).
    pub busy: i32,
    /// L'état (`+0x1C`, table de 20 rappels) : 0, le menu.
    pub state: i32,
    /// La liste de la colonne (`+0xA9B8`) : 0 fermée, 1 en dépliage, 2 ouverte.
    pub submenu: i32,
    pub columns: Vec<Column>,
    /// Colonne et entrée choisies, colonne d'avant (`GarageMenu` `+0`, `+4`, `+8`).
    pub column: i32,
    pub entry: i32,
    pub prev_column: i32,
    /// Amélioration PC (13.6) : l'ordre où haut et bas parcourent les cinq pièces de *Customize*,
    /// posé par l'appelant qui les range autrement à l'écran ; `None` : l'ordre du jeu.
    pub entry_order: Option<[i32; 5]>,
    /// Amélioration PC (13.6) : dans une liste (pièces, dioramas, tiroirs), haut et bas parcourent
    /// toute la catégorie ; faux : l'onglet seul, comme le jeu.
    pub whole_list: bool,
    /// Ce que la souris désigne à ce tour ([`Pick`]), posé par l'appelant ; oublié à la fin du tour
    /// si le Garage n'écoutait pas.
    pub picked: Option<Pick>,
    pub fade: Fade,
    /// L'objet du menu : ses sprites et leurs glissements.
    pub top: TopObj,
    /// Le rang 0 à 3 des cinq pièces portées (lignes de la colonne des pièces).
    pub tiers: [i32; 5],
    /// *Customize* : les pièces, la liste ouverte (`in_list`), l'appel différé, la répétition
    /// du stylet, les effets de fond de l'écran du bas (`GarageBgEffectsFrame`).
    pub parts: Parts,
    pub list: PartList,
    pub in_list: bool,
    pub delayed: Option<(Delayed, i32)>,
    pub touch_repeat: TouchRepeat,
    pub effects: BgEffects,
    /// La vitrine et la file de tâches du Garage (`+0x13570`).
    pub view: PartView,
    /// La pièce essayée dans la vitrine pendant une liste (emplacement, ligne du catalogue),
    /// jusqu'au retour, à la pose ou à *Random Select*.
    pub tried: Option<(usize, usize)>,
    /// Le générateur du jeu (`0x020C85B0`), pour *Random Select*.
    pub rand: Rand,
    /// *Load / Save* : le Robo mis de côté à l'ouverture de la liste (`GarageSnapshotTake`,
    /// scène + `0x12C00`), le choix de la question (`+0x24`, vrai : Yes), le clavier (son
    /// crochet de tour, `+0x12FD0`).
    pub snapshot: [usize; 5],
    snapshot_decor: Option<Decor>,
    pub data_choice: bool,
    pub rename: Option<RenameScreen>,
    /// *Polish Robo* (`BrushScreen`, scène + `0xF794`) : l'établi ouvert, les lignes du
    /// catalogue de ses cinq pièces, et ce que chaque sortie a écrit (pour la partie).
    pub polish: Option<Box<polish::Polish>>,
    pub polish_lines: [usize; 5],
    pub polish_writes: Vec<PolishWrite>,
    /// *View Diorama* et *Pose Robo* (`GarageScene + 0xFC`, objet `+0x7268`).
    pub dio: Option<Box<diorama::Diorama>>,
    /// Les sons d'ambiance de la maquette en marche (sa fiche), et leurs compteurs (`+0x138`,
    /// `+0x140` : le prochain départ et le prochain arrêt de chaque voie).
    ambient: Option<(ModelMusic, crate::part_view::Ambient)>,
    ambient_next: [[usize; 2]; 2],
    /// Les tâches de la maquette de la liste des dioramas, rendues au tour suivant.
    pub dio_jobs: u8,
    /// Le diorama porté rechargé au retour de la liste : les tâches qui restent.
    pub dio_reload: u8,
    /// La base du Robo (translation de la matrice de dessin de son os 0), que vise *View
    /// Robo* ; posée par l'appelant, qui a les modèles.
    pub robo_base: [i32; 3],
    /// La caméra du Garage telle que le dernier écran de *Diorama* l'a laissée.
    pub dio_cam: Option<diorama::Cam>,
    /// La caméra de la vitrine en charge (mode 3 du contrôleur) : de l'ouverture d'une liste de
    /// pièces à la tâche du retour (`GarageJobCamOrbitRobo`), qui rend celle du menu.
    pub part_cam: bool,
    /// La pose spéciale du corps est jouée (`HiRobo + 0x2BA8`, fiche `+0x00`).
    pub special: i32,
    /// Où en est cette transformation, et ce que le dernier dessin a montré d'elle.
    pub special_pose: special::Special,
    pub special_shown: Option<(special::Stage, i32)>,
    /// Le dessin qui finit le retour : le corps par son mouvement, les pièces déjà par les os
    /// (`GarageRoboPoseCaptureTween`, appelée entre les deux).
    pub special_split: bool,
    /// Les animations des quatre pièces (gun, bombe, pod, jambes) : arrêtées par une liste ou un
    /// rechargement, demandées avant que la pièce soit prête (`+0x2BAC`), et le nombre de fois
    /// que chacune est repartie de son début (le dessin les suit).
    part_stopped: [bool; 4],
    part_pending: [bool; 4],
    pub part_starts: [u32; 4],
    /// Les os du Robo pour *Pose Robo* : l'entrée (os au repos du modèle, pose de la fiche
    /// d'équipement, os présents), posée par l'appelant, et les os eux-mêmes, nés à la première
    /// ouverture et gardés pour tout le Garage.
    pub pose_input: Option<PoseInput>,
    pub pose_robo: Option<pose_robo::PoseRobo>,
    /// La place du Robo (`HiRobo + 0x272C`) : le repère du diorama plus la place de
    /// l'équipement ; posée par l'appelant, qui a la maquette.
    pub robo_place: [i32; 3],
    /// Les repères de la maquette (`nul_pos1` à 3) relevés au dessin d'avant, posés par
    /// l'appelant qui a la maquette : la simulation en tire alors elle-même la place et la base
    /// du Robo (sans eux, l'appelant pose `robo_place` et `robo_base`).
    pub nul_pos: Option<[[i32; 3]; 3]>,
    /// La place de l'équipement (`+0x5060` : x, hauteur, z), et les remises à zéro de la pose
    /// faites (le fichier : 0 `pose000`, 1 `pose001`), écrites aussitôt dans la fiche
    /// d'équipement.
    pub place: Option<[i32; 3]>,
    pub pose_resets: Vec<usize>,
    /// Le repère du Robo et le sens des pièces gardés d'un écran à l'autre.
    pub dio_slot: Option<i32>,
    pub dio_dirs: Option<[bool; 4]>,
    /// Une démo de l'écran-titre (mode 7) : sa minuterie.
    pub demo: Option<DemoClock>,
    /// Le Robo montré (mode 4, état `0x13`) : le compte à rebours avant la sortie
    /// automatique (`+0x13B44`, 150 tours, `GarageViewOnlyExitTimerArm`).
    pub view_timer: i32,
}

/// Ce que l'appelant donne pour les os de la pose : les 20 os au repos du corps porté, la pose
/// de la fiche d'équipement (rotation et 4 angles par os), les os présents dans le modèle.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PoseInput {
    pub rest: [skeleton::Joint; 20],
    pub exists: [bool; 20],
    /// Les rotules des épaules et des hanches (la contrainte des membres).
    pub sockets: [pose_limit::Socket; 4],
    /// « Reset pose? » : les poses `garage/pose000.bin` et `pose001.bin` (L tenu à la
    /// réponse), et la hauteur de `ofs000.bin` et `ofs001.bin` (X et Z remis à 0).
    pub defaults: [[([i32; 9], [u16; 4]); 20]; 2],
    pub heights: [i32; 2],
    /// La fiche d'équipement 0, celle du Robo porté.
    pub decor: Decor,
    /// Le corps a une pose spéciale (sa fiche `perform/body` vaut 2 en `+0x1AC`) : son bouton
    /// entre dans *Pose Robo* (`0x021101F0`) ; les mouvements de sa transformation.
    pub special: Option<special::SpecialClips>,
}

/// Le décor d'une fiche d'équipement, tout ce qu'elle porte en plus des cinq pièces
/// (`GarageSnapshotApplySection`, `LoadoutRecordStoreSection`) : le diorama (sa ligne), le repère
/// et la place du Robo, la pose (rotation et 4 angles par os), la caméra (œil, angles), la pose
/// spéciale, le sens des pièces `[CRA][code lu ; CONFIRMÉ EXP-074 : drawers]`.
///
/// Image : la photo de la vitrine. L'ouverture du Garage, l'aperçu d'un tiroir et *Load* la
/// remettent en scène ; *Save* et la sortie en prennent une neuve.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Decor {
    pub diorama: usize,
    pub slot: i32,
    pub place: [i32; 3],
    pub pose: [([i32; 9], [u16; 4]); 20],
    pub cam: ([i32; 3], [u16; 4]),
    pub special: i32,
    pub dirs: [bool; 4],
}

/// Ce qu'une sortie de *Polish Robo* écrit dans la partie (`BrushScreenWriteDirt`,
/// `BrushResultApplyCloths`) : les lignes du catalogue des cinq pièces nettoyées, les taches
/// touchées et le niveau de chacune, les nombres des chiffons et l'usure du *Super*.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PolishWrite {
    pub lines: [usize; 5],
    pub touched: [bool; 12],
    pub levels: [i32; 12],
    pub cloths: [i32; 3],
    pub wear: i32,
}

impl Garage {
    /// Le Garage ouvert depuis la carte (mode 1) : `GarageSceneCreate`, puis le fondu d'entrée
    /// n° `0x2A` (de la luminosité de la carte, `brightness` de −16 à 0, à 0 en 5 tours), qui
    /// prend une tâche.
    pub fn from_map(brightness: i32, tiers: [i32; 5]) -> Self {
        let mut top = TopObj::new(&MAP_COLUMNS, true, true);
        top.open(&MAP_COLUMNS, 0, tiers);
        let mut garage = Self {
            flags: flags::FROM_MAP,
            exit_code: 0,
            ready: false,
            busy: 0,
            state: 0,
            submenu: 0,
            columns: MAP_COLUMNS.to_vec(),
            column: 0,
            entry: 0,
            prev_column: 0,
            entry_order: None,
            whole_list: false,
            picked: None,
            fade: Fade::default(),
            top,
            tiers,
            parts: Parts::default(),
            list: PartList::default(),
            in_list: false,
            delayed: None,
            touch_repeat: TouchRepeat::default(),
            effects: BgEffects::default(),
            view: PartView::garage([0; 5], [0; 5]),
            tried: None,
            rand: Rand::from_seed(0),
            snapshot: [0; 5],
            snapshot_decor: None,
            data_choice: false,
            rename: None,
            polish: None,
            polish_lines: [0; 5],
            polish_writes: Vec::new(),
            dio: None,
            ambient: None,
            ambient_next: [[0; 2]; 2],
            dio_jobs: 0,
            dio_reload: 0,
            robo_base: [0; 3],
            dio_cam: None,
            part_cam: false,
            special: 0,
            special_pose: special::Special::default(),
            special_shown: None,
            special_split: false,
            part_stopped: [false; 4],
            part_pending: [false; 4],
            part_starts: [0; 4],
            pose_input: None,
            pose_robo: None,
            robo_place: [0; 3],
            nul_pos: None,
            place: None,
            pose_resets: Vec::new(),
            dio_slot: None,
            dio_dirs: None,
            demo: None,
            view_timer: 0,
        };
        garage.start_fade(Some(brightness << 12), 0, None);
        // `GarageSceneCreate` (modes 0, 1, 7) : la musique empilée, le drapeau de son de la
        // maquette ; puis `GarageEnterTopMenu` la met en marche sur le diorama porté.
        garage.view.music.push(SoundStep::Push);
        garage.view.sound = true;
        garage.view.model_on(ModelMusic::Worn);
        garage
    }

    /// Le Garage autour de l'écran d'avant-combat (EXP-070 ; `GarageApplyModeFlags`,
    /// `GarageMenuBuildColumns`) : mode 2 (le bouton *Garage* : les drapeaux du mode 1 et `0x20`,
    /// les mêmes colonnes), mode 3 (le bouton *Enemy* : `0x10000`, *Customize* et *Exit* sur le
    /// Robo de l'adversaire), mode 4 (la page *Enemy* d'entrée : `0x20000`, aucune colonne, le
    /// Robo montré en état `0x13`) ; le fondu d'entrée part du noir.
    ///
    /// `polish` : la saleté active du combat (la fiche `perform/rule` de la série, `+0xC`) ; au
    /// mode 2, sans elle (l'arcade, la survie), pas de colonne *Polish*
    /// (`GarageMenuKind4Allowed`) `[CRA][code lu ; CONFIRMÉ EXP-074 : arcade_garage]`.
    pub fn before_battle(mode: u8, tiers: [i32; 5], polish: bool) -> Self {
        let mut g = Self::from_map(-16, tiers);
        match mode {
            2 => {
                g.flags = flags::FROM_MAP | flags::START_BATTLE;
                if !polish {
                    g.columns.retain(|c| c.kind != kinds::POLISH);
                    g.top = TopObj::new(&g.columns, true, true);
                    g.top.open(&g.columns, 0, tiers);
                }
            }
            3 => {
                g.flags = flags::ENEMY;
                g.columns = vec![MAP_COLUMNS[0], MAP_COLUMNS[4]];
                // Ni *Test Fire* ni *Random Select* (drapeaux `0x40`, `0x8000` absents).
                g.top = TopObj::new(&g.columns, false, false);
                g.top.enemy = true;
                g.top.open(&g.columns, 0, tiers);
            }
            _ => {
                g.flags = flags::SHOWN;
                g.columns = Vec::new();
                g.state = 0x13;
                g.view_timer = 150;
                // Une colonne de genre 0 sans action, non comptée : le haut de *Customize*
                // (noms, rangs, titre, bannière « Enemy »), sans icône ni bouton.
                g.top = TopObj::new(&[], false, false);
                g.top.enemy = true;
                g.top.open(&[MAP_COLUMNS[0]], 0, tiers);
            }
        }
        g
    }

    /// *Polish Robo* permis (`GarageMenuKind4Allowed`) : la colonne du menu, et le bouton L des
    /// listes (`GarageCusObj + 4`).
    pub fn can_polish(&self) -> bool {
        self.columns.iter().any(|c| c.kind == kinds::POLISH)
    }

    /// Le Garage d'une démo de l'écran-titre (mode 7 : les drapeaux et les colonnes du mode 1),
    /// ouvert aux tics `start` avec le délai `delay_ms` ; le fondu d'entrée part du noir.
    pub fn demo(tiers: [i32; 5], delay_ms: u64, start: u64) -> Self {
        let mut garage = Self::from_map(-16, tiers);
        garage.demo = Some(DemoClock {
            delay_ms,
            start,
            now: start,
            ..DemoClock::default()
        });
        garage
    }

    /// `GarageIdleTimeoutCheck` : vrai si le fondu de fin de démo part à ce tour (le reste du
    /// tour ne lit pas les touches).
    fn demo_check(&mut self) -> bool {
        let Some(clock) = self.demo.as_mut().filter(|c| !c.ended) else {
            return false;
        };
        let code = if clock.live {
            exits::DEMO_CUT
        } else if clock.elapsed_ms() > clock.delay_ms {
            exits::DEMO_TIMEOUT
        } else {
            return false;
        };
        clock.ended = true;
        self.fade_out(FadeEnd::Exit(code));
        true
    }

    /// Les pièces du Garage et l'état du générateur (`0x020C85B0`) à l'entrée.
    pub fn with_parts(mut self, parts: Parts, rand: u32) -> Self {
        let (sizes, dirt) = parts.equipped_sizes();
        self.view = self.view.carried_to(PartView::garage(sizes, dirt));
        self.parts = parts;
        self.rand = Rand::from_seed(rand);
        self
    }

    /// Le Garage rouvert après un entraînement (`GarageSceneCreate` avec la fiche que
    /// `GarageBuildExitResult` a remplie) : la colonne et l'entrée d'avant ; avec une reprise
    /// (résultat 7, `GarageResumePartList`), la liste de la pièce essayée au lieu du menu.
    /// Après [`Garage::with_parts`].
    pub fn resume(mut self, exit: &TestFireExit) -> Self {
        self.column = exit.column;
        self.entry = exit.entry;
        self.prev_column = 0;
        match exit.resume {
            None => {
                let right = self.flags & flags::TEST_FIRE != 0;
                let mid = self.flags & flags::RANDOM != 0;
                self.top = TopObj::new(&self.columns, right, mid);
                self.top
                    .open(&self.columns, self.column as usize, self.tiers);
            }
            Some((slot, line)) => {
                self.list = PartList::setup(slot, &self.parts.catalogs[slot], line);
                self.state = self.list.state();
                self.in_list = true;
                self.tried = Some((slot, line));
                // `GarageCusBgCreate` : les plans montrés refaits (`SetVisibleLayersB`).
                self.effects.forget_registers();
                self.list_effect();
                // Le Robo rechargé d'un coup avec la pièce essayée, puis l'écran de la pièce
                // ouvert (`HubSceneOpenScreenFresh`, mode 7) ; ses pièces sont prêtes dès le
                // premier tour : la vitrine n'en annonce aucune (pas de son 23)
                // `[CRA][CONFIRMÉ EXP-067 G3 c]` (lignes `S` de `garage_cus_view.lua`).
                let lines = self.shown_lines();
                let shown: [(u32, u32); 5] =
                    std::array::from_fn(|k| self.parts.shown_size(k, lines[k]));
                self.view = self
                    .view
                    .carried_to(PartView::garage(shown.map(|s| s.0), shown.map(|s| s.1)));
                let framing = self.parts.framing(slot, line);
                self.view.open_garage(Part::ALL[slot], framing);
                self.view.aim_frames = self.parts.aim_frames(slot);
                self.view.states = [4; 5];
            }
        }
        self
    }

    /// La fiche de sortie d'un entraînement (`GarageBuildExitResult`, résultats 6 et 7), une
    /// fois le code de sortie posé.
    pub fn test_fire_exit(&self) -> Option<TestFireExit> {
        let resume = match self.exit_code {
            exits::TEST_FIRE => None,
            exits::TEST_FIRE_RESUME => {
                let slot = self.list.slot;
                Some((slot, self.list.line(&self.parts.catalogs[slot])?))
            }
            _ => return None,
        };
        let mut lines = self.parts.equipped;
        if let Some((slot, line)) = resume {
            lines[slot] = line;
        }
        Some(TestFireExit {
            column: self.column,
            entry: self.entry,
            resume,
            lines,
        })
    }

    /// `GarageFadeStartPreset` : une tâche prise. Départ `Some` (fondu n° `0x2A`, la luminosité
    /// rangée) : la valeur courante devient ce départ ; `None` (fondus de sortie, départ 0) :
    /// la valeur courante reste, le mélange part de 0.
    fn start_fade(&mut self, start: Option<i32>, target: i32, end: Option<FadeEnd>) {
        self.fade = Fade {
            active: true,
            value: start.unwrap_or(self.fade.value),
            time: 0,
            duration: FADE_TOURS,
            start: start.unwrap_or(0),
            target,
            end,
        };
        self.acquire();
    }

    /// Les fondus au noir (départ 0, la valeur gardée), et le fondu n° `0x29` (de −16 à 0).
    fn fade_out(&mut self, end: FadeEnd) {
        self.start_fade(None, -16 << 12, Some(end));
    }

    fn fade_in(&mut self) {
        self.start_fade(Some(-16 << 12), 0, None);
    }

    /// `GarageSceneShutdown`, au tour où le Garage finit : la musique d'avant lui dépilée.
    fn shutdown_sound(&mut self, tour: &Tour) {
        if tour.done {
            // `CommonSeStop(0, 0)`, puis `MenuModelFree` : les sons d'ambiance arrêtés.
            self.view
                .music
                .push(SoundStep::Request(crate::sound::SoundRequest::ScreenStop {
                    n: 0,
                    fade: 0,
                }));
            let stops = self.ambient_stops();
            self.ambient = None;
            self.view.music.extend(stops);
            self.view.music.push(SoundStep::Pop);
        }
    }

    /// `MenuModelStopSounds` : l'arrêt des deux voies d'ambiance de la maquette en marche
    /// (`SoundSeqStopByArcName(3, nom)`, sans fondu ; rien pour un nom absent de l'archive 3).
    fn ambient_stops(&self) -> Vec<SoundStep> {
        let Some((_, a)) = self.ambient else {
            return Vec::new();
        };
        a.voices
            .iter()
            .filter_map(|v| v.stop_index)
            .map(|index| SoundStep::Request(crate::sound::SoundRequest::CueStop { arc: 3, index }))
            .collect()
    }

    /// Les maquettes mises en marche à ce tour (`MenuModelSetMode(0)`, les musiques du carnet) :
    /// la dernière donne les sons d'ambiance ; ses compteurs repartent de 0 si elle change, ou
    /// si la maquette était éteinte au début du tour (`MenuModelClearPairs138` quand le drapeau
    /// 4 était nul).
    fn ambient_turn_on(&mut self, active_before: bool) {
        let steps = std::mem::take(&mut self.view.music);
        let mut active = active_before;
        for step in steps {
            match step {
                // La maquette démontée : ses sons d'ambiance arrêtés, plus aucune maquette.
                SoundStep::Unmount => {
                    let stops = self.ambient_stops();
                    self.view.music.extend(stops);
                    self.ambient = None;
                    active = false;
                }
                SoundStep::Music(sheet) => {
                    let line = match sheet {
                        ModelMusic::Worn => Some(self.parts.diorama),
                        ModelMusic::Line(n) => Some(n),
                        ModelMusic::Parts | ModelMusic::Brush => None,
                    };
                    let ambient = line.and_then(|l| self.parts.ambients.get(l).copied().flatten());
                    let same = self.ambient.map(|(m, _)| m) == Some(sheet);
                    if !same || !active {
                        self.ambient_next = [[0; 2]; 2];
                    }
                    self.ambient = ambient.map(|a| (sheet, a));
                    active = true;
                    self.view.music.push(step);
                }
                _ => self.view.music.push(step),
            }
        }
    }

    /// `GarageBusyAcquire`.
    /// La configuration des touches de la prochaine lecture de la manette (`PadKeyConfigSet`,
    /// rang dans `GameKeyConfigTable`) : à l'établi et dans les écrans de *Diorama* (leurs
    /// questions exceptées), celle de la main du joueur ; ailleurs 0
    /// `[CRA][code lu ; CONFIRMÉ EXP-074]`.
    pub fn key_config(&self) -> usize {
        let question = matches!(self.state, 14 | 15);
        if self.parts.left_hand && (self.polish.is_some() || self.dio.is_some() && !question) {
            crate::KeyConfig::LEFT_HAND
        } else {
            0
        }
    }

    fn acquire(&mut self) {
        self.busy += 1;
        self.ready = false;
    }

    /// `GarageBusyRelease`.
    fn release(&mut self) {
        self.busy -= 1;
        if self.busy < 1 {
            self.busy = 0;
            self.ready = true;
        }
    }

    fn kind(&self) -> u8 {
        self.columns[self.column as usize].kind
    }

    /// La ligne du catalogue que montre la vitrine pour chaque emplacement : la pièce portée,
    /// ou celle qu'on essaie.
    pub fn shown_lines(&self) -> [usize; 5] {
        let mut lines = self.parts.equipped;
        if let Some((slot, line)) = self.tried {
            lines[slot] = line;
        }
        lines
    }

    /// Un tour (`GarageFrameUpdateLogic`) avec la
    /// manette lue à la fin du tour d'avant, le stylet et les images écoulées depuis le tour
    /// d'avant (`FramesSinceLastTick`, l'horloge des glissements et des appels différés).
    pub fn tour(&mut self, pad: &mut Pad, touch: Touch, frames: i32) -> Tour {
        self.tour_picking(pad, touch, (0, 0), frames, &mut polish::NoPick)
    }

    /// Le tour, avec ce que seul *Polish Robo* lit : le déplacement du stylet entre ses deux
    /// relevés (`TouchDeltaX`, `TouchDeltaY`) et le rayon (`picker`).
    pub fn tour_picking(
        &mut self,
        pad: &mut Pad,
        touch: Touch,
        delta: (i32, i32),
        frames: i32,
        picker: &mut dyn polish::Picker,
    ) -> Tour {
        let mut tour = Tour::default();
        let active_before = self.view.model.active;
        // 0. `FrameStart` : un pas de la lecture par tranches.
        self.view.frame_start();
        // 1. Le fondu (`GarageFadeStep`) ; à sa fin, la tâche rendue puis le rappel de fin.
        if self.fade.step() {
            self.release();
            if let Some(end) = self.fade.end {
                self.fade_end(end, &mut tour);
            }
        }
        // 2. La file de tâches (`JobQueueRunHead`).
        self.run_job(&mut tour);
        // 3. L'appel différé (`GarageDelayedCallRun`) : l'attente perd les images du tour ; la
        //    fonction appelée, sa tâche est rendue.
        if let Some((what, wait)) = self.delayed.as_mut() {
            *wait -= frames;
            if *wait < 1 {
                let what = *what;
                self.delayed = None;
                // `DelayedCallStep` : une fonction qui rend 0 garde sa tâche (elle a armé l'appel
                // suivant à la même place).
                if self.delayed_call(what, &mut tour) {
                    self.release();
                }
            }
        }
        // 4. La répétition du stylet tenu (`TouchHoldRepeatUpdate`).
        self.touch_repeat.update(touch, frames);
        // 5. L'objet du menu (`GarageTopMenuUpdate`), qui n'existe pas pendant une liste : les
        //    icônes, puis la liste.
        // Le Robo montré (mode 4) n'a pas de menu : son sous-menu reste fermé (relevé EXP-070).
        if self.flags & flags::SHOWN != 0 {
            // Le titre et la bannière glissent quand même (sans icône, la liste ne se déplie
            // pas).
            self.top.update_head(frames);
        } else if !self.in_list && self.polish.is_none() {
            if self.top.update_head(frames) && pad.held & (keys::LEFT | keys::RIGHT) == 0 {
                self.unfold();
            }
            if self.top.update_tail(self.column as usize, frames) {
                self.top
                    .place_cursor(&self.columns[self.column as usize], self.entry);
                self.submenu = 2;
            }
        }
        //    L'objet des écrans de *Diorama* (`GaragePoseObjUpdate`) : la flèche qui finit son
        //    glissement rend une tâche.
        if self.dio.as_mut().is_some_and(|d| d.sprites_step(frames)) {
            self.release();
        }
        // `GarageBgEffectWaitEnd` : le cadre de la question.
        if self.dio.as_mut().is_some_and(|d| d.fx_step(frames)) {
            self.release();
        }
        // 6. Les effets de fond (`GarageBgEffectsFrame` : `BgEffectStepBoth(−1)`, puis
        //    `GarageCusBgEffectWatch`, tant que l'écran de la liste existe).
        self.effects.step(frames);
        if self.in_list && self.rename.is_none() && self.polish.is_none() {
            self.watch_effects(&mut tour);
        }
        // La caméra (`ViewCamCtrlUpdate`) : la transition de la vitrine, ou l'orbite du menu ;
        // celle de *Diorama* pendant ses écrans.
        // Une seule caméra : celle de *Diorama* continue dans le menu une fois l'écran fermé.
        let dio_cam = match self.dio.as_mut() {
            Some(d) => Some(&mut d.cam),
            None => self.dio_cam.as_mut(),
        };
        if let Some(cam) = dio_cam {
            cam.tween_step(frames);
            if cam.full_step(frames) {
                // `ViewCamCtrlUpdate` rend 5 : `MenuModelResumeAnims`.
                self.view.model.stopped = false;
                self.release();
            }
        }
        // Une liste de pièces : le contrôleur met la caméra du menu de côté (`ViewCamSave`), la
        // vitrine glisse depuis le défaut ; le retour la rend `[CRA][CONFIRMÉ EXP-074 : special]`.
        self.view.camera.step(frames);
        // Le glissement de la pose spéciale (`GarageRoboPoseTweenStep`).
        if let Some(r) = self.pose_robo.as_mut()
            && self.special_pose.step(r, frames)
        {
            self.release();
        }
        // Le crochet du tour (`GarageRunFrameHook`) : le clavier, qui rend 4 (le reste du tour
        // sauté).
        if self.rename.is_some() {
            self.rename_step(pad, touch, frames, &mut tour);
            self.place_robo();
            self.draw_special();
            self.view.advance_anims();
            self.view.frame_end();
            tour.done = self.exit_code != 0;
            self.shutdown_sound(&tour);
            tour.music = std::mem::take(&mut self.view.music);
            return tour;
        }
        // 7. Les touches, seulement si plus rien n'est en cours (`GarageRunState`) ; avant
        //    elles, la minuterie d'une démo (`GarageIdleTimeoutCheck`).
        if self.ready && !self.demo_check() {
            match self.state {
                0 => {
                    if !self.top_menu(pad, touch, &mut tour) && !touch.down {
                        // `GarageMenuRunSelectedEntry` : le rappel de l'entrée lit la croix.
                        self.entry_callback(pad, &mut tour);
                    }
                }
                8..=12 => self.list_state(pad, touch, &mut tour),
                16 => self.data_question(pad, touch, &mut tour),
                // `GaragePolishStep`, `GaragePolishFromListStep`.
                6 | 7 => self.polish_state(pad, touch, delta, frames, &mut tour),
                // `GarageStateRandomDone`.
                0x11 => self.state = 0,
                // Mode 3, la fiche d'une pièce de l'adversaire (`func_ov000_020e7bac`) : seul B
                // répond (son 8, le fondu `0x1E` vers le menu).
                13 if self.flags & flags::ENEMY != 0 => {
                    if pad.pressed & keys::B != 0 && !touch.down {
                        tour.sounds.push(sounds::BACK);
                        self.fade_out(FadeEnd::ViewOnlyBack);
                    }
                }
                // Mode 4, le Robo montré (`func_ov000_020eea00`) : la minuterie perd 1 ; sous 0,
                // ou A, B, le stylet : la sortie ordinaire (fondu 1) et le son `0x25`.
                0x13 => {
                    self.view_timer -= 1;
                    if self.view_timer < 0 || pad.pressed & (keys::A | keys::B) != 0 || touch.down {
                        self.fade_out(FadeEnd::Exit(0x1000_0000));
                        tour.sounds.push(0x25);
                    }
                }
                1..=4 | 14 | 15 => self.dio_state(pad, touch, &mut tour),
                _ => {}
            }
        }
        // 8. Le dessin (`GarageFrameUpdateDraw`) : l'établi (le rayon, l'appel de départ) ; la
        //    vitrine (`HubSceneUpdate`) ne fait pas
        //    tourner la file (en mode 7, `HubSceneInit` éteint son drapeau `+0x10` ; une seule
        //    tâche par tour) ; les animations du Robo avancent (`EndDrawRobot`).
        if let Some(p) = self.polish.as_mut() {
            tour.sounds.extend(p.draw(touch, &mut self.rand, picker));
        }
        // `MenuModelUpdateDraw` : la maquette tourne et avance ses animations ; avant, ses sons
        // d'ambiance (`MenuModelSoundCuesStep`, le drapeau de son mis).
        let mode = self.dio.as_ref().map_or(0, |d| d.mode);
        // Les sons de la caméra arrêtés à ce tour (`CommonSeStop`).
        if let Some(d) = self.dio.as_mut() {
            let stops = d
                .stops
                .drain(..)
                .map(|n| SoundStep::Request(crate::sound::SoundRequest::ScreenStop { n, fade: 0 }));
            self.view.music.extend(stops);
        }
        self.ambient_turn_on(active_before);
        let before = self.view.model.clock;
        if let Some((_, ambient)) = self.ambient
            && self.view.sound
            && self.view.model.active
            && mode != 1
        {
            let frame = crate::part_view::loop_frame(before, ambient.length) >> 12;
            ambient.step(frame, &mut self.ambient_next, &mut self.view.music);
        }
        self.view.model.draw_step(mode);
        // La première animation revenue à son début (`AnimAdvanceClamp` rend 4) :
        // `MenuModelClearPairs138`.
        let clock = self.view.model.clock;
        if let Some((_, a)) = self.ambient
            && clock != before
            && crate::part_view::loop_frame(clock, a.length) == 0
        {
            self.ambient_next = [[0; 2]; 2];
        }
        // `MenuModelSpinStep` : BG1 suit le lacet de la maquette (`MenuModelScrollBgByYaw`).
        if self.view.model.spin {
            self.view.bg1_scroll = diorama::bg1_scroll(self.view.model.yaw);
        }
        self.place_robo();
        // `GarageDraw3D` : en modes 1 et 2, la caméra hors transition vise la base du Robo
        // (`EndRoboPlaceAndCamFollow`) ; puis `ViewCamCtrlApply` : calculée et bornée.
        if let Some(d) = self.dio.as_mut() {
            if matches!(d.cam.ctrl_mode, 1 | 2) && d.cam.full.is_none() && d.cam.turn.is_none() {
                d.cam.target = self.robo_base;
            }
            d.cam.apply();
        } else if let Some(cam) = self.dio_cam.as_mut() {
            cam.apply();
        }
        // `GarageTouchPickRoboPart` : la poignée cherchée au dessin (*POSE*), sauf au dessin qui
        // finit la transformation (`EndDrawRobot` rend 4).
        if !self.draw_special()
            && self.state == 2
            && let (Some(d), Some(r)) = (self.dio.as_mut(), self.pose_robo.as_ref())
        {
            d.pose_pick(r, touch, picker, &mut tour.sounds);
        }
        self.view.advance_anims();
        // La fin du tour (`FrameEnd`) : la file des grosses copies se vide d'une tranche.
        self.view.frame_end();
        tour.done = self.exit_code != 0;
        self.shutdown_sound(&tour);
        tour.music = std::mem::take(&mut self.view.music);
        tour
    }

    /// `BrushScreenOpen` (mode 1) : depuis le menu (`from_list` vide), les pièces portées ;
    /// depuis une liste, la pièce essayée à la place du corps, du gun ou de la bombe (le pod et
    /// les jambes restent les portés, `GarageCusPolishOpen`), et sa tache de départ.
    fn open_polish(&mut self, from_list: Option<usize>) {
        let mut lines = self.parts.equipped;
        if let Some(slot) = from_list
            && slot <= 2
            && let Some(l) = self.list.line(&self.parts.catalogs[slot])
        {
            lines[slot] = l;
        }
        let line = |k: usize| &self.parts.catalogs[k].lines[lines[k]];
        let level = |k: usize, i: usize| line(k).levels.get(i).copied().unwrap_or(1);
        let levels = polish::Levels {
            body: std::array::from_fn(|i| level(0, i)),
            gun: level(1, 0),
            bomb: level(2, 0),
            pod: level(3, 0),
            legs: [level(4, 0), level(4, 1)],
        };
        let sheet = line(0).polish.unwrap_or(polish::BodySheet {
            kind: 0,
            steps: [50; 7],
            sizes: [(128, 128); 8],
        });
        let start = from_list.map(|slot| [1, 6, 4, 11, 10][slot]);
        self.polish_lines = lines;
        // `BrushScreenOpen` : la musique empilée, puis la maquette de l'établi mise en marche,
        // drapeau de son mis (`SEQ_POLISH`).
        self.view.music.push(SoundStep::Push);
        self.view.music.push(SoundStep::Unmount);
        self.view.music.push(SoundStep::Music(ModelMusic::Brush));
        self.polish = Some(Box::new(polish::Polish::open(
            self.parts.polish_rules,
            &sheet,
            &levels,
            (self.parts.cloths, self.parts.wear),
            start,
            self.parts.left_hand,
            &mut self.rand,
        )));
    }

    /// Les états 6 et 7 : le tour de l'établi ; à sa sortie, ce qu'il a fait écrit dans les
    /// pièces (et rendu pour la partie), puis le fondu n° `0x2F` (le menu) ou `0x30` (la
    /// liste).
    fn polish_state(
        &mut self,
        pad: &Pad,
        touch: Touch,
        delta: (i32, i32),
        frames: i32,
        tour: &mut Tour,
    ) {
        let Some(p) = self.polish.as_mut() else {
            return;
        };
        let t = p.update(pad, touch, delta, frames, &mut self.rand);
        tour.sounds.extend(t.sounds);
        if !t.exit {
            return;
        }
        let outcome = p.outcome();
        let levels: [i32; 12] = std::array::from_fn(|s| p.segments.save_level(s));
        let lines = self.polish_lines;
        // Chaque tache touchée : le niveau de sa pièce (`BrushScreenWriteDirt`).
        for (spot, &touched) in outcome.touched.iter().enumerate() {
            if !touched {
                continue;
            }
            let (slot, i) = match spot {
                6 => (1, 0),
                4 => (2, 0),
                11 => (3, 0),
                8 => (4, 0),
                10 => (4, 1),
                _ => (
                    0,
                    polish::BODY_SPOTS
                        .iter()
                        .position(|&b| b == spot)
                        .unwrap_or(0),
                ),
            };
            let line = &mut self.parts.catalogs[slot].lines[lines[slot]];
            if let Some(l) = line.levels.get_mut(i) {
                *l = levels[spot] as u8;
            }
        }
        // Le genre du corps recopie des compteurs (`DirtRecomputePart`, comme `store_polish`) :
        // genre 1, le 2ᵉ vers le 1ᵉʳ ; genre 2, le 5ᵉ vers les 6ᵉ et 7ᵉ.
        let body = &mut self.parts.catalogs[0].lines[lines[0]];
        if body.levels.len() == 7 {
            match body.polish.map(|s| s.kind) {
                Some(1) => body.levels[0] = body.levels[1],
                Some(2) => {
                    body.levels[5] = body.levels[4];
                    body.levels[6] = body.levels[4];
                }
                _ => {}
            }
        }
        // Le rang de saleté des cinq pièces (`part_dirt_overall` : la moyenne de leurs
        // niveaux, sur 7 pour un corps, 2 pour des jambes, borné à 1 à 4) ; les lignes de rang
        // du menu suivent les pièces portées.
        for (slot, &line) in lines.iter().enumerate() {
            let l = &mut self.parts.catalogs[slot].lines[line];
            if l.levels.is_empty() {
                continue;
            }
            let sum: i32 = l.levels.iter().map(|&v| i32::from(v as i8)).sum();
            l.tier = (sum / l.levels.len() as i32).clamp(1, 4) - 1;
            if self.parts.equipped[slot] == line {
                self.tiers[slot] = l.tier;
            }
        }
        self.top.set_tiers(self.tiers);
        self.parts.cloths = outcome.counts;
        self.parts.wear = outcome.wear;
        self.polish_writes.push(PolishWrite {
            lines,
            touched: outcome.touched,
            levels,
            cloths: outcome.counts,
            wear: outcome.wear,
        });
        let end = if self.state == 6 {
            FadeEnd::PolishBack
        } else {
            FadeEnd::PolishBackToList
        };
        self.fade_out(end);
    }

    /// Une tâche de la file : le son 23, et la fin d'une préparation (une tâche rendue, le
    /// fondu n° `0x29`).
    fn run_job(&mut self, tour: &mut Tour) {
        if self.dio_jobs > 0 {
            self.dio_jobs -= 1;
            self.release();
        }
        if self.dio_reload > 0 {
            self.dio_reload -= 1;
            // La 4ᵉ tâche (`PartViewJobDioramaMode`) : la maquette portée remise en marche.
            if self.dio_reload == 1 {
                self.view.model_on(ModelMusic::Worn);
            }
            if self.dio_reload == 0 {
                self.release();
                self.fade_in();
            }
            return;
        }
        let ran = self.view.run_job();
        if ran.sound {
            tour.sounds.push(sounds::PART_READY);
        }
        match ran.ran {
            Some((Job::PoseKeep, true)) => self.pose_return(),
            Some((Job::PoseReturn, true)) => {
                self.pose_return();
                self.parts_return(tour);
            }
            Some((Job::ReloadEnd(_), true)) => {
                self.pose_return();
                self.part_stopped = [true; 4];
                self.parts_return(tour);
            }
            Some((Job::StopAnims, _)) => {
                self.special_pose.resume(false);
                self.part_stopped = [true; 4];
            }
            Some((Job::CamOrbit, true)) => self.part_cam = false,
            // Un tiroir : le fond de sa maquette, recalé sur sa caméra.
            Some((Job::DioramaBg, true)) if !(self.in_list && self.list.slot == DIORAMA_SLOT) => {
                self.view.bg1_scroll = self.menu_scroll();
            }
            // Les pièces prêtes : les demandes gardées sont jouées.
            Some((Job::WaitVram, true)) => {
                for k in 0..4 {
                    if std::mem::take(&mut self.part_pending[k]) {
                        self.start_part(k, tour);
                    }
                }
            }
            _ => {}
        }
        if ran.release_fade {
            self.release();
            self.fade_in();
        }
        match ran.reload_end {
            // `0x020E3014`, `0x020E2F74` : une tâche rendue, le fondu n° `0x29`.
            Some(0 | 3) => {
                self.release();
                self.fade_in();
            }
            // `0x020E2FB8` : le fondu n° `0x2C`, dont la fin lève un verrou du clavier.
            Some(2) => {
                self.release();
                self.start_fade(Some(-16 << 12), 0, Some(FadeEnd::RenameUnlock));
            }
            _ => {}
        }
    }

    /// `GarageScheduleDelayedCall(…, 10)` : une tâche prise.
    fn schedule(&mut self, what: Delayed) {
        self.delayed = Some((what, DELAY_FRAMES));
        self.acquire();
    }

    /// La fonction d'un appel différé.
    fn delayed_call(&mut self, what: Delayed, tour: &mut Tour) -> bool {
        match what {
            Delayed::OpenDio(screen) => {
                self.state = if screen == diorama::Screen::View {
                    1
                } else {
                    2
                };
                self.top.leave(kinds::DIORAMA);
                self.submenu = 0;
                self.schedule(Delayed::DioEvent(screen));
                return false;
            }
            Delayed::DioEvent(screen) => {
                self.release();
                // La caméra du Garage : celle qu'un écran de *Diorama* a laissée, sinon celle
                // du menu.
                let c = &self.view.camera;
                let mut cam = self.dio_cam.unwrap_or_else(|| {
                    diorama::Cam::from_menu(c.eye, c.target, c.distance, c.angles)
                });
                if screen == diorama::Screen::Pose {
                    cam.open_pose(self.robo_base);
                    // `0x021017E4` : les animations de la maquette arrêtées.
                    self.view.model.stopped = true;
                    // `0x020EB308` : les os de la pose, leur départ refait.
                    if self.pose_robo.is_none() {
                        self.pose_robo = self
                            .pose_input
                            .as_ref()
                            .map(|i| pose_robo::PoseRobo::new(i.rest, &i.decor.pose, i.exists));
                    }
                    if let Some(r) = self.pose_robo.as_mut() {
                        r.commit();
                        // `0x020FEAF4` : les quatre rotules posées.
                        if let Some(i) = self.pose_input.as_ref() {
                            r.update_sockets(&i.sockets, 0..4);
                        }
                    }
                }
                let (mut dio, busy) = diorama::Diorama::open(screen, self.parts.left_hand, cam);
                let input = self.pose_input.as_ref();
                dio.slot = self.dio_slot.or(input.map(|i| i.decor.slot)).unwrap_or(0);
                dio.height = self
                    .place
                    .or(input.map(|i| i.decor.place))
                    .map_or(0, |p| p[1]);
                dio.part_dirs = self
                    .dio_dirs
                    .or(input.map(|i| i.decor.dirs))
                    .unwrap_or_default();
                dio.part_shown = dio.part_dirs;
                // `EndRoboPartAnimsRequest(0, 0)` : *Pose* s'ouvre sur *POSE*, les pièces fermées.
                if screen == diorama::Screen::Pose {
                    dio.part_anims(false, false, &mut self.view.anim_on[1..], &mut tour.sounds);
                }
                dio.sprites.special = input.is_some_and(|i| i.special.is_some());
                dio.sprites.side_tab.cell = i32::from(self.special == 0);
                self.dio = Some(Box::new(dio));
                for _ in 0..busy {
                    self.acquire();
                }
            }
            Delayed::DioExit => {
                // `GarageDioExit` : les deux sons de la caméra arrêtés.
                for n in [diorama::sounds::MOVE_CAM, diorama::sounds::TURN] {
                    self.view.music.push(SoundStep::Request(
                        crate::sound::SoundRequest::ScreenStop { n, fade: 0 },
                    ));
                }
                if let Some(d) = self.dio.as_mut() {
                    d.leave();
                    // `EndRoboPartAnimsRequest(1, 0)` : les pièces dans leur sens rangé.
                    d.part_anims(true, false, &mut self.view.anim_on[1..], &mut tour.sounds);
                    let moving = d.cam.leave_pose();
                    // `0x02100450` : la vue figée de *View Robo* (X) oubliée.
                    d.cam.latch = None;
                    if moving {
                        self.acquire();
                    }
                }
                self.schedule(Delayed::DioExitEnd);
                return false;
            }
            Delayed::DioramaChosen => self.fade_out(FadeEnd::DioramaChosen),
            Delayed::SpecialPose => {
                if let (Some(r), Some(c)) = (&self.pose_robo, self.special_clips()) {
                    let mut special = self.special_pose;
                    self.special = i32::from(special.toggle(r, c));
                    self.special_pose = special;
                    self.acquire();
                }
            }
            Delayed::Answer(yes) => {
                let reset = yes && self.state == 14;
                if let (true, Some(d), Some(r), Some(i)) = (
                    reset,
                    self.dio.as_mut(),
                    self.pose_robo.as_mut(),
                    self.pose_input.as_ref(),
                ) {
                    // `0x020EAB68` : la pose et la hauteur par défaut, la caméra par défaut, le
                    // Robo replacé, les rotules, les axes et le départ refaits.
                    let k = usize::from(d.reset_l);
                    for (b, (rot, angles)) in r.bones.iter_mut().zip(i.defaults[k]) {
                        b.rot = rot;
                        b.angles = angles;
                    }
                    self.place = Some([0, i.heights[k], 0]);
                    d.cam.reset_default();
                    self.pose_resets.push(k);
                    self.place_robo();
                }
                if reset
                    && let (Some(r), Some(i)) = (self.pose_robo.as_mut(), self.pose_input.as_ref())
                {
                    r.update_sockets(&i.sockets, 0..4);
                    r.update_axes();
                    r.commit();
                }
                if let Some(d) = self.dio.as_mut() {
                    if yes && self.state == 15 {
                        d.reset_camera();
                    }
                    self.state = d.close_question();
                    self.acquire();
                }
            }
            Delayed::DioExitEnd => {
                self.release();
                // `GaragePoseObjFree` : la flèche encore en glissement rend sa tâche.
                if self.dio.as_ref().is_some_and(|d| d.arrow.flags & 8 != 0) {
                    self.release();
                }
                if let Some(d) = self.dio.as_ref() {
                    self.dio_slot = Some(d.slot);
                    self.dio_dirs = Some(d.part_dirs);
                }
                self.dio_cam = self.dio.take().map(|d| d.cam);
                self.state = 0;
                self.top
                    .come_back(&self.columns, self.column as usize, self.tiers);
                tour.column_shown = true;
                // `MenuModelSetMode(0)`, à la fin de `0x0210BD7C`.
                self.view.model_on(ModelMusic::Worn);
            }
            Delayed::OpenList(slot) => {
                // `GarageDelayedFadeOpen…List`, `0x0210C418` : le menu sort, puis le fondu ;
                // au mode 3, les icônes seules (`GarageTopMenuStartSlide(5)`).
                if self.flags & flags::ENEMY != 0 {
                    self.top.leave_icons(self.kind());
                } else {
                    self.top.leave(self.kind());
                }
                self.submenu = 0;
                self.fade_out(FadeEnd::OpenList(slot));
            }
            Delayed::Equip(slot) => self.fade_out(FadeEnd::Equip(slot)),
            Delayed::Back(slot) => self.fade_out(FadeEnd::Back(slot)),
            Delayed::TestFire => self.fade_out(FadeEnd::Exit(exits::TEST_FIRE)),
            Delayed::TestFireResume => self.fade_out(FadeEnd::Exit(exits::TEST_FIRE_RESUME)),
            Delayed::OpenData(kind) => {
                self.top.leave(kinds::DATA);
                self.submenu = 0;
                self.fade_out(FadeEnd::OpenData(kind));
            }
            Delayed::LoadQuestion => {
                // L'état 16, la liste rangée par la fermeture de BG2 (`GarageBgEffectOpenByDir`).
                self.state = 16;
                self.effects.open(fx::CLOSE, 10, 4);
                self.acquire();
                tour.list.push(ListEvent::Hide);
            }
            Delayed::OpenRename => self.fade_out(FadeEnd::OpenRename),
            Delayed::Polish => {
                self.top.leave(kinds::POLISH);
                self.submenu = 0;
                self.fade_out(FadeEnd::OpenPolish);
            }
            Delayed::PolishFromList => self.fade_out(FadeEnd::OpenPolishFromList),
            Delayed::DataBack => self.fade_out(FadeEnd::DataBack),
            Delayed::QuestionEnd => {
                if self.data_choice {
                    self.fade_out(FadeEnd::LoadSlot);
                } else {
                    // La question rangée (BG3 se ferme), la liste revient.
                    self.effects.open(fx::CLOSE, 10, 8);
                    self.acquire();
                    self.state = self.list.state();
                    tour.list.push(ListEvent::QuestionClosed);
                }
            }
        }
        true
    }

    /// Le rappel de fin d'un fondu.
    fn fade_end(&mut self, end: FadeEnd, tour: &mut Tour) {
        match end {
            FadeEnd::OpenPolish => {
                // `GarageEnterPolish`, le fondu n° `0x2B`, une tâche rendue : l'établi lit ses
                // touches pendant que la lumière revient.
                self.open_polish(None);
                self.state = 6;
                self.fade_in();
                self.release();
            }
            FadeEnd::OpenPolishFromList => {
                // `GarageCusPolishOpen` : la vitrine fermée (`HubSceneCloseScreen`), le fondu n°
                // `0x2B` (sans tâche rendue).
                self.view.close_garage();
                self.open_polish(Some(self.list.slot));
                self.state = 7;
                self.fade_in();
            }
            FadeEnd::PolishBack => {
                // `0x020E3274` : l'établi fermé (`BrushScreenClose` : la musique d'avant lui
                // dépilée), le menu du haut refait et montré.
                self.polish = None;
                self.view.music.push(SoundStep::Pop);
                self.close_to_top();
                // `GarageSceneTopObjCreate` sans sélection : aucune icône de colonne allumée
                // `[CRA][CONFIRMÉ EXP-067 G5 d6 : OAM et captures du retour]`.
                self.top.icon_cells(&self.columns, usize::MAX);
                self.top.swap_in_title();
                tour.column_shown = true;
                self.pose_return();
                // L'établi a arrêté les animations des pièces.
                self.part_stopped = [true; 4];
                self.parts_return(tour);
                self.fade_in();
            }
            FadeEnd::PolishBackToList => {
                // `0x020E30F4` : l'établi fermé, l'écran de la liste refait ; l'état = ligne
                // + 9 pour les corps et les guns, + 8 sinon ; `BrushScreenClose` dépile la musique.
                self.polish = None;
                self.view.music.push(SoundStep::Pop);
                self.effects.forget_registers();
                self.state = self.list.row + if self.list.slot <= 1 { 9 } else { 8 };
                tour.list.push(ListEvent::Show);
                // `HubSceneOpenScreenFresh` : la vitrine rouverte sur la pièce de la liste.
                let slot = self.list.slot;
                let line = self
                    .list
                    .line(&self.parts.catalogs[slot])
                    .unwrap_or(self.parts.equipped[slot]);
                let framing = self.parts.framing(slot, line);
                self.view.open_garage(Part::ALL[slot], framing);
                self.view.aim_frames = self.parts.aim_frames(slot);
                self.fade_in();
            }
            FadeEnd::Exit(code) => {
                self.exit_code = code;
                self.acquire();
            }
            FadeEnd::ViewOnlyBack => {
                // `func_ov000_020e49bc` : la file vidée, les animations du Robo montré arrêtées
                // (`EndRoboStopAllAnims`), la liste fermée vers le menu, sa pose de vue seule
                // (`GarageViewOnlyRoboSetPose`), le fondu n° `0x28`.
                self.view.flush();
                self.view.anim_on = [false; 5];
                self.view.dummy_playing = [false; 5];
                self.view.pose = 0;
                self.close_to_top();
                self.fade_in();
            }
            FadeEnd::DioramaChosen => {
                // `0x020E4EE0` : la maquette relancée, la liste fermée vers le menu, le fondu n°
                // `0x29` ; `MenuModelSetMode(1)`, `MenuModelResetRotation`, `(0)` : elle ne tourne
                // plus, lacet nul, active.
                self.view.flush();
                self.view.model.spin = false;
                self.view.model.yaw = 0;
                self.view.model.active = true;
                self.view.model.line = None;
                self.view.bg1_scroll = 0;
                self.view.model_on(ModelMusic::Worn);
                self.close_to_top();
                self.parts_ready_sound(tour);
                self.fade_in();
            }
            FadeEnd::OpenList(slot) => {
                // `GarageFadeEndOpen…List` : la file vidée, la liste ouverte
                // (`GaragePartListOpenKind`), l'effet de fond, la vitrine, le fondu n° `0x29`.
                self.view.flush();
                self.tried = None;
                if self.flags & flags::ENEMY != 0 {
                    // Le menu reste ; sa marque de coin est montrée.
                    self.top.corner = (true, self.top.corner.1 + 1);
                }
                if slot == DIORAMA_SLOT {
                    // La liste des dioramas : la maquette de la ligne en haut, qui tourne, la
                    // caméra cadrée sur elle `[CRA][relevé EXP-067 G6 d3]`.
                    let framing = self.parts.diorama_framing(self.parts.diorama);
                    self.view.list_camera.frame_now(framing);
                    self.view.bg1_scroll = 0;
                    self.view.model.spin = true;
                    self.view.model.yaw = 0;
                    self.list = PartList::setup(slot, &self.parts.dioramas, self.parts.diorama);
                    self.state = self.list.state();
                    self.in_list = true;
                    self.effects.forget_registers();
                    self.list_effect();
                    self.dio_jobs = 1;
                    self.acquire();
                    // La maquette de la ligne du haut (le diorama porté) mise en marche.
                    self.view.model_on(ModelMusic::Line(self.parts.diorama));
                    self.fade_in();
                    tour.list.push(ListEvent::Show);
                    return;
                }
                // Jusqu'à la tâche du cadrage, qui la remet par défaut, la vitrine est vue par la
                // caméra que *Diorama* a laissée `[CRA][CONFIRMÉ EXP-074 : special]`.
                // Pas sur la page *Enemy*, dont la caméra est celle d'un modèle (mode 6).
                self.part_cam = self.flags & flags::ENEMY == 0;
                // Le contrôleur passe en orbite (mode 3) : l'œil refait autour du même point visé.
                if let Some(c) = self.dio_cam.filter(|_| self.part_cam) {
                    let v = &mut self.view.camera;
                    (v.target, v.distance, v.angles) = (c.target, c.distance, c.angles);
                }
                self.list =
                    PartList::setup(slot, &self.parts.catalogs[slot], self.parts.equipped[slot]);
                // Mode 3 : la fiche de la pièce de l'adversaire, dans l'état 13 (B seul).
                self.state = if self.flags & flags::ENEMY != 0 {
                    13
                } else {
                    self.list.state()
                };
                self.in_list = true;
                // `GarageCusBgCreate` : les plans montrés refaits (`SetVisibleLayersB`).
                self.effects.forget_registers();
                // Mode 3 : le Robo de l'adversaire reste montré, sans effet de fond ni vitrine de
                // la pièce (une seule tâche, le fondu : relevé EXP-070).
                if self.flags & flags::ENEMY == 0 {
                    self.list_effect();
                    let framing = self.parts.framing(slot, self.parts.equipped[slot]);
                    self.view.open_garage(Part::ALL[slot], framing);
                    self.view.aim_frames = self.parts.aim_frames(slot);
                } else {
                    // Mode 3 : sans vitrine, l'écran de la pièce sur le Robo de l'adversaire.
                    let framing = self.parts.framing(slot, self.parts.equipped[slot]);
                    self.view.open_view_only(Part::ALL[slot], framing);
                }
                self.fade_in();
                tour.list.push(ListEvent::Show);
            }
            FadeEnd::Equip(slot) => {
                self.view.flush();
                self.close_to_top();
                if slot == 0 {
                    // `GarageFadeEndEquipBody` : la pose spéciale oubliée avec l'ancien corps.
                    self.special = 0;
                }
                self.view.equip_garage(Part::ALL[slot]);
                self.fade_in();
            }
            FadeEnd::Back(DIORAMA_SLOT) => {
                // `0x020E4A08` : la maquette portée rechargée par cinq tâches, la dernière
                // (`GarageJobReleaseFade29`) rend la tâche et lance le fondu n° `0x29`.
                self.view.flush();
                self.close_to_top();
                self.parts_ready_sound(tour);
                self.acquire();
                self.dio_reload = 5;
                self.view.music.push(SoundStep::Unmount);
                // La maquette portée rechargée : remise en marche au 5e dessin `[CRA][relevé
                // EXP-067 G6 d3 : 2 retours]` (le moment de la relance n'est pas relevé : le
                // diorama de ces retours n'a pas d'animation).
                // `PartViewJobDioramaBg` : BG1 recalé sur la caméra du menu, rendue.
                self.view.bg1_scroll = self.menu_scroll();
                self.view.model = crate::part_view::MenuModel {
                    clock: 0,
                    active: false,
                    spin: false,
                    yaw: 0,
                    stopped: false,
                    wait: 4,
                    line: None,
                    pending: None,
                    bg: None,
                    backs: self.view.model.backs,
                };
            }
            FadeEnd::Back(slot) => {
                // La pièce portée relue et rechargée ; la fin de la préparation lancera le
                // fondu n° `0x29`.
                self.view.flush();
                self.tried = None;
                self.close_to_top();
                self.acquire();
                let (size, dirt) = self.parts.shown_size(slot, self.parts.equipped[slot]);
                self.view.dummy[slot] = false;
                self.view.reload_garage(Part::ALL[slot], size, dirt);
            }
            FadeEnd::OpenData(kind) => {
                // `GarageFadeEndOpen…List` : la liste des tiroirs (`GaragePartListOpenKind`,
                // l'effet de fond), le Robo mis de côté, l'aperçu de la ligne 0 (cas 0).
                self.view.flush();
                self.list = PartList::data(kind);
                self.state = self.list.state();
                self.in_list = true;
                // `GarageCusBgCreate` : les plans montrés refaits (`SetVisibleLayersB`).
                self.effects.forget_registers();
                self.list_effect();
                tour.list.push(ListEvent::Show);
                self.set_aside();
                self.preview(0);
            }
            FadeEnd::DataBack => {
                self.view.flush();
                self.bring_back();
                self.reload(3);
                self.close_to_top();
            }
            FadeEnd::LoadSlot => {
                // `GarageLoadSlotCommit` : chaque pièce du tiroir si elle est utilisable, sinon
                // celle du Robo mis de côté (`GarageLoadoutMergeUsable`).
                self.view.flush();
                for k in 0..5 {
                    let line = self.parts.equipped[k];
                    if !self.parts.catalogs[k].lines[line].owned() {
                        self.parts.equipped[k] = self.snapshot[k];
                    }
                    self.tiers[k] = self.parts.catalogs[k].lines[self.parts.equipped[k]].tier;
                }
                let dioramas = &self.parts.dioramas.lines;
                if let Some(d) = &self.snapshot_decor
                    && !dioramas.get(self.parts.diorama).is_some_and(|l| l.owned())
                {
                    self.parts.diorama = d.diorama;
                }
                self.reload(3);
                self.close_to_top();
            }
            FadeEnd::OpenRename => {
                // `GarageRenameOpen` : le Robo mis de côté remis (cas 2), le clavier ouvert sur
                // le nom du tiroir.
                self.view.flush();
                self.bring_back();
                self.reload(2);
                let name = self.parts.drawer_names[self.drawer()].clone();
                let tables = self.parts.rename.clone();
                self.rename = Some(RenameScreen::garage(&name, tables, &mut self.effects));
            }
            FadeEnd::SaveSlot => {
                // `GarageRenameCloseSaved` : le Robo mis de côté remis et rangé dans le tiroir.
                self.view.flush();
                self.bring_back();
                let drawer = self.drawer();
                self.parts.drawers[drawer] = self.parts.equipped;
                if let (Some(slot), Some(d)) = (
                    self.parts.drawer_decors.get_mut(drawer),
                    &self.snapshot_decor,
                ) {
                    slot.clone_from(d);
                }
                self.parts.stored[drawer] = true;
                self.reload(3);
                self.rename = None;
                self.close_to_top();
            }
            FadeEnd::RenameBack => {
                // `GarageRenameCloseBack` : la liste recréée, le Robo remis de côté, l'aperçu
                // de la ligne (cas 0) ; les registres du bas refaits (`GarageSubScreenSetup`).
                self.rename = None;
                self.effects.forget_registers();
                self.state = self.list.state();
                self.set_aside();
                self.preview(0);
                tour.list.push(ListEvent::Show);
            }
            FadeEnd::RenameUnlock => {
                if let Some(r) = self.rename.as_mut() {
                    r.unlock();
                }
            }
        }
    }

    /// `GarageBgEffectOpenDir400` : BG2 s'ouvre (l'écran de la liste), une tâche prise.
    fn list_effect(&mut self) {
        self.effects.open(fx::OPEN, 10, 4);
        self.acquire();
    }

    /// `GarageCusBgEffectWatch` : les fins des effets de BG2 et BG3 rendent leurs tâches et
    /// enchaînent (la liste montrée ; la question de *Load* : BG2 fermé, BG3 s'ouvre, ses
    /// boutons sur Yes ; à son retour, BG3 fermé, BG2 se rouvre).
    fn watch_effects(&mut self, tour: &mut Tour) {
        let list = (8..=12).contains(&self.state);
        match self.effects.state(4) {
            fx::CLOSED => {
                self.release();
                if self.state == 16 {
                    self.effects.open(fx::OPEN, 10, 8);
                    self.acquire();
                }
            }
            fx::OPENED => {
                self.release();
                if list {
                    tour.list.push(ListEvent::Show);
                }
            }
            _ => {}
        }
        match self.effects.state(8) {
            fx::CLOSED => {
                self.release();
                if list {
                    self.list_effect();
                }
            }
            fx::OPENED => {
                self.release();
                if self.state == 16 {
                    // `GarageCusChoiceSelectSecond`.
                    self.data_choice = true;
                    tour.list.push(ListEvent::Question);
                }
            }
            _ => {}
        }
    }

    /// Le tiroir de la ligne de la liste (0 à 7) : ligne + (page − 1) × 4.
    fn drawer(&self) -> usize {
        (self.list.row + (self.list.tab - 1) * 4) as usize
    }

    /// `GarageRoboReloadJobs(cas)` avec les pièces de l'équipement (cas 0, 2, 3 : une tâche).
    fn reload(&mut self, case: u8) {
        let s: [(u32, u32, u32); 5] = std::array::from_fn(|k| {
            let l = &self.parts.catalogs[k].lines[self.parts.equipped[k]];
            (l.size, l.dirt, l.vram)
        });
        let vram = s.iter().map(|v| v.2).sum();
        self.view
            .reload_robo(s.map(|v| v.0), s.map(|v| v.1), vram, case);
        if case != 1 {
            self.acquire();
        }
    }

    /// `GarageDataPreviewSlot(cas)` : le tiroir de la ligne appliqué au Robo, rechargé.
    fn preview(&mut self, case: u8) {
        let drawer = self.drawer();
        self.parts.equipped = self.parts.drawers[drawer];
        if let Some(d) = self.parts.drawer_decors.get(drawer).cloned() {
            self.apply_decor(&d);
        }
        self.reload(case);
    }

    /// L'état 16 (`GarageStateDataConfirm`, `GarageDataConfirmInput`) : la question de *Load*.
    fn data_question(&mut self, pad: &Pad, touch: Touch, tour: &mut Tour) {
        // `TouchHitCellPair56x20` : *No* (80, 136), *Yes* (176, 136).
        let hit = DATA_CHOICES
            .iter()
            .position(|&at| touch.pressed() && customize::inside(touch, at, (-28, -10, 28, 10)));
        let act = if let Some(choice) = hit {
            self.data_choice = choice == 1;
            tour.list.push(ListEvent::Choice(self.data_choice));
            Some(false)
        } else if touch.down {
            None
        } else if pad.pressed & (keys::LEFT | keys::RIGHT) != 0 {
            self.data_choice = !self.data_choice;
            tour.sounds.push(sounds::MOVE);
            tour.list.push(ListEvent::Choice(self.data_choice));
            None
        } else if pad.pressed & keys::A != 0 {
            Some(false)
        } else if pad.pressed & keys::B != 0 {
            Some(true)
        } else {
            None
        };
        if let Some(cancel) = act {
            if cancel {
                self.data_choice = false;
                tour.list.push(ListEvent::Choice(false));
            }
            tour.list.push(ListEvent::Answer(self.data_choice));
            self.schedule(Delayed::QuestionEnd);
            tour.sounds.push(if self.data_choice {
                sounds::OK
            } else {
                sounds::BACK
            });
        }
    }

    /// Le crochet du clavier (`GarageRenameStep`) : *Back* (4) : le fondu n° `0x26` ; le nom
    /// accepté (5) : rangé, le fondu n° `0x25` ; un verrou chaque fois.
    fn rename_step(&mut self, pad: &mut Pad, touch: Touch, frames: i32, tour: &mut Tour) {
        let Some(r) = self.rename.as_mut() else {
            return;
        };
        match r.step(
            pad,
            touch,
            frames,
            &mut self.effects,
            &mut self.touch_repeat,
            &mut tour.sounds,
        ) {
            Outcome::Running => {}
            Outcome::Back => {
                r.lock_now();
                self.fade_out(FadeEnd::RenameBack);
            }
            Outcome::Done => {
                if r.validated.is_empty() {
                    return;
                }
                let name = r.validated.clone();
                r.lock_now();
                let drawer = self.drawer();
                self.parts.drawer_names[drawer] = name;
                self.fade_out(FadeEnd::SaveSlot);
            }
        }
    }

    /// `GaragePartListCloseToTop` : état 0, l'écran de la liste fermé, l'objet du menu recréé
    /// sur la colonne et l'entrée gardées, ses icônes qui redescendent.
    /// Les états 1 (`GarageStateView`) et 2 à 4 (`GarageStatePose`, `…Turn`, `…Parts`) : la
    /// flèche de sortie touchée, ou B.
    fn dio_state(&mut self, pad: &mut Pad, touch: Touch, tour: &mut Tour) {
        self.dio_state_inner(pad, touch, tour);
        if let Some(s) = self.dio.as_mut().and_then(|d| d.scrolled.take()) {
            self.view.bg1_scroll = s;
        }
    }

    fn dio_state_inner(&mut self, pad: &mut Pad, touch: Touch, tour: &mut Tour) {
        let Some(dio) = self.dio.as_mut() else {
            return;
        };
        let mut take = 0;
        if self.state >= 14 {
            // Les états `0xE` et `0xF` : la question.
            let answer = dio.question_step(pad, touch, &mut tour.sounds);
            if answer != diorama::Answer::None {
                let yes = answer == diorama::Answer::Yes;
                // `GarageDioEvent(0xB)` : L tenu à la réponse choisit l'autre pose.
                dio.reset_l = pad.held & keys::L != 0;
                dio.sprites.choice_answer(yes);
                tour.sounds
                    .push(if yes { sounds::OK } else { sounds::BACK });
                self.schedule(Delayed::Answer(yes));
            }
            return;
        }
        let exit = if dio.arrow_hit(touch) {
            // Dans *POSE*, *TURN* et *PARTS*, la flèche passe par `GaragePosePadAction(0x7D)` : la
            // croix n'est pas lue, la fin de `GaragePosePadRead` se fait.
            if (2..=4).contains(&self.state) {
                dio.pose_pad_idle(&mut tour.sounds);
            }
            true
        } else if self.state == 1 {
            match dio.view_step(pad, touch, &mut tour.sounds) {
                diorama::ViewAction::Exit => true,
                diorama::ViewAction::Question => {
                    // `GarageDioEvent(10)` : « Reset camera? », état `0xF`, son 14.
                    dio.ask(self.state);
                    self.state = 15;
                    tour.sounds.push(diorama::sounds::QUESTION);
                    take += 1;
                    false
                }
                diorama::ViewAction::ViewRobo => {
                    if dio.view_robo(self.robo_base) {
                        self.view.model.stopped = true;
                        take += 1;
                    }
                    false
                }
                diorama::ViewAction::Icons(show) => {
                    if dio.set_icons(show) {
                        take += 1;
                    }
                    tour.sounds.push(sounds::MOVE);
                    false
                }
                _ => false,
            }
        } else {
            self.pose_state(pad, touch, tour);
            return;
        };
        for _ in 0..take {
            self.acquire();
        }
        if exit {
            let dio = self.dio.as_mut().expect("écran");
            // `GarageDioEvent(6 ou 7)` : la flèche pressée, la sortie dans 10 images, l'état 0.
            dio.press_arrow();
            tour.sounds.push(sounds::BACK);
            self.state = 0;
            self.schedule(Delayed::DioExit);
        }
    }

    /// Les états 2 à 4 (`GarageStatePose`, `…Turn`, `…Parts`) : le stylet sur les boutons,
    /// les cibles du mode, puis la manette.
    fn pose_state(&mut self, pad: &mut Pad, touch: Touch, tour: &mut Tour) {
        use diorama::PoseAction as A;
        let state = self.state;
        let Some(dio) = self.dio.as_mut() else {
            return;
        };
        // Pendant un geste, le stylet ne touche pas les boutons (`GarageStatePose`,
        // `GarageStateTurn`).
        let mut action = if dio.grab.is_some() || dio.turn.is_some() {
            A::None
        } else {
            dio.pose_touch(touch, state)
        };
        if action == A::None {
            action = dio.mode_touch(touch, state);
        }
        let mut touched = action != A::None;
        // *TURN* : le Robo ou la jauge au stylet (`GarageTurnTouch`).
        if state == 3
            && !touched
            && let Some(robo) = self.pose_robo.as_mut()
            && let Some(input) = self.pose_input.as_ref()
        {
            let place = self.place.get_or_insert(input.decor.place);
            touched = dio.turn_step(robo, &input.sockets, place, touch, &mut tour.sounds);
            dio.height = place[1];
        }
        if action == A::None && !(state == 3 && touched) {
            action = dio.pose_pad(pad, touch, &mut tour.sounds);
        }
        // `GaragePoseStep` : en *POSE*, sans bouton touché ni pose spéciale montrée.
        if state == 2
            && !touched
            && self.special_pose.motion.is_none()
            && let Some(robo) = self.pose_robo.as_mut()
            && let Some(input) = self.pose_input.as_ref()
        {
            dio.pose_step(robo, &input.sockets, touch);
        }
        let mut take = 0;
        match action {
            A::Exit => {
                // `GarageDioEvent(0x11)` puis `(6)` : la flèche pressée, la sortie, l'état 0.
                dio.press_arrow();
                tour.sounds.push(sounds::BACK);
                self.state = 0;
                self.schedule(Delayed::DioExit);
                return;
            }
            A::Mode(to) => {
                // `GarageDioEvent(3, 4, 5)` : les pièces fermées en *POSE*, rangées sinon.
                dio.part_anims(
                    to != 2,
                    false,
                    &mut self.view.anim_on[1..],
                    &mut tour.sounds,
                );
                dio.mode_page(to);
                let shown = dio.mode != 1;
                dio.sprites.mode(to, shown);
                self.state = to;
                tour.sounds.push(sounds::OK);
            }
            A::Diorama => {
                dio.next_mode();
                // `MenuModelSetMode(mode)` : *ON* (0) remet la maquette portée en marche.
                if dio.mode == 0 {
                    self.view.model_on(ModelMusic::Worn);
                }
                // `0x0211054C(0x80000)` : l'interrupteur pulse.
                dio.sprites.badge_pulse = Some(None);
                if state == 3 {
                    let shown = dio.mode != 1;
                    dio.sprites.diorama_mode(shown);
                }
                tour.sounds.push(sounds::OK);
            }
            A::Icons(show) => {
                if dio.set_icons_in(show, state) {
                    take += 1;
                }
                tour.sounds.push(sounds::MOVE);
            }
            A::Page => {
                dio.swap_page();
                tour.sounds.push(sounds::MOVE);
            }
            A::BaseParts => {
                if state == 2 {
                    // `GarageDioEvent(0xF)` ou `(0x10)` : les quatre pièces libérées, le Robo
                    // « pas prêt », puis rechargé par la file (pièces de base ou portées).
                    dio.base_parts = !dio.base_parts;
                    let (sizes, dirt) = if dio.base_parts {
                        (
                            self.parts.base_parts.map(|v| v.0),
                            self.parts.base_parts.map(|v| v.1),
                        )
                    } else {
                        let (s, d) = self.parts.equipped_sizes();
                        (
                            std::array::from_fn(|k| s[k + 1]),
                            std::array::from_fn(|k| d[k + 1]),
                        )
                    };
                    self.view.swap_parts_garage(sizes, dirt);
                    tour.sounds.push(sounds::MOVE);
                }
            }
            A::Question => {
                // `GarageDioEvent(9)` : « Reset pose? », état `0xE`, son 14.
                dio.ask(state);
                self.state = 14;
                tour.sounds.push(diorama::sounds::QUESTION);
                take += 1;
            }
            A::Slot(k) => {
                if dio.slot != k {
                    dio.slot = k;
                    // `0x021107A0(0x80000)` : le point choisi pulse.
                    if let Some(p) = dio.sprites.slot_pulse.get_mut(k as usize) {
                        *p = Some(None);
                    }
                    tour.sounds.push(sounds::MOVE);
                }
            }
            A::Part(k) => dio.toggle_part(k, &mut self.view.anim_on[1..], &mut tour.sounds),
            A::Special => {
                // Le bouton de la pose spéciale : appel différé de 10 tours, sa pulsation, sa
                // cellule (0 : vers la transformation, 1 : le retour), seulement le Robo prêt.
                if self.view.states.iter().all(|s| s & 4 != 0) {
                    let tab = &mut dio.sprites.side_tab;
                    tab.pulse = Some(None);
                    tab.cell = i32::from(self.special_pose.motion.is_some());
                    tour.sounds.push(sounds::OK);
                    self.schedule(Delayed::SpecialPose);
                    return;
                }
            }
            A::None | A::Blocked => {}
        }
        for _ in 0..take {
            self.acquire();
        }
    }

    /// La scène s'ouvre (`GarageSceneCreate`) : l'entrée de la pose du corps porté, et le décor de
    /// la fiche d'équipement remis en scène. Après [`Garage::with_parts`].
    pub fn enter(&mut self, input: PoseInput) {
        let decor = input.decor.clone();
        self.pose_input = Some(input);
        self.apply_decor(&decor);
        self.view.bg1_scroll = self.menu_scroll();
        self.pose_return();
    }

    /// Un autre corps porté : son squelette au repos sous la pose du moment.
    pub fn change_body(&mut self, input: PoseInput) {
        if let Some(r) = self.pose_robo.as_mut() {
            let pose = std::array::from_fn(|k| (r.bones[k].rot, r.bones[k].angles));
            *r = pose_robo::PoseRobo::new(input.rest, &pose, input.exists);
        }
        self.pose_input = Some(input);
    }

    /// Le décor du moment (sans l'entrée de la pose : rien).
    pub fn decor(&self) -> Option<Decor> {
        let d = &self.pose_input.as_ref()?.decor;
        let menu = &self.view.camera;
        Some(Decor {
            diorama: self.parts.diorama,
            slot: self.dio_slot.unwrap_or(d.slot),
            place: self.place.unwrap_or(d.place),
            pose: self.pose_robo.as_ref().map_or(d.pose, |r| {
                std::array::from_fn(|k| (r.bones[k].rot, r.bones[k].angles))
            }),
            cam: self
                .dio_cam
                .map_or((menu.eye, menu.angles), |c| (c.eye, c.angles)),
            special: self.special,
            dirs: self.dio_dirs.unwrap_or(d.dirs),
        })
    }

    /// `EndRoboMenuPlaceUpdate`, à chaque dessin, clavier du nom compris : le Robo posé sur le
    /// repère de la maquette, ses os recalculés `[CRA][code lu ; CONFIRMÉ EXP-074 : drawers]`.
    fn place_robo(&mut self) {
        // `EndRoboPlaceOnMenuModel` : le repère du diorama plus la place de l'équipement.
        // Le Robo prêt et la maquette active seulement ; sinon il reste où il était.
        let shown = self.view.states[0] & 4 != 0 && self.view.model.active;
        if let Some(nul) = self.nul_pos.filter(|_| shown) {
            let input = self.pose_input.as_ref();
            let slot = self
                .dio
                .as_ref()
                .map(|d| d.slot)
                .or(self.dio_slot)
                .or(input.map(|i| i.decor.slot))
                .unwrap_or(0);
            let place = self
                .place
                .or(input.map(|i| i.decor.place))
                .unwrap_or([0; 3]);
            let n = nul[slot.clamp(0, 2) as usize];
            self.robo_place = std::array::from_fn(|k| n[k] + place[k]);
        }
        // `EndRoboMenuPlaceUpdate` : le Robo posé à sa place, ses os recalculés à chaque tour.
        if let Some(r) = self.pose_robo.as_mut() {
            r.placement[9..12].copy_from_slice(&self.robo_place);
            r.update_draw();
        }
        // `ViewCamTargetFromObject` : la base, la translation de la matrice de dessin de l'os 0
        // (le Robo de la pose, ou celui de la fiche d'équipement avant le premier *Pose*).
        if self.nul_pos.is_some() {
            let base = match (&self.pose_robo, &self.pose_input) {
                (Some(r), _) => Some(r.bones[0].draw),
                (None, Some(i)) => {
                    let mut r = pose_robo::PoseRobo::new(i.rest, &i.decor.pose, i.exists);
                    r.placement[9..12].copy_from_slice(&self.robo_place);
                    r.update_draw();
                    Some(r.bones[0].draw)
                }
                _ => None,
            };
            if let Some(d) = base {
                self.robo_base = [d[9], d[10], d[11]];
            }
        }
    }

    /// `ViewCamScrollBgByYaw` sur la caméra du menu, celle que le décor ou *Diorama* a laissée.
    fn menu_scroll(&self) -> u16 {
        self.dio_cam.map_or(0, |c| diorama::bg1_scroll(c.angles[1]))
    }

    /// Les mouvements de la pose spéciale du corps porté.
    fn special_clips(&self) -> Option<&special::SpecialClips> {
        self.pose_input.as_ref()?.special.as_ref()
    }

    /// `EndRoboPoseReturn` : le Robo repris dans sa pose, ou tenu dans la transformation.
    fn pose_return(&mut self) {
        let flag = self.special != 0 && self.special_clips().is_some();
        self.special_pose.resume(flag);
    }

    /// `EndRoboPartAnimsRequest(1, 0)` au retour de la pose : chaque pièce arrêtée repart dans son
    /// sens rangé, dès qu'elle est prête `[CRA][code lu ; CONFIRMÉ EXP-074 : special]`.
    fn parts_return(&mut self, tour: &mut Tour) {
        for k in 0..4 {
            if !self.part_stopped[k] {
                // Déjà dans ce sens : la demande éteint seulement son drapeau « animée ».
                self.view.anim_on[k + 1] = false;
                continue;
            }
            if self.view.states[k + 1] & 4 != 0 {
                self.start_part(k, tour);
            } else {
                self.part_pending[k] = true;
            }
        }
    }

    /// `EndRoboPartsMarkReady(1, 0x1F)` au retour de la liste des dioramas : le Robo de nouveau
    /// prêt, le son 23 si une pièce est animée.
    fn parts_ready_sound(&self, tour: &mut Tour) {
        if self.view.anim_on[1..].iter().any(|&on| on) {
            tour.sounds.push(sounds::PART_READY);
        }
    }

    /// `EndGunAnimPlay` et ses sœurs, la pièce arrêtée : ouverte, son animation part (son 23) ;
    /// fermée, elle reste à sa première image.
    fn start_part(&mut self, k: usize, tour: &mut Tour) {
        self.part_stopped[k] = false;
        self.part_starts[k] += 1;
        let dirs = self
            .dio_dirs
            .or(self.pose_input.as_ref().map(|i| i.decor.dirs));
        let open = dirs.is_some_and(|d| d[k]);
        self.view.anim_on[k + 1] = open;
        if open {
            tour.sounds.push(diorama::sounds::PART);
        }
    }

    /// `EndDrawBody`, le corps prêt : la transformation avance et s'enchaîne ; rend vrai si ce
    /// dessin a rendu une tâche.
    fn draw_special(&mut self) -> bool {
        if self.view.states[0] & 4 == 0 {
            return false;
        }
        self.special_shown = None;
        let Some(clips) = self.pose_input.as_ref().and_then(|i| i.special.as_ref()) else {
            return false;
        };
        self.special_shown = self.special_pose.advance(clips);
        let done = match self.pose_robo.as_mut() {
            Some(r) => self.special_pose.finish(r, clips),
            None => false,
        };
        self.special_split = self.special_shown.is_some() && self.special_pose.motion.is_none();
        if done {
            self.release();
        }
        done
    }

    /// `GarageSnapshotApplyAll` : le décor `d` remis en scène.
    fn apply_decor(&mut self, d: &Decor) {
        self.parts.diorama = d.diorama;
        self.dio_slot = Some(d.slot);
        self.place = Some(d.place);
        self.dio_dirs = Some(d.dirs);
        self.special = d.special;
        let (eye, angles) = d.cam;
        let distance = crate::part_view::MenuCamera::default().distance;
        self.dio_cam = Some(diorama::Cam::from_menu(eye, [0; 3], distance, angles));
        let before = self.pose_robo.take();
        self.pose_robo = self
            .pose_input
            .as_ref()
            .map(|i| pose_robo::PoseRobo::new(i.rest, &d.pose, i.exists));
        if let (Some(r), Some(before)) = (self.pose_robo.as_mut(), before) {
            r.placement = before.placement;
        }
    }

    /// `GarageSnapshotTake` : le Robo du moment mis de côté.
    fn set_aside(&mut self) {
        self.snapshot = self.parts.equipped;
        self.snapshot_decor = self.decor();
    }

    /// `GarageRestoreFromSnapshot` : le Robo mis de côté remis.
    fn bring_back(&mut self) {
        self.parts.equipped = self.snapshot;
        if let Some(d) = self.snapshot_decor.clone() {
            self.apply_decor(&d);
        }
    }

    fn close_to_top(&mut self) {
        // `GarageTopBgCreate` : plans montrés, matrices et places du bas refaits.
        self.effects.forget_registers();
        self.state = 0;
        self.in_list = false;
        self.view.close_garage();
        // `GarageMenuModelLoadLoadoutDiorama` : la maquette du diorama porté remontée, ses
        // animations reparties de l'image 0 `[CRA][code lu ; CONFIRMÉ EXP-067 G7]` (la liste
        // avait monté `DIO_PARTS`).
        // La liste des dioramas (genre 5) a son propre retour (`FadeEnd::DioramaChosen`, tâches).
        if self.list.slot < 5 {
            self.view.model.clock = 0;
            self.view.music.push(SoundStep::Unmount);
            self.view.model_on(ModelMusic::Worn);
            // `MenuModelLoadDiorama` → `ViewCamScrollBgByYaw` : BG1 du bas recalé sur le lacet
            // de la caméra du moment, encore celle de la vitrine `[CRA][code lu ; CONFIRMÉ
            // EXP-067 G7 : BG1HOFS 0x1EA relevé]`.
            self.view.bg1_scroll = diorama::bg1_scroll(self.view.camera.angles[1]);
        }
        self.submenu = 0;
        if self.flags & flags::ENEMY != 0 {
            // Mode 3 : le menu n'a pas été libéré ; sa marque de coin cachée, il est remontré
            // (`GarageTopMenuShowColumn`, `GarageTopMenuStartSlide(0)`).
            self.top.corner.0 = false;
            self.top
                .come_back(&self.columns, self.column as usize, self.tiers);
            return;
        }
        let right = self.flags & flags::TEST_FIRE != 0;
        let mid = self.flags & flags::RANDOM != 0;
        self.top = TopObj::new(&self.columns, right, mid);
        self.top
            .open(&self.columns, self.column as usize, self.tiers);
    }

    /// Les états 8 à 12 (`GarageStatePartListRow0` … `Row4`) : le stylet d'abord, sinon la
    /// croix ; puis l'action.
    fn list_state(&mut self, pad: &mut Pad, touch: Touch, tour: &mut Tour) {
        if let Some(pick) = self.picked.take() {
            self.pick_in_list(pick, tour);
            return;
        }
        let (code, at) = self.list.touch_event(touch, &mut self.touch_repeat);
        match code {
            act::CONFIRM
            | act::BACK
            | act::TAB_PREV
            | act::TAB_NEXT
            | act::TAB_PREV_WRAP
            | act::TAB_NEXT_WRAP
            | act::POLISH
            | act::TEST_FIRE => self.list_action(code, tour),
            act::TOUCH_ROW => {
                if at != self.list.row {
                    // `GaragePartListTouchRow`.
                    self.list.row = at;
                    self.state = self.list.state();
                    self.row_changed(tour);
                } else {
                    self.list_action(act::CONFIRM, tour);
                }
            }
            act::TOUCH_PAGE => {
                // `GaragePartListTouchPage`.
                let slot = self.list.slot;
                if self.list.select_tab(catalog_of(&self.parts, slot), at) {
                    self.state = self.list.state();
                    self.row_changed(tour);
                    tour.list.push(ListEvent::Tab(None));
                }
            }
            _ if !touch.down && self.whole_list_step(pad, tour) => {}
            _ => {
                let k = self.state - 8;
                let code = self.list.input(k, pad, touch.down);
                self.state = self.list.state();
                self.list_action(code, tour);
            }
        }
    }

    /// La souris dans une liste : une ligne (la choisie : A), la molette.
    fn pick_in_list(&mut self, pick: Pick, tour: &mut Tour) {
        let catalog = catalog_of(&self.parts, self.list.slot);
        match self.list.pick(catalog, pick) {
            Picked::Confirm => self.list_action(act::CONFIRM, tour),
            Picked::Moved(new_tab) => self.list_moved(new_tab, tour),
            Picked::Nothing => {}
        }
    }

    /// La liste sur une autre ligne, peut-être d'un autre onglet.
    fn list_moved(&mut self, new_tab: bool, tour: &mut Tour) {
        self.state = self.list.state();
        self.row_changed(tour);
        if new_tab {
            tour.list.push(ListEvent::Tab(None));
        }
    }

    /// Haut et bas dans toute la catégorie ([`Self::whole_list`]), pressés ou tenus ; faux si ce
    /// tour ne les concerne pas.
    fn whole_list_step(&mut self, pad: &mut Pad, tour: &mut Tour) -> bool {
        if !self.whole_list {
            return false;
        }
        let catalog = catalog_of(&self.parts, self.list.slot);
        let Some(new_tab) = self.list.whole_input(catalog, pad) else {
            return false;
        };
        self.list_moved(new_tab, tour);
        true
    }

    /// `GaragePartListRunAction`.
    fn list_action(&mut self, code: u32, tour: &mut Tour) {
        let slot = self.list.slot;
        if slot >= 6 {
            self.data_action(code, tour);
            return;
        }
        match code {
            act::CONFIRM if slot == DIORAMA_SLOT => {
                // `0x020E8CB8` : un diorama possédé et utilisable posé dans l'équipement, puis
                // le fondu n° `0x17` dans 10 images.
                let catalog = &self.parts.dioramas;
                let owned = self
                    .list
                    .line(catalog)
                    .filter(|&l| catalog.lines[l].owned());
                if let Some(line) = owned {
                    self.parts.diorama = line;
                    self.schedule(Delayed::DioramaChosen);
                    tour.list.push(ListEvent::Confirm);
                    tour.sounds.push(sounds::OK);
                }
            }
            act::TEST_FIRE | act::POLISH if slot == DIORAMA_SLOT => {}
            act::CONFIRM => {
                // `GarageJobEquip…` : seulement une pièce possédée.
                let catalog = &self.parts.catalogs[slot];
                let owned = self
                    .list
                    .line(catalog)
                    .filter(|&l| catalog.lines[l].owned());
                if let Some(line) = owned {
                    self.parts.equipped[slot] = line;
                    self.tiers[slot] = catalog.lines[line].tier;
                    self.schedule(Delayed::Equip(slot));
                    tour.list.push(ListEvent::Confirm);
                    tour.sounds.push(sounds::OK);
                }
            }
            act::BACK => {
                self.schedule(Delayed::Back(slot));
                tour.list.push(ListEvent::Back);
                tour.sounds.push(sounds::BACK);
            }
            act::ROW_UP | act::ROW_DOWN => self.row_changed(tour),
            act::TAB_PREV | act::TAB_PREV_WRAP | act::TAB_NEXT | act::TAB_NEXT_WRAP => {
                let catalog = catalog_of(&self.parts, slot);
                let changed = match code {
                    act::TAB_PREV => self.list.tab_prev(catalog, false),
                    act::TAB_PREV_WRAP => self.list.tab_prev(catalog, true),
                    act::TAB_NEXT => self.list.tab_next(catalog, false),
                    _ => self.list.tab_next(catalog, true),
                };
                if changed {
                    self.state = self.list.state();
                    self.row_changed(tour);
                    let left = matches!(code, act::TAB_PREV | act::TAB_PREV_WRAP);
                    let fresh = matches!(code, act::TAB_PREV_WRAP | act::TAB_NEXT_WRAP);
                    tour.list.push(ListEvent::Tab(Some((left, fresh))));
                }
            }
            act::TEST_FIRE => {
                // `GaragePartListCornerButtonPress` : permis, et la pièce de la ligne vue comme
                // possédée (`PartInfoHasFlagBit1`) ; « ??? » ne fait rien, sans son.
                let catalog = &self.parts.catalogs[slot];
                let usable = self
                    .list
                    .line(catalog)
                    .is_some_and(|l| catalog.lines[l].flags & 2 != 0);
                if self.flags & flags::TEST_FIRE != 0 && usable {
                    self.schedule(Delayed::TestFireResume);
                    tour.list.push(ListEvent::TestFire);
                    tour.sounds.push(sounds::OK);
                    tour.request = Some(Request::TestFire);
                }
            }
            act::POLISH => {
                // `GaragePartListBottomLeftButtonPress` : *Polish Robo* permis et la pièce de la
                // ligne possédée ; « ??? » ne fait rien, sans son.
                let catalog = &self.parts.catalogs[slot];
                let owned = self
                    .list
                    .line(catalog)
                    .is_some_and(|l| catalog.lines[l].flags & 2 != 0);
                if self.can_polish() && owned {
                    self.schedule(Delayed::PolishFromList);
                    tour.sounds.push(sounds::OK);
                    tour.list.push(ListEvent::Polish);
                }
            }
            _ => {}
        }
    }

    /// `GarageTopInputTestArena` : l'appel différé, le bouton qui pulse, son 7.
    fn test_fire(&mut self, tour: &mut Tour) {
        self.schedule(Delayed::TestFire);
        self.top.press_right();
        tour.sounds.push(sounds::OK);
        tour.request = Some(Request::TestFire);
    }

    /// Les actions des listes de tiroirs (tables `0x021151A0`, `0x02115178`, `0x021151F0` aux
    /// genres 6 et 7) : A, la question (*Load*) ou le clavier (*Save*) ; B, le retour ; les
    /// changements de ligne et de page, l'aperçu ; le reste ne fait rien.
    fn data_action(&mut self, code: u32, tour: &mut Tour) {
        let catalog = &*customize::DATA_CATALOG;
        match code {
            act::CONFIRM => {
                let load = self.list.slot == 6;
                self.schedule(if load {
                    Delayed::LoadQuestion
                } else {
                    Delayed::OpenRename
                });
                tour.list.push(ListEvent::Confirm);
                tour.sounds.push(sounds::OK);
            }
            act::BACK => {
                self.schedule(Delayed::DataBack);
                tour.list.push(ListEvent::Back);
                tour.sounds.push(sounds::BACK);
            }
            act::ROW_UP | act::ROW_DOWN => self.row_changed(tour),
            act::TAB_PREV | act::TAB_PREV_WRAP | act::TAB_NEXT | act::TAB_NEXT_WRAP => {
                let changed = match code {
                    act::TAB_PREV => self.list.tab_prev(catalog, false),
                    act::TAB_PREV_WRAP => self.list.tab_prev(catalog, true),
                    act::TAB_NEXT => self.list.tab_next(catalog, false),
                    _ => self.list.tab_next(catalog, true),
                };
                if changed {
                    self.state = self.list.state();
                    self.row_changed(tour);
                    let left = matches!(code, act::TAB_PREV | act::TAB_PREV_WRAP);
                    let fresh = matches!(code, act::TAB_PREV_WRAP | act::TAB_NEXT_WRAP);
                    tour.list.push(ListEvent::Tab(Some((left, fresh))));
                }
            }
            _ => {}
        }
    }

    /// `GaragePartListOnRowChanged` : la pièce de la ligne montrée dans la vitrine
    /// (`HubSceneSwapShownPart`), son 9 ; dans une liste de tiroirs, le tiroir appliqué au Robo
    /// (`GarageDataRowShow…`, cas 1).
    fn row_changed(&mut self, tour: &mut Tour) {
        let slot = self.list.slot;
        if slot >= 6 {
            self.preview(1);
            tour.list.push(ListEvent::Row);
            tour.sounds.push(sounds::MOVE);
            return;
        }
        if slot == DIORAMA_SLOT {
            // La maquette de la ligne, chargée en haut par la file de la vitrine
            // (`PartView::preview_diorama`) ; le diorama choisi garde son horloge.
            if let Some(line) = self.list.line(&self.parts.dioramas) {
                let framing = self.parts.diorama_framing(line);
                self.view.preview_diorama(line, framing);
            }
        } else if let Some(line) = self.list.line(&self.parts.catalogs[slot]) {
            let (size, dirt) = self.parts.shown_size(slot, line);
            self.view.dirt_sizes[slot] = dirt;
            // Une pièce « ??? » : le modèle de remplacement, vide hors du corps.
            self.view.dummy[slot] =
                slot > 0 && self.parts.catalogs[slot].lines[line].flags & 2 == 0;
            let framing = self.parts.framing(slot, line);
            self.view.swap(Part::ALL[slot], size, framing);
            self.view.aim_frames = self.parts.aim_frames(slot);
            self.tried = Some((slot, line));
        }
        tour.list.push(ListEvent::Row);
        tour.sounds.push(sounds::MOVE);
    }

    /// *Random Select* (`GarageRandomRoboBuild`) : une pièce tirée par genre avec le critère
    /// `rule`, sinon `0x1C` ; l'équipement rempli et le Robo rechargé ; l'état `0x11`.
    fn random_select(&mut self, rule: u32, tour: &mut Tour) {
        for slot in 0..5 {
            for r in [rule, 0x1C] {
                let candidates = self.parts.catalogs[slot].random_candidates(r);
                let draw = self.rand.draw(candidates.len() as u32);
                tour.draws.push(draw);
                if let Some(&line) = candidates.get(usize::from(draw)) {
                    self.parts.equipped[slot] = line;
                    self.tiers[slot] = self.parts.catalogs[slot].lines[line].tier;
                    break;
                }
            }
        }
        let (sizes, dirt) = self.parts.equipped_sizes();
        self.tried = None;
        self.special = 0;
        self.view.random_garage(sizes, dirt);
        // Les lignes de rang du menu suivent les pièces tirées (`GarageTopRowsSetCells`)
        // `[CRA][CONFIRMÉ EXP-067 G2 d6]`.
        self.top.set_tiers(self.tiers);
        self.state = 0x11;
    }

    /// `GarageStateTopMenu` : stylet sur une icône ou une entrée, boutons R et L ; vrai si
    /// quelque chose a agi (le rappel de l'entrée n'est alors pas appelé).
    fn top_menu(&mut self, pad: &Pad, touch: Touch, tour: &mut Tour) -> bool {
        if touch.pressed() {
            // `GarageTouchHitColumnTab` : l'icône à ±16 pixels.
            let hit = ICONS[..self.columns.len()].iter().position(|&(x, y)| {
                (x - 16..x + 16).contains(&touch.x) && (y - 16..y + 16).contains(&touch.y)
            });
            if let Some(column) = hit {
                // `GarageTopMenuTouchColumn` : rien si c'est déjà la colonne choisie.
                let column = column as i32;
                if column != self.column {
                    self.prev_column = self.column;
                    self.column = column;
                    self.entry = 0;
                    self.show_column(tour);
                }
                return true;
            }
            // `GarageTouchHitColumnEntry` : une entrée montrée à ±12 pixels ; elle devient la
            // choisie et son rappel est lancé (`GarageTopMenuTouchEntry`).
            let hit = self.top.items.iter().position(|item| {
                item.shown()
                    && (item.pos.0 - 0xC000..item.pos.0 + 0xC000).contains(&(touch.x << 12))
                    && (item.pos.1 - 0xC000..item.pos.1 + 0xC000).contains(&(touch.y << 12))
            });
            if let Some(entry) = hit {
                self.entry = entry as i32;
                let look = self.columns[self.column as usize];
                self.top.item_cells(&look, self.entry);
                self.top.place_cursor(&look, self.entry);
                self.press_a(tour);
                return true;
            }
        }
        let open = self.submenu == 2;
        // Les boutons touchés (`TouchHitBox64x16`, `TouchHitBox112x20`) : *Test Fire* et
        // *Random Select*, permis par leurs drapeaux.
        let on = |button: &Option<top::Sprite>, (w, h): (i32, i32)| {
            touch.pressed()
                && button.as_ref().is_some_and(|b| {
                    (b.pos.0 - (w << 11)..b.pos.0 + (w << 11)).contains(&(touch.x << 12))
                        && (b.pos.1 - (h << 11)..b.pos.1 + (h << 11)).contains(&(touch.y << 12))
                })
        };
        let test_fire_touched = self.flags & flags::TEST_FIRE != 0 && on(&self.top.right, (64, 16));
        let random_touched = self.flags & flags::RANDOM != 0 && on(&self.top.mid, (112, 20));
        if test_fire_touched {
            if open && self.kind() == kinds::CUSTOMIZE {
                self.test_fire(tour);
            }
            return true;
        }
        if touch.down && !random_touched {
            return false;
        }
        // `GarageTopInputTestArena` : R, la liste ouverte, colonne des pièces.
        if !random_touched
            && self.flags & flags::TEST_FIRE != 0
            && open
            && pad.pressed & keys::R != 0
            && self.kind() == kinds::CUSTOMIZE
        {
            self.test_fire(tour);
            return true;
        }
        if random_touched {
            // `GarageTopInputRandomRobo(0x7C)` : le critère 4.
            if open && self.kind() == kinds::CUSTOMIZE {
                tour.sounds.push(sounds::OK);
                tour.request = Some(Request::Random(4));
                self.random_select(4, tour);
                self.top.press_mid();
            }
            return true;
        }
        // `GarageTopInputRandomRobo` : L tenu bloque la croix ; L + A, + haut, + bas tire.
        if self.flags & flags::RANDOM != 0 && open && pad.held & keys::L != 0 {
            if pad.pressed & keys::A != 0 && self.kind() == kinds::CUSTOMIZE {
                let rule = if pad.held & keys::UP != 0 {
                    0x1C
                } else if pad.held & keys::DOWN != 0 {
                    0x18
                } else {
                    4
                };
                tour.sounds.push(sounds::OK);
                tour.request = Some(Request::Random(rule));
                self.random_select(u32::from(rule), tour);
                self.top.press_mid();
            }
            return true;
        }
        // `GarageTopInputStartBattle` : au mode 2, Start sans le stylet lance le fondu n° 4
        // (même forme que le n° 1 : de 0 à −16 en 5 tours), son 7.
        if self.flags & flags::START_BATTLE != 0 && !touch.down && pad.pressed & keys::START != 0 {
            tour.sounds.push(sounds::OK);
            self.fade_out(FadeEnd::Exit(exits::BATTLE));
            return true;
        }
        false
    }

    /// Le rappel de l'entrée (`GarageMenuEntry…`) : la croix (`GarageTopMenuPadNavUnfold`),
    /// puis A.
    fn entry_callback(&mut self, pad: &mut Pad, tour: &mut Tour) {
        if let Some(pick) = self.picked.take() {
            self.pick_in_menu(pick, tour);
            return;
        }
        let (delay, step) = REPEAT;
        let hit = |pad: &mut Pad, key: u16| pad.pressed & key != 0 || pad.repeat(key, delay, step);
        if pad.pressed & keys::B != 0 {
            // B : le fondu n° 1 au noir, sortie ordinaire.
            self.fade_out(FadeEnd::Exit(0x1000_0000));
            tour.sounds.push(sounds::BACK);
        } else if pad.pressed & keys::A != 0 {
            self.press_a(tour);
        } else if hit(pad, keys::LEFT) {
            self.move_column(-1, tour);
        } else if hit(pad, keys::RIGHT) {
            self.move_column(1, tour);
        } else if hit(pad, keys::UP) {
            self.move_entry(-1, tour);
        } else if hit(pad, keys::DOWN) {
            self.move_entry(1, tour);
        } else if pad.held & (keys::LEFT | keys::RIGHT) == 0
            && !(self.kind() == kinds::CUSTOMIZE && self.entry > 0)
            && !(self.kind() == kinds::DATA && self.entry == 1)
            && !(self.kind() == kinds::DIORAMA && self.entry == 2)
        {
            // Seuls certains rappels lisent la croix avec le dépliage
            // (`GarageTopMenuPadNavUnfold`) : dans *Customize*, *Body* ; *Gun* à *Legs*, non
            // (`GarageTopMenuPadNav`) `[CRA][code lu ; CONFIRMÉ EXP-067 G3 c]`. Ailleurs, la
            // liste fermée a toujours l'entrée 0 (rappel avec dépliage) ; seul le retour d'un
            // entraînement rouvre *Customize* sur une autre entrée.
            self.unfold();
        }
    }

    /// A sur l'entrée choisie.
    fn press_a(&mut self, tour: &mut Tour) {
        if self.kind() == kinds::EXIT {
            // `GarageMenuEntryExit` : les icônes remontent (la liste se ferme), fondu n° 1.
            self.top.leave(self.kind());
            self.submenu = 0;
            self.fade_out(FadeEnd::Exit(0x1000_0000));
            tour.sounds.push(sounds::OK);
        } else if self.submenu == 2 {
            tour.sounds.push(sounds::OK);
            if self.kind() == kinds::CUSTOMIZE {
                // `GarageMenuEntryBody` … `Legs` : la liste, après 10 images ; le curseur et
                // l'entrée pulsent.
                self.schedule(Delayed::OpenList(self.entry as usize));
                self.top.press(self.entry);
            } else if self.kind() == kinds::DATA {
                // `GarageMenuEntryLoadData`, `…SaveData` : la liste des tiroirs (genre 6 ou 7).
                self.schedule(Delayed::OpenData(6 + self.entry as u8));
                self.top.press(self.entry);
            } else if self.kind() == kinds::POLISH {
                // `GarageMenuEntryPolishRobo` : *Polish Robo*, après 10 images.
                self.schedule(Delayed::Polish);
                self.top.press(self.entry);
            } else if self.kind() == kinds::DIORAMA && self.entry == 2 {
                // `GarageMenuEntryChangeDiorama` : la liste des dioramas (fondu n° `0xC`).
                self.schedule(Delayed::OpenList(DIORAMA_SLOT));
                self.top.press(self.entry);
            } else if self.kind() == kinds::DIORAMA && self.entry < 2 {
                // `GarageMenuEntryViewDiorama`, `…PoseRobo` : l'écran après 10 images.
                let screen = if self.entry == 0 {
                    diorama::Screen::View
                } else {
                    diorama::Screen::Pose
                };
                self.schedule(Delayed::OpenDio(screen));
                self.top.press(self.entry);
            } else {
                tour.request = Some(Request::Entry {
                    kind: self.kind(),
                    entry: self.entry,
                });
            }
        }
    }

    /// `GarageTopMenuMoveColumn(0 ou 1)` : la colonne voisine (en boucle), l'entrée à 0.
    fn move_column(&mut self, by: i32, tour: &mut Tour) {
        let count = self.columns.len() as i32;
        self.prev_column = self.column;
        self.column = (self.column + by).rem_euclid(count);
        self.entry = 0;
        self.show_column(tour);
    }

    /// La fin commune de `GarageTopMenuMoveColumn` : la colonne montrée, la liste fermée, son 9.
    fn show_column(&mut self, tour: &mut Tour) {
        let (prev, column) = (self.prev_column as usize, self.column as usize);
        self.top
            .move_column(&self.columns, prev, column, self.tiers);
        self.submenu = 0;
        tour.sounds.push(sounds::MOVE);
        tour.column_shown = true;
    }

    /// La souris dans le menu : une colonne, une entrée (la choisie : A), la molette.
    fn pick_in_menu(&mut self, pick: Pick, tour: &mut Tour) {
        match pick {
            Pick::Column(c) if c == self.column => {
                // *Exit* n'a pas d'entrée à désigner : son onglet les remplace.
                if self.kind() == kinds::EXIT {
                    self.press_a(tour);
                }
            }
            Pick::Column(c) if (0..self.columns.len() as i32).contains(&c) => {
                self.move_column(c - self.column, tour);
            }
            Pick::Entry(e) if e == self.entry => self.press_a(tour),
            Pick::Entry(e) => {
                let entries = self.columns[self.column as usize].entries;
                if self.submenu == 2 && (0..entries).contains(&e) {
                    self.entry = e;
                    self.show_entry(tour);
                }
            }
            Pick::Step(by) => self.move_entry(by.signum(), tour),
            Pick::Column(_) | Pick::Line(_) => {}
        }
    }

    /// `GarageTopSubMenuMoveRow` : seulement la liste ouverte ; l'entrée en boucle, son 9.
    fn move_entry(&mut self, by: i32, tour: &mut Tour) {
        if self.submenu != 2 {
            return;
        }
        let look = self.columns[self.column as usize];
        // La place de l'entrée dans l'ordre d'écran, s'il y en a un.
        let order = (self.entry_order).filter(|_| self.kind() == kinds::CUSTOMIZE);
        self.entry = match order.and_then(|o| Some((o, o.iter().position(|&e| e == self.entry)?))) {
            Some((order, at)) => order[(at as i32 + by).rem_euclid(5) as usize],
            None => (self.entry + by).rem_euclid(look.entries),
        };
        self.show_entry(tour);
    }

    /// La fin commune d'un changement d'entrée : son 9, les cellules, le curseur.
    fn show_entry(&mut self, tour: &mut Tour) {
        let look = self.columns[self.column as usize];
        tour.sounds.push(sounds::MOVE);
        self.top.item_cells(&look, self.entry);
        self.top.place_cursor(&look, self.entry);
    }

    /// `GarageTopSubMenuOnEvent(0x400)` : la liste fermée commence à se déplier.
    fn unfold(&mut self) {
        if self.submenu < 1 {
            let look = self.columns[self.column as usize];
            self.top.unfold(&look, self.column as usize, self.entry);
            self.submenu = 1;
        }
    }
}

/// Le catalogue de la liste ouverte : celui de l'emplacement, ou les tiroirs (genres 6, 7).
fn catalog_of(parts: &Parts, slot: usize) -> &SlotCatalog {
    match slot {
        DIORAMA_SLOT => &parts.dioramas,
        _ => parts.catalogs.get(slot).unwrap_or(&customize::DATA_CATALOG),
    }
}

/// *No* et *Yes* de la question de *Load*, en pixels (`TouchHitCellPair56x20`).
pub const DATA_CHOICES: [(i32, i32); 2] = [(80, 136), (176, 136)];

/// La liste des dioramas (genre 5).
const DIORAMA_SLOT: usize = 5;

#[cfg(test)]
mod tests {
    use super::*;

    fn pad(held: u16, before: &Pad) -> Pad {
        let mut p = before.clone();
        p.read(held, 2);
        p
    }

    #[test]
    fn opens_unfolds_and_leaves() {
        let mut g = Garage::from_map(-16, [0; 5]);
        let mut p = Pad::default();
        let mut tours = 0;
        while g.submenu != 2 {
            p = pad(0, &p);
            g.tour(&mut p, Touch::default(), 2);
            tours += 1;
            assert!(tours < 20, "la liste ne s'ouvre pas");
        }
        // Tours de 2 images : les icônes finissent de descendre au 6e tour, celui où le fondu
        // rend la tâche, avant les touches : la liste part de là (5 tours de plus). Dans le
        // jeu, le premier tour ne dure qu'une image : elle part de la croix, un tour plus tard.
        assert_eq!(tours, 11);
        assert_eq!(g.fade.brightness(), 0);
        p = pad(keys::B, &p);
        assert_eq!(g.tour(&mut p, Touch::default(), 2).sounds, [sounds::BACK]);
        let mut n = 0;
        loop {
            p = pad(0, &p);
            n += 1;
            if g.tour(&mut p, Touch::default(), 2).done {
                break;
            }
        }
        assert_eq!(n, 6, "6 tours de fondu au noir");
    }

    #[test]
    fn columns_wrap_and_reset_the_entry() {
        let mut g = Garage::from_map(0, [0; 5]);
        g.ready = true;
        g.busy = 0;
        g.fade = Fade::default();
        g.submenu = 2;
        g.entry = 3;
        let mut p = pad(keys::LEFT, &Pad::default());
        g.tour(&mut p, Touch::default(), 2);
        assert_eq!((g.column, g.entry, g.prev_column, g.submenu), (4, 0, 0, 0));
    }
}
