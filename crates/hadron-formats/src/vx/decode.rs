//! Le décodeur VX : l'anneau des images, la boucle des macroblocs et tous les types de blocs
//! [CRA][code lu : ITCM `0x01FF8640` à `0x01FFE020`, `docs/re/formats/vx.md`].
//!
//! Image : un peintre qui garde ses quatre dernières toiles. Pour chaque carré de la nouvelle
//! toile, une consigne dit soit « recopie ce carré d'une ancienne toile, décalé de tant »,
//! soit « prolonge les bords déjà peints », soit « fonds doucement les coins », puis
//! éventuellement « retouche » (le résidu).

use super::bits::Bits;
use super::residual::{dequant, residual_4x4};
use super::{VX_PITCH, VxHeader, VxTables};
use crate::FormatError;

/// Nombre de plans de l'anneau : 4 tampons (`MovieOpen`) + 1 [CRA][code lu].
const RING: usize = 5;
/// Marge avant et après chaque plan. Le jeu lit sans contrôle au-dessus de la première ligne
/// (son tas) ; un film valide n'y va pas. Ici, des zéros.
const PAD: usize = 0x200;
/// Mots par rangée de la table des vecteurs : 16 macroblocs et deux bords.
const MV_ROW: usize = 18;
/// Cases par rangée des cartes nC : une par 4 × 4 (64) ou par 8 × 8 (32), plus un bord.
const NC_ROW: usize = 0x41;
const NC_CHROMA_ROW: usize = 0x21;

/// Le masque des 8 × 8 du résidu, par code lu (`0x01FFD7A0`) [CRA][code lu ; identique à la
/// table « nouvelle » de la communauté].
const CBP: [u8; 32] = [
    0x00, 0x08, 0x04, 0x02, 0x01, 0x1F, 0x0F, 0x0A, 0x05, 0x0C, 0x03, 0x10, 0x0E, 0x0D, 0x0B, 0x07,
    0x09, 0x06, 0x1E, 0x1B, 0x1A, 0x1D, 0x17, 0x15, 0x18, 0x12, 0x11, 0x1C, 0x14, 0x13, 0x16, 0x19,
];

/// Le décalage du DC de bloc par taille ÷ 4 (`0x01FF89F8`) : 2 → 0 (sic : somme + 1), 4 → 2,
/// 8 → 3, 16 → 4 [CRA][code lu].
const DC_SHIFT: [u32; 5] = [0, 2, 3, 0, 4];
/// Le même pour la chrominance, indexé par sa largeur ÷ 2 (`0x01FF8BA0`) : 1 → 0, 2 → 1,
/// 4 → 2, 8 → 3 [CRA][code lu].
const CHROMA_DC_SHIFT: [u32; 5] = [0, 1, 2, 0, 3];

/// Le décodeur d'un film (un écran) : ses cinq plans et ses cartes, d'une image à l'autre.
#[derive(Debug, Clone)]
pub struct VxDecoder {
    tables: VxTables,
    width: usize,
    height: usize,
    /// Plans de luminance et de chrominance (U et V entrelacés), avec leur marge.
    luma: Vec<Vec<u8>>,
    chroma: Vec<Vec<u8>>,
    /// Rangs dans l'anneau : référence 1, 2, 3, puis l'image à décoder.
    ring: [usize; 4],
    /// Un vecteur par macrobloc (x + 256 × y), avec un bord à 0.
    mvs: Vec<i32>,
    /// Nombre de coefficients par 4 × 4 de luminance, et par 8 × 8 en chrominance.
    nc: Vec<u8>,
    nc_chroma: Vec<u8>,
    dequant: [i32; 8],
}

/// Ce qu'un bloc décode : les plans de l'image en cours et ceux des références.
struct Frame<'a> {
    bits: Bits<'a>,
    tables: &'a VxTables,
    dequant: &'a [i32; 8],
    luma: &'a mut [u8],
    chroma: &'a mut [u8],
    refs: [(&'a [u8], &'a [u8]); 3],
    mvs: &'a mut [i32],
    nc: &'a mut [u8],
    nc_chroma: &'a mut [u8],
    /// Le macrobloc en cours : sa case de vecteur et son vecteur prédit.
    slot: usize,
    pred: (i32, i32),
}

/// La place d'un pixel (x, y) dans un plan, marge comprise. Les plans sont continus : x = −1
/// est le dernier pixel de la ligne d'avant, comme dans la mémoire du jeu.
fn at(x: isize, y: isize) -> usize {
    (PAD as isize + y * VX_PITCH as isize + x) as usize
}

impl VxDecoder {
    /// Un décodeur neuf pour ce film : plans de luminance à 0, de chrominance à `0x80`,
    /// cartes à 0, rangs 0, 4, 3, 1 (`VxDecoderAllocBuffers`, `VxPlayerSetupFromStream`).
    pub fn new(header: &VxHeader, tables: &VxTables) -> Self {
        let (width, height) = (header.width as usize, header.height as usize);
        let plane = |h: usize, fill: u8| vec![fill; PAD + h * VX_PITCH + PAD];
        Self {
            tables: tables.clone(),
            width,
            height,
            luma: (0..RING).map(|_| plane(height, 0)).collect(),
            chroma: (0..RING).map(|_| plane(height / 2, 0x80)).collect(),
            ring: [0, 4, 3, 1],
            mvs: vec![0; (height / 16 + 1) * MV_ROW],
            nc: vec![0; (height / 4 + 1) * NC_ROW + 1],
            nc_chroma: vec![0; (height / 8 + 1) * NC_CHROMA_ROW + 1],
            dequant: dequant(header.quantizer),
        }
    }

    /// Décode une image (la vidéo d'un paquet) ; rend, pour chaque macrobloc, le nombre de
    /// bits lus avant lui (pour le juge). L'image décodée devient la référence 1.
    pub fn decode_frame(&mut self, video: &[u8]) -> Result<Vec<usize>, FormatError> {
        // L'image à peindre sort de l'anneau le temps du décodage (les références restent).
        let dst = self.ring[3];
        let mut luma = std::mem::take(&mut self.luma[dst]);
        let mut chroma = std::mem::take(&mut self.chroma[dst]);
        let mut starts = Vec::new();
        let result = {
            let refs = [0, 1, 2].map(|k| {
                let r = self.ring[k];
                (self.luma[r].as_slice(), self.chroma[r].as_slice())
            });
            let mut frame = Frame {
                bits: Bits::new(video),
                tables: &self.tables,
                dequant: &self.dequant,
                luma: &mut luma,
                chroma: &mut chroma,
                refs,
                mvs: &mut self.mvs,
                nc: &mut self.nc,
                nc_chroma: &mut self.nc_chroma,
                slot: 0,
                pred: (0, 0),
            };
            // Les macroblocs, rangée par rangée ; le premier type faux arrête l'image.
            (0..self.height / 16)
                .flat_map(|mby| (0..self.width / 16).map(move |mbx| (mbx, mby)))
                .try_for_each(|(mbx, mby)| {
                    starts.push(frame.bits.position());
                    frame.slot = (mby + 1) * MV_ROW + mbx + 1;
                    frame.mvs[frame.slot] = 0;
                    frame.pred = frame.predicted_vector();
                    frame.block(16 * mbx as isize, 16 * mby as isize, 16, 16)
                })
        };
        self.luma[dst] = luma;
        self.chroma[dst] = chroma;
        // L'anneau tourne : l'image décodée devient la référence 1 (`VxPlayerDecodeFrame`).
        self.ring = self.ring.map(|r| (r + 1) % RING);
        result.map(|()| starts)
    }

    /// La dernière image décodée : ses plans Y et UV, au pas de `VX_PITCH`.
    pub fn picture(&self) -> (&[u8], &[u8]) {
        let r = self.ring[0];
        (
            &self.luma[r][PAD..PAD + self.height * VX_PITCH],
            &self.chroma[r][PAD..PAD + self.height / 2 * VX_PITCH],
        )
    }
}

impl Frame<'_> {
    /// Le vecteur prédit du macrobloc : médiane, composante par composante, de ceux de gauche,
    /// du haut et du haut-droit (`VxFrameDecodeMacroblocks`).
    fn predicted_vector(&self) -> (i32, i32) {
        let words =
            [self.slot - 1, self.slot - MV_ROW, self.slot - MV_ROW + 1].map(|s| self.mvs[s]);
        // Le mot est x + 256 × y, x signé sur l'octet bas.
        let split = |w: i32| {
            let x = i32::from(w as i8);
            (x, (w - x) >> 8)
        };
        let median = |a: i32, b: i32, c: i32| a + b + c - a.min(b).min(c) - a.max(b).max(c);
        let [a, b, c] = words.map(split);
        (median(a.0, b.0, c.0), median(a.1, b.1, c.1))
    }

    /// Un bloc w × h en (x, y) : son type, puis ce qu'il dit de faire.
    fn block(&mut self, x: isize, y: isize, w: usize, h: usize) -> Result<(), FormatError> {
        let mode = self.bits.ue();
        // Seuls les blocs d'au moins 8 × 8 ont les types à résidu (tables de 24 entrées).
        let big = w >= 8 && h >= 8;
        let (residual, leaf) = match mode {
            0 | 8 => {
                self.split(x, y, w, h, true)?;
                (mode == 8, false)
            }
            2 | 13 => {
                self.split(x, y, w, h, false)?;
                (mode == 13, false)
            }
            1 | 12 => (mode == 12, self.copy(x, y, w, h, 0, self.pred)),
            9 | 20 => (mode == 20, self.copy(x, y, w, h, 1, self.pred)),
            14 | 21 => (mode == 21, self.copy(x, y, w, h, 2, self.pred)),
            4..=6 | 16..=18 => {
                let r = if mode <= 6 { mode - 4 } else { mode - 16 } as usize;
                let dx = self.bits.se();
                let dy = self.bits.se();
                let v = (self.pred.0 + dx, self.pred.1 + dy);
                (mode >= 16, self.copy(x, y, w, h, r, v))
            }
            3 | 10 => (mode == 10, self.copy_with_offset(x, y, w, h)),
            7 | 23 => (mode == 23, self.plane(x, y, w, h)),
            11 | 22 => (mode == 22, self.intra(x, y, w, h)),
            15 | 19 => (mode == 19, self.intra_4x4(x, y, w, h)),
            _ => (false, false),
        };
        if mode > 23 || (residual && !big) {
            return Err(FormatError::UnknownValue {
                field: "type de bloc VX",
                value: mode,
            });
        }
        if residual {
            self.residual(x, y, w, h)
        } else {
            // Sans résidu, un bloc d'au moins 8 × 8 met ses cases nC à 0 : lui-même, ou pour
            // une découpe, seulement si ses enfants sont trop petits pour le faire.
            let children_big = match mode {
                0 => w >= 16 && h >= 8,
                2 => w >= 8 && h >= 16,
                _ => false,
            };
            if big && (leaf || !children_big) {
                self.clear_counts(x, y, w, h);
            }
            Ok(())
        }
    }

    /// Une découpe en deux : côte à côte (`vertical`) ou l'un sur l'autre.
    fn split(
        &mut self,
        x: isize,
        y: isize,
        w: usize,
        h: usize,
        vertical: bool,
    ) -> Result<(), FormatError> {
        if vertical {
            self.block(x, y, w / 2, h)?;
            self.block(x + (w / 2) as isize, y, w / 2, h)
        } else {
            self.block(x, y, w, h / 2)?;
            self.block(x, y + (h / 2) as isize, w, h / 2)
        }
    }

    /// Copie le bloc depuis la référence `r` au vecteur `v` (pixel entier, sans contrôle de
    /// bord), et range le vecteur. Chrominance : moitié du vecteur, arrondie vers le bas.
    fn copy(&mut self, x: isize, y: isize, w: usize, h: usize, r: usize, v: (i32, i32)) -> bool {
        self.mvs[self.slot] = v.0.wrapping_add(v.1 << 8);
        let luma_shift = v.0 as isize + 256 * v.1 as isize;
        let chroma_shift = (v.0 & !1) as isize + 256 * (v.1 >> 1) as isize;
        let (src_l, src_c) = self.refs[r];
        copy_rect(self.luma, src_l, at(x, y), luma_shift, w, h, |p| p);
        copy_rect(
            self.chroma,
            src_c,
            at(x, y / 2),
            chroma_shift,
            w,
            h / 2,
            |p| p,
        );
        true
    }

    /// Type 3 : un déplacement absolu dans la référence 1, puis + 2 × écart (Y, U, V), saturé.
    /// Le vecteur n'est pas rangé.
    fn copy_with_offset(&mut self, x: isize, y: isize, w: usize, h: usize) -> bool {
        let dx = self.bits.se();
        let dy = self.bits.se();
        let [ey, eu, ev] = [(); 3].map(|()| 2 * self.bits.se());
        let (src_l, src_c) = self.refs[0];
        let luma_shift = dx as isize + 256 * dy as isize;
        let chroma_shift = (dx & !1) as isize + 256 * (dy >> 1) as isize;
        let add = |p: u8, e: i32| (i32::from(p) + e).clamp(0, 255) as u8;
        copy_rect(self.luma, src_l, at(x, y), luma_shift, w, h, |p| add(p, ey));
        // En chrominance, les octets pairs sont U, les impairs V : on copie puis on ajoute.
        copy_rect(
            self.chroma,
            src_c,
            at(x, y / 2),
            chroma_shift,
            w,
            h / 2,
            |p| p,
        );
        for row in 0..h / 2 {
            for col in 0..w {
                let i = at(x + col as isize, y / 2 + row as isize);
                self.chroma[i] = add(self.chroma[i], if col % 2 == 0 { eu } else { ev });
            }
        }
        true
    }

    /// Types 7 et 23 : les coins bas-droits (Y, U, V) = moyenne du haut-droit et du bas-gauche
    /// + 2 × écart lu, puis le remplissage par moyennes.
    fn plane(&mut self, x: isize, y: isize, w: usize, h: usize) -> bool {
        let e = 2 * self.bits.se();
        fill_with_corner(
            self.luma,
            at(x, y),
            1,
            w,
            h,
            e,
            keeps_full_corner(false, w, h),
        );
        for k in 0..2 {
            let e = 2 * self.bits.se();
            let base = at(x + k, y / 2);
            fill_with_corner(
                self.chroma,
                base,
                2,
                w / 2,
                h / 2,
                e,
                keeps_full_corner(true, w / 2, h / 2),
            );
        }
        true
    }

    /// Types 11 et 22 : un mode de luminance puis un de chrominance, pour tout le bloc.
    fn intra(&mut self, x: isize, y: isize, w: usize, h: usize) -> bool {
        let luma_mode = self.bits.ue();
        let chroma_mode = self.bits.ue();
        predict_block(
            self.luma,
            x,
            y,
            at(x, y),
            1,
            w,
            h,
            luma_mode.min(3) as usize,
        );
        self.predict_chroma(x, y, w, h, chroma_mode);
        true
    }

    /// La chrominance d'un bloc intra : 0 DC, 1 horizontal, 2 vertical, 3 plan (U puis V).
    fn predict_chroma(&mut self, x: isize, y: isize, w: usize, h: usize, mode: u32) {
        // Même numérotation que la luminance : 0 vertical, 1 horizontal, 2 DC, 3 plan.
        let luma_like = [2, 1, 0, 3][mode.min(3) as usize];
        for k in 0..2 {
            predict_block(
                self.chroma,
                x,
                y,
                at(x + k, y / 2),
                2,
                w / 2,
                h / 2,
                luma_like,
            );
        }
    }

    /// Types 15 et 19 : un mode par 4 × 4 (prédit par ses voisins du même bloc), puis un mode
    /// de chrominance pour tout le bloc (`VxIntra4x4DecodeModes`).
    fn intra_4x4(&mut self, x: isize, y: isize, w: usize, h: usize) -> bool {
        // Grille 5 × 5 : rangée −1 et colonne −1 à 9 (jamais réécrites).
        let mut grid = [9u8; 25];
        for j in 0..h / 4 {
            for i in 0..w / 4 {
                let cell = 6 + 5 * j + i;
                let mut predicted = grid[cell - 5].min(grid[cell - 1]);
                if predicted == 9 {
                    predicted = 2;
                }
                let mode = if self.bits.bit() == 1 {
                    predicted
                } else {
                    let v = self.bits.bits(3) as u8;
                    if v >= predicted { v + 1 } else { v }
                };
                grid[cell] = mode;
                let (sx, sy) = (x + 4 * i as isize, y + 4 * j as isize);
                predict_4x4(self.luma, sx, sy, mode);
            }
        }
        let chroma_mode = self.bits.ue();
        self.predict_chroma(x, y, w, h, chroma_mode);
        true
    }

    /// Le résidu du bloc, 8 × 8 par 8 × 8 : masque, quatre 4 × 4 de luminance, puis U et V.
    fn residual(&mut self, x: isize, y: isize, w: usize, h: usize) -> Result<(), FormatError> {
        for uy in (0..h).step_by(8) {
            for ux in (0..w).step_by(8) {
                let (bx, by) = (x + ux as isize, y + uy as isize);
                let code = self.bits.ue();
                let cbp = *CBP.get(code as usize).ok_or(FormatError::UnknownValue {
                    field: "masque du résidu VX",
                    value: code,
                })?;
                for (k, (dx, dy)) in [(0, 0), (4, 0), (0, 4), (4, 4)].into_iter().enumerate() {
                    let cell = nc_cell(bx + dx, by + dy);
                    self.nc[cell] = if cbp & (1 << k) != 0 {
                        let nc = (self.nc[cell - 1] + self.nc[cell - NC_ROW] + 1) >> 1;
                        let at = at(bx + dx, by + dy);
                        residual_4x4(
                            &mut self.bits,
                            self.tables,
                            nc,
                            self.dequant,
                            self.luma,
                            at,
                            1,
                        )
                    } else {
                        0
                    };
                }
                let cell = nc_chroma_cell(bx, by);
                self.nc_chroma[cell] = if cbp & 0x10 != 0 {
                    let nc =
                        (self.nc_chroma[cell - 1] + self.nc_chroma[cell - NC_CHROMA_ROW] + 1) >> 1;
                    let [nu, nv] = [0, 1].map(|k| {
                        let at = at(bx + k, by / 2);
                        residual_4x4(
                            &mut self.bits,
                            self.tables,
                            nc,
                            self.dequant,
                            self.chroma,
                            at,
                            2,
                        )
                    });
                    (nu + nv + 1) >> 1
                } else {
                    0
                };
            }
        }
        Ok(())
    }

    /// Les cases nC d'un bloc sans résidu (`VxClearBlockCtx*`).
    fn clear_counts(&mut self, x: isize, y: isize, w: usize, h: usize) {
        for dy in (0..h).step_by(4) {
            for dx in (0..w).step_by(4) {
                self.nc[nc_cell(x + dx as isize, y + dy as isize)] = 0;
            }
        }
        for dy in (0..h).step_by(8) {
            for dx in (0..w).step_by(8) {
                self.nc_chroma[nc_chroma_cell(x + dx as isize, y + dy as isize)] = 0;
            }
        }
    }
}

/// La case nC du 4 × 4 qui contient le pixel (x, y) ; celle du 8 × 8 en chrominance.
fn nc_cell(x: isize, y: isize) -> usize {
    (y as usize / 4 + 1) * NC_ROW + x as usize / 4 + 1
}
fn nc_chroma_cell(x: isize, y: isize) -> usize {
    (y as usize / 8 + 1) * NC_CHROMA_ROW + x as usize / 8 + 1
}

/// Copie `rows` lignes de `width` octets de `src[start + shift]` vers `dst[start]`, en
/// passant chaque octet par `f`. Hors du plan source (vecteur invalide) : 0.
fn copy_rect(
    dst: &mut [u8],
    src: &[u8],
    start: usize,
    shift: isize,
    width: usize,
    rows: usize,
    f: impl Fn(u8) -> u8,
) {
    for row in 0..rows {
        for col in 0..width {
            let d = start + row * VX_PITCH + col;
            let s = (d as isize + shift) as usize;
            dst[d] = f(src.get(s).copied().unwrap_or(0));
        }
    }
}

/// Le remplissage garde-t-il le coin entier (registre) au premier niveau, ou le relit-il
/// coupé à 8 bits dans le plan ? [CRA][code lu : première instruction des `VxBilinearFill*`
/// appelés par chaque `VxBilinearDecode*`].
fn keeps_full_corner(chroma: bool, w: usize, h: usize) -> bool {
    let limit = if chroma { 4 } else { 8 };
    !(w.max(h) <= limit && w.min(h) >= 2 && (w, h) != (2, 2))
}

/// Le coin bas-droit d'un bloc « plan » : moyenne arrondie du haut-droit et du bas-gauche
/// + `offset`, rangé sur 8 bits, puis le remplissage.
fn fill_with_corner(
    pl: &mut [u8],
    base: usize,
    step: usize,
    w: usize,
    h: usize,
    offset: i32,
    keep_full: bool,
) {
    let p = |pl: &[u8], xx: isize, yy: isize| i32::from(pl[pix(base, step, xx, yy)]);
    let (wi, hi) = (w as isize, h as isize);
    let corner = ((p(pl, wi - 1, -1) + p(pl, -1, hi - 1) + 1) >> 1) + offset;
    pl[pix(base, step, wi - 1, hi - 1)] = corner as u8;
    let br = if keep_full {
        corner
    } else {
        i32::from(corner as u8)
    };
    fill(pl, base, step, w, h, br);
}

/// La place du pixel (xx, yy) d'un bloc dont le coin haut-gauche est en `base`.
fn pix(base: usize, step: usize, xx: isize, yy: isize) -> usize {
    (base as isize + yy * VX_PITCH as isize + xx * step as isize) as usize
}

/// Le remplissage récursif d'un bloc dont le coin bas-droit vaut `br` (`VxBilinearFill*`) :
/// bas-milieu, milieu-droit, centre, puis les quatre quarts, dans l'ordre (les quarts relisent
/// leurs coins dans le plan). Toutes les moyennes sont `(a + b) >> 1`.
fn fill(pl: &mut [u8], base: usize, step: usize, w: usize, h: usize, br: i32) {
    let get = |pl: &[u8], xx: isize, yy: isize| i32::from(pl[pix(base, step, xx, yy)]);
    let (wi, hi) = (w as isize, h as isize);
    if w == 1 && h == 1 {
        return;
    }
    if h == 1 {
        // Une ligne : le milieu entre la gauche et le bout, puis les deux moitiés.
        let v = (get(pl, -1, 0) + br) >> 1;
        pl[pix(base, step, wi / 2 - 1, 0)] = v as u8;
        fill(pl, base, step, w / 2, 1, i32::from(v as u8));
        let right = pix(base, step, wi / 2, 0);
        fill(pl, right, step, w / 2, 1, get(pl, wi - 1, 0));
        return;
    }
    if w == 1 {
        // Une colonne : le milieu entre le haut et le bout, puis les deux moitiés.
        let v = (get(pl, 0, -1) + br) >> 1;
        pl[pix(base, step, 0, hi / 2 - 1)] = v as u8;
        fill(pl, base, step, 1, h / 2, i32::from(v as u8));
        let below = pix(base, step, 0, hi / 2);
        fill(pl, below, step, 1, h / 2, get(pl, 0, hi - 1));
        return;
    }
    let bottom = (get(pl, -1, hi - 1) + br) >> 1;
    pl[pix(base, step, wi / 2 - 1, hi - 1)] = bottom as u8;
    let right = (get(pl, wi - 1, -1) + br) >> 1;
    pl[pix(base, step, wi - 1, hi / 2 - 1)] = right as u8;
    // Le centre : entre la gauche et le milieu-droit si une seule des deux dimensions vaut 4
    // ou 16, sinon entre le haut et le bas-milieu.
    let four_or_16 = |n: usize| n == 4 || n == 16;
    let center = if four_or_16(w) != four_or_16(h) {
        (get(pl, -1, hi / 2 - 1) + right) >> 1
    } else {
        (get(pl, wi / 2 - 1, -1) + bottom) >> 1
    };
    pl[pix(base, step, wi / 2 - 1, hi / 2 - 1)] = center as u8;
    let (qw, qh) = (wi / 2, hi / 2);
    for (qx, qy) in [(0, 0), (qw, 0), (0, qh), (qw, qh)] {
        let q = pix(base, step, qx, qy);
        let corner = get(pl, qx + qw - 1, qy + qh - 1);
        fill(pl, q, step, w / 2, h / 2, corner);
    }
}

/// Une prédiction de bloc entier (`VxPredictBlock*`, `VxPredictChroma*`) : 0 vertical,
/// 1 horizontal, 2 DC, 3 plan. (x, y) : place du bloc dans l'image (en luminance), pour le DC ;
/// `base` : son coin haut-gauche dans le plan ; `step` : 1 ou 2 (chrominance entrelacée).
#[allow(clippy::too_many_arguments)]
fn predict_block(
    pl: &mut [u8],
    x: isize,
    y: isize,
    base: usize,
    step: usize,
    w: usize,
    h: usize,
    mode: usize,
) {
    let (wi, hi) = (w as isize, h as isize);
    let get = |pl: &[u8], xx: isize, yy: isize| pl[pix(base, step, xx, yy)];
    match mode {
        0 => {
            for yy in 0..hi {
                for xx in 0..wi {
                    pl[pix(base, step, xx, yy)] = get(pl, xx, -1);
                }
            }
        }
        1 => {
            for yy in 0..hi {
                let v = get(pl, -1, yy);
                for xx in 0..wi {
                    pl[pix(base, step, xx, yy)] = v;
                }
            }
        }
        2 => {
            let top = || (0..wi).map(|xx| u32::from(get(pl, xx, -1))).sum::<u32>() + w as u32 / 2;
            let left = || (0..hi).map(|yy| u32::from(get(pl, -1, yy))).sum::<u32>() + h as u32 / 2;
            let shift = |n: usize| {
                if step == 2 {
                    CHROMA_DC_SHIFT[n / 2]
                } else {
                    DC_SHIFT[n / 4]
                }
            };
            let v = match (x == 0, y == 0) {
                (true, true) => 0x80,
                (true, false) => top() >> shift(w),
                (false, true) => left() >> shift(h),
                (false, false) => ((top() >> shift(w)) + (left() >> shift(h)) + 1) >> 1,
            } as u8;
            for yy in 0..hi {
                for xx in 0..wi {
                    pl[pix(base, step, xx, yy)] = v;
                }
            }
        }
        _ => fill_with_corner(pl, base, step, w, h, 0, true),
    }
}

/// Une prédiction 4 × 4 de luminance (`VxPredict4x4*`, les 9 modes de H.264), lue dans le
/// plan sans aucun test de bord (le haut-droit peut être une image plus ancienne).
fn predict_4x4(pl: &mut [u8], x: isize, y: isize, mode: u8) {
    let base = at(x, y);
    let p = |xx: isize, yy: isize| i32::from(pl[pix(base, 1, xx, yy)]);
    // Le haut T[0..8], la gauche L[0..4], le coin M.
    let t: [i32; 8] = std::array::from_fn(|i| p(i as isize, -1));
    let l: [i32; 4] = std::array::from_fn(|i| p(-1, i as isize));
    let m = p(-1, -1);
    // Le haut et la gauche, l'indice −1 désignant le coin (notations de H.264).
    let tm = |j: i32| if j < 0 { m } else { t[j as usize] };
    let lm = |i: i32| if i < 0 { m } else { l[i as usize] };
    let f3 = |a: i32, b: i32, c: i32| (a + 2 * b + c + 2) >> 2;
    let f2 = |a: i32, b: i32| (a + b + 1) >> 1;
    let mut out = [[0i32; 4]; 4]; // out[ligne][colonne]
    for (r, row) in out.iter_mut().enumerate() {
        for (c, v) in row.iter_mut().enumerate() {
            let (y, x) = (r as i32, c as i32);
            *v = match mode {
                0 => t[c],
                1 => l[r],
                2 => 0, // posé plus bas
                3 => {
                    // Diagonale bas-gauche.
                    if (r, c) == (3, 3) {
                        (t[6] + 3 * t[7] + 2) >> 2
                    } else {
                        f3(t[r + c], t[r + c + 1], t[r + c + 2])
                    }
                }
                4 => {
                    // Diagonale bas-droite.
                    match x - y {
                        d if d > 0 => f3(tm(d - 2), tm(d - 1), tm(d)),
                        d if d < 0 => f3(lm(-d - 2), lm(-d - 1), lm(-d)),
                        _ => f3(t[0], m, l[0]),
                    }
                }
                5 => {
                    // Verticale-droite.
                    let k = x - (y >> 1);
                    match 2 * x - y {
                        z if z >= 0 && z % 2 == 0 => f2(tm(k - 1), tm(k)),
                        z if z >= 0 => f3(tm(k - 2), tm(k - 1), tm(k)),
                        -1 => f3(l[0], m, t[0]),
                        _ => f3(lm(y - 1), lm(y - 2), lm(y - 3)),
                    }
                }
                6 => {
                    // Horizontale-bas.
                    let k = y - (x >> 1);
                    match 2 * y - x {
                        z if z >= 0 && z % 2 == 0 => f2(lm(k - 1), lm(k)),
                        z if z >= 0 => f3(lm(k - 2), lm(k - 1), lm(k)),
                        -1 => f3(l[0], m, t[0]),
                        _ => f3(tm(x - 1), tm(x - 2), tm(x - 3)),
                    }
                }
                7 => {
                    // Verticale-gauche.
                    let k = c + (r >> 1);
                    if r % 2 == 0 {
                        f2(t[k], t[k + 1])
                    } else {
                        f3(t[k], t[k + 1], t[k + 2])
                    }
                }
                _ => {
                    // Horizontale-haut.
                    let k = (y + (x >> 1)) as usize;
                    match x + 2 * y {
                        0 | 2 | 4 => f2(l[k], l[k + 1]),
                        1 | 3 => f3(l[k], l[k + 1], l[k + 2]),
                        5 => (l[2] + 3 * l[3] + 2) >> 2,
                        _ => l[3],
                    }
                }
            };
        }
    }
    if mode == 2 {
        // DC : selon la place du 4 × 4 dans l'image (`VxPredict4x4Dc`).
        let (left, top) = (x != 0, y != 0);
        let mut sum = 0;
        let mut shift = 1;
        if left {
            sum += l.iter().sum::<i32>() + 2;
            shift += 1;
        }
        if top {
            sum += t[..4].iter().sum::<i32>() + 2;
            shift += 1;
        }
        let v = if !left && !top { 0x80 } else { sum >> shift };
        out = [[v; 4]; 4];
    }
    for (r, row) in out.iter().enumerate() {
        for (c, &v) in row.iter().enumerate() {
            pl[pix(base, 1, c as isize, r as isize)] = v as u8;
        }
    }
}
