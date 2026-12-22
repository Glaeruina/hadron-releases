//! Les photos d'un film, sans fenêtre, et leur comparaison aux captures de BizHawk (Phase 9,
//! sous-étape 1, palier 0 : le banc de comparaison d'images).
//!
//! Image : deux photographes suivent la même pièce de théâtre. Le premier (BizHawk) photographie
//! l'écran de la DS à chaque image ; le second (nous) rejoue le même film pas à pas et
//! photographie notre écran. On pose les deux photos l'une sur l'autre, et chaque pixel qui ne
//! se recouvre pas est peint en rouge sur une troisième feuille.
//!
//! Le détail :
//! - nos photos sont faites à la taille de l'écran du haut (256 × 192), sans agrandissement ;
//! - les deux côtés sont comparés dans l'espace de couleur de la puce 3D : 6 bits par canal
//!   `[DS][SOURCE GBATEK]`. BizHawk agrandit chaque canal en 8 bits par `(v << 2) | (v >> 4)`
//!   (64 valeurs seulement par canal dans ses captures de l'écran du haut, mesuré sur
//!   `traces/load_trace_0600.png`) : `v >> 2` rend la valeur de la puce, sans perte ;
//! - on ne sait pas d'avance quelle capture montre la fin de quel pas (le jeu dessine un pas
//!   pendant que le suivant se calcule) : le banc essaie plusieurs décalages et garde le
//!   meilleur.

use std::path::Path;

use anyhow::Context;

use crate::animation::puppets_step;
use crate::film::film_training;
use crate::render::Renderer;
use crate::screen::{DS_HEIGHT, DS_WIDTH, Layout};
use crate::setup::Fight;
use hadron_difftest::Film;
use hadron_sim::training::Training;

/// Le format de nos photos : celui de la fenêtre (couleurs sRGB, 8 bits par canal).
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

/// Le photographe sans fenêtre : la carte graphique, le projecteur du combat (le même que celui
/// de la fenêtre) et la feuille de 256 × 192 où il pose l'image.
pub struct Photographer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    renderer: Renderer,
    sheet: wgpu::Texture,
}

impl Photographer {
    /// Prépare la carte graphique pour l'arène de `fight`.
    pub fn new(fight: &Fight) -> anyhow::Result<Self> {
        // Sans surface : la carte peint dans une image en mémoire, jamais à l'écran.
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let adapter = pollster::block_on(instance.request_adapter(&Default::default()))
            .context("aucune carte graphique")?;
        let (device, queue) = pollster::block_on(adapter.request_device(&Default::default()))?;
        let sheet = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("photo"),
            size: wgpu::Extent3d {
                width: DS_WIDTH,
                height: DS_HEIGHT,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            // Peinte par le rendu, puis copiée vers un tampon lisible.
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let renderer = Renderer::new(&device, FORMAT, &fight.arena);
        Ok(Self {
            device,
            queue,
            renderer,
            sheet,
        })
    }

    /// Pose `software`, l'image du rastériseur logiciel pour ce pas (ADR-0012), sur la feuille,
    /// et rend les pixels, 4 octets par pixel (rouge, vert, bleu, opacité), ligne par ligne
    /// depuis le haut.
    pub fn shoot(&self, training: &Training, software: Option<&[u8]>) -> Vec<u8> {
        let view = self.sheet.create_view(&Default::default());
        let mut encoder = self.device.create_command_encoder(&Default::default());
        self.renderer.render(
            &self.queue,
            &mut encoder,
            training,
            software,
            // La photo ne prend que l'écran du haut, à sa taille (256 × 192).
            None,
            Layout::TopOnly,
            &view,
            DS_WIDTH,
            DS_HEIGHT,
        );
        // La photocopie : une ligne de 256 × 4 = 1 024 octets, multiple de 256 comme wgpu
        // l'exige pour une copie vers un tampon.
        let row = DS_WIDTH * 4;
        let readback = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("photo lue"),
            size: u64::from(row * DS_HEIGHT),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        encoder.copy_texture_to_buffer(
            self.sheet.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &readback,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: None,
                },
            },
            self.sheet.size(),
        );
        self.queue.submit([encoder.finish()]);
        // La lecture est asynchrone : on la demande, puis on attend que la carte ait fini.
        readback
            .slice(..)
            .map_async(wgpu::MapMode::Read, |r| r.expect("lecture de la photo"));
        self.device
            .poll(wgpu::PollType::wait_indefinitely())
            .expect("attente de la carte");
        readback
            .slice(..)
            .get_mapped_range()
            .expect("tampon de la photo")
            .to_vec()
    }
}

/// Une de nos photos : le pas du film qu'elle montre (à sa fin), l'image de l'émulateur où ce
/// pas a commencé, et ses pixels (RGBA, 256 × 192).
pub struct Shot {
    pub step: usize,
    pub frame: u32,
    pub rgba: Vec<u8>,
}

/// Rejoue `film` dans le combat `fight`, comme la fenêtre en mode `--film` (même préparation,
/// mêmes tours, mêmes marionnettes), et remet chaque photo à `each` dès qu'elle est prise
/// (une photo par pas : elles ne restent pas toutes en mémoire).
pub fn film_shots(
    fight: Fight,
    film: &Film,
    mut each: impl FnMut(Shot) -> anyhow::Result<()>,
) -> anyhow::Result<()> {
    let photographer = Photographer::new(&fight)?;
    let Fight {
        mut actors,
        mut software,
        arena,
        params,
        ..
    } = fight;
    let mut training = film_training(film, &params)
        .with_terrain(arena.terrain.clone())
        .with_arena(arena.motion.clone())
        .with_poser(arena.poser.clone());
    let mut next = 0;
    while next < film.steps.len() {
        let enemy_before = training.target;
        // Un tour : le pas `next`, ou un tour sans pas pendant le ralenti du KO.
        let played = film.play_tick(next, &mut training);
        puppets_step(&mut actors, &training, enemy_before);
        if played {
            each(Shot {
                step: next,
                frame: film.steps[next].frame,
                // Le dessin fidèle, comme la fenêtre : l'image du rastériseur.
                rgba: {
                    let image = software.as_mut().map(|scene| scene.frame(&training));
                    photographer.shoot(&training, image.as_deref())
                },
            })?;
            next += 1;
        }
    }
    Ok(())
}

/// Un canal de couleur 8 bits ramené aux 6 bits de la puce 3D (`v >> 2` : exact pour les
/// captures de BizHawk, voir l'en-tête du module).
pub fn ds6(v: u8) -> u8 {
    v >> 2
}

/// L'écart entre deux images de 256 × 192, dans l'espace 6 bits de la puce.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Difference {
    /// Pixels dont au moins un canal diffère.
    pub differing: usize,
    /// Le plus grand écart d'un canal (de 0 à 63).
    pub max: u8,
}

impl Difference {
    /// La part des pixels qui diffèrent, en pour cent.
    pub fn percent(&self) -> f64 {
        100.0 * self.differing as f64 / f64::from(DS_WIDTH * DS_HEIGHT)
    }
}

/// Compare deux images RGBA de 256 × 192 (`game` : la capture du jeu, `ours` : notre photo),
/// canal par canal (rouge, vert, bleu ; l'opacité est ignorée).
pub fn compare(game: &[u8], ours: &[u8]) -> Difference {
    let mut difference = Difference::default();
    // `as_chunks::<4>()` découpe en pixels de 4 octets (le reste, vide ici, est ignoré).
    for (g, o) in game.as_chunks::<4>().0.iter().zip(ours.as_chunks::<4>().0) {
        // Le plus grand écart des trois canaux de ce pixel.
        let delta = (0..3)
            .map(|c| ds6(g[c]).abs_diff(ds6(o[c])))
            .max()
            .unwrap_or(0);
        if delta > 0 {
            difference.differing += 1;
            difference.max = difference.max.max(delta);
        }
    }
    difference
}

/// La planche de comparaison : capture du jeu, notre photo, et la carte des écarts côte à côte
/// (768 × 192). Sur la carte, un pixel identique est la capture du jeu assombrie et en gris ;
/// un pixel différent est rouge, d'autant plus vif que l'écart est grand.
pub fn sheet(game: &[u8], ours: &[u8]) -> Vec<u8> {
    let (w, h) = (DS_WIDTH as usize, DS_HEIGHT as usize);
    let mut out = vec![0u8; 3 * w * h * 4];
    for y in 0..h {
        for x in 0..w {
            let i = (y * w + x) * 4;
            let (g, o) = (&game[i..i + 4], &ours[i..i + 4]);
            let delta = (0..3)
                .map(|c| ds6(g[c]).abs_diff(ds6(o[c])))
                .max()
                .unwrap_or(0);
            let heat = if delta == 0 {
                // Gris sombre : la luminosité du pixel du jeu, divisée par 3.
                let grey = ((u16::from(g[0]) + u16::from(g[1]) + u16::from(g[2])) / 9) as u8;
                [grey, grey, grey, 255]
            } else {
                // Rouge de 96 (écart 1) à 255 (écart ≥ 16 sur 63).
                // Calcul en `u16` : 16 × 159 ne tient pas dans un `u8` (débordement).
                let red = 96 + u16::from(delta.min(16)) * 159 / 16;
                [red as u8, 0, 0, 255]
            };
            // Les trois panneaux sur la même ligne : jeu, nous, écarts.
            let row = y * 3 * w;
            for (panel, pixel) in [[g[0], g[1], g[2], 255], [o[0], o[1], o[2], 255], heat]
                .into_iter()
                .enumerate()
            {
                let j = (row + panel * w + x) * 4;
                out[j..j + 4].copy_from_slice(&pixel);
            }
        }
    }
    out
}

/// L'écran du haut d'une capture de BizHawk (256 × 384, les deux écrans l'un sous l'autre),
/// en RGBA ; `None` si le fichier n'existe pas.
pub fn read_game_capture(path: &Path) -> anyhow::Result<Option<Vec<u8>>> {
    if !path.exists() {
        return Ok(None);
    }
    let image = image::open(path)
        .with_context(|| format!("{} : capture illisible", path.display()))?
        .to_rgba8();
    anyhow::ensure!(
        image.width() == DS_WIDTH && image.height() >= DS_HEIGHT,
        "{} : {} × {} au lieu de 256 × 384",
        path.display(),
        image.width(),
        image.height()
    );
    // Les 192 premières lignes : l'écran du haut.
    let top = (DS_WIDTH * DS_HEIGHT * 4) as usize;
    Ok(Some(image.into_raw()[..top].to_vec()))
}

/// Enregistre une image RGBA de `width` × 192 en PNG.
pub fn save_png(path: &Path, rgba: &[u8], width: u32) -> anyhow::Result<()> {
    image::save_buffer(
        path,
        rgba,
        width,
        DS_HEIGHT,
        image::ExtendedColorType::Rgba8,
    )
    .with_context(|| format!("{} : PNG non écrit", path.display()))
}

/// Les décalages essayés entre l'image où un pas commence et la capture qui montre sa fin.
pub const OFFSETS: std::ops::RangeInclusive<i64> = -4..=8;

/// Le bilan d'un film comparé.
pub struct FilmReport {
    /// Pour chaque décalage essayé : captures trouvées, part moyenne des pixels qui diffèrent.
    pub by_offset: Vec<(i64, usize, f64)>,
    /// Pour chaque pas : son numéro, l'image où il commence, le décalage qui lui va le mieux
    /// (la capture la plus proche de notre photo), et l'écart avec cette capture.
    pub steps: Vec<StepMatch>,
}

/// Le meilleur accord d'un pas avec les captures du jeu.
#[derive(Clone, Copy, Debug)]
pub struct StepMatch {
    pub step: usize,
    pub frame: u32,
    pub offset: i64,
    pub difference: Difference,
}

/// Le chemin de la capture de BizHawk de l'image `frame` : `<against>_<frame>.png`
/// (`tools/bizhawk-lua/pickup_film.lua`, option `SHOTS`).
fn capture_path(against: &str, frame: i64) -> std::path::PathBuf {
    format!("{against}_{frame}.png").into()
}

/// Photographie chaque pas de `film` dans `out` (`step_NNNN.png`) ; avec `against` (début du
/// chemin des captures de BizHawk), compare aussi chaque photo aux captures des images
/// voisines ([`OFFSETS`]), garde pour chaque pas la plus proche, et écrit les planches
/// (`cmp_NNNN.png`) et le bilan (`report.txt` : pas, image, décalage, pixels qui diffèrent,
/// plus grand écart).
pub fn shoot_and_compare(
    fight: Fight,
    film: &Film,
    out: &Path,
    against: Option<&str>,
) -> anyhow::Result<Option<FilmReport>> {
    std::fs::create_dir_all(out).with_context(|| format!("{} : dossier", out.display()))?;
    // Les sommes par décalage : (captures trouvées, total des parts de pixels différents).
    let mut sums: Vec<(i64, usize, f64)> = OFFSETS.map(|d| (d, 0, 0.0)).collect();
    let mut steps = Vec::new();
    let mut text = String::from(
        "# pas;image;décalage;pixels différents;plus grand écart (sur 63)
",
    );
    film_shots(fight, film, |shot| {
        save_png(
            &out.join(format!("step_{:04}.png", shot.step)),
            &shot.rgba,
            DS_WIDTH,
        )?;
        let Some(against) = against else {
            return Ok(());
        };
        // Le meilleur accord de ce pas : (décalage, écart, capture).
        let mut best: Option<(i64, Difference, Vec<u8>)> = None;
        for (d, found, total) in &mut sums {
            let path = capture_path(against, i64::from(shot.frame) + *d);
            let Some(game) = read_game_capture(&path)? else {
                continue;
            };
            let difference = compare(&game, &shot.rgba);
            *found += 1;
            *total += difference.percent();
            if best
                .as_ref()
                .is_none_or(|(_, b, _)| difference.differing < b.differing)
            {
                best = Some((*d, difference, game));
            }
        }
        if let Some((offset, difference, game)) = best {
            text.push_str(&format!(
                "{};{};{offset};{};{}
",
                shot.step, shot.frame, difference.differing, difference.max
            ));
            save_png(
                &out.join(format!("cmp_{:04}.png", shot.step)),
                &sheet(&game, &shot.rgba),
                3 * DS_WIDTH,
            )?;
            steps.push(StepMatch {
                step: shot.step,
                frame: shot.frame,
                offset,
                difference,
            });
        }
        Ok(())
    })?;
    if against.is_none() {
        return Ok(None);
    }
    anyhow::ensure!(
        !steps.is_empty(),
        "aucune capture de BizHawk trouvée pour ce film"
    );
    std::fs::write(out.join("report.txt"), text)?;
    let by_offset = sums
        .into_iter()
        .map(|(d, found, total)| (d, found, if found > 0 { total / found as f64 } else { 0.0 }))
        .collect();
    Ok(Some(FilmReport { by_offset, steps }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Une image unie de 256 × 192.
    fn plain(rgb: [u8; 3]) -> Vec<u8> {
        [rgb[0], rgb[1], rgb[2], 255].repeat((DS_WIDTH * DS_HEIGHT) as usize)
    }

    #[test]
    fn bizhawk_widening_is_undone_exactly() {
        // Les 64 valeurs de la puce, agrandies comme BizHawk, reviennent toutes à l'identique.
        for v in 0..64u8 {
            assert_eq!(ds6((v << 2) | (v >> 4)), v);
        }
    }

    #[test]
    fn compare_counts_pixels_in_ds_space() {
        let game = plain([0, 65, 255]);
        // 64 et 65 sont la même valeur de la puce (16) : aucun écart.
        assert_eq!(compare(&game, &plain([0, 64, 255])), Difference::default());
        // Un pixel changé de 2 crans sur le bleu (63 → 61).
        let mut ours = game.clone();
        ours[2] = 247;
        let d = compare(&game, &ours);
        assert_eq!((d.differing, d.max), (1, 2));
    }

    #[test]
    fn sheet_puts_three_panels_side_by_side() {
        let (game, ours) = (plain([200, 0, 0]), plain([0, 0, 200]));
        let out = sheet(&game, &ours);
        assert_eq!(out.len(), (3 * DS_WIDTH * DS_HEIGHT * 4) as usize);
        let at = |x: usize| &out[x * 4..x * 4 + 4];
        assert_eq!(at(0), [200, 0, 0, 255]); // le jeu
        assert_eq!(at(256), [0, 0, 200, 255]); // nous
        assert_eq!(at(512), [255, 0, 0, 255]); // écart de 50 crans : rouge vif
    }
}
