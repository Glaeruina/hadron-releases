//! L'entrée sur chaque carte rejouée contre le jeu (EXP-072, étape 12.3 c1) : pour chaque visite
//! de `maps_visit.lua` (`HADRON_DUMP`, `traces/maps/arrive/`), la carte montée par
//! `hadron_assets::enter_map` depuis le bloc de partie relevé, le passage d'arrivée de partie
//! neuve, le générateur du premier tour ; puis les deux tours qui font déjà marcher les
//! personnages ; les personnages comparés au directeur relevé en tête du premier tour libre.
//!
//! Image : le jeu a photographié la scène au lever du rideau, sur chaque carte ; on remonte le
//! décor nous-mêmes et on compare la photo.
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use std::collections::BTreeMap;

use hadron_assets::{MAP_COUNT, approach, enter_map, map_table, return_warp};
use hadron_sim::Rand;

use crate::files::{repo_root, rom, trace};
use crate::map_walk::actors;

const DIR: &str = "traces/maps/arrive";

/// Un tour du carnet : le générateur, et les chibis (n°, séquence, page, temps, vitesse,
/// allumé).
#[derive(Default)]
struct Tour {
    rand: u32,
    chibis: Vec<[i64; 6]>,
}

/// Les arrivées encore différentes, nommées (cliquet). Carte 43 (`neo_special`) : le chibi
/// n° 8 (`ROBO`, absent, au repos) garde chez le jeu la vitesse fixe 1,0 des `robo`. Un sprite
/// qui partage le fichier d'un précédent ne reçoit pas de nom (`AdvChibiSpriteLoad` ne le pose
/// que pour un sprite à soi ou un chibi du héros) : il garde l'ancien pointeur de son
/// emplacement, vers le tas libéré puis réutilisé, ici sur une chaîne « robo » (relevé
/// `map_dump.log` : `S;8;robo`), dans la ville du parc sur une chaîne vide (`S;18;`) `[INCONNU]`
/// (le contenu du tas). Le générateur reste identique : le tirage a bien lieu, puis la vitesse
/// est remise à 1,0. (Les cartes 9 et 44 attendaient `SubjectBattle` en mode 1, `SystemValueGet`
/// 0x96 à 0x9F et les opérandes de passage 8 et 9, écrits le 2026-12-03.) Le chargement arrête
/// encore quelques événements sur `DoorForce` (0x15), `MapCellObjSet` (0x1F) et `PartGive`
/// mode 2 (0x31) : portes, cellules et compte de pièces, que ce juge ne compare pas (12.3 c2).
const RESTES: [usize; 1] = [43];

#[test]
fn every_map_arrival_matches_the_game() {
    let (Some(rom), Some(film)) = (rom(), trace(format!("{DIR}/map_film.log"))) else {
        eprintln!("ROM ou relevé absents : test ignoré");
        return;
    };
    let root = repo_root().join(DIR);
    let block = std::fs::read(root.join("save_game.bin")).expect("bloc de partie relevé");
    let table = map_table(rom).expect("table des cartes");
    // Le carnet de chaque visite, tour par tour : le générateur (R) et les chibis (A : n°,
    // séquence, séquence lue, page, temps, vitesse, allumé), en tête du tour.
    let mut tours: BTreeMap<usize, Vec<Tour>> = BTreeMap::new();
    let mut current = None;
    for line in film.lines() {
        let f: Vec<&str> = line.split(';').collect();
        match f[0] {
            "V" => current = f[1].parse().ok(),
            "T" => {
                if let Some(id) = current {
                    tours.entry(id).or_default().push(Tour::default());
                }
            }
            "R" | "A" => {
                let Some(t) = current.and_then(|id| tours.get_mut(&id)?.last_mut()) else {
                    continue;
                };
                if f[0] == "R" {
                    t.rand = u32::from_str_radix(f[1], 16).expect("hexa");
                } else {
                    let n = |k: usize| f[k].parse::<i64>().expect("nombre");
                    t.chibis.push([n(1), n(2), n(4), n(5), n(6), n(7)]);
                }
            }
            _ => {}
        }
    }
    // Le tour du relevé de chaque arrivée (`D;a;image;tour`).
    let visit = trace(format!("{DIR}/maps_visit.log")).expect("journal de la visite");
    let mut dumped: BTreeMap<usize, usize> = BTreeMap::new();
    let mut current = None;
    for line in visit.lines() {
        let f: Vec<&str> = line.split(';').collect();
        match (f[0], f.get(1).copied()) {
            ("V", Some(id)) => current = id.parse().ok(),
            ("D", Some("a")) => {
                if let Some(id) = current {
                    dumped.insert(id, f[3].parse().expect("tour"));
                }
            }
            _ => {}
        }
    }
    let (mut judged, mut same) = (0, 0);
    let mut failures = Vec::new();
    let mut differ = Vec::new();
    for id in 0..MAP_COUNT {
        let Ok(dump) = std::fs::read(root.join(format!("m{id}/a/director.bin"))) else {
            continue;
        };
        judged += 1;
        let crossed = return_warp(&table, id, 0).map(|(s, k)| approach(&table[s].warps[k]));
        let mut field = enter_map(
            rom,
            &table,
            id,
            &block,
            "",
            crossed,
            Rand::from_seed(tours[&id][0].rand),
        )
        .expect("carte montée");
        // Le tour qui finit le chargement fait marcher les personnages ; au suivant (état 0x18
        // ou 0x16), le fondu d'entrée fini, l'état repasse à 0 en tête du tour et le tour joue
        // déjà la carte libre (la croix vide : le bit de course du joueur).
        field.tour(0, 2);
        field.tour(0, 2);
        // Le carnet au tour du relevé : le générateur, et chaque chibi chargé.
        let at = &tours[&id][dumped[&id] - 1];
        let chibis: Vec<[i64; 6]> = (0..field.chibis.len())
            .filter_map(|n| {
                let c = field.chibis[n].as_ref()?;
                Some([
                    n as i64,
                    c.sequence as i64,
                    c.page as i64,
                    i64::from(c.time),
                    i64::from(c.speed),
                    i64::from(c.active),
                ])
            })
            .collect();
        let want = actors(&dump);
        // Le relevé ne donne que la présence d'une animation gardée (une adresse).
        for a in &mut field.actors {
            a.deferred_anim = a.deferred_anim.map(|_| (0, 0, 0));
        }
        let player = usize::from(dump[0x2D0]);
        let followed = i32::from_le_bytes(dump[0x4A10..0x4A14].try_into().expect("4 octets"));
        let ok = field.actors == want
            && field.player == player
            && field.followed as i32 == followed
            && chibis == at.chibis
            && field.rand.state() == at.rand;
        if ok {
            same += 1;
        } else {
            differ.push(id);
        }
        if !ok && !RESTES.contains(&id) && failures.len() < 8 {
            let first = (0..want.len().max(field.actors.len()))
                .find(|&k| field.actors.get(k) != want.get(k));
            failures.push(format!(
                "carte {id} ({}) : {} personnages (jeu {}), joueur {} (jeu {player}), suivi {} \
                 (jeu {followed}) ; générateur {:08X} (jeu {:08X}) ; premier écart n° \
                 {first:?}\n  nous {:?}\n  jeu  {:?}\n  chibis nous {:?}\n  chibis jeu  {:?}",
                table[id].file,
                field.actors.len(),
                want.len(),
                field.player,
                field.followed,
                field.rand.state(),
                at.rand,
                first.and_then(|k| field.actors.get(k)),
                first.and_then(|k| want.get(k)),
                chibis,
                at.chibis,
            ));
        }
    }
    eprintln!("arrivées identiques : {same} sur {judged}");
    assert!(judged >= 180, "{judged} arrivées relevées");
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert_eq!(
        differ, RESTES,
        "restes (cliquet) : à mettre à jour quand ils changent"
    );
}
