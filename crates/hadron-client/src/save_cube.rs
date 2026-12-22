//! Amélioration PC (ADR-0015) : quand une sauvegarde automatique est écrite, le cube de
//! l'écriture du jeu (`versus/cube.lz`, celui de *Saving...* : [a-suivre.md]) se montre quelques
//! secondes en bas à droite de l'écran. Il grandit comme dans le jeu (la courbe douce, en
//! 10 images), tourne (une page toutes les 8 images), puis rétrécit de la même façon.
//!
//! [a-suivre.md]: ../../../docs/re/systems/a-suivre.md

use crate::hud_wide::HudSheet;

/// Combien de temps il reste : 3 secondes (en images DS, 60 par seconde).
pub const SHOWN: u32 = 180;
/// L'agrandissement du début et le rétrécissement de la fin (`SpriteTweenStepScale`, 10 images).
const GROW: u32 = 10;
/// Chaque page de la rotation (`obj_128.NANR` : les cellules 1 à 12, 8 images chacune).
const PAGE: u32 = 8;
/// La toile carrée du cube (pixels DS), son origine au milieu.
pub const SIZE: usize = 48;
/// Sa taille à l'écran : la moitié de celle du jeu (avis du développeur, 2026-12-17 : plus discret).
pub const SCALE: f32 = 0.5;
/// Le centre du cube depuis le coin en bas à droite de l'écran (pixels DS) : le jeu pose le sien
/// à 24 pixels des bords ; réduit de moitié, il se rapproche du coin.
pub const FROM_CORNER: f32 = 14.0;

/// Les vues du cube, chacune avec son coin par rapport à l'origine de la cellule.
pub struct SaveCube {
    views: Vec<(HudSheet, (i32, i32))>,
}

impl SaveCube {
    pub fn load(rom: &hadron_rom::Rom) -> anyhow::Result<Self> {
        Ok(Self {
            views: crate::hud_wide::save_cube_views(rom)?,
        })
    }

    /// Le cube `frame` images après l'écriture : une clé (qui change avec l'image) et la toile
    /// RGBA de [`SIZE`] × [`SIZE`] ; `None` une fois le temps passé.
    pub fn image(&self, frame: u32) -> Option<(u32, Vec<u8>)> {
        if frame >= SHOWN {
            return None;
        }
        let (cell, scale) = pose(frame, self.views.len());
        let (sheet, (dx, dy)) = self.views.get(cell)?;
        let k = scale as f32 / 4096.0;
        let half = (SIZE / 2) as f32;
        let mut rgba = vec![0; SIZE * SIZE * 4];
        for y in 0..SIZE {
            for x in 0..SIZE {
                // Le pixel de la vue sous ce point de la toile (au plus proche), agrandi depuis
                // l'origine de la cellule.
                let u = ((x as f32 + 0.5 - half) / k).floor() as i32 - dx;
                let v = ((y as f32 + 0.5 - half) / k).floor() as i32 - dy;
                if u < 0 || v < 0 || u >= sheet.width as i32 || v >= sheet.height as i32 {
                    continue;
                }
                let from = (v as usize * sheet.width + u as usize) * 4;
                let to = (y * SIZE + x) * 4;
                rgba[to..to + 4].copy_from_slice(&sheet.rgba[from..from + 4]);
            }
        }
        Some((cell as u32 * 0x2000 + scale as u32, rgba))
    }
}

/// La vue et l'échelle (`0x1000` : 1) à l'image `frame`, parmi `cells` vues.
fn pose(frame: u32, cells: usize) -> (usize, i32) {
    // `SpriteTweenStepScale` : de `0x21` à `0x1000` selon la courbe douce.
    let grown = |n: u32| {
        let w = hadron_sim::ending::ease(n as i32, GROW as i32);
        let part = |v: i32, k: i32| ((i64::from(v) * i64::from(k) + 0x800) >> 12) as i32;
        part(0x21, 0x1000 - w) + part(0x1000, w)
    };
    if frame < GROW {
        return (0, grown(frame));
    }
    let left = SHOWN - frame;
    let scale = if left < GROW { grown(left) } else { 0x1000 };
    // La 12ᵉ page nomme la cellule 12, absente : le jeu y montre la cellule 0
    // `[CRA][CONFIRMÉ EXP-073]` (a-suivre.md).
    let page = 1 + ((frame - GROW) / PAGE) as usize % 12;
    (if page < cells { page } else { 0 }, scale)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cube_grows_spins_and_shrinks() {
        assert_eq!(pose(0, 12), (0, 0x21));
        assert!(pose(5, 12).1 > 0x21 && pose(5, 12).1 < 0x1000);
        assert_eq!(pose(GROW, 12), (1, 0x1000));
        assert_eq!(pose(GROW + PAGE, 12), (2, 0x1000));
        // La 12ᵉ page : la cellule 0 ; puis la rotation reprend à la 1.
        assert_eq!(pose(GROW + 11 * PAGE, 12).0, 0);
        assert_eq!(pose(GROW + 12 * PAGE, 12).0, 1);
        assert!(pose(SHOWN - 1, 12).1 < 0x1000);
    }

    /// Une vue de 2 × 2 pixels dont l'origine est au milieu : au milieu de la toile à l'échelle 1,
    /// plus rien une fois le temps passé.
    #[test]
    fn the_view_lands_in_the_middle() {
        let sheet = HudSheet {
            rgba: vec![255; 16],
            width: 2,
            height: 2,
        };
        let cube = SaveCube {
            views: vec![(sheet, (-1, -1)); 12],
        };
        let (_, rgba) = cube.image(GROW + 1).expect("montré");
        let opaque: Vec<(usize, usize)> = (0..SIZE * SIZE)
            .filter(|k| rgba[k * 4 + 3] > 0)
            .map(|k| (k % SIZE, k / SIZE))
            .collect();
        assert_eq!(opaque, [(23, 23), (24, 23), (23, 24), (24, 24)]);
        assert!(cube.image(SHOWN).is_none());
    }

    /// Les vues du vrai cube tiennent dans la toile (sans ROM, test ignoré).
    #[test]
    fn the_real_cube_fits_its_canvas() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let Ok(bytes) = std::fs::read(root.join("rom/cra-usa.nds")) else {
            eprintln!("ROM absente : test ignoré.");
            return;
        };
        let cube = SaveCube::load(&hadron_rom::Rom::from_bytes(bytes).expect("ROM")).expect("cube");
        assert_eq!(cube.views.len(), 12);
        let half = (SIZE / 2) as i32;
        for (k, (sheet, (dx, dy))) in cube.views.iter().enumerate() {
            assert!(sheet.width > 0, "vue {k} vide");
            assert!(
                *dx >= -half
                    && *dy >= -half
                    && dx + sheet.width as i32 <= half
                    && dy + sheet.height as i32 <= half,
                "vue {k} : {}×{} en ({dx}, {dy})",
                sheet.width,
                sheet.height
            );
        }
    }
}
