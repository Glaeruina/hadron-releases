//! La carte du monde (Phase 13) : les cartes de la ville posées comme dans la maquette
//! (`out/maquettes/monde/`, positions calculées par `monde_assets.py`), la mer sous la mare de
//! Flancolline, les lieux de chaque région, et le temps du calcul. Sans ROM, test ignoré.

use hadron_assets::world_map::{RegionId, WorldMapArt};

use crate::files::rom;

#[test]
fn the_world_map_lays_the_town_like_the_mockup() {
    let Some(rom) = rom() else {
        eprintln!("ROM absente : test ignoré");
        return;
    };
    let started = std::time::Instant::now();
    let art = WorldMapArt::load(rom).expect("carte du monde");
    eprintln!("carte du monde calculée en {:?}", started.elapsed());
    let town = art.region(RegionId::Town);
    let at = |name: &str| town.tiles.iter().find(|t| t.name == name).expect(name).at;
    // Les positions de la maquette (pixels du jeu, all_map000 à l'origine).
    assert_eq!(at("all_map000"), (0, 0));
    assert_eq!(at("all_map001"), (-512, 0));
    assert_eq!(at("all_map002"), (464, 0));
    assert_eq!(at("all_map003"), (0, -512));
    assert_eq!(at("all_map004"), (-1024, -48));
    assert_eq!(at("all_map005"), (560, -288));
    let island = art.region(RegionId::Island);
    let isle = |name: &str| island.tiles.iter().find(|t| t.name == name).expect(name).at;
    assert_eq!(isle("isle_map001"), (512, -64));
    assert_eq!(isle("entrance_square"), (32, -448));
    assert_eq!(isle("jungleD1"), (1568, -2448));
    // La mare de Flancolline (le vide d'all_map002, x 340 à 410, y 290 à 390) : de la mer.
    let pond = town
        .tiles
        .iter()
        .position(|t| t.name == "all_map002")
        .unwrap();
    let t = &town.tiles[pond];
    let k = town.k as i32;
    let (x, y) = (
        (t.at.0 + 375 - town.origin.0) / k,
        (t.at.1 + 340 - town.origin.1) / k,
    );
    assert_eq!(
        town.kind[y as usize * town.w + x as usize],
        2,
        "la mare est de la mer"
    );
    // Les lieux : le Robo Club, la caverne du sage, la Coupe Robo, chacun une seule fois.
    let has = |r: RegionId, to: &str| art.region(r).places.iter().filter(|p| p.to == to).count();
    assert_eq!(has(RegionId::Town, "sta_lobby"), 1);
    assert_eq!(has(RegionId::Town, "m_passage01"), 1);
    assert_eq!(has(RegionId::Kazama, "m_room_A"), 1);
    assert_eq!(has(RegionId::Island, "GRC_arena"), 1);
    assert_eq!(
        has(RegionId::Kazama, "m_passage03"),
        0,
        "pas les sentiers parallèles"
    );
    // Les images se peignent, toutes cartes connues ou non.
    let shown = vec![true; town.tiles.len()];
    let (image, w, h) = town.layer(&shown).paint(&art.sea, 0, [2, 3, 4, 5]);
    assert_eq!((w, h), (town.w + 6, town.h + 8));
    assert_eq!(image.len(), w * h * 4);
    let mut first = vec![false; town.tiles.len()];
    first[0] = true;
    let started = std::time::Instant::now();
    let layer = art.world_layer(&first, false);
    eprintln!("vue du monde calculée en {:?}", started.elapsed());
    let started = std::time::Instant::now();
    let (world, ..) = layer.paint(&art.world_sea, 3, [0; 4]);
    eprintln!("vue du monde peinte en {:?}", started.elapsed());
    assert_eq!(world.len(), art.world.w * art.world.h * 4);
}
