//! Les écrans de l'arcade dans le client (12.5, A3, EXP-073) : le dessin des deux écrans autour
//! de la logique `hadron_sim::arcade_screen` `[CRA][code lu ; CONFIRMÉ états 2D et captures,
//! traces/teleport/arcade_*/]`.
//!
//! Image : la borne d'arcade. Sur chaque écran, un mur qui glisse (BG0), un bandeau (BG1), deux
//! calques de cadres qui grandissent en s'ouvrant (BG2, BG3, affines), des sprites (les coupes,
//! le curseur) et le texte, écrit lui aussi dans des sprites.
//!
//! Le moteur A et le moteur B : au choix du parcours, le moteur A est sur l'écran du **bas**
//! (`POWCNT1` sans son bit 15) : la fiche des trophées en bas, la liste (moteur B) en haut.

use hadron_assets::{ArcadeArt, ArcadeGenre};
use hadron_formats::{ArcadeCourse, Cell, Font};
use hadron_raster::engine2d::{Registers, Unit};
use hadron_sim::adventure::Pad;
use hadron_sim::arcade::{FightScore, LIST, QUESTION, Session};
use hadron_sim::arcade_panel::{EndPanel, PanelText};
use hadron_sim::arcade_results::{ResultsScreen, TextOp};
use hadron_sim::arcade_screen::{Screen, SelectScreen};

use crate::cell_anim::CellAnimation;
use crate::garage_data_screens::moving;
use crate::garage_scene::EngineMemory;
use crate::hud2d::{Oam, affine_matrices, scroll_thumb};
use crate::text::Pitch;
use crate::text_layer::{TextBox, TextLayer};

/// Les registres des deux moteurs, relevés (`traces/teleport/arcade_score/states/`, images 360
/// et 390) : mode 2 (BG2 et BG3 affines), les quatre fonds et les sprites, palette étendue des
/// sprites ; BG1 et BG3 mélangés à moitié sur le reste (`SetBlendDefault(10, 0x15)`), BG1, BG2
/// et BG3 pendant la question (`0xE`, `0x11`).
mod registers {
    pub const DISPCNT: u32 = 0x8021_1F12;
    pub const BGCNT: [[u16; 4]; 2] = [
        [0x2007, 0x2194, 0x4215, 0x4316],
        [0x0007, 0x0194, 0x4215, 0x4316],
    ];
    /// La page *Score* et le classement : la fenêtre 0 du moteur B cache BG2 et les sprites des
    /// lignes pas encore jouées (`SetWin0InLayersB(0xB, 1)`, `SetWinOutLayersB(0x1F, 1)`).
    pub const DISPCNT_WINDOW: u32 = 0x8021_3F12;
    pub const WIN0H: u16 = 0x10F0;
    pub const WIN0_BOTTOM: u16 = 0x88;
    pub const WININ: u16 = 0x002B;
    pub const WINOUT: u16 = 0x003F;
    pub const BLD: u16 = 0x154A;
    /// Le panneau de fin d'un combat : gagné, le mur, le bandeau et les sprites
    /// (`SetVisibleLayersB(0x13)`), les cadres montrés par leur zoom ; perdu, le mur et les
    /// sprites (`0x11`).
    pub const DISPCNT_PANEL_WON: u32 = 0x8021_1312;
    pub const DISPCNT_PANEL_LOST: u32 = 0x8021_1112;
    /// Le moteur A du classement (image 12 262) : BG0 la 3D, le mur sur BG1, les cadres du gain
    /// (BG2, BG3) mélangés sur le reste (`SetBlendDefaultA(0xC, 0x13)`), les sprites rangés par
    /// 64 octets ; au repos, les cadres sont posés 72 pixels plus bas (`SetBg2AffineA(…, −0x48)`),
    /// hors de l'écran, jusqu'au premier zoom.
    pub const DISPCNT_GET: u32 = 0x8011_1F1A;
    pub const BGCNT_GET: [u16; 4] = [0x2006, 0x2007, 0x4214, 0x4315];
    pub const BLD_GET: u16 = 0x134C;
    pub const GET_REST_Y: i32 = -0x48 << 8;
    pub const BLD_QUESTION: u16 = 0x114E;
    pub const BLDALPHA: u16 = 0x0808;
}

/// Le texte (`ArcadeScreenTextCreate` : `TextSysCreateBitmapMode(…, 0, cases, taille − 0x3000,
/// 0xE, …)`) : les premières cases de l'OAM, les tuiles depuis `0x1D000`, la palette 14.
const TEXT_TILE: usize = 0x1D000 / 128;
/// Au classement, les sprites du moteur A tiennent dans 64 Kio, par unités de 64 octets.
const TEXT_TILE_GET: usize = 0xD000 / 64;
const TEXT_PALETTE: u16 = 14;
const INK: u8 = 8;

/// La couleur qui pulse (`PalColorPulseTick(V + 0x7C, 0x90, 0x20, V + 0x84)`) : quatre couleurs
/// lues en `0x94` de la palette des sprites, écrites en `0x90` de la palette étendue du moteur B.
const PULSE_FROM: usize = 0x94;
const PULSE_TO: usize = 0x90;

/// La fiche des trophées (`ArcadeScreenUpperCells`, table `0x021567A0`) : le cartouche « Lv. »,
/// son chiffre, (une cellule jamais posée), la marque du trophée acquis, la coupe.
const SHEET_CELLS: [usize; 5] = [8, 10, 0x14, 0x15, 0x1E];
const SHEET_AT: [(i32, i32); 5] = [(36, 13), (64, 13), (220, 48), (42, 58), (42, 58)];
const SHEET_PITCH: i32 = 0x34;

/// Une ligne de la liste (`ArcadeCourseSelectCells`, table `0x02156880`) : le cartouche, son
/// chiffre, « SCORE », (jamais posée), les cinq médailles.
const ROW_CELLS: [usize; 5] = [8, 10, 9, 0x14, 0x18];
const ROW_AT: [(i32, i32); 5] = [(43, 56), (77, 56), (44, 72), (128, 72), (148, 64)];
const ROW_PITCH: i32 = 0x28;
/// Le bandeau « ARCADE BATTLE », la barre de défilement.
const TITLE: (usize, i32, i32) = (0x17, 0x80, 0x10);
const BAR: (usize, i32, i32, i32) = (0x16, 0xF8, 0x25, 0x86);
/// Les cellules animées de la liste (table `0x021568A8`) : le cadre de la ligne visée, les
/// flèches du haut et du bas, le curseur de la question, les boutons *Back* et *Confirm*.
const LIST_ANIMS: [(i32, i32); 6] = [
    (128, 64),
    (128, 40),
    (128, 168),
    (128, 128),
    (172, 182),
    (230, 182),
];

/// Ce que les écrans de l'arcade lisent dans la ROM.
pub struct ArcadeArtSet {
    pub art: ArcadeArt,
    pub font: Font,
    /// Les messages de `msg_system`, développés (`CommonMsgGetText(1, n)`).
    pub system: Vec<String>,
    /// Les couleurs de la police (`msg/font.lz/font.NCLR`).
    pub font_colors: Vec<u8>,
    /// Les dix fiches de parcours (`perform/arcade/acd001` à `acd010`).
    pub courses: Vec<ArcadeCourse>,
    /// Le mur de l'arcade, pour les écrans au large (13.6).
    wall: crate::shop_wide::Wallpaper,
}

impl ArcadeArtSet {
    pub fn load(rom: &hadron_rom::Rom) -> anyhow::Result<Self> {
        let system =
            hadron_formats::read_messages(&hadron_assets::plain_file(rom, "msg/msg_system.cbmg")?)?
                .iter()
                .map(|m| hadron_assets::expand_message_codes(&m.raw))
                .collect();
        let file = |name: &str| hadron_assets::plain_file(rom, &format!("arcade/arcade.lz/{name}"));
        let wall = hadron_formats::render_screen(
            &hadron_formats::read_screen(&file("back.NSCR")?)?,
            &hadron_formats::read_tiles(&file("char_bg_back.NCGR")?)?,
            &hadron_formats::read_palette(&file("plt_bg.NCLR")?)?,
        )?;
        Ok(Self {
            wall: crate::shop_wide::Wallpaper::from_pixels(wall.pixels),
            art: hadron_assets::load_arcade_art(rom)?,
            font: hadron_formats::read_font(&hadron_assets::plain_file(
                rom,
                hadron_assets::END_FONT,
            )?)?,
            system,
            font_colors: hadron_formats::read_palette(&hadron_assets::plain_file(
                rom,
                "msg/font.lz/font.NCLR",
            )?)?
            .colors
            .iter()
            .flat_map(|c| c.to_le_bytes())
            .collect(),
            courses: (0..10)
                .map(|n| hadron_assets::load_arcade_course(rom, n))
                .collect::<Result<_, _>>()?,
        })
    }

    fn message(&self, n: usize) -> &str {
        self.system.get(n).map_or("", String::as_str)
    }

    /// Le séparateur des décimales : la virgule dans une langue d'Europe (posée si `msg_system`
    /// porte son « No. », 13.4), le point aux USA `[CRA][HYPOTHÈSE H-078]`.
    fn decimal(&self) -> char {
        if self.system.len() > hadron_assets::NUMBER_PREFIX {
            ','
        } else {
            '.'
        }
    }
}

/// Un moteur de l'écran : sa mémoire, son texte, ses cellules animées.
#[derive(Clone)]
struct Side {
    genre: ArcadeGenre,
    /// Les couches montrées au départ, si ce ne sont pas toutes (le panneau de fin).
    dispcnt: Option<u32>,
    memory: EngineMemory,
    text: TextLayer,
    anims: Vec<CellAnimation>,
}

impl Side {
    /// `ArcadeScreenBgLoad`, `ArcadeScreenTextCreate` : les images du genre posées, la police
    /// dans les palettes 14 et 15 des sprites, une animation par séquence.
    fn new(set: &ArcadeArtSet, genre: ArcadeGenre) -> Self {
        let mut memory = EngineMemory::new(0x20000);
        set.art.place(
            genre,
            &mut memory.bg,
            &mut memory.obj,
            &mut memory.palette,
            &mut memory.obj_ext,
        );
        let at = 0x200 + 32 * usize::from(TEXT_PALETTE);
        let n = set.font_colors.len().min(0x400 - at);
        memory.palette[at..at + n].copy_from_slice(&set.font_colors[..n]);
        let anims = set
            .art
            .sprites(genre)
            .sequences
            .iter()
            .map(|s| {
                let mut a = CellAnimation::new(s);
                a.start(0x1000);
                a
            })
            .collect();
        let mut text = TextLayer::new(0, genre.text_slots(), TEXT_TILE, TEXT_PALETTE);
        if genre == ArcadeGenre::Get {
            (text.first_tile, text.unit) = (TEXT_TILE_GET, 64);
        }
        Self {
            genre,
            dispcnt: None,
            memory,
            text,
            anims,
        }
    }

    /// Les cellules du tour : les cases d'OAM après celles du texte.
    fn begin(&self) -> Oam {
        let mut oam = Oam::default();
        let slots = self.genre.text_slots();
        oam.begin(slots, 0x80 - slots);
        oam
    }

    /// La fin du dessin : le texte dans ses cases, puis les animations avancent
    /// (`ArcadeScreenOamFlush`).
    fn finish(&mut self, mut oam: Oam) {
        oam.finish();
        self.text.build_oam(&mut oam);
        self.memory.oam = oam;
        for a in &mut self.anims {
            a.step(0x1000);
        }
    }

    /// `TextClearPage`, `TextSlotCloseAll`.
    fn clear_text(&mut self) {
        self.text.clear_page(&mut self.memory.obj);
        while self.text.close_last() {}
    }

    /// `TextSetBox`, `TextSlotOpenNext`, `TextPrintf`.
    fn write(&mut self, font: &Font, area: TextBox, body: &str) {
        self.text.set_box(area);
        self.text.open_next(&mut self.memory.obj);
        if let Some(canvas) = self.text.current(INK) {
            // L'avance fixe (`TextSetFixedMode(0)` dans `ArcadeScreenTextCreate`).
            canvas.print(&mut self.memory.obj, font, body, Pitch::Fixed);
        }
    }

    /// L'image du moteur (RGBA) : les effets de fond `k` de `base` dans les registres, le
    /// mélange `bldcnt`, la luminosité de son fondu ; `window_top` : le haut de la fenêtre 0
    /// (la page *Score*, le classement) ; `layer3d` : la 3D de BG0 (le trophée).
    fn image(
        &self,
        base: &Screen,
        k: usize,
        bldcnt: u16,
        window_top: Option<i32>,
        layer3d: Option<&crate::hd::Painted>,
    ) -> (Vec<u8>, crate::hd::Recipe) {
        let effects = &base.fx[k];
        let get = self.genre == ArcadeGenre::Get;
        let shown = if let Some(dispcnt) = self.dispcnt {
            dispcnt
        } else if get {
            registers::DISPCNT_GET
        } else if window_top.is_some() {
            registers::DISPCNT_WINDOW
        } else {
            registers::DISPCNT
        };
        let (dispcnt, mut affine) = moving(effects, shown);
        let wall = (base.wall[k] >> 12) as u16;
        if get {
            for (plane, a) in affine.iter_mut().enumerate() {
                if effects.zoom[2 + plane].is_none() {
                    a.y = registers::GET_REST_Y;
                }
            }
        }
        let mut r = Registers {
            dispcnt,
            bgcnt: if get {
                registers::BGCNT_GET
            } else {
                registers::BGCNT[k]
            },
            affine,
            bldcnt,
            bldalpha: registers::BLDALPHA,
            ..Registers::default()
        };
        // Le mur : BG0, ou BG1 au classement (BG0 porte la 3D) ; le bandeau : BG1.
        let wall_bg = usize::from(get);
        (r.hofs[wall_bg], r.vofs[wall_bg]) = (wall, wall);
        if let Some(y) = effects.scrolled[1].filter(|_| !get) {
            r.vofs[1] = y as u16;
        }
        if let Some(top) = window_top {
            r.win_h[0] = registers::WIN0H;
            r.win_v[0] = (top as u16) << 8 | registers::WIN0_BOTTOM;
            (r.winin, r.winout) = (registers::WININ, registers::WINOUT);
        }
        let unit = if k == 0 { Unit::A } else { Unit::B };
        self.memory
            .image_with_shot(unit, r, base.bright[k], layer3d)
    }
}

fn cell(cells: &[Cell], oam: &mut Oam, n: usize, x: i32, y: i32) {
    if let Some(c) = cells.get(n) {
        oam.draw_cell(c, x, y);
    }
}

fn boxed(x: i32, y: i32, width: u32) -> TextBox {
    TextBox {
        x,
        y,
        width,
        height: 0x10,
    }
}

/// `ArcadeScreenUpperCells` : la fiche des trophées du parcours `course` (ses drapeaux
/// `flags`), sur le moteur A ; rien tant que ses cadres bougent.
fn draw_sheet(set: &ArcadeArtSet, base: &Screen, oam: &mut Oam, course: usize, flags: u8) {
    if !base.upper_idle() {
        return;
    }
    let cells = &set.art.sprites(ArcadeGenre::Sheet).cells.cells;
    // Le cartouche suit le bandeau (`BgEffectSlotGet(0, 1)`), un pixel plus bas.
    let banner = 1 - base.fx[0].scrolled[1].unwrap_or(0);
    for row in 0..3usize {
        for i in 0..5 {
            let hidden = (row != 0 && i < 2) || i == 2 || (i == 3 && flags & (2 << row) == 0);
            if hidden {
                continue;
            }
            let add = match i {
                1 => course,
                4 => row,
                _ => 0,
            };
            let dy = if i < 2 { banner } else { 0 };
            let (x, y) = SHEET_AT[i];
            cell(
                cells,
                oam,
                SHEET_CELLS[i] + add,
                x,
                dy + y + SHEET_PITCH * row as i32,
            );
        }
    }
}

/// `ArcadeCourseSheetTextDraw` : les seuils et les gains des trois trophées du parcours.
fn write_sheet(set: &ArcadeArtSet, side: &mut Side, course: usize) {
    side.clear_text();
    let Some(sheet) = set.courses.get(course) else {
        return;
    };
    for u in 0..3usize {
        let (first, second) = (u as i32 * 0x34 + 0x28, u as i32 * 0x34 + 0x3C);
        let money = crate::text::money(sheet.awards[u + 1].max(0) as u32);
        let lines = [
            (
                boxed(0x98, first, 0x40),
                format!("\u{8}RA{:7}", sheet.thresholds[u + 1]),
            ),
            (boxed(0x98, second, 0x40), format!("\u{8}RA{money}")),
            (
                boxed(0x4C, first, 0x50),
                format!("\u{8}CT{}", set.message(6)),
            ),
            (
                boxed(0x4C, second, 0x50),
                format!("\u{8}CT{}", set.message(4)),
            ),
        ];
        for (area, body) in lines {
            side.write(&set.font, area, &body);
        }
    }
}

/// L'écran du choix du parcours (`ArcadeCourseSelectRun`).
pub struct ArcadeSelectScene {
    pub screen: SelectScreen,
    /// Le moteur A (la fiche des trophées, en bas) et le moteur B (la liste, en haut).
    sides: [Side; 2],
    /// Les records et les trophées acquis des dix parcours (la partie).
    best: [i32; 10],
    flags: [u8; 10],
    /// La couleur qui pulse : ses quatre couleurs, sa phase.
    pulse: [u16; 4],
    phase: i32,
    bldcnt: u16,
}

impl ArcadeSelectScene {
    /// L'écran ouvert sur `count` parcours, avec leurs records et leurs trophées acquis.
    pub fn new(set: &ArcadeArtSet, count: usize, best: [i32; 10], flags: [u8; 10]) -> Self {
        let mut pulse = [0u16; 4];
        for (k, c) in pulse.iter_mut().enumerate() {
            let at = PULSE_FROM + 2 * k;
            *c = u16::from_le_bytes([set.art.obj_palette[at], set.art.obj_palette[at + 1]]);
        }
        Self {
            screen: SelectScreen::new(count),
            sides: [
                Side::new(set, ArcadeGenre::Sheet),
                Side::new(set, ArcadeGenre::Select),
            ],
            best,
            flags,
            pulse,
            phase: 0,
            bldcnt: registers::BLD,
        }
    }

    /// Un tour de `frames` images ; vrai au dernier.
    pub fn tour(&mut self, set: &ArcadeArtSet, pad: &mut Pad, frames: i32) -> bool {
        let last = self.screen.tour(pad, frames);
        let [upper, lower] = &mut self.sides;
        // `ArcadeScreenTransitionStep` : la boîte de la question ou la liste, le mélange.
        if let Some(question) = self.screen.swap {
            set.art.place_question(question, &mut lower.memory.bg);
        }
        if let Some(question) = self.screen.blend {
            self.bldcnt = if question {
                registers::BLD_QUESTION
            } else {
                registers::BLD
            };
        }
        // `PalColorPulseTick` : la phase avance de 4 par image (0 à 199 en boucle).
        self.phase += frames * 4;
        if self.phase > 199 {
            self.phase = 0;
        }
        let rate = (self.phase - 100).abs();
        self.pulse[3] = crate::system_scene::pulse_color(self.pulse[1], self.pulse[2], rate);
        for (k, c) in self.pulse.iter().enumerate() {
            let at = PULSE_TO + 2 * k;
            lower.memory.obj_ext[at..at + 2].copy_from_slice(&c.to_le_bytes());
        }
        // `ArcadeScreenTextRefresh`.
        let select = &self.screen.select;
        let cursor = select.cursor.max(0) as usize;
        if self.screen.write_text {
            lower.clear_text();
            if select.state == LIST {
                for line in select.top..select.top + select.visible {
                    let best = self.best.get(line as usize).copied().unwrap_or(0);
                    let y = (line - select.top) * ROW_PITCH + 0x40;
                    lower.write(&set.font, boxed(0x4A, y, 0x38), &format!("\u{8}RA{best:7}"));
                }
            } else {
                let best = self.best.get(cursor).copied().unwrap_or(0);
                let lines = [
                    (boxed(0x4A, 0x40, 0x38), format!("\u{8}CT{best:7}")),
                    (boxed(0x50, 0x68, 0x60), set.message(7).to_owned()),
                    (boxed(0x6C, 0x78, 0x30), set.message(0x138).to_owned()),
                    (boxed(0x6C, 0x88, 0x30), set.message(0x139).to_owned()),
                ];
                for (area, body) in lines {
                    lower.write(&set.font, area, &body);
                }
            }
            write_sheet(set, upper, cursor);
        }
        if self.screen.clear_text[0] {
            upper.clear_text();
        }
        if self.screen.clear_text[1] {
            lower.clear_text();
        }
        // `ArcadeScreenOamBuild` : la liste (moteur B), puis la fiche (moteur A).
        let base = &self.screen.base;
        let mut oam = lower.begin();
        draw_list(set, &self.screen, &self.flags, &lower.anims, &mut oam);
        lower.finish(oam);
        let mut oam = upper.begin();
        let flags = self.flags.get(cursor).copied().unwrap_or(0);
        draw_sheet(set, base, &mut oam, cursor, flags);
        upper.finish(oam);
        last
    }

    /// L'écran au large (13.6, maquette P1), sous son HUD : le mur de l'arcade sur toute la
    /// largeur ; en bas, celui de la DS.
    pub fn wide_shots(&self, set: &ArcadeArtSet) -> crate::garage_scene::Shots {
        let base = &self.screen.base;
        let scroll = (base.wall[1] >> 12) as u16;
        let wall = set.wall.shown((scroll, scroll), base.bright[1]);
        ((wall, self.images().1), [None, None])
    }

    /// Ce que le HUD au large montre de ce tour.
    pub fn hud_values(&self, set: &ArcadeArtSet) -> crate::garage_hud::GarageHudValues {
        let (base, select) = (&self.screen.base, &self.screen.select);
        let cursor = select.cursor.max(0) as usize;
        let flags = self.flags.get(cursor).copied().unwrap_or(0);
        let course = set.courses.get(cursor);
        crate::garage_hud::GarageHudValues {
            courses: Some(crate::garage_hud::CoursesValues {
                courses: (self.best.iter().copied().zip(self.flags))
                    .take(select.count.max(0) as usize)
                    .collect(),
                cursor,
                top: select.wide_top.max(0) as usize,
                trophies: std::array::from_fn(|n| {
                    let (points, award) =
                        course.map_or((0, 0), |c| (c.thresholds[n + 1], c.awards[n + 1]));
                    (points, award, flags & (2 << n) != 0)
                }),
                words: [6, 4].map(|n| set.message(n).to_owned()),
                question: (select.state == QUESTION)
                    .then(|| (set.message(7).to_owned(), !select.no)),
            }),
            light: 1.0 - base.bright[1].unsigned_abs() as f32 / 16.0,
            ..Default::default()
        }
    }

    /// Les deux écrans (haut, bas), RGBA : le moteur B en haut, le moteur A en bas.
    pub fn images(&self) -> (Vec<u8>, Vec<u8>) {
        let base = &self.screen.base;
        (
            self.sides[1].image(base, 1, self.bldcnt, None, None).0,
            self.sides[0].image(base, 0, self.bldcnt, None, None).0,
        )
    }
}

/// `ArcadeCourseSelectCells` : le bandeau, les lignes de la liste (ou la seule ligne visée
/// pendant la question), la barre, puis les cellules animées.
fn draw_list(
    set: &ArcadeArtSet,
    screen: &SelectScreen,
    course_flags: &[u8; 10],
    anims: &[CellAnimation],
    oam: &mut Oam,
) {
    let cells = &set.art.sprites(ArcadeGenre::Select).cells.cells;
    let base = &screen.base;
    let select = &screen.select;
    let idle = base.lower_idle();
    let list = select.state == LIST;
    let banner = base.fx[1].scrolled[1].unwrap_or(0);
    cell(cells, oam, TITLE.0, TITLE.1, TITLE.2 - banner);
    if idle {
        for row in 0..select.visible {
            if !list && row != 0 {
                break;
            }
            let line = if list {
                row + select.top
            } else {
                select.cursor
            };
            let flags = course_flags.get(line as usize).copied().unwrap_or(0);
            for i in 0..5 {
                let add = if i == 1 { line as usize } else { 0 };
                let count = if i == 4 { 5 } else { 1 };
                for u in 0..count {
                    let hidden = (i == 4 && flags & (1 << u) == 0) || add + ROW_CELLS[i] == 0x14;
                    if hidden {
                        continue;
                    }
                    let (x, y) = ROW_AT[i];
                    cell(
                        cells,
                        oam,
                        u + add + ROW_CELLS[i],
                        u as i32 * 0x12 + x,
                        y + row * ROW_PITCH,
                    );
                }
            }
        }
        if list {
            // `ScrollBarThumbCalc`, puis la barre étirée en hauteur.
            let (scale, pos) = scroll_thumb(select.count, select.visible, select.top, BAR.3);
            let (inverse, direct) = affine_matrices(0, 0x1000, scale);
            if let Some(c) = cells.get(BAR.0) {
                let group = oam.add_group(inverse);
                oam.draw_cell_matrix(c, BAR.1, pos + BAR.2, direct, group);
            }
        }
    }
    for (k, &(x, y)) in LIST_ANIMS.iter().enumerate() {
        let many = select.count > 3;
        let shown = match k {
            0 => idle && list,
            1 => idle && list && many && select.top != 0,
            2 => idle && list && many && select.top != select.count - 3,
            3 => idle && select.state == QUESTION,
            _ => true,
        };
        if !shown {
            continue;
        }
        let dy = match k {
            0 => (select.cursor - select.top) * ROW_PITCH,
            3 => i32::from(select.no) * 0x10,
            _ => 0,
        };
        if let Some(a) = anims.get(k) {
            let p = &a.placement;
            cell(
                cells,
                oam,
                usize::from(p.cell),
                x + i32::from(p.x),
                y + dy + i32::from(p.y),
            );
        }
    }
}

/// Les libellés des résultats (`ArcadeResultsLowerCells`, table `0x02156824`) : « RESULTS »,
/// les quatre médailles, « BATTLE 1 » à « 5 », « PARTS », « TOTAL ».
const RESULTS_TITLE: (usize, i32, i32) = (0x22, 0x80, 0x10);
const MEDALS: (usize, i32, i32) = (0x23, 0x54, 0xAC);
const BATTLES: (usize, i32, i32) = (8, 48, 40);
const PARTS: (usize, i32, i32) = (7, 48, 144);
const TOTAL: (usize, i32, i32) = (6, 48, 172);
/// Le bouton *Back* de la page *Score* : la 5e animation de la fiche, en (0xE0, 0x10).
const BACK: (usize, i32, i32) = (4, 0xE0, 0x10);

/// Le bandeau « Congratulations » du classement (`ArcadeResultsTrophyCell`).
const CONGRATULATIONS: (usize, i32, i32) = (0, 0x80, 0x60);

/// L'écran des résultats (`ArcadeResultsRun`) : la page *Score* (mode 1) ou le classement
/// (mode 3).
pub struct ArcadeResultsScene {
    pub screen: ResultsScreen,
    /// Le moteur A (en haut : la fiche des trophées, ou le trophée gagné) et le moteur B (les
    /// scores, en bas).
    sides: [Side; 2],
    /// Le trophée en 3D du classement : son modèle chargé (`ITM00` à `ITM02`), son image du tour.
    trophy: Option<(u8, crate::item_view::ItemLook)>,
    renderer: hadron_raster::render::Renderer,
    layer: Option<crate::hd::Painted>,
    /// Ce que les lignes montrent (les cinq combats, les pièces, le total) et le gain écrit, pour le
    /// HUD au large (13.6).
    lines: [Option<i32>; 7],
    award: Option<i32>,
}

impl ArcadeResultsScene {
    /// La page *Score* ouverte sur la séance `session`, avec les trophées acquis `flags` du
    /// parcours.
    pub fn score_page(set: &ArcadeArtSet, session: &Session, flags: u8) -> Self {
        let sheet = &set.courses[session.course];
        Self {
            screen: ResultsScreen::new(1, session, sheet.thresholds, sheet.awards, flags),
            sides: [
                Side::new(set, ArcadeGenre::Sheet),
                Side::new(set, ArcadeGenre::Score),
            ],
            trophy: None,
            renderer: hadron_raster::render::Renderer::new(),
            layer: None,
            lines: [None; 7],
            award: None,
        }
    }

    /// Le classement de fin de parcours ouvert sur la séance `session`.
    pub fn ranking(set: &ArcadeArtSet, session: &Session, flags: u8) -> Self {
        let sheet = &set.courses[session.course];
        Self {
            screen: ResultsScreen::new(3, session, sheet.thresholds, sheet.awards, flags),
            sides: [
                Side::new(set, ArcadeGenre::Get),
                Side::new(set, ArcadeGenre::Score),
            ],
            trophy: None,
            renderer: hadron_raster::render::Renderer::new(),
            layer: None,
            lines: [None; 7],
            award: None,
        }
    }

    /// Un tour ; vrai au dernier. `rom` : pour charger le modèle d'un trophée.
    pub fn tour(
        &mut self,
        rom: &hadron_rom::Rom,
        set: &ArcadeArtSet,
        pad: &Pad,
    ) -> anyhow::Result<bool> {
        let last = self.screen.tour(pad);
        // `ArcadeTrophyDraw` : le trophée du tour (son modèle rechargé s'il a changé).
        self.layer = None;
        if self.screen.trophy_drawn() {
            let model = self.screen.model;
            if self.trophy.as_ref().is_none_or(|t| t.0 != model) {
                let look = crate::item_view::ItemLook::load(rom, &format!("ITM{model:02}"))?;
                self.trophy = Some((model, look));
            }
            let (_, look) = self.trophy.as_ref().expect("chargé");
            let (yaw, x) = (self.screen.trophy_yaw, self.screen.trophy_x << 12);
            self.layer = Some(look.render_trophy(&mut self.renderer, yaw, x));
        }
        let ranking = self.screen.base.mode == 3;
        let [upper, lower] = &mut self.sides;
        let course = self.screen.session.course;
        for op in &self.screen.ops {
            match *op {
                TextOp::Award(cents) => {
                    self.award = Some(cents);
                    upper.clear_text();
                    upper.write(&set.font, boxed(0x3C, 0x82, 0x28), set.message(4));
                    let money = crate::text::money(cents.max(0) as u32);
                    upper.write(&set.font, boxed(0x78, 0x82, 0x50), &money);
                }
                TextOp::Sheet => write_sheet(set, upper, course),
                TextOp::CloseLast(k) => {
                    if k == 0 {
                        self.award = None;
                    }
                    let side = if k == 0 { &mut *upper } else { &mut *lower };
                    side.text.close_last();
                }
                TextOp::Clear(k) => {
                    if k == 1 {
                        self.lines = [None; 7];
                    }
                    let side = if k == 0 { &mut *upper } else { &mut *lower };
                    side.clear_text();
                }
                TextOp::Line { line, value, twice } => {
                    self.lines[line.min(6)] = Some(value);
                    let (area, body) = match line {
                        0..=4 => (
                            boxed(0xBC, line as i32 * 0x14 + 0x21, 0x30),
                            format!("{value:7}"),
                        ),
                        5 => {
                            let m = self.screen.results.multiplier;
                            (
                                boxed(0x7E, 0x89, 0x68),
                                format!("\u{8}RA{}", parts_line(set, value, m)),
                            )
                        }
                        _ => (boxed(0xBC, 0xA5, 0x30), format!("{value:7}")),
                    };
                    if twice {
                        lower.text.set_box(area);
                        lower.text.open_next(&mut lower.memory.obj);
                    }
                    lower.write(&set.font, area, &body);
                }
            }
        }
        // `ArcadeScreenOamBuild` : la fiche (moteur A) ou le bandeau du trophée, puis les
        // résultats (moteur B).
        let base = &self.screen.base;
        let mut oam = upper.begin();
        let cells = &set.art.sprites(upper.genre).cells.cells;
        if ranking {
            let (n, x, y) = CONGRATULATIONS;
            cell(cells, &mut oam, n, x + self.screen.banner_x, y);
        } else {
            draw_sheet(set, base, &mut oam, course, self.screen.flags);
            if let Some(a) = upper.anims.get(BACK.0) {
                let p = &a.placement;
                cell(
                    cells,
                    &mut oam,
                    usize::from(p.cell),
                    BACK.1 + i32::from(p.x),
                    BACK.2 + i32::from(p.y),
                );
            }
        }
        upper.finish(oam);
        let mut oam = lower.begin();
        draw_results(set, &self.screen, &mut oam);
        lower.finish(oam);
        Ok(last)
    }

    /// Le trophée en 3D est-il montré (au classement, de son entrée à sa sortie) ?
    fn given(&self) -> bool {
        self.screen.trophy_drawn() && self.screen.trophy_state != 0
    }

    /// Les résultats au large (13.6, maquette C1), sous leur HUD : le mur de l'arcade sur toute la
    /// largeur, et le trophée reçu dans le panneau de gauche ; en bas, l'écran de la DS.
    pub fn wide_shots(&self, set: &ArcadeArtSet) -> crate::garage_scene::Shots {
        let base = &self.screen.base;
        let (_, bottom) = self.images();
        let scroll = (base.wall[1] >> 12) as u16;
        let bright = base.bright[1];
        let scene = (self.layer.as_ref().filter(|_| self.given())).and_then(|l| l.hd.as_ref());
        let Some(scene) = scene else {
            let wall = set.wall.shown((scroll, scroll), bright);
            return ((wall, bottom), [None, None]);
        };
        // Le mur derrière le trophée, assombri comme sous les cadres.
        let mut dark = set.wall.back((scroll, scroll));
        for p in dark.as_chunks_mut::<4>().0 {
            *p = [p[0] / 3, p[1] / 3, p[2] / 3, 255];
        }
        let wall = set.wall.shown((scroll, scroll), bright);
        let window = &crate::shop_wide::TROPHY;
        let (top, hd) = crate::shop_wide::shot(&wall, window, &dark, Some(scene), bright);
        ((top, bottom), [hd, None])
    }

    /// Ce que le HUD au large montre de ce tour.
    pub fn hud_values(&self, set: &ArcadeArtSet) -> crate::garage_hud::GarageHudValues {
        let s = &self.screen;
        // Les combats pas joués n'ont pas de score (le jeu cache leur ligne).
        let fights: [Option<i32>; 5] =
            std::array::from_fn(|n| self.lines[n].filter(|_| n < s.session.fought));
        let sum: i32 = fights.iter().flatten().sum();
        crate::garage_hud::GarageHudValues {
            score: Some(crate::garage_hud::ScoreValues {
                course: s.session.course,
                fights,
                parts: (self.lines[5])
                    .map(|n| parts_line(set, n, s.results.multiplier).trim().to_owned()),
                total: self.lines[6],
                // Au classement, la piste monte avec le compte ; les pièces ne la font pas reculer.
                reached: sum.max(self.lines[6].unwrap_or(0)),
                trophies: std::array::from_fn(|n| {
                    let won = s.flags & (2 << n) != 0;
                    (s.thresholds[n + 1], s.awards[n + 1], won)
                }),
                special: s.flags & 1 != 0,
                words: [3, 4].map(|n| set.message(n).to_owned()),
                given: self.given().then_some(self.award),
                ranking: s.base.mode == 3,
            }),
            light: 1.0 - s.base.bright[1].unsigned_abs() as f32 / 16.0,
            ..Default::default()
        }
    }

    /// Les deux écrans (haut, bas), RGBA : le moteur A en haut, le moteur B en bas.
    pub fn images(&self) -> (Vec<u8>, Vec<u8>) {
        self.images_hd().0
    }

    /// Comme [`Self::images`], avec la recette haute définition du haut (le trophée, 13.5).
    pub fn images_hd(&self) -> crate::garage_scene::Shots {
        let base = &self.screen.base;
        let (top, top_hd) = self.sides[0].image(
            base,
            0,
            if base.mode == 3 {
                registers::BLD_GET
            } else {
                registers::BLD
            },
            None,
            self.layer.as_ref(),
        );
        let bottom = self.sides[1]
            .image(
                base,
                1,
                registers::BLD,
                Some(self.screen.window_top()),
                None,
            )
            .0;
        ((top, bottom), [top_hd, None])
    }
}

/// « 5Type:   ×1.0 » : les pièces employées et ce qu'elles multiplient.
fn parts_line(set: &ArcadeArtSet, parts: i32, multiplier: i32) -> String {
    let (m, point) = (multiplier, set.decimal());
    let word = set.message(2);
    format!("{parts:2}{word}:   \u{d7}{}{point}{}", m / 10, m % 10)
}

/// `ArcadeResultsLowerCells` : « RESULTS », les médailles acquises (la dernière grossie), puis
/// les libellés ; rien tant que les cadres bougent ou que le fondu court.
fn draw_results(set: &ArcadeArtSet, screen: &ResultsScreen, oam: &mut Oam) {
    if !screen.base.lower_idle() || screen.base.fades[1].active {
        return;
    }
    let cells = &set.art.sprites(ArcadeGenre::Score).cells.cells;
    cell(
        cells,
        oam,
        RESULTS_TITLE.0,
        RESULTS_TITLE.1,
        RESULTS_TITLE.2,
    );
    for (u, scale) in screen.medals.iter().enumerate() {
        let (Some(scale), Some(c)) = (scale, cells.get(MEDALS.0 + u)) else {
            continue;
        };
        let (inverse, direct) = affine_matrices(0, *scale, *scale);
        let group = oam.add_group(inverse);
        oam.draw_cell_matrix(c, u as i32 * 0x12 + MEDALS.1, MEDALS.2, direct, group);
    }
    for k in 0..5 {
        cell(
            cells,
            oam,
            BATTLES.0 + k,
            BATTLES.1,
            k as i32 * 0x14 + BATTLES.2,
        );
    }
    cell(cells, oam, PARTS.0, PARTS.1, PARTS.2);
    cell(cells, oam, TOTAL.0, TOTAL.1, TOTAL.2);
}

/// Le panneau de fin (`ArcadeEndPanelDrawCells`, tables `0x0215660C` et `0x021565A8`) : « Lv. »
/// et son chiffre, les cinq libellés (HP, TIME, COMBO, ILLEGAL PARTS, SCORE) ; « GAME OVER ».
const PANEL_LEVEL: [(usize, i32, i32); 2] = [(20, 122, 12), (22, 142, 12)];
const PANEL_LABELS: [(usize, i32, i32); 5] = [
    (0, 44, 44),
    (1, 44, 68),
    (2, 44, 92),
    (3, 44, 116),
    (5, 44, 148),
];
const GAME_OVER: (usize, i32, i32) = (57, 128, 96);
/// Les cases des cinq lignes (`ArcadeEndPanelLinePrint`, table `0x02156578`), larges de `0x88`.
const PANEL_TEXT_X: i32 = 100;
const PANEL_TEXT_Y: [i32; 5] = [37, 61, 85, 109, 141];

/// La jauge du panneau de fin (`ArcadeEndPanelDrawCells` : `DrawGauge(cadre 0x2C, pointe 0x2D,
/// segments dès 0x2E)`, en (0, 162), la place de la deuxième case de sa table).
const PANEL_GAUGE: (usize, usize, usize, i32, i32) = (0x2C, 0x2D, 0x2E, 0, 162);

/// Le panneau de score de fin d'un combat d'arcade : l'écran du bas (moteur B) pendant la scène
/// de fin.
#[derive(Clone)]
pub struct ArcadeEndPanelScene {
    pub panel: EndPanel,
    side: Side,
    /// Le parcours (le chiffre de « Lv. »).
    course: usize,
    /// La jauge de la série (`ModeRatingGet`, 0 à 256), montrée quand la partie a débloqué la
    /// Fusion (`GameVar1BIsTwo`) ; `None` sinon.
    gauge: Option<i32>,
    /// Le compteur du clignotement de la jauge pleine (`+0xB8`).
    blink: i32,
    /// Les lignes écrites (la valeur, les points), pour le HUD au large (13.6).
    lines: [Option<(String, String)>; 5],
}

impl ArcadeEndPanelScene {
    /// `ArcadeEndPanelCreate`, `ArcadeEndPanelComputeScore` : le panneau du combat `score` du
    /// parcours `course`, gagné ou non.
    pub fn new(
        set: &ArcadeArtSet,
        won: bool,
        score: FightScore,
        course: usize,
        gauge: Option<i32>,
    ) -> Self {
        let mut side = Side::new(set, ArcadeGenre::Clearance);
        side.dispcnt = Some(if won {
            registers::DISPCNT_PANEL_WON
        } else {
            registers::DISPCNT_PANEL_LOST
        });
        Self {
            panel: EndPanel::new(won, score),
            side,
            course,
            gauge,
            blink: 0,
            lines: Default::default(),
        }
    }

    /// Un tour de la scène de fin, de `frames` images ; `pressed` : A appuyée. Vrai quand le
    /// panneau est fini.
    pub fn tour(&mut self, set: &ArcadeArtSet, pressed: bool, frames: i32) -> bool {
        let done = self.panel.tour(pressed, frames);
        let side = &mut self.side;
        let lines = &mut self.lines;
        let mut line = |y: usize, body: String, side: &mut Side| {
            let shown = body.trim_start_matches("\u{8}RA");
            let (value, points) = shown.split_once(':').unwrap_or(("", shown));
            lines[y] = Some((value.trim().to_owned(), points.trim().to_owned()));
            side.write(&set.font, boxed(PANEL_TEXT_X, PANEL_TEXT_Y[y], 0x88), &body);
        };
        for op in &self.panel.ops {
            match *op {
                PanelText::Clear => side.clear_text(),
                PanelText::CloseLast => {
                    side.text.close_last();
                }
                PanelText::Hp { permille, points } => line(
                    0,
                    format!(
                        "\u{8}RA{:3}{}{}%:{points:8}",
                        permille / 10,
                        set.decimal(),
                        permille % 10
                    ),
                    side,
                ),
                PanelText::Time { tenths, points } => line(
                    1,
                    format!(
                        "\u{8}RA{:3}{}{} {}:{points:8}",
                        tenths / 10,
                        set.decimal(),
                        tenths % 10,
                        set.message(0)
                    ),
                    side,
                ),
                PanelText::Combo { combo, points } => {
                    line(2, format!("\u{8}RA{combo:3}:{points:8}"), side);
                }
                PanelText::Illegal { count, rate } => line(
                    3,
                    format!(
                        "\u{8}RA{count}:   \u{d7}{}{}{:02}",
                        rate / 100,
                        set.decimal(),
                        rate % 100
                    ),
                    side,
                ),
                PanelText::Score(points) => line(4, format!("\u{8}RA{points:8}"), side),
            }
        }
        // `ArcadeEndPanelDrawCells` : perdu (un score nul), « GAME OVER » seul, qui suit BG1 ;
        // gagné, les libellés une fois le cadre ouvert.
        let cells = &set.art.sprites(ArcadeGenre::Clearance).cells.cells;
        let mut oam = side.begin();
        if !self.panel.won {
            let (n, x, y) = GAME_OVER;
            cell(cells, &mut oam, n, x - self.panel.slide, y);
        } else if self.panel.shown {
            let level = [PANEL_LEVEL[0], {
                let (n, x, y) = PANEL_LEVEL[1];
                (n + self.course, x, y)
            }];
            for (n, x, y) in level.into_iter().chain(PANEL_LABELS) {
                cell(cells, &mut oam, n, x, y);
            }
        }
        // La jauge de la série, le panneau montré (`+0x78`), puis son clignotement à 256 : un
        // compteur de 1 à 31, puis de −30 à 31, dont la valeur absolue mêle la couleur 15 des
        // palettes de sprites 10 et 11 du noir vers le blanc (`PaletteBlend`, mode 0)
        // `[CRA][code lu : ArcadeEndPanelDrawCells ; CONFIRMÉ EXP-074 : arcade_fusion]`.
        if let Some(rate) = self.gauge.filter(|_| self.panel.shown) {
            let (frame, tip, base, x, y) = PANEL_GAUGE;
            if rate == 0x100 {
                cell(cells, &mut oam, tip, x, y);
            }
            cell(cells, &mut oam, frame, x, y);
            for (i, n) in crate::hud2d::gauge_segments(base, rate)
                .into_iter()
                .enumerate()
            {
                cell(cells, &mut oam, n, x + 72 + 16 * i as i32, y);
            }
            if rate == 0x100 {
                self.blink += 1;
                if self.blink > 31 {
                    self.blink = -30;
                }
                let color = crate::hud2d::palette_blend(0x7FFF, self.blink.abs(), 0);
                for at in [0x200 + 0x15E, 0x200 + 0x17E] {
                    side.memory.palette[at..at + 2].copy_from_slice(&color.to_le_bytes());
                }
            }
        }
        side.finish(oam);
        done
    }

    /// Ce que le HUD au large montre du panneau (13.6) : son ouverture, son contenu, la jauge.
    pub fn end_values(&self) -> crate::garage_hud::EndValues {
        use crate::garage_hud::{EndBody, EndValues};
        if !self.panel.won {
            return EndValues {
                body: EndBody::GameOver {
                    slide: -self.panel.slide as f32,
                },
                ..EndValues::nothing()
            };
        }
        let plane = &self.panel.base.fx[1].planes[2];
        let opening = hadron_sim::ending::ease(plane.counter, plane.length.max(1));
        EndValues {
            open: if self.panel.shown {
                1.0
            } else {
                opening as f32 / 4096.0
            },
            body: EndBody::Arcade {
                course: self.course,
                lines: Box::new(self.lines.clone()),
            },
            soul: self.gauge.map(|g| (g as f32 / 256.0, true)),
        }
    }

    /// L'écran du bas (RGBA), montré pendant les deux images du tour (registres et sprites
    /// arrivent ensemble : mesuré sur la glissade de « GAME OVER »).
    pub fn image(&self) -> Vec<u8> {
        self.side
            .image(&self.panel.base, 1, registers::BLD, None, None)
            .0
    }

    /// Comme [`ArcadeEndPanelScene::image`], sous la luminosité `bright` de la scène de fin
    /// (−16 le noir, +16 le blanc) au lieu de celle du fondu de l'écran : pendant la scène de
    /// fin, c'est elle qui écrit `MASTER_BRIGHT` des deux écrans à chaque tour.
    pub fn image_under(&self, bright: i32) -> Vec<u8> {
        let mut base = self.panel.base.clone();
        base.bright[1] = bright;
        self.side.image(&base, 1, registers::BLD, None, None).0
    }
}
