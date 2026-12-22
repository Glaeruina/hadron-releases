//! Tests d'intégration de `read_textures` sur la vraie ROM USA.
//!
//! On parcourt **tous** les modèles `BMD0` : fichiers directs (souvent compressés en LZ10)
//! et modèles rangés dans des archives NARC. Sans ROM, le test l'annonce et s'arrête.

use std::collections::BTreeMap;

use hadron_formats::{RenderCommand, TextureFormat, read_models, read_textures};
use hadron_rom::{LZ10_MAGIC, NARC_MAGIC, Narc, Rom, decompress_lz10};

use crate::files::rom;

/// Renvoie les octets en clair : décompressés s'ils commencent comme un flux LZ10 valide.
fn unwrap_lz10(data: &[u8]) -> Vec<u8> {
    if data.first() == Some(&LZ10_MAGIC)
        && let Ok(plain) = decompress_lz10(data)
    {
        return plain;
    }
    data.to_vec()
}

/// Tous les modèles de la ROM : (chemin, octets décompressés).
fn all_models(rom: &Rom) -> Vec<(String, Vec<u8>)> {
    let mut models = Vec::new();
    for file in rom.files() {
        let data = unwrap_lz10(file.data);
        if data.starts_with(b"BMD0") {
            models.push((file.path.to_string(), data));
        } else if data.starts_with(NARC_MAGIC)
            && let Ok(narc) = Narc::from_bytes(data)
        {
            for inner in narc.files() {
                let inner_data = unwrap_lz10(inner.data);
                if inner_data.starts_with(b"BMD0") {
                    models.push((format!("{}/{}", file.path, inner.path), inner_data));
                }
            }
        }
    }
    models
}

#[test]
fn every_model_texture_list_is_consistent() {
    let Some(rom) = rom() else {
        return;
    };

    let models = all_models(rom);
    let mut formats: BTreeMap<String, usize> = BTreeMap::new();
    let mut texture_count = 0;

    for (path, data) in &models {
        let set = read_textures(data).unwrap_or_else(|e| panic!("{path} : {e}"));
        let (tex_start, tex_len) = set.texture_data;
        let (pal_start, pal_len) = set.palette_data;
        // Les deux zones de données tiennent dans le fichier.
        assert!(
            tex_start + tex_len <= data.len(),
            "{path} : pixels hors du fichier"
        );
        assert!(
            pal_start + pal_len <= data.len(),
            "{path} : couleurs hors du fichier"
        );

        for t in &set.textures {
            // Les pixels de chaque texture tiennent dans la zone des pixels.
            assert!(
                t.data_offset + t.data_len() <= tex_len,
                "{path} : {} déborde",
                t.name
            );
            *formats.entry(format!("{:?}", t.format)).or_default() += 1;
            // Chaque texture est reliée à une palette par les matériaux.
            assert!(t.palette.is_some(), "{path} : {} sans palette", t.name);
        }
        for p in &set.palettes {
            assert!(
                p.data_offset < pal_len,
                "{path} : palette {} hors zone",
                p.name
            );
        }
        texture_count += set.textures.len();
    }

    // Relevé du 2026-11-14 : apicula trouve 1 646 fichiers, mais 85 sont des copies
    // identiques et 6 viennent d'ailleurs que des fichiers et archives de la ROM
    // (`empty_model_file`, 4 textures en tout) : voir `docs/re/formats/nsbmd.md`.
    assert_eq!(models.len(), 1_555, "nombre de modèles");
    assert_eq!(texture_count, 1_883, "nombre de textures");
    let expected = BTreeMap::from([
        (format!("{:?}", TextureFormat::A3I5), 275),
        (format!("{:?}", TextureFormat::Palette16), 7),
        (format!("{:?}", TextureFormat::Palette256), 1_601),
    ]);
    // Seuls les 3 formats retenus pour la Phase 3 apparaissent, avec ces nombres.
    assert_eq!(formats, expected);
}

#[test]
fn every_render_program_is_consistent() {
    let Some(rom) = rom() else {
        return;
    };
    let (mut programs, mut commands, mut draws) = (0, 0, 0);
    for (path, data) in all_models(rom) {
        for model in read_models(&data).unwrap_or_else(|e| panic!("{path} : {e}")) {
            let program = &model.render_commands;
            // `End` termine le programme, et n'apparaît nulle part ailleurs.
            assert_eq!(program.last(), Some(&RenderCommand::End), "{path}");
            let ends = program.iter().filter(|c| **c == RenderCommand::End).count();
            assert_eq!(ends, 1, "{path} : plusieurs End");

            // Chaque numéro désigne un os, un matériau ou un morceau qui existe.
            let bones = model.bones.len();
            for command in program {
                match *command {
                    RenderCommand::Bone { bone, parent, .. } => {
                        assert!(
                            usize::from(bone) < bones && usize::from(parent) < bones,
                            "{path}"
                        );
                    }
                    RenderCommand::Visibility { bone, .. } => {
                        assert!(usize::from(bone) < bones, "{path}")
                    }
                    RenderCommand::BindMaterial { material, .. } => {
                        assert!(usize::from(material) < model.materials.len(), "{path}");
                    }
                    RenderCommand::DrawPiece { piece } => {
                        assert!(usize::from(piece) < model.pieces.len(), "{path}");
                        draws += 1;
                    }
                    _ => {}
                }
            }
            // Les compteurs de l'en-tête correspondent aux listes nommées.
            assert_eq!(
                usize::from(model.material_count),
                model.materials.len(),
                "{path}"
            );
            assert_eq!(usize::from(model.piece_count), model.pieces.len(), "{path}");
            programs += 1;
            commands += program.len();
        }
    }
    eprintln!("{programs} programmes, {commands} instructions, {draws} morceaux dessinés");
    assert!(programs > 1_500);
}

#[test]
fn geometry_counts_match_model_headers() {
    let Some(rom) = rom() else {
        return;
    };
    let (mut models, mut vertices) = (0, 0);
    for (path, data) in all_models(rom) {
        for model in read_models(&data).unwrap_or_else(|e| panic!("{path} : {e}")) {
            let primitives = model.pieces.iter().flat_map(|p| &p.primitives);
            let (mut v, mut tris, mut quads) = (0, 0, 0);
            for primitive in primitives {
                let (t, q) = primitive.face_count();
                v += primitive.vertices.len();
                tris += t;
                quads += q;
            }
            // Nos sommets et nos faces : exactement les nombres annoncés par l'en-tête.
            assert_eq!(
                (v, tris, quads),
                (
                    usize::from(model.vertex_count),
                    usize::from(model.triangle_count),
                    usize::from(model.quad_count)
                ),
                "{path} : (sommets, triangles, quadrilatères)"
            );
            models += 1;
            vertices += v;
        }
    }
    eprintln!("{models} modèles, {vertices} sommets, tous conformes à leur en-tête");
    assert!(models > 1_500);
}
