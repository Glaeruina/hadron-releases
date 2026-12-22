//! `hadron-formats` : les formats de données propres à Custom Robo Arena.
//!
//! Décrits avec `binrw` (lecture **et** écriture), selon l'ADR-0006. Les conteneurs de
//! la ROM (FAT, FNT, NARC, LZ10…) restent dans `hadron-rom`, écrits à la main.
//! Les formats NitroSystem standard (modèles `BMD0`, animations `BCA0`, `BTA0`, `BMA0`, `BVA0`) sont ici aussi,
//! en lecture seule.

mod arcade;
mod body;
mod bomb;
mod color;
mod commander;
mod common;
mod g2d;
mod gun;
mod gx;
mod gx_state;
mod item;
mod leg;
mod messages;
mod nitro;
mod nsbca;
mod nsbma;
mod nsbmd;
mod nsbta;
mod nsbva;
mod nsf0;
mod pod;
mod save;
mod sbnk;
mod sdat;
mod sseq;
mod stage;
mod subject;
mod swar;
mod texture;
mod vx;

pub use arcade::{ARCADE_COURSE_SIZE, ArcadeCourse};
pub use body::{BODY_SIZE, Body, ChargeBlock};
pub use bomb::{BOMB_SIZE, BlastSheet, Bomb, BombShot, HitSheet, ShellParams};
pub use color::{Rgba, bgr555_to_rgba, decode_colors};
pub use commander::{
    AirdashAi, Allowed, BombAi, COMMANDER_SIZE, ChargeAi, Commander, EscapeAi, GunAi, Launch,
    PodAi, React, Waypoints,
};
pub use common::{COMMON_SIZE, Common, DirtEffects, Factors, LavaHit, ResultTables};
pub use g2d::{
    AnimationBank, Cell, CellBank, CellBounds, CellMapping, CellPicture, CharFormat, CharPosition,
    ColorDepth, ElementKind, Font, Frame, FrameElement, GlyphWidth, MultiCell, MultiCellBank,
    MultiCellNode, Obj, ObjMapping, ObjMode, Palette, Picture, PlayMode, Screen, ScreenEntry,
    ScreenFormat, Sequence, Srt, Tiles, list_blocks, read_animation_bank, read_cell_bank,
    read_font, read_multi_cell_animation_bank, read_multi_cell_bank, read_palette, read_screen,
    read_tiles, render_cell, render_screen, render_tile_sheet,
};
pub use gun::{GUN_SIZE, Gun, Shot, ShotRange};
pub use gx::{Primitive, PrimitiveKind, Vertex, decode_display_list};
pub use gx_state::{
    Bgr555, DiffuseAmbient, MaterialLight, PolygonAttr, PolygonMode, SpecularEmission,
};
pub use item::{ITEM_SIZE, Item};
pub use leg::{LEG_SIZE, Leg, LegCursors};
pub use messages::{Message, move_message_last, read_messages};
pub use nsbca::{
    Animation, AnimationPlayer, Axis, BoneParts, Channel, Curve, Part, RotationAxis,
    RotationChannel, RotationPick, ScaleChannel, Track, read_animations,
};
pub use nsbma::{
    MatAlphaTrack, MatColorAnimation, MatColorFrame, MatColorMaterial, MatColorTrack,
    read_mat_color_animations,
};
pub use nsbmd::{
    Affine, Bone, DrawCall, Material, Model, PaletteInfo, Piece, RenderCommand, Rotation, Skeleton,
    TextureFormat, TextureInfo, TextureSet, fx_to_f32, read_models, read_textures,
};
pub use nsbta::{
    Sampling, SinCos, TexSrtAnimation, TexSrtFrame, TexSrtMaterial, TexSrtRotation, TexSrtTrack,
    read_tex_srt_animations,
};
pub use nsbva::{Visibility, read_visibilities};
pub use nsf0::{Command, Script, Trigger, command_name};
pub use pod::{POD_SIZE, Pod};
pub use save::{
    BlockKind, BlockRead, GameBlock, PartDirt, PartFamily, SAVE_MAGIC, SAVE_SIZE, SAVE_VERSION,
    Save, SaveHeader, SystemBlock, crc32, new_records, read_block, read_save, write_block,
};
pub use sbnk::{Bank, Instrument, Sound, Source, read_bank};
pub use sdat::{
    BankInfo, Entry, FileInfo, PlayerInfo, SequenceArchiveInfo, SequenceInfo, SoundArchive,
    read_sound_archive,
};
pub use sseq::{ArchivedSequence, SequenceArchive, read_sequence, read_sequence_archive};
pub use stage::{STAGE_SIZE, Stage, StageLamp, StageSlot};
pub use subject::{SUBJECT_SIZE, Subject};
pub use swar::{AdpcmState, Wave, WaveFormat, read_wave_archive};
pub use texture::decode_texture;
pub use vx::{VX_PITCH, VxDecoder, VxFilm, VxHeader, VxTables};

use std::io::Cursor;

use binrw::{BinRead, BinWrite};
use serde::Serializer;

/// Ce qui peut empêcher de lire ou d'écrire une fiche.
#[derive(Debug, thiserror::Error)]
pub enum FormatError {
    /// La fiche n'a pas la taille attendue.
    #[error("taille {found} octets au lieu de {expected}")]
    WrongSize { expected: usize, found: usize },

    /// Le mot de paramètres d'une texture annonce un format hors de 1 à 7.
    #[error("texture {texture} : numéro de format {number} inconnu")]
    UnknownTextureFormat { texture: String, number: u32 },

    /// Format de texture que nous ne décodons pas (CRA ne s'en sert pas).
    #[error("format de texture {0:?} non pris en charge")]
    UnsupportedTextureFormat(TextureFormat),

    /// Les octets de la texture sont moins nombreux que ses dimensions l'exigent.
    #[error("texture {texture} : pixels incomplets")]
    TextureTooShort { texture: String },

    /// Un pixel demande une couleur au-delà de la fin de la palette.
    #[error("texture {texture} : couleur n° {index} absente de la palette")]
    PaletteTooShort { texture: String, index: usize },

    /// Une adresse du fichier mène en dehors du fichier.
    #[error("{0} : adresse hors du fichier")]
    OutOfBounds(&'static str),

    /// Commande du processeur 3D que CRA n'emploie pas (donc non décodée).
    #[error("commande GX {0:#04X} non prise en charge")]
    UnsupportedGxCommand(u8),

    /// Le fichier ne commence pas par la signature attendue.
    #[error("signature {expected} attendue")]
    WrongMagic { expected: String },

    /// Le programme d'assemblage ne se laisse pas décrire par un arbre d'os.
    #[error("squelette impossible : {0}")]
    UnsupportedSkeleton(&'static str),

    /// Encodage de texte de messages que nous ne décodons pas (seul 1 est connu).
    #[error("encodage de texte {0} non pris en charge")]
    UnsupportedTextEncoding(u8),

    /// Un fichier 2D (NCLR, NCGR…) n'a pas le bloc attendu.
    #[error("bloc {0} absent")]
    MissingBlock(&'static str),

    /// Un champ d'un fichier 2D a une valeur que nous ne savons pas interpréter.
    #[error("{field} : valeur {value:#X} inconnue")]
    UnknownValue { field: &'static str, value: u32 },

    /// `binrw` n'a pas pu lire ou écrire.
    #[error("lecture ou écriture impossible")]
    Binrw(#[from] binrw::Error),
}

/// Lit une fiche de taille fixe : refuse tout fichier qui n'a pas exactement `size` octets.
///
/// `T: BinRead` : n'importe quel type que `binrw` sait lire. `for<'a> T::Args<'a>: Default` :
/// ce type n'a pas besoin de paramètres de lecture (c'est le cas de nos fiches).
pub fn read_exact<T>(bytes: &[u8], size: usize) -> Result<T, FormatError>
where
    T: BinRead,
    for<'a> T::Args<'a>: Default,
{
    if bytes.len() != size {
        return Err(FormatError::WrongSize {
            expected: size,
            found: bytes.len(),
        });
    }
    Ok(T::read_le(&mut Cursor::new(bytes))?)
}

/// Écrit une fiche dans un nouveau `Vec<u8>`.
pub fn write_to_vec<T>(value: &T) -> Result<Vec<u8>, FormatError>
where
    T: BinWrite,
    for<'a> T::Args<'a>: Default,
{
    let mut cursor = Cursor::new(Vec::new());
    value.write_le(&mut cursor)?;
    Ok(cursor.into_inner())
}

/// Le texte d'un champ de nom : jusqu'au premier `00`. Les octets non ASCII deviennent `�`.
///
pub fn text(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..end]).into_owned()
}

/// Pour `serde` : écrit un champ de nom (`[u8; N]`) comme du texte, au lieu de N nombres.
///
/// S'utilise avec `#[serde(serialize_with = "crate::as_text")]` sur le champ.
pub(crate) fn as_text<S: Serializer, const N: usize>(
    bytes: &[u8; N],
    serializer: S,
) -> Result<S::Ok, S::Error> {
    serializer.serialize_str(&text(bytes))
}

/// Pour `serde` : écrit une liste de noms comme une liste de textes.
pub(crate) fn as_texts<S: Serializer, const N: usize, const M: usize>(
    names: &[[u8; N]; M],
    serializer: S,
) -> Result<S::Ok, S::Error> {
    serializer.collect_seq(names.iter().map(|n| text(n)))
}
