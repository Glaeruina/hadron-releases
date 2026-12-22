//! Les animations de matériau (`BMA0`, `.nsbma`) de **toute** la ROM USA, y compris celles
//! qui seraient rangées dans les archives NARC.
//!
//! Vérifie : lecture sans erreur, au moins une image, chaque matériau animé présent dans le
//! modèle du même nom, des tailles cohérentes (les valeurs lues par le jeu remplissent le
//! bloc `MAT0`, au bourrage près), des couleurs sans bit 15 et des opacités de 0 à 31.
//! Lancer avec `-- --nocapture` pour lire l'inventaire (quelles pistes bougent). Sans ROM,
//! le test l'annonce et s'arrête.

use std::collections::{BTreeMap, BTreeSet};

use hadron_formats::{
    MatAlphaTrack, MatColorAnimation, MatColorMaterial, MatColorTrack, Material,
    read_mat_color_animations, read_models,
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

/// Le chemin sans sa dernière extension : `model_lo/effect/charge.nsbmalz` →
/// `model_lo/effect/charge`.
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
fn color_samples(track: &MatColorTrack) -> usize {
    match track {
        MatColorTrack::Constant(_) => 0,
        MatColorTrack::Samples { values, .. } => values.len(),
    }
}

fn alpha_samples(track: &MatAlphaTrack) -> usize {
    match track {
        MatAlphaTrack::Constant(_) => 0,
        MatAlphaTrack::Samples { values, .. } => values.len(),
    }
}

/// Contrôle indépendant des tailles, en relisant les mots bruts de l'animation (et non par
/// notre lecteur) : les plages de valeurs, mises bout à bout, doivent couvrir la zone qui
/// suit la liste des matériaux jusqu'à la fin du bloc `MAT0`, avec au plus 3 octets nuls de
/// bourrage entre deux plages ou à la fin. Renvoie les mots des pistes, pour l'inventaire.
fn check_sizes(path: &str, bytes: &[u8], animation: &MatColorAnimation) -> Vec<(usize, u32)> {
    let mat0 = u32_at(bytes, 0x10) as usize;
    assert_eq!(&bytes[mat0..mat0 + 4], b"MAT0", "{path}");
    let block_end = mat0 + u32_at(bytes, mat0 + 4) as usize;
    // Une seule animation par fichier dans CRA : la première de la liste.
    let list = mat0 + 8;
    let first = list + u16_at(bytes, list + 6) + 4;
    let start = mat0 + u32_at(bytes, first) as usize;
    assert_eq!(&bytes[start..start + 4], b"M\0AM", "{path}");
    let dict = start + 8;
    let entries = dict + u16_at(bytes, dict + 6);
    assert_eq!(u16_at(bytes, entries), 20, "{path} : entrée de matériau");
    let values_start = dict + u16_at(bytes, dict + 2);
    let mut ranges = Vec::new();
    let mut words = Vec::new();
    for (m, material) in animation.materials.iter().enumerate() {
        let counts = [
            (color_samples(&material.diffuse), 2),
            (color_samples(&material.ambient), 2),
            (color_samples(&material.specular), 2),
            (color_samples(&material.emission), 2),
            (alpha_samples(&material.alpha), 1),
        ];
        for (k, (count, size)) in counts.into_iter().enumerate() {
            let word = u32_at(bytes, entries + 4 + m * 20 + k * 4);
            words.push((k, word));
            if word & 0x2000_0000 != 0 {
                assert_eq!(count, 0, "{path} : piste {k} constante");
                continue;
            }
            let p = start + (word & 0xFFFF) as usize;
            ranges.push((p, p + count * size));
        }
    }
    ranges.sort_unstable();
    ranges.dedup();
    let check_gap = |from: usize, to: usize| {
        assert!(to >= from, "{path} : plage à cheval sur la précédente");
        assert!(to - from <= 3, "{path} : {} octets non lus", to - from);
        assert!(
            bytes[from..to].iter().all(|&b| b == 0),
            "{path} : bourrage non nul à 0x{from:X}"
        );
    };
    let mut end = values_start;
    for &(a, b) in &ranges {
        check_gap(end, a);
        end = b;
    }
    assert!(end <= block_end, "{path} : valeurs au-delà du bloc");
    check_gap(end, block_end);
    words
}

/// La forme d'une piste pour l'inventaire : `constante`, `pas 1`…
fn shape(word: u32) -> String {
    if word & 0x2000_0000 != 0 {
        "constante".to_string()
    } else {
        format!("pas {}", 1 << (word >> 30))
    }
}

/// Les noms des pistes qui bougent vraiment (au moins deux valeurs différentes).
fn moving(material: &MatColorMaterial, frame_count: u16) -> Vec<&'static str> {
    let names = ["diffuse", "ambiante", "spéculaire", "émise", "opacité"];
    let value = |f: u16, k: usize| {
        let v = material.at(f);
        [v.diffuse, v.ambient, v.specular, v.emission, v.alpha][k]
    };
    (0..5)
        .filter(|&k| (0..frame_count).any(|f| value(f, k) != value(0, k)))
        .map(|k| names[k])
        .collect()
}

#[test]
fn every_mat_color_animation_reads() {
    let Some(rom) = rom() else {
        return;
    };
    // Les matériaux de chaque modèle (nom → matériau), rangés par chemin sans extension.
    let models: BTreeMap<String, BTreeMap<String, Material>> = all_files(rom, b"BMD0")
        .into_iter()
        .map(|(path, data)| {
            let list = read_models(&data).unwrap_or_else(|e| panic!("{path} : {e}"));
            let materials = list
                .into_iter()
                .flat_map(|m| m.materials.into_iter().map(|mat| (mat.name.clone(), mat)))
                .collect();
            (base(&path), materials)
        })
        .collect();
    // Les matériaux dont l'animation change les couleurs du fichier dès l'image 0.
    let mut recolored = BTreeSet::new();
    let (mut files, mut materials) = (0, 0);
    let mut shapes: BTreeMap<(usize, String), usize> = BTreeMap::new();
    let mut moves: BTreeMap<&str, usize> = BTreeMap::new();
    let mut flags: BTreeMap<u16, usize> = BTreeMap::new();
    let mut constants: BTreeMap<(usize, u16), usize> = BTreeMap::new();
    for (path, data) in all_files(rom, b"BMA0") {
        let list = read_mat_color_animations(&data).unwrap_or_else(|e| panic!("{path} : {e}"));
        assert_eq!(list.len(), 1, "{path} : une animation par fichier");
        let model = models
            .get(&base(&path))
            .unwrap_or_else(|| panic!("{path} : pas de modèle du même nom"));
        files += 1;
        for animation in &list {
            assert!(animation.frame_count > 0, "{path}");
            assert!(!animation.materials.is_empty(), "{path}");
            *flags.entry(animation.flag).or_default() += 1;
            let mut line = Vec::new();
            for (k, word) in check_sizes(&path, &data, animation) {
                *shapes.entry((k, shape(word))).or_default() += 1;
                if word & 0x2000_0000 != 0 {
                    *constants.entry((k, word as u16)).or_default() += 1;
                }
                // Bits 16 à 28 : le nombre d'images (pistes constantes ou au pas de 1).
                if word & 0x2000_0000 != 0 || word >> 30 == 0 {
                    assert_eq!(
                        (word >> 16 & 0x1FFF) as u16,
                        animation.frame_count,
                        "{path} : piste {k}, mot 0x{word:08X}"
                    );
                }
            }
            for material in &animation.materials {
                let own = model.get(&material.name).unwrap_or_else(|| {
                    panic!("{path} : matériau {} absent du modèle", material.name)
                });
                materials += 1;
                let (light, _) = material.at(0).apply(own.light, own.polygon_attr);
                if light != own.light {
                    recolored.insert(format!(
                        "{path} {} : DIF_AMB 0x{:08X} → 0x{:08X}, SPE_EMI 0x{:08X} → 0x{:08X}",
                        material.name,
                        own.light.diffuse_ambient.0,
                        light.diffuse_ambient.0,
                        own.light.specular_emission.0,
                        light.specular_emission.0
                    ));
                }
                for f in 0..animation.frame_count {
                    let v = material.at(f);
                    for c in [v.diffuse, v.ambient, v.specular, v.emission] {
                        assert_eq!(c & 0x8000, 0, "{path} : bit 15 d'une couleur");
                    }
                    assert!(v.alpha <= 31, "{path} : opacité {}", v.alpha);
                }
                let m = moving(material, animation.frame_count);
                for name in &m {
                    *moves.entry(name).or_default() += 1;
                }
                line.push(format!("{} {m:?}", material.name));
            }
            eprintln!(
                "  {path} ({} images) : {}",
                animation.frame_count,
                line.join(", ")
            );
        }
    }
    eprintln!("{files} fichiers, {materials} matériaux animés");
    eprintln!("octets +0x06 de l'en-tête : {flags:?}");
    eprintln!("pistes qui bougent : {moves:?}");
    let names = ["diffuse", "ambiante", "spéculaire", "émise", "opacité"];
    for ((k, s), n) in &shapes {
        eprintln!("  {:<10} {s:<10} {n}", names[*k]);
    }
    for ((k, v), n) in &constants {
        eprintln!("  constante {:<10} 0x{v:04X} : {n}", names[*k]);
    }
    eprintln!(
        "{} matériaux recolorés dès l'image 0 par leur animation :",
        recolored.len()
    );
    for line in &recolored {
        eprintln!("  {line}");
    }
    // Relevé du 2026-11-20 : aucun. Les couleurs constantes d'une animation sont celles du
    // matériau du modèle ; les couleurs animées partent de celles du modèle.
    assert!(recolored.is_empty(), "{recolored:#?}");
    assert!(files >= 7, "{files} fichiers");
}
