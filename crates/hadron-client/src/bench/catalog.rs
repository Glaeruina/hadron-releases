//! Le catalogue du banc : les fiches de la ROM parmi lesquelles on choisit, avec leur nom
//! anglais affiché par le jeu.
//!
//! Image : le catalogue papier du garage. Chaque ligne a sa référence (le nom de fichier de la
//! fiche, ce que le combat demande) et son nom de vente (« Sniper Gun »), tiré des textes du
//! jeu (`hadron_assets::display_names`, règles d'ordre, vérifiées pour les pièces et les arènes (H-051 ; les corps prennent le nom du catalogue)). On le lit une
//! fois au démarrage ; ensuite le menu ne fait que le feuilleter.

use std::collections::HashMap;

use hadron_assets::{
    AssetError, DisplayName, Loadout, body_model_path, display_names, load_ai_profile,
    load_body_traits, load_commander_robo, plain_file, read_sheet, sheet_names,
};
use hadron_formats::{STAGE_SIZE, Stage};
use hadron_rom::Rom;
use hadron_sim::ai::Profile;

/// Une ligne du catalogue.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// La référence : le nom de fichier de la fiche (`gun005`).
    pub sheet: String,
    /// Le nom à montrer (`Sniper Gun`), avec ce qui aide à choisir.
    pub label: String,
}

impl Entry {
    /// Le texte montré dans une liste : `gun005  Sniper Gun`.
    pub fn text(&self) -> String {
        format!("{}  {}", self.sheet, self.label)
    }

    /// La ligne contient-elle `needle` (déjà en minuscules), dans sa fiche ou son nom ? Un
    /// filtre vide garde tout.
    pub fn matches(&self, needle: &str) -> bool {
        self.text().to_lowercase().contains(needle)
    }
}

/// Les listes du banc, dans l'ordre des noms de fichiers (sauf celle des IA).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Catalog {
    /// Les arènes de combat (46 fiches sur 49 : celles qui ont des collisions), avec
    /// « cube » (le combat commence par le lancement), « rue » ou « posés ».
    pub arenas: Vec<Entry>,
    /// Les corps : nom (ou série seule), type (`body + 0x1AC`, EXP-025) et, s'il diffère
    /// de la fiche, le modèle emprunté (H-019).
    pub bodies: Vec<Entry>,
    /// Les pistolets, bombes, pods et jambes : leur nom ; « (copie) » si la fiche reprend
    /// une pièce précédente.
    pub guns: Vec<Entry>,
    pub bombs: Vec<Entry>,
    pub pods: Vec<Entry>,
    pub legs: Vec<Entry>,
    /// Les fiches d'IA de l'adversaire (`perform/commander`), précédées de la ligne vide
    /// « celle de l'arène » ([`ais`]).
    pub ais: Vec<Entry>,
    /// Les réglages de chaque fiche d'IA, par son nom : le point de départ du panneau
    /// « Réglages de l'IA » (`bench/tuning.rs`).
    pub ai_profiles: HashMap<String, Profile>,
    /// L'arène de chaque fiche d'IA, par son nom (`stage001`) : celle que prend la case
    /// « son Robo et son arène ».
    pub ai_arenas: HashMap<String, String>,
}

impl Catalog {
    /// Lit les sept listes dans la ROM.
    pub fn read(rom: &Rom) -> Result<Self, AssetError> {
        let mut ai_profiles = HashMap::new();
        let mut ai_arenas = HashMap::new();
        for sheet in sheet_names(rom, "commander") {
            ai_profiles.insert(sheet.clone(), load_ai_profile(rom, &sheet)?);
            ai_arenas.insert(sheet.clone(), load_commander_robo(rom, &sheet)?.1);
        }
        Ok(Self {
            arenas: arenas(rom)?,
            bodies: bodies(rom)?,
            guns: parts(rom, "gun")?,
            bombs: parts(rom, "bomb")?,
            pods: parts(rom, "pod")?,
            legs: parts(rom, "leg")?,
            ais: ais(rom)?,
            ai_profiles,
            ai_arenas,
        })
    }
}

/// Les fiches d'IA, dans un ordre qui aide à choisir : la ligne « celle de l'arène » (fiche
/// vide), `try001`, les 37 fiches d'entraînement (difficile, normale, facile, sans armes),
/// les 145 `cmd`, puis les autres familles ; l'ordre des noms à l'intérieur de chaque groupe.
fn ais(rom: &Rom) -> Result<Vec<Entry>, AssetError> {
    // Les noms anglais des corps et des arènes, pour nommer un adversaire par son Robo.
    let named = |family| -> Result<HashMap<String, String>, AssetError> {
        Ok(display_names(rom, family)?
            .into_iter()
            .filter_map(|DisplayName { sheet, name, .. }| Some((sheet, name?)))
            .collect())
    };
    let (bodies, stages) = (named("body")?, named("stage")?);
    let mut list = vec![Entry {
        sheet: String::new(),
        label: "celle de l'arène".to_owned(),
    }];
    for sheet in sheet_names(rom, "commander") {
        let label = match training_label(&sheet) {
            Some(label) => label,
            None => {
                let (Loadout { body, .. }, stage) = load_commander_robo(rom, &sheet)?;
                let family = match &sheet[..3] {
                    "cmd" => "Histoire",
                    "try" => "Cible du garage",
                    _ => "Autre",
                };
                format!(
                    "{family} · {} ({body}) · {}",
                    bodies.get(&body).map_or("?", String::as_str),
                    stages.get(&stage).map_or(stage.as_str(), String::as_str),
                )
            }
        };
        list.push(Entry { sheet, label });
    }
    // Tri stable : seul le groupe compte, l'ordre des noms reste dedans.
    list[1..].sort_by_key(|entry| ai_rank(&entry.sheet));
    Ok(list)
}

/// Le groupe d'une fiche d'IA dans la liste : `try001`, l'entraînement par force (`H`, `N`,
/// `E`, `O`), les `cmd`, les autres.
fn ai_rank(sheet: &str) -> u8 {
    match sheet.as_bytes() {
        [b't', b'r', b'y', ..] => 0,
        [b'f', b'r', b'e', force, ..] => match force {
            b'H' => 1,
            b'N' => 2,
            b'E' => 3,
            _ => 4,
        },
        [b'c', b'm', b'd', ..] => 5,
        _ => 6,
    }
}

/// Le nom d'une fiche d'entraînement `fre` + 3 lettres (EXP-059), ou `None` pour une autre.
/// Sens des lettres déduit des réglages qu'elles changent `[CRA][CONFIRMÉ, code lu : H-072]` (l'écran du jeu
/// qui les nomme n'a jamais été vu) :
/// - force : `H` réactions 80 à 100 %, `N` 55 à 65 %, `E` 0 à 10 % ; `O` : aucune arme,
///   esquive à 100 % ;
/// - distance : `F`, `M`, `N` : portées du tir longues, moyennes, courtes ;
/// - style : `A`, `B`, `G` : saut au hasard fréquent, moyen, rare.
fn training_label(sheet: &str) -> Option<String> {
    if sheet == "freOFF" {
        return Some("Entraînement · immobile (ne fait rien)".to_owned());
    }
    let [force, distance, style] = sheet.strip_prefix("fre")?.as_bytes() else {
        return None;
    };
    let force = match force {
        b'H' => "difficile",
        b'N' => "normale",
        b'E' => "facile",
        b'O' => "esquive seule, sans armes",
        _ => return None,
    };
    let distance = match distance {
        b'F' => "de loin",
        b'M' => "mi-distance",
        b'N' => "de près",
        _ => return None,
    };
    let style = match style {
        b'A' => "aérien",
        b'B' => "équilibré",
        b'G' => "au sol",
        _ => return None,
    };
    Some(format!("Entraînement · {force} · {distance} · {style}"))
}

/// Les arènes : seules celles qui ont un nom (les arènes de combat).
fn arenas(rom: &Rom) -> Result<Vec<Entry>, AssetError> {
    let mut list = Vec::new();
    for DisplayName { sheet, name, .. } in display_names(rom, "stage")? {
        // Sans nom : pas de collisions (`stage997` à `stage999`), pas une arène de combat
        // (« Lancer » y échouerait, `VenueError::NoCollision`).
        let Some(name) = name else { continue };
        let stage: Stage = read_sheet(rom, &format!("perform/stage/{sheet}.bin"), STAGE_SIZE)?;
        list.push(Entry {
            label: format!("{name} · {}", arena_kind(&stage)),
            sheet,
        });
    }
    Ok(list)
}

/// Le genre d'une arène, d'après deux drapeaux de sa fiche (EXP-036).
fn arena_kind(stage: &Stage) -> &'static str {
    if stage.street == 1 {
        "rue"
    } else if stage.launch == 1 {
        "cube"
    } else {
        "posés"
    }
}

/// Les corps : `Ray Mk III · type 0`, ou `Carat · type 0, modèle SP_11`. Le nom est celui
/// du catalogue de l'ARM9, que le jeu affiche (les règles d'ordre de H-051 se trompent sur les
/// corps : M6-a, `display_names::order_rules_give_the_catalog_names`).
fn bodies(rom: &Rom) -> Result<Vec<Entry>, AssetError> {
    let catalog = hadron_assets::catalog_rows(rom, 5, &[0x0F; 0x100])?;
    display_names(rom, "body")?
        .into_iter()
        .map(|DisplayName { sheet, name, .. }| {
            let name = catalog
                .iter()
                .find(|r| r.file == sheet)
                // (Sans l'icône en ligne : le menu du banc n'a que la police du système.)
                .and_then(|r| r.name.split('\u{b}').next().map(str::to_owned))
                .or(name);
            let traits = load_body_traits(rom, &format!("perform/body/{sheet}.bin"))?;
            let model_path = body_model_path(rom, &sheet)?;
            let model = model_path
                .strip_prefix("model_lo/body_parts/")
                .and_then(|m| m.strip_suffix(".nsbmdlz"))
                .unwrap_or(&model_path);
            let mut label = format!(
                "{} · type {}",
                name.as_deref().unwrap_or("?"),
                traits.body_type.0
            );
            if model != sheet {
                label.push_str(&format!(", modèle {model}"));
            }
            Ok(Entry { sheet, label })
        })
        .collect()
}

/// Les pièces de la famille `family` : leur nom, « (copie) » pour une copie ; sans nom (les
/// fiches d'outil `998` et `999`), leur nom de code (`GU_POSE`).
fn parts(rom: &Rom, family: &str) -> Result<Vec<Entry>, AssetError> {
    display_names(rom, family)?
        .into_iter()
        .map(|DisplayName { sheet, name, copy }| {
            let label = match (name, copy) {
                (Some(name), false) => name,
                (Some(name), true) => format!("{name} (copie)"),
                (None, _) => code_name(rom, family, &sheet)?,
            };
            Ok(Entry { sheet, label })
        })
        .collect()
}

/// Le nom de code d'une pièce : les 16 premiers octets de sa fiche, jusqu'au premier `00`
/// (même place dans les quatre familles, `perform.md`).
fn code_name(rom: &Rom, family: &str, sheet: &str) -> Result<String, AssetError> {
    let bytes = plain_file(rom, &format!("perform/{family}/{sheet}.bin"))?;
    let head = &bytes[..bytes.len().min(16)];
    let end = head.iter().position(|&b| b == 0).unwrap_or(head.len());
    Ok(String::from_utf8_lossy(&head[..end]).into_owned())
}
