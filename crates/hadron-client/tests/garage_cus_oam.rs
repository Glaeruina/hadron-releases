//! Les sprites de la liste de *Customize* contre le jeu (EXP-067, Garage, G2 partie d) : aux
//! états relevés pendant une liste, l'OAM du moteur B (l'objet `GarageCusObj`), les séances des
//! trois films rejouées tour par tour par la simulation.
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use hadron_client::garage_list::ListSprites;
use hadron_client::hud2d::Oam;
use hadron_sim::adventure::Pad;
use hadron_sim::garage::{Garage, Parts, Touch};

use crate::battle_data_top::{hidden, read_bytes};
use crate::files::{repo_root, rom};
use crate::items_replay::game_oam;

const FILMS: [&str; 3] = ["customize", "customize_unlock", "customize_touch"];

/// Les cases de l'OAM du moteur B que remplit l'objet de la liste (le texte vient après).
pub const CUS_OAM: (usize, usize) = (0, 0x30);

/// Un tour du carnet : image, durée, touches tenues, stylet, état du générateur, image de sa
/// fin (`R`, l'OAM envoyée juste après).
pub struct Logged {
    pub image: i64,
    pub flushed: Option<i64>,
    pub frames: i32,
    pub held: u16,
    pub touch: Vec<i64>,
    pub rand: u32,
}

/// Le carnet : le départ, le déblocage, les drapeaux, les séances.
pub fn read_log(text: &str) -> (i64, bool, Vec<Vec<u8>>, Vec<Vec<Logged>>) {
    let (mut base, mut unlock, mut flags, mut sessions) = (0, false, Vec::new(), Vec::new());
    let mut cur: Option<Vec<Logged>> = None;
    for line in text.lines() {
        let f: Vec<&str> = line.split(';').collect();
        let last = cur.as_mut().and_then(|s| s.last_mut());
        match (f[0], last) {
            ("#", _) if f.get(1) == Some(&"départ") => {
                base = f[2].parse().unwrap();
                unlock = f[4] == "1";
            }
            ("D", _) => flags.push(
                f[2..]
                    .iter()
                    .map(|v| u8::from_str_radix(v, 16).unwrap())
                    .collect(),
            ),
            ("V", _) => cur = Some(Vec::new()),
            ("T", _) => cur.as_mut().unwrap().push(Logged {
                image: f[1].parse().unwrap(),
                flushed: None,
                frames: f[f.len() - 1].parse().unwrap(),
                held: 0,
                touch: Vec::new(),
                rand: 0,
            }),
            ("G", Some(t)) => t.held = u16::from_str_radix(f[4], 16).unwrap(),
            ("P", Some(t)) => t.touch = f[1..].iter().map(|v| v.parse().unwrap()).collect(),
            ("N", Some(t)) => t.rand = u32::from_str_radix(f[1], 16).unwrap(),
            ("R", Some(t)) if t.flushed.is_none() => t.flushed = Some(f[1].parse().unwrap()),
            ("E", _) => sessions.push(cur.take().unwrap()),
            _ => {}
        }
    }
    (base, unlock, flags, sessions)
}

/// Les pièces de la sauvegarde relevée, avec les drapeaux du carnet ; le jeu de la partie.
pub fn film_parts(
    rom: &hadron_rom::Rom,
    flags: &[Vec<u8>],
    unlock: bool,
) -> (Parts, hadron_formats::GameBlock) {
    let bytes = std::fs::read(repo_root().join("traces/save/sram.bin")).expect("puce relevée");
    let save = hadron_formats::read_save(&bytes).expect("sauvegarde");
    let saved = hadron_assets::read_saved_game(rom, &save).expect("partie");
    let game = save.game.clone().expect("bloc de partie");
    let mut parts = hadron_assets::garage_parts(rom, &game, &saved.loadout).expect("pièces");
    for (slot, f) in flags.iter().take(5).enumerate() {
        for (line, &v) in parts.catalogs[slot].lines.iter_mut().zip(f) {
            line.flags = if unlock && v != 0 { v | 0x0F } else { v };
        }
    }
    (parts, game)
}

/// Le rang de saleté (0 à 3) et la possession de chaque ligne de l'onglet courant.
pub fn tab_rows(garage: &Garage, game: &hadron_formats::GameBlock) -> Vec<(bool, i32)> {
    let slot = garage.list.slot;
    let catalog = &garage.parts.catalogs[slot];
    let family = hadron_formats::PartFamily::ALL[slot];
    catalog
        .tab_lines(garage.list.tab)
        .iter()
        .map(|&k| {
            let tier = i32::from(game.part_dirt_overall(family, k)).clamp(1, 4) - 1;
            (catalog.lines[k].flags & 2 != 0, tier)
        })
        .collect()
}

#[test]
fn the_list_sprites_are_drawn_like_the_game() {
    let Some(rom) = rom() else { return };
    let art = hadron_assets::load_garage_cus_obj(rom).expect("sprites de la liste");
    let texts = hadron_assets::load_garage_list_texts(rom).expect("textes de la liste");
    let font = hadron_formats::read_font(
        &hadron_assets::plain_file(rom, hadron_assets::END_FONT).expect("police"),
    )
    .expect("police");
    let info = hadron_assets::load_info_obj(rom).expect("sprites du panneau");
    let (mut judged, mut bad, mut bad_text, mut bad_panel) = (0, 0, 0, 0);
    for film in FILMS {
        let dir = repo_root().join("traces/menus/garage").join(film);
        let Ok(text) = std::fs::read_to_string(dir.join("garage.log")) else {
            eprintln!("{} absent : test ignoré.", dir.display());
            return;
        };
        let (base, unlock, flags, sessions) = read_log(&text);
        let (parts, game) = film_parts(rom, &flags, unlock);
        // (fin d'image, dans la liste, OAM, mémoire des sprites du moteur B) de chaque tour.
        type Shot = (
            i64,
            bool,
            Oam,
            std::sync::Arc<Vec<u8>>,
            Oam,
            std::sync::Arc<Vec<u8>>,
        );
        let mut shots: Vec<Shot> = Vec::new();
        for tours in &sessions {
            let mut garage = Garage::from_map(-16, [0; 5]).with_parts(parts.clone(), tours[0].rand);
            let mut pad = Pad::default();
            let mut sprites = ListSprites::new();
            let mut oam = Oam::default();
            let mut layer = hadron_client::garage_scene::top_text_layer();
            let mut obj_b = vec![0u8; 0x20000];
            let mut shared = std::sync::Arc::new(obj_b.clone());
            let mut panel = hadron_client::garage_list::GaragePanel::new();
            let mut oam_a = Oam::default();
            let mut obj_a = vec![0u8; 0x20000];
            let mut shared_a = std::sync::Arc::new(obj_a.clone());
            for (k, t) in tours.iter().enumerate() {
                let before = if k == 0 {
                    t.frames
                } else {
                    tours[k - 1].frames
                };
                pad.read(t.held, before as u16);
                let p = &t.touch;
                let touch = Touch {
                    was_down: p[2] == 1,
                    down: p[6] == 1,
                    x: p[4] as i32,
                    y: p[5] as i32,
                };
                let was = garage.in_list;
                let out = garage.tour(&mut pad, touch, t.frames);
                if !was && garage.in_list || !garage.in_list {
                    sprites = ListSprites::new();
                }
                if garage.in_list {
                    // Le panneau : ouvert avec la liste, la pièce montrée à chaque ligne.
                    let opened = !was;
                    let rows_changed = out.list.contains(&hadron_sim::garage::ListEvent::Row);
                    if opened {
                        panel = hadron_client::garage_list::GaragePanel::new();
                        panel.open(garage.list.slot);
                    }
                    if opened || rows_changed {
                        let slot = garage.list.slot;
                        let catalog = &garage.parts.catalogs[slot];
                        panel.show(&garage.list, catalog, &texts, &mut obj_a, &font);
                    }
                    panel.frame(
                        !(opened || rows_changed),
                        &info,
                        &mut oam_a,
                        &mut obj_a,
                        &font,
                    );
                    shared_a = std::sync::Arc::new(obj_a.clone());
                    sprites.update(&art, t.frames);
                    let rows = tab_rows(&garage, &game);
                    sprites.apply(&art, &out.list, &garage.list, &rows);
                    if out.list.iter().any(|e| {
                        matches!(
                            e,
                            hadron_sim::garage::ListEvent::Show
                                | hadron_sim::garage::ListEvent::Tab(_)
                        )
                    }) {
                        let catalog = &garage.parts.catalogs[garage.list.slot];
                        hadron_client::garage_list::write_list_texts(
                            &mut layer,
                            &mut obj_b,
                            &font,
                            &texts,
                            &garage.list,
                            catalog,
                        );
                        shared = std::sync::Arc::new(obj_b.clone());
                    }
                    oam.begin(CUS_OAM.0, CUS_OAM.1);
                    sprites.draw(&art, &mut oam, t.frames);
                    oam.finish();
                    layer.build_oam(&mut oam);
                }
                // Le dessin du tour arrive à l'écran à sa fin d'image (`R`), qui précède parfois
                // d'une image le tour suivant (après un tour long) [CONFIRMÉ EXP-067 G2 d].
                let end = t.flushed.unwrap_or(t.image + i64::from(t.frames));
                shots.push((
                    end,
                    garage.in_list,
                    oam.clone(),
                    shared.clone(),
                    oam_a.clone(),
                    shared_a.clone(),
                ));
            }
        }
        for entry in std::fs::read_dir(&dir).unwrap().flatten() {
            let name = entry.file_name().into_string().unwrap();
            let Some(n) = name
                .strip_prefix("garage_")
                .and_then(|v| v.parse::<i64>().ok())
            else {
                continue;
            };
            let frame = n - base;
            let Some((_, in_list, ours, ours_obj, ours_a, ours_obj_a)) =
                shots.iter().rfind(|s| s.0 < frame)
            else {
                continue;
            };
            if !in_list {
                continue;
            }
            judged += 1;
            let raw = std::fs::read(entry.path().join("oam.bin")).expect("oam");
            let game = game_oam(&raw, true);
            let diff: Vec<_> = (CUS_OAM.0..CUS_OAM.0 + CUS_OAM.1)
                .filter(|&i| {
                    let (a, b) = (&ours.entries[i], &game[i]);
                    !((hidden(a) && hidden(b)) || a[..3] == b[..3])
                })
                .map(|i| (i, ours.entries[i], game[i]))
                .collect();
            if !diff.is_empty() {
                bad += 1;
                eprintln!("{film} {frame} : {:x?}", &diff[..diff.len().min(4)]);
            }
            // Les textes : les cases 0x30 à 0x7F et les tuiles qu'elles lisent.
            let obj = std::fs::read(entry.path().join("obj_b.bin")).expect("obj_b");
            let text_oam: Vec<_> = (0x30..0x80)
                .filter(|&i| {
                    let (a, b) = (&ours.entries[i], &game[i]);
                    !((hidden(a) && hidden(b)) || a[..3] == b[..3])
                })
                .map(|i| (i, ours.entries[i], game[i]))
                .collect();
            let tiles: Vec<_> = read_bytes(&game, 0x30..0x80)
                .into_iter()
                .filter(|r| obj[r.clone()] != ours_obj[r.clone()])
                .collect();
            // Le panneau (moteur A) : toute l'OAM et les tuiles du texte qu'elle lit.
            let obj_game_a = std::fs::read(entry.path().join("obj_a.bin")).expect("obj_a");
            let game_a = game_oam(&raw, false);
            let panel_oam: Vec<_> = (0..0x80)
                .filter(|&i| {
                    let (a, b) = (&ours_a.entries[i], &game_a[i]);
                    !((hidden(a) && hidden(b)) || a[..3] == b[..3])
                })
                .map(|i| (i, ours_a.entries[i], game_a[i]))
                .collect();
            let panel_tiles: Vec<_> = read_bytes(&game_a, 0x20..0x80)
                .into_iter()
                .filter(|r| obj_game_a[r.clone()] != ours_obj_a[r.clone()])
                .collect();
            if !panel_oam.is_empty() || !panel_tiles.is_empty() {
                bad_panel += 1;
                eprintln!(
                    "{film} {frame} panneau : {:x?} ; tuiles {:x?}",
                    &panel_oam[..panel_oam.len().min(3)],
                    &panel_tiles[..panel_tiles.len().min(2)]
                );
            }
            if !text_oam.is_empty() || !tiles.is_empty() {
                bad_text += 1;
                eprintln!(
                    "{film} {frame} textes : {:x?} ; tuiles {:x?}",
                    &text_oam[..text_oam.len().min(3)],
                    &tiles[..tiles.len().min(3)]
                );
            }
        }
    }
    eprintln!(
        "{judged} états de la liste : sprites identiques sur {}",
        judged - bad
    );
    assert!(judged > 40, "assez d'états jugés");
    eprintln!(
        "{judged} états de la liste : textes identiques sur {}",
        judged - bad_text
    );
    assert_eq!(bad_text, 0, "textes de la liste différents du jeu");
    eprintln!(
        "{judged} états de la liste : panneau identique sur {}",
        judged - bad_panel
    );
    assert_eq!(bad_panel, 0, "panneau différent du jeu");
    assert_eq!(bad, 0, "sprites de la liste différents du jeu");
}
