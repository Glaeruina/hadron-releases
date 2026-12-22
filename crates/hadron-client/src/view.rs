//! La vue : de la caméra de la simulation à la matrice que la carte graphique utilise.
//!
//! Image : la simulation sait **où** est le caméraman (l'œil) et **ce qu'il regarde** (la
//! cible), en virgule fixe. La carte graphique, elle, veut une seule recette qui emmène
//! chaque point du monde à sa place sur l'écran : une matrice 4 × 4. On la fabrique ici, en
//! deux temps :
//! 1. la **vue** : se placer à l'œil et regarder la cible ;
//! 2. la **projection** : l'objectif de l'appareil (angle de champ, format de l'image, plans
//!    proche et lointain), ce qui fait rapetisser les objets lointains.
//!
//! Le rendu est en `f32` : il ne décide de rien dans le combat (ADR-0001), il montre.

use glam::camera::rh::{proj::directx, view};
use glam::{Mat4, Vec3 as GVec3};
use hadron_fx::{Fx32, Vec3};
use hadron_sim::camera::Camera;

/// Un nombre fx32 du jeu (20.12) en `f32` : `raw / 4096`.
pub fn to_f32(v: Fx32) -> f32 {
    v.raw() as f32 / 4096.0
}

/// Un vecteur du jeu en vecteur `glam`.
pub fn to_glam(v: Vec3) -> GVec3 {
    GVec3::new(to_f32(v.x), to_f32(v.y), to_f32(v.z))
}

/// L'objectif de la caméra du combat, relevé dans sa fiche (`cam + 0x00..0x10`, EXP-017,
/// relevé 12, [camera.md](../../../docs/re/systems/camera.md)).
///
/// Ces cinq nombres ont la forme exacte des arguments de `G3_Perspective` du NitroSDK
/// (sinus et cosinus de la **moitié** de l'angle vertical, format, plans proche et
/// lointain) `[DS][SOURCE NitroSDK]` ; que le jeu les passe bien à cette fonction pour
/// dessiner le combat est vérifié : `CameraToGlb` (`0x02024304`) en tire une projection
/// équivalente à `MTX_PerspectiveW`, 674 projections identiques au jeu (EXP-038, juge
/// `hadron-fx/tests/view_trace.rs`) ; le cadrage utilise la même pente, CONFIRMÉ.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lens {
    pub fov_sin: Fx32,
    pub fov_cos: Fx32,
    pub aspect: Fx32,
    pub near: Fx32,
    pub far: Fx32,
}

/// Les valeurs relevées dans l'arène de test et en vrai combat : ≈ 19,7° de demi-angle,
/// 4/3, 1,0 et 1 100,0.
pub const COMBAT_LENS: Lens = Lens {
    fov_sin: Fx32::from_raw(1380),
    fov_cos: Fx32::from_raw(3857),
    aspect: Fx32::from_raw(5461),
    near: Fx32::ONE,
    far: Fx32::from_int(1100),
};

impl Lens {
    /// L'angle de champ vertical complet, en radians (deux fois le demi-angle).
    pub fn fov_y(&self) -> f32 {
        2.0 * to_f32(self.fov_sin).atan2(to_f32(self.fov_cos))
    }

    /// La matrice de projection. Convention de wgpu : profondeur de 0 à 1 (`directx`), repère
    /// « main droite » (`rh`) comme celui de la DS.
    pub fn projection(&self) -> Mat4 {
        directx::perspective(
            self.fov_y(),
            to_f32(self.aspect),
            to_f32(self.near),
            to_f32(self.far),
        )
    }
}

/// La matrice « monde → écran » vue par la caméra `camera` de la simulation.
///
/// Le « haut » de la caméra est pris vertical (0, 1, 0) (vérifié : EXP-038, `0x0206CA14` fabrique la caméra avec ce haut,
/// 674 caméras identiques au jeu, juge `hadron-fx/tests/view_trace.rs`) : la fiche de la
/// caméra ne garde pas de vecteur « haut », et le cadrage en calcule un perpendiculaire à
/// la visée à partir de (0, 1, 0) (`frame`, `hadron_sim::camera`), ce qui revient au même.
pub fn view_projection(camera: &Camera, lens: &Lens) -> Mat4 {
    let view = view::look_at_mat4(to_glam(camera.eye), to_glam(camera.target), GVec3::Y);
    lens.projection() * view
}

#[cfg(test)]
mod tests {
    use super::*;
    use hadron_fx::Angle;

    #[test]
    fn combat_lens_is_about_39_degrees_wide() {
        let degrees = COMBAT_LENS.fov_y().to_degrees();
        assert!((degrees - 39.4).abs() < 0.1, "{degrees}");
        assert!((to_f32(COMBAT_LENS.aspect) - 4.0 / 3.0).abs() < 0.001);
    }

    /// La cible tombe au milieu de l'écran, et un point devant elle reste dans l'image.
    #[test]
    fn target_lands_in_the_middle() {
        let camera = Camera {
            eye: Vec3::from_raw([0, 100 << 12, 100 << 12]),
            target: Vec3::from_raw([0, 99 << 12, 99 << 12]),
            pitch: Angle::from_raw(0x1C00),
            angle: Angle::ZERO,
            yaw: Angle::ZERO,
            yaw_speed: 0,
            distance: Fx32::ZERO,
            view: Default::default(),
            fade: Fx32::ZERO,
            clock: Fx32::ZERO,
        };
        let m = view_projection(&camera, &COMBAT_LENS);
        let clip = m * glam::Vec4::new(0.0, 0.0, 0.0, 1.0);
        let ndc = clip.truncate() / clip.w;
        // (0, 0, 0) est dans l'axe de la visée (œil − cible = (0, 1, 1)) : au centre.
        assert!(ndc.x.abs() < 1e-4 && ndc.y.abs() < 1e-4, "{ndc}");
        assert!((0.0..1.0).contains(&ndc.z), "profondeur {ndc}");
    }
}
