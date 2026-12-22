//! Le Robo « de vitrine » (`model_hi`, EXP-041, pas B3b) : chaque fiche de corps et de pièce
//! désigne-t-elle un modèle `model_hi` qui existe, avec son archive de saletés, et chaque
//! variante de saleté a-t-elle la taille de la texture qu'elle remplace ?
//!
//! Image : on fait l'inventaire de la vitrine. Pour chaque fiche, on va chercher la figurine et
//! ses quatre « costumes » par texture, et on vérifie qu'ils vont bien sur elle.
//!
//! Sans ROM, le test l'annonce et s'arrête.

use hadron_assets::{
    PartKind, dirt_archive_path, dirt_texture, hi_body_model_path, hi_part_model_path, plain_file,
    sheet_names,
};
use hadron_formats::read_textures;
use hadron_rom::Rom;

use crate::files::rom;

/// Les manques de la ROM elle-même, notés : la fiche `leg998` (`LG_POSE`, fiche spéciale en
/// 99x) n'a pas de variante `tex_hizaR_d3` ; ce que le jeu ferait au niveau 4 est `[INCONNU]`.
const KNOWN: &[&str] = &["leg998 : tex_hizaR niveau 4"];

/// Vérifie le modèle `path` : il se lit, son archive de saletés existe, et chaque texture a
/// ses quatre variantes : texels de sa taille, palette pas plus longue que 256 couleurs. Rend la
/// liste des problèmes.
fn check(rom: &Rom, owner: &str, path: &str) -> Vec<String> {
    let Ok(file) = plain_file(rom, path) else {
        return vec![format!("{owner} : {path} introuvable")];
    };
    let Ok(set) = read_textures(&file) else {
        return vec![format!("{owner} : {path} : textures illisibles")];
    };
    let mut problems = Vec::new();
    if plain_file(rom, &dirt_archive_path(path)).is_err() {
        problems.push(format!("{owner} : {} introuvable", dirt_archive_path(path)));
        return problems;
    }
    for texture in &set.textures {
        let size = set.texture_bytes(&file, texture).map_or(0, <[u8]>::len);
        for level in 1..=4 {
            match dirt_texture(rom, path, &texture.name, level) {
                Ok(t) if t.texels.len() == size && t.palette.len() <= 512 => {}
                Ok(t) => problems.push(format!(
                    "{owner} : {} niveau {level} : {} octets de texels au lieu de {size}, \
                     {} de palette",
                    texture.name,
                    t.texels.len(),
                    t.palette.len()
                )),
                Err(e) => problems.push(format!("{owner} : {} niveau {level} : {e}", texture.name)),
            }
        }
    }
    problems
}

#[test]
fn every_sheet_has_its_hi_model() {
    let Some(rom) = rom() else {
        return;
    };
    let mut problems = Vec::new();
    let mut models = std::collections::BTreeSet::new();
    for body in sheet_names(rom, "body") {
        match hi_body_model_path(rom, &body) {
            Ok(path) => {
                if models.insert(path.clone()) {
                    problems.extend(check(rom, &body, &path));
                }
            }
            Err(e) => problems.push(format!("{body} : {e}")),
        }
    }
    for (family, kind) in [
        ("gun", PartKind::Gun),
        ("bomb", PartKind::Bomb),
        ("pod", PartKind::Pod),
        ("leg", PartKind::Legs),
    ] {
        for sheet in sheet_names(rom, family) {
            match hi_part_model_path(rom, kind, &sheet) {
                Ok(path) => {
                    if models.insert(path.clone()) {
                        problems.extend(check(rom, &sheet, &path));
                    }
                }
                Err(e) => problems.push(format!("{sheet} : {e}")),
            }
        }
    }
    eprintln!("{} modèles « hi » vérifiés", models.len());
    problems.retain(|p| !KNOWN.iter().any(|k| p.starts_with(k)));
    for p in &problems {
        eprintln!("  {p}");
    }
    assert!(problems.is_empty(), "{} problèmes", problems.len());
}
