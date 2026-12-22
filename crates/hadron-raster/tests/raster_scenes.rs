//! Petites scènes construites à la main : pour chacune, les pixels attendus sont déduits des
//! règles (écrites dans les commentaires), puis comparés au dessin.
//!
//! Image : on pose sur l'écran vide un carré, un triangle, un carré texturé, des carrés
//! transparents… et on vérifie pixel par pixel ce que la puce imitée doit en faire.

use std::collections::BTreeSet;

use hadron_raster::polygon::{Attributes, Polygon, Vertex, final_color};
use hadron_raster::render::{HEIGHT, Image, Renderer, Scene, WIDTH, sort_for_drawing};
use hadron_raster::texture::{PALETTE_SIZE, TEXTURE_SIZE, TextureMemory};

/// Un pixel de couleur 6 bits et d'alpha 5 bits, sous la forme de l'image.
fn rgba(r: u32, g: u32, b: u32, a: u32) -> u32 {
    r | (g << 8) | (b << 16) | (a << 24)
}

/// Un coin à la place (x, y), de couleur 5 bits `c`, de coordonnées de texture `tex` (12.4),
/// de profondeur `z` et de w normalisé 0x1000 (le même partout : interpolation linéaire).
fn corner(x: i32, y: i32, c: [i32; 3], tex: [i16; 2], z: i32) -> Vertex {
    Vertex {
        x,
        y,
        color: c.map(final_color),
        tex,
        z,
        w: 0x1000,
    }
}

/// Un carré de (x0, y0) à (x1, y1), vu de face (coins dans le sens de la puce : haut gauche,
/// bas gauche, bas droit, haut droit), d'une couleur, avec la texture entière en coordonnées.
fn square(rect: [i32; 4], c: [i32; 3], z: i32, a: Attributes) -> Polygon {
    let [x0, y0, x1, y1] = rect;
    let (s1, t1) = (((x1 - x0) << 4) as i16, ((y1 - y0) << 4) as i16);
    Polygon::new(
        a,
        vec![
            corner(x0, y0, c, [0, 0], z),
            corner(x0, y1, c, [0, t1], z),
            corner(x1, y1, c, [s1, t1], z),
            corner(x1, y0, c, [s1, 0], z),
        ],
        false,
    )
}

/// Les réglages d'un polygone opaque (alpha 31), numéro `id`, vu de face.
fn opaque(id: u32) -> Attributes {
    Attributes {
        attr: (31 << 16) | (id << 24),
        facing_view: true,
        w_buffer: true,
        ..Attributes::default()
    }
}

/// Les pixels de l'image différents de `background`.
fn covered(image: &Image, background: u32) -> BTreeSet<(usize, usize)> {
    let mut set = BTreeSet::new();
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            if image.pixel(x, y) != background {
                set.insert((x, y));
            }
        }
    }
    set
}

struct Memory {
    texture: Vec<u8>,
    palette: Vec<u8>,
}

impl Memory {
    fn empty() -> Self {
        Self {
            texture: vec![0; TEXTURE_SIZE],
            palette: vec![0; PALETTE_SIZE],
        }
    }

    fn view(&self) -> TextureMemory<'_> {
        TextureMemory::new(&self.texture, &self.palette).expect("tailles")
    }
}

/// Le dessin des polygones donnés dans l'ordre d'envoi, triés comme la puce.
fn draw(polygons: &[Polygon], mem: &Memory, setup: impl FnOnce(&mut Scene)) -> Image {
    let order = sort_for_drawing(polygons, false);
    let drawn: Vec<Polygon> = order.iter().map(|&i| polygons[i].clone()).collect();
    let mut scene = Scene::new(&drawn, mem.view());
    // Fond : noir, alpha 0, profondeur la plus lointaine (CLEAR_DEPTH = 0x7FFF).
    scene.clear_color = 0;
    setup(&mut scene);
    Renderer::new().render(&scene).image
}

const WHITE: u32 = 63 | (63 << 8) | (63 << 16) | (31 << 24);

/// Un carré de 10 à 20 : les deux bords sont verticaux. Le bord droit vertical recule d'un
/// pixel ; le bas (y = 20) n'est pas dessiné (un polygone couvre de son haut compris à son bas
/// exclu). D'où 10 × 10 pixels, x et y de 10 à 19.
#[test]
fn square_covers_ten_by_ten() {
    let mem = Memory::empty();
    let p = square([10, 10, 20, 20], [31, 31, 31], 0x1000, opaque(0));
    let image = draw(&[p], &mem, |_| {});
    let expected: BTreeSet<_> = (10..20)
        .flat_map(|y| (10..20).map(move |x| (x, y)))
        .collect();
    assert_eq!(covered(&image, 0), expected);
    assert_eq!(image.pixel(10, 10), WHITE);
}

/// Un triangle : bord gauche vertical (10, 10) → (10, 20), bord droit à 45° (10, 10) →
/// (20, 20) (pente exactement 1). Sur la ligne y, le bord droit est en x = y (de 10 à 19).
/// Sans anticrénelage, les pixels du bord droit d'une pente ≤ 1 ne sont pas remplis, ceux du
/// bord gauche (vertical) toujours : la ligne y couvre x = 10 … y − 1, sauf la ligne 10 où le
/// pixel du bord gauche (x = 10) est seul. Total : 1 + (1 + 2 + … + 9) = 46.
#[test]
fn triangle_follows_the_fill_rules() {
    let mem = Memory::empty();
    let c = [31, 31, 31];
    let p = Polygon::new(
        opaque(0),
        vec![
            corner(10, 10, c, [0, 0], 0x1000),
            corner(10, 20, c, [0, 0], 0x1000),
            corner(20, 20, c, [0, 0], 0x1000),
        ],
        false,
    );
    let image = draw(&[p], &mem, |_| {});
    let mut expected = BTreeSet::from([(10, 10)]);
    for y in 11..20 {
        for x in 10..y {
            expected.insert((x, y));
        }
    }
    let got = covered(&image, 0);
    assert_eq!(got.len(), 46);
    assert_eq!(got, expected);
}

/// Le même triangle vu de dos, coins donnés dans l'autre sens : même couverture (la gauche
/// suit alors les coins à rebours).
#[test]
fn back_facing_triangle_walks_the_other_way() {
    let mem = Memory::empty();
    let c = [31, 31, 31];
    let mut a = opaque(0);
    a.facing_view = false;
    let p = Polygon::new(
        a,
        vec![
            corner(10, 10, c, [0, 0], 0x1000),
            corner(20, 20, c, [0, 0], 0x1000),
            corner(10, 20, c, [0, 0], 0x1000),
        ],
        false,
    );
    let image = draw(&[p], &mem, |_| {});
    assert_eq!(covered(&image, 0).len(), 46);
}

/// Un carré de 8 × 8 texturé (couleur directe), coordonnées de texture de 0 à 8 texels : les
/// w égaux rendent l'interpolation linéaire et exacte ; le pixel (10 + i, 10 + j) montre le
/// texel (i, j). Un sommet blanc en modulation laisse la couleur du texel telle quelle. Un
/// texel transparent (bit 15 à 0) donne un alpha 0, refusé par le test alpha : le fond reste.
#[test]
fn textured_square_shows_its_texels() {
    let mut mem = Memory::empty();
    for j in 0..8u16 {
        for i in 0..8u16 {
            // Rouge = i, vert = j, opaque sauf le texel (3, 5).
            let opaque = if (i, j) == (3, 5) { 0 } else { 0x8000 };
            let texel = opaque | i | (j << 5);
            let at = usize::from(j * 8 + i) * 2;
            mem.texture[at..at + 2].copy_from_slice(&texel.to_le_bytes());
        }
    }
    let mut a = opaque(0);
    a.tex_param = 7 << 26; // couleur directe, 8 × 8, adresse 0
    let p = square([10, 10, 18, 18], [31, 31, 31], 0x1000, a);
    let image = draw(&[p], &mem, |s| s.disp3dcnt = 1);
    let six = |c: u32| if c == 0 { 0 } else { (c << 1) + 1 };
    for j in 0..8 {
        for i in 0..8 {
            let want = if (i, j) == (3, 5) {
                0
            } else {
                rgba(six(i as u32), six(j as u32), 0, 31)
            };
            assert_eq!(image.pixel(10 + i, 10 + j), want, "texel ({i}, {j})");
        }
    }
}

/// Transparence : un carré rouge opaque, puis un carré bleu d'alpha 15 envoyé avant lui (le
/// tri met les translucides après les opaques). Avec le mélange alpha, là où ils se
/// recouvrent : `(src · 16 + dst · 16) >> 5` → rouge 31, bleu 31 ; alpha gardé 31. Ailleurs,
/// le bleu sur le fond d'alpha 0 passe tel quel (alpha 15).
#[test]
fn translucent_square_blends_over_opaque() {
    let mem = Memory::empty();
    let red = square([10, 10, 20, 20], [31, 0, 0], 0x2000, opaque(0));
    let mut a = opaque(1);
    a.attr = (15 << 16) | (1 << 24);
    let blue = square([15, 10, 25, 20], [0, 0, 31], 0x1000, a);
    assert!(blue.translucent);
    let image = draw(&[blue, red], &mem, |s| s.disp3dcnt = 1 << 3);
    assert_eq!(image.pixel(12, 12), rgba(63, 0, 0, 31));
    assert_eq!(image.pixel(17, 12), rgba(31, 0, 31, 31));
    assert_eq!(image.pixel(22, 12), rgba(0, 0, 63, 15));
}

/// Deux translucides du même numéro de polygone l'un sur l'autre : le second n'est pas
/// dessiné là où le premier l'a été (règle des numéros translucides).
#[test]
fn same_translucent_id_is_drawn_once() {
    let mem = Memory::empty();
    let mut a = opaque(5);
    a.attr = (15 << 16) | (5 << 24);
    let first = square([10, 10, 20, 20], [0, 0, 31], 0x1000, a);
    let second = square([10, 10, 20, 20], [31, 0, 0], 0x0800, a);
    let image = draw(&[first.clone(), second], &mem, |s| s.disp3dcnt = 1 << 3);
    let alone = draw(&[first], &mem, |s| s.disp3dcnt = 1 << 3);
    assert_eq!(image.pixel(15, 15), alone.pixel(15, 15));
    // Avec un autre numéro, le second se mélange.
    let mut b = a;
    b.attr = (15 << 16) | (6 << 24);
    let other = square([10, 10, 20, 20], [31, 0, 0], 0x0800, b);
    let first = square([10, 10, 20, 20], [0, 0, 31], 0x1000, a);
    let image = draw(&[first, other], &mem, |s| s.disp3dcnt = 1 << 3);
    assert_ne!(image.pixel(15, 15), alone.pixel(15, 15));
}

/// Profondeur : le carré proche (z plus petit) dessiné en premier n'est pas recouvert par le
/// lointain ; à profondeur égale, le second polygone vu de face ne passe pas (strictement
/// devant), sauf sur un pixel opaque vu de dos (« inférieur ou égal »).
#[test]
fn depth_test_keeps_the_nearest() {
    let mem = Memory::empty();
    let near = square([10, 10, 20, 20], [31, 0, 0], 0x1000, opaque(0));
    let far = square([10, 10, 20, 20], [0, 31, 0], 0x2000, opaque(1));
    let image = draw(&[near.clone(), far], &mem, |_| {});
    assert_eq!(image.pixel(15, 15), rgba(63, 0, 0, 31));

    let same = square([10, 10, 20, 20], [0, 31, 0], 0x1000, opaque(1));
    let image = draw(&[near, same.clone()], &mem, |_| {});
    assert_eq!(image.pixel(15, 15), rgba(63, 0, 0, 31));

    let mut back = opaque(0);
    back.facing_view = false;
    let c = [31, 0, 0];
    // Vu de dos : coins dans l'autre sens.
    let behind = Polygon::new(
        back,
        vec![
            corner(10, 10, c, [0, 0], 0x1000),
            corner(20, 10, c, [0, 0], 0x1000),
            corner(20, 20, c, [0, 0], 0x1000),
            corner(10, 20, c, [0, 0], 0x1000),
        ],
        false,
    );
    let image = draw(&[behind, same], &mem, |_| {});
    assert_eq!(image.pixel(15, 15), rgba(0, 63, 0, 31));
}

/// Contour : les pixels de bord du carré (premières et dernières lignes et colonnes), plus
/// proches que le fond d'un autre numéro, prennent la couleur de contour du groupe 0 ;
/// l'intérieur garde sa couleur. 100 − 64 = 36 pixels de contour.
#[test]
fn edge_marking_outlines_the_square() {
    let mem = Memory::empty();
    let p = square([10, 10, 20, 20], [31, 31, 31], 0x1000, opaque(0));
    let image = draw(&[p], &mem, |s| {
        s.disp3dcnt = 1 << 5;
        s.edge_colors[0] = 31 << 5; // vert
        // Le fond porte le numéro 63 (un fond du numéro 0 ne ferait aucun contour).
        s.clear_color = 0x3F00_0000;
    });
    let green = rgba(0, 63, 0, 31);
    let mut outline = 0;
    for y in 10..20 {
        for x in 10..20 {
            let border = x == 10 || x == 19 || y == 10 || y == 19;
            let want = if border { green } else { WHITE };
            assert_eq!(image.pixel(x, y), want, "({x}, {y})");
            outline += usize::from(border);
        }
    }
    assert_eq!(outline, 36);
}

/// Brouillard : table pleine (127 partout → densité comptée 128) : le pixel du polygone (bit
/// 15) prend entièrement la couleur et l'alpha du brouillard.
#[test]
fn full_fog_replaces_the_color() {
    let mem = Memory::empty();
    let mut a = opaque(0);
    a.attr |= 1 << 15;
    let p = square([10, 10, 20, 20], [31, 31, 31], 0x1000, a);
    let image = draw(&[p], &mem, |s| {
        s.disp3dcnt = 1 << 7;
        s.fog_table = [127; 32];
        s.fog_color = 31 | (20 << 16); // rouge, alpha 20
    });
    assert_eq!(image.pixel(15, 15), rgba(63, 0, 0, 20));
    // Le fond, sans le bit de brouillard, n'est pas touché.
    assert_eq!(image.pixel(5, 5), 0);
}

/// Anticrénelage : l'intérieur d'un triangle est le même qu'avant ; ses pixels de bord penché
/// sont en partie couverts, donc fondus avec le fond : ni blancs ni noirs.
#[test]
fn antialiasing_softens_slanted_edges() {
    let mem = Memory::empty();
    let c = [31, 31, 31];
    let p = Polygon::new(
        opaque(0),
        vec![
            corner(10, 10, c, [0, 0], 0x1000),
            corner(10, 30, c, [0, 0], 0x1000),
            corner(17, 30, c, [0, 0], 0x1000),
        ],
        false,
    );
    let plain = draw(std::slice::from_ref(&p), &mem, |_| {});
    let soft = draw(&[p], &mem, |s| {
        s.disp3dcnt = 1 << 4;
        s.clear_color = 31 << 16; // fond noir opaque, pour que le mélange se voie
    });
    // Intérieur : identique.
    assert_eq!(soft.pixel(11, 25), plain.pixel(11, 25));
    let partial = (10..20)
        .flat_map(|y| (10..20).map(move |x| (x, y)))
        .filter(|&(x, y)| {
            let p = soft.pixel(x, y) & 0x3F;
            p != 0 && p != 63
        })
        .count();
    assert!(partial > 0, "des pixels de bord adoucis");
}

/// Un polygone dégénéré (w nul) n'est pas dessiné ; un polygone d'une seule ligne l'est, sur
/// cette ligne.
#[test]
fn degenerate_and_flat_polygons() {
    let mem = Memory::empty();
    let c = [31, 31, 31];
    let tri = |y2| {
        vec![
            corner(10, 10, c, [0, 0], 0x1000),
            corner(10, y2, c, [0, 0], 0x1000),
            corner(20, y2, c, [0, 0], 0x1000),
        ]
    };
    let dead = Polygon::new(opaque(0), tri(20), true);
    assert!(covered(&draw(&[dead], &mem, |_| {}), 0).is_empty());
    let flat = Polygon::new(opaque(0), tri(10), false);
    let got = covered(&draw(&[flat], &mem, |_| {}), 0);
    assert!(!got.is_empty());
    assert!(got.iter().all(|&(_, y)| y == 10));
}

/// La sortie en RGBA 8 bits : `(v << 2) | (v >> 4)` par canal (63 → 255, 31 → 125).
#[test]
fn rgba8_like_the_captures() {
    let image = Image {
        pixels: vec![rgba(63, 31, 0, 31); WIDTH * HEIGHT],
    };
    assert_eq!(&image.to_rgba8()[..4], &[255, 125, 0, 255]);
}
