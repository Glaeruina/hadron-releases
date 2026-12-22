//! Dessin des données 2D en images RGBA : un fond entier, une cellule, une planche de tuiles.
//!
//! C'est un dessin **d'inspection** (pour voir les fichiers), pas encore le moteur 2D de la
//! DS (palier B de la Phase 9) : pas de défilement, pas de rotation, pas de mélange.
//! Le numéro de couleur 0 d'une tuile est transparent [DS][SOURCE GBATEK] : il devient un
//! pixel d'opacité 0.

use super::{
    CellBank, CellMapping, CharFormat, ColorDepth, ObjMode, Palette, Screen, ScreenFormat, Tiles,
};
use crate::{FormatError, Rgba, bgr555_to_rgba};

/// Une image RGBA, ligne par ligne.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    /// `width × height` pixels, rangée du haut d'abord.
    pub pixels: Vec<Rgba>,
    /// Pixels dont la couleur manquait dans la palette (laissés transparents). Un fichier
    /// juste ne devrait pas en avoir ; un nombre non nul signale un mauvais assortiment
    /// de fichiers, ou une palette chargée ailleurs par le jeu.
    pub missing_colors: usize,
}

impl Picture {
    /// Une image toute transparente.
    fn blank(width: u32, height: u32) -> Picture {
        Picture {
            width,
            height,
            pixels: vec![[0; 4]; (width * height) as usize],
            missing_colors: 0,
        }
    }

    /// Peint le numéro de couleur `index` de la palette `number` au pixel (`x`, `y`).
    /// Le numéro 0 ne peint rien (transparent).
    fn paint(
        &mut self,
        x: i64,
        y: i64,
        palette: &Palette,
        depth: ColorDepth,
        number: usize,
        index: u8,
    ) {
        if index == 0 || x < 0 || y < 0 || x >= i64::from(self.width) || y >= i64::from(self.height)
        {
            return;
        }
        let at = (y as usize) * self.width as usize + x as usize;
        match lookup(palette, depth, number, index) {
            Some(color) => self.pixels[at] = bgr555_to_rgba(color),
            None => self.missing_colors += 1,
        }
    }
}

/// La couleur n° `index` de la palette n° `number`, pour des pixels de profondeur `depth`.
///
/// Sans bloc `PCMP`, la palette n° n commence à la couleur `n × 16` (ou `n × 256`) du
/// fichier ; avec, elle est rangée à la place où son numéro apparaît.
fn lookup(palette: &Palette, depth: ColorDepth, number: usize, index: u8) -> Option<u16> {
    let base = match &palette.slots {
        Some(slots) => {
            slots.iter().position(|&id| usize::from(id) == number)? * palette.depth.colors()
        }
        None => number * depth.colors(),
    };
    palette.colors.get(base + usize::from(index)).copied()
}

/// Dessine une carte de fond entière (`screen.width × screen.height`).
pub fn render_screen(
    screen: &Screen,
    tiles: &Tiles,
    palette: &Palette,
) -> Result<Picture, FormatError> {
    if tiles.format == CharFormat::Bitmap {
        return Err(FormatError::UnknownValue {
            field: "fond dessiné avec des tuiles bitmap",
            value: 1,
        });
    }
    let mut picture = Picture::blank(screen.width.into(), screen.height.into());
    // Un fond affine est toujours en 256 couleurs [DS][SOURCE GBATEK] ; sinon, la profondeur
    // est celle des tuiles (c'est elle qui dit comment lire leurs octets).
    let depth = match screen.format {
        ScreenFormat::Affine => ColorDepth::Bpp8,
        _ => tiles.depth,
    };
    for row in 0..screen.rows() {
        for column in 0..screen.columns() {
            let Some(entry) = screen.entry(column, row) else {
                continue;
            };
            // Numéro de tuile × taille d'une tuile = son début dans les pixels.
            let start = usize::from(entry.tile) * depth.tile_bytes();
            let number = match depth {
                ColorDepth::Bpp4 => usize::from(entry.palette),
                // Un fond de 256 couleurs ignore le numéro de palette de ses cases, sauf avec
                // les palettes étendues [DS][SOURCE GBATEK] (mode 2 du fichier).
                ColorDepth::Bpp8 if screen.extended_palettes => usize::from(entry.palette),
                ColorDepth::Bpp8 => 0,
            };
            for y in 0..8 {
                for x in 0..8 {
                    // Miroirs : on lit la tuile depuis l'autre bord.
                    let tx = if entry.hflip { 7 - x } else { x };
                    let ty = if entry.vflip { 7 - y } else { y };
                    let Some(index) = super::ncgr::pixel(&tiles.data, depth, start, tx, ty) else {
                        continue;
                    };
                    let (px, py) = ((column * 8 + x) as i64, (row * 8 + y) as i64);
                    picture.paint(px, py, palette, depth, number, index);
                }
            }
        }
    }
    Ok(picture)
}

/// Une cellule dessinée, et la place de son point d'origine dans l'image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CellPicture {
    pub picture: Picture,
    /// Pixel de l'image où tombe le point (0, 0) de la cellule.
    pub origin_x: i32,
    pub origin_y: i32,
}

/// Dessine la cellule n° `cell` : chaque OBJ à sa place, le premier de la liste devant.
///
/// Simplifications d'inspection : un OBJ affine est dessiné sans rotation (au centre de sa
/// zone doublée si le bit 9 est levé) ; un OBJ « fenêtre » ou caché n'est pas dessiné ; les
/// OBJ de 256 couleurs prennent la palette 0.
pub fn render_cell(
    bank: &CellBank,
    cell: usize,
    tiles: &Tiles,
    palette: &Palette,
) -> Result<CellPicture, FormatError> {
    let cell = bank
        .cells
        .get(cell)
        .ok_or(FormatError::OutOfBounds("n° de cellule"))?;

    // Les OBJ visibles, avec leur rectangle : (n° dans la liste, x, y, largeur, hauteur).
    let mut placed = Vec::new();
    for (i, obj) in cell.objs.iter().enumerate() {
        let hidden = !obj.affine() && obj.bit9();
        if hidden || obj.mode() == ObjMode::Window {
            continue;
        }
        let Some((w, h)) = obj.size() else { continue };
        // Zone doublée d'un OBJ affine : le dessin occupe son centre.
        let (dx, dy) = if obj.affine() && obj.bit9() {
            (w as i32 / 2, h as i32 / 2)
        } else {
            (0, 0)
        };
        placed.push((i, obj.x() + dx, obj.y() + dy, w as i32, h as i32));
    }
    if placed.is_empty() {
        return Ok(CellPicture {
            picture: Picture::blank(0, 0),
            origin_x: 0,
            origin_y: 0,
        });
    }
    let min_x = placed.iter().map(|p| p.1).min().unwrap_or(0);
    let min_y = placed.iter().map(|p| p.2).min().unwrap_or(0);
    let max_x = placed.iter().map(|p| p.1 + p.3).max().unwrap_or(0);
    let max_y = placed.iter().map(|p| p.2 + p.4).max().unwrap_or(0);
    let mut picture = Picture::blank((max_x - min_x) as u32, (max_y - min_y) as u32);

    // Ordre de dessin [DS][SOURCE GBATEK] : priorité 0 devant ; à priorité égale, le premier
    // OBJ de l'OAM devant. On peint donc du plus « derrière » au plus « devant ».
    placed.sort_by_key(|&(i, ..)| (cell.objs[i].priority(), i));
    for &(i, ox, oy, w, h) in placed.iter().rev() {
        let obj = cell.objs[i];
        let depth = if obj.colors_256() {
            ColorDepth::Bpp8
        } else {
            ColorDepth::Bpp4
        };
        let number = match depth {
            ColorDepth::Bpp4 => usize::from(obj.palette()),
            ColorDepth::Bpp8 => 0,
        };
        let (tiles_w, tiles_h) = ((w / 8) as usize, (h / 8) as usize);
        for ty in 0..tiles_h {
            for tx in 0..tiles_w {
                let start = obj_tile_start(bank.mapping, depth, obj.tile(), tiles_w, tx, ty);
                for y in 0..8 {
                    for x in 0..8 {
                        let Some(index) = super::ncgr::pixel(&tiles.data, depth, start, x, y)
                        else {
                            continue;
                        };
                        // Position dans l'OBJ, retournée par les miroirs.
                        let mut px = (tx * 8 + x) as i32;
                        let mut py = (ty * 8 + y) as i32;
                        if obj.hflip() {
                            px = w - 1 - px;
                        }
                        if obj.vflip() {
                            py = h - 1 - py;
                        }
                        picture.paint(
                            i64::from(ox + px - min_x),
                            i64::from(oy + py - min_y),
                            palette,
                            depth,
                            number,
                            index,
                        );
                    }
                }
            }
        }
    }
    Ok(CellPicture {
        picture,
        origin_x: -min_x,
        origin_y: -min_y,
    })
}

/// Début (en octets) de la tuile (`tx`, `ty`) d'un OBJ dont la première tuile est `tile`.
///
/// [DS][SOURCE GBATEK, « OBJ Tile Mapping »] : en 1D, les tuiles de l'OBJ se suivent à partir
/// de `tile × écart` ; en 2D, la mémoire est une image de 32 cases de 32 octets de large
/// (1 024 octets par rangée de tuiles), une tuile de 256 couleurs occupant deux cases.
/// Que les numéros comptent depuis le début du fichier NCGR (chargé au début de la mémoire
/// des sprites) est [INCONNU] : outil d'inspection (`hadron bg2d`) seul, sans effet sur le jeu
/// refait.
fn obj_tile_start(
    mapping: CellMapping,
    depth: ColorDepth,
    tile: u16,
    tiles_w: usize,
    tx: usize,
    ty: usize,
) -> usize {
    let tile = usize::from(tile);
    match mapping {
        CellMapping::OneD { boundary } => {
            tile * boundary as usize + (ty * tiles_w + tx) * depth.tile_bytes()
        }
        CellMapping::TwoD => tile * 32 + ty * 1024 + tx * depth.tile_bytes(),
    }
}

/// Une planche de toutes les tuiles, `columns` par rangée, avec la palette n° `number` ;
/// un fichier bitmap est dessiné tel quel. Sert à voir un NCGR sans sa carte ni ses cellules.
pub fn render_tile_sheet(
    tiles: &Tiles,
    palette: &Palette,
    number: usize,
    columns: usize,
) -> Picture {
    let depth = tiles.depth;
    if tiles.format == CharFormat::Bitmap {
        let width = usize::from(tiles.width.unwrap_or(0)) * 8;
        let height = if width == 0 {
            0
        } else {
            tiles.data.len() * 8 / (width * depth_bits(depth))
        };
        let mut picture = Picture::blank(width as u32, height as u32);
        for y in 0..height {
            for x in 0..width {
                if let Some(index) = tiles.bitmap_index(x, y) {
                    picture.paint(x as i64, y as i64, palette, depth, number, index);
                }
            }
        }
        return picture;
    }
    let columns = columns.max(1);
    let count = tiles.tile_count();
    let rows = count.div_ceil(columns);
    let mut picture = Picture::blank((columns * 8) as u32, (rows * 8) as u32);
    for t in 0..count {
        let (cx, cy) = ((t % columns) * 8, (t / columns) * 8);
        for y in 0..8 {
            for x in 0..8 {
                if let Some(index) = tiles.index_at(t * depth.tile_bytes(), x, y) {
                    picture.paint(
                        (cx + x) as i64,
                        (cy + y) as i64,
                        palette,
                        depth,
                        number,
                        index,
                    );
                }
            }
        }
    }
    picture
}

fn depth_bits(depth: ColorDepth) -> usize {
    match depth {
        ColorDepth::Bpp4 => 4,
        ColorDepth::Bpp8 => 8,
    }
}

#[cfg(test)]
mod tests {
    use super::super::{read_cell_bank, read_screen, read_tiles};
    use super::*;

    /// Palette de 16 couleurs × 2 : couleur n° i de la palette p = `p × 16 + i` en rouge.
    fn palette(depth: ColorDepth, count: usize) -> Palette {
        Palette {
            version: 0x0100,
            depth,
            extended: false,
            colors: (0..count as u16).collect(),
            declared_bytes: (count * 2) as u32,
            slots: None,
            blocks: vec![],
        }
    }

    /// Deux tuiles de 4 bits : la 0 vaut 1 partout sauf son pixel (0, 0) qui vaut 2 ;
    /// la 1 est transparente sauf son pixel (7, 7) = 3.
    fn tiles() -> Tiles {
        let mut data = vec![0x11u8; 32];
        data[0] = 0x12;
        data.extend([0u8; 32]);
        data[63] = 0x30;
        let mut t = read_tiles(&super::super::ncgr::tests::ncgr(0x10)).unwrap();
        t.data = data;
        t
    }

    #[test]
    fn screen_applies_tile_flip_and_palette() {
        // Carte 8 × 8 : une seule case, tuile 0, miroir horizontal, palette 1.
        let mut screen = read_screen(&super::super::nscr::tests::nscr(8, 8)).unwrap();
        screen.entries = vec![0x0400 | 0x1000];
        let picture = render_screen(&screen, &tiles(), &palette(ColorDepth::Bpp4, 32)).unwrap();
        assert_eq!((picture.width, picture.height), (8, 8));
        // Le pixel (0, 0) de la tuile (n° 2) est passé à droite : (7, 0). Palette 1 → 16 + 2.
        assert_eq!(picture.pixels[7], bgr555_to_rgba(18));
        assert_eq!(picture.pixels[0], bgr555_to_rgba(17));
        assert_eq!(picture.missing_colors, 0);
    }

    #[test]
    fn color_zero_is_transparent_and_missing_colors_are_counted() {
        let mut screen = read_screen(&super::super::nscr::tests::nscr(8, 8)).unwrap();
        screen.entries = vec![0x0001 | 0x5000]; // tuile 1, palette 5 (absente)
        let picture = render_screen(&screen, &tiles(), &palette(ColorDepth::Bpp4, 32)).unwrap();
        assert_eq!(picture.pixels[0], [0, 0, 0, 0]);
        // Seul le pixel (7, 7) n'est pas transparent ; sa couleur manque.
        assert_eq!(picture.missing_colors, 1);
    }

    #[test]
    fn cell_places_objs_around_its_origin() {
        // Deux OBJ 8 × 8 : tuile 0 à (−8, −8), tuile 1 à (0, 0) ; palette 0.
        let a = [0x00F8, 0x01F8, 0];
        let b = [0x0000, 0x0000, 1];
        let bank = read_cell_bank(&super::super::ncer::tests::ncer(&[a, b])).unwrap();
        let cell = render_cell(&bank, 0, &tiles(), &palette(ColorDepth::Bpp4, 16)).unwrap();
        assert_eq!((cell.picture.width, cell.picture.height), (16, 16));
        assert_eq!((cell.origin_x, cell.origin_y), (8, 8));
        assert_eq!(cell.picture.pixels[0], bgr555_to_rgba(2));
        assert_eq!(cell.picture.pixels[15 * 16 + 15], bgr555_to_rgba(3));
    }

    #[test]
    fn first_obj_is_drawn_in_front() {
        // Deux OBJ au même endroit : tuile 0 (couleur 1) d'abord, tuile 1 ensuite.
        let bank =
            read_cell_bank(&super::super::ncer::tests::ncer(&[[0, 0, 0], [0, 0, 1]])).unwrap();
        let cell = render_cell(&bank, 0, &tiles(), &palette(ColorDepth::Bpp4, 16)).unwrap();
        // Le pixel (7, 7) : la tuile 0 (devant) y vaut 1, la tuile 1 y vaut 3.
        assert_eq!(cell.picture.pixels[7 * 8 + 7], bgr555_to_rgba(1));
        // Même chose avec une priorité : la tuile 1 en priorité 0 passe devant la tuile 0
        // en priorité 1.
        let back = [0, 0, 1 << 10];
        let bank = read_cell_bank(&super::super::ncer::tests::ncer(&[back, [0, 0, 1]])).unwrap();
        let cell = render_cell(&bank, 0, &tiles(), &palette(ColorDepth::Bpp4, 16)).unwrap();
        assert_eq!(cell.picture.pixels[7 * 8 + 7], bgr555_to_rgba(3));
    }

    #[test]
    fn tile_addresses_in_1d_and_2d() {
        let one_d = CellMapping::OneD { boundary: 32 };
        // OBJ de 2 tuiles de large, tuile 4 : (1, 1) = 4 + 3 tuiles de 32 octets.
        assert_eq!(
            obj_tile_start(one_d, ColorDepth::Bpp4, 4, 2, 1, 1),
            (4 + 3) * 32
        );
        // Écart 128 octets : le numéro compte des pas de 128.
        let wide = CellMapping::OneD { boundary: 128 };
        assert_eq!(obj_tile_start(wide, ColorDepth::Bpp4, 2, 1, 0, 0), 256);
        // 2D : rangée suivante = 1 024 octets plus loin.
        assert_eq!(
            obj_tile_start(CellMapping::TwoD, ColorDepth::Bpp8, 2, 2, 1, 1),
            64 + 1024 + 64
        );
    }

    #[test]
    fn tile_sheet_lays_tiles_in_rows() {
        let sheet = render_tile_sheet(&tiles(), &palette(ColorDepth::Bpp4, 16), 0, 1);
        assert_eq!((sheet.width, sheet.height), (8, 16));
        assert_eq!(sheet.pixels[15 * 8 + 7], bgr555_to_rgba(3));
    }
}
