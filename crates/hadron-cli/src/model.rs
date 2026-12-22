//! `hadron model` : l'en-tête et le squelette des modèles d'un fichier NSBMD.

use anyhow::Context;
use hadron_formats::{Model, RenderCommand, Rotation, fx_to_f32, read_models};
use hadron_rom::Rom;

/// Affiche, pour chaque modèle, ses compteurs, une ligne par os, puis son programme.
pub fn run(rom: &Rom, path: &str) -> anyhow::Result<()> {
    let bytes = crate::plain_file(rom, path)?;
    for model in read_models(&bytes).with_context(|| format!("{path} : modèle illisible"))? {
        println!(
            "Modèle {} : {} sommets, {} faces ({} triangles + {} quadrilatères), \
             {} matériaux, {} morceaux, {} os",
            model.name,
            model.vertex_count,
            model.polygon_count,
            model.triangle_count,
            model.quad_count,
            model.material_count,
            model.piece_count,
            model.bones.len()
        );
        println!(
            "  agrandissement {}, réduction {}, règle d'échelle {}",
            fx_to_f32(model.up_scale),
            fx_to_f32(model.down_scale),
            model.scaling_rule
        );
        for bone in &model.bones {
            // `{:?}` sur un tableau de `f32` donne `[0.0, 7.4396973, 0.0]`.
            let t = bone
                .translation
                .map(|v| format!("déplacement {:?}", v.map(fx_to_f32)));
            let s = bone
                .scale
                .map(|v| format!("échelle {:?}", v.map(fx_to_f32)));
            let r = bone.rotation.as_ref().map(|r| match r {
                Rotation::Matrix(_) => "rotation (matrice)".to_string(),
                Rotation::Pivot { .. } => "rotation (compressée)".to_string(),
            });
            // On ne garde que les transformations présentes ; aucune = identité.
            let parts: Vec<String> = [t, r, s].into_iter().flatten().collect();
            let parts = if parts.is_empty() {
                "identité".to_string()
            } else {
                parts.join(", ")
            };
            println!("  {:<16} {parts}", bone.name);
        }
        println!("Morceaux :");
        for piece in &model.pieces {
            let vertices: usize = piece.primitives.iter().map(|p| p.vertices.len()).sum();
            let (tris, quads) = piece
                .primitives
                .iter()
                .map(|p| p.face_count())
                .fold((0, 0), |(t, q), (dt, dq)| (t + dt, q + dq));
            // Premier sommet, en coordonnées du morceau (avant les os).
            let first = piece.primitives.first().and_then(|p| p.vertices.first());
            let first = first.map_or(String::new(), |v| {
                format!("  1er sommet {:?}", v.position.map(fx_to_f32))
            });
            println!(
                "  {:<10} {:>3} suites, {vertices:>4} sommets, {tris:>3} triangles, {quads:>3} quadrilatères{first}",
                piece.name,
                piece.primitives.len()
            );
        }
        print_program(&model);
    }
    Ok(())
}

/// Le programme d'assemblage, une instruction par ligne, avec les noms à la place des
/// numéros quand on les connaît (un « désassembleur »).
fn print_program(model: &Model) {
    // Un nom par numéro ; `?` si le numéro sort de la liste.
    let name = |list: &[String], i: u8| {
        list.get(usize::from(i))
            .map_or("?", |s| s.as_str())
            .to_string()
    };
    let bone_names: Vec<String> = model.bones.iter().map(|b| b.name.clone()).collect();
    let bone = |i| name(&bone_names, i);

    println!("Programme ({} instructions) :", model.render_commands.len());
    for command in &model.render_commands {
        let line = match *command {
            RenderCommand::End => "fin".to_string(),
            RenderCommand::Visibility { bone: b, visible } => {
                format!("{} {}", if visible { "montre" } else { "cache" }, bone(b))
            }
            RenderCommand::LoadMatrix { slot } => format!("reprend la case {slot}"),
            RenderCommand::BindMaterial { opcode, material } => {
                let material_names: Vec<String> =
                    model.materials.iter().map(|m| m.name.clone()).collect();
                format!(
                    "matériau {} (code {opcode:#04X})",
                    name(&material_names, material)
                )
            }
            RenderCommand::DrawPiece { piece } => {
                let piece_names: Vec<String> =
                    model.pieces.iter().map(|p| p.name.clone()).collect();
                format!("DESSINE {}", name(&piece_names, piece))
            }
            RenderCommand::Bone {
                bone: b,
                parent,
                flags,
                store,
                load,
            } => {
                let mut text = String::new();
                if let Some(slot) = load {
                    text += &format!("reprend la case {slot}, ");
                }
                text += &format!(
                    "os {} (parent {}, drapeaux = {flags})",
                    bone(b),
                    bone(parent)
                );
                if let Some(slot) = store {
                    text += &format!(", range en case {slot}");
                }
                text
            }
            RenderCommand::Billboard { node } => {
                format!("panneau face à l'écran (os {})", bone(node))
            }
            RenderCommand::BillboardY { node } => {
                format!(
                    "panneau vertical, face à l'écran autour de Y (os {})",
                    bone(node)
                )
            }
            RenderCommand::ScaleUp => "agrandit (up scale)".to_string(),
            RenderCommand::ScaleDown => "réduit (down scale)".to_string(),
        };
        println!("  {line}");
    }
}
