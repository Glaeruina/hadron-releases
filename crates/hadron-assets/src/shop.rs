//! Les boutiques de l'aventure (12.4, jour 2, EXP-073) : ce qu'une fiche `perform/shop` met en
//! vente, avec ce que la partie en sait déjà (possédé, vu, arènes jouées).
//!
//! Image : l'étiquetage du magasin. La fiche dit quelles pièces sont sur chaque rayon et leur
//! prix ; la partie dit lesquelles on a déjà (en gris) et lesquelles on a déjà regardées (sans
//! étiquette *NEW*).

use hadron_formats::GameBlock;
use hadron_rom::Rom;
use hadron_sim::shop::items::{BOXES, DioramaChance};
use hadron_sim::shop::parts::{Deal, Line, SHELF_GENRES, SHELVES};

use crate::saved::{arm9_text, arm9_word};
use crate::{
    AssetError, PlayRecord, catalog_line, give_part, owned_flags_at, part_flags, plain_file,
};

/// Une fiche de boutique : `perform/shop/<nom>.bin`, 0x7C0 octets `[CRA][code lu ; CONFIRMÉ
/// EXP-073]`.
pub fn load_shop_sheet(rom: &Rom, name: &str) -> Result<Vec<u8>, AssetError> {
    plain_file(rom, &format!("perform/shop/{name}.bin"))
}

/// Un nom de fiche (texte terminé par 0) de `len` octets au plus.
fn text(sheet: &[u8], at: usize, len: usize) -> String {
    let raw = &sheet[at..at + len];
    let end = raw.iter().position(|&b| b == 0).unwrap_or(len);
    String::from_utf8_lossy(&raw[..end]).into_owned()
}

fn word(sheet: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([sheet[at], sheet[at + 1], sheet[at + 2], sheet[at + 3]])
}

/// Les six rayons de la boutique de pièces (`PartsShopInit`) : pour le rayon *k*, le nombre de
/// lignes en `0x7A4 + 4k`, les noms en `0x80 k` par 8 (arènes : `0x280` par 16), les prix en
/// `0x590 + 0x40 k` par 4 ; drapeaux de la partie : bit 1 possédée, bit 3 vue. Le rayon des
/// arènes ne garde que les arènes déjà jouées (`PartsShopShownIndex`, *Times Used* > 0).
// La seconde fiche de l'argument (+0x19, ajoutée si elle commence par « s ») n'est pas lue :
// rien ne l'écrit. `GameFlowLoop` (cas 6) ne copie que le nom (+0) dans un bloc de 0x8B octets
// pris au tas principal, créé sans effacement (`NNS_FndCreateExpHeapEx`, option 0) ; la boutique
// y lit donc un reste du tas `[CRA][code lu]`. Un défaut du jeu, non imité ; aucun relevé de
// boutique n'y a montré de fiche.
pub fn parts_shop_shelves(rom: &Rom, game: &GameBlock, sheet: &[u8]) -> [Vec<Line>; SHELVES] {
    let record = PlayRecord::read(game, None, 0);
    std::array::from_fn(|k| {
        let genre = SHELF_GENRES[k];
        let count = word(sheet, 0x7A4 + 4 * k) as usize;
        let flags = part_flags(game, genre);
        (0..count)
            .filter_map(|i| {
                let name = if k == 5 {
                    text(sheet, 0x280 + 16 * i, 16)
                } else {
                    text(sheet, 0x80 * k + 8 * i, 8)
                };
                let price = word(sheet, 0x590 + 0x40 * k + 4 * i);
                let at = catalog_line(rom, genre, &name);
                if k == 5 && at.is_none_or(|line| record.times_used(genre, line) <= 0) {
                    return None;
                }
                let flag = at.and_then(|line| flags.get(line).copied()).unwrap_or(0);
                Some(Line {
                    name,
                    price,
                    owned: flag & 2 != 0,
                    seen: flag & 8 != 0,
                })
            })
            .collect()
    })
}

/// Les huit cases de la boutique d'objets (`ItemShopInit`) : l'objet de chaque case en `0x550`
/// par 8 (`ITM20` à `ITM24` : genres de boîte 1 à 5 ; autre chose : case vide), son prix en
/// `0x784` par 4.
pub fn item_shop_boxes(sheet: &[u8]) -> ([u8; BOXES], [u32; BOXES]) {
    let kinds = std::array::from_fn(|k| match text(sheet, 0x550 + 8 * k, 8).as_str() {
        "ITM20" => 1,
        "ITM21" => 2,
        "ITM22" => 3,
        "ITM23" => 4,
        "ITM24" => 5,
        _ => 0,
    });
    let prices = std::array::from_fn(|k| word(sheet, 0x784 + 4 * k));
    (kinds, prices)
}

/// La table des dioramas des boîtes (`DioramaDrawFromBox`, `0x020BBB0C`, 0x38 lignes de 8
/// octets : genre de boîte, masque des classes de longueur du nom, poids, un octet libre, adresse du nom) lue
/// dans le programme ARM9.
pub fn diorama_chances(rom: &Rom) -> Vec<DioramaChance> {
    (0..0x38u32)
        .filter_map(|k| {
            let at = 0x020B_BB0C + 8 * k;
            let head = arm9_word(rom, at)?.to_le_bytes();
            let name = arm9_text(rom, arm9_word(rom, at + 4)?)?.to_string();
            Some(DioramaChance {
                kind: head[0],
                name_class: head[1],
                weight: head[2],
                name,
            })
        })
        .collect()
}

/// Un marché de la boutique de pièces écrit dans le bloc de partie `block` : la pièce achetée
/// possédée (`OwnedPartsAddByName(genre, nom, 1)`), la pièce regardée marquée vue
/// (`PartMarkSeenByName` : bit 3 de ses drapeaux) `[CRA][code lu ; CONFIRMÉ EXP-073]`.
pub fn store_deal(rom: &Rom, block: &mut [u8], deal: &Deal) {
    match deal {
        Deal::Bought { genre, name, .. } => {
            give_part(rom, block, *genre, name, 1);
        }
        Deal::Seen { genre, name } => {
            if let (Some(at), Some(line)) =
                (owned_flags_at(*genre), catalog_line(rom, *genre, name))
            {
                block[at + line] |= 8;
            }
        }
    }
}

/// L'argent de la partie (bloc `+0x18`) posé à `money` (`SaveMoneySpend` : la boutique ne fait
/// que dépenser).
pub fn store_money(block: &mut [u8], money: u32) {
    block[0x18..0x1C].copy_from_slice(&money.to_le_bytes());
}
