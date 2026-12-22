//! Le texte en lettres-sprites (EXP-068, partie d1b) : le mode 0 du système de texte du jeu,
//! « une cellule d'OBJ par lettre » (`TextSetBitmapMode`), celui de la ligne du bas de
//! l'écran-titre.
//!
//! Image : des lettres en plastique aimantées sur un tableau. Chaque lettre a sa propre petite
//! plaque (un sprite de 16 × 16) ; on la pose là où se trouve le crayon, puis le crayon avance
//! de la largeur de la lettre. Une espace ne reçoit pas de plaque : le crayon avance seulement.
//!
//! La règle `[CRA][code lu ; CONFIRMÉ EXP-068]` (`TextPrintf`, `TextDrawCharToLayerSlot`,
//! `TextAdvanceFixed`, `TextLayerBuildOam`) :
//! - la lettre n° n est peinte dans une toile de 2 × 2 tuiles (16 couleurs), à son décalage
//!   gauche et à la ligne 2, puis copiée dans la tuile `première + n` (unités de 128 octets) ;
//! - son sprite (16 × 16, carré) se pose au crayon : `x` = le crayon, `y` = la ligne ; palette
//!   et priorité du texte ; il occupe la case d'OAM `première + n` ;
//! - le crayon avance de « décalage gauche + largeur dessinée + 1 » ; une espace, de 6 + 1 ;
//! - `08 "CT"` centre la ligne dans sa boîte : `(largeur − somme des avances) / 2`.

use hadron_formats::Font;

use crate::hud2d::Oam;
use crate::text::{Align, Canvas, Pitch, Slate, TILE_UNIT};

/// L'avance d'une espace (6 + 1).
const SPACE_ADVANCE: i32 = 7;

/// Une ligne de lettres-sprites : où et comment l'écrire.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LetterLine {
    /// La boîte du texte (`TextSetBox`) : x, y, largeur.
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub align: Align,
    /// L'encre des lettres (`TextSetColor`).
    pub ink: u8,
    /// La tuile de la lettre 0 (unités de 128 octets) et sa case d'OAM.
    pub first_tile: usize,
    pub first_oam: usize,
    /// La palette et la priorité des sprites.
    pub palette: u16,
    pub priority: u16,
}

impl LetterLine {
    /// Peint les lettres de `text` dans `obj` (la mémoire des sprites) et pose leurs sprites
    /// dans `oam` ; rend le nombre de lettres posées.
    pub fn write(&self, obj: &mut [u8], oam: &mut Oam, font: &Font, text: &str) -> usize {
        let advance = |c: char| -> i32 {
            if c == ' ' {
                return SPACE_ADVANCE;
            }
            let w = font.width(font.index(c as u16));
            i32::from(w.left) + i32::from(w.glyph) + 1
        };
        let width: i32 = text.chars().map(advance).sum();
        let mut pen = self.x
            + match self.align {
                Align::Left => 0,
                Align::Right => (self.width - width).max(0),
                Align::Center => (self.width - width).max(0) / 2,
            };
        let mut count = 0;
        for c in text.chars() {
            if c != ' ' {
                let tile = self.first_tile + count;
                let slates = [Slate {
                    x: 0,
                    y: 0,
                    columns: 2,
                    rows: 2,
                    tile,
                }];
                let canvas = Canvas {
                    width: 16,
                    height: 16,
                    slates: &slates,
                    ink: self.ink,
                    unit: TILE_UNIT,
                };
                // La toile effacée, la lettre peinte à son décalage gauche (crayon à 0).
                canvas.write(obj, font, &c.to_string(), Pitch::Proportional, Align::Left);
                // Attribut 0 : la ligne, carré, 16 couleurs ; 1 : le crayon, taille 1 (16 × 16) ;
                // 2 : la tuile, la priorité, la palette.
                oam.entries[self.first_oam + count] = [
                    (self.y & 0xFF) as u16,
                    (pen & 0x1FF) as u16 | 0x4000,
                    tile as u16 | self.priority << 10 | self.palette << 12,
                    oam.entries[self.first_oam + count][3],
                ];
                count += 1;
            }
            pen += advance(c);
        }
        count
    }
}
