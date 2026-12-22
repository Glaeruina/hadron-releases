//! Le HUD du Garage au large (13.6, amélioration PC ; maquettes `out/maquettes/garage/`, choix
//! du développeur du 2026-12-14 : le menu M6, la liste LC). Au large, l'écran du Garage qui porte
//! la 3D (le Robo dans sa pièce) remplit seul la fenêtre, élargi ; ses menus, que la DS dessine
//! en 2D sur ses deux écrans, sont redessinés ici par-dessus, d'après l'état du Garage.
//!
//! Image : on enlève les panneaux de la vitrine pour voir le Robo en entier, et on colle à leur
//! place de petites plaques de verre qui disent la même chose.
//!
//! Le dessin est le nôtre (une invention du PC), dans le langage de la carte et du combat
//! ([`crate::map_hud`], [`crate::hud_wide`]) : verre bleu nuit, liserés turquoise, la police du
//! jeu. Les symboles des pièces sont redessinés d'après ceux du jeu (jamais découpés).

use hadron_sim::garage::Pick;

use crate::hud_wide::{Canvas, Color, Hit, HitTarget, HudArt, HudFrame, Paint};

/// L'image au large, en pixels DS.
pub const W: f32 = 342.0;
const H: f32 = 192.0;
/// Le décalage de l'écran du jeu dans l'image au large.
pub const SIDE: f32 = (W - 256.0) / 2.0;
/// Les tours du jeu par seconde : les animations comptent en secondes.
const TOURS_PER_SECOND: f32 = 29.9;

/// Les trois tailles de texte du HUD (en part de la police du jeu). Des quarts : sur la feuille à
/// 4 pixels par pixel DS, un pixel de la police en fait 4, 3 ou 2 **entiers**, et chaque trait
/// de lettre est net, de la même épaisseur partout.
const BIG: f32 = 1.0;
const MID: f32 = 0.75;
const SMALL: f32 = 0.5;

/// Les tours d'un fondu entre deux écrans du Garage.
const FADE_TOURS: f32 = 5.0;

/// Les plaques du menu : leur largeur, le haut des colonnes, l'écart entre deux, la ligne que la
/// plaque des jambes touche en bas.
const PLATE_W: f32 = 100.0;
const PLATE_TOP: f32 = 28.0;
const PLATE_GAP: f32 = 5.0;
const PLATE_FLOOR: f32 = H - 18.0;
/// La hauteur d'une plaque fermée.
const PLATE_H: f32 = 20.0;

const fn rgb(c: u32) -> Color {
    [
        ((c >> 16) & 0xFF) as f32 / 255.0,
        ((c >> 8) & 0xFF) as f32 / 255.0,
        (c & 0xFF) as f32 / 255.0,
        1.0,
    ]
}
/// `c` à l'opacité `a` (multipliée).
fn faint(c: Color, a: f32) -> Color {
    [c[0], c[1], c[2], c[3] * a]
}

const NAVY: Color = rgb(0x0a162c);
const NIGHT: Color = rgb(0x060e1e);
const INK: Color = rgb(0xffffff);
const EDGE: Color = rgb(0x0b1220);
const CYAN: Color = rgb(0x5fd6d6);
const PALE: Color = rgb(0xcfe3e3);
const BRIGHT: Color = rgb(0xbff7f7);
const DIM: Color = rgb(0x6f9fb0);
const LIT: Color = rgb(0x14465a);
const KEY: Color = rgb(0xe6fafa);
const KEY_INK: Color = rgb(0x10233a);
const GAIN: Color = rgb(0x7dffa0);
const LOSS: Color = rgb(0xff6a6a);
const GOLD: Color = rgb(0xffe27a);

/// Les genres des pièces, dans l'ordre des emplacements (corps, gun, bombe, pod, jambes).
pub const KINDS: [&str; 5] = ["BODY", "GUN", "BOMB", "POD", "LEGS"];
/// Les noms des jauges de la fiche de chaque genre (lus sur les fonds du panneau du jeu : des
/// images, pas des textes ; les jambes n'en ont pas).
pub const GAUGES: [&[&str]; 5] = [
    &["Defense", "Endurance", "Speed", "Aerial"],
    &["Attack", "Speed", "Homing", "Reload", "Down"],
    &["Attack", "Speed", "Size", "Time", "Down"],
    &["Attack", "Speed", "Homing", "Size", "Time"],
    &[],
];

/// Les noms des jauges de chaque genre dans les langues de la ROM Europe (français, allemand,
/// espagnol, italien), comme les fonds du panneau de chaque langue (relevés le 2026-12-15) : un
/// même mot anglais n'a pas toujours la même traduction (« Down » : *Impact* pour le gun,
/// *Souffle* pour la bombe en français), d'où une table par genre plutôt que mot à mot.
const GAUGES_EUROPE: [[&[&str]; 5]; 4] = [
    [
        &["Défense", "Endurance", "Vélocité", "Vol"],
        &["Dégâts", "Vélocité", "Guidage", "Recharg.", "Impact"],
        &["Dégâts", "Vélocité", "Aire", "Durée", "Souffle"],
        &["Dégâts", "Vélocité", "Guidage", "Aire", "Durée"],
        &[],
    ],
    [
        &["Abwehr", "Ausdauer", "Tempo", "Flug"],
        &["Angriff", "Tempo", "Zielsuche", "Nachladen", "Schock"],
        &["Angriff", "Tempo", "Radius", "Dauer", "Schock"],
        &["Angriff", "Tempo", "Zielsuche", "Radius", "Dauer"],
        &[],
    ],
    [
        &["Defensa", "Resistencia", "Velocidad", "Cap. aérea"],
        &["Daño", "Velocidad", "Rastreo", "Recarga", "Efecto"],
        &["Daño", "Velocidad", "Radio", "Duración", "Efecto"],
        &["Daño", "Velocidad", "Rastreo", "Radio", "Duración"],
        &[],
    ],
    [
        &["Difesa", "Resistenza", "Velocità", "Volo"],
        &["Danno", "Velocità", "Telemira", "Ricarica", "K.O."],
        &["Danno", "Velocità", "Impatto", "Durata", "K.O."],
        &["Danno", "Velocità", "Telemira", "Impatto", "Durata"],
        &[],
    ],
];

/// Les noms des jauges du genre `slot` dans la langue `language`.
fn gauge_names(language: crate::enhancements::Language, slot: usize) -> &'static [&'static str] {
    use crate::enhancements::Language;
    let row = match language {
        Language::English => return GAUGES.get(slot).copied().unwrap_or(&[]),
        Language::French => 0,
        Language::German => 1,
        Language::Spanish => 2,
        Language::Italian => 3,
    };
    GAUGES_EUROPE[row].get(slot).copied().unwrap_or(&[])
}

/// Le style et l'attaque chargée d'un corps dans une langue, les mots des images du panneau du
/// jeu (`info/obj.lz` de chaque ROM, relevés le 2026-12-15) : l'intitulé du style et ses quatre
/// noms (fiche `+0x28`), celui de l'attaque chargée et ses quatre noms (`+0x32`).
struct BodyWords {
    style: &'static str,
    styles: [&'static str; 4],
    charge: &'static str,
    charges: [&'static str; 4],
}

/// Dans l'ordre anglais, français, allemand, espagnol, italien.
const BODY_WORDS: [BodyWords; 5] = [
    BodyWords {
        style: "STYLE",
        styles: ["POWER", "ARMOR", "SPEED", "OTHER"],
        charge: "Charge",
        charges: ["Attack", "Movement", "Evasion", "Flak"],
    },
    BodyWords {
        style: "STYLE",
        styles: ["FEU", "ROC", "FLASH", "AUTRE"],
        charge: "Charge",
        charges: ["Agressive", "Directe", "Défensive", "Aérienne"],
    },
    BodyWords {
        style: "STIL",
        styles: ["KRAFT", "PANZER", "TEMPO", "SONST."],
        charge: "Attacke",
        charges: ["direkt", "deszendent", "indirekt", "aszendent"],
    },
    BodyWords {
        style: "GAMA",
        styles: ["POTNX", "ACORA", "CITIUS", "ALTER"],
        charge: "Ataque",
        charges: ["Ofensivo", "Rápido", "Evasivo", "Antiaéreo"],
    },
    BodyWords {
        style: "STILE",
        styles: ["IMPETUS", "CORAX", "VELOX", "ALTER"],
        charge: "Attacco",
        charges: ["Offensivo", "Schianto", "Elusivo", "Aereo"],
    },
];

/// La couleur de chaque style, comme le jeu : rouge, bleu, jaune, vert.
const STYLE_COLORS: [Color; 4] = [rgb(0xff8a8a), rgb(0x8ab8ff), rgb(0xffd86a), rgb(0x84ff8c)];

fn body_words(language: crate::enhancements::Language) -> &'static BodyWords {
    use crate::enhancements::Language;
    &BODY_WORDS[match language {
        Language::English => 0,
        Language::French => 1,
        Language::German => 2,
        Language::Spanish => 3,
        Language::Italian => 4,
    }]
}

/// Les morceaux d'un texte autour de ses icônes en ligne (`0B` et deux chiffres : la tête de mort,
/// le diamant à la fin d'un nom) : l'icône qui précède chaque morceau, le morceau.
fn inline_pieces(s: &str) -> impl Iterator<Item = (Option<usize>, &str)> {
    s.split('\u{b}').enumerate().map(|(k, piece)| {
        let number = piece.get(..2).and_then(|n| n.parse().ok());
        match number {
            Some(number) if k > 0 => (Some(number), &piece[2..]),
            _ => (None, piece),
        }
    })
}

/// L'avance d'une icône en ligne, en pixels de la police (`TextDrawInlineIcon`).
const INLINE_ADVANCE: f32 = 13.0;

/// Une pièce portée : son nom, ses jauges (0 à 10), sa description ; un corps : son style et son
/// attaque chargée (0 à 3).
#[derive(Clone, Debug, Default)]
pub struct PartCard {
    pub name: String,
    pub style: Option<usize>,
    pub charge: Option<usize>,
    pub gauges: Vec<i32>,
    pub description: String,
}

/// Une colonne du menu : son genre (`hadron_sim::garage::kinds`) et ses entrées (le nom, et la
/// ligne de dessous : le diorama porté sous *Change Diorama*).
#[derive(Clone, Debug)]
pub struct Tab {
    pub kind: u8,
    pub entries: Vec<(String, Option<String>)>,
}

/// Une ligne de la roue de la liste : l'intertitre d'une famille, ou une pièce (son nom, ou
/// « ??? » si on ne l'a pas encore ; portée ou non).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Row {
    Family(String),
    Part {
        /// Sa ligne du catalogue.
        line: usize,
        name: String,
        owned: bool,
        worn: bool,
    },
}

/// Une liste de *Customize* ouverte (la liste LC) : la pièce choisie et la portée (pour
/// l'écart), les lignes de toute la catégorie, la choisie.
#[derive(Clone, Debug)]
pub struct ListValues {
    pub slot: usize,
    /// La pièce choisie, si on l'a (sinon « ??? », rien d'autre).
    pub chosen: Option<PartCard>,
    pub chosen_is_worn: bool,
    pub worn: PartCard,
    pub rows: Vec<Row>,
    pub selected: usize,
    /// L ouvre l'établi (*Polish Robo*) ; pas aux listes de la borne ni des dioramas.
    pub polish: bool,
    /// *Test Fire* permis (les drapeaux du mode).
    pub test_fire: bool,
    /// La liste des dioramas (emplacement 5) : le nombre possédé du diorama choisi.
    pub count: Option<u32>,
}

/// Un écran de *Diorama* (`hadron_sim::garage::diorama`).
#[derive(Clone, Debug, PartialEq)]
pub enum DioScreen {
    /// *View Diorama* : la caméra libre ; les commandes s'effacent après `idle` tours sans
    /// touche.
    View { idle: u32 },
    /// *Pose Robo* : le mode (0 *POSE*, 1 *TURN*, 2 *PARTS*), le diorama (0 *ON*, 1 *OFF*, 2
    /// transparent), la hauteur (0 à 1), la place (0 à 2), les pièces animées (*PARTS*).
    Pose {
        mode: usize,
        diorama: u8,
        height: f32,
        place: usize,
        parts: [bool; 4],
    },
}

/// Où sont, sur l'écran du bas de la DS, les cibles du stylet de *Pose Robo* (lues sur les
/// sprites du jeu) : nos boutons touchent là.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DioTargets {
    /// Les boutons *POSE*, *TURN*, *PARTS*.
    pub modes: [(i32, i32); 3],
    /// L'interrupteur *DIORAMA*, la poignée de la jauge, la flèche de sortie.
    pub diorama: (i32, i32),
    pub gauge: (i32, i32),
    pub exit: (i32, i32),
    /// Les trois points de *TURN*, les quatre boutons de *PARTS*, *No* et *Yes*.
    pub slots: [(i32, i32); 3],
    pub parts: [(i32, i32); 4],
    pub choices: [(i32, i32); 2],
}

/// Une question de la pose : son texte (du jeu), *Yes* choisi, les boutons montrés.
#[derive(Clone, Debug, PartialEq)]
pub struct Question {
    pub text: String,
    pub yes: bool,
    pub shown: bool,
}

/// *View Diorama* et *Pose Robo* : l'écran, les icônes montrées (A les cache), la page d'aide
/// (1 à 3 *General*, 5 à 7 celle du mode), la question ouverte, les cibles du stylet et les
/// messages du jeu de ces écrans (`msg_system` 160 à 199).
#[derive(Clone, Debug, PartialEq)]
pub struct DioValues {
    pub screen: DioScreen,
    pub icons: bool,
    pub page: u8,
    pub question: Option<Question>,
    pub targets: DioTargets,
    pub msg: Vec<String>,
}

/// L'établi (*Polish Robo*, `hadron_sim::garage::polish`).
#[derive(Clone, Debug, PartialEq)]
pub struct PolishValues {
    /// Le rang de saleté des 12 taches (0 propre à 3 très sale).
    pub tiers: [u8; 12],
    /// Le gros plan : la tache visée.
    pub spot: Option<usize>,
    /// La fenêtre où l'on frotte (pixels de l'écran du bas : gauche, haut, droite, bas).
    pub window: [i32; 4],
    /// Les flèches du bord qui mènent à une autre tache (ordre des sprites du jeu : haut-gauche,
    /// haut, haut-droite, gauche, droite, bas-gauche, bas, bas-droite).
    pub arrows: [bool; 8],
    /// Les chiffons *Normal*, *Super*, *Dirty* : leur nombre, et où toucher leur icône.
    pub counts: [i32; 3],
    pub icons: [Option<(i32, i32)>; 3],
    pub cloth: usize,
    /// La flèche de sortie (vue d'ensemble).
    pub exit: (i32, i32),
    /// Le chiffon sous le stylet : son image, la palette de son usure, sa place.
    pub brush: Option<(usize, Option<u16>, (i32, i32))>,
    /// Les éclats posés (propre) : leur numéro et leur place.
    pub sparkles: Vec<(u32, (i32, i32))>,
    /// La boîte du message (« All clean! »…).
    pub message: Option<String>,
    /// Les messages du jeu de cet écran (`msg_system` 9 à `0x15`).
    pub msg: Vec<String>,
    /// Le concours de nettoyage (pas le Garage), et son résultat une fois le Robo propre.
    pub contest: bool,
    pub result: Option<ContestResult>,
}

/// *Garage Bank* : les huit tiroirs (*Load*, *Save*), la question, le clavier du nom.
#[derive(Clone, Debug, PartialEq)]
pub struct DataValues {
    /// Le titre de la liste (du jeu).
    pub title: String,
    /// Les noms des tiroirs, et le choisi.
    pub drawers: Vec<String>,
    pub chosen: usize,
    /// Ce que contient le tiroir choisi : les cinq pièces et le diorama ; faux : pas à nous (le
    /// Robo garde la sienne au chargement).
    pub lines: Vec<(String, bool)>,
    /// La question ouverte, et où toucher *No* et *Yes*.
    pub question: Option<Question>,
    pub choices: [(i32, i32); 2],
    pub keyboard: Option<KeyboardValues>,
    /// L'écran du nom du joueur, seul : son décor et son titre.
    pub player: bool,
}

/// Le clavier du nom (`hadron_sim::rename`).
#[derive(Clone, Debug, PartialEq)]
pub struct KeyboardValues {
    /// « Name » (du jeu), le nom tapé, sa longueur maximale.
    pub label: String,
    pub name: String,
    pub max: usize,
    pub tab: usize,
    /// Les touches de l'onglet (`'\0'` : vide).
    pub keys: [[char; 12]; 5],
    /// La zone du curseur (`hadron_sim::rename::zone`), sa colonne et sa ligne dans la grille.
    pub zone: u8,
    pub at: (usize, usize),
    /// Le message du nom vide.
    pub notice: Option<String>,
}

/// Le Robo de l'adversaire avant un combat (la page *Enemy*) : on le regarde, on n'y change rien.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FoeValues {
    /// Nos plaques à droite (vrai) ou à gauche de l'image : du côté que son Robo laisse libre.
    pub right: bool,
    /// La page d'entrée, montrée quelques secondes ; sinon le menu de ses pièces.
    pub shown: bool,
    /// La fiche d'une de ses pièces.
    pub sheet: Option<usize>,
}

/// L'écran FREE BATTLE de la borne : les deux Robos (0 le CPU, 1 le nôtre, comme le jeu).
#[derive(Clone, Debug)]
pub struct SetupValues {
    /// Le côté réglé, et la rangée choisie (cinq pièces, puis les trois réglages du CPU).
    pub side: usize,
    pub cursor: usize,
    pub cpu_on: bool,
    /// Les cinq pièces de chaque Robo ; faux : la partie ne l'a pas (en jaune, comme le jeu).
    pub parts: [Vec<(PartCard, bool)>; 2],
    /// Chaque réglage : le texte de sa valeur, son rang, le nombre de valeurs.
    pub settings: [(String, usize, usize); 3],
}

/// Ce que le menu du Garage montre, pour le HUD d'un tour.
#[derive(Clone, Debug, Default)]
pub struct GarageHudValues {
    /// Les logos du démarrage ou l'écran-titre, à la place de tout le reste.
    pub opening: Option<OpeningValues>,
    /// Le générique, « à suivre » ou l'effacement des données, de même.
    pub closing: Option<ClosingValues>,
    /// Le choix de l'emplacement de sauvegarde, de même.
    pub slots: Option<SlotsValues>,
    /// L'écran FREE BATTLE de la borne, à la place de tout le reste.
    pub setup: Option<SetupValues>,
    /// Une boutique, de même.
    pub shop: Option<ShopValues>,
    /// L'écran Items, de même.
    pub items: Option<ItemsValues>,
    /// L'écran Battle Data, de même.
    pub records: Option<RecordsValues>,
    /// L'écran Notes, de même.
    pub notes: Option<NotesValues>,
    /// Les résultats de l'arcade, de même.
    pub score: Option<ScoreValues>,
    /// Le choix du parcours de l'arcade, de même.
    pub courses: Option<CoursesValues>,
    /// Le choix de l'arène de la borne, de même.
    pub arenas: Option<ArenasValues>,
    /// L'escalier de la survie, de même.
    pub stairs: Option<StairsValues>,
    /// L'écran d'avant-combat, de même.
    pub ready: Option<ReadyValues>,
    /// La scène de fin du combat, de même.
    pub ending: Option<EndValues>,
    /// L'écran *Mission Battle* de Notes, de même.
    pub missions: Option<MissionsValues>,
    /// L'écran System, de même.
    pub system: Option<SystemValues>,
    /// Un objet reçu sur la carte, de même.
    pub received: Option<ReceivedValues>,
    /// Le Robo de l'adversaire à la place du nôtre.
    pub foe: Option<FoeValues>,
    /// Start lance le combat (le Garage ouvert de l'écran d'avant-combat).
    pub battle: bool,
    /// Une démo de l'écran-titre : l'icône « Touch to Start!! » à la place des aides, allumée ou
    /// non (elle clignote) ; un clic n'importe où la coupe, comme le stylet.
    pub demo: Option<bool>,
    /// *Garage Bank* ouvert : les tiroirs ou le clavier.
    pub data: Option<DataValues>,
    /// *Polish Robo* ouvert : l'établi à la place du reste.
    pub polish: Option<PolishValues>,
    /// Une liste de pièces ouverte : la liste LC à la place du menu.
    pub list: Option<ListValues>,
    /// *View Diorama* ou *Pose Robo* ouvert.
    pub dio: Option<DioValues>,
    pub tabs: Vec<Tab>,
    /// La colonne choisie, et l'entrée choisie si sa liste est ouverte.
    pub column: usize,
    pub entry: Option<usize>,
    /// Les cinq pièces portées (colonne *Customize*).
    pub parts: Vec<PartCard>,
    /// Où chaque pièce portée se voit sur l'image au large (pixels DS), lu dans la 3D du tour.
    pub anchors: [Option<(f32, f32)>; 5],
    /// Les deux colonnes de plaques (gauche, droite), de haut en bas ([`arrange`]) : haut et bas
    /// les parcourent dans cet ordre.
    pub columns: [Vec<usize>; 2],
    /// *Random Select* et *Test Fire* permis (les drapeaux du mode).
    pub random: bool,
    pub test_fire: bool,
    /// La luminosité de l'écran (les fondus du Garage) : 0 noir, 1 plein.
    pub light: f32,
}

mod arenas;
mod closing;
mod contest;
mod courses;
mod ending;
mod items;
mod missions;
mod notes;
mod opening;
mod ready;
mod received;
mod records;
mod score;
mod shop;
mod slots;
mod stairs;
mod system;
pub use arenas::ArenasValues;
#[cfg(test)]
pub(crate) use closing::closing_overflow;
pub use closing::{ClosingValues, EraseButton, EraseValues, TobeValues};
pub use contest::ContestResult;
#[cfg(test)]
pub(crate) use contest::contest_overflow;
pub use courses::CoursesValues;
#[cfg(test)]
pub(crate) use ending::ending_overflow;
pub use ending::{EndBody, EndValues};
pub use items::{COLUMNS as ITEM_COLUMNS, ItemsValues};
pub use missions::MissionsValues;
#[cfg(test)]
pub(crate) use missions::missions_overflow;
pub use notes::NotesValues;
pub use opening::{OpeningValues, TitleValues};
#[cfg(test)]
pub(crate) use ready::ready_overflow;
pub use ready::{ReadyValues, ReadyWord};
#[cfg(test)]
pub(crate) use received::received_overflow;
pub use received::{Received, ReceivedKind, ReceivedValues};
pub use records::RecordsValues;
pub(crate) use score::LEFT as SCORE_PANEL;
pub use score::ScoreValues;
#[cfg(test)]
pub(crate) use score::score_overflow;
pub use shop::{ShopList, ShopRow, ShopValues, ShopView};
pub use slots::SlotsValues;
#[cfg(test)]
pub(crate) use slots::slots_overflow;
pub use stairs::StairsValues;
#[cfg(test)]
pub(crate) use stairs::stairs_overflow;
pub use system::SystemValues;
#[cfg(test)]
pub(crate) use system::system_overflow;

/// Le nom d'une colonne, d'après son genre.
fn tab_name(kind: u8) -> &'static str {
    use hadron_sim::garage::kinds;
    match kind {
        kinds::CUSTOMIZE => "CUSTOMIZE",
        kinds::DIORAMA => "DIORAMA",
        kinds::POLISH => "MAINTENANCE",
        kinds::DATA => "GARAGE BANK",
        _ => "EXIT",
    }
}

/// Le peintre du HUD du Garage, gardé d'un tour à l'autre par le fil du jeu (comme
/// [`crate::map_hud::MapHudPainter`]).
#[derive(Default)]
pub struct GarageHudPainter {
    canvas: Option<Canvas>,
    motion: Motion,
    /// Notes, *Mission Battle* et les écrans de l'arcade jouent un tour par image (60 par seconde, deux fois plus que les
    /// autres écrans) : leur feuille n'est peinte qu'un tour sur deux ; entre les deux, la même, rien à envoyer.
    held: Option<HudFrame>,
}

/// Ce qui glisse d'un tour à l'autre : le HUD ne saute pas, il rejoint sa place en quelques tours.
#[derive(Clone, Debug, Default)]
struct Motion {
    /// L'écran du dernier tour, et sa part montrée (0 à 1 : le fondu d'un écran qui arrive).
    panel: Option<Panel>,
    shown: f32,
    /// L'ouverture de chaque plaque du menu (0 fermée, 1 ouverte).
    open: [f32; 5],
    /// La place de la roue, en lignes : elle rejoint la ligne choisie.
    wheel: f32,
    /// L'établi : la part du gros plan (0 la vue d'ensemble), le dernier message et sa part
    /// montrée, l'âge en tours de chaque éclat (son numéro).
    zoom: f32,
    message: String,
    toast: f32,
    sparkles: Vec<(u32, u32)>,
    /// La part montrée d'une question ou d'un message de *Garage Bank*.
    ask: f32,
    /// FREE BATTLE : du CPU (0) à notre Robo (1), le côté éclairé.
    side: f32,
}

/// L'écran que le HUD montre : en changer relance le fondu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Panel {
    Menu,
    List(usize),
    View,
    Pose,
    Polish,
    Drawers,
    Keyboard,
    Foe(Option<usize>),
    Setup,
    /// Une boutique : son écran (les rayons, une liste, les boîtes, une ouverture).
    Shop(u8),
    Items,
    Records,
    Notes,
    Missions,
    Ready,
    Score,
    Courses,
    Stairs,
    Arenas,
    Ending,
    System,
    Received,
    Logos,
    Film,
    Title,
    Credits,
    Tobe,
    Erase,
    Slots,
}

impl Motion {
    /// Un tour : le fondu avance, les plaques et la roue font la moitié du chemin qui leur reste.
    /// Le premier écran vu est montré d'emblée (le Garage s'ouvre déjà sur un fondu).
    fn step(&mut self, v: &GarageHudValues) {
        let panel = match (&v.list, &v.dio) {
            _ if v.setup.is_some() => Panel::Setup,
            _ if matches!(v.opening, Some(OpeningValues::Logos { .. })) => Panel::Logos,
            _ if matches!(v.opening, Some(OpeningValues::Film)) => Panel::Film,
            _ if v.opening.is_some() => Panel::Title,
            _ if v.slots.is_some() => Panel::Slots,
            _ if v.closing.is_some() => match v.closing {
                Some(ClosingValues::Credits(_)) => Panel::Credits,
                Some(ClosingValues::Tobe(_)) => Panel::Tobe,
                _ => Panel::Erase,
            },
            _ if v.items.is_some() => Panel::Items,
            _ if v.records.is_some() => Panel::Records,
            _ if v.notes.is_some() => Panel::Notes,
            _ if v.missions.is_some() => Panel::Missions,
            _ if v.ready.is_some() => Panel::Ready,
            _ if v.score.is_some() => Panel::Score,
            _ if v.courses.is_some() => Panel::Courses,
            _ if v.stairs.is_some() => Panel::Stairs,
            _ if v.arenas.is_some() => Panel::Arenas,
            _ if v.ending.is_some() => Panel::Ending,
            _ if v.system.is_some() => Panel::System,
            _ if v.received.is_some() => Panel::Received,
            _ if v.shop.is_some() => Panel::Shop(match v.shop.as_ref().map(|s| &s.view) {
                Some(ShopView::List(_)) => 1,
                Some(ShopView::Boxes { .. }) => 2,
                Some(ShopView::Opened { .. }) => 3,
                _ => 0,
            }),
            _ if v.foe.is_some() => Panel::Foe(v.foe.and_then(|f| f.sheet)),
            _ if v.polish.is_some() => Panel::Polish,
            _ if v.data.as_ref().is_some_and(|d| d.keyboard.is_some()) => Panel::Keyboard,
            _ if v.data.is_some() => Panel::Drawers,
            (Some(list), _) => Panel::List(list.slot),
            (None, Some(dio)) if matches!(dio.screen, DioScreen::View { .. }) => Panel::View,
            (None, Some(_)) => Panel::Pose,
            (None, None) => Panel::Menu,
        };
        let fresh = self.panel != Some(panel);
        if fresh {
            self.shown = if self.panel.is_none() { 1.0 } else { 0.0 };
            self.panel = Some(panel);
        }
        self.shown = (self.shown + 1.0 / FADE_TOURS).min(1.0);
        let toward = |from: f32, to: f32| {
            if fresh || (to - from).abs() < 0.02 {
                to
            } else {
                from + (to - from) * 0.5
            }
        };
        for (slot, open) in self.open.iter_mut().enumerate() {
            *open = toward(*open, if v.entry == Some(slot) { 1.0 } else { 0.0 });
        }
        if let Some(s) = &v.setup {
            self.side = toward(self.side, s.side as f32);
        }
        if let Some(d) = &v.data {
            let notice = d.keyboard.as_ref().is_some_and(|k| k.notice.is_some());
            let asked = d.question.is_some() || notice;
            // Elle s'ouvre en fondu ; fermée, elle s'efface d'un coup (son texte est parti).
            self.ask = if asked { toward(self.ask, 1.0) } else { 0.0 };
        }
        if let Some(p) = &v.polish {
            self.zoom = toward(self.zoom, if p.spot.is_some() { 1.0 } else { 0.0 });
            if let Some(message) = &p.message {
                self.message.clone_from(message);
            }
            self.toast = toward(self.toast, if p.message.is_some() { 1.0 } else { 0.0 });
            self.sparkles = (p.sparkles.iter())
                .map(|&(serial, _)| {
                    let old = self.sparkles.iter().find(|s| s.0 == serial);
                    (serial, old.map_or(0, |s| s.1 + 1))
                })
                .collect();
        }
        if let Some(list) = &v.list {
            // Un saut d'onglet : la roue n'en montre que la fin.
            // La roue est un cercle : d'un bout à l'autre, elle passe par le plus court.
            let (to, n) = (list.selected as f32, list.rows.len().max(1) as f32);
            let from = self.wheel - ((self.wheel - to) / n).round() * n;
            self.wheel = toward(from.clamp(to - 1.5, to + 1.5), to);
        }
    }
}

impl GarageHudValues {
    /// L'écran joue un tour par image.
    fn every_image(&self) -> bool {
        self.notes.is_some()
            || self.opening.is_some()
            || self.closing.is_some()
            || self.missions.is_some()
            || self.score.is_some()
            || self.courses.is_some()
            || self.stairs.is_some()
            || self.data.as_ref().is_some_and(|d| d.player)
    }
}

impl GarageHudPainter {
    /// Un autre peintre a envoyé sa feuille à la fenêtre : la prochaine part entière.
    pub fn forget(&mut self) {
        self.canvas.iter_mut().for_each(Canvas::forget);
    }

    /// La feuille du tour n° `tour` ; `None` hors du large ou avec les écrans de la DS.
    pub fn frame(
        &mut self,
        settings: &crate::enhancements::Enhancements,
        v: &GarageHudValues,
        art: &HudArt,
        tour: u64,
    ) -> Option<HudFrame> {
        if !settings.wide() {
            return None;
        }
        let scale = u32::from(settings.resolution).clamp(2, 4);
        if let Some(held) = self.held.take()
            && v.every_image()
            && (held.width, held.height) == Canvas::size(scale, false)
        {
            return Some(held);
        }
        let cv = match &mut self.canvas {
            Some(cv) if (cv.width, cv.height) == Canvas::size(scale, false) => cv,
            slot => slot.insert(Canvas::new(scale, false)),
        };
        self.motion.step(v);
        let motion = &self.motion;
        let hits = cv.redraw(false, |cv| {
            let mut hits = Vec::new();
            let mut p = Painter {
                cv,
                hits: &mut hits,
                art,
                language: crate::menu_text::menu_language(settings),
                t: tour as f32 / TOURS_PER_SECOND / if v.every_image() { 2.0 } else { 1.0 },
                opacity: f32::from(settings.hud_opacity.min(100)) / 100.0,
                light: v.light.clamp(0.0, 1.0) * motion.shown,
                motion,
                demo: v.demo.is_some(),
            };
            if let Some(opening) = &v.opening {
                p.opening(opening);
            }
            if let Some(closing) = &v.closing {
                p.closing(closing);
            }
            if let Some(slots) = &v.slots {
                p.slots(slots);
            }
            if let Some(shop) = &v.shop {
                p.shop(shop);
            }
            if let Some(items) = &v.items {
                p.items(items);
            }
            if let Some(records) = &v.records {
                p.records(records);
            }
            if let Some(notes) = &v.notes {
                p.notes(notes);
            }
            if let Some(missions) = &v.missions {
                p.missions(missions);
            }
            if let Some(ready) = &v.ready {
                p.ready(ready);
            }
            if let Some(score) = &v.score {
                p.score(score);
            }
            if let Some(courses) = &v.courses {
                p.courses(courses);
            }
            if let Some(stairs) = &v.stairs {
                p.stairs(stairs);
            }
            if let Some(arenas) = &v.arenas {
                p.arenas(arenas);
            }
            if let Some(ending) = &v.ending {
                p.ending(ending);
            }
            if let Some(system) = &v.system {
                p.system(system);
            }
            if let Some(received) = &v.received {
                p.received(received);
            }
            match (&v.list, &v.dio) {
                _ if v.opening.is_some() || v.closing.is_some() || v.slots.is_some() => {}
                _ if v.shop.is_some() || v.items.is_some() => {}
                _ if v.records.is_some() || v.notes.is_some() => {}
                _ if v.missions.is_some() || v.system.is_some() => {}
                _ if v.received.is_some() => {}
                _ if v.ready.is_some() || v.score.is_some() => {}
                _ if v.courses.is_some() || v.ending.is_some() => {}
                _ if v.arenas.is_some() || v.stairs.is_some() => {}
                _ if v.setup.is_some() => p.setup(v.setup.as_ref()),
                _ if v.foe.is_some() => p.foe(v),
                _ if v.polish.is_some() => p.polish(v.polish.as_ref()),
                _ if v.data.is_some() => p.data(v.data.as_ref()),
                (Some(list), _) => p.list(list),
                (None, Some(dio)) => p.dio(dio),
                (None, None) => p.menu(v),
            }
            if let Some(lit) = v.demo {
                p.start_icon(lit, v.light);
            }
            hits
        });
        let mut frame = crate::hud_wide::send(cv, false, true);
        // L'image au large est l'écran du bas (View, Pose, l'établi), ou nos zones la couvrent
        // toute (le menu, les listes, *Garage Bank*) : la souris y touche.
        frame.wide_touch = true;
        frame.hits = hits;
        // (Un film, ou le décor du générique : des lumières, pas des pixels francs.)
        frame.smooth = matches!(v.opening, Some(OpeningValues::Film))
            || matches!(v.closing, Some(ClosingValues::Credits(_)));
        frame.cloth = v.polish.as_ref().and_then(|p| cloth(p, art));
        self.held = v.every_image().then(|| HudFrame {
            rgba: Vec::new(),
            region: [0; 4],
            hits: frame.hits.clone(),
            cloth: None,
            ..frame
        });
        Some(frame)
    }
}

/// Les couleurs des poignées de la pose, comme le jeu : *Twist* rouge, *Rotate* vert, *Bend*
/// bleu, *Swivel* jaune (relevées sur sa capture de l'aide).
const HANDLES: [Color; 4] = [rgb(0xe83a3a), rgb(0x3ad85a), rgb(0x3a5ae8), rgb(0xe8d83a)];

/// La silhouette de l'établi (celle du jeu, redessinée ; relevée sur son image, en pixels DS) :
/// la moitié gauche de l'écran. Chaque partie : ses taches, à gauche puis à droite (la même : une
/// seule tache ; le Robo nous fait face, « gauche » est donc sa droite), et son contour.
type DirtPart = ([usize; 2], bool, &'static [(f32, f32)]);

const DIRT_ROBO: [DirtPart; 8] = [
    // La tête, le buste, le bassin : d'un seul tenant.
    (
        [0, 0],
        false,
        &[
            (58.5, 53.0),
            (61.0, 51.0),
            (67.0, 51.0),
            (69.5, 53.0),
            (69.5, 61.0),
            (67.0, 65.0),
            (61.0, 65.0),
            (58.5, 61.0),
        ],
    ),
    (
        [1, 1],
        false,
        &[
            (51.5, 67.5),
            (58.0, 67.5),
            (64.0, 70.0),
            (70.0, 67.5),
            (76.5, 67.5),
            (76.5, 76.0),
            (72.0, 80.0),
            (70.0, 86.5),
            (58.0, 86.5),
            (56.0, 80.0),
            (51.5, 76.0),
        ],
    ),
    (
        [2, 2],
        false,
        &[
            (57.0, 91.0),
            (71.0, 91.0),
            (71.0, 93.0),
            (67.0, 96.5),
            (66.0, 100.5),
            (62.0, 100.5),
            (61.0, 96.5),
            (57.0, 93.0),
        ],
    ),
    // Le pod (les deux épaulières), les bras, le gun et la bombe, les cuisses, les jambes.
    (
        [11, 11],
        true,
        &[
            (47.5, 48.5),
            (54.0, 48.5),
            (54.0, 62.5),
            (51.0, 66.0),
            (46.5, 66.0),
            (44.0, 68.5),
            (44.0, 76.5),
            (39.5, 76.5),
            (39.5, 64.5),
            (43.0, 61.0),
            (47.5, 59.0),
        ],
    ),
    (
        [5, 3],
        true,
        &[
            (42.5, 68.0),
            (49.5, 68.0),
            (50.0, 70.0),
            (50.0, 89.0),
            (48.5, 91.0),
            (44.0, 91.0),
            (42.5, 89.0),
        ],
    ),
    (
        [6, 4],
        true,
        &[
            (36.0, 92.0),
            (42.0, 92.0),
            (49.0, 95.0),
            (49.0, 101.0),
            (46.5, 102.5),
            (46.5, 113.0),
            (43.5, 117.0),
            (38.0, 117.0),
            (37.5, 99.0),
            (36.0, 96.5),
        ],
    ),
    (
        [9, 7],
        true,
        &[
            (55.5, 97.5),
            (57.5, 97.5),
            (61.5, 103.0),
            (61.5, 112.0),
            (60.0, 120.0),
            (56.0, 120.0),
            (51.5, 112.0),
            (51.5, 103.0),
        ],
    ),
    (
        [10, 8],
        true,
        &[
            (52.0, 121.0),
            (56.5, 121.0),
            (59.0, 127.0),
            (59.0, 145.0),
            (58.5, 151.0),
            (45.0, 151.0),
            (44.0, 147.5),
            (47.5, 141.0),
            (49.0, 124.0),
        ],
    ),
];

/// Les couleurs des quatre rangs de saleté, celles du jeu (palettes 1 à 4 de
/// `brush/dirtrobo.lz`) : le haut et le bas du dégradé, le bord.
const DIRT_COLORS: [[Color; 3]; 4] = [
    [rgb(0xf0f0b8), rgb(0xd8d840), rgb(0x909000)],
    [rgb(0xd0f0f0), rgb(0x40d8d8), rgb(0x009090)],
    [rgb(0x80a8a8), rgb(0x209090), rgb(0x005050)],
    [rgb(0x506060), rgb(0x004040), rgb(0x001818)],
];

/// La couleur du symbole de chaque chiffon (*Normal*, *Super*, *Dirty*).
const CLOTHS: [Color; 3] = [rgb(0xf4f0e0), rgb(0x7fe8ff), rgb(0xc49a6a)];

/// Notre fond de l'établi au large (sur la DS, une image de 256 pixels) : bleu nuit qui s'éclaire
/// au milieu, une grille, deux cercles ; RGBA, [`crate::hd::BACK_WIDTH`] × 192.
pub fn bench_back() -> &'static [u8] {
    static BACK: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
    BACK.get_or_init(|| {
        let width = crate::hd::BACK_WIDTH;
        let (near, far) = (rgb(0x28466a), rgb(0x0a1628));
        let (w, h) = (width as i32, H as i32);
        let mut out = Vec::with_capacity((4 * w * h) as usize);
        for y in 0..h {
            for x in 0..w {
                let (dx, dy) = (x - w / 2, y - h / 2);
                let r = (dx as f32).hypot(dy as f32);
                let t = ((r - 10.0) / 210.0).clamp(0.0, 1.0);
                let ring = [60.0, 90.0].iter().any(|c| (r - c).abs() < 0.5);
                let line = dx % 16 == 0 || dy % 16 == 0;
                let light = if ring {
                    0.16
                } else if line {
                    0.07
                } else {
                    0.0
                };
                for k in 0..3 {
                    let c = near[k] + (far[k] - near[k]) * t;
                    let c = c + ([0.55, 0.78, 0.9][k] - c) * light;
                    out.push((c * 255.0 + 0.5) as u8);
                }
                out.push(255);
            }
        }
        out
    })
}

/// Le mannequin de l'aide de *POSE* (celui du jeu, redessiné ; boîte de 40 × 64, la moitié
/// gauche, `true` : la droite en miroir) : chaque partie avec sa poignée (0 à 3, 4 : gris).
/// Une partie du mannequin : son contour, sa poignée, et si elle a sa jumelle en miroir.
type Limb = (&'static [(f32, f32)], usize, bool);

const MANNEQUIN: [Limb; 9] = [
    (
        &[
            (16.0, 0.0),
            (24.0, 0.0),
            (25.0, 2.0),
            (25.0, 8.0),
            (23.0, 10.0),
            (17.0, 10.0),
            (15.0, 8.0),
            (15.0, 2.0),
        ],
        3,
        false,
    ),
    (
        &[
            (11.0, 11.0),
            (17.0, 11.0),
            (20.0, 13.0),
            (20.0, 25.0),
            (15.0, 25.0),
            (11.0, 17.0),
        ],
        3,
        true,
    ),
    (
        &[(14.0, 26.0), (26.0, 26.0), (26.0, 30.0), (14.0, 30.0)],
        4,
        false,
    ),
    (
        &[
            (5.0, 11.0),
            (10.5, 11.0),
            (10.5, 20.0),
            (4.5, 20.0),
            (4.5, 13.0),
        ],
        0,
        true,
    ),
    (
        &[(4.0, 21.0), (10.0, 21.0), (10.5, 30.0), (4.0, 30.0)],
        1,
        true,
    ),
    (
        &[(5.0, 31.0), (10.0, 31.0), (10.5, 35.0), (4.5, 35.0)],
        2,
        true,
    ),
    (
        &[
            (12.5, 31.0),
            (19.0, 31.0),
            (19.0, 43.0),
            (17.0, 45.0),
            (12.5, 45.0),
        ],
        0,
        true,
    ),
    (
        &[(12.5, 46.0), (19.0, 46.0), (19.0, 58.0), (12.5, 58.0)],
        1,
        true,
    ),
    (
        &[
            (11.5, 59.0),
            (19.0, 59.0),
            (19.5, 63.5),
            (10.0, 63.5),
            (10.0, 61.0),
        ],
        2,
        true,
    ),
];

struct Painter<'a> {
    cv: &'a mut Canvas,
    /// Les zones cliquables dessinées à ce tour.
    hits: &'a mut Vec<Hit>,
    art: &'a HudArt,
    language: crate::enhancements::Language,
    /// Le moment, en secondes (les coins qui respirent).
    t: f32,
    /// L'opacité des fonds (réglage `hud_opacity`).
    opacity: f32,
    /// La luminosité des fondus : tout le HUD s'éteint avec l'écran.
    light: f32,
    motion: &'a Motion,
    /// Une démo : les aides ne sont pas dessinées (une vraie touche la coupe).
    demo: bool,
}

/// Un rectangle aux coins coupés (en haut à gauche et en bas à droite), comme les cadres.
pub(crate) fn cut(x: f32, y: f32, w: f32, h: f32, c: f32) -> [(f32, f32); 6] {
    [
        (x + c, y),
        (x + w, y),
        (x + w, y + h - c),
        (x + w - c, y + h),
        (x, y + h),
        (x, y + c),
    ]
}

/// Un parallélogramme penché (les crans des jauges).
fn slant(x: f32, y: f32, w: f32, h: f32, s: f32) -> [(f32, f32); 4] {
    [(x + s, y), (x + w, y), (x + w - s, y + h), (x, y + h)]
}

/// Un disque en polygone (12 côtés : la feuille en remplit 12 au plus).
fn disc(cx: f32, cy: f32, r: f32) -> Vec<(f32, f32)> {
    (0..12)
        .map(|k| {
            let a = k as f32 * std::f32::consts::TAU / 12.0;
            (cx + r * a.cos(), cy + r * a.sin())
        })
        .collect()
}

/// Les symboles des pièces, redessinés d'après ceux du jeu sur une case de 12 : des polygones
/// **convexes** (la feuille ne remplit que ceux-là), puis les trous sombres.
/// Un symbole : ses polygones pleins, puis ses trous sombres (centre x, y et rayon).
type Icon = (Vec<Vec<(f32, f32)>>, Vec<(f32, f32, f32)>);

fn part_icon(kind: usize) -> Icon {
    let p = |pts: &[(f32, f32)]| pts.to_vec();
    match kind {
        // Le corps : le Robo de face (tête, épaules, buste, bras, jambes et pieds).
        0 => (
            vec![
                p(&[
                    (5.0, 0.4),
                    (7.0, 0.4),
                    (7.5, 1.0),
                    (7.5, 2.4),
                    (7.0, 2.9),
                    (5.0, 2.9),
                    (4.5, 2.4),
                    (4.5, 1.0),
                ]),
                p(&[(2.6, 3.3), (9.4, 3.3), (9.4, 5.0), (2.6, 5.0)]),
                p(&[(4.0, 5.0), (8.0, 5.0), (7.6, 7.8), (4.4, 7.8)]),
                p(&[(0.7, 3.8), (2.1, 3.8), (2.1, 7.8), (1.5, 8.6), (0.7, 7.8)]),
                p(&[
                    (9.9, 3.8),
                    (11.3, 3.8),
                    (11.3, 7.8),
                    (10.5, 8.6),
                    (9.9, 7.8),
                ]),
                p(&[(4.2, 8.2), (5.7, 8.2), (5.7, 10.4), (4.2, 10.4)]),
                p(&[(3.8, 10.4), (5.7, 10.4), (5.2, 11.6), (3.2, 11.6)]),
                p(&[(6.3, 8.2), (7.8, 8.2), (7.8, 10.4), (6.3, 10.4)]),
                p(&[(6.3, 10.4), (8.2, 10.4), (8.8, 11.6), (6.8, 11.6)]),
            ],
            vec![],
        ),
        // Le gun, de profil : ailette, canon, bouche, poignée.
        1 => (
            vec![
                p(&[(0.6, 1.8), (4.2, 1.8), (5.0, 3.4), (1.6, 3.4)]),
                p(&[
                    (2.8, 3.8),
                    (8.6, 3.8),
                    (8.6, 7.2),
                    (2.8, 7.2),
                    (2.2, 6.4),
                    (2.2, 4.6),
                ]),
                p(&[(9.1, 3.0), (9.8, 3.0), (9.8, 8.0), (9.1, 8.0)]),
                p(&[(10.3, 4.5), (11.7, 4.5), (11.7, 6.1), (10.3, 6.1)]),
                p(&[(2.2, 9.0), (4.4, 7.2), (6.2, 7.2), (4.2, 9.6)]),
                p(&[(1.0, 11.6), (2.2, 9.0), (4.2, 9.6), (3.4, 11.6)]),
            ],
            vec![(11.0, 5.3, 0.4)],
        ),
        // La bombe : l'obus couché, ailerons à gauche, pointe à droite.
        2 => (
            vec![
                p(&[(0.6, 1.8), (3.8, 1.8), (4.6, 3.2), (1.6, 3.2)]),
                p(&[(1.6, 8.8), (4.6, 8.8), (3.8, 10.2), (0.6, 10.2)]),
                p(&[(1.8, 3.6), (2.6, 3.6), (2.6, 8.4), (1.8, 8.4)]),
                p(&[
                    (3.0, 3.6),
                    (8.2, 3.6),
                    (10.0, 4.4),
                    (11.6, 6.0),
                    (10.0, 7.6),
                    (8.2, 8.4),
                    (3.0, 8.4),
                ]),
            ],
            vec![],
        ),
        // Le pod : deux fusées debout reliées par deux barres.
        3 => {
            let rocket = |m: f32| {
                let x = |v: f32| if m < 0.0 { 12.0 - v } else { v };
                vec![
                    vec![
                        (x(2.6), 0.6),
                        (x(3.4), 1.8),
                        (x(3.6), 10.8),
                        (x(1.6), 10.8),
                        (x(1.8), 1.8),
                    ],
                    vec![(x(1.6), 8.0), (x(0.4), 9.6), (x(0.4), 10.8), (x(1.6), 10.8)],
                ]
            };
            let mut polys = rocket(1.0);
            polys.extend(rocket(-1.0));
            polys.push(p(&[(4.4, 4.6), (7.6, 4.6), (7.6, 5.8), (4.4, 5.8)]));
            polys.push(p(&[(4.4, 7.2), (7.6, 7.2), (7.6, 8.4), (4.4, 8.4)]));
            (polys, vec![])
        }
        // Un diorama : une petite scène, un mur et son sol.
        5 => (
            vec![
                p(&[(1.0, 2.8), (5.6, 0.4), (5.6, 4.8), (1.0, 7.2)]),
                p(&[(1.4, 8.4), (6.4, 5.8), (11.0, 8.2), (6.0, 10.8)]),
            ],
            vec![],
        ),
        // L'arène (le rayon des boutiques) : un plan quadrillé, vu de biais.
        6 => (
            vec![
                p(&[(3.0, 1.0), (11.0, 1.0), (10.8, 2.0), (2.8, 2.0)]),
                p(&[(1.2, 10.0), (9.2, 10.0), (9.0, 11.0), (1.0, 11.0)]),
                p(&[(3.0, 1.0), (4.0, 1.0), (2.0, 11.0), (1.0, 11.0)]),
                p(&[(10.0, 1.0), (11.0, 1.0), (9.0, 11.0), (8.0, 11.0)]),
                p(&[(6.5, 1.0), (7.5, 1.0), (5.5, 11.0), (4.5, 11.0)]),
                p(&[(2.1, 5.5), (10.1, 5.5), (9.9, 6.5), (1.9, 6.5)]),
            ],
            Vec::new(),
        ),
        // Les jambes (C4, choix du développeur) : la jambe pliée de profil, épaisseur moyenne,
        // le genou marqué, la botte et son propulseur.
        _ => (
            vec![
                p(&[(7.4, 0.4), (10.6, 0.4), (10.6, 3.0), (8.8, 4.0), (6.8, 2.8)]),
                p(&[(6.6, 2.4), (8.9, 3.8), (7.2, 7.0), (4.6, 5.8)]),
                p(&[(4.6, 5.9), (7.3, 7.0), (8.3, 9.4), (5.4, 9.4)]),
                p(&[
                    (2.0, 9.3),
                    (8.8, 9.3),
                    (9.8, 10.5),
                    (9.8, 11.8),
                    (0.6, 11.8),
                    (0.6, 10.6),
                ]),
                p(&[(8.9, 7.0), (11.4, 8.6), (11.4, 9.5), (9.6, 9.6)]),
                disc(5.9, 6.4, 1.3),
            ],
            vec![(9.0, 1.6, 0.6), (5.9, 6.4, 0.55)],
        ),
    }
}

impl Painter<'_> {
    fn tr<'s>(&self, s: &'s str) -> &'s str {
        crate::menu_text::tr(self.language, s)
    }

    /// La largeur de `s` dans la police du jeu, à l'échelle `k`, ses icônes en ligne comprises.
    fn width(&self, s: &str, k: f32) -> f32 {
        let font = &self.art.font;
        let letters = |s: &str| {
            s.chars()
                .map(|c| {
                    let w = font.width(font.index(c as u16));
                    (i32::from(w.left) + i32::from(w.glyph) + 1).max(0) as f32
                })
                .sum::<f32>()
        };
        k * inline_pieces(s)
            .map(|(icon, piece)| icon.map_or(0.0, |_| INLINE_ADVANCE) + letters(piece))
            .sum::<f32>()
    }

    /// La plus grande des tailles [`MID`] et [`SMALL`] où `s` tient dans `w` pixels.
    fn size(&self, s: &str, w: f32) -> f32 {
        if self.width(s, MID) <= w { MID } else { SMALL }
    }

    /// Un texte dans la police du jeu, à l'échelle `k` ([`BIG`], [`MID`] ou [`SMALL`]) ; rend sa
    /// largeur.
    fn text(&mut self, s: &str, x: f32, y: f32, k: f32, ink: Color, outline: bool) -> f32 {
        let a = self.light;
        let outline = outline.then_some(faint(EDGE, a));
        let mut pen = x;
        for (icon, piece) in inline_pieces(s) {
            if let Some(rgba) = icon.and_then(|number| self.art.inline(number)) {
                let mut rgba = rgba.to_vec();
                for px in rgba.as_chunks_mut::<4>().0 {
                    px[3] = (f32::from(px[3]) * a * ink[3]) as u8;
                }
                let side = 16.0 * k;
                // L'icône du jeu a 16 pixels de haut pour des lettres de 12.
                let at = [pen, y - 1.0 * k, side, side];
                self.cv.image(&rgba, 16, [0, 0, 16, 16], at);
            }
            if icon.is_some() {
                pen += INLINE_ADVANCE * k;
            }
            self.cv
                .text_scaled(&self.art.font, piece, (pen, y, k), faint(ink, a), outline);
            pen += self.width(piece, k);
        }
        pen - x
    }

    /// L'étiquette du style d'un corps, calée à droite en `right` : son intitulé, son nom dans la
    /// couleur du jeu.
    fn style_tag(&mut self, style: usize, right: f32, y: f32) {
        let words = body_words(self.language);
        let (Some(name), Some(&color)) = (words.styles.get(style), STYLE_COLORS.get(style)) else {
            return;
        };
        let w = self.width(name, SMALL) + 5.0;
        let x = right - w;
        let pill = cut(x, y, w, 7.5, 2.0);
        self.fill(&pill, faint(color, 0.14));
        self.stroke(&pill, 0.5, faint(color, 0.85));
        self.text(name, x + 2.75, y + 0.75, SMALL, color, false);
        let lw = self.width(words.style, SMALL);
        self.text(words.style, x - lw - 2.0, y + 0.75, SMALL, CYAN, false);
    }

    /// La ligne de l'attaque chargée d'un corps, sous ses jauges : l'intitulé, puis le mot là où
    /// commencent les jauges (`gauge`).
    fn charge_line(&mut self, charge: usize, x: f32, gauge: f32, y: f32) {
        let words = body_words(self.language);
        if let Some(name) = words.charges.get(charge) {
            self.text(&words.charge.to_uppercase(), x, y, SMALL, CYAN, false);
            self.text(name, gauge, y, SMALL, INK, true);
        }
    }

    fn fill(&mut self, poly: &[(f32, f32)], c: Color) {
        let c = faint(c, self.light);
        self.cv.fill(poly, &Paint::Solid(c));
    }

    fn stroke(&mut self, poly: &[(f32, f32)], w: f32, c: Color) {
        let c = faint(c, self.light);
        self.cv.stroke(poly, w, c);
    }

    /// Un trait de (x0, y0) à (x1, y1), de largeur `w`.
    fn segment(&mut self, (x0, y0): (f32, f32), (x1, y1): (f32, f32), w: f32, c: Color) {
        let len = ((x1 - x0).powi(2) + (y1 - y0).powi(2)).sqrt();
        if len == 0.0 {
            return;
        }
        let (nx, ny) = (-(y1 - y0) / len * w / 2.0, (x1 - x0) / len * w / 2.0);
        self.fill(
            &[
                (x0 + nx, y0 + ny),
                (x1 + nx, y1 + ny),
                (x1 - nx, y1 - ny),
                (x0 - nx, y0 - ny),
            ],
            c,
        );
    }

    /// Un rectangle dont la couleur change de gauche à droite (`color` : de 0 à 1).
    fn across(&mut self, x: f32, y: f32, w: f32, h: f32, color: impl Fn(f32) -> Color) {
        let light = self.light;
        self.cv.across([x, y, w, h], |t| faint(color(t), light));
    }

    /// Un trait horizontal qui luit au milieu et s'éteint aux deux bouts.
    fn glow_line(&mut self, x: f32, y: f32, w: f32) {
        self.across(x, y, w, 0.75, |t| {
            faint(rgb(0x96f0f0), 1.0 - (2.0 * t - 1.0).abs())
        });
    }

    /// Le liseré du haut, comme celui de la carte : deux traits qui partent des bords.
    fn top_lines(&mut self) {
        self.across(8.0, 18.0, 142.0, 0.5, |t| faint(CYAN, 0.9 * (1.0 - t)));
        self.across(W - 150.0, 18.0, 142.0, 0.5, |t| faint(CYAN, 0.9 * t));
    }

    /// Le dégradé sombre d'un bord (haut ou bas), de profondeur `d`.
    fn fade(&mut self, top: bool, d: f32, a: f32) {
        let a = (a * self.opacity).min(1.0) * self.light;
        let stops = [
            (0.0, faint(NIGHT, a)),
            (0.6, faint(NIGHT, a * 0.45)),
            (1.0, faint(NIGHT, 0.0)),
        ];
        let rev = [
            (0.0, faint(NIGHT, 0.0)),
            (0.4, faint(NIGHT, a * 0.45)),
            (1.0, faint(NIGHT, a)),
        ];
        if top {
            self.cv.rect(0.0, 0.0, W, d, &Paint::Grad(0.0, d, &stops));
        } else {
            self.cv.rect(0.0, H - d, W, d, &Paint::Grad(H - d, H, &rev));
        }
    }

    /// Une plaque de verre : fond bleu nuit translucide, liseré.
    fn glass(&mut self, poly: &[(f32, f32)], on: bool) {
        let tint = if on {
            faint(LIT, 0.75)
        } else {
            faint(NAVY, 0.62)
        };
        let tint = faint(tint, self.opacity / 0.85);
        self.fill(poly, tint);
        let edge = if on {
            faint(BRIGHT, 0.9)
        } else {
            faint(CYAN, 0.5)
        };
        self.stroke(poly, 0.5, edge);
    }

    /// Les coins vifs d'une sélection (crochets), qui respirent.
    fn brackets(&mut self, x: f32, y: f32, w: f32, h: f32) {
        self.corners(x, y, w, h, BRIGHT);
    }

    /// Les mêmes, de la couleur `color`.
    fn corners(&mut self, x: f32, y: f32, w: f32, h: f32, color: Color) {
        let p = 0.5 + 0.5 * (self.t * 4.0).sin();
        let (d, c) = (1.0 + p, 5.0);
        let color = faint(color, 0.7 + 0.3 * p);
        for (cx, cy, sx, sy) in [
            (x - d, y - d, 1.0, 1.0),
            (x + w + d, y - d, -1.0, 1.0),
            (x - d, y + h + d, 1.0, -1.0),
            (x + w + d, y + h + d, -1.0, -1.0),
        ] {
            self.segment((cx, cy), (cx + sx * c, cy), 0.9, color);
            self.segment((cx, cy), (cx, cy + sy * c), 0.9, color);
        }
    }

    /// Le symbole d'une pièce dans sa pastille (x, y, côté s), éteinte ou allumée.
    fn badge(&mut self, kind: usize, x: f32, y: f32, s: f32, on: bool) {
        let frame = cut(x, y, s, s, s * 0.2);
        let back = if on { faint(CYAN, 0.35) } else { rgb(0x0a1e32) };
        self.fill(&frame, faint(back, if on { 1.0 } else { 0.7 }));
        self.stroke(&frame, 0.5, if on { BRIGHT } else { faint(CYAN, 0.7) });
        self.icon(kind, x, y, s, if on { INK } else { BRIGHT });
    }

    /// Le symbole seul, dans une pastille de côté `s` en (x, y).
    fn icon(&mut self, kind: usize, x: f32, y: f32, s: f32, ink: Color) {
        let (polys, holes) = part_icon(kind);
        let (k, ox, oy) = (s * 0.66 / 12.0, x + s * 0.17, y + s * 0.17);
        for poly in polys {
            let pts: Vec<(f32, f32)> = poly
                .iter()
                .map(|&(a, b)| (ox + a * k, oy + b * k))
                .collect();
            self.fill(&pts, ink);
        }
        for (cx, cy, r) in holes {
            self.fill(
                &disc(ox + cx * k, oy + cy * k, r * k),
                faint(rgb(0x0a1e32), 0.9),
            );
        }
    }

    /// Une jauge de 10 crans en biais.
    fn gauge(&mut self, x: f32, y: f32, v: i32, seg: f32) {
        for i in 0..10 {
            let c = if i < v {
                [
                    (140.0 + 10.0 * i as f32) / 255.0,
                    240.0 / 255.0,
                    240.0 / 255.0,
                    1.0,
                ]
            } else {
                faint(rgb(0x142840), 0.75)
            };
            self.fill(&slant(x + i as f32 * (seg + 1.0), y, seg, 4.0, 1.2), c);
        }
    }

    /// Une touche (capuchon) et son action, depuis x ; rend la largeur.
    fn hint(&mut self, keys: &[&str], label: &str, x: f32, y: f32, k: f32) -> f32 {
        let mut pen = x;
        for key in keys {
            let w = (self.width(key, SMALL) + 5.0).max(9.0);
            let cap = cut(pen, y, w, 9.0, 2.0);
            self.fill(&cap, faint(KEY, 0.92));
            if *key == "S" {
                // Le stylet : un trait penché et sa pointe.
                let (cx, cy) = (pen + w / 2.0, y + 4.5);
                self.segment((cx - 2.0, cy + 2.0), (cx + 2.4, cy - 2.4), 1.1, KEY_INK);
                self.fill(
                    &[
                        (cx - 3.0, cy + 3.0),
                        (cx - 2.6, cy + 1.2),
                        (cx - 1.2, cy + 2.6),
                    ],
                    KEY_INK,
                );
            } else if *key == "+" {
                // La croix directionnelle.
                let (cx, cy) = (pen + w / 2.0, y + 4.5);
                self.fill(
                    &[
                        (cx - 0.9, cy - 2.9),
                        (cx + 0.9, cy - 2.9),
                        (cx + 0.9, cy + 2.9),
                        (cx - 0.9, cy + 2.9),
                    ],
                    KEY_INK,
                );
                self.fill(
                    &[
                        (cx - 2.9, cy - 0.9),
                        (cx + 2.9, cy - 0.9),
                        (cx + 2.9, cy + 0.9),
                        (cx - 2.9, cy + 0.9),
                    ],
                    KEY_INK,
                );
            } else {
                let kw = self.width(key, SMALL) - SMALL;
                self.text(key, pen + (w - kw) / 2.0, y + 1.5, SMALL, KEY_INK, false);
            }
            pen += w + 2.0;
        }
        let label = self.tr(label).to_owned();
        pen += 1.0;
        let dy = if k == MID { 0.0 } else { 1.5 };
        pen += self.text(&label, pen, y + dy, k, INK, true);
        pen - x
    }

    /// La largeur d'une aide, sans la dessiner.
    fn hint_width(&self, keys: &[&str], label: &str, k: f32) -> f32 {
        let keys: f32 = keys
            .iter()
            .map(|k| (self.width(k, SMALL) + 5.0).max(9.0) + 2.0)
            .sum();
        keys + 1.0 + self.width(self.tr(label), k)
    }

    /// La plus grande taille où une aide tient dans `w` pixels.
    fn hint_size(&self, keys: &[&str], label: &str, w: f32) -> f32 {
        if self.hint_width(keys, label, MID) <= w {
            MID
        } else {
            SMALL
        }
    }

    /// La rangée du bas, chaque aide cliquable : elle presse ses touches.
    fn key_bar(&mut self, left: &[(&[&str], &str)], right: &[(&[&str], &str)]) {
        let places = self.hints(left, right, H - 13.0);
        for ((keys, _), (x, w)) in left.iter().chain(right).zip(places) {
            use hadron_sim::Buttons as B;
            let held = keys.iter().fold(B::from_bits(0), |held, key| {
                held | match *key {
                    "A" => B::A,
                    "B" => B::B,
                    "L" => B::L,
                    "R" => B::R,
                    "X" => B::X,
                    "Y" => B::Y,
                    "START" => B::START,
                    _ => B::from_bits(0),
                }
            });
            self.hit([x, H - 14.0, w, 12.0], HitTarget::Key(held.bits()));
        }
    }

    /// Une rangée d'aides à la hauteur `y` : `left` depuis la gauche, `right` calées à droite ;
    /// en [`MID`] si tout tient sur la ligne, sinon en [`SMALL`]. Rend la place (x, largeur) de
    /// chacune, celles de gauche puis celles de droite.
    fn hints(
        &mut self,
        left: &[(&[&str], &str)],
        right: &[(&[&str], &str)],
        y: f32,
    ) -> Vec<(f32, f32)> {
        const GAP: f32 = 8.0;
        let total: f32 = (left.iter().chain(right))
            .map(|(keys, label)| self.hint_width(keys, label, MID) + GAP)
            .sum();
        let k = if total <= W - 12.0 + GAP { MID } else { SMALL };
        let keep = self.light;
        if self.demo {
            self.light = 0.0;
        }
        let mut x = 6.0;
        let mut places = Vec::new();
        for (keys, label) in left {
            let w = self.hint(keys, label, x, y, k);
            places.push((x, w));
            x += w + GAP;
        }
        let mut x = W - 6.0;
        let first = places.len();
        for (keys, label) in right.iter().rev() {
            let w = self.hint_width(keys, label, k);
            x -= w;
            self.hint(keys, label, x, y, k);
            places.insert(first, (x, w));
            x -= GAP;
        }
        self.light = keep;
        places
    }

    /// Les onglets du haut : les colonnes en texte, l'active éclairée ; la croix les change.
    fn tabs(&mut self, v: &GarageHudValues) {
        let y = 5.0;
        let total: f32 = (v.tabs.iter())
            .map(|t| self.width(self.tr(tab_name(t.kind)), MID) + 9.0)
            .sum();
        let k = if total <= W - 30.0 { MID } else { SMALL };
        let dy = if k == MID { -1.0 } else { 1.0 };
        let mut x = 8.0;
        self.arrow(x, y, -1.0, DIM);
        let key = |key: hadron_sim::Buttons| HitTarget::Key(key.bits());
        self.hit([0.0, 0.0, 16.0, 18.0], key(hadron_sim::Buttons::LEFT));
        x += 9.0;
        for (i, tab) in v.tabs.iter().enumerate() {
            // Chez l'adversaire, la première colonne montre son Robo.
            let name = match (i, v.foe) {
                (0, Some(_)) => "ENEMY",
                _ => tab_name(tab.kind),
            };
            let name = self.tr(name).to_owned();
            let on = i == v.column;
            let w = self.text(&name, x, y + dy, k, if on { INK } else { DIM }, true);
            if on {
                self.glow_line(x - 3.0, y + 10.5, w + 6.0);
            }
            let column = Pick::Column(i as i32);
            self.hit([x - 4.0, 0.0, w + 8.0, 18.0], HitTarget::Pick(column));
            x += w + 9.0;
        }
        self.arrow(x - 2.0, y, 1.0, DIM);
        self.hit([x - 4.0, 0.0, 14.0, 18.0], key(hadron_sim::Buttons::RIGHT));
        self.top_lines();
    }

    /// Une flèche (dir −1 : gauche) de la hauteur d'un texte réduit.
    fn arrow(&mut self, x: f32, y: f32, dir: f32, c: Color) {
        let (h, w) = (6.0, 3.6);
        let x0 = if dir < 0.0 { x + w } else { x };
        self.fill(
            &[
                (x0, y + 1.0),
                (x0 + dir * w, y + 1.0 + h / 2.0),
                (x0, y + 1.0 + h),
            ],
            c,
        );
    }

    /// Le trait d'une plaque vers sa pièce sur le Robo, et le point sur la pièce.
    fn leader(&mut self, from: (f32, f32), to: (f32, f32), on: bool) {
        let c = if on {
            faint(BRIGHT, 0.95)
        } else {
            faint(CYAN, 0.25)
        };
        self.segment(from, to, if on { 0.8 } else { 0.5 }, c);
        let dot = if on { INK } else { faint(CYAN, 0.4) };
        self.fill(&disc(to.0, to.1, if on { 1.8 } else { 1.2 }), dot);
    }

    /// Ce qu'une plaque ouverte montre sous son nom : le nombre de jauges, les lignes de la
    /// description, et sa hauteur totale.
    fn unfolded(&self, slot: usize, card: &PartCard) -> (usize, Vec<String>, f32) {
        let gauges = (gauge_names(self.language, slot).len()).min(card.gauges.len());
        let lines = wrap(&card.description, PLATE_W - 10.0, |s| self.width(s, SMALL));
        let h = PLATE_H
            + gauges as f32 * 7.0
            + if card.charge.is_some() { 7.0 } else { 0.0 }
            + if gauges > 0 { 3.0 } else { 0.0 }
            + lines.len() as f32 * 7.0
            + 2.0;
        (gauges, lines, h)
    }

    /// Une plaque de pièce portée (M6), de hauteur `h` ; `on` : la choisie. Dépliée, elle montre
    /// ses jauges et sa description, qui apparaissent une fois la moitié du chemin faite.
    fn plate(&mut self, slot: usize, card: &PartCard, (x, y, h): (f32, f32, f32), on: bool) {
        let w = PLATE_W;
        self.glass(&cut(x, y, w, h, 4.0), on);
        self.badge(slot, x + 3.0, y + 3.0, 14.0, on);
        let kind = self.tr(KINDS[slot]).to_owned();
        self.text(&kind, x + 20.0, y + 2.0, SMALL, CYAN, false);
        if let Some(style) = card.style {
            self.style_tag(style, x + w - 3.0, y + 1.5);
        }
        let k = self.size(&card.name, w - 23.0);
        let dy = if k == MID { 8.0 } else { 10.0 };
        self.text(&card.name, x + 20.0, y + dy, k, INK, true);
        if on {
            self.brackets(x, y, w, h);
        }
        let open = self.motion.open[slot];
        if open <= 0.5 || h <= PLATE_H {
            return;
        }
        let keep = self.light;
        self.light *= 2.0 * open - 1.0;
        let (gauges, lines, _) = self.unfolded(slot, card);
        let labels = gauge_names(self.language, slot);
        let mut yy = y + 21.0;
        for (label, &value) in labels.iter().zip(&card.gauges).take(gauges) {
            if yy + 7.0 > y + h {
                break;
            }
            let label = label.to_uppercase();
            self.text(&label, x + 5.0, yy, SMALL, CYAN, false);
            self.gauge(x + 48.0, yy + 1.0, value, 3.6);
            yy += 7.0;
        }
        if let Some(charge) = card.charge.filter(|_| yy + 7.0 <= y + h) {
            self.charge_line(charge, x + 5.0, x + 48.0, yy);
            yy += 7.0;
        }
        if gauges > 0 {
            yy += 3.0;
        }
        for line in &lines {
            if yy + 7.0 > y + h {
                break;
            }
            self.text(line, x + 5.0, yy, SMALL, PALE, true);
            yy += 7.0;
        }
        self.light = keep;
    }

    /// Le menu (M6) : les onglets ; dans *Customize*, les plaques des pièces portées (trois à
    /// gauche, deux à droite), reliées au Robo, la choisie ouverte ; ailleurs, les entrées de la
    /// colonne en plaques à gauche ; les touches en bas.
    fn menu(&mut self, v: &GarageHudValues) {
        use hadron_sim::garage::kinds;
        self.fade(true, 24.0, 0.85);
        self.fade(false, 22.0, 0.85);
        self.tabs(v);
        let kind = v.tabs.get(v.column).map_or(kinds::EXIT, |t| t.kind);
        if kind == kinds::CUSTOMIZE {
            let full: [f32; 5] = std::array::from_fn(|slot| {
                (v.parts.get(slot)).map_or(PLATE_H, |card| self.unfolded(slot, card).2)
            });
            let open = self.motion.open;
            let heights = std::array::from_fn(|k| PLATE_H + (full[k] - PLATE_H) * open[k]);
            let places = plate_places(&v.columns, &heights);
            // Les traits d'abord, celui de la pièce choisie par-dessus ; les plaques ensuite.
            let lines = leaders(&places, &v.anchors);
            for pass in [false, true] {
                for (slot, line) in lines.iter().enumerate() {
                    if let Some((from, to)) = line.filter(|_| (v.entry == Some(slot)) == pass) {
                        self.leader(from, to, pass);
                    }
                }
            }
            for (slot, card) in v.parts.iter().enumerate().take(5) {
                let (x, y) = places[slot];
                self.plate(slot, card, (x, y, heights[slot]), v.entry == Some(slot));
                let entry = HitTarget::Pick(Pick::Entry(slot as i32));
                self.hit([x, y, PLATE_W, heights[slot]], entry);
            }
        } else if let Some(tab) = v.tabs.get(v.column) {
            for (i, (name, sub)) in tab.entries.iter().enumerate() {
                let (y, w) = (40.0 + i as f32 * 28.0, 118.0);
                let h = if sub.is_some() { 24.0 } else { 18.0 };
                let on = v.entry == Some(i);
                self.glass(&cut(10.0, y, w, h, 4.0), on);
                let k = self.size(name, w - 12.0);
                let dy = if k == MID { 3.0 } else { 5.0 };
                self.text(name, 18.0, y + dy, k, INK, true);
                if let Some(sub) = sub {
                    self.text(sub, 18.0, y + 14.5, SMALL, CYAN, false);
                }
                if on {
                    self.brackets(10.0, y, w, h);
                }
                self.hit([10.0, y, w, h], HitTarget::Pick(Pick::Entry(i as i32)));
            }
        }
        // Les touches.
        let mut left: Vec<(&[&str], &str)> = vec![(&["B"], "Exit")];
        let mut right: Vec<(&[&str], &str)> = Vec::new();
        if kind == kinds::CUSTOMIZE {
            left.push((&["A"], "Change"));
            if v.random {
                right.push((&["L", "A"], "Random"));
            }
            if v.test_fire {
                right.push((&["R"], "Test Fire"));
            }
        } else if kind != kinds::EXIT {
            left.push((&["A"], "Open"));
        }
        if v.battle {
            left.push((&["START"], "Battle"));
        }
        self.key_bar(&left, &right);
        // Le reste de l'image ne touche pas les boutons que la DS a dessous.
        self.hit([-100.0, 0.0, W + 200.0, H], HitTarget::Block);
    }

    /// Le Robo de l'adversaire : ses cinq pièces en une colonne, du côté libre ; la page d'entrée
    /// (A passe), le menu (A ouvre la fiche), ou la fiche d'une pièce.
    fn foe(&mut self, v: &GarageHudValues) {
        let Some(foe) = v.foe else { return };
        self.fade(true, 24.0, 0.85);
        self.fade(false, 22.0, 0.85);
        if let Some((slot, card)) = foe.sheet.and_then(|s| Some((s, v.parts.get(s)?))) {
            self.crumb("ENEMY", KINDS[slot]);
            let sheet = ListValues {
                slot,
                chosen: Some(card.clone()),
                chosen_is_worn: true,
                worn: card.clone(),
                rows: Vec::new(),
                selected: 0,
                polish: false,
                test_fire: false,
                count: None,
            };
            // Toujours à gauche : la caméra de la fiche cadre la pièce à droite, le panneau de la DS
            // étant de ce côté-là.
            self.card(&sheet, 8.0, 26.0, 128.0);
            self.key_bar(&[(&["B"], "Back")], &[]);
        } else {
            if foe.shown {
                self.crumb("ENEMY", "");
                self.key_bar(&[(&["A"], "Continue")], &[]);
            } else {
                self.tabs(v);
                self.key_bar(&[(&["B"], "Exit"), (&["A"], "Open")], &[]);
            }
            let x = if foe.right { W - PLATE_W - 8.0 } else { 8.0 };
            // Les plaques restent fermées : la fiche d'une pièce s'ouvre à part.
            let on_parts = v.column == 0;
            for (slot, card) in v.parts.iter().enumerate().take(5) {
                let y = PLATE_TOP + slot as f32 * (PLATE_H + PLATE_GAP);
                let on = v.entry == Some(slot) && on_parts && !foe.shown;
                self.plate(slot, card, (x, y, PLATE_H), on);
                if on_parts && !foe.shown {
                    let entry = HitTarget::Pick(Pick::Entry(slot as i32));
                    self.hit([x, y, PLATE_W, PLATE_H], entry);
                }
            }
        }
        self.hit([-100.0, 0.0, W + 200.0, H], HitTarget::Block);
    }

    /// La pastille « WORN » de la pièce portée ; rend sa largeur.
    fn worn_tag(&mut self, x: f32, y: f32) -> f32 {
        let label = self.tr("WORN").to_owned();
        let w = self.width(&label, SMALL) + 5.0;
        let pill = cut(x, y, w, 7.5, 2.0);
        self.fill(&pill, faint(GOLD, 0.18));
        self.stroke(&pill, 0.5, GOLD);
        self.text(&label, x + 2.75, y + 0.75, SMALL, GOLD, false);
        w
    }

    /// Un petit cadenas (une pièce pas encore trouvée).
    fn lock(&mut self, x: f32, y: f32) {
        let c = faint(DIM, 0.9);
        let body = [
            (x, y + 2.0),
            (x + 5.0, y + 2.0),
            (x + 5.0, y + 5.6),
            (x, y + 5.6),
        ];
        self.stroke(&body, 0.6, c);
        self.segment((x + 1.0, y + 2.0), (x + 1.0, y + 0.8), 0.6, c);
        self.segment((x + 4.0, y + 2.0), (x + 4.0, y + 0.8), 0.6, c);
        self.segment((x + 1.0, y + 0.8), (x + 4.0, y + 0.8), 0.6, c);
    }

    /// Une jauge de 10 crans comparée à la pièce portée `was` : les crans gagnés en vert, les
    /// perdus en rouge.
    fn gauge_vs(&mut self, x: f32, y: f32, v: i32, was: i32, seg: f32) {
        for i in 0..10 {
            let c = match (i < v, i < was) {
                (true, true) => BRIGHT,
                (true, false) => GAIN,
                (false, true) => faint(LOSS, 0.8),
                (false, false) => faint(rgb(0x142840), 0.75),
            };
            self.fill(&slant(x + i as f32 * (seg + 1.0), y, seg, 4.0, 1.2), c);
        }
    }

    /// La fiche de la pièce choisie (façon L2, dans son cadre) en (x, y), de largeur w.
    fn card(&mut self, l: &ListValues, x: f32, y: f32, w: f32) {
        let labels = gauge_names(self.language, l.slot);
        let compare = l.chosen.is_some() && !l.chosen_is_worn && l.count.is_none();
        let lines = l.chosen.as_ref().map_or(Vec::new(), |c| {
            wrap(&c.description, w - 12.0, |s| self.width(s, SMALL))
        });
        let gauges = l
            .chosen
            .as_ref()
            .map_or(0, |c| labels.len().min(c.gauges.len()));
        let h = 30.0
            + match &l.chosen {
                Some(c) => {
                    gauges as f32 * 9.0
                        + if c.charge.is_some() { 9.0 } else { 0.0 }
                        + if compare { 9.0 } else { 0.0 }
                        + 4.0
                        + lines.len() as f32 * 8.0
                }
                None => 18.0,
            };
        self.glass(&cut(x, y, w, h, 5.0), false);
        let ix = x + 6.0;
        self.badge(l.slot, ix, y + 6.0, 16.0, true);
        let kind = self
            .tr(KINDS.get(l.slot).copied().unwrap_or("DIORAMA"))
            .to_owned();
        self.text(&kind, ix + 21.0, y + 5.0, SMALL, CYAN, false);
        if let Some(style) = l.chosen.as_ref().and_then(|c| c.style) {
            self.style_tag(style, x + w - 5.0, y + 4.5);
        }
        let name = l
            .chosen
            .as_ref()
            .map_or("???", |c| c.name.as_str())
            .to_owned();
        // Le nom en grand s'il tient avec son étiquette (WORN, ou le nombre possédé).
        let mut room = w - 34.0;
        if l.chosen_is_worn {
            room -= self.width(self.tr("WORN"), SMALL) + 8.0;
        }
        if l.count.is_some() {
            room -= 18.0;
        }
        let k = if self.width(&name, BIG) <= room {
            BIG
        } else {
            self.size(&name, room)
        };
        let nw = self.text(&name, ix + 21.0, y + 11.0 + 6.0 * (BIG - k), k, INK, true);
        let mut tag = ix + 24.0 + nw;
        if let (Some(count), Some(_)) = (l.count, &l.chosen) {
            tag += self.text(&format!("x{count:02}"), tag, y + 12.5, MID, GOLD, true) + 4.0;
        }
        // Sans roue, c'est la fiche d'un adversaire : rien à comparer à la nôtre.
        if l.chosen_is_worn && !l.rows.is_empty() {
            self.worn_tag(tag, y + 14.0);
        }
        let mut yy = y + 31.0;
        let Some(chosen) = &l.chosen else {
            self.lock(ix, yy - 1.0);
            let label = self.tr("Not found yet").to_owned();
            self.text(&label, ix + 8.0, yy, SMALL, DIM, false);
            return;
        };
        if compare {
            self.text("VS", ix, yy, SMALL, CYAN, false);
            let ww = self.text(&l.worn.name, ix + 11.0, yy, SMALL, PALE, true);
            self.worn_tag(ix + 14.0 + ww, yy - 0.5);
            yy += 9.0;
        }
        for (k, label) in labels.iter().enumerate().take(gauges) {
            let label = label.to_uppercase();
            self.text(&label, ix, yy, SMALL, CYAN, false);
            let v = chosen.gauges[k];
            if compare {
                let was = l.worn.gauges.get(k).copied().unwrap_or(v);
                self.gauge_vs(ix + 44.0, yy + 1.0, v, was, 4.4);
                let dv = v - was;
                if dv != 0 {
                    let s = format!("{}{dv}", if dv > 0 { "+" } else { "" });
                    self.text(
                        &s,
                        ix + 101.0,
                        yy,
                        SMALL,
                        if dv > 0 { GAIN } else { LOSS },
                        true,
                    );
                }
            } else {
                self.gauge(ix + 44.0, yy + 1.0, v, 4.4);
            }
            yy += 9.0;
        }
        if let Some(charge) = chosen.charge {
            self.charge_line(charge, ix, ix + 44.0, yy);
            yy += 9.0;
        }
        yy += 3.0;
        for line in &lines {
            self.text(line, ix, yy, SMALL, PALE, true);
            yy += 8.0;
        }
    }

    /// La liste ouverte (LC) : la fiche à gauche ; à droite, la roue (la pièce choisie au milieu,
    /// en grand, les voisines qui rapetissent et s'effacent, les familles au passage) ; les
    /// touches en bas.
    fn list(&mut self, l: &ListValues) {
        // Le fond sombre de la roue, à droite, et celui des touches.
        let a = (1.1 * self.opacity).min(1.0);
        self.across(W - 100.0, 0.0, 100.0, H, |t| {
            faint(NIGHT, a * (0.15 + 0.85 * t) * (t / 0.4).min(1.0))
        });
        self.fade(false, 20.0, 0.85);
        self.card(l, 6.0, 6.0, 128.0);
        // La roue.
        let x = W - 92.0;
        let cy = 86.0;
        let h_of = |r: &Row, d: usize| match r {
            Row::Family(_) => 9.0,
            Row::Part { .. } => 12.0 * wheel_size(d) + 2.0,
        };
        let Some(chosen) = l.rows.get(l.selected) else {
            return;
        };
        let h_sel = h_of(chosen, 0);
        self.across(x - 4.0, cy - 2.0, W - x + 4.0, h_sel, |t| {
            faint(CYAN, 0.4 * (1.0 - t))
        });
        self.fill(
            &[
                (x - 4.0, cy - 2.0),
                (x - 2.8, cy - 2.0),
                (x - 2.8, cy - 2.0 + h_sel),
                (x - 4.0, cy - 2.0 + h_sel),
            ],
            BRIGHT,
        );
        // La roue en chemin vers la ligne choisie (la bande, elle, reste au milieu).
        let cy = cy + (l.selected as f32 - self.motion.wheel) * h_sel;
        self.row(&l.rows[l.selected], x, cy, 0);
        self.row_hit(&l.rows[l.selected], x, cy, h_sel);
        // Plus loin, les lignes sont presque effacées : elles ne se cliquent pas.
        const SEEN: usize = 5;
        // Un cercle (la première pièce suit la dernière) s'il y a assez de lignes pour n'en
        // montrer aucune deux fois.
        let (n, reach) = (l.rows.len(), 8);
        let at = |by: isize| -> Option<&Row> {
            let k = l.selected as isize + by;
            let k = if n > 2 * reach {
                k.rem_euclid(n as isize)
            } else {
                k
            };
            l.rows.get(usize::try_from(k).ok()?)
        };
        let mut down = cy + h_sel;
        for d in 1..=reach {
            let Some(r) = at(d as isize) else {
                break;
            };
            self.row(r, x, down, d);
            if d <= SEEN {
                self.row_hit(r, x, down, h_of(r, d));
            }
            down += h_of(r, d);
        }
        let mut up = cy;
        for d in 1..=reach {
            let Some(r) = at(-(d as isize)) else {
                break;
            };
            up -= h_of(r, d);
            self.row(r, x, up, d);
            if d <= SEEN {
                self.row_hit(r, x, up, h_of(r, d));
            }
        }
        // La famille de la pièce choisie, fixée en haut de la roue (son intertitre peut être loin).
        let family = l.rows[..=l.selected].iter().rev().find_map(|r| match r {
            Row::Family(name) => Some(name.to_uppercase()),
            Row::Part { .. } => None,
        });
        if let Some(family) = family {
            let a = (0.9 * self.opacity).min(1.0) * self.light;
            self.cv.rect(
                x - 4.0,
                0.0,
                W - x + 4.0,
                16.0,
                &Paint::Solid(faint(NIGHT, a)),
            );
            let tw = self.text(&family, x, 5.0, SMALL, CYAN, false);
            self.fill(
                &[
                    (x + tw + 3.0, 8.5),
                    (W - 6.0, 8.5),
                    (W - 6.0, 9.0),
                    (x + tw + 3.0, 9.0),
                ],
                faint(CYAN, 0.45),
            );
        }
        // Où on en est : n-ième pièce sur toutes.
        let parts = l
            .rows
            .iter()
            .filter(|r| matches!(r, Row::Part { .. }))
            .count();
        let index = l.rows[..=l.selected]
            .iter()
            .filter(|r| matches!(r, Row::Part { .. }))
            .count();
        let count = format!("{index}/{parts}");
        let cw = self.width(&count, SMALL);
        self.text(&count, W - 8.0 - cw, H - 26.0, SMALL, PALE, false);
        // Les touches.
        let mut left: Vec<(&[&str], &str)> = vec![(&["A"], "Confirm"), (&["B"], "Back")];
        if l.chosen.is_some() && l.polish {
            left.push((&["L"], "Polish"));
        }
        let fire: &[(&[&str], &str)] = &[(&["R"], "Test Fire")];
        self.key_bar(&left, if l.test_fire { fire } else { &[] });
        self.hit([-100.0, 0.0, W + 200.0, H], HitTarget::Block);
    }

    /// La zone cliquable d'une ligne de la roue : sa pièce (pas l'intertitre d'une famille).
    fn row_hit(&mut self, r: &Row, x: f32, y: f32, h: f32) {
        // Sous la famille fixée en haut, rien ne se touche.
        if let (Row::Part { line, .. }, true) = (r, y >= 14.0) {
            let pick = HitTarget::Pick(Pick::Line(*line));
            self.hit([x - 4.0, y - 2.0, W - x + 4.0, h], pick);
        }
    }

    /// Une ligne de la roue, à `d` lignes de la choisie (plus petite et plus pâle avec `d`).
    fn row(&mut self, r: &Row, x: f32, y: f32, d: usize) {
        let k = wheel_size(d);
        let keep = self.light;
        self.light *= (1.0 - 0.16 * d as f32).max(0.0);
        match r {
            Row::Family(name) => {
                let name = name.to_uppercase();
                let tw = self.text(&name, x, y + 2.0, SMALL, CYAN, false);
                self.fill(
                    &[
                        (x + tw + 3.0, y + 5.0),
                        (x + 84.0, y + 5.0),
                        (x + 84.0, y + 5.5),
                        (x + tw + 3.0, y + 5.5),
                    ],
                    faint(CYAN, 0.45),
                );
            }
            Row::Part {
                name,
                owned: true,
                worn,
                ..
            } => {
                let ink = if d == 0 { INK } else { PALE };
                // Un nom trop long pour la roue passe à la petite taille.
                let tag = if *worn {
                    self.width(self.tr("WORN"), SMALL) + 8.0
                } else {
                    0.0
                };
                let k = k.min(self.size(name, W - x - 4.0 - tag));
                let tw = self.text(name, x + 2.0, y, k, ink, true);
                if *worn {
                    self.worn_tag(x + 4.0 + tw, y + 6.0 * (k - SMALL));
                }
            }
            Row::Part { owned: false, .. } => {
                self.lock(x + 2.0, y + 6.0 * (k - SMALL));
                self.text("???", x + 10.0, y, k, DIM, false);
            }
        }
        self.light = keep;
    }

    /// Le fil d'Ariane du haut : COLONNE › ÉCRAN.
    fn crumb(&mut self, column: &str, screen: &str) {
        self.fade(true, 24.0, 0.85);
        let (column, screen) = (self.tr(column).to_owned(), self.tr(screen).to_owned());
        if screen.is_empty() {
            self.text(&column, 8.0, 4.0, MID, INK, true);
            self.top_lines();
            return;
        }
        let w = self.text(&column, 8.0, 4.0, MID, DIM, true);
        self.arrow(12.0 + w, 5.0, 1.0, rgb(0x7fb8c8));
        self.text(&screen, 19.0 + w, 4.0, MID, INK, true);
        self.top_lines();
    }

    /// Un bouton de verre (x, y, w, h) et son texte centré ; allumé ou non.
    fn button(&mut self, [x, y, w, h]: [f32; 4], label: &str, k: f32, on: bool) {
        self.glass(&cut(x, y, w, h, 4.0), on);
        let label = self.tr(label).to_owned();
        let tw = self.width(&label, k) - k;
        self.text(
            &label,
            x + (w - tw) / 2.0,
            y + (h - 12.0 * k) / 2.0,
            k,
            if on { INK } else { PALE },
            true,
        );
        if on {
            self.brackets(x, y, w, h);
        }
    }

    /// L'écran FREE BATTLE de la borne (maquette F3, choix du développeur) : notre Robo à gauche,
    /// le CPU et ses trois réglages à droite, le côté réglé éclairé ; sous le nôtre, la fiche de la
    /// pièce choisie. Le fond et le titre sont ceux du jeu ([`crate::free_setup_scene`]).
    fn setup(&mut self, s: Option<&SetupValues>) {
        use hadron_sim::free_setup::places;
        let Some(s) = s else {
            return;
        };
        const PANEL_W: f32 = 158.0;
        let panel_x = |side: usize| if side == 1 { 8.0 } else { W - 8.0 - PANEL_W };
        let tap = |(x, y): (i32, i32)| HitTarget::Tap(x, y);
        let full = self.light;
        // Une seule taille pour les dix noms.
        let fits = (s.parts.iter().flatten())
            .all(|(card, _)| self.width(&card.name, MID) <= PANEL_W - 22.0);
        let k = if fits { MID } else { SMALL };
        for side in [1, 0] {
            let (x, here) = (panel_x(side), s.side == side);
            let lit = if side == 1 {
                self.motion.side
            } else {
                1.0 - self.motion.side
            };
            // L'étiquette, à la couleur de son étagère sur la DS.
            let (name, hue) = [("CPU ROBO", rgb(0x6fb4ff)), ("MY ROBO", rgb(0xff7a72))][side];
            let name = self.tr(name).to_owned();
            let tag = cut(x, 22.0, self.width(&name, MID) + 10.0, 12.0, 3.0);
            self.fill(&tag, faint(NIGHT, 0.8));
            self.fill(&tag, faint(hue, lit));
            self.stroke(&tag, 0.5, hue);
            self.text(
                &name,
                x + 5.0,
                23.5,
                MID,
                if here { EDGE } else { hue },
                false,
            );
            self.light = full * (0.55 + 0.45 * lit);
            for (slot, (card, owned)) in s.parts[side].iter().enumerate() {
                let (y, h) = (37.0 + 16.0 * slot as f32, 14.5);
                let on = here && s.cursor == slot;
                self.glass(&cut(x, y, PANEL_W, h, 3.0), on);
                self.badge(slot, x + 2.0, y + 1.5, 11.5, on);
                let ink = if *owned { INK } else { GOLD };
                self.text(&card.name, x + 18.0, y + (h - 12.0 * k) / 2.0, k, ink, true);
                if on {
                    self.brackets(x, y, PANEL_W, h);
                }
                // Comme au stylet : la pièce touchée s'ouvre ; l'autre Robo passe au réglage.
                let place = places::row(usize::from(side == 1), slot as i32);
                let target = if here { place } else { places::SWAP[1] };
                self.hit([x, y, PANEL_W, h], tap(target));
            }
            self.light = full;
        }
        self.setup_settings(s, panel_x(0), PANEL_W);
        if let Some((card, _)) = s.parts[s.side].get(s.cursor) {
            self.setup_sheet(s.cursor, card, panel_x(1), PANEL_W);
        }
        self.fade(false, 22.0, 0.85);
        let mut left: Vec<(&[&str], &str)> = vec![(&["A"], "Change"), (&["B"], "Exit")];
        if s.side == 0 {
            left.push((&["X"], if s.cpu_on { "CPU OFF" } else { "CPU ON" }));
        }
        let other = ["MY ROBO", "CPU ROBO"][s.side];
        let right: [(&[&str], &str); 3] = [
            (&["L", "A"], "Random"),
            (&["R"], other),
            (&["START"], "Battle"),
        ];
        self.key_bar(&left, &right);
        self.hit([-100.0, 0.0, W + 200.0, H], HitTarget::Block);
    }

    /// Les trois réglages du CPU : leur nom, leur valeur, un cran par valeur possible ; couverts
    /// quand il est éteint.
    fn setup_settings(&mut self, s: &SetupValues, x: f32, w: f32) {
        use hadron_sim::free_setup::places;
        let full = self.light;
        let lit = 0.55 + 0.45 * (1.0 - self.motion.side);
        let names = ["POWER", "RANGE", "MOVE"].map(|n| self.tr(n).to_owned());
        let label = names
            .iter()
            .map(|n| self.width(n, SMALL))
            .fold(0.0, f32::max);
        self.light = full * if s.cpu_on { lit } else { 0.3 };
        for (j, (value, rank, count)) in s.settings.iter().enumerate() {
            let (y, h) = (120.0 + 15.0 * j as f32, 13.0);
            let on = s.side == 0 && s.cursor == 5 + j;
            self.glass(&cut(x, y, w, h, 2.5), on);
            self.text(&names[j], x + 5.0, y + 3.5, SMALL, CYAN, false);
            self.text(value, x + 13.0 + label, y + 3.5, SMALL, INK, true);
            for i in 0..*count {
                let right = x + w - 4.0 - 6.0 * (count - i) as f32;
                let c = if i == *rank {
                    GOLD
                } else {
                    faint(rgb(0x142840), 0.9)
                };
                self.fill(&slant(right, y + 4.75, 5.0, 3.5, 1.2), c);
            }
            if on {
                self.brackets(x, y, w, h);
            }
            let (tx, ty) = match (s.side, s.cpu_on) {
                (0, true) => places::row(0, 5 + j as i32),
                (0, false) => continue,
                _ => places::SWAP[1],
            };
            self.hit([x, y, w, h], HitTarget::Tap(tx, ty));
        }
        self.light = full;
        if !s.cpu_on {
            let off = self.tr("CPU OFF").to_owned();
            let at = x + (w - self.width(&off, MID)) / 2.0;
            self.text(&off, at, 137.0, MID, GOLD, true);
        }
    }

    /// La fiche d'une pièce de l'écran FREE BATTLE : ses jauges (et le style, l'attaque chargée
    /// d'un corps), ou la description des jambes, qui n'ont pas de jauge.
    fn setup_sheet(&mut self, slot: usize, card: &PartCard, x: f32, w: f32) {
        let (y, gauge) = (121.0, x + 64.0);
        self.glass(&cut(x, y, w, 46.0, 4.0), false);
        let labels = gauge_names(self.language, slot);
        let mut yy = y + 4.5;
        for (label, &value) in labels.iter().zip(&card.gauges) {
            self.text(&label.to_uppercase(), x + 6.0, yy, SMALL, CYAN, false);
            self.gauge(gauge, yy + 1.0, value, 4.0);
            yy += 7.75;
        }
        if let Some(charge) = card.charge {
            self.charge_line(charge, x + 6.0, gauge, yy);
        }
        if labels.is_empty() {
            let lines = wrap(&card.description, w - 12.0, |s| self.width(s, SMALL));
            for line in lines.iter().take(5) {
                self.text(line, x + 6.0, yy, SMALL, PALE, true);
                yy += 7.75;
            }
        }
    }

    /// L'icône « Touch to Start!! » d'une démo, allumée si `lit`, à la luminosité `light` des
    /// fondus du Garage (pas de ceux du HUD : elle ne change pas d'un écran à l'autre) ; l'image
    /// entière touche l'écran de la DS.
    fn start_icon(&mut self, lit: bool, light: f32) {
        if lit {
            let art = &self.art.to_start;
            let (w, h) = (art.width, art.height);
            let rgba: Vec<u8> = (art.pixels.iter())
                .flat_map(|&[r, g, b, a]| [r, g, b, (f32::from(a) * light) as u8])
                .collect();
            // La DS la colle au milieu de l'écran du bas ; ici ce milieu est le Robo : en bas, à la
            // place des aides.
            let (dw, dh) = (MID * w as f32, MID * h as f32);
            let at = [(W - dw) / 2.0, H - 2.0 - dh, dw, dh];
            self.cv.image(&rgba, w as usize, [0, 0, w, h], at);
        }
        self.hits.clear();
        self.hit([-100.0, 0.0, W + 200.0, H], HitTarget::Tap(128, 96));
    }

    /// Un message du jeu (`msg_system`, 160 à 199) sur une ligne.
    fn msg(d: &DioValues, n: usize) -> String {
        (d.msg.get(n.wrapping_sub(160))).map_or(String::new(), |m| m.replace('\n', " "))
    }

    /// Une zone cliquable (pixels de l'image au large) qui touche `target` sur la DS.
    fn hit(&mut self, rect: [f32; 4], target: HitTarget) {
        self.hits.push(Hit { rect, target });
    }

    /// *View Diorama* et *Pose Robo*.
    fn dio(&mut self, d: &DioValues) {
        let t = &d.targets;
        match d.screen {
            DioScreen::View { idle } => {
                if d.icons {
                    let title = Self::msg(d, 185).to_uppercase();
                    self.crumb("DIORAMA", &title);
                    // Les commandes (la page *Camera* du jeu) s'effacent après 4 s sans touche.
                    let keep = self.light;
                    let s = idle as f32 / TOURS_PER_SECOND;
                    self.light *= if s < 4.0 {
                        1.0
                    } else {
                        (1.0 - (s - 4.0) / 0.8).max(0.0)
                    };
                    if self.light > 0.0 {
                        self.fade(false, 34.0, 0.9);
                        let m = |n| Self::msg(d, n);
                        let first = [
                            (m(196), &["+"][..]),
                            (m(195), &["L", "+"]),
                            (m(194), &["Y", "+"]),
                            (m(193), &["SELECT"]),
                        ];
                        let second = [(m(172), &["A"][..]), (m(197), &["X"]), (m(175), &["B"])];
                        self.hints(&pairs(&first), &[], H - 25.0);
                        let places = self.hints(&pairs(&second), &[], H - 13.0);
                        if let Some(&(x, w)) = places.last() {
                            self.hit([x, H - 14.0, w, 11.0], HitTarget::Tap(t.exit.0, t.exit.1));
                        }
                    }
                    self.light = keep;
                }
            }
            DioScreen::Pose {
                mode,
                diorama,
                height,
                place,
                parts,
            } => {
                let title = Self::msg(d, 165).to_uppercase();
                self.crumb("DIORAMA", &title);
                if d.icons {
                    // Les trois modes (leurs noms : les onglets d'aide du jeu).
                    let names = [167, 168, 190].map(|n| Self::msg(d, n).to_uppercase());
                    let k = (names.iter().map(|n| self.size(n, 40.0))).fold(MID, f32::min);
                    for (i, label) in names.iter().enumerate() {
                        let y = 32.0 + i as f32 * 22.0;
                        self.button([8.0, y, 44.0, 17.0], label, k, i == mode);
                        self.hit(
                            [8.0, y, 44.0, 17.0],
                            HitTarget::Tap(t.modes[i].0, t.modes[i].1),
                        );
                    }
                    // L'interrupteur du diorama.
                    let label = self.tr("DIORAMA").to_owned();
                    let lw = self.width(&label, SMALL);
                    self.text(&label, W - 26.0 - lw, 27.0, SMALL, CYAN, false);
                    let state = ["ON", "OFF", "CLEAR"][usize::from(diorama.min(2))];
                    let state = self.tr(state).to_owned();
                    let on = diorama != 1;
                    let sw = self.width(&state, SMALL) + 6.0;
                    self.glass(&cut(W - 8.0 - sw, 25.0, sw, 8.0, 2.0), on);
                    self.text(
                        &state,
                        W - 5.0 - sw,
                        26.0,
                        SMALL,
                        if on { INK } else { DIM },
                        false,
                    );
                    self.hit(
                        [W - 30.0 - lw, 23.0, 26.0 + lw, 12.0],
                        HitTarget::Tap(t.diorama.0, t.diorama.1),
                    );
                    // La page d'aide : *General* (R), ou celle du mode.
                    if (1..=3).contains(&d.page) {
                        self.general_help(d, mode);
                    } else {
                        match mode {
                            0 => self.pose_help(d),
                            1 => self.turn_help(d),
                            _ => {}
                        }
                    }
                    match mode {
                        1 => self.turn(d, height, place, diorama != 1),
                        2 => self.parts(d, parts),
                        _ => {}
                    }
                }
                self.fade(false, 20.0, 0.85);
                let general = Self::msg(d, 166);
                let back = Self::msg(d, 175);
                let keys: [(&[&str], &str); 2] = [(&["B"], &back), (&["R"], &general)];
                let (x, w) = self.hints(&keys, &[], H - 13.0)[0];
                self.hit([x, H - 14.0, w, 11.0], HitTarget::Tap(t.exit.0, t.exit.1));
            }
        }
        if let Some(q) = &d.question {
            self.question(q, t.choices);
        }
    }

    /// *Polish Robo* : en vue d'ensemble, la silhouette et sa légende à gauche, les chiffons à
    /// droite, le Robo entier entre les deux ; en gros plan, la fenêtre où l'on frotte (le reste
    /// s'assombrit), les flèches vers les taches voisines, le chiffon sous le stylet, et la
    /// silhouette seule, la tache visée éclairée. Le passage de l'un à l'autre est un fondu.
    fn polish(&mut self, p: Option<&PolishValues>) {
        let Some(p) = p else { return };
        // Un message du jeu de cet écran, sur une ligne (ses mots coupés recollés).
        let m = |n: usize| {
            (p.msg.get(n - 9)).map_or(String::new(), |m| m.replace("-\n", "").replace('\n', " "))
        };
        let (keep, zoom) = (self.light, self.motion.zoom);
        if zoom > 0.0 {
            self.light = keep * zoom;
            self.polish_zoom(p);
        }
        self.light = keep;
        self.sparkles(p);
        if p.contest {
            self.crumb(&m(9).to_uppercase(), "");
        } else {
            self.crumb("MAINTENANCE", &m(9).to_uppercase());
        }
        if zoom < 1.0 {
            self.light = keep * (1.0 - zoom);
            self.polish_plates(p, &m);
        }
        self.light = keep;
        self.fade(false, 20.0, 0.85);
        let (polish, change, back) = (m(0xD), m(0xE), m(0xF));
        if p.spot.is_some() {
            let keys: [(&[&str], &str); 3] =
                [(&["S"], &polish), (&["+"], &change), (&["B"], &back)];
            let places = self.hints(&keys, &[], H - 13.0);
            if let Some(&(x, w)) = places.last() {
                // La DS n'a pas de bouton au stylet pour quitter le gros plan : la touche B.
                let b = hadron_sim::Buttons::B.bits();
                self.hit([x, H - 14.0, w, 12.0], HitTarget::Key(b));
            }
        } else {
            // Le retour du jeu dit « vue générale » dans certaines langues : ici, c'est la sortie.
            let tip = m(0xC);
            let keys: [(&[&str], &str); 2] = [(&["A"], &polish), (&["B"], "Back")];
            let places = self.hints(&keys, &[(&["S"], &tip)], H - 13.0);
            let targets = [
                HitTarget::Key(hadron_sim::Buttons::A.bits()),
                HitTarget::Tap(p.exit.0, p.exit.1),
            ];
            for (&(x, w), target) in places.iter().zip(targets) {
                self.hit([x, H - 14.0, w, 12.0], target);
            }
            // Les plaques ne touchent pas les boutons que la DS a dessous.
            self.hit([4.0, 24.0, 74.0, 132.0], HitTarget::Block);
            self.hit([W - 72.0, 24.0, 68.0, 132.0], HitTarget::Block);
        }
        if let Some(result) = &p.result {
            self.contest_result(result, &m(0x10));
        }
        self.toast();
    }

    /// Le gros plan : la fenêtre, les flèches, la petite silhouette (le chiffon : [`cloth`]).
    fn polish_zoom(&mut self, p: &PolishValues) {
        // La fenêtre du jeu, au large ; collée au bord de l'écran du bas, elle va jusqu'au nôtre.
        let [l, t, r, b] = p.window.map(|v| v as f32);
        let (l, t) = (if l <= 0.0 { 0.0 } else { l + SIDE }, t.max(0.0));
        let (r, b) = (
            if r >= 255.0 { W } else { r + SIDE },
            if b >= 191.0 { H } else { b },
        );
        for (x, y, w, h) in [
            (0.0, 0.0, W, t),
            (0.0, b, W, H - b),
            (0.0, t, l, b - t),
            (r, t, W - r, b - t),
        ] {
            let c = faint(NIGHT, 0.6 * self.light);
            self.cv.rect(x, y, w, h, &Paint::Solid(c));
        }
        self.stroke(&[(l, t), (r, t), (r, b), (l, b)], 0.5, faint(CYAN, 0.6));
        self.brackets(l, t, r - l, b - t);
        // Les flèches, là où la DS a les siennes : y toucher suffit.
        for (k, &lit) in p.arrows.iter().enumerate().filter(|(_, lit)| **lit) {
            let (x, y) = hadron_sim::garage::polish::places::ARROWS[k][1];
            let (x, mut y) = ((x >> 12) as f32 + SIDE, (y >> 12) as f32);
            // Le haut et le bas : écartés du fil d'Ariane et des aides.
            if matches!(k, 1 | 6) {
                y = y.clamp(21.0, 169.0);
            }
            let angle = [225.0f32, 270.0, 315.0, 180.0, 0.0, 135.0, 90.0, 45.0][k].to_radians();
            self.edge_arrow(x, y, angle, lit);
        }
        self.glass(&cut(2.0, 48.0, 40.0, 76.0, 4.0), false);
        self.dirt_robo(p, 4.7, 54.0, 0.62);
        self.hit([0.0, 46.0, 43.0, 80.0], HitTarget::Block);
    }

    /// Une flèche du bord du gros plan, tournée vers `angle` (0 : la droite, le bas ensuite).
    fn edge_arrow(&mut self, x: f32, y: f32, angle: f32, on: bool) {
        let round = disc(x, y, 7.5);
        self.glass(&round, on);
        let (sin, cos) = angle.sin_cos();
        let at = |a: f32, b: f32| (x + a * cos - b * sin, y + a * sin + b * cos);
        self.fill(&[at(5.0, 0.0), at(-3.2, 3.0), at(-3.2, -3.0)], INK);
    }

    /// Les éclats d'une tache ou d'un Robo propre : une étoile à quatre branches qui s'ouvre et se
    /// referme en un tiers de seconde.
    fn sparkles(&mut self, p: &PolishValues) {
        const LIFE: f32 = 10.0;
        for &(serial, (x, y)) in &p.sparkles {
            let age = (self.motion.sparkles.iter()).find(|s| s.0 == serial);
            let t = age.map_or(0.0, |s| s.1 as f32) / LIFE;
            if t >= 1.0 {
                continue;
            }
            let r = 2.0 + 9.0 * (t * std::f32::consts::PI).sin();
            let (x, y, n) = (x as f32 + SIDE, y as f32, r * 0.16);
            self.fill(&disc(x, y, r * 0.42), faint(GOLD, 0.35));
            self.fill(&[(x, y - r), (x + n, y), (x, y + r), (x - n, y)], INK);
            self.fill(&[(x - r, y), (x, y - n), (x + r, y), (x, y + n)], INK);
        }
    }

    /// Les plaques de la vue d'ensemble : la silhouette et la légende de ses couleurs à gauche, les
    /// chiffons à droite.
    fn polish_plates(&mut self, p: &PolishValues, m: &dyn Fn(usize) -> String) {
        self.glass(&cut(6.0, 26.0, 70.0, 128.0, 5.0), false);
        self.dirt_robo(p, 14.5, 51.0, 0.95);
        // La légende, comme la barre du jeu : de propre à sale.
        let (x, w) = (14.5, 52.0);
        self.text(&m(0xA), x, 31.0, SMALL, CYAN, false);
        let dirty = m(0xB);
        let dw = self.width(&dirty, SMALL);
        self.text(&dirty, x + w - dw, 31.0, SMALL, CYAN, false);
        for (k, [top, low, edge]) in DIRT_COLORS.into_iter().enumerate() {
            self.shaded(
                &cut(x + k as f32 * 13.25, 39.0, 12.0, 6.0, 1.5),
                top,
                low,
                edge,
            );
        }
        let x = W - 64.0;
        self.glass(&cut(x - 6.0, 26.0, 64.0, 128.0, 5.0), false);
        self.text(&m(0x11), x, 31.0, SMALL, CYAN, false);
        // Les chiffons : le choisi éclairé, ceux qu'on n'a pas éteints.
        let names: [String; 3] = std::array::from_fn(|k| m(0x12 + k));
        let size = (names.iter().map(|n| self.size(n, 30.0))).fold(MID, f32::min);
        for (k, name) in names.iter().enumerate() {
            let (y, on) = (43.0 + k as f32 * 35.0, p.cloth == k);
            let keep = self.light;
            if p.icons[k].is_none() {
                self.light *= 0.4;
            }
            self.glass(&cut(x, y, w, 28.0, 4.0), on);
            self.cloth_icon(x + 4.0, y + 7.0, 14.0, CLOTHS[k]);
            let dy = 7.5 - 6.0 * size;
            // Le *Normal* ne s'use pas : le jeu n'en dit pas le nombre.
            let dy = if k == 0 { dy + 6.5 } else { dy + 1.5 };
            self.text(
                name,
                x + 21.0,
                y + dy,
                size,
                if on { INK } else { PALE },
                true,
            );
            if k > 0 {
                let count = format!("x{:02}", p.counts[k].clamp(0, 99));
                self.text(&count, x + 21.0, y + 16.0, SMALL, GOLD, false);
            }
            self.light = keep;
            if on {
                self.brackets(x, y, w, 28.0);
            }
            if let Some((tx, ty)) = p.icons[k].filter(|_| p.spot.is_none()) {
                self.hit([x, y, w, 28.0], HitTarget::Tap(tx, ty));
            }
        }
    }

    /// Une forme en dégradé de `top` à `low`, son bord `edge`.
    fn shaded(&mut self, poly: &[(f32, f32)], top: Color, low: Color, edge: Color) {
        let (y0, y1) =
            (poly.iter()).fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p.1), b.max(p.1)));
        let stops = [(0.0, faint(top, self.light)), (1.0, faint(low, self.light))];
        self.cv.fill(poly, &Paint::Grad(y0, y1, &stops));
        self.stroke(poly, 0.5, edge);
    }

    /// La silhouette du Robo, chaque partie de la couleur de son rang de saleté ; celle de la
    /// tache visée éclairée.
    fn dirt_robo(&mut self, p: &PolishValues, ox: f32, oy: f32, k: f32) {
        let mut lit = Vec::new();
        for (spots, twin, outline) in DIRT_ROBO {
            for side in 0..if twin { 2 } else { 1 } {
                let poly: Vec<(f32, f32)> = (outline.iter())
                    .map(|&(x, y)| (if side == 1 { 128.0 - x } else { x }, y))
                    .map(|(x, y)| (ox + (x - 36.0) * k, oy + (y - 48.0) * k))
                    .collect();
                let [top, low, edge] = DIRT_COLORS[usize::from(p.tiers[spots[side]].min(3))];
                self.shaded(&poly, top, low, edge);
                if p.spot == Some(spots[side]) {
                    lit.push(poly);
                }
            }
        }
        let pulse = 0.5 + 0.5 * (self.t * 5.0).sin();
        for poly in lit {
            self.stroke(&poly, 1.2, faint(INK, 0.45 + 0.55 * pulse));
        }
    }

    /// Le symbole d'un chiffon (notre dessin) : un carré de tissu bombé et deux plis.
    fn cloth_icon(&mut self, x: f32, y: f32, s: f32, c: Color) {
        let k = s / 12.0;
        let at = |(a, b): (f32, f32)| (x + a * k, y + b * k);
        let body = [
            (1.0, 3.0),
            (3.5, 1.9),
            (6.0, 1.5),
            (8.5, 1.9),
            (11.0, 3.0),
            (10.0, 10.0),
            (8.0, 10.8),
            (6.0, 11.0),
            (4.0, 10.8),
            (2.0, 10.0),
        ];
        self.fill(&body.map(at), c);
        let fold = faint(rgb(0x0a1e32), 0.7);
        for y in [4.8, 7.9] {
            self.segment(at((3.0, y)), at((6.0, y - 0.4)), 0.7 * k, fold);
            self.segment(at((6.0, y - 0.4)), at((9.0, y + 0.3)), 0.7 * k, fold);
        }
    }

    /// Le message du jeu (« All clean! »…), au milieu, qui apparaît et s'efface en fondu.
    fn toast(&mut self) {
        let keep = self.light;
        self.light *= self.motion.toast;
        if self.light > 0.0 {
            let lines: Vec<&str> = self.motion.message.lines().collect();
            let w = lines.iter().map(|l| self.width(l, MID)).fold(0.0, f32::max) + 24.0;
            let h = 12.0 + lines.len() as f32 * 11.0;
            let (x, y) = ((W - w) / 2.0, 84.0 - h / 2.0);
            self.fill(&cut(x, y, w, h, 5.0), faint(NIGHT, 0.75));
            self.glass(&cut(x, y, w, h, 5.0), true);
            for (k, line) in lines.iter().enumerate() {
                let lw = self.width(line, MID);
                let at = (x + (w - lw) / 2.0, y + 5.5 + k as f32 * 11.0);
                self.text(line, at.0, at.1, MID, INK, true);
            }
        }
        self.light = keep;
    }

    /// Les onglets d'une plaque d'aide : *General* et celui du mode, l'actif éclairé.
    fn help_tabs(&mut self, d: &DioValues, x: f32, y: f32, mode: usize, general: bool) {
        let names = [
            Self::msg(d, 166),
            Self::msg(d, [167, 168, 190][mode.min(2)]),
        ];
        let mut pen = x;
        for (k, name) in names.iter().enumerate() {
            let on = (k == 0) == general;
            let name = name.to_uppercase();
            let w = self.text(&name, pen, y, SMALL, if on { INK } else { DIM }, false);
            if on {
                self.glow_line(pen - 2.0, y + 7.0, w + 4.0);
            }
            pen += w + 8.0;
        }
    }

    /// La page *General* (R) : les commandes communes de *Pose Robo*.
    fn general_help(&mut self, d: &DioValues, mode: usize) {
        // En *TURN*, sous les boutons des modes (la jauge occupe la droite) ; sinon à droite.
        let (x, y, w) = if mode == 1 {
            (6.0, 96.0, 124.0)
        } else {
            (W - 132.0, 40.0, 124.0)
        };
        self.glass(&cut(x, y, w, 80.0, 5.0), false);
        self.help_tabs(d, x + 6.0, y + 5.0, mode, true);
        let rows: [(&[&str], usize); 6] = [
            (&["+"], 170),
            (&["L", "+"], 171),
            (&["A"], 172),
            (&["SELECT"], 169),
            (&["S"], 173),
            (&["B"], 175),
        ];
        let size = (rows.iter())
            .map(|(keys, n)| self.hint_size(keys, &Self::msg(d, *n), w - 10.0))
            .fold(MID, f32::min);
        for (k, (keys, n)) in rows.iter().enumerate() {
            let label = Self::msg(d, *n);
            self.hint(keys, &label, x + 6.0, y + 16.0 + k as f32 * 10.5, size);
        }
    }

    /// *POSE* : le mannequin du jeu, chaque partie de la couleur de sa poignée, et la légende.
    fn pose_help(&mut self, d: &DioValues) {
        let (x, y) = (W - 122.0, 40.0);
        self.glass(&cut(x, y, 114.0, 112.0, 5.0), false);
        self.help_tabs(d, x + 6.0, y + 5.0, 0, false);
        let k = 1.25;
        let (ox, oy) = (x + 8.0, y + 15.0);
        for (pts, handle, both) in MANNEQUIN {
            for mirror in [false, true] {
                if mirror && !both {
                    continue;
                }
                let poly: Vec<(f32, f32)> = pts
                    .iter()
                    .map(|&(a, b)| (ox + (if mirror { 40.0 - a } else { a }) * k, oy + b * k))
                    .collect();
                let c = HANDLES.get(handle).copied().unwrap_or(rgb(0x9aa0a6));
                self.fill(&poly, c);
                self.stroke(&poly, 0.5, rgb(0x0a0a0a));
            }
        }
        // Une seule taille pour toute la légende (la plus longue doit tenir).
        let k = (0..HANDLES.len())
            .map(|i| self.size(&Self::msg(d, 176 + i), 39.0))
            .fold(MID, f32::min);
        for (i, &color) in HANDLES.iter().enumerate() {
            let yy = y + 20.0 + i as f32 * 13.0;
            let sq = cut(x + 62.0, yy, 7.0, 7.0, 1.5);
            self.fill(&sq, color);
            self.stroke(&sq, 0.5, rgb(0x0a141e));
            let name = Self::msg(d, 176 + i);
            self.text(&name, x + 73.0, yy + 3.5 - 6.0 * k, k, INK, true);
        }
        let toggle = Self::msg(d, 174);
        let k = self.hint_size(&["X"], &toggle, 102.0);
        self.hint(&["X"], &toggle, x + 6.0, y + 99.0, k);
    }

    /// *TURN* : l'aide des deux pivots, sous les boutons des modes (le Robo reste dégagé).
    fn turn_help(&mut self, d: &DioValues) {
        let (x, y) = (6.0, 102.0);
        self.glass(&cut(x, y, 104.0, 62.0, 5.0), false);
        self.help_tabs(d, x + 6.0, y + 5.0, 1, false);
        let k = [180, 181]
            .map(|n| self.size(&Self::msg(d, n), 73.0))
            .into_iter()
            .fold(MID, f32::min);
        for (i, n) in [180, 181].into_iter().enumerate() {
            let yy = y + 16.0 + i as f32 * 22.0;
            let sq = cut(x + 6.0, yy, 18.0, 18.0, 3.0);
            self.fill(&sq, faint(rgb(0x0a1e32), 0.7));
            self.stroke(&sq, 0.5, faint(CYAN, 0.6));
            self.double_arrow(x + 15.0, yy + 9.0, i == 1);
            let name = Self::msg(d, n);
            self.text(&name, x + 29.0, yy + 9.0 - 6.0 * k, k, INK, true);
        }
    }

    /// *TURN* : la jauge de la hauteur à droite, les trois places du Robo (avec le diorama).
    fn turn(&mut self, d: &DioValues, height: f32, place: usize, slots: bool) {
        let t = d.targets;
        let (tx, ty, th) = (W - 24.0, 44.0, 104.0);
        let label = Self::msg(d, 182).to_uppercase();
        let lw = self.width(&label, SMALL);
        self.text(&label, W - 4.0 - lw, ty - 8.0, SMALL, CYAN, false);
        self.glass(&cut(tx, ty, 14.0, th, 4.0), false);
        // La poignée : y = 48 en haut à 144 en bas, comme la jauge du jeu (même échelle).
        let at = 1.0 - height.clamp(0.0, 1.0);
        let top = ty + 4.0 + (th - 8.0) * at;
        self.fill(
            &[
                (tx + 6.0, ty + 4.0),
                (tx + 8.0, ty + 4.0),
                (tx + 8.0, top),
                (tx + 6.0, top),
            ],
            faint(GAIN, 0.25),
        );
        self.fill(
            &[
                (tx + 6.0, top),
                (tx + 8.0, top),
                (tx + 8.0, ty + th - 4.0),
                (tx + 6.0, ty + th - 4.0),
            ],
            faint(GAIN, 0.6),
        );
        self.glass(&cut(tx - 3.0, top - 8.0, 20.0, 16.0, 4.0), true);
        self.badge_bare(0, tx + 1.0, top - 6.0, 12.0);
        self.hit(
            [tx - 4.0, ty, 22.0, th],
            HitTarget::Drag(t.gauge.0, t.gauge.1),
        );
        if !slots {
            return;
        }
        // Les trois places du Robo.
        let (px, py) = (W - 92.0, H - 44.0);
        let label = Self::msg(d, 183).to_uppercase();
        self.text(&label, px + 2.0, py - 8.0, SMALL, CYAN, false);
        for i in 0..3 {
            let (cx, cy, on) = (px + 12.0 + i as f32 * 26.0, py + 11.0, i == place);
            self.fill(
                &disc(cx, cy, 9.0),
                if on {
                    faint(rgb(0x145a46), 0.8)
                } else {
                    faint(NAVY, 0.65)
                },
            );
            self.stroke(
                &disc(cx, cy, 9.0),
                0.6,
                if on { rgb(0xb8ffd0) } else { faint(CYAN, 0.55) },
            );
            self.fill(
                &disc(cx, cy, 5.5),
                if on { rgb(0x2fd070) } else { rgb(0x1d6a48) },
            );
            self.fill(
                &disc(cx - 1.5, cy - 1.5, 2.0),
                faint(INK, if on { 0.7 } else { 0.3 }),
            );
            self.text(
                &(i + 1).to_string(),
                cx - 1.5,
                cy + 9.5,
                SMALL,
                if on { INK } else { PALE },
                false,
            );
            self.hit(
                [cx - 10.0, cy - 10.0, 20.0, 20.0],
                HitTarget::Tap(t.slots[i].0, t.slots[i].1),
            );
        }
    }

    /// Deux flèches jaunes (le stylet glissé) : de haut en bas, ou de gauche à droite.
    fn double_arrow(&mut self, cx: f32, cy: f32, across: bool) {
        let at = |a: f32, b: f32| {
            if across {
                (cx + b, cy + a)
            } else {
                (cx + a, cy + b)
            }
        };
        let c = rgb(0xffe24a);
        self.fill(
            &[at(-0.8, -4.0), at(0.8, -4.0), at(0.8, 4.0), at(-0.8, 4.0)],
            c,
        );
        self.fill(&[at(0.0, -7.0), at(3.0, -3.5), at(-3.0, -3.5)], c);
        self.fill(&[at(0.0, 7.0), at(3.0, 3.5), at(-3.0, 3.5)], c);
    }

    /// Le symbole d'une pièce sans pastille (blanc).
    fn badge_bare(&mut self, kind: usize, x: f32, y: f32, s: f32) {
        let (polys, _) = part_icon(kind);
        let k = s / 12.0;
        for poly in polys {
            let pts: Vec<(f32, f32)> = poly.iter().map(|&(a, b)| (x + a * k, y + b * k)).collect();
            self.fill(&pts, INK);
        }
    }

    /// *PARTS* : les quatre pièces dont l'animation part ou non (*Activate*), en bas.
    fn parts(&mut self, d: &DioValues, on: [bool; 4]) {
        let t = d.targets;
        let activate = Self::msg(d, 186);
        for (i, name) in ["GUN", "BOMB", "POD", "LEGS"].iter().enumerate() {
            let (bx, by) = (W / 2.0 - 110.0 + i as f32 * 56.0, H - 44.0);
            self.glass(&cut(bx, by, 52.0, 24.0, 4.0), on[i]);
            self.badge(i + 1, bx + 3.0, by + 5.0, 13.0, on[i]);
            let name = self.tr(name).to_owned();
            self.text(&name, bx + 19.0, by + 4.0, SMALL, CYAN, false);
            self.text(
                &activate,
                bx + 19.0,
                by + 12.0,
                SMALL,
                if on[i] { INK } else { DIM },
                true,
            );
            self.hit(
                [bx, by, 52.0, 24.0],
                HitTarget::Tap(t.parts[i].0, t.parts[i].1),
            );
        }
    }

    /// Une question du jeu (« Reset pose? », « Load this garage? ») au milieu : son texte, *No* et
    /// *Yes* (touchés en `choices`), le choix éclairé.
    fn question(&mut self, q: &Question, choices: [(i32, i32); 2]) {
        let (cx, by) = self.notice(&q.text);
        if !q.shown {
            return;
        }
        for (k, (label, (tx, ty))) in ["No", "Yes"].into_iter().zip(choices).enumerate() {
            let bx = cx + if k == 0 { -64.0 } else { 8.0 };
            let label = self.tr(label).to_owned();
            self.button([bx, by, 56.0, 14.0], &label, MID, q.yes == (k == 1));
            self.hit([bx, by, 56.0, 14.0], HitTarget::Tap(tx, ty));
        }
    }

    /// Un texte du jeu dans une boîte au milieu de l'écran assombri ; rend le milieu et le haut de
    /// la place de ses boutons.
    fn notice(&mut self, text: &str) -> (f32, f32) {
        let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
        let widest = lines.iter().map(|l| self.width(l, MID)).fold(0.0, f32::max);
        let (w, h) = ((widest + 20.0).max(176.0), 30.0 + lines.len() as f32 * 11.0);
        let (x, y) = ((W - w) / 2.0, (H - h) / 2.0);
        let dark = faint(NIGHT, 0.55 * self.light);
        self.cv.rect(0.0, 0.0, W, H, &Paint::Solid(dark));
        self.fill(&cut(x, y, w, h, 6.0), faint(NIGHT, 0.9));
        self.glass(&cut(x, y, w, h, 6.0), false);
        for (k, line) in lines.iter().enumerate() {
            let lw = self.width(line, MID);
            let at = (x + (w - lw) / 2.0, y + 6.0 + k as f32 * 11.0);
            self.text(line, at.0, at.1, MID, INK, true);
        }
        (x + w / 2.0, y + h - 19.0)
    }

    /// *Garage Bank* : la liste des tiroirs ou le clavier, et la question ou le message ouverts
    /// par-dessus. L'image est l'écran du haut : hors de nos zones, la souris ne touche rien.
    fn data(&mut self, d: Option<&DataValues>) {
        let Some(d) = d else { return };
        match &d.keyboard {
            Some(k) => self.keyboard(d, k),
            None => self.drawers(d),
        }
        let keep = self.light;
        self.light *= self.motion.ask;
        let notice = d.keyboard.as_ref().and_then(|k| k.notice.as_ref());
        if d.question.is_some() || notice.is_some() {
            // Ce qui est dessous ne se touche plus.
            self.hits.clear();
        }
        if let Some(q) = &d.question {
            self.question(q, d.choices);
        } else if let Some(text) = notice {
            let (cx, by) = self.notice(text);
            let label = self.tr("Continue").to_owned();
            self.button([cx - 34.0, by, 68.0, 14.0], &label, MID, true);
            let (tx, ty) = hadron_sim::rename::CONTINUE_AT;
            self.hit([cx - 34.0, by, 68.0, 14.0], HitTarget::Tap(tx, ty));
        }
        self.light = keep;
        self.hit([-100.0, 0.0, W + 200.0, H], HitTarget::Block);
    }

    /// La liste des tiroirs : à gauche ce que contient le choisi, en plaques fines ; à droite les
    /// huit tiroirs, le choisi éclairé ; son Robo au milieu.
    fn drawers(&mut self, d: &DataValues) {
        let a = (1.1 * self.opacity).min(1.0);
        self.across(W - 100.0, 0.0, 100.0, H, |t| {
            faint(NIGHT, a * (0.15 + 0.85 * t) * (t / 0.4).min(1.0))
        });
        self.crumb("GARAGE BANK", &d.title.to_uppercase());
        for (k, (name, ours)) in d.lines.iter().enumerate() {
            let (y, w) = (26.0 + k as f32 * 24.5, 104.0);
            self.glass(&cut(6.0, y, w, 21.0, 4.0), false);
            self.badge(k, 9.0, y + 3.5, 14.0, false);
            let kind = KINDS.get(k).copied().unwrap_or("DIORAMA");
            let kind = self.tr(kind).to_owned();
            self.text(&kind, 27.0, y + 2.5, SMALL, CYAN, false);
            // Une pièce qu'on n'a pas : en jaune, comme le jeu.
            let ink = if *ours { INK } else { GOLD };
            let k = self.size(name, w - 24.0);
            let dy = if k == MID { 8.5 } else { 10.5 };
            self.text(name, 27.0, y + dy, k, ink, true);
        }
        // Les tiroirs, tous à l'écran.
        let x = W - 92.0;
        let size = (d.drawers.iter().map(|n| self.size(n, 74.0))).fold(MID, f32::min);
        for (k, name) in d.drawers.iter().enumerate() {
            let (y, on) = (29.0 + k as f32 * 17.5, k == d.chosen);
            if on {
                self.across(x - 4.0, y - 2.0, W - x + 4.0, 13.5, |t| {
                    faint(CYAN, 0.45 * (1.0 - t))
                });
                self.cv.rect(
                    x - 4.0,
                    y - 2.0,
                    1.25,
                    13.5,
                    &Paint::Solid(faint(BRIGHT, self.light)),
                );
            }
            let number = (k + 1).to_string();
            self.text(
                &number,
                x,
                y + 2.0,
                SMALL,
                if on { BRIGHT } else { DIM },
                false,
            );
            let dy = if size == MID { 0.0 } else { 2.0 };
            let pick = HitTarget::Pick(Pick::Line(k));
            self.hit([x - 4.0, y - 3.0, W - x + 4.0, 17.5], pick);
            self.text(
                name,
                x + 8.0,
                y + dy,
                size,
                if on { INK } else { PALE },
                true,
            );
        }
        self.fade(false, 20.0, 0.85);
        self.key_bar(&[(&["A"], "Confirm"), (&["B"], "Back")], &[]);
    }

    /// Le clavier du nom : le nom et le tiroir en haut, les onglets, les touches là où la DS a les
    /// siennes (son curseur aussi), *Back* et *Confirm* en bas.
    fn keyboard(&mut self, d: &DataValues, k: &KeyboardValues) {
        use hadron_sim::rename::{BACK_AT, BACKSPACE_AT, CONFIRM_AT, zone};
        // La ligne des onglets, un peu sous celle de la DS : entre le haut du cadre et les touches.
        const TABS_Y: f32 = 49.0;
        let dark = faint(NIGHT, if d.player { 0.3 } else { 0.5 } * self.light);
        self.cv.rect(0.0, 0.0, W, H, &Paint::Solid(dark));
        if d.player {
            self.name_title();
        } else {
            self.crumb("GARAGE BANK", &d.title.to_uppercase());
        }
        // Le nom qu'on tape, son curseur qui clignote, la place qui reste.
        let x = 52.0;
        self.text(&k.label, x, 23.0, SMALL, CYAN, false);
        let nx = x + self.width(&k.label, SMALL) + 6.0;
        let size = if self.width(&k.name, BIG) <= 140.0 {
            BIG
        } else {
            MID
        };
        let nw = self.text(&k.name, nx, 26.5 - 6.0 * size, size, INK, true);
        if self.t.rem_euclid(1.0) < 0.55 {
            let c = Paint::Solid(faint(BRIGHT, self.light));
            self.cv.rect(nx + nw + 1.5, 21.5, 1.0, 10.0, &c);
        }
        let count = format!("{}/{}", k.name.chars().count(), k.max);
        let cw = self.width(&count, SMALL);
        self.text(&count, 292.0 - cw, 23.0, SMALL, DIM, false);
        self.glow_line(x - 4.0, 33.5, 246.0);
        // Le clavier de verre.
        self.glass(&cut(46.0, 37.0, 250.0, 128.0, 5.0), false);
        for (i, name) in ["A", "a", "À"].into_iter().enumerate() {
            let (dx, dy) = (32 + 32 * i as i32, 44);
            let on = i == k.tab;
            let here = on && k.zone == zone::TABS;
            self.key_at(
                (dx as f32 + SIDE, TABS_Y),
                (dx, dy),
                26.0,
                12.0,
                name,
                on,
                here,
            );
        }
        let erase = self.tr("Erase").to_owned();
        let on = k.zone == zone::BACKSPACE;
        // Sur la ligne de nos onglets.
        let (ex, ey) = BACKSPACE_AT;
        self.key_at(
            (ex as f32 + SIDE, TABS_Y),
            (ex, ey),
            52.0,
            12.0,
            &erase,
            on,
            on,
        );
        for (row, keys) in k.keys.iter().enumerate() {
            for (col, &key) in keys.iter().enumerate().filter(|(_, key)| **key != '\0') {
                let on = k.zone == zone::GRID && k.at == (col, row);
                let (dx, dy) = (18 + 20 * col as i32, 72 + 20 * row as i32);
                self.key(dx, dy, 18.0, 17.0, &key.to_string(), on, on);
                if key == ' ' {
                    // L'espace : un petit crochet couché.
                    let (cx, y) = (dx as f32 + SIDE, dy as f32 + 3.0);
                    let c = if on { INK } else { PALE };
                    self.segment((cx - 4.0, y), (cx + 4.0, y), 0.75, c);
                    self.segment((cx - 4.0, y - 2.5), (cx - 4.0, y), 0.75, c);
                    self.segment((cx + 4.0, y - 2.5), (cx + 4.0, y), 0.75, c);
                }
            }
        }
        self.fade(false, 20.0, 0.85);
        for (label, at, z) in [
            ("Back", BACK_AT, zone::BACK),
            ("Confirm", CONFIRM_AT, zone::CONFIRM),
        ] {
            let label = self.tr(label).to_owned();
            let on = k.zone == z;
            self.key(at.0, at.1, 60.0, 14.0, &label, on, on);
        }
        let (left, right): (Hint, Hint) = ((&["B"], "Erase"), (&["L", "R"], "Tabs"));
        self.hints(&[left], &[right], H - 13.0);
    }

    /// Une touche du clavier centrée en `(x, y)` de l'écran du bas, là où la DS a la sienne.
    #[allow(clippy::too_many_arguments)]
    fn key(&mut self, x: i32, y: i32, w: f32, h: f32, label: &str, on: bool, here: bool) {
        self.key_at((x as f32 + SIDE, y as f32), (x, y), w, h, label, on, here);
    }

    /// Une touche de `w` × `h` centrée en `(cx, cy)` de l'image au large, qui touche `target` ;
    /// allumée, avec le curseur dessus ou non.
    #[allow(clippy::too_many_arguments)]
    fn key_at(
        &mut self,
        (cx, cy): (f32, f32),
        target: (i32, i32),
        w: f32,
        h: f32,
        label: &str,
        on: bool,
        here: bool,
    ) {
        let (x, y) = (cx - w / 2.0, cy - h / 2.0);
        self.glass(&cut(x, y, w, h, 3.0), on);
        let k = self.size(label, w - 3.0);
        let lw = self.width(label, k) - k;
        let ink = if on { INK } else { PALE };
        self.text(label, cx - lw / 2.0, cy - 6.0 * k, k, ink, true);
        if here {
            self.brackets(x, y, w, h);
        }
        self.hit([x, y, w, h], HitTarget::Tap(target.0, target.1));
    }
}

/// Une aide : ses touches, ce qu'elles font.
type Hint<'a> = (&'a [&'a str], &'a str);

/// Le chiffon sous le stylet (celui du jeu : son image, la palette de son usure), pour la fenêtre.
fn cloth(p: &PolishValues, art: &HudArt) -> Option<crate::hud_wide::HudSprite> {
    let (frame, wear, (x, y)) = p.brush?;
    let cell = art.cloth(p.cloth, frame, wear)?;
    // La place de la brosse est celle du stylet, décalée selon son image.
    let (dx, dy) = hadron_sim::garage::polish::BRUSH_OFFSETS[frame.min(16)];
    Some(crate::hud_wide::HudSprite {
        key: (p.cloth << 16 | frame << 8) as u32 | u32::from(wear.unwrap_or(0xFF)),
        rgba: cell.picture.pixels.concat(),
        size: (cell.picture.width, cell.picture.height),
        offset: ((dx - cell.origin_x) as f32, (dy - cell.origin_y) as f32),
        at: ((x - dx) as f32, (y - dy) as f32),
    })
}

/// Des aides (texte, touches) dans l'ordre que lit [`Painter::hints`].
fn pairs<'a>(hints: &'a [(String, &'a [&'a str])]) -> Vec<(&'a [&'a str], &'a str)> {
    hints
        .iter()
        .map(|(label, keys)| (*keys, &**label))
        .collect()
}

/// La taille d'une ligne de la roue à `d` lignes de la choisie.
fn wheel_size(d: usize) -> f32 {
    if d <= 2 { MID } else { SMALL }
}

/// Les deux colonnes de plaques du menu (gauche, droite), chacune ses emplacements de haut en bas.
type Columns = [Vec<usize>; 2];

/// Le coin de chaque plaque (x, y) pour des hauteurs données : empilées depuis le haut ; celle
/// des jambes posée en bas (son trait passe sous les autres), tant qu'il y a la place.
fn plate_places(columns: &Columns, heights: &[f32; 5]) -> [(f32, f32); 5] {
    let mut places = [(0.0, 0.0); 5];
    for (side, column) in columns.iter().enumerate() {
        let x = if side == 0 { 8.0 } else { W - PLATE_W - 8.0 };
        let mut y = PLATE_TOP;
        for &slot in column {
            if slot == 4 {
                y = y.max(PLATE_FLOOR - heights[slot]);
            }
            places[slot] = (x, y);
            y += heights[slot] + PLATE_GAP;
        }
    }
    places
}

/// Un point de l'image au large (pixels DS).
type Point = (f32, f32);
/// Le trait de chaque pièce : du bord intérieur de sa plaque au point de la pièce sur le Robo.
type Leaders = [Option<(Point, Point)>; 5];

fn leaders(places: &[Point; 5], anchors: &[Option<Point>; 5]) -> Leaders {
    std::array::from_fn(|slot| {
        let (x, y) = places[slot];
        let from = if x < W / 2.0 { x + PLATE_W } else { x };
        anchors[slot].map(|to| ((from, y + PLATE_H / 2.0), to))
    })
}

/// La plus petite distance entre deux des traits (0 : deux se coupent).
fn clearance(lines: &Leaders) -> f32 {
    let side =
        |(a, b): (Point, Point), p: Point| (b.0 - a.0) * (p.1 - a.1) - (b.1 - a.1) * (p.0 - a.0);
    let far = |(a, b): (Point, Point), p: Point| {
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let t = ((p.0 - a.0) * dx + (p.1 - a.1) * dy) / (dx * dx + dy * dy).max(1e-6);
        let t = t.clamp(0.0, 1.0);
        (p.0 - a.0 - t * dx).hypot(p.1 - a.1 - t * dy)
    };
    let lines: Vec<(Point, Point)> = lines.iter().flatten().copied().collect();
    let mut least = f32::MAX;
    for (k, &one) in lines.iter().enumerate() {
        for &two in &lines[k + 1..] {
            let crossed = side(one, two.0) * side(one, two.1) <= 0.0
                && side(two, one.0) * side(two, one.1) <= 0.0;
            let gap = [(one, two.0), (one, two.1), (two, one.0), (two, one.1)]
                .map(|(line, p)| far(line, p))
                .into_iter()
                .fold(f32::MAX, f32::min);
            least = least.min(if crossed { 0.0 } else { gap });
        }
    }
    least
}

/// La plus petite distance entre les traits pour ces colonnes, toutes les plaques fermées ou
/// l'une d'elles dépliée (hauteurs `full`).
fn worst_clearance(columns: &Columns, anchors: &[Option<Point>; 5], full: &[f32; 5]) -> f32 {
    (0..=5)
        .map(|open| {
            let heights = std::array::from_fn(|k| if k == open { full[k] } else { PLATE_H });
            clearance(&leaders(&plate_places(columns, &heights), anchors))
        })
        .fold(f32::MAX, f32::min)
}

/// Les colonnes où les traits ne se coupent pas, quelle que soit la plaque dépliée. Le Robo nous
/// fait face : son gun et son pod sont à gauche de l'image, sa bombe à droite, et chaque plaque
/// va de leur côté ; l'ordre dans la colonne et le côté des jambes dépendent du corps (sa taille
/// change la place des pièces). Le premier ordre où les traits gardent 3 pixels entre eux ; sinon
/// celui qui en garde le plus.
///
/// Les hauteurs dépliées sont celles d'une description de quatre lignes, la même place pour toutes
/// les langues ; le juge mesure l'écart avec les vraies.
pub fn arrange(anchors: &[Option<Point>; 5]) -> Columns {
    let full = &[88.0, 88.0, 88.0, 88.0, 50.0];
    let mut best = (f32::MIN, Columns::default());
    for choice in 0..8 {
        let mut columns = [vec![1, 3], vec![0, 2]];
        if choice & 1 != 0 {
            columns[0].reverse();
        }
        if choice & 2 != 0 {
            columns[1].reverse();
        }
        columns[usize::from(choice & 4 == 0)].push(4);
        let gap = worst_clearance(&columns, anchors, full);
        if gap >= 3.0 {
            return columns;
        }
        if gap > best.0 {
            best = (gap, columns);
        }
    }
    best.1
}

/// `s` coupé en lignes de largeur `w` au plus (selon `width`).
fn wrap(s: &str, w: f32, width: impl Fn(&str) -> f32) -> Vec<String> {
    let s = join_breaks(s);
    let mut out = Vec::new();
    let mut line = String::new();
    for word in s.split_whitespace() {
        let next = if line.is_empty() {
            word.to_owned()
        } else {
            format!("{line} {word}")
        };
        if width(&next) > w && !line.is_empty() {
            out.push(std::mem::replace(&mut line, word.to_owned()));
        } else {
            line = next;
        }
    }
    if !line.is_empty() {
        out.push(line);
    }
    out
}

/// Où chaque pièce portée se voit sur l'image au large (pixels DS) : le centre des sommets de
/// ses polygones dans la 3D du tour, reconnus à l'étiquette de leur bloc : le genre dans la
/// vitrine d'une liste (`corps`, `gun`…) ; sur le Robo du menu (`nous`), le corps par le nom de
/// sa fiche, `GU_`, `BM_`, `PO_`, `LG_` pour les autres (les noms de leurs modèles).
pub fn anchors(list: &crate::software::DrawList, body: &str) -> [Option<(f32, f32)>; 5] {
    let mut sums = [(0.0f64, 0.0f64, 0u32); 5];
    for block in &list.blocks {
        let Some((who, model)) = block.label.split_once(" : ") else {
            continue;
        };
        // La vitrine d'une liste étiquette chaque pièce par son genre ; le Robo du menu, « nous ».
        let slot = match who {
            "corps" => 0,
            "gun" => 1,
            "bombe" => 2,
            "pod" => 3,
            "jambes" => 4,
            "nous" if model.starts_with("GU_") => 1,
            "nous" if model.starts_with("BM_") => 2,
            "nous" if model.starts_with("PO_") => 3,
            "nous" if model.starts_with("LG_") => 4,
            "nous" if model.to_uppercase().starts_with(&body.to_uppercase()) => 0,
            _ => continue,
        };
        for poly in &list.polygons[block.range.clone()] {
            for v in &poly.polygon.vertices {
                if (0..256).contains(&v.x) && (0..192).contains(&v.y) {
                    let s = &mut sums[slot];
                    (s.0, s.1, s.2) = (s.0 + f64::from(v.x), s.1 + f64::from(v.y), s.2 + 1);
                }
            }
        }
    }
    sums.map(|(x, y, n)| (n > 0).then(|| (x as f32 / n as f32 + SIDE, y as f32 / n as f32)))
}

/// De quel côté poser les plaques de l'adversaire (vrai : à droite), d'après la place moyenne de
/// ses pièces : à droite, sauf s'il s'y tient nettement ; `None` s'il ne se voit pas.
pub fn free_side(anchors: &[Option<Point>; 5]) -> Option<bool> {
    let seen: Vec<f32> = anchors.iter().flatten().map(|p| p.0).collect();
    let mean = seen.iter().sum::<f32>() / seen.len() as f32;
    (!seen.is_empty()).then_some(mean < W / 2.0 + 24.0)
}

/// Pour les juges : la plus petite distance entre deux traits du menu de `v`, et le bas de la
/// plus longue colonne, quelle que soit la plaque dépliée.
#[cfg(test)]
pub(crate) fn menu_fit(
    v: &GarageHudValues,
    art: &HudArt,
    language: crate::enhancements::Language,
) -> (f32, f32) {
    let painter = Painter {
        demo: false,
        cv: &mut Canvas::new(1, false),
        hits: &mut Vec::new(),
        art,
        language,
        t: 0.0,
        opacity: 1.0,
        light: 1.0,
        motion: &Motion::default(),
    };
    let full: [f32; 5] = std::array::from_fn(|k| painter.unfolded(k, &v.parts[k]).2);
    let columns = &v.columns;
    let bottom = (0..5).map(|open| {
        let heights = std::array::from_fn(|k| if k == open { full[k] } else { PLATE_H });
        let places = plate_places(columns, &heights);
        (0..5).map(|k| places[k].1 + heights[k]).fold(0.0, f32::max)
    });
    (
        worst_clearance(columns, &v.anchors, &full),
        bottom.fold(0.0, f32::max),
    )
}

/// Pour les juges : la plus longue ligne de `text` à la taille du jeu, et ses lignes.
#[cfg(test)]
pub(crate) fn text_size(text: &str, art: &HudArt) -> (f32, usize) {
    let painter = Painter {
        demo: false,
        cv: &mut Canvas::new(1, false),
        hits: &mut Vec::new(),
        art,
        language: Default::default(),
        t: 0.0,
        opacity: 1.0,
        light: 1.0,
        motion: &Motion::default(),
    };
    let wide = text.lines().map(|l| painter.width(l, BIG));
    (wide.fold(0.0, f32::max), text.lines().count())
}

/// Pour les juges : les lignes que prend la description d'un objet (écran Items), et celles
/// d'une pièce du genre `slot` dans Battle Data.
#[cfg(test)]
pub(crate) fn text_lines(
    text: &str,
    slot: Option<usize>,
    art: &HudArt,
    language: crate::enhancements::Language,
) -> usize {
    let painter = Painter {
        demo: false,
        cv: &mut Canvas::new(1, false),
        hits: &mut Vec::new(),
        art,
        language,
        t: 0.0,
        opacity: 1.0,
        light: 1.0,
        motion: &Motion::default(),
    };
    let width = match slot {
        Some(slot) => painter.record_columns(slot).2,
        None => items::TEXT_WIDTH,
    };
    wrap(text, width, |s| painter.width(s, SMALL)).len()
}

/// Les mots que le jeu coupe en fin de ligne (« offen- | sive »), recollés. Le trait d'union reste
/// devant une majuscule (« Mittherz- | Turnier ») et dans les mots composés anglais ; aucun autre
/// cas dans les fiches des cinq langues (`msg/parts_info.cbmg`, relevé le 2026-12-15).
fn join_breaks(s: &str) -> String {
    let mut out = String::new();
    for line in s.split_inclusive('\n') {
        let cut = out.strip_suffix("-\n").map(str::to_owned);
        if let Some(head) = cut {
            let word = head.rsplit(char::is_whitespace).next().unwrap_or("");
            let compound = ["air", "Well", "well", "Ray"].contains(&word);
            let keep = compound || line.starts_with(char::is_uppercase);
            out = if keep { head + "-" } else { head };
        }
        out.push_str(line);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Les symboles sont faits de polygones convexes (la feuille ne remplit que ceux-là) : un
    /// polygone concave y serait rempli de travers.
    #[test]
    fn the_part_icons_are_convex() {
        for kind in 0..6 {
            for poly in part_icon(kind).0 {
                let n = poly.len();
                let crosses: Vec<f32> = (0..n)
                    .map(|i| {
                        let (a, b, c) = (poly[i], poly[(i + 1) % n], poly[(i + 2) % n]);
                        (b.0 - a.0) * (c.1 - b.1) - (b.1 - a.1) * (c.0 - b.0)
                    })
                    .filter(|c| c.abs() > 1e-4)
                    .collect();
                let same = crosses.iter().all(|&c| c > 0.0) || crosses.iter().all(|&c| c < 0.0);
                assert!(same, "symbole {kind} : polygone concave {poly:?}");
            }
        }
    }

    /// Les mots coupés par le jeu, recollés ; témoins : les vrais traits d'union restent.
    #[test]
    fn words_cut_by_the_game_are_joined() {
        for (text, joined) in [
            ("Reduces offen-\nsive power", "Reduces offensive power"),
            ("feuert bohrer-\nförmige", "feuert bohrerförmige"),
            ("Can air-\ndash twice", "Can air-dash twice"),
            ("den Mittherz-\nTurnier", "den Mittherz-Turnier"),
            ("drill-shaped\nrounds", "drill-shaped\nrounds"),
        ] {
            assert_eq!(join_breaks(text), joined);
        }
    }

    /// Les textes à nous du HUD du Garage sont tous dans la table des traductions (les noms des
    /// jauges ont la leur, une ligne par genre dans chaque langue).
    #[test]
    fn every_garage_hud_text_is_translated() {
        let ours = [
            "CUSTOMIZE",
            "DIORAMA",
            "MAINTENANCE",
            "GARAGE BANK",
            "EXIT",
            "Exit",
            "Change",
            "Open",
            "Random",
            "Test Fire",
            "Confirm",
            "Back",
            "Polish",
            "BODY",
            "GUN",
            "BOMB",
            "POD",
            "LEGS",
            "WORN",
            "Not found yet",
            "Erase",
            "Tabs",
            "Continue",
            "ENEMY",
            "MY ROBO",
            "CPU ROBO",
            "CPU OFF",
            "CPU ON",
            "POWER",
            "RANGE",
            "MOVE",
            "ARENA",
            "Empty",
            "1 item",
            "{} items",
            "Owned",
            "Cost",
            "Cash",
            "Buy",
            "Battle",
            "Switch",
            "Play",
            "SOULBOOST",
            "Next trophy",
            "All trophies!",
            "Quit",
            "Cleared",
            "Battled",
            "Not tried",
            "CONTROL",
            "CAMERA",
            "Default",
            "Rotate",
            "Zoom",
            "Move",
            "ON",
            "OFF",
            "CLEAR",
            "Yes",
            "No",
            "SELECT A FILE",
            "New game",
            "Damaged",
            "Unreadable",
            "Day {}",
            "Clear!",
            "TIME",
            "PARTS",
            "WINS",
            "MISSIONS",
            "SAVED",
        ];
        for text in ours {
            assert!(crate::menu_text::known(text), "« {text} » sans traduction");
        }
        for row in GAUGES_EUROPE {
            for slot in 0..5 {
                assert_eq!(
                    row[slot].len(),
                    GAUGES[slot].len(),
                    "jauges du genre {slot}"
                );
            }
        }
    }

    /// Les pièces du Robo de référence : les traits gardent leurs distances. Témoin : l'ancien
    /// placement (bombe, pod et corps à gauche, gun et jambes à droite), où ils se coupaient.
    #[test]
    fn the_plates_go_to_the_side_of_their_part() {
        let anchors = [(174, 107), (158, 104), (196, 107), (152, 103), (167, 156)]
            .map(|(x, y)| Some((x as f32, y as f32)));
        let full = [81.0, 88.0, 88.0, 88.0, 50.0];
        let columns = arrange(&anchors);
        assert_eq!(columns, [vec![1, 3], vec![0, 2, 4]]);
        assert!(worst_clearance(&columns, &anchors, &full) >= 3.0);
        let before = [vec![2, 3, 0], vec![1, 4]];
        assert_eq!(worst_clearance(&before, &anchors, &full), 0.0);
    }

    /// Un nom et son icône en ligne : les morceaux, l'icône devant le sien ; un nom sans icône
    /// reste entier.
    #[test]
    fn names_keep_their_inline_icons() {
        let pieces = |s| inline_pieces(s).collect::<Vec<_>>();
        assert_eq!(pieces("Comet"), [(None, "Comet")]);
        assert_eq!(
            pieces("Violent Boar\u{b}00"),
            [(None, "Violent Boar"), (Some(0), "")]
        );
        assert_eq!(
            pieces("Carat\u{b}71 2"),
            [(None, "Carat"), (Some(71), " 2")]
        );
    }

    /// Les plaques de l'adversaire : à droite, sauf s'il s'y tient.
    #[test]
    fn the_foe_plates_leave_its_robo_free() {
        let at = |x: f32| [None, Some((x, 80.0)), Some((x + 10.0, 80.0)), None, None];
        assert_eq!(free_side(&at(100.0)), Some(true));
        assert_eq!(free_side(&at(180.0)), Some(true), "presque au milieu");
        assert_eq!(free_side(&at(228.0)), Some(false));
        assert_eq!(free_side(&[None; 5]), None);
    }

    #[test]
    fn long_descriptions_wrap_within_the_plate() {
        let lines = wrap("one two three four five", 9.0, |s| s.len() as f32);
        assert_eq!(lines, ["one two", "three", "four five"]);
    }
}
