//! Les polygones tels que la puce les range avant de les dessiner `[DS]`.
//!
//! Image : la puce géométrique a fini son travail ; chaque polygone est une petite fiche. Sur
//! la fiche : ses coins (place à l'écran, couleur, coordonnées de texture, profondeur, w), ses
//! réglages (`POLYGON_ATTR`, la texture, la palette), et quelques renseignements que la puce
//! calcule une fois pour toutes en rangeant la fiche : le coin le plus haut et le plus bas,
//! « est-il transparent ? », « est-ce une ombre ? », et une clé de tri qui décide de l'ordre
//! du dessin.
//!
//! Règles `[DS][SOURCE melonDS]` (copie de BizHawk 2.11.1, `GPU3D::SubmitPolygon` et la
//! structure `Polygon`), écrites en nos mots ; ADR-0012 (code dérivé de melonDS).

/// Le plus grand nombre de coins d'un polygone : un quadrilatère coupé par les six plans du
/// volume de vue en garde au plus 10 `[DS][SOURCE melonDS]`.
pub const MAX_VERTICES: usize = 10;

/// Un coin de polygone, sous la forme que le dessin emploie.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Vertex {
    /// La place à l'écran : x de 0 à 511, y de 0 à 255, 0 en haut ([`crate::screen::place`]).
    pub x: i32,
    pub y: i32,
    /// La couleur sous la forme interne du dessin (`FinalColor`, 9 bits par canal :
    /// [`final_color`]).
    pub color: [i32; 3],
    /// Les coordonnées de texture s et t, en texels avec 4 bits de fraction (12.4).
    pub tex: [i16; 2],
    /// La profondeur rangée dans le tampon (24 bits) et le w ramené à 16 bits, propres au
    /// polygone ([`crate::screen::depths`]) : un sommet partagé par deux polygones d'une bande
    /// peut avoir un w normalisé différent dans chacun.
    pub z: i32,
    pub w: i32,
}

/// La couleur d'un canal sous la forme interne du dessin, à partir de sa valeur sur 5 bits
/// (le `Color >> 12` de melonDS, la couleur des sommets gardant 12 bits de fraction).
///
/// Image : on étire 0 … 31 sur 0 … 511 pour que l'interpolation garde de la précision ; le
/// noir reste exactement 0, les autres valeurs reçoivent `0xF` dans leurs bits bas (un « demi »
/// de plus). Règle : `(c << 4) + 0xF` si c ≠ 0, sinon 0 `[DS][SOURCE melonDS]`.
pub fn final_color(c5: i32) -> i32 {
    if c5 != 0 { (c5 << 4) + 0xF } else { 0 }
}

/// Les réglages qui accompagnent un polygone, tels que la puce les avait au moment de le
/// ranger.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Attributes {
    /// `POLYGON_ATTR` : lampes (bits 0 à 3), mode (4 et 5 : modulation, decal, toon, ombre),
    /// faces dessinées (6, 7), mise à jour de la profondeur par les translucides (11), coupe
    /// au plan lointain (12), points (13), profondeur égale (14), brouillard (15), alpha (16
    /// à 20), numéro du polygone (24 à 29).
    pub attr: u32,
    /// `TEXIMAGE_PARAM` : adresse (bits 0 à 15, par pas de 8 octets), répétition (16, 17),
    /// miroir (18, 19), largeur et hauteur (20 à 25), format (26 à 28), couleur 0 transparente
    /// (29).
    pub tex_param: u32,
    /// `PLTT_BASE` : adresse de la palette (par pas de 16 octets, de 8 pour 4 couleurs).
    pub tex_palette: u32,
    /// La face vue est la face avant (sens des coins à l'écran).
    pub facing_view: bool,
    /// La profondeur suit w (bit 1 de `SWAP_BUFFERS` au moment du rangement ; CRA l'emploie).
    pub w_buffer: bool,
}

/// Un coin avant sa pose à l'écran : la position après la matrice de découpe, la couleur sur
/// 5 bits par canal, les coordonnées de texture.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Corner {
    pub clip: [i32; 4],
    pub color: [i32; 3],
    pub tex: [i16; 2],
}

/// Un polygone rangé, prêt à dessiner.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Polygon {
    /// Les coins, dans l'ordre de la puce (3 à [`MAX_VERTICES`]).
    pub vertices: Vec<Vertex>,
    pub attr: u32,
    pub tex_param: u32,
    pub tex_palette: u32,
    pub facing_view: bool,
    pub w_buffer: bool,
    /// Transparent : format de texture A3I5 ou A5I3, ou alpha du polygone entre 1 et 30.
    pub translucent: bool,
    /// Masque d'ombre (mode 3, numéro 0) et ombre (mode 3, autre numéro).
    pub shadow_mask: bool,
    pub shadow: bool,
    /// Jamais dessiné : un w nul, ou un bas sous la ligne 192.
    pub degenerate: bool,
    /// Le coin le plus haut (le premier trouvé) et le plus bas (le plus à droite à égalité).
    pub v_top: usize,
    pub v_bottom: usize,
    pub y_top: i32,
    pub y_bottom: i32,
    pub x_top: i32,
    pub x_bottom: i32,
    /// La clé de tri : `(bas << 8) | haut`, plus `0x10000` pour un translucide.
    pub sort_key: u32,
}

impl Polygon {
    /// Le polygone tel que la puce le range (`SubmitPolygon`), à partir de ses coins déjà
    /// posés à l'écran et de ses réglages ; `zero_w` : l'un des coins avait un w nul après la
    /// matrice de découpe (32 bits entiers), ce qui rend le polygone dégénéré.
    ///
    /// Étapes `[DS][SOURCE melonDS]` :
    /// - transparent si le format de texture est 1 (A3I5) ou 6 (A5I3), ou si l'alpha du
    ///   polygone est entre 1 et 30 ;
    /// - masque d'ombre si `attr & 0x3F000030 == 0x30`, ombre si le mode est 3 sans être un
    ///   masque ;
    /// - le haut : le premier coin de plus petit y (départ à y = 192, x = 256) ; le bas : le
    ///   coin de plus grand y, le plus à droite à égalité (départ à y = 0, x = 0) ;
    /// - dégénéré si w nul ou si le bas dépasse 192 ;
    /// - clé de tri `(bas << 8) | haut`, plus `0x10000` s'il est transparent.
    ///
    /// Moins de 3 coins (la puce n'en range pas) : marqué dégénéré par prudence (notre garde).
    pub fn new(a: Attributes, vertices: Vec<Vertex>, zero_w: bool) -> Self {
        let tex_format = (a.tex_param >> 26) & 0x7;
        let alpha = (a.attr >> 16) & 0x1F;
        let translucent = tex_format == 1 || tex_format == 6 || (alpha > 0 && alpha < 31);
        let shadow_mask = a.attr & 0x3F00_0030 == 0x0000_0030;
        let shadow = a.attr & 0x30 == 0x30 && !shadow_mask;

        let (mut v_top, mut v_bottom) = (0, 0);
        let (mut y_top, mut y_bottom) = (192, 0);
        let (mut x_top, mut x_bottom) = (256, 0);
        for (i, v) in vertices.iter().enumerate() {
            if v.y < y_top {
                (x_top, y_top, v_top) = (v.x, v.y, i);
            }
            if v.y > y_bottom || (v.y == y_bottom && v.x > x_bottom) {
                (x_bottom, y_bottom, v_bottom) = (v.x, v.y, i);
            }
        }
        // Un polygone de 2 coins (une bande coupée au plan lointain, `clip_polygon`) est
        // dessiné, en trait `[DS][SOURCE melonDS ; CONFIRMÉ EXP-067 G6]` ; moins de 2 coins
        // ne se produit pas (garde).
        let degenerate = zero_w || y_bottom > 192 || vertices.len() < 2;
        let mut sort_key = ((y_bottom as u32) << 8) | y_top as u32;
        if translucent {
            sort_key |= 0x10000;
        }
        Self {
            vertices,
            attr: a.attr,
            tex_param: a.tex_param,
            tex_palette: a.tex_palette,
            facing_view: a.facing_view,
            w_buffer: a.w_buffer,
            translucent,
            shadow_mask,
            shadow,
            degenerate,
            v_top,
            v_bottom,
            y_top,
            y_bottom,
            x_top,
            x_bottom,
            sort_key,
        }
    }

    /// L'alpha du polygone (bits 16 à 20 de `POLYGON_ATTR`) ; 0 = fil de fer.
    pub fn alpha(&self) -> u32 {
        (self.attr >> 16) & 0x1F
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vertex(x: i32, y: i32) -> Vertex {
        Vertex {
            x,
            y,
            ..Vertex::default()
        }
    }

    #[test]
    fn final_color_stretches_five_bits() {
        assert_eq!(final_color(0), 0);
        assert_eq!(final_color(1), 0x1F);
        assert_eq!(final_color(31), 0x1FF);
    }

    #[test]
    fn top_and_bottom() {
        let a = Attributes {
            attr: 0x001F_0000,
            ..Attributes::default()
        };
        // Deux coins en bas à égalité : le bas est le plus à droite.
        let p = Polygon::new(
            a,
            vec![vertex(5, 3), vertex(2, 9), vertex(8, 9), vertex(7, 3)],
            false,
        );
        assert_eq!((p.v_top, p.y_top, p.x_top), (0, 3, 5));
        assert_eq!((p.v_bottom, p.y_bottom, p.x_bottom), (2, 9, 8));
        assert_eq!(p.sort_key, (9 << 8) | 3);
        assert!(!p.translucent && !p.degenerate);
    }

    #[test]
    fn translucency_and_shadows() {
        let tri = || vec![vertex(0, 0), vertex(0, 4), vertex(4, 4)];
        let with = |attr, tex_param| {
            Polygon::new(
                Attributes {
                    attr,
                    tex_param,
                    ..Attributes::default()
                },
                tri(),
                false,
            )
        };
        assert!(with(0x000F_0000, 0).translucent);
        assert!(with(0x001F_0000, 1 << 26).translucent);
        assert!(!with(0x001F_0000, 7 << 26).translucent);
        assert!(!with(0, 0).translucent, "alpha 0 = fil de fer, opaque");
        let mask = with(0x000F_0030, 0);
        assert!(mask.shadow_mask && !mask.shadow);
        let shadow = with(0x010F_0030, 0);
        assert!(shadow.shadow && !shadow.shadow_mask);
        assert_eq!(shadow.sort_key & 0x10000, 0x10000);
    }

    #[test]
    fn degenerate_polygons() {
        let a = Attributes::default();
        assert!(Polygon::new(a, vec![vertex(0, 0), vertex(0, 4), vertex(4, 4)], true).degenerate);
        assert!(
            Polygon::new(a, vec![vertex(0, 0), vertex(0, 193), vertex(4, 4)], false).degenerate
        );
        assert!(
            !Polygon::new(a, vec![vertex(0, 0), vertex(0, 192), vertex(4, 4)], false).degenerate
        );
    }
}
