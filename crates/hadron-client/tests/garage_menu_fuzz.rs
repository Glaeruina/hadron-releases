//! Le menu du Garage sous des touches au hasard (rapport du développeur, 2026-11-29) : jamais
//! le curseur de la liste montré sans aucune entrée, même 40 tours plus tard sans touche
//! (une colonne changée pendant le dépliage laissait les entrées cachées pour toujours :
//! `GarageTopSubMenuHide` met tous leurs drapeaux à 0).
//!
//! Sans ROM ni sauvegarde relevée, le test s'arrête.

#[test]
fn the_menu_list_never_stays_hidden() {
    use hadron_sim::adventure::Pad;
    use hadron_sim::garage::{Garage, Touch};
    let Some(save) = crate::assets_common::dumped_save() else {
        return;
    };
    let Some(shared) = crate::files::shared_rom() else {
        return;
    };
    let assets = hadron_client::garage_scene::GarageAssets::load(&shared, &save).unwrap();
    for seed in 0..20u32 {
        let mut g = Garage::from_map(-16, assets.tiers).with_parts(assets.parts.clone(), 1234);
        let mut pad = Pad::default();
        let mut lcg = seed.wrapping_mul(2654435761).wrapping_add(1);
        let mut hist: Vec<u16> = Vec::new();
        let mut hold = 0u16;
        let mut left = 0;
        for k in 0..2000 {
            if left == 0 {
                lcg = lcg.wrapping_mul(1664525).wrapping_add(1013904223);
                let choices = [0u16, 0x10, 0x20, 0x40, 0x80, 0x1, 0x2, 0];
                hold = choices[(lcg >> 24) as usize % choices.len()];
                // Pas de A dans les colonnes qui ouvrent un écran (rester au menu).
                if hold == 0x1 && g.column != 0 {
                    hold = 0;
                }
                left = 1 + (lcg >> 8) as usize % 6;
            }
            left -= 1;
            hist.push(hold);
            pad.read(hold, 2);
            let touch = Touch {
                was_down: false,
                down: false,
                x: 128,
                y: 96,
            };
            let out = g.tour(&mut pad, touch, 2);
            if out.done {
                break;
            }
            let t = &g.top;
            if g.state == 0 && t.cursor.shown() && !t.items.iter().any(|i| i.shown()) {
                // Persiste-t-il sans touche ?
                let mut h = g.clone();
                let mut p2 = pad.clone();
                for _ in 0..40 {
                    p2.read(0, 2);
                    h.tour(&mut p2, touch, 2);
                }
                let t2 = &h.top;
                if !(h.state == 0 && t2.cursor.shown() && !t2.items.iter().any(|i| i.shown())) {
                    continue;
                }
                panic!(
                    "essai {seed}, tour {k}, colonne {} curseur {:?} entrées {:?} ; touches {:?}",
                    g.column,
                    t.cursor.flags,
                    t.items.iter().map(|i| i.flags).collect::<Vec<_>>(),
                    &hist[hist.len().saturating_sub(30)..]
                );
            }
        }
    }
}
