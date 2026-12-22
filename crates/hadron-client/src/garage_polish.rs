//! *Polish Robo* : les sprites des deux écrans de l'établi (EXP-067, Garage, G5 partie d2).
//!
//! Image : deux tableaux de pions. En haut (moteur B), l'icône du titre, le panneau d'aide,
//! la silhouette du Robo (une tache par segment, teinte selon sa saleté) et la jauge ; en bas
//! (moteur A, sur la 3D), les icônes des chiffons et leurs surbrillances, la flèche du coin,
//! les 8 flèches du gros plan.
//!
//! En vrai `[CRA][code lu : BrushScreenSpritesDraw (désassemblage), 0x0200B958, 0x0200AA0C,
//! 0x0200B584, 0x0200B8A4, DirtSpotsShow]` : deux gestionnaires d'OAM, le haut (`+0x2FF4` :
//! `C44`, `D18`, la silhouette) et le bas (`+0x2FF8` : `113C`, `EC0`, la brosse, `13B8`,
//! `1DB0`, les éclats). Fiche : `docs/re/systems/garage-polish.md`.

use hadron_assets::{BrushObjArt, DirtRoboArt, SpriteBank, dirt_robo};
use hadron_formats::Cell;
use hadron_sim::garage::polish::{NONE, Polish};
use hadron_sim::garage::top::Sprite;

use crate::cell_anim::CellAnimation;
use crate::hud2d::Oam;
use crate::text::Pitch;
use crate::text_layer::{TextBox, TextLayer};
use hadron_formats::Font;

/// Ce que dessinent les sprites et les textes de l'établi.
#[derive(Clone, Debug)]
pub struct PolishArt {
    pub obj: BrushObjArt,
    /// Les fonds de l'établi (`brush/bg.lz`) et le socle du bas (`DIO_BRUSH`, `BG_DIO_BRUSH`).
    pub bg: hadron_assets::BrushBgArt,
    pub bottom: hadron_assets::GarageBottomArt,
    pub dirt: DirtRoboArt,
    pub font: hadron_formats::Font,
    /// Les messages de `msg_system` (`CommonMsgGetExpanded(1, n)`).
    pub messages: Vec<String>,
}

impl PolishArt {
    pub fn load(rom: &hadron_rom::Rom) -> anyhow::Result<Self> {
        let font =
            hadron_formats::read_font(&hadron_assets::plain_file(rom, hadron_assets::END_FONT)?)?;
        let messages =
            hadron_formats::read_messages(&hadron_assets::plain_file(rom, "msg/msg_system.cbmg")?)?
                .into_iter()
                .map(|m| m.text)
                .collect();
        Ok(Self {
            obj: hadron_assets::load_brush_obj(rom)?,
            bg: hadron_assets::load_brush_bg(rom)?,
            bottom: hadron_assets::load_garage_bottom(rom, "DIO_BRUSH")?,
            dirt: hadron_assets::load_dirt_robo(rom)?,
            font,
            messages,
        })
    }
}

/// Les textes de l'établi : le haut (moteur B, le calque du menu) et la boîte du message du
/// bas (moteur A, `TextUpperScreen…` : OAM `0x20`, tuile `0x368`, palette 14, priorité 0).
#[derive(Clone)]
pub struct PolishTexts {
    pub top: TextLayer,
    pub bottom: TextLayer,
    mode: i32,
    message: u32,
}

impl Default for PolishTexts {
    fn default() -> Self {
        let mut bottom = TextLayer::new(0x20, 0x60, 0x368, 14);
        bottom.priority = 0;
        Self {
            top: crate::garage_scene::top_text_layer(),
            bottom,
            mode: 0,
            message: 0,
        }
    }
}

/// Efface un calque (`TextClear020527CC`, `TextUpperScreenResetAll`).
pub(crate) fn clear(layer: &mut TextLayer, vram: &mut [u8]) {
    while layer.close_last() {}
    layer.clear_page(vram);
    while layer.close_last() {}
}

/// Une case de texte : le rectangle, la case ouverte, le texte (encre 8).
pub(crate) fn write(
    layer: &mut TextLayer,
    vram: &mut [u8],
    font: &Font,
    (x, y, width, height): (i32, i32, u32, u32),
    text: &str,
) {
    layer.set_box(TextBox {
        x,
        y,
        width,
        height,
    });
    layer.open_next(vram);
    if let Some(canvas) = layer.current(8) {
        canvas.print(vram, font, text, Pitch::Proportional);
    }
}

/// `0x02052390(x, y, largeur, texte)` : une case de `lignes × 16` de haut centrée sur y.
pub(crate) fn write_centred(
    layer: &mut TextLayer,
    vram: &mut [u8],
    font: &Font,
    (x, y, w): (i32, i32, u32),
    text: &str,
) {
    let lines = text.matches('\n').count() as i32 + 1;
    write(
        layer,
        vram,
        font,
        (x, y - lines * 16 / 2, w, (lines * 16) as u32),
        text,
    );
}

impl PolishTexts {
    /// Après un tour : les textes du haut réécrits quand le mode change (`0x0200A800` vue
    /// d'ensemble, `0x0200A6F0` gros plan) ; la boîte du bas écrite ou effacée
    /// (`BrushMessageWrite`, la fin de sa minuterie). `obj_b`, `obj_a` : les tuiles des sprites
    /// des deux moteurs.
    /// Rend vrai si un texte a été écrit ou effacé.
    pub fn update(
        &mut self,
        p: &Polish,
        art: &PolishArt,
        obj_b: &mut [u8],
        obj_a: &mut [u8],
    ) -> bool {
        let mut changed = false;
        let m = |n: usize| art.messages.get(n).map_or("", String::as_str);
        let font = &art.font;
        if p.view_mode != self.mode {
            changed = true;
            self.mode = p.view_mode;
            let top = &mut self.top;
            clear(top, obj_b);
            write(top, obj_b, font, (0x2C, 0xC, 0x90, 0x10), m(9));
            write(top, obj_b, font, (0xC, 0xA8, 0x6C, 0x10), m(0xA));
            if p.view_mode == 2 {
                // Une case vide ouverte avant « Dirty » (`TextSlotOpenNext` deux fois).
                top.open_next(obj_b);
                // La case prend la palette et la priorité du calque, comme une case écrite.
                let _ = top.current(8);
            }
            let dirty = format!("\u{8}RA{}", m(0xB));
            write(top, obj_b, font, (0x44, 0xA8, 0x30, 0x10), &dirty);
            if p.view_mode == 2 {
                write_centred(top, obj_b, font, (0xA8, 0x28, 0x50), m(0xD));
                write_centred(top, obj_b, font, (0xA8, 0x58, 0x50), m(0xE));
                write_centred(top, obj_b, font, (0xA8, 0x98, 0x50), m(0xF));
            } else {
                let super_count = format!("x{:02}", p.counts[1]);
                let dirty_count = format!("x{:02}", p.counts[2]);
                write(top, obj_b, font, (0x84, 0x28, 0x74, 0x20), m(0xC));
                write(top, obj_b, font, (0x84, 0x54, 0x74, 0x10), m(0x11));
                write(top, obj_b, font, (0xA0, 0x6C, 0x58, 0x10), m(0x12));
                write(top, obj_b, font, (0xA0, 0x86, 0x58, 0x10), m(0x13));
                write(top, obj_b, font, (0xD8, 0x86, 0x58, 0x10), &super_count);
                write(top, obj_b, font, (0xA0, 0xA0, 0x58, 0x10), m(0x14));
                write(top, obj_b, font, (0xD8, 0xA0, 0x20, 0x10), &dirty_count);
            }
        }
        if p.shown_message != self.message {
            changed = true;
            self.message = p.shown_message;
            clear(&mut self.bottom, obj_a);
            let text = match p.shown_message {
                0 => None,
                1 => Some(m(0x10).to_owned()),
                2 => Some(m(0x15).to_owned()),
                _ => Some(format!("{}\n\n{}", m(0x10), m(0x15))),
            };
            if let Some(text) = text {
                // `MessageBoxCenterTopY` : centré dans 6 lignes de 16 pixels.
                let lines = text.matches('\n').count() as i32 + 1;
                let y = 0x30 + (6 - lines) * 8;
                let centred = format!("\u{8}CT{}", text.replace('\n', "\n\u{8}CT"));
                write(
                    &mut self.bottom,
                    obj_a,
                    font,
                    (0xC, y, 0xE8, 0xA0),
                    &centred,
                );
            }
        }
        changed
    }

    /// Les sprites des textes, après ceux des groupes.
    pub fn build_oam(&self, top: &mut Oam, bottom: &mut Oam) {
        self.top.build_oam(top);
        self.bottom.build_oam(bottom);
    }
}

/// La place de la silhouette (`DirtSpotsShow`, taille 1) : (64, 60).
const DIRT_AT: (i32, i32) = (64, 60);

/// La cellule `cell` de `bank` en `(x, y)` (fx 20.12, au pixel le plus proche).
fn put(oam: &mut Oam, bank: &SpriteBank, cell: usize, pos: (i32, i32)) {
    if let Some(cell) = bank.cells.cells.get(cell) {
        oam.draw_cell(cell, (pos.0 + 0x800) >> 12, (pos.1 + 0x800) >> 12);
    }
}

/// Un sprite montré de la logique, sa cellule.
fn put_sprite(oam: &mut Oam, bank: &SpriteBank, sprite: &Sprite, cell: usize) {
    if sprite.shown() {
        put(oam, bank, cell, sprite.pos);
    }
}

/// Les animations des 10 éclats (`+0x148C`) : le numéro de pose suivi, le lecteur, et s'il a
/// fini (le pas suivant de la logique cache le sprite, `0x0200B404`).
#[derive(Clone, Debug, Default)]
pub struct Sparkles {
    slots: [Option<(u32, CellAnimation, bool)>; 10],
    /// Les 8 flèches allumées : gardées quand la tache est oubliée (elles sortent allumées).
    lit: [bool; 8],
}

impl Sparkles {
    /// Un tour : les éclats finis cachés (`0x0200B404`), les nouveaux lancés, tous avancés des
    /// images du tour (`SpriteObjAnimateAndDraw`) puis dessinés.
    fn draw(&mut self, p: &Polish, bank: &SpriteBank, frames: i32, oam: &mut Oam) {
        for (slot, placed) in self.slots.iter_mut().zip(&p.sparkles.sprites) {
            let Some(sp) = placed else {
                *slot = None;
                continue;
            };
            let fresh = !matches!(slot, Some((serial, _, _)) if *serial == sp.serial);
            if fresh {
                let Some(seq) = bank.sequences.get(usize::from(sp.sequence)) else {
                    continue;
                };
                let mut anim = CellAnimation::new(seq);
                anim.start(0x1000);
                *slot = Some((sp.serial, anim, false));
            }
            let Some((_, anim, done)) = slot.as_mut() else {
                continue;
            };
            if *done {
                continue;
            }
            anim.step(frames << 12);
            // La page porte une translation (`+0x44`, `+0x46`).
            let pl = anim.placement;
            let at = (sp.x + i32::from(pl.x), sp.y + i32::from(pl.y));
            put(oam, bank, usize::from(pl.cell), (at.0 << 12, at.1 << 12));
            *done = !anim.active;
        }
    }
}

/// L'OAM du haut (moteur B, cases 0 à 47 ; le texte suit) et du bas (moteur A) pour un tour ;
/// `frames` : les images du tour (les animations).
pub fn draw_oam(
    p: &Polish,
    art: &PolishArt,
    sparkles: &mut Sparkles,
    frames: i32,
    top: &mut Oam,
    bottom: &mut Oam,
) {
    let fx = |x: i32, y: i32| (x << 12, y << 12);
    top.begin(0, 48);
    // `C44` : l'icône du titre, cellule 0 en (20, 20).
    put(top, &art.obj.b, 0, fx(20, 20));
    // `D18` : le panneau (`0x0200B958`) : en vue d'ensemble la cellule 3 en (144, 116), en gros
    // plan la cellule 1 (2 main gauche) en (148, 36) ; le panneau montré (un tour de retard).
    if p.panel_zoom {
        put(top, &art.obj.b, 1 + usize::from(p.left_hand), fx(148, 36));
    } else {
        put(top, &art.obj.b, 3, fx(144, 116));
    }
    // La silhouette : les 12 taches, chacune en palette rang + 1 (`DirtSpotsApplyLevels`), puis
    // la jauge (cellule 12) à la même place.
    for n in 0..12 {
        let level = p.segments.level(p.segments.values[n]);
        let tier = level.clamp(1, 4) - 1;
        if let Some(cell) = art.dirt.cells.cells.get(n) {
            top.draw_cell(&dirt_cell(cell, tier + 1), DIRT_AT.0, DIRT_AT.1);
        }
    }
    if let Some(cell) = art.dirt.cells.cells.get(12) {
        top.draw_cell(&dirt_cell(cell, -1), DIRT_AT.0, DIRT_AT.1);
    }
    top.finish();

    bottom.begin(0, 128);
    let a = &art.obj.a;
    // `113C` : la surbrillance de chaque chiffon possédé, posée sur les icônes dans l'ordre ;
    // `2k + 3` pour le chiffon choisi, `2k + 2` sinon (`0x0200B584`).
    let mut place = 0;
    for k in 0..3 {
        if p.counts[k] < 1 {
            continue;
        }
        // Posée sur l'icône même sortie et cachée (sa place de repos).
        let icon = &p.icon_sprites[place];
        place += 1;
        let cell = 2 * k + if p.cloth == k { 3 } else { 2 };
        put(bottom, a, cell, icon.pos);
    }
    // `EC0` : les icônes, cellule 0 pour la première, 1 sinon.
    for (k, s) in p.icon_sprites.iter().enumerate() {
        put_sprite(bottom, a, s, usize::from(k > 0));
    }
    // La brosse (`BrushCursorDraw`) : cellule 0 du chiffon, tuiles décalées de `0x200`.
    if p.brush.shown
        && let Some(cell) = art.obj.cloths[p.cloth].1.cells.cells.first()
    {
        let mut moved = cell.clone();
        for obj in &mut moved.objs {
            let a2 = obj.attributes[2];
            let pal = p.brush.palette.map_or(a2 & 0xF000, |v| v << 12);
            obj.attributes[2] = pal | (a2 & 0x0C00) | (((a2 & 0x3FF) + 0x200) & 0x3FF);
        }
        bottom.draw_cell(&moved, p.brush.pos.0, p.brush.pos.1);
    }
    // `13B8` : la flèche du coin.
    // La flèche du coin, mise à l'échelle pendant sa pulsation (pressée).
    if p.corner.shown() {
        crate::garage_scene::draw(bottom, a, &p.corner, p.corner.cell as usize, 0);
    }
    // `1DB0` : les 8 flèches, `10 + 2k`, `+ 1` si la voisine de la tache existe.
    // Sans tache visée (le retour à la vue d'ensemble), elles gardent leur cellule et sortent
    // telles quelles (relevé : captures du retour).
    for (k, s) in p.arrows.iter().enumerate() {
        if p.spot != NONE {
            let dir = [3, 2, 1, 4, 0, 5, 6, 7][k];
            sparkles.lit[k] = p.segments.table.neighbours[usize::from(p.spot)][dir] != NONE;
        }
        put_sprite(bottom, a, s, 10 + 2 * k + usize::from(sparkles.lit[k]));
    }
    // `148C` : les éclats.
    sparkles.draw(p, a, frames, bottom);
    bottom.finish();
}

/// Une tache de la silhouette : ses tuiles décalées (`0x180`) et, si `palette` ≥ 0, sa palette.
fn dirt_cell(cell: &Cell, palette: i32) -> Cell {
    let mut painted = cell.clone();
    for obj in &mut painted.objs {
        let a2 = obj.attributes[2];
        let tile = ((a2 & 0x3FF) + dirt_robo::TILE_OFFSET) & 0x3FF;
        let pal = if palette >= 0 {
            (palette as u16) << 12
        } else {
            a2 & 0xF000
        };
        obj.attributes[2] = (a2 & 0x0C00) | tile | pal;
    }
    painted
}
