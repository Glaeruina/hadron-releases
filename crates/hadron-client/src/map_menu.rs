//! Le dessin du menu de la carte (EXP-065, partie d2) : la couronne de 7 icônes, la cellule
//! animée du centre et le cadre de l'étiquette, dans l'OAM du haut, comme
//! `AdvMainMenuDrawWheel`.
//!
//! Image : sept autocollants posés sur une ellipse autour du personnage ; plus une icône est
//! loin du devant, plus elle est petite ; celle de devant est collée en premier (elle passe
//! dessus), puis ses voisines de part et d'autre.

use hadron_assets::{MainMenuArt, menu_top};
use hadron_sim::adventure::{Chibi, WheelPose};

use crate::hud2d::Oam;

/// Un septième de tour, sur 2²⁰.
const STEP: i32 = 0x24924;
/// L'ordre du dessin, à partir de l'icône de devant.
const ORDER: [i32; 7] = [0, 1, 6, 2, 5, 3, 4];

/// Le menu dessiné : ses images et l'animation de sa cellule du centre.
pub struct MenuDrawer {
    pub art: MainMenuArt,
    /// La cellule animée du centre (séquence 5), avancée de 2,0 après chaque dessin
    /// (`AdvMainMenuOamToHw`).
    pub cursor: Chibi,
    /// La cellule du centre montrée au dernier dessin (avant l'avance) : les images
    /// intermédiaires redessinent la roue avec elle ([`Self::draw_pose`]).
    pub center: u16,
}

impl MenuDrawer {
    /// Dessine la roue de `pose` dans la part du menu de `oam` (cases 77 à 96, groupes affines
    /// depuis 4), puis avance la cellule du centre.
    pub fn draw(&mut self, pose: &WheelPose, oam: &mut Oam) {
        let track = &self.cursor.tracks[self.cursor.sequence];
        self.center = track.pages[self.cursor.page].cell;
        self.draw_pose(pose, oam);
        self.cursor.step(0x2000);
    }

    /// Dessine la roue de `pose` avec la cellule du centre du dernier dessin, sans rien
    /// avancer : les images intermédiaires (13.5) y passent une pose glissée.
    pub fn draw_pose(&self, pose: &WheelPose, oam: &mut Oam) {
        oam.begin_groups(
            menu_top::OAM_FIRST,
            menu_top::OAM_COUNT,
            menu_top::FIRST_GROUP,
        );
        let first = menu_top::OAM_FIRST;
        let cells = &self.art.cells.cells;
        // La cellule du centre : la roue déjà arrivée avant ce tour, et le menu ouvert.
        if pose.radius_before == 0
            && pose.open_mark != 0
            && let Some(c) = cells.get(usize::from(self.center))
        {
            oam.draw_cell(c, 0x80, 0x58);
        }
        // L'angle de la roue ; rayon négatif (fermeture) : un tour de plus de 0x60000.
        let mut angle = pose.angle.wrapping_add(pose.radius);
        if pose.radius < 0 {
            angle = angle.wrapping_add(0x60000);
        }
        let near = |i: i32| {
            let u = (i.wrapping_mul(STEP).wrapping_add(angle) as u32) & 0xFF000;
            u < 0xDB6DC && 0x24924 < u
        };
        let start = (0..7).find(|&i| !near(i)).unwrap_or(0);
        for k in ORDER {
            let icon = (start + k) % 7;
            let a = icon.wrapping_mul(STEP).wrapping_add(angle);
            let u = (a as u32) & 0xFF000;
            // L'éloignement du devant (0x80000) : plus loin, plus petite.
            let dist = u.abs_diff(0x80000) as i32;
            let scale = dist / 0x100 + 0x800;
            let index = ((a.wrapping_add(0x40000) as u32) & 0xFF000) >> 8;
            let turn = hadron_fx::Angle::from_raw((index << 4) as u16);
            let (sin, cos) = (turn.sin().raw(), turn.cos().raw());
            let cos_t = (cos * 0x870) / -0x1000;
            let sin_t = (sin * 0x870) / -0x1000;
            let rx = (0x80 << 12) / pose.scale;
            let ry = (-0x30 << 12) / pose.scale;
            let x = (cos_t * rx + 0x80000) >> 12;
            let y = (sin_t * ry + 0x40000) >> 12;
            // `AffineScaleMatrices` : l'inverse (1 / échelle) sert au groupe et au placement.
            let inv = hadron_fx::Fx32::from_raw(scale)
                .inv()
                .raw()
                .clamp(-0x80000, 0x7FFFF);
            let m = [inv, 0, 0, inv];
            let group = oam.add_group(m);
            if let Some(c) = cells.get(icon as usize) {
                oam.draw_cell_matrix(c, x, y, m, group);
            }
        }
        if pose.open_mark != 0
            && let Some(c) = cells.get(usize::from(menu_top::LABEL_FRAME_CELL))
        {
            oam.draw_cell(c, 0x80, 0x70);
        }
        let end = oam.next_free();
        oam.finish();
        // Les tuiles du menu sont posées en 0x1BC80.
        for entry in &mut oam.entries[first..end] {
            entry[2] = (entry[2] & 0xFC00) | ((entry[2] & 0x3FF) + menu_top::TILE_BASE) & 0x3FF;
        }
    }
}
