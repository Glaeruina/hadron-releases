//! Les missions (`SubjectBattle` mode 0, demande 5 d'`UpperLoopB`) : 12.5, EXP-073.
//!
//! Description et preuves : `docs/re/systems/missions.md`.
//!
//! Image : un examen de conduite. La voiture est celle de l'auto-école (les pièces imposées),
//! l'examinateur a sa grille (le temps, le combo), et on repart avec un tampon sur le carnet.
//! Ce module lit la ligne de l'examen dans la table du jeu ; le reste (le combat) est celui de
//! l'histoire.

use hadron_rom::Rom;

use crate::AssetError;

use crate::saved::{SUBJECT_COUNT, SUBJECTS, arm9_text, arm9_word};

/// Une ligne de la table des sujets (`0x020BA1B4`, 80 lignes de `0x1C` octets, atlas
/// `SubjectRow`) `[CRA][code lu ; CONFIRMÉ EXP-073 : relevés mis_*]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mission {
    /// Le n° de la ligne dans la table : celui de son octet d'état dans la partie
    /// (bloc + `0x2E88` + n°).
    pub row: usize,
    /// `+0x04` : le genre (0 robo, 1 gun, 2 cus, 3 illegal, 4 time, 5 sdeath, 6 perfect,
    /// 7 combo) ; il choisit le texte de l'objectif (`SubjectGoalTextFormat`).
    pub kind: i32,
    /// `+0x08` : la fiche des règles (`perform/subject/<nom>`).
    pub rules: String,
    /// `+0x0C` : la fiche de l'adversaire (`perform/commander/<nom>`).
    pub commander: String,
    /// `+0x10` : le titre montré.
    pub title: String,
    /// `+0x14`, `+0x18` : l'argent et l'expérience d'une victoire, imposés au combat
    /// (`GameFlowLoop`, code 0x15 : la demande `+0x44`, `+0x48`).
    pub cash: i32,
    pub exp: i32,
}

impl Mission {
    /// Les conditions de la victoire : le combo et le temps de la fiche de règles, l'argent et
    /// l'expérience de la ligne (`ComputeCombatRewards`).
    pub fn conditions(&self, rules: &crate::BattleRules) -> hadron_sim::rewards::Conditions {
        hadron_sim::rewards::Conditions {
            combo_goal: rules.combo_goal,
            time_limit: rules.time_limit as i32,
            imposed: Some((self.cash.max(0) as u32, self.exp.max(0) as u32)),
        }
    }
}

/// Le texte de l'objectif d'une mission, montré par *View Objective?* dans le menu de pause
/// (`SubjectGoalTextFormat`, `0x0202D8F8`) `[CRA][code lu ; CONFIRMÉ EXP-073 : capture de
/// mis_pause]` : un message de `msg_system` choisi par le genre (0 à 3 : `0x10B` ; 4 : `0x113`
/// avec la limite de temps ; 5 : `0x111` ; 6 : `0x10E` ; 7 : `0x108` avec le combo demandé).
pub fn goal_text(
    rom: &Rom,
    mission: &Mission,
    rules: &crate::BattleRules,
) -> Result<String, AssetError> {
    const MESSAGES: &str = "msg/msg_system.cbmg";
    let (message, value) = match mission.kind {
        0..=3 => (0x10B, None),
        4 => (0x113, Some(rules.time_limit as i32)),
        5 => (0x111, None),
        6 => (0x10E, None),
        7 => (0x108, Some(rules.combo_goal)),
        _ => return Ok(String::new()),
    };
    let messages =
        hadron_formats::read_messages(&crate::plain_file(rom, MESSAGES)?).map_err(|source| {
            AssetError::Format {
                path: MESSAGES.to_owned(),
                source,
            }
        })?;
    let text = messages
        .get(message)
        .map(|m| m.text.clone())
        .unwrap_or_default();
    // (`OS_SNPrintf` : le premier `%d` reçoit la valeur.)
    Ok(match value {
        Some(v) => text.replacen("%d", &v.to_string(), 1),
        None => text,
    })
}

/// La mission (`group`, `rank` compté depuis 0) : la `rank`-ième ligne de la table dont le mot
/// `+0` vaut `group` (`SubjectTableFindNth`) ; `None` si elle n'existe pas (`SubjectBattle`
/// range alors 0 dans la variable du résultat et le script continue).
pub fn mission(rom: &Rom, group: i32, rank: i32) -> Option<Mission> {
    let rank = usize::try_from(rank).ok()?;
    let row = (0..SUBJECT_COUNT)
        .filter(|&row| {
            arm9_word(rom, SUBJECTS + 0x1C * row as u32).map(|w| w as i32) == Some(group)
        })
        .nth(rank)?;
    let at = SUBJECTS + 0x1C * row as u32;
    let text = |off: u32| {
        arm9_word(rom, at + off)
            .and_then(|p| arm9_text(rom, p))
            .map(str::to_owned)
    };
    let word = |off: u32| arm9_word(rom, at + off).map(|w| w as i32);
    Some(Mission {
        row,
        kind: word(4)?,
        rules: text(8)?,
        commander: text(0xC)?,
        title: text(0x10)?,
        cash: word(0x14)?,
        exp: word(0x18)?,
    })
}

/// La fiche d'équipement n° 0 de la partie (`SaveLoadoutRecordGet(0)`) : un mot, puis les cinq
/// noms de 8 octets (corps, pistolet, bombe, pod, jambes).
const LOADOUT_RECORD: usize = 0xB28;
/// Les genres des pièces, dans l'ordre de la fiche d'équipement et de la fiche de règles (les
/// cinq premiers) ; le sixième est le diorama.
const GENRES: [u32; 6] = [5, 8, 9, 10, 11, 13];
/// Les pièces par défaut de chaque genre (`FindEquippedPartName` : `0x020BB564`, `0x020BB574`,
/// `0x020BB57C`, `0x020BB584`, `0x020BB58C`, `0x020BB594` ; le corps a un second choix en
/// `0x020BB56C`).
const DEFAULT_PARTS: [u32; 6] = [
    0x020B_B564,
    0x020B_B574,
    0x020B_B57C,
    0x020B_B584,
    0x020B_B58C,
    0x020B_B594,
];
const SECOND_DEFAULT_BODY: u32 = 0x020B_B56C;
/// L'attribut `LEGAL` du catalogue.
const LEGAL: u32 = 4;

/// Le filtre des pièces d'une fiche de règles (`BattleRulesApplyPartLimits`, les masques de
/// `0x020C91DC`) `[CRA][code lu ; CONFIRMÉ EXP-073]` : pour chacun des cinq genres (corps,
/// pistolet, bombe, pod, jambes), chaque ligne de son catalogue est-elle permise ?
///
/// Image : la liste de l'examinateur. Un nom de drapeau (`LEGAL`…) garde les pièces qui ont cet
/// attribut ; un nom de pièce ne garde qu'elle ; rien : tout est permis. `legal_only` : en
/// plus, seules les pièces `LEGAL` restent (faux pour la fiche de combat `scenario`).
pub fn allowed_parts(rom: &Rom, part_names: &[String; 5], legal_only: bool) -> [Vec<bool>; 5] {
    use crate::saved::{catalog_attr, catalog_line, genre_catalog, part_flag_bit};
    std::array::from_fn(|k| {
        let (genre, rule) = (GENRES[k], &part_names[k]);
        let count = genre_catalog(genre).map_or(0, |c| c.1);
        let flag = part_flag_bit(rom, rule).filter(|&b| b != 0);
        let only = flag
            .is_none()
            .then(|| catalog_line(rom, genre, rule))
            .flatten();
        (0..count)
            .map(|line| {
                let attr = catalog_attr(rom, genre, line);
                (!legal_only || attr & LEGAL == LEGAL)
                    && flag.is_none_or(|b| attr & b == b)
                    && only.is_none_or(|o| o == line)
            })
            .collect()
    })
}

/// Les cinq pièces portées de la partie (la fiche d'équipement 0).
pub fn worn_parts(block: &[u8]) -> [String; 5] {
    std::array::from_fn(|k| worn_part(block, k))
}

/// La pièce portée n° `k` (0 à 4, puis 5 le diorama).
fn worn_part(block: &[u8], k: usize) -> String {
    let raw = &block[LOADOUT_RECORD + 4 + 8 * k..LOADOUT_RECORD + 12 + 8 * k];
    let end = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
    String::from_utf8_lossy(&raw[..end]).into_owned()
}

/// Le Robo équipé de la partie réécrit à l'entrée d'un combat à règles (`UpperLoopInitFromRequest` :
/// `BattleRulesApplyPartLimits`, puis `LoadoutReplaceInvalidParts`) `[CRA][code lu ; CONFIRMÉ
/// EXP-073 : photos de la partie de mis_gun et mis_combo]`.
///
/// Image : le contrôle technique avant l'examen. Pour chaque pièce portée, on regarde la
/// feuille de règles : si elle l'interdit (ou si la pièce n'est pas possédée), on la remplace
/// par la pièce par défaut du genre si elle est possédée et permise, sinon par la première
/// pièce possédée et permise du catalogue. Le changement reste dans la partie après le combat.
///
/// `part_names` : les cinq noms de la fiche de règles (un nom de drapeau filtre, un nom de
/// pièce n'autorise qu'elle, vide : rien). `legal_only` : la fiche de combat a son mot `+8`
/// nul (seules les pièces `LEGAL` restent ; faux pour `scenario`). Rend les cinq noms portés
/// après le contrôle.
pub fn replace_forbidden_parts(
    rom: &Rom,
    block: &mut [u8],
    part_names: &[String; 5],
    legal_only: bool,
) -> [String; 5] {
    use crate::saved::{OWNED_TABLES, catalog_line, genre_catalog};
    let permitted = allowed_parts(rom, part_names, legal_only);
    for (k, &genre) in GENRES.iter().enumerate() {
        let Some((table, count)) = genre_catalog(genre) else {
            continue;
        };
        let flags_at = OWNED_TABLES
            .iter()
            .find(|t| t.0 == genre)
            .map_or(0, |t| t.1);
        let allowed = |line: usize| {
            permitted
                .get(k)
                .and_then(|p| p.get(line))
                .copied()
                .unwrap_or(true)
        };
        // Possédée : les deux premiers bits de ses drapeaux de partie.
        let owned = |line: usize| block.get(flags_at + line).is_some_and(|&f| f & 3 == 3);
        let usable = |line: usize| owned(line) && allowed(line);
        let worn = catalog_line(rom, genre, &worn_part(block, k));
        if worn.is_some_and(usable) {
            continue;
        }
        let part_name = |line: usize| {
            crate::saved::arm9_word(rom, table + 20 * line as u32)
                .and_then(|p| arm9_text(rom, p))
                .map(str::to_owned)
        };
        let default = |addr: u32| {
            let name = arm9_text(rom, addr)?;
            catalog_line(rom, genre, name).filter(|&l| usable(l))
        };
        let pick = default(DEFAULT_PARTS[k])
            .or_else(|| (genre == 5).then(|| default(SECOND_DEFAULT_BODY)).flatten())
            .or_else(|| (0..count).find(|&l| usable(l)));
        if let Some(name) = pick.and_then(part_name) {
            let at = LOADOUT_RECORD + 4 + 8 * k;
            block[at..at + 8].fill(0);
            block[at..at + name.len().min(7)]
                .copy_from_slice(&name.as_bytes()[..name.len().min(7)]);
        }
        // Le corps remplacé (ou sans remplaçant) : le premier mot de la fiche remis à 0.
        if genre == 5 {
            block[LOADOUT_RECORD..LOADOUT_RECORD + 4].fill(0);
        }
    }
    worn_parts(block)
}

/// L'octet d'état des sujets dans la partie (bloc + `0x2E88` + n° de ligne, `0x020CE370`).
const SUBJECT_FLAGS: usize = 0x2E88;

/// Le retour d'une mission dans la partie (`GameFlowLoop`, code 0x15) `[CRA][code lu ; CONFIRMÉ
/// EXP-073 : photos de la partie et variables des relevés mis_*]` : `result` est le mot du
/// résultat d'`UpperLoopB` (1 gagnée, 2 perdue puis *No* à *TRY AGAIN?*, 0 sortie par *Quit* de
/// l'écran d'avant-combat). La variable `result_var` du `SubjectBattle` le reçoit, toujours
/// (0 compris) ; l'octet d'état du sujet devient 3 (gagnée) ou 1.
pub fn store_mission_result(block: &mut [u8], mission: &Mission, result_var: usize, result: i32) {
    let at = crate::game_var_at(result_var);
    if let Some(var) = block.get_mut(at..at + 4) {
        var.copy_from_slice(&result.to_le_bytes());
    }
    if let Some(state) = block.get_mut(SUBJECT_FLAGS + mission.row) {
        *state = if result == 1 { 3 } else { 1 };
    }
}
