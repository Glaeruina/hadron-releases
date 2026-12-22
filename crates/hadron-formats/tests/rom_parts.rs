//! Tests d'intégration de `Bomb`, `Pod`, `Leg`, `Common`, `Commander` et `Item` sur la vraie ROM USA.
//!
//! Pour chaque dossier, toutes les fiches se lisent et se réécrivent à l'identique ;
//! puis quelques valeurs connues (EXP-012).
//!
//! Sans ROM, chaque test l'annonce et se termine sans rien vérifier.

use binrw::{BinRead, BinWrite};
use hadron_formats::{
    BOMB_SIZE, Bomb, COMMANDER_SIZE, COMMON_SIZE, Commander, Common, ITEM_SIZE, Item, LEG_SIZE,
    Leg, POD_SIZE, Pod, read_exact, write_to_vec,
};

use crate::files::rom;

/// Lit toutes les fiches d'un dossier `perform/<dir>/` en `T`, vérifie qu'elles se
/// réécrivent à l'identique, et les renvoie. `None` si la ROM est absente.
///
/// Fonction **générique** : `T` est choisi par l'appelant (`Bomb`, `Pod`…), comme un
/// template C++ ; les bornes `T: BinRead + BinWrite` disent ce que `T` doit savoir faire.
fn read_all<T>(dir: &str, size: usize, expected_count: usize) -> Option<Vec<T>>
where
    T: BinRead + BinWrite,
    for<'a> <T as BinRead>::Args<'a>: Default,
    for<'a> <T as BinWrite>::Args<'a>: Default,
{
    let rom = rom()?;
    let prefix = format!("perform/{dir}/");

    let mut parts = Vec::new();
    for file in rom.files().filter(|f| f.path.starts_with(&prefix)) {
        let part: T = read_exact(file.data, size).unwrap_or_else(|e| panic!("{} : {e}", file.path));
        assert_eq!(
            write_to_vec(&part).unwrap(),
            file.data,
            "{} : réécriture différente",
            file.path
        );
        parts.push(part);
    }
    assert_eq!(
        parts.len(),
        expected_count,
        "nombre de fiches dans {prefix}"
    );
    Some(parts)
}

#[test]
fn every_bomb_reads_and_round_trips() {
    let Some(bombs) = read_all::<Bomb>("bomb", BOMB_SIZE, 58) else {
        return;
    };
    // Burrow Bomb : délai d'explosion en l'air = 5 avant le patch Redux (EXP-012).
    let burrow = bombs
        .iter()
        .find(|b| b.name() == "BM_IDLING_D")
        .expect("BM_IDLING_D");
    assert_eq!(burrow.air.fuse, 5);
}

#[test]
fn every_pod_reads_and_round_trips() {
    let Some(pods) = read_all::<Pod>("pod", POD_SIZE, 58) else {
        return;
    };
    assert!(pods.iter().any(|p| p.name() == "PO_STANDARD"));
}

#[test]
fn every_leg_reads_and_round_trips() {
    let Some(legs) = read_all::<Leg>("leg", LEG_SIZE, 30) else {
        return;
    };
    let standard = legs
        .iter()
        .find(|l| l.name() == "LG_STANDARD")
        .expect("LG_STANDARD");
    assert_eq!(standard.effect_name(), "JET_STANDARD");
    assert_eq!(standard.cursors.ground_max_speed, 256);
    assert_eq!(standard.cursors.air_max_speed, 3);
}

#[test]
fn common_reads_and_round_trips() {
    let Some(commons) = read_all::<Common>("common", COMMON_SIZE, 1) else {
        return;
    };
    let common = &commons[0];
    // Valeurs relevées et confirmées pendant EXP-007.
    assert_eq!(common.factors.defense, [32768, 256, 192, 256]);
    assert_eq!(common.factors.power[0], [256, 307, 461, 256]);
    assert_eq!(common.fusion_threshold, 450);
    // EXP-017, relevé 19 : réglages communs du déplacement.
    assert_eq!((common.gravity_base, common.reference_fall), (430, 0x10000));
    assert_eq!(
        common.dirt_thresholds,
        [3600, 7500, 15000, 33000, 34000, 40000]
    );
    assert_eq!(
        common.dirt_effects.body,
        [256, 256, 269, 320, 320, 320, 320]
    );
    assert_eq!(common.dirt_effects.gun, [256, 256, 243, 205, 205, 205, 205]);
    // Compteurs du pistolet relevés en jeu : 3 553 (niveau 1), puis 15 000 forcé (niveau 4).
    assert_eq!(common.dirt_level(3553), 1);
    assert_eq!(common.dirt_level(15000), 4);
}

#[test]
fn every_commander_reads_and_round_trips() {
    let Some(commanders) = read_all::<Commander>("commander", COMMANDER_SIZE, 323) else {
        return;
    };
    // Le premier adversaire de l'histoire (cmd002, EXP-058) : TF_01 dans stage001, tout permis.
    let tf01 = commanders
        .iter()
        .find(|c| c.body() == "TF_01" && c.stage() == "stage001" && c.allowed.charge == 1)
        .expect("cmd002");
    assert_eq!(
        (tf01.scale_percent, tf01.scale_percent_transform),
        (30, 100)
    );
    assert_eq!(tf01.gun.delay_cap, [80, 80]);
    assert_eq!(tf01.charge.chance[0], 0x1000); // 1 %
    // Le mannequin de l'arène de test (try001) : il bouge, et c'est tout (EXP-059).
    let dummy = commanders
        .iter()
        .find(|c| {
            c.body() == "SP_05"
                && c.scale_percent == 100
                && c.allowed.gun == 0
                && c.allowed.moving == 1
        })
        .expect("try001");
    assert_eq!(
        [dummy.allowed.bomb, dummy.allowed.pod, dummy.allowed.charge],
        [0, 0, 0]
    );
    // Les 30 poids de charge de la bombe tiennent dans un octet signé, jamais négatifs.
    assert!(
        commanders
            .iter()
            .all(|c| c.bomb.charge_weights.iter().all(|&w| w >= 0))
    );
}

#[test]
fn every_item_reads_and_round_trips() {
    // Les 33 fiches de l'écran Items (EXP-067) : 32 `ITMnn` et `item_nd`.
    let Some(items) = read_all::<Item>("item", ITEM_SIZE, 33) else {
        return;
    };
    // Genres d'animation : 0, 1 ou 2 ; l'arrêt du genre 2 tombe à 20,0 ou 60,0, jamais ailleurs.
    for item in &items {
        assert!((0..=2).contains(&item.anim_kind), "{}", item.name());
        assert_eq!(
            item.pause_frame != 0,
            item.anim_kind == 2,
            "{}",
            item.name()
        );
        assert_eq!(item.pitch, 0, "{}", item.name());
    }
    let kinds = |k: i32| items.iter().filter(|i| i.anim_kind == k).count();
    assert_eq!([kinds(0), kinds(1), kinds(2)], [21, 9, 3]);
    // Caméra : 20,0 en général, 29,75 pour ITM20 à ITM24 et la fiche `ITM18.bin`, qui porte le
    // nom `ITM13` (relevé `items_view.lua`).
    let far: Vec<String> = items
        .iter()
        .filter(|i| i.camera_distance == 0x1DC00)
        .map(Item::name)
        .collect();
    assert_eq!(far, ["ITM13", "ITM20", "ITM21", "ITM22", "ITM23", "ITM24"]);
    // Les lampes : dans les 32 `ITMnn`, la 0 blanche vers (1, −1, −1) ; dans `item_nd` (qui se
    // nomme aussi `ITM11`), noire ; les trois autres noires partout.
    let white = items.iter().filter(|i| i.lamps[0].color == [31; 3]).count();
    assert_eq!(white, 32);
    for item in &items {
        assert_eq!(
            item.lamps[0].direction[1..],
            [-0x1000, -0x1000],
            "{}",
            item.name()
        );
        assert!(item.lamps[1..].iter().all(|l| l.color == [0; 3]));
    }
}
