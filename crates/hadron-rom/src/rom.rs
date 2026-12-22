//! `Rom` : le fichier ROM complet en mémoire, avec son en-tête, sa FAT, sa FNT et
//! ses tables des overlays déjà lus et vérifiés.

use std::collections::HashMap;

use crate::bytes::{read_u16_le, read_u32_le};
use crate::fat::{FatEntry, parse_fat};
use crate::fnt::{FntError, NamedFile, parse_fnt};
use crate::header::{HEADER_SIZE, Header, HeaderError, Region};
use crate::overlay::{Overlay, parse_overlay_table};

/// Ce qui peut empêcher d'ouvrir une ROM.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RomError {
    /// L'en-tête lui-même est illisible.
    #[error("en-tête illisible")]
    Header(#[from] HeaderError),

    /// Une zone annoncée par l'en-tête dépasse la fin du fichier.
    #[error(
        "{name} hors du fichier : offset 0x{offset:X} + taille 0x{size:X} > 0x{rom_len:X} octets"
    )]
    RegionOutOfBounds {
        name: &'static str,
        offset: u32,
        size: u32,
        rom_len: usize,
    },

    /// Une entrée de la FAT pointe en dehors du fichier, ou finit avant de commencer.
    #[error("entrée {id} de la FAT invalide : début 0x{start:X}, fin 0x{end:X}")]
    BadFatEntry { id: usize, start: u32, end: u32 },

    /// La table des noms est illisible.
    #[error("table des noms illisible")]
    Fnt(#[from] FntError),

    /// Un nom de la FNT désigne un ID absent de la FAT.
    #[error("{path} : ID de fichier {id} absent de la FAT")]
    NamedFileOutOfFat { path: String, id: u16 },

    /// Un overlay désigne un fichier absent de la FAT.
    #[error("overlay {overlay_id} : ID de fichier {file_id} absent de la FAT")]
    OverlayOutOfFat { overlay_id: u32, file_id: u32 },
}

/// Taille du bloc qui suit le programme ARM9 : marque + 2 mots [DS][COMMUNAUTÉ].
const ARM9_FOOTER_SIZE: usize = 12;

/// La marque « nitrocode » `0xDEC00621`, en little-endian [DS][COMMUNAUTÉ].
const NITROCODE: [u8; 4] = [0x21, 0x06, 0xC0, 0xDE];

/// Un fichier nommé de la ROM, ou d'une archive [`crate::Narc`], prêt à être lu.
///
/// Les deux champs sont des **fenêtres** sur leur propriétaire (le nom et les octets) :
/// `'a` dit qu'un `RomFile` ne peut pas survivre à la `Rom` (ou au `Narc`) qui l'a produit.
#[derive(Debug, Clone, Copy)]
pub struct RomFile<'a> {
    pub path: &'a str,
    pub id: u16,
    pub data: &'a [u8],
}

/// Une ROM DS chargée en mémoire.
///
/// Elle **possède** ses octets (`Vec<u8>`). Les fichiers sont rendus sous forme de
/// fenêtres (`&[u8]`) sur ces octets : aucune copie. `clone` copie tout (64 Mio pour CRA).
#[derive(Clone)]
pub struct Rom {
    data: Vec<u8>,
    header: Header,
    fat: Vec<FatEntry>,
    named_files: Vec<NamedFile>,
    arm9_overlays: Vec<Overlay>,
    arm7_overlays: Vec<Overlay>,
    /// Les fichiers remplacés ([`Rom::replace_file`]) : chemin → octets, lus à la place de
    /// ceux de la ROM.
    replaced: HashMap<String, Vec<u8>>,
}

impl Rom {
    /// Lit l'en-tête, la FAT, la FNT et les deux tables des overlays, et vérifie
    /// que tout reste dans le fichier.
    ///
    /// Prend possession de `data` : l'appelant donne ses octets à la `Rom`.
    pub fn from_bytes(data: Vec<u8>) -> Result<Rom, RomError> {
        let header = Header::try_from(data.as_slice())?;

        let fat_table = region(&data, "FAT", header.fat)?;
        let fat = parse_fat(fat_table);

        for (id, entry) in fat.iter().enumerate() {
            if entry.start > entry.end || entry.end as usize > data.len() {
                return Err(RomError::BadFatEntry {
                    id,
                    start: entry.start,
                    end: entry.end,
                });
            }
        }

        let fnt_table = region(&data, "FNT", header.fnt)?;
        let named_files = parse_fnt(fnt_table)?;

        if let Some(bad) = named_files.iter().find(|f| usize::from(f.id) >= fat.len()) {
            return Err(RomError::NamedFileOutOfFat {
                path: bad.path.clone(),
                id: bad.id,
            });
        }

        let arm9_overlays = parse_overlay_table(region(
            &data,
            "table des overlays ARM9",
            header.arm9_overlays,
        )?);
        let arm7_overlays = parse_overlay_table(region(
            &data,
            "table des overlays ARM7",
            header.arm7_overlays,
        )?);

        // `chain` met les deux listes bout à bout, le temps de les parcourir.
        if let Some(bad) = arm9_overlays
            .iter()
            .chain(&arm7_overlays)
            .find(|o| o.file_id as usize >= fat.len())
        {
            return Err(RomError::OverlayOutOfFat {
                overlay_id: bad.id,
                file_id: bad.file_id,
            });
        }

        // Les deux programmes doivent tenir dans le fichier.
        region(&data, "programme ARM9", header.arm9.region())?;
        region(&data, "programme ARM7", header.arm7.region())?;

        Ok(Rom {
            data,
            header,
            fat,
            named_files,
            arm9_overlays,
            arm7_overlays,
            replaced: HashMap::new(),
        })
    }

    /// Les 512 octets de l'en-tête, tels quels (`header.bin` chez ndstool).
    pub fn header_bytes(&self) -> &[u8] {
        // `Header::try_from` a déjà exigé au moins 512 octets.
        &self.data[..HEADER_SIZE]
    }

    /// Le programme ARM9, à la taille annoncée par l'en-tête.
    pub fn arm9_data(&self) -> &[u8] {
        self.slice(self.header.arm9.region())
    }

    /// Les 12 octets qui suivent le programme ARM9 dans la ROM, s'ils commencent par
    /// la marque `21 06 C0 DE` [DS][COMMUNAUTÉ] (ndstool les ajoute à `arm9.bin`).
    ///
    /// [CRA][CONFIRMÉ EXP-003] : présents dans la ROM USA (marque, puis 0xB68 : la
    /// position des paramètres de module dans le programme).
    pub fn arm9_footer(&self) -> Option<&[u8]> {
        let start = self.header.arm9.rom_offset as usize + self.header.arm9.size as usize;
        let footer = self.data.get(start..start + ARM9_FOOTER_SIZE)?;
        footer.starts_with(&NITROCODE).then_some(footer)
    }

    /// Les octets du bloc que le programme ARM9 recopie au démarrage à l'adresse `address`
    /// (un « autoload » : l'ITCM en `0x01FF8000`, la DTCM en `0x027E0000`), sans sa partie
    /// remise à zéro ; `None` si aucun bloc ne part là.
    ///
    /// Image : à la fin du programme, une valise et son étiquette. Les « paramètres de
    /// module » (leur place est le deuxième mot du pied de page) donnent l'étiquette (la
    /// liste des blocs : adresse de destination, taille, taille remise à zéro, 12 octets
    /// chacun) et où commence la valise (les données des blocs, mises bout à bout dans
    /// l'ordre de la liste) [DS][COMMUNAUTÉ : NitroSDK, `_start_ModuleParams`].
    /// [CRA][CONFIRMÉ EXP-068] : ITCM puis DTCM ; leurs octets sont ceux que dsd extrait.
    pub fn arm9_autoload(&self, address: u32) -> Option<&[u8]> {
        let code = self.arm9_data();
        let base = self.header.arm9.ram_address;
        // Une adresse en RAM → sa place dans le programme (copié tel quel en `base`).
        let at = |ram: u32| ram.checked_sub(base).map(|o| o as usize);
        let params = read_u32_le(self.arm9_footer()?, 4) as usize;
        let word = |i: usize| {
            (params + 4 * i + 4 <= code.len()).then(|| read_u32_le(code, params + 4 * i))
        };
        let (list, list_end, mut data) = (at(word(0)?)?, at(word(1)?)?, at(word(2)?)?);
        for entry in (list..list_end).step_by(12) {
            let dest = read_u32_le(code.get(entry..entry + 12)?, 0);
            let size = read_u32_le(code, entry + 4) as usize;
            if dest == address {
                return code.get(data..data + size);
            }
            data += size;
        }
        None
    }

    /// Le programme ARM7, à la taille annoncée par l'en-tête.
    pub fn arm7_data(&self) -> &[u8] {
        self.slice(self.header.arm7.region())
    }

    /// La table des overlays ARM9 brute (`y9.bin` chez ndstool).
    pub fn arm9_overlay_table(&self) -> &[u8] {
        self.slice(self.header.arm9_overlays)
    }

    /// La table des overlays ARM7 brute (`y7.bin` chez ndstool).
    pub fn arm7_overlay_table(&self) -> &[u8] {
        self.slice(self.header.arm7_overlays)
    }

    /// La bannière (icône et titres du menu DS), ou `None` si elle est absente,
    /// hors du fichier, ou d'une version inconnue.
    ///
    /// Sa taille n'est pas dans l'en-tête : elle dépend de sa version, lue dans ses
    /// 2 premiers octets [DS][SOURCE GBATEK].
    pub fn banner(&self) -> Option<&[u8]> {
        let start = self.header.banner_offset as usize;
        if start == 0 {
            return None;
        }
        let version = read_u16_le(self.data.get(start..start + 2)?, 0);
        let size = match version {
            0x0001 => 0x840,
            0x0002 => 0x940,
            0x0003 => 0xA40,
            0x0103 => 0x23C0,
            _ => return None,
        };
        self.data.get(start..start + size)
    }

    /// La zone `r`, déjà vérifiée dans `from_bytes` : cet indexage ne peut pas paniquer.
    fn slice(&self, r: Region) -> &[u8] {
        let start = r.offset as usize;
        &self.data[start..start + r.size as usize]
    }

    /// Les overlays de l'ARM9, dans l'ordre de la table (`y9.bin`).
    pub fn arm9_overlays(&self) -> &[Overlay] {
        &self.arm9_overlays
    }

    /// Les overlays de l'ARM7, dans l'ordre de la table (`y7.bin`).
    pub fn arm7_overlays(&self) -> &[Overlay] {
        &self.arm7_overlays
    }

    /// Les octets d'un overlay tels qu'ils sont rangés dans la ROM (compressés s'il l'est).
    ///
    /// `None` si l'overlay désigne un fichier absent de la FAT : impossible pour un
    /// overlay venu de cette `Rom` (vérifié dans `from_bytes`), possible pour un autre.
    pub fn overlay_data(&self, overlay: &Overlay) -> Option<&[u8]> {
        self.file_data(overlay.file_id as usize)
    }

    /// L'en-tête décodé.
    pub fn header(&self) -> &Header {
        &self.header
    }

    /// Toutes les entrées de la FAT, dans l'ordre des IDs de fichiers.
    pub fn fat(&self) -> &[FatEntry] {
        &self.fat
    }

    /// Nombre de fichiers déclarés dans la FAT (fichiers nommés + overlays).
    pub fn file_count(&self) -> usize {
        self.fat.len()
    }

    /// Le contenu du fichier numéro `id`, ou `None` si cet ID n'existe pas.
    ///
    /// La tranche rendue **emprunte** la `Rom` : elle ne peut pas lui survivre.
    pub fn file_data(&self, id: usize) -> Option<&[u8]> {
        let entry = self.fat.get(id)?;
        // Limites vérifiées dans `from_bytes` : cet indexage ne peut pas paniquer.
        Some(&self.data[entry.start as usize..entry.end as usize])
    }

    /// Les fichiers nommés, un par un, dans l'ordre de la FNT.
    ///
    /// Les overlays n'ont pas de nom : ils n'apparaissent pas ici.
    pub fn files(&self) -> impl Iterator<Item = RomFile<'_>> {
        self.named_files.iter().map(|named| RomFile {
            path: &named.path,
            id: named.id,
            // Un fichier remplacé d'abord ; sinon celui de la ROM (IDs vérifiés dans
            // `from_bytes` : toujours présents dans la FAT).
            data: self.replaced.get(&named.path).map_or_else(
                || self.file_data(usize::from(named.id)).expect("ID vérifié"),
                Vec::as_slice,
            ),
        })
    }

    /// Le fichier dont le chemin est `path` (par ex. `"model_hi/body_parts/AB_01_H.nsbmdlz"`).
    pub fn file(&self, path: &str) -> Option<RomFile<'_>> {
        self.files().find(|file| file.path == path)
    }

    /// La couche de remplacement : désormais, [`Rom::file`] et [`Rom::files`] rendent `data` à
    /// la place du fichier `path` de la ROM (une traduction prise dans une autre ROM, un fichier
    /// d'un dossier…). Seul un fichier qui existe peut être remplacé : rend `false` sinon, sans
    /// rien changer. [`Rom::file_data`], qui lit par numéro, rend toujours l'original.
    pub fn replace_file(&mut self, path: &str, data: Vec<u8>) -> bool {
        let known = self.named_files.iter().any(|named| named.path == path);
        if known {
            self.replaced.insert(path.to_owned(), data);
        }
        known
    }

    /// Retire tous les remplacements : la ROM redevient celle du fichier.
    pub fn clear_replacements(&mut self) {
        self.replaced.clear();
    }
}

/// La zone `r` du fichier, ou une erreur si elle déborde.
///
/// `'a` relie la sortie à `data` : la tranche rendue est une fenêtre sur `data`,
/// et pas sur `name`.
fn region<'a>(data: &'a [u8], name: &'static str, r: Region) -> Result<&'a [u8], RomError> {
    let start = r.offset as usize;
    let out_of_bounds = RomError::RegionOutOfBounds {
        name,
        offset: r.offset,
        size: r.size,
        rom_len: data.len(),
    };
    let end = start
        .checked_add(r.size as usize)
        .ok_or(out_of_bounds.clone())?;
    data.get(start..end).ok_or(out_of_bounds)
}
