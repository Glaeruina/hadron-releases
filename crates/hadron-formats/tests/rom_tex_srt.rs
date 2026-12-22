//! Les animations de texture (`BTA0`, `.nsbta`) de **toute** la ROM USA, y compris celles
//! rangées dans les archives (`stage/…lz/stg.nsbta`, dioramas).
//!
//! Vérifie : lecture sans erreur, au moins une image, chaque matériau animé présent dans le
//! modèle du même nom, et des tailles cohérentes (les valeurs lues par le jeu remplissent
//! exactement le bloc `SRT0`, à l'alignement près). Lancer avec `-- --nocapture` pour lire
//! l'inventaire (quelles pistes bougent). Sans ROM, le test l'annonce et s'arrête.

use std::collections::{BTreeMap, BTreeSet};

use hadron_formats::{
    TexSrtAnimation, TexSrtMaterial, TexSrtRotation, TexSrtTrack, read_models,
    read_tex_srt_animations,
};
use hadron_rom::{LZ10_MAGIC, NARC_MAGIC, Narc, Rom, decompress_lz10};

use crate::files::rom;

/// Renvoie les octets en clair : décompressés s'ils commencent comme un flux LZ10 valide.
fn unwrap_lz10(data: &[u8]) -> Vec<u8> {
    if data.first() == Some(&LZ10_MAGIC)
        && let Ok(plain) = decompress_lz10(data)
    {
        return plain;
    }
    data.to_vec()
}

/// Le chemin sans sa dernière extension : `model_lo/effect/GUN_FIRE.nsbtalz` →
/// `model_lo/effect/GUN_FIRE`, `stage/stage015.lz/stg.nsbta` → `stage/stage015.lz/stg`.
fn base(path: &str) -> String {
    match path.rfind('.') {
        Some(dot) if dot > path.rfind('/').map_or(0, |s| s + 1) => path[..dot].to_string(),
        _ => path.to_string(),
    }
}

/// Tous les fichiers de la ROM dont les octets en clair commencent par `magic`, y compris
/// dans les archives NARC : (chemin, octets).
fn all_files(rom: &Rom, magic: &[u8; 4]) -> Vec<(String, Vec<u8>)> {
    let mut found = Vec::new();
    for file in rom.files() {
        let data = unwrap_lz10(file.data);
        if data.starts_with(magic) {
            found.push((file.path.to_string(), data));
        } else if data.starts_with(NARC_MAGIC)
            && let Ok(narc) = Narc::from_bytes(data)
        {
            for inner in narc.files() {
                let inner_data = unwrap_lz10(inner.data);
                if inner_data.starts_with(magic) {
                    found.push((format!("{}/{}", file.path, inner.path), inner_data));
                }
            }
        }
    }
    found
}

fn u16_at(b: &[u8], p: usize) -> usize {
    usize::from(u16::from_le_bytes([b[p], b[p + 1]]))
}

fn u32_at(b: &[u8], p: usize) -> u32 {
    u32::from_le_bytes(b[p..p + 4].try_into().unwrap())
}

/// Le nombre d'échantillons qu'a lus notre lecteur pour une piste (0 si constante).
fn samples(track: &TexSrtTrack) -> usize {
    match track {
        TexSrtTrack::Constant(_) => 0,
        TexSrtTrack::Samples { values, .. } => values.len(),
    }
}

fn rotation_samples(track: &TexSrtRotation) -> usize {
    match track {
        TexSrtRotation::Constant(_) => 0,
        TexSrtRotation::Samples { values, .. } => values.len(),
    }
}

/// Contrôle indépendant des tailles, en relisant les mots bruts de l'animation (et non par
/// notre lecteur) : les plages de valeurs, mises bout à bout, doivent couvrir exactement la
/// zone qui suit la liste des matériaux jusqu'à la fin du bloc `SRT0` (au plus 3 octets de
/// bourrage). Renvoie les mots d'informations des pistes, pour l'inventaire.
fn check_sizes(path: &str, bytes: &[u8], animation: &TexSrtAnimation) -> Vec<(usize, u32)> {
    let srt0 = u32_at(bytes, 0x10) as usize;
    assert_eq!(&bytes[srt0..srt0 + 4], b"SRT0", "{path}");
    let block_end = srt0 + u32_at(bytes, srt0 + 4) as usize;
    // Une seule animation par fichier dans CRA : la première de la liste.
    let list = srt0 + 8;
    let first = list + u16_at(bytes, list + 6) + 4;
    let start = srt0 + u32_at(bytes, first) as usize;
    let dict = start + 8;
    let entries = dict + u16_at(bytes, dict + 6);
    let entry_size = u16_at(bytes, entries);
    assert_eq!(entry_size, 40, "{path} : entrée de matériau");
    let values_start = dict + u16_at(bytes, dict + 2);
    let mut ranges = Vec::new();
    let mut infos = Vec::new();
    // Les mots que le jeu ne lit pas, entre les valeurs, sont des zéros ou des copies des
    // valeurs constantes des pistes de l'animation (voir `nsbta.md`).
    let mut spare = BTreeSet::from([0u32]);
    for (m, material) in animation.materials.iter().enumerate() {
        let counts = [
            samples(&material.scale_s),
            samples(&material.scale_t),
            rotation_samples(&material.rotation),
            samples(&material.translation_s),
            samples(&material.translation_t),
        ];
        for (k, count) in counts.into_iter().enumerate() {
            let p = entries + 4 + m * 40 + k * 8;
            let (info, data) = (u32_at(bytes, p), u32_at(bytes, p + 4));
            infos.push((k, info));
            if info & 0x2000_0000 != 0 {
                assert_eq!(count, 0, "{path} : piste {k} constante");
                spare.insert(data);
                continue;
            }
            // Rotation : un mot (sinus, cosinus) par échantillon ; sinon 2 ou 4 octets.
            let size = if k == 2 || info & 0x1000_0000 == 0 {
                4
            } else {
                2
            };
            ranges.push((start + data as usize, start + data as usize + count * size));
        }
    }
    ranges.sort_unstable();
    ranges.dedup();
    // Ce qui sépare deux plages (ou suit la dernière) : rien que des mots « de réserve ».
    let check_gap = |from: usize, to: usize| {
        let from = from.next_multiple_of(4);
        assert!(to >= from, "{path} : plage à cheval sur la précédente");
        assert!(to - from <= 36, "{path} : {} octets non lus", to - from);
        for p in (from..to).step_by(4) {
            let word = u32_at(bytes, p);
            assert!(
                spare.contains(&word),
                "{path} : mot 0x{word:X} non lu à 0x{p:X}"
            );
        }
    };
    let mut end = values_start;
    for &(a, b) in &ranges {
        // Une plage commence après la précédente (jamais à cheval) ; entre les deux, au
        // plus quelques mots de réserve.
        check_gap(end, a);
        end = b;
    }
    assert!(end <= block_end, "{path} : valeurs au-delà du bloc");
    check_gap(end, block_end);
    infos
}

/// La forme d'une piste pour l'inventaire : `const`, `pas 1 16 bits`…
fn shape(k: usize, info: u32) -> String {
    if info & 0x2000_0000 != 0 {
        return "constante".to_string();
    }
    let bits = if k == 2 {
        "sin-cos"
    } else if info & 0x1000_0000 != 0 {
        "16 bits"
    } else {
        "32 bits"
    };
    format!("pas {} {bits}", 1 << (info >> 30))
}

/// Les noms des pistes qui bougent vraiment (au moins deux valeurs différentes au fil des
/// images), pour l'inventaire.
fn moving(material: &TexSrtMaterial, frame_count: u16) -> Vec<&'static str> {
    let mut names = Vec::new();
    let frames = 0..frame_count;
    let varies = |f: &dyn Fn(u16) -> i64| {
        let first = f(0);
        frames.clone().any(|i| f(i) != first)
    };
    let at = |i: u16| material.at(i);
    if varies(&|i| i64::from(at(i).scale[0])) {
        names.push("échelle S");
    }
    if varies(&|i| i64::from(at(i).scale[1])) {
        names.push("échelle T");
    }
    if varies(&|i| i64::from(at(i).rotation.sin) << 16 | i64::from(at(i).rotation.cos)) {
        names.push("rotation");
    }
    if varies(&|i| i64::from(at(i).translation[0])) {
        names.push("déplacement S");
    }
    if varies(&|i| i64::from(at(i).translation[1])) {
        names.push("déplacement T");
    }
    names
}

#[test]
fn every_tex_srt_animation_reads() {
    let Some(rom) = rom() else {
        return;
    };
    // Les matériaux de chaque modèle, rangés par chemin sans extension.
    let models: BTreeMap<String, BTreeSet<String>> = all_files(rom, b"BMD0")
        .into_iter()
        .map(|(path, data)| {
            let list = read_models(&data).unwrap_or_else(|e| panic!("{path} : {e}"));
            let names = list
                .iter()
                .flat_map(|m| m.materials.iter().map(|mat| mat.name.clone()))
                .collect();
            (base(&path), names)
        })
        .collect();
    let (mut files, mut animations, mut materials) = (0, 0, 0);
    let mut shapes: BTreeMap<(usize, String), usize> = BTreeMap::new();
    let mut moves: BTreeMap<&str, usize> = BTreeMap::new();
    let mut headers: BTreeMap<(u8, u8), usize> = BTreeMap::new();
    let mut lengths: BTreeMap<String, usize> = BTreeMap::new();
    let mut families: BTreeMap<String, usize> = BTreeMap::new();
    let mut notable: BTreeSet<String> = BTreeSet::new();
    for (path, data) in all_files(rom, b"BTA0") {
        let list = read_tex_srt_animations(&data).unwrap_or_else(|e| panic!("{path} : {e}"));
        assert_eq!(list.len(), 1, "{path} : une animation par fichier");
        let model = models
            .get(&base(&path))
            .unwrap_or_else(|| panic!("{path} : pas de modèle du même nom"));
        files += 1;
        let family = path.split('/').take(2).collect::<Vec<_>>().join("/");
        let family = if ["stage/", "diorama/", "item/"]
            .iter()
            .any(|p| family.starts_with(p))
        {
            family.split('/').next().unwrap_or_default().to_string()
        } else {
            family
        };
        *families.entry(family).or_default() += 1;
        for animation in &list {
            assert!(animation.frame_count > 0, "{path}");
            assert!(!animation.materials.is_empty(), "{path}");
            animations += 1;
            *headers
                .entry((animation.flag, animation.tex_matrix_mode))
                .or_default() += 1;
            for (k, info) in check_sizes(&path, &data, animation) {
                let s = shape(k, info);
                if k == 2 && s != "constante" || s.starts_with("pas 2") || s.starts_with("pas 4") {
                    notable.insert(format!(
                        "{path} ({} images) : piste {k} {s}",
                        animation.frame_count
                    ));
                }
                *shapes.entry((k, s)).or_default() += 1;
                // Les 16 bits du bas : le nombre d'images pour une piste constante ou au pas
                // de 1 ; sinon la dernière image interpolée, avant la fin.
                let low = info & 0xFFFF;
                let expected = if info & 0x2000_0000 != 0 || info >> 30 == 0 {
                    u32::from(animation.frame_count)
                } else {
                    u32::from(animation.frame_count) - 2
                };
                assert_eq!(low, expected, "{path} : piste {k}, mot 0x{info:08X}");
                let tag = if info & 0x2000_0000 != 0 || info >> 30 == 0 {
                    if low == u32::from(animation.frame_count) {
                        "= images".to_string()
                    } else {
                        format!("≠ images ({low} / {})", animation.frame_count)
                    }
                } else {
                    format!(
                        "pas {} : images − 1 − bas = {}",
                        1 << (info >> 30),
                        i64::from(animation.frame_count) - 1 - i64::from(low)
                    )
                };
                *lengths.entry(tag).or_default() += 1;
            }
            for material in &animation.materials {
                assert!(
                    model.contains(&material.name),
                    "{path} : matériau {} absent du modèle",
                    material.name
                );
                materials += 1;
                for name in moving(material, animation.frame_count) {
                    *moves.entry(name).or_default() += 1;
                }
            }
        }
    }
    eprintln!("{files} fichiers, {animations} animations, {materials} matériaux animés");
    eprintln!("par famille : {families:?}");
    for line in &notable {
        eprintln!("  {line}");
    }
    eprintln!("octets +0x06, +0x07 de l'en-tête : {headers:?}");
    eprintln!("pistes qui bougent : {moves:?}");
    let names = [
        "échelle S",
        "échelle T",
        "rotation",
        "déplac. S",
        "déplac. T",
    ];
    for ((k, s), n) in &shapes {
        eprintln!("  {:<10} {s:<18} {n}", names[*k]);
    }
    for (tag, n) in &lengths {
        eprintln!("  16 bits du bas {tag} : {n}");
    }
    assert!(files >= 24, "{files} fichiers");
}
