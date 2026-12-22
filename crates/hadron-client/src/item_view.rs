//! Le dessin de l'objet en 3D de l'écran Items (EXP-067, partie b), d'après la simulation
//! (`hadron_sim::item_view::ItemScene`), par le rastériseur logiciel (ADR-0012).
//!
//! Image : la vitrine a sa propre petite scène 3D : un seul modèle, posé à l'origine, tourné
//! par la matrice de la vue, éclairé par les lampes de sa fiche, vu par la caméra des menus.
//! L'image sortie (256 × 192) est la couche BG0 de l'écran du bas ; les cadres 2D (plaque du
//! nom, boîte de texte) se posent par-dessus.
//!
//! Ce que fait le jeu `[CRA][code lu ; CONFIRMÉ EXP-067]` (fiche :
//! `docs/re/systems/item-view.md`) :
//! - `ViewCamSetPerspectiveLookAt` : la projection des menus (champ `0x424` / `0xF74`, 4/3,
//!   près 1,0, loin 500,0, échelle W 2,0) puis la caméra (œil, haut, point visé) ;
//! - `ItemViewDraw` : base d'échelle 1, à l'origine, tournée par la matrice de la vue
//!   (`+0xA8`), `GlbFlushP`, puis le modèle `itm.nsbmd` entier (`NnsDrawModel`), ses quatre
//!   animations à l'image de leur lecteur quand elles sont liées (genres 1 et 2) ;
//! - `AdventureApplyLights` : les quatre lampes de la fiche, direction normalisée
//!   (`VEC_Normalize`), la première composante ≥ 1,0 ramenée à `0xFFF` ;
//! - numéros de polygone : 1 + le rang du matériau (`PolyIdPoolAssignModel`, réserve vide).

use hadron_assets::{ItemAsset, VideoMemory};
use hadron_formats::StageLamp;
use hadron_fx::geometry::{GeometryEngine, Matrix44};
use hadron_fx::light::{Lamp, pack_light_vector};
use hadron_fx::view::{look_at, perspective_w};
use hadron_fx::{Fx32, Vec3};
use hadron_raster::render::Renderer;
use hadron_rom::Rom;
use hadron_sim::item_view::ItemScene;

use crate::ending::hi_look;
use crate::garage_robo::MENU_LENS;
use crate::projectiles::base;
use crate::software::{BoneMove, DrawList, Drawable, Look, Sender, paint_list};

/// Le premier numéro de polygone de l'objet : la réserve de la scène est vide, son modèle
/// prend 1, 2, 3… (relevé : `011F0080`, `021F0081`).
const FIRST_ID: u32 = 1;

/// Le mot `LIGHT_VECTOR` d'une lampe de la fiche (`AdventureApplyLights`) : `VEC_Normalize`,
/// puis la **première** composante ≥ 1,0 (x, sinon y, sinon z) ramenée à `0xFFF`.
fn lamp_word(lamp: u8, direction: [i32; 3]) -> u32 {
    let mut d = Vec3::from_raw(direction).normalize().raw();
    if let Some(c) = d.iter_mut().find(|c| **c >= 0x1000) {
        *c = 0xFFF;
    }
    pack_light_vector(lamp, d)
}

/// Les quatre lampes de la fiche.
pub(crate) fn lamps(sheet: &[StageLamp; 4]) -> [Lamp; 4] {
    std::array::from_fn(|i| {
        let l = &sheet[i];
        Lamp::new(
            lamp_word(i as u8, l.direction),
            &Matrix44::IDENTITY,
            l.color.map(|c| (c & 0x1F) as u8),
        )
    })
}

/// Les animations d'un modèle (chacune seulement si elle est liée).
struct Anims<'a> {
    clip: Option<&'a hadron_sim::pose::Clip>,
    srt: Option<&'a hadron_formats::TexSrtAnimation>,
    vis: Option<&'a hadron_formats::Visibility>,
    mat: Option<&'a hadron_formats::MatColorAnimation>,
}

/// Envoie le modèle `drawable` posé par `ge`, chaque animation à l'image de son lecteur
/// (`players` : os, textures, visibilité, couleurs) ; numéros de polygone dès `first_id` ; les
/// panneaux (l'effet d'ouverture) tournés vers la caméra `camera` (4 × 3).
#[allow(clippy::too_many_arguments)]
fn send_model(
    sender: &mut Sender,
    flush_p: &Matrix44,
    camera: &[i32; 12],
    ge: &mut GeometryEngine,
    drawable: &Drawable,
    anims: &Anims,
    players: &[hadron_sim::item_view::AnimPlayer; 4],
    first_id: u32,
) {
    let bone_frame = players[0].frame;
    let (srt_frame, vis_frame, mat_frame) = (
        players[1].whole_frame(),
        players[2].whole_frame(),
        players[3].whole_frame(),
    );
    crate::software::play_program_full(
        ge,
        &drawable.model,
        Some(camera),
        |b| match anims.clip {
            Some(c) if usize::from(b) < c.joints.len() => {
                BoneMove::Animated(c.joint(usize::from(b), bone_frame))
            }
            _ => BoneMove::Rest,
        },
        |b, visible| {
            anims
                .vis
                .map_or(visible, |v| v.is_visible(vis_frame, usize::from(b)))
        },
        |_, _| true,
        |call| {
            let base_look = hi_look(drawable, call.material, first_id);
            let m = &drawable.model.materials[usize::from(call.material)];
            // L'animation de couleur réécrit les cinq pistes, l'opacité comprise ; une opacité
            // nulle : le morceau n'est pas envoyé (`MatColorAnimCalc`).
            let look = match anims
                .mat
                .and_then(|t| t.materials.iter().find(|t| t.name == m.name))
            {
                Some(t) => {
                    let (light, attr) = t.at(mat_frame).apply(m.light, base_look.attr);
                    Look {
                        attr,
                        dif_amb: light.diffuse_ambient.0,
                        spe_emi: light.specular_emission.0,
                    }
                }
                None => base_look,
            };
            if (look.attr >> 16) & 0x1F == 0 {
                return;
            }
            let frame_srt = anims
                .srt
                .and_then(|t| t.materials.iter().find(|t| t.name == m.name))
                .map(|t| t.at(srt_frame));
            sender.send_animated(flush_p, drawable, call, look, frame_srt);
        },
    );
}

/// L'effet d'ouverture prêt à dessiner (dans la mémoire vidéo de l'objet).
struct EffectLook {
    asset: hadron_assets::OpenEffectAsset,
    drawable: Drawable,
}

/// Un objet prêt à dessiner : son modèle et ses textures, ses animations, ses lampes ; et,
/// dans la boutique de dioramas, l'effet d'ouverture.
pub struct ItemLook {
    asset: ItemAsset,
    drawable: Drawable,
    vram: VideoMemory,
    lamps: [Lamp; 4],
    effect: Option<EffectLook>,
}

impl ItemLook {
    /// L'objet de la fiche `perform/item/<file>.bin` (pour les 29 objets du catalogue, le nom
    /// du fichier est aussi celui que porte la fiche).
    pub fn load(rom: &Rom, file: &str) -> anyhow::Result<Self> {
        let asset = hadron_assets::load_item(rom, file)?;
        let mut vram = VideoMemory::new();
        let drawable = Drawable::load(rom, &asset.model_path, &mut vram)?;
        let lamps = lamps(&asset.sheet.lamps);
        Ok(Self {
            asset,
            drawable,
            vram,
            lamps,
            effect: None,
        })
    }

    /// L'objet, avec l'effet d'ouverture chargé d'abord dans la même mémoire vidéo
    /// (`OpenEffectInit` à l'ouverture de la vitrine, avant la boîte).
    pub fn load_with_effect(rom: &Rom, file: &str) -> anyhow::Result<Self> {
        let effect_asset = hadron_assets::load_open_effect(rom)?;
        let mut vram = VideoMemory::new();
        let effect_drawable = Drawable::load(rom, &effect_asset.model_path, &mut vram)?;
        let asset = hadron_assets::load_item(rom, file)?;
        let drawable = Drawable::load(rom, &asset.model_path, &mut vram)?;
        let lamps = lamps(&asset.sheet.lamps);
        Ok(Self {
            asset,
            drawable,
            vram,
            lamps,
            effect: Some(EffectLook {
                asset: effect_asset,
                drawable: effect_drawable,
            }),
        })
    }

    /// Le nom de la fiche de l'objet.
    pub fn name(&self) -> String {
        self.asset.sheet.name()
    }

    /// Notre mémoire vidéo des textures.
    pub fn video_memory(&self) -> &VideoMemory {
        &self.vram
    }

    /// Les polygones de l'objet tel que la scène le montre (vide s'il n'est pas dessiné).
    pub fn draw_list(&self, scene: &ItemScene) -> DrawList {
        let mut sender = Sender::new(&self.lamps, "objet");
        if !scene.drawn() {
            return sender.finish();
        }
        // La projection et la caméra (`GlbFlushP`).
        let c = &scene.camera;
        let mut view = GeometryEngine::default();
        view.set_mode(0);
        view.load_4x4(&perspective_w(&MENU_LENS, Fx32::from_int(2)));
        view.mult_4x3(&look_at(
            Vec3::from_raw(c.eye),
            Vec3::from_raw(c.up),
            Vec3::from_raw(c.target),
        ));
        let flush_p = view.projection;
        let camera = look_at(
            Vec3::from_raw(c.eye),
            Vec3::from_raw(c.up),
            Vec3::from_raw(c.target),
        );
        // La base : rotation de la vue, à l'origine, échelle 1.
        let mut ge = base(scene.view.rotation, Vec3::ZERO, 0x1000);

        // Les animations : seulement liées (genres 1 et 2), chacune à l'image de son lecteur
        // (`+0x60` os, `+0x70` textures, `+0x80` visibilité, `+0x90` matériaux).
        let attached = scene.view.anims_attached;
        let a = &self.asset;
        let anims = Anims {
            clip: a.clip.as_ref().filter(|_| attached),
            srt: a.textures.as_ref().filter(|_| attached),
            vis: a.visibility.as_ref().filter(|_| attached),
            mat: a.materials.as_ref().filter(|_| attached),
        };
        send_model(
            &mut sender,
            &flush_p,
            &camera,
            &mut ge,
            &self.drawable,
            &anims,
            &scene.view.players,
            FIRST_ID,
        );
        // `OpenEffectDraw` : allumé, échelle 1, angles nuls, à sa position.
        if let Some(e) = self.effect.as_ref().filter(|_| scene.effect.active()) {
            let a = &e.asset;
            let anims = Anims {
                clip: a.clip.as_ref(),
                srt: a.textures.as_ref(),
                vis: a.visibility.as_ref(),
                mat: a.materials.as_ref(),
            };
            let mut ge = base(
                hadron_fx::Matrix33::IDENTITY.0,
                Vec3::from_raw(scene.effect.position),
                0x1000,
            );
            send_model(
                &mut sender,
                &flush_p,
                &camera,
                &mut ge,
                &e.drawable,
                &anims,
                &scene.effect.players,
                FIRST_ID,
            );
        }
        sender.finish()
    }
}

/// L'objectif du trophée de l'arcade (`ArcadeTrophyCameraDefault` : `0x424`, `0xF74`, `0x1555`,
/// de 1 à 100), avec l'échelle W de 1.
const TROPHY_LENS: hadron_fx::view::Lens = hadron_fx::view::Lens {
    far: Fx32::from_int(100),
    ..MENU_LENS
};

impl ItemLook {
    /// Les polygones du trophée de l'arcade (`ArcadeTrophyStep`, `ArcadeTrophyDraw`) : la caméra
    /// à la distance de la fiche, visant sous l'origine de la hauteur de la fiche ; l'objet
    /// tourné du lacet `yaw`, posé en `x` (20.12) sur l'axe des x, sans animation `[CRA][code
    /// lu ; CONFIRMÉ EXP-073 : captures du classement]`.
    pub fn trophy_list(&self, yaw: u16, x: i32) -> DrawList {
        let mut sender = Sender::new(&self.lamps, "trophée");
        let setup = self.asset.setup();
        let eye = Vec3::from_raw([0, 0, setup.camera_distance]);
        let target = Vec3::from_raw([0, -setup.camera_height, 0]);
        let up = Vec3::from_raw([0, 0x1000, 0]);
        let mut view = GeometryEngine::default();
        view.set_mode(0);
        view.load_4x4(&perspective_w(&TROPHY_LENS, Fx32::ONE));
        view.mult_4x3(&look_at(eye, up, target));
        let flush_p = view.projection;
        let camera = look_at(eye, up, target);
        let turn = hadron_fx::Angle::from_raw(yaw);
        let rotation = hadron_fx::Matrix33::rot_y(turn.sin(), turn.cos()).0;
        let mut ge = base(rotation, Vec3::from_raw([x, 0, 0]), 0x1000);
        let anims = Anims {
            clip: None,
            srt: None,
            vis: None,
            mat: None,
        };
        send_model(
            &mut sender,
            &flush_p,
            &camera,
            &mut ge,
            &self.drawable,
            &anims,
            &Default::default(),
            FIRST_ID,
        );
        sender.finish()
    }

    /// L'image du trophée (256 × 192), par le rastériseur `renderer`.
    pub fn render_trophy(&self, renderer: &mut Renderer, yaw: u16, x: i32) -> crate::hd::Painted {
        paint_list(renderer, &self.vram, &self.trophy_list(yaw, x))
    }
}

impl ItemLook {
    /// L'image de l'objet (256 × 192) d'après la scène, par le rastériseur `renderer`.
    pub fn render_with(&self, renderer: &mut Renderer, scene: &ItemScene) -> crate::hd::Painted {
        self.render_list(renderer, &self.draw_list(scene))
    }

    /// L'image de `list` (une liste de [`Self::draw_list`]).
    pub fn render_list(&self, renderer: &mut Renderer, list: &DrawList) -> crate::hd::Painted {
        paint_list(renderer, &self.vram, list)
    }
}

/// Le peintre de l'objet, pour l'écran Items : il garde l'objet chargé et son rastériseur,
/// recharge l'objet quand la scène en prépare un autre, et rend l'image de BG0.
#[derive(Default)]
pub struct ItemPainter {
    look: Option<ItemLook>,
    renderer: Renderer,
    /// La boutique de dioramas : l'effet d'ouverture chargé avec chaque objet.
    with_effect: bool,
}

impl ItemPainter {
    /// Le peintre de la vitrine de la boutique de dioramas (la boîte et l'effet d'ouverture).
    pub fn for_shop() -> Self {
        Self {
            with_effect: true,
            ..Self::default()
        }
    }

    /// L'image de l'objet (256 × 192, couche BG0 de l'écran du bas) d'après la scène ;
    /// `None` quand l'objet n'est pas dessiné (pendant le chargement : la couche est vide).
    pub fn paint(
        &mut self,
        rom: &Rom,
        scene: &ItemScene,
    ) -> anyhow::Result<Option<crate::hd::Painted>> {
        let Some(name) = scene.model().filter(|_| scene.drawn()) else {
            return Ok(None);
        };
        if self.look.as_ref().map(ItemLook::name).as_deref() != Some(name) {
            self.look = Some(if self.with_effect {
                ItemLook::load_with_effect(rom, name)?
            } else {
                ItemLook::load(rom, name)?
            });
        }
        let look = self.look.as_ref().expect("chargé juste au-dessus");
        Ok(Some(look.render_with(&mut self.renderer, scene)))
    }
}
