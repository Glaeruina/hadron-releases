//! L'écran-titre au large (13.6, maquette T2) : un seul écran à la place des deux de la DS.
//!
//! Image : un théâtre. Au fond, le décor orange de l'écran du haut, sans son logo ; devant, les
//! trois portes bleues de l'écran du bas, plus larges que sur la DS, et leur cube ; le logo et les
//! boutons sont posés par le HUD ([`crate::garage_hud`]). Les portes s'ouvrent comme sur la DS
//! (même moment, même allure), un peu plus loin pour sortir d'une image plus grande.
//!
//! Tout vient des images de la ROM, préparé une fois au chargement.

use crate::adventure_flow::TitleAssets;
use crate::hud_wide::HudSheet;
use crate::title_scene::{BottomMemory, TitleScene, TopMemory, press_cells};
use hadron_sim::title::{Start, TitleScreen, Touch};

const W: i32 = 342;
const H: i32 = 192;
/// La bande de chaque côté des 256 colonnes de la DS.
const SIDE: i32 = (W - 256) / 2;
/// De combien les portes et le cube descendent, pour laisser la place du logo.
pub(crate) const LOWERED: i32 = 18;
/// Les portes vont plus loin que sur la DS (en 100ᵉ) : elles ont plus d'image à quitter.
const FARTHER: i32 = 132;
/// Les lignes préparées au-dessus de la porte du haut.
const ABOVE: i32 = 40;

type Rgb = [u8; 3];

/// Une porte : sa couleur à chaque point de l'image au large (`None` : le décor se voit), depuis
/// `x = -SIDE`, `y = -ABOVE` de l'écran du bas.
struct Door(Vec<Option<Rgb>>);

impl Door {
    fn at(&self, x: i32, y: i32) -> Option<Rgb> {
        let (x, y) = (x + SIDE, y + ABOVE);
        ((0..W).contains(&x) && (0..H + ABOVE).contains(&y))
            .then(|| self.0[(y * W + x) as usize])
            .flatten()
    }

    /// La porte `n` de `memory`, prolongée des deux côtés : la couture entre deux portes monte de
    /// 14 lignes en 48 colonnes, chaque côté reprend donc la bande voisine décalée d'autant, ses
    /// couleurs ramenées à celles du bord (pas de raccord visible).
    fn new(memory: &BottomMemory, n: usize) -> Self {
        const STEP: (i32, i32) = (48, 14);
        let key = memory.lone_layers(0);
        let image = memory.lone_layers(1 << n);
        // Le cadre peint de l'image (2 colonnes, et 4 lignes en haut et en bas) reste dehors.
        let source = |x: i32, y: i32| -> Option<Rgb> {
            let y = match (n, y) {
                (0, ..4) => 7 - y,
                (0, _) => y,
                (_, 188..) => 375 - y,
                _ => y,
            };
            if !(2..254).contains(&x) || !(0..H).contains(&y) {
                return None;
            }
            let at = 4 * (y * 256 + x) as usize;
            (image[at..at + 4] != key[..4]).then(|| [image[at], image[at + 1], image[at + 2]])
        };
        // L'écart de couleur entre le bord et la bande qui le prolonge, lissé sur 17 lignes.
        let gap = |edge: i32, towards: i32, y: i32| -> [f32; 3] {
            let mut sum = [0.0; 3];
            let mut count = 0.0;
            for dy in -8..=8 {
                for d in 0..6 {
                    let near = source(edge + d * towards, y + dy);
                    let far = source(edge + (STEP.0 - 1 - d) * towards, y + dy + STEP.1);
                    if let (Some(a), Some(b)) = (near, far) {
                        for c in 0..3 {
                            sum[c] += f32::from(a[c]) - f32::from(b[c]);
                        }
                        count += 1.0;
                    }
                }
            }
            sum.map(|v| if count > 0.0 { v / count } else { 0.0 })
        };
        let mut px = Vec::with_capacity((W * (H + ABOVE)) as usize);
        for y in -ABOVE..H {
            let gaps = [gap(2, 1, y), gap(253, -1, y)];
            for x in -SIDE..W - SIDE {
                let (side, towards, out) = match x {
                    ..2 => (0, 1, 2 - x),
                    254.. => (1, -1, x - 253),
                    _ => {
                        px.push(source(x, y));
                        continue;
                    }
                };
                let k = 1.0 - out as f32 / STEP.0 as f32;
                px.push(source(x + STEP.0 * towards, y + STEP.1).map(|c| {
                    std::array::from_fn(|i| {
                        (f32::from(c[i]) + gaps[side][i] * k).clamp(0.0, 255.0) as u8
                    })
                }));
            }
        }
        Self(px)
    }
}

/// Le décor et les portes de l'écran-titre au large.
pub struct TitleWide {
    back: Vec<u8>,
    doors: [Door; 3],
    /// La couleur des points sans sprite ([`BottomMemory::lone_layers`]).
    key: Rgb,
}

impl TitleWide {
    pub fn new(a: &TitleAssets) -> Self {
        let memory = BottomMemory::new(&a.bottom, &a.obj, &a.texts);
        let (back, _) = split_logo(&TopMemory::new(&a.top, &a.texts).background());
        let empty = memory.lone_layers(0);
        // Les côtés du décor, en miroir.
        let wide = (0..W * H).flat_map(|k| {
            let (x, y) = (k % W - SIDE, k / W);
            let x = match x {
                ..0 => -1 - x,
                256.. => 511 - x,
                _ => x,
            };
            let at = 4 * (y * 256 + x) as usize;
            [back[at], back[at + 1], back[at + 2], 0xFF]
        });
        Self {
            back: wide.collect(),
            doors: std::array::from_fn(|n| Door::new(&memory, n)),
            key: [empty[0], empty[1], empty[2]],
        }
    }

    /// Ce que les portes cachent au point (x, y) de l'image au large.
    fn door(&self, places: &[(i32, i32); 3], x: i32, y: i32) -> Option<Rgb> {
        (self.doors.iter().zip(places)).find_map(|(door, (h, v))| {
            door.at(
                x - SIDE + h * FARTHER / 100,
                y - LOWERED + v * FARTHER / 100,
            )
        })
    }

    /// Ce qu'on voit du menu en chaque point (sur 16) pendant que l'écran s'ouvre : par le trou du
    /// cube à mesure qu'il s'efface, puis entre les portes ; `None` fermé, ou tout ouvert.
    pub fn seen(&self, scene: &TitleScene) -> Option<Vec<u8>> {
        let places = scene.bottom.doors()?;
        let (_, under) = scene.bottom.sprite_blend();
        if under == 0 && scene.screen.press.cells {
            return None;
        }
        let sprites = self.sprites(scene);
        let seen = (0..W * H).map(|k| {
            let (x, y) = (k % W, k / W);
            match self.door(&places, x, y) {
                Some(_) => 0,
                None if self.sprite(&sprites, x, y).is_some() => under as u8,
                None => 16,
            }
        });
        Some(seen.collect())
    }

    /// Le cube et les lumières des portes, tant qu'ils sont montrés (« Touch to Start!! » est posé
    /// par le HUD).
    fn sprites(&self, scene: &TitleScene) -> Option<Vec<u8>> {
        (scene.screen.press.cells).then(|| scene.press_sprites(|n| n != press_cells::TOUCH))
    }

    /// Le sprite au point (x, y) de l'image au large.
    fn sprite(&self, sprites: &Option<Vec<u8>>, x: i32, y: i32) -> Option<Rgb> {
        let (x, y) = (x - SIDE, y - LOWERED);
        if !(0..256).contains(&x) || !(0..H).contains(&y) {
            return None;
        }
        let at = 4 * (y * 256 + x) as usize;
        let c = sprites.as_ref()?;
        Some([c[at], c[at + 1], c[at + 2]]).filter(|c| *c != self.key)
    }

    /// L'image du tour (RGBA, 342 × 192), sans le logo ni les boutons.
    pub fn image(&self, scene: &TitleScene) -> Vec<u8> {
        let [top, low] = scene.screen.bright;
        let mut out = self.back.clone();
        let places = scene.bottom.doors();
        let sprites = self.sprites(scene);
        let (over, under) = scene.bottom.sprite_blend();
        for (k, px) in out.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let (x, y) = (k as i32 % W, k as i32 / W);
            let door = places.as_ref().and_then(|p| self.door(p, x, y));
            let sprite = self.sprite(&sprites, x, y);
            // Le décor suit l'écran du haut ; ce qui est devant, celui du bas.
            let level = if door.or(sprite).is_some() { low } else { top };
            if let Some(c) = door {
                px[..3].copy_from_slice(&c);
            }
            if let Some(s) = sprite {
                for (c, s) in px.iter_mut().zip(s) {
                    *c = ((u32::from(s) * over + u32::from(*c) * under) / 16).min(255) as u8;
                }
            }
            shade(px, level);
        }
        out
    }
}

/// La luminosité d'un écran (−16 noir, 16 blanc) sur un point.
fn shade(px: &mut [u8; 4], level: i8) {
    let (n, to) = (
        u32::from(level.unsigned_abs()).min(16),
        u32::from(level > 0) * 255,
    );
    for c in &mut px[..3] {
        *c = ((u32::from(*c) * (16 - n) + to * n) / 16) as u8;
    }
}

/// La place de l'image du logo dans l'écran du haut, et sa taille (le halo du « TM » dépasse un peu
/// de l'écran).
const LOGO: [i32; 4] = [4, 56, 260, 96];

/// L'écran du haut (RGBA, 256 × 192) séparé en deux : le décor sans le logo, et le logo détouré
/// avec son halo ([`LOGO`]).
fn split_logo(image: &[u8]) -> (Vec<u8>, HudSheet) {
    let at = |x: i32, y: i32| -> Rgb {
        let k = 4 * (y * 256 + x.min(255)) as usize;
        [image[k], image[k + 1], image[k + 2]]
    };
    // Sous le logo, le décor se refait entre la rangée du dessus et celle du dessous, prises à la
    // même phase des lignes de balayage (une toutes les trois rangées).
    const HOLE: (i32, i32) = (50, 152);
    let mut back = image.to_vec();
    for y in HOLE.0..HOLE.1 {
        let t = (y - HOLE.0) as f32 / (HOLE.1 - HOLE.0) as f32;
        let up = HOLE.0 - 1 - (HOLE.0 - 1 - y).rem_euclid(3);
        let low = HOLE.1 + (y - HOLE.1).rem_euclid(3);
        for x in 0..256 {
            let (a, b) = (at(x, up), at(x, low));
            for c in 0..3 {
                back[4 * (y * 256 + x) as usize + c] =
                    (f32::from(a[c]) * (1.0 - t) + f32::from(b[c]) * t) as u8;
            }
        }
    }
    // Le logo : ce qu'un remplissage venu du coin n'atteint pas, arrêté par son contour noir.
    let [left, top, w, h] = LOGO;
    let outline = |x: i32, y: i32| {
        (67..139).contains(&(y + top)) && at(x + left, y + top).iter().all(|&c| c < 0x58)
    };
    let mut out = vec![false; (w * h) as usize];
    let mut todo = vec![(0, 0)];
    while let Some((x, y)) = todo.pop() {
        if !(0..w).contains(&x) || !(0..h).contains(&y) || out[(y * w + x) as usize] {
            continue;
        }
        if !outline(x, y) {
            out[(y * w + x) as usize] = true;
            todo.extend([(x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)]);
        }
    }
    const GLOW: i32 = 14;
    let mut rgba = Vec::with_capacity(4 * out.len());
    for y in 0..h {
        for x in 0..w {
            if !out[(y * w + x) as usize] {
                let [r, g, b] = at(x + left, y + top);
                rgba.extend([r, g, b, 0xFF]);
                continue;
            }
            // Le halo clair du jeu, de plus en plus faible loin du contour.
            let mut near = GLOW * GLOW;
            for j in (-GLOW).max(-y)..=GLOW.min(h - 1 - y) {
                for i in (-GLOW).max(-x)..=GLOW.min(w - 1 - x) {
                    if !out[((y + j) * w + x + i) as usize] {
                        near = near.min(i * i + j * j);
                    }
                }
            }
            let g = 1.0 - (near as f32).sqrt() / GLOW as f32;
            rgba.extend([255, 246, 214, (g * g * 230.0) as u8]);
        }
    }
    let sheet = HudSheet {
        rgba,
        width: w as usize,
        height: h as usize,
    };
    (back, sheet)
}

/// L'échelle du logo et des boutons sur l'image au large, et la finesse de la feuille du HUD pour
/// laquelle ils sont agrandis d'avance (la plus grande : les poser ne coûte alors presque rien).
pub(crate) const LOGO_SCALE: f32 = 0.84;
const BUTTON_SCALE: f32 = 0.8;
const NOTICE_SCALE: f32 = 0.46;
pub(crate) const FINE: f32 = 4.0;

/// Une image et son coin sur l'écran de la DS.
type Placed = (HudSheet, (f32, f32));

/// Ce que le HUD pose sur l'écran-titre et les logos : des images de la ROM, à [`FINE`] fois leur
/// taille sur l'image au large ; le logo, « Touch to Start!! », les logos du démarrage et l'avis
/// agrandis sans escaliers ([`HudSheet::refined`]), les boutons en pixels francs.
pub(crate) struct TitleSheets {
    pub logo: HudSheet,
    pub touch: Placed,
    /// Les logos de Nintendo, de Noise et d'Actimagine.
    pub logos: [Placed; 3],
    /// Les boutons du menu (5) puis du sous-menu (3) : éteints, choisis ; et ceux du menu d'une
    /// partie neuve, grisés sauf le premier.
    pub plain: [HudSheet; 8],
    pub chosen: [HudSheet; 8],
    pub grey: [HudSheet; 5],
    /// La ligne de droits du jeu.
    pub footer: String,
    /// Les lignes de l'avis ESRB, noires sur rien.
    pub notice: Vec<HudSheet>,
}

impl TitleSheets {
    pub fn load(rom: &hadron_rom::Rom) -> anyhow::Result<Self> {
        let top = hadron_assets::load_title_top(rom)?;
        let bottom = hadron_assets::load_title_bottom(rom)?;
        let obj = hadron_assets::load_title_obj(rom)?;
        let texts = hadron_assets::load_title_texts(rom)?;
        let (_, logo) = split_logo(&TopMemory::new(&top, &texts).background());
        // Les boutons : photographiés sur l'écran du jeu, dans chacun de ses états.
        let photo = |mode: i32, chosen: i32, has_save: bool| {
            let screen = TitleScreen::new(Start {
                mode,
                record: if mode == 3 {
                    [4, chosen, 3]
                } else {
                    [chosen, 0, 3]
                },
                has_save,
                bright: [0, 0],
                white: false,
                ticks: 0,
            });
            let mut scene = TitleScene::new(screen, &top, &bottom, &obj, &texts);
            let mut pad = hadron_sim::adventure::Pad::default();
            // Une partie neuve passe toujours par « appuie » : l'appui, puis l'ouverture.
            for k in 0..if has_save { 1 } else { 110 } {
                pad.read(if k == 20 { 1 } else { 0 }, 1);
                scene.tour(&mut pad, Touch::default(), 1, [0, 0]);
            }
            scene.bottom.image(0)
        };
        let menu: [Vec<u8>; 5] = std::array::from_fn(|n| photo(2, n as i32, true));
        let sub: [Vec<u8>; 3] = std::array::from_fn(|n| photo(3, n as i32, true));
        let new = photo(0, 0, false);
        // Le bouton `n`, sur la photo où le choix est `shift` plus loin.
        let pick = |n: usize, shift: usize| {
            if n < 5 {
                button(&menu[(n + shift) % 5], n)
            } else {
                button(&sub[(n - 5 + shift) % 3], n - 5)
            }
        };
        let [nintendo, noise, actimagine, notice] =
            crate::movie_scene::posters(&hadron_assets::load_company_logos(rom)?);
        let screen = TitleScreen::new(Start {
            mode: 0,
            record: [0, 0, 3],
            has_save: true,
            bright: [0, 0],
            white: false,
            ticks: 0,
        });
        let mut waiting = TitleScene::new(screen, &top, &bottom, &obj, &texts);
        let mut pad = hadron_sim::adventure::Pad::default();
        waiting.tour(&mut pad, Touch::default(), 1, [0, 0]);
        let (touch, corner) = HudSheet::placed(&waiting.touch_text(), 256);
        let touch = touch.padded(MARGIN as usize);
        // Les agrandir prend du temps : chacun sur son fil.
        let (logo, touch, logos) = std::thread::scope(|scope| {
            let logo = scope.spawn(|| logo.refined(LOGO_SCALE * FINE));
            let touch = scope.spawn(|| refined_letters(&touch));
            let logos = [&nintendo, &noise, &actimagine].map(|image| {
                scope.spawn(|| {
                    let (sheet, (x, y)) = HudSheet::placed(&ink_on_paper(image, false), 256);
                    // (Agrandi avec une marge de papier, puis le papier ôté.)
                    let around = sheet_of(image, (x, y), (sheet.width, sheet.height));
                    let fine = around.refined(FINE);
                    let fine = HudSheet {
                        rgba: ink_on_paper(&fine.rgba, true).concat(),
                        ..fine
                    };
                    (fine, (x as f32 - MARGIN, y as f32 - MARGIN))
                })
            });
            let done = "un agrandissement";
            (
                logo.join().expect(done),
                touch.join().expect(done),
                logos.map(|l| l.join().expect(done)),
            )
        });
        Ok(Self {
            logo,
            touch: (touch, (corner.0 as f32 - MARGIN, corner.1 as f32 - MARGIN)),
            logos,
            plain: std::array::from_fn(|n| pick(n, 1)),
            chosen: std::array::from_fn(|n| pick(n, 0)),
            grey: std::array::from_fn(|n| button(&new, n)),
            footer: texts.footer,
            notice: (notice_lines(&notice).iter())
                .map(|line| line.refined(NOTICE_SCALE * FINE))
                .collect(),
        })
    }
}

/// Le bouton `n` de l'écran du bas `image`, ses coins coupés transparents.
fn button(image: &[u8], n: usize) -> HudSheet {
    let (cx, cy) = hadron_sim::title::ENTRY_AT[n];
    let (w, h) = (if n < 3 { 176 } else { 104 }, 32);
    let (left, top) = (cx - w / 2, cy - h / 2);
    let rgba = (0..w * h).flat_map(|k| {
        let (x, y) = (k % w, k / w);
        let at = 4 * ((y + top) * 256 + x + left) as usize;
        let cut = x.min(w - 1 - x) + y.min(h - 1 - y) < 4;
        let a = if cut { 0 } else { 0xFF };
        [image[at], image[at + 1], image[at + 2], a]
    });
    HudSheet {
        rgba: rgba.collect(),
        width: w as usize,
        height: h as usize,
    }
    .enlarged(BUTTON_SCALE * FINE)
}

/// Les lignes d'un texte noir sur blanc (RGBA, 256 de large), coupées à ses rangées vides.
fn notice_lines(image: &[u8]) -> Vec<HudSheet> {
    let ink: Vec<[u8; 4]> = (image.as_chunks::<4>().0.iter())
        .map(|p| {
            let dark = 255 - p[0].max(p[1]).max(p[2]);
            [0, 0, 0, if dark < 0x20 { 0 } else { dark }]
        })
        .collect();
    let rows: Vec<&[[u8; 4]]> = ink.chunks(256).collect();
    let empty = |row: &[[u8; 4]]| row.iter().all(|p| p[3] == 0);
    rows.chunk_by(|a, b| empty(a) == empty(b))
        .map(|block| HudSheet::trimmed(block.concat().as_flattened(), 256))
        .filter(|sheet| sheet.width > 0)
        .collect()
}

/// La marge gardée autour d'une image qu'on agrandit, en pixels DS.
const MARGIN: f32 = 2.0;

/// Des lettres de couleur cernées d'un seul pixel noir, agrandies sans escaliers : leur silhouette
/// et leur couleur à part, l'une sur l'autre (ensemble, le lissage mangerait le cerne).
fn refined_letters(letters: &HudSheet) -> HudSheet {
    let only = |keep: fn(&[u8; 4]) -> [u8; 4]| {
        let rgba = letters.rgba.as_chunks::<4>().0.iter().flat_map(keep);
        HudSheet {
            rgba: rgba.collect(),
            ..letters.clone()
        }
        .refined(FINE)
    };
    let mut whole = only(|p| [0, 0, 0, p[3]]);
    let color = only(|p| if p[..3] == [0; 3] { [0; 4] } else { *p });
    let under = whole.rgba.as_chunks_mut::<4>().0.iter_mut();
    for (under, over) in under.zip(color.rgba.as_chunks::<4>().0) {
        let (a, b) = (f32::from(over[3]) / 255.0, f32::from(under[3]) / 255.0);
        let sum = a + b * (1.0 - a);
        if sum > 0.0 {
            let c = |i: usize| (f32::from(over[i]) * a / sum) as u8;
            *under = [c(0), c(1), c(2), (sum * 255.0 + 0.5) as u8];
        }
    }
    whole
}

/// L'encre d'une image au fond uni (la couleur de son premier point) : ce qu'il faut poser sur ce
/// papier pour la retrouver, opaque là où elle s'en écarte le plus. `soft` : une encre pâle est à
/// demi transparente (les contours lissés) ; sinon, tout ce qui n'est pas le papier est gardé.
fn ink_on_paper(image: &[u8], soft: bool) -> Vec<[u8; 4]> {
    let pixels = image.as_chunks::<4>().0;
    let paper = pixels[0].map(f32::from);
    (pixels.iter())
        .map(|p| {
            let c = p.map(f32::from);
            let far = |i: usize| (paper[i] - c[i]) / paper[i].max(1.0);
            let a = far(0).max(far(1)).max(far(2)).clamp(0.0, 1.0);
            if a < 0.02 {
                return [0; 4];
            }
            if !soft {
                return *p;
            }
            let ink = |i: usize| ((c[i] - paper[i] * (1.0 - a)) / a).clamp(0.0, 255.0) as u8;
            [ink(0), ink(1), ink(2), (a * 255.0 + 0.5) as u8]
        })
        .collect()
}

/// Le morceau de l'écran `image` (256 de large) au coin (x, y), de `w` × `h` pixels et sa marge
/// ([`MARGIN`]) ; hors de l'écran, la couleur de son premier point.
fn sheet_of(image: &[u8], (x, y): (usize, usize), (w, h): (usize, usize)) -> HudSheet {
    let pixels = image.as_chunks::<4>().0;
    let margin = MARGIN as usize;
    let (width, height) = (w + 2 * margin, h + 2 * margin);
    let rgba = (0..width * height).flat_map(|k| {
        let (px, py) = ((x + k % width).wrapping_sub(margin), y + k / width);
        let py = py.wrapping_sub(margin);
        if px < 256 && py < 192 {
            pixels[py * 256 + px]
        } else {
            pixels[0]
        }
    });
    HudSheet {
        rgba: rgba.collect(),
        width,
        height,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shade_goes_to_black_and_white() {
        for (level, wanted) in [(0, 100), (-16, 0), (16, 255), (-8, 50)] {
            let mut px = [100, 100, 100, 255];
            shade(&mut px, level);
            assert_eq!(px, [wanted, wanted, wanted, 255], "{level}");
        }
    }

    /// Le décor, les portes et les images du HUD sont tirés de la ROM : les portes fermées et le
    /// cube couvrent toute l'image, ouvertes elles l'ont quittée, le logo est détouré, chaque
    /// bouton change quand il est choisi.
    #[test]
    fn the_wide_title_is_cut_from_the_rom() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../rom/cra-usa.nds");
        let Ok(bytes) = std::fs::read(path) else {
            eprintln!("ROM absente : test ignoré.");
            return;
        };
        let rom = hadron_rom::Rom::from_bytes(bytes).expect("ROM");
        let a = TitleAssets::load(&rom).expect("écran-titre");
        let wide = TitleWide::new(&a);
        let screen = TitleScreen::new(Start {
            mode: 0,
            record: [0, 0, 3],
            has_save: true,
            bright: [0, 0],
            white: false,
            ticks: 0,
        });
        let mut scene = TitleScene::new(screen, &a.top, &a.bottom, &a.obj, &a.texts);
        let mut pad = hadron_sim::adventure::Pad::default();
        scene.tour(&mut pad, Touch::default(), 1, [0, 0]);
        let sprites = wide.sprites(&scene);
        let closed = scene.bottom.doors().expect("les portes fermées");
        let holes = (0..W * H).filter(|k| {
            let (x, y) = (k % W, k / W);
            (wide.door(&closed, x, y).or(wide.sprite(&sprites, x, y))).is_none()
        });
        assert_eq!(holes.count(), 0, "fermé, rien du décor ne se voit");
        assert!(wide.seen(&scene).is_none(), "ni du menu");
        let open = crate::title_scene::bottom_registers::SCROLL_TO.map(|(h, v)| (h >> 12, v >> 12));
        let left = (0..W * H).filter(|k| wide.door(&open, k % W, k / W).is_some());
        assert_eq!(left.count(), 0, "ouvertes, elles ont quitté l'image");
        let sheets = TitleSheets::load(&rom).expect("images");
        let solid = sheets.logo.rgba.as_chunks::<4>().0.iter();
        let solid = solid.filter(|p| p[3] == 255).count();
        let solid = solid as f32 / (LOGO_SCALE * FINE).powi(2);
        assert!((9e3..15e3).contains(&solid), "le logo : {solid} points");
        for n in 0..8 {
            assert!(
                sheets.plain[n].rgba != sheets.chosen[n].rgba,
                "le bouton {n}"
            );
        }
        assert!(
            sheets.grey[1].rgba != sheets.plain[1].rgba,
            "grisé sans partie"
        );
        assert_eq!(sheets.notice.len(), 3, "les trois lignes de l'avis");
        // Les logos, agrandis puis reposés sur leur papier, ont gardé leurs couleurs : la moyenne
        // de chacun, à un cran près.
        let posters = crate::movie_scene::posters(&a.logos);
        for (image, (sheet, _)) in posters.iter().zip(&sheets.logos) {
            let paper = f32::from(image[0]);
            let dark = |px: &[u8]| -> f32 {
                let points = px.as_chunks::<4>().0.iter();
                let sum = points.map(|p| {
                    let a = f32::from(p[3]) / 255.0;
                    (0..3).map(|i| (paper - f32::from(p[i])) * a).sum::<f32>()
                });
                sum.sum()
            };
            let (ds, fine) = (dark(image), dark(&sheet.rgba) / (FINE * FINE));
            assert!((ds - fine).abs() < 0.02 * ds, "{ds} contre {fine}");
        }
    }
}
