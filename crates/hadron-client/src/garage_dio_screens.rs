//! *View Diorama* et *Pose Robo* : les deux écrans (EXP-067, Garage, G6 partie d4).
//!
//! Image : on garde les deux tableaux du menu et on y colle les images de la pose (les pages
//! d'aide en haut, le cadre de la question en bas, les sprites des deux écrans) ; à chaque tour,
//! on suit ce qui change : la page d'aide, les sprites et les textes, la case allumée de la
//! silhouette qui pulse, le cadre de la question qui s'ouvre en grandissant, le fond du bas qui
//! défile avec le lacet de la caméra.
//!
//! En vrai `[CRA][relevé EXP-067 G6 d4 : registres des états 2D]` : les registres du menu ; en
//! bas, BG3 (le cadre) montré par l'effet de fond du plan 3 et BG1 qui défile
//! (`ViewCamScrollBgByYaw`) ; en haut, BG3 montré sur la page *Posing* seulement.

use hadron_raster::engine2d::{Affine, Registers, Unit};
use hadron_sim::garage::diorama::Diorama;

use crate::garage_dio::DioDraw;
use crate::garage_scene::EngineMemory;

const IDENTITY: Affine = Affine {
    pa: 0x100,
    pb: 0,
    pc: 0,
    pd: 0x100,
    x: 0,
    y: 0,
};

/// Ce que les écrans de *Diorama* lisent : les fonds et les sprites de `garage/pose`.
#[derive(Clone)]
pub struct DioArt {
    pub bg: hadron_assets::pose_screen::PoseBgArt,
    pub obj: hadron_assets::PoseObjArt,
    /// Pour chaque diorama du catalogue : son nom montré et le fond du bas (BG1 du moteur A,
    /// `DioramaBgLoad`), décodés au lancement.
    pub names: Vec<String>,
    pub backs: Vec<Option<hadron_assets::GarageBottomArt>>,
}

impl DioArt {
    pub fn load(rom: &hadron_rom::Rom) -> anyhow::Result<Self> {
        let names = hadron_assets::diorama_names(rom)?;
        let backs = hadron_assets::diorama_files(rom)
            .iter()
            .map(|file| hadron_assets::load_garage_bottom(rom, file).ok())
            .collect();
        Ok(Self {
            bg: hadron_assets::load_pose_bg(rom)?,
            obj: hadron_assets::load_pose_obj(rom)?,
            names,
            backs,
        })
    }
}

/// Les deux écrans de *Diorama*.
#[derive(Clone)]
pub struct DioScreens {
    pub top: EngineMemory,
    pub bottom: EngineMemory,
    draw: DioDraw,
    /// La page d'aide dont la carte est posée.
    page: u8,
    /// La pulsation des palettes 5 et 6 des sprites du haut (`+0x2DA4`).
    phase: i32,
    fx: hadron_sim::bg_effect::BgEffects,
    bg1_scroll: u16,
}

impl DioScreens {
    /// À l'ouverture (`GaragePoseScreenCreate`, `GaragePoseObjCreate`) : les mémoires du menu
    /// `top` et `bottom`, les fonds de la page d'aide et les sprites de la pose posés dessus.
    pub fn open(art: &DioArt, top: &EngineMemory, bottom: &EngineMemory, d: &Diorama) -> Self {
        let (mut top, mut bottom) = (top.clone(), bottom.clone());
        place_page(art, d.page, &mut top, &mut bottom);
        {
            let (_, pal_a) = bottom.palette.split_at_mut(0x200);
            let (_, pal_b) = top.palette.split_at_mut(0x200);
            art.obj.place(
                &mut bottom.obj,
                &mut top.obj,
                pal_a,
                pal_b,
                &mut bottom.obj_ext,
                &mut top.obj_ext,
            );
        }
        Self {
            top,
            bottom,
            draw: DioDraw::default(),
            page: d.page,
            phase: 0,
            fx: d.fx,
            bg1_scroll: 0,
        }
    }

    /// Après un tour : la carte de la page d'aide, les textes (la question en bas, l'aide en
    /// haut), la pulsation, les sprites des deux écrans, l'effet du cadre, le défilement.
    #[allow(clippy::too_many_arguments)]
    pub fn after_tour(
        &mut self,
        art: &DioArt,
        font: &hadron_formats::Font,
        messages: &[String],
        d: &Diorama,
        state: i32,
        bg1_scroll: u16,
        frames: i32,
    ) {
        if d.page != self.page {
            self.page = d.page;
            place_page(art, d.page, &mut self.top, &mut self.bottom);
        }
        let m = |n: usize| messages.get(n).map_or("", String::as_str);
        self.draw
            .update_text(d, state, &mut self.bottom.obj, font, (m(0xB8), m(0xC6)));
        self.draw
            .update_top_text(d, &mut self.top.obj, font, messages);
        // `GaragePoseHighlightPalettePulse` : la page *Posing* mêle deux jeux de 32 couleurs
        // vers les palettes 5 et 6 des sprites du haut.
        if d.page == 5 {
            self.phase = (self.phase + 8) & 0xFF;
            pulse(
                self.phase,
                &art.obj.b_pal,
                &mut self.top.palette[0x200 + 0xA0..0x200 + 0xE0],
            );
        }
        self.top.oam.begin(0, 0x30);
        self.draw.draw_top(d, &art.obj, &mut self.top.oam);
        self.top.oam.finish();
        self.draw.top_text.build_oam(&mut self.top.oam);
        self.bottom.oam.begin(0, 0x20);
        self.draw
            .draw_bottom(d, &art.obj, &mut self.bottom.oam, frames);
        self.bottom.oam.finish();
        self.draw.text.build_oam(&mut self.bottom.oam);
        self.fx = d.fx;
        self.bg1_scroll = bg1_scroll;
    }

    /// L'écran du haut (moteur B) : les registres du menu, BG3 sur la page *Posing*.
    pub fn top_image(&self, brightness: i32) -> Vec<u8> {
        use crate::garage_scene::registers as menu;
        let dispcnt = if self.page == 5 {
            menu::TOP_DISPCNT | 0x800
        } else {
            menu::TOP_DISPCNT
        };
        self.top.image(
            Unit::B,
            (dispcnt, menu::TOP_BGCNT, menu::TOP_BLD),
            brightness,
            None,
        )
    }

    /// L'écran du bas (moteur A) : la 3D sur BG0, BG1 qui défile, le cadre de la question
    /// (BG3, zoomé par l'effet de fond du plan 3).
    pub fn bottom_image(
        &self,
        brightness: i32,
        scene3d: &crate::hd::Painted,
    ) -> (Vec<u8>, crate::hd::Recipe) {
        bottom_image(&self.bottom, &self.fx, self.bg1_scroll, brightness, scene3d)
    }

    /// Ce qui règle le bas en plus de sa mémoire : l'effet du plan 3, le défilement de BG1
    /// (gardés par la première image d'un tour, la 2D d'avant).
    pub fn bottom_look(&self) -> (hadron_sim::bg_effect::BgEffects, u16) {
        (self.fx, self.bg1_scroll)
    }
}

/// L'écran du bas du Garage (moteur A) avec le défilement de BG1 et l'effet du plan 3.
pub fn bottom_image(
    bottom: &EngineMemory,
    fx: &hadron_sim::bg_effect::BgEffects,
    bg1_scroll: u16,
    brightness: i32,
    scene3d: &crate::hd::Painted,
) -> (Vec<u8>, crate::hd::Recipe) {
    use crate::garage_scene::registers as menu;
    let mut dispcnt = menu::BOTTOM_DISPCNT;
    let mut affine = [IDENTITY; 2];
    if let Some(shown) = fx.shown[3] {
        dispcnt = if shown {
            dispcnt | 0x800
        } else {
            dispcnt & !0x800
        };
    }
    if let Some((counter, length)) = fx.zoom[3] {
        affine[1] = crate::ending::frame_opening(counter, length);
    }
    bottom.image_with_shot(
        Unit::A,
        Registers {
            dispcnt,
            bgcnt: menu::BOTTOM_BGCNT,
            hofs: [0, bg1_scroll, 0, 0],
            affine,
            bldcnt: menu::BOTTOM_BLD.0,
            bldalpha: menu::BOTTOM_BLD.1,
            ..Registers::default()
        },
        brightness,
        Some(scene3d),
    )
}

/// Les fonds de la pose, avec la carte de la page d'aide `page`.
fn place_page(art: &DioArt, page: u8, top: &mut EngineMemory, bottom: &mut EngineMemory) {
    let map = hadron_assets::pose_screen::page_map(page);
    art.bg.place(
        map,
        &mut bottom.bg,
        &mut bottom.palette[..0x200],
        &mut top.bg,
        &mut top.bg_ext,
    );
}

/// `GaragePoseHighlightPalettePulse` : `|phase − 128|` (0 à 128) mêle les 32 couleurs de
/// `obj_s_16.NCLR` dès 0 (`from`) vers les 32 suivantes (`to`), composante par composante :
/// `a + ((t × (b − a)) >> 7)` `[CRA][code lu]`.
fn pulse(phase: i32, palette: &[u8], out: &mut [u8]) {
    let t = (phase - 0x80).abs();
    for k in 0..32 {
        let c = |at: usize| u16::from_le_bytes([palette[at], palette[at + 1]]);
        let (a, b) = (c(2 * k), c(0x40 + 2 * k));
        let mut v = 0u16;
        for s in [0, 5, 10] {
            let (x, y) = (i32::from((a >> s) & 0x1F), i32::from((b >> s) & 0x1F));
            let mixed = (x + ((t * (y - x)) >> 7)) & 0x1F;
            v |= (mixed as u16) << s;
        }
        out[2 * k..2 * k + 2].copy_from_slice(&v.to_le_bytes());
    }
}
