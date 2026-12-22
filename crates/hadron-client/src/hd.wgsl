// Le dessinateur haute définition (13.5, EXP-075) : la liste des polygones de notre puce imitée,
// redessinée par la carte graphique à n'importe quelle échelle.
//
// - `vs_main` : chaque coin arrive avec sa position après la matrice de découpe (celle de la
//   puce, en entiers pleins) ; la carte le pose à l'écran elle-même, sans la grille de la DS.
// - `fs_main` : la couleur d'un pixel, avec les règles de la puce (`hadron_raster::pixel` et
//   `texture`) : le texel lu dans la mémoire vidéo brute, mêlé à la couleur des sommets.
// - `vs_full` / `fs_none` : un triangle qui couvre tout l'écran, pour effacer une marque du
//   pochoir avant une suite de masques d'ombre.

struct Frame {
    // `DISP3DCNT` : bit 0, les textures ; bit 3, le mélange alpha.
    disp3dcnt: u32,
    // Les textures lissées (réglage `smooth_textures`) : 1 ou 0.
    smooth_textures: u32,
}
@group(0) @binding(0) var<uniform> frame: Frame;
// La mémoire des textures (512 Kio) et des palettes (128 Kio), telles que la puce les voit,
// en mots de 32 bits.
@group(0) @binding(1) var<storage, read> textures: array<u32>;
@group(0) @binding(2) var<storage, read> palettes: array<u32>;

struct VertexIn {
    // x, y, z, w après la matrice de découpe (les entiers de la puce, en nombres à virgule).
    @location(0) clip: vec4<f32>,
    // La couleur du sommet sur 6 bits par canal (0 à 63).
    @location(1) color: vec3<f32>,
    // s et t en texels, avec 4 bits de fraction (12.4), comme la puce.
    @location(2) tex: vec2<f32>,
    // TEXIMAGE_PARAM, PLTT_BASE, POLYGON_ATTR, et 0.
    @location(3) params: vec4<u32>,
}

struct VertexOut {
    @builtin(position) position: vec4<f32>,
    @location(0) color: vec3<f32>,
    @location(1) tex: vec2<f32>,
    @location(2) @interpolate(flat) params: vec4<u32>,
}

@vertex
fn vs_main(v: VertexIn) -> VertexOut {
    var out: VertexOut;
    // La puce : z de −w à w ; la carte graphique : de 0 à w.
    out.position = vec4<f32>(v.clip.x, v.clip.y, (v.clip.z + v.clip.w) * 0.5, v.clip.w);
    out.color = v.color;
    out.tex = v.tex;
    out.params = v.params;
    return out;
}

// --- La mémoire vidéo (`TextureMemory`) -------------------------------------------------------

fn tex8(addr: u32) -> u32 {
    let a = addr & 0x7FFFFu;
    return (textures[a >> 2u] >> ((a & 3u) * 8u)) & 0xFFu;
}

fn tex16(addr: u32) -> u32 {
    return tex8(addr) | (tex8(addr + 1u) << 8u);
}

fn pal8(addr: u32) -> u32 {
    let a = addr & 0x1FFFFu;
    return (palettes[a >> 2u] >> ((a & 3u) * 8u)) & 0xFFu;
}

fn pal16(addr: u32) -> u32 {
    return pal8(addr) | (pal8(addr + 1u) << 8u);
}

// --- La lecture d'un texel (`texture::lookup`) ------------------------------------------------

fn wrap(c: i32, size: i32, repeat: bool, mirror: bool) -> i32 {
    if repeat {
        if mirror && (c & size) != 0 {
            return (size - 1) - (c & (size - 1));
        }
        return c & (size - 1);
    }
    return clamp(c, 0, size - 1);
}

fn mix15(c0: u32, c1: u32, k0: u32, k1: u32, shift: u32) -> u32 {
    let r = ((c0 & 0x001Fu) * k0 + (c1 & 0x001Fu) * k1) >> shift;
    let g = (((c0 & 0x03E0u) * k0 + (c1 & 0x03E0u) * k1) >> shift) & 0x03E0u;
    let b = (((c0 & 0x7C00u) * k0 + (c1 & 0x7C00u) * k1) >> shift) & 0x7C00u;
    return r | g | b;
}

// La couleur (15 bits) et l'opacité (0 à 31) du texel (s, t) : x et y du résultat.
fn lookup(tex_param: u32, tex_palette: u32, s_in: i32, t_in: i32) -> vec2<u32> {
    var addr = (tex_param & 0xFFFFu) << 3u;
    let width = 8 << ((tex_param >> 20u) & 7u);
    let height = 8 << ((tex_param >> 23u) & 7u);
    let s = wrap(s_in, width, (tex_param & (1u << 16u)) != 0u, (tex_param & (1u << 18u)) != 0u);
    let t = wrap(t_in, height, (tex_param & (1u << 17u)) != 0u, (tex_param & (1u << 19u)) != 0u);
    var alpha0 = 31u;
    if (tex_param & (1u << 29u)) != 0u {
        alpha0 = 0u;
    }
    let index = u32(t * width + s);
    switch (tex_param >> 26u) & 7u {
        case 1u: {
            let code = tex8(addr + index);
            return vec2<u32>(pal16((tex_palette << 4u) + ((code & 0x1Fu) << 1u)),
                             ((code >> 3u) & 0x1Cu) + (code >> 6u));
        }
        case 2u: {
            let code = (tex8(addr + (index >> 2u)) >> (u32(s & 3) << 1u)) & 3u;
            return vec2<u32>(pal16((tex_palette << 3u) + (code << 1u)), select(31u, alpha0, code == 0u));
        }
        case 3u: {
            let byte = tex8(addr + (index >> 1u));
            let code = select(byte & 0xFu, byte >> 4u, (s & 1) != 0);
            return vec2<u32>(pal16((tex_palette << 4u) + (code << 1u)), select(31u, alpha0, code == 0u));
        }
        case 4u: {
            let code = tex8(addr + index);
            return vec2<u32>(pal16((tex_palette << 4u) + (code << 1u)), select(31u, alpha0, code == 0u));
        }
        case 5u: {
            addr = addr + u32((t & 0x3FC) * (width >> 2u) + (s & 0x3FC)) + u32(t & 3);
            addr = addr & 0x7FFFFu;
            var slot1 = 0x20000u + ((addr & 0x1FFFCu) >> 1u);
            if addr >= 0x40000u {
                slot1 = slot1 + 0x10000u;
            }
            var code = 0u;
            if addr < 0x20000u || addr >= 0x40000u {
                code = tex8(addr) >> (2u * u32(s & 3));
            }
            let info = tex16(slot1);
            let base = (tex_palette << 4u) + ((info & 0x3FFFu) << 2u);
            let mode = info >> 14u;
            let c0 = pal16(base);
            let c1 = pal16(base + 2u);
            switch code & 3u {
                case 0u: { return vec2<u32>(c0, 31u); }
                case 1u: { return vec2<u32>(c1, 31u); }
                case 2u: {
                    if mode == 1u { return vec2<u32>(mix15(c0, c1, 1u, 1u, 1u), 31u); }
                    if mode == 3u { return vec2<u32>(mix15(c0, c1, 5u, 3u, 3u), 31u); }
                    return vec2<u32>(pal16(base + 4u), 31u);
                }
                default: {
                    if mode == 2u { return vec2<u32>(pal16(base + 6u), 31u); }
                    if mode == 3u { return vec2<u32>(mix15(c0, c1, 3u, 5u, 3u), 31u); }
                    return vec2<u32>(0u, 0u);
                }
            }
        }
        case 6u: {
            let code = tex8(addr + index);
            return vec2<u32>(pal16((tex_palette << 4u) + ((code & 7u) << 1u)), code >> 3u);
        }
        case 7u: {
            let color = tex16(addr + (index << 1u));
            return vec2<u32>(color, select(0u, 31u, (color & 0x8000u) != 0u));
        }
        default: {
            return vec2<u32>(0u, 0u);
        }
    }
}

// Un canal de 5 bits passé à 6 bits : (c << 1) + 1, 0 reste 0.
fn widen(c5: u32) -> u32 {
    let c = (c5 << 1u) & 0x3Eu;
    return select(0u, c + 1u, c != 0u);
}

fn rgb6(color: u32) -> vec3<u32> {
    return vec3<u32>(widen(color), widen(color >> 5u), widen(color >> 10u));
}

// --- Les textures lissées (réglage `smooth_textures`) -------------------------------------------

// La couleur (0 à 63 par canal) et l'opacité (0 à 31) au point `tex` (en texels), mêlées des quatre
// texels voisins selon leur distance. Un texel transparent ne donne pas sa couleur (sinon, un
// liseré autour des découpes).
fn smooth_texel(tex_param: u32, tex_palette: u32, tex: vec2<f32>) -> vec4<f32> {
    let at = tex - vec2<f32>(0.5);
    let corner = floor(at);
    let f = at - corner;
    var color = vec3<f32>(0.0);
    var alpha = 0.0;
    for (var k = 0; k < 4; k++) {
        let d = vec2<i32>(k & 1, k >> 1u);
        let texel = lookup(tex_param, tex_palette, i32(corner.x) + d.x, i32(corner.y) + d.y);
        let near = select(1.0 - f, f, d == vec2<i32>(1));
        let weight = near.x * near.y * f32(texel.y);
        color += vec3<f32>(rgb6(texel.x)) * weight;
        alpha += weight;
    }
    if alpha > 0.0 {
        color /= alpha;
    }
    // Une découpe (tout ou rien) le reste : seuls les formats translucides (1 et 6) ont des
    // opacités entre les deux.
    let format = (tex_param >> 26u) & 7u;
    if format != 1u && format != 6u {
        alpha = select(0.0, 31.0, alpha >= 15.5);
    }
    return vec4<f32>(color, alpha);
}

// Le pixel de `fs_main`, sa texture lissée : les mêmes mélanges, sans arrondir (des marches se
// verraient dans les dégradés).
fn smooth_pixel(in: VertexOut) -> vec4<f32> {
    let attr = in.params.z;
    let poly_alpha = f32((attr >> 16u) & 0x1Fu);
    let v = clamp(in.color, vec3<f32>(0.0), vec3<f32>(63.0));
    let texel = smooth_texel(in.params.x, in.params.y, in.tex / 16.0);
    // (La puce tronque : un demi-cran de moins en moyenne, pour la même clarté qu'elle.)
    let product = (texel.rgb * (v + 1.0) + v) / 64.0 - 0.5;
    var rgb = clamp(product, vec3<f32>(0.0), vec3<f32>(63.0));
    var alpha = texel.a * poly_alpha / 31.0;
    if ((attr >> 4u) & 1u) != 0u {
        // Decal.
        rgb = mix(v, texel.rgb, texel.a / 31.0);
        alpha = poly_alpha;
    }
    if poly_alpha == 0.0 {
        alpha = 31.0;
    }
    return vec4<f32>(rgb, alpha);
}

// --- La couleur d'un pixel (`pixel::Shading::render_pixel`) -----------------------------------

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    let tex_param = in.params.x;
    let attr = in.params.z;
    let mode = (attr >> 4u) & 3u;
    let poly_alpha = (attr >> 16u) & 0x1Fu;
    let v = vec3<u32>(clamp(in.color, vec3<f32>(0.0), vec3<f32>(63.0)));
    var rgb = v;
    var alpha = poly_alpha;
    // décision : le mode toon (2) n'est jamais employé par CRA (EXP-075) ; il est dessiné en
    // modulation.
    if (frame.disp3dcnt & 1u) != 0u && ((tex_param >> 26u) & 7u) != 0u {
        if frame.smooth_textures != 0u {
            let pixel = smooth_pixel(in);
            if pixel.a <= 0.0 {
                discard;
            }
            let a = pixel.a / 31.0;
            return vec4<f32>(pixel.rgb / 63.0 * a, a);
        }
        // La coordonnée de texel : la fraction jetée, comme `s >> 4`.
        let texel = lookup(tex_param, in.params.y, i32(floor(in.tex.x / 16.0)), i32(floor(in.tex.y / 16.0)));
        let tc = rgb6(texel.x);
        let ta = texel.y;
        if (mode & 1u) != 0u {
            // Decal.
            if ta == 31u {
                rgb = tc;
            } else if ta != 0u {
                rgb = (tc * ta + v * (31u - ta)) >> vec3<u32>(5u);
            }
        } else {
            // Modulation.
            rgb = ((tc + vec3<u32>(1u)) * (v + vec3<u32>(1u)) - vec3<u32>(1u)) >> vec3<u32>(6u);
            alpha = ((ta + 1u) * (poly_alpha + 1u) - 1u) >> 5u;
        }
    }
    if poly_alpha == 0u {
        alpha = 31u;
    }
    // Le test alpha de la puce, référence 0 : un pixel d'opacité nulle n'est pas dessiné.
    if alpha == 0u {
        discard;
    }
    // La couleur rendue prémultipliée par son opacité : la carte graphique mélange alors comme
    // la puce sur un pixel déjà dessiné, et laisse le pixel tel quel sur le vide (opacité 0).
    let a = f32(alpha) / 31.0;
    return vec4<f32>(vec3<f32>(rgb) / 63.0 * a, a);
}

// --- Le triangle plein écran du pochoir -------------------------------------------------------

@vertex
fn vs_full(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let x = f32((i << 1u) & 2u) * 2.0 - 1.0;
    let y = f32(i & 2u) * 2.0 - 1.0;
    return vec4<f32>(x, y, 0.0, 1.0);
}

@fragment
fn fs_none() -> @location(0) vec4<f32> {
    return vec4<f32>(0.0);
}
