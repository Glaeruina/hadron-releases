//! L'écran *Mission Battle* de Notes dans le client (M6-c0, lot d) : le dessin des deux écrans
//! autour de la logique `hadron_sim::mission_check` `[CRA][code lu ; CONFIRMÉ EXP-074 :
//! notes_missions]`.
//!
//! Image : deux tableaux d'affichage. En haut (moteur B), la liste des groupes ou la grille des
//! pastilles, dans un cadre qui s'ouvre en grandissant ; en bas (moteur A), la fiche de ce que le
//! curseur désigne.

use hadron_assets::mission_check::{MissionCard, MissionCheckArt, vram};
use hadron_formats::Font;
use hadron_raster::engine2d::{Affine, Registers, Unit};
use hadron_sim::adventure::Pad;
use hadron_sim::mission_check::{COLUMNS, Kept, Mark, MissionCheck, VISIBLE};

use crate::cell_anim::CellAnimation;
use crate::garage_scene::EngineMemory;
use crate::hud2d::{Oam, affine_matrices};
use crate::text::Pitch;
use crate::text_layer::{TextBox, TextLayer};

/// Les registres des deux moteurs (`0x02124C18`, `0x02124D20`) : mode 1, BG1 le décor (256
/// couleurs), BG3 le cadre (affine, montré par son zoom) mélangé à moitié sur le reste.
mod registers {
    pub const DISPCNT: u32 = 0x0021_1211;
    pub const BGCNT: [u16; 4] = [0x0003, 0x0086, 0x0000, 0x4115];
    pub const BLD: (u16, u16) = (0x0248, 0x0808);
}

/// Les cellules : les cases 0 à 0x40 de l'OAM ; le texte (`TextSysCreateBitmapMode(…, 0x42,
/// 0x3E, 0x10000, 0xD, …)`), les suivantes, ses tuiles dès `0x10000`, la palette 13.
const CELLS_OAM: (usize, usize) = (0, 0x41);
const TEXT_OAM: (usize, usize) = (0x42, 0x3E);
const TEXT_TILE: usize = 0x200;
const TEXT_PALETTE: u16 = 13;
const INK: u8 = 8;

/// La couleur qui pulse dans la liste des groupes (`PalColorPulseTick(…, 0x18, 0x1E, …)`) : les
/// couleurs 12 à 15 des sprites.
const PULSE_AT: usize = 0x18;

/// La grille des pastilles : ses colonnes, ses rangées en haut et en bas.
const GRID_X: [i32; COLUMNS as usize] = [0x30, 0x47, 0x5E, 0x75, 0x8C, 0xA3, 0xBA, 0xD1];
const GRID_Y_LIST: [i32; 4] = [0x63, 0x75, 0x87, 0x99];
const GRID_Y_SHEET: [i32; 4] = [0x43, 0x55, 0x67, 0x79];
/// Les quatre lignes de la liste des groupes.
const ROW_Y: [i32; VISIBLE as usize] = [0x3F, 0x57, 0x6F, 0x87];

/// Les noms et les descriptions des groupes (messages de `msg_system`).
const GROUP_NAMES: [usize; 5] = [0xDE, 0xDD, 0xDC, 0xDF, 0xDB];
const GROUP_TEXTS: [usize; 5] = [0x10F, 0x10A, 0x109, 0x112, 0x10C];
/// Les lignes de la fiche : corps, gun, bombe, pod, jambes, arène (message, hauteur).
const PART_LINES: [(usize, i32); 6] = [
    (0xE7, 0x15),
    (0xE2, 0x25),
    (0xE0, 0x35),
    (0xE6, 0x45),
    (0xE3, 0x55),
    (0xE8, 0x65),
];
/// « seconds » après la limite de temps ; la fiche d'une mission jamais tentée.
const SECONDS: usize = 0xE9;
const UNKNOWN: usize = 0x10D;

const fn area(x: i32, y: i32, width: u32, height: u32) -> TextBox {
    TextBox {
        x,
        y,
        width,
        height,
    }
}

/// Ce que l'écran lit dans la ROM.
pub struct MissionCheckArtSet {
    pub art: MissionCheckArt,
    pub font: Font,
    pub font_colors: Vec<u8>,
    /// Les messages de `msg_system`, développés.
    pub system: Vec<String>,
}

impl MissionCheckArtSet {
    pub fn load(rom: &hadron_rom::Rom) -> anyhow::Result<Self> {
        let crate::stairs_scene::CommonTexts {
            font,
            font_colors,
            system,
        } = crate::stairs_scene::CommonTexts::load(rom)?;
        Ok(Self {
            art: hadron_assets::mission_check::load_mission_check_art(rom)?,
            font,
            font_colors,
            system,
        })
    }
}

/// Un des deux écrans : sa mémoire, son texte.
struct Side {
    memory: EngineMemory,
    text: TextLayer,
}

impl Side {
    fn new(set: &MissionCheckArtSet, back: &(Vec<u8>, Vec<u8>), frame: &[u8]) -> Self {
        let art = &set.art;
        let mut memory = EngineMemory::new(0x20000);
        put(&mut memory.bg, vram::BACK_TILES, &back.0);
        put(&mut memory.bg, 0, &back.1);
        put(&mut memory.bg, vram::FRAME_TILES, &art.frame_tiles);
        put(&mut memory.bg, vram::FRAME_MAP, frame);
        put(&mut memory.palette, 0, &art.bg_palette);
        put(&mut memory.palette, 0x200, &art.obj_palette);
        put(&mut memory.obj, 0, &art.obj_tiles);
        let at = 0x200 + 32 * usize::from(TEXT_PALETTE);
        let n = set.font_colors.len().min(0x400 - at);
        put(&mut memory.palette, at, &set.font_colors[..n]);
        Self {
            memory,
            text: TextLayer::new(TEXT_OAM.0, TEXT_OAM.1, TEXT_TILE, TEXT_PALETTE),
        }
    }

    fn close_text(&mut self) {
        while self.text.close_last() {}
    }

    /// `TextSetBox`, `TextSlotOpenNext`, `TextSetColor(8)`, `TextPrintExpanded`. Les icônes en
    /// ligne des noms ne se voient pas : cet écran ne leur réserve aucune tuile
    /// (`TextSysCreateBitmapMode`, 0 lettre) `[CRA][code lu ; CONFIRMÉ EXP-074 : icons_missions,
    /// « Chick » et « Dead Line » sans icône]`.
    fn write(&mut self, font: &Font, at: TextBox, body: &str) {
        self.text.set_box(at);
        self.text.open_next(&mut self.memory.obj);
        if let Some(canvas) = self.text.current(INK) {
            canvas.print(&mut self.memory.obj, font, body, Pitch::Proportional);
        }
    }

    fn image(&self, unit: Unit, shown: &(u32, [Affine; 2]), brightness: i32) -> Vec<u8> {
        self.memory.image_with(
            unit,
            Registers {
                dispcnt: shown.0,
                bgcnt: registers::BGCNT,
                affine: shown.1,
                bldcnt: registers::BLD.0,
                bldalpha: registers::BLD.1,
                ..Registers::default()
            },
            brightness,
            None,
        )
    }
}

/// L'écran des missions.
pub struct MissionCheckScene {
    pub screen: MissionCheck,
    /// Le carnet de la partie.
    cards: Vec<Vec<MissionCard>>,
    list: Side,
    sheet: Side,
    /// Les sept animations du jeu de cellules, parties ensemble.
    anims: Vec<CellAnimation>,
    /// La couleur qui pulse : ses quatre couleurs, sa phase, ce qu'elle écrit au VBlank suivant.
    pulse: [u16; 4],
    phase: i32,
    /// Au large (13.6) : le cadre de métal élargi, peint une fois.
    wide: std::cell::OnceCell<Vec<[u8; 4]>>,
}

impl MissionCheckScene {
    pub fn new(set: &MissionCheckArtSet, cards: Vec<Vec<MissionCard>>, kept: Option<Kept>) -> Self {
        let art = &set.art;
        let marks = cards
            .iter()
            .map(|g| {
                g.iter()
                    .map(|m| Mark {
                        playable: m.state & 2 != 0 && m.owned,
                    })
                    .collect()
            })
            .collect();
        let frame = if kept.is_some() {
            &art.grid_frame
        } else {
            &art.groups_frame
        };
        let pulse: [u16; 4] = std::array::from_fn(|k| {
            let at = PULSE_AT + 2 * k;
            art.obj_palette
                .get(at..at + 2)
                .map_or(0, |b| u16::from_le_bytes([b[0], b[1]]))
        });
        let mut scene = Self {
            screen: MissionCheck::new(marks, kept),
            list: Side::new(set, &art.list_back, frame),
            sheet: Side::new(set, &art.sheet_back, &art.sheet_frame),
            cards,
            anims: art
                .sequences
                .iter()
                .map(|s| {
                    let mut a = CellAnimation::new(s);
                    a.start(0x1000);
                    a
                })
                .collect(),
            pulse,
            phase: 0,
            wide: Default::default(),
        };
        // Les deux boutons ont déjà compté les images du chargement `[CRA][mesuré :
        // notes_missions]`.
        for n in [3, 4] {
            scene.anims[n].step(LOADED << 12);
        }
        scene
    }

    /// Un tour de `frames` images ; vrai quand l'écran est fini ([`MissionCheck::chosen`] :
    /// une mission à jouer).
    pub fn tour(&mut self, set: &MissionCheckArtSet, pad: &mut Pad, frames: i32) -> bool {
        let (state, grid) = (self.screen.state, self.screen.grid_frame);
        if self.screen.tour(pad, frames) {
            return true;
        }
        // Les textes fermés avec leur écran (`TextSlotCloseAll`).
        match (state, self.screen.state) {
            (2, 3) | (5, 6) => {
                self.list.close_text();
                self.sheet.close_text();
            }
            (5, 7) => self.list.close_text(),
            _ => {}
        }
        if grid != self.screen.grid_frame {
            let map = if self.screen.grid_frame {
                &set.art.grid_frame
            } else {
                &set.art.groups_frame
            };
            put(&mut self.list.memory.bg, vram::FRAME_MAP, map);
        }
        self.draw_sheet(set);
        self.draw_list(set, frames);
        false
    }

    fn group(&self) -> &[MissionCard] {
        self.cards
            .get(usize::from(self.screen.group))
            .map_or(&[], Vec::as_slice)
    }

    /// Les pastilles du groupe (`0x0212649C`, `0x02127134`) : réussie, tentée, jamais tentée.
    fn draw_marks(&self, set: &MissionCheckArtSet, oam: &mut Oam, rows: &[i32; 4]) {
        for (n, m) in self.group().iter().enumerate().take(32) {
            let first = match m.state {
                s if s & 2 != 0 => 0x50,
                s if s & 1 != 0 => 0x30,
                _ => 0x10,
            };
            cell(set, oam, first + n, (GRID_X[n % 8], rows[n / 8]));
        }
    }

    /// `0x02126EA4` : l'écran du bas (moteur A).
    fn draw_sheet(&mut self, set: &MissionCheckArtSet) {
        let mut oam = Oam::default();
        oam.begin(CELLS_OAM.0, CELLS_OAM.1);
        match self.screen.state {
            2 => {
                if std::mem::take(&mut self.screen.sheet_dirty) {
                    let g = usize::from(self.screen.group);
                    self.sheet.close_text();
                    let name = message(set, GROUP_NAMES[g]);
                    self.sheet
                        .write(&set.font, area(0x2C, 0x11, 0xFF, 0x20), name);
                    let body = message(set, GROUP_TEXTS[g]);
                    self.sheet
                        .write(&set.font, area(0x20, 0x7F, 0xFF, 0x30), body);
                }
                self.draw_marks(set, &mut oam, &GRID_Y_SHEET);
                cell(set, &mut oam, 8, (0x97, 99));
                cell(set, &mut oam, 7, (0x47, 99));
            }
            5 | 6 if std::mem::take(&mut self.screen.sheet_dirty) => {
                let card = self.group().get(usize::from(self.screen.rank)).cloned();
                if let Some(card) = card {
                    self.write_card(set, &card);
                }
            }
            _ => {}
        }
        oam.finish();
        self.sheet.text.build_oam(&mut oam);
        self.sheet.memory.oam = oam;
    }

    /// `0x02126C30` : la fiche d'une mission.
    fn write_card(&mut self, set: &MissionCheckArtSet, card: &MissionCard) {
        let side = &mut self.sheet;
        side.close_text();
        if card.state == 0 {
            side.write(&set.font, area(0x12, 5, 0xFA, 0xB4), message(set, UNKNOWN));
            return;
        }
        if card.seconds > 0 {
            let body = format!("{}{}", card.seconds, message(set, SECONDS));
            side.write(&set.font, area(0x12, 5, 0x80, 0x10), &body);
        }
        for ((label, y), part) in PART_LINES.into_iter().zip(&card.parts) {
            let Some(part) = part else { continue };
            side.write(&set.font, area(0x12, y, 0x80, 0x10), message(set, label));
            side.write(&set.font, area(0x56, y, 0x80, 0x10), &format!(":{part}"));
        }
        side.write(&set.font, area(0x12, 0x75, 0x100, 0x40), &card.goal);
    }

    /// `0x021279AC` : l'écran du haut (moteur B).
    fn draw_list(&mut self, set: &MissionCheckArtSet, frames: i32) {
        let s = &self.screen;
        let mut oam = Oam::default();
        oam.begin(CELLS_OAM.0, CELLS_OAM.1);
        let drawn = s.state < 7;
        if drawn {
            cell(set, &mut oam, 0xF, (0x80, 0x1E));
        }
        // Le curseur de la grille passe avant les boutons.
        if s.state == 5 && !self.group().is_empty() {
            let at = (
                GRID_X[usize::from(s.at.column)],
                GRID_Y_LIST[usize::from(s.at.line)],
            );
            self.anim(set, &mut oam, 6, at, 0x1000);
        }
        if drawn {
            self.anim(set, &mut oam, 3, (0x9E, 0xB6), frames << 12);
            self.anim(set, &mut oam, 4, (0xD8, 0xB6), frames << 12);
        }
        let s = &self.screen;
        match s.state {
            2 => {
                let (row, top, arrows) = (s.at.row, s.at.top, s.arrows);
                self.anim(set, &mut oam, 0, (0x80, ROW_Y[usize::from(row)]), 0x1000);
                self.pulse_tick(frames);
                if std::mem::take(&mut self.screen.list_dirty) {
                    self.list.close_text();
                    for k in 0..usize::from(VISIBLE) {
                        let name = message(set, GROUP_NAMES[usize::from(top) + k]);
                        self.list
                            .write(&set.font, area(0x3B, ROW_Y[k], 0xE1, 0x10), name);
                    }
                }
                for (n, y, shown) in [(1, 0x2F, arrows.0), (2, 0xAA, arrows.1)] {
                    if shown {
                        self.draw_anim(set, &mut oam, n, (0x80, y));
                    }
                    self.anims[n].step(frames << 12);
                }
                for (k, &y) in ROW_Y.iter().enumerate() {
                    cell(set, &mut oam, 10 + k, (0x80, y));
                }
                // Le curseur de la barre de défilement : 0,8 de haut, 25,2 pixels par ligne.
                if let Some(c) = set.art.cells.cells.get(0xE) {
                    let y = (44.0 + (0.8 + 25.2 * f32::from(top))) as i32;
                    let (inverse, direct) = affine_matrices(0, 0x1000, THUMB_SCALE);
                    let group = oam.add_group(inverse);
                    oam.draw_cell_matrix_normal_size(c, 0xE0, y, direct, group);
                }
            }
            5 => {
                cell(set, &mut oam, 7, (0x47, 0x8B));
                if std::mem::take(&mut self.screen.list_dirty) {
                    let g = usize::from(self.screen.group);
                    self.list.close_text();
                    self.list.write(
                        &set.font,
                        area(0x2C, 0x31, 0xE1, 0x10),
                        message(set, GROUP_NAMES[g]),
                    );
                    let number = number(set, self.screen.rank);
                    self.list
                        .write(&set.font, area(0xB3, 0x31, 0x40, 0x10), &number);
                }
                self.draw_marks(set, &mut oam, &GRID_Y_LIST);
                cell(set, &mut oam, 8, (0x97, 0x8B));
            }
            _ => {}
        }
        oam.finish();
        self.list.text.build_oam(&mut oam);
        self.list.memory.oam = oam;
    }

    fn draw_anim(&self, set: &MissionCheckArtSet, oam: &mut Oam, n: usize, (x, y): (i32, i32)) {
        let p = &self.anims[n].placement;
        let at = (x + i32::from(p.x), y + i32::from(p.y));
        cell(set, oam, usize::from(p.cell), at);
    }

    /// `CellSetDrawAnimAt`, puis `AnimCellStep`.
    fn anim(
        &mut self,
        set: &MissionCheckArtSet,
        oam: &mut Oam,
        n: usize,
        at: (i32, i32),
        step: i32,
    ) {
        self.draw_anim(set, oam, n, at);
        self.anims[n].step(step);
    }

    /// `PalColorPulseTick`, comme les boutiques : la phase est un mot de 32 bits dont la moitié
    /// haute est la première couleur.
    fn pulse_tick(&mut self, frames: i32) {
        let mut word = (self.phase & 0xFFFF) | i32::from(self.pulse[0]) << 16;
        word += frames * 4;
        if word > 199 {
            word = 0;
        }
        self.phase = word & 0xFFFF;
        self.pulse[0] = (word >> 16) as u16;
        let rate = (word - 100).abs();
        self.pulse[3] = crate::system_scene::pulse_color(self.pulse[1], self.pulse[2], rate);
        for (k, c) in self.pulse.iter().enumerate() {
            let at = 0x200 + PULSE_AT + 2 * k;
            put(&mut self.list.memory.palette, at, &c.to_le_bytes());
        }
    }

    /// Le décor au large : le cadre de métal du jeu, la moitié haute de l'écran du haut et la moitié
    /// basse de celui du bas, coupées en deux et écartées (une colonne unie du milieu répétée).
    fn wide_decor(&self) -> Vec<[u8; 4]> {
        const WIDTH: usize = crate::screen::WIDE_WIDTH as usize;
        /// Ce qui est gardé de chaque bord : les coins de métal y sont entiers.
        const EDGE: usize = 110;
        // Le seul calque BG1.
        let shown = (registers::DISPCNT & !0x1D00, Default::default());
        let top = self.list.image(Unit::B, &shown, 0);
        let bottom = self.sheet.image(Unit::A, &shown, 0);
        let halves = [top.as_chunks::<4>().0, bottom.as_chunks::<4>().0];
        (0..WIDTH * 192)
            .map(|k| {
                let (x, y) = (k % WIDTH, k / WIDTH);
                let from = match x {
                    _ if x < EDGE => x,
                    _ if x >= WIDTH - EDGE => x + 256 - WIDTH,
                    _ => EDGE,
                };
                halves[y / 96][y * 256 + from]
            })
            .collect()
    }

    /// *Mission Battle* au large, sous son HUD (13.6, maquette M1) ; en bas, l'écran de la DS.
    pub fn wide_shots(&self) -> crate::garage_scene::Shots {
        let mut out = self.wide.get_or_init(|| self.wide_decor()).clone();
        crate::shop_wide::brighten(&mut out, i32::from(self.screen.bright[0]));
        ((out.into_flattened(), self.images().1), [None, None])
    }

    /// Ce que le HUD au large montre de ce tour.
    pub fn hud_values(&self, set: &MissionCheckArtSet) -> crate::garage_hud::GarageHudValues {
        let s = &self.screen;
        // La grille a la main dès que le groupe s'ouvre, jusqu'à ce qu'il se ferme.
        let open = matches!(s.state, 3..=5) || s.chosen;
        let mark = |m: &MissionCard| match m.state {
            s if s & 2 != 0 => 2,
            s if s & 1 != 0 => 1,
            _ => 0,
        };
        let group = usize::from(s.group);
        let cards = self.group();
        let card = cards.get(usize::from(s.rank)).filter(|_| open);
        let mut rules = Vec::new();
        if let Some(card) = card.filter(|c| c.state != 0) {
            if card.seconds > 0 {
                let time = format!("{}{}", card.seconds, message(set, SECONDS));
                rules.push((String::new(), time));
            }
            for ((label, _), part) in PART_LINES.into_iter().zip(&card.parts) {
                if let Some(part) = part {
                    rules.push((message(set, label).to_owned(), part.clone()));
                }
            }
        }
        let text = match card {
            None => message(set, GROUP_TEXTS[group]).to_owned(),
            Some(card) if card.state == 0 => String::new(),
            // décision : l'objectif en entier (la DS le coupe à 69 lettres : 25 missions sur 80 en
            // anglais, 63 en français) ; ses écrans gardent la coupure.
            Some(card) => card.whole_goal.clone(),
        };
        crate::garage_hud::GarageHudValues {
            missions: Some(crate::garage_hud::MissionsValues {
                groups: (self.cards.iter().zip(GROUP_NAMES))
                    .map(|(cards, name)| {
                        let cleared = cards.iter().filter(|m| mark(m) == 2).count();
                        (message(set, name).to_owned(), cleared)
                    })
                    .collect(),
                group,
                open,
                marks: cards.iter().map(mark).collect(),
                rank: usize::from(s.rank),
                number: number(set, s.rank),
                text,
                rules,
                // (Le français l'écrit sur trois lignes.)
                unknown: message(set, UNKNOWN).trim().replace('\n', " "),
                playable: card.is_some_and(|c| c.state & 2 != 0 && c.owned),
            }),
            light: 1.0 - f32::from(s.bright[0].unsigned_abs()) / 16.0,
            ..Default::default()
        }
    }

    /// Les deux écrans (haut, bas), RGBA.
    pub fn images(&self) -> (Vec<u8>, Vec<u8>) {
        let s = &self.screen;
        let shown =
            |k: usize| crate::garage_data_screens::moving(&s.effects[k], registers::DISPCNT);
        (
            self.list.image(Unit::B, &shown(0), i32::from(s.bright[0])),
            self.sheet.image(Unit::A, &shown(1), i32::from(s.bright[1])),
        )
    }
}

/// Les images du chargement que comptent les animations des boutons.
const LOADED: i32 = 3;

/// L'échelle verticale du curseur de la barre : `trunc(4096 × 0,8 + 0,5)`.
const THUMB_SCALE: i32 = 3277;

/// « No. 1 » ; dans une langue d'Europe, le sien (« n° », « Nr. »…, 13.4).
fn number(set: &MissionCheckArtSet, rank: u8) -> String {
    let prefix = set.system.get(hadron_assets::NUMBER_PREFIX);
    let prefix = prefix.map_or("No.", String::as_str);
    format!("{prefix}{:2}", rank + 1)
}

fn message(set: &MissionCheckArtSet, n: usize) -> &str {
    set.system.get(n).map_or("", String::as_str)
}

fn cell(set: &MissionCheckArtSet, oam: &mut Oam, n: usize, (x, y): (i32, i32)) {
    if let Some(c) = set.art.cells.cells.get(n) {
        oam.draw_cell(c, x, y);
    }
}

fn put(dst: &mut [u8], at: usize, src: &[u8]) {
    let n = src.len().min(dst.len().saturating_sub(at));
    dst[at..at + n].copy_from_slice(&src[..n]);
}
