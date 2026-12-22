//! L'écran-titre dans le client (étape 11.3, EXP-068, partie d) : la mémoire 2D des deux
//! moteurs, remplie comme le jeu ; la logique est `hadron_sim::title`.
//!
//! Image : deux tableaux d'affichage. En haut (moteur A), le logo collé une fois pour toutes et
//! la ligne du copyright en lettres aimantées ; en bas (moteur B), le cube, puis le menu.
//!
//! Fiche : `docs/re/systems/title-screen.md`.

use hadron_assets::{MenuBackground, TitleBottomArt, TitleObjArt, TitleTexts, TitleTopArt};
use hadron_formats::PlayMode;
use hadron_sim::adventure::Pad;
use hadron_sim::title::{Blend, State, TitleScreen, Touch, Tour};

use crate::cell_anim::CellAnimation;
use crate::hud2d::{HIDDEN, Oam};
use crate::title_menu::MenuUi;

/// La ligne du bas de l'écran du haut (`TitleFooterTextDraw`, `TitleMenuTextSysCreate`)
/// `[CRA][code lu ; CONFIRMÉ EXP-068]` : boîte `(0, 0x90)` de 256 × 16 px, centrée (`08 "CT"`),
/// encre 8, priorité 0 ; le système de texte de l'écran 0 : cases d'OAM `0x60` à `0x7F`,
/// tuiles depuis `0x20000 − 0x5000` (unité 128 octets), palette 10 (et 11, la seconde de la
/// police).
pub mod footer {
    use crate::letters::LetterLine;
    use crate::text::Align;

    pub const LINE: LetterLine = LetterLine {
        x: 0,
        y: 0x90,
        width: 0x100,
        align: Align::Center,
        ink: 8,
        first_tile: (0x20000 - 0x5000) / 128,
        first_oam: 0x60,
        palette: 10,
        priority: 0,
    };
    /// Le nombre de cases d'OAM du système de texte.
    pub const OAM_COUNT: usize = 0x20;
}

/// La mémoire 2D du moteur A (l'écran du haut).
#[derive(Clone, Debug)]
pub struct TopMemory {
    /// Les fonds (128 Kio).
    pub bg: Vec<u8>,
    /// Les palettes standard : 256 couleurs des fonds, puis 256 des sprites.
    pub palette: Vec<u8>,
    /// Les tuiles des sprites (128 Kio).
    pub obj: Vec<u8>,
    pub oam: Oam,
}

impl TopMemory {
    /// Le haut tel que l'écran-titre le pose à son entrée : le logo, les palettes de la police
    /// et la ligne du bas.
    pub fn new(art: &TitleTopArt, texts: &TitleTexts) -> Self {
        let mut top = Self {
            bg: vec![0; 0x20000],
            palette: vec![0; 0x400],
            obj: vec![0; 0x20000],
            oam: Oam::default(),
        };
        art.place(&mut top.bg, &mut top.palette[..0x200]);
        for (k, colors) in texts.palettes.iter().enumerate() {
            let at = 0x200 + 32 * (usize::from(footer::LINE.palette) + k);
            for (i, c) in colors.iter().enumerate() {
                top.palette[at + 2 * i..at + 2 * i + 2].copy_from_slice(&c.to_le_bytes());
            }
        }
        // Les cases du système de texte que la ligne n'occupe pas restent cachées.
        for entry in
            &mut top.oam.entries[footer::LINE.first_oam..footer::LINE.first_oam + footer::OAM_COUNT]
        {
            *entry = [HIDDEN, HIDDEN, HIDDEN, entry[3]];
        }
        footer::LINE.write(&mut top.obj, &mut top.oam, &texts.font, &texts.footer);
        top
    }

    /// L'écran du haut en RGBA (256 × 192), à la luminosité donnée (−16 à 16).
    pub fn image(&self, brightness: i32) -> Vec<u8> {
        self.drawn(top_registers::DISPCNT, brightness)
    }

    /// Le logo et son décor, sans la ligne de droits (des sprites).
    pub(crate) fn background(&self) -> Vec<u8> {
        self.drawn(top_registers::DISPCNT & !0x1000, 0)
    }

    fn drawn(&self, dispcnt: u32, brightness: i32) -> Vec<u8> {
        use hadron_raster::engine2d::{Engine, Memory, Registers, Unit};
        let oam = self.oam.to_bytes();
        Engine {
            unit: Unit::A,
            enabled: true,
            registers: Registers {
                dispcnt,
                bgcnt: top_registers::BG_CONTROL,
                master_bright: crate::system_scene::master_bright(brightness),
                ..Registers::default()
            },
            memory: Memory {
                palette: &self.palette,
                oam: &oam,
                bg_vram: &self.bg,
                obj_vram: &self.obj,
                bg_ext_palettes: &[],
                obj_ext_palettes: &[],
            },
            layer3d: None,
        }
        .draw()
        .to_rgba8()
    }
}

/// Les registres du moteur A pendant l'écran-titre (`TitleDisplaySetup`, relevés : ils ne
/// changent pas) `[CRA][CONFIRMÉ EXP-068]` : mode 1, les quatre fonds et les sprites montrés,
/// sprites en 1D par 128 octets ; BG0 le logo ; BG1 à BG3 sans rien à montrer (tuiles nulles,
/// ou cachés derrière le logo, opaque).
pub mod top_registers {
    pub const DISPCNT: u32 = 0x0021_1F10;
    pub const BG_CONTROL: [u16; 4] = [0x3880, 0x3891, 0x4086, 0x0003];
}

/// Les intitulés du sous-menu (`TitleSubMenuDrawLabels`, `TitleMenuTextSysCreate`)
/// `[CRA][code lu ; CONFIRMÉ EXP-068]` : chacun dans une boîte `(0x30, ligne − 8)` de 160 × 16
/// px, centré, encre 8, priorité 0 ; le système de texte de l'écran 1 : cases d'OAM `0x14` à
/// `0x4F`, tuiles depuis `0x20000 − 0x5000`, palette 10. Les lettres des trois lignes se suivent
/// (une seule page) ; effacées au retour au menu, leurs sprites se cachent, leurs tuiles restent.
pub mod options_text {
    use crate::letters::LetterLine;
    use crate::text::Align;

    /// Les lignes des trois choix (table `0x02157A08`).
    pub const LINES: [i32; 3] = [32, 72, 112];
    pub const LINE: LetterLine = LetterLine {
        x: 0x30,
        y: 0,
        width: 0xA0,
        align: Align::Center,
        ink: 8,
        first_tile: (0x20000 - 0x5000) / 128,
        first_oam: 0x14,
        palette: 10,
        priority: 0,
    };
    pub const OAM_COUNT: usize = 0x3C;
}

/// La mémoire 2D du moteur B (l'écran du bas).
#[derive(Clone, Debug)]
pub struct BottomMemory {
    /// Les fonds (128 Kio) et leurs quatre palettes étendues (32 Kio).
    pub bg: Vec<u8>,
    pub bg_ext: Vec<u8>,
    /// Les palettes standard (fonds puis sprites).
    pub palette: Vec<u8>,
    /// Les tuiles des sprites (128 Kio) et leurs palettes étendues (8 Kio).
    pub obj: Vec<u8>,
    pub obj_ext: Vec<u8>,
    pub oam: Oam,
    /// Les registres que l'écran change : défilement de BG0 à BG2 (les portes), mélange,
    /// calques visibles (bits 8 à 12 de `DISPCNT`).
    pub hofs: [u16; 4],
    pub vofs: [u16; 4],
    pub bldcnt: u16,
    pub bldalpha: u16,
    pub bldy: u16,
    pub layers: u32,
    /// Le glissement des portes en cours : son compteur.
    scroll: Option<i32>,
}

/// Les registres du moteur B pendant l'écran-titre (`TitleDisplaySetup`, `TitlePressBgObjSetup`)
/// et le glissement des portes `[CRA][code lu ; CONFIRMÉ EXP-068]` : au compteur `0x32` du bloc
/// « appuie », `BgEffectStartScroll` lance BG0 vers `(0, 64)`, BG1 vers `(96, −64)`, BG2 vers
/// `(−96, −64)` en 20 pas ; `BgEffectStepBoth(-1)`, dans le même tour puis à chaque tour, avance
/// le compteur des images écoulées : place = `lerp(0, arrivée, EaseSine(compteur, 20))`, le
/// registre en prend la partie entière ; l'effet s'éteint au pas qui suit sa fin. Calques : les
/// cinq en attente de l'appui, BG3 et les sprites seulement en menu direct.
pub mod bottom_registers {
    /// `DISPCNT` sans ses calques visibles (bits 8 à 12).
    pub const DISPCNT: u32 = 0xC021_0010;
    pub const LAYERS_WAITING: u32 = 0x1F;
    pub const LAYERS_DIRECT: u32 = 0x18;
    pub const BG_CONTROL: [u16; 4] = [0x9990, 0x5B91, 0x5D92, 0x1F83];
    pub const SCROLL_AT: i32 = 0x32;
    pub const SCROLL_TOURS: i32 = 20;
    pub const SCROLL_TO: [(i32, i32); 3] =
        [(0, 0x40000), (0x60000, -0x40000), (-0x60000, -0x40000)];
}

impl BottomMemory {
    pub(crate) fn new(art: &TitleBottomArt, obj: &TitleObjArt, texts: &TitleTexts) -> Self {
        let mut bottom = Self {
            bg: vec![0; 0x20000],
            bg_ext: vec![0; 0x8000],
            palette: vec![0; 0x400],
            obj: vec![0; 0x20000],
            obj_ext: vec![0; 0x2000],
            oam: Oam::default(),
            hofs: [0; 4],
            vofs: [0; 4],
            bldcnt: 0,
            bldalpha: 0,
            bldy: 0,
            layers: bottom_registers::LAYERS_WAITING,
            scroll: None,
        };
        art.place_doors(&mut bottom.bg, &mut bottom.bg_ext);
        obj.place(&mut bottom.obj, &mut bottom.obj_ext);
        for (k, colors) in texts.palettes.iter().enumerate() {
            let at = 0x200 + 32 * (usize::from(options_text::LINE.palette) + k);
            for (i, c) in colors.iter().enumerate() {
                bottom.palette[at + 2 * i..at + 2 * i + 2].copy_from_slice(&c.to_le_bytes());
            }
        }
        bottom.clear_labels();
        bottom
    }

    /// `TitleSubMenuDrawLabels` : les trois intitulés, en lettres-sprites à la suite.
    fn draw_labels(&mut self, texts: &TitleTexts) {
        self.clear_labels();
        let mut count = 0;
        for (text, y) in texts.options.iter().zip(options_text::LINES) {
            let line = crate::letters::LetterLine {
                y: y - 8,
                first_tile: options_text::LINE.first_tile + count,
                first_oam: options_text::LINE.first_oam + count,
                ..options_text::LINE
            };
            count += line.write(&mut self.obj, &mut self.oam, &texts.font, text);
        }
    }

    /// Un pas du glissement des portes (`BgEffectStepBoth(-1)`), et son départ au compteur
    /// `0x32` du bloc « appuie » (juste avant, dans le même tour).
    fn scroll_step(&mut self, counter: i32, frames: i32) {
        use bottom_registers::*;
        if counter == SCROLL_AT {
            self.scroll = Some(0);
        }
        let Some(count) = self.scroll else {
            return;
        };
        if count >= SCROLL_TOURS {
            self.scroll = None;
            return;
        }
        let count = (count + frames).min(SCROLL_TOURS);
        self.scroll = Some(count);
        let w = hadron_sim::ending::ease(count, SCROLL_TOURS);
        let lerp = |to: i32| ((i64::from(to) * i64::from(w) + 0x800) >> 12) as i32 >> 12;
        for (k, (x, y)) in SCROLL_TO.iter().enumerate() {
            self.hofs[k] = lerp(*x) as u16;
            self.vofs[k] = lerp(*y) as u16;
        }
    }

    /// La demande de mélange du tour, telle qu'elle arrive aux registres.
    fn blend(&mut self, blend: Blend) {
        match blend {
            Blend::Brighten(n) => {
                self.bldcnt = 0x0090;
                self.bldy = n as u16;
            }
            Blend::Alpha(a, b) => {
                self.bldcnt = 0x0F50;
                self.bldalpha = a as u16 | (b as u16) << 8;
            }
        }
    }

    /// Où le défilement a mis les trois portes ; `None` : ouvertes, ou jamais montrées.
    pub(crate) fn doors(&self) -> Option<[(i32, i32); 3]> {
        let places = [0, 1, 2].map(|k| {
            let signed = |v: u16| i32::from(v as i16);
            (signed(self.hofs[k]), signed(self.vofs[k]))
        });
        let (x, y) = bottom_registers::SCROLL_TO[1];
        let open = places[1] == (x >> 12, y >> 12);
        (self.layers == bottom_registers::LAYERS_WAITING && !open).then_some(places)
    }

    /// Le mélange des sprites du moment : leur part et celle des fonds, sur 16.
    pub(crate) fn sprite_blend(&self) -> (u32, u32) {
        if self.bldcnt == 0x0F50 {
            let alpha = u32::from(self.bldalpha);
            (alpha & 0x1F, alpha >> 8 & 0x1F)
        } else {
            (16, 0)
        }
    }

    /// Les calques `layers` seuls (bits 0 à 3 les fonds, 4 les sprites), sans défilement ni
    /// mélange avec les fonds, sur une couleur que l'écran n'emploie pas.
    pub(crate) fn lone_layers(&self, layers: u32) -> Vec<u8> {
        let mut alone = self.clone();
        alone.palette[..2].copy_from_slice(&0x7C1Fu16.to_le_bytes());
        (alone.hofs, alone.vofs, alone.layers) = ([0; 4], [0; 4], layers);
        if alone.bldcnt == 0x0F50 {
            alone.bldcnt = 0;
        }
        alone.image(0)
    }

    /// L'écran du bas en RGBA (256 × 192), à la luminosité donnée (−16 à 16).
    pub fn image(&self, brightness: i32) -> Vec<u8> {
        use hadron_raster::engine2d::{Engine, Memory, Registers, Unit};
        let oam = self.oam.to_bytes();
        Engine {
            unit: Unit::B,
            enabled: true,
            registers: Registers {
                dispcnt: bottom_registers::DISPCNT | self.layers << 8,
                bgcnt: bottom_registers::BG_CONTROL,
                hofs: self.hofs,
                vofs: self.vofs,
                bldcnt: self.bldcnt,
                bldalpha: self.bldalpha,
                bldy: self.bldy,
                master_bright: crate::system_scene::master_bright(brightness),
                ..Registers::default()
            },
            memory: Memory {
                palette: &self.palette,
                oam: &oam,
                bg_vram: &self.bg,
                obj_vram: &self.obj,
                bg_ext_palettes: &self.bg_ext,
                obj_ext_palettes: &self.obj_ext,
            },
            layer3d: None,
        }
        .draw()
        .to_rgba8()
    }

    /// `TextClear020527CC` : la page effacée, les sprites des lettres cachés (leurs tuiles
    /// restent).
    fn clear_labels(&mut self) {
        let first = options_text::LINE.first_oam;
        for entry in &mut self.oam.entries[first..first + options_text::OAM_COUNT] {
            *entry = [HIDDEN, HIDDEN, HIDDEN, entry[3]];
        }
    }
}

/// Les cellules du bloc « appuie » (`TitlePressDrawCells`, `TitlePressOamToHw`)
/// `[CRA][code lu ; CONFIRMÉ EXP-068]` : un lecteur par séquence de `obj_cell.NANR`
/// (`CellAnimArrayCreate` : allumés à la vitesse 1,0, sauf les séquences jouées une fois), tous
/// avancés d'un pas avant chaque tour ; à la fin du tour, tant que le bloc les montre, chacun
/// colle sa cellule à sa place dans les cases d'OAM 0 à `0x13`, la n° 5 (« Touch to Start!! »)
/// sautée après l'appui.
pub mod press_cells {
    pub const FIRST_OAM: usize = 0;
    pub const OAM_COUNT: usize = 0x14;
    /// La cellule animée sautée après l'appui.
    pub const SKIPPED_AFTER_PRESS: usize = 5;
    /// La même : « Touch to Start!! ».
    pub const TOUCH: usize = SKIPPED_AFTER_PRESS;
    /// Les couleurs de la palette des cellules que touchent le clignotement et l'éclair.
    pub const PULSE_COLORS: usize = 32;
    pub const FLASH_COLORS: usize = 128;
}

/// L'écran-titre : sa logique et sa mémoire 2D.
#[derive(Clone, Debug)]
pub struct TitleScene {
    pub screen: TitleScreen,
    pub top: TopMemory,
    pub bottom: BottomMemory,
    art: TitleBottomArt,
    obj: TitleObjArt,
    texts: TitleTexts,
    press: Vec<CellAnimation>,
    ui: MenuUi,
    /// Le stylet du tour d'avant (le relevé d'avant de `TouchState`).
    pub touch_down: bool,
}

impl TitleScene {
    /// L'écran à son entrée (`TitleScreenInit`) : le haut, les portes, le fond du menu (celui
    /// du sous-menu et ses intitulés si l'écran s'y rouvre).
    pub fn new(
        screen: TitleScreen,
        top_art: &TitleTopArt,
        bottom_art: &TitleBottomArt,
        obj_art: &TitleObjArt,
        texts: &TitleTexts,
    ) -> Self {
        let press = obj_art
            .door_sequences
            .iter()
            .map(|sequence| {
                let mut anim = CellAnimation::new(sequence);
                if sequence.play_mode != PlayMode::Forward {
                    anim.start(0x1000);
                }
                anim
            })
            .collect();
        let mut scene = Self {
            top: TopMemory::new(top_art, texts),
            bottom: BottomMemory::new(bottom_art, obj_art, texts),
            art: bottom_art.clone(),
            obj: obj_art.clone(),
            texts: texts.clone(),
            press,
            ui: MenuUi::new(obj_art),
            touch_down: false,
            screen,
        };
        scene.show_menu(scene.screen.state);
        if matches!(scene.screen.state, State::Menu | State::SubMenu) {
            scene.bottom.layers = bottom_registers::LAYERS_DIRECT;
        }
        let (has_save, choice, sub) = (
            scene.screen.has_save,
            scene.screen.choice,
            scene.screen.sub_choice,
        );
        match scene.screen.state {
            State::Menu => scene.ui.show_main(true, has_save, choice),
            State::SubMenu => scene.ui.show_sub(true, sub),
            _ => {}
        }
        scene
    }

    /// L'écran au large (13.6, maquette T2), sous son HUD.
    pub fn wide_shots(&self, wide: &crate::title_wide::TitleWide) -> crate::garage_scene::Shots {
        let low = self.bottom.image(i32::from(self.screen.bright[1]));
        ((wide.image(self), low), [None, None])
    }

    /// Ce que le HUD au large montre de ce tour : le logo et les boutons.
    pub fn hud_values(
        &self,
        wide: &crate::title_wide::TitleWide,
    ) -> crate::garage_hud::GarageHudValues {
        use crate::garage_hud::{GarageHudValues, OpeningValues, TitleValues};
        let s = &self.screen;
        let shown = |level: i8| 1.0 - f32::from(level.unsigned_abs()) / 16.0;
        let waiting = self.bottom.doors().is_some();
        // (Fini, l'écran garde son menu ou son sous-menu jusqu'à l'écran suivant.)
        let options = self.ui.sub_shown();
        let choice = if options { s.sub_choice } else { s.choice };
        let title = TitleValues {
            waiting,
            options,
            choice: (!waiting).then_some(choice as usize),
            has_save: s.has_save,
            pulse: self.ui.pulse(),
            touch: self.touch_lit(),
            low: shown(s.bright[1]),
            seen: wide.seen(self),
        };
        GarageHudValues {
            opening: Some(OpeningValues::Title(title)),
            light: shown(s.bright[0]),
            ..Default::default()
        }
    }

    /// Le fond de BG3 et les intitulés selon l'état : le sous-menu, ou le menu.
    fn show_menu(&mut self, state: State) {
        if state == State::SubMenu {
            self.art
                .place_menu(&mut self.bottom.bg, MenuBackground::Options);
            self.bottom.draw_labels(&self.texts);
        } else {
            let has_save = self.screen.has_save;
            self.art
                .place_menu(&mut self.bottom.bg, MenuBackground::Menu { has_save });
        }
    }

    /// Un tour : la logique (`hadron_sim::title`), puis ce que ses changements d'état
    /// dessinent : l'entrée dans le sous-menu (son fond, ses intitulés), le retour au menu (le
    /// fond du menu, les intitulés effacés).
    pub fn tour(&mut self, pad: &mut Pad, touch: Touch, frames: i32, ticks: [u64; 2]) -> Tour {
        // Les lecteurs du bloc « appuie » avancent après la fin d'image, avant le tour.
        for anim in &mut self.press {
            anim.tick();
        }
        // Les pulsations de l'interface avancent au début du tour (`TitleMenuTweensStep`).
        self.ui.tweens(frames);
        let before = self.screen.state;
        let tour = self.screen.tour(pad, touch, frames, ticks);
        let after = self.screen.state;
        self.press_palette(&tour);
        self.bottom.scroll_step(self.screen.press.counter, frames);
        if let Some(blend) = tour.blend {
            self.bottom.blend(blend);
        }
        let s = &self.screen;
        let (has_save, choice, sub) = (s.has_save, s.choice, s.sub_choice);
        if tour.refresh {
            match after {
                State::SubMenu => self.ui.refresh(sub, 3),
                _ => self.ui.refresh(choice, 5),
            }
        }
        if let Some(confirm) = tour.confirm {
            self.ui.confirm(confirm, choice);
        }
        if before != after {
            match (before, after) {
                (State::Press, State::Menu) => self.ui.show_main(true, has_save, choice),
                (State::Menu, State::SubMenu) => {
                    self.show_menu(State::SubMenu);
                    self.ui.show_main(false, has_save, choice);
                    self.ui.show_sub(true, sub);
                }
                (State::SubMenu, State::Menu) => {
                    self.show_menu(State::Menu);
                    self.bottom.clear_labels();
                    self.ui.show_sub(false, sub);
                    self.ui.show_main(true, has_save, choice);
                }
                _ => {}
            }
        }
        self.draw_press();
        self.ui.draw(&mut self.bottom.oam, frames);
        tour
    }

    /// Le clignotement et l'éclair dans la palette des cellules (palette étendue n° 0 des
    /// sprites) : les 32 premières couleurs du cube tirées vers le blanc ; puis les 128
    /// premières, blanches.
    fn press_palette(&mut self, tour: &Tour) {
        let ext = &mut self.bottom.obj_ext;
        if let Some(n) = tour.pulse {
            for k in 0..press_cells::PULSE_COLORS {
                let base = u16::from_le_bytes([
                    self.obj.door_palette[2 * k],
                    self.obj.door_palette[2 * k + 1],
                ]);
                let c = crate::map_scene::rgb555_lerp(base, 0xFFFF, n);
                ext[2 * k..2 * k + 2].copy_from_slice(&c.to_le_bytes());
            }
        }
        if tour.flash_done {
            ext[..2 * press_cells::FLASH_COLORS].fill(0xFF);
        }
    }

    /// Les sprites du bloc « appuie » que `which` garde (par leur rang), seuls (RGBA, 256 × 192),
    /// sur la couleur de [`BottomMemory::lone_layers`].
    pub(crate) fn press_sprites(&self, which: impl Fn(usize) -> bool) -> Vec<u8> {
        let mut bottom = self.bottom.clone();
        self.press_oam(&mut bottom.oam, which);
        bottom.lone_layers(0x10)
    }

    /// « Touch to Start!! » seul sur rien (RGBA, 256 × 192).
    pub(crate) fn touch_text(&self) -> Vec<[u8; 4]> {
        let alone = self.press_sprites(|n| n == press_cells::TOUCH);
        let empty = self.bottom.lone_layers(0);
        let key = [empty[0], empty[1], empty[2], empty[3]];
        (alone.as_chunks::<4>().0.iter())
            .map(|p| if *p == key { [0; 4] } else { *p })
            .collect()
    }

    /// « Touch to Start!! » est montré à ce tour (il clignote).
    fn touch_lit(&self) -> bool {
        let press = &self.screen.press;
        let cell = self.press.get(press_cells::TOUCH).map(|a| a.placement.cell);
        let cell = cell.and_then(|c| self.obj.door_cells.cells.get(usize::from(c)));
        press.cells && press.counter == 0 && cell.is_some_and(|c| !c.objs.is_empty())
    }

    /// `TitlePressDrawCells` : les cellules du bloc dans leurs cases d'OAM.
    fn draw_press(&mut self) {
        let mut oam = std::mem::take(&mut self.bottom.oam);
        self.press_oam(&mut oam, |_| true);
        self.bottom.oam = oam;
    }

    /// Celles que `which` garde (par leur rang), dans `oam`.
    fn press_oam(&self, oam: &mut Oam, which: impl Fn(usize) -> bool) {
        oam.begin(press_cells::FIRST_OAM, press_cells::OAM_COUNT);
        let press = &self.screen.press;
        if press.cells {
            for (i, anim) in self.press.iter().enumerate().filter(|(i, _)| which(*i)) {
                if i == press_cells::SKIPPED_AFTER_PRESS && press.counter != 0 {
                    continue;
                }
                let p = anim.placement;
                if let Some(cell) = self.obj.door_cells.cells.get(usize::from(p.cell)) {
                    oam.draw_cell(cell, i32::from(p.x), i32::from(p.y));
                }
            }
        }
        oam.finish();
    }
}
