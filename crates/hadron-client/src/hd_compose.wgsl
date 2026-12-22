// L'assemblage haute définition (13.5, B2) : la 3D redessinée par la carte graphique, posée sur
// la 2D du jeu agrandie.
//
// Pour chaque pixel de la grande image :
// - le pixel DS dessous (au plus proche) : la photo de l'écran telle qu'elle est montrée ;
// - si la recette dit que la 3D y est la couche visible (alpha de `behind`), la 3D haute
//   définition est posée sur la 2D de derrière (couleurs prémultipliées : `3D + 2D · (1 − a)`),
//   puis la luminosité de l'écran entier (`MASTER_BRIGHT`) ;
// - sinon, la photo (le HUD, un menu par-dessus, un pixel que la recette ne connaît pas).
//
// L'écran large (13.5, EXP-077) : la 3D est vue plus large (342 pixels DS au lieu de 256, 380
// avec la bande du HUD) ; le centre se compose comme ci-dessus, les bandes des côtés posent la
// 3D sur la 2D de derrière élargie (`back_wide`, faite à 380 : on en prend le milieu), puis la
// luminosité ; là où son alpha est nul (les boutiques : la 3D dans une fenêtre, 13.6), elle est
// montrée telle quelle.

struct Compose {
    // `MASTER_BRIGHT` : facteur bits 0 à 4 (borné à 16), sens bits 14 et 15.
    master_bright: u32,
    // La largeur au large en pixels DS (342 ou 380) ; 0 : en 4:3.
    wide: u32,
}
@group(0) @binding(0) var<uniform> compose: Compose;
@group(0) @binding(1) var shown: texture_2d<f32>;
// La 2D sans la 3D ; alpha 1 là où la 3D est la couche visible.
@group(0) @binding(2) var behind: texture_2d<f32>;
@group(0) @binding(3) var scene3d: texture_2d<f32>;
// La 2D de derrière au large (380 × 192), pour les bandes.
@group(0) @binding(4) var back_wide: texture_2d<f32>;

// Les côtés de `back_wide` (hd::BACK_BAND).
const BACK_BAND: f32 = 62.0;

// La 3D `s` (prémultipliée) sur la 2D `back`, puis la luminosité de l'écran.
fn lit(s: vec4<f32>, back: vec3<f32>) -> vec4<f32> {
    var c = s.rgb + back * (1.0 - s.a);
    let evy = f32(min(compose.master_bright & 0x1Fu, 16u)) / 16.0;
    switch (compose.master_bright >> 14u) & 3u {
        case 1u: { c = c + (vec3<f32>(1.0) - c) * evy; }
        case 2u: { c = c - c * evy; }
        default: {}
    }
    return vec4<f32>(c, 1.0);
}

@vertex
fn vs_main(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let x = f32((i << 1u) & 2u) * 2.0 - 1.0;
    let y = f32(i & 2u) * 2.0 - 1.0;
    return vec4<f32>(x, y, 0.0, 1.0);
}

@fragment
fn fs_main(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    let size = vec2<f32>(textureDimensions(scene3d));
    let s = textureLoad(scene3d, vec2<i32>(at.xy), 0);
    var ds = vec2<i32>(floor(at.xy / size * vec2<f32>(256.0, 192.0)));
    if compose.wide > 0u {
        // Le pixel DS au large, puis sa place dans l'image du jeu (au centre).
        let width = f32(compose.wide);
        let wide = floor(at.xy / size * vec2<f32>(width, 192.0));
        let x = wide.x - (width - 256.0) / 2.0;
        if x < 0.0 || x >= 256.0 {
            let back = vec2<i32>(i32(x + BACK_BAND), i32(wide.y));
            let side = textureLoad(back_wide, back, 0);
            if side.a < 0.5 {
                return vec4<f32>(side.rgb, 1.0);
            }
            return lit(s, side.rgb);
        }
        ds = vec2<i32>(i32(x), i32(wide.y));
    }
    let photo = textureLoad(shown, ds, 0);
    let back = textureLoad(behind, ds, 0);
    if back.a < 0.5 {
        return photo;
    }
    return lit(s, back.rgb);
}
