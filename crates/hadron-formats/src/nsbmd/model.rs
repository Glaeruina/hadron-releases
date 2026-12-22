//! Le bloc `MDL0` d'un NSBMD : les modèles, leur en-tête et leurs os.
//!
//! Sous-module de `nsbmd`. Les outils du conteneur Nitro (`Dict`, `read_at`…) sont dans
//! le module `nitro`, partagé avec les animations.
//!
//! Les nombres à virgule sont en **virgule fixe** [DS][SOURCE GBATEK] : un entier qui
//! compte des 4 096ᵉ. `4096` veut dire 1,0 ; `-2048` veut dire -0,5. On garde l'entier
//! exact, et `fx_to_f32` le convertit pour l'affichage.
//!
//! Description et preuves : `docs/re/formats/nsbmd.md`, section « Modèles et os ».

use binrw::binread;
use binrw::helpers::until;

use crate::nitro::{Dict, OffsetEntry, find_block, read_at, read_header};
use crate::{
    DiffuseAmbient, FormatError, MaterialLight, PolygonAttr, Primitive, SpecularEmission,
    decode_display_list, text,
};

/// Un nombre en virgule fixe (`fx32` ou `fx16`, 12 bits après la virgule) → `f32`.
pub fn fx_to_f32(value: i32) -> f32 {
    value as f32 / 4096.0
}

/// Un modèle 3D : ses compteurs et son squelette.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Model {
    pub name: String,
    /// Nombres annoncés par l'en-tête : sommets, faces, dont triangles et quadrilatères.
    pub vertex_count: u16,
    pub polygon_count: u16,
    pub triangle_count: u16,
    pub quad_count: u16,
    pub material_count: u8,
    /// Nombre de morceaux de géométrie (« pieces »), dessinés par les commandes de rendu.
    pub piece_count: u8,
    /// Facteurs appliqués aux positions des sommets (`fx32`) [DS][COMMUNAUTÉ apicula].
    pub up_scale: i32,
    pub down_scale: i32,
    /// La règle d'échelle (octet 0x15 de l'en-tête) : 0 standard, 1 Maya (compensation de
    /// l'échelle du parent, voir [`RenderCommand::Bone`]), 2 Softimage `[CRA][code lu, EXP-053]`.
    pub scaling_rule: u8,
    pub bones: Vec<Bone>,
    /// Les matériaux (`mat_kataL`…), dans l'ordre de leurs numéros.
    pub materials: Vec<Material>,
    /// Les morceaux de géométrie (`polygon0`…), dans l'ordre de leurs numéros.
    pub pieces: Vec<Piece>,
    /// Le petit programme qui dit comment assembler le modèle (étape 2.2).
    pub render_commands: Vec<RenderCommand>,
}

/// Un os du squelette (« object » dans le NitroSystem) : un repère qui place une partie du
/// modèle par rapport à son parent. Chaque transformation peut manquer : elle vaut alors
/// l'identité (pas de déplacement, pas de rotation, échelle 1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bone {
    pub name: String,
    /// Déplacement x, y, z (`fx32`).
    pub translation: Option<[i32; 3]>,
    pub rotation: Option<Rotation>,
    /// Échelle x, y, z (`fx32`).
    pub scale: Option<[i32; 3]>,
    /// L'inverse de l'échelle, rangé juste après elle (`fx32`) : la compensation d'échelle
    /// Maya le lit tel quel, sans le recalculer `[CRA][code lu : JntScaleMaya, EXP-053]`.
    pub inverse_scale: Option<[i32; 3]>,
}

/// Une rotation, telle qu'elle est rangée dans le fichier ; `to_matrix` la convertit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Rotation {
    /// Matrice 3×3 complète, 9 nombres `fx16`, ligne par ligne.
    Matrix([i16; 9]),
    /// Forme compressée : 2 nombres `fx16` plus des indications rangées dans les drapeaux
    /// (`pivot` = bits 4 à 7, `negate` = bits 8 à 11) [DS][COMMUNAUTÉ apicula].
    Pivot {
        pivot: u8,
        negate: u8,
        a: i16,
        b: i16,
    },
}

impl Rotation {
    /// La matrice de rotation 3×3, `m[ligne][colonne]`, dans la convention habituelle
    /// (celle de glTF) : `position tournée = matrice × position`.
    ///
    /// La DS écrit ses calculs dans l'autre sens, `position × matrice` [DS][SOURCE GBATEK] :
    /// la même rotation y est rangée **transposée** (lignes et colonnes échangées). On
    /// transpose donc à la fin [CONFIRMÉ, relevé du 2026-11-14 : 570 rotations égales à
    /// celles d'apicula ; sans transposer, la plupart diffèrent].
    ///
    /// `None` si la forme compressée désigne un pivot au-delà de 8 (jamais vu dans CRA).
    pub fn to_matrix(&self) -> Option<[[f32; 3]; 3]> {
        Some(from_ds_order(self.to_raw()?.map(fx_to_f32)))
    }

    /// Les 9 nombres de la rotation en virgule fixe 20.12 (`fx32`), **dans l'ordre de la DS**
    /// (ligne par ligne, convention « position × matrice »), sans transposer : ce sont les
    /// valeurs que le jeu calcule (`hadron_sim::pose`).
    pub fn to_raw(&self) -> Option<[i32; 9]> {
        match *self {
            Rotation::Matrix(m) => Some(m.map(i32::from)),
            Rotation::Pivot {
                pivot,
                negate,
                a,
                b,
            } => pivot_matrix(pivot, negate, a, b),
        }
    }
}

/// Les 9 nombres d'une rotation rangés par la DS (ligne par ligne, convention « position ×
/// matrice ») → la matrice `m[ligne][colonne]` de la convention habituelle : on **transpose**,
/// la case (ligne, colonne) prend la valeur de (colonne, ligne).
pub(crate) fn from_ds_order(ds: [f32; 9]) -> [[f32; 3]; 3] {
    std::array::from_fn(|row| std::array::from_fn(|col| ds[col * 3 + row]))
}

/// Reconstruit les 9 nombres d'une rotation compressée [DS][COMMUNAUTÉ apicula].
///
/// Image : dans une rotation « simple » (autour d'un seul axe, ou d'un quart de tour près),
/// une ligne et une colonne ne contiennent qu'un `1` ou un `-1` (le « pivot »), et les 4
/// cases restantes valent `a`, `b`, puis `±b`, `±a`. Il suffit donc de stocker `a`, `b`,
/// la place du pivot (0 à 8, case par case, ligne par ligne) et 3 signes :
/// - bit 0 de `negate` : le pivot vaut `-1` au lieu de `1` ;
/// - bit 1 : la 3ᵉ case restante vaut `-b` au lieu de `b` ;
/// - bit 2 : la 4ᵉ vaut `-a` au lieu de `a`.
///
/// Le bit 3 de `negate` vaut presque toujours 1 ; rôle [INCONNU].
///
/// Les nombres rendus sont des `fx32` (1,0 = 4 096), dans l'ordre de la DS.
pub(crate) fn pivot_matrix(pivot: u8, negate: u8, a: i16, b: i16) -> Option<[i32; 9]> {
    if pivot > 8 {
        return None;
    }
    let (a, b) = (i32::from(a), i32::from(b));
    let one = if negate & 1 != 0 { -4096 } else { 4096 };
    let c = if negate & 2 != 0 { -b } else { b };
    let d = if negate & 4 != 0 { -a } else { a };

    // Le pivot est à la ligne `pivot / 3`, colonne `pivot % 3`. Les 4 cases restantes
    // (hors de cette ligne et de cette colonne) reçoivent a, b, c, d dans l'ordre de lecture.
    let (pivot_row, pivot_col) = (usize::from(pivot / 3), usize::from(pivot % 3));
    let mut rest = [a, b, c, d].into_iter();
    let mut m = [0; 9];
    for row in 0..3 {
        for col in 0..3 {
            if row == pivot_row && col == pivot_col {
                m[row * 3 + col] = one;
            } else if row != pivot_row && col != pivot_col {
                m[row * 3 + col] = rest.next()?;
            }
        }
    }
    Some(m)
}

/// Lit les modèles du bloc `MDL0` (dans CRA, il n'y en a qu'un par fichier).
///
/// Un fichier sans bloc `MDL0` donne une liste vide.
pub fn read_models(bytes: &[u8]) -> Result<Vec<Model>, FormatError> {
    let header = read_header(bytes, b"BMD0")?;
    let Some(mdl0) = find_block(bytes, &header, b"MDL0") else {
        return Ok(Vec::new());
    };
    // `MDL0` + 8 : la liste nommée des modèles ; adresse de chacun depuis `MDL0`.
    let models: Dict<OffsetEntry> = read_at(bytes, mdl0 + 8)?;
    models
        .entries
        .iter()
        .zip(&models.names)
        .map(|(entry, name)| read_model(bytes, mdl0 + entry.offset as usize, text(name)))
        .collect()
}

/// Lit un modèle qui commence à l'octet `start`.
fn read_model(bytes: &[u8], start: usize, name: String) -> Result<Model, FormatError> {
    let h: ModelHeader = read_at(bytes, start)?;

    // Model + 0x40 : la liste nommée des os ; adresse de chacun **depuis cette liste**.
    let list = start + 0x40;
    let bones: Dict<OffsetEntry> = read_at(bytes, list)?;
    let bones = bones
        .entries
        .iter()
        .zip(&bones.names)
        .map(|(entry, bone_name)| {
            let raw: BoneData = read_at(bytes, list + entry.offset as usize)?;
            Ok(raw.into_bone(text(bone_name)))
        })
        .collect::<Result<_, FormatError>>()?;

    Ok(Model {
        name,
        vertex_count: h.vertex_count,
        polygon_count: h.polygon_count,
        triangle_count: h.triangle_count,
        quad_count: h.quad_count,
        material_count: h.material_count,
        piece_count: h.piece_count,
        up_scale: h.up_scale,
        down_scale: h.down_scale,
        scaling_rule: h.scaling_rule,
        bones,
        // Section des matériaux + 4 : la liste nommée des matériaux.
        materials: read_materials(bytes, start + h.materials as usize)?,
        pieces: read_pieces(bytes, start + h.pieces as usize)?,
        render_commands: read_at::<RenderProgram>(bytes, start + h.render_commands as usize)?
            .commands
            .into_iter()
            .map(RawCommand::into_command)
            .collect(),
    })
}

/// Un matériau : quelques réglages de peinture d'une partie du modèle.
///
/// On garde les mots bruts du fichier ; les méthodes en tirent ce qui sert à l'affichage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Material {
    pub name: String,
    /// Couleurs d'éclairage (`DIF_AMB`, `SPE_EMI`), matériau + 0x04 et + 0x08 : place
    /// [DS][COMMUNAUTÉ apicula], découpage des bits [DS][SOURCE GBATEK].
    pub light: MaterialLight,
    /// Mot « attributs de polygone » (`POLYGON_ATTR`) [DS][SOURCE GBATEK] ; matériau + 0x0C.
    /// Brut, pour le code qui le lit déjà ; `polygon()` le découpe en champs nommés.
    pub polygon_attr: u32,
    /// Masque de `POLYGON_ATTR`, matériau + 0x10 [DS][COMMUNAUTÉ apicula pour la place].
    ///
    /// Rôle `[HYPOTHÈSE, hors d'atteinte : le masque vaut toujours pareil dans CRA]` : les bits à 1 sont ceux que le matériau impose ; les autres
    /// viendraient d'un réglage commun de la bibliothèque 3D du jeu. Dans CRA, il vaut
    /// **toujours** `0x3F1F_F8FF`, soit exactement tous les champs définis du mot
    /// [CRA][relevé du 2026-11-19, `tests/rom_materials.rs`, 4 099 matériaux] : le matériau
    /// imposerait donc tout son `POLYGON_ATTR`.
    pub polygon_attr_mask: u32,
    /// Mot « paramètres de texture » (`TEXIMAGE_PARAM`), seuls les bits 16 à 19 servent ici ;
    /// matériau + 0x14 [DS][COMMUNAUTÉ apicula].
    pub texture_params: u32,
    /// Matériau + 0x18 : masque de `texture_params` `[HYPOTHÈSE, hors d'atteinte : le masque vaut toujours 0xFFFF_FFFF dans CRA, par analogie avec + 0x10]` ;
    /// vaut toujours `0xFFFF_FFFF` dans CRA [CRA][relevé du 2026-11-19].
    pub texture_params_mask: u32,
    /// Matériau + 0x1E, drapeaux. Bits 0 à 3 : matrice de texture (voir `MaterialData`)
    /// [CRA][relevé du 2026-11-14]. Bits 6 à 12 : toujours à 1, bits 4, 5, 13 à 15 : toujours
    /// à 0 [CRA][relevé du 2026-11-19] ; rôle [INCONNU] (peut-être « ce matériau fixe sa
    /// diffuse, son ambiante… », à vérifier).
    pub flags: u16,
    /// Matrice de texture : échelle s, t (`fx32`), si présente.
    pub texture_scale: Option<[i32; 2]>,
    /// Matrice de texture : rotation (2 × `fx16`), lue mais **pas appliquée** (sens [INCONNU]).
    pub texture_rotation: Option<[i16; 2]>,
    /// Matrice de texture : déplacement s, t (`fx32`), lu mais **pas appliqué** (sens [INCONNU]).
    pub texture_translation: Option<[i32; 2]>,
}

impl Material {
    /// Répétition de la texture au-delà de ses bords, sur s puis t (bits 16 et 17).
    pub fn repeat(&self) -> [bool; 2] {
        [
            self.texture_params >> 16 & 1 == 1,
            self.texture_params >> 17 & 1 == 1,
        ]
    }

    /// Répétition en miroir, sur s puis t (bits 18 et 19 ; n'agit qu'avec la répétition).
    pub fn mirror(&self) -> [bool; 2] {
        [
            self.texture_params >> 18 & 1 == 1,
            self.texture_params >> 19 & 1 == 1,
        ]
    }

    /// Coordonnée de texture de la DS (texels, 12.4) → coordonnée glTF (0 à 1 sur l'image).
    ///
    /// On divise par 16 (12.4 → texels), puis par la taille de la texture, et on applique
    /// l'échelle de la matrice de texture s'il y en a une, comme apicula [CONFIRMÉ, relevé du
    /// 2026-11-14 : coordonnées égales aux siennes sur tous les modèles, `tests/rom_models.rs`].
    /// Le déplacement et la rotation de la matrice ne sont pas appliqués : apicula les ignore
    /// aussi, et leur effet réel sur la DS reste à mesurer.
    pub fn uv(&self, texcoord: [i16; 2], width: u32, height: u32) -> [f32; 2] {
        let scale = self.texture_scale.map_or([1.0; 2], |s| s.map(fx_to_f32));
        [
            f32::from(texcoord[0]) / 16.0 / width as f32 * scale[0],
            f32::from(texcoord[1]) / 16.0 / height as f32 * scale[1],
        ]
    }

    /// Opacité du matériau, de 0 à 31 (bits 16 à 20 de `polygon_attr`) ; 31 = opaque.
    /// 0 a un sens spécial sur la DS (dessin « fil de fer ») [DS][SOURCE GBATEK].
    pub fn alpha(&self) -> u8 {
        self.polygon().alpha()
    }

    /// Le mot `POLYGON_ATTR` découpé en champs nommés (lumières, mode, faces, opacité…).
    pub fn polygon(&self) -> PolygonAttr {
        PolygonAttr(self.polygon_attr)
    }
}

/// Lit les matériaux : `section` est le début de la section des matériaux ; leur liste
/// nommée est en + 4, chaque entrée donnant l'adresse du matériau **depuis la section**.
fn read_materials(bytes: &[u8], section: usize) -> Result<Vec<Material>, FormatError> {
    let dict: Dict<OffsetEntry> = read_at(bytes, section + 4)?;
    dict.entries
        .iter()
        .zip(&dict.names)
        .map(|(entry, name)| {
            let data: MaterialData = read_at(bytes, section + entry.offset as usize)?;
            Ok(Material {
                name: text(name),
                light: MaterialLight {
                    diffuse_ambient: DiffuseAmbient(data.diffuse_ambient),
                    specular_emission: SpecularEmission(data.specular_emission),
                },
                polygon_attr: data.polygon_attr,
                polygon_attr_mask: data.polygon_attr_mask,
                texture_params: data.texture_params,
                texture_params_mask: data.texture_params_mask,
                flags: data.flags,
                texture_scale: data.scale,
                texture_rotation: data.rotation,
                texture_translation: data.translation,
            })
        })
        .collect()
}

/// Le début d'un matériau (0x2C octets en tout) [DS][COMMUNAUTÉ apicula].
#[binread]
#[br(little)]
struct MaterialData {
    #[br(temp, assert(_zero == 0))]
    _zero: u16,
    #[br(temp)]
    _size: u16,
    /// + 0x04 : `DIF_AMB` (diffuse, ambiante) ; + 0x08 : `SPE_EMI` (spéculaire, émise).
    diffuse_ambient: u32,
    specular_emission: u32,
    /// + 0x0C : `POLYGON_ATTR` ; + 0x10 : son masque.
    polygon_attr: u32,
    polygon_attr_mask: u32,
    /// + 0x14 : `TEXIMAGE_PARAM` ; + 0x18 : son masque (supposé).
    texture_params: u32,
    texture_params_mask: u32,
    /// + 0x1C : [INCONNU].
    #[br(temp)]
    _unknown_1c: u16,
    /// + 0x1E : drapeaux de la matrice de texture, même logique que les os : bit 0 = matrice
    /// présente ; bits 1, 2, 3 = **pas** d'échelle, de rotation, de déplacement
    /// [CRA][relevé du 2026-11-14 : la taille du matériau suit ces bits sur ses 4 089 matériaux].
    flags: u16,
    /// + 0x20, + 0x22 : largeur et hauteur de la texture ; + 0x24 : 2 × `fx32` [INCONNU].
    #[br(temp)]
    _size_and_unknown: [u8; 12],
    #[br(if(flags & 0b0010 == 0))]
    scale: Option<[i32; 2]>,
    #[br(if(flags & 0b0100 == 0))]
    rotation: Option<[i16; 2]>,
    #[br(if(flags & 0b1000 == 0))]
    translation: Option<[i32; 2]>,
}

/// Un morceau de géométrie : un nom et ses suites de sommets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Piece {
    pub name: String,
    pub primitives: Vec<Primitive>,
}

/// Lit les morceaux : `list` est le début de leur liste nommée (en-tête + 0x0C) ; chaque
/// entrée donne l'adresse, depuis cette liste, de l'en-tête de 16 octets du morceau.
fn read_pieces(bytes: &[u8], list: usize) -> Result<Vec<Piece>, FormatError> {
    let dict: Dict<OffsetEntry> = read_at(bytes, list)?;
    dict.entries
        .iter()
        .zip(&dict.names)
        .map(|(entry, name)| {
            let header_start = list + entry.offset as usize;
            let header: PieceHeader = read_at(bytes, header_start)?;
            // L'adresse des commandes est comptée depuis l'en-tête du morceau.
            let start = header_start + header.data_offset as usize;
            let commands = bytes
                .get(start..start + header.data_size as usize)
                .ok_or(FormatError::OutOfBounds("commandes de dessin d'un morceau"))?;
            Ok(Piece {
                name: text(name),
                primitives: decode_display_list(commands)?,
            })
        })
        .collect()
}

/// L'en-tête d'un morceau (16 octets) [DS][COMMUNAUTÉ apicula].
#[binread]
#[br(little)]
struct PieceHeader {
    #[br(temp, assert(_zero == 0))]
    _zero: u16,
    #[br(temp, assert(_size == 16))]
    _size: u16,
    /// Valeurs relevées : 0 à 7 ; rôle [INCONNU].
    #[br(temp)]
    _unknown: u32,
    data_offset: u32,
    data_size: u32,
}

/// Une instruction du programme d'assemblage du modèle (« render commands »)
/// [DS][COMMUNAUTÉ apicula].
///
/// Image : une recette. « Place-toi sur l'os 3 ; prends le matériau 2 ; dessine le
/// morceau 5. » Seules les instructions que CRA emploie sont connues (relevé du
/// 2026-11-14 sur les 1 551 programmes) ; une autre donne une erreur de lecture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RenderCommand {
    /// `0x01` : fin du programme.
    End,
    /// `0x02` : montre ou cache ce qui est accroché à un os.
    Visibility { bone: u8, visible: bool },
    /// `0x03` : reprend la matrice rangée dans une case de la pile.
    LoadMatrix { slot: u8 },
    /// `0x04`, `0x24`, `0x44` : choisit le matériau des dessins suivants. La différence entre
    /// les trois codes est [INCONNU] ; on garde le code (`opcode`).
    BindMaterial { opcode: u8, material: u8 },
    /// `0x05` : dessine un morceau de géométrie, avec le matériau et la matrice du moment.
    DrawPiece { piece: u8 },
    /// `0x06`, `0x26`, `0x46`, `0x66` : applique la transformation d'un os.
    /// - `load` (`0x46`, `0x66`) : repart d'abord de la matrice de cette case ;
    /// - `store` (`0x26`, `0x66`) : range ensuite le résultat dans cette case.
    ///
    /// `parent` est l'os parent ; `flags` (0 à 3) : bit 0 = appliquer la compensation
    /// d'échelle du parent, bit 1 = noter son échelle pour ses enfants (règle d'échelle Maya,
    /// [`Model::scaling_rule`]) `[CRA][code lu : JntScaleMaya 0x020AA014 ; EXP-053]`.
    Bone {
        bone: u8,
        parent: u8,
        flags: u8,
        store: Option<u8>,
        load: Option<u8>,
    },
    /// `0x07` : « panneau » (billboard) : ce qui suit fait face à l'écran, quelle que soit
    /// la rotation de la matrice courante (seules sa place et la longueur de ses axes restent)
    /// `[CRA][code lu, SbcBillboard 0x020A4DD8]`. Effets (`GUN_FIRE`, `HIDAN`, cibles…).
    ///
    /// `node` : l'os du panneau ; la fonction du jeu ne le lit pas (il ne sert qu'aux rappels
    /// de la NitroSystem) `[CRA][code lu]`.
    Billboard { node: u8 },
    /// `0x08` : « panneau vertical » : comme `0x07`, mais l'axe Y du modèle garde sa direction
    /// vue de la caméra ; le panneau ne tourne qu'autour de lui `[CRA][code lu,
    /// SbcBillboardY 0x020A4A48]`. Un seul emploi : `TARGET_ZIMEN`.
    BillboardY { node: u8 },
    /// `0x0B` : agrandit par le facteur « up scale » de l'en-tête.
    ScaleUp,
    /// `0x2B` : réduit par le facteur « down scale ».
    ScaleDown,
}

/// Le programme tel que rangé : des instructions jusqu'à `End` compris.
///
/// `until` (fourni par `binrw`) relit des éléments tant que la condition est fausse, et
/// garde le dernier (celui qui l'a rendue vraie).
#[binread]
#[br(little)]
struct RenderProgram {
    #[br(parse_with = until(|command: &RawCommand| matches!(command, RawCommand::End)))]
    commands: Vec<RawCommand>,
}

/// Une instruction telle que rangée : un code d'un octet, puis ses paramètres.
///
/// Sur un `enum`, `binrw` essaie chaque variante : `magic` est l'octet qu'elle attend en
/// premier. Comme un `switch` sur le code, écrit sous forme de déclaration.
#[binread]
#[br(little)]
enum RawCommand {
    #[br(magic = 0x01u8)]
    End,
    #[br(magic = 0x02u8)]
    Visibility { bone: u8, visible: u8 },
    #[br(magic = 0x03u8)]
    LoadMatrix { slot: u8 },
    #[br(magic = 0x04u8)]
    Material04 { material: u8 },
    #[br(magic = 0x24u8)]
    Material24 { material: u8 },
    #[br(magic = 0x44u8)]
    Material44 { material: u8 },
    #[br(magic = 0x05u8)]
    DrawPiece { piece: u8 },
    #[br(magic = 0x06u8)]
    Bone06 { bone: u8, parent: u8, flags: u8 },
    #[br(magic = 0x26u8)]
    Bone26 {
        bone: u8,
        parent: u8,
        flags: u8,
        store: u8,
    },
    #[br(magic = 0x46u8)]
    Bone46 {
        bone: u8,
        parent: u8,
        flags: u8,
        load: u8,
    },
    #[br(magic = 0x66u8)]
    Bone66 {
        bone: u8,
        parent: u8,
        flags: u8,
        store: u8,
        load: u8,
    },
    #[br(magic = 0x07u8)]
    Billboard { node: u8 },
    #[br(magic = 0x08u8)]
    BillboardY { node: u8 },
    #[br(magic = 0x0Bu8)]
    ScaleUp,
    #[br(magic = 0x2Bu8)]
    ScaleDown,
}

impl RawCommand {
    /// Passe de la forme rangée (une variante par code) à la forme utile (une par sens).
    fn into_command(self) -> RenderCommand {
        use RenderCommand as C;
        let bone = |bone, parent, flags, store, load| C::Bone {
            bone,
            parent,
            flags,
            store,
            load,
        };
        match self {
            RawCommand::End => C::End,
            RawCommand::Visibility { bone, visible } => C::Visibility {
                bone,
                visible: visible != 0,
            },
            RawCommand::LoadMatrix { slot } => C::LoadMatrix { slot },
            RawCommand::Material04 { material } => C::BindMaterial {
                opcode: 0x04,
                material,
            },
            RawCommand::Material24 { material } => C::BindMaterial {
                opcode: 0x24,
                material,
            },
            RawCommand::Material44 { material } => C::BindMaterial {
                opcode: 0x44,
                material,
            },
            RawCommand::DrawPiece { piece } => C::DrawPiece { piece },
            RawCommand::Bone06 {
                bone: b,
                parent,
                flags,
            } => bone(b, parent, flags, None, None),
            RawCommand::Bone26 {
                bone: b,
                parent,
                flags,
                store,
            } => bone(b, parent, flags, Some(store), None),
            RawCommand::Bone46 {
                bone: b,
                parent,
                flags,
                load,
            } => bone(b, parent, flags, None, Some(load)),
            RawCommand::Bone66 {
                bone: b,
                parent,
                flags,
                store,
                load,
            } => bone(b, parent, flags, Some(store), Some(load)),
            RawCommand::Billboard { node } => C::Billboard { node },
            RawCommand::BillboardY { node } => C::BillboardY { node },
            RawCommand::ScaleUp => C::ScaleUp,
            RawCommand::ScaleDown => C::ScaleDown,
        }
    }
}

/// L'en-tête d'un modèle (0x40 octets) [DS][COMMUNAUTÉ apicula] ; relevé du 2026-11-14 :
/// `triangle_count + quad_count == polygon_count` (vérifié par le test sur tous les modèles).
#[binread]
#[br(little)]
pub(super) struct ModelHeader {
    #[br(temp)]
    _size: u32,
    /// 0x04 : adresse des commandes de rendu (étape 2.2), depuis le début du modèle.
    pub(super) render_commands: u32,
    /// 0x08 : adresse de la section des matériaux, depuis le début du modèle.
    pub(super) materials: u32,
    /// 0x0C : adresse des morceaux de géométrie (étape 2.3).
    pub(super) pieces: u32,
    #[br(temp)]
    _inverse_binds: u32,
    /// 0x14 : type de programme [INCONNU] ; 0x15 : règle d'échelle (0 standard, 1 Maya,
    /// 2 Softimage : `SbcSetup` en tire les fonctions de lecture de l'échelle et d'envoi des
    /// os) `[CRA][code lu, EXP-053]` ; 0x16 : mode des matrices de texture.
    #[br(temp)]
    _program_kind: u8,
    scaling_rule: u8,
    #[br(temp)]
    _texture_matrix_mode: u8,
    /// 0x17
    #[br(temp)]
    _bone_count: u8,
    material_count: u8,
    piece_count: u8,
    #[br(temp)]
    _unknown_1a: [u8; 2],
    /// 0x1C
    up_scale: i32,
    down_scale: i32,
    /// 0x24
    vertex_count: u16,
    polygon_count: u16,
    triangle_count: u16,
    quad_count: u16,
}

/// Les données d'un os, telles que rangées : des drapeaux, puis seulement les
/// transformations présentes [DS][COMMUNAUTÉ apicula] ; ordre vérifié par le test.
///
/// `#[br(if(...))]` : `binrw` ne lit le champ que si la condition est vraie, sinon il
/// vaut `None` et aucun octet n'est consommé.
#[binread]
#[br(little)]
struct BoneData {
    /// Bit 0 = pas de déplacement ; bit 1 = pas de rotation ; bit 2 = pas d'échelle ;
    /// bit 3 = rotation compressée (pivot).
    flags: u16,
    /// Premier nombre de la matrice de rotation (ne sert qu'à la forme complète).
    m0: i16,
    #[br(if(flags & 1 == 0))]
    translation: Option<[i32; 3]>,
    #[br(if(flags & 0b0010 == 0 && flags & 0b1000 != 0))]
    pivot: Option<[i16; 2]>,
    #[br(if(flags & 0b0010 == 0 && flags & 0b1000 == 0))]
    matrix_rest: Option<[i16; 8]>,
    #[br(if(flags & 0b0100 == 0))]
    scale: Option<[i32; 3]>,
    #[br(if(flags & 0b0100 == 0))]
    inverse_scale: Option<[i32; 3]>,
}

impl BoneData {
    fn into_bone(self, name: String) -> Bone {
        let rotation = match (self.pivot, self.matrix_rest) {
            (Some([a, b]), _) => Some(Rotation::Pivot {
                pivot: ((self.flags >> 4) & 0xF) as u8,
                negate: ((self.flags >> 8) & 0xF) as u8,
                a,
                b,
            }),
            (None, Some(rest)) => {
                // On recolle le premier nombre (`m0`) devant les 8 autres.
                let mut m = [self.m0; 9];
                m[1..].copy_from_slice(&rest);
                Some(Rotation::Matrix(m))
            }
            (None, None) => None,
        };
        Bone {
            name,
            translation: self.translation,
            rotation,
            scale: self.scale,
            inverse_scale: self.inverse_scale,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pivot_identity() {
        // Pivot en case 0, a = 1, b = 0, aucun signe : la matrice identité.
        let r = Rotation::Pivot {
            pivot: 0,
            negate: 0,
            a: 4096,
            b: 0,
        };
        assert_eq!(
            r.to_matrix(),
            Some([[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]])
        );
    }

    #[test]
    fn pivot_quarter_turn_around_y() {
        // Quart de tour autour de Y, convention habituelle : x → -z, z → x.
        let expected = [[0.0, 0.0, 1.0], [0.0, 1.0, 0.0], [-1.0, 0.0, 0.0]];
        // Rangé par la DS (transposé) : [0 0 -1 / 0 1 0 / 1 0 0]. Pivot au centre (case 4) ;
        // cases restantes a = 0, b = -1, puis -b = 1 (bit 1 de `negate`), a = 0.
        let r = Rotation::Pivot {
            pivot: 4,
            negate: 0b010,
            a: 0,
            b: -4096,
        };
        assert_eq!(r.to_matrix(), Some(expected));
        // La même rotation en matrice complète, rangée comme la DS.
        let m = Rotation::Matrix([0, 0, -4096, 0, 4096, 0, 4096, 0, 0]);
        assert_eq!(m.to_matrix(), Some(expected));
    }

    #[test]
    fn pivot_out_of_range() {
        let r = Rotation::Pivot {
            pivot: 9,
            negate: 0,
            a: 0,
            b: 0,
        };
        assert_eq!(r.to_matrix(), None);
    }

    /// Un matériau de 0x2C octets construit à la main : chaque mot va à sa place, et les
    /// couleurs se découpent comme prévu.
    #[test]
    fn material_words() {
        let mut bytes = Vec::new();
        // `extend` ajoute les octets d'un mot little-endian à la fin du tampon.
        let mut put = |word: u32| bytes.extend(word.to_le_bytes());
        put(0x2C << 16); // + 0x00 : u16 0, u16 taille 0x2C
        put(0x50A0_8000 | 0x7FFF); // + 0x04 : DIF_AMB (diffuse blanche, bit 15, ambiante)
        put(0x7C00 << 16 | 0x001F); // + 0x08 : SPE_EMI (spéculaire rouge, émise bleue)
        put(1 | 1 << 7 | 20 << 16); // + 0x0C : POLYGON_ATTR (lumière 0, endroit, opacité 20)
        put(0x3F1F_F8FF); // + 0x10 : masque
        put(1 << 16); // + 0x14 : TEXIMAGE_PARAM (répétition s)
        put(0xFFFF_FFFF); // + 0x18
        put(0b1110 << 16); // + 0x1C : u16 inconnu, u16 drapeaux (pas de matrice)
        put(0); // + 0x20 : largeur, hauteur
        put(0); // + 0x24, + 0x28
        put(0);
        assert_eq!(bytes.len(), 0x2C);

        let data: MaterialData = read_at(&bytes, 0).unwrap();
        let material = Material {
            name: String::from("essai"),
            light: MaterialLight {
                diffuse_ambient: DiffuseAmbient(data.diffuse_ambient),
                specular_emission: SpecularEmission(data.specular_emission),
            },
            polygon_attr: data.polygon_attr,
            polygon_attr_mask: data.polygon_attr_mask,
            texture_params: data.texture_params,
            texture_params_mask: data.texture_params_mask,
            flags: data.flags,
            texture_scale: data.scale,
            texture_rotation: data.rotation,
            texture_translation: data.translation,
        };
        let light = material.light;
        assert_eq!(light.diffuse_ambient.diffuse().channels(), [31, 31, 31]);
        assert!(light.diffuse_ambient.diffuse_is_vertex_color());
        // 0x50A0 = bleu 20, vert 5, rouge 0.
        assert_eq!(light.diffuse_ambient.ambient().channels(), [0, 5, 20]);
        assert_eq!(light.specular_emission.specular().channels(), [31, 0, 0]);
        assert_eq!(light.specular_emission.emission().channels(), [0, 0, 31]);
        assert_eq!(material.polygon().lights(), [true, false, false, false]);
        assert!(material.polygon().draws_front() && !material.polygon().draws_back());
        // L'ancien chemin (`alpha`) et le nouveau (`polygon().alpha()`) s'accordent.
        assert_eq!(material.alpha(), 20);
        assert_eq!(material.polygon().alpha(), 20);
        assert_eq!(material.repeat(), [true, false]);
        assert_eq!(material.flags, 0b1110);
        assert_eq!(material.texture_scale, None);
    }
}
