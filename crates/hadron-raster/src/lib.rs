//! La puce 3D de la DS côté polygones et pixels, en logiciel (Phase 9, [ADR-0012]) : de la
//! position d'un sommet après la matrice de découpe jusqu'à l'image de 256 × 192.
//!
//! Image : la puce géométrique (imitée dans `hadron_fx::geometry` et `hadron_fx::light`) a
//! placé et éclairé chaque coin de chaque polygone. Ici, on fait le reste du travail de la
//! puce : rejeter les faces vues de dos, couper ce qui dépasse du champ de vision, poser chaque
//! coin à sa place sur l'écran, puis remplir les polygones pixel par pixel.
//!
//! Licence : cette crate suit de près le rendu logiciel de melonDS (Arisotura et l'équipe de
//! melonDS, GPL v3 ou ultérieure), réécrit en Rust ; elle en est dérivée ([ADR-0012], ADR-0018).
//!
//! Puis l'écran entier (`engine2d`, EXP-040) : les deux moteurs 2D posent les fonds, les
//! sprites du HUD et l'image 3D les uns sur les autres, avec fenêtres et mélanges, jusqu'aux
//! pixels des deux écrans.
//!
//! Sans dépendance graphique ni système, comme `hadron-sim` : tout se vérifie par des tests,
//! contre la table des sommets de melonDS et les captures de BizHawk (EXP-038). Les règles
//! sont décrites en nos mots, avec leur source (GBATEK, comportement observé de melonDS, la
//! copie de BizHawk 2.11.1 faisant foi pour nos captures).
//!
//! [ADR-0012]: ../../../docs/decisions/ADR-0012-rasteriseur-logiciel.md

#![forbid(unsafe_code)]

pub mod assembly;
pub mod blend;
pub mod engine2d;
pub mod interp;
pub mod pixel;
pub mod polygon;
pub mod render;
pub mod screen;
pub mod slope;
pub mod texture;

/// Le profileur, pour les macros ci-dessous (option `profile`).
#[cfg(feature = "profile")]
#[doc(hidden)]
pub use tracy_client;

/// Une zone du profileur Tracy, du point d'appel à la fin du bloc. Sans l'option `profile` :
/// rien. Ici, dans la crate la plus basse que tout le dessin partage.
#[cfg(feature = "profile")]
#[macro_export]
macro_rules! zone {
    ($name:literal) => {
        let _zone = $crate::tracy_client::span!($name);
    };
}

/// Sans l'option `profile` : une zone qui ne coûte rien.
#[cfg(not(feature = "profile"))]
#[macro_export]
macro_rules! zone {
    ($name:literal) => {};
}

/// La fin d'une image affichée, pour que Tracy découpe sa ligne de temps image par image.
#[cfg(feature = "profile")]
#[macro_export]
macro_rules! frame {
    () => {
        $crate::tracy_client::frame_mark()
    };
}

/// Sans l'option `profile` : rien.
#[cfg(not(feature = "profile"))]
#[macro_export]
macro_rules! frame {
    () => {};
}
