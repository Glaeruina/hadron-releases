// Le « shader » du Robo : deux petits programmes exécutés par la carte graphique.
//
// - `vs_main` (sommets) : appelé une fois par sommet ; dit où il tombe à l'écran.
// - `fs_main` (fragments) : appelé une fois par pixel couvert par un triangle ; dit sa couleur.
//
// Entre les deux, la carte « remplit » chaque triangle et mélange les valeurs des trois
// sommets (ici la coordonnée de texture) pour chaque pixel.

// Groupe 0 : la caméra et les os, les mêmes pour tout le Robo.
struct Camera {
    // Emmène un point du monde dans l'espace de l'écran (« clip space »).
    view_proj: mat4x4<f32>,
    // L'aspect du Robo (EXP-032, provisoire en attendant l'éclairage de la DS, Phase 9) :
    // `tint` multiplie la couleur de la texture ; si `solid.w` vaut 1, la texture est
    // remplacée par la couleur pleine `solid.rgb`, ombrée face par face (la dorure).
    tint: vec4<f32>,
    solid: vec4<f32>,
}
@group(0) @binding(0) var<uniform> camera: Camera;
// Une matrice par os : emmène un sommet de sa pose de repos à sa pose animée.
@group(0) @binding(1) var<storage, read> joints: array<mat4x4<f32>>;

// Groupe 1 : l'image du morceau dessiné, et la façon de la lire (au plus proche, bords).
@group(1) @binding(0) var image: texture_2d<f32>;
@group(1) @binding(1) var image_sampler: sampler;

// Ce que contient un sommet dans le tampon (voir `VERTEX_ATTRIBUTES` côté Rust).
struct VertexIn {
    @location(0) position: vec3<f32>,
    @location(1) uv: vec2<f32>,
    // L'os que ce sommet suit (à 100 % : un seul os par sommet dans les Robos).
    @location(2) joint: u32,
}

// Ce que le programme de sommets transmet au programme de pixels.
struct VertexOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
    // La position animée dans le repère du modèle : ses dérivées donnent la face.
    @location(1) local: vec3<f32>,
}

@vertex
fn vs_main(v: VertexIn) -> VertexOut {
    var out: VertexOut;
    // D'abord l'os (repos → animé), puis la caméra (monde → écran).
    let animated = joints[v.joint] * vec4<f32>(v.position, 1.0);
    out.clip = camera.view_proj * animated;
    out.uv = v.uv;
    out.local = animated.xyz;
    return out;
}

// Une lumière fixe dans le repère du modèle, pour l'ombrage provisoire de la dorure.
const SOLID_LIGHT: vec3<f32> = vec3<f32>(-0.40, 0.80, 0.45);

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    // La dorure : textures détachées, couleur pleine. La normale de la face vient des
    // dérivées de la position d'un pixel à l'autre (deux arêtes de la face, produit
    // vectoriel) ; l'ombrage garde une part fixe pour qu'aucune face ne soit noire.
    if camera.solid.w > 0.5 {
        let n = normalize(cross(dpdx(in.local), dpdy(in.local)));
        let shade = 0.22 + 0.95 * abs(dot(n, normalize(SOLID_LIGHT)));
        return vec4<f32>(camera.solid.rgb * shade, 1.0);
    }
    let color = textureSample(image, image_sampler, in.uv);
    // Les trous des textures (opacité nulle) ne sont pas dessinés du tout : ni couleur, ni
    // profondeur. Règle exacte de la DS pour les opacités intermédiaires : à vérifier.
    if color.a < 1.0 / 64.0 {
        discard;
    }
    return vec4<f32>(color.rgb * camera.tint.rgb, color.a);
}
