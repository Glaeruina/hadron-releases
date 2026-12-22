//! L'écran FREE BATTLE du combat libre de la borne dans le client (12.5, L3b, EXP-073) : le
//! dessin des deux écrans autour de la logique `hadron_sim::free_setup` `[CRA][code lu ;
//! CONFIRMÉ états 2D et captures, traces/teleport/free_*/]`.
//!
//! Image : deux étagères, une par écran. Celle du bas (moteur A, l'écran tactile) est celle
//! que l'on règle : le CPU ROBO d'abord, avec ses cinq pièces et ses trois réglages ; R les
//! échange, et les quatre fonds glissent. Par-dessus, des sprites : le titre, les étiquettes
//! des étagères (elles suivent leur fond), les icônes des rangées, le curseur, les couvercles
//! des réglages quand le CPU est éteint, et quatre boutons qui montent du bord.

use std::collections::HashMap;

use hadron_assets::FreeSetupArt;
use hadron_formats::Font;
use hadron_raster::engine2d::{Registers, Unit};
use hadron_rom::Rom;
use hadron_sim::Rand;
use hadron_sim::adventure::Pad;
use hadron_sim::free_setup::{FreeSetup, places};
use hadron_sim::garage::top::Sprite;

use crate::cell_anim::CellAnimation;
use crate::garage_scene::{EngineMemory, GarageAssets, GarageSession, Shots, draw, top_text};
use crate::hud2d::Oam;
use crate::items_scene::bottom_text;
use crate::text_layer::{TextBox, TextLayer};

/// Les registres des deux moteurs, relevés (`traces/teleport/free_custom/probe2d/free_61602`).
mod registers {
    /// Le bas (moteur A) : mode 0, les quatre fonds et les sprites, la palette standard des
    /// fonds ; BG1 et BG2 sont les étagères, hautes de deux écrans.
    pub const DISPCNT_BOTTOM: u32 = 0x8021_1F10;
    pub const BGCNT_BOTTOM: [u16; 4] = [0x1F83, 0x9D8D, 0x9B8E, 0x1A8C];
    /// Le haut (moteur B) : BG0, BG1, BG2 et les sprites, palettes étendues.
    pub const DISPCNT_TOP: u32 = 0xC021_1710;
    pub const BGCNT_TOP: [u16; 4] = [0x1883, 0x9991, 0x9B92, 0x5B10];
    pub const BLD: (u16, u16) = (0x3946, 0x0808);
}

/// Les cellules de la feuille `free/obj.lz` (`FreeBattle…Init`).
mod cells {
    /// Le titre « FREE BATTLE », en haut.
    pub const TITLE: (usize, i32, i32) = (0, 128, 8);
    /// Les quatre étiquettes des étagères : leurs cellules, leur place sur leur fond (les deux
    /// premières sur l'étagère du CPU, BG2 ; les deux autres sur la mienne, BG1).
    pub const LABELS: [(usize, i32, i32); 4] = [
        (0x1C, 20, 24),
        (0x1D, 20, 64),
        (0x1E, 20, 60),
        (0x1F, 20, 100),
    ];
    /// Une étiquette sortie de l'écran est retenue à ces hauteurs.
    pub const LABEL_Y: (i32, i32) = (-24, 216);
    /// L'icône de la rangée `k` : en bas (`+ 1` sous le curseur), en haut.
    pub const fn row_bottom(k: i32) -> i32 {
        3 * k + 4
    }
    pub const fn row_top(k: i32) -> i32 {
        3 * k + 6
    }
    /// Le couvercle d'un réglage.
    pub const COVER: usize = 0x2C;
}

/// Les textes des trois réglages (messages système) : POW, RNG, OPR.
const SETTING_MESSAGES: [usize; 3] = [0x70, 0x74, 0x77];
/// Les encres : une pièce que la partie n'a pas, le texte courant, un réglage du CPU éteint.
const INK_FOREIGN: u8 = 5;
const INK: u8 = 8;
const INK_OFF: u8 = 9;
/// Les genres des cinq pièces dans les catalogues du programme.
const GENRES: [u32; 5] = [5, 8, 9, 10, 11];

/// Ce que l'écran lit dans la ROM.
pub struct FreeSetupArtSet {
    pub art: FreeSetupArt,
    pub font: Font,
    /// Les couleurs de la police (`msg/font.lz/font.NCLR`).
    pub font_colors: Vec<u8>,
    /// Les icônes en ligne des noms.
    pub icons: Vec<u8>,
    /// Les messages de `msg_system`, développés.
    pub system: Vec<String>,
    /// Le nom affiché de chaque pièce, par emplacement puis par nom de fichier.
    pub names: [HashMap<String, String>; 5],
    /// Les images du Garage : ses listes de *Customize* et sa vitrine 3D sont celles des
    /// listes de pièces de cet écran.
    pub garage: GarageAssets,
}

impl FreeSetupArtSet {
    /// Les images de l'écran, pour la partie de la sauvegarde `save`.
    pub fn load(rom: &std::sync::Arc<Rom>, save: &hadron_formats::Save) -> anyhow::Result<Self> {
        let garage = GarageAssets::load(rom, save)?;
        let rom: &Rom = rom;
        let texts = hadron_assets::ready_screen::load_ready_texts(rom)?;
        let mut names: [HashMap<String, String>; 5] = Default::default();
        for (slot, genre) in GENRES.into_iter().enumerate() {
            for row in hadron_assets::catalog_rows(rom, genre, &[2; 256])? {
                names[slot].insert(row.file, row.name);
            }
        }
        Ok(Self {
            art: hadron_assets::load_free_setup_art(rom)?,
            system: hadron_formats::read_messages(&hadron_assets::plain_file(
                rom,
                "msg/msg_system.cbmg",
            )?)?
            .iter()
            .map(|m| hadron_assets::expand_message_codes(&m.raw))
            .collect(),
            font: texts.font,
            font_colors: texts.font_colors,
            icons: texts.icons,
            names,
            garage,
        })
    }
}

/// Ce qu'un tour laisse aux registres : la luminosité et le défilement vertical de BG1 et BG2
/// de chaque écran (bas, haut).
type Shown = (i32, [[i32; 2]; 2]);

fn shown_of(s: &FreeSetup) -> Shown {
    (s.fade.value >> 12, s.scrolls())
}

/// L'écran FREE BATTLE.
pub struct FreeSetupScene {
    pub screen: FreeSetup,
    /// Le bas (moteur A) et le haut (moteur B).
    bottom: EngineMemory,
    top: EngineMemory,
    /// Les textes du bas et du haut, et ce qui en est écrit.
    texts: [TextLayer; 2],
    redraws: [u32; 2],
    text_on: bool,
    /// La mémoire des sprites du tour suivant de chaque écran (bas, haut) : les lettres écrites
    /// à ce tour.
    obj_next: [Option<Vec<u8>>; 2],
    /// L'animation du curseur et la pose qu'elle suit.
    cursor: Option<CellAnimation>,
    posed: u32,
    /// Ce que le tour a dessiné (les deux OAM : bas, haut) et ses registres : montrés au tour
    /// suivant.
    drawn: (Oam, Oam),
    pending: Shown,
    shown: Shown,
    /// Une liste de pièces ouverte : la séance du Garage qui la dessine, et ses deux images
    /// de ce tour (haut, bas), dans la convention de cet écran : la première image montre la
    /// fin du tour d'avant, la seconde ce tour avec sa 3D.
    list: Option<Box<GarageSession>>,
    list_images: [Shots; 2],
    list_last: Shots,
    /// Le décor et le titre seuls, pour l'écran au large (13.6).
    wide: EngineMemory,
    /// Le corps pour lequel les points visés de la vitrine ont été calculés.
    aimed: Option<usize>,
}

impl FreeSetupScene {
    /// L'écran ouvert (`FreeBattleScreenInit`) : les fonds et les sprites posés.
    pub fn new(set: &FreeSetupArtSet, screen: FreeSetup) -> Self {
        let (mut bottom, mut top) = (EngineMemory::new(0x10000), EngineMemory::new(0x20000));
        set.art.place_bottom(
            &mut bottom.bg,
            &mut bottom.obj,
            &mut bottom.palette,
            &mut bottom.obj_ext,
        );
        set.art
            .place_top(&mut top.bg, &mut top.obj, &mut top.bg_ext, &mut top.obj_ext);
        // La police dans la palette 14 des sprites des deux écrans.
        let at = 0x200 + 32 * usize::from(top_text::PALETTE);
        let n = set.font_colors.len().min(0x400 - at);
        for memory in [&mut bottom, &mut top] {
            memory.palette[at..at + n].copy_from_slice(&set.font_colors[..n]);
        }
        let mut wide = bottom.clone();
        wide.oam.begin(0, 128);
        if let Some(title) = set.art.obj.cells.cells.get(cells::TITLE.0) {
            wide.oam.draw_cell(title, cells::TITLE.1, cells::TITLE.2);
        }
        wide.oam.finish();
        let layer = |first: usize, count: usize| {
            let mut layer = TextLayer::new(first, count, top_text::FIRST_TILE, top_text::PALETTE);
            layer.priority = 1;
            layer
        };
        let shown = shown_of(&screen);
        Self {
            screen,
            bottom,
            top,
            texts: [
                layer(bottom_text::FIRST_OAM, bottom_text::OAM_COUNT),
                layer(top_text::FIRST_OAM, top_text::OAM_COUNT),
            ],
            redraws: [0; 2],
            text_on: false,
            obj_next: [None, None],
            cursor: None,
            posed: 0,
            drawn: (Oam::default(), Oam::default()),
            pending: shown,
            shown,
            list: None,
            list_images: Default::default(),
            list_last: Default::default(),
            wide,
            aimed: None,
        }
    }

    /// Vrai tant que l'écran principal est montré (faux pendant une liste de pièces).
    pub fn main_shown(&self) -> bool {
        self.screen.list_state == 0
    }

    /// L'écran au large (13.6) : une liste de pièces, celle du Garage ; les étagères, le décor du
    /// jeu élargi et son titre, sous le HUD ([`Self::hud_values`]).
    pub fn wide_shots(&self, first: bool) -> Option<Shots> {
        if let Some(list) = &self.list {
            return list.wide_shots(first).filter(|_| list.hud_ready());
        }
        let image = self.wide.image_with(
            Unit::A,
            Registers {
                // BG0 (le décor) et les sprites.
                dispcnt: registers::DISPCNT_BOTTOM & !0x0E00,
                bgcnt: registers::BGCNT_BOTTOM,
                ..Registers::default()
            },
            self.screen.fade.brightness(),
            None,
        );
        // Les lignes du décor sortent droit sur ses bords : ses deux colonnes extrêmes prolongées.
        let side = (crate::screen::WIDE_WIDTH as usize - 256) / 2;
        let wide = (image.as_chunks::<1024>().0.iter())
            .flat_map(|row| {
                let (left, right) = (&row[..4], &row[4 * 255..]);
                [left.repeat(side), row.to_vec(), right.repeat(side)].concat()
            })
            .collect();
        Some(((wide, self.images(first).1), [None, None]))
    }

    /// Ce que le HUD au large montre ([`crate::garage_hud`]).
    pub fn hud_values(&self, set: &FreeSetupArtSet) -> Option<crate::garage_hud::GarageHudValues> {
        use crate::garage_hud::{GarageHudValues, SetupValues};
        if let Some(list) = &self.list {
            return list.hud_values(&set.garage);
        }
        let s = &self.screen;
        let texts = &set.garage.art.list.texts;
        let parts = [0, 1].map(|who: usize| {
            (0..5)
                .map(|slot| {
                    let line = s.loadouts[who][slot];
                    // (Le bit 2 des drapeaux, comme [`Self::write_texts`].)
                    let owned = s.parts.catalogs[slot].lines[line].flags & 4 != 0;
                    (crate::garage_scene::part_card(texts, slot, line), owned)
                })
                .collect()
        });
        let values = [
            (s.settings.pow, 4),
            (s.settings.rng, 3),
            (s.settings.opr, 3),
        ];
        let settings = std::array::from_fn(|j| {
            let (value, count) = values[j];
            let text = set.system.get(SETTING_MESSAGES[j] + value as usize);
            (text.cloned().unwrap_or_default(), value as usize, count)
        });
        Some(GarageHudValues {
            setup: Some(SetupValues {
                side: usize::from(s.settings.side != 0),
                cursor: s.cursor as usize,
                cpu_on: s.settings.cpu_on,
                parts,
                settings,
            }),
            light: 1.0 - (s.fade.brightness().unsigned_abs() as f32 / 16.0).min(1.0),
            ..Default::default()
        })
    }

    /// La séance du Garage qui dessine la liste ouverte.
    pub fn list_session(&self) -> Option<&GarageSession> {
        self.list.as_deref()
    }

    /// `FreeBattleTextRedrawA` (le bas, `k` = 0) ou `…B` (le haut) : les cinq pièces de
    /// l'étagère de cet écran, et pour celle du CPU ses trois réglages.
    fn write_texts(&mut self, set: &FreeSetupArtSet, k: usize) {
        let s = &self.screen;
        // Les lettres ne sont recopiées en mémoire vidéo qu'au VBlank : elles sont écrites dans
        // la mémoire du tour suivant.
        let memory = if k == 0 { &self.bottom } else { &self.top };
        let obj = self.obj_next[k].get_or_insert_with(|| memory.obj.clone());
        let layer = &mut self.texts[k];
        if k == 0 {
            // (`TextUpperScreenResetAll`.)
            while layer.close_last() {}
        } else {
            crate::garage_list::clear_list_texts(layer, obj);
        }
        let mut line = |area: TextBox, ink: u8, text: &str| {
            layer.set_box(area);
            layer.open_next(obj);
            layer.print(obj, &set.font, &set.icons, ink, text);
        };
        let area = |x: i32, y: i32| TextBox {
            x,
            y,
            width: 0x90,
            height: 0x10,
        };
        // L'étagère du CPU est en bas au côté 0, en haut au côté 1 (descendue de 16 pixels).
        let cpu_here = (k == 0) == (s.settings.side == 0);
        let who = usize::from(!cpu_here);
        let part = |slot: usize| {
            let part = &s.parts.catalogs[slot].lines[s.loadouts[who][slot]];
            let name = set.names[slot].get(&part.file).map_or("", String::as_str);
            // (`PartInfo + 0x20`, le bit 2 de ses drapeaux : absent d'une pièce tirée que la
            // partie n'a pas, écrite en jaune.)
            (
                if part.flags & 4 != 0 {
                    INK
                } else {
                    INK_FOREIGN
                },
                name,
            )
        };
        if cpu_here {
            // (`FreeBattleTextCpuSide` : à côté de l'icône de chaque rangée.)
            let down = if k == 1 { 16 } else { 0 };
            let at = |row: i32| {
                let (x, y) = places::row(0, row);
                area(x + 16, y + down - 8)
            };
            for slot in 0..5 {
                let (ink, name) = part(slot);
                line(at(slot as i32), ink, name);
            }
            let ink = if s.settings.cpu_on { INK } else { INK_OFF };
            let values = [s.settings.pow, s.settings.rng, s.settings.opr];
            for (j, (first, value)) in SETTING_MESSAGES.into_iter().zip(values).enumerate() {
                let text = set.system.get(first + value as usize);
                line(at(5 + j as i32), ink, text.map_or("", String::as_str));
            }
        } else {
            // (`FreeBattleTextMySide` : des places fixes.)
            for slot in 0..5 {
                let (ink, name) = part(slot);
                line(area(0x40, 0x30 + 0x14 * slot as i32), ink, name);
            }
        }
    }

    /// Un tour de `frames` images (`FreeBattleStep`, puis `FreeBattleDraw`) ; rend le résultat
    /// quand l'écran finit (1 le combat, 2 le retour au choix de l'arène).
    pub fn tour(
        &mut self,
        set: &mut FreeSetupArtSet,
        pad: &mut Pad,
        frames: i32,
        rand: &mut Rand,
    ) -> anyhow::Result<Option<i32>> {
        // Les lettres écrites au tour d'avant arrivent en mémoire vidéo.
        for (next, memory) in self
            .obj_next
            .iter_mut()
            .zip([&mut self.bottom, &mut self.top])
        {
            if let Some(obj) = next.take() {
                memory.obj = obj;
            }
        }
        // Les points visés du cadrage du gun, de la bombe et du pod (des os du corps) : ceux du
        // corps de l'étagère du bas, recalculés quand il change.
        set.garage.painter.set_plain(true);
        let s = &mut self.screen;
        let side = usize::from(s.settings.side != 0);
        let body = s.loadouts[side][0];
        if self.aimed != Some(body) {
            self.aimed = Some(body);
            let mut parts = s.parts.clone();
            parts.equipped = s.loadouts[side];
            s.parts.aims = set.garage.painter.aims(&set.garage.rom, &parts)?;
        }
        self.screen.step(pad, frames, rand);
        if self.main_shown() {
            self.list = None;
            self.draw_main(set, frames);
        } else {
            self.draw_list(set, frames)?;
        }
        let s = &self.screen;
        Ok((s.result != 0).then_some(s.result))
    }

    /// Une liste de pièces (`FreeBattleListOpen` : `GarageCusObj`, `GarageCusBg`, la vitrine) :
    /// c'est la liste de *Customize* du Garage, sans *Polish*, sans icône *Test Fire* ni rangs
    /// de saleté. La séance du Garage la dessine ; on lui donne à chaque tour l'état que tient
    /// la logique de cet écran.
    fn draw_list(&mut self, set: &mut FreeSetupArtSet, frames: i32) -> anyhow::Result<()> {
        let s = &self.screen;
        let opened = self.list.is_none();
        if opened {
            let mut session = GarageSession::new(&mut set.garage, 0)?;
            session.screens.plain_lists = true;
            // Le Robo de la vitrine n'est pas « habillé » (`HubScene` en mode 8, comme Battle
            // Data) : il est propre, quelle que soit la saleté de la partie.
            let mut parts = s.parts.clone();
            for line in parts.catalogs.iter_mut().flat_map(|c| &mut c.lines) {
                line.levels.fill(1);
            }
            session.garage.parts = parts;
            self.list = Some(Box::new(session));
        }
        let session = self.list.as_mut().expect("séance");
        session.tour_led(&mut set.garage, frames, |garage| {
            garage.parts.equipped = s.parts.equipped;
            garage.parts.aims.clone_from(&s.parts.aims);
            garage.in_list = true;
            garage.list = s.list;
            garage.tried = s.tried_drawn;
            garage.view = s.view_drawn.clone();
            garage.fade = s.fade;
            garage.effects = Default::default();
            hadron_sim::garage::Tour {
                list: s.list_events.clone(),
                ..Default::default()
            }
        })?;
        // La séance du Garage rend deux images par tour : la 2D d'avant avec la 3D du tour, puis
        // le tour entier. Dans la convention de cet écran (la 2D d'un tour montrée au suivant),
        // la première image d'un tour est la seconde de la séance au tour d'avant, et la seconde
        // est sa première de ce tour.
        let [first, second] = [true, false].map(|k| (session.images(k), session.hd_images(k)));
        let before = if opened {
            first.clone()
        } else {
            std::mem::take(&mut self.list_last)
        };
        self.list_images = [before, first];
        self.list_last = second;
        Ok(())
    }

    /// Le dessin de l'écran principal (`FreeBattleSpritesDrawAll`).
    fn draw_main(&mut self, set: &FreeSetupArtSet, frames: i32) {
        // Les textes : effacés pendant le glissement, réécrits à chaque `Redraw`.
        let look = self.screen.look.clone();
        if !look.text_on {
            if std::mem::take(&mut self.text_on) {
                while self.texts[0].close_last() {}
                let obj = self.obj_next[1].get_or_insert_with(|| self.top.obj.clone());
                crate::garage_list::clear_list_texts(&mut self.texts[1], obj);
            }
        } else {
            // (`FreeBattleTextRedrawB` avant `…A`.)
            for k in [1, 0] {
                if self.redraws[k] != look.redraws[k] || !self.text_on {
                    self.write_texts(set, k);
                }
            }
            self.text_on = true;
        }
        self.redraws = look.redraws;
        let s = &self.screen;
        let obj = &set.art.obj;
        let side = usize::from(s.settings.side != 0);
        let scrolls = s.scrolls();
        let cell = |oam: &mut Oam, cell: usize, (x, y): (i32, i32)| {
            if let Some(cell) = obj.cells.cells.get(cell) {
                oam.draw_cell(cell, x, y);
            }
        };
        // Les étiquettes suivent leur fond (`FreeBattle…DecoPlaceAndDraw`).
        let labels = |oam: &mut Oam, scroll: [i32; 2]| {
            for (i, (label, x, y)) in cells::LABELS.into_iter().enumerate() {
                let y = (y - scroll[usize::from(i < 2)]).clamp(cells::LABEL_Y.0, cells::LABEL_Y.1);
                cell(oam, label, (x, y));
            }
        };
        // Le haut : le titre, les étiquettes, les rangées, les couvercles.
        let mut top = self.drawn.1.clone();
        top.begin(0, top_text::FIRST_OAM);
        cell(&mut top, cells::TITLE.0, (cells::TITLE.1, cells::TITLE.2));
        labels(&mut top, scrolls[1]);
        // (Mon étagère en haut au côté 0 ; celle du CPU au côté 1, 16 pixels plus bas.)
        let (table, count, down) = if side == 0 { (1, 5, 0) } else { (0, 8, 16) };
        if look.rows_on {
            for k in 0..count {
                let (x, y) = places::row(table, k);
                cell(&mut top, cells::row_top(k) as usize, (x, y + down));
            }
        }
        if look.covers[1] {
            for k in 5..8 {
                let (x, y) = places::row(0, k);
                cell(&mut top, cells::COVER, (x, y + 16));
            }
        }
        top.finish();
        self.texts[1].build_oam(&mut top);
        // Le bas : le curseur, les étiquettes, les rangées, les couvercles, les boutons.
        let mut bottom = self.drawn.0.clone();
        bottom.begin(0, bottom_text::FIRST_OAM);
        if look.cursor_posed != self.posed || self.cursor.is_none() {
            self.posed = look.cursor_posed;
            self.cursor = obj.sequences.first().map(|seq| {
                let mut a = CellAnimation::new(seq);
                a.start(0x1000);
                a
            });
        }
        let fx = |(x, y): (i32, i32)| (x << 12, y << 12);
        if look.rows_on
            && let Some(anim) = self.cursor.as_mut()
        {
            anim.step(frames << 12);
            let sprite = Sprite {
                pos: fx(places::row(side, s.cursor)),
                ..look.cursor
            };
            draw(
                &mut bottom,
                obj,
                &sprite,
                usize::from(anim.placement.cell),
                0,
            );
        }
        labels(&mut bottom, scrolls[0]);
        if look.rows_on {
            for k in 0..if side == 0 { 8 } else { 5 } {
                let sprite = Sprite {
                    pos: fx(places::row(side, k)),
                    ..look.rows[k as usize]
                };
                let lit = usize::from(k == s.cursor);
                draw(
                    &mut bottom,
                    obj,
                    &sprite,
                    cells::row_bottom(k) as usize + lit,
                    0,
                );
            }
        }
        if look.covers[0] {
            for k in 5..8 {
                cell(&mut bottom, cells::COVER, places::row(0, k));
            }
        }
        for button in [&look.exit, &look.cpu_off, &look.start, &look.swap] {
            if button.shown() {
                draw(&mut bottom, obj, button, button.cell as usize, 0);
            }
        }
        bottom.finish();
        self.texts[0].build_oam(&mut bottom);
        // Ce tour sera montré au suivant.
        let drawn = std::mem::replace(&mut self.drawn, (bottom, top));
        (self.bottom.oam, self.top.oam) = drawn;
        self.shown = std::mem::replace(&mut self.pending, shown_of(s));
    }

    /// Les deux écrans (haut, bas) du dernier tour, RGBA, à sa première image ou à sa seconde
    /// (elles ne diffèrent que pendant une liste de pièces, dont la 3D change à la seconde).
    pub fn images(&self, first: bool) -> (Vec<u8>, Vec<u8>) {
        self.images_hd(first).0
    }

    /// Comme [`Self::images`], avec les recettes haute définition d'une liste (13.5).
    pub fn images_hd(&self, first: bool) -> Shots {
        use registers::*;
        if self.list.is_some() {
            return self.list_images[usize::from(!first)].clone();
        }
        let (brightness, [bottom, top]) = self.shown;
        let image = |memory: &EngineMemory, unit, dispcnt, bgcnt, scroll: [i32; 2]| {
            memory.image_with(
                unit,
                Registers {
                    dispcnt,
                    bgcnt,
                    vofs: [0, scroll[0] as u16, scroll[1] as u16, 0],
                    bldcnt: BLD.0,
                    bldalpha: BLD.1,
                    ..Registers::default()
                },
                brightness,
                None,
            )
        };
        (
            (
                image(&self.top, Unit::B, DISPCNT_TOP, BGCNT_TOP, top),
                image(&self.bottom, Unit::A, DISPCNT_BOTTOM, BGCNT_BOTTOM, bottom),
            ),
            [None, None],
        )
    }
}
