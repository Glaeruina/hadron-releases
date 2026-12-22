//! Les images de l'écran « à suivre » (`tobe/bg.lz`, `tobe/obj.lz` ; 12.6, T3)
//! `[CRA][code lu : TobeBgLoad, TobeObjLoad ; CONFIRMÉ EXP-073 : états 2D relevés,
//! traces/teleport/tobe21_yes/screens/]`.
//!
//! Image : le décor de l'escalier de la survie sans ses murs. En haut (moteur A), rien qu'un
//! fond noir et le logo « On to the Grand Battles! » ; en bas (moteur B), le cadre de la boîte
//! (un fond affine, ouvert par son zoom), deux boutons et le curseur. Les places en mémoire vidéo
//! sont celles de l'escalier.

use hadron_rom::Rom;

use crate::stairs_screen::{Archive, vram};
use crate::{AssetError, SpriteBank};

/// Les images de l'écran « à suivre ».
#[derive(Clone, Debug)]
pub struct TobeArt {
    /// La palette des fonds et celle des sprites (256 couleurs chacune, octets).
    pub bg_palette: Vec<u8>,
    pub obj_palette: Vec<u8>,
    /// Le cadre de la boîte (bas, carte affine).
    pub box_tiles: Vec<u8>,
    pub box_map: Vec<u8>,
    /// Les sprites : le logo (cellule 4), les boutons (0 à 3), le curseur (séquence 0).
    pub obj: SpriteBank,
    /// Le rang de `se_title_app` dans l'archive de sons 4 (`SoundCuePlayByName(10, 4, …)`).
    pub title_app: Option<u16>,
}

impl TobeArt {
    /// La mémoire du moteur A (l'écran du haut) : `palette` les palettes standard (fonds puis
    /// sprites, `0x400`), `obj` les sprites, `obj_ext` la palette étendue des sprites.
    pub fn place_top(&self, obj: &mut [u8], palette: &mut [u8], obj_ext: &mut [u8]) {
        put(palette, 0, &self.bg_palette);
        put(obj, 0, &self.obj.tiles);
        put(obj_ext, 0, &self.obj_palette);
    }

    /// La mémoire du moteur B (l'écran du bas) ; `bg_ext` : la palette étendue des fonds (la
    /// palette des fonds y est posée aux rangs 0 et 3).
    pub fn place_bottom(
        &self,
        bg: &mut [u8],
        obj: &mut [u8],
        palette: &mut [u8],
        bg_ext: &mut [u8],
        obj_ext: &mut [u8],
    ) {
        put(bg, vram::BOX_TILES, &self.box_tiles);
        put(bg, vram::BOX_MAP, &self.box_map);
        put(palette, 0, &self.bg_palette);
        put(bg_ext, 0, &self.bg_palette);
        put(bg_ext, 0x6000, &self.bg_palette);
        put(obj, 0, &self.obj.tiles);
        put(obj_ext, 0, &self.obj_palette);
    }
}

fn put(dst: &mut [u8], at: usize, src: &[u8]) {
    let n = src.len().min(dst.len().saturating_sub(at));
    dst[at..at + n].copy_from_slice(&src[..n]);
}

/// Lit les images de l'écran « à suivre ».
pub fn load_tobe_art(rom: &Rom) -> Result<TobeArt, AssetError> {
    let bg = Archive {
        rom,
        path: "tobe/bg.lz",
    };
    let obj = Archive {
        rom,
        path: "tobe/obj.lz",
    };
    Ok(TobeArt {
        bg_palette: bg.palette("bg.NCLR", 256)?,
        obj_palette: obj.palette("obj.NCLR", 256)?,
        box_tiles: bg.tiles("bg3.NCGR")?,
        box_map: bg.map("bg3.NSCR")?,
        obj: crate::sprite_bank_in(rom, obj.path, "obj")?,
        title_app: crate::plain_file(rom, "music/sound_data.sdat")
            .ok()
            .and_then(|sdat| hadron_audio::nitro::Library::new(sdat.into()).ok())
            .and_then(|l| l.archived_index_by_name(4, "se_title_app")),
    })
}
