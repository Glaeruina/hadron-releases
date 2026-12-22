//! Le parcours de la caméra de l'aventure (12.4 c2, EXP-073) : le contexte `AdvCameraCtx`
//! (`D + 0x49E0`), ses points (`CameraPanAddPoint`, `CameraPanPause`), son départ
//! (`CameraPanRun`) et son pas à chaque tour (`AdvCameraUpdate`) `[CRA][code lu]`.
//!
//! Image : un caméraman qui lâche le héros, glisse d'un repère à l'autre à vitesse fixe, marque
//! des pauses, puis reprend le héros à la fin.

use hadron_fx::Fx32;

use super::Field;

/// Un point du parcours : le centre visé (`fx32`), la pause (tours, `+0x9C`) et la vitesse
/// (`+0xC4`, `fx32` par tour).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PanPoint {
    pub x: i32,
    pub y: i32,
    pub pause: i32,
    pub speed: i32,
}

/// Le contexte de la caméra (`AdvCameraCtx`), hors des bornes et du coin (dans [`super::Camera`]).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CameraPan {
    /// La caméra ne suit personne (`+0x2C` nul) : elle reste sur son centre, ou le parcourt.
    pub free: bool,
    /// Le centre de la vue (`+0x24`, `+0x28`, `fx32`) : en suivi, la place du personnage suivi.
    pub center: (i32, i32),
    /// Le parcours en cours (`+0x34`), la pause écoulée (`+0x38`), le point visé (`+0x3C`).
    pub running: bool,
    pub wait: i32,
    pub index: usize,
    /// Les points (`+0x4C`, nombre `+0x40`).
    pub points: Vec<PanPoint>,
    /// Le pas du tour (`+0x44`, `+0x48`).
    pub vel: (i32, i32),
    /// Le personnage du dernier point posé (`+0xEC`), que la caméra suit à la fin.
    pub last_actor: Option<usize>,
}

/// `AdvCameraClamp` sur un coin (`fx32`) : borné à la carte ; rend (x borné, y borné).
fn clamp(bounds: [i32; 4], at: &mut [i32; 2]) -> (bool, bool) {
    let [min_x, min_y, max_x, max_y] = bounds;
    let axis = |v: &mut i32, min: i32, max_minus: i32| {
        let (low, high) = (min << 12, max_minus << 12);
        if *v < low {
            *v = low;
            true
        } else if *v > high {
            // Le jeu compare le maximum (`fx32`) au minimum en pixels : recopié tel quel.
            *v = if high - min <= 0 { low } else { high };
            true
        } else {
            false
        }
    };
    let bx = axis(&mut at[0], min_x, max_x - 256);
    let by = axis(&mut at[1], min_y, max_y - 192);
    (bx, by)
}

/// Un centre gardé dans la carte : le coin qu'il donne, borné, rendu en centre (axe par axe,
/// seulement s'il a été borné).
fn clamp_center(bounds: [i32; 4], c: &mut (i32, i32)) {
    let mut at = [c.0 - 0x80000, c.1 - 0x60000];
    let (bx, by) = clamp(bounds, &mut at);
    if bx {
        c.0 = at[0] + 0x80000;
    }
    if by {
        c.1 = at[1] + 0x60000;
    }
}

impl CameraPan {
    /// Le dernier point posé, ou le centre s'il n'y en a pas.
    pub fn last_point(&self) -> (i32, i32) {
        self.points.last().map_or(self.center, |p| (p.x, p.y))
    }

    /// Le parcours vidé (`+0x34` à `+0x40` à 0).
    pub fn clear(&mut self) {
        self.running = false;
        self.wait = 0;
        self.index = 0;
        self.points.clear();
    }

    /// `AdvCameraUpdate` hors suivi, parcours en cours : un pas vers le point visé (borné), ou
    /// la pause ; arrivé et la pause écoulée, le point suivant ; après le dernier, fini.
    fn step(&mut self, bounds: [i32; 4]) {
        let Some(mut p) = self.points.get(self.index).copied() else {
            self.clear();
            return;
        };
        let mut target = (p.x, p.y);
        clamp_center(bounds, &mut target);
        (p.x, p.y) = target;
        self.points[self.index] = p;
        clamp_center(bounds, &mut self.center);
        let mut arrived = false;
        if p.pause == 0 {
            let (dx, dy) = (
                Fx32::from_raw(p.x - self.center.0),
                Fx32::from_raw(p.y - self.center.1),
            );
            let speed = Fx32::from_raw(p.speed);
            let dist =
                Fx32::from_raw(dx.mul_round(dx).raw().wrapping_add(dy.mul_round(dy).raw())).sqrt();
            self.vel = (
                dx.mul_round(speed).div(dist).raw(),
                dy.mul_round(speed).div(dist).raw(),
            );
            arrived = dist.raw() < p.speed;
        } else {
            self.vel = (0, 0);
            self.wait += 1;
        }
        self.center.0 += self.vel.0;
        self.center.1 += self.vel.1;
        if (p.x - self.center.0) >> 12 == 0 && (p.y - self.center.1) >> 12 == 0 {
            arrived = true;
        }
        if arrived && p.pause <= self.wait {
            self.wait = 0;
            self.index += 1;
            self.center = (p.x, p.y);
            if self.points.len() <= self.index {
                self.clear();
            }
        }
    }
}

impl Field {
    /// `AdvCameraUpdate` : en suivi, le centre sur le personnage suivi ; sinon le parcours, s'il
    /// court ; puis le coin de la vue (le centre − (128, 96), borné).
    pub(super) fn camera_update(&mut self) {
        let bounds = self.camera.bounds;
        if !self.scene.pan.free {
            if let Some(f) = self.actors.get(self.followed) {
                self.scene.pan.center = (f.x, f.y);
            }
        } else if self.scene.pan.running {
            self.scene.pan.step(bounds);
        }
        let (x, y) = self.scene.pan.center;
        self.camera.follow(x, y);
        let old = self.scene.sea_x;
        if self.scene.sea_auto {
            self.scene.sea_x = old - 0x1000;
        }
        self.scene.sea_draw_x = old / 0x1000;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pan_glides_then_pauses_then_ends() {
        let mut pan = CameraPan {
            free: true,
            center: (0x100000, 0x100000),
            running: true,
            points: vec![
                PanPoint {
                    x: 0x100000 + 0x10000,
                    y: 0x100000,
                    pause: 0,
                    speed: 0x4000,
                },
                PanPoint {
                    x: 0x100000 + 0x10000,
                    y: 0x100000,
                    pause: 3,
                    speed: 0,
                },
            ],
            ..CameraPan::default()
        };
        let bounds = [0, 0, 4096, 4096];
        let mut tours = 0;
        while pan.running {
            pan.step(bounds);
            tours += 1;
        }
        // 16 px à 4 px par tour : 4 tours ; puis la pause de 3 tours.
        assert_eq!(tours, 4 + 3);
        assert_eq!(pan.center, (0x110000, 0x100000));
    }
}
