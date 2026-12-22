//! Fiche `perform/item/*.bin` : l'objet montré en 3D par l'écran Items (136 octets).
//!
//! Description et preuves : `docs/re/formats/perform.md` (fiche `item`) et
//! `docs/re/systems/item-view.md` (EXP-067).
//!
//! Image : la fiche est l'étiquette posée à côté de l'objet dans la vitrine. Elle dit où placer
//! la caméra (à quelle distance, à quelle hauteur), comment pencher l'objet, s'il s'anime quand
//! on le touche, et comment l'éclairer (quatre lampes).

use binrw::binrw;
use serde::Serialize;

use crate::StageLamp;

/// Taille d'une fiche item, en octets [CRA][CONFIRMÉ EXP-003] (les 33 fichiers).
pub const ITEM_SIZE: usize = 136;

/// Une fiche item.
#[binrw]
#[brw(little)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Item {
    /// 0x00 : le nom de l'objet (`ITM00`), complété par des `00` : le jeu en fait le chemin de
    /// son archive, `item/<nom>.lz` (`ItemViewLoadItemArchive`) [CRA][code lu ; CONFIRMÉ
    /// EXP-067]. `item_nd.bin` porte le nom `ITM11`.
    #[serde(serialize_with = "crate::as_text")]
    pub name: [u8; 16],
    /// 0x10 : la distance de la caméra au point visé (20.12) : 20,0 ou 29,75
    /// (`ViewCamFrameByKind`, genre 14) [CRA][code lu ; CONFIRMÉ EXP-067].
    pub camera_distance: i32,
    /// 0x14 : la hauteur du point visé (20.12 ; 0, 0,125, 0,25 ou −0,75) [CRA][code lu ;
    /// CONFIRMÉ EXP-067].
    pub camera_height: i32,
    /// 0x18 : le tangage de départ de l'objet (angle, 65 536 = un tour), recopié à chaque
    /// choix de mouvement (`ItemViewSetMotion`) ; 0 dans les 33 fiches [CRA][code lu].
    pub pitch: u16,
    /// 0x1A à 0x1B : nuls dans les 33 fiches.
    #[serde(skip)]
    unknown_1a: [u8; 2],
    /// 0x1C : le genre d'animation : 0 aucune, 1 jouée jusqu'au bout à chaque toucher, 2 jouée
    /// en deux temps (arrêt à [`Item::pause_frame`], puis reprise au toucher suivant)
    /// [CRA][code lu ; CONFIRMÉ EXP-067].
    pub anim_kind: i32,
    /// 0x20 : pour le genre 2, l'image (20.12) où la lecture s'arrête une première fois :
    /// 60,0 (`ITM09`, `ITM14`) ou 20,0 (`ITM16`) ; 0 ailleurs [CRA][code lu ; CONFIRMÉ EXP-067].
    pub pause_frame: i32,
    /// 0x24 à 0x27 : nuls dans les 33 fiches.
    #[serde(skip)]
    unknown_24: [u8; 4],
    /// 0x28 : les quatre lampes (direction 20.12, couleur 0 à 31), la même forme que celles
    /// d'une arène ; posées par `AdventureApplyLights` à la mise en marche de l'objet
    /// [CRA][code lu ; CONFIRMÉ EXP-067]. Les 32 fiches `ITMnn` : lampe 0 blanche vers
    /// (1, −1, −1), les trois autres noires.
    #[serde(skip)]
    pub lamps: [StageLamp; 4],
}

impl Item {
    /// Le nom, sans les `00` de remplissage.
    pub fn name(&self) -> String {
        crate::text(&self.name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{read_exact, write_to_vec};

    #[test]
    fn a_made_up_sheet_reads_its_fields() {
        // Une fiche inventée : nom, distance 20,0, hauteur 0,125, genre 2, arrêt à 60,0.
        let mut bytes = vec![0u8; ITEM_SIZE];
        bytes[..5].copy_from_slice(b"ITM09");
        bytes[0x10..0x14].copy_from_slice(&0x14000i32.to_le_bytes());
        bytes[0x14..0x18].copy_from_slice(&0x200i32.to_le_bytes());
        bytes[0x1C..0x20].copy_from_slice(&2i32.to_le_bytes());
        bytes[0x20..0x24].copy_from_slice(&0x3C000i32.to_le_bytes());
        bytes[0x34..0x38].copy_from_slice(&31i32.to_le_bytes());
        let item: Item = read_exact(&bytes, ITEM_SIZE).unwrap();
        assert_eq!(item.name(), "ITM09");
        assert_eq!((item.camera_distance, item.camera_height), (0x14000, 0x200));
        assert_eq!((item.anim_kind, item.pause_frame), (2, 0x3C000));
        assert_eq!(item.lamps[0].color, [31, 0, 0]);
        assert_eq!(write_to_vec(&item).unwrap(), bytes);
    }
}
