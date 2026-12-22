//! Assemblage d'un modèle : exécuter son programme pour savoir **où** dessiner chaque morceau.
//!
//! Image : on habille une marionnette. On part du bassin, on descend la jambe en ajoutant
//! le déplacement de chaque articulation ; pour la seconde jambe, on revient au bassin noté
//! dans une case. Chaque « dessine » reçoit la position du moment.
//!
//! En vrai : chaque os donne une transformation (déplacer, tourner, étirer) ; les enchaîner
//! revient à multiplier leurs matrices. On calcule en `f64` : c'est une **lecture** du modèle
//! pour l'afficher, pas une reproduction des calculs en virgule fixe de la DS (Phase 4+).
//!
//! Description et preuves : `docs/re/formats/nsbmd.md`, section « Assemblage ».

use super::model::{Bone, Model, RenderCommand};
use crate::{FormatError, fx_to_f32};

/// Une transformation affine : `p ↦ m × p + t` (rotation et échelle `m`, puis déplacement).
/// Convention habituelle (colonnes), celle de glTF.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Affine {
    /// `m[ligne][colonne]`.
    pub m: [[f64; 3]; 3],
    pub t: [f64; 3],
}

impl Affine {
    /// La transformation qui ne change rien.
    pub const IDENTITY: Affine = Affine {
        m: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        t: [0.0; 3],
    };

    /// Une mise à l'échelle par `s` sur les trois axes.
    pub fn uniform_scale(s: f64) -> Affine {
        Affine {
            m: [[s, 0.0, 0.0], [0.0, s, 0.0], [0.0, 0.0, s]],
            t: [0.0; 3],
        }
    }

    /// La transformation d'un os : d'abord l'échelle, puis la rotation, puis le déplacement
    /// (`T × R × S`, l'ordre de glTF ; confirmé par la comparaison des sommets avec apicula).
    pub fn from_bone(bone: &Bone) -> Affine {
        let fx = |v: i32| f64::from(fx_to_f32(v));
        let t = bone.translation.map_or([0.0; 3], |v| v.map(fx));
        let s = bone.scale.map_or([1.0; 3], |v| v.map(fx));
        let r = bone
            .rotation
            .as_ref()
            .and_then(|r| r.to_matrix())
            .map_or(Affine::IDENTITY.m, |m| m.map(|row| row.map(f64::from)));
        Affine::from_parts(t, r, s)
    }

    /// La transformation « échelle `s`, puis rotation `r`, puis déplacement `t` » (`T × R × S`).
    pub fn from_parts(t: [f64; 3], r: [[f64; 3]; 3], s: [f64; 3]) -> Affine {
        // R × S : la colonne `c` de R est multipliée par l'échelle `s[c]`.
        let m = std::array::from_fn(|row| std::array::from_fn(|col| r[row][col] * s[col]));
        Affine { m, t }
    }

    /// L'inverse : la transformation qui défait celle-ci (`None` si elle écrase un axe,
    /// par exemple une échelle nulle).
    pub fn inverse(&self) -> Option<Affine> {
        let a = &self.m;
        // Inverse d'une matrice 3×3 par les cofacteurs (la « comatrice »), divisés par le
        // déterminant.
        let det = a[0][0] * (a[1][1] * a[2][2] - a[1][2] * a[2][1])
            - a[0][1] * (a[1][0] * a[2][2] - a[1][2] * a[2][0])
            + a[0][2] * (a[1][0] * a[2][1] - a[1][1] * a[2][0]);
        if det.abs() < 1e-12 {
            return None;
        }
        let c = |r1: usize, c1: usize, r2: usize, c2: usize| {
            a[r1][c1] * a[r2][c2] - a[r1][c2] * a[r2][c1]
        };
        let m = [
            [
                c(1, 1, 2, 2) / det,
                -c(0, 1, 2, 2) / det,
                c(0, 1, 1, 2) / det,
            ],
            [
                -c(1, 0, 2, 2) / det,
                c(0, 0, 2, 2) / det,
                -c(0, 0, 1, 2) / det,
            ],
            [
                c(1, 0, 2, 1) / det,
                -c(0, 0, 2, 1) / det,
                c(0, 0, 1, 1) / det,
            ],
        ];
        let inverse_linear = Affine { m, t: [0.0; 3] };
        let t = inverse_linear.apply(self.t).map(|v| -v);
        Some(Affine { m, t })
    }

    /// Le produit `self × other` : « appliquer `other`, puis `self` ».
    ///
    /// Pour un os : `parent.mul(&enfant)` = la place de l'enfant dans le repère du parent.
    pub fn mul(&self, other: &Affine) -> Affine {
        let a = &self.m;
        let b = &other.m;
        let m = std::array::from_fn(|i| {
            std::array::from_fn(|j| (0..3).map(|k| a[i][k] * b[k][j]).sum())
        });
        Affine {
            m,
            t: self.apply(other.t),
        }
    }

    /// Applique la transformation à un point.
    pub fn apply(&self, p: [f64; 3]) -> [f64; 3] {
        std::array::from_fn(|i| (0..3).map(|k| self.m[i][k] * p[k]).sum::<f64>() + self.t[i])
    }
}

/// Un « dessine » du programme : quel morceau, avec quel matériau, placé où.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DrawCall {
    pub piece: usize,
    /// Le dernier matériau choisi avant ce dessin (`None` si aucun).
    pub material: Option<usize>,
    pub matrix: Affine,
}

impl Model {
    /// Exécute le programme d'assemblage et rend ses dessins, dans l'ordre
    /// [DS][COMMUNAUTÉ apicula pour le sens des instructions].
    ///
    /// - une matrice **courante**, au départ l'identité ;
    /// - une **pile** de 32 cases où la ranger et la reprendre (`store`, `load`) ;
    /// - « os » : (reprendre une case,) multiplier la courante par la transformation de
    ///   l'os, (ranger le résultat) ;
    /// - « agrandit » / « réduit » : multiplier par les facteurs de l'en-tête.
    ///
    /// La visibilité et les instructions `0x07`, `0x08` ne changent pas la place des
    /// morceaux : elles sont ignorées ici.
    pub fn draw_calls(&self) -> Vec<DrawCall> {
        self.draw_calls_with(|_, bone| Affine::from_bone(bone))
    }

    /// Comme `draw_calls`, mais c'est `transform(numéro, os)` qui donne la transformation
    /// de chaque os.
    ///
    /// Sert à remplacer la pose du fichier par une autre : une image d'animation (étape 3),
    /// ou une référence extérieure dans les tests.
    pub fn draw_calls_with(&self, transform: impl Fn(usize, &Bone) -> Affine) -> Vec<DrawCall> {
        let mut current = Affine::IDENTITY;
        let mut stack = [Affine::IDENTITY; 32];
        let mut material = None;
        let mut draws = Vec::new();
        // Une case hors de la pile (jamais vu dans CRA) est ramenée dans la pile.
        let slot = |s: u8| usize::from(s) % 32;

        for command in &self.render_commands {
            match *command {
                RenderCommand::LoadMatrix { slot: s } => current = stack[slot(s)],
                RenderCommand::Bone {
                    bone, load, store, ..
                } => {
                    if let Some(s) = load {
                        current = stack[slot(s)];
                    }
                    if let Some(b) = self.bones.get(usize::from(bone)) {
                        current = current.mul(&transform(usize::from(bone), b));
                    }
                    if let Some(s) = store {
                        stack[slot(s)] = current;
                    }
                }
                RenderCommand::BindMaterial { material: m, .. } => material = Some(usize::from(m)),
                RenderCommand::DrawPiece { piece } => draws.push(DrawCall {
                    piece: usize::from(piece),
                    material,
                    matrix: current,
                }),
                RenderCommand::ScaleUp => {
                    current =
                        current.mul(&Affine::uniform_scale(f64::from(fx_to_f32(self.up_scale))));
                }
                RenderCommand::ScaleDown => {
                    current = current.mul(&Affine::uniform_scale(f64::from(fx_to_f32(
                        self.down_scale,
                    ))));
                }
                RenderCommand::End => break,
                RenderCommand::Visibility { .. }
                // Les panneaux dépendent de la caméra : cette lecture pour l'affichage les
                // ignore (le dessin fidèle les joue : `hadron_fx::billboard`).
                | RenderCommand::Billboard { .. }
                | RenderCommand::BillboardY { .. } => {}
            }
        }
        draws
    }
}

/// Le squelette d'un modèle, déduit de son programme d'assemblage : le parent de chaque os,
/// et l'os (plus un facteur d'agrandissement) de chaque dessin.
///
/// Image : glTF et les logiciels 3D veulent un arbre fixe (« le genou est l'enfant de la
/// cuisse »), alors que le jeu exécute un programme avec une pile. On rejoue le programme en
/// notant, au lieu d'une matrice, **à quel os** elle appartient : la pile contient alors des
/// noms d'os, et chaque « applique l'os B » révèle le parent de B.
#[derive(Debug, Clone, PartialEq)]
pub struct Skeleton {
    /// Parent de chaque os (`None` : racine, ou os jamais employé par le programme).
    pub parents: Vec<Option<usize>>,
    /// Pour chaque dessin (dans l'ordre de `draw_calls`) : l'os dont il suit la matrice
    /// (`None` : aucun, l'identité) et le facteur d'agrandissement appliqué après lui.
    pub draws: Vec<(Option<usize>, f64)>,
}

impl Skeleton {
    /// La place de chaque os dans le monde, à partir de leurs transformations propres
    /// (`locals[i]` pour l'os `i`) : parent × enfant, en remontant jusqu'à la racine.
    pub fn world_matrices(&self, locals: &[Affine]) -> Vec<Affine> {
        let mut world: Vec<Option<Affine>> = vec![None; locals.len()];
        for bone in 0..locals.len() {
            self.compute(bone, locals, &mut world);
        }
        world
            .into_iter()
            .map(|w| w.unwrap_or(Affine::IDENTITY))
            .collect()
    }

    /// Calcule (et retient) la place de `bone` dans le monde ; ses parents d'abord.
    fn compute(&self, bone: usize, locals: &[Affine], world: &mut [Option<Affine>]) -> Affine {
        if let Some(w) = world[bone] {
            return w;
        }
        let parent = match self.parents[bone] {
            Some(p) if p != bone => self.compute(p, locals, world),
            _ => Affine::IDENTITY,
        };
        let w = parent.mul(&locals[bone]);
        world[bone] = Some(w);
        w
    }

    /// La matrice de chaque dessin, recalculée à partir du squelette (doit égaler celle de
    /// `draw_calls_with` pour la même pose : vérifié par les tests).
    pub fn draw_matrices(&self, locals: &[Affine]) -> Vec<Affine> {
        let world = self.world_matrices(locals);
        self.draws
            .iter()
            .map(|&(bone, scale)| {
                let base = bone.map_or(Affine::IDENTITY, |b| world[b]);
                base.mul(&Affine::uniform_scale(scale))
            })
            .collect()
    }
}

impl Model {
    /// Déduit le squelette du programme (voir `Skeleton`).
    ///
    /// Refuse deux cas que l'arbre ne sait pas représenter : un os appliqué deux fois avec
    /// des parents différents, et un os appliqué après un agrandissement (`ScaleUp`) non
    /// défait.
    pub fn skeleton(&self) -> Result<Skeleton, FormatError> {
        // La matrice courante, décrite par (os propriétaire, agrandissement en attente).
        let mut current: (Option<usize>, f64) = (None, 1.0);
        let mut stack = [(None, 1.0); 32];
        let mut parents: Vec<Option<Option<usize>>> = vec![None; self.bones.len()];
        let mut draws = Vec::new();
        let slot = |s: u8| usize::from(s) % 32;
        let fx = |v: i32| f64::from(fx_to_f32(v));

        for command in &self.render_commands {
            match *command {
                RenderCommand::LoadMatrix { slot: s } => current = stack[slot(s)],
                RenderCommand::Bone {
                    bone, load, store, ..
                } => {
                    if let Some(s) = load {
                        current = stack[slot(s)];
                    }
                    if (current.1 - 1.0).abs() > 1e-12 {
                        return Err(FormatError::UnsupportedSkeleton(
                            "os après un agrandissement",
                        ));
                    }
                    let bone = usize::from(bone);
                    match parents.get(bone) {
                        Some(None) => parents[bone] = Some(current.0),
                        Some(Some(p)) if *p == current.0 => {}
                        Some(Some(_)) => {
                            return Err(FormatError::UnsupportedSkeleton("os à deux parents"));
                        }
                        None => return Err(FormatError::OutOfBounds("numéro d'os")),
                    }
                    current = (Some(bone), 1.0);
                    if let Some(s) = store {
                        stack[slot(s)] = current;
                    }
                }
                RenderCommand::ScaleUp => current.1 *= fx(self.up_scale),
                RenderCommand::ScaleDown => current.1 *= fx(self.down_scale),
                RenderCommand::DrawPiece { .. } => draws.push(current),
                RenderCommand::End => break,
                _ => {}
            }
        }
        Ok(Skeleton {
            parents: parents.into_iter().map(Option::flatten).collect(),
            draws,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chaining_translations_adds_them() {
        let a = Affine {
            t: [1.0, 2.0, 3.0],
            ..Affine::IDENTITY
        };
        let b = Affine {
            t: [10.0, 0.0, 0.0],
            ..Affine::IDENTITY
        };
        assert_eq!(a.mul(&b).apply([0.0; 3]), [11.0, 2.0, 3.0]);
    }

    #[test]
    fn child_translation_is_rotated_by_parent() {
        // Parent : quart de tour autour de Y (x → -z). Enfant : 1 vers +x.
        let parent = Affine {
            m: [[0.0, 0.0, 1.0], [0.0, 1.0, 0.0], [-1.0, 0.0, 0.0]],
            t: [0.0; 3],
        };
        let child = Affine {
            t: [1.0, 0.0, 0.0],
            ..Affine::IDENTITY
        };
        // Dans le monde, l'enfant est donc à 1 vers -z.
        assert_eq!(parent.mul(&child).apply([0.0; 3]), [0.0, 0.0, -1.0]);
    }
}
