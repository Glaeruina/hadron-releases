//! Les logos du démarrage et les films VX dans le client (EXP-068, partie g5).
//!
//! Image : la logique (quand avancer, les luminosités) vient de `hadron_sim::movie` ; ici, on
//! pose ce qu'elle demande dans la mémoire vidéo d'une DS imitée (`hadron_raster::engine2d`),
//! avec les registres que le jeu écrit, et le moteur 2D fait l'image.
//!
//! Fiche : `docs/re/systems/movie-player.md`.

use hadron_assets::{CompanyLogos, FilmFiles, LogoArt, MovieOverlayArt, company_layout};
use hadron_formats::{VxDecoder, VxFilm, VxTables};
use hadron_raster::engine2d::{Affine, Engine, Memory, Registers, Unit};
use hadron_sim::movie::{Logo, Logos, MoviePlayer, MovieTour};

use crate::cell_anim::CellAnimation;
use crate::hud2d::Oam;
use crate::system_scene::master_bright;

/// Taille d'une banque de mémoire des fonds (128 Kio).
const BANK: usize = 0x2_0000;

/// Une image du moteur 2D : un seul fond, sans sprites ni palettes étendues.
fn draw(unit: Unit, registers: Registers, palette: &[u8], bg_vram: &[u8]) -> Vec<u8> {
    Engine {
        unit,
        enabled: true,
        registers,
        memory: Memory {
            palette,
            oam: &[],
            bg_vram,
            obj_vram: &[],
            bg_ext_palettes: &[],
            obj_ext_palettes: &[],
        },
        layer3d: None,
    }
    .draw()
    .to_rgba8()
}

/// Un fond des logos posé dans une mémoire neuve : (palette standard, mémoire des fonds).
fn placed(art: &LogoArt, tiles_at: usize, map_at: usize) -> (Vec<u8>, Vec<u8>) {
    let (mut palette, mut vram) = (vec![0; 0x400], vec![0; BANK]);
    art.place(&mut vram, &mut palette, tiles_at, map_at);
    (palette, vram)
}

/// Les logos : la machine du jeu, et les fonds posés (le haut change de logo en route).
pub struct LogosScene {
    logos: Logos,
    art: CompanyLogos,
    top: (Vec<u8>, Vec<u8>),
    bottom: (Vec<u8>, Vec<u8>),
}

impl LogosScene {
    pub fn new(art: &CompanyLogos) -> Self {
        use company_layout::*;
        Self {
            logos: Logos::new(),
            top: placed(&art.nintendo, TOP_TILES_AT, TOP_MAP_AT),
            bottom: placed(&art.esrb, BOTTOM_TILES_AT, BOTTOM_MAP_AT),
            art: art.clone(),
        }
    }

    /// Un tour (une image) ; rend vrai quand les logos sont finis.
    pub fn tour(&mut self) -> bool {
        let before = self.logos.logo();
        let done = self.logos.tour();
        if self.logos.logo() != before {
            // `NNSi_G2dBGLoadElements` : le logo suivant, posé par-dessus le précédent.
            let art = match self.logos.logo() {
                Logo::Nintendo => &self.art.nintendo,
                Logo::Noise => &self.art.noise,
                Logo::Actimagine => &self.art.actimagine,
            };
            let (palette, vram) = &mut self.top;
            art.place(
                vram,
                palette,
                company_layout::TOP_TILES_AT,
                company_layout::TOP_MAP_AT,
            );
        }
        done
    }

    /// Les deux écrans (RGBA, 256 × 192) : affichage des graphismes (`DISPCNT` bit 16), mode 0,
    /// BG1 seul (bit 9).
    pub fn images(&self) -> (Vec<u8>, Vec<u8>) {
        self.images_at(self.logos.brightness())
    }

    /// Au large (13.6, maquette L1) : le papier blanc des logos sur toute l'image ; le logo et
    /// l'avis, agrandis sans escaliers, sont posés par le HUD ([`Self::hud_values`]).
    pub fn wide_shots(&self) -> crate::garage_scene::Shots {
        let (top, bottom) = self.images();
        let wide = top[..4].repeat(342 * 192);
        ((wide, bottom), [None, None])
    }

    pub fn hud_values(&self) -> crate::garage_hud::GarageHudValues {
        use crate::garage_hud::{GarageHudValues, OpeningValues};
        let opening = OpeningValues::Logos {
            logo: self.logos.logo() as usize,
            bright: self.logos.brightness(),
        };
        GarageHudValues {
            opening: Some(opening),
            light: 1.0,
            ..Default::default()
        }
    }

    fn images_at(&self, [top, bottom]: [i8; 2]) -> (Vec<u8>, Vec<u8>) {
        let registers = |control: u16, level: i8| Registers {
            dispcnt: 0x1_0000 | 0x200,
            bgcnt: [0, control, 0, 0],
            master_bright: master_bright(i32::from(level)),
            ..Registers::default()
        };
        (
            draw(
                Unit::A,
                registers(company_layout::TOP_BG1_CONTROL, top),
                &self.top.0,
                &self.top.1,
            ),
            draw(
                Unit::B,
                registers(company_layout::BOTTOM_BG1_CONTROL, bottom),
                &self.bottom.0,
                &self.bottom.1,
            ),
        )
    }
}

/// Les trois logos dans l'ordre de [`Logo`], puis l'avis, chacun sur son écran (RGBA, 256 × 192).
pub(crate) fn posters(art: &CompanyLogos) -> [Vec<u8>; 4] {
    use company_layout::*;
    let top = |art: &LogoArt| {
        let (palette, vram) = placed(art, TOP_TILES_AT, TOP_MAP_AT);
        (Unit::A, TOP_BG1_CONTROL, palette, vram)
    };
    let (palette, vram) = placed(&art.esrb, BOTTOM_TILES_AT, BOTTOM_MAP_AT);
    let notice = (Unit::B, BOTTOM_BG1_CONTROL, palette, vram);
    [
        top(&art.nintendo),
        top(&art.noise),
        top(&art.actimagine),
        notice,
    ]
    .map(|(unit, control, palette, vram)| {
        let registers = Registers {
            dispcnt: 0x1_0000 | 0x200,
            bgcnt: [0, control, 0, 0],
            ..Registers::default()
        };
        draw(unit, registers, &palette, &vram)
    })
}

/// Un écran d'un film : sa bande, son décodeur, et l'image affichée (en mémoire des fonds).
struct Reel {
    bytes: Vec<u8>,
    decoder: VxDecoder,
    /// La mémoire des fonds : l'image en RGB555 (512 octets par ligne, bit 15 = visible).
    vram: Vec<u8>,
}

/// L'incrustation (`MovieOverlayLoad`, `MovieOverlayDraw`) : les boutons tactiles des films de
/// l'histoire, sprites de l'écran du bas.
struct Overlay {
    art: MovieOverlayArt,
    /// Une animation par bouton (`CellAnimArrayCreate`, vitesse 4,0 : `AnimCellSetSpeedAll`),
    /// allumée tant que le bouton est montré (mot `+8`).
    anims: Vec<CellAnimation>,
    oam: Oam,
    /// La mémoire des sprites du bas (les tuiles au début, en 1D) et ses palettes étendues
    /// (`plt.NCLR` à la place 0).
    obj: Vec<u8>,
    ext: Vec<u8>,
}

/// Un film qui joue : le lecteur du jeu et ses deux écrans.
pub struct MovieScene {
    player: MoviePlayer,
    reels: [Reel; 2],
    tables: VxTables,
    /// Le numéro du film (9 l'ouverture, 3 la démo).
    pub number: u32,
    overlay: Option<Overlay>,
}

impl MovieScene {
    /// Un film neuf (`MoviePlayerRun` : 3 la démo est sautable, 9 l'ouverture ne l'est pas) ;
    /// `None` si une de ses bandes ne s'ouvre pas. `skippable` : le 4ᵉ argument de
    /// `MoviePlayerRun` (0 pour les films de l'histoire, qui attendent leurs boutons).
    pub fn new(film: &FilmFiles, tables: &VxTables, skippable: u32) -> Option<Self> {
        let reel = |bytes: &[u8]| -> Option<(Reel, u32)> {
            let header = VxFilm::parse(bytes).ok()?.header;
            let reel = Reel {
                bytes: bytes.to_vec(),
                decoder: VxDecoder::new(&header, tables),
                vram: vec![0; BANK],
            };
            Some((reel, header.frame_count))
        };
        let ((top, frames), (bottom, _)) = (reel(&film.top)?, reel(&film.bottom)?);
        Some(Self {
            player: MoviePlayer::new(film.number, skippable, frames),
            reels: [top, bottom],
            tables: tables.clone(),
            number: film.number,
            overlay: None,
        })
    }

    /// Le film d'ouverture, avant l'écran-titre.
    pub fn opening(&self) -> bool {
        self.number == hadron_sim::movie::OPENING_FILM
    }

    /// Le film avec son incrustation (les boutons des films de l'histoire).
    pub fn with_overlay(mut self, art: &MovieOverlayArt) -> Self {
        let mut obj = vec![0; BANK];
        obj[..art.tiles.len()].copy_from_slice(&art.tiles);
        let mut ext = vec![0; 0x2000];
        ext[..art.palette.len().min(0x2000)]
            .copy_from_slice(&art.palette[..art.palette.len().min(0x2000)]);
        let anims = art
            .sequences
            .iter()
            .take(3)
            .map(|s| {
                let mut a = CellAnimation::new(s);
                a.speed = 0x4000;
                a
            })
            .collect();
        self.overlay = Some(Overlay {
            art: art.clone(),
            anims,
            oam: Oam::default(),
            obj,
            ext,
        });
        self
    }

    /// Un tour (4 images d'écran). `pressed` : les touches pressées (masque de la DS) ;
    /// `touch` : le stylet posé, et sa place sur l'écran du bas.
    pub fn tour(&mut self, pressed: u16, touch: Option<(i32, i32)>) -> MovieTour {
        let tour = self.player.tour(pressed, touch);
        // `MovieOverlayDraw` après le pas : les boutons montrés à leur place, décalés ; puis,
        // après l'envoi de l'OAM, `AnimCellAdvanceAll` (les montrés avancent de 4,0).
        if let Some(o) = self.overlay.as_mut() {
            let (dx, dy) = self.player.offset;
            o.oam.begin(4, 0x7C);
            for (k, anim) in o.anims.iter_mut().enumerate() {
                anim.active = self.player.buttons.get(k).copied().unwrap_or(false);
                if !anim.active {
                    continue;
                }
                let p = anim.placement;
                if let Some(cell) = o.art.cells.cells.get(usize::from(p.cell)) {
                    o.oam
                        .draw_cell(cell, dx + i32::from(p.x), dy + i32::from(p.y));
                }
            }
            o.oam.finish();
            for anim in &mut o.anims {
                anim.step(0x1000);
            }
        }
        if tour.advance {
            let k = self.player.frame_index() as usize - 1;
            for reel in &mut self.reels {
                let Ok(film) = VxFilm::parse(&reel.bytes) else {
                    continue;
                };
                let Some(video) = film.frames().get(k) else {
                    continue;
                };
                if reel.decoder.decode_frame(video).is_err() {
                    continue;
                }
                // `VxFrameToRgb555` vers le bitmap du BG2, puis la copie en octets.
                let (luma, chroma) = reel.decoder.picture();
                let mut pixels = vec![0u16; 256 * 192];
                self.tables.to_rgb555(luma, chroma, 256, 192, &mut pixels);
                for (i, p) in pixels.iter().enumerate() {
                    reel.vram[2 * i..2 * i + 2].copy_from_slice(&p.to_le_bytes());
                }
            }
        }
        tour
    }

    /// Le film d'ouverture au large (13.6), sur 342 colonnes : l'écran du haut au milieu, et de
    /// chaque côté des flammes de l'écran du bas, qui ne montre qu'elles, fondues avec les siennes
    /// (le logo n'y passe pas). Aux images où le logo arrive de face ou éclate en lumière et
    /// touche les bords, l'écran du haut entier est agrandi à la place.
    pub fn wide_shots(&self) -> crate::garage_scene::Shots {
        const W: usize = 342;
        const SIDE: i32 = 43;
        /// La largeur du fondu entre les deux (le logo commence à 20 pixels du bord).
        const MIX: i32 = 16;
        let (top, bottom) = self.images();
        let pixels = top.as_chunks::<4>().0;
        let at = |x: i32, y: i32| pixels[(y.clamp(0, 191) * 256 + x.clamp(0, 255)) as usize];
        let flames = bottom.as_chunks::<4>().0;
        let zoomed = matches!(self.player.frame_index(), 12..=15 | 24..);
        let mut wide = Vec::with_capacity(4 * W * 192);
        for y in 0..192 {
            for x in 0..W as i32 {
                if !zoomed {
                    // (Les flammes du bas sont souvent celles du haut : prises ailleurs dans la
                    // largeur, elles ne se répètent pas à côté d'elles-mêmes.)
                    let x = x - SIDE;
                    let under = flames[(y * 256 + (x + 128).rem_euclid(256)) as usize];
                    let inside = x.min(255 - x);
                    let t = ((inside as f32 + 0.5) / MIX as f32).clamp(0.0, 1.0);
                    let over = at(x, y);
                    wide.extend([0, 1, 2, 3].map(|c| {
                        (f32::from(over[c]) * t + f32::from(under[c]) * (1.0 - t) + 0.5) as u8
                    }));
                    continue;
                }
                let k = 256.0 / W as f32;
                let u = (x as f32 + 0.5) * k - 0.5;
                let v = 96.0 + (y as f32 - 95.5) * k - 0.5;
                let (fu, fv) = (u.floor(), v.floor());
                let (tu, tv) = (u - fu, v - fv);
                let (x, y) = (fu as i32, fv as i32);
                let near = [at(x, y), at(x + 1, y), at(x, y + 1), at(x + 1, y + 1)];
                let weights = [
                    (1.0 - tu) * (1.0 - tv),
                    tu * (1.0 - tv),
                    (1.0 - tu) * tv,
                    tu * tv,
                ];
                wide.extend([0, 1, 2, 3].map(|c| {
                    let mixed = near.iter().zip(weights).map(|(p, w)| f32::from(p[c]) * w);
                    (mixed.sum::<f32>() + 0.5) as u8
                }));
            }
        }
        ((wide, bottom), [None, None])
    }

    /// Un film de l'histoire au large : ses deux écrans prêts à être réunis en une seule image
    /// ([`crate::screen::View::FILM`]), à la même luminosité (la console fond le bas un cran à part)
    /// et leur jonction effacée ([`join`]).
    pub fn joined(&self) -> (Vec<u8>, Vec<u8>) {
        let [top, _] = self.player.brightness();
        let (mut top, mut bottom) = self.images_at([top, top]);
        join(&mut top, &mut bottom);
        (top, bottom)
    }

    /// Les deux écrans (RGBA) : mode 5, BG2 bitmap en couleurs directes (`BG2CNT` = `0x4084`),
    /// matrice identité, la palette à 0 (le fond noir) ; la luminosité du lecteur.
    pub fn images(&self) -> (Vec<u8>, Vec<u8>) {
        self.images_at(self.player.brightness())
    }

    fn images_at(&self, [top, bottom]: [i8; 2]) -> (Vec<u8>, Vec<u8>) {
        let identity = Affine {
            pa: 0x100,
            pd: 0x100,
            ..Affine::default()
        };
        let registers = |level: i8| Registers {
            dispcnt: 0x1_0000 | 0x400 | 5,
            bgcnt: [0, 0, 0x4084, 0],
            affine: [identity, identity],
            master_bright: master_bright(i32::from(level)),
            ..Registers::default()
        };
        let palette = [0u8; 0x400];
        let bottom_image = match &self.overlay {
            // `MoviePlayerRun` : le bas en mode 5, les fonds 2 et 3 et les sprites (1D,
            // palettes étendues) `[CRA][CONFIRMÉ EXP-073 : DISPCNT 0x80211C15 relevé]`.
            Some(o) => {
                let oam = o.oam.to_bytes();
                Engine {
                    unit: Unit::B,
                    enabled: true,
                    registers: Registers {
                        dispcnt: 0x8021_1C15,
                        bgcnt: [0x091C, 0xC089, 0x4084, 0x089B],
                        ..registers(bottom)
                    },
                    memory: Memory {
                        palette: &palette,
                        oam: &oam,
                        bg_vram: &self.reels[1].vram,
                        obj_vram: &o.obj,
                        bg_ext_palettes: &[],
                        obj_ext_palettes: &o.ext,
                    },
                    layer3d: None,
                }
                .draw()
                .to_rgba8()
            }
            None => draw(Unit::B, registers(bottom), &palette, &self.reels[1].vram),
        };
        (
            draw(Unit::A, registers(top), &palette, &self.reels[0].vram),
            bottom_image,
        )
    }
}

/// Efface la jonction des deux moitiés d'un film (256 × 192, RGBA). La vidéo de chaque écran est
/// compressée à part : d'un côté à l'autre, la même couleur diffère d'un rien, sur toute la largeur.
///
/// Image : deux feuilles d'un même papier peint, d'un bain à peine différent ; on fond la teinte de
/// l'une dans l'autre sur quelques centimètres. Un vrai contour du dessin (un écart plus franc que
/// [`EDGE`]) n'est pas touché.
fn join(top: &mut [u8], bottom: &mut [u8]) {
    /// Les lignes retouchées de chaque côté.
    const LINES: usize = 6;
    /// L'écart (sur 255) à partir duquel c'est un contour du dessin.
    const EDGE: f32 = 14.0;
    let (w, h) = (256usize, 192usize);
    // La couleur moyenne de deux lignes autour d'une colonne (le tramage du jeu s'y annule).
    let mean = |pixels: &[u8], y: usize, x: usize, c: usize| -> f32 {
        let (from, to) = (x.saturating_sub(3), (x + 4).min(w));
        let sum: u32 = (y..y + 2)
            .flat_map(|y| (from..to).map(move |x| 4 * (y * w + x) + c))
            .map(|i| u32::from(pixels[i]))
            .sum();
        sum as f32 / (2 * (to - from)) as f32
    };
    let mut steps = vec![[0.0f32; 3]; w];
    for (x, step) in steps.iter_mut().enumerate() {
        for (c, step) in step.iter_mut().enumerate() {
            let (near_up, far_up) = (mean(top, h - 2, x, c), mean(top, h - 6, x, c));
            let (near_down, far_down) = (mean(bottom, 0, x, c), mean(bottom, 4, x, c));
            // Ce que le dégradé du dessin explique déjà, d'une moitié à l'autre.
            let slope = ((near_up - far_up) + (far_down - near_down)) / 8.0;
            let gap = near_down - near_up - 2.0 * slope;
            *step = gap * (2.0 - 2.0 * gap.abs() / EDGE).clamp(0.0, 1.0);
        }
    }
    for k in 0..LINES {
        let share = 0.5 * (1.0 - (k as f32 + 0.5) / LINES as f32);
        for (x, step) in steps.iter().enumerate() {
            for (c, step) in step.iter().enumerate() {
                let add = |pixels: &mut [u8], y: usize, v: f32| {
                    let p = &mut pixels[4 * (y * w + x) + c];
                    *p = (f32::from(*p) + v).round().clamp(0.0, 255.0) as u8;
                };
                add(top, h - 1 - k, step * share);
                add(bottom, k, -step * share);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Deux moitiés d'un même dégradé, la seconde un peu plus claire : plus de marche au milieu ;
    /// un vrai contour reste tel quel, et le reste de l'image n'est pas touché.
    #[test]
    fn the_two_halves_of_a_film_join() {
        let half = |at: &dyn Fn(usize) -> u8| -> Vec<u8> {
            (0..192)
                .flat_map(|y| [at(y), at(y), at(y), 255].repeat(256))
                .collect()
        };
        let line = |pixels: &[u8], y: usize| i32::from(pixels[4 * (y * 256 + 100)]);
        let (mut top, mut bottom) = (half(&|y| (y / 4) as u8), half(&|y| (48 + y / 4 + 6) as u8));
        let (top_before, bottom_before) = (top.clone(), bottom.clone());
        join(&mut top, &mut bottom);
        assert!(line(&bottom, 0) - line(&top, 191) <= 2, "la marche");
        assert_eq!(top[..4 * 256 * 186], top_before[..4 * 256 * 186]);
        assert_eq!(bottom[4 * 256 * 6..], bottom_before[4 * 256 * 6..]);
        let (mut top, mut bottom) = (half(&|_| 40), half(&|_| 90));
        join(&mut top, &mut bottom);
        assert_eq!((line(&top, 191), line(&bottom, 0)), (40, 90), "le contour");
    }
}
