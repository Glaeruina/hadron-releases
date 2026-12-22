//! Les langues de la ROM Europe (Phase 13, étape 13.4, [EXP-076]) : le jeu reste celui de la ROM
//! USA (code, tables, fiches, modèles) ; seuls les fichiers de langue viennent de la ROM Europe,
//! posés par-dessus grâce à la couche de remplacement de `Rom` ([`Rom::replace_file`]).
//!
//! Image : un livre en anglais dont on recolle chaque page traduite par-dessus l'originale ; une
//! page sans traduction reste en anglais.
//!
//! [EXP-076]: ../../../docs/experiments/EXP-076-rom-europe.md

use hadron_formats::move_message_last;
use hadron_rom::Rom;

use crate::AssetError;

/// Les fichiers pris dans la ROM Europe **sans suffixe** de langue : la police du texte,
/// redessinée pour laisser la place aux accents des majuscules `[CRA][EXP-076]`.
const EUROPE_FONTS: [&str; 1] = ["msg/nitro_font_latin_L.lz"];

/// Les messages que l'Europe a insérés, rangés en dernier pour retrouver les numéros des USA
/// (ceux de notre code) : `msg_system` 234 (« No. » dans la langue, que le code USA écrit
/// lui-même : il passe en [`NUMBER_PREFIX`]), `advice` 0 (vide) `[CRA][EXP-076]` (alignés
/// message par message).
const INSERTED: [(&str, usize); 2] = [("msg/msg_system.cbmg", 234), ("msg/advice.cbmg", 0)];

/// Le message de `msg_system` qui porte, dans une langue d'Europe, le « No. » d'un rang (« n° »,
/// « Nr. »…) ; absent de la ROM USA (417 messages).
pub const NUMBER_PREFIX: usize = 417;

/// Pose sur `rom` (la ROM USA) le dessin du personnage `name` de la carte (`chibi/<name>.lz`) tel que
/// la ROM `europe` l'a refait ; faux si l'une des deux ne l'a pas.
///
/// Deux seulement y diffèrent `[CRA][observation : les deux ROM comparées, 2026-12-16]`, par leurs
/// pixels et leurs couleurs (mêmes cellules, mêmes animations) : `lam`, le président Halburn, à qui
/// les USA donnent une copie du dessin de son majordome (`jiiya`) et l'Europe le sien, d'après son
/// portrait ; `woman`, une passante, sans ses couettes en Europe.
pub fn use_europe_chibi(rom: &mut Rom, europe: &Rom, name: &str) -> bool {
    let path = format!("chibi/{name}.lz");
    (europe.file(&path)).is_some_and(|file| rom.replace_file(&path, file.data.to_vec()))
}

/// Pose sur `rom` (la ROM USA) les fichiers de la langue `suffix` (`"fr"`, `"de"`, `"es"`,
/// `"it"`) de la ROM `europe`, plus sa police. La règle du jeu Europe : `nom_<langue>` s'il
/// existe, sinon `nom` (ici : celui des USA) `[CRA][hypothèse vérifiée EXP-076 : les 749
/// racines]`. Rend le nombre de fichiers remplacés.
pub fn use_europe_language(rom: &mut Rom, europe: &Rom, suffix: &str) -> Result<usize, AssetError> {
    let tail = format!("_{suffix}");
    let mut taken: Vec<(String, Vec<u8>)> = europe
        .files()
        .filter_map(|f| Some((f.path.strip_suffix(&tail)?.to_owned(), f.data.to_vec())))
        .collect();
    taken.extend(
        EUROPE_FONTS
            .iter()
            .filter_map(|&path| Some((path.to_owned(), europe.file(path)?.data.to_vec()))),
    );
    for (path, data) in &mut taken {
        if let Some(&(_, index)) = INSERTED.iter().find(|(p, _)| p == path) {
            move_message_last(data, index).map_err(|source| AssetError::Format {
                path: format!("{path}{tail}"),
                source,
            })?;
        }
    }
    // Un fichier qui n'existe qu'en Europe (trois scripts espagnols sans fichier de base) n'a
    // pas d'appelant dans le code USA : `replace_file` le laisse de côté.
    Ok(taken
        .into_iter()
        .map(|(path, data)| rom.replace_file(&path, data))
        .filter(|&replaced| replaced)
        .count())
}
