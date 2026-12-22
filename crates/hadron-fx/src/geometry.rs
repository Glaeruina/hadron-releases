//! La puce géométrique de la DS, côté matrices : ce qu'elle calcule quand on lui envoie
//! `MTX_MULT_4x3`, `MTX_TRANS`, `MTX_STORE`… `[DS]`
//!
//! Image : une calculatrice spécialisée, à côté du processeur. Elle garde une **matrice
//! courante** (où l'on en est dans le squelette), et un **casier** de 31 cases où ranger et
//! reprendre des matrices. Chaque commande « multiplie la courante par une nouvelle
//! matrice », ou range, ou reprend.
//!
//! Règles (GBATEK, « DS 3D Matrix Load/Multiply », et le code de melonDS, `GPU3D.cpp`, relu le
//! 2026-11-16 : nos relevés viennent de melonDS, c'est donc lui qui fait foi) :
//! - une matrice 4 × 4 en `fx32`, rangée **ligne par ligne**, convention « position ×
//!   matrice » : la ligne 3 (`m[12..16]`) est la translation ;
//! - une multiplication remplace la courante C par **M × C** (M, la nouvelle, à gauche) ;
//! - chaque case est une somme de produits sur **64 bits**, décalée de 12 bits : **tronquée**
//!   (vers −∞) ;
//! - mode 0 : la projection ; mode 1 : la position ; mode 2 : position **et** vecteurs (sauf
//!   `MTX_SCALE`, qui ne touche que la position) ; mode 3 : la texture ;
//! - la matrice de découpe vaut **position × projection**.
//!
//! Les erreurs de pile (débordement) ne sont pas imitées : jamais vues.

/// Une matrice 4 × 4 de la puce, en `fx32` (1,0 = 4 096), ligne par ligne.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Matrix44(pub [i32; 16]);

/// `(Σ aᵢ·bᵢ) >> 12` sur 64 bits : une case d'un produit de matrices.
fn dot(products: &[(i32, i32)]) -> i32 {
    let sum: i64 = products
        .iter()
        .map(|&(a, b)| i64::from(a) * i64::from(b))
        .sum();
    (sum >> 12) as i32
}

impl Matrix44 {
    pub const IDENTITY: Matrix44 = Matrix44([
        4096, 0, 0, 0, //
        0, 4096, 0, 0, //
        0, 0, 4096, 0, //
        0, 0, 0, 4096,
    ]);

    /// Le sommet `v` (x, y, z en 4.12, w = 1,0) transformé par cette matrice, comme la puce
    /// transforme un sommet par la matrice de découpe (`SubmitVertex`) : chaque composante est
    /// une somme sur 64 bits de quatre produits, décalée de 12 bits (vers −∞) et gardée sur
    /// 32 bits `[DS][SOURCE melonDS]` ; vérifié contre la table des sommets (EXP-038).
    pub fn transform(&self, v: [i32; 3]) -> [i32; 4] {
        let m = &self.0;
        let p = [i64::from(v[0]), i64::from(v[1]), i64::from(v[2]), 0x1000];
        std::array::from_fn(|j| {
            let sum = p[0] * i64::from(m[j])
                + p[1] * i64::from(m[4 + j])
                + p[2] * i64::from(m[8 + j])
                + p[3] * i64::from(m[12 + j]);
            (sum >> 12) as i32
        })
    }

    /// `self = s × self`, avec `s` complète (`MTX_MULT_4x4`, `MatrixMult4x4`).
    pub fn mult_4x4(&mut self, s: &[i32; 16]) {
        let t = self.0;
        // Case (ligne i, colonne j) = ligne i de s · colonne j de l'ancienne matrice.
        self.0 = std::array::from_fn(|k| {
            let (i, j) = (k / 4, k % 4);
            dot(&[
                (s[4 * i], t[j]),
                (s[4 * i + 1], t[4 + j]),
                (s[4 * i + 2], t[8 + j]),
                (s[4 * i + 3], t[12 + j]),
            ])
        });
    }

    /// `self = s × self`, `s` donnée en 4 × 3 : sa 4ᵉ colonne vaut (0, 0, 0, 1)
    /// (`MTX_MULT_4x3`, `MatrixMult4x3`) : rotation (lignes 0 à 2) et translation (ligne 3).
    pub fn mult_4x3(&mut self, s: &[i32; 12]) {
        let t = self.0;
        self.0 = std::array::from_fn(|k| {
            let (i, j) = (k / 4, k % 4);
            let mut p = vec![
                (s[3 * i], t[j]),
                (s[3 * i + 1], t[4 + j]),
                (s[3 * i + 2], t[8 + j]),
            ];
            // La ligne 3 de s est (x, y, z, 1) : la translation ajoute l'ancienne ligne 3.
            if i == 3 {
                p.push((0x1000, t[12 + j]));
            }
            dot(&p)
        });
    }

    /// `self = s × self` sur le bloc 3 × 3 seulement : la translation (ligne 3) ne bouge pas
    /// (`MTX_MULT_3x3`, `MatrixMult3x3`).
    pub fn mult_3x3(&mut self, s: &[i32; 9]) {
        let t = self.0;
        for i in 0..3 {
            for j in 0..4 {
                self.0[4 * i + j] = dot(&[
                    (s[3 * i], t[j]),
                    (s[3 * i + 1], t[4 + j]),
                    (s[3 * i + 2], t[8 + j]),
                ]);
            }
        }
    }

    /// Ligne 0 × sx, ligne 1 × sy, ligne 2 × sz (`MTX_SCALE`, `MatrixScale`).
    pub fn scale(&mut self, s: [i32; 3]) {
        for (i, &f) in s.iter().enumerate() {
            for j in 0..4 {
                self.0[4 * i + j] = dot(&[(f, self.0[4 * i + j])]);
            }
        }
    }

    /// Ligne 3 += x·ligne 0 + y·ligne 1 + z·ligne 2 (`MTX_TRANS`, `MatrixTranslate`) : la
    /// somme des trois produits est décalée **avant** d'être ajoutée.
    pub fn translate(&mut self, s: [i32; 3]) {
        for j in 0..4 {
            let m = self.0;
            self.0[12 + j] =
                m[12 + j].wrapping_add(dot(&[(s[0], m[j]), (s[1], m[4 + j]), (s[2], m[8 + j])]));
        }
    }

    /// La matrice 4 × 3 (colonne 3 ôtée), telle que le jeu la relit (`MTX_Copy44To43`) :
    /// lignes 0 à 2 = la rotation, ligne 3 = la translation.
    pub fn to_4x3(&self) -> [i32; 12] {
        std::array::from_fn(|k| self.0[4 * (k / 3) + k % 3])
    }

    /// La 4 × 4 d'une 4 × 3 (4ᵉ colonne (0, 0, 0, 1)) : `MTX_LOAD_4x3`.
    pub fn from_4x3(s: &[i32; 12]) -> Matrix44 {
        Matrix44(std::array::from_fn(|k| {
            let (i, j) = (k / 4, k % 4);
            match j {
                3 if i == 3 => 0x1000,
                3 => 0,
                _ => s[3 * i + j],
            }
        }))
    }
}

/// Le mode de la puce (`MTX_MODE`) : quelles matrices les commandes changent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MatrixMode {
    Projection,
    Position,
    PositionVector,
    Texture,
}

impl MatrixMode {
    /// Le mode d'après le paramètre de `MTX_MODE` (2 bits).
    pub fn from_raw(raw: u32) -> MatrixMode {
        match raw & 3 {
            0 => MatrixMode::Projection,
            1 => MatrixMode::Position,
            2 => MatrixMode::PositionVector,
            _ => MatrixMode::Texture,
        }
    }
}

/// La puce : ses matrices courantes et ses piles.
#[derive(Clone, Debug)]
pub struct GeometryEngine {
    pub mode: MatrixMode,
    pub projection: Matrix44,
    pub position: Matrix44,
    pub vector: Matrix44,
    pub texture: Matrix44,
    /// Le casier de la position et celui des vecteurs : 31 cases utiles (0 à 30).
    pub position_stack: [Matrix44; 32],
    pub vector_stack: [Matrix44; 32],
    /// Pointeur de pile de la position (`MTX_PUSH`, `MTX_POP`).
    pub stack_pointer: i32,
    /// La pile de la projection : une seule case.
    pub projection_stack: Matrix44,
    pub projection_pointer: i32,
}

impl Default for GeometryEngine {
    fn default() -> Self {
        GeometryEngine {
            mode: MatrixMode::Projection,
            projection: Matrix44::IDENTITY,
            position: Matrix44::IDENTITY,
            vector: Matrix44::IDENTITY,
            texture: Matrix44::IDENTITY,
            position_stack: [Matrix44::IDENTITY; 32],
            vector_stack: [Matrix44::IDENTITY; 32],
            stack_pointer: 0,
            projection_stack: Matrix44::IDENTITY,
            projection_pointer: 0,
        }
    }
}

impl GeometryEngine {
    /// Applique `f` aux matrices que le mode courant désigne ; `vectors` : la commande
    /// touche aussi les vecteurs en mode 2 (toutes, sauf `MTX_SCALE`).
    fn apply(&mut self, vectors: bool, f: impl Fn(&mut Matrix44)) {
        match self.mode {
            MatrixMode::Projection => f(&mut self.projection),
            MatrixMode::Texture => f(&mut self.texture),
            MatrixMode::Position => f(&mut self.position),
            MatrixMode::PositionVector => {
                f(&mut self.position);
                if vectors {
                    f(&mut self.vector);
                }
            }
        }
    }

    /// `MTX_MODE` (commande `0x10`).
    pub fn set_mode(&mut self, raw: u32) {
        self.mode = MatrixMode::from_raw(raw);
    }

    /// `MTX_PUSH` (`0x11`) : range la courante en haut de la pile.
    pub fn push(&mut self) {
        if self.mode == MatrixMode::Projection {
            self.projection_stack = self.projection;
            self.projection_pointer += 1;
        } else {
            let i = (self.stack_pointer & 0x1F) as usize;
            self.position_stack[i] = self.position;
            self.vector_stack[i] = self.vector;
            self.stack_pointer += 1;
        }
    }

    /// `MTX_POP` (`0x12`) : remonte de `n` cases (6 bits signés) et reprend la matrice.
    pub fn pop(&mut self, raw: u32) {
        if self.mode == MatrixMode::Projection {
            self.projection_pointer -= 1;
            self.projection = self.projection_stack;
        } else {
            // Paramètre sur 6 bits signés : on l'étend à 32 bits.
            let n = ((raw as i32) << 26) >> 26;
            self.stack_pointer -= n;
            let i = (self.stack_pointer & 0x1F) as usize;
            self.position = self.position_stack[i];
            self.vector = self.vector_stack[i];
        }
    }

    /// `MTX_STORE` (`0x13`) : range la courante dans la case `raw & 0x1F`.
    pub fn store(&mut self, raw: u32) {
        if self.mode == MatrixMode::Projection {
            self.projection_stack = self.projection;
        } else {
            let i = (raw & 0x1F) as usize;
            self.position_stack[i] = self.position;
            self.vector_stack[i] = self.vector;
        }
    }

    /// `MTX_RESTORE` (`0x14`) : reprend la case `raw & 0x1F`.
    pub fn restore(&mut self, raw: u32) {
        if self.mode == MatrixMode::Projection {
            self.projection = self.projection_stack;
        } else {
            let i = (raw & 0x1F) as usize;
            self.position = self.position_stack[i];
            self.vector = self.vector_stack[i];
        }
    }

    /// `MTX_IDENTITY` (`0x15`).
    pub fn identity(&mut self) {
        self.apply(true, |m| *m = Matrix44::IDENTITY);
    }

    /// `MTX_LOAD_4x4` (`0x16`).
    pub fn load_4x4(&mut self, s: &[i32; 16]) {
        self.apply(true, |m| *m = Matrix44(*s));
    }

    /// `MTX_LOAD_4x3` (`0x17`).
    pub fn load_4x3(&mut self, s: &[i32; 12]) {
        self.apply(true, |m| *m = Matrix44::from_4x3(s));
    }

    /// `MTX_MULT_4x4` (`0x18`).
    pub fn mult_4x4(&mut self, s: &[i32; 16]) {
        self.apply(true, |m| m.mult_4x4(s));
    }

    /// `MTX_MULT_4x3` (`0x19`).
    pub fn mult_4x3(&mut self, s: &[i32; 12]) {
        self.apply(true, |m| m.mult_4x3(s));
    }

    /// `MTX_MULT_3x3` (`0x1A`).
    pub fn mult_3x3(&mut self, s: &[i32; 9]) {
        self.apply(true, |m| m.mult_3x3(s));
    }

    /// `MTX_SCALE` (`0x1B`) : jamais sur les vecteurs (la longueur des lumières reste juste).
    pub fn scale(&mut self, s: [i32; 3]) {
        self.apply(false, |m| m.scale(s));
    }

    /// `MTX_TRANS` (`0x1C`).
    pub fn translate(&mut self, s: [i32; 3]) {
        self.apply(true, |m| m.translate(s));
    }

    /// La matrice de découpe, position × projection (ce que le jeu relit en
    /// `CLIPMTX_RESULT`, `0x04000640`).
    pub fn clip(&self) -> Matrix44 {
        let mut clip = self.projection;
        clip.mult_4x4(&self.position.0);
        clip
    }
}

/// Une commande de matrice envoyée à la puce, avec ses paramètres. Sous cette forme, une
/// « recette » (suite de commandes) se compare commande par commande avec un relevé.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    /// `MTX_MODE` (`0x10`), paramètre brut.
    Mode(u32),
    /// `MTX_STORE` (`0x13`).
    Store(u32),
    /// `MTX_RESTORE` (`0x14`).
    Restore(u32),
    /// `MTX_IDENTITY` (`0x15`).
    Identity,
    /// `MTX_MULT_4x3` (`0x19`) : rotation (lignes 0 à 2) puis translation.
    Mult43([i32; 12]),
    /// `MTX_MULT_3x3` (`0x1A`).
    Mult33([i32; 9]),
    /// `MTX_SCALE` (`0x1B`).
    Scale([i32; 3]),
    /// `MTX_TRANS` (`0x1C`).
    Translate([i32; 3]),
}

impl GeometryEngine {
    /// Exécute une commande de matrice.
    pub fn execute(&mut self, command: &Command) {
        match *command {
            Command::Mode(raw) => self.set_mode(raw),
            Command::Store(raw) => self.store(raw),
            Command::Restore(raw) => self.restore(raw),
            Command::Identity => self.identity(),
            Command::Mult43(s) => self.mult_4x3(&s),
            Command::Mult33(s) => self.mult_3x3(&s),
            Command::Scale(s) => self.scale(s),
            Command::Translate(s) => self.translate(s),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Une translation pure, multipliée par une autre, s'additionne.
    #[test]
    fn translations_add_up() {
        let mut m = Matrix44::IDENTITY;
        m.translate([4096, 0, 0]);
        m.mult_4x3(&[4096, 0, 0, 0, 4096, 0, 0, 0, 4096, 0, 8192, 0]);
        assert_eq!(&m.0[12..15], &[4096, 8192, 0]);
    }

    /// Les produits sont tronqués : 1,5 × (1/4096) = 1,5 trait → 1 trait ; −1,5 → −2.
    #[test]
    fn products_are_truncated() {
        let mut m = Matrix44::IDENTITY;
        m.0[0] = 1;
        m.scale([6144, 4096, 4096]);
        assert_eq!(m.0[0], 1);
        m.0[0] = -1;
        m.scale([6144, 4096, 4096]);
        assert_eq!(m.0[0], -2);
    }

    /// Avec une projection à l'identité, la découpe redonne la position, exactement.
    #[test]
    fn clip_with_identity_projection_is_position() {
        let mut ge = GeometryEngine::default();
        ge.set_mode(2);
        ge.mult_4x3(&[
            3859, -955, 982, 938, -301, -3975, 997, 3971, -66, -257315, 26888, 21709,
        ]);
        assert_eq!(ge.clip(), ge.position);
    }

    /// Ranger, changer, reprendre.
    #[test]
    fn store_and_restore() {
        let mut ge = GeometryEngine::default();
        ge.set_mode(2);
        ge.translate([0, 4096, 0]);
        ge.store(25);
        ge.identity();
        ge.restore(25);
        assert_eq!(ge.position.0[13], 4096);
    }
}
