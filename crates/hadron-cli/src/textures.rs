//! `hadron textures` : la liste des textures et des palettes d'un modèle NSBMD, et leur
//! export en PNG.

use std::path::Path;

use anyhow::Context;
use hadron_formats::{TextureSet, decode_colors, decode_texture, read_textures};
use hadron_rom::Rom;

/// Affiche une ligne par texture (nom, format, taille, transparence, position des pixels),
/// puis une ligne par palette avec ses premières couleurs. Avec `png`, écrit les images.
pub fn run(rom: &Rom, path: &str, png: Option<&Path>) -> anyhow::Result<()> {
    let bytes = crate::plain_file(rom, path)?;
    let set = read_textures(&bytes).with_context(|| format!("{path} : modèle illisible"))?;

    println!("{} textures :", set.textures.len());
    for t in &set.textures {
        println!(
            "  {:<16} {:<11} {:>3}×{:<3} couleur 0 {:<11} pixels {:#07X} ({} octets)  palette {}",
            t.name,
            format!("{:?}", t.format),
            t.width,
            t.height,
            if t.color0_transparent {
                "transparente"
            } else {
                "opaque"
            },
            t.data_offset,
            t.data_len(),
            t.palette
                .map_or("aucune", |i| set.palettes[i].name.as_str()),
        );
    }
    println!("{} palettes :", set.palettes.len());
    for p in &set.palettes {
        // Les 4 premières couleurs, en notation web `#RRVVBB` (rouge, vert, bleu en hexa).
        let colors = set
            .palette_bytes(&bytes, p)
            .map(decode_colors)
            .unwrap_or_default();
        let first: Vec<String> = colors
            .iter()
            .take(4)
            .map(|[r, g, b, _]| format!("#{r:02X}{g:02X}{b:02X}"))
            .collect();
        println!(
            "  {:<16} couleurs {:#06X}  {} …",
            p.name,
            p.data_offset,
            first.join(" ")
        );
    }
    if let Some(dir) = png {
        let written = write_pngs(&set, &bytes, dir)?;
        println!("{written} PNG écrits dans {}", dir.display());
    }
    Ok(())
}

/// Écrit chaque texture reliée à une palette en `<dossier>/<nom>.png` ; rend leur nombre.
/// Le nom est rendu sûr par `TextureInfo::file_name`.
fn write_pngs(set: &TextureSet, bytes: &[u8], dir: &Path) -> anyhow::Result<usize> {
    std::fs::create_dir_all(dir)
        .with_context(|| format!("{} : création impossible", dir.display()))?;
    let mut written = 0;
    for texture in &set.textures {
        let Some(palette) = texture.palette.map(|i| &set.palettes[i]) else {
            eprintln!("{} : aucune palette, texture sautée", texture.name);
            continue;
        };
        let colors = decode_colors(
            set.palette_bytes(bytes, palette)
                .context("palette hors du fichier")?,
        );
        let pixels = set
            .texture_bytes(bytes, texture)
            .context("pixels hors du fichier")?;
        let rgba = decode_texture(texture, pixels, &colors)?;

        // `image` veut une seule longue suite d'octets r, g, b, a, r, g, b, a…
        // `concat` colle nos `[u8; 4]` bout à bout.
        let image = image::RgbaImage::from_raw(texture.width, texture.height, rgba.concat())
            .context("taille d'image incohérente")?;
        let file = dir.join(format!("{}.png", texture.file_name()));
        image
            .save(&file)
            .with_context(|| format!("{} : écriture impossible", file.display()))?;
        written += 1;
    }
    Ok(written)
}
