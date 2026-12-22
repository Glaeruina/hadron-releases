//! Le HUD pendant des coups reçus (EXP-040, palier C ; relevé `tools/bizhawk-lua/hud_probe.lua`
//! sur le film de la réaction) : l'objet combo de l'adversaire (`hadron_sim::combo`) et les
//! étiquettes du haut (traînée, marques HIT / DOWN / REBIRTH) contre le jeu.
//!
//! Image : le film de la réaction est rejoué comme dans `react_film.rs` (notre Robo depuis la
//! manette, l'adversaire simulé). À chaque pas :
//! 1. l'ardoise des coups de l'adversaire (combo `S₂ + 0x39D0`, 10 mots) doit être celle que le
//!    jeu avait à l'entrée de l'`UpdateRobo` suivant (lignes `W`) ;
//! 2. nos étiquettes et le compteur « HIT / DAMAGE » (OAM du haut, hors « START Back ») doivent
//!    être l'OAM du jeu à la fin de l'image de l'`UpdateRobo` + 2 (lignes `O`) ;
//! 3. de même l'OAM du bas (lignes `B`) : vitesse, jauges des armes (notre pistolet tire) ;
//! 4. le HUD « un seul écran » (13.5) reçoit à chaque pas les chiffres de cet écran du bas : sa
//!    jauge du pistolet entamée ou en attente quand le pistolet a tiré, pleine sinon.
//!
//! Sans ROM ou sans relevé, le test l'annonce et s'arrête.

use std::collections::BTreeMap;
use std::sync::Arc;

use hadron_assets::Loadout;
use hadron_assets::OUR_BODY;
use hadron_assets::Venue;
use hadron_assets::{load_our_params, load_poser, load_terrain};
use hadron_client::software::SoftwareScene;
use hadron_difftest::Film;
use hadron_sim::combo::Combo;

use crate::files::{hex_bytes, rom, trace};

/// Les 10 mots d'un objet combo relevé, dans l'ordre de ses champs.
fn combo_words(c: &Combo) -> [i32; 10] {
    [
        i32::from(c.last_kind as u16) | (i32::from(c.hits as u16) << 16),
        c.best,
        c.shown,
        c.counts,
        c.damage,
        c.timer,
        c.mark,
        c.mark_timer,
        c.record_flash,
        c.total,
    ]
}

/// Les cases servies d'une OAM (cases 40 à 125, octets du relevé ou nôtres), hors OBJ tournés
/// (« START Back »).
fn labels(bytes: &[u8]) -> Vec<[u16; 3]> {
    bytes
        .chunks(8)
        .map(|e| std::array::from_fn(|k| u16::from_le_bytes([e[2 * k], e[2 * k + 1]])))
        .filter(|w: &[u16; 3]| w[0] != 0x00C0 && w[0] & 0x300 != 0x300)
        .collect()
}

#[test]
fn the_hud_follows_the_hits() {
    let (Some(rom), Some(text), Some(probe)) = (
        rom(),
        trace("traces/react_film.log"),
        trace("traces/hud_probe.log"),
    ) else {
        return;
    };
    let venue = Venue::garage();
    let loadout = Loadout::new(OUR_BODY);
    let params = load_our_params(rom, &venue, &loadout).expect("réglages");
    let film = Film::parse(&text).expect("film lisible");
    let foe = film
        .foe(params.foe.clone())
        .expect("film à adversaire simulé");

    // Le relevé : combo de l'adversaire à l'entrée de son UpdateRobo (image → mots), OAM du
    // haut à la fin de chaque image où elle change.
    let mut combos: BTreeMap<u32, [i32; 10]> = BTreeMap::new();
    let mut oams: BTreeMap<u32, Vec<[u16; 3]>> = BTreeMap::new();
    let mut lows: BTreeMap<u32, Vec<[u16; 3]>> = BTreeMap::new();
    for line in probe.lines() {
        let f: Vec<&str> = line.split(';').collect();
        match (f[0], f.get(2)) {
            ("W", Some(&"2")) => {
                let b = hex_bytes(f[3]);
                let words = std::array::from_fn(|k| {
                    i32::from_le_bytes([b[4 * k], b[4 * k + 1], b[4 * k + 2], b[4 * k + 3]])
                });
                combos.insert(f[1].parse().unwrap(), words);
            }
            ("O", _) => {
                oams.insert(f[1].parse().unwrap(), labels(&hex_bytes(f[2])));
            }
            ("B", _) => {
                lows.insert(f[1].parse().unwrap(), labels(&hex_bytes(f[2])));
            }
            _ => {}
        }
    }
    let oam_at = |frame: u32| oams.range(..=frame).next_back().map(|(_, o)| o);
    let low_at = |frame: u32| lows.range(..=frame).next_back().map(|(_, o)| o);

    // L'image de l'`UpdateRobo` de l'adversaire à chaque pas du film : celle de sa ligne `R`,
    // rangée dans le pas qu'ouvre la dernière ligne `C` de notre caméra (comme `react_film.rs`).
    // Après un raté de cadence, elle peut différer d'une image de celle du pas (`steps[i].frame`).
    let mut robo_frames: Vec<Option<u32>> = vec![None; film.steps.len()];
    let (mut our_cam, mut step): (Option<String>, Option<usize>) = (None, None);
    for line in text.lines() {
        let f: Vec<&str> = line.split(';').collect();
        match f[0] {
            "C" if f.len() >= 52 => {
                let cam = our_cam.get_or_insert_with(|| f[2].to_string());
                if f[2] != cam.as_str() {
                    continue;
                }
                match step {
                    Some(i) => step = Some(i + 1),
                    None if f[3] == "4" => step = Some(0),
                    None => {}
                }
            }
            "R" if f.get(2) == Some(&"2") => {
                if let Some(i) = step.filter(|&i| i < robo_frames.len()) {
                    robo_frames[i] = f[1].parse().ok();
                }
            }
            _ => {}
        }
    }

    let terrain = Arc::new(load_terrain(rom, &venue, OUR_BODY).expect("arène"));
    let poser = Arc::new(load_poser(rom, OUR_BODY).expect("pose"));
    let mut t = film
        .start(params.mover)
        .with_gun(params.gun, params.duel)
        // La bombe et le pod de notre équipement : le jeu les porte (jauge et pods du bas).
        .with_bomb(params.bomb.0, params.bomb.1, params.bomb.2)
        .with_pod(params.pod.0, params.pod.1, params.pod.2)
        .with_terrain(terrain)
        .with_poser(poser)
        .with_simulated(foe);
    let mut scene = SoftwareScene::load(rom, &venue, &loadout).expect("scène");

    let (mut compared, mut busy) = (0, 0);
    let (mut drawn, mut gun_busy) = (0, 0);
    let mut marks = [0usize; 4];
    for i in 0..film.steps.len() - 1 {
        film.play(i, &mut t);
        scene.update_hud(&t);
        let ours = t.foe.as_ref().expect("adversaire").health.combo;
        // 1. L'ardoise : celle du jeu à l'entrée du pas suivant.
        let next = robo_frames[i + 1].unwrap_or(u32::MAX);
        if let Some(game) = combos.get(&next) {
            assert_eq!(
                combo_words(&ours),
                *game,
                "pas {} (image {}) : combo de l'adversaire",
                i + 1,
                next
            );
            compared += 1;
            if ours.damage != 0 || ours.mark != 0 {
                busy += 1;
            }
            marks[ours.mark.clamp(0, 3) as usize] += 1;
        }
        // 2. Les étiquettes : le jeu écrit l'OAM du tour au VBlank qui suit ; on la lit à la fin
        //    de l'image de l'`UpdateRobo` + 2 (relevé : vrai pour chacun des 835 pas).
        let mine = labels(&scene.top_oam().expect("OAM").to_bytes()[40 * 8..126 * 8]);
        let frame = robo_frames[i].expect("ligne R du pas") + 2;
        assert_eq!(
            Some(&mine),
            oam_at(frame),
            "pas {i} : étiquettes et compteur du haut (OAM à la fin de l'image {frame})"
        );
        // 3. L'écran du bas (vitesse, jauges : notre pistolet tire et attend sans cesse ici).
        let low = labels(&scene.bottom_oam().expect("OAM du bas").to_bytes()[4 * 8..67 * 8]);
        assert_eq!(
            Some(&low),
            low_at(frame),
            "pas {i} : OAM du bas (fin de l'image {frame})"
        );
        let gun = &t.armament.as_ref().expect("pistolet").gun;
        let busy_gun = gun.fired != 0 || gun.recovery != 0;
        if busy_gun {
            gun_busy += 1;
        }
        // 4. Le HUD « un seul écran » : les chiffres du même dessin.
        let hud = scene.hud().expect("chiffres du HUD « un seul écran »");
        assert_eq!(
            hud.gun.fill < 1.0 || hud.gun.waiting,
            busy_gun,
            "pas {i} : jauge du pistolet du HUD ({:?})",
            hud.gun
        );
        assert_eq!(
            hud.gun.waiting,
            gun.recovery != 0,
            "pas {i} : attente du pistolet"
        );
        drawn += 1;
    }
    eprintln!(
        "{compared} pas : combo de l'adversaire identique au jeu ({busy} avec traînée ou marque ; \
         marques 0 / HIT / DOWN / REBIRTH : {marks:?})"
    );
    eprintln!(
        "{drawn} pas : étiquettes et compteur du haut, OAM du bas identiques au jeu, HUD « un seul écran » d'accord ({gun_busy} avec la jauge du pistolet entamée ou en attente)"
    );
    assert!(compared > 800 && busy > 100 && gun_busy > 100);
}
