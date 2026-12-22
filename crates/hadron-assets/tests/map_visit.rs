//! Les visites entières rejouées contre le jeu, tour par tour (EXP-072, étape 12.3 c2) : pour
//! chaque visite de `maps_visit.lua` (`traces/maps/arrive/`, carnet `map_film.log`), la carte
//! montée à la fin de son chargement (`enter_map`), puis chaque tour du carnet avec les touches
//! que le jeu a lues : l'entrée, le demi-tour, le passage franchi à pied, le fondu au noir, le
//! changement de carte (`pass_to_map` ; ses 6 premiers tours ne font que lire la manette),
//! l'entrée sur l'autre carte. Après chaque tour : l'état, le joueur, la caméra, le générateur,
//! les chibis et le fondu de l'écran du haut, comparés à la tête du tour suivant.
//!
//! Image : le film de chaque visite, image par image, refait par nous.
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use std::collections::BTreeMap;

use hadron_assets::{MAP_COUNT, approach, enter_map, map_table, pass_to_map, return_warp};
use hadron_sim::Rand;
use hadron_sim::adventure::Field;

use crate::files::{repo_root, rom, trace};
use crate::map_walk::{Tour, actors, anim_lines, player_line, step, tours};

pub(crate) const VISITS: &str = DIR;

const DIR: &str = "traces/maps/arrive";

/// Les visites encore différentes, nommées (cliquet) : la carte 43, le chibi `robo` partagé dont
/// le nom est lu dans le tas (voir `map_arrive`) `[INCONNU]`.
const RESTES: [usize; 1] = [43];

/// L'état d'un tour comparable au carnet (joueur, caméra, générateur, chibis, fondu du haut).
fn differs(field: &Field, next: &Tour) -> Option<String> {
    let fade = &field.fades[1];
    let ours_fade = vec![
        i64::from(fade.active),
        i64::from(fade.out),
        i64::from(fade.level),
    ];
    let checks = [
        ("état", field.state != next.state),
        (
            "joueur",
            player_line(&field.actors[field.player]) != next.player,
        ),
        ("caméra", (field.camera.x, field.camera.y) != next.camera),
        ("générateur", field.rand.state() != next.rand),
        ("chibis", anim_lines(field) != next.anims),
        ("fondu du haut", ours_fade[..] != next.fades[3..6]),
    ];
    let bad: Vec<&str> = checks.iter().filter(|c| c.1).map(|c| c.0).collect();
    (!bad.is_empty()).then(|| {
        format!(
            "{} (état nous {} jeu {} ; joueur nous {:?} jeu {:?} ; fondu nous {ours_fade:?} jeu {:?})",
            bad.join(", "),
            field.state,
            next.state,
            player_line(&field.actors[field.player]),
            next.player,
            &next.fades[3..6]
        )
    })
}

/// Le carnet de chaque visite (`map_film.log`, découpé aux lignes `V;id`), tour par tour.
pub(crate) fn visit_tours(film: &str) -> BTreeMap<usize, Vec<Tour>> {
    let mut chunks: BTreeMap<usize, String> = BTreeMap::new();
    let mut current = None;
    for line in film.lines() {
        if let Some(id) = line.strip_prefix("V;") {
            current = id.parse().ok();
            continue;
        }
        if let Some(id) = current {
            let c = chunks.entry(id).or_default();
            c.push_str(line);
            c.push('\n');
        }
    }
    chunks.into_iter().map(|(id, t)| (id, tours(&t))).collect()
}

/// Rejoue la visite `id` depuis la fin de son chargement : après chaque tour rejoué, `each(k,
/// field)`, où `k + 1` est le rang du tour du carnet dont la tête suit ; s'arrête quand `each`
/// rend faux. Rend le nombre de tours rejoués, `None` si la visite n'a pas de chargement fini.
pub(crate) fn replay(
    rom: &hadron_rom::Rom,
    table: &[hadron_assets::MapEntry],
    block: &[u8],
    id: usize,
    ts: &[Tour],
    mut each: impl FnMut(usize, &Field) -> bool,
) -> Option<usize> {
    // Le tour qui finit le chargement : le dernier à l'état 0x19 avant le premier 0x18.
    let end = ts.iter().position(|t| t.state == 0x18)? - 1;
    let crossed = return_warp(table, id, 0).map(|(s, k)| approach(&table[s].warps[k]));
    let mut field = enter_map(
        rom,
        table,
        id,
        block,
        "",
        crossed,
        Rand::from_seed(ts[0].rand),
    )
    .expect("carte montée");
    let (mut k, mut count) = (end, 0);
    while k + 1 < ts.len() {
        if field.loading().is_some() {
            // Les pas 0 à 5 du changement de carte : la manette seule ; le pas 6 monte la
            // carte, puis finit son tour.
            for j in k..k + 6 {
                field.pad.read(ts[j + 1].keys, ts[j].since);
            }
            k += 6;
            if k + 1 >= ts.len() {
                break;
            }
            pass_to_map(rom, table, block, "", &mut field).expect("passage");
        }
        step(&mut field, &ts[k], &ts[k + 1]);
        count += 1;
        if !each(k, &field) {
            break;
        }
        k += 1;
    }
    Some(count)
}

#[test]
fn every_visit_matches_the_game_tour_by_tour() {
    let (Some(rom), Some(film)) = (rom(), trace(format!("{DIR}/map_film.log"))) else {
        eprintln!("ROM ou relevé absents : test ignoré");
        return;
    };
    let block =
        std::fs::read(repo_root().join(DIR).join("save_game.bin")).expect("bloc de partie relevé");
    let table = map_table(rom).expect("table des cartes");
    let visits = visit_tours(&film);
    // Le tour du relevé de la seconde carte (`D;b;image;tour`).
    let visit = trace(format!("{DIR}/maps_visit.log")).expect("journal de la visite");
    let mut second: BTreeMap<usize, usize> = BTreeMap::new();
    let mut current = None;
    for line in visit.lines() {
        let f: Vec<&str> = line.split(';').collect();
        match (f[0], f.get(1).copied()) {
            ("V", Some(id)) => current = id.parse().ok(),
            ("D", Some("b")) => {
                if let Some(id) = current {
                    second.insert(id, f[3].parse().expect("tour"));
                }
            }
            _ => {}
        }
    }
    let (mut judged, mut whole, mut total, mut seconds) = (0, 0, 0, 0);
    let mut first_errors = Vec::new();
    let mut differ = Vec::new();
    for id in 0..MAP_COUNT {
        let Some(ts) = visits.get(&id) else {
            continue;
        };
        let mut error = None;
        let Some(count) = replay(rom, &table, &block, id, ts, |k, field| {
            // Au premier tour libre de la seconde carte : tous les personnages, contre le
            // directeur relevé.
            if second.get(&id) == Some(&(k + 2)) {
                let dump = std::fs::read(repo_root().join(format!("{DIR}/m{id}/b/director.bin")))
                    .expect("directeur relevé");
                let mut ours = field.actors.clone();
                // L'animation gardée : sa présence seule ; `anim_changed` n'est qu'à nous.
                for a in &mut ours {
                    a.deferred_anim = a.deferred_anim.map(|_| (0, 0, 0));
                    a.anim_changed = false;
                }
                let want = actors(&dump);
                if ours != want {
                    let n = (0..ours.len().max(want.len())).find(|&n| ours.get(n) != want.get(n));
                    error = Some(format!(
                        "carte {id} ({}), seconde carte : {} personnages (jeu {}), n° {n:?}\n  \
                         nous {:?}\n  jeu  {:?}",
                        table[id].file,
                        ours.len(),
                        want.len(),
                        n.and_then(|n| ours.get(n)),
                        n.and_then(|n| want.get(n)),
                    ));
                    return false;
                }
                seconds += 1;
            }
            if let Some(e) = differs(field, &ts[k + 1]) {
                error = Some(format!(
                    "carte {id} ({}), après le tour {k} (image {}) : {e}",
                    table[id].file, ts[k].image
                ));
                return false;
            }
            true
        }) else {
            continue;
        };
        judged += 1;
        total += count;
        match error {
            None => whole += 1,
            Some(e) => {
                differ.push(id);
                if !RESTES.contains(&id) && first_errors.len() < 6 {
                    first_errors.push(e);
                }
            }
        }
    }
    eprintln!(
        "visites identiques jusqu'au bout : {whole} sur {judged} ({total} tours rejoués ; \
         {seconds} secondes cartes, tous leurs personnages)"
    );
    assert!(judged >= 175, "{judged} visites jugées");
    assert!(first_errors.is_empty(), "{}", first_errors.join("\n"));
    assert_eq!(
        differ, RESTES,
        "restes (cliquet) : à mettre à jour quand ils changent"
    );
}
