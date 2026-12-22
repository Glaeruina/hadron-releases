//! La table des cartes de l'aventure (EXP-072) : 181 cases rangées dans l'overlay 3
//! (`MapTableGetEntry`, `0x02162AA8`, cases de `0x18` octets) `[CRA][code lu ; CONFIRMÉ EXP-072]`.
//!
//! Image : le registre des lieux du jeu. Chaque ligne donne le nom d'un lieu, l'image à charger,
//! sa musique, et la liste de ses sorties (les passages), chacune vers un autre lieu nommé.

use hadron_rom::Rom;

use crate::AssetError;

/// La table : overlay 3, adresse en mémoire, nombre de cases (`MapTableFindByName` : 0 à 180).
const OVERLAY: u32 = 3;
const TABLE: u32 = 0x0216_2AA8;
pub const MAP_COUNT: usize = 181;
const ENTRY: u32 = 0x18;
const WARP: usize = 0x20;

/// Un passage d'une carte vers une autre (cases de `0x20` octets), tel que le jeu le range.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Warp {
    /// Le nom de la carte visée (`+4`, Shift-JIS), comparé aux noms des cases.
    pub target: Vec<u8>,
    /// Les 32 octets de la case (le pointeur `+4` compris).
    pub raw: [u8; WARP],
}

impl Warp {
    fn word(&self, at: usize) -> i32 {
        i32::from_le_bytes(self.raw[at..at + 4].try_into().expect("4 octets"))
    }
    /// L'orientation à prendre pour le franchir (`+0x10` : orientation × 16 ; 0 bas, 1 gauche,
    /// 2 droite, 3 haut) (`AdvActorCheckMapWarp`).
    pub fn facing(&self) -> i32 {
        i32::from(i16::from_le_bytes([self.raw[0x10], self.raw[0x11]])) >> 4
    }
    /// Le coin haut gauche, en cases de 8 pixels (`+0x14`, `+0x18`).
    pub fn x(&self) -> i32 {
        self.word(0x14)
    }
    pub fn y(&self) -> i32 {
        self.word(0x18)
    }
    /// La largeur et la hauteur, en cases (`+0x1C` : largeur × 16 + hauteur).
    pub fn width(&self) -> i32 {
        i32::from(self.raw[0x1C] >> 4)
    }
    pub fn height(&self) -> i32 {
        i32::from(self.raw[0x1C] & 0xF)
    }
    /// Le recul de la case d'arrivée derrière le passage (`+0x1D`, signé).
    pub fn reach(&self) -> i32 {
        i32::from(self.raw[0x1D] as i8)
    }
    /// La valeur donnée à la variable de partie 0x14 au franchissement (`+0x1F`, signé).
    pub fn var14(&self) -> i32 {
        i32::from(self.raw[0x1F] as i8)
    }
}

/// Une case de la table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MapEntry {
    /// Le nom (`+0`, Shift-JIS) : celui que visent les passages.
    pub name: Vec<u8>,
    /// Le nom de fichier (`+8`) : celui du script du jour.
    pub file: String,
    /// La variante (`+0xC`), essayée d'abord pour l'image et la fiche (`AdvMapLoad`).
    pub variant: Option<String>,
    /// Les passages (`+4`, nombre en `+0x10`).
    pub warps: Vec<Warp>,
    /// La musique (`+0x14`, `AdvMapPlayBgm`).
    pub music: i32,
}

impl MapEntry {
    /// Le nom de l'image (`smap/<nom>.lz`) et de la fiche (`perform/smap/<nom>.bin`).
    pub fn picture(&self) -> &str {
        self.variant.as_deref().unwrap_or(&self.file)
    }
}

/// Les 181 cases de la table des cartes.
pub fn map_table(rom: &Rom) -> Result<Vec<MapEntry>, AssetError> {
    let missing = || AssetError::MissingFile(format!("overlay {OVERLAY}, table des cartes"));
    let overlay = rom
        .arm9_overlays()
        .iter()
        .find(|o| o.id == OVERLAY)
        .ok_or_else(missing)?;
    let code = rom.overlay_data(overlay).ok_or_else(missing)?;
    let base = overlay.ram_address;
    // Une adresse de l'overlay → une tranche de son code.
    let at = |addr: u32, len: usize| -> Result<&[u8], AssetError> {
        let start = addr.checked_sub(base).ok_or_else(missing)? as usize;
        code.get(start..start + len).ok_or_else(missing)
    };
    let word = |addr: u32| -> Result<u32, AssetError> {
        Ok(u32::from_le_bytes(
            at(addr, 4)?.try_into().expect("4 octets"),
        ))
    };
    let bytes = |addr: u32| -> Result<Vec<u8>, AssetError> {
        let start = addr.checked_sub(base).ok_or_else(missing)? as usize;
        let rest = code.get(start..).ok_or_else(missing)?;
        Ok(rest.iter().take_while(|&&b| b != 0).copied().collect())
    };
    let text = |addr: u32| -> Result<String, AssetError> {
        Ok(String::from_utf8_lossy(&bytes(addr)?).into_owned())
    };
    (0..MAP_COUNT as u32)
        .map(|id| {
            let e = TABLE + id * ENTRY;
            let count = at(e + 0x10, 1)?[0] as i8;
            let warps_at = word(e + 4)?;
            let warps = (0..count.max(0) as u32)
                .map(|k| {
                    let w = warps_at + k * WARP as u32;
                    Ok(Warp {
                        target: bytes(word(w + 4)?)?,
                        raw: at(w, WARP)?.try_into().expect("0x20 octets"),
                    })
                })
                .collect::<Result<_, AssetError>>()?;
            let variant = match word(e + 0xC)? {
                0 => None,
                p => Some(text(p)?),
            };
            Ok(MapEntry {
                name: bytes(word(e)?)?,
                file: text(word(e + 8)?)?,
                variant,
                warps,
                music: word(e + 0x14)? as i32,
            })
        })
        .collect()
}

/// La carte dont le nom est `name` (`MapTableFindByName` : la première ; 0 si aucune).
pub fn map_by_name(table: &[MapEntry], name: &[u8]) -> usize {
    table.iter().position(|m| m.name == name).unwrap_or(0)
}

/// Le passage d'arrivée d'un passage franchi (`MapTableFindReturnWarp(map, warp)`) : parmi les
/// passages de la carte visée par le passage `warp` de la carte `map`, le **dernier** qui ramène
/// à `map` ; `None` si aucun. Rend (carte visée, n° du passage).
pub fn return_warp(table: &[MapEntry], map: usize, warp: usize) -> Option<(usize, usize)> {
    let target = map_by_name(table, &table[map].warps.get(warp)?.target);
    let back = table[target]
        .warps
        .iter()
        .rposition(|w| w.target == table[map].name)?;
    Some((target, back))
}
