//! `hadron stages` : l'inventaire des arènes (Phase 8, sous-étape 6, palier 0).
//!
//! Image : avant de visiter 48 salles, on lit l'annuaire de l'immeuble. Chaque fiche
//! `perform/stage/stageNNN.bin` commence par une liste de **noms de fichiers** (le décor, les
//! collisions, la caméra de l'intro, la musique…) ; on la recopie, puis on ouvre les fichiers
//! nommés pour noter ce qui sort du rang :
//! 1. les noms de la fiche, quand ils ne suivent pas le numéro de la fiche ;
//! 2. les collisions (`_HIT`) : objets par famille de nom d'os, faces penchées, repères
//!    (`nul_1p`, `nul_2p`…) ; et les animations rangées avec le décor ;
//! 3. les fichiers de `stage/` qu'aucune fiche ne nomme ;
//! 4. les familles de noms d'os des collisions, et dans combien d'arènes on les trouve.
//!
//! Table des noms `[CRA][CONFIRMÉ EXP-036]` (vue dans les 48 fiches, rôles confirmés par
//! EXP-036 et EXP-014, qui a vu le jeu charger les fichiers de `stage001` au début du combat ;
//! caméras de victoire et de défaite : rails, EXP-041) :
//! 10 cases de 16 octets terminées par des zéros (`hadron_formats::Stage`).

use std::collections::{BTreeMap, BTreeSet};

use anyhow::Context;
use hadron_assets::load_collision_world;
use hadron_formats::{STAGE_SIZE, Stage, StageSlot, fx_to_f32, read_exact, read_models};
use hadron_rom::{Narc, Rom};

/// Les 10 cases de la table des noms, dans l'ordre de la fiche, avec le titre de colonne
/// qu'on leur donne. Rôles `[CRA][CONFIRMÉ EXP-036]` (docs/re/formats/perform.md, fiche `stage`).
const SLOTS: [&str; 10] = [
    "fond",     // 0x00 : BG_stageNNN, le décor 2D du fond
    "décor",    // 0x10 : stageNNN, le modèle affiché
    "coll.",    // 0x20 : stageNNN_HIT, les collisions
    "intro",    // 0x30 : stageNNN_BEG, la caméra de l'intro (EXP-034, palier 5)
    "victoire", // 0x40 : stageNNN_WIN, la caméra de la victoire ?
    "DOW",      // 0x50 : stageXXX_DOW, partout le même
    "caisse",   // 0x60 : stageKIBAKO (« caisse en bois ») ou stageICE
    "musique",  // 0x70 : SEQ_…, une séquence de music/sound_data.sdat
    "bruit",    // 0x80 : SE_BREAKBOX ou SE_BREAKICE
    "bruit 2",  // 0x90 : un autre bruit (SE_FIREPILLAR…), souvent vide
];

/// Famille de nom d'os (`msh_obj12` → `msh_obj`) → fichiers `_HIT` où elle apparaît. Un
/// `BTreeMap` garde les clés triées : l'affichage sort dans l'ordre alphabétique.
type Families = BTreeMap<String, BTreeSet<String>>;

pub fn run(rom: &Rom) -> anyhow::Result<()> {
    // Les fiches, dans l'ordre des numéros (le nom des fichiers est déjà trié ainsi).
    let sheets = hadron_assets::stage_names(rom);

    // Les noms lus dans chaque fiche : (nom de la fiche, ses 10 cases).
    let mut tables: Vec<(String, [String; 10])> = Vec::new();
    for sheet in &sheets {
        let path = format!("perform/stage/{sheet}.bin");
        let bytes = crate::plain_file(rom, &path)?;
        let stage: Stage = read_exact(&bytes, STAGE_SIZE).with_context(|| path.clone())?;
        // `std::array::from_fn` construit un tableau case par case : ici, la case `i` reçoit
        // le nom de la `i`-ième case de la fiche.
        let names = std::array::from_fn(|i| stage.name(StageSlot::ALL[i]));
        tables.push((sheet.clone(), names));
    }

    print_names(rom, &tables);
    println!();
    let families = print_collisions(rom, &tables)?;
    println!();
    print_unused(rom, &tables);
    println!();
    print_families(&families);
    Ok(())
}

/// Le nom « attendu » de la case `slot` pour la fiche `sheet` (celui qui suit son numéro),
/// pour n'afficher que les écarts. `None` : pas de nom attendu (cases communes).
fn expected(sheet: &str, slot: usize) -> Option<String> {
    match slot {
        0 => Some(format!("BG_{sheet}")),
        1 => Some(sheet.to_owned()),
        2 => Some(format!("{sheet}_HIT")),
        3 => Some(format!("{sheet}_BEG")),
        4 => Some(format!("{sheet}_WIN")),
        _ => None,
    }
}

/// Le fichier de `stage/` que nomme une case, s'il y en a un (les cases 7 à 9 sont des
/// sons, rangés ailleurs).
fn stage_file(slot: usize, name: &str) -> Option<String> {
    (slot <= 6 && !name.is_empty()).then(|| format!("stage/{name}.lz"))
}

/// Tableau 1 : les noms de chaque fiche. `=` : le nom suit le numéro de la fiche ; `!` après
/// un nom : le fichier manque dans la ROM.
fn print_names(rom: &Rom, tables: &[(String, [String; 10])]) {
    println!(
        "1. Noms lus en tête des fiches perform/stage (= : suit le numéro ; ! : fichier absent)"
    );
    print!("{:<9}", "fiche");
    for title in SLOTS {
        print!(" {title:<13}");
    }
    println!();
    for (sheet, names) in tables {
        print!("{sheet:<9}");
        for (slot, name) in names.iter().enumerate() {
            let mut shown = if expected(sheet, slot).as_deref() == Some(name.as_str()) {
                "=".to_owned()
            } else if name.is_empty() {
                "-".to_owned()
            } else {
                name.clone()
            };
            if stage_file(slot, name).is_some_and(|path| rom.file(&path).is_none()) {
                shown.push('!');
            }
            print!(" {shown:<13}");
        }
        println!();
    }
}

/// Tableau 2 : les collisions nommées par chaque fiche, et les animations du décor.
fn print_collisions(rom: &Rom, tables: &[(String, [String; 10])]) -> anyhow::Result<Families> {
    println!("2. Collisions (_HIT) et décor nommés par chaque fiche");
    println!(
        "{:<9} {:<13} {:>4} {:>5} {:>4} {:>4} {:>4} {:>6} {:>6}  {:<15} {:<15} {:<26} décor : animations",
        "fiche",
        "collisions",
        "obj.",
        "area",
        "obj",
        "wbox",
        "aut.",
        "tri.",
        "penchés",
        "nul_1p",
        "nul_2p",
        "autres repères"
    );
    // Famille de nom d'os → arènes (fichiers `_HIT`) où elle apparaît : tableau 4.
    let mut families = Families::new();
    for (sheet, names) in tables {
        let (hit, model) = (&names[2], &names[1]);
        let decor = decor_animations(rom, model);
        if hit.is_empty() {
            println!("{sheet:<9} {:<13} (aucune collision)  décor : {decor}", "-");
            continue;
        }
        let path = format!("stage/{hit}.lz/stg.nsbmd");
        let world = load_collision_world(rom, &path).with_context(|| path.clone())?;

        // Objets par famille : `msh_obj12` → `msh_obj`.
        let mut count = BTreeMap::<&str, usize>::new();
        for object in &world.objects {
            let family = object.name.trim_end_matches(|c: char| c.is_ascii_digit());
            *count.entry(family).or_default() += 1;
            families
                .entry(family.to_owned())
                .or_default()
                .insert(hit.clone());
        }
        let known = ["msh_area", "msh_obj", "msh_wbox"];
        let others: usize = count
            .iter()
            .filter(|(f, _)| !known.contains(f))
            .map(|(_, n)| n)
            .sum();

        // Une face « penchée » : sa normale n'est pas le long d'un axe (deux coordonnées
        // nulles). Toutes celles de `stage018` le sont (EXP-018).
        let triangles: Vec<_> = world.objects.iter().flat_map(|o| &o.triangles).collect();
        let tilted = triangles
            .iter()
            .filter(|t| t.normal.raw().iter().filter(|&&c| c == 0).count() < 2)
            .count();

        // Les repères : les os `nul_*` (sans morceau), sauf la racine `nul_base`.
        let bytes = crate::plain_file(rom, &path)?;
        let hit_model = read_models(&bytes)?
            .into_iter()
            .next()
            .context("aucun modèle")?;
        let mut markers = BTreeMap::new();
        for bone in &hit_model.bones {
            if bone.name.starts_with("nul_") && bone.name != "nul_base" {
                let at = bone.translation.unwrap_or_default().map(fx_to_f32);
                markers.insert(bone.name.clone(), at);
                families
                    .entry(bone.name.clone())
                    .or_default()
                    .insert(hit.clone());
            }
        }
        let place = |name: &str| {
            markers.get(name).map_or("absent".to_owned(), |p| {
                format!("{:?}", p.map(|c| c as i32))
            })
        };
        let other_markers: Vec<&str> = markers
            .keys()
            .map(|k| k.trim_start_matches("nul_"))
            .filter(|k| *k != "1p" && *k != "2p")
            .collect();

        let n = |f: &str| count.get(f).copied().unwrap_or(0);
        println!(
            "{sheet:<9} {hit:<13} {:>4} {:>5} {:>4} {:>4} {:>4} {:>6} {:>6}  {:<15} {:<15} {:<26} {decor}",
            world.objects.len(),
            n("msh_area"),
            n("msh_obj"),
            n("msh_wbox"),
            others,
            triangles.len(),
            tilted,
            place("nul_1p"),
            place("nul_2p"),
            other_markers.join(" "),
        );
    }

    Ok(families)
}

/// Tableau 4 : les familles de noms d'os, et les fichiers `_HIT` où elles apparaissent.
fn print_families(families: &Families) {
    println!(
        "4. Familles de noms d'os des collisions (nombre de fichiers _HIT nommés par une fiche)"
    );
    for (family, hits) in families {
        // Les familles rares : on cite les arènes ; les courantes : le nombre seul.
        let list = if hits.len() <= 6 {
            let names: Vec<&str> = hits.iter().map(String::as_str).collect();
            format!(" ({})", names.join(", "))
        } else {
            String::new()
        };
        println!("  {family:<16} {:>3}{list}", hits.len());
    }
}

/// Les fichiers rangés avec le décor `model`, autres que le modèle (`stg.nsbca` → `ca`) :
/// les animations (os, textures, matériaux, visibilité) `[DS][SOURCE]` (extensions de la
/// NitroSystem).
fn decor_animations(rom: &Rom, model: &str) -> String {
    let path = format!("stage/{model}.lz");
    let Ok(bytes) = crate::plain_file(rom, &path) else {
        return "fichier absent".to_owned();
    };
    let Ok(narc) = Narc::from_bytes(bytes) else {
        return "pas une archive".to_owned();
    };
    let kinds: Vec<String> = narc
        .files()
        .filter_map(|f| f.path.rsplit_once(".nsb").map(|(_, ext)| ext.to_owned()))
        .filter(|ext| ext != "md")
        .collect();
    if kinds.is_empty() {
        "-".to_owned()
    } else {
        kinds.join(" ")
    }
}

/// Tableau 3 : les archives de `stage/` qu'aucune fiche ne nomme.
fn print_unused(rom: &Rom, tables: &[(String, [String; 10])]) {
    let named: BTreeSet<String> = tables
        .iter()
        .flat_map(|(_, names)| names.iter().enumerate())
        .filter_map(|(slot, name)| stage_file(slot, name))
        .collect();
    let unused: Vec<&str> = rom
        .files()
        .map(|f| f.path)
        .filter(|p| p.starts_with("stage/") && p.ends_with(".lz") && !named.contains(*p))
        .collect();
    println!(
        "3. Archives de stage/ qu'aucune fiche ne nomme ({})",
        unused.len()
    );
    for path in unused {
        println!("  {path}");
    }
}
