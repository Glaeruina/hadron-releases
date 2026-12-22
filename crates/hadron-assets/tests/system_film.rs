//! L'écran System contre le jeu, tour par tour (EXP-067, System, partie c) : le carnet de
//! `tools/bizhawk-lua/system_film.lua` (`traces/menus/system_tours/system_film.log`, touches de
//! `system.keys`, depuis `explo-map.State`).
//!
//! Chaque séance de l'écran (de son premier dessin à sa fin, ligne `E`) est rejouée par
//! `hadron_sim::options::SystemScreen` avec les touches tenues que le jeu a lues (lignes `G`)
//! et les images vraiment écoulées entre deux tours : après chaque tour, l'écran (ligne `T`),
//! les deux fondus (`F`), la manette entière (`G`, compteurs de répétition compris) et les sons
//! demandés (`S`) doivent être ceux du jeu ; la séance doit finir au tour où le jeu sort.
//!
//! Sans le relevé, le test l'annonce et s'arrête.

use hadron_sim::adventure::Pad;
use hadron_sim::fade::ScreenFade;
use hadron_sim::options::SystemScreen;

use hadron_formats::{BlockKind, SAVE_SIZE, SystemBlock, write_block};

use crate::files::{repo_root, trace};

use crate::common::{SYSTEM_TOURS_LOG as LOG, system_sessions as sessions};

/// L'écran dans l'ordre de la ligne `T` (sans `+0x20` ni `+0x30`, qui ne bougent pas ici).
fn screen_line(s: &SystemScreen) -> Vec<i64> {
    let mut v = vec![i64::from(s.line), i64::from(s.value)];
    v.extend(s.values.iter().map(|&x| i64::from(x)));
    v.push(i64::from(s.confirming));
    v.push(if s.leaving { -1 } else { 0 });
    v
}

/// Un fondu dans l'ordre de la ligne `F` : écran, en cours, sens, couleur, pas, niveau, attente.
fn fade_line(f: &ScreenFade) -> Vec<i64> {
    vec![
        i64::from(f.screen),
        i64::from(f.active),
        i64::from(f.out),
        i64::from(f.white),
        i64::from(f.step),
        i64::from(f.level),
        i64::from(f.delay),
    ]
}

fn pad_line(p: &Pad) -> Vec<u16> {
    let mut v = vec![0, p.pressed, p.released, p.held];
    v.extend(p.counters);
    v
}

#[test]
fn the_system_screen_follows_the_game() {
    let Some(text) = trace(LOG) else { return };
    let sessions = sessions(&text);
    assert_eq!(
        sessions.len(),
        2,
        "deux séances : annulée, puis enregistrée"
    );
    let mut saved = Vec::new();
    let mut compared = 0;
    for (n, (tours, end)) in sessions.iter().enumerate() {
        let first = &tours[0];
        // Les réglages du bloc système au départ : ceux que montre le premier dessin.
        let v = &first.screen[2..5];
        let camera = if v[2] != 0 { 7 } else { 6 };
        let mut screen =
            SystemScreen::new(v[0] as u8, if v[1] != 0 { 5 } else { 0 }, camera, false);
        assert_eq!(
            screen_line(&screen),
            first.screen[..7],
            "séance {n} : départ"
        );
        assert_eq!(
            fade_line(&screen.fades[0]),
            first.fades[0],
            "séance {n} : fondu du haut au départ"
        );
        let mut pad = Pad {
            pen: None,
            pressed: first.pad[1],
            released: first.pad[2],
            held: first.pad[3],
            counters: std::array::from_fn(|k| first.pad[4 + k]),
        };
        for k in 1..tours.len() {
            let tour = &tours[k];
            // La manette lue à la fin du tour d'avant : les touches tenues que le jeu a lues ;
            // la répétition ajoute les images du tour d'avant (`FramesSinceLastTick`, relevées
            // en fin de ligne `T`) : 2 d'ordinaire, davantage au chargement.
            let frames = tours[k - 1].screen[9];
            pad.read(tour.pad[3], u16::try_from(frames).expect("images"));
            let ours = screen.tour(&mut pad);
            let at = format!("séance {n}, tour {k} (image {})", tour.image);
            assert_eq!(ours.sounds, tour.sounds, "{at} : sons");
            if let Some(bytes) = ours.saved {
                saved.push(bytes);
            }
            assert_eq!(screen_line(&screen), tour.screen[..7], "{at} : écran");
            for s in 0..2 {
                assert_eq!(
                    fade_line(&screen.fades[s]),
                    tour.fades[s],
                    "{at} : fondu {s}"
                );
            }
            assert_eq!(pad_line(&pad)[1..], tour.pad[1..16], "{at} : manette");
            // Le dernier tour dessiné est celui qui sort (fin de l'écran à l'image `end`).
            assert_eq!(
                ours.done,
                k == tours.len() - 1,
                "{at} : sortie (fin à l'image {end})"
            );
            compared += 1;
        }
    }
    eprintln!("{compared} tours identiques au jeu (écran, fondus, manette, sons)");
    // La seconde séance enregistre D, Lefty, REAR : le bloc système de la fin du relevé.
    assert_eq!(saved, [[3, 5, 7]], "octets enregistrés");
    // Partie e3 : ces octets posés dans le bloc système du départ (en mémoire, `0x020C9208`),
    // puis le bloc scellé comme le jeu l'écrit, redonnent celui de la fin, octet pour octet.
    let dir = repo_root().join("traces/menus/system_tours");
    let (Ok(start), Ok(end)) = (
        std::fs::read(dir.join("system_start.bin")),
        std::fs::read(dir.join("system_end.bin")),
    ) else {
        eprintln!("blocs système du relevé absents : écriture non jugée");
        return;
    };
    let mut block: SystemBlock =
        binrw::BinRead::read(&mut std::io::Cursor::new(&start)).expect("bloc");
    let [config, hand, camera] = saved[0];
    (block.key_config, block.garage_hand, block.camera_option) = (config, hand, camera);
    let mut chip = vec![0xFF; SAVE_SIZE];
    let sealed = write_block(&mut chip, BlockKind::System, &block.to_bytes()).expect("écriture");
    assert_eq!(sealed, end, "bloc système écrit");
    assert_eq!(chip[..0x34], end[..], "première copie");
    assert_eq!(chip[0x100..0x134], end[..], "seconde copie");
    eprintln!(
        "bloc système écrit identique à celui du jeu (CRC {:08X})",
        block_crc(&end)
    );
}

/// Le CRC rangé à la fin du bloc système.
fn block_crc(block: &[u8]) -> u32 {
    u32::from_le_bytes(block[0x30..0x34].try_into().expect("4 octets"))
}
