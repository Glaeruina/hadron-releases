//! `hadron animation` : les pistes d'une animation NSBCA, os par os.

use anyhow::Context;
use hadron_formats::{Channel, Part, RotationChannel, ScaleChannel, read_animations};
use hadron_rom::Rom;

/// Affiche, pour chaque animation, son nombre d'images puis une ligne par os : d'où vient
/// chacune de ses transformations (absente, modèle, constante, courbe).
pub fn run(rom: &Rom, path: &str) -> anyhow::Result<()> {
    let bytes = crate::plain_file(rom, path)?;
    for animation in
        read_animations(&bytes).with_context(|| format!("{path} : animation illisible"))?
    {
        println!(
            "Animation {} : {} images, {} pistes",
            animation.name,
            animation.frame_count,
            animation.tracks.len()
        );
        for track in &animation.tracks {
            let axes = |kinds: [bool; 3]| -> String {
                // `true` = constante (c), `false` = courbe (~), pour x, y, z.
                kinds.iter().map(|&c| if c { 'c' } else { '~' }).collect()
            };
            let t = match &track.translation {
                Part::Identity => "-".to_string(),
                Part::FromModel => "modèle".to_string(),
                Part::Values(a) => axes(a.map(|c| matches!(c, Channel::Constant(_)))),
            };
            let r = match &track.rotation {
                Part::Identity => "-",
                Part::FromModel => "modèle",
                Part::Values(RotationChannel::Constant(_)) => "c",
                Part::Values(RotationChannel::Curve(_)) => "~",
            };
            let s = match &track.scale {
                Part::Identity => "-".to_string(),
                Part::FromModel => "modèle".to_string(),
                Part::Values(a) => axes(a.map(|c| matches!(c, ScaleChannel::Constant { .. }))),
            };
            // Le pas d'échantillonnage des courbes (1 : un échantillon par image ; 2 ou 4 :
            // une image sur deux ou sur quatre), lu sur les axes prêts à lire.
            let mut steps = Vec::new();
            let mut note = |step: u16| {
                if !steps.contains(&step) {
                    steps.push(step);
                }
            };
            if let Some(axes) = animation.translation_axes(&bytes, track)? {
                for axis in &axes {
                    if let hadron_formats::Axis::Samples { step, .. } = axis {
                        note(*step);
                    }
                }
            }
            if let Some(axes) = animation.scale_axes(&bytes, track)? {
                for axis in &axes {
                    if let hadron_formats::Axis::Samples { step, .. } = axis {
                        note(*step);
                    }
                }
            }
            if let Some(hadron_formats::RotationAxis::Samples { step, .. }) =
                animation.rotation_axis(&bytes, track)?
            {
                note(step);
            }
            let steps = if steps.is_empty() {
                String::new()
            } else {
                format!(
                    "  pas {}",
                    steps
                        .iter()
                        .map(u16::to_string)
                        .collect::<Vec<_>>()
                        .join("/")
                )
            };
            println!(
                "  os {:>2}  déplacement {t:<7} rotation {r:<7} échelle {s:<7}{steps}",
                track.bone
            );
        }
    }
    println!("(c = constante, ~ = varie au fil des images, - = absente, modèle = pose du modèle)");
    Ok(())
}
