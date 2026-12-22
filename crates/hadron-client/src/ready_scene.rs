//! L'écran d'avant-combat dans le client (EXP-070, 11.4 ; fiche
//! `docs/re/systems/ready-screen.md`) : le dessin des sprites du bas.
//!
//! Image : la logique (`hadron_sim::ready`) dit où sont le curseur, la marque, les boutons et
//! la paire de la question ; ici, on les recopie dans l'OAM du moteur B dans l'ordre du jeu
//! (`ReadyScreenTopPanelDraw` : curseur, rangée, marque, paire).

use std::sync::Arc;

use hadron_assets::ready_screen::{ReadyBgArt, ReadyObjArt, ReadyTexts, maps, obj};
use hadron_assets::stairs_screen::{SoulArt, SurviveHudArt};
use hadron_rom::Rom;
use hadron_sim::ready::{Ready, ReadyPanel};

use crate::cell_anim::CellAnimation;
use crate::garage_scene::{EngineMemory, draw, top_text_layer};
use crate::hud2d::Oam;
use crate::survive_panel::SoulPanel;
use crate::text_layer::TextLayer;

/// Les registres du bas, relevés (EXP-070 : sept états du menu) : `DISPCNT` (mode 2, BG0, BG2,
/// BG3 et les sprites), `BGxCNT`, le mélange (`BLDCNT`, `BLDALPHA`) ; BG2 et BG3 suivent leurs
/// zooms `[CRA][CONFIRMÉ EXP-070]`.
pub mod registers {
    pub const DISPCNT: u32 = 0x8021_1D12;
    pub const BGCNT: [u16; 4] = [0x1883, 0x1990, 0x5A12, 0x5B19];
    pub const BLD: (u16, u16) = (0x3946, 0x0808);
}

/// La part de l'OAM du panneau (le texte du bas commence à la case `0x30`).
const PANEL_OAM: (usize, usize) = (0, 0x30);
/// La jauge de Fusion pure du panneau (`ReadyScreenTopPanelCreate` : `SoulPanelCreate`) : ses
/// tuiles (`MessageBoxObjVramBase(0x20000) − 0x2000`), le rang de sa première palette, sa mise en
/// page (en haut de l'écran).
const SOUL: (usize, usize, usize) = (0x19000, 2, 0);

/// La jauge de Fusion pure du panneau (`+0x930`) `[CRA][code lu ; CONFIRMÉ EXP-073 : captures de
/// surv_lost, surv_win]`.
///
/// Image : la même jauge que celle du combat de survie, accrochée au panneau des boutons : elle
/// paraît et disparaît avec lui, réglée sur la jauge gardée de la série (`ModeRatingGet`).
#[derive(Clone)]
struct ReadySoul {
    art: Arc<SurviveHudArt>,
    panel: SoulPanel,
    rate: i32,
    /// Permise par les règles du combat ; sinon montrée éteinte.
    allowed: bool,
    /// La palette des sprites telle que ce tour l'a écrite : montrée au tour suivant, avec
    /// l'OAM.
    palette: Vec<u8>,
}

/// Ce que l'écran lit dans la ROM.
#[derive(Clone, Debug)]
pub struct ReadyArt {
    pub bg: ReadyBgArt,
    pub obj: ReadyObjArt,
    pub texts: ReadyTexts,
}

impl ReadyArt {
    pub fn load(rom: &Rom) -> Result<Self, hadron_assets::AssetError> {
        use hadron_assets::ready_screen::*;
        Ok(Self {
            bg: load_ready_bg(rom)?,
            obj: load_ready_obj(rom)?,
            texts: load_ready_texts(rom)?,
        })
    }
}

/// L'écran du bas (moteur B) : sa mémoire, le texte de la question, les sprites. Ce qui est
/// montré est le dessin du tour d'avant : l'OAM (`ReadyScreenOamFlush` après l'attente du
/// VBlank), les registres (luminosité, zooms : copies en attente, recopiées au VBlank) et les
/// cartes (`QueueVramCopy`) ; le texte de la question, écrit dans la mémoire des sprites au
/// tour même, paraît avec l'OAM de ce tour `[CRA][CONFIRMÉ EXP-070]`.
#[derive(Clone)]
pub struct ReadyBottom {
    pub memory: EngineMemory,
    text: TextLayer,
    sprites: ReadySprites,
    soul: Option<ReadySoul>,
    drawn: Oam,
    question_map: bool,
    message: bool,
    /// La carte demandée au tour d'avant, posée à ce tour.
    asked: bool,
    /// Les registres du tour d'avant, puis ceux de ce tour : `DISPCNT`, matrices de BG2 et
    /// BG3, luminosité.
    shown: Registers,
    pending: Registers,
}

type Registers = (u32, [hadron_raster::engine2d::Affine; 2], i32);

/// Les registres d'un tour de la logique.
fn registers_of(ready: &Ready) -> Registers {
    let (dispcnt, affine) = crate::garage_data_screens::moving(&ready.bg, registers::DISPCNT);
    (dispcnt, affine, ready.fade.brightness())
}

impl ReadyBottom {
    /// La mémoire posée comme à l'entrée (`func_0201c69c`, `func_0201c0ec`, `func_0201f868`,
    /// `func_0201f72c`) : fonds, cartes des boutons, sprites, couleurs de la police.
    pub fn new(art: &ReadyArt) -> Self {
        let mut memory = EngineMemory::new(0x20000);
        art.bg
            .place_tiles(&mut memory.bg, &mut memory.palette[..0x200]);
        art.bg.place_map(&mut memory.bg, maps::BG2_TOP_B, false);
        art.bg.place_map(&mut memory.bg, maps::BG3_TOP_B, true);
        art.obj.place(
            &mut memory.obj,
            &mut memory.obj_ext,
            &mut memory.palette[0x200..],
        );
        let at = 0x200 + 32 * 14;
        let n = art.texts.font_colors.len().min(0x400 - at);
        memory.palette[at..at + n].copy_from_slice(&art.texts.font_colors[..n]);
        Self {
            memory,
            text: top_text_layer(),
            sprites: ReadySprites::new(),
            soul: None,
            drawn: Oam::default(),
            question_map: false,
            message: false,
            asked: false,
            shown: (registers::DISPCNT, [Default::default(); 2], -16),
            pending: (registers::DISPCNT, [Default::default(); 2], -16),
        }
    }

    /// La jauge de Fusion pure posée dans la mémoire des sprites, au taux `rate` (0 à 256).
    // La séance la pose quand le combat montre la jauge (`BattleSoulGaugeShown` : la survie, et
    // dès le jour 8 l'histoire, les missions, l'arcade ; EXP-074).
    // `allowed` : la Fusion permise par les règles ; sinon la jauge est éteinte (les missions).
    pub fn set_soul(&mut self, art: Arc<SurviveHudArt>, rate: i32, allowed: bool) {
        let panel = SoulPanel::new(SOUL.0, SOUL.1, SOUL.2, true, allowed);
        let sprites = &mut self.memory.palette[0x200..];
        panel.place(&art.soul, &mut self.memory.obj, sprites);
        self.soul = Some(ReadySoul {
            palette: sprites.to_vec(),
            art,
            panel,
            rate,
            allowed,
        });
    }

    /// Le dessin d'un tour, après `Ready::step` : la carte de BG2 changée, la question écrite ou
    /// effacée, les sprites ; `frames` les images du tour.
    pub fn tour(&mut self, ready: &Ready, art: &ReadyArt, frames: i32) {
        let question_map = std::mem::replace(&mut self.asked, ready.question_map);
        let message = ready.message;
        if question_map != self.question_map {
            self.question_map = question_map;
            let name = if question_map {
                maps::BG2_MSG
            } else {
                maps::BG2_TOP_B
            };
            art.bg.place_map(&mut self.memory.bg, name, false);
        }
        if message != self.message {
            self.message = message;
            if message {
                // `MessageBoxWrite(0x13D, 3)`, encre 8, priorité 0.
                crate::garage_list::write_message_box(
                    &mut self.text,
                    &mut self.memory.obj,
                    &art.texts.font,
                    &art.texts.question,
                    3,
                );
            } else {
                crate::garage_list::clear_list_texts(&mut self.text, &mut self.memory.obj);
            }
        }
        // L'OAM de ce tour remplace celle d'avant à l'écran au VBlank qui suit.
        let mut oam = self.drawn.clone();
        if let Some(soul) = &mut self.soul {
            // `ReadyScreenTopPanelShow` : posée au taux gardé quand le panneau se montre, cachée
            // avec lui (la marque ne change qu'avec le panneau).
            let on = ready.panel.mark.shown();
            if on && !soul.panel.shown {
                soul.panel.set_value(soul.rate);
            } else if !on && soul.panel.shown {
                soul.panel.hide();
            }
            // `SoulPanelGaugeUpdate` : la pulsation ; son gris paraît au tour suivant.
            self.memory.palette[0x200..].copy_from_slice(&soul.palette);
            soul.panel.update(&soul.art.soul, frames, &mut soul.palette);
        }
        let soul = self.soul.as_ref().map(|s| (&s.art.soul, &s.panel));
        self.sprites
            .draw(&ready.panel, &art.obj, frames, soul, &mut oam);
        self.text.build_oam(&mut oam);
        self.memory.oam = std::mem::replace(&mut self.drawn, oam);
        self.shown = std::mem::replace(&mut self.pending, registers_of(ready));
    }

    /// La luminosité montrée (celle du tour d'avant) : le fondu mène les deux écrans.
    pub fn brightness(&self) -> i32 {
        self.shown.2
    }

    /// L'écran du bas en RGBA (256 × 192) : les zooms de BG2 et BG3, la luminosité du fondu.
    pub fn image(&self) -> Vec<u8> {
        use registers::*;
        let (dispcnt, affine, brightness) = self.shown;
        self.memory.image_moving(
            hadron_raster::engine2d::Unit::B,
            (dispcnt, BGCNT, BLD),
            ([0; 4], affine),
            brightness,
            None,
        )
    }
}

/// Le lecteur de l'animation du curseur (`+0x1A8`, banque `obj_top_16`) et la pose de séquence
/// qu'il suit.
#[derive(Clone, Debug)]
pub struct ReadySprites {
    cursor: Option<CellAnimation>,
    posed: u32,
}

impl ReadySprites {
    pub fn new() -> Self {
        Self {
            cursor: None,
            posed: 0,
        }
    }

    /// L'OAM du bas pour un tour (`ReadyScreenTopPanelDraw`) ; `frames` les images du tour
    /// (`FramesSinceLastTick` : l'animation du curseur avance au dessin, `SpriteObjAnimateAndDraw`).
    /// `soul` : la jauge de Fusion pure, dessinée après la paire (`SoulPanelGaugeUpdate`).
    pub fn draw(
        &mut self,
        panel: &ReadyPanel,
        art: &ReadyObjArt,
        frames: i32,
        soul: Option<(&SoulArt, &SoulPanel)>,
        oam: &mut Oam,
    ) {
        oam.begin(PANEL_OAM.0, PANEL_OAM.1);
        let (seq, posed) = panel.cursor_anim;
        // Chaque pose de séquence (`SpriteObjSetAnimSequence`, `SetAnimPlaying(1)`) relance
        // l'animation à sa première page.
        if posed != self.posed || self.cursor.is_none() {
            self.posed = posed;
            self.cursor = art.bank_16.sequences.get(seq as usize).map(|s| {
                let mut a = CellAnimation::new(s);
                a.start(0x1000);
                a
            });
        }
        if panel.cursor.shown()
            && let Some(anim) = self.cursor.as_mut()
        {
            anim.step(frames << 12);
            let cell = usize::from(anim.placement.cell);
            draw(oam, &art.bank_16, &panel.cursor, cell, obj::TILE_OFFSET_16);
        }
        for s in panel.row.iter().chain([&panel.mark]) {
            if s.shown() {
                draw(oam, &art.bank_256, s, s.cell as usize, 0);
            }
        }
        for s in &panel.pair {
            if s.shown() {
                draw(oam, &art.bank_16, s, s.cell as usize, obj::TILE_OFFSET_16);
            }
        }
        if let Some((art, soul)) = soul {
            soul.draw(art, oam);
        }
        oam.finish();
    }
}

impl Default for ReadySprites {
    fn default() -> Self {
        Self::new()
    }
}

/// Ce que l'écran du haut lit dans la ROM : c'est l'écran d'informations des pièces (celui du
/// bas de Battle Data, mêmes registres relevés) sur l'arène de la demande, plus l'icône START.
pub struct ReadyTopArt {
    pub info_obj: hadron_assets::InfoObjArt,
    pub panel: hadron_assets::BattleDataBottomArt,
    pub back: hadron_assets::StageBackground,
    pub start: hadron_assets::ready_screen::StartIconArt,
    pub font: hadron_formats::Font,
    pub font_colors: Vec<u8>,
    pub icons: Vec<u8>,
    pub name: String,
    pub description: String,
    /// Les bornes du balancement du plateau (`perform/stage +0x168`, `+0x16A`).
    pub bounds: (i16, i16),
    pub table: crate::part_view::TableLook,
}

impl ReadyTopArt {
    /// L'écran du haut pour l'arène `stage` (la fiche `perform/stage/<stage>.bin`).
    pub fn load(rom: &Rom, stage: &str, texts: &ReadyTexts) -> anyhow::Result<Self> {
        let sheet = hadron_assets::plain_file(rom, &format!("perform/stage/{stage}.bin"))?;
        let half = |at: usize| sheet.get(at..at + 2).map_or([0; 2], |b| [b[0], b[1]]);
        let (name, description) = hadron_assets::ready_screen::arena_texts(rom, stage)?;
        Ok(Self {
            info_obj: hadron_assets::load_info_obj(rom)?,
            panel: hadron_assets::load_battle_data_bottom(rom)?,
            back: hadron_assets::load_stage_background(rom, stage)?,
            start: hadron_assets::ready_screen::load_start_icon(rom)?,
            font: texts.font.clone(),
            font_colors: texts.font_colors.clone(),
            icons: texts.icons.clone(),
            name,
            description,
            bounds: hadron_sim::part_view::Turntable::bounds_of(
                u16::from_le_bytes(half(0x168)),
                i16::from_le_bytes(half(0x16A)),
            ),
            table: crate::part_view::TableLook::load(rom, stage)?,
        })
    }
}

/// Le système de texte du haut (`MessageBoxTextSysInitUpper(0xE, …)` : cases d'OAM `0x20` à
/// `0x7F`, tuiles dès `0x368`, palette 14).
const TOP_TEXT_PALETTE: u16 = 14;

/// L'écran du haut (moteur A) : la scène du hub en mode 6 (`HubSceneInit`, `+0x7308`) ouverte
/// sur l'arène (`HubSceneOpenScreenFresh`, écran `0xC`), l'icône START.
pub struct ReadyTop {
    pub memory: EngineMemory,
    text: TextLayer,
    typed: usize,
    panel: crate::battle_data_scene::Panel,
    pub view: hadron_sim::part_view::PartView,
    /// Le présentoir au moment du dessin 3D (`HubSceneUpdate`, dans le pas du tour).
    pub view_drawn: hadron_sim::part_view::PartView,
    renderer: hadron_raster::render::Renderer,
    layer: Option<crate::hd::Painted>,
    /// La 3D du tour d'avant ; l'OAM et le défilement de BG1 montrés (ceux du tour d'avant,
    /// copiés au VBlank), puis ceux de ce tour.
    layer_before: Option<crate::hd::Painted>,
    drawn: (crate::hud2d::Oam, i32),
    shown: (crate::hud2d::Oam, i32),
    /// Le fond de l'arène chargé au tour d'avant (`TurntableJobLoadBg` : copie au VBlank).
    back_pending: bool,
    /// L'icône START (l'écran d'avant-combat ; le choix de l'arène de la borne ne l'a pas).
    start_icon: bool,
    /// L'OAM montrée au tour d'avant : celle de la première image du tour (l'OAM du haut
    /// arrive une image après celle du bas, comme la 3D) `[CRA][CONFIRMÉ EXP-073 : les cinq
    /// ouvertures du choix de l'arène]`.
    oam_before: Oam,
    /// Les lettres de la description que la mémoire vidéo montre.
    memory_typed: usize,
    /// La mémoire des sprites du tour suivant : le texte d'une arène posée à ce tour.
    obj_next: Option<Vec<u8>>,
    /// Au large (13.6) : le ciel de l'arène, et son cadrage, pris à son premier dessin.
    showcase: std::cell::RefCell<crate::shop_wide::ShowcaseBack>,
    framing: Option<crate::shop_wide::Window>,
}

impl ReadyTop {
    /// `HubSceneOpenScreenFresh` : le plateau ouvert, le panneau (badge des arènes, plaque de
    /// la catégorie 2), le nom écrit, la description à taper ; l'icône START posée.
    pub fn new(art: &ReadyTopArt) -> Self {
        Self::with_icon(art, true)
    }

    /// Le même écran sans l'icône START : le haut du choix de l'arène de la borne
    /// (`ArenaSelectInit` : `HubSceneInit` en mode 5, `HubSceneOpenScreenFresh`, écran `0xC`)
    /// `[CRA][code lu]`.
    pub fn without_icon(art: &ReadyTopArt) -> Self {
        Self::with_icon(art, false)
    }

    fn with_icon(art: &ReadyTopArt, start_icon: bool) -> Self {
        use crate::battle_data_scene::{PANEL_CATEGORY, PANEL_VARIANT, panel};
        let mut memory = EngineMemory::new(0x10000);
        art.info_obj
            .place(&mut memory.obj, &mut memory.palette, &mut memory.obj_ext);
        if start_icon {
            art.start
                .place(&mut memory.obj, &mut memory.palette[0x200..]);
        }
        let at = 0x200 + 32 * usize::from(TOP_TEXT_PALETTE);
        let n = art.font_colors.len().min(0x400 - at);
        memory.palette[at..at + n].copy_from_slice(&art.font_colors[..n]);
        for entry in &mut memory.oam.entries {
            entry[..3].fill(0x00C0);
        }
        art.panel.place_panel(
            &mut memory.bg,
            &mut memory.palette,
            PANEL_CATEGORY[5],
            PANEL_VARIANT,
        );
        let mut text = TextLayer::new(
            crate::items_scene::bottom_text::FIRST_OAM,
            crate::items_scene::bottom_text::OAM_COUNT,
            crate::items_scene::bottom_text::FIRST_TILE,
            TOP_TEXT_PALETTE,
        );
        crate::items_scene::write_part_text_with_icons(
            &mut text,
            &mut memory.obj,
            &art.font,
            &art.icons,
            &art.name,
        );
        let mut view = hadron_sim::part_view::PartView::default();
        view.open_arena(art.bounds);
        let mut p = crate::battle_data_scene::Panel::default();
        p.open(panel::BADGE[5], None);
        p.gauges(false, None, 5, None);
        Self {
            memory,
            text,
            typed: 0,
            panel: p,
            view_drawn: view.clone(),
            view,
            renderer: hadron_raster::render::Renderer::new(),
            layer: None,
            layer_before: None,
            drawn: (Oam::default(), 0),
            shown: (Oam::default(), 0),
            back_pending: false,
            start_icon,
            oam_before: Oam::default(),
            memory_typed: 0,
            obj_next: None,
            showcase: Default::default(),
            framing: None,
        }
    }

    /// Un tour (`HubSceneUpdate` dans `ReadyScreenStep`, puis le dessin) : le présentoir, le
    /// fond de l'arène quand sa tâche passe, le panneau et l'icône, la description tapée, la 3D.
    pub fn tour(&mut self, art: &ReadyTopArt, frames: i32) {
        self.tour_swapping(art, None, frames);
    }

    /// [`ReadyTop::tour`], quand le tour pose une autre arène `next` sur le plateau
    /// (`HubSceneSwapShownPartReset`, puis `GarageInfoWritePartText` : le choix de l'arène de la
    /// borne) `[CRA][code lu ; CONFIRMÉ EXP-073 : captures de free_quit, free_custom]`.
    ///
    /// Image : on change l'objet sur le plateau tournant, et son étiquette.
    ///
    /// - `next.1` vrai : l'arène est posée **avant** `HubSceneUpdate` (l'appel différé qui
    ///   montre l'arène tirée par *Random Select*) ; faux : **après** (un déplacement du cadre,
    ///   `ArenaSelectApplyInput`, lu en fin de tour) : le plateau de ce tour est encore l'ancien.
    /// - Le nom et la description de la nouvelle arène sont écrits à ce tour, mais leurs lettres
    ///   ne sont recopiées en mémoire vidéo qu'au VBlank : l'image de ce tour montre encore
    ///   l'ancien texte.
    pub fn tour_swapping(
        &mut self,
        art: &ReadyTopArt,
        next: Option<(&ReadyTopArt, bool)>,
        frames: i32,
    ) {
        // Les lettres écrites au tour d'avant par un changement d'arène arrivent.
        let renamed = self.obj_next.take().is_some_and(|obj| {
            self.memory.obj = obj;
            true
        });
        let shown = match next {
            Some((next, true)) => {
                self.view.swap_arena_reset(next.bounds);
                self.framing = None;
                next
            }
            _ => art,
        };
        let ran = self.view.tour(frames).ran;
        if std::mem::replace(
            &mut self.back_pending,
            ran == Some((hadron_sim::part_view::Job::TableBg, true)),
        ) {
            let colors: Vec<u8> = shown
                .back
                .palette
                .iter()
                .flat_map(|c| c.to_le_bytes())
                .collect();
            hadron_assets::place_back(
                &mut self.memory.bg,
                &mut self.memory.palette,
                &shown.back.tiles,
                &shown.back.map,
                &colors,
            );
        }
        self.view_drawn = self.view.clone();
        // Au large, le cadrage de la nouvelle arène se prend à son premier dessin : au tour suivant
        // si ce tour montre encore l'ancienne.
        let mut reframe = false;
        let table = &shown.table;
        let list = table.draw_list(&self.view_drawn);
        let art = match next {
            Some((next, before)) => {
                if !before {
                    self.view.swap_arena_reset(next.bounds);
                    reframe = true;
                }
                // L'image de ce tour montre encore l'ancienne description, avec ses lettres
                // du tour d'avant.
                if self.memory_typed != self.typed
                    && let Some(canvas) = self.text.current(crate::items_scene::bottom_text::INK)
                {
                    canvas.print_typed(
                        &mut self.memory.obj,
                        &art.font,
                        &art.description,
                        crate::text::Pitch::Proportional,
                        self.typed,
                    );
                }
                let mut obj = self.memory.obj.clone();
                crate::items_scene::write_part_text_with_icons(
                    &mut self.text,
                    &mut obj,
                    &next.font,
                    &next.icons,
                    &next.name,
                );
                (self.typed, self.memory_typed) = (0, 0);
                self.obj_next = Some(obj);
                next
            }
            None => art,
        };
        // `GarageInfoSpritesDraw`, puis l'icône en tête (`VersusStartDrawIfLoaded`, avant).
        let mut oam = self.drawn.0.clone();
        let oam = &mut oam;
        self.panel.step_draw(&art.info_obj, oam);
        if self.start_icon
            && let Some(cell) = art.start.cells.cells.first()
        {
            use crate::battle_data_scene::panel;
            use hadron_assets::ready_screen::start_icon;
            oam.prepend_cell(
                panel::OAM,
                cell,
                start_icon::AT,
                start_icon::TILE_OFFSET,
                (start_icon::PALETTE_AT / 0x20) as u16,
            );
        }
        // La description avance (`TextUpperUpdate`), mais les lettres sont recopiées au VBlank :
        // l'image montre celles du tour d'avant ; la description finie, ses dernières lettres
        // arrivent donc un tour après.
        let before = self.typed;
        let obj = self.obj_next.as_mut().unwrap_or(&mut self.memory.obj);
        crate::items_scene::type_description(
            &mut self.text,
            obj,
            &art.font,
            &art.description,
            &mut self.typed,
        );
        if (before != self.typed || self.memory_typed != before)
            && let Some(canvas) = self.text.current(crate::items_scene::bottom_text::INK)
        {
            canvas.print_typed(
                obj,
                &art.font,
                &art.description,
                crate::text::Pitch::Proportional,
                before,
            );
            self.memory_typed = before;
        }
        self.text.build_oam(oam);
        let drawn = (oam.clone(), self.view.table.bg_scroll());
        self.shown = std::mem::replace(&mut self.drawn, drawn);
        self.oam_before = std::mem::replace(&mut self.memory.oam, self.shown.0.clone());
        // Les sprites du texte partent avec ses lettres (`TextUpperFlushOam`, `0x0201A6E0`) : dès
        // la première image, l'icône d'un nom neuf est à sa place `[CRA][code lu ; CONFIRMÉ
        // EXP-074 : icons_kiosk]`.
        if renamed {
            use crate::items_scene::bottom_text::{FIRST_OAM, OAM_COUNT};
            let text = FIRST_OAM..FIRST_OAM + OAM_COUNT;
            self.oam_before.entries[text.clone()].copy_from_slice(&self.memory.oam.entries[text]);
        }
        self.layer_before = self.layer.take();
        self.layer = Some(table.render(&mut self.renderer, &list));
        if self.framing.is_none() {
            self.framing = crate::items_scene::seen_box(&list).map(crate::shop_wide::ready_arena);
        }
        if reframe {
            self.framing = None;
        }
    }

    /// La description de l'arène `art` montrée, jusqu'où elle est écrite.
    pub fn typed_text(&self, art: &ReadyTopArt) -> String {
        crate::text::typed_part(&art.description, self.typed)
    }

    /// L'arène au large (13.6), sous son HUD : sur son ciel élargi, à droite du menu.
    pub fn wide_shot(&self, brightness: i32) -> (Vec<u8>, crate::hd::Recipe) {
        use crate::items_scene::bottom_registers::BG_CONTROL;
        let m = &self.memory;
        let scroll = self.view_drawn.table.bg_scroll() as u16;
        let mut showcase = self.showcase.borrow_mut();
        let back = showcase.shown(&m.bg, &m.palette, BG_CONTROL, scroll, 512);
        let scene = self.layer.as_ref().and_then(|l| l.hd.as_ref());
        let window = self.framing.unwrap_or(crate::shop_wide::FULL);
        crate::shop_wide::shot(&[], &window, &back, scene, brightness)
    }

    /// L'écran du haut en RGBA (256 × 192), avec la luminosité `brightness` ; BG1 défile avec
    /// le plateau (`TurntableScrollBg`). La 3D : celle du tour d'avant à la première image du
    /// tour, celle du tour à la seconde (`first` faux : l'échange de tampons a pris effet).
    pub fn image(&self, brightness: i32, first: bool) -> Vec<u8> {
        self.image_shot(brightness, first).0
    }

    /// Comme [`Self::image`], avec la recette haute définition de l'écran (13.5).
    pub fn image_shot(&self, brightness: i32, first: bool) -> (Vec<u8>, crate::hd::Recipe) {
        use crate::items_scene::bottom_registers as r;
        use hadron_raster::engine2d::{Affine, Registers, Unit};
        let identity = Affine {
            pa: 0x100,
            pd: 0x100,
            ..Affine::default()
        };
        let mut hofs = [0u16; 4];
        hofs[1] = self.shown.1 as u16;
        // (La première image d'un tour où l'OAM change : rare, la mémoire est recopiée.)
        let late;
        let memory = if first && self.oam_before.entries != self.memory.oam.entries {
            late = EngineMemory {
                oam: self.oam_before.clone(),
                ..self.memory.clone()
            };
            &late
        } else {
            &self.memory
        };
        memory.image_with_shot(
            Unit::A,
            Registers {
                dispcnt: r::DISPCNT,
                bgcnt: r::BG_CONTROL,
                hofs,
                affine: [identity, identity],
                bldcnt: r::BLDCNT,
                bldalpha: r::BLDALPHA,
                ..Registers::default()
            },
            brightness,
            if first {
                self.layer_before.as_ref()
            } else {
                self.layer.as_ref()
            },
        )
    }
}

/// Un passage par l'écran d'avant-combat dans `--game` : la logique et les deux écrans, tour par
/// tour (un tour = deux images).
pub struct ReadySession {
    pub ready: Ready,
    bottom: ReadyBottom,
    top: ReadyTop,
}

impl ReadySession {
    /// L'écran au mode 1 (le combat libre), le curseur sur `back_on` s'il revient d'un bouton.
    pub fn new(art: &ReadyArt, top_art: &ReadyTopArt, back_on: Option<i32>) -> Self {
        Self::with_mode(art, top_art, 1, back_on)
    }

    /// L'écran au mode `mode` de la demande (1 le combat libre, 4 l'arcade : la rangée de trois
    /// boutons, *Garage*, *Score*, *Enemy*, sur la carte `bg3_s_topC`).
    pub fn with_mode(
        art: &ReadyArt,
        top_art: &ReadyTopArt,
        mode: i32,
        back_on: Option<i32>,
    ) -> Self {
        let ready = Ready::new(mode, back_on);
        let mut bottom = ReadyBottom::new(art);
        // décision : la page 1 sans *Quit* (le mode 3, le jeu sans fil, hors du projet) prendrait
        // `bg3_s_topA`.
        if ready.page == 1 {
            art.bg
                .place_map(&mut bottom.memory.bg, maps::BG3_TOP_C, true);
        }
        Self {
            ready,
            bottom,
            top: ReadyTop::new(top_art),
        }
    }

    /// Un tour avec les touches appuyées `pressed` (bits de la manette), `frames` les images du
    /// tour (`FramesSinceLastTick` : 2, sauf aux tours irréguliers d'un relevé) ; le résultat
    /// posé par le fondu de sortie (`ReadyScreenCollectResult` : 1 *Battle*, 3 *Quit*,
    /// 4 *Garage*, 5 *Enemy*), une fois là.
    pub fn tour(
        &mut self,
        art: &ReadyArt,
        top_art: &ReadyTopArt,
        pressed: u16,
        frames: i32,
    ) -> Option<i32> {
        self.ready.step(pressed, frames);
        self.bottom.tour(&self.ready, art, frames);
        self.top.tour(top_art, frames);
        (self.ready.result != 0).then_some(self.ready.result)
    }

    /// La jauge de Fusion pure de la série sur le panneau, si elle n'y est pas déjà.
    pub fn ensure_soul(&mut self, art: &Arc<SurviveHudArt>, rate: i32, allowed: bool) {
        if self.bottom.soul.is_none() {
            self.bottom.set_soul(art.clone(), rate, allowed);
        }
    }

    /// L'écran au large (13.6, maquette A1), sous son HUD ; en bas, celui de la DS.
    pub fn wide_shots(&self) -> crate::garage_scene::Shots {
        let (top, hd) = self.top.wide_shot(self.bottom.brightness());
        ((top, self.bottom.image()), [hd, None])
    }

    /// Ce que le HUD au large montre de ce tour.
    pub fn hud_values(
        &self,
        art: &ReadyArt,
        top_art: &ReadyTopArt,
    ) -> crate::garage_hud::GarageHudValues {
        use crate::garage_hud::ReadyWord;
        use hadron_sim::ready::choice;
        let r = &self.ready;
        let mut row = vec![
            (choice::GARAGE, ReadyWord::Garage),
            (choice::ENEMY, ReadyWord::Enemy),
        ];
        if r.page == 1 {
            row.insert(1, (choice::HIDDEN, ReadyWord::Score));
        }
        let asked = r.state == choice::QUESTION && r.message;
        crate::garage_hud::GarageHudValues {
            ready: Some(crate::garage_hud::ReadyValues {
                row,
                chosen: r.index + 1,
                pressed: r.delayed.is_some(),
                soul: (self.bottom.soul.as_ref()).map(|s| (s.rate as f32 / 256.0, s.allowed)),
                name: top_art.name.clone(),
                text: self.top.typed_text(top_art),
                question: asked.then(|| (art.texts.question.clone(), r.question != 0)),
            }),
            light: 1.0 - self.bottom.brightness().unsigned_abs() as f32 / 16.0,
            ..Default::default()
        }
    }

    /// Les deux écrans (haut, bas) du dernier tour, à sa première image ou à sa seconde.
    pub fn images(&self, first: bool) -> (Vec<u8>, Vec<u8>) {
        self.images_hd(first).0
    }

    /// Comme [`Self::images`], avec la recette haute définition du haut (le présentoir, 13.5).
    pub fn images_hd(&self, first: bool) -> crate::garage_scene::Shots {
        let (top, hd) = self.top.image_shot(self.bottom.brightness(), first);
        ((top, self.bottom.image()), [hd, None])
    }
}
