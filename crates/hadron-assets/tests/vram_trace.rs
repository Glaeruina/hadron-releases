//! Notre mémoire vidéo contre celle du jeu (EXP-038, pas 3g ; relevé `raster_probe.lua`,
//! image 4440) : la texture du corps de `SP_07` rangée par nous doit porter le même mot
//! `TEXIMAGE_PARAM` que dans le jeu (hors adresse), et les mêmes octets de pixels et de
//! palette que la mémoire vidéo de la console.
//!
//! Sans ROM ou sans relevé, le test l'annonce et s'arrête.

use hadron_assets::{VideoMemory, plain_file};
use hadron_formats::{read_models, read_textures};

use crate::files::rom;

/// Le corps de notre Robo dans le jeu (ligne Y du relevé 4440) : `TEXIMAGE_PARAM` et
/// `PLTT_BASE`.
const GAME_TEX_PARAM: u32 = 0x1123_1280;
const GAME_PALETTE_BASE: usize = 0x0305;

#[test]
fn body_texture_is_stored_like_the_game() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../");
    let (Some(rom), Ok(game_tex), Ok(game_pal)) = (
        rom(),
        std::fs::read(format!("{root}traces/probe/vram/4440_tex.bin")),
        std::fs::read(format!("{root}traces/probe/vram/4440_pal.bin")),
    ) else {
        return;
    };
    let file = plain_file(rom, "model_lo/body_parts/SP_07.nsbmdlz").expect("modèle");
    let model = read_models(&file).expect("modèle").remove(0);
    let set = read_textures(&file).expect("textures");
    let mut vram = VideoMemory::new();
    let bindings = vram
        .upload_model(&file, &set, &model.materials)
        .expect("rangement");
    let ours = bindings[0];
    // Même mot hors adresse (taille, format, répétition, couleur 0 transparente…).
    assert_eq!(ours.tex_param & 0xFFFF_0000, GAME_TEX_PARAM & 0xFFFF_0000);
    // Mêmes pixels (32 × 32 en 256 couleurs = 1 024 octets).
    let ours_at = (ours.tex_param as usize & 0xFFFF) * 8;
    let game_at = (GAME_TEX_PARAM as usize & 0xFFFF) * 8;
    assert_eq!(
        vram.textures[ours_at..ours_at + 1024],
        game_tex[game_at..game_at + 1024]
    );
    // Mêmes couleurs, sur la longueur que le modèle en garde.
    let texture = &set.textures[0];
    let kept = set
        .palette_bytes(&file, &set.palettes[texture.palette.expect("palette")])
        .expect("palette")
        .len()
        .min(512);
    let (o, g) = (ours.palette_base as usize * 16, GAME_PALETTE_BASE * 16);
    assert_eq!(vram.palettes[o..o + kept], game_pal[g..g + kept]);
    eprintln!("texture du corps : mot, 1 024 pixels et {kept} octets de palette identiques au jeu");
}
