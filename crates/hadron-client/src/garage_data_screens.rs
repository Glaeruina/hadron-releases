//! Les deux écrans de *Load / Save Garage Data* (EXP-067, Garage, G4 partie d6) : la liste des
//! tiroirs en bas (la mémoire de la liste de *Customize*), la boîte et l'aperçu en haut ; la
//! question de *Load* ; le clavier en bas pendant *Save*. Les effets de fond (`BgEffects` de la
//! simulation) montrent, cachent et zooment BG2 et BG3, font défiler BG1.
//!
//! Fiche : `docs/re/systems/garage-data.md` `[CRA][code lu ; CONFIRMÉ EXP-067 G4 d]`.

use hadron_raster::engine2d::{Affine, Unit};
use hadron_sim::bg_effect::BgEffects;
use hadron_sim::garage::{Garage, ListEvent};

use crate::garage_list::{
    DrawerTop, ListArt, ListSprites, clear_list_texts, write_drawer_texts, write_message_box,
};
use crate::garage_rename::{KeyboardSprites, write_keyboard_texts, write_name_question};
use crate::garage_scene::{EngineMemory, GarageScreens, top_text_layer};
use crate::hud2d::Oam;
use crate::text_layer::TextLayer;

const IDENTITY: Affine = Affine {
    pa: 0x100,
    pb: 0,
    pc: 0,
    pd: 0x100,
    x: 0,
    y: 0,
};

/// Les registres du bas, relevés (EXP-067 G4 d) : la liste (BG0, BG2), le clavier (BG0, BG1,
/// BG2) ; BG2 et BG3 suivent ensuite leurs zooms.
pub mod registers {
    pub const LIST_DISPCNT: u32 = 0xC021_1515;
    pub const KEYBOARD_DISPCNT: u32 = 0xC021_1715;
    pub const KEYBOARD_BGCNT: [u16; 4] = [0x1883, 0x1991, 0x5A12, 0x5B10];
    pub const KEYBOARD_BLD: (u16, u16) = (0x314E, 0x0808);
}

/// Les matrices de BG2 et BG3 et les couches montrées que les zooms `effects` laissent, sur
/// `dispcnt` (les listes du Garage : *Customize*, les dioramas, les tiroirs).
pub fn moving(effects: &BgEffects, dispcnt: u32) -> (u32, [Affine; 2]) {
    let mut dispcnt = dispcnt;
    let mut affine = [IDENTITY; 2];
    for (k, plane) in [2usize, 3].into_iter().enumerate() {
        let bit = 0x100 << plane;
        if let Some(shown) = effects.shown[plane] {
            dispcnt = if shown { dispcnt | bit } else { dispcnt & !bit };
        }
        if let Some((counter, length)) = effects.zoom[plane] {
            affine[k] = crate::ending::frame_opening(counter, length);
        }
    }
    (dispcnt, affine)
}

/// Les écrans d'une liste de tiroirs.
#[derive(Clone)]
pub struct DataScreens {
    pub top: EngineMemory,
    pub bottom: EngineMemory,
    sprites: ListSprites,
    drawer_top: DrawerTop,
    keyboard: Option<KeyboardSprites>,
    effects: BgEffects,
    /// Les fonds posés jusqu'ici par la tâche du décor (`MenuModel::backs`).
    backs: u32,
}

impl DataScreens {
    /// L'ouverture (`GaragePartListOpenKind`, genres 6 et 7) : la mémoire du menu reprise, la
    /// liste posée en bas (2 onglets en palette 0), la boîte en haut.
    pub fn open(art: &ListArt, menu: &GarageScreens, garage: &Garage) -> Self {
        let (mut top, mut bottom) = (menu.bottom.clone(), menu.top.clone());
        top.oam = Oam::default();
        bottom.oam = Oam::default();
        Self::place_list(art, garage, &mut bottom);
        art.boxed.place(
            &mut top.bg,
            &mut top.palette,
            &mut top.obj,
            &mut top.obj_ext,
        );
        Self {
            top,
            bottom,
            sprites: ListSprites::new(),
            drawer_top: DrawerTop::new(),
            keyboard: None,
            effects: garage.effects,
            backs: garage.view.model.backs,
        }
    }

    /// L'écran de la liste posé (`GarageCusScreenCreate`, ses sprites).
    fn place_list(art: &ListArt, garage: &Garage, bottom: &mut EngineMemory) {
        art.cus.place(&mut bottom.bg, &mut bottom.bg_ext);
        art.cus.tab_bar(2, garage.list.tab, &[0, 0], &mut bottom.bg);
        art.obj.place(
            &mut bottom.obj,
            &mut bottom.palette[0x200..0x400],
            &mut bottom.obj_ext,
        );
    }

    /// L'aperçu du haut (`GarageTopDrawLoadPreview`, `…SavePreview`) : l'équipement de la scène.
    fn write_preview(&mut self, art: &ListArt, dioramas: &[String], garage: &Garage) {
        let lines: [(String, u8); 6] = std::array::from_fn(|n| {
            if n == 5 {
                let line = garage.parts.diorama;
                let flags = garage.parts.dioramas.lines.get(line).map_or(0, |l| l.flags);
                let name = dioramas.get(line).cloned().unwrap_or_default();
                return (name, if flags & 4 != 0 { 8 } else { 5 });
            }
            let line = garage.parts.equipped[n];
            let flags = garage.parts.catalogs[n].lines[line].flags;
            (
                art.texts.names[n][line].clone(),
                if flags & 4 != 0 { 8 } else { 5 },
            )
        });
        let title = &art.data_texts[4 + usize::from(garage.list.slot == 7)];
        self.drawer_top.write(
            &mut self.top.obj,
            &art.font,
            &art.texts.icons,
            title,
            &lines,
        );
    }

    /// Un tour (après `Garage::tour`) : `text` le calque du texte du moteur B.
    pub fn after_tour(
        &mut self,
        art: &ListArt,
        dio: &crate::garage_dio_screens::DioArt,
        garage: &Garage,
        events: &[ListEvent],
        text: &mut TextLayer,
        frames: i32,
    ) {
        self.effects = garage.effects;
        // Le fond du diorama du tiroir montré, posé par sa tâche (`PartViewJobDioramaBg`).
        if self.backs != garage.view.model.backs {
            self.backs = garage.view.model.backs;
            if let Some(Some(back)) = dio.backs.get(garage.parts.diorama) {
                back.place_back(&mut self.top.bg, &mut self.top.palette[..0x200]);
            }
        }
        if let Some(r) = &garage.rename {
            if self.keyboard.is_none() {
                // `GarageRenameOpen` : les fonds du bas vidés puis le clavier, ses sprites ; le
                // texte refait ; en haut, l'aperçu du Robo porté.
                art.rename
                    .place(r.tab, &mut self.bottom.bg, &mut self.bottom.bg_ext);
                art.rename_obj
                    .place(&mut self.bottom.obj, &mut self.bottom.obj_ext);
                self.write_preview(art, &dio.names, garage);
            }
            let opening = self.keyboard.is_none();
            let keys = self.keyboard.get_or_insert_with(KeyboardSprites::new);
            keys.apply(&art.rename_obj, r, true);
            keys.update(&art.rename_obj, frames);
            keys.apply(&art.rename_obj, r, false);
            let map: Vec<u8> = art
                .rename
                .tab_bar(r.tab)
                .iter()
                .flat_map(|e| e.to_le_bytes())
                .collect();
            self.bottom.bg[0xD000..0xD000 + map.len()].copy_from_slice(&map);
            if opening {
                *text = top_text_layer();
            }
            for e in &r.events {
                let hadron_sim::rename::RenameEvent::Text(kind) = *e else {
                    continue;
                };
                match kind {
                    0 => clear_list_texts(text, &mut self.bottom.obj),
                    1 => write_keyboard_texts(
                        text,
                        &mut self.bottom.obj,
                        &art.font,
                        &art.data_texts[1],
                        r,
                    ),
                    2 => write_name_question(
                        text,
                        &mut self.bottom.obj,
                        &art.font,
                        &r.validated,
                        &art.data_texts[2],
                    ),
                    _ => write_message_box(
                        text,
                        &mut self.bottom.obj,
                        &art.font,
                        &art.data_texts[3],
                        3,
                    ),
                }
            }
            self.bottom.oam.begin(0, 0x30);
            keys.draw(&art.rename_obj, r, &mut self.bottom.oam, frames);
            self.bottom.oam.finish();
            text.build_oam(&mut self.bottom.oam);
            self.top_oam(art, garage);
            return;
        }
        if self.keyboard.take().is_some() {
            // `GarageRenameCloseBack` : l'écran de la liste recréé sur la mémoire du clavier.
            Self::place_list(art, garage, &mut self.bottom);
            *text = top_text_layer();
            self.sprites = ListSprites::new();
        }
        self.sprites.update(&art.obj, frames);
        self.sprites.apply(&art.obj, events, &garage.list, &[]);
        if events
            .iter()
            .any(|e| matches!(e, ListEvent::Show | ListEvent::Row))
        {
            self.write_preview(art, &dio.names, garage);
        }
        let tab = events.iter().any(|e| matches!(e, ListEvent::Tab(_)));
        if tab {
            art.cus
                .tab_bar(2, garage.list.tab, &[0, 0], &mut self.bottom.bg);
        }
        if tab || events.contains(&ListEvent::Show) {
            write_drawer_texts(
                text,
                &mut self.bottom.obj,
                &art.font,
                &garage.list,
                &garage.parts.drawer_names,
            );
        }
        for e in events {
            match e {
                ListEvent::Question => {
                    write_message_box(text, &mut self.bottom.obj, &art.font, &art.data_texts[0], 6)
                }
                // La liste se range pour la question : ses textes partent avec elle.
                ListEvent::Hide | ListEvent::QuestionClosed => {
                    clear_list_texts(text, &mut self.bottom.obj)
                }
                _ => {}
            }
        }
        self.bottom.oam.begin(0, 0x30);
        self.sprites.draw(&art.obj, &mut self.bottom.oam, frames);
        self.bottom.oam.finish();
        text.build_oam(&mut self.bottom.oam);
        self.top_oam(art, garage);
    }

    /// L'OAM du haut : la boîte, puis le texte de l'aperçu.
    fn top_oam(&mut self, art: &ListArt, garage: &Garage) {
        self.top.oam.begin(0, 0x20);
        DrawerTop::draw_sprites(&art.boxed, garage.list.slot as u8, &mut self.top.oam);
        self.top.oam.finish();
        self.drawer_top.text.build_oam(&mut self.top.oam);
    }

    /// Les matrices de BG2 et BG3 et les couches montrées par les zooms, sur `dispcnt`.
    fn moving(&self, dispcnt: u32) -> (u32, [Affine; 2]) {
        moving(&self.effects, dispcnt)
    }

    /// L'écran du haut (moteur A), la 3D sur BG0.
    pub fn top_image(
        &self,
        brightness: i32,
        scene3d: &crate::hd::Painted,
    ) -> (Vec<u8>, crate::hd::Recipe) {
        use crate::garage_list::list_registers::*;
        use crate::garage_scene::registers::BOTTOM_BGCNT;
        self.top.image_shot(
            Unit::A,
            (TOP_DISPCNT, BOTTOM_BGCNT, BLD),
            brightness,
            Some(scene3d),
        )
    }

    /// L'écran du bas (moteur B) : la liste ou le clavier, avec les effets de fond.
    pub fn bottom_image(&self, brightness: i32) -> Vec<u8> {
        use crate::garage_list::list_registers::BLD;
        use crate::garage_scene::registers::TOP_BGCNT;
        let (dispcnt, bgcnt, bld) = if self.keyboard.is_some() {
            (
                registers::KEYBOARD_DISPCNT,
                registers::KEYBOARD_BGCNT,
                registers::KEYBOARD_BLD,
            )
        } else {
            (registers::LIST_DISPCNT, TOP_BGCNT, BLD)
        };
        let (dispcnt, affine) = self.moving(dispcnt);
        let mut vofs = [0u16; 4];
        if self.keyboard.is_some()
            && let Some(y) = self.effects.scrolled[1]
        {
            vofs[1] = y as u16;
        }
        self.bottom.image_moving(
            Unit::B,
            (dispcnt, bgcnt, bld),
            (vofs, affine),
            brightness,
            None,
        )
    }
}
