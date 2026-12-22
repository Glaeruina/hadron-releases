//! Les noms anglais que le jeu affiche (« Sniper Gun », « Practice Stage »), tirés de
//! `msg/parts_name.cbmg`, et rattachés aux fiches (Phase 8, sous-étape 7).
//!
//! Image : un annuaire (le fichier de messages, 402 noms rangés par famille) et des fiches
//! sans numéro de téléphone. Aucun champ des fiches ne donne le numéro de leur nom (cherché
//! octet par octet) : le jeu les relie par une table de son code, pas encore lue. En
//! attendant, trois règles d'**ordre**, vérifiées contre le catalogue de l'ARM9 pour les pièces et les arènes, fausses pour les corps (H-051, M6-a ; les écrans lisent le catalogue, `catalog_rows`) :
//!
//! - **pièces** (pistolets, bombes, pods, jambes) : on parcourt les fiches dans l'ordre de
//!   leurs noms de fichier ; chaque **nom de code** (`GU_SNIPER`, en tête de fiche) vu pour
//!   la première fois prend le nom suivant du bloc de sa famille ; une fiche dont le nom de
//!   code est déjà apparu est une **copie** (`gun00a` = `GU_BASIC`), sans nom à elle. Les
//!   comptes tombent juste dans les quatre familles (59, 49, 52, 23 : test
//!   `display_names`), et les variantes suivent (`BM_IDLING_D` → « Burrow Bomb D ») ;
//! - **arènes** : les fiches qui ont des collisions (46 sur 49), dans l'ordre, prennent les
//!   46 noms du bloc (`stage018` → « Practice Stage », l'arène du garage) ;
//! - **corps** : leur préfixe est une **série** (`SF` → « Shining Fighter »), et dix séries
//!   ont un trio de noms (`SF_01` → « Ray Mk III », recoupé par la communauté Redux, comme
//!   `TF_03` → « Stinger » et `LS_03` → « Bit »). Les autres (`SP`, `SS`, `SV`, `WS`, `TE`,
//!   `UG`) ne gardent que leur série : l'ordre simple y contredit `SP_07` = « Ray Mk II »
//!   (vu au garage, EXP-017).

use hadron_formats::{
    BOMB_SIZE, Bomb, GUN_SIZE, Gun, LEG_SIZE, Leg, Message, POD_SIZE, Pod, STAGE_SIZE, Stage,
    StageSlot, read_messages,
};
use hadron_rom::Rom;

use crate::AssetError;
use crate::file::{plain_file, sheet_names};
use crate::tuning::read_sheet;

/// Le fichier des noms des pièces, des Robos et des arènes.
pub const PARTS_NAME_FILE: &str = "msg/parts_name.cbmg";

/// Le nom d'une fiche, tel que le jeu l'affiche.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DisplayName {
    /// La fiche (`gun005`).
    pub sheet: String,
    /// Son nom (`Sniper Gun`) ; pour une copie, celui de l'original ; `None` : aucun
    /// (`gun998`, `gun999` ; arène sans collisions).
    pub name: Option<String>,
    /// La fiche reprend le nom de code d'une fiche précédente (`gun00a` = `GU_BASIC`).
    pub copy: bool,
}

/// Le premier message de chaque bloc, et le nombre de messages : lus dans le fichier
/// (`parts_name`, 402 messages) `[CRA]`.
const BOMBS: (usize, usize) = (170, 49);
const GUNS: (usize, usize) = (219, 59);
const LEGS: (usize, usize) = (278, 23);
const PODS: (usize, usize) = (301, 52);
const ARENAS: (usize, usize) = (353, 46);

/// Les séries de corps : préfixe, message du nom de la série, premier message du trio de
/// noms (`None` : pas de trio sûr).
const SERIES: [(&str, usize, Option<usize>); 16] = [
    ("AB", 6, Some(0)),
    ("BB", 7, Some(3)),
    ("FO", 8, Some(83)),
    ("FV", 9, Some(86)),
    ("LR", 12, Some(121)),
    ("LS", 13, Some(124)),
    ("LT", 14, Some(127)),
    ("MG", 15, Some(130)),
    ("SF", 16, Some(137)),
    ("SP", 17, None),
    ("SS", 18, None),
    ("SV", 19, None),
    ("TF", 20, Some(159)),
    ("WS", 21, None),
    // « Illegal 1 » et « Illegal 2 » (messages 10 et 11) : lequel est lequel est inconnu ;
    // on prend le mot commun, « Illegal » (message 22).
    ("TE", 22, None),
    ("UG", 22, None),
];

/// Les noms affichés des fiches de la famille `family` (`gun`, `bomb`, `pod`, `leg`, `stage`,
/// `body`), dans l'ordre des fiches.
pub fn display_names(rom: &Rom, family: &str) -> Result<Vec<DisplayName>, AssetError> {
    let messages =
        read_messages(&plain_file(rom, PARTS_NAME_FILE)?).map_err(|source| AssetError::Format {
            path: PARTS_NAME_FILE.to_owned(),
            source,
        })?;
    let sheets = sheet_names(rom, family);
    let path = |sheet: &str| format!("perform/{family}/{sheet}.bin");
    match family {
        "gun" => by_first_sight(&messages, GUNS, &sheets, |s| {
            Ok(read_sheet::<Gun>(rom, &path(s), GUN_SIZE)?.name())
        }),
        "bomb" => by_first_sight(&messages, BOMBS, &sheets, |s| {
            Ok(read_sheet::<Bomb>(rom, &path(s), BOMB_SIZE)?.name())
        }),
        "pod" => by_first_sight(&messages, PODS, &sheets, |s| {
            Ok(read_sheet::<Pod>(rom, &path(s), POD_SIZE)?.name())
        }),
        "leg" => by_first_sight(&messages, LEGS, &sheets, |s| {
            Ok(read_sheet::<Leg>(rom, &path(s), LEG_SIZE)?.name())
        }),
        "stage" => {
            let mut next = ARENAS.0;
            sheets
                .into_iter()
                .map(|sheet| {
                    let stage: Stage = read_sheet(rom, &path(&sheet), STAGE_SIZE)?;
                    let fights = !stage.name(StageSlot::Collision).is_empty();
                    let name = (fights && next < ARENAS.0 + ARENAS.1).then(|| {
                        next += 1;
                        messages[next - 1].text.clone()
                    });
                    Ok(DisplayName {
                        sheet,
                        name,
                        copy: false,
                    })
                })
                .collect()
        }
        "body" => Ok(sheets
            .into_iter()
            .map(|sheet| DisplayName {
                name: body_name(&messages, &sheet),
                sheet,
                copy: false,
            })
            .collect()),
        _ => Err(AssetError::MissingFile(format!(
            "perform/{family} : pas de noms"
        ))),
    }
}

/// La règle des pièces : chaque nom de code vu pour la première fois prend le nom suivant du
/// bloc `(premier, nombre)` ; `code` lit le nom de code d'une fiche.
fn by_first_sight(
    messages: &[Message],
    (first, count): (usize, usize),
    sheets: &[String],
    code: impl Fn(&str) -> Result<String, AssetError>,
) -> Result<Vec<DisplayName>, AssetError> {
    // Les noms de code déjà vus, et le nom qu'ils ont reçu (ou non, une fois le bloc épuisé).
    let mut seen: Vec<(String, Option<String>)> = Vec::new();
    sheets
        .iter()
        .map(|sheet| {
            let code = code(sheet)?;
            if let Some((_, name)) = seen.iter().find(|(c, _)| *c == code) {
                return Ok(DisplayName {
                    sheet: sheet.clone(),
                    name: name.clone(),
                    copy: true,
                });
            }
            let rank = seen.len();
            let name = (rank < count).then(|| messages[first + rank].text.clone());
            seen.push((code, name.clone()));
            Ok(DisplayName {
                sheet: sheet.clone(),
                name,
                copy: false,
            })
        })
        .collect()
}

/// Le nom d'un corps : `Ray Mk III, Shining Fighter` (trio connu), ou la série seule
/// (`Special`).
fn body_name(messages: &[Message], sheet: &str) -> Option<String> {
    let (prefix, number) = sheet.split_once('_')?;
    let (_, series, trio) = SERIES.iter().find(|(p, _, _)| *p == prefix)?;
    let series = &messages[*series].text;
    let robo = trio.and_then(|first| {
        let rank = number.parse::<usize>().ok()?.checked_sub(1)?;
        (rank < 3).then(|| &messages[first + rank].text)
    });
    Some(match robo {
        Some(robo) => format!("{robo}, {series}"),
        None => series.clone(),
    })
}
