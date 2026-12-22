//! L'écran System dans le client (étape 11.3, EXP-067, partie d) : l'écran du haut (moteur B),
//! ses fonds et ses textes ; la logique est `hadron_sim::options`.
//!
//! Image : un tableau d'affichage. Les fonds sont le décor collé une fois pour toutes ; les
//! textes sont des étiquettes écrites à la main dans des cases de sprites, et l'aide s'écrit
//! sous nos yeux, deux lettres à chaque tour.
//!
//! Fiche : `docs/re/systems/system-screen.md`.

use hadron_assets::{
    SystemBottomArt, SystemObjArt, SystemObjDownArt, SystemTexts, SystemTopArt, system_bottom,
    system_top_cells as cells,
};
use hadron_sim::adventure::Pad;
use hadron_sim::options::{SystemScreen, Tour};

use crate::cell_anim::CellAnimation;
use crate::hud2d::Oam;
use crate::text::{Canvas, Pitch, Slate};

/// L'unité des n° de tuile des sprites du moteur B (`DISPCNT` B : 1D, 128 octets).
const UNIT: usize = 128;
/// La palette des lettres (n° 13 des sprites : les couleurs de la police).
const TEXT_PALETTE: u16 = 13;
/// La couleur des lettres de la ligne choisie, et des autres (`OptionsDrawMenuLines`).
const INK_CHOSEN: u8 = 8;
const INK_OTHER: u8 = 9;
/// Les lettres écrites par tour dans l'aide (`TextSetTypeDelay(-2)`).
const TYPED_PER_TOUR: usize = 2;

/// Les cases du texte, mesurées dans le relevé `[CRA][CONFIRMÉ EXP-067]` (toujours les mêmes) :
/// les étiquettes des trois lignes (boîtes `(0x12, 0x31 | 0x48 | 0x70)` de `0x50 × 0x10`),
/// sprites 5 à 13, et l'aide (boîte `(0x10, 0x8E)` de `0xD8 × 0x20`), sprites 14 à 18.
pub mod text {
    use crate::text::Slate;

    pub const LABEL_BOXES: [(i32, i32); 3] = [(0x12, 0x31), (0x12, 0x48), (0x12, 0x70)];
    pub const LABEL_SIZE: (u32, u32) = (0x50, 0x10);
    pub const LABEL_FIRST_OAM: usize = 5;
    pub const LABEL_FIRST_TILE: usize = 0x221;
    pub const HELP_BOX: (i32, i32) = (0x10, 0x8E);
    pub const HELP_SIZE: (u32, u32) = (0xD8, 0x20);
    pub const HELP_FIRST_OAM: usize = 14;
    pub const HELP_SLATES: [Slate; 5] = [
        Slate {
            x: 0,
            y: 0,
            columns: 8,
            rows: 4,
            tile: 0x233,
        },
        Slate {
            x: 64,
            y: 0,
            columns: 8,
            rows: 4,
            tile: 0x23B,
        },
        Slate {
            x: 128,
            y: 0,
            columns: 8,
            rows: 4,
            tile: 0x243,
        },
        Slate {
            x: 192,
            y: 0,
            columns: 2,
            rows: 4,
            tile: 0x24B,
        },
        Slate {
            x: 208,
            y: 0,
            columns: 1,
            rows: 4,
            tile: 0x24D,
        },
    ];

    /// Les trois sprites d'une étiquette (32 × 16, 32 × 16, 16 × 16), six unités par ligne.
    pub fn label_slates(line: usize) -> [Slate; 3] {
        let first = LABEL_FIRST_TILE + 6 * line;
        [
            Slate {
                x: 0,
                y: 0,
                columns: 4,
                rows: 2,
                tile: first,
            },
            Slate {
                x: 32,
                y: 0,
                columns: 4,
                rows: 2,
                tile: first + 2,
            },
            Slate {
                x: 64,
                y: 0,
                columns: 2,
                rows: 2,
                tile: first + 4,
            },
        ]
    }
}

/// `PalColorPulseApply` : la couleur entre `a` et `b` au taux `rate` (0 à 100), canal par canal
/// en 8.8 `[CRA][CONFIRMÉ EXP-067]` (System, Notes).
pub(crate) fn pulse_color(a: u16, b: u16, rate: i32) -> u16 {
    let channel = |shift: u16| -> u16 {
        let (x, y) = (
            (i32::from(a >> shift) & 31) << 8,
            (i32::from(b >> shift) & 31) << 8,
        );
        let step = (x - y).abs() / 100;
        ((rate * step + x.min(y)) >> 8) as u16 & 31
    };
    channel(0) | channel(5) << 5 | channel(10) << 10
}

/// Les attributs d'un sprite de 16 couleurs, priorité 0 : la case `slate` posée en `(x, y)`.
pub(crate) fn obj_entry(x: i32, y: i32, slate: &Slate, palette: u16) -> [u16; 4] {
    // (forme, taille) d'après la taille en tuiles.
    let (shape, size) = match (slate.columns, slate.rows) {
        (1, 1) => (0, 0),
        (2, 2) => (0, 1),
        (4, 4) => (0, 2),
        (8, 8) => (0, 3),
        (2, 1) => (1, 0),
        (4, 1) => (1, 1),
        (4, 2) => (1, 2),
        (8, 4) => (1, 3),
        (1, 2) => (2, 0),
        (1, 4) => (2, 1),
        (2, 4) => (2, 2),
        _ => (2, 3),
    };
    [
        shape << 14 | (y + slate.y as i32) as u16 & 0xFF,
        size << 14 | (x + slate.x as i32) as u16 & 0x1FF,
        slate.tile as u16 | palette << 12,
        0,
    ]
}

/// La mémoire du moteur B (l'écran du haut).
#[derive(Clone)]
pub struct TopMemory {
    /// Fonds (depuis `0x06200000`), leurs palettes étendues (32 Kio), sprites (depuis
    /// `0x06600000`), palettes étendues des sprites (8 Kio), OAM.
    pub bg: Vec<u8>,
    pub bg_ext: Vec<u8>,
    pub obj: Vec<u8>,
    pub obj_ext: Vec<u8>,
    /// Les palettes standard du moteur B : fonds (`0x200`) puis sprites (`0x200`).
    pub palette: Vec<u8>,
    pub oam: Oam,
}

/// Les registres du moteur B pendant l'écran System, relevés `[CRA][CONFIRMÉ EXP-067]` :
/// mode 0, BG1 à BG3 et les sprites (1D, 128 octets par n°), palettes étendues ; fonds en 256
/// couleurs ; mélange de BG0 à BG2 sur BG3 et les sprites (`SetBlendDefaultB(7, 0x18)`, 8/16
/// et 8/16).
pub mod top_registers {
    pub const DISPCNT: u32 = 0xC021_1E10;
    pub const BG_CONTROL: [u16; 4] = [0x091C, 0x0085, 0x0186, 0x068F];
    pub const BLDCNT: u16 = 0x1847;
    pub const BLDALPHA: u16 = 0x0808;
    pub const WININ: u16 = 0x3F3F;
    pub const WINOUT: u16 = 0x0020;
}

/// Les registres du moteur A (l'écran du bas) qui ne changent pas, lus dans le relevé
/// `[CRA][CONFIRMÉ EXP-067]` (`DISPCNT` : selon la ligne, `system_bottom`).
pub mod bottom_registers {
    pub const BG_CONTROL: [u16; 4] = [0x3880, 0x2185, 0x2086, 0x238F];
    pub const BLDCNT: u16 = 0x0944;
    pub const BLDALPHA: u16 = 0x0808;
}

/// `MASTER_BRIGHT` d'une luminosité de −16 à +16 (`SetBrightnessB`) : assombrir au-dessous de
/// 0, éclaircir au-dessus.
pub fn master_bright(brightness: i32) -> u16 {
    match brightness {
        b if b < 0 => 0x8000 | (-b).min(16) as u16,
        b if b > 0 => 0x4000 | b.min(16) as u16,
        _ => 0,
    }
}

/// La mémoire du moteur A (l'écran du bas).
#[derive(Clone)]
pub struct BottomMemory {
    /// Fonds (depuis `0x06000000`), les emplacements 2 et 3 de leurs palettes étendues
    /// (16 Kio), `DISPCNT` (selon la ligne), sprites (depuis `0x06400000`, 64 Kio), palettes
    /// standard (fonds puis sprites), OAM.
    pub bg: Vec<u8>,
    pub bg_ext: Vec<u8>,
    pub dispcnt: u32,
    pub obj: Vec<u8>,
    pub palette: Vec<u8>,
    pub oam: Oam,
}

/// Un cadre de texte : sa place, sa taille, son texte.
type TextBox = ((i32, i32), (u32, u32), String);

/// Les textes de l'écran du bas (le système de texte « du haut », qui sort en bas) : cases
/// mesurées dans le relevé `[CRA][CONFIRMÉ EXP-067]`. Tuiles de 64 octets ; les sprites à
/// partir de la case d'OAM 32 (`0x20`) ; chaque cadre prend ses tuiles à la suite, plus une.
pub mod bottom_text {
    /// L'unité des n° de tuile des sprites du moteur A (`DISPCNT` A : 1D, 64 octets).
    pub const UNIT: usize = 64;
    pub const FIRST_OAM: usize = 0x20;
    pub const FIRST_TILE: usize = 0x2D0;
    /// Les cadres des six boutons (A, B, X, Y, R, L), `0x30 × 0x10`.
    pub const KEY_BOXES: [(i32, i32); 6] = [
        (200, 86),
        (200, 114),
        (200, 58),
        (200, 142),
        (200, 30),
        (8, 30),
    ];
    pub const KEY_SIZE: (u32, u32) = (0x30, 0x10);
    /// « Move » et le texte de SELECT, `0x58 × 0x10`.
    pub const MOVE_BOX: (i32, i32) = (56, 138);
    pub const SELECT_BOX: (i32, i32) = (112, 170);
    pub const WIDE_SIZE: (u32, u32) = (0x58, 0x10);
    /// La phrase du stylet, `0x90 × 0x20`.
    pub const HAND_BOX: (i32, i32) = (0x48, 0x50);
    pub const HAND_SIZE: (u32, u32) = (0x90, 0x20);
    /// Les boutons de la manette, dans l'ordre des cadres (`0x02156E9C`, overlay 3).
    pub const PAD_KEYS: [u16; 6] = [0x1, 0x2, 0x400, 0x800, 0x100, 0x200];
}

/// Les cellules de l'écran du haut : premier sprite et nombre de cases du gestionnaire d'OAM
/// (`CellsToOam(+0xC0, 0x50, 0x30)`), case du curseur (`0x4B`).
const CELLS_OAM: (usize, usize) = (0x50, 0x30);
const CURSOR_OAM: usize = 0x4B;
/// La hauteur des trois lignes (le fond éclairé de l'étiquette, cellule 5, et les valeurs).
const ROW_Y: [i32; 3] = [0x38, 0x4F, 0x77];

/// L'écran System : sa logique et ce que montre l'écran du haut.
pub struct SystemScene {
    pub screen: SystemScreen,
    pub top: TopMemory,
    pub bottom: BottomMemory,
    bottom_art: SystemBottomArt,
    obj_down: SystemObjDownArt,
    texts: SystemTexts,
    obj: SystemObjArt,
    /// Les trois cellules animées (« B Back », « A Confirm », « R Default »), et le curseur
    /// avec la ligne pour laquelle sa séquence a été posée.
    anims: [CellAnimation; 3],
    cursor: CellAnimation,
    cursor_line: i32,
    /// La couleur qui pulse : les couleurs `0x1C` à `0x1F` (`+0x3C`), la phase (`+0x38`).
    pulse: [u16; 4],
    phase: i32,
    /// La luminosité que le dernier tour a écrite dans le registre de l'écran du haut, puis du
    /// bas.
    brightness: i32,
    bottom_brightness: i32,
    /// Le n° de l'aide qui s'écrit, et ses lettres déjà écrites.
    help: usize,
    typed: usize,
}

impl SystemScene {
    /// L'écran ouvert (`screen` : `SystemScreen::new`), fonds posés, lignes et aide écrites
    /// comme au départ (`OptionsDrawMenuLines(0)`, avant la boucle).
    pub fn new(
        screen: SystemScreen,
        art: &SystemTopArt,
        obj: SystemObjArt,
        texts: SystemTexts,
        bottom_art: SystemBottomArt,
        obj_down: SystemObjDownArt,
    ) -> Self {
        let mut bottom = BottomMemory {
            bg: vec![0; 0x20000],
            bg_ext: vec![0; 0x4000],
            dispcnt: system_bottom::DISPCNT_START,
            obj: vec![0; 0x10000],
            palette: vec![0; 0x400],
            oam: Oam::default(),
        };
        for entry in &mut bottom.oam.entries {
            entry[..3].fill(0x00C0);
        }
        bottom.obj[..obj_down.tiles.len()].copy_from_slice(&obj_down.tiles);
        for (p, palette) in obj_down.palettes.iter().enumerate() {
            for (k, c) in palette.iter().enumerate() {
                let at = 0x200 + 32 * p + 2 * k;
                bottom.palette[at..at + 2].copy_from_slice(&c.to_le_bytes());
            }
        }
        for (k, c) in texts.colors.iter().enumerate() {
            let at = 0x200 + 32 * usize::from(TEXT_PALETTE) + 2 * k;
            bottom.palette[at..at + 2].copy_from_slice(&c.to_le_bytes());
        }
        bottom_art.place(&mut bottom.bg, &mut bottom.bg_ext);
        // La disposition 1 du chargement : les cartes de la ligne 0.
        bottom_art.place_maps(&mut bottom.bg, 0, 0);
        let mut top = TopMemory {
            bg: vec![0; 0x20000],
            bg_ext: vec![0; 0x8000],
            obj: vec![0; 0x20000],
            obj_ext: vec![0; 0x2000],
            palette: vec![0; 0x400],
            oam: Oam::default(),
        };
        for (k, c) in texts.colors.iter().enumerate() {
            let at = 0x200 + 32 * usize::from(TEXT_PALETTE) + 2 * k;
            top.palette[at..at + 2].copy_from_slice(&c.to_le_bytes());
        }
        art.place(&mut top.bg, &mut top.bg_ext);
        // `OamManagersClearAll` (`SystemScreenSetupDisplay`) : les trois attributs de chaque
        // case à `0x00C0` (y = 192, hors de l'écran) `[CRA][CONFIRMÉ EXP-067]`.
        for entry in &mut top.oam.entries {
            entry[..3].fill(0x00C0);
        }
        top.obj[..obj.tiles.len()].copy_from_slice(&obj.tiles);
        for (k, c) in obj.palette.iter().enumerate() {
            top.obj_ext[2 * k..2 * k + 2].copy_from_slice(&c.to_le_bytes());
        }
        let anims = cells::ANIMATED.map(|(sequence, _, _)| {
            let mut anim = CellAnimation::new(&obj.sequences[sequence]);
            anim.start(0x2000);
            anim
        });
        let mut cursor = CellAnimation::new(&obj.sequences[cells::CURSOR_SEQUENCES[0]]);
        cursor.start(0x1000);
        let pulse = std::array::from_fn(|k| obj.palette[cells::PULSE_FIRST + k]);
        let mut scene = Self {
            screen,
            top,
            bottom,
            bottom_art,
            obj_down,
            texts,
            obj,
            anims,
            cursor,
            cursor_line: 0,
            pulse,
            phase: 0,
            // `SystemScreenSetupDisplay` : noir (−16) dès la mise en place.
            brightness: -16,
            bottom_brightness: -16,
            help: 0,
            typed: 0,
        };
        scene.write_lines();
        // `OptionsMenuMain` : le schéma des touches, avant la boucle.
        scene.write_bottom_text();
        scene
    }

    /// Le bouton du jeu que porte le bouton `pad` de la manette dans la configuration
    /// `config` (`GameKeyButtons` : l'union des boutons du jeu des paires qui le citent).
    fn game_key(&self, config: usize, pad: u16) -> u16 {
        self.texts.key_configs[config.min(4)].game_keys(pad)
    }

    /// Ce que fait chaque bouton (A, B, X, Y, R, L) dans la configuration `config`.
    fn key_actions(&self, config: usize) -> [String; 6] {
        use bottom_text::PAD_KEYS;
        PAD_KEYS.map(|pad| {
            let game = self.game_key(config, pad);
            let action = PAD_KEYS.iter().position(|&key| game & key != 0);
            action
                .map_or(&self.texts.select, |a| &self.texts.actions[a])
                .clone()
        })
    }

    /// Les textes du bas de la ligne choisie : le schéma des touches (ligne 0,
    /// `OptionsDrawKeyConfigPreview`), la phrase du stylet (ligne 1,
    /// `OptionsDrawSettingPreview`), rien (ligne 2) ; toujours écrits d'un coup.
    fn write_bottom_text(&mut self) {
        use bottom_text::*;
        // Les cadres de la ligne et leurs textes, préparés d'abord : l'écriture tient ensuite la
        // mémoire du bas, et Rust interdit de lire `self` pendant ce temps.
        let mut boxes: Vec<TextBox> = Vec::new();
        match self.screen.line {
            0 => {
                let config = self.screen.values[0] as usize;
                for (at, text) in KEY_BOXES.into_iter().zip(self.key_actions(config)) {
                    boxes.push((at, KEY_SIZE, text));
                }
                boxes.push((MOVE_BOX, WIDE_SIZE, self.texts.moves.clone()));
                boxes.push((SELECT_BOX, WIDE_SIZE, self.texts.select.clone()));
            }
            1 => {
                let hand = &self.texts.hands[usize::from(self.screen.value != 0)];
                boxes.push((HAND_BOX, HAND_SIZE, hand.clone()));
            }
            _ => {}
        }
        // `TextSlotCloseAll` puis `TextClearPage` : les cases rangées d'abord, si bien que
        // l'effacement ne trouve rien ; les anciennes lettres restent dans la mémoire (sans
        // sprite pour les montrer), seules les cases ouvertes ensuite sont effacées et écrites
        // `[CRA][CONFIRMÉ EXP-067]`.
        let bottom = &mut self.bottom;
        let font = &self.texts.font;
        bottom.oam.begin(FIRST_OAM, 0x40);
        let mut tile = FIRST_TILE;
        for ((x, y), (w, h), text) in boxes {
            // Les sprites du cadre, de gauche à droite (au plus 64 de large pour 32 de haut, 32
            // sinon, puis 16, puis 8) ; ses tuiles à la suite, plus une.
            let mut slates = Vec::new();
            let (rows, widest) = (h / 8, if h > 16 { 64 } else { 32 });
            let mut left = 0;
            for width in [64, 32, 16, 8].into_iter().filter(|&w| w <= widest) {
                while w - left >= width {
                    let columns = width / 8;
                    slates.push(Slate {
                        x: left,
                        y: 0,
                        columns,
                        rows,
                        tile,
                    });
                    tile += (columns * rows) as usize * 32 / UNIT;
                    left += width;
                }
            }
            tile += 1;
            let canvas = Canvas {
                width: w,
                height: h,
                slates: &slates,
                ink: INK_CHOSEN,
                unit: UNIT,
            };
            canvas.print_typed(
                &mut bottom.obj,
                font,
                &text,
                Pitch::Proportional,
                usize::MAX,
            );
            for slate in &slates {
                bottom.oam.push_raw(obj_entry(x, y, slate, TEXT_PALETTE));
            }
        }
        bottom.oam.finish();
    }

    /// Le n° de l'aide : la question, sinon d'après la ligne et sa valeur.
    fn help_index(&self) -> usize {
        if self.screen.confirming {
            6
        } else {
            self.line_help()
        }
    }

    /// Le n° de l'aide de la ligne choisie, d'après sa valeur.
    fn line_help(&self) -> usize {
        let s = &self.screen;
        if s.line == 0 {
            0
        } else {
            (s.value + s.line * 2) as usize
        }
    }

    /// System au large, sous son HUD (13.6, maquette S1) : le décor du jeu répété sur toute la
    /// largeur ; en bas, l'écran de la DS, que Maj gauche tenue montre en grand.
    pub fn wide_shots(&self) -> crate::garage_scene::Shots {
        // Le seul fond BG3, sans les sprites.
        let decor = top_layers(&self.top, self.brightness, top_registers::DISPCNT & !0x1700);
        let wide = crate::shop_wide::repeated(&decor).into_flattened();
        ((wide, self.bottom_image()), [None, None])
    }

    /// Ce que le HUD au large montre de ce tour.
    pub fn hud_values(&self) -> crate::garage_hud::GarageHudValues {
        let (s, t) = (&self.screen, &self.texts);
        let values = s.values.map(|v| v.max(0) as usize);
        let help = &t.helps[self.line_help()];
        let help = if s.line == 0 {
            // décision : « (See Touch Screen.) » ne s'écrit pas, le schéma est juste à côté.
            help.lines().next().unwrap_or_default()
        } else {
            help
        };
        // « A Button: Save settings » : le bouton est dessiné, seul ce qu'il fait s'écrit.
        let mut answers = t.helps[6].lines().map(|l| {
            let what = l.split_once(':').map_or(l, |(_, what)| what);
            let mut letters = what.trim().chars();
            let first = letters.next().into_iter().flat_map(char::to_uppercase);
            first.chain(letters).collect()
        });
        let question = std::array::from_fn(|_| answers.next().unwrap_or_default());
        crate::garage_hud::GarageHudValues {
            system: Some(crate::garage_hud::SystemValues {
                line: s.line as usize,
                values,
                labels: (t.labels.each_ref()).map(|l| l.trim_start_matches("\u{8}CT").to_owned()),
                actions: self.key_actions(values[0]).map(|word| {
                    // (Le bouton du jeu Y : celui qui ne fait rien.)
                    let nothing = word == t.actions[3];
                    (word.trim().to_owned(), nothing)
                }),
                moves: t.moves.clone(),
                select: t.select.clone(),
                hand: t.hands[values[1].min(1)].clone(),
                help: if s.confirming {
                    help.to_owned()
                } else {
                    crate::text::typed_part(help, self.typed)
                },
                question: s.confirming.then_some(question),
            }),
            light: 1.0 - self.brightness.unsigned_abs() as f32 / 16.0,
            ..Default::default()
        }
    }

    /// `OptionsDrawMenuLines` : les trois étiquettes (la ligne choisie en couleur 8), et l'aide
    /// qui recommence à s'écrire.
    fn write_lines(&mut self) {
        let (width, height) = text::LABEL_SIZE;
        for line in 0..3 {
            let slates = text::label_slates(line);
            let canvas = Canvas {
                width,
                height,
                slates: &slates,
                ink: if line as i32 == self.screen.line {
                    INK_CHOSEN
                } else {
                    INK_OTHER
                },
                unit: UNIT,
            };
            canvas.print(
                &mut self.top.obj,
                &self.texts.font,
                &self.texts.labels[line],
                Pitch::Proportional,
            );
            let (x, y) = text::LABEL_BOXES[line];
            for (k, slate) in slates.iter().enumerate() {
                self.top.oam.entries[text::LABEL_FIRST_OAM + 3 * line + k] =
                    obj_entry(x, y, slate, TEXT_PALETTE);
            }
        }
        let (x, y) = text::HELP_BOX;
        for (k, slate) in text::HELP_SLATES.iter().enumerate() {
            self.top.oam.entries[text::HELP_FIRST_OAM + k] = obj_entry(x, y, slate, TEXT_PALETTE);
        }
        self.help = self.help_index();
        self.typed = 0;
    }

    /// Ce que le dessin d'un tour écrit : l'aide avance de deux lettres (`TextLowerUpdate`).
    fn type_help(&mut self) {
        self.typed += TYPED_PER_TOUR;
        let (width, height) = text::HELP_SIZE;
        let canvas = Canvas {
            width,
            height,
            slates: &text::HELP_SLATES,
            ink: INK_CHOSEN,
            unit: UNIT,
        };
        canvas.print_typed(
            &mut self.top.obj,
            &self.texts.font,
            &self.texts.helps[self.help],
            Pitch::Proportional,
            self.typed,
        );
    }

    /// L'aide qui s'écrit : son n° et ses lettres déjà écrites.
    pub fn help(&self) -> (usize, usize) {
        (self.help, self.typed)
    }

    /// Un tour entier : la logique (avec la manette `pad`, lue à la fin du tour d'avant), puis
    /// le dessin ; `frames` : les images de ce tour (`FramesSinceLastTick`).
    pub fn tour(&mut self, pad: &mut Pad, frames: i32) -> Tour {
        let before = self.screen.fades;
        let tour = self.screen.tour(pad);
        let after = self.screen.fades;
        // `ScreenFadeStep` écrit le registre avec le niveau d'avant son pas, et 0 au tour qui
        // finit une entrée `[CRA][code lu ; CONFIRMÉ EXP-067]`. Le fondu 1 mène l'écran du
        // haut, le 0 celui du bas.
        let register = |k: usize| {
            if before[k].active && !after[k].active && !after[k].out {
                0
            } else {
                before[k].brightness()
            }
        };
        self.brightness = register(1);
        self.bottom_brightness = register(0);
        self.draw(&tour, frames);
        tour
    }

    /// La luminosité de l'écran du haut (−16 à +16), celle du registre.
    pub fn brightness(&self) -> i32 {
        self.brightness
    }

    /// La luminosité de l'écran du bas (−16 à +16), celle du registre.
    pub fn bottom_brightness(&self) -> i32 {
        self.bottom_brightness
    }

    /// L'écran du bas en RGBA (256 × 192).
    pub fn bottom_image(&self) -> Vec<u8> {
        bottom_image(&self.bottom, self.bottom_brightness)
    }

    /// Le premier dessin, avant la boucle.
    pub fn first_draw(&mut self) {
        self.draw_frame();
    }

    /// Ce qui suit le tour `tour` de la logique, qui a duré `frames` images
    /// (`FramesSinceLastTick`) : la couleur qui pulse, puis le dessin du tour.
    fn draw(&mut self, tour: &Tour, frames: i32) {
        if tour.redraw {
            self.write_lines();
        }
        // Les fonds du bas (`SystemScreenBgSetMode`) : refaits à chaque changement de ligne, et
        // sur la ligne 2 à chaque changement de valeur (la vignette de la caméra) ou R.
        let line = self.screen.line;
        // Les textes du bas : refaits à chaque changement de ligne ou de valeur, et à R.
        if tour.redraw && !self.screen.confirming && !tour.done {
            self.write_bottom_text();
        }
        if line != self.cursor_line || (tour.redraw && line == 2) {
            self.bottom_art
                .place_maps(&mut self.bottom.bg, line, self.screen.values[2]);
            self.bottom.dispcnt = system_bottom::DISPCNT[usize::from(line != 0)];
        }
        // Le curseur change de séquence à chaque changement de ligne (`TextCurSetCursorAnimSeq`).
        if self.screen.line != self.cursor_line {
            let sequence = cells::CURSOR_SEQUENCES[usize::from(self.screen.line != 0)];
            self.cursor = CellAnimation::new(&self.obj.sequences[sequence]);
            self.cursor.start(0x1000);
            self.cursor_line = self.screen.line;
        }
        self.pulse_tick(frames);
        self.draw_frame();
    }

    /// `PalColorPulseTick` : la phase avance de 4 par image (0 à 199 en boucle) ; la couleur
    /// `0x1F` passe entre `0x1D` et `0x1E` selon |phase − 100| (`PalColorPulseApply`, canal par
    /// canal, en 8.8).
    fn pulse_tick(&mut self, frames: i32) {
        self.phase += frames * 4;
        if self.phase > 199 {
            self.phase = 0;
        }
        let rate = (self.phase - 100).abs();
        self.pulse[3] = pulse_color(self.pulse[1], self.pulse[2], rate);
        for (k, c) in self.pulse.iter().enumerate() {
            let at = 2 * (cells::PULSE_FIRST + k);
            self.top.obj_ext[at..at + 2].copy_from_slice(&c.to_le_bytes());
        }
    }

    /// `OptionsMenuDrawFrame` : l'aide avance, le curseur et les cellules sont posés, puis les
    /// animations avancent (après l'envoi de l'OAM).
    fn draw_frame(&mut self) {
        self.type_help();
        // Le curseur (`TextSysCursorDrawToOamManager`), à sa place (`OptionsMenuPlaceCursor`).
        let (x, y) = self.cursor_place();
        let oam = &mut self.top.oam;
        oam.begin(CURSOR_OAM, 1);
        if let Some(cell) = self
            .obj
            .cells
            .cells
            .get(usize::from(self.cursor.placement.cell))
        {
            oam.draw_cell(cell, x, y);
        }
        oam.finish();
        // Les cellules (`OptionsMenuDrawCells`).
        let s = &self.screen;
        let v = s.values;
        let mut list: Vec<(usize, i32, i32)> = vec![
            cells::ICON,
            cells::TITLE,
            (cells::ROW.0, cells::ROW.1, ROW_Y[s.line as usize]),
            (v[0] as usize, 0x74 + 0x1C * v[0], ROW_Y[0]),
            (8 + v[1] as usize, 0x84 + 0x50 * (1 - v[1]), ROW_Y[1]),
            (7 - v[2] as usize, 0x84 + 0x50 * v[2], ROW_Y[2]),
        ];
        for (anim, (_, x, y)) in self.anims.iter().zip(cells::ANIMATED) {
            list.push((usize::from(anim.placement.cell), x, y));
        }
        oam.begin(CELLS_OAM.0, CELLS_OAM.1);
        for (cell, x, y) in list {
            if let Some(cell) = self.obj.cells.cells.get(cell) {
                oam.draw_cell(cell, x, y);
            }
        }
        oam.finish();
        // Les cellules du bas (gestionnaire `+0xA4` : cases 0 à 19 du moteur A).
        let v = self.screen.values;
        let mut list: Vec<(usize, i32, i32)> = Vec::new();
        match self.screen.line {
            0 => list.push((4 + v[0] as usize, 0x38, 0x0C)),
            2 => {
                list.push(((2 * v[2]) as usize, 0x40, 0x20));
                list.push(((3 - 2 * v[2]) as usize, 0xD0, 0x20));
            }
            _ => {}
        }
        let oam = &mut self.bottom.oam;
        oam.begin(0, 0x14);
        for (cell, x, y) in list {
            if let Some(cell) = self.obj_down.cells.cells.get(cell) {
                oam.draw_cell(cell, x, y);
            }
        }
        oam.finish();
        self.cursor.tick();
        for anim in &mut self.anims {
            anim.tick();
        }
    }

    /// L'écran du haut du dernier tour en RGBA (256 × 192), comme les captures de BizHawk.
    pub fn top_image(&self) -> Vec<u8> {
        top_image(&self.top, self.brightness)
    }

    /// La place du curseur (`OptionsMenuPlaceCursor`).
    fn cursor_place(&self) -> (i32, i32) {
        let s = &self.screen;
        let y = if s.line == 2 {
            0x77
        } else {
            (s.line * 3 + 7) * 8 - i32::from(s.line != 0)
        };
        let x = match s.line {
            0 => s.value * 0x1C + 0x74,
            1 => (1 - s.value) * 0x50 + 0x84,
            _ => s.value * 0x50 + 0x84,
        };
        (x, y)
    }
}

/// Les deux vignettes de la caméra au large (13.6) : *NORMAL*, *REAR*, 336 × 288 pixels.
///
/// décision : le jeu en range deux photos de 112 × 96 pixels (son écran de combat réduit de moitié,
/// une version de travail de `stage001`). Agrandies, elles sont floues : la même arène est refilmée
/// par notre 3D, les deux caméras calées sur ses photos (place et champ cherchés par calcul), le
/// même morceau de ciel derrière.
pub(crate) fn camera_views(
    rom: &hadron_rom::Rom,
) -> anyhow::Result<[crate::hud_wide::HudSheet; 2]> {
    const STAGE: &str = "stage001";
    /// L'œil (hauteur, recul), la hauteur du point visé au milieu de l'arène (au dixième), et les
    /// pixels de l'écran du combat sous un pixel de la photo.
    const CAMERAS: [([f32; 3], f64); 2] = [
        ([16.805, 20.374, -0.599], 1.754),
        ([3.950, 20.454, 1.397], 1.571),
    ];
    /// Le ciel : sa colonne de gauche, et ses pixels sous un pixel de la photo.
    const SKY: (f32, f32) = (152.0, 2.0);
    /// Peinte deux fois trop fine (six fois la photo), en 3 × 3 morceaux, puis réduite de moitié :
    /// les bords sont lissés.
    const FINE: usize = 6;
    const SIZE: (usize, usize) = (112 * FINE, 96 * FINE);
    const TILE: (usize, usize) = (SIZE.0 / 3, SIZE.1 / 3);

    let look = crate::part_view::TableLook::load(rom, STAGE)?;
    let name = hadron_assets::load_stage_background(rom, STAGE)?.name;
    let file = |f: &str| hadron_assets::plain_file(rom, &format!("stage/{name}.lz/{f}"));
    let sky = hadron_formats::render_screen(
        &hadron_formats::read_screen(&file("scr.NSCR")?)?,
        &hadron_formats::read_tiles(&file("char.NCGR")?)?,
        &hadron_formats::read_palette(&file("plt.NCLR")?)?,
    )?;
    // La couleur du ciel entre ses quatre pixels voisins.
    let sky_at = |x: usize, y: usize| -> [f32; 3] {
        let (w, h) = (sky.width as usize, sky.height as usize);
        let sx = SKY.0 + (x as f32 + 0.5) / FINE as f32 * SKY.1 - 0.5;
        let sy = ((y as f32 + 0.5) / FINE as f32 * SKY.1 - 0.5).max(0.0);
        let (fx, fy) = (sx.fract(), sy.fract());
        let pixel = |dx: usize, dy: usize| {
            let (px, py) = ((sx as usize + dx) % w, (sy as usize + dy).min(h - 1));
            sky.pixels[py * w + px].map(f32::from)
        };
        let [a, b, c, d] = [pixel(0, 0), pixel(1, 0), pixel(0, 1), pixel(1, 1)];
        std::array::from_fn(|i| {
            (a[i] * (1.0 - fx) + b[i] * fx) * (1.0 - fy) + (c[i] * (1.0 - fx) + d[i] * fx) * fy
        })
    };
    let raw = |v: f32| (v * 4096.0) as i32;
    let lens = crate::view::COMBAT_LENS;
    let mut renderer = hadron_raster::render::Renderer::new();
    let mut view = hadron_sim::part_view::PartView::default();
    view.table.flags = 4;
    Ok(CAMERAS.map(|([up, back, aim], seen)| {
        view.camera.eye = [0, raw(up), raw(back)];
        view.camera.target = [0, raw(aim), 0];
        view.camera.lens = [
            lens.fov_sin.raw(),
            lens.fov_cos.raw(),
            raw(0.25),
            lens.far.raw(),
        ];
        let list = look.draw_list(&view);
        let mut rgba = vec![0; 4 * SIZE.0 * SIZE.1];
        for tile in 0..9 {
            let (left, top) = (tile % 3 * TILE.0, tile / 3 * TILE.1);
            // Le morceau au milieu de l'écran de 256 × 192.
            let shift = |size: usize, from: usize, tile: usize| {
                (size / 2) as f64 - from as f64 - (tile / 2) as f64
            };
            let part = list.reframed(
                FINE as f64 / seen,
                (shift(SIZE.0, left, TILE.0), shift(SIZE.1, top, TILE.1)),
            );
            let image = crate::software::render_list(&mut renderer, look.video_memory(), &part);
            let image = image.to_rgba8();
            for k in 0..TILE.0 * TILE.1 {
                let (x, y) = (k % TILE.0, k / TILE.0);
                let from = ((96 - TILE.1 / 2 + y) * 256 + 128 - TILE.0 / 2 + x) * 4;
                let a = f32::from(image[from + 3]) / 255.0;
                let back = sky_at(left + x, top + y);
                let to = 4 * ((top + y) * SIZE.0 + left + x);
                for c in 0..3 {
                    let over = f32::from(image[from + c]);
                    rgba[to + c] = (over * a + back[c] * (1.0 - a)).round() as u8;
                }
                rgba[to + 3] = 255;
            }
        }
        crate::hud_wide::HudSheet {
            rgba,
            width: SIZE.0,
            height: SIZE.1,
        }
        .reduced((SIZE.0 as f32 / 2.0, SIZE.1 as f32 / 2.0))
    }))
}

/// L'écran du haut en RGBA (256 × 192), comme les captures de BizHawk, avec la luminosité
/// `brightness` (−16 à +16 : celle du fondu de l'écran du haut).
pub fn top_image(top: &TopMemory, brightness: i32) -> Vec<u8> {
    top_layers(top, brightness, top_registers::DISPCNT)
}

/// Le même, avec les seuls calques que `dispcnt` allume.
fn top_layers(top: &TopMemory, brightness: i32, dispcnt: u32) -> Vec<u8> {
    use hadron_raster::engine2d::{Engine, Memory, Registers, Unit};
    let oam = top.oam.to_bytes();
    let registers = Registers {
        dispcnt,
        bgcnt: top_registers::BG_CONTROL,
        winin: top_registers::WININ,
        winout: top_registers::WINOUT,
        bldcnt: top_registers::BLDCNT,
        bldalpha: top_registers::BLDALPHA,
        master_bright: master_bright(brightness),
        ..Registers::default()
    };
    Engine {
        unit: Unit::B,
        enabled: true,
        registers,
        memory: Memory {
            palette: &top.palette,
            oam: &oam,
            bg_vram: &top.bg,
            obj_vram: &top.obj,
            bg_ext_palettes: &top.bg_ext,
            obj_ext_palettes: &top.obj_ext,
        },
        layer3d: None,
    }
    .draw()
    .to_rgba8()
}

/// L'écran du bas en RGBA (256 × 192), comme les captures de BizHawk, avec la luminosité
/// `brightness` (−16 à +16 : celle du fondu de l'écran du bas).
pub fn bottom_image(bottom: &BottomMemory, brightness: i32) -> Vec<u8> {
    use hadron_raster::engine2d::{Engine, Memory, Registers, Unit};
    let oam = bottom.oam.to_bytes();
    // Nos palettes étendues ne gardent que les emplacements 2 et 3 : le moteur attend les 4.
    let mut bg_ext = vec![0; 0x8000];
    bg_ext[0x4000..].copy_from_slice(&bottom.bg_ext);
    let registers = Registers {
        dispcnt: bottom.dispcnt,
        bgcnt: bottom_registers::BG_CONTROL,
        bldcnt: bottom_registers::BLDCNT,
        bldalpha: bottom_registers::BLDALPHA,
        master_bright: master_bright(brightness),
        ..Registers::default()
    };
    Engine {
        unit: Unit::A,
        enabled: true,
        registers,
        memory: Memory {
            palette: &bottom.palette,
            oam: &oam,
            bg_vram: &bottom.bg,
            obj_vram: &bottom.obj,
            bg_ext_palettes: &bg_ext,
            obj_ext_palettes: &[],
        },
        layer3d: None,
    }
    .draw()
    .to_rgba8()
}
