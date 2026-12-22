//! Le choix de l'arène du combat libre de la borne dans le client (12.5, L3a, EXP-073) : le
//! dessin des deux écrans autour de la logique `hadron_sim::arena_select` `[CRA][code lu ;
//! CONFIRMÉ états 2D et captures, traces/teleport/free_*/]`.
//!
//! Image : un présentoir. En haut (moteur A), l'arène sous le cadre tourne sur son plateau,
//! avec son nom et sa description : c'est l'écran d'informations des arènes, celui de l'écran
//! d'avant-combat ([`ReadyTop`]), sans l'icône START. En bas (moteur B), quatre calques : le
//! décor, le bandeau de l'invite, le présentoir des vignettes et la boîte des messages (ces
//! deux-là s'ouvrent en grandissant) ; par-dessus, le cadre, les vignettes, *Back* et *Confirm*.

use std::collections::HashMap;

use hadron_assets::{ArenaSelectArt, arena_vram};
use hadron_formats::Font;
use hadron_raster::engine2d::{Affine, Registers, Unit};
use hadron_rom::Rom;
use hadron_sim::Rand;
use hadron_sim::adventure::Pad;
use hadron_sim::arena_select::{ArenaSelect, Text};

use crate::cell_anim::CellAnimation;
use crate::garage_scene::{EngineMemory, draw, top_text};
use crate::hud2d::{Oam, affine_matrices, scroll_thumb};
use crate::ready_scene::{ReadyTop, ReadyTopArt};
use crate::text::Pitch;
use crate::text_layer::{TextBox, TextLayer};

/// Les registres du moteur B, relevés (`traces/teleport/free_quit/probe2d/free_*/etat.txt`).
mod registers {
    /// Mode 2, palettes étendues, BG0, BG1 et les sprites (`SetVisibleLayersB(0x13)`) ; BG2 et
    /// BG3 s'y ajoutent quand leur zoom les ouvre.
    pub const DISPCNT: u32 = 0xC021_1312;
    /// La fenêtre des sprites, allumée avec le bandeau (`SetWindowsEnableB(4)`).
    pub const OBJ_WINDOW: u32 = 0x8000;
    pub const BGCNT: [u16; 4] = [0x1883, 0x1991, 0x5A12, 0x5B10];
    /// Dans la fenêtre des sprites, les sprites sont cachés (`0x2F`) ; dehors, tout se voit.
    pub const WININ: u16 = 0x3F3F;
    pub const WINOUT: u16 = 0x2F3F;
    pub const BLD: (u16, u16) = (0x314E, 0x0808);
}

/// Les cellules de la feuille `obj_s` (`ArenaSelect…Init`).
mod cells {
    /// L'ascenseur : sa cellule, sa place, sa longueur en pixels.
    pub const SCROLL_THUMB: (usize, i32, i32, i32) = (0xD, 240, 48, 0x78);
    /// Le bandeau : deux caches de la fenêtre des sprites, de part et d'autre de l'invite.
    pub const BANNER: (usize, [(i32, i32); 2]) = (0xF, [(0, 8), (172, 8)]);
}

/// La case `n` (0 à 5) de la fenêtre : son centre (`ArenaSelectThumbsInit`, table `0x020AF9A0`
/// du cadre).
const fn cell_at(n: i32) -> (i32, i32) {
    (56 + 72 * (n % 3), 80 + 56 * (n / 3))
}

/// Les messages système de l'écran : l'invite, l'annonce, la question.
const PROMPT: usize = 0x167;
const DECIDED: usize = 0x16A;
const QUIT_ASK: usize = 0x7A;
/// La boîte de l'invite (`ArenaSelectTextPrompt`).
const PROMPT_BOX: TextBox = TextBox {
    x: 0x10,
    y: 8,
    width: 0x98,
    height: 0x10,
};

/// Ce que l'écran lit dans la ROM.
pub struct ArenaSelectArtSet {
    pub art: ArenaSelectArt,
    pub font: Font,
    /// Les couleurs de la police (`msg/font.lz/font.NCLR`).
    pub font_colors: Vec<u8>,
    /// Les messages de `msg_system`, développés.
    pub system: Vec<String>,
    /// L'écran du haut de chaque arène (les cases, et celles que *Random Select* peut tirer).
    // décision : toutes lues à l'ouverture (trois au jour 10, rapide) ; une lecture à la demande ne
    // servirait que si une partie aux 49 arènes ouvrait l'écran trop lentement.
    pub tops: HashMap<String, ReadyTopArt>,
    /// Les vignettes des cases, pour le HUD au large (13.6).
    thumbs: std::sync::Arc<crate::items_scene::ItemThumbs>,
}

impl ArenaSelectArtSet {
    /// Les images de l'écran `screen` (ses cases et son tirage disent quelles arènes lire).
    pub fn load(rom: &Rom, screen: &ArenaSelect) -> anyhow::Result<Self> {
        let texts = hadron_assets::ready_screen::load_ready_texts(rom)?;
        let cells = screen.cells.iter().map(|c| c.file.as_str());
        let mut tops = HashMap::new();
        for file in cells
            .clone()
            .chain(screen.random.iter().map(String::as_str))
        {
            if !tops.contains_key(file) {
                tops.insert(file.to_owned(), ReadyTopArt::load(rom, file, &texts)?);
            }
        }
        let thumbs = cells
            .clone()
            .map(|file| Ok((file.to_owned(), crate::hud_wide::arena_thumb(rom, file)?)))
            .collect::<anyhow::Result<_>>()?;
        Ok(Self {
            thumbs: std::sync::Arc::new(thumbs),
            art: hadron_assets::load_arena_select_art(rom, cells)?,
            system: hadron_formats::read_messages(&hadron_assets::plain_file(
                rom,
                "msg/msg_system.cbmg",
            )?)?
            .iter()
            .map(|m| hadron_assets::expand_message_codes(&m.raw))
            .collect(),
            font: texts.font,
            font_colors: texts.font_colors,
            tops,
        })
    }

    fn message(&self, n: usize) -> &str {
        self.system.get(n).map_or("", String::as_str)
    }
}

/// Ce qu'un tour laisse aux registres du bas : la luminosité, `DISPCNT`, les matrices de BG2 et
/// BG3, le défilement vertical de BG1.
type Shown = (i32, u32, [Affine; 2], u16);

fn shown_of(s: &ArenaSelect) -> Shown {
    let base = registers::DISPCNT | if s.banner { registers::OBJ_WINDOW } else { 0 };
    let (dispcnt, affine) = crate::garage_data_screens::moving(&s.bg, base);
    // (`ArenaSelectBg1ScrollReset` : le bandeau part replié, à 0x20.)
    let scroll = s.bg.scrolled[1].unwrap_or(0x20) as u16;
    (s.fade.value >> 12, dispcnt, affine, scroll)
}

/// Les six vignettes de la page de `screen` dans la mémoire du bas (`ArenaSelectThumbLoad`).
fn place_page(set: &ArenaSelectArtSet, screen: &ArenaSelect, bottom: &mut EngineMemory) {
    for n in 0..6 {
        if let Some(cell) = screen.cells.get(screen.scroll as usize * 3 + n) {
            set.art
                .place_thumb(&cell.file, n, &mut bottom.obj, &mut bottom.obj_ext);
        }
    }
}

/// L'écran du choix de l'arène.
pub struct ArenaSelectScene {
    pub screen: ArenaSelect,
    top: ReadyTop,
    /// L'arène que l'écran du haut montre.
    top_shown: String,
    bottom: EngineMemory,
    text: TextLayer,
    written: Text,
    /// L'animation du cadre et la pose qu'elle suit.
    frame: Option<CellAnimation>,
    posed: u32,
    /// L'animation de chaque flèche (haut, bas) et la pose qu'elle suit.
    arrows: [(Option<CellAnimation>, u32); 2],
    /// La première rangée des vignettes chargées ; vrai : elles arrivent au tour suivant.
    page: i32,
    page_pending: bool,
    /// Ce que le tour a dessiné (l'OAM du bas) et ses registres : montrés au tour suivant (le
    /// jeu les recopie après l'attente du VBlank).
    drawn: Oam,
    pending: Shown,
    shown: Shown,
}

impl ArenaSelectScene {
    /// L'écran ouvert (`ArenaSelectInit`) : les fonds posés, le haut ouvert sur la case 0.
    pub fn new(set: &ArenaSelectArtSet, screen: ArenaSelect) -> Self {
        let mut bottom = EngineMemory::new(0x20000);
        set.art.place(
            &mut bottom.bg,
            &mut bottom.obj,
            &mut bottom.palette,
            &mut bottom.bg_ext,
            &mut bottom.obj_ext,
        );
        let at = 0x200 + 32 * usize::from(top_text::PALETTE);
        let n = set.font_colors.len().min(0x400 - at);
        bottom.palette[at..at + n].copy_from_slice(&set.font_colors[..n]);
        // (`ArenaSelectInit` : la première page, là dès la première image.)
        place_page(set, &screen, &mut bottom);
        let shown = shown_of(&screen);
        Self {
            top: ReadyTop::without_icon(&set.tops[&screen.shown]),
            top_shown: screen.shown.clone(),
            page: screen.scroll,
            screen,
            bottom,
            text: TextLayer::new(
                top_text::FIRST_OAM,
                top_text::OAM_COUNT,
                top_text::FIRST_TILE,
                top_text::PALETTE,
            ),
            written: Text::None,
            frame: None,
            posed: 0,
            arrows: [(None, 0), (None, 0)],
            page_pending: false,
            drawn: Oam::default(),
            pending: shown,
            shown,
        }
    }

    /// Un tour de `frames` images (`ArenaSelectStep`, puis `ArenaSelectDraw`) ; rend le résultat
    /// quand l'écran finit (1 une arène choisie, 2 la sortie).
    pub fn tour(
        &mut self,
        set: &ArenaSelectArtSet,
        pad: &mut Pad,
        frames: i32,
        rand: &mut Rand,
    ) -> Option<i32> {
        if std::mem::take(&mut self.page_pending) {
            place_page(set, &self.screen, &mut self.bottom);
        }
        self.screen.step(pad, frames, rand);
        let s = &self.screen;
        // Le haut. L'arène tirée par *Random Select* est posée par l'appel différé, avant
        // `HubSceneUpdate` ; celle d'un déplacement du cadre, après (l'état vient en dernier).
        let next = (s.shown != self.top_shown).then(|| (&set.tops[&s.shown], !s.draws.is_empty()));
        self.top
            .tour_swapping(&set.tops[&self.top_shown], next, frames);
        self.top_shown.clone_from(&s.shown);
        // Les vignettes d'une nouvelle page (`ArenaSelectPageFill`) : chargées à ce tour, elles
        // ne sont recopiées en mémoire vidéo qu'au VBlank : l'image de ce tour montre encore
        // les anciennes `[CRA][CONFIRMÉ EXP-073 : captures de free_many]`.
        if self.page != s.scroll {
            self.page = s.scroll;
            self.page_pending = true;
        }
        // Le texte du bas : l'invite dans sa boîte, l'annonce ou la question au milieu.
        if s.text != self.written {
            self.written = s.text;
            let (text, obj) = (&mut self.text, &mut self.bottom.obj);
            match s.text {
                Text::None => crate::garage_list::clear_list_texts(text, obj),
                Text::Prompt => {
                    crate::garage_list::clear_list_texts(text, obj);
                    text.priority = 0;
                    text.set_box(PROMPT_BOX);
                    text.open_next(obj);
                    if let Some(canvas) = text.current(top_text::INK) {
                        canvas.print(obj, &set.font, set.message(PROMPT), Pitch::Proportional);
                    }
                }
                Text::Decided | Text::QuitAsk => {
                    let message = set.message(if s.text == Text::Decided {
                        DECIDED
                    } else {
                        QUIT_ASK
                    });
                    let lines = message.lines().count().max(1) as i32;
                    crate::garage_list::write_message_box(text, obj, &set.font, message, lines);
                }
            }
        }
        // Les sprites, dans l'ordre d'`ArenaSelectSpritesDrawAll` : le bandeau, le cadre, les
        // boutons, l'ascenseur, les vignettes.
        let mut oam = self.drawn.clone();
        oam.begin(0, top_text::FIRST_OAM);
        let obj = &set.art.obj;
        if s.banner
            && let Some(cell) = obj.cells.cells.get(cells::BANNER.0)
        {
            for (x, y) in cells::BANNER.1 {
                oam.draw_cell(cell, x, y);
            }
        }
        // Chaque montre du cadre relance son animation (`ArenaSelectCursorShow`).
        if s.frame_posed != self.posed {
            self.posed = s.frame_posed;
            self.frame = obj.sequences.first().map(|seq| {
                let mut a = CellAnimation::new(seq);
                a.start(0x1000);
                a
            });
        }
        if s.ui_shown
            && let Some(anim) = self.frame.as_mut()
        {
            anim.step(frames << 12);
            let (x, y) = cell_at(s.row * 3 + s.column);
            if let Some(cell) = obj.cells.cells.get(usize::from(anim.placement.cell)) {
                oam.draw_cell(cell, x, y);
            }
        }
        // Les deux flèches (`ArenaSelectArrowsDraw`) : chaque pose relance sa séquence (repos,
        // appui, tenue : `up_idol` est la séquence 1, `down_idol` la 4), qui déplace la cellule.
        for (k, arrow) in s.arrows.iter().enumerate() {
            let (anim, posed) = &mut self.arrows[k];
            if arrow.posed != *posed || anim.is_none() {
                *posed = arrow.posed;
                let sequence = [1, 4][k] + usize::from(arrow.anim);
                *anim = obj.sequences.get(sequence).map(|seq| {
                    let mut a = CellAnimation::new(seq);
                    a.start(0x1000);
                    a
                });
            }
            if arrow.sprite.shown()
                && let Some(anim) = anim.as_mut()
            {
                anim.step(frames << 12);
                let mut sprite = arrow.sprite;
                sprite.pos.0 += i32::from(anim.placement.x) << 12;
                sprite.pos.1 += i32::from(anim.placement.y) << 12;
                draw(&mut oam, obj, &sprite, usize::from(anim.placement.cell), 0);
            }
        }
        for b in [&s.back, &s.confirm] {
            if b.shown() {
                draw(&mut oam, obj, b, b.cell as usize, 0);
            }
        }
        if s.ui_shown
            && let Some(cell) = obj.cells.cells.get(cells::SCROLL_THUMB.0)
        {
            let (_, x, y, length) = cells::SCROLL_THUMB;
            let (scale, pos) = scroll_thumb(s.rows, 2, s.scroll, length);
            let (inverse, direct) = affine_matrices(0, 0x1000, scale);
            let group = oam.add_group(inverse);
            if group != crate::hud2d::NO_GROUP {
                oam.draw_cell_matrix_normal_size(cell, x, y + pos, direct, group);
            }
        }
        if s.thumbs_shown {
            for n in 0..6 {
                let Some(thumb) = s
                    .cells
                    .get(s.scroll as usize * 3 + n)
                    .and_then(|c| set.art.thumbs.get(&c.file))
                else {
                    continue;
                };
                let Some(cell) = thumb.cells.cells.first() else {
                    continue;
                };
                // (`SpriteObjCellToOam` : les tuiles de la case ; `CellSetObjPalette` : son rang.)
                let mut cell = cell.clone();
                let tile = (arena_vram::thumb_tiles(n) / 128) as u16;
                for o in &mut cell.objs {
                    let a2 = o.attributes[2];
                    o.attributes[2] = (a2 & 0x0C00)
                        | ((a2 & 0x3FF) + tile) & 0x3FF
                        | (arena_vram::thumb_palette(n) as u16) << 12;
                }
                let (x, y) = cell_at(n as i32);
                oam.draw_cell(&cell, x, y);
            }
        }
        oam.finish();
        self.text.build_oam(&mut oam);
        // Ce tour sera montré au suivant.
        self.bottom.oam = std::mem::replace(&mut self.drawn, oam);
        self.shown = std::mem::replace(&mut self.pending, shown_of(s));
        (s.result != 0).then_some(s.result)
    }

    /// L'écran au large (13.6, maquette B1), sous son HUD : l'arène visée à droite des vignettes ; en
    /// bas, celui de la DS.
    pub fn wide_shots(&self) -> crate::garage_scene::Shots {
        let (top, hd) = self.top.wide_shot(self.shown.0);
        ((top, self.images(false).1), [hd, None])
    }

    /// Ce que le HUD au large montre de ce tour.
    pub fn hud_values(&self, set: &ArenaSelectArtSet) -> crate::garage_hud::GarageHudValues {
        use hadron_sim::arena_select::state;
        let s = &self.screen;
        let top = &set.tops[&self.top_shown];
        let asked = s.state == state::QUIT_ASK && s.text == Text::QuitAsk;
        crate::garage_hud::GarageHudValues {
            arenas: Some(crate::garage_hud::ArenasValues {
                files: s.cells.iter().map(|c| c.file.clone()).collect(),
                thumbs: set.thumbs.clone(),
                line: s.cell(),
                top: s.wide_top.max(0) as usize,
                name: top.name.clone(),
                text: (!top.description.is_empty()).then(|| self.top.typed_text(top)),
                prompt: set.message(PROMPT).to_owned(),
                decided: (s.text == Text::Decided).then(|| set.message(DECIDED).to_owned()),
                question: asked.then(|| (set.message(QUIT_ASK).to_owned(), !s.no)),
            }),
            light: 1.0 - self.shown.0.unsigned_abs().min(16) as f32 / 16.0,
            ..Default::default()
        }
    }

    /// Les deux écrans (haut, bas) du dernier tour, RGBA, à sa première image ou à sa seconde
    /// (la 3D du haut change à la seconde).
    pub fn images(&self, first: bool) -> (Vec<u8>, Vec<u8>) {
        self.images_hd(first).0
    }

    /// Comme [`Self::images`], avec la recette haute définition du haut (le plateau, 13.5).
    pub fn images_hd(&self, first: bool) -> crate::garage_scene::Shots {
        use registers::*;
        let (brightness, dispcnt, affine, scroll) = self.shown;
        let mut vofs = [0u16; 4];
        vofs[1] = scroll;
        let bottom = self.bottom.image_with(
            Unit::B,
            Registers {
                dispcnt,
                bgcnt: BGCNT,
                vofs,
                affine,
                winin: WININ,
                winout: WINOUT,
                bldcnt: BLD.0,
                bldalpha: BLD.1,
                ..Registers::default()
            },
            brightness,
            None,
        );
        let (top, hd) = self.top.image_shot(brightness, first);
        ((top, bottom), [hd, None])
    }
}
