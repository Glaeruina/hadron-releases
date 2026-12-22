//! *Polish Robo* : les deux écrans de l'établi (EXP-067, Garage, G5 parties d3 et d5).
//!
//! Image : on garde les deux tableaux du Garage (leurs restes compris : les cases de texte
//! n'effacent que leur rectangle) et on y colle les images de l'établi ; à chaque tour, on suit
//! ce qui change : le mode (les cartes de BG2), la fenêtre où l'on frotte, l'image de la brosse,
//! la boîte du message qui s'ouvre en grandissant.
//!
//! En vrai `[CRA][relevé EXP-067 G5 d1 à d3]` : le bas (moteur A, la 3D sur BG0) a `DISPCNT`
//! `0x80213719` (BG2 et la fenêtre 0 en plus du menu), la fenêtre 0 rangée par `SetWin0A`
//! (`WIN0H`, `WIN0V` : gauche, droite, haut, bas), `WININ` `0x3B` (BG2 caché dedans), `WINOUT`
//! `0x3F` ; la boîte du message est BG3, zoomée par l'effet de fond du plan 3 ; le haut
//! (moteur B) garde les registres du menu. En vue d'ensemble, la fin de la transition de la
//! fenêtre vers l'écran entier vide la carte de BG2 du bas (`0x02050608`).

use hadron_raster::engine2d::{Affine, Registers, Unit};
use hadron_sim::bg_effect::BgEffects;
use hadron_sim::garage::polish::Polish;

use crate::garage_polish::{PolishArt, PolishTexts, Sparkles};
use crate::garage_scene::EngineMemory;

/// `DISPCNT` du bas pendant le polissage.
const BOTTOM_DISPCNT: u32 = 0x8021_3719;
/// Dedans la fenêtre 0 : BG0, BG1, BG3, les sprites et les effets ; dehors : tout.
const WININ: u16 = 0x3B;
const WINOUT: u16 = 0x3F;
/// La carte de BG2 du bas (`0xF800`, 2 Kio).
const A_BG2_MAP: std::ops::Range<usize> = 0xF800..0x10000;

const IDENTITY: Affine = Affine {
    pa: 0x100,
    pb: 0,
    pc: 0,
    pd: 0x100,
    x: 0,
    y: 0,
};

/// Les deux écrans de l'établi.
#[derive(Clone)]
pub struct PolishScreens {
    pub top: EngineMemory,
    pub bottom: EngineMemory,
    texts: PolishTexts,
    sparkles: Sparkles,
    /// Les cartes posées (gros plan), le chiffon et l'image de la brosse posés.
    zoom: bool,
    cloth: usize,
    frame: usize,
    /// Les drapeaux de la fenêtre au tour d'avant (la fin de sa transition `0x800`).
    window_flags: u32,
    win0: [i32; 4],
    effects: BgEffects,
}

impl PolishScreens {
    /// À l'ouverture : les mémoires des écrans d'avant (`top`, `bottom` : le menu, ou la liste
    /// d'où l'on vient), l'établi posé dessus (`BrushScreenOpen` : le socle `DIO_BRUSH`, les
    /// fonds et les sprites de l'établi, la silhouette).
    pub fn open(
        art: &PolishArt,
        top: &EngineMemory,
        bottom: &EngineMemory,
        polish: &Polish,
    ) -> Self {
        let (mut top, mut bottom) = (top.clone(), bottom.clone());
        art.bottom
            .place(&mut bottom.bg, &mut bottom.palette[..0x200]);
        let zoom = polish.view_mode == 2;
        art.bg.place(
            zoom,
            &mut bottom.bg,
            &mut bottom.palette[..0x200],
            &mut top.bg,
            &mut top.bg_ext,
        );
        {
            let (_, pal_a) = bottom.palette.split_at_mut(0x200);
            art.obj.place(
                polish.cloth,
                polish.brush.frame,
                &mut bottom.obj,
                &mut top.obj,
                &mut pal_a[..0x200],
                &mut bottom.obj_ext,
                &mut top.obj_ext,
            );
        }
        {
            let (_, pal_b) = top.palette.split_at_mut(0x200);
            art.dirt.place(&mut top.obj, &mut pal_b[..0x200]);
        }
        Self {
            top,
            bottom,
            texts: PolishTexts::default(),
            sparkles: Sparkles::default(),
            zoom,
            cloth: polish.cloth,
            frame: polish.brush.frame,
            window_flags: polish.window.flags,
            win0: polish.window.win0,
            effects: polish.effects,
        }
    }

    /// Après un tour : cartes du mode, carte de BG2 vidée, chiffon et image de la brosse,
    /// sprites et textes (`draw_oam`, `PolishTexts`), fenêtre et effets.
    pub fn after_tour(&mut self, art: &PolishArt, polish: &Polish, frames: i32) {
        let zoom = polish.view_mode == 2;
        if zoom != self.zoom {
            self.zoom = zoom;
            art.bg.place(
                zoom,
                &mut self.bottom.bg,
                &mut self.bottom.palette[..0x200],
                &mut self.top.bg,
                &mut self.top.bg_ext,
            );
        }
        let w = polish.window.flags;
        if self.window_flags & 0x800 != 0 && w & 0x800 == 0 {
            self.bottom.bg[A_BG2_MAP].fill(0);
        }
        self.window_flags = w;
        if polish.cloth != self.cloth {
            self.cloth = polish.cloth;
            self.frame = polish.brush.frame;
            let (_, pal_a) = self.bottom.palette.split_at_mut(0x200);
            art.obj.place(
                self.cloth,
                self.frame,
                &mut self.bottom.obj,
                &mut self.top.obj,
                &mut pal_a[..0x200],
                &mut self.bottom.obj_ext,
                &mut self.top.obj_ext,
            );
        } else if polish.brush.frame != self.frame {
            self.frame = polish.brush.frame;
            let bank = &art.obj.cloths[self.cloth].1.tiles;
            let at = hadron_assets::CLOTH_FRAME * self.frame;
            self.bottom.obj[0x10000..0x10000 + hadron_assets::CLOTH_FRAME]
                .copy_from_slice(&bank[at..at + hadron_assets::CLOTH_FRAME]);
        }
        crate::garage_polish::draw_oam(
            polish,
            art,
            &mut self.sparkles,
            frames,
            &mut self.top.oam,
            &mut self.bottom.oam,
        );
        self.texts
            .update(polish, art, &mut self.top.obj, &mut self.bottom.obj);
        self.texts
            .build_oam(&mut self.top.oam, &mut self.bottom.oam);
        self.win0 = polish.window.win0;
        self.effects = polish.effects;
    }

    /// Ce que l'établi laisse au moteur A en partant `[CRA][relevé EXP-067 G5 d6 : mémoire
    /// du menu revenu]` : le menu refait ses fonds et sa palette, sauf les tuiles de BG2
    /// (`0xC000`) et la carte de BG3 (`0xE000`) de l'établi, que certaines tuiles du menu
    /// montrent ensuite.
    pub fn leave(&self, art: &PolishArt, bottom: &mut EngineMemory) {
        for (at, len) in [
            (0xC000, art.bg.a_bg2_tiles.len()),
            (0xE000, art.bg.a_bg3_map.len()),
        ] {
            bottom.bg[at..at + len].copy_from_slice(&self.bottom.bg[at..at + len]);
        }
        bottom.palette[0x200..].copy_from_slice(&self.bottom.palette[0x200..]);
        bottom.obj_ext.copy_from_slice(&self.bottom.obj_ext);
        bottom.obj[0x10000..].copy_from_slice(&self.bottom.obj[0x10000..]);
    }

    /// L'écran du haut (moteur B) : les registres du menu.
    pub fn top_image(&self, brightness: i32) -> Vec<u8> {
        use crate::garage_scene::registers as menu;
        self.top.image(
            Unit::B,
            (menu::TOP_DISPCNT, menu::TOP_BGCNT, menu::TOP_BLD),
            brightness,
            None,
        )
    }

    /// L'écran du bas (moteur A) : la 3D sur BG0, la fenêtre 0, la boîte du message (BG3).
    pub fn bottom_image(
        &self,
        brightness: i32,
        scene3d: &crate::hd::Painted,
    ) -> (Vec<u8>, crate::hd::Recipe) {
        use crate::garage_scene::registers as menu;
        let mut dispcnt = BOTTOM_DISPCNT;
        let mut affine = [IDENTITY; 2];
        if let Some(shown) = self.effects.shown[3] {
            dispcnt = if shown {
                dispcnt | 0x800
            } else {
                dispcnt & !0x800
            };
        }
        if let Some((counter, length)) = self.effects.zoom[3] {
            affine[1] = crate::ending::frame_opening(counter, length);
        }
        let [left, top, right, bottom] = self.win0.map(|v| v as u16 & 0xFF);
        self.bottom.image_with_shot(
            Unit::A,
            Registers {
                dispcnt,
                bgcnt: menu::BOTTOM_BGCNT,
                affine,
                win_h: [(left << 8) | right, 0],
                win_v: [(top << 8) | bottom, 0],
                winin: WININ,
                winout: WINOUT,
                bldcnt: menu::BOTTOM_BLD.0,
                bldalpha: menu::BOTTOM_BLD.1,
                ..Registers::default()
            },
            brightness,
            Some(scene3d),
        )
    }
}
