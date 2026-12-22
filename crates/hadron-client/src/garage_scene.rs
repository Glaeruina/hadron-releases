//! Le menu du Garage dans le client (EXP-067, Garage, G1 partie d) : la logique de
//! `hadron_sim::garage::Garage` et le dessin des deux écrans, comme le jeu.
//!
//! Image : la simulation range les étiquettes (sprites) sur le tableau à chaque tour ; ici, on
//! les photocopie dans l'OAM de chaque moteur, dans l'ordre où le jeu les inscrit
//! (`GarageTopObjDraw`). Le haut (moteur B) : étiquettes de la liste, titre, bannière, lignes de
//! rang. Le bas (moteur A) : boutons *Test Fire* et *Random Select*, curseur de la liste,
//! icônes des colonnes, entrées de la liste.
//!
//! Fiche : `docs/re/systems/garage-menu.md`.

use hadron_assets::{DirtRoboArt, GarageObjArt, GarageTexts, SpriteBank, dirt_robo};
use hadron_formats::{Cell, Sequence};
use hadron_sim::garage::Garage;
use hadron_sim::garage::top::Sprite;

use crate::cell_anim::CellAnimation;
use crate::hud2d::Oam;
use crate::text::{Align, Pitch};
use crate::text_layer::{TextBox, TextLayer};

/// Le décalage des tuiles de `obj_m_16`, posé en `0x9800` (unités de 128 octets) :
/// `SpriteObjAnimateAndDraw(…, 0x130, …)` `[CRA][code lu]`.
pub const BOTTOM_16_TILES: u16 = 0x130;

/// La part de l'OAM de chaque moteur que remplit l'objet du menu (le texte du haut commence à
/// la case 48).
pub const TOP_OAM: (usize, usize) = (0, 48);
pub const BOTTOM_OAM: (usize, usize) = (0, 128);

/// Le curseur de la liste : sa séquence (`cursor_idol`, `obj_m_16`), jouée pendant qu'il est
/// montré.
#[derive(Clone, Debug)]
pub struct Cursor {
    pub animation: CellAnimation,
    /// La marque de coin du haut (mode 3) : la pose qu'elle suit et son lecteur.
    corner: Option<(u32, CellAnimation)>,
    shown: bool,
    /// Pressé (`GarageTopSubCursorPressed`) : son animation arrêtée sur sa première page.
    pressed: bool,
}

impl Cursor {
    pub fn new(sequences: &[Sequence]) -> Self {
        Self {
            animation: CellAnimation::new(&sequences[0]),
            corner: None,
            shown: false,
            pressed: false,
        }
    }
}

/// Colle la cellule `cell` de la banque à la place du sprite (`SpriteObjCellToOam` : place
/// arrondie au pixel le plus proche `[CRA][CONFIRMÉ EXP-067 G1 d : captures des glissements]`,
/// tuiles + `offset`).
pub(crate) fn draw(oam: &mut Oam, bank: &SpriteBank, sprite: &Sprite, cell: usize, offset: u16) {
    let Some(cell) = bank.cells.cells.get(cell) else {
        return;
    };
    let mut moved: Cell = cell.clone();
    for obj in &mut moved.objs {
        let a2 = obj.attributes[2];
        obj.attributes[2] = (a2 & 0xFC00) | ((a2 & 0x3FF) + offset) & 0x3FF;
    }
    let (x, y) = ((sprite.pos.0 + 0x800) >> 12, (sprite.pos.1 + 0x800) >> 12);
    // Une pulsation en cours : la cellule mise à l'échelle (groupe affine, sans double taille).
    match sprite
        .pulse
        .flatten()
        .and_then(crate::title_menu::pulse_scale)
    {
        Some(scale) => {
            let (inverse, direct) = crate::hud2d::affine_matrices(0, scale, scale);
            let group = oam.add_group(inverse);
            if group != crate::hud2d::NO_GROUP {
                oam.draw_cell_matrix_normal_size(&moved, x, y, direct, group);
            }
        }
        None => oam.draw_cell(&moved, x, y),
    }
}

/// `SpriteObjArrayDrawCells` : les sprites montrés, leur cellule fixe.
fn draw_all(oam: &mut Oam, bank: &SpriteBank, sprites: &[Sprite], offset: u16) {
    for s in sprites.iter().filter(|s| s.shown()) {
        draw(oam, bank, s, s.cell as usize, offset);
    }
}

/// Ce que le dessin des sprites lit en plus de l'objet du menu : les images de la silhouette
/// de la saleté et le rang de chacune de ses 12 taches.
#[derive(Clone, Debug)]
pub struct DirtLook {
    pub art: DirtRoboArt,
    pub tiers: [i32; 12],
}

/// La saleté des pièces des lignes `lines` (leurs niveaux, que *Polish Robo* réécrit).
pub fn parts_dirt(
    parts: &hadron_sim::garage::Parts,
    lines: [usize; 5],
) -> hadron_assets::DirtLevels {
    let level = |k: usize, i: usize| {
        parts.catalogs[k].lines[lines[k]]
            .levels
            .get(i)
            .copied()
            .unwrap_or(1)
    };
    hadron_assets::DirtLevels {
        body: std::array::from_fn(|i| level(0, i)),
        gun: level(1, 0),
        bomb: level(2, 0),
        pod: level(3, 0),
        legs: [level(4, 0), level(4, 1)],
    }
}

/// Le rang des 12 taches de la silhouette pour le Robo porté (`dirt_spot_tiers`) : la tache
/// n° `BODY_SPOTS[k]` prend le niveau k du corps.
fn spot_tiers(parts: &hadron_sim::garage::Parts) -> [i32; 12] {
    let d = parts_dirt(parts, parts.equipped);
    hadron_assets::spot_levels(&d).map(|level| i32::from(level).clamp(1, 4) - 1)
}

/// La place des taches (`DirtSpotsShow`, mode 0) : (128, 92).
const DIRT_AT: (i32, i32) = (128, 92);

/// L'OAM des deux écrans pour un tour (`GarageTopObjDraw`, `GarageOamFlush`) : `top` pour le
/// moteur B, `bottom` pour le moteur A ; `frames` : les images écoulées (l'animation du
/// curseur avance au dessin).
pub fn draw_oam(
    garage: &Garage,
    art: &GarageObjArt,
    dirt: &DirtLook,
    cursor: &mut Cursor,
    frames: i32,
    top: &mut Oam,
    bottom: &mut Oam,
) {
    let t = &garage.top;
    top.begin(TOP_OAM.0, TOP_OAM.1);
    draw_all(top, &art.top, &t.labels, 0);
    draw_all(top, &art.top, std::slice::from_ref(&t.title), 0);
    draw_all(top, &art.top, std::slice::from_ref(&t.banner), 0);
    draw_all(top, &art.top, &t.rows, 0);
    // La marque de coin (mode 3) : sa séquence 0, relancée à chaque fois qu'elle est montrée,
    // avance des images du tour (`GarageTopDrawAnimObjSub`).
    if t.corner.0 {
        if cursor.corner.as_ref().is_none_or(|(n, _)| *n != t.corner.1) {
            cursor.corner = art.top.sequences.first().map(|s| {
                let mut a = CellAnimation::new(s);
                a.start(0x1000);
                (t.corner.1, a)
            });
        }
        if let Some((_, a)) = cursor.corner.as_mut() {
            a.step(frames << 12);
            if let Some(cell) = art.top.cells.cells.get(usize::from(a.placement.cell)) {
                top.draw_cell(cell, 228, 184);
            }
        }
    }
    if t.dirt {
        // `DirtSpotsApplyLevels` : chaque tache prend la palette rang + 1 (tous ses OBJ).
        // Les rangs des pièces portées (*Polish Robo* les change).
        // Sans catalogue (le menu seul) : les rangs lus au départ.
        let known = (0..5).all(|k| {
            garage.parts.catalogs[k]
                .lines
                .get(garage.parts.equipped[k])
                .is_some()
        });
        let tiers = if known {
            spot_tiers(&garage.parts)
        } else {
            dirt.tiers
        };
        for (n, tier) in tiers.iter().enumerate() {
            let Some(cell) = dirt.art.cells.cells.get(n) else {
                continue;
            };
            let mut painted = cell.clone();
            for obj in &mut painted.objs {
                let a2 = obj.attributes[2];
                let tile = (a2 & 0x3FF) + dirt_robo::TILE_OFFSET;
                obj.attributes[2] = (a2 & 0x0C00) | (tile & 0x3FF) | (((tier + 1) as u16) << 12);
            }
            top.draw_cell(&painted, DIRT_AT.0, DIRT_AT.1);
        }
    }
    top.finish();

    bottom.begin(BOTTOM_OAM.0, BOTTOM_OAM.1);
    for button in [&t.right, &t.mid].into_iter().flatten() {
        draw_all(
            bottom,
            &art.bottom_16,
            std::slice::from_ref(button),
            BOTTOM_16_TILES,
        );
    }
    // `GarageTopSubCursorPlace` relance l'animation quand le curseur réapparaît ;
    // `SpriteObjAnimateAndDraw` l'avance avant de le dessiner.
    if t.cursor.shown() {
        if !cursor.shown {
            cursor.animation.rewind();
            cursor.animation.start(0x1000);
            cursor.pressed = false;
        }
        if t.cursor.pulse.is_some() && !cursor.pressed {
            cursor.animation.rewind();
            cursor.pressed = true;
        }
        if !cursor.pressed {
            cursor.animation.step(frames << 12);
        }
        let cell = usize::from(cursor.animation.placement.cell);
        draw(bottom, &art.bottom_16, &t.cursor, cell, BOTTOM_16_TILES);
    }
    cursor.shown = t.cursor.shown();
    draw_all(bottom, &art.bottom_256, &t.icons, 0);
    draw_all(bottom, &art.bottom_256, &t.items, 0);
    bottom.finish();
}

/// Le système de texte du haut (`TextLowerScreenSysCreate(0xE, …)`, moteur B) : cases d'OAM
/// `0x30` à `0x7F`, tuiles dès `0x368`, palette 14 ; `TextClear020527CC` pose la priorité 1
/// `[CRA][code lu ; CONFIRMÉ EXP-067]`.
pub mod top_text {
    pub const FIRST_OAM: usize = 0x30;
    pub const OAM_COUNT: usize = 0x50;
    pub const FIRST_TILE: usize = 0x368;
    pub const PALETTE: u16 = 14;
    pub const PRIORITY: u16 = 1;
    pub const INK: u8 = 8;
}

/// Le calque du texte du haut, vide.
pub fn top_text_layer() -> TextLayer {
    use top_text::*;
    let mut layer = TextLayer::new(FIRST_OAM, OAM_COUNT, FIRST_TILE, PALETTE);
    layer.priority = PRIORITY;
    layer
}

/// Réécrit les textes de la colonne de genre `kind` (`GarageTopDraw…`, appelés par
/// `GarageTopMenuShowColumn`) près des étiquettes de l'objet du menu, dans la mémoire des
/// sprites du moteur B `obj_b` : tout effacé (`TextClear020527CC`), puis une case par ligne.
pub fn write_column_texts(
    layer: &mut TextLayer,
    obj_b: &mut [u8],
    (texts, names, diorama): (&GarageTexts, &hadron_assets::GarageListTexts, &str),
    garage: &Garage,
    kind: u8,
) {
    while layer.close_last() {}
    layer.clear_page(obj_b);
    while layer.close_last() {}
    let labels = &garage.top.labels;
    let line = |layer: &mut TextLayer, obj_b: &mut [u8], x: i32, y: i32, text: &str, ink: u8| {
        layer.set_box(TextBox {
            x,
            y,
            width: 0x90,
            height: 0x10,
        });
        layer.open_next(obj_b);
        if let Some(canvas) = layer.current(ink) {
            canvas.draw_line(
                obj_b,
                &texts.font,
                text,
                Pitch::Proportional,
                Align::Left,
                0,
            );
        }
    };
    let at =
        |i: usize, dx: i32, dy: i32| ((labels[i].pos.0 >> 12) + dx, (labels[i].pos.1 >> 12) + dy);
    match kind {
        0 => {
            // Les pièces portées (celles de *Customize* si le Garage les connaît) : encre 5 sans
            // le bit 2 de leurs drapeaux, comme la liste `[CRA][CONFIRMÉ EXP-067 G2 d6]` ; les
            // balises développées (`GarageTopDrawPartNames` : `TextExpandMessageCodes`), les
            // icônes en ligne comprises (la tête de mort de Hadron, le diamant des pièces Carat)
            // `[CRA][code lu ; CONFIRMÉ EXP-074 : page *Enemy* de hadron_lv4]`.
            for (i, name) in texts.parts.iter().enumerate() {
                let (x, y) = at(i, 0x24, -8);
                let catalog = &garage.parts.catalogs[i];
                match catalog.lines.get(garage.parts.equipped[i]) {
                    Some(l) => {
                        let ink = if l.flags & 4 == 0 { 5 } else { top_text::INK };
                        let name = &names.names[i][garage.parts.equipped[i]];
                        layer.set_box(TextBox {
                            x,
                            y,
                            width: 0x90,
                            height: 0x10,
                        });
                        layer.open_next(obj_b);
                        layer.print(obj_b, &texts.font, &names.icons, ink, name);
                    }
                    None => line(layer, obj_b, x, y, name, top_text::INK),
                }
            }
        }
        2 => {
            for (i, label) in texts.dio.iter().enumerate() {
                let (x, y) = at(i, 0x14, -8);
                line(layer, obj_b, x, y, label, top_text::INK);
            }
            let (x, y) = at(2, 0x24, 0xC);
            line(layer, obj_b, x, y, diorama, top_text::INK);
        }
        4 => {
            let (x, y) = at(0, 0x14, -8);
            line(layer, obj_b, x, y, &texts.polish, top_text::INK);
        }
        6 => {
            let entries = garage.columns[garage.column as usize].entries as usize;
            for (i, label) in texts.data.iter().enumerate().take(entries) {
                let (x, y) = at(i, 0x14, -8);
                line(layer, obj_b, x, y, label, top_text::INK);
            }
        }
        _ => {
            let (x, y) = at(0, 0x14, -8);
            line(layer, obj_b, x, y, &texts.back, top_text::INK);
        }
    }
}

/// Les registres des deux écrans du menu `[CRA][relevé EXP-067, états 2D]` : le haut (moteur B,
/// mode 5 : BG0 le décor, BG2 le panneau en affine étendu identité, les sprites ; mélange
/// `0x3B44`, `0x0808`), le bas (moteur A, mode 1 : BG0 la 3D, BG1 le fond du diorama, les
/// sprites ; mélange `0x334C`, `0x0808`).
pub mod registers {
    pub const TOP_DISPCNT: u32 = 0xC021_1515;
    pub const TOP_BGCNT: [u16; 4] = [0x1883, 0x1980, 0x5A12, 0x5B1D];
    pub const TOP_BLD: (u16, u16) = (0x3B44, 0x0808);
    pub const BOTTOM_DISPCNT: u32 = 0x8021_1319;
    pub const BOTTOM_BGCNT: [u16; 4] = [0x3882, 0x1D83, 0x1F8D, 0x5C0C];
    pub const BOTTOM_BLD: (u16, u16) = (0x334C, 0x0808);
}

/// La mémoire 2D d'un moteur : palettes (fonds puis sprites, `0x400` octets), fonds, sprites,
/// palettes étendues des fonds et des sprites, OAM.
#[derive(Clone)]
pub struct EngineMemory {
    pub palette: Vec<u8>,
    pub bg: Vec<u8>,
    pub obj: Vec<u8>,
    pub bg_ext: Vec<u8>,
    pub obj_ext: Vec<u8>,
    pub oam: Oam,
}

impl EngineMemory {
    pub fn new(bg: usize) -> Self {
        Self {
            palette: vec![0; 0x400],
            bg: vec![0; bg],
            obj: vec![0; 0x20000],
            bg_ext: vec![0; 0x8000],
            obj_ext: vec![0; 0x2000],
            oam: Oam::default(),
        }
    }

    /// Comme [`EngineMemory::image`], avec les décalages verticaux des fonds et les matrices de
    /// BG2 et BG3 (les effets de fond : défilements et zooms).
    pub fn image_moving(
        &self,
        unit: hadron_raster::engine2d::Unit,
        controls: (u32, [u16; 4], (u16, u16)),
        moves: ([u16; 4], [hadron_raster::engine2d::Affine; 2]),
        brightness: i32,
        layer3d: Option<&crate::hd::Painted>,
    ) -> Vec<u8> {
        self.image_moving_shot(unit, controls, moves, brightness, layer3d)
            .0
    }

    /// Comme [`Self::image_moving`], avec la recette haute définition de l'écran (13.5).
    pub fn image_moving_shot(
        &self,
        unit: hadron_raster::engine2d::Unit,
        (dispcnt, bgcnt, (bldcnt, bldalpha)): (u32, [u16; 4], (u16, u16)),
        (vofs, affine): ([u16; 4], [hadron_raster::engine2d::Affine; 2]),
        brightness: i32,
        layer3d: Option<&crate::hd::Painted>,
    ) -> (Vec<u8>, crate::hd::Recipe) {
        let registers = hadron_raster::engine2d::Registers {
            dispcnt,
            bgcnt,
            vofs,
            affine,
            bldcnt,
            bldalpha,
            ..Default::default()
        };
        self.image_with_shot(unit, registers, brightness, layer3d)
    }

    /// L'image de l'écran avec tous les registres `registers` (fenêtres comprises), la
    /// luminosité `brightness` à la place de `MASTER_BRIGHT`.
    pub fn image_with(
        &self,
        unit: hadron_raster::engine2d::Unit,
        registers: hadron_raster::engine2d::Registers,
        brightness: i32,
        layer3d: Option<&crate::hd::Painted>,
    ) -> Vec<u8> {
        self.image_with_shot(unit, registers, brightness, layer3d).0
    }

    /// Comme [`Self::image_with`], avec la recette haute définition de l'écran (13.5).
    pub fn image_with_shot(
        &self,
        unit: hadron_raster::engine2d::Unit,
        registers: hadron_raster::engine2d::Registers,
        brightness: i32,
        layer3d: Option<&crate::hd::Painted>,
    ) -> (Vec<u8>, crate::hd::Recipe) {
        use hadron_raster::engine2d::{Engine, Memory, Registers};
        let oam = self.oam.to_bytes();
        let engine = Engine {
            unit,
            enabled: true,
            registers: Registers {
                master_bright: crate::system_scene::master_bright(brightness),
                ..registers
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
        };
        crate::hd::shot(engine, layer3d)
    }

    /// L'image de l'écran (`engine2d`), à la luminosité `brightness`, la 3D sur BG0 s'il y en a.
    pub fn image(
        &self,
        unit: hadron_raster::engine2d::Unit,
        controls: (u32, [u16; 4], (u16, u16)),
        brightness: i32,
        layer3d: Option<&crate::hd::Painted>,
    ) -> Vec<u8> {
        self.image_shot(unit, controls, brightness, layer3d).0
    }

    /// Comme [`Self::image`], avec la recette haute définition de l'écran (13.5).
    pub fn image_shot(
        &self,
        unit: hadron_raster::engine2d::Unit,
        controls: (u32, [u16; 4], (u16, u16)),
        brightness: i32,
        layer3d: Option<&crate::hd::Painted>,
    ) -> (Vec<u8>, crate::hd::Recipe) {
        use hadron_raster::engine2d::Affine;
        let identity = Affine {
            pa: 0x100,
            pb: 0,
            pc: 0,
            pd: 0x100,
            x: 0,
            y: 0,
        };
        self.image_moving_shot(
            unit,
            controls,
            ([0; 4], [identity, identity]),
            brightness,
            layer3d,
        )
    }
}

/// Ce que le menu lit dans la ROM pour ses deux écrans.
#[derive(Clone)]
pub struct GarageArt {
    pub top: hadron_assets::GarageTopArt,
    pub obj: GarageObjArt,
    pub dirt: DirtLook,
    pub bottom: hadron_assets::GarageBottomArt,
    pub texts: GarageTexts,
    /// Les couleurs de la police (`msg/font.lz/font.NCLR`, 32) : palettes 14 et 15 des sprites
    /// des deux moteurs (`TextSysCreateBitmapMode(…, 0xE, …)`).
    pub font_colors: Vec<u8>,
    /// La liste de *Customize* (EXP-067 G2).
    pub list: crate::garage_list::ListArt,
    /// L'établi (*Polish Robo*, EXP-067 G5).
    pub polish: crate::garage_polish::PolishArt,
    /// *View Diorama* et *Pose Robo* (EXP-067 G6).
    pub dio: crate::garage_dio_screens::DioArt,
}

/// Les deux écrans du menu : leurs mémoires, le calque du texte du haut, le curseur, l'image 3D
/// (le moteur A) ; pendant une liste de *Customize*, ses écrans (les mémoires du menu gardées
/// pour le retour).
pub struct GarageScreens {
    /// Les listes nues ([`crate::garage_list::ListSprites::plain`]) : la borne.
    pub plain_lists: bool,
    pub top: EngineMemory,
    pub bottom: EngineMemory,
    pub text: TextLayer,
    pub cursor: Cursor,
    pub scene3d: crate::hd::Painted,
    /// Les écrans d'une liste, en boîte (l'aventure reste petite : `demo_flow`).
    pub list: Option<Box<crate::garage_list::ListScreens>>,
    /// *Load / Save Garage Data* (EXP-067 G4).
    pub data: Option<Box<crate::garage_data_screens::DataScreens>>,
    /// *Polish Robo* (EXP-067 G5).
    pub polish: Option<Box<crate::garage_polish_screens::PolishScreens>>,
    /// *View Diorama* et *Pose Robo* (EXP-067 G6).
    pub dio: Option<Box<crate::garage_dio_screens::DioScreens>>,
    /// Le défilement de BG1 du bas (le fond de la maquette qui suit le lacet de la caméra).
    pub bg1_scroll: u16,
    /// Le diorama dont le fond est posé sur BG1 du bas (sa ligne du catalogue).
    pub bg_diorama: usize,
    /// La liste des dioramas ouverte (au retour, les textes de la colonne sont réécrits).
    dio_list: bool,
    /// L'icône « Touch to Start!! » d'une démo (mode 7, EXP-067 G7).
    to_start: Option<Box<ToStartIcon>>,
    /// L'icône START du Garage d'avant-combat (mode 2, EXP-070).
    start_icon: Option<Box<hadron_assets::ready_screen::StartIconArt>>,
    /// La page *Enemy* du bouton (mode 3, EXP-070) : la fiche d'une pièce ouverte, le menu
    /// reste en haut et le panneau de la pièce (moteur A) passe en bas, sans la liste.
    pub enemy: bool,
    /// Mode 3 : le menu (moteur B) garde sa lumière, de la première ouverture d'une fiche
    /// jusqu'à la sortie du Garage (ses fondus ne touchent que le moteur A).
    lit_menu: bool,
    /// La manette du tour (appuyées, tenues) : le texte du panneau des listes la lit.
    pub keys: (u16, u16),
}

/// L'icône « Touch to Start!! » des démos du Garage (`ToStartIconCreate` au menu, sur le moteur
/// A ; `ToStartIconMoveTo` vers le moteur B à l'ouverture d'une liste, et retour) : ses tuiles
/// en `0x1A000` des sprites de l'écran du bas (`MessageBoxObjVramBase` − `0x1000`), sa palette
/// 13 ; collée en tête de l'OAM du bas `[CRA][code lu ; CONFIRMÉ EXP-067 G7]`.
pub struct ToStartIcon {
    art: hadron_assets::ToStartArt,
    player: CellAnimation,
}

impl ToStartIcon {
    const TILES_AT: usize = 0x1A000;
    const PALETTE: usize = 13;

    /// Ses tuiles et ses couleurs dans la mémoire `mem` (le moteur qui montre l'écran du bas).
    fn place(&self, mem: &mut EngineMemory) {
        let tiles = &self.art.tiles;
        mem.obj[Self::TILES_AT..Self::TILES_AT + tiles.len()].copy_from_slice(tiles);
        let at = 0x200 + 32 * Self::PALETTE;
        for (k, c) in self.art.palette.iter().enumerate() {
            mem.palette[at + 2 * k..at + 2 * k + 2].copy_from_slice(&c.to_le_bytes());
        }
    }

    /// Le pas du dessin (`ToStartIconSpriteDraw` : l'animation avance des images du tour), puis
    /// la cellule de la page et sa place.
    fn step(&mut self, frames: i32) -> Option<(Cell, (i32, i32))> {
        self.player.step(frames << 12);
        let p = self.player.placement;
        let cell = self.art.cells.cells.get(usize::from(p.cell))?.clone();
        Some((cell, (128 + i32::from(p.x), 96 + i32::from(p.y))))
    }
}

/// Colle l'icône `icon` en tête de la part `part` de `oam`.
fn prepend_icon(oam: &mut Oam, part: (usize, usize), icon: &Option<(Cell, (i32, i32))>) {
    if let Some((cell, at)) = icon {
        let offset = (ToStartIcon::TILES_AT / 128) as u16;
        oam.prepend_cell(part, cell, *at, offset, ToStartIcon::PALETTE as u16);
    }
}

impl GarageScreens {
    /// Les mémoires posées comme à la création du Garage (colonne 0), l'image 3D donnée.
    pub fn new(art: &GarageArt, garage: &Garage, scene3d: crate::hd::Painted) -> Self {
        let (mut top, mut bottom) = (EngineMemory::new(0x20000), EngineMemory::new(0x10000));
        art.top.place(0, false, &mut top.bg, &mut top.bg_ext);
        {
            let (pa, _) = bottom.palette.split_at_mut(0x400);
            art.obj.place(
                &mut bottom.obj,
                &mut top.obj,
                &mut bottom.obj_ext,
                &mut top.obj_ext,
                &mut pa[0x200..0x400],
            );
        }
        {
            let (_, pb) = top.palette.split_at_mut(0x200);
            art.dirt.art.place(&mut top.obj, pb);
        }
        for memory in [&mut top, &mut bottom] {
            memory.palette[0x200 + 0x1C0..0x200 + 0x200].copy_from_slice(&art.font_colors[..0x40]);
        }
        art.bottom
            .place(&mut bottom.bg, &mut bottom.palette[..0x200]);
        let mut text = top_text_layer();
        write_column_texts(
            &mut text,
            &mut top.obj,
            (
                &art.texts,
                &art.list.texts,
                art.dio
                    .names
                    .get(garage.parts.diorama)
                    .map_or(art.texts.diorama.as_str(), String::as_str),
            ),
            garage,
            0,
        );
        Self {
            plain_lists: false,
            top,
            bottom,
            text,
            cursor: Cursor::new(&art.obj.bottom_16.sequences),
            scene3d,
            list: None,
            data: None,
            polish: None,
            dio: None,
            bg1_scroll: 0,
            bg_diorama: garage.parts.diorama,
            dio_list: false,
            to_start: None,
            start_icon: None,
            enemy: false,
            lit_menu: false,
            keys: (0, 0),
        }
    }

    /// Après un tour `tour` : la liste ouverte, suivie ou refermée (les textes de la colonne
    /// réécrits au retour) ; dans le menu, la colonne montrée (panneau, couleur du décor,
    /// textes) et l'OAM.
    /// Pose l'icône « Touch to Start!! » d'une démo (`ToStartIconCreate`, `ToStartIconSetShown(1)`)
    /// sur l'écran du bas du menu. `first_frames` : les images que le premier tour du jeu compte
    /// en plus de celles que lui donne le client (le chargement du Garage).
    pub fn show_to_start(&mut self, art: hadron_assets::ToStartArt, first_frames: i32) {
        let mut player = CellAnimation::new(&art.sequence);
        player.start(0x1000);
        player.step(first_frames << 12);
        let icon = ToStartIcon { art, player };
        icon.place(&mut self.bottom);
        self.to_start = Some(Box::new(icon));
    }

    /// Pose l'icône START (`VersusStartCreate(2, …)` de `GarageSceneCreate`, montrée au mode 2 :
    /// drapeau `0x20`) sur l'écran du haut (moteur B) : tuiles en `0x1AC00`, palette 13 des
    /// sprites, cellule 0 en (224, 24), collée avant les sprites du menu (`GarageDrawSprites`)
    /// `[CRA][code lu ; CONFIRMÉ EXP-070]`.
    pub fn show_start_icon(&mut self, art: hadron_assets::ready_screen::StartIconArt) {
        art.place(&mut self.top.obj, &mut self.top.palette[0x200..]);
        self.start_icon = Some(Box::new(art));
    }

    pub fn after_tour(
        &mut self,
        art: &GarageArt,
        garage: &Garage,
        tour: &hadron_sim::garage::Tour,
        frames: i32,
    ) {
        // `GaragePartListOpenKind` et `GaragePartListCloseToTop` montrent l'icône
        // (`ToStartIconSetShown(1)`), ce qui relance son animation à la première page ; son pas
        // vient ensuite, au dessin.
        let plain = garage.dio.is_none() && garage.polish.is_none();
        let list_now = garage.in_list && garage.list.slot < 6;
        let toggled = plain && list_now != self.list.is_some();
        let icon = self.to_start.as_mut().and_then(|i| {
            if toggled {
                i.player.rewind();
                i.player.start(0x1000);
            }
            i.step(frames)
        });
        self.bg1_scroll = garage.view.bg1_scroll;
        if self.enemy {
            use hadron_sim::garage::FadeEnd;
            match garage.fade.end {
                Some(FadeEnd::OpenList(_)) => self.lit_menu = true,
                Some(FadeEnd::Exit(_)) => self.lit_menu = false,
                _ => {}
            }
        }
        // Un autre diorama porté (*Change Diorama*) : son fond sur BG1 du bas.
        if garage.parts.diorama != self.bg_diorama && !garage.in_list {
            self.bg_diorama = garage.parts.diorama;
            if let Some(Some(back)) = art.dio.backs.get(self.bg_diorama) {
                back.place_back(&mut self.bottom.bg, &mut self.bottom.palette[..0x200]);
            }
        }
        // *View Diorama* et *Pose Robo* : leurs écrans posés sur ceux du menu.
        if let Some(d) = &garage.dio {
            let dio = self.dio.get_or_insert_with(|| {
                Box::new(crate::garage_dio_screens::DioScreens::open(
                    &art.dio,
                    &self.top,
                    &self.bottom,
                    d,
                ))
            });
            dio.after_tour(
                &art.dio,
                &art.polish.font,
                &art.polish.messages,
                d,
                garage.state,
                garage.view.bg1_scroll,
                frames,
            );
            prepend_icon(&mut dio.bottom.oam, (0, 0x20), &icon);
            return;
        }
        let closed_dio = self.dio.take().is_some();
        if closed_dio {
            // Le menu repose ses sprites (`GarageTopObjCreate`) par-dessus ceux de la pose.
            let (pa, _) = self.bottom.palette.split_at_mut(0x400);
            art.obj.place(
                &mut self.bottom.obj,
                &mut self.top.obj,
                &mut self.bottom.obj_ext,
                &mut self.top.obj_ext,
                &mut pa[0x200..0x400],
            );
            self.bottom.palette[0x200 + 0x1C0..0x200 + 0x200]
                .copy_from_slice(&art.font_colors[..0x40]);
        }
        // L'établi, ouvert depuis le menu ou depuis une liste (ses mémoires reprises).
        if let Some(polish) = &garage.polish {
            if self.polish.is_none() {
                // Une liste a ses moteurs échangés (A en haut) : le moteur B de l'établi (le
                // haut) est le bas de la liste.
                let (top, bottom) = match self.list.as_deref() {
                    Some(list) => (&list.bottom, &list.top),
                    None => (&self.top, &self.bottom),
                };
                self.polish = Some(Box::new(crate::garage_polish_screens::PolishScreens::open(
                    &art.polish,
                    top,
                    bottom,
                    polish,
                )));
            }
            if let Some(p) = self.polish.as_mut() {
                p.after_tour(&art.polish, polish, frames);
            }
            return;
        }
        let closed_polish = match self.polish.take() {
            Some(p) => {
                if let Some(list) = self.list.as_mut() {
                    list.reopen_panel(&art.list, garage);
                } else {
                    p.leave(&art.polish, &mut self.bottom);
                    // Le menu repose ses sprites par-dessus (`GarageSubScreenSetup`).
                    let (pa, _) = self.bottom.palette.split_at_mut(0x400);
                    art.obj.place(
                        &mut self.bottom.obj,
                        &mut self.top.obj,
                        &mut self.bottom.obj_ext,
                        &mut self.top.obj_ext,
                        &mut pa[0x200..0x400],
                    );
                    self.bottom.palette[0x200 + 0x1C0..0x200 + 0x200]
                        .copy_from_slice(&art.font_colors[..0x40]);
                }
                true
            }
            None => false,
        };
        if garage.in_list && garage.list.slot >= 6 {
            if self.data.is_none() {
                self.data = Some(Box::new(crate::garage_data_screens::DataScreens::open(
                    &art.list, self, garage,
                )));
            }
            if let Some(data) = self.data.as_mut() {
                data.after_tour(
                    &art.list,
                    &art.dio,
                    garage,
                    &tour.list,
                    &mut self.text,
                    frames,
                );
            }
            return;
        }
        if garage.in_list {
            if self.list.is_none() {
                let mut list = Box::new(crate::garage_list::ListScreens::open(
                    &art.list, &art.dio, self, garage,
                ));
                if self.plain_lists {
                    list.make_plain();
                }
                // `GaragePartListOpenKind` : l'icône passe sur le moteur B, le bas de la liste.
                if let Some(i) = &self.to_start {
                    i.place(&mut list.bottom);
                }
                self.list = Some(list);
            }
            if let Some(list) = self.list.as_mut() {
                list.panel.keys = self.keys;
                list.after_tour(
                    &art.list,
                    &art.dio,
                    garage,
                    &tour.list,
                    &mut self.text,
                    frames,
                );
                prepend_icon(&mut list.bottom.oam, (0, 0x30), &icon);
            }
            if self.enemy {
                // Mode 3 : le menu reste en haut et continue d'être dessiné (sa marque de coin) ;
                // son texte ne change pas.
                let mut unused = Oam::default();
                draw_oam(
                    garage,
                    &art.obj,
                    &art.dirt,
                    &mut self.cursor,
                    frames,
                    &mut self.top.oam,
                    &mut unused,
                );
            }
            return;
        }
        // Au retour d'une liste et au tirage de *Random Select*, les textes de la colonne sont
        // réécrits (les pièces portées ont pu changer).
        let back = self.list.take().is_some()
            | self.data.take().is_some()
            | closed_polish
            | closed_dio
            | std::mem::take(&mut self.dio_list);
        if tour.column_shown || back || !tour.draws.is_empty() {
            let kind = garage.columns[garage.column as usize].kind;
            art.top
                .place(kind, false, &mut self.top.bg, &mut self.top.bg_ext);
            write_column_texts(
                &mut self.text,
                &mut self.top.obj,
                (
                    &art.texts,
                    &art.list.texts,
                    art.dio
                        .names
                        .get(garage.parts.diorama)
                        .map_or(art.texts.diorama.as_str(), String::as_str),
                ),
                garage,
                kind,
            );
        }
        draw_oam(
            garage,
            &art.obj,
            &art.dirt,
            &mut self.cursor,
            frames,
            &mut self.top.oam,
            &mut self.bottom.oam,
        );
        // L'icône des démos n'est collée qu'au menu, aux listes de pièces et à *Diorama* : les
        // deux démos n'ouvrent ni l'établi ni les tiroirs (leurs touches enregistrées).
        prepend_icon(
            &mut self.bottom.oam,
            (BOTTOM_OAM.0, BOTTOM_OAM.0 + BOTTOM_OAM.1),
            &icon,
        );
        if let Some(icon) = &self.start_icon
            && let Some(cell) = icon.cells.cells.first()
        {
            use hadron_assets::ready_screen::start_icon as at;
            self.top.oam.prepend_cell(
                (TOP_OAM.0, TOP_OAM.0 + TOP_OAM.1),
                cell,
                at::AT,
                at::TILE_OFFSET,
                (at::PALETTE_AT / 0x20) as u16,
            );
        }
        self.text.build_oam(&mut self.top.oam);
    }

    /// L'écran du haut (RGBA, 256 × 192).
    pub fn top_image(&self, brightness: i32) -> Vec<u8> {
        self.top_image_shot(brightness).0
    }

    /// Comme [`Self::top_image`], avec la recette haute définition de l'écran (13.5).
    pub fn top_image_shot(&self, brightness: i32) -> (Vec<u8>, crate::hd::Recipe) {
        use registers::*;
        if let Some(polish) = &self.polish {
            return (polish.top_image(brightness), None);
        }
        if let Some(dio) = &self.dio {
            return (dio.top_image(brightness), None);
        }
        if let Some(list) = self.list.as_ref().filter(|_| !self.enemy) {
            return list.top_image(brightness, &self.scene3d);
        }
        // La fiche du mode 3 : ses fondus (`0xD` à `0x11`, `0x28`, `0x1E`) ne touchent que le
        // moteur A (en bas) ; le menu reste à pleine lumière `[CRA][CONFIRMÉ EXP-070]`.
        let brightness = if self.lit_menu { 0 } else { brightness };
        if let Some(data) = &self.data {
            return data.top_image(brightness, &self.scene3d);
        }
        let top = self.top.image(
            hadron_raster::engine2d::Unit::B,
            (TOP_DISPCNT, TOP_BGCNT, TOP_BLD),
            brightness,
            None,
        );
        (top, None)
    }

    /// Le fond du diorama (BG1) derrière la 3D : la mémoire qui le porte et son défilement, selon
    /// l'écran ouvert.
    fn back_layer(&self) -> (&EngineMemory, u16) {
        if let Some(dio) = &self.dio {
            (&dio.bottom, dio.bottom_look().1)
        } else if let Some(data) = &self.data {
            (&data.top, 0)
        } else if let Some(list) = &self.list {
            let (dioramas, scroll) = list.top_look();
            (&list.top, if dioramas { scroll } else { 0 })
        } else {
            (&self.bottom, self.bg1_scroll)
        }
    }

    /// Ce fond seul, à l'écran large (13.6, RGBA, [`crate::hd::BACK_WIDTH`] × 192, sans la
    /// luminosité) : un panorama de 256 pixels qui boucle (le jeu le fait tourner avec la caméra),
    /// dessiné deux fois, décalé, comme celui d'une arène (`software::Software::panorama`).
    fn wide_back(&self) -> Vec<u8> {
        use crate::hd::{BACK_BAND, BACK_WIDTH};
        use hadron_raster::engine2d::{Registers, Unit};
        let (memory, scroll) = self.back_layer();
        let draw = |shift: u16| {
            let only_bg1 = Registers {
                // BG1 seul, ni 3D ni sprites.
                dispcnt: (registers::BOTTOM_DISPCNT & !0x1F00) | 0x200,
                bgcnt: registers::BOTTOM_BGCNT,
                hofs: [0, scroll.wrapping_add(shift) & 0x1FF, 0, 0],
                ..Default::default()
            };
            memory.image_with(Unit::A, only_bg1, 0, None)
        };
        let band = BACK_BAND as u16;
        let (left, right) = (draw(band.wrapping_neg()), draw(256 - band));
        let rest = 4 * (BACK_WIDTH as usize - 256);
        (left
            .as_chunks::<1024>()
            .0
            .iter()
            .zip(right.as_chunks::<1024>().0))
        .flat_map(|(l, r)| l.iter().chain(&r[..rest]))
        .copied()
        .collect()
    }

    /// L'écran du bas (RGBA, 256 × 192), la 3D sur BG0.
    pub fn bottom_image(&self, brightness: i32) -> Vec<u8> {
        self.bottom_image_shot(brightness).0
    }

    /// Comme [`Self::bottom_image`], avec la recette haute définition de l'écran (13.5).
    pub fn bottom_image_shot(&self, brightness: i32) -> (Vec<u8>, crate::hd::Recipe) {
        if let Some(polish) = &self.polish {
            return polish.bottom_image(brightness, &self.scene3d);
        }
        if let Some(dio) = &self.dio {
            return dio.bottom_image(brightness, &self.scene3d);
        }
        if let Some(list) = &self.list {
            if self.enemy {
                return list.top_image(brightness, &self.scene3d);
            }
            return (list.bottom_image(brightness), None);
        }
        if let Some(data) = &self.data {
            return (data.bottom_image(brightness), None);
        }
        crate::garage_dio_screens::bottom_image(
            &self.bottom,
            &Default::default(),
            self.bg1_scroll,
            brightness,
            &self.scene3d,
        )
    }
}

/// Ce que lisent les deux démos du Garage de l'écran-titre (EXP-067 G7), décodé au
/// lancement : leurs touches enregistrées (`title/grg01.binlz`, `grg02.binlz`) et l'icône
/// « Touch to Start!! ».
#[derive(Clone)]
pub struct GarageDemoAssets {
    pub replays: [hadron_assets::Replay; 2],
    pub to_start: hadron_assets::ToStartArt,
}

impl GarageDemoAssets {
    /// Les délais des deux démos, en ms (`UpperLoopStateGarageBySeries` : demande `+0x64`).
    pub const DELAYS: [u64; 2] = [45_000, 100_000];

    pub fn load(rom: &hadron_rom::Rom) -> anyhow::Result<Self> {
        Ok(Self {
            replays: [
                hadron_assets::Replay::load(rom, "grg01")?,
                hadron_assets::Replay::load(rom, "grg02")?,
            ],
            to_start: hadron_assets::load_to_start(rom)?,
        })
    }
}

/// Ce que le Garage lit, décodé une fois au lancement d'après la sauvegarde : les images, les
/// rangs de saleté des pièces portées, les pièces de *Customize* (catalogues, possession,
/// équipement ; EXP-067 G2) ; et la 3D, que le peintre charge à la demande dans la ROM gardée.
pub struct GarageAssets {
    pub art: GarageArt,
    pub tiers: [i32; 5],
    pub parts: hadron_sim::garage::Parts,
    pub rom: std::sync::Arc<hadron_rom::Rom>,
    pub painter: crate::garage_list::ShowcasePainter,
    /// La partie lue au lancement : la saleté des pièces que l'entraînement dessine.
    pub game: hadron_formats::GameBlock,
    /// La sauvegarde lue, pour relire le Garage d'après la partie que le client a changée.
    save: hadron_formats::Save,
}

/// La main gauche au Garage (*System*, *Lefty* : `OptionsGarageHandGet` = 5).
pub fn is_left_handed(system: &hadron_formats::SystemBlock) -> bool {
    system.garage_hand == 5
}

impl GarageAssets {
    /// D'après la sauvegarde `save` (la fiche d'équipement n° 0, la saleté de ses pièces, son
    /// diorama : 6ᵉ case, `+0xB2C + 0x28`).
    pub fn load(
        rom: &std::sync::Arc<hadron_rom::Rom>,
        save: &hadron_formats::Save,
    ) -> anyhow::Result<Self> {
        Self::load_for(rom, save, None)
    }

    /// Comme [`GarageAssets::load`], avec le Robo `loadout` et le diorama à la place de ceux de
    /// la fiche 0 (l'équipement de l'adversaire des pages *Enemy*, `GarageSetupLoadoutFromMode`
    /// aux drapeaux `0x30000`, EXP-070) : ses pièces propres.
    pub fn load_for(
        rom: &std::sync::Arc<hadron_rom::Rom>,
        save: &hadron_formats::Save,
        foe: Option<(&hadron_assets::Loadout, &str)>,
    ) -> anyhow::Result<Self> {
        let loadout = foe.map(|(l, _)| l);
        let mut saved = hadron_assets::read_saved_game(rom, save)?;
        if let Some(l) = loadout {
            saved.loadout = l.clone();
        }
        let game = save
            .game
            .as_ref()
            .ok_or(hadron_assets::AssetError::NoSavedGame)?;
        let diorama: String = match foe {
            Some((_, d)) => d.to_owned(),
            None => game
                .bytes(0xB2C + 8 * 5, 8)
                .iter()
                .take_while(|&&b| b != 0)
                .map(|&b| b as char)
                .collect(),
        };
        let path = "msg/font.lz/font.NCLR";
        let colors = hadron_formats::read_palette(&hadron_assets::plain_file(rom, path)?)?.colors;
        let mut parts = hadron_assets::garage_parts(rom, game, &saved.loadout)?;
        parts.left_hand = save.system.as_ref().is_some_and(is_left_handed);
        if loadout.is_some() {
            // Le Robo de l'adversaire : ses pièces dessinées pour de vrai (pas en factices) et
            // propres (rang 0).
            for (k, &line) in parts.equipped.iter().enumerate() {
                if let Some(l) = parts.catalogs[k].lines.get_mut(line) {
                    // Possédée (bit 1) et déjà vue (bit 2 : le nom en encre 8, pas 5).
                    l.flags |= 6;
                    l.tier = 0;
                    l.levels.iter_mut().for_each(|v| *v = 1);
                }
            }
        }
        let clean = loadout.is_some();
        let art = GarageArt {
            list: crate::garage_list::ListArt::load(rom)?,
            polish: crate::garage_polish::PolishArt::load(rom)?,
            dio: crate::garage_dio_screens::DioArt::load(rom)?,
            top: hadron_assets::load_garage_top(rom)?,
            obj: hadron_assets::load_garage_obj(rom)?,
            dirt: DirtLook {
                art: hadron_assets::load_dirt_robo(rom)?,
                tiers: if clean {
                    [0; 12]
                } else {
                    hadron_assets::dirt_spot_tiers(rom, game, &saved.loadout)?
                },
            },
            bottom: hadron_assets::load_garage_bottom(rom, &diorama)?,
            texts: hadron_assets::load_garage_texts(rom, &saved.loadout, &diorama)?,
            font_colors: colors
                .iter()
                .take(32)
                .flat_map(|c| c.to_le_bytes())
                .collect(),
        };
        let mut painter = crate::garage_list::ShowcasePainter::new(rom, game, &diorama)?;
        parts.aims = painter.aims(rom, &parts)?;
        Ok(Self {
            art,
            tiers: if clean {
                [0; 5]
            } else {
                hadron_assets::garage_tiers(rom, game, &saved.loadout)?
            },
            parts,
            rom: rom.clone(),
            painter,
            game: game.clone(),
            save: save.clone(),
        })
    }

    /// Relu d'après la partie en mémoire `block` (0x56B8 octets) : l'équipement, les tiroirs et
    /// leurs noms qu'une séance y a rangés (`hadron_assets::store_garage`).
    /// Le Robo de la fiche du bas de la carte d'après la partie en mémoire `block` : le Robo
    /// porté et sa saleté, tels que le Garage vient de les écrire (sinon la fiche gardait ceux
    /// du lancement ; rapport du développeur, 2026-11-29).
    pub fn sheet_robo(&self, block: &[u8]) -> anyhow::Result<crate::garage_robo::ShownRobo> {
        let mut save = self.save.clone();
        save.game = Some(hadron_formats::GameBlock::from_bytes(block)?);
        let saved = hadron_assets::read_saved_game(&self.rom, &save)?;
        let pose = hadron_assets::plain_file(&self.rom, crate::garage_robo::POSE_FILE)?;
        crate::garage_robo::ShownRobo::load(&self.rom, &saved.loadout, &saved.dirt, &pose)
    }

    pub fn reload(&mut self, block: &[u8]) -> anyhow::Result<()> {
        let mut save = self.save.clone();
        save.game = Some(hadron_formats::GameBlock::from_bytes(block)?);
        let keep = self.painter.keep_list;
        *self = Self::load(&self.rom, &save)?;
        self.painter.keep_list = keep;
        Ok(())
    }
}

/// Ce qu'une séance du Garage a changé, rangé dans la partie en mémoire `block` à sa sortie :
/// chaque sortie de l'établi dans l'ordre (`BrushScreenWriteDirt`, les chiffons, l'usure ;
/// EXP-067 G5), les tiroirs, leurs noms et le Robo porté (`GarageSaveSlotWrite`,
/// `LoadoutRecordStoreFromGarage`), la fiche d'équipement 0 du diorama (G6).
pub fn store_session(block: &mut [u8], rom: &hadron_rom::Rom, garage: &Garage) {
    if !garage.polish_writes.is_empty() {
        match hadron_assets::save_dirt_rules(rom) {
            Ok(rules) => {
                let lines = hadron_assets::cloth_lines(rom);
                for w in &garage.polish_writes {
                    hadron_assets::store_polish(block, &rules, w, lines);
                }
            }
            Err(e) => eprintln!("Garage : {e:#}"),
        }
    }
    hadron_assets::store_garage(block, &garage.parts);
    if let Some(w) = garage.decor() {
        hadron_assets::store_decor(block, 0, &w, &garage.parts.dioramas);
    }
}

/// Ce que montrait le tour d'avant, pour la première image du tour (la 2D d'avant avec la
/// nouvelle 3D) : la mémoire du moteur A (celui de la 3D), l'écran du moteur B tout fait, le
/// mode et la luminosité.
struct Before {
    a: EngineMemory,
    b: Vec<u8>,
    /// Une liste : son réglage du haut ([`crate::garage_list::ListScreens::top_look`]).
    list: Option<(bool, u16)>,
    /// Hors des listes : l'effet du plan 3 et le défilement de BG1 du bas.
    look: (hadron_sim::bg_effect::BgEffects, u16),
    brightness: i32,
    /// L'établi : ses écrans du tour d'avant (le bas, moteur A, prend la nouvelle 3D).
    polish: Option<Box<crate::garage_polish_screens::PolishScreens>>,
    /// La page *Enemy* du bouton : le moteur A en bas, le menu (moteur B) en haut.
    enemy: bool,
}

impl Before {
    fn of(screens: &GarageScreens, brightness: i32) -> Self {
        // Les tiroirs : le haut et ses registres sont ceux d'une liste.
        if let Some(polish) = &screens.polish {
            return Self {
                a: polish.bottom.clone(),
                b: polish.top_image(brightness),
                list: None,
                look: Default::default(),
                brightness,
                polish: Some(polish.clone()),
                enemy: false,
            };
        }
        if let Some(dio) = &screens.dio {
            return Self {
                a: dio.bottom.clone(),
                b: dio.top_image(brightness),
                list: None,
                look: dio.bottom_look(),
                brightness,
                polish: None,
                enemy: false,
            };
        }
        if let Some(data) = &screens.data {
            return Self {
                a: data.top.clone(),
                b: data.bottom_image(brightness),
                list: Some((false, 0)),
                look: Default::default(),
                brightness,
                polish: None,
                enemy: false,
            };
        }
        match &screens.list {
            Some(list) => Self {
                a: list.top.clone(),
                b: if screens.enemy {
                    screens.top_image(brightness)
                } else {
                    list.bottom_image(brightness)
                },
                list: Some(list.top_look()),
                look: Default::default(),
                brightness,
                polish: None,
                enemy: screens.enemy,
            },
            None => Self {
                a: screens.bottom.clone(),
                b: screens.top_image(brightness),
                list: None,
                look: (Default::default(), screens.bg1_scroll),
                brightness,
                polish: None,
                enemy: false,
            },
        }
    }

    /// Les deux écrans (haut, bas) avec la 3D `scene3d`, et leurs recettes haute définition.
    fn images(&self, scene3d: &crate::hd::Painted) -> Shots {
        if let Some(polish) = &self.polish {
            let (bottom, hd) = polish.bottom_image(self.brightness, scene3d);
            return ((self.b.clone(), bottom), [None, hd]);
        }
        if let Some(look) = self.list {
            let (a, hd) = crate::garage_list::top_image_of(&self.a, look, self.brightness, scene3d);
            if self.enemy {
                ((self.b.clone(), a), [None, hd])
            } else {
                ((a, self.b.clone()), [hd, None])
            }
        } else {
            let (fx, scroll) = &self.look;
            let a = crate::garage_dio_screens::bottom_image(
                &self.a,
                fx,
                *scroll,
                self.brightness,
                scene3d,
            );
            ((self.b.clone(), a.0), [None, a.1])
        }
    }
}

/// Une séance du Garage dans le client : la simulation, ses écrans, et les deux images de
/// chaque tour : la première montre la 2D du tour d'avant avec la 3D du tour (son échange de
/// tampons arrive une image avant sa fin d'image), la seconde le tour entier `[CRA][CONFIRMÉ
/// EXP-067 G2 d6]`. Les tours de chargement dont l'échange part en retard (le calcul de la
/// console) ne sont pas imités.
pub struct GarageSession {
    pub garage: Garage,
    pub screens: GarageScreens,
    images: [Shots; 2],
    /// Le corps porté pour lequel les points visés (`Parts::aims`) ont été calculés.
    aimed_body: usize,
    /// Le stylet du tour d'avant (posé), pour son déplacement (`TouchDeltaX`, `TouchDeltaY`).
    last_touch: Option<(i32, i32)>,
    /// Les tours de suite sans touche ni stylet (le HUD au large efface ses aides, 13.6).
    idle: u32,
    /// Les tours passés entre le menu et un écran de *Diorama* ([`Self::dio_passing`]), et le
    /// dernier mode de *Pose Robo* (montré pendant qu'elle se ferme).
    passing: u32,
    pose_mode: usize,
    /// Le fond au large de ce tour ([`GarageScreens::wide_back`]), dessiné à la première demande.
    wide_back: std::cell::OnceCell<Vec<u8>>,
    /// La page *Enemy* : nos plaques à droite (vrai) ou à gauche, choisi une fois, au premier tour
    /// où son Robo se voit (sa caméra bouge ; les plaques, non).
    foe_right: Option<bool>,
}

impl GarageSession {
    /// Le Garage ouvert depuis la carte (`GarageSceneCreate`), la carte éteinte au noir ; le
    /// générateur du jeu (`g_rand`) dans l'état `rand` que la carte lui laisse.
    pub fn new(assets: &mut GarageAssets, rand: u32) -> anyhow::Result<Self> {
        Self::open(assets, rand, None)
    }

    /// Le Garage rouvert au retour d'un entraînement (*Test Fire*, EXP-067 G3) : la fiche que
    /// la séance d'avant a rendue (`exit`), le générateur que le combat laisse (`rand`).
    pub fn resume(
        assets: &mut GarageAssets,
        rand: u32,
        exit: &hadron_sim::garage::TestFireExit,
    ) -> anyhow::Result<Self> {
        Self::open(assets, rand, Some(exit))
    }

    /// Le Garage d'une démo de l'écran-titre (mode 7, EXP-067 G7) : `assets` relus d'après la
    /// partie du mode 9 (`hadron_assets::demo_game`), la minuterie partie aux tics `start`
    /// avec le délai `delay_ms`, l'icône « Touch to Start!! » posée.
    pub fn demo(
        assets: &mut GarageAssets,
        rand: u32,
        (delay_ms, start): (u64, u64),
        to_start: hadron_assets::ToStartArt,
    ) -> anyhow::Result<Self> {
        let garage = Garage::demo(assets.tiers, delay_ms, start);
        let mut session = Self::open_with(assets, garage, rand, None)?;
        // décision : le premier tour du jeu compte 11 images (le chargement du Garage), le client 2
        // : l'icône part avec les 9 de plus, durée du chargement mesurée (EXP-067 G7), non
        // calculée.
        session.screens.show_to_start(to_start, 9);
        Ok(session)
    }

    /// Le Garage autour de l'écran d'avant-combat (EXP-070, `Garage::before_battle`) : mode 2
    /// (le bouton *Garage*), 3 (le bouton *Enemy*), 4 (la page *Enemy* d'entrée) ; pour 3 et 4,
    /// `assets` chargés avec le Robo de l'adversaire ([`GarageAssets::load_for`]) ; `polish` :
    /// *Polish Robo* permis ([`Garage::before_battle`]).
    pub fn before_battle(
        assets: &mut GarageAssets,
        rand: u32,
        mode: u8,
        polish: bool,
        view_only: Option<crate::garage_list::ViewOnlySheet>,
    ) -> anyhow::Result<Self> {
        if let Some(sheet) = view_only.filter(|_| mode != 2) {
            let body = assets.parts.catalogs[0].lines[assets.parts.equipped[0]]
                .file
                .clone();
            assets.painter.set_view_only(&assets.rom, sheet, &body)?;
        }
        if mode == 2 {
            return Self::before_battle_ours(assets, rand, polish, None);
        }
        let garage = Garage::before_battle(mode, assets.tiers, polish);
        let mut session = Self::open_with(assets, garage, rand, None)?;
        session.screens.enemy = mode == 3;
        Ok(session)
    }

    /// Notre Garage d'avant un combat (mode 2), rouvert après un entraînement avec la fiche `exit`
    /// que sa sortie a rendue (la même entrée, ou la liste et la pièce essayée).
    pub fn before_battle_ours(
        assets: &mut GarageAssets,
        rand: u32,
        polish: bool,
        exit: Option<&hadron_sim::garage::TestFireExit>,
    ) -> anyhow::Result<Self> {
        let garage = Garage::before_battle(2, assets.tiers, polish);
        let mut session = Self::open_with(assets, garage, rand, exit)?;
        let icon = hadron_assets::ready_screen::load_start_icon(&assets.rom)?;
        session.screens.show_start_icon(icon);
        Ok(session)
    }

    fn open(
        assets: &mut GarageAssets,
        rand: u32,
        exit: Option<&hadron_sim::garage::TestFireExit>,
    ) -> anyhow::Result<Self> {
        Self::open_with(assets, Garage::from_map(-16, assets.tiers), rand, exit)
    }

    fn open_with(
        assets: &mut GarageAssets,
        garage: Garage,
        rand: u32,
        exit: Option<&hadron_sim::garage::TestFireExit>,
    ) -> anyhow::Result<Self> {
        let mut garage = garage.with_parts(assets.parts.clone(), rand);
        // La scène du Garage recréée : sa réserve de numéros de polygone repart vide.
        assets.painter.reset_ids();
        if let Some(exit) = exit {
            garage = garage.resume(exit);
        }
        // *Pose Robo* : l'entrée de la pose d'après la partie (EXP-067 G6).
        let body = &garage.parts.catalogs[0].lines[garage.parts.equipped[0]].file;
        let dioramas = &garage.parts.dioramas;
        match hadron_assets::pose_input(&assets.rom, &assets.game, body, dioramas) {
            Ok(input) => garage.enter(input),
            Err(e) => eprintln!("Garage, pose : {e:#}"),
        }
        let scene3d = assets.painter.paint(&assets.rom, &garage)?;
        let screens = GarageScreens::new(&assets.art, &garage, scene3d);
        let mut session = Self {
            aimed_body: garage.parts.equipped[0],
            last_touch: None,
            idle: 0,
            passing: 0,
            pose_mode: 0,
            wide_back: Default::default(),
            foe_right: None,
            garage,
            screens,
            images: Default::default(),
        };
        let shown = session.current();
        session.images = [shown.clone(), shown];
        Ok(session)
    }

    fn current(&self) -> Shots {
        let b = self.garage.fade.brightness();
        let (top, top_hd) = self.screens.top_image_shot(b);
        let (bottom, bottom_hd) = self.screens.bottom_image_shot(b);
        ((top, bottom), [top_hd, bottom_hd])
    }

    /// Un tour, avec la manette lue à la fin du tour d'avant, le stylet et les images écoulées.
    pub fn tour(
        &mut self,
        assets: &mut GarageAssets,
        pad: &mut hadron_sim::adventure::Pad,
        touch: hadron_sim::garage::Touch,
        delta: Option<(i32, i32)>,
        frames: i32,
    ) -> anyhow::Result<hadron_sim::garage::Tour> {
        let before = Before::of(&self.screens, self.garage.fade.brightness());
        // Le déplacement du stylet depuis le tour d'avant (l'établi : frotter, pivoter).
        let delta = delta.unwrap_or(match (touch.down, self.last_touch) {
            (true, Some((x, y))) => (touch.x - x, touch.y - y),
            _ => (0, 0),
        });
        self.last_touch = touch.down.then_some((touch.x, touch.y));
        // L'établi ouvert : le rayon du stylet par ses modèles de touche ; *POSE* : celui du
        // Robo du Garage.
        let tour = if self.garage.dio.is_some() {
            let mut picker = assets.painter.dio_picker(&assets.rom, &self.garage);
            self.garage
                .tour_picking(pad, touch, delta, frames, &mut picker)
        } else {
            match assets.painter.polish_picker(frames) {
                Some(mut picker) => {
                    self.garage
                        .tour_picking(pad, touch, delta, frames, &mut picker)
                }
                None => self.garage.tour_picking(
                    pad,
                    touch,
                    delta,
                    frames,
                    &mut hadron_sim::garage::polish::NoPick,
                ),
            }
        };
        self.finish_tour(assets, before, tour, (pad.pressed, pad.held), frames)
    }

    /// Un tour dont la logique est menée par un autre écran (les listes de pièces de l'écran
    /// FREE BATTLE de la borne, 12.5 L3c : ce sont celles de *Customize*) : `lead` met le
    /// Garage dans l'état du tour et rend ce que la liste a fait ; le dessin suit, comme pour
    /// un tour du Garage.
    pub fn tour_led(
        &mut self,
        assets: &mut GarageAssets,
        frames: i32,
        lead: impl FnOnce(&mut Garage) -> hadron_sim::garage::Tour,
    ) -> anyhow::Result<()> {
        let before = Before::of(&self.screens, self.garage.fade.brightness());
        let tour = lead(&mut self.garage);
        self.finish_tour(assets, before, tour, (0, 0), frames)?;
        Ok(())
    }

    /// La suite d'un tour, sa logique faite : l'établi, les repères, les écrans, la vitrine 3D,
    /// les deux images.
    fn finish_tour(
        &mut self,
        assets: &mut GarageAssets,
        before: Before,
        tour: hadron_sim::garage::Tour,
        keys: (u16, u16),
        frames: i32,
    ) -> anyhow::Result<hadron_sim::garage::Tour> {
        assets
            .painter
            .polish_tour(&assets.rom, &self.garage, frames)?;
        // Les repères de la maquette relevés à ce dessin : la place du Robo au tour suivant.
        self.garage.nul_pos = Some(assets.painter.nul_positions(&assets.rom, &self.garage)?);
        // Ce que la souris désignait et que le Garage n'a pas pris (un fondu) : oublié.
        self.garage.picked = None;
        if tour.done {
            return Ok(tour);
        }
        self.screens.keys = keys;
        self.idle = if keys.1 != 0 || self.last_touch.is_some() {
            0
        } else {
            self.idle.saturating_add(1)
        };
        self.screens
            .after_tour(&assets.art, &self.garage, &tour, frames);
        // Un autre corps porté (posé, ou tiré par *Random Select*) : les os visés du gun, de
        // la bombe et du pod ont bougé.
        if self.garage.parts.equipped[0] != self.aimed_body {
            self.aimed_body = self.garage.parts.equipped[0];
            self.garage.parts.aims = assets.painter.aims(&assets.rom, &self.garage.parts)?;
            // Le Robo du Garage rechargé avec son nouveau corps : l'entrée de la pose prend son
            // squelette au repos (EXP-067 G7 : un corps changé par *Customize*, puis le menu).
            let body = &self.garage.parts.catalogs[0].lines[self.aimed_body].file;
            let dioramas = &self.garage.parts.dioramas;
            let input = hadron_assets::pose_input(&assets.rom, &assets.game, body, dioramas)?;
            self.garage.change_body(input);
        }
        self.passing = if self.dio_passing() {
            self.passing + 1
        } else {
            0
        };
        if let state @ 2..=4 = self.garage.state {
            self.pose_mode = (state - 2) as usize;
        }
        self.screens.scene3d = assets.painter.paint(&assets.rom, &self.garage)?;
        self.images = [before.images(&self.screens.scene3d), self.current()];
        self.wide_back = Default::default();
        if self.foe_page() && self.foe_right.is_none() {
            self.foe_right = crate::garage_hud::free_side(&self.part_anchors());
        }
        Ok(tour)
    }

    /// Les deux écrans (RGBA, 256 × 192) de la première image du dernier tour (`first`), ou de
    /// la seconde.
    pub fn images(&self, first: bool) -> (Vec<u8>, Vec<u8>) {
        self.images[usize::from(!first)].0.clone()
    }

    /// Les recettes haute définition (haut, bas) des écrans de [`Self::images`] (13.5).
    pub fn hd_images(&self, first: bool) -> crate::hd::Recipes {
        self.images[usize::from(!first)].1.clone()
    }

    /// Le HUD du Garage au large peut remplacer ses écrans (13.6) : le menu, une liste, un écran
    /// de *Diorama*, l'établi ou les tiroirs, passages de l'un à l'autre compris, avec sa 3D portée par une
    /// recette (le dessin haute définition allumé).
    pub fn hud_ready(&self) -> bool {
        let g = &self.garage;
        let s = &self.screens;
        let dio = self.dio_shown() || self.dio_passing();
        let polish = self.polish_shown();
        let data = self.data_shown();
        let calm = (polish || (g.polish.is_none() && s.polish.is_none()))
            && (g.dio.is_none() || dio)
            && (data || (g.rename.is_none() && s.data.is_none()))
            && (s.dio.is_none() || dio);
        // La page *Enemy* : le menu, la fiche d'une pièce (état 13), le Robo montré (`0x13`).
        let foe = self.foe_page() && matches!(g.state, 0 | 13 | 0x13);
        let menu = foe || (g.state == 0 && !g.in_list && s.list.is_none());
        calm && (menu || self.list_shown() || dio || polish || data)
            && self.images[1].1.iter().any(Option::is_some)
    }

    /// Le passage entre le menu et un écran de *Diorama* : choisi mais pas encore ouvert (5
    /// tours : les étiquettes du menu de la DS sortent), ou quitté mais pas encore fermé (10
    /// tours : les siennes sortent). Le HUD y éteint l'écran qu'on quitte.
    fn dio_passing(&self) -> bool {
        let g = &self.garage;
        !g.in_list
            && match g.state {
                1..=4 => g.dio.is_none() || self.screens.dio.is_none(),
                0 => g.dio.is_some() || self.screens.dio.is_some(),
                _ => false,
            }
    }

    /// La page *Enemy* d'avant un combat : le Robo de l'adversaire montré (mode 4), ou ses pièces
    /// (mode 3).
    fn foe_page(&self) -> bool {
        use hadron_sim::garage::flags;
        self.garage.flags & (flags::ENEMY | flags::SHOWN) != 0
    }

    /// *Garage Bank* ouvert (les tiroirs, leur question, le clavier) ; on y entre et on en sort au
    /// noir d'un fondu.
    fn data_shown(&self) -> bool {
        self.garage.in_list && self.garage.list.slot >= 6 && self.screens.data.is_some()
    }

    /// *Garage Bank* pour le HUD.
    fn hud_data(&self, assets: &GarageAssets) -> crate::garage_hud::DataValues {
        use crate::garage_hud::{DataValues, Question};
        use hadron_sim::rename::{NO_AT, YES_AT};
        let g = &self.garage;
        let [load, label, use_name, empty, load_title, save_title] = &assets.art.list.data_texts;
        let saving = g.list.slot == 7;
        let parts = &g.parts;
        // Le contenu du tiroir : l'aperçu l'a déjà mis sur le Robo ; blanc ou jaune comme le jeu
        // (`flags & 4`).
        let mut lines: Vec<(String, bool)> = (0..5)
            .map(|k| {
                let line = parts.equipped[k];
                let name = assets.art.list.texts.names[k].get(line);
                (
                    name.cloned().unwrap_or_default(),
                    parts.catalogs[k].lines[line].flags & 4 != 0,
                )
            })
            .collect();
        let diorama = parts.diorama;
        lines.push((
            (assets.art.dio.names.get(diorama))
                .cloned()
                .unwrap_or_default(),
            (parts.dioramas.lines.get(diorama)).is_some_and(|l| l.flags & 4 != 0),
        ));
        let rename = g.rename.as_ref();
        let question = match rename {
            Some(r) if r.zone == hadron_sim::rename::zone::QUESTION => name_question(r, use_name),
            None if g.state == 16 => Some(Question {
                text: load.clone(),
                yes: g.data_choice,
                shown: true,
            }),
            _ => None,
        };
        DataValues {
            title: if saving { save_title } else { load_title }.clone(),
            drawers: parts.drawer_names.iter().map(|n| letters(n)).collect(),
            chosen: (g.list.row + (g.list.tab - 1) * 4) as usize,
            lines,
            question,
            choices: if rename.is_some() {
                [NO_AT, YES_AT]
            } else {
                hadron_sim::garage::DATA_CHOICES
            },
            keyboard: rename.map(|r| keyboard_values(r, label, empty)),
            player: false,
        }
    }

    /// L'établi (*Polish Robo*) ouvert, depuis le menu (état 6) ou une liste (état 7) ; on y entre
    /// et on en sort au noir d'un fondu.
    fn polish_shown(&self) -> bool {
        self.garage.polish.is_some() && self.screens.polish.is_some()
    }

    /// L'établi pour le HUD.
    fn hud_polish(&self, assets: &GarageAssets) -> Option<crate::garage_hud::PolishValues> {
        let polish = self.garage.polish.as_ref()?;
        Some(polish_values(polish, &assets.art.polish.messages))
    }

    /// Une liste de pièces de *Customize* ou celle des dioramas ouverte (la liste LC du HUD au
    /// large) ; pas sous l'établi ouvert depuis elle.
    fn list_shown(&self) -> bool {
        !self.polish_shown()
            && !self.foe_page()
            && self.garage.in_list
            && self.screens.list.is_some()
            && self.garage.list.slot <= 5
    }

    /// *View Diorama* (état 1) ou *Pose Robo* (états 2 à 4) ouvert, ou l'une de leurs questions
    /// (états `0xE` « Reset pose? », `0xF` « Reset camera? »).
    fn dio_shown(&self) -> bool {
        self.garage.dio.is_some()
            && self.screens.dio.is_some()
            && matches!(self.garage.state, 1..=4 | 0xE | 0xF)
    }

    /// *View Diorama* et *Pose Robo* pour le HUD.
    fn hud_dio(&self, assets: &GarageAssets) -> Option<crate::garage_hud::DioValues> {
        use crate::garage_hud::{DioScreen, DioTargets, DioValues, Question};
        use hadron_sim::garage::diorama::{CHOICES, Screen, pose_places::BUTTON_Y};
        let g = &self.garage;
        let d = g.dio.as_ref()?;
        // Une question : le mode d'avant elle.
        let question = matches!(g.state, 0xE | 0xF);
        let state = if question { d.prior } else { g.state };
        let screen = match d.screen {
            Screen::View => DioScreen::View { idle: self.idle },
            Screen::Pose => {
                // La hauteur de l'équipement (−0x14000 à 0x14000), de 0 à 1.
                let h = g.place.map_or(d.height, |p| p[1]);
                DioScreen::Pose {
                    // L'écran se ferme (état 0) : le mode qu'il montrait.
                    mode: usize::try_from(state - 2).unwrap_or(self.pose_mode).min(2),
                    diorama: d.mode,
                    height: (h + 0x14000) as f32 / 0x28000 as f32,
                    place: usize::try_from(d.slot).unwrap_or(0).min(2),
                    parts: d.part_dirs,
                }
            }
        };
        let px = |(x, y): (i32, i32)| (x >> 12, y >> 12);
        let sp = &d.sprites;
        let (bx, by) = px(sp.buttons.pos);
        let targets = DioTargets {
            modes: BUTTON_Y.map(|(y0, y1)| (bx, by + (y0 + y1) / 2)),
            diorama: px(sp.badge_at()),
            gauge: px(sp.gauge_cursor_at(d.height)),
            exit: px(d.arrow.pos),
            slots: std::array::from_fn(|k| px(sp.slot_at(k))),
            parts: std::array::from_fn(|k| px(sp.mark_at(k))),
            choices: CHOICES,
        };
        let messages = &assets.art.polish.messages;
        let msg = (160..200)
            .map(|n| messages.get(n).cloned().unwrap_or_default())
            .collect();
        let text = messages.get(if g.state == 0xE { 0xB8 } else { 0xC6 });
        Some(DioValues {
            screen,
            icons: d.icons,
            page: d.page,
            question: question.then(|| Question {
                text: text.cloned().unwrap_or_default(),
                yes: d.choice,
                shown: d.choices_shown,
            }),
            targets,
            msg,
        })
    }

    /// La liste LC du HUD : la pièce choisie, la portée, toutes les lignes de la catégorie.
    fn hud_list(&self, assets: &GarageAssets) -> Option<crate::garage_hud::ListValues> {
        use crate::garage_hud::{ListValues, Row};
        use hadron_sim::garage::flags;
        let g = &self.garage;
        let slot = g.list.slot;
        if slot == 5 {
            return self.hud_dioramas(assets);
        }
        let catalog = g.parts.catalogs.get(slot)?;
        let texts = &assets.art.list.texts;
        let line = g.list.line(catalog)?;
        let worn = g.parts.equipped[slot];
        let card = |k: usize| part_card(texts, slot, k);
        // Possédée, comme la liste du jeu la montre (`flags & 2`, sinon « ??? »).
        let owned = |k: usize| catalog.lines[k].flags & 2 != 0;
        let (mut rows, mut selected, mut family) = (Vec::new(), 0, None::<String>);
        for tab in 1..=g.list.tab_count {
            let lines = catalog.tab_lines(tab);
            let Some(&first) = lines.first() else {
                continue;
            };
            let group = catalog.lines[first].group as usize;
            let name = texts.labels[slot].get(group).cloned().unwrap_or_default();
            if family.as_ref() != Some(&name) {
                rows.push(Row::Family(name.clone()));
                family = Some(name);
            }
            for k in lines {
                if k == line {
                    selected = rows.len();
                }
                rows.push(Row::Part {
                    line: k,
                    name: texts.names[slot].get(k).cloned().unwrap_or_default(),
                    owned: owned(k),
                    worn: k == worn,
                });
            }
        }
        Some(ListValues {
            slot,
            chosen: owned(line).then(|| card(line)),
            chosen_is_worn: line == worn,
            worn: card(worn),
            rows,
            selected,
            polish: !self.screens.plain_lists,
            test_fire: g.flags & flags::TEST_FIRE != 0 && !self.screens.plain_lists,
            count: None,
        })
    }

    /// La liste des dioramas (*Change Diorama*) pour le HUD : la roue de tous les dioramas vus,
    /// la fiche du choisi (son nom et le nombre possédé).
    fn hud_dioramas(&self, assets: &GarageAssets) -> Option<crate::garage_hud::ListValues> {
        use crate::garage_hud::{ListValues, PartCard, Row};
        let g = &self.garage;
        let catalog = &g.parts.dioramas;
        let names = &assets.art.dio.names;
        let line = g.list.line(catalog)?;
        let name = |k: usize| names.get(k).cloned().unwrap_or_default();
        let owned = |k: usize| catalog.lines[k].flags & 2 != 0;
        let (mut rows, mut selected) = (Vec::new(), 0);
        for tab in 1..=g.list.tab_count {
            for k in catalog.tab_lines(tab) {
                if k == line {
                    selected = rows.len();
                }
                rows.push(Row::Part {
                    line: k,
                    name: name(k),
                    owned: owned(k),
                    worn: k == g.parts.diorama,
                });
            }
        }
        let card = |k: usize| PartCard {
            name: name(k),
            ..Default::default()
        };
        Some(ListValues {
            slot: 5,
            chosen: owned(line).then(|| card(line)),
            chosen_is_worn: line == g.parts.diorama,
            worn: card(g.parts.diorama),
            rows,
            selected,
            polish: false,
            test_fire: false,
            count: Some(
                g.parts
                    .diorama_counts
                    .get(line)
                    .copied()
                    .unwrap_or(0)
                    .into(),
            ),
        })
    }

    /// Où chaque pièce portée se voit sur l'image au large du dernier tour.
    fn part_anchors(&self) -> [Option<(f32, f32)>; 5] {
        let parts = &self.garage.parts;
        let body = &parts.catalogs[0].lines[parts.equipped[0]].file;
        (self.images[1].1.iter().flatten())
            .next()
            .map_or([None; 5], |r| {
                crate::garage_hud::anchors(&r.scene.list, body)
            })
    }

    /// Haut et bas suivent le HUD au large (`on`) : les plaques du menu, une colonne de haut en
    /// bas puis l'autre ; la roue d'une liste, toute la catégorie ; en boucle. Sinon, comme le
    /// jeu (13.6).
    pub fn follow_hud(&mut self, on: bool) {
        self.garage.whole_list = on;
        self.garage.entry_order = on.then(|| {
            let columns = crate::garage_hud::arrange(&self.part_anchors());
            let mut slots = columns.into_iter().flatten().map(|slot| slot as i32);
            std::array::from_fn(|_| slots.next().unwrap_or(0))
        });
    }

    /// Ce que montre le HUD du Garage au large ([`crate::garage_hud`]) ; `None` hors du menu
    /// ([`Self::hud_ready`]).
    pub fn hud_values(&self, assets: &GarageAssets) -> Option<crate::garage_hud::GarageHudValues> {
        use crate::garage_hud::{GarageHudValues, Tab};
        use hadron_sim::garage::{flags, kinds};
        if !self.hud_ready() {
            return None;
        }
        let g = &self.garage;
        let texts = &assets.art.texts;
        let list = &assets.art.list.texts;
        let tabs = (g.columns.iter())
            .map(|c| {
                let names: Vec<(String, Option<String>)> = match c.kind {
                    kinds::DIORAMA => vec![
                        (texts.dio[0].clone(), None),
                        (texts.dio[1].clone(), None),
                        (texts.dio[2].clone(), Some(texts.diorama.clone())),
                    ],
                    kinds::POLISH => vec![(texts.polish.clone(), None)],
                    kinds::DATA => texts.data.iter().map(|t| (t.clone(), None)).collect(),
                    _ => Vec::new(),
                };
                let n = usize::try_from(c.entries).unwrap_or(0);
                Tab {
                    kind: c.kind,
                    entries: names.into_iter().take(n).collect(),
                }
            })
            .collect();
        // Les pièces portées : nom, jauges (4 pour le corps, 5 pour les autres, aucune pour les
        // jambes), description, d'après les textes de la liste (toujours ceux de la pièce portée).
        let parts = (0..5)
            .map(|slot| part_card(list, slot, g.parts.equipped[slot]))
            .collect();
        let anchors = self.part_anchors();
        Some(GarageHudValues {
            opening: None,
            closing: None,
            slots: None,
            items: None,
            records: None,
            notes: None,
            system: None,
            received: None,
            missions: None,
            ready: None,
            score: None,
            courses: None,
            stairs: None,
            arenas: None,
            ending: None,
            setup: None,
            shop: None,
            demo: (self.screens.to_start.as_ref()).map(|i| i.player.placement.cell == 0),
            foe: self.foe_page().then(|| crate::garage_hud::FoeValues {
                right: self.foe_right.unwrap_or(true),
                shown: g.flags & flags::SHOWN != 0,
                sheet: (g.in_list && g.state == 13).then_some(g.list.slot),
            }),
            battle: g.flags & flags::START_BATTLE != 0,
            data: self.data_shown().then(|| self.hud_data(assets)),
            polish: if self.polish_shown() {
                self.hud_polish(assets)
            } else {
                None
            },
            list: if self.list_shown() {
                self.hud_list(assets)
            } else {
                None
            },
            dio: if self.dio_shown() || (self.dio_passing() && g.state == 0) {
                self.hud_dio(assets)
            } else {
                None
            },
            tabs,
            column: usize::try_from(g.column).unwrap_or(0),
            entry: (g.submenu == 2).then(|| usize::try_from(g.entry).unwrap_or(0)),
            parts,
            columns: crate::garage_hud::arrange(&anchors),
            anchors,
            random: g.flags & flags::RANDOM != 0,
            test_fire: g.flags & flags::TEST_FIRE != 0,
            light: (1.0 - (g.fade.brightness().unsigned_abs() as f32 / 16.0).min(1.0))
                * (1.0 - self.passing as f32 / PASSING_TOURS).max(0.0),
        })
    }

    /// Les écrans au large du HUD du Garage (13.6) : l'écran qui porte la 3D passe en haut, sa
    /// recette dit la 3D visible partout, sur le fond du diorama (le reste de la 2D de la DS n'est
    /// pas montré : le HUD le remplace), avec un derrière au large ; la fenêtre l'élargit (`DrawList::widened`).
    pub fn wide_shots(&self, first: bool) -> Option<Shots> {
        let ((top, bottom), recipes) = &self.images[usize::from(!first)];
        let k = recipes.iter().position(Option::is_some)?;
        let recipe = recipes[k].as_ref()?;
        // La liste : la caméra de la vitrine recule (le champ 1,4 fois plus large) et l'objectif
        // glisse de 30 pixels : le Robo entier entre la fiche et la roue (maquette LC).
        let scene = if self.list_shown() && self.garage.list.slot < 5 {
            let s = &recipe.scene;
            let shift = if self.garage.list.slot == 4 {
                LEGS_SHIFT
            } else {
                LIST_SHIFT
            };
            std::sync::Arc::new(crate::hd::Hd3d {
                list: s.list.reframed(LIST_ZOOM, (shift, 0.0)),
                vram: s.vram.clone(),
                disp3dcnt: s.disp3dcnt,
            })
        } else {
            recipe.scene.clone()
        };
        // Derrière la 3D, sur toute la largeur : le fond du diorama (un ciel, une aurore…), ou le
        // nôtre à l'établi ; son milieu de 256 pixels, sous la 3D de l'écran de la DS.
        let back = if self.polish_shown() {
            crate::garage_hud::bench_back()
        } else {
            self.wide_back.get_or_init(|| self.screens.wide_back())
        };
        let other = if k == 0 { bottom } else { top };
        Some((
            (recipe.composite.clone(), other.clone()),
            [Some(over_back(recipe, scene, back)), None],
        ))
    }
}

/// Un nom de la partie (terminé par un zéro), en texte.
fn letters(bytes: &[u8]) -> String {
    (bytes.iter().take_while(|&&b| b != 0))
        .map(|&b| char::from(b))
        .collect()
}

/// Le clavier du nom `r` pour le HUD au large (un tiroir du Garage, le joueur) ; `label` : « Name »,
/// `empty` : le message du nom vide.
pub(crate) fn keyboard_values(
    r: &hadron_sim::rename::RenameScreen,
    label: &str,
    empty: &str,
) -> crate::garage_hud::KeyboardValues {
    crate::garage_hud::KeyboardValues {
        label: label.to_owned(),
        name: letters(&r.typed),
        max: r.max_len,
        tab: r.tab as usize,
        keys: std::array::from_fn(|row| {
            std::array::from_fn(|col| char::from(r.key(r.tab, row as i32, col as i32)))
        }),
        zone: r.zone,
        at: (r.col as usize, r.row as usize),
        notice: (r.zone == hadron_sim::rename::zone::MESSAGE).then(|| empty.to_owned()),
    }
}

/// « Use this name? » du clavier `r`, quand il la pose.
pub(crate) fn name_question(
    r: &hadron_sim::rename::RenameScreen,
    use_name: &str,
) -> Option<crate::garage_hud::Question> {
    (r.zone == hadron_sim::rename::zone::QUESTION).then(|| crate::garage_hud::Question {
        text: format!("{}\n{use_name}", letters(&r.validated)),
        yes: r.question_yes,
        shown: true,
    })
}

/// L'établi `p` pour le HUD au large, avec les messages du jeu : au Garage, et au concours de nettoyage
/// ([`crate::brush_contest`]).
pub(crate) fn polish_values(
    p: &hadron_sim::garage::polish::Polish,
    messages: &[String],
) -> crate::garage_hud::PolishValues {
    use hadron_sim::garage::polish::{NONE, places};
    let text = |n: usize| messages.get(n).cloned().unwrap_or_default();
    let px = |(x, y): (i32, i32)| (x >> 12, y >> 12);
    let hand = usize::from(p.left_hand);
    let spot = (p.view_mode == 2 && p.spot != NONE).then_some(usize::from(p.spot));
    // Les chiffons possédés prennent les places des icônes dans l'ordre.
    let mut place = 0;
    let icons = p.counts.map(|count| {
        (count > 0).then(|| {
            place += 1;
            px(places::ICONS[hand][place - 1][1])
        })
    });
    crate::garage_hud::PolishValues {
        tiers: std::array::from_fn(|k| p.segments.level_of(k as u16).clamp(1, 4) as u8 - 1),
        spot,
        window: p.window.win0,
        arrows: std::array::from_fn(|k| spot.is_some_and(|spot| p.neighbour(spot, k) != NONE)),
        counts: p.counts,
        icons,
        cloth: p.cloth,
        exit: px(places::CORNER[hand][1]),
        brush: (p.brush.shown).then_some((p.brush.frame, p.brush.palette, p.brush.pos)),
        sparkles: (p.sparkles.sprites.iter().flatten())
            .map(|s| (s.serial, (s.x, s.y)))
            .collect(),
        message: match p.shown_message {
            0 => None,
            1 => Some(text(0x10)),
            2 => Some(text(0x15)),
            _ => Some(format!("{}\n{}", text(0x10), text(0x15))),
        },
        msg: (9..0x16).map(text).collect(),
        contest: false,
        result: None,
    }
}

/// La recette `recipe` sur le fond `back` ([`crate::hd::BACK_WIDTH`] × 192, RGBA) de toute la largeur,
/// son milieu de 256 pixels sous la 3D de l'écran de la DS ; `scene` : sa 3D, recadrée ou non.
pub(crate) fn over_back(
    recipe: &crate::hd::HdRecipe,
    scene: std::sync::Arc<crate::hd::Hd3d>,
    back: &[u8],
) -> std::sync::Arc<crate::hd::HdRecipe> {
    let row = 4 * crate::hd::BACK_WIDTH as usize;
    let from = 4 * crate::hd::BACK_BAND as usize;
    let middle = back
        .chunks_exact(row)
        .flat_map(|r| &r[from..from + 4 * 256]);
    std::sync::Arc::new(crate::hd::HdRecipe {
        scene,
        composite: recipe.composite.clone(),
        behind: middle.copied().collect(),
        master_bright: recipe.master_bright,
        back_wide: Some(back.to_vec()),
    })
}

/// La fiche de la pièce `line` de l'emplacement `slot` : nom, jauges (4 pour le corps, 5 pour les
/// autres, aucune pour les jambes), description, d'après les textes de la liste.
pub(crate) fn part_card(
    texts: &hadron_assets::GarageListTexts,
    slot: usize,
    line: usize,
) -> crate::garage_hud::PartCard {
    let count = crate::garage_hud::GAUGES[slot].len();
    crate::garage_hud::PartCard {
        style: body_word(texts, slot, line, 5),
        charge: body_word(texts, slot, line, 4),
        name: texts.names[slot].get(line).cloned().unwrap_or_default(),
        gauges: texts.stats[slot]
            .get(line)
            .map_or(Vec::new(), |v| v[..count].to_vec()),
        description: (texts.descriptions[slot].get(line).cloned()).unwrap_or_default(),
    }
}

/// Un mot de la fiche d'un corps (emplacement 0, ligne `line`) : son attaque chargée (`at` = 4) ou
/// son style (5) ; rien pour les autres pièces.
fn body_word(
    texts: &hadron_assets::GarageListTexts,
    slot: usize,
    line: usize,
    at: usize,
) -> Option<usize> {
    let values = texts.stats[slot].get(line).filter(|_| slot == 0)?;
    usize::try_from(values[at]).ok()
}

/// Les tours où le HUD éteint l'écran quitté, au passage entre le menu et *Diorama*.
const PASSING_TOURS: f32 = 5.0;

/// Le recul de la caméra de la liste au large (13.6) : le champ 1 / 0,72 fois plus large.
const LIST_ZOOM: f64 = 0.72;
/// Le glissement de son objectif, en pixels DS (vers la gauche).
const LIST_SHIFT: f64 = -30.0;
/// Celui des jambes : le jeu les filme en plein milieu, les autres pièces à droite
/// (`hadron_sim::part_view::legs_framing`).
const LEGS_SHIFT: f64 = 3.0;

/// Les deux écrans d'une image (haut, bas) et leurs recettes haute définition.
pub type Shots = ((Vec<u8>, Vec<u8>), crate::hd::Recipes);

#[cfg(test)]
mod hud_tests {
    use super::*;

    /// La ROM et la sauvegarde de référence ; `None` sans elles (le test s'annonce et s'arrête).
    fn session() -> Option<(GarageAssets, GarageSession)> {
        session_in(None)
    }

    /// Comme [`session`], dans une langue de la ROM Europe (`fr`, `de`…) ; `None` aussi sans elle.
    fn session_in(code: Option<&str>) -> Option<(GarageAssets, GarageSession)> {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let (Ok(rom), Ok(save)) = (
            std::fs::read(root.join("rom/cra-usa.nds")),
            std::fs::read(root.join("rom/cra-usa.sav")),
        ) else {
            eprintln!("ROM ou sauvegarde absente : test ignoré.");
            return None;
        };
        let mut rom = hadron_rom::Rom::from_bytes(rom).expect("ROM");
        if let Some(code) = code {
            let Ok(europe) = std::fs::read(root.join("rom/cra-europe.nds")) else {
                eprintln!("ROM Europe absente : langue ignorée.");
                return None;
            };
            let europe = hadron_rom::Rom::from_bytes(europe).expect("ROM Europe");
            hadron_assets::use_europe_language(&mut rom, &europe, code).expect("langue");
        }
        let rom = std::sync::Arc::new(rom);
        let save = hadron_formats::read_save(&save).expect("sauvegarde");
        crate::hd::set_wanted(true);
        let mut assets = GarageAssets::load(&rom, &save).expect("Garage");
        let session = GarageSession::new(&mut assets, 1).expect("séance");
        Some((assets, session))
    }

    fn tours(assets: &mut GarageAssets, session: &mut GarageSession, keys: &[u16]) {
        let mut pad = hadron_sim::adventure::Pad::default();
        let touch = hadron_sim::garage::Touch {
            was_down: false,
            down: false,
            x: 0,
            y: 0,
        };
        for &held in keys {
            pad.read(held, 2);
            session
                .tour(assets, &mut pad, touch, None, 2)
                .expect("tour");
        }
    }

    /// 13.6 : au large, sur le menu, le HUD du Garage a ses valeurs (les cinq pièces portées,
    /// chacune son point sur le Robo, dans l'image), l'écran de la 3D (celui du bas) passe en
    /// haut avec une recette qui s'élargit, et la feuille peinte demande l'écran seul. Témoins :
    /// le réglage éteint ne peint rien ; une liste ouverte rend la main aux écrans de la DS.
    #[test]
    fn the_garage_hud_draws_the_menu_over_the_wide_robo() {
        let Some((mut assets, mut session)) = session() else {
            return;
        };
        tours(&mut assets, &mut session, &[0; 60]);
        let values = session.hud_values(&assets).expect("le menu a son HUD");
        assert_eq!(values.parts.len(), 5);
        assert!(
            values.parts.iter().all(|p| !p.name.is_empty()),
            "les noms des pièces"
        );
        assert_eq!(values.parts[1].gauges.len(), 5, "les jauges du gun");
        // Ray Mk II : style « OTHER », attaque chargée « Attack » (le panneau de la DS).
        let words = |p: &crate::garage_hud::PartCard| (p.style, p.charge);
        assert_eq!(words(&values.parts[0]), (Some(3), Some(0)));
        assert_eq!(words(&values.parts[1]), (None, None), "un corps seulement");
        for (slot, anchor) in values.anchors.iter().enumerate() {
            let (x, y) = anchor.unwrap_or_else(|| panic!("la pièce {slot} se voit"));
            assert!(
                (43.0..299.0).contains(&x) && (0.0..192.0).contains(&y),
                "pièce {slot} : {x}, {y}"
            );
        }
        let ((top, _), recipes) = session.wide_shots(false).expect("écrans au large");
        let recipe = recipes[0].as_ref().expect("la 3D en haut");
        assert!(recipes[1].is_none());
        assert_eq!(top, recipe.composite, "la photo est celle de la recette");
        assert!(recipe.back_wide.is_some(), "un derrière au large");
        assert!(
            recipe.behind.chunks(4).all(|p| p[3] == 255),
            "la 3D visible partout"
        );
        assert!(
            session.hd_images(false)[1].is_some(),
            "sur la DS, la 3D est en bas"
        );

        let mut settings = crate::enhancements::Enhancements {
            widescreen: true,
            resolution: 4,
            ..Default::default()
        };
        let art = crate::hud_wide::HudArt::load(&assets.rom).expect("police");
        let mut painter = crate::garage_hud::GarageHudPainter::default();
        let frame = settled(&mut painter, &settings, &values, &art, 1);
        assert!(frame.single_screen, "l'écran seul");
        assert!(frame.painted.is_some(), "quelque chose de peint");
        photo(recipe, &frame, "menu");

        // Témoin : le réglage éteint.
        settings.widescreen = false;
        assert!(
            painter.frame(&settings, &values, &art, 2).is_none(),
            "réglage éteint : rien"
        );
    }

    /// La feuille une fois ses fondus et ses glissements finis.
    fn settled(
        painter: &mut crate::garage_hud::GarageHudPainter,
        settings: &crate::enhancements::Enhancements,
        values: &crate::garage_hud::GarageHudValues,
        art: &crate::hud_wide::HudArt,
        tour: u64,
    ) -> crate::hud_wide::HudFrame {
        for _ in 0..12 {
            painter.frame(settings, values, art, tour);
        }
        // Une feuille n'envoie que ce qui change : passer par une autre taille la refait entière,
        // sans quoi la photo n'aurait que le dernier morceau.
        let other = crate::enhancements::Enhancements {
            resolution: if settings.resolution == 2 { 4 } else { 2 },
            ..settings.clone()
        };
        painter.frame(&other, values, art, tour);
        painter.frame(settings, values, art, tour).expect("feuille")
    }

    /// 13.6 (essai du développeur, 2026-12-15) : du menu à *View Diorama* ou *Pose Robo* et
    /// retour, aucun tour ne rend la main aux écrans de la DS ; le HUD s'éteint puis se rallume,
    /// et *Pose Robo* garde son mode en se fermant.
    #[test]
    fn the_diorama_screens_open_and_close_without_the_ds_screens() {
        use crate::garage_hud::DioScreen;
        use hadron_sim::Buttons as B;
        let Some((mut assets, mut session)) = session() else {
            return;
        };
        tours(&mut assets, &mut session, &[0; 60]);
        tours(&mut assets, &mut session, &press(B::UP, 8));
        tours(&mut assets, &mut session, &press(B::RIGHT, 20));
        for (name, change) in [("View Diorama", false), ("Pose Robo", true)] {
            let (mut dark, mut opened) = (0, false);
            let mut keys = press(B::A, 60);
            if change {
                // Y passe au mode suivant (TURN), gardé à la fermeture.
                keys.extend(press(B::Y, 30));
            }
            let closing = keys.len();
            keys.extend(press(B::B, 60));
            for (k, key) in keys.into_iter().enumerate() {
                tours(&mut assets, &mut session, &[key]);
                let values = session
                    .hud_values(&assets)
                    .unwrap_or_else(|| panic!("{name}, tour {k} : les écrans de la DS"));
                assert!(session.wide_shots(true).is_some(), "{name}, tour {k}");
                dark += usize::from(values.light == 0.0);
                opened |= values.dio.is_some();
                if let (true, Some(dio)) = (change && k > closing, &values.dio) {
                    let DioScreen::Pose { mode, .. } = dio.screen else {
                        panic!("{:?}", dio.screen);
                    };
                    assert_eq!(mode, session.pose_mode, "tour {k} : le mode gardé");
                }
            }
            assert!(opened, "{name} s'est ouvert");
            assert!(dark > 0, "{name} : un fondu entre les deux");
            assert!(session.hud_values(&assets).expect("menu").dio.is_none());
            tours(&mut assets, &mut session, &press(B::DOWN, 8));
        }
    }

    /// 13.6 (essai du développeur, 2026-12-15) : les traits du menu vers les pièces ne se coupent
    /// pour aucune pièce, quelle que soit la plaque dépliée, et les colonnes tiennent au-dessus
    /// des touches, dans les cinq langues.
    #[test]
    fn the_leaders_never_cross_and_the_plates_fit() {
        use crate::enhancements::Language;
        for (code, language) in [
            (None, Language::English),
            (Some("fr"), Language::French),
            (Some("de"), Language::German),
            (Some("es"), Language::Spanish),
            (Some("it"), Language::Italian),
        ] {
            let Some((mut assets, mut session)) = session_in(code) else {
                return;
            };
            tours(&mut assets, &mut session, &[0; 60]);
            let art = crate::hud_wide::HudArt::load(&assets.rom).expect("police");
            let lines = session.garage.parts.catalogs.iter().map(|c| c.lines.len());
            for k in 0..lines.max().expect("des pièces") {
                for slot in 0..5 {
                    let count = session.garage.parts.catalogs[slot].lines.len();
                    session.garage.parts.equipped[slot] = k % count;
                }
                // La place des pièces sur le Robo ne dépend pas de la langue.
                if code.is_none() {
                    tours(&mut assets, &mut session, &[0; 2]);
                }
                let values = session.hud_values(&assets).expect("le menu");
                let (gap, bottom) = crate::garage_hud::menu_fit(&values, &art, language);
                let names: Vec<&str> = values.parts.iter().map(|p| p.name.as_str()).collect();
                assert!(
                    code.is_some() || gap > 0.5,
                    "{names:?} : deux traits se coupent"
                );
                assert!(
                    bottom <= 178.0,
                    "{code:?} {names:?} : une colonne finit à {bottom}"
                );
            }
        }
    }

    /// 13.6 (essai du développeur, 2026-12-15) : sur les plaques, bas descend une colonne puis
    /// reprend en haut de l'autre, haut fait le chemin inverse. Témoin : sans le HUD, l'ordre du
    /// jeu (corps, gun, bombe, pod, jambes), qui change de côté à chaque pas.
    #[test]
    fn up_and_down_follow_the_plates() {
        use hadron_sim::Buttons as B;
        let Some((mut assets, mut session)) = session() else {
            return;
        };
        tours(&mut assets, &mut session, &[0; 60]);
        let mut walk = |key: B, on: bool| -> Vec<i32> {
            (0..5)
                .map(|_| {
                    session.follow_hud(on);
                    tours(&mut assets, &mut session, &press(key, 8));
                    session.garage.entry
                })
                .collect()
        };
        // À gauche gun et pod, à droite corps, bombe et jambes ; on part du corps.
        assert_eq!(walk(B::DOWN, true), [2, 4, 1, 3, 0]);
        assert_eq!(walk(B::UP, true), [3, 1, 4, 2, 0]);
        assert_eq!(walk(B::DOWN, false), [1, 2, 3, 4, 0]);
    }

    /// 13.6 (essai du développeur, 2026-12-15) : bas, puis haut, font le tour de toute la
    /// catégorie et reviennent à leur départ, chaque pièce vue une fois dans l'ordre de la roue
    /// (guns et dioramas) ; bas tenu avance aussi. Témoin : sans le HUD, haut et bas restent dans
    /// l'onglet, comme le jeu.
    #[test]
    fn up_and_down_go_round_the_whole_wheel() {
        use crate::garage_hud::Row;
        use hadron_sim::Buttons as B;
        let Some((mut assets, mut session)) = session() else {
            return;
        };
        tours(&mut assets, &mut session, &[0; 60]);
        tours(&mut assets, &mut session, &press(B::DOWN, 8));
        tours(&mut assets, &mut session, &press(B::A, 40));
        let place = |session: &GarageSession, assets: &GarageAssets| {
            let list = session.hud_values(assets).and_then(|v| v.list);
            let list = list.expect("la liste");
            let parts = |rows: &[Row]| {
                rows.iter()
                    .filter(|r| matches!(r, Row::Part { .. }))
                    .count()
            };
            (parts(&list.rows[..list.selected]), parts(&list.rows))
        };
        for (slot, name) in [(1, "les guns"), (5, "les dioramas")] {
            assert_eq!(session.garage.list.slot, slot, "{name}");
            let (start, count) = place(&session, &assets);
            eprintln!("{name} : {count} lignes");
            assert!(slot != 1 || count > 5, "les guns : plus d'un onglet");
            for (key, by) in [(B::DOWN, 1), (B::UP, count - 1)] {
                for k in 1..=count {
                    session.follow_hud(true);
                    tours(&mut assets, &mut session, &press(key, 3));
                    let (at, _) = place(&session, &assets);
                    assert_eq!(at, (start + k * by) % count, "{name}, appui {k}");
                    if slot == 1 && at == 0 && key == B::DOWN {
                        let settings = crate::enhancements::Enhancements {
                            widescreen: true,
                            resolution: 4,
                            ..Default::default()
                        };
                        let art = crate::hud_wide::HudArt::load(&assets.rom).expect("police");
                        let values = session.hud_values(&assets).expect("la liste");
                        let mut painter = crate::garage_hud::GarageHudPainter::default();
                        let frame = settled(&mut painter, &settings, &values, &art, 1);
                        let (_, recipes) = session.wide_shots(false).expect("au large");
                        photo(recipes[0].as_ref().expect("3D"), &frame, "liste_boucle");
                    }
                }
            }
            // Bas tenu : plus d'un onglet plus loin.
            let first = session.garage.list.tab;
            tours(&mut assets, &mut session, &[B::DOWN.bits(); 60]);
            assert!(
                count <= 5 || session.garage.list.tab != first,
                "{name} : bas tenu"
            );
            tours(&mut assets, &mut session, &[0; 4]);
            // Témoin : l'ordre du jeu.
            session.follow_hud(false);
            let tab = session.garage.list.tab;
            for _ in 0..8 {
                tours(&mut assets, &mut session, &press(B::DOWN, 3));
                assert_eq!(session.garage.list.tab, tab, "{name} : l'onglet du jeu");
            }
            if slot == 1 {
                tours(&mut assets, &mut session, &press(B::B, 40));
                tours(&mut assets, &mut session, &press(B::UP, 8));
                tours(&mut assets, &mut session, &press(B::RIGHT, 20));
                tours(&mut assets, &mut session, &press(B::UP, 8));
                tours(&mut assets, &mut session, &press(B::A, 60));
            }
        }
    }

    /// Une touche appuyée un tour, puis `wait` tours sans rien.
    fn press(key: hadron_sim::Buttons, wait: usize) -> Vec<u16> {
        std::iter::once(key.bits())
            .chain(std::iter::repeat_n(0, wait))
            .collect()
    }

    /// 13.6 : une liste de *Customize* ouverte au large a sa liste LC : la roue (familles et
    /// pièces de toute la catégorie, la choisie au bon endroit), la fiche (la pièce portée dit
    /// WORN), et la vitrine recadrée (le Robo glisse à gauche ; témoin : sans recadrage, il reste
    /// où la caméra du jeu le met).
    #[test]
    fn the_garage_hud_draws_the_part_list() {
        use crate::garage_hud::Row;
        use hadron_sim::Buttons as B;
        let Some((mut assets, mut session)) = session() else {
            return;
        };
        let settings = crate::enhancements::Enhancements {
            widescreen: true,
            resolution: 4,
            ..Default::default()
        };
        let art = crate::hud_wide::HudArt::load(&assets.rom).expect("police");
        let mut painter = crate::garage_hud::GarageHudPainter::default();
        tours(&mut assets, &mut session, &[0; 60]);
        // La liste des corps (la colonne s'ouvre sur le corps).
        tours(&mut assets, &mut session, &press(B::A, 40));
        let values = session.hud_values(&assets).expect("la liste a son HUD");
        let list = values.list.as_ref().expect("la liste LC");
        assert_eq!(list.slot, 0);
        assert!(
            matches!(list.rows[0], Row::Family(_)),
            "d'abord une famille"
        );
        assert!(
            matches!(
                &list.rows[list.selected],
                Row::Part {
                    worn: true,
                    owned: true,
                    ..
                }
            ),
            "sur la pièce portée"
        );
        assert!(list.chosen_is_worn);
        let (_, recipes) = session.wide_shots(false).expect("écrans au large");
        let recipe = recipes[0].clone().expect("la vitrine en haut");
        let frame = settled(&mut painter, &settings, &values, &art, 1);
        photo(&recipe, &frame, "liste_corps");
        // Le recadrage : le Robo glisse à gauche (témoin : la vitrine du jeu, sans recadrage).
        let body = &session.garage.parts.catalogs[0].lines[session.garage.parts.equipped[0]].file;
        let plain = session.hd_images(false)[0].clone().expect("la vitrine");
        let (before, after) = (
            crate::garage_hud::anchors(&plain.scene.list, body)[0].expect("corps"),
            crate::garage_hud::anchors(&recipe.scene.list, body)[0].expect("corps"),
        );
        assert!(
            after.0 < before.0 - 10.0,
            "le Robo glisse à gauche : {before:?} → {after:?}"
        );
        // La liste des guns, puis quelques lignes plus bas : l'écart avec la pièce portée.
        tours(&mut assets, &mut session, &press(B::B, 40));
        tours(&mut assets, &mut session, &press(B::DOWN, 10));
        tours(&mut assets, &mut session, &press(B::A, 40));
        for k in 0..4u64 {
            if k > 0 {
                tours(&mut assets, &mut session, &press(B::DOWN, 12));
            }
            let values = session.hud_values(&assets).expect("la liste des guns");
            assert_eq!(values.list.as_ref().expect("LC").slot, 1, "les guns");
            let (_, recipes) = session.wide_shots(false).expect("au large");
            let frame = settled(&mut painter, &settings, &values, &art, 2 + k);
            let recipe = recipes[0].as_ref().expect("vitrine");
            photo(recipe, &frame, &format!("liste_guns_{k}"));
        }
        // Les jambes, que le jeu filme en plein milieu et non à droite : là où se tiennent les guns,
        // entre la fiche et la roue.
        let seen = |session: &GarageSession, slot: usize| {
            let (_, recipes) = session.wide_shots(false).expect("au large");
            let list = &recipes[0].as_ref().expect("vitrine").scene.list;
            crate::garage_hud::anchors(list, "")[slot].expect("la pièce")
        };
        let gun = seen(&session, 1);
        tours(&mut assets, &mut session, &press(B::B, 40));
        for _ in 0..3 {
            tours(&mut assets, &mut session, &press(B::DOWN, 10));
        }
        tours(&mut assets, &mut session, &press(B::A, 60));
        let values = session.hud_values(&assets).expect("la liste des jambes");
        assert_eq!(values.list.as_ref().expect("LC").slot, 4, "les jambes");
        let (_, recipes) = session.wide_shots(false).expect("au large");
        let frame = settled(&mut painter, &settings, &values, &art, 9);
        photo(
            recipes[0].as_ref().expect("vitrine"),
            &frame,
            "liste_jambes",
        );
        let legs = seen(&session, 4);
        assert!(
            (legs.0 - gun.0).abs() < 12.0,
            "jambes {legs:?}, gun {gun:?}"
        );
    }

    /// Le milieu de notre jauge de hauteur (*TURN*), sur l'image au large.
    const W_GAUGE: f32 = crate::garage_hud::W - 17.0;

    /// Le stylet posé un tour en (x, y) sur l'écran du bas, puis `wait` tours levé.
    fn tap(
        assets: &mut GarageAssets,
        session: &mut GarageSession,
        (x, y): (i32, i32),
        wait: usize,
    ) {
        let mut pad = hadron_sim::adventure::Pad::default();
        let states = [(false, true), (true, false)];
        for (was_down, down) in states {
            let touch = hadron_sim::garage::Touch {
                was_down,
                down,
                x,
                y,
            };
            pad.read(0, 2);
            session
                .tour(assets, &mut pad, touch, None, 2)
                .expect("tour");
        }
        tours(assets, session, &vec![0; wait]);
    }

    /// 13.6 : les écrans de *Diorama* au large ont leur HUD : *View Diorama*, *Pose Robo* dans
    /// ses trois modes (choisis au stylet, comme sur la DS), la liste des dioramas (la liste LC,
    /// le nombre possédé) ; la souris touche l'image large sur l'écran du bas (pas dans une
    /// liste, dont l'image large est l'écran du haut).
    #[test]
    fn the_garage_hud_draws_the_diorama_screens() {
        use crate::garage_hud::DioScreen;
        use hadron_sim::Buttons as B;
        let Some((mut assets, mut session)) = session() else {
            return;
        };
        let settings = crate::enhancements::Enhancements {
            widescreen: true,
            resolution: 4,
            ..Default::default()
        };
        let art = crate::hud_wide::HudArt::load(&assets.rom).expect("police");
        let mut painter = crate::garage_hud::GarageHudPainter::default();
        let shot = |painter: &mut crate::garage_hud::GarageHudPainter,
                    session: &GarageSession,
                    assets: &GarageAssets,
                    name: &str,
                    tour: u64| {
            let values = session.hud_values(assets).expect("un HUD");
            let (_, recipes) = session.wide_shots(false).expect("au large");
            let frame = settled(painter, &settings, &values, &art, tour);
            photo(recipes[0].as_ref().expect("3D"), &frame, name);
            (values, frame.wide_touch)
        };
        tours(&mut assets, &mut session, &[0; 60]);
        tours(&mut assets, &mut session, &press(B::UP, 8));
        tours(&mut assets, &mut session, &press(B::RIGHT, 20));
        // View Diorama.
        tours(&mut assets, &mut session, &press(B::A, 60));
        let (values, wide_touch) = shot(&mut painter, &session, &assets, "dio_view", 1);
        let dio = values.dio.expect("View Diorama");
        assert!(matches!(dio.screen, DioScreen::View { .. }));
        assert!(wide_touch, "la souris touche l'écran du bas");
        tours(&mut assets, &mut session, &press(B::B, 60));
        // Pose Robo : POSE, puis TURN et PARTS en cliquant nos boutons (la cible de leur zone).
        tours(&mut assets, &mut session, &press(B::DOWN, 10));
        tours(&mut assets, &mut session, &press(B::A, 60));
        let mut modes = Vec::new();
        for (k, name) in ["dio_pose", "dio_turn", "dio_parts"]
            .into_iter()
            .enumerate()
        {
            if k > 0 {
                let values = session.hud_values(&assets).expect("HUD");
                let frame = painter
                    .frame(&settings, &values, &art, 20)
                    .expect("feuille");
                // Le bouton du mode k, à gauche (8, 32 + 22 k).
                let target = frame
                    .hit_at(20.0, 40.0 + 22.0 * k as f32)
                    .expect("une zone");
                let crate::hud_wide::HitTarget::Tap(x, y) = target else {
                    panic!("{target:?}");
                };
                tap(&mut assets, &mut session, (x, y), 30);
            }
            let (values, _) = shot(&mut painter, &session, &assets, name, 2 + k as u64);
            match values.dio.expect("Pose Robo").screen {
                DioScreen::Pose { mode, .. } => modes.push(mode),
                other => panic!("{other:?}"),
            }
        }
        assert_eq!(modes, [0, 1, 2], "POSE, TURN, PARTS par nos boutons");
        // TURN : notre jauge tirée vers le haut fait monter le Robo.
        let values = session.hud_values(&assets).expect("HUD");
        let frame = painter
            .frame(&settings, &values, &art, 21)
            .expect("feuille");
        let turn = frame.hit_at(20.0, 62.0).expect("TURN");
        let crate::hud_wide::HitTarget::Tap(x, y) = turn else {
            panic!()
        };
        tap(&mut assets, &mut session, (x, y), 30);
        let values = session.hud_values(&assets).expect("HUD");
        let frame = painter
            .frame(&settings, &values, &art, 22)
            .expect("feuille");
        let gauge = frame.hit_at(W_GAUGE, 96.0).expect("la jauge");
        let crate::hud_wide::HitTarget::Drag(gx, gy) = gauge else {
            panic!("{gauge:?}");
        };
        let height = |s: &GarageSession| s.garage.place.map_or(0, |p| p[1]);
        let before = height(&session);
        let mut pad = hadron_sim::adventure::Pad::default();
        for (was_down, down, y) in [
            (false, true, gy),
            (true, true, gy - 10),
            (true, true, gy - 30),
            (true, false, gy - 30),
        ] {
            let touch = hadron_sim::garage::Touch {
                was_down,
                down,
                x: gx,
                y,
            };
            pad.read(0, 2);
            session
                .tour(&mut assets, &mut pad, touch, None, 2)
                .expect("tour");
        }
        tours(&mut assets, &mut session, &[0; 10]);
        assert!(
            height(&session) > before,
            "la jauge tirée : {before} → {}",
            height(&session)
        );
        // La page General (R), puis la question (Select) : son texte du jeu, No par notre bouton.
        tours(&mut assets, &mut session, &press(B::R, 20));
        let (values, _) = shot(&mut painter, &session, &assets, "dio_general", 23);
        let page = values.dio.as_ref().expect("Pose").page;
        assert!((1..=3).contains(&page), "la page General : {page}");
        tours(&mut assets, &mut session, &press(B::SELECT, 40));
        let (values, _) = shot(&mut painter, &session, &assets, "dio_question", 24);
        let q = values
            .dio
            .as_ref()
            .and_then(|d| d.question.clone())
            .expect("la question");
        assert!(q.text.contains('?') && q.shown, "{q:?}");
        let frame = painter
            .frame(&settings, &values, &art, 25)
            .expect("feuille");
        let no = (frame.hits.iter())
            .find_map(|h| match h.target {
                crate::hud_wide::HitTarget::Tap(84, 128) => Some((84, 128)),
                _ => None,
            })
            .expect("le bouton No");
        tap(&mut assets, &mut session, no, 30);
        let values = session.hud_values(&assets).expect("HUD");
        assert!(
            values.dio.expect("Pose").question.is_none(),
            "No ferme la question"
        );
        tours(&mut assets, &mut session, &press(B::B, 80));
        // La liste des dioramas.
        tours(&mut assets, &mut session, &press(B::DOWN, 10));
        tours(&mut assets, &mut session, &press(B::A, 60));
        let (values, wide_touch) = shot(&mut painter, &session, &assets, "dio_list", 9);
        let list = values.list.expect("la liste des dioramas");
        assert_eq!(list.slot, 5);
        assert!(list.count.is_some(), "le nombre possédé");
        assert!(list.chosen_is_worn, "sur le diorama porté");
        assert!(wide_touch, "une liste : nos zones couvrent l'image");
    }

    /// 13.6, partie 4 : l'établi au large, joué par nos zones et au stylet : un chiffon choisi, une
    /// tache visée sur le Robo, frottée (elle change de rang), la voisine par sa flèche, le retour
    /// (une touche), le Robo tout propre et son message, la sortie ; puis l'établi ouvert depuis
    /// une liste. Aucun tour ne rend la main aux écrans de la DS. Témoin : la plaque ne touche pas
    /// l'écran du bas.
    #[test]
    fn the_garage_hud_draws_the_bench() {
        use crate::hud_wide::HitTarget;
        use hadron_sim::Buttons as B;
        let Some((mut assets, mut session)) = session() else {
            return;
        };
        let settings = crate::enhancements::Enhancements {
            widescreen: true,
            resolution: 4,
            ..Default::default()
        };
        let art = crate::hud_wide::HudArt::load(&assets.rom).expect("police");
        let mut painter = crate::garage_hud::GarageHudPainter::default();
        // Un tour : le HUD présent à chaque fois.
        let play = |assets: &mut GarageAssets,
                    session: &mut GarageSession,
                    keys: u16,
                    (was_down, at): (bool, Option<(i32, i32)>)| {
            let mut pad = hadron_sim::adventure::Pad::default();
            pad.read(keys, 2);
            let (x, y) = at.unwrap_or((0, 0));
            let touch = hadron_sim::garage::Touch {
                was_down,
                down: at.is_some(),
                x,
                y,
            };
            session
                .tour(assets, &mut pad, touch, None, 2)
                .expect("tour");
            assert!(session.hud_ready(), "les écrans de la DS");
        };
        let mut look = |assets: &GarageAssets, session: &GarageSession| {
            let values = session.hud_values(assets).expect("le HUD");
            settled(&mut painter, &settings, &values, &art, 1)
        };
        let shot = |session: &GarageSession, frame: &crate::hud_wide::HudFrame, name: &str| {
            let (_, recipes) = session.wide_shots(false).expect("au large");
            let recipe = recipes[0].as_ref().expect("3D");
            photo(recipe, frame, &format!("etabli_{name}"));
        };
        let none = (false, None);
        let bench =
            |session: &GarageSession| session.garage.polish.as_deref().expect("l'établi").clone();
        tours(&mut assets, &mut session, &[0; 60]);
        tours(&mut assets, &mut session, &press(B::UP, 8));
        tours(&mut assets, &mut session, &press(B::RIGHT, 12));
        tours(&mut assets, &mut session, &press(B::RIGHT, 12));
        play(&mut assets, &mut session, B::A.bits(), none);
        for _ in 0..60 {
            play(&mut assets, &mut session, 0, none);
        }
        // Des chiffons *Super* et *Dirty*, que la partie de référence n'a pas.
        {
            let p = session.garage.polish.as_mut().expect("l'établi");
            (p.counts, p.icons) = ([3, 2, 1], 3);
            let shown = p.icon_sprites[0].flags;
            for (k, icon) in p.icon_sprites.iter_mut().enumerate() {
                icon.pos = hadron_sim::garage::polish::places::ICONS[0][k][1];
                icon.flags = shown;
            }
        }
        for _ in 0..4 {
            play(&mut assets, &mut session, 0, none);
        }
        let frame = look(&assets, &session);
        assert!(frame.wide_touch, "la souris touche l'écran du bas");
        assert_eq!(frame.hit_at(30.0, 100.0), Some(HitTarget::Block));
        shot(&session, &frame, "vue");
        // Le Super, par son bouton.
        let Some(HitTarget::Tap(x, y)) = frame.hit_at(300.0, 92.0) else {
            panic!("le bouton du Super : {:?}", frame.hit_at(300.0, 92.0));
        };
        play(&mut assets, &mut session, 0, (false, Some((x, y))));
        play(&mut assets, &mut session, 0, (true, None));
        assert_eq!(bench(&session).cloth, 1, "le Super choisi");
        // Une tache visée sur le Robo (le milieu de l'écran), puis frottée.
        play(&mut assets, &mut session, 0, (false, Some((128, 96))));
        play(&mut assets, &mut session, 0, (true, None));
        for _ in 0..30 {
            play(&mut assets, &mut session, 0, none);
        }
        let spot = usize::from(bench(&session).spot);
        assert!(spot < 12, "une tache visée");
        let before = bench(&session).segments.values[spot];
        for k in 0..14 {
            let at = (112 + (k % 4) * 10, 90 + (k % 2) * 8);
            play(&mut assets, &mut session, 0, (k > 0, Some(at)));
        }
        assert!(
            bench(&session).segments.values[spot] < before,
            "la tache frottée"
        );
        let frame = look(&assets, &session);
        shot(&session, &frame, "frotte");
        // Le chiffon part à la fenêtre, accroché au stylet du tour.
        let cloth = frame.cloth.as_ref().expect("le chiffon");
        assert_eq!(cloth.at, (122.0, 98.0), "sous le stylet");
        play(&mut assets, &mut session, 0, (true, None));
        // Une flèche du bord, touchée là où on la voit.
        let arrows = (session.hud_values(&assets))
            .and_then(|v| v.polish)
            .expect("l'établi")
            .arrows;
        let k = arrows.iter().position(|&on| on).expect("une voisine");
        let (x, y) = hadron_sim::garage::polish::places::ARROWS[k][1];
        play(
            &mut assets,
            &mut session,
            0,
            (false, Some((x >> 12, y >> 12))),
        );
        play(&mut assets, &mut session, 0, (true, None));
        assert_ne!(usize::from(bench(&session).spot), spot, "la voisine");
        for _ in 0..30 {
            play(&mut assets, &mut session, 0, none);
        }
        let frame = look(&assets, &session);
        shot(&session, &frame, "voisine");
        // Tout le reste propre : le dernier frottement finit le Robo.
        let spot = usize::from(bench(&session).spot);
        {
            let p = session.garage.polish.as_mut().expect("l'établi");
            let dirty = p.segments.thresholds[1] + 1;
            p.segments.values = [0; 12];
            p.segments.values[spot] = dirty;
        }
        for k in 0..14 {
            let at = (112 + (k % 4) * 10, 90 + (k % 2) * 8);
            play(&mut assets, &mut session, 0, (k > 0, Some(at)));
        }
        play(&mut assets, &mut session, 0, (true, None));
        for _ in 0..24 {
            play(&mut assets, &mut session, 0, none);
        }
        let message = (session.hud_values(&assets)).and_then(|v| v.polish?.message);
        assert!(message.is_some(), "le message du Robo tout propre");
        let frame = look(&assets, &session);
        shot(&session, &frame, "propre");
        // Le gros plan par A, le retour par notre bouton (une touche), puis la sortie.
        for _ in 0..80 {
            play(&mut assets, &mut session, 0, none);
        }
        let key = |frame: &crate::hud_wide::HudFrame| {
            (frame.hits.iter())
                .find_map(|h| match h.target {
                    HitTarget::Key(keys) => Some(keys),
                    _ => None,
                })
                .expect("un bouton qui presse une touche")
        };
        let frame = look(&assets, &session);
        assert_eq!(key(&frame), B::A.bits());
        play(&mut assets, &mut session, B::A.bits(), none);
        for _ in 0..30 {
            play(&mut assets, &mut session, 0, none);
        }
        assert_eq!(bench(&session).view_mode, 2, "le gros plan");
        let frame = look(&assets, &session);
        assert_eq!(key(&frame), B::B.bits());
        play(&mut assets, &mut session, B::B.bits(), none);
        for _ in 0..30 {
            play(&mut assets, &mut session, 0, none);
        }
        assert_eq!(bench(&session).view_mode, 1, "la vue d'ensemble");
        let frame = look(&assets, &session);
        let exit = bench(&session).corner.pos;
        let exit = (exit.0 >> 12, exit.1 >> 12);
        assert!(
            (frame.hits.iter()).any(|h| h.target == HitTarget::Tap(exit.0, exit.1)),
            "le bouton de sortie"
        );
        play(&mut assets, &mut session, 0, (false, Some(exit)));
        play(&mut assets, &mut session, 0, (true, None));
        for _ in 0..80 {
            play(&mut assets, &mut session, 0, none);
        }
        assert!(session.garage.polish.is_none(), "sorti");
        // Depuis la liste des corps (L) : le gros plan d'emblée, et le retour à la liste.
        for key in [B::LEFT, B::LEFT, B::A] {
            play(&mut assets, &mut session, key.bits(), none);
            for _ in 0..40 {
                play(&mut assets, &mut session, 0, none);
            }
        }
        play(&mut assets, &mut session, B::L.bits(), none);
        for _ in 0..60 {
            play(&mut assets, &mut session, 0, none);
        }
        assert_eq!(bench(&session).view_mode, 2, "ouvert sur la pièce");
        let frame = look(&assets, &session);
        shot(&session, &frame, "liste");
        for _ in 0..2 {
            play(&mut assets, &mut session, B::B.bits(), none);
            for _ in 0..60 {
                play(&mut assets, &mut session, 0, none);
            }
        }
        let values = session.hud_values(&assets).expect("la liste");
        assert!(values.polish.is_none() && values.list.is_some());
    }

    /// 13.6, partie 5 : *Garage Bank* au large, joué par nos zones : les huit tiroirs parcourus en
    /// boucle, la question de *Load* refusée, puis *Save* : le nom effacé, le message du nom vide,
    /// un nom tapé sur deux onglets, confirmé, rangé. Aucun tour ne rend la main aux écrans de la
    /// DS. Témoin : hors de nos boutons, la souris ne touche rien.
    #[test]
    fn the_garage_hud_draws_the_bank() {
        use crate::garage_hud::{DataValues, GarageHudPainter};
        use crate::hud_wide::{HitTarget, HudFrame};
        use hadron_sim::Buttons as B;
        use hadron_sim::rename::zone;
        let Some((mut assets, mut session)) = session() else {
            return;
        };
        let settings = crate::enhancements::Enhancements {
            widescreen: true,
            resolution: 4,
            ..Default::default()
        };
        let art = crate::hud_wide::HudArt::load(&assets.rom).expect("police");
        let mut painter = GarageHudPainter::default();
        // Un tour, le HUD présent.
        let play = |assets: &mut GarageAssets,
                    session: &mut GarageSession,
                    keys: u16,
                    (was_down, at): (bool, Option<(i32, i32)>)| {
            let mut pad = hadron_sim::adventure::Pad::default();
            pad.read(keys, 2);
            let (x, y) = at.unwrap_or((0, 0));
            let touch = hadron_sim::garage::Touch {
                was_down,
                down: at.is_some(),
                x,
                y,
            };
            session.follow_hud(true);
            session
                .tour(assets, &mut pad, touch, None, 2)
                .expect("tour");
            assert!(session.hud_ready(), "les écrans de la DS");
        };
        let wait = |assets: &mut GarageAssets, session: &mut GarageSession, n: usize| {
            // Jusqu'à `n` tours : le temps que le Garage, ou le clavier, écoute à nouveau.
            let mut calm = 0;
            for _ in 0..n {
                play(assets, session, 0, (false, None));
                let g = &session.garage;
                let keys = g.rename.as_ref().is_none_or(|r| r.input_on);
                let still = g.ready && keys && g.delayed.is_none() && g.fade.brightness() == 0;
                calm = if still { calm + 1 } else { 0 };
                if calm > 8 {
                    break;
                }
            }
        };
        let press = |assets: &mut GarageAssets, session: &mut GarageSession, key: B, n: usize| {
            play(assets, session, key.bits(), (false, None));
            wait(assets, session, n);
        };
        let mut look = |assets: &GarageAssets, session: &GarageSession| -> (DataValues, HudFrame) {
            let values = session.hud_values(assets).expect("le HUD");
            let frame = settled(&mut painter, &settings, &values, &art, 1);
            (values.data.expect("Garage Bank"), frame)
        };
        // Le bouton sous le point (x, y) de l'image au large, touché un tour.
        let click = |assets: &mut GarageAssets,
                     session: &mut GarageSession,
                     frame: &HudFrame,
                     (x, y): (f32, f32),
                     n: usize| {
            let Some(HitTarget::Tap(tx, ty)) = frame.hit_at(x, y) else {
                panic!("pas de bouton en {x}, {y} : {:?}", frame.hit_at(x, y));
            };
            play(assets, session, 0, (false, Some((tx, ty))));
            play(assets, session, 0, (true, None));
            wait(assets, session, n);
        };
        let shot = |session: &GarageSession, frame: &HudFrame, name: &str| {
            let (_, recipes) = session.wide_shots(false).expect("au large");
            photo(
                recipes[0].as_ref().expect("3D"),
                frame,
                &format!("depot_{name}"),
            );
        };
        wait(&mut assets, &mut session, 60);
        for key in [B::UP, B::LEFT, B::LEFT] {
            press(&mut assets, &mut session, key, 12);
        }
        // *Load* : les tiroirs, en boucle.
        press(&mut assets, &mut session, B::A, 160);
        let (values, frame) = look(&assets, &session);
        assert_eq!((values.drawers.len(), values.lines.len()), (8, 6));
        assert!(frame.wide_touch);
        assert_eq!(frame.hit_at(171.0, 96.0), Some(HitTarget::Block));
        shot(&session, &frame, "charger");
        for k in 1..=8 {
            press(&mut assets, &mut session, B::DOWN, 70);
            let data = session.hud_values(&assets).and_then(|v| v.data);
            assert_eq!(
                data.expect("Garage Bank").chosen,
                k % 8,
                "le tiroir suivant"
            );
        }
        // La question, refusée par notre bouton.
        press(&mut assets, &mut session, B::A, 40);
        let (values, frame) = look(&assets, &session);
        assert!(
            values.question.is_some_and(|q| q.yes),
            "la question, sur Yes"
        );
        shot(&session, &frame, "question");
        // *No* est le premier bouton : à gauche du milieu.
        let no = (frame.hits.iter())
            .find(|h| matches!(h.target, HitTarget::Tap(80, 136)))
            .expect("No")
            .rect;
        click(
            &mut assets,
            &mut session,
            &frame,
            (no[0] + 5.0, no[1] + 5.0),
            60,
        );
        let (values, _) = look(&assets, &session);
        assert!(values.question.is_none() && values.keyboard.is_none());
        press(&mut assets, &mut session, B::B, 120);
        assert!(
            session.garage.state == 0 && !session.garage.in_list,
            "le menu"
        );
        // *Save* dans le premier tiroir : le clavier.
        press(&mut assets, &mut session, B::DOWN, 10);
        press(&mut assets, &mut session, B::A, 160);
        press(&mut assets, &mut session, B::A, 160);
        let (values, frame) = look(&assets, &session);
        let before = values.keyboard.expect("le clavier").name;
        assert!(!before.is_empty(), "le nom du tiroir");
        shot(&session, &frame, "clavier");
        // Tout effacer par notre bouton ; la touche (colonne 0, ligne 0) ; *Confirm*.
        let erase = (251.0, 49.0);
        for _ in 0..before.len() {
            click(&mut assets, &mut session, &frame, erase, 2);
        }
        let confirm = (219.0, 180.0);
        click(&mut assets, &mut session, &frame, confirm, 50);
        let (values, frame) = look(&assets, &session);
        let k = values.keyboard.expect("le clavier");
        assert!(
            k.name.is_empty() && k.notice.is_some(),
            "le nom vide : {k:?}"
        );
        shot(&session, &frame, "vide");
        let [x, y, w, h] = frame.hits[0].rect;
        click(
            &mut assets,
            &mut session,
            &frame,
            (x + w / 2.0, y + h / 2.0),
            60,
        );
        // Une majuscule, puis une minuscule du deuxième onglet.
        let (values, frame) = look(&assets, &session);
        let first = values.keyboard.expect("le clavier").keys[0][0];
        let key = (61.0, 72.0);
        click(&mut assets, &mut session, &frame, key, 4);
        click(&mut assets, &mut session, &frame, (107.0, 49.0), 4);
        let (values, frame) = look(&assets, &session);
        let k = values.keyboard.expect("le clavier");
        assert_eq!((k.tab, k.zone), (1, zone::TABS), "le deuxième onglet");
        let name = format!("{first}{}", k.keys[0][0]);
        click(&mut assets, &mut session, &frame, key, 4);
        click(&mut assets, &mut session, &frame, confirm, 50);
        let (values, frame) = look(&assets, &session);
        let question = values.question.expect("la question du nom");
        assert!(question.text.starts_with(&name), "{question:?}");
        shot(&session, &frame, "nom");
        let yes = (frame.hits.iter())
            .find(|h| matches!(h.target, HitTarget::Tap(170, 128)))
            .expect("Yes")
            .rect;
        click(
            &mut assets,
            &mut session,
            &frame,
            (yes[0] + 5.0, yes[1] + 5.0),
            160,
        );
        let parts = &session.garage.parts;
        assert_eq!(parts.drawer_names[0], name.as_bytes(), "le nom rangé");
        assert_eq!(parts.drawers[0], parts.equipped, "le Robo rangé");
        assert!(!session.garage.in_list, "le menu");
    }

    /// 13.6, partie 6 : le Garage à la souris, par nos zones : une plaque désignée, puis validée par
    /// un second clic, une ligne de la roue (d'un autre onglet aussi), la molette, une touche du
    /// bas, un onglet, un tiroir de la deuxième page, puis *Exit*. Témoin : à côté, rien ne bouge.
    #[test]
    fn the_mouse_plays_the_garage() {
        use crate::garage_hud::{GarageHudPainter, GarageHudValues};
        use crate::hud_wide::{HitTarget, HudFrame};
        use hadron_sim::Buttons as B;
        use hadron_sim::garage::{Pick, kinds};
        let Some((mut assets, mut session)) = session() else {
            return;
        };
        let settings = crate::enhancements::Enhancements {
            widescreen: true,
            resolution: 2,
            ..Default::default()
        };
        let art = crate::hud_wide::HudArt::load(&assets.rom).expect("police");
        let mut painter = GarageHudPainter::default();
        let look = |painter: &mut GarageHudPainter,
                    assets: &GarageAssets,
                    session: &GarageSession|
         -> (GarageHudValues, HudFrame) {
            let values = session.hud_values(assets).expect("le HUD");
            let frame = settled(painter, &settings, &values, &art, 1);
            (values, frame)
        };
        // Un clic en (x, y) de l'image au large, comme la fenêtre le transmet, puis `n` tours.
        let mut click = |assets: &mut GarageAssets,
                         session: &mut GarageSession,
                         (x, y): (f32, f32),
                         n: usize| {
            let (_, frame) = look(&mut painter, assets, session);
            assert!(frame.wide_touch);
            let hit = frame.hit_at(x, y);
            let mut keys = vec![0; n + 1];
            match hit {
                Some(HitTarget::Pick(pick)) => session.garage.picked = Some(pick),
                Some(HitTarget::Key(held)) => keys[0] = held,
                _ => {}
            }
            session.follow_hud(true);
            tours(assets, session, &keys);
            hit
        };
        tours(&mut assets, &mut session, &[0; 60]);
        // La plaque de la bombe (à droite, sous le corps déplié) : désignée, puis ouverte.
        let bomb = Some(HitTarget::Pick(Pick::Entry(2)));
        let x = 300.0;
        let y = {
            let mut painter = GarageHudPainter::default();
            let (_, frame) = look(&mut painter, &assets, &session);
            (20..170)
                .map(|y| y as f32)
                .find(|&y| frame.hit_at(x, y) == bomb)
                .expect("la plaque de la bombe")
        };
        assert_eq!(click(&mut assets, &mut session, (x, y + 4.0), 10), bomb);
        assert_eq!((session.garage.entry, session.garage.in_list), (2, false));
        // Témoin : au milieu du Robo, rien.
        let hit = click(&mut assets, &mut session, (171.0, 60.0), 10);
        assert_eq!(hit, Some(HitTarget::Block));
        assert_eq!((session.garage.entry, session.garage.in_list), (2, false));
        // Dépliée, elle monte sous la plaque du corps refermée : un second clic l'ouvre.
        assert_eq!(click(&mut assets, &mut session, (x, 64.0), 10), bomb);
        tours(&mut assets, &mut session, &[0; 40]);
        assert!(
            session.garage.in_list && session.garage.list.slot == 2,
            "les bombes"
        );
        // Trois lignes plus bas sur la roue, d'un clic ; puis la molette.
        let catalog = |session: &GarageSession| session.garage.parts.catalogs[2].clone();
        let line = |session: &GarageSession| session.garage.list.line(&catalog(session));
        let before = line(&session).expect("une ligne");
        let hit = click(&mut assets, &mut session, (290.0, 122.0), 12);
        let Some(HitTarget::Pick(Pick::Line(picked))) = hit else {
            panic!("une ligne de la roue : {hit:?}");
        };
        assert_ne!(picked, before);
        assert_eq!(line(&session), Some(picked), "la ligne cliquée");
        session.garage.picked = Some(Pick::Step(-3));
        tours(&mut assets, &mut session, &[0; 12]);
        assert_ne!(line(&session), Some(picked), "la molette");
        // Le retour par l'aide du bas, « B Back ».
        let hit = click(&mut assets, &mut session, (70.0, 184.0), 40);
        assert_eq!(hit, Some(HitTarget::Key(B::B.bits())));
        assert!(!session.garage.in_list, "le menu");
        // L'onglet *Garage Bank*, *Load*, un tiroir de la deuxième page.
        let bank = (session.garage.columns.iter())
            .position(|c| c.kind == kinds::DATA)
            .expect("Garage Bank") as i32;
        session.garage.picked = Some(Pick::Column(bank));
        tours(&mut assets, &mut session, &[0; 20]);
        assert_eq!(session.garage.column, bank);
        let hit = click(&mut assets, &mut session, (40.0, 48.0), 160);
        assert_eq!(hit, Some(HitTarget::Pick(Pick::Entry(0))));
        assert_eq!(session.garage.list.slot, 6, "Load, déjà choisi : ouvert");
        let hit = click(&mut assets, &mut session, (290.0, 29.0 + 17.5 * 6.0), 60);
        assert_eq!(hit, Some(HitTarget::Pick(Pick::Line(6))));
        assert_eq!((session.garage.list.tab, session.garage.list.row), (2, 2));
        click(&mut assets, &mut session, (70.0, 184.0), 120);
        // *Exit* : son onglet, puis encore.
        let exit = session.garage.columns.len() as i32 - 1;
        assert_eq!(session.garage.columns[exit as usize].kind, kinds::EXIT);
        for _ in 0..2 {
            assert_eq!(session.garage.exit_code, 0);
            session.garage.picked = Some(Pick::Column(exit));
            tours(&mut assets, &mut session, &[0; 20]);
        }
        assert_ne!(session.garage.exit_code, 0, "sorti");
    }

    /// 13.6 : le Garage d'avant un combat au large. La page *Enemy* (mode 4, le Robo montré ; mode
    /// 3, ses pièces et la fiche d'une pièce) : une colonne de plaques du côté que son Robo laisse
    /// libre, le fond du diorama sur toute la largeur ; notre Garage (mode 2) : Start lance le
    /// combat. Aucun tour aux écrans de la DS.
    #[test]
    fn the_garage_hud_draws_the_pre_battle_garage() {
        use crate::garage_hud::{GarageHudPainter, GarageHudValues};
        use crate::hud_wide::{HitTarget, HudFrame};
        use hadron_sim::Buttons as B;
        use hadron_sim::garage::{Pick, exits};
        let Some((base, _)) = session() else {
            return;
        };
        let rom = base.rom.clone();
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let save = std::fs::read(root.join("rom/cra-usa.sav")).expect("sauvegarde");
        let save = hadron_formats::read_save(&save).expect("sauvegarde");
        let settings = crate::enhancements::Enhancements {
            widescreen: true,
            resolution: 4,
            ..Default::default()
        };
        let art = crate::hud_wide::HudArt::load(&rom).expect("police");
        let mut painter = GarageHudPainter::default();
        let mut look = |assets: &GarageAssets,
                        session: &GarageSession,
                        name: &str|
         -> (GarageHudValues, HudFrame) {
            let values = session.hud_values(assets).expect("les écrans de la DS");
            let frame = settled(&mut painter, &settings, &values, &art, 1);
            let (_, recipes) = session.wide_shots(false).expect("au large");
            let recipe = recipes[0].as_ref().expect("3D");
            photo(recipe, &frame, &format!("avant_{name}"));
            (values, frame)
        };
        // Cet adversaire surfe, un peu à droite du milieu, sous un ciel nuageux.
        let commander = "cmd045";
        let (foe, _) = hadron_assets::load_commander_robo(&rom, commander).expect("Robo");
        let sheet = || crate::garage_list::ViewOnlySheet::read(&rom, commander).ok();
        let diorama = sheet().expect("fiche").diorama;
        let foe = Some((&foe, diorama.as_str()));
        for mode in [4u8, 3] {
            let mut assets = GarageAssets::load_for(&rom, &save, foe).expect("Garage");
            let mut session =
                GarageSession::before_battle(&mut assets, 0, mode, true, sheet()).expect("séance");
            tours(&mut assets, &mut session, &[0; 60]);
            let (values, frame) = look(&assets, &session, &format!("mode{mode}"));
            let page = values.foe.expect("l'adversaire");
            assert!(!page.right, "son Robo est à droite du milieu");
            assert_eq!(page.shown, mode == 4);
            let (_, recipes) = session.wide_shots(false).expect("au large");
            let back = recipes[0].as_ref().and_then(|r| r.back_wide.clone());
            let sky = back.expect("un derrière")[..4].to_vec();
            assert!(
                sky[0] > 60 && sky[2] > 60,
                "le ciel jusqu'au bord : {sky:?}"
            );
            if mode == 4 {
                // A passe la page.
                let key = HitTarget::Key(B::A.bits());
                assert!(frame.hits.iter().any(|h| h.target == key));
                tours(&mut assets, &mut session, &press(B::A, 30));
                assert_ne!(session.garage.exit_code, 0, "la page passée");
                continue;
            }
            // Le gun : sa plaque désignée, puis ouverte ; B la referme.
            let gun = HitTarget::Pick(Pick::Entry(1));
            assert_eq!(frame.hit_at(50.0, 60.0), Some(gun));
            for _ in 0..2 {
                session.garage.picked = Some(Pick::Entry(1));
                tours(&mut assets, &mut session, &[0; 40]);
                assert!(session.hud_ready(), "les écrans de la DS");
            }
            let (values, _) = look(&assets, &session, "fiche");
            assert_eq!(values.foe.and_then(|f| f.sheet), Some(1), "la fiche du gun");
            assert!(values.list.is_none(), "pas notre liste");
            tours(&mut assets, &mut session, &press(B::B, 60));
            let (values, _) = look(&assets, &session, "retour");
            assert_eq!(values.foe.and_then(|f| f.sheet), None);
        }
        // Une caméra nommée filme son Robo (elle ne se règle pas sur lui, `GarageViewOnlyCamSetup`
        // `[CRA][code lu]`) : il se voyait à peine, ou pas du tout. Témoin : la même caméra réglée
        // comme la commune ne le montre pas.
        for commander in ["cmd029", "cmd049"] {
            let (foe, _) = hadron_assets::load_commander_robo(&rom, commander).expect("Robo");
            let sheet = crate::garage_list::ViewOnlySheet::read(&rom, commander).expect("fiche");
            assert!(sheet.own_camera, "{commander}");
            let diorama = sheet.diorama.clone();
            for own_camera in [true, false] {
                let foe = Some((&foe, diorama.as_str()));
                let sheet = crate::garage_list::ViewOnlySheet {
                    own_camera,
                    ..sheet.clone()
                };
                let mut assets = GarageAssets::load_for(&rom, &save, foe).expect("Garage");
                let mut session =
                    GarageSession::before_battle(&mut assets, 0, 4, true, Some(sheet))
                        .expect("séance");
                tours(&mut assets, &mut session, &[0; 10]);
                let seen = session.part_anchors().iter().flatten().count();
                assert_eq!(seen == 5, own_camera, "{commander} : {seen} pièces vues");
            }
        }
        // Notre Garage : celui de la carte, et Start.
        let mut assets = GarageAssets::load_for(&rom, &save, None).expect("Garage");
        let mut session =
            GarageSession::before_battle(&mut assets, 0, 2, true, None).expect("séance");
        tours(&mut assets, &mut session, &[0; 60]);
        let (values, frame) = look(&assets, &session, "mode2");
        assert!(values.battle && values.foe.is_none());
        let start = HitTarget::Key(B::START.bits());
        assert!(frame.hits.iter().any(|h| h.target == start), "Start");
        tours(&mut assets, &mut session, &press(B::START, 30));
        assert_eq!(session.garage.exit_code, exits::BATTLE, "le combat");
    }

    /// 13.6 : les démos du Garage au large : le HUD suit la « main fantôme » d'un bout à l'autre,
    /// l'icône « Touch to Start!! » clignote à la place des aides, un clic n'importe où touche
    /// l'écran de la DS (il coupe la démo). Témoin : hors d'une démo, pas d'icône.
    #[test]
    #[ignore = "lent (≈ 1 min) : --include-ignored à la clôture d'une étape"]
    fn the_garage_hud_draws_the_demos() {
        use crate::hud_wide::HitTarget;
        let Some((mut assets, session)) = session() else {
            return;
        };
        assert!(session.hud_values(&assets).expect("le menu").demo.is_none());
        let rom = assets.rom.clone();
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let save = std::fs::read(root.join("rom/cra-usa.sav")).expect("sauvegarde");
        let save = hadron_formats::read_save(&save).expect("sauvegarde");
        let game = save.game.as_ref().expect("partie");
        let demos = GarageDemoAssets::load(&rom).expect("démos");
        let settings = crate::enhancements::Enhancements {
            widescreen: true,
            resolution: 4,
            ..Default::default()
        };
        let art = crate::hud_wide::HudArt::load(&rom).expect("police");
        let mut painter = crate::garage_hud::GarageHudPainter::default();
        for (rank, replay) in demos.replays.iter().enumerate() {
            let game = hadron_assets::demo_game(&rom, game, rank).expect("partie de la démo");
            assets.reload(&game.to_bytes()).expect("Garage");
            let clock = (GarageDemoAssets::DELAYS[rank], 0);
            let mut session =
                GarageSession::demo(&mut assets, 1, clock, demos.to_start.clone()).expect("démo");
            let mut pad = hadron_sim::adventure::Pad::default();
            pad.read(replay.pad_word(0), 2);
            let mut touch = hadron_sim::garage::TouchState::default();
            let (mut on, mut off, mut ds, mut k) = (0, 0, Vec::new(), 0);
            loop {
                touch.update(replay.sample(k + 1));
                let tour = session
                    .tour(&mut assets, &mut pad, touch.touch(), None, 2)
                    .expect("tour");
                pad.read(replay.pad_word(k + 1), 2);
                k += 1;
                if tour.done {
                    break;
                }
                let Some(values) = session.hud_values(&assets) else {
                    ds.push(k);
                    continue;
                };
                match values.demo {
                    Some(true) => on += 1,
                    Some(false) => off += 1,
                    None => panic!("tour {k} : pas d'icône"),
                }
                let Some(frame) = painter.frame(&settings, &values, &art, k as u64) else {
                    panic!("tour {k} : pas de feuille");
                };
                for at in [(5.0, 5.0), (171.0, 60.0), (70.0, 184.0)] {
                    let hit = frame.hit_at(at.0, at.1);
                    assert_eq!(hit, Some(HitTarget::Tap(128, 96)), "tour {k}");
                }
                if k % 100 == 60 {
                    let (_, recipes) = session.wide_shots(false).expect("au large");
                    let frame = settled(&mut painter, &settings, &values, &art, 1);
                    let name = format!("demo{rank}_{k:04}");
                    photo(recipes[0].as_ref().expect("3D"), &frame, &name);
                }
            }
            eprintln!("démo {rank} : {k} tours, icône {on} / {off}, écrans DS {ds:?}");
            assert!(k > 1000 && on > 300 && off > 300);
            assert!(ds.is_empty(), "des tours aux écrans de la DS");
        }
    }

    /// 13.6 : la boutique de pièces au large (B1) : les rayons et leur nombre
    /// d'articles, une liste et sa vitrine dans la fenêtre, la question ; la souris et la molette.
    /// Témoins : hors des rayons, un clic ne fait rien ; une pièce possédée ne s'achète pas.
    #[test]
    fn the_garage_hud_draws_the_parts_shop() {
        parts_shop(None, crate::enhancements::Language::English);
    }

    /// Le même, dans les quatre autres langues.
    #[test]
    #[ignore = "lent (≈ 30 s) : --include-ignored à la clôture d'une étape"]
    fn the_parts_shop_fits_every_language() {
        use crate::enhancements::Language;
        parts_shop(Some("fr"), Language::French);
        parts_shop(Some("de"), Language::German);
        parts_shop(Some("es"), Language::Spanish);
        parts_shop(Some("it"), Language::Italian);
    }

    fn parts_shop(code: Option<&str>, language: crate::enhancements::Language) {
        use crate::enhancements::Language;
        use crate::garage_hud::{GarageHudPainter, ShopList, ShopView};
        use crate::hud_wide::HitTarget;
        use crate::parts_shop_scene::{PartsShopArtSet, PartsShopSession};
        use hadron_sim::Buttons as B;
        use hadron_sim::garage::Pick;
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let Some((base, _)) = session_in(code) else {
            return;
        };
        let rom = base.rom.clone();
        let save = std::fs::read(root.join("rom/cra-usa.sav")).expect("sauvegarde");
        let save = hadron_formats::read_save(&save).expect("sauvegarde");
        let game = save.game.as_ref().expect("partie");
        let settings = crate::enhancements::Enhancements {
            widescreen: true,
            resolution: 4,
            language,
            europe: code.map(|_| root.join("rom/cra-europe.nds")),
            ..Default::default()
        };
        hadron_sim::adventure::scene::set_money_language(language.console_code());
        let art = crate::hud_wide::HudArt::load(&rom).expect("images");
        let set = PartsShopArtSet::load(&rom).expect("boutique");
        let mut shop = PartsShopSession::open(&rom, &set, game, "shop002").expect("boutique");
        shop.scene.shop.money = 4202;
        let mut pad = hadron_sim::adventure::Pad::default();
        let mut painter = GarageHudPainter::default();
        // Un clic en (x, y) de l'image au large, ou une touche, puis `n` tours.
        let mut play = |shop: &mut PartsShopSession, at: Option<(f32, f32)>, key: B, n: usize| {
            let hit = at.and_then(|(x, y)| {
                let values = shop.scene.hud_values(&set);
                let frame = painter.frame(&settings, &values, &art, 1)?;
                frame.hit_at(x, y)
            });
            let mut held = key.bits();
            match hit {
                Some(HitTarget::Pick(pick)) => shop.scene.shop.picked = Some(pick),
                Some(HitTarget::Key(keys)) => held = keys,
                _ => {}
            }
            for k in 0..n {
                pad.read(if k == 0 { held } else { 0 }, 2);
                assert!(shop.tour(&set, &mut pad, 2).is_none(), "sortie");
            }
            hit
        };
        let shot = |shop: &PartsShopSession, name: &str| {
            let values = shop.scene.hud_values(&set);
            let mut painter = GarageHudPainter::default();
            let frame = settled(&mut painter, &settings, &values, &art, 1);
            let ((top, _), [recipe, _]) = shop.wide_shots();
            let name = format!("boutique_{name}_{}", code.unwrap_or("en"));
            match recipe {
                Some(recipe) => photo(&recipe, &frame, &name),
                None => photo_flat(&top, &frame, &name),
            }
        };
        let list = |shop: &PartsShopSession| -> Option<ShopList> {
            match shop.scene.hud_values(&set).shop?.view {
                ShopView::List(list) => Some(list),
                _ => None,
            }
        };
        let none = B::from_bits(0);
        play(&mut shop, None, none, 60);
        assert!(list(&shop).is_none(), "les rayons");
        // Le rayon des guns désigné, puis ouvert.
        play(&mut shop, Some((123.0, 40.0)), none, 5);
        assert_eq!(shop.scene.shop.shelf, 1);
        shot(&shop, "rayons");
        let out = play(&mut shop, Some((5.0, 100.0)), none, 5);
        assert_eq!(out, Some(HitTarget::Block), "hors des rayons");
        play(&mut shop, Some((123.0, 40.0)), none, 90);
        let guns = list(&shop).expect("les guns");
        assert_eq!((guns.shelf, guns.rows.len(), guns.line), (1, 4, 0));
        assert!(guns.rows.iter().all(|r| !r.name.is_empty() && r.price > 0));
        assert_eq!(guns.card.gauges.len(), 5);
        let (_, [recipe, _]) = shop.wide_shots();
        let recipe = recipe.expect("la vitrine");
        let back = recipe.back_wide.as_ref().expect("au large");
        let shown = back.as_chunks::<4>().0.iter().filter(|p| p[3] == 255);
        let part = shown.count() as f32 / (158.0 * 97.0);
        assert!((0.95..1.0).contains(&part), "la fenêtre : {part}");
        // La troisième ligne, cliquée ; la molette, en boucle.
        play(&mut shop, Some((60.0, 70.0)), none, 60);
        assert_eq!(list(&shop).map(|l| l.line), Some(2));
        shot(&shop, "guns");
        shop.scene.shop.picked = Some(Pick::Step(2));
        play(&mut shop, None, none, 60);
        assert_eq!(list(&shop).map(|l| l.line), Some(0), "la molette boucle");
        // Achetée : la question, « Buy » cliqué.
        play(&mut shop, Some((60.0, 36.0)), none, 5);
        let asked = shop.scene.hud_values(&set).shop.expect("boutique");
        let (choices, answer) = asked.question.expect("la question");
        assert!(choices.iter().all(|c| !c.is_empty()) && answer == 0);
        shot(&shop, "question");
        play(&mut shop, Some((40.0, 146.0)), none, 60);
        assert_eq!(shop.scene.shop.money, 4202 - guns.rows[0].price);
        let guns = list(&shop).expect("la liste");
        assert!(guns.rows[0].owned && !guns.rows[0].fresh);
        play(&mut shop, Some((60.0, 36.0)), none, 5);
        assert_eq!(shop.scene.shop.state, 3, "déjà possédée");
        shot(&shop, "possede");
        if code.is_some() {
            hadron_sim::adventure::scene::set_money_language(Language::English.console_code());
            return;
        }
        // Les autres rayons, pour leurs photos ; six pods : toute la liste visible.
        for (shelf, name) in [(3, "pods"), (4, "jambes"), (5, "arenes")] {
            play(&mut shop, None, B::B, 60);
            shop.scene.shop.picked = Some(Pick::Entry(shelf));
            play(&mut shop, None, none, 5);
            play(&mut shop, None, B::A, 120);
            assert_eq!(list(&shop).map(|l| l.shelf), Some(shelf as usize));
            shop.scene.shop.picked = Some(Pick::Line(1));
            play(&mut shop, None, none, 90);
            assert_eq!(list(&shop).map(|l| l.line), Some(1));
            shot(&shop, name);
            // Chaque jambe est au milieu de sa fenêtre (filmée comme les autres pièces, elle serait
            // 27 pixels trop à gauche).
            for line in 0..if shelf == 4 { 3 } else { 0 } {
                shop.scene.shop.picked = Some(Pick::Line(line));
                play(&mut shop, None, none, 90);
                let recipe = shop.wide_shots().1[0].clone().expect("3D");
                let list = recipe.scene.list.widened(256.0 / 342.0);
                let (x, y) = crate::garage_hud::anchors(&list, "")[4].expect("les jambes");
                let x = (x - 43.0) * 342.0 / 256.0;
                assert!((x - 255.0).abs() < 6.0, "jambe {line} : x {x}");
                assert!((50.0..70.0).contains(&y), "jambe {line} : y {y}");
            }
            // Une arène tourne au milieu de sa fenêtre, sans en sortir.
            for k in 0..if shelf == 5 { 12 } else { 0 } {
                play(&mut shop, None, none, 50);
                let (x, y) = shown_box(&shop.wide_shots());
                let off = (x.0 + x.1) / 2.0 - 255.0;
                assert!(off.abs() < 14.0, "tour {k} : décentrée de {off}");
                assert!(x.0 >= 176.0 && x.1 <= 334.0, "tour {k} : {x:?}");
                assert!(y.0 >= 8.0 && y.1 <= 105.0, "tour {k} : {y:?}");
            }
        }
    }

    /// 13.6 : l'écran Items au large (I4) : les 24 objets nommés en petites images, l'objet choisi
    /// en grand à leur droite ; la croix, les clics, la molette ; la caméra libre où les cadres
    /// sortent, et B qui ramène à la collection, puis quitte. Témoin : sur les écrans de la DS, B
    /// quitte aussi depuis la caméra libre.
    #[test]
    fn the_garage_hud_draws_the_items_screen() {
        items_screen(None, crate::enhancements::Language::English);
    }

    /// Le même, dans les quatre autres langues.
    #[test]
    #[ignore = "lent : --include-ignored à la clôture d'une étape"]
    fn the_items_screen_fits_every_language() {
        use crate::enhancements::Language;
        items_screen(Some("fr"), Language::French);
        items_screen(Some("de"), Language::German);
        items_screen(Some("es"), Language::Spanish);
        items_screen(Some("it"), Language::Italian);
    }

    fn items_screen(code: Option<&str>, language: crate::enhancements::Language) {
        use crate::garage_hud::{GarageHudPainter, ITEM_COLUMNS, ItemsValues};
        use crate::hud_wide::HitTarget;
        use crate::items_scene::{ItemsScene, ItemsSession};
        use hadron_sim::Buttons as B;
        use hadron_sim::garage::Pick;
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let Some((base, _)) = session_in(code) else {
            return;
        };
        let rom = base.rom.clone();
        let settings = crate::enhancements::Enhancements {
            widescreen: true,
            resolution: 4,
            language,
            europe: code.map(|_| root.join("rom/cra-europe.nds")),
            ..Default::default()
        };
        let art = crate::hud_wide::HudArt::load(&rom).expect("images");
        let a = crate::adventure_flow::ItemsAssets::load(&rom).expect("Items");
        let (rows, setups): (Vec<_>, Vec<_>) = (a.rows.iter().zip(&a.setups))
            .filter(|(r, _)| !r.name.is_empty())
            .map(|(r, s)| (r.clone(), s.clone()))
            .unzip();
        assert_eq!(rows.len(), 24);
        let open = |grid: bool| {
            let scene = ItemsScene::new(rows.clone(), setups.clone(), &a.art, false);
            let mut items = ItemsSession::new(scene, &a.looks);
            items.scene.screen.grid = grid.then_some(ITEM_COLUMNS as i32);
            items
        };
        let mut items = open(true);
        let play = |items: &mut ItemsSession, pick: Option<Pick>, held: B, n: usize| -> bool {
            items.scene.screen.picked = pick;
            let keys = held.bits();
            (0..n).any(|k| {
                let fresh = if k == 0 { keys } else { 0 };
                items.tour(keys, fresh, false, 2, &a.looks).done
            })
        };
        let thumbs = a.thumbs();
        assert!(rows.iter().all(|r| thumbs[&r.file].width > 20));
        let shown = |items: &ItemsSession| -> ItemsValues {
            items.hud_values(thumbs).items.expect("Items")
        };
        let shot = |items: &ItemsSession, name: &str| {
            let values = items.hud_values(thumbs);
            let frame = settled(
                &mut GarageHudPainter::default(),
                &settings,
                &values,
                &art,
                1,
            );
            let (_, [recipe, _]) = items.wide_shots();
            let name = format!("items_{name}_{}", code.unwrap_or("en"));
            photo(&recipe.expect("l'objet"), &frame, &name);
            frame
        };
        let none = B::from_bits(0);
        play(&mut items, None, none, 60);
        // Chaque objet, cliqué : le sien, au milieu de sa place, sans mordre sur la collection.
        for (k, row) in rows.iter().enumerate() {
            let values = items.hud_values(thumbs);
            let mut painter = GarageHudPainter::default();
            let frame = painter.frame(&settings, &values, &art, 1).expect("HUD");
            let (x, y) = (20.0 + 26.0 * (k % 4) as f32, 40.0 + 23.4 * (k / 4) as f32);
            let hit = frame.hit_at(x, y);
            assert_eq!(hit, Some(HitTarget::Pick(Pick::Line(k))), "{}", row.name);
            play(&mut items, Some(Pick::Line(k)), none, 12);
            assert_eq!(shown(&items).name, row.name);
            let lines = crate::garage_hud::text_lines(&row.description, None, &art, language);
            assert!(lines <= 3, "{} : {lines} lignes", row.name);
            let (x, y) = shown_box(&items.wide_shots());
            assert!(x.0 >= 117.0 && x.1 <= 340.0, "{} : {x:?}", row.name);
            assert!(y.0 >= 3.0 && y.1 <= 135.0, "{} : {y:?}", row.name);
            let middle = ((x.0 + x.1) / 2.0 - 229.0).abs();
            assert!(middle < 6.0, "{} : décentré de {middle}", row.name);
        }
        play(&mut items, Some(Pick::Line(8)), none, 12);
        let frame = shot(&items, "collection");
        assert_eq!(frame.hit_at(7.0, 100.0), Some(HitTarget::Block), "le cadre");
        assert_eq!(
            frame.hit_at(229.0, 70.0),
            None,
            "l'objet : le stylet du jeu"
        );
        // La croix, la molette.
        play(&mut items, None, B::DOWN, 1);
        play(&mut items, None, none, 12);
        assert_eq!(shown(&items).line, 12);
        play(&mut items, Some(Pick::Step(-2)), none, 12);
        assert_eq!(shown(&items).line, 10);
        // La caméra libre : X et droite ; les cadres sortis, l'objet à sa place sur la DS.
        play(&mut items, None, B::X | B::RIGHT, 30);
        assert_eq!((shown(&items).line, shown(&items).free), (10, 1.0));
        let frame = shot(&items, "libre");
        assert_eq!(frame.hit_at(20.0, 40.0), None, "la collection est partie");
        let (_, [wide, _]) = items.wide_shots();
        let [_, ds] = items.hd_images(false);
        let (wide, ds) = (wide.expect("3D"), ds.expect("3D"));
        let corners = |r: &crate::hd::HdRecipe| -> Vec<(i32, i32)> {
            (r.scene.list.polygons.iter())
                .flat_map(|p| p.polygon.vertices.iter().map(|v| (v.x, v.y)))
                .collect()
        };
        assert_eq!(corners(&wide), corners(&ds), "l'objet à sa place sur la DS");
        // B : la collection revient, au même objet ; B encore : la sortie.
        assert!(!play(&mut items, None, none, 2) && !play(&mut items, None, B::B, 20));
        assert_eq!((shown(&items).line, shown(&items).free), (10, 0.0));
        assert!(!items.scene.item.free_cam && !items.scene.screen.leaving);
        assert!(play(&mut items, None, B::B, 60), "la sortie");
        let mut ds = open(false);
        play(&mut ds, None, none, 60);
        play(&mut ds, None, B::X, 10);
        play(&mut ds, None, none, 2);
        assert!(play(&mut ds, None, B::B, 60), "le témoin");
    }

    /// 13.6 : Battle Data au large (D1) : chaque onglet, sa pièce entre la liste et sa fiche ; la
    /// souris sur les lignes et les onglets, R et un clic sur la fiche de résultats, la molette ; la
    /// sortie. Les descriptions de toutes les pièces du jeu tiennent.
    #[test]
    fn the_garage_hud_draws_battle_data() {
        battle_data(None, crate::enhancements::Language::English);
    }

    /// Le même, dans les quatre autres langues.
    #[test]
    #[ignore = "lent : --include-ignored à la clôture d'une étape"]
    fn battle_data_fits_every_language() {
        use crate::enhancements::Language;
        battle_data(Some("fr"), Language::French);
        battle_data(Some("de"), Language::German);
        battle_data(Some("es"), Language::Spanish);
        battle_data(Some("it"), Language::Italian);
    }

    fn battle_data(code: Option<&str>, language: crate::enhancements::Language) {
        use crate::battle_data_scene::{
            AllParts, BattleDataArt, BattleDataContent, BattleDataPainter, BattleDataScene,
            BattleDataSession,
        };
        use crate::garage_hud::{GarageHudPainter, RecordsValues};
        use crate::hud_wide::HitTarget;
        use hadron_sim::Buttons as B;
        use hadron_sim::garage::Pick;
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let Some((base, _)) = session_in(code) else {
            return;
        };
        let rom = base.rom.clone();
        let save = std::fs::read(root.join("rom/cra-usa.sav")).expect("sauvegarde");
        let save = hadron_formats::read_save(&save).expect("sauvegarde");
        let game = save.game.as_ref().expect("partie");
        let settings = crate::enhancements::Enhancements {
            widescreen: true,
            resolution: 4,
            language,
            europe: code.map(|_| root.join("rom/cra-europe.nds")),
            ..Default::default()
        };
        let art = crate::hud_wide::HudArt::load(&rom).expect("images");
        let all = AllParts::load(&rom).expect("pièces");
        for (tab, rows) in all.rows.iter().enumerate() {
            for row in rows {
                let n = crate::garage_hud::text_lines(&row.description, Some(tab), &art, language);
                assert!(n <= 5, "{} : {n} lignes", row.name);
            }
        }
        // Huit pièces par onglet, prises dans tout le catalogue.
        let some = std::array::from_fn(|k| {
            let rows = &all.rows[k];
            (0..8).map(|i| rows[i * rows.len() / 8].clone()).collect()
        });
        let records = save.records.as_deref();
        let content = BattleDataContent::from_rows(&rom, game, records, some).expect("lignes");
        let mut painter = BattleDataPainter::load(&rom, &content).expect("modèles");
        let parts = BattleDataArt::load(&rom).expect("images");
        let scene = BattleDataScene::new(content.clone(), &parts, false);
        let mut data = BattleDataSession::new(scene, &mut painter);
        data.only_wide = true;
        let mut play = |data: &mut BattleDataSession, pick: Option<Pick>, key: B, n: usize| {
            data.scene.screen.picked = pick;
            (0..n).any(|k| {
                let key = if k == 0 { key.bits() } else { 0 };
                data.tour(key, key, 2, &mut painter).done
            })
        };
        let shown = |data: &BattleDataSession| -> RecordsValues {
            data.hud_values().records.expect("Battle Data")
        };
        let hit = |data: &BattleDataSession, x: f32, y: f32| {
            let mut painter = GarageHudPainter::default();
            let frame = painter.frame(&settings, &data.hud_values(), &art, 1);
            frame.expect("HUD").hit_at(x, y)
        };
        let none = B::from_bits(0);
        play(&mut data, None, none, 80);
        for tab in 0..6usize {
            let pick = Pick::Entry(tab as i32);
            let at = hit(&data, 17.0 + 22.0 * tab as f32, 56.0);
            assert_eq!(at, Some(HitTarget::Pick(pick)));
            play(&mut data, Some(pick), none, 100);
            // La quatrième ligne, cliquée.
            let pick = Pick::Line(3);
            assert_eq!(hit(&data, 60.0, 130.0), Some(HitTarget::Pick(pick)));
            play(&mut data, Some(pick), none, 100);
            let v = shown(&data);
            assert_eq!((v.tab, v.line, v.rows.len()), (tab, 3, 8));
            assert_eq!(v.card.name, content.rows[tab][3].name);
            let (_, [recipe, _]) = data.wide_shots();
            let recipe = recipe.expect("la vitrine");
            let frame = settled(
                &mut GarageHudPainter::default(),
                &settings,
                &data.hud_values(),
                &art,
                1,
            );
            let name = format!("infos_{tab}_{}", code.unwrap_or("en"));
            photo(&recipe, &frame, &name);
            if tab < 5 {
                let list = recipe.scene.list.widened(256.0 / 342.0);
                let (x, y) = crate::garage_hud::anchors(&list, "")[tab].expect("la pièce");
                let x = (x - 43.0) * 342.0 / 256.0;
                assert!((190.0..290.0).contains(&x), "onglet {tab} : x {x}");
                assert!((20.0..125.0).contains(&y), "onglet {tab} : y {y}");
            } else {
                for k in 0..12 {
                    play(&mut data, None, none, 50);
                    let (x, y) = shown_box(&data.wide_shots());
                    assert!(x.0 >= 141.0 && x.1 <= 341.0, "tour {k} : {x:?}");
                    assert!(y.0 >= 1.0 && y.1 <= 124.0, "tour {k} : {y:?}");
                }
            }
        }
        // La molette boucle ; R et un clic sur la fiche passent à la suivante.
        play(&mut data, Some(Pick::Step(-4)), none, 5);
        assert_eq!(shown(&data).line, 7);
        let sheet = shown(&data).sheet;
        assert_eq!(hit(&data, 40.0, 36.0), Some(HitTarget::Key(B::R.bits())));
        play(&mut data, None, B::R, 5);
        assert!(shown(&data).sheet != sheet && shown(&data).line == 7);
        assert_eq!(hit(&data, 240.0, 70.0), Some(HitTarget::Block));
        assert!(play(&mut data, None, B::B, 60), "la sortie");
    }

    /// 13.6 : Notes au large (N1) : les rubriques, une fiche et ses pages, les intercalaires ; chaque
    /// personnage en liste, son portrait à côté de sa fiche, jamais dessus (demande du développeur) ;
    /// la souris. Tous les textes tiennent.
    #[test]
    fn the_garage_hud_draws_notes() {
        notes_screen(None, crate::enhancements::Language::English);
    }

    /// Le même, dans les quatre autres langues.
    #[test]
    #[ignore = "lent : --include-ignored à la clôture d'une étape"]
    fn notes_fit_every_language() {
        use crate::enhancements::Language;
        notes_screen(Some("fr"), Language::French);
        notes_screen(Some("de"), Language::German);
        notes_screen(Some("es"), Language::Spanish);
        notes_screen(Some("it"), Language::Italian);
    }

    fn notes_screen(code: Option<&str>, language: crate::enhancements::Language) {
        use crate::garage_hud::{GarageHudPainter, NotesValues};
        use crate::hud_wide::HitTarget;
        use crate::notes_scene::{NotesArt, NotesScene, NotesSession};
        use hadron_sim::Buttons as B;
        use hadron_sim::garage::Pick;
        use hadron_sim::notes::{AdviceState, NotesScreen, Progress};
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let Some((base, _)) = session_in(code) else {
            return;
        };
        let rom = base.rom.clone();
        let settings = crate::enhancements::Enhancements {
            widescreen: true,
            resolution: 4,
            language,
            europe: code.map(|_| root.join("rom/cra-europe.nds")),
            ..Default::default()
        };
        let hud_art = crate::hud_wide::HudArt::load(&rom).expect("images");
        let art = NotesArt::load(&rom).expect("Notes");
        let tables = hadron_assets::load_advice_tables(&rom).expect("tables");
        let all = Progress {
            day: 30,
            var_38: 1,
            var_3b: !0,
            var_3c: !0,
            itm27: true,
            itm08: true,
        };
        let args = ["Player", "Rising Star", " 311", "   0"].map(str::to_owned);
        let screen = NotesScreen::new(AdviceState::default(), tables, all);
        let mut notes = NotesSession::new(NotesScene::new(screen, &art, args.to_vec()));
        let mut pad = hadron_sim::adventure::Pad::default();
        let mut play = |notes: &mut NotesSession, pick: Option<Pick>, key: B, n: usize| {
            notes.scene.screen.picked = pick;
            (0..n).find_map(|k| {
                // La touche lue à la fin d'un tour sert au suivant.
                let held = if k == 0 { key.bits() } else { 0 };
                notes.frame(&mut pad, held, false, 1)
            })
        };
        let shown =
            |notes: &NotesSession| -> NotesValues { notes.hud_values().notes.expect("Notes") };
        let sheet = |notes: &NotesSession| {
            let mut painter = GarageHudPainter::default();
            for k in 0..24 {
                painter.frame(&settings, &notes.hud_values(), &hud_art, k);
            }
            let frame = painter.frame(&settings, &notes.hud_values(), &hud_art, 1);
            frame.expect("HUD")
        };
        let shot = |notes: &NotesSession, name: &str| {
            let name = format!("notes_{name}_{}", code.unwrap_or("en"));
            photo_flat(&notes.wide_shots().0.0, &sheet(notes), &name);
        };
        // Les textes d'une fiche dans leur cadre : (largeur, lignes) au plus.
        let fits = |v: &NotesValues, name: &str| {
            let (w, n) = crate::garage_hud::text_size(&v.text, &hud_art);
            let (width, lines) = if v.characters { (97.0, 10) } else { (184.5, 9) };
            let w = if v.characters { 0.75 * w } else { w };
            assert!(w <= width && n <= lines, "{name} : {w} × {n} {:?}", v.text);
        };
        let none = B::from_bits(0);
        play(&mut notes, None, none, 90);
        shot(&notes, "rubriques");
        assert_eq!((shown(&notes).level, shown(&notes).rows.len()), (0, 5));
        // Les personnages : la troisième rubrique, cliquée deux fois.
        let hit = sheet(&notes).hit_at(40.0, 68.0);
        assert_eq!(hit, Some(HitTarget::Pick(Pick::Line(2))));
        play(&mut notes, Some(Pick::Line(2)), none, 60);
        play(&mut notes, Some(Pick::Line(2)), none, 80);
        let v = shown(&notes);
        assert!(v.characters && v.level == 1 && v.rows.len() == 34);
        let decor = {
            // Le décor seul : l'écran sans portrait (les rubriques).
            let screen = NotesScreen::new(
                AdviceState::default(),
                hadron_assets::load_advice_tables(&rom).expect("tables"),
                all,
            );
            let mut plain = NotesSession::new(NotesScene::new(screen, &art, args.to_vec()));
            plain.frame = 90;
            plain.wide_shots().0.0
        };
        for k in 0..v.rows.len() {
            play(&mut notes, Some(Pick::Line(k)), none, 120);
            let v = shown(&notes);
            fits(&v, &v.rows[k]);
            for _ in 0..4 {
                play(&mut notes, None, none, 30);
                let image = notes.wide_shots().0.0;
                let changed = (image
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .zip(decor.as_chunks::<4>().0))
                .enumerate()
                .filter(|(i, (a, b))| a != b && i / 342 < 172)
                .map(|(i, _)| i % 342);
                let (n, left) = changed.fold((0, 342), |(n, l), x| (n + 1, l.min(x)));
                assert!(
                    n > 3000 && left >= 203,
                    "{} : {n} pixels dès {left}",
                    v.rows[k]
                );
            }
            if [0, 3, 20, 33].contains(&k) {
                shot(&notes, &format!("personnage{k}"));
            }
        }
        // Le stylet sur le portrait : le suivant du même personnage.
        let hit = sheet(&notes).hit_at(270.0, 100.0);
        assert_eq!(hit, None, "le portrait : le stylet du jeu");
        // L'intercalaire ramène aux rubriques ; *Strategy Advice*, chaque sous-rubrique, chaque page.
        let hit = sheet(&notes).hit_at(40.0, 32.0);
        assert_eq!(hit, Some(HitTarget::Pick(Pick::Entry(0))));
        play(&mut notes, Some(Pick::Entry(0)), none, 60);
        assert_eq!((shown(&notes).level, shown(&notes).line), (0, 2));
        play(&mut notes, Some(Pick::Line(0)), none, 30);
        play(&mut notes, Some(Pick::Line(0)), none, 60);
        assert_eq!((shown(&notes).level, shown(&notes).rows.len()), (1, 6));
        for group in 0..6 {
            play(&mut notes, Some(Pick::Line(group)), none, 10);
            if shown(&notes).level == 1 {
                play(&mut notes, Some(Pick::Line(group)), none, 60);
            }
            let rows = shown(&notes).rows;
            assert_eq!(shown(&notes).level, 2);
            for (k, name) in rows.iter().enumerate() {
                if shown(&notes).line != k {
                    play(&mut notes, Some(Pick::Line(k)), none, 1);
                }
                for page in 0..shown(&notes).pages {
                    play(&mut notes, None, none, 100);
                    assert_eq!(shown(&notes).page, page);
                    fits(&shown(&notes), name);
                    if (group, k, page) == (0, 3, 0) {
                        shot(&notes, "fiche");
                    }
                    play(&mut notes, None, B::R, 2);
                }
            }
            play(&mut notes, None, B::B, 60);
        }
        play(&mut notes, None, B::B, 60);
        play(&mut notes, Some(Pick::Step(1)), none, 10);
        assert_eq!(shown(&notes).line, 1, "la molette : le lexique");
        play(&mut notes, None, B::A, 60);
        for (k, name) in shown(&notes).rows.iter().enumerate() {
            if k > 0 {
                play(&mut notes, Some(Pick::Line(k)), none, 1);
            }
            for _ in 0..shown(&notes).pages {
                play(&mut notes, None, none, 100);
                fits(&shown(&notes), name);
                play(&mut notes, None, B::R, 2);
            }
        }
        play(&mut notes, None, B::B, 60);
        let code = play(&mut notes, None, B::B, 60);
        assert_eq!(code, Some(hadron_sim::notes::exits::BACK), "la sortie");
    }

    /// 13.6 : les résultats de l'arcade au large (C1 et la piste) : la page *Score* à chaque moment
    /// d'un parcours, puis le classement : la piste monte avec le compte, sans reculer, les trophées
    /// arrivent en 3D dans leur panneau. Les textes tiennent.
    #[test]
    fn the_garage_hud_draws_the_arcade_score() {
        arcade_score(None, crate::enhancements::Language::English);
    }

    /// Le même, dans les quatre autres langues.
    #[test]
    #[ignore = "lent : --include-ignored à la clôture d'une étape"]
    fn the_arcade_score_fits_every_language() {
        use crate::enhancements::Language;
        arcade_score(Some("fr"), Language::French);
        arcade_score(Some("de"), Language::German);
        arcade_score(Some("es"), Language::Spanish);
        arcade_score(Some("it"), Language::Italian);
    }

    fn arcade_score(code: Option<&str>, language: crate::enhancements::Language) {
        use crate::arcade_scene::{ArcadeArtSet, ArcadeResultsScene};
        use crate::garage_hud::{GarageHudPainter, ScoreValues};
        use crate::hud_wide::HitTarget;
        use hadron_sim::Buttons as B;
        use hadron_sim::arcade::Session;
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let Some((base, _)) = session_in(code) else {
            return;
        };
        let rom = base.rom.clone();
        let settings = crate::enhancements::Enhancements {
            widescreen: true,
            resolution: 4,
            language,
            europe: code.map(|_| root.join("rom/cra-europe.nds")),
            ..Default::default()
        };
        let art = crate::hud_wide::HudArt::load(&rom).expect("images");
        let set = ArcadeArtSet::load(&rom).expect("arcade");
        let shown = |s: &ArcadeResultsScene| -> ScoreValues {
            s.hud_values(&set).score.expect("les résultats")
        };
        let sheet = |s: &ArcadeResultsScene| {
            let mut painter = GarageHudPainter::default();
            for k in 0..12 {
                painter.frame(&settings, &s.hud_values(&set), &art, k);
            }
            let frame = painter.frame(&settings, &s.hud_values(&set), &art, 12);
            frame.expect("HUD")
        };
        let shot = |s: &ArcadeResultsScene, name: &str| {
            let over = crate::garage_hud::score_overflow(&shown(s), &art, language);
            assert!(over.is_empty(), "{name} : {over:?}");
            let name = format!("score_{name}_{}", code.unwrap_or("en"));
            let ((top, _), [recipe, _]) = s.wide_shots(&set);
            match recipe {
                Some(recipe) => photo(&recipe, &sheet(s), &name),
                None => photo_flat(&top, &sheet(s), &name),
            }
        };
        let fight = |course: usize, fought: usize| {
            let mut session = Session::new(course);
            for (n, score) in [51_950, 40_250, 30_880, 38_760, 30_310]
                .into_iter()
                .enumerate()
                .take(fought)
            {
                let parts = ["corps", "gun", "bombe", "pod", "jambes"];
                session.record_fight(true, score, &parts.map(|p| format!("{p}{}", n / 2)));
            }
            session
        };
        let mut pad = hadron_sim::adventure::Pad::default();
        let mut play = |s: &mut ArcadeResultsScene, key: B, n: usize| {
            (0..n).any(|k| {
                let last = s.tour(&rom, &set, &pad).expect("tour");
                pad.read(if k == 0 { key.bits() } else { 0 }, 2);
                last
            })
        };
        let none = B::from_bits(0);
        // La page *Score* : au début, au milieu, à la fin ; chaque parcours.
        for (course, fought, flags) in [(0, 0, 0u8), (2, 3, 6), (9, 5, 15)] {
            let mut s = ArcadeResultsScene::score_page(&set, &fight(course, fought), flags);
            play(&mut s, none, 60);
            let v = shown(&s);
            assert_eq!(v.fights.iter().flatten().count(), fought);
            assert_eq!((Some(v.reached), v.given), (v.total, None));
            assert!(!v.ranking && v.special == (flags & 1 != 0));
            shot(&s, &format!("page{fought}"));
            let hit = sheet(&s).hit_at(12.0, 184.0);
            assert_eq!(hit, Some(HitTarget::Key(B::B.bits())));
            assert!(play(&mut s, B::B, 60), "la sortie");
        }
        // Le classement : la piste monte, sans jamais reculer ; puis les trois trophées, un par un.
        let mut s = ArcadeResultsScene::ranking(&set, &fight(2, 5), 0);
        let (mut before, mut steps) = (0, 0);
        for _ in 0..400 {
            play(&mut s, none, 1);
            let v = shown(&s);
            assert!(v.reached >= before, "la piste recule");
            steps += usize::from(v.reached > before);
            before = v.reached;
            if steps == 70 {
                shot(&s, "compte");
                steps += 1;
            }
            if v.given.is_some() {
                break;
            }
        }
        assert!(before == 230_580 && steps > 100, "{before} en {steps} pas");
        for (n, won) in [1, 2, 3].into_iter().enumerate() {
            play(&mut s, none, 60);
            let v = shown(&s);
            assert!(matches!(v.given, Some(Some(award)) if award == v.trophies[2 - n].1));
            assert_eq!(v.trophies.iter().filter(|t| t.2).count(), won);
            assert!(s.wide_shots(&set).1[0].is_some(), "le trophée en 3D");
            shot(&s, &format!("trophee{won}"));
            if won < 3 {
                play(&mut s, B::A, 60);
            }
        }
        assert!(play(&mut s, B::A, 60), "la sortie");
    }

    /// 13.6 : l'écran d'avant-combat au large (A1, la jauge J3) : ses boutons (deux ou trois, le
    /// stylet les ouvre), la jauge de la Fusion pure et ses états, la question ; les 46 arènes, leur
    /// nom et leur description dans leur cadre, leur 3D à droite du menu.
    #[test]
    fn the_garage_hud_draws_the_ready_screen() {
        ready_screen(None, crate::enhancements::Language::English);
    }

    /// Le même, dans les quatre autres langues.
    #[test]
    #[ignore = "lent : --include-ignored à la clôture d'une étape"]
    fn the_ready_screen_fits_every_language() {
        use crate::enhancements::Language;
        ready_screen(Some("fr"), Language::French);
        ready_screen(Some("de"), Language::German);
        ready_screen(Some("es"), Language::Spanish);
        ready_screen(Some("it"), Language::Italian);
    }

    fn ready_screen(code: Option<&str>, language: crate::enhancements::Language) {
        use crate::garage_hud::{GarageHudPainter, ReadyValues};
        use crate::hud_wide::HitTarget;
        use crate::ready_scene::{ReadyArt, ReadySession, ReadyTopArt};
        use hadron_sim::Buttons as B;
        use hadron_sim::ready::{choice, result};
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let Some((base, _)) = session_in(code) else {
            return;
        };
        let rom = base.rom.clone();
        let settings = crate::enhancements::Enhancements {
            widescreen: true,
            resolution: 4,
            language,
            europe: code.map(|_| root.join("rom/cra-europe.nds")),
            ..Default::default()
        };
        let hud_art = crate::hud_wide::HudArt::load(&rom).expect("images");
        let art = ReadyArt::load(&rom).expect("écran");
        let soul = hadron_assets::stairs_screen::load_survive_hud_art(&rom).expect("jauge");
        let soul = std::sync::Arc::new(soul);
        let lang = code.unwrap_or("en");
        let sheet = |values: &GarageHudValues| {
            let mut painter = GarageHudPainter::default();
            settled(&mut painter, &settings, values, &hud_art, 12)
        };
        use crate::garage_hud::GarageHudValues;
        let shot = |s: &ReadySession, top: &ReadyTopArt, name: &str| {
            let (_, recipes) = s.wide_shots();
            let recipe = recipes[0].as_ref().expect("3D");
            let frame = sheet(&s.hud_values(&art, top));
            photo(recipe, &frame, &format!("avantcombat_{name}_{lang}"));
        };
        let shown = |s: &ReadySession, top: &ReadyTopArt| -> ReadyValues {
            s.hud_values(&art, top).ready.expect("l'écran")
        };
        let play = |s: &mut ReadySession, top: &ReadyTopArt, key: B, n: usize| {
            (0..n).find_map(|k| s.tour(&art, top, if k == 0 { key.bits() } else { 0 }, 2))
        };
        let none = B::from_bits(0);
        // Les arènes.
        let all = crate::battle_data_scene::AllParts::load(&rom).expect("arènes");
        assert_eq!(all.rows[5].len(), 46);
        for (n, row) in all.rows[5].iter().enumerate() {
            let top = ReadyTopArt::load(&rom, &row.file, &art.texts).expect("arène");
            let mut s = ReadySession::new(&art, &top, None);
            play(&mut s, &top, none, 100);
            let v = shown(&s, &top);
            assert_eq!(v.text, top.description, "toute la description");
            let over = crate::garage_hud::ready_overflow(&v, &hud_art);
            assert!(over.is_empty(), "{} : {over:?}", row.file);
            if code.is_none() || n == 0 {
                shot(&s, &top, &format!("arene{n:02}"));
            }
        }
        // Les deux rangées de boutons : le milieu de chacun touche le sien sur la DS.
        let top = ReadyTopArt::load(&rom, "stage001", &art.texts).expect("arène");
        for (mode, row) in [(1, 2), (4, 3)] {
            let open = || {
                let mut s = ReadySession::with_mode(&art, &top, mode, None);
                for _ in 0..40 {
                    if mode == 4 {
                        s.ensure_soul(&soul, 160, true);
                    }
                    play(&mut s, &top, none, 1);
                }
                s
            };
            let s = open();
            assert!(shown(&s, &top).row.len() == row && shown(&s, &top).chosen == choice::GARAGE);
            shot(&s, &top, &format!("mode{mode}"));
            let frame = sheet(&s.hud_values(&art, &top));
            let doors = [
                (28.0, Some(result::GARAGE)),
                (68.0, (row == 3).then_some(result::SCORE)),
                (112.0, Some(result::ENEMY)),
            ];
            for (x, wanted) in doors {
                let Some(wanted) = wanted else { continue };
                let Some(HitTarget::Tap(x, y)) = frame.hit_at(x, 50.0) else {
                    panic!("un bouton");
                };
                let mut s = open();
                s.ready.touch_down = Some((x, y));
                assert_eq!(play(&mut s, &top, none, 40), Some(wanted));
            }
            let Some(HitTarget::Tap(x, y)) = frame.hit_at(68.0, 95.0) else {
                panic!("Battle");
            };
            let mut s = open();
            s.ready.touch_down = Some((x, y));
            assert_eq!(play(&mut s, &top, none, 3), None);
            assert!(shown(&s, &top).pressed && shown(&s, &top).chosen == choice::BATTLE);
            assert_eq!(play(&mut s, &top, none, 40), Some(result::BATTLE));
            // *Quit* : la question ; *No* rend le menu, *Yes* sort.
            let mut s = open();
            play(&mut s, &top, B::B, 60);
            assert!(shown(&s, &top).question.is_some_and(|(_, yes)| yes));
            shot(&s, &top, &format!("question{mode}"));
            let frame = sheet(&s.hud_values(&art, &top));
            let key = |x: f32| match frame.hit_at(x, 104.0) {
                Some(HitTarget::Key(k)) => B::from_bits(k),
                hit => panic!("une réponse : {hit:?}"),
            };
            assert_eq!(frame.hit_at(28.0, 50.0), Some(HitTarget::Block));
            assert_eq!(play(&mut s, &top, key(135.0), 60), None);
            assert!(shown(&s, &top).question.is_none());
            play(&mut s, &top, B::B, 60);
            assert_eq!(play(&mut s, &top, key(207.0), 60), Some(result::LEAVE));
        }
        // La jauge pleine, puis éteinte.
        for (name, rate, allowed) in [("pleine", 256, true), ("eteinte", 160, false)] {
            let mut s = ReadySession::new(&art, &top, Some(choice::BATTLE));
            for _ in 0..40 {
                s.ensure_soul(&soul, rate, allowed);
                play(&mut s, &top, none, 1);
            }
            assert_eq!(shown(&s, &top).soul, Some((rate as f32 / 256.0, allowed)));
            shot(&s, &top, name);
        }
    }

    /// 13.6 : *Mission Battle* au large (M1) : les groupes, les pastilles, la fiche de chaque
    /// mission, son objectif en entier ; la souris. Tous les textes tiennent.
    #[test]
    fn the_garage_hud_draws_mission_battle() {
        mission_battle(None, crate::enhancements::Language::English);
    }

    /// Le même, dans les quatre autres langues.
    #[test]
    #[ignore = "lent : --include-ignored à la clôture d'une étape"]
    fn mission_battle_fits_every_language() {
        use crate::enhancements::Language;
        mission_battle(Some("fr"), Language::French);
        mission_battle(Some("de"), Language::German);
        mission_battle(Some("es"), Language::Spanish);
        mission_battle(Some("it"), Language::Italian);
    }

    fn mission_battle(code: Option<&str>, language: crate::enhancements::Language) {
        use crate::garage_hud::{GarageHudPainter, MissionsValues};
        use crate::hud_wide::HitTarget;
        use crate::mission_check_scene::{MissionCheckArtSet, MissionCheckScene};
        use hadron_sim::Buttons as B;
        use hadron_sim::garage::Pick;
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let Some((base, _)) = session_in(code) else {
            return;
        };
        let rom = base.rom.clone();
        let settings = crate::enhancements::Enhancements {
            widescreen: true,
            resolution: 4,
            language,
            europe: code.map(|_| root.join("rom/cra-europe.nds")),
            ..Default::default()
        };
        let art = crate::hud_wide::HudArt::load(&rom).expect("images");
        let set = MissionCheckArtSet::load(&rom).expect("écran");
        let save = std::fs::read(root.join("rom/cra-usa.sav")).expect("sauvegarde");
        let save = hadron_formats::read_save(&save).expect("sauvegarde");
        let block = save.game.as_ref().expect("partie").to_bytes();
        let mut cards = hadron_assets::mission_check::mission_cards(&rom, &block, &set.system);
        assert!(cards.len() == 5 && cards.iter().all(|g| g.len() == 16));
        // Un avancement fabriqué : une mission sur six tentée seulement, une jamais.
        for (n, card) in cards.iter_mut().flatten().enumerate() {
            card.state = [3, 3, 1, 3, 3, 0][n % 6];
            card.owned = true;
        }
        let mut scene = MissionCheckScene::new(&set, cards.clone(), None);
        let mut pad = hadron_sim::adventure::Pad::default();
        let mut play = |scene: &mut MissionCheckScene, pick: Option<Pick>, key: B, n: usize| {
            scene.screen.picked = pick;
            (0..n).any(|k| {
                // La touche lue à la fin d'un tour sert au suivant.
                let done = scene.tour(&set, &mut pad, 1);
                pad.read(if k == 0 { key.bits() } else { 0 }, 1);
                done
            })
        };
        let shown = |scene: &MissionCheckScene| -> MissionsValues {
            scene.hud_values(&set).missions.expect("Mission Battle")
        };
        let sheet = |scene: &MissionCheckScene| {
            let mut painter = GarageHudPainter::default();
            for k in 0..24 {
                painter.frame(&settings, &scene.hud_values(&set), &art, k);
            }
            let frame = painter.frame(&settings, &scene.hud_values(&set), &art, 24);
            frame.expect("HUD")
        };
        let shot = |scene: &MissionCheckScene, name: &str| {
            let name = format!("missions_{name}_{}", code.unwrap_or("en"));
            photo_flat(&scene.wide_shots().0.0, &sheet(scene), &name);
        };
        let hit = |scene: &MissionCheckScene, x: f32, y: f32| sheet(scene).hit_at(x, y);
        let none = B::from_bits(0);
        play(&mut scene, None, none, 80);
        let v = shown(&scene);
        assert!(!v.open && v.group == 0 && v.groups.len() == 5);
        shot(&scene, "groupes");
        for (g, group) in cards.iter().enumerate() {
            // Le groupe, puis chaque mission.
            let at = hit(&scene, 60.0, 36.0 + 15.6 * g as f32);
            assert_eq!(at, Some(HitTarget::Pick(Pick::Entry(g as i32))));
            if g > 0 {
                play(&mut scene, Some(Pick::Entry(g as i32)), none, 3);
            }
            assert!(!shown(&scene).open && shown(&scene).group == g);
            let over = crate::garage_hud::missions_overflow(&shown(&scene), &art);
            assert!(over.is_empty(), "groupe {g} : {over:?}");
            play(&mut scene, Some(Pick::Entry(g as i32)), none, 40);
            for (n, card) in group.iter().enumerate() {
                if n > 0 {
                    play(&mut scene, Some(Pick::Line(n)), none, 2);
                }
                let v = shown(&scene);
                assert_eq!((v.open, v.group, v.rank), (true, g, n));
                assert_eq!(v.playable, card.state & 2 != 0);
                assert_eq!(v.rules.is_empty(), card.state == 0);
                // Toutes les fiches, même celles d'une mission que cette partie n'a pas tentée.
                assert!(card.whole_goal.starts_with(&card.goal));
                let over = crate::garage_hud::missions_overflow(&v, &art);
                assert!(over.is_empty(), "mission {g}-{n} : {over:?}");
                if [(0, 0), (3, 1), (4, 1), (3, 13)].contains(&(g, n)) {
                    shot(&scene, &format!("fiche{g}_{n}"));
                }
            }
            play(&mut scene, None, B::B, 40);
        }
        // Une pastille du groupe fermé l'ouvre sur elle ; un groupe y ramène.
        let at = hit(&scene, 183.0, 69.0);
        assert_eq!(at, Some(HitTarget::Pick(Pick::Line(8))));
        play(&mut scene, Some(Pick::Line(8)), none, 1);
        assert_eq!((shown(&scene).open, shown(&scene).rank), (true, 8));
        play(&mut scene, None, none, 40);
        assert_eq!((scene.screen.state, shown(&scene).rank), (5, 8));
        play(&mut scene, Some(Pick::Entry(1)), none, 40);
        assert_eq!((scene.screen.state, shown(&scene).group), (2, 1));
        play(&mut scene, Some(Pick::Step(-2)), none, 2);
        assert_eq!(shown(&scene).group, 4, "la molette, en boucle");
        // Un second clic relance une mission réussie, et elle seule.
        play(&mut scene, Some(Pick::Line(0)), none, 40);
        let state = |n: usize| cards[4][n].state;
        let tried = (0..16).find(|&n| state(n) == 1).expect("tentée");
        let cleared = (0..16).find(|&n| state(n) == 3).expect("réussie");
        play(&mut scene, Some(Pick::Line(tried)), none, 2);
        assert!(!play(&mut scene, Some(Pick::Line(tried)), none, 60));
        play(&mut scene, Some(Pick::Line(cleared)), none, 2);
        assert!(play(&mut scene, Some(Pick::Line(cleared)), none, 60));
        assert!(scene.screen.chosen && usize::from(scene.screen.rank) == cleared);
    }

    /// 13.6 : System au large (S1) : les trois lignes et leur aperçu, la question ; tout ce qui se
    /// clique ; tous les textes tiennent.
    #[test]
    fn the_garage_hud_draws_system() {
        system_screen(None, crate::enhancements::Language::English);
    }

    /// Le même, dans les quatre autres langues.
    #[test]
    #[ignore = "lent : --include-ignored à la clôture d'une étape"]
    fn system_fits_every_language() {
        use crate::enhancements::Language;
        system_screen(Some("fr"), Language::French);
        system_screen(Some("de"), Language::German);
        system_screen(Some("es"), Language::Spanish);
        system_screen(Some("it"), Language::Italian);
    }

    fn system_screen(code: Option<&str>, language: crate::enhancements::Language) {
        use crate::adventure_flow::SystemAssets;
        use crate::garage_hud::{GarageHudPainter, SystemValues};
        use crate::hud_wide::HitTarget;
        use crate::system_scene::SystemScene;
        use hadron_sim::Buttons as B;
        use hadron_sim::garage::Pick;
        use hadron_sim::options::{SystemScreen, Tour, pick_value};
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let Some((base, _)) = session_in(code) else {
            return;
        };
        let rom = base.rom.clone();
        let settings = crate::enhancements::Enhancements {
            widescreen: true,
            resolution: 4,
            language,
            europe: code.map(|_| root.join("rom/cra-europe.nds")),
            ..Default::default()
        };
        let art = crate::hud_wide::HudArt::load(&rom).expect("images");
        // Les vignettes refilmées ressemblent à celles du jeu : même ciel, mêmes murets, à quelques
        // couleurs près (le jeu a photographié une version de travail, sans emblèmes).
        let file = |f: &str| {
            hadron_assets::plain_file(&rom, &format!("scenario/system.lz/{f}")).expect("fichier")
        };
        let photos = hadron_formats::render_screen(
            &hadron_formats::read_screen(&file("down_bg2.NSCR")).expect("carte"),
            &hadron_formats::read_tiles(&file("down_back.NCGR")).expect("tuiles"),
            &hadron_formats::read_palette(&file("down_plt.NCLR")).expect("couleurs"),
        )
        .expect("photos");
        let apart = |view: &crate::hud_wide::HudSheet, left: usize| {
            let small = view.reduced((112.0, 96.0));
            let total: u64 = (0..112 * 96)
                .map(|k| {
                    let photo =
                        photos.pixels[(48 + k / 112) * photos.width as usize + left + k % 112];
                    (0..3)
                        .map(|c| u64::from(photo[c].abs_diff(small.rgba[4 * k + c])))
                        .sum::<u64>()
                })
                .sum();
            total as f64 / (3 * 112 * 96) as f64
        };
        let [normal, rear] = &art.system.views;
        let same = [apart(normal, 8), apart(rear, 136)];
        let crossed = [apart(normal, 136), apart(rear, 8)];
        // (Mesuré : 28,6 et 23,8 ; l'une pour l'autre, 65,8 et 56,6.)
        assert!(
            same.iter().all(|&d| d < 32.0) && crossed.iter().all(|&d| d > 50.0),
            "vignettes : écart {same:.1?}, croisées {crossed:.1?}"
        );
        let a = SystemAssets::load(&rom).expect("System");
        let screen = SystemScreen::new(0, 0, 6, false);
        let mut scene = SystemScene::new(
            screen,
            &a.top,
            a.obj.clone(),
            a.texts.clone(),
            a.bottom.clone(),
            a.obj_down.clone(),
        );
        scene.first_draw();
        let mut pad = hadron_sim::adventure::Pad::default();
        let mut play = |scene: &mut SystemScene, pick: Option<Pick>, key: B, n: usize| {
            scene.screen.picked = pick;
            let mut out = Tour::default();
            for k in 0..n {
                // La touche lue à la fin d'un tour sert au suivant.
                let tour = scene.tour(&mut pad, 2);
                pad.read(if k == 0 { key.bits() } else { 0 }, 2);
                out.sounds.extend(tour.sounds);
                out.saved = out.saved.or(tour.saved);
                out.done |= tour.done;
            }
            out
        };
        let shown =
            |scene: &SystemScene| -> SystemValues { scene.hud_values().system.expect("System") };
        let sheet = |scene: &SystemScene| {
            let mut painter = GarageHudPainter::default();
            for k in 0..12 {
                painter.frame(&settings, &scene.hud_values(), &art, k);
            }
            let frame = painter.frame(&settings, &scene.hud_values(), &art, 12);
            frame.expect("HUD")
        };
        let check = |scene: &SystemScene, name: &str| {
            let over = crate::garage_hud::system_overflow(&shown(scene), &art);
            assert!(over.is_empty(), "{name} : {over:?}");
            let name = format!("system_{name}_{}", code.unwrap_or("en"));
            photo_flat(&scene.wide_shots().0.0, &sheet(scene), &name);
        };
        let hit = |scene: &SystemScene, x: f32, y: f32| sheet(scene).hit_at(x, y);
        let none = B::from_bits(0);
        play(&mut scene, None, none, 60);
        assert_eq!((shown(&scene).line, shown(&scene).values), (0, [0; 3]));
        check(&scene, "touches");
        // Chaque configuration, cliquée : ses six boutons disent autre chose.
        let first = shown(&scene).actions;
        for k in 1..5 {
            let at = Pick::Line(pick_value(0, k));
            let x = 25.0 + 25.6 * k as f32;
            assert_eq!(hit(&scene, x, 62.0), Some(HitTarget::Pick(at)));
            let tour = play(&mut scene, Some(at), none, 40);
            assert_eq!(tour.sounds, [hadron_sim::options::sounds::MOVE]);
            assert!(shown(&scene).values[0] == k && shown(&scene).actions != first);
            let idle = shown(&scene).actions.iter().filter(|a| a.1).count();
            assert_eq!(idle, 1, "un seul bouton sans effet");
            check(&scene, &format!("touches{k}"));
            // Déjà choisie : rien, pas même un son.
            assert_eq!(play(&mut scene, Some(at), none, 2), Tour::default());
        }
        // La main : *Lefty* à gauche, *Righty* à droite, comme sur la DS.
        let lefty = Pick::Line(pick_value(1, 1));
        assert_eq!(hit(&scene, 40.0, 98.0), Some(HitTarget::Pick(lefty)));
        play(&mut scene, Some(lefty), none, 60);
        assert_eq!((shown(&scene).line, shown(&scene).values), (1, [4, 1, 0]));
        check(&scene, "gaucher");
        play(&mut scene, Some(Pick::Line(pick_value(1, 0))), none, 60);
        check(&scene, "droitier");
        // L'étiquette de la caméra, puis la vignette de droite.
        assert_eq!(
            hit(&scene, 76.0, 140.0),
            Some(HitTarget::Pick(Pick::Entry(2)))
        );
        play(&mut scene, Some(Pick::Entry(2)), none, 60);
        check(&scene, "camera");
        let rear = Pick::Line(pick_value(2, 1));
        assert_eq!(hit(&scene, 290.0, 80.0), Some(HitTarget::Pick(rear)));
        play(&mut scene, Some(rear), none, 60);
        assert_eq!((shown(&scene).line, shown(&scene).values), (2, [4, 0, 1]));
        check(&scene, "arriere");
        // La question : A et B seuls se touchent ; B la ferme, sans sortir (comme le jeu).
        play(&mut scene, None, B::A, 20);
        check(&scene, "question");
        assert_eq!(hit(&scene, 160.0, 80.0), Some(HitTarget::Key(B::A.bits())));
        assert_eq!(hit(&scene, 160.0, 104.0), Some(HitTarget::Key(B::B.bits())));
        assert_eq!(hit(&scene, 25.0, 62.0), Some(HitTarget::Block));
        play(&mut scene, Some(Pick::Entry(0)), none, 2);
        assert_eq!(
            shown(&scene).line,
            2,
            "la souris sans effet sous la question"
        );
        assert!(!play(&mut scene, None, B::B, 30).done && !scene.screen.confirming);
        // La molette passe d'une ligne à l'autre, en boucle ; R remet tout.
        play(&mut scene, Some(Pick::Step(1)), none, 10);
        assert_eq!(shown(&scene).line, 0);
        play(&mut scene, None, B::R, 10);
        assert_eq!(shown(&scene).values, [0; 3]);
        play(&mut scene, Some(lefty), none, 10);
        play(&mut scene, None, B::A, 10);
        let tour = play(&mut scene, None, B::A, 30);
        assert!(tour.done && tour.saved == Some([0, 5, 6]), "{tour:?}");
    }

    /// Le cadre de ce que la 3D peint sur l'image au large (une arène, une boîte : pas de décor
    /// autour) : de gauche à droite, de haut en bas.
    fn shown_box(shots: &Shots) -> ((f32, f32), (f32, f32)) {
        let scene = &shots.1[0].as_ref().expect("3D").scene;
        let image = crate::software::render_list(
            &mut hadron_raster::render::Renderer::new(),
            &scene.vram,
            &scene.list.widened(256.0 / 342.0),
        )
        .to_rgba8();
        let (mut x, mut y) = ((342.0f32, 0.0f32), (192.0f32, 0.0f32));
        for (i, p) in image.as_chunks::<4>().0.iter().enumerate() {
            if p[3] > 0 {
                let (px, py) = ((i % 256) as f32 * 342.0 / 256.0, (i / 256) as f32);
                (x, y) = ((x.0.min(px), x.1.max(px)), (y.0.min(py), y.1.max(py)));
            }
        }
        (x, y)
    }

    /// 13.6 : la boutique de dioramas au large (B1) : les huit boîtes, l'achat à la souris, la
    /// fenêtre qui s'agrandit jusqu'au plein écran, le diorama révélé, le retour. Témoin : une boîte
    /// vendue ne s'achète plus.
    #[test]
    fn the_garage_hud_draws_the_diorama_shop() {
        use crate::garage_hud::{GarageHudPainter, ShopView};
        use crate::hud_wide::HitTarget;
        use crate::item_shop_scene::{ItemShopArtSet, ItemShopSession};
        use hadron_sim::Buttons as B;
        use hadron_sim::garage::Pick;
        let Some((base, _)) = session() else {
            return;
        };
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let rom = base.rom.clone();
        let save = std::fs::read(root.join("rom/cra-usa.sav")).expect("sauvegarde");
        let save = hadron_formats::read_save(&save).expect("sauvegarde");
        let game = save.game.as_ref().expect("partie");
        let settings = crate::enhancements::Enhancements {
            widescreen: true,
            resolution: 4,
            ..Default::default()
        };
        let art = crate::hud_wide::HudArt::load(&rom).expect("images");
        let set = ItemShopArtSet::load(&rom).expect("boutique");
        let mut shop = ItemShopSession::open(&rom, &set, game, "shop100").expect("boutique");
        let mut pad = hadron_sim::adventure::Pad::default();
        let mut rand = hadron_sim::Rand::from_seed(5);
        let mut play = |shop: &mut ItemShopSession, pick: Option<Pick>, key: B, n: usize| {
            shop.scene.shop.picked = pick;
            for k in 0..n {
                pad.read(if k == 0 { key.bits() } else { 0 }, 2);
                let done = shop.tour(&rom, &set, &mut pad, &mut rand, 2);
                assert!(!done.expect("tour"), "sortie");
            }
        };
        let frame = |shop: &ItemShopSession| {
            let values = shop.scene.hud_values(&set);
            settled(
                &mut GarageHudPainter::default(),
                &settings,
                &values,
                &art,
                1,
            )
        };
        let shot = |shop: &ItemShopSession, name: &str| {
            let ((top, _), [recipe, _]) = shop.wide_shots();
            let (frame, name) = (frame(shop), format!("dioramas_{name}"));
            match recipe {
                Some(recipe) => photo(&recipe, &frame, &name),
                None => photo_flat(&top, &frame, &name),
            }
        };
        // La part de l'image où la vitrine se voit.
        let open = |shop: &ItemShopSession| {
            let (_, [recipe, _]) = shop.wide_shots();
            let back = recipe.and_then(|r| r.back_wide.clone()).expect("3D");
            let shown = back.as_chunks::<4>().0.iter().filter(|p| p[3] == 255);
            shown.count() as f32 / (342.0 * 192.0)
        };
        let none = B::from_bits(0);
        play(&mut shop, None, none, 60);
        shot(&shop, "boites");
        let small = open(&shop);
        assert!((0.2..0.25).contains(&small), "la fenêtre : {small}");
        // La boîte tourne au milieu de sa fenêtre (176 à 334, 25 à 121).
        for k in 0..12 {
            play(&mut shop, None, none, 20);
            let (x, y) = shown_box(&shop.wide_shots());
            let off = ((x.0 + x.1) / 2.0 - 255.0, (y.0 + y.1) / 2.0 - 73.0);
            assert!(off.0.abs() < 4.0 && off.1.abs() < 4.0, "tour {k} : {off:?}");
        }
        let sixth = HitTarget::Pick(Pick::Entry(5));
        assert_eq!(frame(&shop).hit_at(65.0, 90.0), Some(sixth));
        play(&mut shop, Some(Pick::Entry(5)), none, 20);
        assert_eq!(shop.scene.shop.cursor, 5);
        let money = shop.scene.shop.money;
        play(&mut shop, Some(Pick::Entry(5)), none, 10);
        assert!(frame(&shop).hit_at(40.0, 146.0).is_some(), "la question");
        shot(&shop, "question");
        play(&mut shop, Some(Pick::Entry(0)), none, 1);
        assert!(shop.scene.shop.money < money, "achetée");
        // La fenêtre s'agrandit sans jamais rétrécir, jusqu'à tout l'écran.
        let mut before = small;
        for k in 0..60 {
            play(&mut shop, None, none, 1);
            let now = open(&shop);
            assert!(now >= before - 0.001, "tour {k} : {before} puis {now}");
            before = now;
            if k == 26 {
                shot(&shop, "agrandie");
            }
        }
        assert!(before > 0.999, "tout l'écran : {before}");
        shot(&shop, "ouverture");
        play(&mut shop, None, none, 200);
        let view = shop.scene.hud_values(&set).shop.expect("boutique").view;
        let ShopView::Opened { name, ready } = view else {
            panic!("{view:?}");
        };
        assert!(ready && name.is_some_and(|n| !n.is_empty()), "révélé");
        shot(&shop, "revele");
        play(&mut shop, None, B::A, 90);
        let view = shop.scene.hud_values(&set).shop.expect("boutique").view;
        assert!(matches!(view, ShopView::Boxes { kinds, .. } if kinds[5] == 0));
        let money = shop.scene.shop.money;
        play(&mut shop, Some(Pick::Entry(5)), none, 20);
        assert_eq!((shop.scene.shop.state, shop.scene.shop.money), (1, money));
        shot(&shop, "vendue");
        play(&mut shop, Some(Pick::Entry(0)), none, 20);
        assert!((open(&shop) - small).abs() < 0.001, "la fenêtre revenue");
    }

    /// 13.6 : l'écran FREE BATTLE au large (F3), dans les cinq langues : les dix pièces, les trois
    /// réglages ; la souris y touche ce que la DS a au même endroit (une rangée, un réglage,
    /// l'autre Robo), la molette parcourt les rangées ; rien ne déborde. Témoins : le CPU éteint,
    /// ses réglages ne se touchent plus ; hors des plaques, rien.
    #[test]
    fn the_garage_hud_draws_the_free_battle_screen() {
        use crate::enhancements::Language;
        use crate::garage_hud::GarageHudPainter;
        use crate::hud_wide::{HitTarget, HudFrame};
        use crate::kiosk_session::{Door, KioskSession};
        use hadron_sim::Buttons as B;
        use hadron_sim::garage::Pick;
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        for (code, language) in [
            (None, Language::English),
            (Some("fr"), Language::French),
            (Some("de"), Language::German),
            (Some("es"), Language::Spanish),
            (Some("it"), Language::Italian),
        ] {
            let Some((base, _)) = session_in(code) else {
                continue;
            };
            let rom = base.rom.clone();
            let save = std::fs::read(root.join("rom/cra-usa.sav")).expect("sauvegarde");
            let save = hadron_formats::read_save(&save).expect("sauvegarde");
            let mut kiosk = KioskSession::open(rom.clone(), &save).expect("borne");
            (kiosk.next, kiosk.garage_hud) = (Some(Door::Setup), true);
            let settings = crate::enhancements::Enhancements {
                widescreen: true,
                resolution: 4,
                language,
                europe: code.map(|_| root.join("rom/cra-europe.nds")),
                ..Default::default()
            };
            let art = crate::hud_wide::HudArt::load(&rom).expect("police");
            let mut pad = hadron_sim::adventure::Pad::default();
            let mut rand = hadron_sim::Rand::from_seed(1);
            // `n` tours, le premier avec ce que la souris a trouvé en `at` de l'image au large.
            let mut painter = GarageHudPainter::default();
            let mut look = |kiosk: &KioskSession| -> HudFrame {
                let values = kiosk.garage_hud().expect("le HUD");
                settled(&mut painter, &settings, &values, &art, 1)
            };
            let mut click = |kiosk: &mut KioskSession, at: Option<(f32, f32)>, n: usize| {
                let hit = at.and_then(|(x, y)| look(kiosk).hit_at(x, y));
                for k in 0..n {
                    let mut touch = hadron_sim::garage::Touch::default();
                    let mut held = 0;
                    match hit.filter(|_| k == 0) {
                        Some(HitTarget::Tap(x, y)) => {
                            (touch.down, touch.x, touch.y) = (true, x, y);
                        }
                        Some(HitTarget::Key(keys)) => held = keys,
                        _ => {}
                    }
                    pad.read(held, 2);
                    kiosk
                        .tour(&mut pad, touch, B::from_bits(held), 2, &mut rand)
                        .expect("tour");
                }
                hit
            };
            let state = |kiosk: &KioskSession| kiosk.garage_hud().and_then(|v| v.setup);
            let shot = |kiosk: &KioskSession, name: &str| {
                let values = kiosk.garage_hud().expect("le HUD");
                let mut painter = GarageHudPainter::default();
                let frame = settled(&mut painter, &settings, &values, &art, 1);
                let ((top, _), recipes) = kiosk.wide_shots(false).expect("au large");
                assert!(recipes.iter().all(Option::is_none) && top.len() == 342 * 192 * 4);
                // Le titre du jeu, en haut : sa ligne change souvent de couleur (le décor seul :
                // au plus deux fois, son trait vertical).
                let row = top[4 * 342 * 8..4 * 342 * 9].as_chunks::<4>().0;
                let changes = row.windows(2).filter(|w| w[0] != w[1]).count();
                assert!(changes > 20, "le titre : {changes} changements");
                photo_flat(&top, &frame, &format!("{name}_{}", code.unwrap_or("en")));
            };
            click(&mut kiosk, None, 60);
            let s = state(&kiosk).expect("les étagères");
            assert_eq!((s.side, s.cursor, s.cpu_on), (0, 0, true));
            assert!(s.parts.iter().flatten().all(|(p, _)| !p.name.is_empty()));
            assert!(s.settings.iter().all(|(text, ..)| !text.is_empty()));
            shot(&kiosk, "borne_cpu");
            if code.is_some() {
                continue;
            }
            // POWER, à la souris : sa valeur suivante ; puis la molette, en boucle.
            let hit = click(&mut kiosk, Some((250.0, 126.0)), 10);
            assert!(matches!(hit, Some(HitTarget::Tap(..))), "{hit:?}");
            let after = state(&kiosk).expect("les étagères");
            assert_eq!(after.cursor, 5);
            assert_eq!(after.settings[0].1, s.settings[0].1 + 1);
            kiosk.garage_pick = Some(Pick::Step(3));
            click(&mut kiosk, None, 10);
            assert_eq!(state(&kiosk).map(|s| s.cursor), Some(0), "8 rangées");
            // X : le CPU éteint ; ses réglages ne se touchent plus.
            for at in [None, Some((250.0, 126.0))] {
                if at.is_none() {
                    pad_press(&mut kiosk, B::X);
                } else {
                    assert_eq!(click(&mut kiosk, at, 10), Some(HitTarget::Block));
                }
                let now = state(&kiosk).expect("les étagères");
                assert!(!now.cpu_on);
                assert_eq!(now.settings[0].1, after.settings[0].1);
            }
            shot(&kiosk, "borne_cpu_off");
            // Notre Robo, en cliquant sur lui ; puis son gun : sa liste.
            click(&mut kiosk, Some((60.0, 60.0)), 40);
            let s = state(&kiosk).expect("les étagères");
            assert_eq!(s.side, 1);
            shot(&kiosk, "borne_nous");
            assert_eq!(
                click(&mut kiosk, Some((60.0, 10.0)), 10),
                Some(HitTarget::Block)
            );
            click(&mut kiosk, Some((60.0, 60.0)), 60);
            let list = kiosk.garage_hud().and_then(|v| v.list).expect("la liste");
            assert_eq!(list.slot, 1, "les guns");
        }
    }

    /// Une touche pressée à la borne, puis 20 tours.
    fn pad_press(kiosk: &mut crate::kiosk_session::KioskSession, key: hadron_sim::Buttons) {
        let mut pad = hadron_sim::adventure::Pad::default();
        let mut rand = hadron_sim::Rand::from_seed(1);
        for held in press(key, 20) {
            pad.read(held, 2);
            let held = hadron_sim::Buttons::from_bits(held);
            kiosk
                .tour(&mut pad, Default::default(), held, 2, &mut rand)
                .expect("tour");
        }
    }

    /// Comme [`photo`], la feuille sur une image 2D au large (342 × 192).
    fn photo_flat(top: &[u8], frame: &crate::hud_wide::HudFrame, name: &str) {
        let (w, h) = (frame.width as usize, frame.height as usize);
        let scale = w / 342;
        let mut out: Vec<u8> = (0..w * h)
            .flat_map(|k| top[4 * (k / w / scale * 342 + k % w / scale)..][..4].to_vec())
            .collect();
        let [rx, ry, rw, _] = frame.region.map(|v| v as usize);
        for (k, px) in frame.rgba.as_chunks::<4>().0.iter().enumerate() {
            let at = 4 * ((ry + k / rw) * w + rx + k % rw);
            let a = f32::from(px[3]) / 255.0;
            for c in 0..3 {
                let under = f32::from(out[at + c]);
                out[at + c] = (f32::from(px[c]) * a + under * (1.0 - a)) as u8;
            }
        }
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../out/garage_hud");
        std::fs::create_dir_all(&dir).expect("dossier");
        let path = dir.join(format!("{name}.png"));
        image::save_buffer(path, &out, w as u32, h as u32, image::ColorType::Rgba8).expect("photo");
    }

    /// 13.6 : les listes de pièces de la borne (FREE BATTLE) au large : la liste LC du Garage, sans
    /// *Polish* ni *Test Fire* ; haut et bas, la molette et les clics parcourent toute la
    /// catégorie, un second clic pose la pièce sur l'étagère ouverte seulement. Témoins : pas de
    /// liste sur l'écran des étagères ; le réglage éteint, la souris ne fait rien et haut reste dans
    /// l'onglet.
    #[test]
    fn the_garage_hud_draws_the_kiosk_lists() {
        use crate::hud_wide::HitTarget;
        use crate::kiosk_session::{Door, KioskSession};
        use hadron_sim::Buttons as B;
        use hadron_sim::garage::Pick;
        let Some((base, _)) = session() else {
            return;
        };
        let rom = base.rom.clone();
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let save = std::fs::read(root.join("rom/cra-usa.sav")).expect("sauvegarde");
        let save = hadron_formats::read_save(&save).expect("sauvegarde");
        let mut kiosk = KioskSession::open(rom.clone(), &save).expect("borne");
        (kiosk.next, kiosk.garage_hud) = (Some(Door::Setup), true);
        let mut pad = hadron_sim::adventure::Pad::default();
        let mut rand = hadron_sim::Rand::from_seed(1);
        let mut tours = |kiosk: &mut KioskSession, keys: &[u16]| {
            for &held in keys {
                pad.read(held, 2);
                let touch = hadron_sim::garage::Touch::default();
                let left = kiosk.tour(&mut pad, touch, B::from_bits(held), 2, &mut rand);
                assert!(!left.expect("tour"), "la borne a rendu la carte");
            }
        };
        let list = |kiosk: &KioskSession| {
            let (session, assets) = kiosk.garage_shown()?;
            session.hud_values(assets)?.list
        };
        let chosen = |kiosk: &KioskSession| {
            let l = list(kiosk).expect("la liste");
            match &l.rows[l.selected] {
                crate::garage_hud::Row::Part { line, .. } => *line,
                row => panic!("une pièce : {row:?}"),
            }
        };
        tours(&mut kiosk, &[0; 60]);
        assert!(list(&kiosk).is_none(), "les étagères");
        // Le corps du CPU.
        tours(&mut kiosk, &press(B::A, 60));
        let l = list(&kiosk).expect("la liste des corps");
        assert_eq!((l.slot, l.polish, l.test_fire), (0, false, false));
        assert!(l.chosen_is_worn && l.rows.len() > 20, "toute la catégorie");
        let settings = crate::enhancements::Enhancements {
            widescreen: true,
            resolution: 4,
            ..Default::default()
        };
        let art = crate::hud_wide::HudArt::load(&rom).expect("police");
        let mut painter = crate::garage_hud::GarageHudPainter::default();
        let mut look = |kiosk: &KioskSession, name: &str| {
            let (session, assets) = kiosk.garage_shown().expect("une liste");
            let values = session.hud_values(assets).expect("le HUD");
            let frame = settled(&mut painter, &settings, &values, &art, 1);
            let (_, recipes) = session.wide_shots(false).expect("au large");
            photo(recipes[0].as_ref().expect("3D"), &frame, name);
            frame
        };
        let frame = look(&kiosk, "borne_corps");
        let has = |frame: &crate::hud_wide::HudFrame, key: B| {
            (frame.hits.iter()).any(|h| h.target == HitTarget::Key(key.bits()))
        };
        assert!(has(&frame, B::A) && has(&frame, B::B));
        assert!(
            !has(&frame, B::L) && !has(&frame, B::R),
            "ni Polish ni Test Fire"
        );
        // Haut depuis la première pièce : la dernière de la catégorie, pas de l'onglet.
        let lines = |kiosk: &KioskSession| -> Vec<usize> {
            let rows = list(kiosk).expect("la liste").rows;
            rows.iter()
                .filter_map(|r| match r {
                    crate::garage_hud::Row::Part { line, .. } => Some(*line),
                    crate::garage_hud::Row::Family(_) => None,
                })
                .collect()
        };
        let all = lines(&kiosk);
        let (first, last) = (all[0], all[all.len() - 1]);
        // (La ligne courante, cliquée, serait posée.)
        if chosen(&kiosk) != first {
            kiosk.garage_pick = Some(Pick::Line(first));
            tours(&mut kiosk, &[0; 20]);
        }
        assert_eq!(chosen(&kiosk), first, "cliquée");
        tours(&mut kiosk, &press(B::UP, 20));
        assert_eq!(chosen(&kiosk), last, "la roue boucle");
        kiosk.garage_pick = Some(Pick::Step(1));
        tours(&mut kiosk, &[0; 20]);
        assert_eq!(chosen(&kiosk), first, "la molette");
        // Témoin : réglage éteint.
        kiosk.garage_hud = false;
        kiosk.garage_pick = Some(Pick::Line(last));
        tours(&mut kiosk, &[0; 20]);
        assert_eq!(chosen(&kiosk), first, "la souris ne fait rien");
        tours(&mut kiosk, &press(B::UP, 20));
        assert_ne!(chosen(&kiosk), last, "haut reste dans l'onglet");
        kiosk.garage_hud = true;
        tours(&mut kiosk, &press(B::B, 60));
        assert!(list(&kiosk).is_none(), "revenu aux étagères");
        // Un gun possédé, pas celui porté : désigné, puis posé sur l'étagère du CPU.
        tours(&mut kiosk, &press(B::DOWN, 10));
        tours(&mut kiosk, &press(B::A, 60));
        let l = list(&kiosk).expect("les guns");
        assert_eq!(l.slot, 1);
        look(&kiosk, "borne_gun");
        let other = (l.rows.iter())
            .find_map(|r| match r {
                crate::garage_hud::Row::Part {
                    line,
                    owned: true,
                    worn: false,
                    ..
                } => Some(*line),
                _ => None,
            })
            .expect("un autre gun");
        let worn = kiosk.cpu;
        for _ in 0..2 {
            assert!(list(&kiosk).is_some());
            kiosk.garage_pick = Some(Pick::Line(other));
            tours(&mut kiosk, &[0; 60]);
        }
        assert!(list(&kiosk).is_none(), "posé, revenu aux étagères");
        // EXIT rend les pièces : le gun du CPU seul a changé.
        tours(&mut kiosk, &press(B::B, 60));
        let mut cpu = worn;
        cpu[1] = other;
        assert_eq!((kiosk.cpu, kiosk.mine), (cpu, worn));
    }

    /// La photo `out/garage_hud/<name>.png` : la 3D de `recipe` élargie (peinte à la taille DS
    /// puis étirée) et la feuille `frame` par-dessus.
    fn photo(recipe: &crate::hd::HdRecipe, frame: &crate::hud_wide::HudFrame, name: &str) {
        let (w, h) = (frame.width as usize, frame.height as usize);
        let mut hud = vec![0u8; w * h * 4];
        let [rx, ry, rw, _] = frame.region.map(|v| v as usize);
        for (row, line) in frame.rgba.chunks((rw * 4).max(4)).enumerate() {
            let at = ((ry + row) * w + rx) * 4;
            hud[at..at + line.len()].copy_from_slice(line);
        }
        // Le chiffon, que la fenêtre pose par-dessus.
        if let Some(cloth) = &frame.cloth {
            let scale = w as f32 / 342.0;
            let left = cloth.at.0 + cloth.offset.0 + crate::garage_hud::SIDE;
            let top = cloth.at.1 + cloth.offset.1;
            for (k, px) in hud.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let x = ((k % w) as f32 / scale - left).floor();
                let y = ((k / w) as f32 / scale - top).floor();
                let (cw, ch) = cloth.size;
                if (0.0..cw as f32).contains(&x) && (0.0..ch as f32).contains(&y) {
                    let at = 4 * (y as usize * cw as usize + x as usize);
                    if cloth.rgba[at + 3] > 0 {
                        px.copy_from_slice(&cloth.rgba[at..at + 4]);
                    }
                }
            }
        }
        let narrow = crate::software::render_list(
            &mut hadron_raster::render::Renderer::new(),
            &recipe.scene.vram,
            &recipe.scene.list.widened(256.0 / 342.0),
        )
        .to_rgba8();
        let mut photo = vec![0u8; w * h * 4];
        for y in 0..h {
            for x in 0..w {
                let (sx, sy) = (x * 256 / w, y * 192 / h);
                let mut d = [0u8; 4];
                d.copy_from_slice(&narrow[(sy * 256 + sx) * 4..][..4]);
                if let Some(back) = &recipe.back_wide {
                    let width = crate::hd::BACK_WIDTH as usize;
                    let bx = (width - 342) / 2 + x * 342 / w;
                    let back = &back[4 * (sy * width + bx)..][..4];
                    // La 3D est transparente, ou ne se voit pas ici (hors d'une fenêtre).
                    if d[3] == 0 || back[3] == 0 {
                        d.copy_from_slice(back);
                    }
                }
                let o = &hud[(y * w + x) * 4..][..4];
                let a = f32::from(o[3]) / 255.0;
                let px = &mut photo[(y * w + x) * 4..][..4];
                for c in 0..3 {
                    px[c] = (f32::from(o[c]) * a + f32::from(d[c]) * (1.0 - a)) as u8;
                }
                px[3] = 255;
            }
        }
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../out/garage_hud");
        std::fs::create_dir_all(&dir).expect("dossier");
        let path = dir.join(format!("{name}.png"));
        image::save_buffer(path, &photo, w as u32, h as u32, image::ColorType::Rgba8)
            .expect("photo");
    }

    /// Les réglages au large dans la langue `language`.
    fn wide_settings(
        code: Option<&str>,
        language: crate::enhancements::Language,
    ) -> crate::enhancements::Enhancements {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        crate::enhancements::Enhancements {
            widescreen: true,
            resolution: 4,
            language,
            europe: code.map(|_| root.join("rom/cra-europe.nds")),
            ..Default::default()
        }
    }

    /// La feuille du HUD, son fondu d'arrivée fini.
    fn fresh_sheet(
        settings: &crate::enhancements::Enhancements,
        values: &crate::garage_hud::GarageHudValues,
        art: &crate::hud_wide::HudArt,
    ) -> crate::hud_wide::HudFrame {
        settled(&mut Default::default(), settings, values, art, 0)
    }

    /// 13.6 : le choix du parcours de l'arcade au large (P1 et la piste) : un, trois, dix parcours ;
    /// cinq lignes montrées ; un clic vise un parcours, un second ouvre la question, la molette fait
    /// défiler ; *No* et *Yes* d'un clic.
    #[test]
    fn the_garage_hud_draws_the_course_choice() {
        course_choice(None, crate::enhancements::Language::English);
    }

    /// Le même, dans les quatre autres langues.
    #[test]
    #[ignore = "lent : --include-ignored à la clôture d'une étape"]
    fn the_course_choice_fits_every_language() {
        use crate::enhancements::Language;
        course_choice(Some("fr"), Language::French);
        course_choice(Some("de"), Language::German);
        course_choice(Some("es"), Language::Spanish);
        course_choice(Some("it"), Language::Italian);
    }

    fn course_choice(code: Option<&str>, language: crate::enhancements::Language) {
        use crate::arcade_scene::{ArcadeArtSet, ArcadeSelectScene};
        use crate::garage_hud::CoursesValues;
        use crate::hud_wide::HitTarget;
        use hadron_sim::Buttons as B;
        use hadron_sim::garage::Pick;
        let Some((base, _)) = session_in(code) else {
            return;
        };
        let settings = wide_settings(code, language);
        let art = crate::hud_wide::HudArt::load(&base.rom).expect("images");
        let set = ArcadeArtSet::load(&base.rom).expect("arcade");
        let shown = |s: &ArcadeSelectScene| -> CoursesValues {
            s.hud_values(&set).courses.expect("le choix")
        };
        let sheet = |s: &ArcadeSelectScene| fresh_sheet(&settings, &s.hud_values(&set), &art);
        let shot = |s: &ArcadeSelectScene, name: &str| {
            let name = format!("choix_{name}_{}", code.unwrap_or("en"));
            photo_flat(&s.wide_shots(&set).0.0, &sheet(s), &name);
        };
        let best = [192_150, 124_300, 9_999_999, 0, 0, 0, 0, 0, 0, 0];
        let flags = [14, 12, 31, 0, 0, 0, 0, 0, 0, 0];
        let mut pad = hadron_sim::adventure::Pad::default();
        let mut play = |s: &mut ArcadeSelectScene, key: B, n: usize| {
            (0..n).any(|k| {
                let last = s.tour(&set, &mut pad, 1);
                pad.read(if k == 0 { key.bits() } else { 0 }, 1);
                last
            })
        };
        let none = B::from_bits(0);
        for count in [1, 3, 10] {
            let mut s = ArcadeSelectScene::new(&set, count, best, flags);
            play(&mut s, none, 60);
            let v = shown(&s);
            assert_eq!((v.courses.len(), v.cursor, v.top), (count, 0, 0));
            assert_eq!(v.trophies.map(|t| t.2), [true; 3]);
            shot(&s, &format!("{count}"));
            // (Un parcours fermé ne se clique pas.)
            let second = sheet(&s).hit_at(30.0, 70.0);
            let open = HitTarget::Pick(Pick::Line(1));
            assert_eq!(second == Some(open), count > 1);
        }
        let mut s = ArcadeSelectScene::new(&set, 10, best, flags);
        play(&mut s, none, 60);
        // Haut, au bord : le dernier ; la fenêtre le suit.
        play(&mut s, B::UP, 10);
        assert_eq!((shown(&s).cursor, shown(&s).top), (9, 5));
        shot(&s, "bas");
        let click = |s: &mut ArcadeSelectScene, y: f32| {
            let Some(HitTarget::Pick(pick)) = sheet(s).hit_at(30.0, y) else {
                panic!("un parcours");
            };
            s.screen.select.picked = Some(pick);
        };
        // La première ligne montrée : le sixième parcours ; la fenêtre ne bouge pas, l'écran de la DS
        // le montre aussi.
        click(&mut s, 40.0);
        play(&mut s, none, 4);
        assert_eq!((shown(&s).cursor, shown(&s).top), (5, 5));
        let select = &s.screen.select;
        assert!((select.top..select.top + 3).contains(&select.cursor));
        s.screen.select.picked = Some(Pick::Step(-4));
        play(&mut s, none, 4);
        assert_eq!((shown(&s).cursor, shown(&s).top), (1, 1));
        // Encore lui : la question ; *No* la ferme, *Yes* lance le parcours.
        click(&mut s, 40.0);
        play(&mut s, none, 60);
        assert!(shown(&s).question.is_some_and(|(_, yes)| yes));
        shot(&s, "question");
        let key = |s: &ArcadeSelectScene, x: f32| match sheet(s).hit_at(x, 105.0) {
            Some(HitTarget::Key(k)) => B::from_bits(k),
            hit => panic!("une réponse : {hit:?}"),
        };
        // Gauche et droite, comme les deux boutons ; aux écrans de la DS, haut et bas seulement.
        let yes = |s: &ArcadeSelectScene| shown(s).question.is_some_and(|(_, yes)| yes);
        play(&mut s, B::LEFT, 4);
        assert!(yes(&s), "les écrans de la DS");
        s.screen.select.wide = true;
        play(&mut s, B::RIGHT, 4);
        assert!(yes(&s), "déjà à droite");
        play(&mut s, B::LEFT, 4);
        assert!(!yes(&s));
        play(&mut s, B::LEFT, 4);
        assert!(!yes(&s), "déjà à gauche");
        play(&mut s, B::RIGHT, 4);
        assert!(yes(&s));
        let no = key(&s, 130.0);
        play(&mut s, no, 60);
        assert!(shown(&s).question.is_none());
        click(&mut s, 40.0);
        play(&mut s, none, 60);
        let yes = key(&s, 205.0);
        assert!(play(&mut s, yes, 120), "la sortie");
        assert!(s.screen.select.confirmed && s.screen.select.cursor == 1);
    }

    /// 13.6 : la fin du combat au large (F2) : la scène sur toute la largeur, et le bandeau de chaque
    /// issue : les notes, la mission, « TRY AGAIN? », le ticket de l'arcade, « GAME OVER ».
    #[test]
    fn the_garage_hud_draws_the_battle_end() {
        battle_end(None, crate::enhancements::Language::English);
    }

    /// Le même, dans les quatre autres langues.
    #[test]
    #[ignore = "lent : --include-ignored à la clôture d'une étape"]
    fn the_battle_end_fits_every_language() {
        use crate::enhancements::Language;
        battle_end(Some("fr"), Language::French);
        battle_end(Some("de"), Language::German);
        battle_end(Some("es"), Language::Spanish);
        battle_end(Some("it"), Language::Italian);
    }

    fn battle_end(code: Option<&str>, language: crate::enhancements::Language) {
        use crate::ending::{ArcadeEnding, Ending};
        use crate::garage_hud::{EndBody, EndValues};
        use crate::hud_wide::HitTarget;
        use hadron_sim::Buttons as B;
        use hadron_sim::bout::Verdict;
        use hadron_sim::rewards::{Conditions, Fight};
        use std::sync::Arc;
        let Some((base, _)) = session_in(code) else {
            return;
        };
        let rom = &base.rom;
        crate::hd::set_wide(true);
        let settings = wide_settings(code, language);
        // L'argent comme dans le jeu : « 638 ¢ » en Europe.
        hadron_sim::adventure::scene::set_money_language(language.console_code());
        let art = crate::hud_wide::HudArt::load(rom).expect("images");
        let set = crate::arcade_scene::ArcadeArtSet::load(rom).expect("arcade");
        let set = Arc::new(set);
        let soul = hadron_assets::stairs_screen::load_survive_hud_art(rom).expect("jauge");
        let soul = Arc::new(soul);
        let venue = hadron_assets::Venue::load(rom, "stage001").expect("lieu");
        let fight = |hp_1000, best_combo| Fight {
            hp_1000,
            duration: 30 * 63,
            best_combo,
            parts: 0,
            illegal: false,
        };
        let shown = |e: &Ending| -> EndValues {
            (e.hud_values().and_then(|v| v.ending)).expect("la scène de fin")
        };
        let shot = |e: &mut Ending, name: &str| {
            let cash = crate::menu_text::tr(language, "Cash");
            let over = crate::garage_hud::ending_overflow(&shown(e), &art, cash);
            assert!(over.is_empty(), "{name} : {over:?}");
            let ((top, _), [recipe, _]) = e.screens_hd();
            assert_eq!(top.len(), 256 * 192 * 4);
            let recipe = recipe.expect("3D");
            assert!(recipe.back_wide.is_some(), "les côtés remplis");
            let frame = fresh_sheet(&settings, &e.hud_values().expect("HUD"), &art);
            let name = format!("fin_{name}_{}", code.unwrap_or("en"));
            photo(&recipe, &frame, &name);
            frame
        };
        let any = Some(HitTarget::Key(B::A.bits()));
        let start = |verdict, slot, fight, prepare: &dyn Fn(&mut Ending)| {
            let loadout = hadron_assets::Loadout::default();
            let clean = hadron_assets::DirtLevels::CLEAN;
            let mut e = Ending::load(rom, &venue, &loadout, &clean).expect("fin");
            assert!(e.hud_values().is_none(), "hors de la scène");
            prepare(&mut e);
            assert!(e.start_with_fight(verdict, slot, fight));
            // Le blanc du verdict couvre toute la largeur, le bandeau fermé.
            assert_eq!(e.screens_hd().0.0.len(), 342 * 192 * 4);
            assert!(shown(&e).open == 0.0 && e.hud_values().expect("HUD").light == 0.0);
            e
        };
        // Avance jusqu'à ce que `done` soit vrai.
        let until = |e: &mut Ending, done: &dyn Fn(&EndValues) -> bool| {
            let n = (0..1500).find(|_| {
                e.advance(1);
                done(&shown(e))
            });
            assert!(n.is_some(), "jamais venu : {:?}", shown(e));
        };
        let counted = |v: &EndValues, cash: u32| match &v.body {
            EndBody::Results { rows, gain, .. } => *rows == 3 && gain.0 == cash,
            EndBody::Mission { gain, away, .. } => gain.0 == cash && *away == 0.0,
            _ => false,
        };
        // Les notes, avec la jauge de Fusion ; une pièce illégale ; un grand combo.
        let mut e = start(Verdict::Win, 1, fight(454, 1234), &|e| {
            e.set_soul(soul.clone(), 120, 168, true);
        });
        until(&mut e, &|v| v.open > 0.0);
        assert!(matches!(shown(&e).body, EndBody::Results { rows: 0, .. }));
        until(&mut e, &|v| {
            matches!(v.body, EndBody::Results { rows: 3, .. })
        });
        for _ in 0..400 {
            e.advance(1);
        }
        let EndBody::Results {
            ranks, combo, gain, ..
        } = shown(&e).body
        else {
            panic!("les notes");
        };
        assert!(combo == 1234 && ranks[0] > 0 && gain.0 > 0);
        assert_eq!(
            shown(&e).soul,
            Some((168.0 / 256.0, true)),
            "la jauge montée"
        );
        let frame = shot(&mut e, "victoire");
        assert_eq!(frame.hit_at(171.0, 60.0), any, "un clic continue");
        let illegal = Fight {
            illegal: true,
            ..fight(1000, 8)
        };
        let mut e = start(Verdict::Win, 0, illegal, &|_| {});
        until(&mut e, &|v| {
            matches!(v.body, EndBody::Results { illegal: true, .. })
        });
        shot(&mut e, "illegal");
        // Une mission réussie, puis ratée : « TRY AGAIN? » la suit.
        let mission = |e: &mut Ending| {
            e.mission = Some(Conditions {
                combo_goal: 300,
                time_limit: 0,
                imposed: Some((10_000, 100)),
            });
        };
        let mut e = start(Verdict::Win, 2, fight(640, 320), &mission);
        until(&mut e, &|v| counted(v, 10_000));
        shot(&mut e, "mission_oui");
        let mut e = start(Verdict::Loss, 8, fight(520, 80), &mission);
        until(
            &mut e,
            &|v| matches!(v.body, EndBody::Mission { away, shown: true, won: false, .. } if away == 0.0),
        );
        shot(&mut e, "mission_non");
        until(&mut e, &|v| {
            matches!(v.body, EndBody::Retry { shown: true, .. })
        });
        // La défaite : *Yes* au départ ; nos boutons répondent.
        let mut e = start(Verdict::Loss, 7, fight(0, 40), &|_| {});
        until(&mut e, &|v| {
            matches!(
                v.body,
                EndBody::Retry {
                    shown: true,
                    yes: true,
                    ..
                }
            )
        });
        for _ in 0..20 {
            e.advance(1);
        }
        let frame = shot(&mut e, "defaite");
        assert_eq!(frame.hit_at(292.0, 154.0), any, "Yes");
        let no = Some(HitTarget::Key(B::B.bits()));
        assert_eq!(frame.hit_at(226.0, 154.0), no, "No");
        assert_eq!(frame.hit_at(100.0, 60.0), Some(HitTarget::Block));
        e.press(true, false);
        until(&mut e, &|v| {
            matches!(v.body, EndBody::Retry { yes: false, .. })
        });
        let frame = fresh_sheet(&settings, &e.hud_values().expect("HUD"), &art);
        let left = Some(HitTarget::Key(B::LEFT.bits()));
        assert_eq!(frame.hit_at(292.0, 154.0), left, "Yes, pas choisi");
        // L'arcade : le ticket, ligne par ligne, et sa jauge ; puis « GAME OVER ».
        let arcade = |e: &mut Ending| {
            let mut arcade = ArcadeEnding::new(set.clone(), 9, 120, 1);
            arcade.gauge = Some(256);
            e.arcade = Some(arcade);
        };
        let mut e = start(Verdict::Win, 2, fight(1000, 172), &arcade);
        until(
            &mut e,
            &|v| matches!(&v.body, EndBody::Arcade { lines, .. } if lines[0].is_some() && lines[1].is_none()),
        );
        until(
            &mut e,
            &|v| matches!(&v.body, EndBody::Arcade { lines, .. } if lines[4].is_some()),
        );
        for _ in 0..60 {
            e.advance(1);
        }
        let v = shown(&e);
        let EndBody::Arcade { course, lines } = &v.body else {
            panic!("le ticket");
        };
        let score = e.arcade.as_ref().and_then(|a| a.score).expect("score");
        let points = |n: usize| lines[n].as_ref().expect("écrite").1.clone();
        assert_eq!((*course, points(0)), (9, score.hp_points.to_string()));
        assert_eq!(points(4), score.score.to_string());
        assert_eq!(v.soul, Some((1.0, true)));
        shot(&mut e, "arcade_oui");
        let mut e = start(Verdict::Loss, 7, fight(0, 40), &arcade);
        until(
            &mut e,
            &|v| matches!(v.body, EndBody::GameOver { slide } if slide == 0.0),
        );
        shot(&mut e, "arcade_non");
        crate::hd::set_wide(false);
        hadron_sim::adventure::scene::set_money_language(0);
    }

    /// 13.6 : le choix de l'arène de la borne au large (B1) : cinq rangées de trois vignettes ; un
    /// clic vise une arène, un second la choisit ; la question, gauche et droite ; l'annonce.
    #[test]
    fn the_garage_hud_draws_the_arena_choice() {
        arena_choice(None, crate::enhancements::Language::English);
    }

    /// Le même, dans les quatre autres langues.
    #[test]
    #[ignore = "lent : --include-ignored à la clôture d'une étape"]
    fn the_arena_choice_fits_every_language() {
        use crate::enhancements::Language;
        arena_choice(Some("fr"), Language::French);
        arena_choice(Some("de"), Language::German);
        arena_choice(Some("es"), Language::Spanish);
        arena_choice(Some("it"), Language::Italian);
    }

    fn arena_choice(code: Option<&str>, language: crate::enhancements::Language) {
        use crate::arena_select_scene::{ArenaSelectArtSet, ArenaSelectScene};
        use crate::garage_hud::ArenasValues;
        use crate::hud_wide::HitTarget;
        use hadron_sim::Buttons as B;
        use hadron_sim::arena_select::{ArenaCell, ArenaSelect, result};
        use hadron_sim::garage::Pick;
        let Some((base, _)) = session_in(code) else {
            return;
        };
        let rom = &base.rom;
        let settings = wide_settings(code, language);
        let art = crate::hud_wide::HudArt::load(rom).expect("images");
        // Toutes les arènes, dans l'ordre du catalogue.
        let all = crate::battle_data_scene::AllParts::load(rom).expect("arènes");
        let files: Vec<String> = all.rows[5].iter().map(|r| r.file.clone()).collect();
        let cells = |n: usize| {
            let cell = |file: &String| ArenaCell {
                file: file.clone(),
                usable: true,
            };
            ArenaSelect::new(files[..n].iter().map(cell).collect(), files[..n].to_vec())
        };
        let set = ArenaSelectArtSet::load(rom, &cells(46)).expect("images");
        let shown =
            |s: &ArenaSelectScene| -> ArenasValues { s.hud_values(&set).arenas.expect("le choix") };
        let sheet = |s: &ArenaSelectScene| fresh_sheet(&settings, &s.hud_values(&set), &art);
        let shot = |s: &ArenaSelectScene, name: &str| {
            let (_, [recipe, _]) = s.wide_shots();
            let name = format!("arenes_{name}_{}", code.unwrap_or("en"));
            photo(&recipe.expect("3D"), &sheet(s), &name);
        };
        let mut pad = hadron_sim::adventure::Pad::default();
        let mut rand = hadron_sim::Rand::from_seed(1);
        let mut play = |s: &mut ArenaSelectScene, key: B, n: usize| {
            (0..n).find_map(|k| {
                s.screen.wide = true;
                let done = s.tour(&set, &mut pad, 2, &mut rand);
                pad.read(if k == 0 { key.bits() } else { 0 }, 2);
                done
            })
        };
        let none = B::from_bits(0);
        for count in [2, 46] {
            let mut s = ArenaSelectScene::new(&set, cells(count));
            play(&mut s, none, 60);
            let v = shown(&s);
            assert_eq!((v.files.len(), v.line, v.text), (count + 1, 0, None));
            assert!(v.thumbs.values().all(|t| (t.width, t.height) == (64, 48)));
            shot(&s, &format!("hasard{count}"));
        }
        let mut s = ArenaSelectScene::new(&set, cells(46));
        play(&mut s, none, 60);
        // Haut, au bord : la dernière rangée.
        play(&mut s, B::UP, 80);
        assert_eq!((shown(&s).line, shown(&s).top), (45, 11));
        shot(&s, "bas");
        let click = |s: &mut ArenaSelectScene, x: f32, y: f32| {
            let Some(HitTarget::Pick(pick)) = sheet(s).hit_at(x, y) else {
                panic!("une arène");
            };
            s.screen.picked = Some(pick);
        };
        // La première vignette montrée ; sa description s'écrit, sans déborder.
        click(&mut s, 20.0, 30.0);
        play(&mut s, none, 100);
        let v = shown(&s);
        assert_eq!((v.line, v.top), (33, 11));
        assert_eq!(v.text.as_ref(), Some(&set.tops[&v.files[33]].description));
        shot(&s, "visee");
        s.screen.picked = Some(Pick::Step(-11));
        play(&mut s, none, 100);
        assert_eq!((shown(&s).line, shown(&s).top), (0, 0));
        click(&mut s, 60.0, 30.0);
        play(&mut s, none, 100);
        assert_eq!(shown(&s).line, 1);
        shot(&s, "une");
        // La question : *Yes* au départ, *No* à gauche, A revient ; nos boutons répondent.
        play(&mut s, B::B, 60);
        assert!(shown(&s).question.is_some_and(|(_, yes)| yes));
        shot(&s, "question");
        let key = |s: &ArenaSelectScene, x: f32| match sheet(s).hit_at(x, 104.0) {
            Some(HitTarget::Key(k)) => B::from_bits(k),
            hit => panic!("une réponse : {hit:?}"),
        };
        play(&mut s, B::LEFT, 4);
        assert!(shown(&s).question.is_some_and(|(_, yes)| !yes));
        assert!(key(&s, 135.0) == B::B && key(&s, 207.0) == B::RIGHT);
        play(&mut s, B::A, 80);
        assert!(
            shown(&s).question.is_none() && s.screen.ui_shown,
            "revenu au choix"
        );
        // Encore la même : elle est choisie ; l'annonce, puis la sortie.
        click(&mut s, 60.0, 30.0);
        play(&mut s, none, 40);
        assert!(shown(&s).decided.is_some());
        shot(&s, "choisie");
        assert_eq!(play(&mut s, none, 200), Some(result::CHOSEN));
        assert_eq!(s.screen.chosen.as_ref(), Some(&files[0]));
    }

    /// 13.6 : l'escalier de la survie au large (E3) : les paliers de 0 à 999 victoires, le compteur et
    /// la récompense qui passent au suivant, la question ; un clic sur *No* et *Yes* répond comme le
    /// stylet ; les textes dans leur place. Les photos dans `out/garage_hud/escalier_*.png`.
    #[test]
    fn the_garage_hud_draws_the_survival_stairs() {
        survival_stairs(None, crate::enhancements::Language::English);
    }

    /// Le même, dans les quatre autres langues.
    #[test]
    #[ignore = "lent : --include-ignored à la clôture d'une étape"]
    fn the_survival_stairs_fit_every_language() {
        use crate::enhancements::Language;
        survival_stairs(Some("fr"), Language::French);
        survival_stairs(Some("de"), Language::German);
        survival_stairs(Some("es"), Language::Spanish);
        survival_stairs(Some("it"), Language::Italian);
    }

    fn survival_stairs(code: Option<&str>, language: crate::enhancements::Language) {
        use crate::hud_wide::HitTarget;
        use crate::stairs_scene::{StairsArtSet, StairsScene};
        use hadron_sim::stairs::result;
        let Some((base, _)) = session_in(code) else {
            return;
        };
        let settings = wide_settings(code, language);
        let art = crate::hud_wide::HudArt::load(&base.rom).expect("images");
        let set = StairsArtSet::load(&base.rom).expect("escalier");
        let rewards = hadron_assets::SurviveTables::load(&base.rom)
            .expect("tables")
            .rewards;
        hadron_sim::adventure::scene::set_money_language(language.console_code());
        let values = |s: &StairsScene| s.hud_values(&set, &rewards);
        let stairs = |s: &StairsScene| values(s).stairs.expect("l'escalier");
        let sheet = |s: &StairsScene| fresh_sheet(&settings, &values(s), &art);
        let shot = |s: &StairsScene, name: &str| {
            let name = format!("escalier_{name}_{}", code.unwrap_or("en"));
            photo_flat(&s.wide_shots().0.0, &sheet(s), &name);
        };
        let mut pad = hadron_sim::adventure::Pad::default();
        let mut play = |s: &mut StairsScene, click: Option<(i32, i32)>, n: usize| {
            (0..n).find_map(|k| {
                s.screen.touch_down = click.filter(|_| k == 0);
                pad.read(0, 1);
                s.tour(&set, &mut pad, 1)
            })
        };
        // Où un clic au milieu du bouton touche l'écran du bas de la DS.
        let button = |s: &StairsScene, x: f32| match sheet(s).hit_at(x, 159.0) {
            Some(HitTarget::Tap(x, y)) => Some((x, y)),
            _ => None,
        };
        for wins in [0, 7, 13, 20, 100, 999] {
            let mut s = StairsScene::new(&set, wins, &rewards, -16);
            assert_eq!(button(&s, 294.0), None, "la boîte fermée");
            if wins == 20 {
                // Le compteur de 19 à 20, puis la récompense de 10 à 20 dollars, à mi-chemin.
                play(&mut s, None, 18);
                assert!(stairs(&s).count.digits.iter().any(|d| d.scale.is_some()));
                shot(&s, "volets");
            }
            play(&mut s, None, 150);
            let v = stairs(&s);
            assert_eq!((v.open, v.yes, v.wins), (1.0, Some(true), wins));
            assert_eq!(
                crate::garage_hud::stairs_overflow(&v, &art, language),
                [""; 0]
            );
            shot(&s, &format!("{wins}"));
            // *No*, d'un clic : la question de l'abandon, qui dit vrai en français aussi.
            let no = button(&s, 228.0);
            assert_eq!(no, Some(hadron_sim::stairs::BUTTONS[0]));
            assert_eq!(play(&mut s, no, 60), None);
            let v = stairs(&s);
            assert_eq!((v.open, v.yes), (1.0, Some(true)));
            assert_eq!(
                crate::garage_hud::stairs_overflow(&v, &art, language),
                [""; 0]
            );
            let text = v.text.expect("la question");
            assert!(!text.contains("ne recevrez pas"), "{text}");
            if language == crate::enhancements::Language::French && wins >= 10 {
                assert!(text.contains("recevrez votre prime"), "{text}");
            }
            shot(&s, &format!("{wins}_question"));
            let yes = button(&s, 294.0);
            assert_eq!(play(&mut s, yes, 60), Some(result::RETREAT));
        }
        // *Yes* au palier : le combat.
        let mut s = StairsScene::new(&set, 3, &rewards, -16);
        play(&mut s, None, 150);
        let yes = button(&s, 294.0);
        assert_eq!(play(&mut s, yes, 60), Some(result::FIGHT));
        hadron_sim::adventure::scene::set_money_language(0);
    }

    /// 13.6 : le concours de nettoyage au large (P3) : l'établi du Garage sous son propre titre ; le
    /// Robo propre, le bandeau s'ouvre seul avec le temps et la prime du jeu, une touche rend la
    /// carte. Témoin : sans le large, ni bandeau ni sortie tant qu'on ne presse pas B. Les photos
    /// dans `out/garage_hud/concours_*.png`.
    #[test]
    fn the_garage_hud_draws_the_brush_contest() {
        brush_contest(None, crate::enhancements::Language::English);
    }

    /// Le même, dans les quatre autres langues.
    #[test]
    #[ignore = "lent : --include-ignored à la clôture d'une étape"]
    fn the_brush_contest_fits_every_language() {
        use crate::enhancements::Language;
        brush_contest(Some("fr"), Language::French);
        brush_contest(Some("de"), Language::German);
        brush_contest(Some("es"), Language::Spanish);
        brush_contest(Some("it"), Language::Italian);
    }

    fn brush_contest(code: Option<&str>, language: crate::enhancements::Language) {
        use crate::brush_contest::{BrushAssets, BrushSession};
        use crate::hud_wide::HitTarget;
        use hadron_sim::Buttons as B;
        use hadron_sim::garage::Touch;
        let Some((base, _)) = session_in(code) else {
            return;
        };
        let settings = wide_settings(code, language);
        let art = crate::hud_wide::HudArt::load(&base.rom).expect("images");
        let assets = BrushAssets::load(base.rom.clone()).expect("concours");
        hadron_sim::adventure::scene::set_money_language(language.console_code());
        // (Ce qu'on attend à nettoyer, en images : 30 s de plus, puis 80 s ; la prime de chacun.)
        for (waited, name, won) in [(0, "or", 0), (1800, "argent", 1), (4800, "bronze", 2)] {
            for wide in [true, false] {
                let mut rand = hadron_sim::Rand::from_seed(7);
                let mut block = vec![0u8; 0x56B8];
                let open = BrushSession::open(&assets, &mut block, "bsh010", false, &mut rand);
                let mut s = open.expect("séance");
                s.wide = wide;
                let mut was_down = false;
                let mut play = |s: &mut BrushSession, key: u16, at: Option<(i32, i32)>, frames| {
                    let mut pad = hadron_sim::adventure::Pad::default();
                    pad.read(key, 2);
                    let (x, y) = at.unwrap_or((0, 0));
                    let touch = Touch {
                        was_down,
                        down: at.is_some(),
                        x,
                        y,
                    };
                    was_down = at.is_some();
                    let tour = s.tour(&assets, &pad, touch, None, frames, &mut rand);
                    tour.expect("tour").1
                };
                let sheet = |s: &BrushSession| fresh_sheet(&settings, &s.hud_values(&assets), &art);
                let result = |s: &BrushSession| s.hud_values(&assets).polish.unwrap().result;
                let shot = |s: &BrushSession, tag: &str| {
                    let (_, [recipe, _]) = s.wide_shots(false).expect("au large");
                    let name = format!("concours_{tag}_{}", code.unwrap_or("en"));
                    photo(&recipe.expect("3D"), &sheet(s), &name);
                };
                for _ in 0..40 {
                    play(&mut s, 0, None, 2);
                }
                if wide && waited == 0 {
                    shot(&s, "vue");
                }
                if waited > 0 {
                    play(&mut s, 0, None, waited);
                }
                // Tout est propre, sauf la poitrine, presque : A l'approche, un coup de chiffon.
                {
                    let seg = &mut s.scene.polish.segments;
                    let chest = seg.table.bones[2];
                    let edge = (0..256).rfind(|&v| seg.level(v) == 1).expect("le seuil");
                    for (k, v) in seg.values.iter_mut().enumerate() {
                        *v = if chest.contains(&(k as u16)) {
                            edge + 1
                        } else {
                            0
                        };
                    }
                }
                play(&mut s, B::A.bits(), None, 2);
                for _ in 0..40 {
                    play(&mut s, 0, None, 2);
                }
                for k in 0..12 {
                    play(&mut s, 0, Some((118 + 6 * (k % 4), 90 + 4 * (k % 3))), 2);
                }
                assert!(result(&s).is_none(), "encore le chiffon en main");
                play(&mut s, 0, None, 2);
                assert!(s.scene.polish.clock_stopped, "tout propre");
                if !wide {
                    for _ in 0..200 {
                        assert_eq!(play(&mut s, 0, None, 2), None);
                    }
                    assert!(result(&s).is_none(), "le témoin : rien de dit");
                    continue;
                }
                let opens = (0..200).any(|_| {
                    assert_eq!(play(&mut s, 0, None, 2), None);
                    result(&s).is_some_and(|r| r.open >= 1.0)
                });
                assert!(opens, "le bandeau s'ouvre seul");
                let r = result(&s).expect("le résultat");
                assert_eq!((r.won, r.thresholds), (won, [20, 40]), "{r:?}");
                let clean = assets.art.messages[0x10].replace('\n', " ");
                let over = crate::garage_hud::contest_overflow(&r, &clean, &art, language);
                assert_eq!(over, [""; 0]);
                shot(&s, name);
                // Un clic n'importe où (A) : la sortie, et la prime montrée.
                let a = Some(HitTarget::Key(B::A.bits()));
                assert_eq!(sheet(&s).hit_at(170.0, 60.0), a);
                let mut end = play(&mut s, B::A.bits(), None, 2);
                for _ in 0..40 {
                    end = end.or_else(|| play(&mut s, 0, None, 2));
                    if end.is_some() {
                        break;
                    }
                }
                let end = end.expect("la carte rendue");
                assert_eq!((end.rank, end.gain), (3 - won as i32, r.gains[won]));
            }
        }
        hadron_sim::adventure::scene::set_money_language(0);
    }

    /// 13.6 : l'écran du nom au large (N1) : le nom tapé, effacé et accepté à la souris seule ; le
    /// nom vide refusé ; sur le décor et sous le titre de la ROM, dans chaque langue. Les photos dans
    /// `out/garage_hud/nom_*.png`.
    #[test]
    fn the_garage_hud_draws_the_name_entry() {
        use crate::enhancements::Language;
        use crate::hud_wide::HitTarget;
        use crate::name_entry_scene::{NameEntryArt, NameEntryScene};
        use hadron_sim::garage::Touch;
        use hadron_sim::rename::{BACKSPACE_AT, CONFIRM_AT, CONTINUE_AT, YES_AT};
        for (code, language) in [
            (None, Language::English),
            (Some("fr"), Language::French),
            (Some("de"), Language::German),
            (Some("es"), Language::Spanish),
            (Some("it"), Language::Italian),
        ] {
            let Some((base, _)) = session_in(code) else {
                return;
            };
            let settings = wide_settings(code, language);
            let art = crate::hud_wide::HudArt::load(&base.rom).expect("images");
            let names = NameEntryArt::load(&base.rom).expect("écran du nom");
            let mut s = NameEntryScene::new(&names, b"");
            let mut pad = hadron_sim::adventure::Pad::default();
            let mut was_down = false;
            let mut done = None;
            let mut play = |s: &mut NameEntryScene, at: Option<(i32, i32)>, n: usize| {
                for k in 0..n {
                    let at = at.filter(|_| k == 0);
                    let (x, y) = at.unwrap_or((0, 0));
                    let touch = Touch {
                        was_down,
                        down: at.is_some(),
                        x,
                        y,
                    };
                    was_down = at.is_some();
                    let tour = s.tour(&names, &mut pad, touch, 1);
                    pad.read(0, 1);
                    done = done.take().or(tour.done);
                }
                done.clone()
            };
            let sheet = |s: &NameEntryScene| fresh_sheet(&settings, &s.hud_values(&names), &art);
            let shot = |s: &NameEntryScene, tag: &str| {
                let name = format!("nom_{tag}_{}", code.unwrap_or("en"));
                photo_flat(&s.wide_shots().0.0, &sheet(s), &name);
            };
            // Le bouton de la feuille qui touche `at` sur la DS, cliqué.
            let mut click = |s: &mut NameEntryScene, at: (i32, i32)| {
                let hits = sheet(s).hits;
                let hit = hits.iter().find(|h| h.target == HitTarget::Tap(at.0, at.1));
                assert!(hit.is_some(), "{language:?} : pas de bouton en {at:?}");
                play(s, Some(at), 40)
            };
            let name = |s: &NameEntryScene| {
                let values = s.hud_values(&names).data.expect("le clavier");
                values.keyboard.expect("le clavier").name
            };
            for _ in 0..2 {
                // (Le fondu d'entrée : le premier clic est trop tôt.)
                click(&mut s, (18, 72));
            }
            // Le fond : le décor de l'écran du haut de la DS (ses dernières lignes, sous la boîte),
            // à sa place au milieu de l'image.
            let (wide, ds) = (s.wide_shots().0.0, s.images().0);
            for y in 180..192 {
                let row = 4 * (y * 342 + 43);
                assert!(
                    wide[row..row + 1024] == ds[1024 * y..1024 * (y + 1)],
                    "ligne {y}"
                );
            }
            while !name(&s).is_empty() {
                click(&mut s, BACKSPACE_AT);
            }
            shot(&s, "vide");
            click(&mut s, CONFIRM_AT);
            shot(&s, "refuse");
            click(&mut s, CONTINUE_AT);
            for at in [(18, 72), (38, 72), (58, 72)] {
                click(&mut s, at);
            }
            assert_eq!(name(&s), "ABC");
            shot(&s, "tape");
            click(&mut s, CONFIRM_AT);
            shot(&s, "question");
            let end = click(&mut s, YES_AT);
            assert_eq!(end, Some(Some(b"ABC".to_vec())), "{language:?}");
        }
    }

    /// 13.6 : le générique au large (G1) : un seul écran, les noms du côté que l'illustration laisse,
    /// qui change quand la DS échange ses écrans ; toutes les lignes passent et tiennent à leur place ;
    /// l'illustration est entière et garde ses couleurs. Les photos dans
    /// `out/garage_hud/generique_*.png`.
    #[test]
    fn the_garage_hud_draws_the_credits() {
        use crate::credits_scene::{CreditsArtSet, CreditsScene};
        use crate::credits_wide::{CreditsPicture, CreditsValues, names_left};
        use crate::enhancements::Language;
        use crate::garage_hud::{ClosingValues, GarageHudValues};
        let Some((base, _)) = session_in(None) else {
            return;
        };
        let settings = wide_settings(None, Language::English);
        let art = crate::hud_wide::HudArt::load(&base.rom).expect("images");
        let set = CreditsArtSet::load(&base.rom).expect("générique");
        let mut scene = CreditsScene::new(&set, false);
        let credits = |v: &GarageHudValues| -> CreditsValues {
            match &v.closing {
                Some(ClosingValues::Credits(v)) => v.clone(),
                other => panic!("le générique : {other:?}"),
            }
        };
        let fine = f32::from(settings.resolution.clamp(2, 4));
        let mut pad = hadron_sim::adventure::Pad::default();
        let mut seen = std::collections::BTreeSet::new();
        let (mut boards, mut flashed, mut colored) = ([false; 6], false, false);
        let mut step = 0;
        loop {
            // « END » attend A.
            pad.pressed = u16::from(scene.credits.end_shown && step > 7700);
            if !scene.tour(&set, &pad, false) {
                break;
            }
            step += 1;
            assert!(step < 9000, "le générique finit");
            let values = scene.hud_values(&set, fine);
            let v = credits(&values);
            if v.level > 0.0 {
                let left = names_left(v.tableau);
                assert_eq!(left, !scene.credits.swapped, "le côté, pas {step}");
                let over = crate::garage_hud::closing_overflow(
                    values.closing.as_ref().expect("le générique"),
                    &art,
                );
                assert!(over.is_empty(), "pas {step} : {over:?}");
                let still = v.names.iter().filter(|n| n.slide == (0, 0));
                seen.extend(still.map(|n| n.text.clone()));
            }
            match v.picture {
                Some((CreditsPicture::Tableau(n), level)) if level > -1.0 => {
                    assert_eq!(n, v.tableau, "l'illustration de son tableau");
                    boards[n - 1] = true;
                }
                Some((CreditsPicture::Last(mono), level)) => {
                    flashed |= level > 0.5;
                    colored |= mono == 0.0;
                }
                _ => {}
            }
            if matches!(
                step,
                280 | 560 | 800 | 1000 | 1600 | 2750 | 3700 | 4950 | 5300 | 6900 | 7540 | 7900
            ) {
                let ((top, _), _) = scene.wide_shots(&set, fine);
                assert_eq!(top.len(), 342 * 192 * 4);
                let sheet = fresh_sheet(&settings, &values, &art);
                assert!(sheet.single_screen && sheet.smooth);
                photo_flat(&top, &sheet, &format!("generique_{step:04}"));
            }
        }
        assert_eq!(boards, [true; 6]);
        assert!(
            flashed && colored,
            "l'éclair, puis la dernière image en couleurs"
        );
        let wanted: std::collections::BTreeSet<_> = (set.art.lines.iter())
            .map(|l| l.text.trim().to_owned())
            .collect();
        assert_eq!(seen, wanted, "toutes les lignes, à l'arrêt");
        // L'illustration : 256 × 256 réduite à la hauteur de l'image, ses couleurs gardées là où
        // elle est pleine (les 100 premières colonnes d'un tableau de droite).
        let sheets = scene.wide.get().expect("les images").clone();
        for n in [2, 4, 6] {
            let (art, source) = (&sheets.arts[n - 1], &set.layers[4 * (n - 1) + 3]);
            assert_eq!((art.width, art.height), (768, 768));
            let mean = |sheet: &crate::hud_wide::HudSheet, columns: usize| -> [f64; 3] {
                let rows = sheet.rgba.chunks_exact(4 * sheet.width);
                let points: Vec<&[u8; 4]> = rows
                    .flat_map(|row| &row.as_chunks::<4>().0[..columns])
                    .collect();
                assert!(points.iter().all(|p| p[3] == 255), "pleine, tableau {n}");
                [0, 1, 2].map(|c| {
                    points.iter().map(|p| f64::from(p[c])).sum::<f64>() / points.len() as f64
                })
            };
            let (a, b) = (mean(art, 300), mean(source, 100));
            assert!(
                a.iter().zip(b).all(|(a, b)| (a - b).abs() < 2.0),
                "tableau {n} : {a:?} contre {b:?}"
            );
        }
    }

    /// 13.6 : « à suivre » (T1) et l'effacement des données (E1) au large : le logo puis la boîte au
    /// même endroit, un seul cadre à l'effacement ; un clic sur un bouton répond comme le stylet ;
    /// les textes dans leur place. Les photos dans `out/garage_hud/suivre_*.png` et `effacer_*.png`.
    #[test]
    fn the_garage_hud_draws_the_last_screens() {
        last_screens(None, crate::enhancements::Language::English);
    }

    /// Le même, dans les quatre autres langues.
    #[test]
    #[ignore = "lent : --include-ignored à la clôture d'une étape"]
    fn the_last_screens_fit_every_language() {
        use crate::enhancements::Language;
        last_screens(Some("fr"), Language::French);
        last_screens(Some("de"), Language::German);
        last_screens(Some("es"), Language::Spanish);
        last_screens(Some("it"), Language::Italian);
    }

    fn last_screens(code: Option<&str>, language: crate::enhancements::Language) {
        use crate::data_clear_scene::{DataClearArtSet, DataClearScene};
        use crate::garage_hud::{ClosingValues, EraseValues, GarageHudValues, TobeValues};
        use crate::hud_wide::HitTarget;
        use crate::tobe_scene::{TobeArtSet, TobeScene};
        let Some((base, _)) = session_in(code) else {
            return;
        };
        let settings = wide_settings(code, language);
        let art = crate::hud_wide::HudArt::load(&base.rom).expect("images");
        let shot = |values: &GarageHudValues, top: &[u8], name: &str| {
            assert_eq!(top.len(), 342 * 192 * 4);
            let over = crate::garage_hud::closing_overflow(
                values.closing.as_ref().expect("un des derniers écrans"),
                &art,
            );
            assert!(over.is_empty(), "{name}, {language:?} : {over:?}");
            let sheet = fresh_sheet(&settings, values, &art);
            photo_flat(top, &sheet, &format!("{name}_{}", code.unwrap_or("en")));
            sheet
        };
        let at = |sheet: &crate::hud_wide::HudFrame, x: f32, y: f32| match sheet.hit_at(x, y) {
            Some(HitTarget::Tap(x, y)) => Some((x, y)),
            _ => None,
        };

        // « À suivre ».
        let set = TobeArtSet::load(&base.rom).expect("à suivre");
        let tobe = |s: &TobeScene| -> TobeValues {
            match s.hud_values(&set).closing {
                Some(ClosingValues::Tobe(v)) => v,
                other => panic!("à suivre : {other:?}"),
            }
        };
        let pad = hadron_sim::adventure::Pad::default();
        let play = |s: &mut TobeScene, click: Option<(i32, i32)>, n: usize| {
            (0..n).any(|k| {
                s.screen.touch_down = click.filter(|_| k == 0);
                s.tour(&set, &pad, 1)
            })
        };
        for yes in [true, false] {
            let mut s = TobeScene::new(&set, -16);
            play(&mut s, None, 450);
            let v = tobe(&s);
            assert!(v.logo == Some((128.0, 1.0)) && v.open == 0.0 && v.yes.is_none());
            let sheet = shot(&s.hud_values(&set), &s.wide_shots().0.0, "suivre_logo");
            assert_eq!(at(&sheet, 219.0, 111.0), None, "pas encore de bouton");
            play(&mut s, None, 300);
            let v = tobe(&s);
            assert!(v.logo.is_none() && v.open == 1.0 && v.yes == Some(true));
            let sheet = shot(&s.hud_values(&set), &s.wide_shots().0.0, "suivre_question");
            assert_eq!(at(&sheet, 20.0, 20.0), None, "à côté, rien");
            let button = at(&sheet, if yes { 219.0 } else { 129.0 }, 111.0);
            assert_eq!(button, Some(hadron_sim::tobe::BUTTONS[usize::from(yes)]));
            assert!(!play(&mut s, button, 60 * usize::from(yes) + 1));
            if yes {
                let v = tobe(&s);
                assert!(v.yes.is_none() && v.cube.is_some_and(|(_, k)| k == 1.0));
                shot(&s.hud_values(&set), &s.wide_shots().0.0, "suivre_ecriture");
            }
            assert!(play(&mut s, None, 300), "l'écran se ferme");
            assert_eq!(s.screen.state == 6, yes, "la partie écrite ou non");
        }

        // L'effacement.
        let set = DataClearArtSet::load(&base.rom).expect("effacement");
        let erase = |s: &DataClearScene| -> EraseValues {
            match s.hud_values(&set).closing {
                Some(ClosingValues::Erase(v)) => v,
                other => panic!("l'effacement : {other:?}"),
            }
        };
        let play = |s: &mut DataClearScene, click: Option<(i32, i32)>, n: usize| {
            let mut erased = false;
            let done = (0..n).any(|k| {
                let done = s.tour(&set, 0, click.filter(|_| k == 0));
                erased |= s.screen.erase_now;
                done
            });
            (done, erased)
        };
        let look = |s: &DataClearScene, name: &str| {
            let name = format!("effacer_{name}");
            shot(&s.hud_values(&set), &s.wide_shots().0.0, &name)
        };
        let (no, yes, ok) = ((130.0, 136.0), (212.0, 136.0), (171.0, 136.0));
        let mut s = DataClearScene::new(&set, false);
        play(&mut s, None, 40);
        let sheet = look(&s, "question");
        assert_eq!(at(&sheet, 171.0, 60.0), None, "à côté, rien");
        // *No* par défaut, comme le jeu.
        let chosen = erase(&s).buttons.into_iter().find(|b| b.chosen);
        assert_eq!(
            chosen.map(|b| b.cell),
            Some(hadron_sim::data_clear::buttons::NO_ON)
        );
        assert_eq!(play(&mut s, at(&sheet, yes.0, yes.1), 40), (false, false));
        let first = look(&s, "certain");
        assert_eq!(s.screen.state, 2, "la seconde question");
        assert_eq!(play(&mut s, at(&first, yes.0, yes.1), 40), (false, true));
        let v = erase(&s);
        assert!(v.buttons.is_empty() && v.cube.is_some());
        let sheet = look(&s, "efface");
        assert_eq!(at(&sheet, yes.0, yes.1), None, "rien à presser");
        assert_eq!(play(&mut s, None, 520), (false, false));
        let sheet = look(&s, "fini");
        let (done, _) = play(&mut s, at(&sheet, ok.0, ok.1), 60);
        assert!(done, "le titre revient");
        // *No* d'un clic : rien d'effacé.
        let mut s = DataClearScene::new(&set, false);
        play(&mut s, None, 40);
        let sheet = fresh_sheet(&settings, &s.hud_values(&set), &art);
        assert_eq!(play(&mut s, at(&sheet, no.0, no.1), 60), (true, false));
    }

    /// 13.2 et 13.6 : le choix de l'emplacement au large (S2) : une partie en cours, une partie finie
    /// au dernier rang (sa médaille, les plus grands nombres), une puce abîmée, un emplacement vide ;
    /// un clic vise, un second choisit ; les textes dans leur place. Les photos dans
    /// `out/garage_hud/emplacements_*.png`.
    #[test]
    fn the_garage_hud_draws_the_save_slots() {
        save_slots(None, crate::enhancements::Language::English);
    }

    /// Le même, dans les quatre autres langues.
    #[test]
    #[ignore = "lent : --include-ignored à la clôture d'une étape"]
    fn the_save_slots_fit_every_language() {
        use crate::enhancements::Language;
        save_slots(Some("fr"), Language::French);
        save_slots(Some("de"), Language::German);
        save_slots(Some("es"), Language::Spanish);
        save_slots(Some("it"), Language::Italian);
    }

    fn save_slots(code: Option<&str>, language: crate::enhancements::Language) {
        use crate::hud_wide::HitTarget;
        use crate::slot_cards::{SlotArt, SlotCard, read_slots};
        use crate::slot_picker::{SlotPicker, slot_path};
        use hadron_formats::{BlockKind, write_block};
        use hadron_sim::Buttons as B;
        use hadron_sim::garage::Pick;
        let Some((assets, _)) = session_in(code) else {
            return;
        };
        let rom = &assets.rom;
        let name = code.unwrap_or("en");
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let dir = root.join("target/tmp").join(format!("emplacements_{name}"));
        std::fs::create_dir_all(&dir).expect("dossier");
        let base = dir.join("partie");
        let mine = std::fs::read(root.join("rom/cra-usa.sav")).expect("sauvegarde");
        // Le nom de la partie, lu dans la sauvegarde pour que le dépôt ne le contienne pas.
        let save = hadron_formats::read_save(&mine).expect("sauvegarde");
        let player = hadron_assets::read_saved_game(rom, &save)
            .expect("partie")
            .player
            .0;
        let put = |k: usize, chip: &[u8]| std::fs::write(slot_path(&base, k), chip).expect("puce");
        put(1, &mine);
        // La partie finie, au dernier rang, riche et longue (100 heures).
        let mut done = mine.clone();
        let save = hadron_formats::read_save(&mine).expect("sauvegarde");
        let mut game = save.game.expect("partie").to_bytes();
        game[0x14..0x18].copy_from_slice(&2i32.to_le_bytes());
        game[0x18..0x1C].copy_from_slice(&9_999_999i32.to_le_bytes());
        game[0x1C..0x20].copy_from_slice(&9_999i32.to_le_bytes());
        let hours = (100.0 * 3600.0 * 33_513_982.0 / 64.0) as u64;
        game[0x20..0x28].copy_from_slice(&hours.to_le_bytes());
        game[0x5340..0x5342].copy_from_slice(&21u16.to_le_bytes());
        write_block(&mut done, BlockKind::Game, &game).expect("partie finie");
        put(2, &done);
        // La puce abîmée : un octet faux dans les deux copies de la partie.
        let mut broken = mine;
        for at in [0x300, 0x6000] {
            broken[at] ^= 0x55;
        }
        put(3, &broken);

        let t = std::time::Instant::now();
        let cards = read_slots(rom, &base, language, 4).expect("emplacements");
        eprintln!("trois emplacements lus en {:?}", t.elapsed());
        let SlotCard::Game(first) = &cards[0] else {
            panic!("la partie : {:?}", cards[0]);
        };
        assert_eq!(
            (first.name.as_str(), first.class, first.level),
            (player.as_str(), 0, Some(7))
        );
        assert_eq!((first.exp, first.done), (49, false));
        assert_eq!(first.time, "0h39");
        // Les pièces : celles que Battle Data compte, pas une de plus.
        let save = hadron_formats::read_save(&std::fs::read(slot_path(&base, 1)).expect("puce"));
        let game = save.expect("sauvegarde").game.expect("partie");
        let listed = [5, 8, 9, 10, 11].map(|genre| {
            let flags = hadron_assets::part_flags(&game, genre);
            hadron_assets::catalog_rows(rom, genre, flags)
                .expect("pièces")
                .len()
        });
        assert_eq!(first.parts.0, listed.iter().sum::<usize>());
        assert!(first.parts.0 < first.parts.1);
        assert_eq!(first.missions.1, 80);
        let SlotCard::Game(second) = &cards[1] else {
            panic!("la partie finie : {:?}", cards[1]);
        };
        assert_eq!((second.done, second.day, second.class), (true, 21, 15));
        assert_eq!((second.level, second.time.as_str()), (None, "100h00"));
        assert!(matches!(cards[2], SlotCard::Damaged));
        std::fs::remove_file(slot_path(&base, 3)).expect("puce");
        let without = read_slots(rom, &base, language, 2).expect("emplacements");
        assert!(matches!(without[2], SlotCard::Empty));
        // Le Robo remplit sa fenêtre sans la déborder : peint, et vide aux coins du haut.
        let alpha = |x: usize, y: usize| first.robo.rgba[4 * (y * first.robo.width + x) + 3];
        let solid = first
            .robo
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|p| p[3] == 255);
        let part = solid.count() as f32 / (first.robo.width * first.robo.height) as f32;
        assert!((0.15..0.7).contains(&part), "le Robo : {part}");
        assert_eq!((alpha(0, 0), alpha(first.robo.width - 1, 0)), (0, 0));

        let settings = wide_settings(code, language);
        let art = crate::hud_wide::HudArt::load(rom).expect("images");
        let images = SlotArt::load(rom).expect("images de l'écran");
        let mut p = SlotPicker::new(&base, language).with_cards(cards, images);
        let look = |p: &SlotPicker, what: &str| {
            let (back, values) = p.wide().expect("au large");
            let slots = values.slots.as_ref().expect("emplacements");
            let over = crate::garage_hud::slots_overflow(slots, &art, language);
            assert!(over.is_empty(), "{language:?} : {over:?}");
            let sheet = fresh_sheet(&settings, &values, &art);
            assert!(sheet.single_screen);
            photo_flat(back, &sheet, &format!("emplacements_{what}_{name}"));
            sheet
        };
        // Chacun des seize rangs, avec son niveau.
        let panel = hadron_assets::load_commander_panel(rom).expect("fiche");
        let mut ranks = p.wide().expect("au large").1.slots.expect("emplacements");
        for class in 0..16 {
            let mut card = ranks.cards[0].clone();
            let SlotCard::Game(game) = &mut card else {
                panic!("une partie");
            };
            (game.class, game.level) = (class, (class != 15).then_some(9));
            game.badge = crate::map_hud::badge(&panel, class);
            ranks.cards = std::sync::Arc::new([card, SlotCard::Empty, SlotCard::Empty]);
            let over = crate::garage_hud::slots_overflow(&ranks, &art, language);
            assert!(over.is_empty(), "rang {class}, {language:?} : {over:?}");
        }
        p.click(1);
        assert_eq!(p.cursor(), 0, "rien tant que l'écran s'ouvre");
        for _ in 0..8 {
            p.tour(B::from_bits(0));
        }
        let sheet = look(&p, "partie");
        let entry = |sheet: &crate::hud_wide::HudFrame, x: f32, y: f32| match sheet.hit_at(x, y) {
            Some(HitTarget::Pick(Pick::Entry(k))) => Some(k as usize),
            _ => None,
        };
        assert_eq!(entry(&sheet, 40.0, 90.0), Some(1));
        assert_eq!(
            entry(&sheet, 200.0, 90.0),
            Some(0),
            "la fiche : la partie visée"
        );
        assert_eq!(entry(&sheet, 200.0, 182.0), None, "la ligne du bas : rien");
        p.click(1);
        assert!(p.cursor() == 1 && p.chosen.is_none(), "un clic vise");
        look(&p, "finie");
        p.click(2);
        look(&p, "abimee");
        p.click(1);
        p.click(1);
        assert_eq!(p.chosen, Some(1), "un second choisit");
        p.click(0);
        assert_eq!(p.chosen, Some(1), "c'est fait");
        hadron_sim::adventure::scene::set_money_language(0);
    }
}
