//! Le modèle de chaque pièce, d'après sa fiche (Phase 8, sous-étape 7, palier 1) : le second
//! nom de la fiche désigne un fichier de `model_lo/<famille>_parts/`. Règle lue pour les
//! jambes et confirmée pour deux pistolets (EXP-026) ; pour les bombes et les pods, ce test
//! vérifie seulement qu'elle ne mène jamais à un fichier absent. Sans ROM, le test s'arrête.

use hadron_assets::{
    AssetError, bomb_model_path, gun_model_path, leg_model_path, pod_model_path, sheet_names,
};
use hadron_rom::Rom;

use crate::files::rom;

/// Une famille de pièces : le dossier de ses fiches et la fonction qui donne son modèle.
type ModelPath = fn(&Rom, &str) -> Result<String, AssetError>;

#[test]
fn every_sheet_names_an_existing_model() {
    let Some(rom) = rom() else { return };
    let families: [(&str, usize, ModelPath); 4] = [
        ("gun", 74, gun_model_path),
        ("bomb", 58, bomb_model_path),
        ("pod", 58, pod_model_path),
        ("leg", 30, leg_model_path),
    ];
    for (family, count, model_path) in families {
        let sheets = sheet_names(rom, family);
        assert_eq!(sheets.len(), count, "fiches {family}");
        for sheet in &sheets {
            let path = model_path(rom, sheet).expect("fiche lisible");
            assert!(rom.file(&path).is_some(), "{sheet} → {path} : absent");
        }
    }
    // Les pièces des relevés : les modèles que le combat charge (`load_trace.lua`).
    assert_eq!(
        leg_model_path(rom, "leg001").unwrap(),
        "model_lo/leg_parts/LLG_STANDARD.nsbmdlz"
    );
    assert_eq!(
        bomb_model_path(rom, "bomb001").unwrap(),
        "model_lo/bomb_parts/LBM_STANDARD.nsbmdlz"
    );
    assert_eq!(
        pod_model_path(rom, "pod001").unwrap(),
        "model_lo/pod_parts/LPO_STANDARD.nsbmdlz"
    );
}
