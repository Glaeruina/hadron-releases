//! Les noms anglais affichés par le jeu, rattachés aux fiches par les règles d'ordre de
//! `hadron_assets::names` (H-051). Ce test fige ce qui appuie ces règles. Sans ROM, il
//! s'arrête.

use hadron_assets::{DisplayName, display_names};

use crate::files::rom;

/// Le nom de la fiche `sheet`, et si c'est une copie.
fn name_of<'a>(names: &'a [DisplayName], sheet: &str) -> (Option<&'a str>, bool) {
    let entry = names
        .iter()
        .find(|n| n.sheet == sheet)
        .unwrap_or_else(|| panic!("{sheet} absente"));
    (entry.name.as_deref(), entry.copy)
}

/// Pièces : autant de noms de code distincts que de noms dans le bloc, et le bloc s'épuise
/// exactement sur les fiches d'outil (`998` : pose, `999` : factice).
#[test]
fn part_blocks_match_distinct_code_names() {
    let Some(rom) = rom() else { return };
    for (family, count) in [("gun", 59), ("bomb", 49), ("pod", 52), ("leg", 23)] {
        let names = display_names(rom, family).expect("noms");
        let originals: Vec<_> = names.iter().filter(|n| !n.copy).collect();
        let named = originals.iter().filter(|n| n.name.is_some()).count();
        assert_eq!(named, count, "{family} : originaux nommés");
        let unnamed: Vec<&str> = originals
            .iter()
            .filter(|n| n.name.is_none())
            .map(|n| n.sheet.as_str())
            .collect();
        assert_eq!(
            unnamed,
            [format!("{family}998"), format!("{family}999")],
            "{family}"
        );
    }
}

#[test]
fn parts_get_their_english_names() {
    let Some(rom) = rom() else { return };
    let guns = display_names(rom, "gun").unwrap();
    assert_eq!(name_of(&guns, "gun001"), (Some("Basic Gun"), false));
    assert_eq!(name_of(&guns, "gun005"), (Some("Sniper Gun"), false));
    // Copies : le nom de l'original (`GU_BASIC`, `GU_FREEDA` de `gun036`).
    assert_eq!(name_of(&guns, "gun00a"), (Some("Basic Gun"), true));
    assert_eq!(name_of(&guns, "gun050"), (Some("Kindjal Gun"), true));
    // Les derniers : `GU_OROCHI` → le serpent, `GU_DUALARC`.
    assert_eq!(name_of(&guns, "gun070"), (Some("Wyrm Gun"), false));
    assert_eq!(name_of(&guns, "gun071"), (Some("Dual Arc Gun"), false));
    let bombs = display_names(rom, "bomb").unwrap();
    assert_eq!(name_of(&bombs, "bomb012"), (Some("Burrow Bomb D"), false));
    let pods = display_names(rom, "pod").unwrap();
    assert_eq!(name_of(&pods, "pod002"), (Some("Seeker Pod F"), false));
    let legs = display_names(rom, "leg").unwrap();
    assert_eq!(name_of(&legs, "leg001"), (Some("Standard Legs"), false));
    assert_eq!(name_of(&legs, "leg009"), (Some("Feather Legs"), false));
    assert_eq!(name_of(&legs, "leg027"), (Some("Booster Legs"), false));
}

/// Arènes : les 46 arènes de combat dans l'ordre ; recoupements avec EXP-036.
#[test]
fn arenas_get_their_english_names() {
    let Some(rom) = rom() else { return };
    let arenas = display_names(rom, "stage").unwrap();
    assert_eq!(arenas.iter().filter(|n| n.name.is_some()).count(), 46);
    for (sheet, name) in [
        ("stage001", "Basic Arena"),
        // L'arène du garage, celle des relevés.
        ("stage018", "Practice Stage"),
        // Les piliers de feu (EXP-036, palier 4).
        ("stage027", "Prominence Rise"),
        // La rivière et sa bûche (EXP-036, pas 3e).
        ("stage033", "Silver Stream"),
        // Deux combats de rue (fiche + 0x17C).
        ("stage037", "Alley"),
        ("stage048", "Suburban Twilight"),
    ] {
        assert_eq!(name_of(&arenas, sheet), (Some(name), false));
    }
    assert_eq!(name_of(&arenas, "stage997"), (None, false));
}

/// Corps : trio de la série quand il est sûr, sinon la série seule.
#[test]
fn bodies_get_series_and_known_names() {
    let Some(rom) = rom() else { return };
    let bodies = display_names(rom, "body").unwrap();
    assert_eq!(bodies.len(), 62);
    assert!(
        bodies.iter().all(|n| n.name.is_some()),
        "chaque corps a sa série"
    );
    for (sheet, name) in [
        // Recoupés par la communauté Redux (`perform.md`).
        ("SF_01", "Ray Mk III, Shining Fighter"),
        ("TF_03", "Stinger, Trick Flyer"),
        ("LS_03", "Bit, Little Sprinter"),
        ("BB_02", "Wolfen, Burning Beast"),
        ("FO_01", "Gramps, Old-Timer"),
        // Séries sans trio sûr.
        ("SP_07", "Special"),
        ("UG_01", "Illegal"),
    ] {
        assert_eq!(name_of(&bodies, sheet), (Some(name), false));
    }
}

/// H-051 contre la table du code (M6-a) : pour les pièces et les arènes, le nom que les règles
/// d'ordre donnent à chaque fiche est celui du catalogue de l'ARM9 (`catalog_rows`, que lisent
/// Battle Data, les listes du Garage et les annonces) ; les fiches absentes du catalogue
/// (outils) ne comptent pas. Pour les corps, la règle est fausse sur les 55 fiches du catalogue
/// (série ajoutée au nom, « Special » et « Illegal » au lieu du nom) : figé ici.
#[test]
fn order_rules_give_the_catalog_names() {
    let Some(rom) = rom() else { return };
    let (mut checked, mut all) = (0, Vec::new());
    for (family, genre) in [
        ("body", 5),
        ("gun", 8),
        ("bomb", 9),
        ("pod", 10),
        ("leg", 11),
        ("stage", 12),
    ] {
        let names = display_names(rom, family).expect("noms");
        let rows = hadron_assets::catalog_rows(rom, genre, &[0x0F; 0x100]).expect("catalogue");
        let mut wrong = Vec::new();
        for row in &rows {
            let Some(n) = names.iter().find(|n| n.sheet == row.file) else {
                continue;
            };
            checked += 1;
            // Le nom sans son icône en ligne (la tête de mort des « Illegal »…).
            if n.name.as_deref() != row.name.split('\u{b}').next() {
                wrong.push(format!(
                    "{} : règle {:?}, catalogue {:?}",
                    row.file, n.name, row.name
                ));
            }
        }
        eprintln!("{family} : {} écarts", wrong.len());
        if family == "body" {
            assert_eq!(wrong.len(), 55, "corps : la règle d'ordre réfutée");
            continue;
        }
        all.extend(wrong);
    }
    eprintln!("{checked} fiches comparées");
    assert!(all.is_empty(), "{} écarts\n{}", all.len(), all.join("\n"));
}
