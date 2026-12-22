//! Le Robo « de vitrine » (`model_hi`) : celui de la scène de fin du combat (Phase 9,
//! EXP-041) et, plus tard, du garage.
//!
//! Image : en combat, le jeu dessine une figurine de poche (`model_lo`). Pour la photo de fin,
//! il sort la figurine de vitrine : plus détaillée, découpée en morceaux, avec pour chaque
//! texture quatre « costumes », du propre au très sale, choisis selon la saleté de la pièce.
//!
//! Ce module trouve les fichiers : modèles, poses (`perform/body_motion_hi`), et texels de
//! saleté (`model_hi/<famille>_dirt/<nom>_HD.lz`).

use hadron_formats::{
    BODY_SIZE, BOMB_SIZE, Body, Bomb, GUN_SIZE, Gun, LEG_SIZE, Leg, POD_SIZE, Pod,
};
use hadron_rom::Rom;

use crate::{AssetError, PartKind, archive_member, plain_file, read_sheet};

/// Le modèle `model_hi` d'un corps (`SP_07`…) : le nom en tête de sa fiche, tel quel
/// (`SP_07_H` → `model_hi/body_parts/SP_07_H.nsbmdlz`) `[CRA][CONFIRMÉ EXP-041]` pour `SP_07`
/// (fichiers chargés par la scène de fin, relevé 1) ; même nom que [`crate::body_model_path`],
/// le `_H` gardé.
pub fn hi_body_model_path(rom: &Rom, body: &str) -> Result<String, AssetError> {
    let sheet: Body = read_sheet(rom, &format!("perform/body/{body}.bin"), BODY_SIZE)?;
    Ok(format!(
        "model_hi/body_parts/{}.nsbmdlz",
        sheet.model_name()
    ))
}

/// Le modèle `model_hi` de la pièce `sheet` (nom de sa fiche : `gun001`, `leg007`…) : le
/// **premier** nom de la fiche (`GU_BASIC`, `LG_LONGVERNIER`), dans le dossier de sa famille
/// (`model_hi/gun_parts/GU_BASIC.nsbmdlz`) `[CRA][CONFIRMÉ EXP-041]` pour les quatre pièces
/// Standard (relevé 1) ; les autres : règle vérifiée sur les pièces essayées dans la vitrine
/// des films du Garage (juge `garage_cus_view_draw`, 61 793 polygones identiques sur 61 793),
/// et chaque fiche désigne un fichier qui existe (test `hi_models`) ; une pièce jamais montrée
/// par un film n'est pas relevée. Le second nom, celui des modèles `model_lo`, est parfois tronqué ou
/// mal écrit (`gun004` : `GU_VERTICAL` / `LGU_VERTICA` ; `leg021` : `LG_MAJOR` / `LLG_MAJER`).
pub fn hi_part_model_path(rom: &Rom, kind: PartKind, sheet: &str) -> Result<String, AssetError> {
    let (folder, name) = match kind {
        PartKind::Gun => {
            let s: Gun = read_sheet(rom, &format!("perform/gun/{sheet}.bin"), GUN_SIZE)?;
            ("gun_parts", s.name())
        }
        PartKind::Bomb => {
            let s: Bomb = read_sheet(rom, &format!("perform/bomb/{sheet}.bin"), BOMB_SIZE)?;
            ("bomb_parts", s.name())
        }
        PartKind::Pod => {
            let s: Pod = read_sheet(rom, &format!("perform/pod/{sheet}.bin"), POD_SIZE)?;
            ("pod_parts", s.name())
        }
        PartKind::Legs => {
            let s: Leg = read_sheet(rom, &format!("perform/leg/{sheet}.bin"), LEG_SIZE)?;
            ("leg_parts", s.name())
        }
    };
    Ok(format!("model_hi/{folder}/{name}.nsbmdlz"))
}

/// L'archive des saletés d'un modèle `model_hi` : `<famille>_dirt/<nom>_HD.lz`
/// (`GU_BASIC` → `gun_parts_dirt/GU_BASIC_HD.lz`, `PO_COOK_H` → `PO_COOK_H_HD.lz`), sauf les
/// corps, dont le `_H` final devient `_HD` (`SP_07_H` → `body_parts_dirt/SP_07_HD.lz`)
/// `[CRA][CONFIRMÉ EXP-041]` (relevé 1 ; règle vérifiée sur tous les fichiers par le test
/// `hi_models`).
pub fn dirt_archive_path(model_path: &str) -> String {
    let (folder, file) = model_path.rsplit_once('/').unwrap_or(("", model_path));
    let name = file.trim_end_matches(".nsbmdlz");
    let dirt = match name.strip_suffix("_H") {
        Some(body) if folder.ends_with("body_parts") => format!("{body}_HD"),
        _ => format!("{name}_HD"),
    };
    format!("{folder}_dirt/{dirt}.lz")
}

/// Le nom de la variante d'une texture pour un niveau de saleté : niveau 1 (ou moins) → la
/// texture propre (`tex_kataL`), 2 → `tex_kataL_d1`, 3 → `_d2`, 4 et plus → `_d3`
/// `[CRA][CONFIRMÉ EXP-041]` pour les niveaux 1 et 2 (relevé 5 : texels de la mémoire vidéo
/// retrouvés dans les archives).
pub fn dirt_variant(texture: &str, level: u8) -> String {
    match level {
        0 | 1 => texture.to_owned(),
        n => format!("{texture}_d{}", n.min(4) - 1),
    }
}

/// Une variante de saleté d'une texture : ses texels (`<variante>.ntft`, dans le format de la
/// texture du modèle) et sa palette (`<variante>.ntfp`, tronquée aux couleurs employées : 149
/// couleurs pour `tex_hijiR` de `GU_BASIC`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DirtTexture {
    pub texels: Vec<u8>,
    pub palette: Vec<u8>,
}

/// La texture `texture` du modèle `model_path` au niveau de saleté `level`, prise dans son
/// archive de saletés. Le jeu emploie toujours une variante de l'archive, **même propre** :
/// texels et palette de `tex_X` ne sont pas ceux rangés dans le modèle
/// `[CRA][CONFIRMÉ EXP-041]` (relevé 5 : texels et palettes de la mémoire vidéo du jeu
/// identiques à ceux de l'archive, pas à ceux du modèle). Lus tels quels
/// ([`crate::archive_member`]) : des texels bruts peuvent commencer par l'octet `0x10`.
///
/// Chaque modèle nommé par une fiche a son archive et ses quatre variantes (test `hi_models`),
/// sauf `tex_hizaR_d3` de `LG_POSE` (fiche spéciale `leg998`) ; une variante absente rend une
/// erreur (ce que le jeu ferait : `[INCONNU]` ; l'appelant garde alors la texture du modèle).
pub fn dirt_texture(
    rom: &Rom,
    model_path: &str,
    texture: &str,
    level: u8,
) -> Result<DirtTexture, AssetError> {
    let archive = dirt_archive_path(model_path);
    let variant = dirt_variant(texture, level);
    Ok(DirtTexture {
        texels: archive_member(rom, &archive, &format!("{variant}.ntft"))?,
        palette: archive_member(rom, &archive, &format!("{variant}.ntfp"))?,
    })
}

/// Les textures du corps « hi », dans l'ordre de ses 7 compteurs de saleté (textes de
/// l'overlay 0 lus par `EndRoboBodyDirtTexelsLookup`) `[CRA][code lu ; CONFIRMÉ EXP-066]`.
pub const BODY_DIRT_TEXTURES: [&str; 7] = [
    "tex_kubi",
    "tex_mune",
    "tex_kataL",
    "tex_kataR",
    "tex_kosi",
    "tex_momoL",
    "tex_momoR",
];

/// Les niveaux de saleté d'un Robo, tels que la sauvegarde les range (memory-map :
/// `0x020CB768` corps, puis pistolet, bombe, pod, jambes) : de 1 (propre) à 4.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct DirtLevels {
    /// Les 7 niveaux du corps (`+0x10..+0x16`).
    pub body: [u8; 7],
    pub gun: u8,
    pub bomb: u8,
    pub pod: u8,
    /// Les deux niveaux des jambes (`+0x04`, `+0x05`).
    pub legs: [u8; 2],
}

impl DirtLevels {
    /// Un Robo propre : tous les niveaux à 1.
    pub const CLEAN: Self = Self {
        body: [1; 7],
        gun: 1,
        bomb: 1,
        pod: 1,
        legs: [1; 2],
    };

    /// Les niveaux de la saleté `dirt` de la simulation (ceux de la fin du combat, pour la
    /// scène de fin : EXP-041, EXP-066).
    pub fn of_dirt(dirt: &hadron_sim::dirt::Dirt) -> Self {
        // Un niveau vaut 1 à 7 : jamais négatif.
        let level = |l: i8| l.max(1) as u8;
        Self {
            body: dirt.body.levels.map(level),
            gun: level(dirt.gun.level),
            bomb: level(dirt.bomb.level),
            pod: level(dirt.pod.level),
            legs: dirt.legs.levels.map(level),
        }
    }

    /// Le niveau de la texture nommée `name` d'un modèle : du corps (`part` = `None`) ou d'une
    /// pièce.
    ///
    /// H-058 `[CRA][code lu ; CONFIRMÉ EXP-066]` : les 7 compteurs du corps vont, dans l'ordre,
    /// à `tex_kubi`, `tex_mune`, `tex_kataL`, `tex_kataR`, `tex_kosi`, `tex_momoL`, `tex_momoR`
    /// (les noms d'`EndRoboBodyDirtTexelsLookup`, seuls présents dans les 62 archives de saleté
    /// des corps), **pas** dans l'ordre du fichier ; les jambes, le premier niveau pour les
    /// textures en `L` (`tex_hizaL`), le second pour celles en `R`.
    pub fn of_texture(&self, part: Option<PartKind>, name: &str) -> u8 {
        match part {
            None => BODY_DIRT_TEXTURES
                .iter()
                .position(|t| *t == name)
                .map_or(self.body[0], |k| self.body[k]),
            Some(PartKind::Gun) => self.gun,
            Some(PartKind::Bomb) => self.bomb,
            Some(PartKind::Pod) => self.pod,
            Some(PartKind::Legs) => {
                if name.ends_with('R') {
                    self.legs[1]
                } else {
                    self.legs[0]
                }
            }
        }
    }
}

/// Les poses du garage et de la fin d'un corps : `perform/body_motion_hi/<corps>.bin`, une
/// case de 32 octets par pose, le nom du fichier de `model_hi/body_motion/` (ou une case vide)
/// `[CRA][code lu, EXP-041 pas B2]` (`SP_07` : `WIN_SF`, `WIN_SP07`, `DRAW_M`, `DOWN_M`,
/// `NRM_STANCE_H`, `WPN_STANCE_H`, `BMB_STANCE_H`, `POD_H`).
pub fn body_motion_hi_names(rom: &Rom, body: &str) -> Result<Vec<String>, AssetError> {
    let bytes = plain_file(rom, &format!("perform/body_motion_hi/{body}.bin"))?;
    Ok(bytes
        .as_chunks::<32>()
        .0
        .iter()
        .map(|slot| {
            let end = slot.iter().position(|&c| c == 0).unwrap_or(slot.len());
            String::from_utf8_lossy(&slot[..end]).into_owned()
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dirt_archives_follow_the_game() {
        assert_eq!(
            dirt_archive_path("model_hi/pod_parts/PO_COOK_H.nsbmdlz"),
            "model_hi/pod_parts_dirt/PO_COOK_H_HD.lz"
        );
        assert_eq!(
            dirt_archive_path("model_hi/body_parts/SP_07_H.nsbmdlz"),
            "model_hi/body_parts_dirt/SP_07_HD.lz"
        );
        assert_eq!(
            dirt_archive_path("model_hi/gun_parts/GU_BASIC.nsbmdlz"),
            "model_hi/gun_parts_dirt/GU_BASIC_HD.lz"
        );
    }

    #[test]
    fn dirt_levels_pick_variants() {
        assert_eq!(dirt_variant("tex_teR", 1), "tex_teR");
        assert_eq!(dirt_variant("tex_teR", 2), "tex_teR_d1");
        assert_eq!(dirt_variant("tex_teR", 4), "tex_teR_d3");
        assert_eq!(dirt_variant("tex_teR", 7), "tex_teR_d3");
    }
}
