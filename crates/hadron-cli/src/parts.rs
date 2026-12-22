//! `hadron parts` : l'inventaire des pièces (pistolets, bombes, pods, jambes) de `model_lo`,
//! pour vérifier la règle d'accrochage (H-035, Phase 8, sous-étape 1, pas 3).
//!
//! Image : chaque pièce a une « poignée » (l'os que suivent ses morceaux). Le jeu accroche la
//! poignée à un crochet du corps choisi **selon le type de pièce** (code lu, `0x020FA7E4`) :
//! pistolet → coude droit, bombe → coude gauche, pod → dos ; et, pour les jambes, chaque os
//! `msh_hizaL` / `msh_hizaR` (trouvé par son nom) → genou gauche / droit. On vérifie ici que
//! toutes les pièces ont la poignée attendue, et qu'elle est neutre (sans déplacement ni
//! rotation), car alors notre règle « par nom » donne exactement la même place.

use std::collections::BTreeMap;

use hadron_formats::{Model, read_models};
use hadron_rom::Rom;

/// Les familles de pièces et l'os d'accroche que le code leur donne `[CRA]` (code lu) ; pour
/// les jambes, les deux os cherchés par leur nom.
const FAMILIES: [(&str, &[&str]); 4] = [
    ("gun_parts", &["msh_hijiR"]),
    ("bomb_parts", &["msh_hijiL"]),
    ("pod_parts", &["msh_senaka"]),
    ("leg_parts", &["msh_hizaL", "msh_hizaR"]),
];

pub fn run(rom: &Rom) -> anyhow::Result<()> {
    for (family, expected) in FAMILIES {
        let prefix = format!("model_lo/{family}/");
        let mut paths: Vec<&str> = rom
            .files()
            .map(|f| f.path)
            .filter(|p| p.starts_with(&prefix) && p.ends_with(".nsbmdlz"))
            .collect();
        paths.sort();

        // Combien de modèles pour chaque ensemble d'os « poignées » : on veut un seul ensemble.
        let mut handles: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut oddities = Vec::new();
        for path in &paths {
            let name = path
                .trim_start_matches(&prefix)
                .trim_end_matches(".nsbmdlz");
            let bytes = crate::plain_file(rom, path)?;
            let Some(model) = read_models(&bytes)?.into_iter().next() else {
                oddities.push(format!("{name} : aucun modèle"));
                continue;
            };
            let drawn = drawn_bones(&model)?;
            let mut set: Vec<&str> = drawn
                .iter()
                .map(|&b| model.bones[b].name.as_str())
                .collect();
            set.sort();
            set.dedup();
            handles
                .entry(set.join(" + "))
                .or_default()
                .push(name.to_owned());

            // La poignée doit être neutre, elle et tous ses parents (sauf pour les jambes, où le
            // jeu remplace la matrice de l'os entier : seul le nom compte).
            if family != "leg_parts" {
                for &bone in &drawn {
                    if let Some(why) = not_identity(&model, bone) {
                        oddities.push(format!("{name} : {} {why}", model.bones[bone].name));
                    }
                }
            }
            // Le pod est dessiné sans son programme, morceau 0 seulement (lecture de
            // `0x020A613C`, vérifié : code lu, docs/re/systems/draw-list.md ; juge
            // `bullet_frames::bombs_and_pods_draw_like_the_game`) : un pod à plusieurs morceaux serait remarquable.
            if family == "pod_parts" && model.piece_count != 1 {
                oddities.push(format!("{name} : {} morceaux", model.piece_count));
            }
            let unexpected: Vec<&str> = set
                .iter()
                .copied()
                .filter(|b| !expected.contains(b))
                .collect();
            if !unexpected.is_empty() {
                oddities.push(format!("{name} : morceaux sur {}", unexpected.join(", ")));
            }
        }

        println!("{family} : {} modèles", paths.len());
        for (set, names) in &handles {
            let shown: Vec<&str> = names.iter().take(6).map(String::as_str).collect();
            let more = names.len().saturating_sub(shown.len());
            let more = if more > 0 {
                format!(" … (+{more})")
            } else {
                String::new()
            };
            println!(
                "  poignée {set:<24} {:>3} : {}{more}",
                names.len(),
                shown.join(" ")
            );
        }
        for oddity in &oddities {
            println!("  ! {oddity}");
        }
    }
    Ok(())
}

/// Les os que suivent les morceaux dessinés, dans l'ordre des dessins.
fn drawn_bones(model: &Model) -> anyhow::Result<Vec<usize>> {
    let skeleton = model.skeleton()?;
    Ok(skeleton
        .draws
        .iter()
        .filter_map(|(bone, _)| *bone)
        .collect())
}

/// Pourquoi l'os `bone` ou l'un de ses parents n'est pas neutre (`None` s'il l'est).
fn not_identity(model: &Model, bone: usize) -> Option<String> {
    let skeleton = model.skeleton().ok()?;
    let mut current = Some(bone);
    while let Some(b) = current {
        let os = &model.bones[b];
        let mut parts = Vec::new();
        if os.translation.is_some() {
            parts.push("déplacement");
        }
        if os.rotation.is_some() {
            parts.push("rotation");
        }
        if os.scale.is_some() {
            parts.push("échelle");
        }
        if !parts.is_empty() {
            return Some(format!("(os {} : {})", os.name, parts.join(", ")));
        }
        current = skeleton.parents[b];
    }
    None
}
