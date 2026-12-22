//! La table des cartes lue dans l'overlay 3 contre la visite de BizHawk (EXP-072, partie c) :
//! chaque ligne `V` de `maps_visit.log` donne le nom (Shift-JIS, hexa), le nom de fichier, le
//! nombre de passages et le passage d'arrivée de partie neuve (0 si aucun) que le jeu a lus
//! dans sa mémoire. Sans ROM ni relevé, le test l'annonce et s'arrête.

use hadron_assets::{MAP_COUNT, map_table, return_warp};

use crate::files::{rom, trace};

#[test]
fn the_map_table_matches_the_visit() {
    let (Some(rom), Some(log)) = (rom(), trace("traces/maps/visit/maps_visit.log")) else {
        eprintln!("ROM ou relevé absents : test ignoré");
        return;
    };
    let table = map_table(rom).expect("table des cartes");
    assert_eq!(table.len(), MAP_COUNT);
    let mut seen = 0;
    for line in log.lines().filter(|l| l.starts_with("V;")) {
        let f: Vec<&str> = line.split(';').collect();
        let id: usize = f[1].parse().expect("n°");
        let map = &table[id];
        let name: String = map.name.iter().map(|b| format!("{b:02X}")).collect();
        assert_eq!(name, f[2], "carte {id} : nom");
        assert_eq!(map.file, f[3], "carte {id} : fichier");
        assert_eq!(map.warps.len().to_string(), f[4], "carte {id} : passages");
        // Le passage d'arrivée de partie neuve : présent chez nous si et seulement si le jeu
        // en a trouvé un.
        assert_eq!(
            return_warp(&table, id, 0).is_some(),
            f[5] != "0",
            "carte {id} : passage d'arrivée"
        );
        seen += 1;
    }
    assert_eq!(seen, MAP_COUNT, "toutes les cartes visitées");
    // Les images : 133 noms distincts, dont un seul sans archive (`sc_A_battleroom`, carte 20 :
    // la ville reste affichée à la visite) ; les 132 autres sont les 132 archives `smap`.
    let mut pictures: Vec<&str> = table.iter().map(|m| m.picture()).collect();
    pictures.sort_unstable();
    pictures.dedup();
    let missing: Vec<&str> = pictures
        .iter()
        .copied()
        .filter(|p| hadron_assets::plain_file(rom, &format!("smap/{p}.lz/char.NCGR")).is_err())
        .collect();
    assert_eq!(pictures.len(), 133, "images distinctes");
    assert_eq!(missing, ["sc_A_battleroom"], "images sans archive");
}
