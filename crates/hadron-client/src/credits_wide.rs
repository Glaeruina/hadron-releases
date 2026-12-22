//! Le générique au large (13.6, maquette G1) : un seul écran à la place des deux de la DS.
//!
//! Image : une page d'album. D'un côté l'illustration, entière (256 lignes ; la console n'en montre
//! que 192, par une fenêtre qui glisse), son bord effacé dans la lumière du décor ; de l'autre les
//! noms, devant la silhouette du Robo et un bout du cadre. Le côté change à chaque tableau, comme
//! les écrans de la DS s'échangent.
//!
//! Le moment de chaque chose (fondus, glissements, noms) reste celui de la logique du jeu
//! (`hadron_sim::credits`) ; seules les places changent. Le décor est l'image sous le HUD, le reste
//! est posé par lui ([`crate::garage_hud`]).

use std::sync::Arc;

use crate::credits_scene::{CreditsArtSet, CreditsScene};
use crate::garage_hud::{ClosingValues, GarageHudValues};
use crate::hud_wide::HudSheet;

const W: usize = 342;
const H: usize = 192;

/// Les fonds du générique dans l'ordre de la table des écrans (n° 1 à 26) : leur nom, leur palette.
fn layer_names() -> impl Iterator<Item = (String, String)> {
    let boards = (1..=6).flat_map(|n| {
        [("A", "A256"), ("As", "A16"), ("Af", "A16"), ("B", "B")]
            .map(|(layer, colors)| (format!("credit{n}{layer}"), format!("credit{n}{colors}")))
    });
    boards.chain(["credit7B", "credit7Bs"].map(|name| (name.to_owned(), name.to_owned())))
}

/// Les images du générique à leur taille de la DS : ses 26 fonds, et « END ».
pub(crate) fn load_layers(rom: &hadron_rom::Rom) -> anyhow::Result<(Vec<HudSheet>, HudSheet)> {
    let file =
        |name: &str, kind: &str| hadron_assets::plain_file(rom, &format!("credit/{name}.{kind}lz"));
    let layers = layer_names()
        .map(|(name, colors)| {
            let picture = hadron_formats::render_screen(
                &hadron_formats::read_screen(&file(&name, "NSCR")?)?,
                &hadron_formats::read_tiles(&file(&name, "NCGR")?)?,
                &hadron_formats::read_palette(&file(&colors, "NCLR")?)?,
            )?;
            Ok(HudSheet {
                width: picture.width as usize,
                height: picture.height as usize,
                rgba: picture.pixels.into_flattened(),
            })
        })
        .collect::<anyhow::Result<_>>()?;
    let end = hadron_formats::render_cell(
        &hadron_formats::read_cell_bank(&file("creditFin", "NCER")?)?,
        0,
        &hadron_formats::read_tiles(&file("creditFin", "NCGR")?)?,
        &hadron_formats::read_palette(&file("creditFin", "NCLR")?)?,
    )?
    .picture;
    let end = HudSheet::trimmed(end.pixels.as_flattened(), end.width as usize);
    Ok((layers, end))
}

/// Les noms du tableau `n` (1 à 6) sont à gauche, l'illustration à droite.
pub(crate) const fn names_left(n: usize) -> bool {
    n % 2 == 1
}

/// Le bord gauche de chaque couche sur l'image au large, selon le côté des noms (à gauche, à
/// droite), et où elle s'efface : pleine à `full`, partie à `gone`.
pub(crate) struct Side {
    pub robo: f32,
    /// (Sur la DS, le bord de l'écran coupe la silhouette ; ici elle s'y efface.)
    robo_fade: (f32, f32),
    pub frame: f32,
    frame_fade: (f32, f32),
    pub art: f32,
    art_fade: (f32, f32),
    /// Les noms : leur première colonne, et le bord droit de leur place.
    pub names: (f32, f32),
}

pub(crate) const SIDES: [Side; 2] = [
    Side {
        robo: -82.0,
        robo_fade: (134.0, 174.0),
        frame: 0.0,
        frame_fade: (110.0, 160.0),
        art: 150.0,
        art_fade: (196.0, 154.0),
        names: (18.0, 154.0),
    },
    Side {
        robo: 170.0,
        robo_fade: (186.0, 170.0),
        frame: 86.0,
        frame_fade: (232.0, 182.0),
        art: 0.0,
        art_fade: (146.0, 188.0),
        names: (204.0, 336.0),
    },
];
pub(crate) const fn side(n: usize) -> &'static Side {
    &SIDES[if names_left(n) { 0 } else { 1 }]
}
/// La dernière image, en couleurs : 256 × 192 à sa taille, à gauche.
pub(crate) const LAST_WIDTH: f32 = 256.0;
const LAST_FADE: (f32, f32) = (214.0, 256.0);
/// L'illustration : 256 × 256 sur toute la hauteur.
const ART_SCALE: f32 = H as f32 / 256.0;

/// Ce qui reste (0 à 1) à la colonne `x` d'une couche qui s'efface de `full` à `gone`.
pub(crate) fn left_at(x: f32, (full, gone): (f32, f32)) -> f32 {
    let t = ((gone - x) / (gone - full)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// La part de la dernière image à la colonne `x`.
pub(crate) fn last_at(x: f32) -> f32 {
    left_at(x, LAST_FADE)
}

/// Les images du générique agrandies d'avance pour une feuille du HUD de `fine` pixels par pixel DS,
/// leurs bords effacés.
#[derive(Debug)]
pub struct CreditsSheets {
    pub(crate) fine: f32,
    /// Par tableau : la silhouette, le cadre, l'illustration.
    pub(crate) robos: Vec<HudSheet>,
    pub(crate) frames: Vec<HudSheet>,
    pub(crate) arts: Vec<HudSheet>,
    /// La dernière image, en couleurs, puis d'une seule teinte.
    pub(crate) last: [HudSheet; 2],
    pub(crate) end: HudSheet,
    /// Les décors (342 × 192).
    backs: Vec<Vec<[u8; 4]>>,
}

impl CreditsSheets {
    fn new(set: &CreditsArtSet, fine: f32) -> Self {
        let layer = |n: usize, k: usize| &set.layers[4 * (n - 1) + k];
        // (L'image, son échelle, son bord gauche et où elle s'efface.)
        type Job<'a> = (&'a HudSheet, f32, Option<(f32, (f32, f32))>);
        let mut jobs: Vec<Job> = Vec::new();
        for n in 1..=6 {
            let s = side(n);
            jobs.push((layer(n, 1), 1.0, Some((s.robo, s.robo_fade))));
            jobs.push((layer(n, 2), 1.0, Some((s.frame, s.frame_fade))));
            jobs.push((layer(n, 3), ART_SCALE, Some((s.art, s.art_fade))));
        }
        let screen = |sheet: &HudSheet| HudSheet {
            rgba: sheet.rgba[..4 * 256 * H].to_vec(),
            width: 256,
            height: H,
        };
        let last = [screen(&set.layers[24]), screen(&set.layers[25])];
        jobs.extend(
            last.iter()
                .map(|sheet| (sheet, 1.0, Some((0.0, LAST_FADE)))),
        );
        jobs.push((&set.end, 1.0, None));
        let make = |&(sheet, k, fade): &Job| {
            let mut out = sheet.refined(k * fine);
            if let Some((left, fade)) = fade {
                let keep: Vec<f32> = (0..out.width)
                    .map(|x| left_at(left + (x as f32 + 0.5) / fine, fade))
                    .collect();
                for row in out.rgba.chunks_exact_mut(4 * keep.len()) {
                    for (px, k) in row.as_chunks_mut::<4>().0.iter_mut().zip(&keep) {
                        px[3] = (f32::from(px[3]) * k + 0.5) as u8;
                    }
                }
            }
            out
        };
        // Huit à la fois : chacune prend un moment, et de la place pendant qu'on l'agrandit.
        let mut sheets = Vec::with_capacity(jobs.len());
        for group in jobs.chunks(8) {
            std::thread::scope(|scope| {
                let running: Vec<_> = (group.iter())
                    .map(|job| scope.spawn(|| make(job)))
                    .collect();
                sheets.extend(running.into_iter().map(|t| t.join().expect("une image")));
            });
        }
        let end = sheets.pop().expect("« END »");
        let mono = sheets.pop().expect("la dernière image");
        let color = sheets.pop().expect("la dernière image");
        let (mut robos, mut frames, mut arts) = (Vec::new(), Vec::new(), Vec::new());
        for (k, sheet) in sheets.into_iter().enumerate() {
            [&mut robos, &mut frames, &mut arts][k % 3].push(sheet);
        }
        Self {
            fine,
            robos,
            frames,
            arts,
            last: [color, mono],
            end,
            backs: (1..=6).map(|n| stretched(layer(n, 0))).collect(),
        }
    }

    /// La dernière image pendant que sa teinte s'en va (`mono` : ce qu'il en reste, de 1 à 0).
    pub(crate) fn coloring(&self, mono: f32) -> HudSheet {
        let [color, tint] = &self.last;
        let k = (mono.clamp(0.0, 1.0) * 256.0) as u32;
        let mix = |(a, b): (&u8, &u8)| ((u32::from(*a) * (256 - k) + u32::from(*b) * k) >> 8) as u8;
        HudSheet {
            rgba: color.rgba.iter().zip(&tint.rgba).map(mix).collect(),
            ..*color
        }
    }
}

/// Le décor d'un tableau (256 × 192) agrandi à la largeur de l'image, lissé, son milieu au milieu.
fn stretched(sheet: &HudSheet) -> Vec<[u8; 4]> {
    let pixels = sheet.rgba.as_chunks::<4>().0;
    let k = 256.0 / W as f32;
    let at = |x: i32, y: i32| {
        pixels[y.clamp(0, 191) as usize * sheet.width + x.clamp(0, 255) as usize].map(f32::from)
    };
    (0..W * H)
        .map(|i| {
            let u = ((i % W) as f32 + 0.5) * k - 0.5;
            let v = 96.0 + ((i / W) as f32 + 0.5 - 96.0) * k - 0.5;
            let (tu, tv) = (u - u.floor(), v - v.floor());
            let (x, y) = (u.floor() as i32, v.floor() as i32);
            let (a, b) = (at(x, y), at(x + 1, y));
            let (c, d) = (at(x, y + 1), at(x + 1, y + 1));
            std::array::from_fn(|i| {
                let top = a[i] * (1.0 - tu) + b[i] * tu;
                let low = c[i] * (1.0 - tu) + d[i] * tu;
                (top * (1.0 - tv) + low * tv + 0.5) as u8
            })
        })
        .collect()
}

/// Un pas du générique, pour le HUD.
#[derive(Clone, Debug)]
pub struct CreditsValues {
    pub sheets: Arc<CreditsSheets>,
    /// Le tableau (1 à 6).
    pub tableau: usize,
    /// La luminosité de l'écran des noms (0 noir, 1 plein).
    pub level: f32,
    /// La silhouette : son glissement vers la droite, son opacité ; l'opacité du cadre.
    pub robo: (f32, f32),
    pub frame: f32,
    /// L'illustration et la luminosité de son écran (−1 noir, 0 pleine, 1 blanc).
    pub picture: Option<(CreditsPicture, f32)>,
    pub names: Vec<CreditsName>,
    pub end: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CreditsPicture {
    Tableau(usize),
    /// La dernière : ce qu'il lui reste de sa teinte (1 à 0).
    Last(f32),
}

/// Une ligne de l'équipe.
#[derive(Clone, Debug, PartialEq)]
pub struct CreditsName {
    pub text: String,
    /// Son coin sur l'écran de la DS, sans le glissement, et son glissement.
    pub at: (i32, i32),
    pub slide: (i32, i32),
    /// Une ligne des droits, à la fin : centrée et plus petite.
    pub rights: bool,
}

/// La première ligne des droits (jeu de textes 10).
const RIGHTS: usize = 97;

impl CreditsScene {
    /// Le tableau en cours, d'après le fond posé (aucun avant le premier).
    fn tableau(&self) -> Option<usize> {
        let number = self.credits.layers[2].resource & 0xFFFF;
        (number > 0).then(|| ((number as usize - 1) / 4 + 1).min(6))
    }

    /// Les images au large, préparées la première fois qu'on les demande (l'écran est encore noir).
    fn sheets(&self, set: &CreditsArtSet, fine: f32) -> &Arc<CreditsSheets> {
        self.wide
            .get_or_init(|| Arc::new(CreditsSheets::new(set, fine)))
    }

    /// Le décor du tableau sur un seul écran large, à la luminosité de l'écran des noms.
    pub fn wide_shots(&self, set: &CreditsArtSet, fine: f32) -> crate::garage_scene::Shots {
        let level = (16 + self.credits.brightness[0].value.min(0)).max(0) as u32;
        let wide = match self.tableau() {
            Some(n) if level > 0 => (self.sheets(set, fine).backs[n - 1].iter())
                .flat_map(|&[r, g, b, _]| {
                    let shade = |c: u8| (u32::from(c) * level / 16) as u8;
                    [shade(r), shade(g), shade(b), 0xFF]
                })
                .collect(),
            _ => [0, 0, 0, 0xFF].repeat(W * H),
        };
        ((wide, self.images().1), [None, None])
    }

    /// Ce que le HUD au large montre de ce pas.
    pub fn hud_values(&self, set: &CreditsArtSet, fine: f32) -> GarageHudValues {
        let c = &self.credits;
        let layer = |k: usize| {
            let l = &c.layers[k];
            let a = if l.shown { l.alpha.value } else { 0 };
            (l.resource as usize & 0xFFFF, a as f32 / 16.0)
        };
        let picture = match layer(3) {
            (26, mono) => Some(CreditsPicture::Last(mono)),
            (number, a) if number > 0 && a > 0.0 => {
                Some(CreditsPicture::Tableau(((number - 1) / 4 + 1).min(6)))
            }
            _ => None,
        };
        let level = |k: usize| (c.brightness[k].value as f32 / 16.0).clamp(-1.0, 1.0);
        let names = (c.upper.iter())
            .filter_map(|&n| {
                let line = set.art.lines.get(n)?;
                Some(CreditsName {
                    text: line.text.trim().to_owned(),
                    at: (line.x, line.y),
                    slide: *c.offsets.get(n)?,
                    rights: n >= RIGHTS,
                })
            })
            .collect();
        GarageHudValues {
            closing: Some(ClosingValues::Credits(CreditsValues {
                sheets: self.sheets(set, fine).clone(),
                tableau: self.tableau().unwrap_or(1),
                level: 1.0 + level(0).min(0.0),
                // (`BGxHOFS` : le défilement pousse l'image vers la gauche.)
                robo: (-c.layers[0].x.value as f32, layer(0).1),
                frame: layer(1).1,
                picture: picture.map(|p| (p, level(1))),
                names,
                end: c.end_shown,
            })),
            light: 1.0,
            ..Default::default()
        }
    }
}
