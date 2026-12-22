//! Les sprites et les textes de la liste des tiroirs (*Load / Save Garage Data*) contre le jeu
//! (EXP-067, Garage, G4 partie d) : aux états relevés pendant une liste de genre 6 ou 7, l'OAM
//! du moteur B (l'objet `GarageCusObj`, puis le texte), les deux films rejoués tour par tour
//! par la simulation, les tiroirs pris dans les lignes `O` du carnet.
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use hadron_client::garage_list::ListSprites;
use hadron_client::hud2d::Oam;
use hadron_sim::adventure::Pad;
use hadron_sim::garage::{Garage, ListEvent, Parts, Touch};

use crate::battle_data_top::{hidden, read_bytes};
use crate::files::{repo_root, rom};
use crate::garage_cus_oam::{CUS_OAM, Logged, film_parts, read_log};
use crate::items_replay::game_oam;

pub const FILMS: [&str; 2] = ["data", "data_locked"];

/// Les tiroirs du carnet `text` : les fiches 1 à 8 et les noms des lignes `O` de son premier
/// tour (la mémoire du jeu, pièces non possédées écrites comprises).
pub fn film_drawers(rom: &hadron_rom::Rom, text: &str, parts: &mut Parts) {
    let mut seen = [false; 10];
    for line in text.lines().filter(|l| l.starts_with("O;")) {
        let f: Vec<&str> = line.split(';').collect();
        let n: usize = f[2].parse().unwrap();
        if seen[n] {
            continue;
        }
        seen[n] = true;
        let bytes: Vec<u8> = (0..f[3].len())
            .step_by(2)
            .map(|k| u8::from_str_radix(&f[3][k..k + 2], 16).unwrap())
            .collect();
        let text_at = |b: &[u8]| -> Vec<u8> { b.iter().copied().take_while(|&c| c != 0).collect() };
        match n {
            1..=8 => {
                for k in 0..5 {
                    let name: String = text_at(&bytes[4 + 8 * k..12 + 8 * k])
                        .iter()
                        .map(|&c| c as char)
                        .collect();
                    parts.drawers[n - 1][k] =
                        hadron_assets::part_index(rom, hadron_formats::PartFamily::ALL[k], &name)
                            .unwrap();
                }
            }
            9 => {
                for k in 0..8 {
                    parts.drawer_names[k] = text_at(&bytes[25 * k..25 * k + 25]);
                }
            }
            _ => {}
        }
    }
}

/// Le Garage d'un film de G4 et ses séances.
pub fn film_start(rom: &hadron_rom::Rom, text: &str) -> (i64, Parts, Vec<Vec<Logged>>) {
    let (base, unlock, flags, sessions) = read_log(text);
    let (mut parts, _) = film_parts(rom, &flags, unlock);
    film_drawers(rom, text, &mut parts);
    (base, parts, sessions)
}

/// Le pad et le stylet d'un tour relevé.
pub fn input(pad: &mut Pad, tours: &[Logged], k: usize) -> Touch {
    let t = &tours[k];
    let before = if k == 0 {
        t.frames
    } else {
        tours[k - 1].frames
    };
    pad.read(t.held, before as u16);
    let p = &t.touch;
    Touch {
        was_down: p[2] == 1,
        down: p[6] == 1,
        x: p[4] as i32,
        y: p[5] as i32,
    }
}

#[test]
fn the_drawer_list_sprites_and_texts_are_drawn_like_the_game() {
    let Some(rom) = rom() else { return };
    let art = hadron_assets::load_garage_cus_obj(rom).expect("sprites de la liste");
    let font = hadron_formats::read_font(
        &hadron_assets::plain_file(rom, hadron_assets::END_FONT).expect("police"),
    )
    .expect("police");
    let system = hadron_formats::read_messages(
        &hadron_assets::plain_file(rom, "msg/msg_system.cbmg").expect("messages"),
    )
    .expect("messages");
    // « Load this garage? … » (`GarageLoadConfirmMsgShow`, `MessageBoxWrite(…, 6)`).
    let question = system[0x9D].text.clone();
    let (mut judged, mut bad, mut bad_text) = (0, 0, 0);
    for film in FILMS {
        let dir = repo_root().join("traces/menus/garage").join(film);
        let Ok(text) = std::fs::read_to_string(dir.join("garage.log")) else {
            eprintln!("{} absent : test ignoré.", dir.display());
            return;
        };
        let (base, parts, sessions) = film_start(rom, &text);
        // (fin d'image, liste des tiroirs montrée, OAM, mémoire des sprites du moteur B).
        let mut shots: Vec<(i64, bool, Oam, std::sync::Arc<Vec<u8>>)> = Vec::new();
        for tours in &sessions {
            let mut garage = Garage::from_map(-16, [0; 5]).with_parts(parts.clone(), tours[0].rand);
            let mut pad = Pad::default();
            let mut sprites = ListSprites::new();
            let mut oam = Oam::default();
            let mut layer = hadron_client::garage_scene::top_text_layer();
            let mut obj_b = vec![0u8; 0x20000];
            let mut shared = std::sync::Arc::new(obj_b.clone());
            for k in 0..tours.len() {
                let touch = input(&mut pad, tours, k);
                let was = garage.in_list;
                let out = garage.tour(&mut pad, touch, tours[k].frames);
                if !was && garage.in_list || !garage.in_list {
                    sprites = ListSprites::new();
                }
                // Le système de texte refait à chaque ouverture de la liste (sa priorité aussi).
                if !was && garage.in_list {
                    layer = hadron_client::garage_scene::top_text_layer();
                }
                let listed = garage.in_list && garage.rename.is_none() && garage.list.slot >= 6;
                if listed {
                    sprites.update(&art, tours[k].frames);
                    sprites.apply(&art, &out.list, &garage.list, &[]);
                    if out
                        .list
                        .iter()
                        .any(|e| matches!(e, ListEvent::Show | ListEvent::Tab(_)))
                    {
                        hadron_client::garage_list::write_drawer_texts(
                            &mut layer,
                            &mut obj_b,
                            &font,
                            &garage.list,
                            &garage.parts.drawer_names,
                        );
                        shared = std::sync::Arc::new(obj_b.clone());
                    }
                    for e in &out.list {
                        match e {
                            ListEvent::Question => {
                                hadron_client::garage_list::write_message_box(
                                    &mut layer, &mut obj_b, &font, &question, 6,
                                );
                                shared = std::sync::Arc::new(obj_b.clone());
                            }
                            ListEvent::QuestionClosed => {
                                hadron_client::garage_list::clear_list_texts(
                                    &mut layer, &mut obj_b,
                                );
                                shared = std::sync::Arc::new(obj_b.clone());
                            }
                            _ => {}
                        }
                    }
                    oam.begin(CUS_OAM.0, CUS_OAM.1);
                    sprites.draw(&art, &mut oam, tours[k].frames);
                    oam.finish();
                    layer.build_oam(&mut oam);
                }
                let t = &tours[k];
                let end = t.flushed.unwrap_or(t.image + i64::from(t.frames));
                shots.push((end, listed, oam.clone(), shared.clone()));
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
            let Some((_, listed, ours, ours_obj)) = shots.iter().rfind(|s| s.0 < frame) else {
                continue;
            };
            if !listed {
                continue;
            }
            judged += 1;
            let raw = std::fs::read(entry.path().join("oam.bin")).expect("oam");
            let game = game_oam(&raw, true);
            let differ = |range: std::ops::Range<usize>| -> Vec<_> {
                range
                    .filter(|&i| {
                        let (a, b) = (&ours.entries[i], &game[i]);
                        !((hidden(a) && hidden(b)) || a[..3] == b[..3])
                    })
                    .map(|i| (i, ours.entries[i], game[i]))
                    .collect()
            };
            let diff = differ(CUS_OAM.0..CUS_OAM.0 + CUS_OAM.1);
            if !diff.is_empty() {
                bad += 1;
                eprintln!("{film} {frame} : {:x?}", &diff[..diff.len().min(4)]);
            }
            let obj = std::fs::read(entry.path().join("obj_b.bin")).expect("obj_b");
            let text_oam = differ(0x30..0x80);
            let tiles: Vec<_> = read_bytes(&game, 0x30..0x80)
                .into_iter()
                .filter(|r| obj[r.clone()] != ours_obj[r.clone()])
                .collect();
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
        "{judged} états de la liste des tiroirs : sprites identiques sur {}",
        judged - bad
    );
    eprintln!(
        "{judged} états de la liste des tiroirs : textes identiques sur {}",
        judged - bad_text
    );
    assert!(judged >= 4, "assez d'états jugés");
    assert_eq!(
        bad_text, 0,
        "textes de la liste des tiroirs différents du jeu"
    );
    assert_eq!(bad, 0, "sprites de la liste des tiroirs différents du jeu");
}

/// L'écran du haut d'une liste de tiroirs (moteur A) contre le jeu : l'OAM (la boîte, puis les
/// icônes en ligne et le texte de l'aperçu) et les tuiles que lit le texte, aux états relevés
/// pendant une liste de genre 6 ou 7.
#[test]
fn the_drawer_list_top_screen_is_drawn_like_the_game() {
    use hadron_client::garage_list::DrawerTop;
    let Some(rom) = rom() else { return };
    let boxed = hadron_assets::load_garage_box(rom).expect("boîte");
    let texts = hadron_assets::load_garage_list_texts(rom).expect("textes de la liste");
    let font = hadron_formats::read_font(
        &hadron_assets::plain_file(rom, hadron_assets::END_FONT).expect("police"),
    )
    .expect("police");
    let save = hadron_formats::read_save(
        &std::fs::read(repo_root().join("traces/save/sram.bin")).expect("puce relevée"),
    )
    .expect("sauvegarde");
    let saved = hadron_assets::read_saved_game(rom, &save).expect("partie");
    // Le diorama de tous les tiroirs de ces films.
    let garage_texts =
        hadron_assets::load_garage_texts(rom, &saved.loadout, "DIO00_2").expect("textes");
    let (mut judged, mut bad) = (0, 0);
    for film in FILMS {
        let dir = repo_root().join("traces/menus/garage").join(film);
        let Ok(text) = std::fs::read_to_string(dir.join("garage.log")) else {
            eprintln!("{} absent : test ignoré.", dir.display());
            return;
        };
        let (base, parts, sessions) = film_start(rom, &text);
        let mut shots: Vec<(i64, bool, Oam, std::sync::Arc<Vec<u8>>)> = Vec::new();
        for tours in &sessions {
            let mut garage = Garage::from_map(-16, [0; 5]).with_parts(parts.clone(), tours[0].rand);
            let mut pad = Pad::default();
            let mut top = DrawerTop::new();
            let mut oam = Oam::default();
            let mut obj_a = vec![0u8; 0x20000];
            let mut shared = std::sync::Arc::new(obj_a.clone());
            for k in 0..tours.len() {
                let touch = input(&mut pad, tours, k);
                let out = garage.tour(&mut pad, touch, tours[k].frames);
                let listed = garage.in_list && garage.rename.is_none() && garage.list.slot >= 6;
                if listed {
                    if out
                        .list
                        .iter()
                        .any(|e| matches!(e, ListEvent::Show | ListEvent::Row))
                    {
                        let lines: [(String, u8); 6] = std::array::from_fn(|n| {
                            if n == 5 {
                                return (garage_texts.diorama.clone(), 8);
                            }
                            let line = garage.parts.equipped[n];
                            let flags = garage.parts.catalogs[n].lines[line].flags;
                            let ink = if flags & 4 != 0 { 8 } else { 5 };
                            (texts.names[n][line].clone(), ink)
                        });
                        let title = &garage_texts.data[usize::from(garage.list.slot == 7)];
                        top.write(&mut obj_a, &font, &texts.icons, title, &lines);
                        shared = std::sync::Arc::new(obj_a.clone());
                    }
                    oam.begin(0, 0x20);
                    DrawerTop::draw_sprites(&boxed, garage.list.slot as u8, &mut oam);
                    oam.finish();
                    top.text.build_oam(&mut oam);
                }
                let t = &tours[k];
                let end = t.flushed.unwrap_or(t.image + i64::from(t.frames));
                shots.push((end, listed, oam.clone(), shared.clone()));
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
            let Some((_, listed, ours, ours_obj)) = shots.iter().rfind(|s| s.0 < frame) else {
                continue;
            };
            if !listed {
                continue;
            }
            judged += 1;
            let raw = std::fs::read(entry.path().join("oam.bin")).expect("oam");
            let game = game_oam(&raw, false);
            let diff: Vec<_> = (0..0x80)
                .filter(|&i| {
                    let (a, b) = (&ours.entries[i], &game[i]);
                    !((hidden(a) && hidden(b)) || a[..3] == b[..3])
                })
                .map(|i| (i, ours.entries[i], game[i]))
                .collect();
            let obj = std::fs::read(entry.path().join("obj_a.bin")).expect("obj_a");
            let tiles: Vec<_> = read_bytes(&game, 0x20..0x80)
                .into_iter()
                .filter(|r| obj[r.clone()] != ours_obj[r.clone()])
                .collect();
            if !diff.is_empty() || !tiles.is_empty() {
                bad += 1;
                eprintln!(
                    "{film} {frame} : {:x?} ; tuiles {:x?}",
                    &diff[..diff.len().min(4)],
                    &tiles[..tiles.len().min(2)]
                );
            }
        }
    }
    eprintln!(
        "{judged} états de la liste des tiroirs : haut identique sur {}",
        judged - bad
    );
    assert!(judged >= 4);
    assert_eq!(bad, 0, "haut de la liste des tiroirs différent du jeu");
}

/// L'écran de saisie du nom contre le jeu : aux états relevés pendant le clavier, l'OAM du
/// moteur B (le curseur, le trait, les onglets, les boutons ; la question ou le message ; puis
/// le texte) et les tuiles du texte.
#[test]
fn the_keyboard_is_drawn_like_the_game() {
    use hadron_client::garage_rename::{
        KeyboardSprites, write_keyboard_texts, write_name_question,
    };
    let Some(rom) = rom() else { return };
    let art = hadron_assets::load_garage_rename_obj(rom).expect("sprites du clavier");
    let font = hadron_formats::read_font(
        &hadron_assets::plain_file(rom, hadron_assets::END_FONT).expect("police"),
    )
    .expect("police");
    let system = hadron_formats::read_messages(
        &hadron_assets::plain_file(rom, "msg/msg_system.cbmg").expect("messages"),
    )
    .expect("messages");
    let (label, question, message) = (
        system[0xCE].text.clone(),
        system[0xCF].text.clone(),
        system[0xD0].text.clone(),
    );
    let (mut judged, mut bad, mut bad_text) = (0, 0, 0);
    for film in FILMS {
        let dir = repo_root().join("traces/menus/garage").join(film);
        let Ok(text) = std::fs::read_to_string(dir.join("garage.log")) else {
            eprintln!("{} absent : test ignoré.", dir.display());
            return;
        };
        let (base, parts, sessions) = film_start(rom, &text);
        let mut shots: Vec<(i64, bool, Oam, std::sync::Arc<Vec<u8>>)> = Vec::new();
        for tours in &sessions {
            let mut garage = Garage::from_map(-16, [0; 5]).with_parts(parts.clone(), tours[0].rand);
            let mut pad = Pad::default();
            let mut sprites = KeyboardSprites::new();
            let mut opened_once: Option<()> = None;
            let mut oam = Oam::default();
            let mut obj_b = vec![0u8; 0x20000];
            for k in 0..tours.len() {
                let touch = input(&mut pad, tours, k);
                garage.tour(&mut pad, touch, tours[k].frames);
                let open = garage.rename.is_some();
                if let Some(r) = &garage.rename {
                    if opened_once.is_none() {
                        sprites = KeyboardSprites::new();
                        opened_once = Some(());
                    }
                    sprites.apply(&art, r, true);
                    sprites.update(&art, tours[k].frames);
                    sprites.apply(&art, r, false);
                    let mut layer = hadron_client::garage_scene::top_text_layer();
                    match r.zone {
                        hadron_sim::rename::zone::QUESTION => write_name_question(
                            &mut layer,
                            &mut obj_b,
                            &font,
                            &r.validated,
                            &question,
                        ),
                        hadron_sim::rename::zone::MESSAGE => {
                            hadron_client::garage_list::write_message_box(
                                &mut layer, &mut obj_b, &font, &message, 3,
                            )
                        }
                        _ => write_keyboard_texts(&mut layer, &mut obj_b, &font, &label, r),
                    }
                    oam.begin(0, 0x30);
                    sprites.draw(&art, r, &mut oam, tours[k].frames);
                    oam.finish();
                    layer.build_oam(&mut oam);
                } else {
                    opened_once = None;
                }
                let t = &tours[k];
                let end = t.flushed.unwrap_or(t.image + i64::from(t.frames));
                shots.push((end, open, oam.clone(), std::sync::Arc::new(obj_b.clone())));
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
            let Some((_, open, ours, ours_obj)) = shots.iter().rfind(|s| s.0 < frame) else {
                continue;
            };
            if !open {
                continue;
            }
            judged += 1;
            let raw = std::fs::read(entry.path().join("oam.bin")).expect("oam");
            let game = game_oam(&raw, true);
            let differ = |range: std::ops::Range<usize>| -> Vec<_> {
                range
                    .filter(|&i| {
                        let (a, b) = (&ours.entries[i], &game[i]);
                        !((hidden(a) && hidden(b)) || a[..3] == b[..3])
                    })
                    .map(|i| (i, ours.entries[i], game[i]))
                    .collect()
            };
            let diff = differ(0..0x30);
            if !diff.is_empty() {
                bad += 1;
                eprintln!("{film} {frame} : {:x?}", &diff[..diff.len().min(4)]);
            }
            let obj = std::fs::read(entry.path().join("obj_b.bin")).expect("obj_b");
            let text_oam = differ(0x30..0x80);
            let tiles: Vec<_> = read_bytes(&game, 0x30..0x80)
                .into_iter()
                .filter(|r| obj[r.clone()] != ours_obj[r.clone()])
                .collect();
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
        "{judged} états du clavier : sprites identiques sur {}",
        judged - bad
    );
    eprintln!(
        "{judged} états du clavier : textes identiques sur {}",
        judged - bad_text
    );
    assert!(judged >= 8);
    assert_eq!(bad_text, 0, "textes du clavier différents du jeu");
    assert_eq!(bad, 0, "sprites du clavier différents du jeu");
}
