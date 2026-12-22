//! `hadron bg2d` : les fichiers 2D d'une archive (ou un seul fichier), décrits puis
//! exportés en PNG.
//!
//! Une archive 2D range ensemble cartes (NSCR), tuiles (NCGR), palettes (NCLR), cellules
//! (NCER) et animations (NANR). Les fichiers ne disent pas lesquels vont ensemble : on les
//! assortit par leurs **noms** (`cell2.NCER` ↔ `char2.NCGR`, `bg_screen.NSCR` ↔
//! `bg_char.NCGR`), règle d'inspection affichée à chaque fois et remplaçable par `--char`
//! et `--plt`.

use std::path::Path;

use anyhow::{Context, bail};
use hadron_formats::{
    CellBank, FrameElement, Palette, Picture, Tiles, read_animation_bank, read_cell_bank,
    read_palette, read_screen, read_tiles, render_cell, render_screen, render_tile_sheet,
};
use hadron_rom::{LZ10_MAGIC, NARC_MAGIC, Narc, Rom, decompress_lz10_strict};

/// Un fichier en clair : son nom (dans l'archive) et ses octets.
struct Named {
    name: String,
    data: Vec<u8>,
}

impl Named {
    /// Le nom sans extension : `cell2.NCER` → `cell2`.
    fn stem(&self) -> &str {
        self.name
            .rsplit('/')
            .next()
            .unwrap_or(&self.name)
            .split('.')
            .next()
            .unwrap_or("")
    }

    /// La signature à l'endroit (`NCLR`…), lue à l'envers dans le fichier.
    fn kind(&self) -> Option<[u8; 4]> {
        let m = self.data.get(..4)?;
        Some([m[3], m[2], m[1], m[0]])
    }
}

/// Options d'assortiment : un NCGR et un NCLR imposés (nom dans l'archive, ou chemin ROM).
pub struct Overrides<'a> {
    pub char: Option<&'a str>,
    pub plt: Option<&'a str>,
}

/// Décrit les fichiers 2D de `path` et, avec `png`, les écrit en images.
pub fn run(
    rom: &Rom,
    path: &str,
    png: Option<&Path>,
    overrides: &Overrides<'_>,
) -> anyhow::Result<()> {
    let files = open_files(rom, path)?;
    if let Some(dir) = png {
        std::fs::create_dir_all(dir)
            .with_context(|| format!("{} : création impossible", dir.display()))?;
    }
    let tiles_files: Vec<&Named> = files.iter().filter(|f| is(f, b"NCGR")).collect();
    let palette_files: Vec<&Named> = files.iter().filter(|f| is(f, b"NCLR")).collect();
    let mut written = 0;

    for file in &files {
        let Some(kind) = file.kind() else { continue };
        match &kind {
            b"NCLR" => {
                let p = read_palette(&file.data).with_context(|| file.name.clone())?;
                println!(
                    "{} : NCLR {:?}, {} couleurs ({} palettes), étendu {}, PCMP {:?}",
                    file.name,
                    p.depth,
                    p.colors.len(),
                    p.count(),
                    p.extended,
                    p.slots
                );
            }
            b"NCGR" => {
                let t = read_tiles(&file.data).with_context(|| file.name.clone())?;
                println!(
                    "{} : NCGR {:?} {:?}, {} tuiles, dimensions {:?} × {:?}, mappage {:?} ({:#X}), CPOS {:?}",
                    file.name,
                    t.depth,
                    t.format,
                    t.tile_count(),
                    t.width,
                    t.height,
                    t.obj_mapping(),
                    t.mapping_word,
                    t.position
                );
                if let Some(dir) = png {
                    let (palette, palette_name) =
                        choose_palette(rom, file, &palette_files, overrides)?;
                    let columns = t.width.map_or(16, usize::from);
                    let sheet = render_tile_sheet(&t, &palette, 0, columns);
                    let out = dir.join(format!("{}_tiles.png", file.stem()));
                    if save(&sheet, &out)? {
                        println!("  → {} (palette 0 de {palette_name})", out.display());
                        written += 1;
                    }
                }
            }
            b"NSCR" => {
                let s = read_screen(&file.data).with_context(|| file.name.clone())?;
                println!(
                    "{} : NSCR {}×{} {:?} {:?}, palettes étendues {}",
                    file.name, s.width, s.height, s.depth, s.format, s.extended_palettes
                );
                if let Some(dir) = png {
                    let (tiles, tiles_name) = choose_tiles(rom, file, &tiles_files, overrides)?;
                    let (palette, palette_name) =
                        choose_palette(rom, file, &palette_files, overrides)?;
                    let picture = render_screen(&s, &tiles, &palette)?;
                    let out = dir.join(format!("{}.png", file.stem()));
                    if save(&picture, &out)? {
                        println!(
                            "  → {} (tuiles {tiles_name}, palette {palette_name}, {} couleurs manquantes)",
                            out.display(),
                            picture.missing_colors
                        );
                        written += 1;
                    }
                }
            }
            b"NCER" => {
                let bank = read_cell_bank(&file.data).with_context(|| file.name.clone())?;
                println!(
                    "{} : NCER {} cellules, mappage {:?}, noms des séquences (LABL) {:?}",
                    file.name,
                    bank.cells.len(),
                    bank.mapping,
                    bank.labels
                );
                if let Some(dir) = png {
                    let (tiles, tiles_name) = choose_tiles(rom, file, &tiles_files, overrides)?;
                    let (palette, palette_name) =
                        choose_palette(rom, file, &palette_files, overrides)?;
                    println!("  tuiles {tiles_name}, palette {palette_name}");
                    written += write_cells(&bank, &tiles, &palette, file.stem(), dir)?;
                }
            }
            b"NANR" => {
                let a = read_animation_bank(&file.data).with_context(|| file.name.clone())?;
                println!(
                    "{} : NANR {} séquences, étiquettes {:?}",
                    file.name,
                    a.sequences.len(),
                    a.labels
                );
                for (i, s) in a.sequences.iter().enumerate() {
                    let frames: Vec<String> = s
                        .frames
                        .iter()
                        .map(|f| match f.element {
                            // Avec rotation, échelles et place : « cellule×durée[x,y r s sx/sy] ».
                            FrameElement::Srt { cell, srt } => format!(
                                "{cell}×{}[{},{} r{:#x} s{:#x}/{:#x}]",
                                f.duration, srt.x, srt.y, srt.rotation, srt.scale_x, srt.scale_y
                            ),
                            FrameElement::Translation { cell, x, y } => {
                                format!("{cell}×{}[{x},{y}]", f.duration)
                            }
                            FrameElement::Index { cell } => format!("{cell}×{}", f.duration),
                        })
                        .collect();
                    println!(
                        "  séquence {i:>3} {:?} {:?} : cellule×durée {}",
                        s.element,
                        s.play_mode,
                        frames.join(" ")
                    );
                }
            }
            other => println!(
                "{} : {} (non décodé)",
                file.name,
                String::from_utf8_lossy(other)
            ),
        }
    }
    if let Some(dir) = png {
        println!("{written} PNG écrits dans {}", dir.display());
    }
    Ok(())
}

/// Les fichiers de `path` : ceux de l'archive NARC, ou le fichier seul.
fn open_files(rom: &Rom, path: &str) -> anyhow::Result<Vec<Named>> {
    let data = crate::plain_file(rom, path)?;
    if !data.starts_with(NARC_MAGIC) {
        return Ok(vec![Named {
            name: path.to_owned(),
            data,
        }]);
    }
    let narc = Narc::from_bytes(data).with_context(|| format!("{path} : archive illisible"))?;
    Ok(narc
        .files()
        .map(|f| Named {
            name: f.path.to_owned(),
            data: unwrap_lz10(f.data),
        })
        .collect())
}

/// Les octets en clair d'un fichier d'archive (décompressé s'il est en LZ10).
fn unwrap_lz10(data: &[u8]) -> Vec<u8> {
    if data.first() == Some(&LZ10_MAGIC)
        && let Ok(plain) = decompress_lz10_strict(data)
    {
        return plain;
    }
    data.to_vec()
}

fn is(file: &Named, kind: &[u8; 4]) -> bool {
    file.kind().as_ref() == Some(kind)
}

/// Ressemblance de deux noms, pour assortir les fichiers : début commun, même numéro final
/// (`cell2` ↔ `char2`), même famille « bg » ou non. Règle d'inspection, sans preuve.
fn likeness(a: &str, b: &str) -> usize {
    let prefix = a.chars().zip(b.chars()).take_while(|(x, y)| x == y).count();
    let digits = |s: &str| -> String {
        s.chars()
            .rev()
            .take_while(char::is_ascii_digit)
            .collect::<String>()
    };
    // Deux noms sans numéro comptent comme « même numéro » (`cell` ↔ `char`).
    let same_digits = digits(a) == digits(b);
    let same_family = a.starts_with("bg") == b.starts_with("bg");
    prefix + if same_digits { 3 } else { 0 } + if same_family { 5 } else { 0 }
}

/// Le candidat dont le nom ressemble le plus à celui de `file`.
fn closest<'a>(file: &Named, candidates: &[&'a Named]) -> Option<&'a Named> {
    candidates
        .iter()
        .copied()
        .max_by_key(|c| likeness(file.stem(), c.stem()))
}

/// Un fichier imposé : d'abord un nom dans l'archive, sinon un chemin dans la ROM.
fn forced(rom: &Rom, name: &str, candidates: &[&Named]) -> anyhow::Result<(Vec<u8>, String)> {
    if let Some(found) = candidates.iter().find(|c| c.name == name) {
        return Ok((found.data.clone(), found.name.clone()));
    }
    Ok((crate::plain_file(rom, name)?, name.to_owned()))
}

fn choose_tiles(
    rom: &Rom,
    file: &Named,
    candidates: &[&Named],
    overrides: &Overrides<'_>,
) -> anyhow::Result<(Tiles, String)> {
    let (data, name) = match overrides.char {
        Some(name) => forced(rom, name, candidates)?,
        None => match closest(file, candidates) {
            Some(c) => (c.data.clone(), c.name.clone()),
            None => bail!("{} : aucun NCGR à côté ; donner --char", file.name),
        },
    };
    Ok((read_tiles(&data).with_context(|| name.clone())?, name))
}

fn choose_palette(
    rom: &Rom,
    file: &Named,
    candidates: &[&Named],
    overrides: &Overrides<'_>,
) -> anyhow::Result<(Palette, String)> {
    let (data, name) = match overrides.plt {
        Some(name) => forced(rom, name, candidates)?,
        None => match closest(file, candidates) {
            Some(c) => (c.data.clone(), c.name.clone()),
            None => bail!("{} : aucun NCLR à côté ; donner --plt", file.name),
        },
    };
    Ok((read_palette(&data).with_context(|| name.clone())?, name))
}

/// Écrit chaque cellule non vide en `<stem>_<n°>[_<étiquette>].png` ; rend leur nombre.
fn write_cells(
    bank: &CellBank,
    tiles: &Tiles,
    palette: &Palette,
    stem: &str,
    dir: &Path,
) -> anyhow::Result<usize> {
    let mut written = 0;
    let mut missing = 0;
    for i in 0..bank.cells.len() {
        let cell = render_cell(bank, i, tiles, palette)?;
        missing += cell.picture.missing_colors;
        // Pas d'étiquette dans le nom : le bloc LABL nomme les séquences du NANR, pas les
        // cellules (voir `CellBank::labels`).
        let out = dir.join(format!("{stem}_{i:03}.png"));
        if save(&cell.picture, &out)? {
            written += 1;
        }
    }
    println!("  {written} cellules écrites ({missing} pixels sans couleur)");
    Ok(written)
}

/// Écrit une image en PNG ; une image vide (0 pixel) n'est pas écrite (rend `false`).
fn save(picture: &Picture, out: &Path) -> anyhow::Result<bool> {
    if picture.width == 0 || picture.height == 0 {
        return Ok(false);
    }
    let raw: Vec<u8> = picture.pixels.iter().flatten().copied().collect();
    let image = image::RgbaImage::from_raw(picture.width, picture.height, raw)
        .context("taille d'image incohérente")?;
    image
        .save(out)
        .with_context(|| format!("{} : écriture impossible", out.display()))?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_pair_by_number_and_family() {
        assert!(likeness("cell2", "char2") > likeness("cell2", "char"));
        assert!(likeness("cell2", "char2") > likeness("cell2", "bg_char"));
        assert!(likeness("bg_screen", "bg_char") > likeness("bg_screen", "char"));
        assert!(likeness("cell", "char") > likeness("cell", "bg_char"));
    }
}
