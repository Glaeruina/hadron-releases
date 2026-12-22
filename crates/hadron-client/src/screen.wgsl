// L'agrandissement : recopie la petite image 256 × 192 sur toute la zone d'affichage.
//
// Pas de tampon de sommets : un seul grand triangle, dont les 3 sommets sont calculés à
// partir de leur numéro (0, 1, 2). Il déborde de l'écran et couvre donc tout le rectangle
// visible (la carte coupe ce qui dépasse) :
//
//   (-1, 3)
//      |\
//      |  \
//      |----\      <- le rectangle visible va de (-1, -1) à (1, 1)
//      |    | \
//      +----+---+
//   (-1,-1)    (3, -1)

@group(0) @binding(0) var image: texture_2d<f32>;
@group(0) @binding(1) var image_sampler: sampler;

struct VertexOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> VertexOut {
    // Sommet 0 : (0, 0) ; sommet 1 : (2, 0) ; sommet 2 : (0, 2).
    let x = f32((index << 1u) & 2u);
    let y = f32(index & 2u);
    var out: VertexOut;
    out.clip = vec4<f32>(x * 2.0 - 1.0, y * 2.0 - 1.0, 0.0, 1.0);
    // Coordonnée dans l'image : (0, 0) en haut à gauche, (1, 1) en bas à droite.
    out.uv = vec2<f32>(x, 1.0 - y);
    return out;
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    // Échantillonneur « au plus proche » : chaque pixel de la fenêtre prend la couleur du
    // pixel DS sous lui, sans mélange (de gros pixels nets).
    return textureSample(image, image_sampler, in.uv);
}

// La feuille du HUD : plus fine que l'image DS, elle n'est pourtant presque jamais à la taille de la
// fenêtre (1 368 pixels étirés sur 2 560). Lue lissée, tout y devient flou. Ici, deux pixels voisins
// ne se mêlent que sur un pixel de la fenêtre, à leur frontière (avec l'échantillonneur lissé).
@fragment
fn fs_net(in: VertexOut) -> @location(0) vec4<f32> {
    let size = vec2<f32>(textureDimensions(image));
    let at = in.uv * size;
    let seam = floor(at + 0.5);
    let step = clamp(fwidth(at), vec2<f32>(0.0001), vec2<f32>(1.0));
    let near = clamp((at - seam) / step, vec2<f32>(-0.5), vec2<f32>(0.5));
    return textureSample(image, image_sampler, (seam + near) / size);
}
