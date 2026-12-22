//! Les deux afficheurs de la survie dans le client (12.5, EXP-073) : le compteur de victoires
//! et le lot, dessinés à l'écran de l'escalier (en haut) et dans le panneau du bas du combat
//! `[CRA][code lu ; CONFIRMÉ EXP-073 : OAM relevée, traces/teleport/surv_win/min/]`.
//!
//! Image : la logique (`hadron_sim::stairs`) dit quels chiffres sont montrés et à quelle
//! échelle chaque volet en est ; ici on colle leurs cellules dans l'OAM, dans l'ordre du jeu.

use hadron_assets::stairs_screen::WidgetArt;
use hadron_formats::{Cell, CellBank};
use hadron_sim::stairs::{CountWidget, Digit, PRIZE_BASE_X, PrizeWidget};

use crate::hud2d::{NO_GROUP, Oam, affine_matrices};

/// Où un afficheur a ses tuiles et ses couleurs : le décalage de tuile (son adresse dans la
/// mémoire des sprites divisée par 128) et le rang de sa palette.
#[derive(Clone, Copy, Debug)]
pub struct Place {
    pub tile: u16,
    pub palette: u16,
}

/// Les cellules du compteur (`SurviveCountWidget…Init`) : le cadre « Defeated » et sa place,
/// les chiffres courants (10 à 19, accrochés par le bas en y = 128) et les nouveaux (0 à 9,
/// accrochés par le haut en y = 64), un tous les 32 pixels depuis x = 64.
const COUNT_FRAME: (usize, i32, i32) = (20, 192, 104);
const COUNT_DIGITS: (usize, i32) = (10, 128);
const COUNT_NEW: (usize, i32) = (0, 64);
const COUNT_X: (i32, i32) = (64, 32);

/// Les cellules du lot (`SurvivePrizeWidget…Init`) : « Reward », le signe, le point des
/// centimes, la marque des milliers ; tout en y = 144.
const PRIZE_Y: i32 = 144;
const PRIZE_REWARD: (usize, i32) = (12, 48);
const PRIZE_SYMBOL: usize = 13;
const PRIZE_POINT: (usize, i32) = (10, PRIZE_BASE_X + 0x60);
const PRIZE_MARK: (usize, i32) = (11, PRIZE_BASE_X + 0x20);

/// La place du chiffre `i` du lot : un tous les 16 pixels, un trou après le 2ᵉ et après le 5ᵉ.
fn prize_x(i: usize) -> i32 {
    PRIZE_BASE_X + 16 * (i + usize::from(i >= 2) + usize::from(i >= 5)) as i32
}

/// Colle la cellule `n` en `(x, y)` (`SpriteObjCellToOam` après `CellSetObjPalette`) : ses
/// tuiles décalées, sa palette posée ; avec une échelle verticale `scale` (un volet), par un
/// groupe affine, sans double taille.
fn put(
    oam: &mut Oam,
    cells: &CellBank,
    n: usize,
    (x, y): (i32, i32),
    at: Place,
    scale: Option<i32>,
) {
    let Some(cell) = cells.cells.get(n) else {
        return;
    };
    let mut moved: Cell = cell.clone();
    for obj in &mut moved.objs {
        let a2 = obj.attributes[2];
        obj.attributes[2] = (a2 & 0x0C00) | ((a2 & 0x3FF) + at.tile) & 0x3FF | at.palette << 12;
    }
    match scale {
        Some(scale) => {
            let (inverse, direct) = affine_matrices(0, 0x1000, scale);
            let group = oam.add_group(inverse);
            if group != NO_GROUP {
                oam.draw_cell_matrix_normal_size(&moved, x, y, direct, group);
            }
        }
        None => oam.draw_cell(&moved, x, y),
    }
}

fn digits(
    oam: &mut Oam,
    art: &WidgetArt,
    at: Place,
    list: &[Digit],
    base: usize,
    place: impl Fn(usize) -> (i32, i32),
) {
    for (i, d) in list.iter().enumerate().filter(|(_, d)| d.shown) {
        put(
            oam,
            &art.cells,
            base + usize::from(d.value),
            place(i),
            at,
            d.scale,
        );
    }
}

/// `SurviveCountWidgetDraw` : le cadre, les nouveaux chiffres, les chiffres courants.
pub fn draw_count(oam: &mut Oam, art: &WidgetArt, at: Place, w: &CountWidget) {
    if w.frame {
        put(
            oam,
            &art.cells,
            COUNT_FRAME.0,
            (COUNT_FRAME.1, COUNT_FRAME.2),
            at,
            None,
        );
    }
    let x = |i: usize| COUNT_X.0 + COUNT_X.1 * i as i32;
    digits(oam, art, at, &w.new_digits, COUNT_NEW.0, |i| {
        (x(i), COUNT_NEW.1)
    });
    digits(oam, art, at, &w.digits, COUNT_DIGITS.0, |i| {
        (x(i), COUNT_DIGITS.1)
    });
}

/// `SurvivePrizeWidgetDraw` : les trois étiquettes, la marque, les chiffres.
pub fn draw_prize(oam: &mut Oam, art: &WidgetArt, at: Place, w: &PrizeWidget) {
    for (n, x) in [PRIZE_REWARD, (PRIZE_SYMBOL, w.symbol_x), PRIZE_POINT] {
        put(oam, &art.cells, n, (x, PRIZE_Y), at, None);
    }
    if w.big_mark {
        put(
            oam,
            &art.cells,
            PRIZE_MARK.0,
            (PRIZE_MARK.1, PRIZE_Y),
            at,
            None,
        );
    }
    digits(oam, art, at, &w.digits, 0, |i| (prize_x(i), PRIZE_Y));
}
