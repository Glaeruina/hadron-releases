//! Le combat libre de la ville du parc (EXP-070, 11.4) : `boyc` (personnage n° 20,
//! `eve_freebattle01`), et l'écriture des répliques de l'aventure. Sa scène est jouée depuis le
//! vrai script du jour (EXP-071, 12.2 b : [`crate::load_program`]).

/// `boyc` dans le tableau des personnages de la ville du parc.
pub const BOYC: usize = 20;
/// L'adversaire de `boyc` (`BattleStart` : la variable 0x32, posée par le script du jour,
/// `day002`), celui des relevés du combat.
pub const BOYC_COMMANDER: &str = "cmd001";

/// La place de la variable de partie n° `n` dans le bloc de partie (`GameVarGet` : `+0x2F24`).
pub const fn game_var_at(n: usize) -> usize {
    0x2F24 + 4 * n
}

/// Les sons qu'un message peut citer par leur nom (`TextSeNameToIndex`, table `0x020BAD84`, 31
/// cases : le nom, le n° du son commun) `[CRA][lu dans la ROM]`.
const MESSAGE_SOUNDS: [(&str, u8); 31] = [
    ("CLOSET", 41),
    ("FALLBED", 46),
    ("DOOR", 42),
    ("SCHOOLDOOR", 43),
    ("ELEVATOR", 53),
    ("CHIME", 44),
    ("SHOHJI", 45),
    ("MANDOWN", 46),
    ("KNOCK", 47),
    ("RUNAWAY", 48),
    ("DIVE", 49),
    ("SIREN", 50),
    ("PARROTCRY", 51),
    ("FOOT", 52),
    ("AIR_DOOR", 53),
    ("CLAP", 54),
    ("TELEPHON", 55),
    ("ATTKHIGE", 1),
    ("TURNTBL", 58),
    ("SAKIENE", 59),
    ("HELI", 56),
    ("GET", 57),
    ("ATTK_M_L", 2),
    ("SHIP_WIS", 66),
    ("SEAWAVE", 60),
    ("EXPLO", 3),
    ("UP_MONEY", 61),
    ("DOWN_MONEY", 62),
    ("UP_SOUL", 63),
    ("DOWN_SOUL", 64),
    ("EAT", 65),
];

/// `TextExpandMessageCodes` pour les répliques de l'aventure : `1A 05 01 00 00` → `08 "W "`
/// (attendre A), `1A 05 01 00 01` → `08 "P "` (attendre A, puis tourner la page),
/// `1A 05 01 00 02` → le nom du joueur ; `1A n 01 00 03` à `09` suivis d'un nom (`SP_07`) → le
/// nom affiché de cette pièce des genres 5, 8 à 13 (`part`) `[CRA][code lu ; CONFIRMÉ EXP-071]`.
// Les autres balises (icônes, curseur déplacé, centrage) sont sautées : aucune réplique des
// scripts n'en a (juge `script_cover::every_line_of_dialogue_expands`).
pub fn expand_script_message(
    raw: &[u8],
    player: &str,
    part: &dyn Fn(u32, &str) -> Option<String>,
) -> Vec<char> {
    let (mut out, mut k) = (String::new(), 0);
    while k < raw.len() && raw[k] != 0 {
        if raw[k] != 0x1A {
            out.push(char::from(raw[k]));
            k += 1;
            continue;
        }
        let len = raw.get(k + 1).map_or(2, |&l| usize::from(l).max(2));
        match raw.get(k + 2..k + 5) {
            Some([1, 0, 0]) => out.push_str("\u{8}W "),
            Some([1, 0, 1]) => out.push_str("\u{8}P "),
            Some([1, 0, 2]) => out.push_str(player),
            Some(&[1, 0, kind @ 3..=9]) => {
                let genre = [5, 8, 9, 10, 11, 12, 13][usize::from(kind - 3)];
                let name = raw.get(k + 5..k + len).unwrap_or(&[]);
                let end = name.iter().position(|&b| b == 0).unwrap_or(name.len());
                // Sans son icône en ligne (`0B nn`) : une réplique ne la montre pas, et ne lui
                // laisse aucune place `[CRA][CONFIRMÉ EXP-074 : « Go, Majel! », « The AIRS! »,
                // relevés rival_lunax_yes, rival_musoh_airs_yes]`.
                if let Some(shown) = part(genre, &String::from_utf8_lossy(&name[..end])) {
                    let mut chars = shown.chars();
                    while let Some(c) = chars.next() {
                        if c == '\u{b}' {
                            chars.nth(1);
                        } else {
                            out.push(c);
                        }
                    }
                }
            }
            // La vitesse de la frappe (`TextExpandMessageCodes`) : `08 "S"` et le chiffre du
            // paramètre, ou `08 "S!"` (le délai de référence) `[CRA][code lu ; CONFIRMÉ EXP-073]`.
            Some([1, 0, 0xB]) => {
                let digit = raw.get(k + 5).map_or(0, |&d| d);
                out.push_str("\u{8}S");
                out.push(char::from(b'0' + digit));
            }
            Some([1, 0, 0xC]) => out.push_str("\u{8}S!"),
            // `08 "K"` et 0 ou 1 (le drapeau `+0x24` du contexte du texte) : un code qui, en tête
            // de message, est lu seul (la première lettre attend son délai) `[CRA][code lu ;
            // CONFIRMÉ EXP-073 : sonde text_probe.lua, image 1 375]`.
            Some([1, 0, 0xA]) => {
                out.push_str(if raw.get(k + 5).is_some_and(|&d| d != 0) {
                    "\u{8}K1"
                } else {
                    "\u{8}K0"
                });
            }
            // Un son cité par son nom : `08 "E"` et le caractère n° du son + 7 ; un nom inconnu
            // n'écrit rien `[CRA][code lu ; CONFIRMÉ EXP-073 : sonde, images 3 985 et 5 357]`.
            Some([1, 0, 0x12]) => {
                let name = raw.get(k + 5..k + len).unwrap_or(&[]);
                let end = name.iter().position(|&b| b == 0).unwrap_or(name.len());
                if let Some(&(_, n)) = MESSAGE_SOUNDS
                    .iter()
                    .find(|(s, _)| s.as_bytes() == &name[..end])
                {
                    out.push_str("\u{8}E");
                    out.push(char::from(n + 7));
                }
            }
            // Un nombre ou un montant d'argent : la place gardée, écrite par la réplique avec
            // les variables 0x2A à 0x2D (`TextSetNumberArg`) `[CRA][code lu ; CONFIRMÉ EXP-073]`.
            Some([1, 0, 0x11]) => out.push(hadron_sim::adventure::scene::NUMBER_ARG),
            Some([1, 0, 0x16]) => out.push(hadron_sim::adventure::scene::MONEY_ARG),
            // Un sous-message (`TextSetStringArg`, les variables 0x2E à 0x31).
            Some([1, 0, 0x13]) => out.push(hadron_sim::adventure::scene::STRING_ARG),
            // La secousse de la boîte (`08 "L"` et le chiffre du motif, `TextBoxShakeSetPattern`)
            // `[CRA][code lu]`.
            Some([1, 0, 0x14]) => {
                out.push_str("\u{8}L");
                out.push(char::from(b'0' + raw.get(k + 5).map_or(0, |&d| d)));
            }
            _ => {}
        }
        k += len;
    }
    out.chars().collect()
}

/// Le nom des règles du rêve de l'ouverture (`TextSysDream`, `0x020B7DBC`).
pub const DREAM_RULES: &str = "sys_dream";

/// Les règles d'un combat lancé par `BattleStart` (la fiche `perform/subject/<nom>.bin`), telles
/// que `GameFlowLoop` et `MatchSetupFromRequest` les appliquent `[CRA][code lu ; CONFIRMÉ
/// EXP-073]` (le rêve et les cinq combats du jour 1, identiques au jeu).
///
/// Image : la feuille que l'arbitre lit avant le combat. Pour le rêve, elle impose notre Robo,
/// 500 PV de chaque côté et 30 secondes ; pour les combats de l'histoire, elle laisse tout à la
/// fiche de combat (`perform/rule/scenario.bin` : 1 000 PV, pas de limite).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BattleRules {
    /// Le rêve (règles `sys_dream`) : `GameFlowLoop` demande la boucle n° 2 au lieu de 1 :
    /// le combat tout de suite, ni écran d'avant-combat ni scène de fin, la Fusion pure
    /// interdite, la saleté hors de la partie, et le résultat 0 posé dans la variable.
    pub dream: bool,
    /// Les PV de départ (nous, l'adversaire) : `+0x04`, `+0x08` × 1 000 / 256 ; 0 : ceux de la
    /// fiche de combat, 1 000. Les nôtres à 1 si `+0x28` est non nul (la mission *Perfect* : le
    /// drapeau `0x8000` du match, `MatchStart` `0x020E747C`) `[CRA][code lu]`.
    pub start_hp: [i32; 2],
    /// La limite de temps en secondes (`+0x20`) ; −2 : celle de la fiche de combat, aucune.
    pub time_limit: u32,
    /// Notre Robo, si les règles imposent ses cinq pièces par leur nom (`+0x30` à `+0x70`).
    pub loadout: Option<crate::Loadout>,
    /// Les cinq noms de la fiche tels quels (`+0x30` à `+0x70`) : un nom de pièce, un nom de
    /// drapeau (`LEGAL`…) ou rien ; le filtre des pièces (`crate::mission::limit_parts`).
    pub part_names: [String; 5],
    /// Le combo demandé (`+0x24`) et la limite de temps jugée à la fin (`+0x20`) : les
    /// conditions d'une victoire (`hadron_sim::rewards::victory_holds`).
    pub combo_goal: i32,
    /// `+0x2C` : la saleté des pièces équipées est remise si le combat est repris ou abandonné.
    pub restore_dirt: bool,
    /// `+0x18`, `+0x1C` : le gain de jauge de Fusion pure d'une victoire, d'une défaite, en
    /// pourcentage de la jauge ; −2 : celui de la fiche de combat ; −1 : selon le rang.
    pub gauge_rates: [i32; 2],
    /// `+0x0C` : le KO interdit (`MatchSetNoKo` : le drapeau `0x4000000` du match, recopié en
    /// `Bout.no_ko`) : un Robo tombé à 0 PV les retrouve tous. Les règles `sys_free` du combat
    /// libre de la borne et `sys_trial` de l'essai de tir `[CRA][code lu ; CONFIRMÉ EXP-073]`.
    pub no_ko: bool,
    /// `+0x14` : la Fusion pure de notre Robo (−1 : celle de la fiche de combat ; 0 : interdite ;
    /// 1 : permise), lue par [`crate::fusion_prep`] `[CRA][code lu, EXP-074]`.
    pub soulboost_force: i32,
}

impl BattleRules {
    /// Le mode du match (`Match.mode`, [`hadron_sim::training::Training::game_mode`]) : 6 pour
    /// le rêve `[CRA][CONFIRMÉ EXP-073]` ; 0 pour les autres (seul le 6 change quelque chose
    /// aux combats de l'histoire joués : la valeur des leurs n'est pas relevée).
    pub fn game_mode(&self) -> u8 {
        if self.dream { 6 } else { 0 }
    }

    /// Le gain de jauge de Fusion pure d'une victoire, en 256ᵉ de jauge
    /// (`ComputeCombatRewards` : `rank_rate` = (pourcentage × 256 + 99) / 100)
    /// `[CRA][code lu ; CONFIRMÉ EXP-073 : 20 % = 52 dans les missions gagnées]`.
    // −2 (la fiche de combat) et −1 (selon le rang) : `crate::fusion_prep`.
    pub fn gauge_gain(&self) -> i32 {
        match self.gauge_rates[0] {
            rate if rate > 0 => (rate * 256 + 99) / 100,
            _ => 0,
        }
    }
}

/// Les règles `name` (`perform/subject/<name>.bin`).
pub fn load_battle_rules(
    rom: &hadron_rom::Rom,
    name: &str,
) -> Result<BattleRules, crate::AssetError> {
    let sheet: hadron_formats::Subject = crate::tuning::read_sheet(
        rom,
        &format!("perform/subject/{name}.bin"),
        hadron_formats::SUBJECT_SIZE,
    )?;
    // `MatchSetupFromRequest` : PV = valeur × 1 000 >> 8 ; 0 : la fiche de combat (256).
    let hp = |v: i32| if v == 0 { 1000 } else { (v * 1000) >> 8 };
    let names = sheet.part_names();
    // Cinq noms de pièces : le Robo imposé (le rêve, les `sub_combo*`). Un nom de drapeau
    // (`LEGAL`…) est un filtre, pas une pièce : le Robo reste celui de la partie, que la
    // mission a déjà réécrit (`LoadoutReplaceInvalidParts`, missions.md).
    let imposed = names
        .iter()
        .all(|n| !n.is_empty() && crate::saved::part_flag_bit(rom, n).is_none());
    let part_names = names.clone();
    let [body, gun, bomb, pod, legs] = names;
    let loadout = imposed.then_some(crate::Loadout {
        body,
        gun,
        bomb,
        pod,
        legs,
    });
    Ok(BattleRules {
        dream: name == DREAM_RULES,
        start_hp: [
            if sheet.flag_8000 != 0 {
                1
            } else {
                hp(sheet.hp[0])
            },
            hp(sheet.hp[1]),
        ],
        time_limit: u32::try_from(sheet.time_limit).unwrap_or(0),
        loadout,
        part_names,
        combo_goal: sheet.combo_goal,
        restore_dirt: sheet.restore_dirt != 0,
        gauge_rates: sheet.rates,
        no_ko: sheet.no_ko != 0,
        soulboost_force: sheet.soulboost_force,
    })
}
