//! Les textes écrits dans des tuiles de sprites (EXP-041, pas C3b-2) : l'argent et
//! l'expérience du panneau des résultats.
//!
//! Image : un tableau noir fait de plusieurs ardoises posées côte à côte (les sprites). Le jeu
//! efface le tableau, puis écrit chaque lettre de la police dans une case de largeur fixe ;
//! chaque pixel de la lettre tombe sur l'ardoise qui couvre sa place.
//!
//! La règle d'écriture du moteur de texte du jeu `[CRA][code lu ; CONFIRMÉ EXP-041, relevé 8]`
//! (police `msg/nitro_font_latin_L.lz`, 1 bit par pixel, cases de 12 × 12) :
//! - en **mode fixe** (celui de l'argent et de l'expérience, `0x02061E98(0)`), chaque caractère
//!   avance de 6 + 1 (espacement) = **7 pixels** (`0x020625A0`) ; dans sa case, son dessin est
//!   décalé de son décalage gauche, plus `(6 − avance) / 2` si son avance dans la police est
//!   inférieure à 6 (`0x02023564`) ;
//! - la case de la police commence à la ligne **2** du rectangle (constante de `0x02023564`) ;
//! - un pixel allumé prend la valeur `pixel + couleur − 1`, soit **8** (couleur 8, police à
//!   1 bit ; `0x020A1650`) ; les pixels nuls ne sont pas écrits, et tout le rectangle est remis
//!   à 0 avant chaque dessin (`0x020527CC`, `0x0209BABC`) ;
//! - calage : la balise `08 "RA"` cale à droite (x = largeur du rectangle − somme des avances,
//!   espacement du dernier caractère compris, `0x02062E4C`, `0x02061CEC`) ; sans balise, à
//!   gauche.
//!
//! Le texte d'un tour n'atteint la mémoire vidéo qu'au retour d'affichage suivant (copie mise
//! en file, `0x0209AB8C`, vidée après l'attente de l'affichage, `0x02040030`), comme les autres
//! écritures du tour.

use hadron_formats::Font;

/// L'avance fixe d'un caractère (`état + 0x71`), et l'espacement (`état + 0x72`).
const FIXED_ADVANCE: u32 = 6;
const CELL: u32 = FIXED_ADVANCE + 1;
/// L'écart de deux lignes d'un texte (case de la police 12, `TextNewLine(4)`).
const LINE_STEP: u32 = 16;
/// La ligne du rectangle où commence la case de la police.
const TOP: u32 = 2;
/// La couleur des pixels allumés, par défaut (`contexte + 0x24`, réglée par `0x020627A0`).
pub const INK: u8 = 8;
/// La taille d'une unité de tuile des sprites (`DISPCNT` B, frontière 1D de 128 octets).
pub const TILE_UNIT: usize = 128;

/// Un sprite du rectangle : sa place dans le rectangle (x, y, en pixels), sa taille en tuiles,
/// sa première tuile (unités de 128 octets).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slate {
    pub x: u32,
    pub y: u32,
    pub columns: u32,
    pub rows: u32,
    pub tile: usize,
}

/// Le calage d'un texte dans son rectangle : à gauche, à droite (balise `08 "RA"`), au centre
/// (`08 "CT"` : `(largeur − largeur du texte) / 2`, `0x02062E4C`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Right,
    Center,
}

/// L'avance des caractères : fixe (7, mode de l'argent et de l'expérience) ou proportionnelle
/// (gauche + largeur dessinée + 1, le mode par défaut ; l'octet « avance » de la police ne
/// sert pas : `0x020625A0`, `0x02061CEC`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pitch {
    Fixed,
    Proportional,
}

/// Un rectangle de texte rangé dans des sprites de 16 couleurs (tuiles 1D).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Canvas<'a> {
    pub width: u32,
    pub height: u32,
    pub slates: &'a [Slate],
    /// La couleur des pixels allumés (police à 1 bit : `pixel + couleur − 1` = la couleur).
    pub ink: u8,
    /// L'unité des numéros de tuile des sprites, en octets : 128 en bas ([`TILE_UNIT`],
    /// `DISPCNT` B), 32 en haut (`DISPCNT` A, frontière 1D de 32 octets).
    pub unit: usize,
}

impl Canvas<'_> {
    /// L'octet de la mémoire des sprites et le demi-octet (bas : x pair) du pixel `(x, y)`.
    fn place(&self, x: u32, y: u32) -> Option<(usize, bool)> {
        let s = self
            .slates
            .iter()
            .find(|s| x >= s.x && x < s.x + 8 * s.columns && y >= s.y && y < s.y + 8 * s.rows)?;
        let (lx, ly) = (x - s.x, y - s.y);
        let tile = (ly / 8) * s.columns + lx / 8;
        let at =
            s.tile * self.unit + 32 * tile as usize + 4 * (ly % 8) as usize + (lx % 8) as usize / 2;
        Some((at, lx % 2 == 1))
    }

    /// Efface le rectangle (tous ses pixels à 0).
    pub fn clear(&self, vram: &mut [u8]) {
        for s in self.slates {
            let start = s.tile * self.unit;
            let end = start + 32 * (s.columns * s.rows) as usize;
            if let Some(bytes) = vram.get_mut(start..end) {
                bytes.fill(0);
            }
        }
    }

    /// Efface le rectangle et y écrit `text` (une ligne) avec `font`, à l'avance `pitch`, calé
    /// selon `align`.
    pub fn write(&self, vram: &mut [u8], font: &Font, text: &str, pitch: Pitch, align: Align) {
        self.clear(vram);
        self.draw_line(vram, font, text, pitch, align, 0);
    }

    /// Écrit `text` (une ligne) sans effacer, sa case de police commençant à la ligne `y + 2`
    /// du rectangle (une liste de choix écrit ses lignes les unes sous les autres).
    pub fn draw_line(
        &self,
        vram: &mut [u8],
        font: &Font,
        text: &str,
        pitch: Pitch,
        align: Align,
        y: u32,
    ) {
        let advance = |c: char| -> u32 {
            let w = font.width(font.index(c as u16));
            match pitch {
                Pitch::Fixed => CELL,
                Pitch::Proportional => (i32::from(w.left) + i32::from(w.glyph) + 1).max(0) as u32,
            }
        };
        // La largeur du texte : la somme des avances, espacement du dernier compris.
        let width: u32 = text.chars().map(advance).sum();
        let mut pen = match align {
            Align::Left => 0,
            Align::Right => self.width.saturating_sub(width),
            Align::Center => self.width.saturating_sub(width) / 2,
        };
        for c in text.chars() {
            self.paint(vram, font, c, pitch, pen as i32, y, self.ink);
            pen += advance(c);
        }
    }

    /// Écrit `text` sans effacer, la plume posée en (`x`, `y`) du rectangle (`TextSetCursorPos`
    /// puis `TextPrintf` d'un texte sans codes).
    pub fn draw_at(&self, vram: &mut [u8], font: &Font, text: &str, pitch: Pitch, x: i32, y: u32) {
        let mut pen = x;
        for c in text.chars() {
            if c != ' ' {
                self.paint(vram, font, c, pitch, pen, y, self.ink);
            }
            let w = font.width(font.index(c as u16));
            pen += match pitch {
                Pitch::Fixed => CELL as i32,
                Pitch::Proportional => (i32::from(w.left) + i32::from(w.glyph) + 1).max(0),
            };
        }
    }

    /// Peint la lettre `c` dont la case d'avance commence à `pen` (ligne `y`), couleur `ink`.
    #[allow(clippy::too_many_arguments)]
    fn paint(
        &self,
        vram: &mut [u8],
        font: &Font,
        c: char,
        pitch: Pitch,
        pen: i32,
        y: u32,
        ink: u8,
    ) {
        let index = font.index(c as u16);
        let w = font.width(index);
        // Mode fixe : une lettre plus étroite que 6 est décalée de (6 − avance) / 2.
        let centring = match pitch {
            Pitch::Fixed => FIXED_ADVANCE.saturating_sub(u32::from(w.advance)) / 2,
            Pitch::Proportional => 0,
        };
        let x0 = (pen + centring as i32 + i32::from(w.left)).max(0) as u32;
        for gy in 0..u32::from(font.cell_height) {
            for gx in 0..u32::from(font.cell_width) {
                if font.pixel(index, gx, gy) == 0 {
                    continue;
                }
                let (x, y) = (x0 + gx, y + TOP + gy);
                if x >= self.width || y >= self.height {
                    continue;
                }
                if let Some((at, high)) = self.place(x, y)
                    && let Some(byte) = vram.get_mut(at)
                {
                    *byte = if high {
                        (*byte & 0x0F) | (ink << 4)
                    } else {
                        (*byte & 0xF0) | ink
                    };
                }
            }
        }
    }

    /// Efface le rectangle et y écrit une ligne avec les codes du jeu (`TextPrintf`)
    /// `[CRA][code lu ; CONFIRMÉ EXP-065]` ; rend les icônes en ligne, que le jeu ne peint pas
    /// dans le rectangle mais pose chacune dans son propre sprite :
    /// - `08 "RA"`, `08 "CT"` : calage à droite, au centre, de ce qui suit (`TextMeasure`) ; la
    ///   mesure (`TextLineWidth`) saute les codes et les icônes, et compte une espace pour 6 + 1 ;
    /// - `08` chiffre `"-"` : le curseur recule de ce chiffre ; `08` chiffre autre : il avance ;
    /// - `0B nn` : icône n° nn à la place du curseur, qui avance de 16 pour une icône de classe
    ///   (4 à 69), de 12 + 1 sinon (`TextDrawInlineIcon`, `TextAdvanceFixed`) ;
    /// - `0C nn` : couleur des lettres.
    pub fn print(&self, vram: &mut [u8], font: &Font, text: &str, pitch: Pitch) -> Vec<InlineIcon> {
        self.print_typed(vram, font, text, pitch, usize::MAX)
    }

    /// Comme [`Canvas::print`], mais avec des retours à la ligne (`\n` : 16 pixels plus bas,
    /// la case de la police de 12 et `TextNewLine(4)`) et seulement les `glyphs` premiers
    /// caractères (les espaces comptent, pas les codes ni les retours) : l'écriture lettre par
    /// lettre de `TextPrintf` avec un délai négatif, n caractères par tour `[CRA][code lu ;
    /// CONFIRMÉ EXP-067]`.
    pub fn print_typed(
        &self,
        vram: &mut [u8],
        font: &Font,
        text: &str,
        pitch: Pitch,
        glyphs: usize,
    ) -> Vec<InlineIcon> {
        self.clear(vram);
        self.draw_typed(vram, font, text, pitch, glyphs, 0)
    }

    /// Comme [`Canvas::print`], sans effacer, la ligne commençant à `y` dans le rectangle : une
    /// ligne d'une liste de choix écrite avec les codes du jeu (`ListMenuDrawRows`) ; rend ses
    /// icônes en ligne.
    pub fn draw_coded_line(
        &self,
        vram: &mut [u8],
        font: &Font,
        text: &str,
        pitch: Pitch,
        y: u32,
    ) -> Vec<InlineIcon> {
        self.draw_typed(vram, font, text, pitch, usize::MAX, y)
    }

    /// Le cœur de [`Canvas::print_typed`] : écrit sans effacer, depuis la ligne `top`.
    fn draw_typed(
        &self,
        vram: &mut [u8],
        font: &Font,
        text: &str,
        pitch: Pitch,
        glyphs: usize,
        top: u32,
    ) -> Vec<InlineIcon> {
        let chars: Vec<char> = text.chars().collect();
        let advance = |c: char| -> i32 {
            let w = font.width(font.index(c as u16));
            match pitch {
                Pitch::Proportional if c != ' ' => i32::from(w.left) + i32::from(w.glyph) + 1,
                _ => CELL as i32,
            }
        };
        let is_code = |c: char| matches!(c, '\u{8}' | '\u{b}' | '\u{c}');
        // La largeur du reste de la ligne (jusqu'au retour) : ce que centre `08 "CT"`.
        let measure = |rest: &[char]| -> i32 {
            let (mut width, mut k) = (0, 0);
            while k < rest.len() && rest[k] != '\n' {
                if is_code(rest[k]) {
                    k += 3;
                } else {
                    width += advance(rest[k]);
                    k += 1;
                }
            }
            width
        };
        let number = |k: usize| -> u8 {
            let d = |i| {
                chars
                    .get(i)
                    .and_then(|c: &char| c.to_digit(10))
                    .unwrap_or(0) as u8
            };
            d(k) * 10 + d(k + 1)
        };
        let (mut pen, mut ink, mut icons) = (0i32, self.ink, Vec::new());
        let (mut line, mut drawn) = (top, 0usize);
        let mut k = 0;
        while k < chars.len() && drawn < glyphs {
            match chars[k] {
                '\n' => {
                    // `TextPrintf` : un retour avec le curseur encore à sa place de départ (le
                    // début d'une page) ne descend pas `[CRA][code lu ; CONFIRMÉ EXP-071]`.
                    if pen != 0 || line != top {
                        pen = 0;
                        line += LINE_STEP;
                    }
                    k += 1;
                }
                '\u{8}' => {
                    let rest = measure(chars.get(k + 3..).unwrap_or_default());
                    match (chars.get(k + 1), chars.get(k + 2)) {
                        (Some('R'), Some('A')) => pen = self.width as i32 - rest,
                        (Some('C'), Some('T')) => pen = (self.width as i32 - rest) / 2,
                        (Some(d @ '0'..='9'), b) => {
                            let d = *d as i32 - '0' as i32;
                            pen += if b == Some(&'-') { -d } else { d };
                        }
                        _ => {}
                    }
                    k += 3;
                }
                '\u{b}' => {
                    let icon = InlineIcon {
                        number: number(k + 1),
                        x: pen,
                        y: line as i32,
                    };
                    pen += if icon.is_class() { 16 } else { 12 + 1 };
                    icons.push(icon);
                    k += 3;
                }
                '\u{c}' => {
                    ink = number(k + 1);
                    k += 3;
                }
                c => {
                    if c != ' ' {
                        self.paint(vram, font, c, pitch, pen, line, ink);
                    }
                    pen += advance(c);
                    drawn += 1;
                    k += 1;
                }
            }
        }
        icons
    }
}

/// Une icône en ligne posée par [`Canvas::print`] : son n° (code `0B nn`) et la place, dans le
/// rectangle, du coin haut gauche de son sprite de 16 × 16 : `x` le curseur, `y` la ligne (0 sur
/// la première ; une ligne plus bas après un retour : le diamant de « Carat◆ » dans l'annonce).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InlineIcon {
    pub number: u8,
    pub x: i32,
    pub y: i32,
}

impl InlineIcon {
    /// Une icône de classe (4 à 69) : palette des lettres + 2 ; les autres : + 1
    /// (`TextAdvanceFixed`, `+0x14`).
    pub fn is_class(&self) -> bool {
        (4..70).contains(&self.number)
    }
}

/// Un montant en centimes comme le jeu l'écrit (`0x02061538`) `[CRA][code lu]` : « $ » et au
/// moins trois chiffres (`%c%03d`), un point avant les deux derniers : 650 → `$6.50`, 40 →
/// `$0.40` ; si « $ » et les chiffres font au moins 7 caractères (100 000 centimes et plus),
/// **une seule** virgule, 6 caractères avant la fin : 123 456 → `$1,234.56`, 123 456 789 →
/// `$1234,567.89` (jamais relevé : aucun gain de cette taille).
///
/// Dans une langue de la ROM Europe, l'écrit d'Europe (« 638 ¢ ») :
/// [`hadron_sim::adventure::scene::format_money`], qui fait les deux.
pub fn money(cents: u32) -> String {
    hadron_sim::adventure::scene::format_money(cents.min(i32::MAX as u32) as i32)
}

/// Les morceaux d'une boîte de texte de 16 pixels de haut (`TextSlotOpenNext`) : des sprites de
/// 32 × 16 tant qu'ils tiennent, puis 16 × 16, puis 8 × 16, aux tuiles qui se suivent depuis
/// `tile` `[CRA][CONFIRMÉ relevés : la fiche de la carte, le panneau des résultats]`.
pub fn strip(width: u32, tile: usize) -> Vec<Slate> {
    let (mut out, mut x, mut tile) = (Vec::new(), 0, tile * 2);
    while x < width {
        let w = [32, 16, 8]
            .into_iter()
            .find(|&w| x + w <= width)
            .unwrap_or(8);
        out.push(Slate {
            x,
            y: 0,
            columns: w / 8,
            rows: 2,
            tile: tile / 2,
        });
        // En demi-unités de 128 octets : un 8 × 16 n'en prend que 64.
        tile += (w / 8 * 2 * 32 / 64) as usize;
        x += w;
    }
    out
}

/// La première tuile de la boîte qui suit une boîte de `width` × `height` commencée en `tile` :
/// une tuile après sa fin.
pub fn next_box_tile(tile: usize, width: u32, height: u32) -> usize {
    tile + (width.div_ceil(8) * height.div_ceil(8) * 32) as usize / TILE_UNIT + 1
}

/// Les attributs d'OAM (0 à 2) des morceaux `slates` d'une boîte posée en `(x, y)`, palette
/// `palette`, priorité `priority` : 32 × 16 large taille 2, 16 × 16 carré taille 1, 8 × 16 haut
/// taille 0.
pub fn strip_sprites(
    slates: &[Slate],
    (x, y): (i32, i32),
    palette: u16,
    priority: u16,
) -> Vec<[u16; 3]> {
    slates
        .iter()
        .map(|slate| {
            let (shape, size) = match slate.columns {
                4 => (0x4000, 0x8000),
                2 => (0x0000, 0x4000),
                _ => (0x8000, 0x0000),
            };
            [
                shape | ((y + slate.y as i32) as u16 & 0xFF),
                size | ((x + slate.x as i32) as u16 & 0x1FF),
                slate.tile as u16 | priority << 10 | palette << 12,
            ]
        })
        .collect()
}

/// Les `typed` premières lettres de `text` : ce qu'un texte qui s'écrit montre déjà (les retours à
/// la ligne ne comptent pas).
pub(crate) fn typed_part(text: &str, typed: usize) -> String {
    let mut left = typed;
    (text.chars())
        .take_while(|c| {
            let shown = *c == '\n' || left > 0;
            left = left.saturating_sub(usize::from(*c != '\n'));
            shown
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn money_is_written_like_the_game() {
        assert_eq!(money(650), "$6.50");
        assert_eq!(money(40), "$0.40");
        assert_eq!(money(0), "$0.00");
        assert_eq!(money(12345), "$123.45");
        assert_eq!(money(123_456), "$1,234.56");
        assert_eq!(money(12_345_678), "$123,456.78");
        assert_eq!(money(123_456_789), "$1234,567.89");
    }

    /// Le pixel `(x, y)` d'un rectangle de deux ardoises de 8 × 8 côte à côte : la seconde
    /// commence à la tuile 1 (128 octets plus loin).
    #[test]
    fn pixels_fall_on_the_right_slate() {
        let slates = [
            Slate {
                x: 0,
                y: 0,
                columns: 1,
                rows: 1,
                tile: 0,
            },
            Slate {
                x: 8,
                y: 0,
                columns: 1,
                rows: 1,
                tile: 1,
            },
        ];
        let canvas = Canvas {
            width: 16,
            height: 8,
            slates: &slates,
            ink: INK,
            unit: TILE_UNIT,
        };
        assert_eq!(canvas.place(0, 0), Some((0, false)));
        assert_eq!(canvas.place(3, 2), Some((9, true)));
        assert_eq!(canvas.place(8, 0), Some((128, false)));
        assert_eq!(canvas.place(16, 0), None);
    }
}
