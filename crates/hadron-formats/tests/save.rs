//! Le juge de la sauvegarde (étape 11.2, partie a, EXP-066) : notre lecture de la puce rend
//! les blocs que le jeu a mis en mémoire au démarrage (`tools/bizhawk-lua/save_dump.lua`,
//! depuis `explo-map.State`).
//!
//! Sans le relevé, le test l'annonce et se termine sans rien vérifier.

use hadron_formats::{BlockKind, BlockRead, read_block, read_save, write_to_vec};

use crate::files::repo_root;

/// Le fichier `traces/save/<name>` ; `None` (et un message) s'il manque.
fn dumped(name: &str) -> Option<Vec<u8>> {
    let path = repo_root().join("traces/save").join(name);
    let bytes = std::fs::read(&path).ok();
    if bytes.is_none() {
        eprintln!("{} absent : test ignoré.", path.display());
    }
    bytes
}

/// L'octet du drapeau « état de la carte rangé » (`0x020CEC10`) : levé quand la partie a été
/// sauvée, remis à 0 par `AdvDirectorInit` dès que la carte a repris cet état.
const MAP_STATE_STORED: usize = 0x3728;

#[test]
fn our_reading_is_what_the_game_put_in_memory() {
    let (Some(sram), Some(system), Some(game)) =
        (dumped("sram.bin"), dumped("system.bin"), dumped("game.bin"))
    else {
        return;
    };
    let save = read_save(&sram).expect("puce lisible");
    assert!(!save.broken);

    // Le bloc système : identique, et il se réécrit à l'identique.
    let ours = save.system.expect("bloc système");
    assert_eq!(write_to_vec(&ours).unwrap(), system);

    // Le bloc de partie : identique, sauf le drapeau de l'état rangé, déjà repris.
    let ours = write_to_vec(&save.game.expect("bloc de partie")).unwrap();
    let differ: Vec<usize> = (0..game.len()).filter(|&i| ours[i] != game[i]).collect();
    assert_eq!(differ, [MAP_STATE_STORED]);
    assert_eq!((ours[MAP_STATE_STORED], game[MAP_STATE_STORED]), (1, 0));

    // Le bloc E600 : la copie lue est celle de la mémoire.
    if let Some(e600) = dumped("e600.bin") {
        assert_eq!(
            read_block(&sram, BlockKind::E600),
            BlockRead::Valid(&e600[..])
        );
    }
}
