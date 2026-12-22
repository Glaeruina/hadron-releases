//! Nos pixels contre ceux d'apicula, sur quelques modèles de la vraie ROM USA.
//!
//! Les PNG de référence sont produits par apicula dans `out/apicula-ref/<modèle>/`
//! (ignoré par git) :
//! `apicula convert extracted/apicula/<modèle>.nsbmd -o out/apicula-ref/<modèle> -f glb`.
//! Sans ROM ou sans ces PNG, le test l'annonce et s'arrête.

use std::path::Path;

use hadron_formats::{decode_colors, decode_texture, read_textures};
use hadron_rom::{LZ10_MAGIC, Narc, decompress_lz10};

use crate::files::{repo_root, rom};

/// Les modèles comparés : (nom chez apicula, chemin dans la ROM, fichier dans l'archive).
const CASES: [(&str, &str, Option<&str>); 4] = [
    ("SV_01_H", "model_hi/body_parts/SV_01_H.nsbmdlz", None), // 256 couleurs
    ("WS_03_H", "model_hi/body_parts/WS_03_H.nsbmdlz", None), // + couleur 0 transparente
    ("OPEN_EFF", "model_hi/effect/OPEN_EFF.nsbmdlz", None),   // A3I5
    ("DIO00_4", "diorama/DIO00_4.lz", Some("dio.nsbmd")),     // 16 couleurs
];

fn unwrap_lz10(data: &[u8]) -> Vec<u8> {
    if data.first() == Some(&LZ10_MAGIC)
        && let Ok(plain) = decompress_lz10(data)
    {
        return plain;
    }
    data.to_vec()
}

#[test]
fn pixels_match_apicula() {
    let root = repo_root();
    let Some(rom) = rom() else {
        return;
    };
    let reference = root.join("out/apicula-ref");
    if !reference.is_dir() {
        eprintln!("{} absent : test ignoré.", reference.display());
        return;
    }

    let mut compared = 0;
    for (name, path, inner) in CASES {
        let mut model = unwrap_lz10(rom.file(path).expect(path).data);
        if let Some(inner) = inner {
            let narc = Narc::from_bytes(model).expect("archive NARC");
            model = unwrap_lz10(narc.file(inner).expect(inner).data);
        }
        let set = read_textures(&model).expect("liste des textures");

        for texture in &set.textures {
            let png = reference
                .join(name)
                .join(format!("{}.png", texture.file_name()));
            let palette = &set.palettes[texture.palette.expect("palette reliée")];
            let colors = decode_colors(set.palette_bytes(&model, palette).expect("palette"));
            let pixels = set.texture_bytes(&model, texture).expect("pixels");
            let ours = decode_texture(texture, pixels, &colors).expect("décodage");

            let theirs = load_png(&png);
            assert_eq!(
                (texture.width, texture.height),
                theirs.dimensions(),
                "{name}/{} : dimensions",
                texture.name
            );
            // Premier pixel différent, pour un message utile.
            let mismatch = ours
                .iter()
                .zip(theirs.pixels())
                .position(|(a, b)| *a != b.0);
            assert_eq!(mismatch, None, "{name}/{} : pixel différent", texture.name);
            compared += 1;
        }
    }
    eprintln!("{compared} textures identiques au pixel près");
    assert!(
        compared >= 20,
        "trop peu de textures comparées : {compared}"
    );
}

fn load_png(path: &Path) -> image::RgbaImage {
    image::open(path)
        .unwrap_or_else(|e| panic!("{} : {e}", path.display()))
        .to_rgba8()
}

/// Comparaison complète : **chaque** texture de chaque modèle relevé par apicula.
///
/// Références : `extracted/apicula/<modèle>.nsbmd` (les modèles décompressés par apicula,
/// identiques octet pour octet aux nôtres, voir `docs/re/formats/nsbmd.md`) et leurs PNG
/// dans `out/apicula-all/<modèle>/`, produits par `apicula convert` pour chaque modèle.
/// Sans ces dossiers, le test l'annonce et s'arrête.
#[test]
fn every_texture_matches_apicula() {
    let root = repo_root();
    let (models, pngs) = (root.join("extracted/apicula"), root.join("out/apicula-all"));
    if !models.is_dir() || !pngs.is_dir() {
        eprintln!("références apicula absentes : test ignoré.");
        return;
    }

    let (mut identical, mut missing, mut different) = (0, 0, Vec::new());
    for entry in std::fs::read_dir(&models).unwrap() {
        let path = entry.unwrap().path();
        let stem = path.file_stem().unwrap().to_string_lossy().into_owned();
        // Les copies `X.001.nsbmd` sont identiques à `X.nsbmd` : inutile de les refaire.
        if path.extension().is_none_or(|e| e != "nsbmd") || stem.contains('.') {
            continue;
        }
        let model = std::fs::read(&path).unwrap();
        let set = read_textures(&model).unwrap_or_else(|e| panic!("{stem} : {e}"));
        for texture in &set.textures {
            let png = pngs
                .join(&stem)
                .join(format!("{}.png", texture.file_name()));
            if !png.is_file() {
                missing += 1;
                continue;
            }
            let palette = &set.palettes[texture.palette.expect("palette reliée")];
            let colors = decode_colors(set.palette_bytes(&model, palette).expect("palette"));
            let pixels = set.texture_bytes(&model, texture).expect("pixels");
            let ours = decode_texture(texture, pixels, &colors).expect("décodage");
            let theirs = load_png(&png);
            let same = (texture.width, texture.height) == theirs.dimensions()
                && ours.iter().zip(theirs.pixels()).all(|(a, b)| *a == b.0);
            if same {
                identical += 1;
            } else {
                different.push(format!("{stem}/{}", texture.name));
            }
        }
    }
    eprintln!(
        "{identical} identiques, {} différentes, {missing} sans PNG de référence",
        different.len()
    );
    assert!(different.is_empty(), "textures différentes : {different:?}");
    // Les 1 883 textures de nos modèles. Les 3 sans PNG sont celles d'`empty_model_file`,
    // qui ne vient pas de nos modèles et pour lequel apicula n'écrit aucune image.
    assert_eq!(identical, 1_883, "textures identiques");
    assert_eq!(missing, 3, "textures sans PNG de référence");
}
