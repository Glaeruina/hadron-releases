//! L'objet de l'écran Items prêt à montrer (EXP-067, partie b) : sa fiche `perform/item`, ce
//! que la simulation en lit, et le contenu de son archive `item/<nom>.lz`.
//!
//! Image : la boîte d'un objet dans la réserve. Elle contient toujours le modèle (`itm.nsbmd`)
//! et, pour certains objets, jusqu'à quatre animations : les os (`itm.nsbca`), les textures
//! (`itm.nsbta`), la visibilité des morceaux (`itm.nsbva`), la couleur des matériaux
//! (`itm.nsbma`). On ouvre la boîte une fois, et on garde tout prêt.
//!
//! Contenu des 31 archives `[CRA][CONFIRMÉ EXP-067]` : toutes ont `itm.nsbmd` ; 17 ont une ou
//! plusieurs animations. Seules les fiches des genres 1 et 2 voient leurs animations liées
//! (`ItemViewStartAnimsByKind`) : celles de `ITM20` à `ITM24` (genre 0) ne jouent jamais.

use hadron_formats::{
    Item, MatColorAnimation, Model, TexSrtAnimation, Visibility, read_animations,
    read_mat_color_animations, read_models, read_tex_srt_animations, read_visibilities,
};
use hadron_rom::Rom;
use hadron_sim::item_view::ItemSetup;
use hadron_sim::pose::Clip;

use crate::{AssetError, clip_from, plain_file};

/// La fiche `perform/item/<file>.bin` (le nom du **fichier**, `ITM18` ; la fiche peut porter
/// un autre nom : `ITM18.bin` dit `ITM13`).
pub fn load_item_sheet(rom: &Rom, file: &str) -> Result<Item, AssetError> {
    let path = format!("perform/item/{file}.bin");
    let bytes = plain_file(rom, &path)?;
    hadron_formats::read_exact(&bytes, hadron_formats::ITEM_SIZE)
        .map_err(|source| AssetError::Format { path, source })
}

/// L'objet, prêt : la fiche, le modèle et ses animations.
#[derive(Clone, Debug)]
pub struct ItemAsset {
    pub sheet: Item,
    /// Le chemin du modèle dans la ROM (`item/ITM00.lz/itm.nsbmd`).
    pub model_path: String,
    pub model: Model,
    /// Les os (`itm.nsbca`), mis en nombres pour le modèle.
    pub clip: Option<Clip>,
    /// Les textures (`itm.nsbta`).
    pub textures: Option<TexSrtAnimation>,
    /// La visibilité des morceaux (`itm.nsbva`).
    pub visibility: Option<Visibility>,
    /// La couleur des matériaux (`itm.nsbma`).
    pub materials: Option<MatColorAnimation>,
}

impl ItemAsset {
    /// Ce que la simulation lit de la fiche et de l'archive.
    pub fn setup(&self) -> ItemSetup {
        let s = &self.sheet;
        ItemSetup {
            name: s.name(),
            camera_distance: s.camera_distance,
            camera_height: s.camera_height,
            pitch: s.pitch,
            anim_kind: s.anim_kind,
            pause_frame: s.pause_frame,
            // Dans l'ordre des lecteurs de la vue : `+0x60`, `+0x70`, `+0x80`, `+0x90`.
            anim_lengths: [
                self.clip.as_ref().map(|c| c.frame_count),
                self.textures.as_ref().map(|a| a.frame_count),
                self.visibility.as_ref().map(|a| a.frame_count),
                self.materials.as_ref().map(|a| a.frame_count),
            ],
        }
    }
}

/// Un modèle et ses animations (la première de chaque fichier : une par fichier dans CRA).
type Animated = (
    Model,
    Option<Clip>,
    Option<TexSrtAnimation>,
    Option<Visibility>,
    Option<MatColorAnimation>,
);

/// Lit le modèle `model_path` et les animations que `anim` donne pour chaque extension (`nsbca`,
/// `nsbta`, `nsbva`, `nsbma` ; `None` : pas de fichier).
fn read_animated(
    rom: &Rom,
    model_path: &str,
    anim: impl Fn(&str) -> String,
) -> Result<Animated, AssetError> {
    let member = |ext: &str| {
        let path = anim(ext);
        plain_file(rom, &path).ok().map(|b| (path, b))
    };
    let format = |path: String| move |source| AssetError::Format { path, source };
    let bytes = plain_file(rom, model_path)?;
    let model = read_models(&bytes)
        .map_err(format(model_path.to_owned()))?
        .into_iter()
        .next()
        .ok_or_else(|| AssetError::NoModel(model_path.to_owned()))?;
    let clip = match member("nsbca") {
        Some((path, b)) => {
            let first = read_animations(&b).map_err(format(path.clone()))?;
            first
                .first()
                .map(|a| clip_from(a, &b, &model.bones))
                .transpose()
                .map_err(format(path))?
        }
        None => None,
    };
    let textures = match member("nsbta") {
        Some((path, b)) => read_tex_srt_animations(&b)
            .map_err(format(path))?
            .into_iter()
            .next(),
        None => None,
    };
    let visibility = match member("nsbva") {
        Some((path, b)) => read_visibilities(&b)
            .map_err(format(path))?
            .into_iter()
            .next(),
        None => None,
    };
    let materials = match member("nsbma") {
        Some((path, b)) => read_mat_color_animations(&b)
            .map_err(format(path))?
            .into_iter()
            .next(),
        None => None,
    };
    Ok((model, clip, textures, visibility, materials))
}

/// L'objet de la fiche `perform/item/<file>.bin` et de son archive `item/<nom>.lz` (le nom
/// lu dans la fiche, comme `ItemViewLoadItemArchive`).
pub fn load_item(rom: &Rom, file: &str) -> Result<ItemAsset, AssetError> {
    let sheet = load_item_sheet(rom, file)?;
    let archive = format!("item/{}.lz", sheet.name());
    let model_path = format!("{archive}/itm.nsbmd");
    let (model, clip, textures, visibility, materials) =
        read_animated(rom, &model_path, |ext| format!("{archive}/itm.{ext}"))?;
    Ok(ItemAsset {
        sheet,
        model_path,
        model,
        clip,
        textures,
        visibility,
        materials,
    })
}

/// L'effet d'ouverture d'une boîte (`OpenEffectInit` : `model_hi/effect/OPEN_EFF`, le modèle et
/// ses animations, compressés) `[CRA][code lu]`.
#[derive(Clone, Debug)]
pub struct OpenEffectAsset {
    pub model_path: String,
    pub model: Model,
    pub clip: Option<Clip>,
    pub textures: Option<TexSrtAnimation>,
    pub visibility: Option<Visibility>,
    pub materials: Option<MatColorAnimation>,
}

impl OpenEffectAsset {
    /// Les longueurs des animations, dans l'ordre des lecteurs de la vue de l'objet (os,
    /// textures, visibilité, couleurs).
    pub fn lengths(&self) -> [Option<u16>; 4] {
        [
            self.clip.as_ref().map(|c| c.frame_count),
            self.textures.as_ref().map(|a| a.frame_count),
            self.visibility.as_ref().map(|a| a.frame_count),
            self.materials.as_ref().map(|a| a.frame_count),
        ]
    }
}

/// Lit l'effet d'ouverture.
pub fn load_open_effect(rom: &Rom) -> Result<OpenEffectAsset, AssetError> {
    let model_path = "model_hi/effect/OPEN_EFF.nsbmdlz".to_owned();
    let (model, clip, textures, visibility, materials) = read_animated(rom, &model_path, |ext| {
        format!("model_hi/effect/OPEN_EFF.{ext}lz")
    })?;
    Ok(OpenEffectAsset {
        model_path,
        model,
        clip,
        textures,
        visibility,
        materials,
    })
}
