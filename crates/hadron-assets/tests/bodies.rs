//! Les autres corps (Phase 8, sous-étape 1) : ce que l'inventaire `hadron bodies` a montré,
//! figé en test. Sans ROM, le test l'annonce et s'arrête.

use hadron_assets::{
    PartKind, body_model_path, load_assembled_robo, load_body_clips, load_body_rig,
    load_model_scale,
};

use crate::files::rom;

/// Les 4 corps sans modèle à leur nom empruntent celui que nomme leur fiche (H-019).
#[test]
fn borrowed_models_follow_the_sheet() {
    let Some(rom) = rom() else { return };
    for (body, model) in [
        ("SP_07", "SP_07"),
        ("SP_12", "SP_11"),
        ("SP_13", "SP_11"),
        ("TE_01", "SF_01"),
        ("TE_02", "SF_01"),
    ] {
        assert_eq!(
            body_model_path(rom, body).unwrap(),
            format!("model_lo/body_parts/{model}.nsbmdlz"),
            "{body}"
        );
    }
    // Et ce modèle emprunté se pose : squelette et animations se chargent.
    let rig = load_body_rig(rom, "SP_12").expect("squelette de SP_12");
    assert_eq!(rig.attachments.len(), 5, "coudes, genoux, dos");
    let clips = load_body_clips(rom, "SP_12").expect("animations de SP_12");
    assert_eq!(clips.len(), 43);
}

/// Toutes les pièces de `model_lo` s'accrochent (H-035, règle du code : selon le type), même
/// les 13 dont la poignée porte un autre nom (`LGU_HADRON` : `msh_hijiR1`, `LBM_R_SHOOT` :
/// `msh_hillL`, `LPO_SPIDER_G` : `polySurface1`…), que l'ancienne règle « par nom » refusait.
/// Les réacteurs `JET_*` (dans `leg_parts`) sont dessinés à part par le jeu : exclus.
#[test]
fn every_part_mounts_on_a_body() {
    let Some(rom) = rom() else { return };
    let body = body_model_path(rom, "SP_07").unwrap();
    let mut count = 0;
    for (folder, kind) in [
        ("gun_parts", PartKind::Gun),
        ("bomb_parts", PartKind::Bomb),
        ("pod_parts", PartKind::Pod),
        ("leg_parts", PartKind::Legs),
    ] {
        let prefix = format!("model_lo/{folder}/");
        let paths: Vec<String> = rom
            .files()
            .map(|f| f.path.to_owned())
            .filter(|p| p.starts_with(&prefix) && p.ends_with(".nsbmdlz"))
            .filter(|p| !p.contains("/JET_"))
            .collect();
        for path in &paths {
            let scene = load_assembled_robo(rom, &body, &[(kind, path)], &[])
                .unwrap_or_else(|e| panic!("{path} : {e}"));
            assert!(scene.parts.len() > 7, "{path} : aucun morceau ajouté");
        }
        count += paths.len();
    }
    assert_eq!(count, 60 + 50 + 53 + 24);
}

/// L'échelle du dessin (`body + 0x244`) : trois valeurs seulement, et un modèle partagé peut
/// en avoir deux (`SP_11` à 1,3, `SP_12` à 1,0 avec le même modèle).
#[test]
fn model_scales() {
    let Some(rom) = rom() else { return };
    let scale = |body: &str| load_model_scale(rom, &format!("perform/body/{body}.bin")).unwrap();
    assert_eq!(scale("SP_07"), 4096);
    assert_eq!(scale("LR_01"), 6144);
    // 1,3 en fx32 : 5 324,8, arrondi par le jeu ou par ses outils.
    assert_eq!(scale("SP_11"), 5325);
    assert_eq!(scale("SP_12"), 4096);
}
