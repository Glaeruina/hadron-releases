//! Les récompenses d'une victoire : rangs HP, TIME, COMBO, argent et expérience, comme le jeu
//! les calcule à la fin du combat (Phase 9, EXP-041, pas C3c) `[CRA][code lu, pas C3a]`
//! (`0x020253C8`, aidé de `0x0202CB40` à `0x0202CE88`).
//!
//! Image : le jury d'un concours. Trois notes (PV gardés, temps, plus beau combo), chacune
//! de S à D d'après un barème ; une note d'ensemble d'après la combinaison des trois ; puis la
//! prime en argent (une part de la base par note) et l'expérience (selon la note d'ensemble),
//! avec un bonus « PERFECT » quand on n'a perdu aucun PV.
//!
//! Le barème vient de la fiche `perform/common/cmn001.bin` (une ligne par classe de combat) et
//! de la table des combinaisons rangée dans le programme (`data_020B92D0`) : voir
//! `hadron_assets::load_reward_tables`. Toutes les divisions sont entières (troncature).

use hadron_fx::Fx32;

use crate::ending::Results;

/// Le barème d'une classe de combat.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tables {
    /// Seuils des rangs : PV / 10 (au moins), secondes (au plus), combo (au moins).
    pub hp: [i32; 4],
    pub time: [i32; 4],
    pub combo: [i32; 4],
    /// Expérience selon le rang global (0 à 5).
    pub exp: [i32; 6],
    /// Argent de base (centimes), bonus d'argent et d'expérience « PERFECT ».
    pub base: i32,
    pub perfect_cash: i32,
    pub perfect_exp: i32,
    /// Part de la base (%) selon chaque rang (S à D).
    pub hp_cash: [i32; 5],
    pub time_cash: [i32; 5],
    pub combo_cash: [i32; 5],
    /// Facteurs (%) de l'argent et de l'expérience selon l'indice des pièces.
    pub parts_cash: [i32; 5],
    pub parts_exp: [i32; 5],
    /// Les combinaisons : nombre de rangs S, A, B, C, D parmi les trois → rang global.
    pub global: Vec<([i32; 5], i32)>,
    /// Le gain de jauge de Fusion pure selon le rang global, en 256ᵉ (`cmn001 + 0x510`).
    pub gauge: [i32; 6],
}

/// Ce que le jeu retient du combat pour le juger (fiche `info`, `0x020014B4`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fight {
    /// Nos PV restants ramenés sur 1 000 (`info + 0x14`, voir [`hp_on_1000`]).
    pub hp_1000: i32,
    /// La durée du combat en pas de combat (30 par seconde ; `info + 0x1C`).
    pub duration: i32,
    /// Notre plus gros combo (`info + 0x20` : le `Combo::best` de l'adversaire).
    pub best_combo: i32,
    /// L'indice des pièces (`info + 0x34`, sens `[INCONNU]` ; 0 dans nos relevés).
    pub parts: usize,
    /// Des pièces illégales étaient équipées (drapeau rangé par la préparation de la scène et
    /// passé au panneau, `P + 0x20`).
    pub illegal: bool,
}

/// Nos PV ramenés sur 1 000 (`0x020014B4`) : `q = FX_Div(PV, PV max)`, puis
/// `FX_Mul(q, 1 000,0) >> 12` (arrondi du produit, puis partie entière).
pub fn hp_on_1000(hp: i32, max: i32) -> i32 {
    let q = Fx32::from_raw(hp << 12)
        .div(Fx32::from_raw(max << 12))
        .raw();
    let product = (i64::from(q) * 0x3E_8000 + 0x800) >> 12;
    (product >> 12) as i32
}

/// Le rang HP (`0x0202CE88`) : PV / 10, borné à [0 ; 100] ; premier seuil atteint, sinon D.
pub fn hp_rank(t: &Tables, hp_1000: i32) -> u8 {
    let v = (hp_1000 / 10).clamp(0, 100);
    t.hp.iter().position(|&s| v >= s).unwrap_or(4) as u8
}

/// Le rang TIME (`0x0202CE20`) : secondes (pas / 30), bornées à [0 ; 999] ; premier seuil non
/// dépassé, sinon D.
pub fn time_rank(t: &Tables, duration: i32) -> u8 {
    let v = (duration / 30).clamp(0, 999);
    t.time.iter().position(|&s| v <= s).unwrap_or(4) as u8
}

/// Le rang COMBO (`0x0202CDC0`) : combo borné à [0 ; 2 000] ; premier seuil atteint, sinon D
/// (un combo nul vaut D : ce rang n'est pas affiché, mais compte dans l'argent).
pub fn combo_rank(t: &Tables, combo: i32) -> u8 {
    let v = combo.clamp(0, 2000);
    t.combo.iter().position(|&s| v >= s).unwrap_or(4) as u8
}

/// Le rang global (`0x0202CCCC`) : combien des trois rangs valent S, A, B, C, D, cherché dans
/// la table des combinaisons ; 5 si elle ne l'a pas.
pub fn global_rank(t: &Tables, ranks: [u8; 3]) -> usize {
    let mut counts = [0i32; 5];
    for r in ranks {
        counts[usize::from(r.min(4))] += 1;
    }
    t.global
        .iter()
        .find(|(c, _)| *c == counts)
        .map_or(5, |&(_, g)| g.clamp(0, 5) as usize)
}

/// Ce qu'une feuille de règles et la demande du combat ajoutent au jugement
/// (`ComputeCombatRewards`, `0x020253C8`) : les conditions d'une mission (12.5, EXP-073).
///
/// Image : la grille de l'examinateur. Le KO ne suffit pas : il faut aussi le combo demandé,
/// dans le temps ; et la prime est celle du barème de l'examen, pas celle du style.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Conditions {
    /// `fiche + 0x24` : le combo demandé (0 ou moins : aucun).
    pub combo_goal: i32,
    /// `fiche + 0x20` : la limite de temps en secondes (0 ou moins : aucune).
    pub time_limit: i32,
    /// L'argent et l'expérience imposés par la demande (`+0x44`, `+0x48` : la ligne de la
    /// mission dans la table des sujets) ; `None` (−1 dans la demande) : ceux des rangs.
    pub imposed: Option<(u32, u32)>,
}

/// Un KO de l'adversaire reste-t-il une victoire ? Non si notre plus gros combo est sous le
/// combo demandé, ou si le temps écoulé (en secondes entières) atteint la limite : l'issue 2
/// devient 3 `[CRA][code lu ; CONFIRMÉ EXP-073 : mis_combo_failed]`.
pub fn victory_holds(c: &Conditions, fight: &Fight) -> bool {
    let combo = c.combo_goal <= 0 || fight.best_combo >= c.combo_goal;
    let time = c.time_limit <= 0 || c.time_limit - fight.duration / 30 >= 1;
    combo && time
}

/// Les récompenses d'une victoire sous conditions : celles de [`victory`], l'argent et
/// l'expérience remplacés par ceux de la demande s'ils sont imposés (sans la prime du
/// « PERFECT », qui reste affiché) `[CRA][code lu ; CONFIRMÉ EXP-073 : mis_time, + 1 000 et
/// + 10 avec PERFECT]`.
pub fn victory_under(t: &Tables, fight: &Fight, c: &Conditions) -> Results {
    let mut r = victory(t, fight);
    if let Some((cash, exp)) = c.imposed {
        r.cash = cash;
        r.exp = if fight.illegal { 0 } else { exp };
    }
    r
}

/// Le gain de jauge de Fusion pure d'un combat (`ComputeCombatRewards`, en 256ᵉ de jauge) :
/// `rate`, le pourcentage retenu (celui des règles, sinon celui de la fiche de combat) ; −1 :
/// selon le rang global (`CommonRewardByRank`, déjà en 256ᵉ) ; sinon `(rate × 256 + 99) / 100`
/// `[CRA][code lu ; CONFIRMÉ EXP-073 : 20 % = 52 ; EXP-074 : hadron18, + 64 au rang 2]`.
pub fn gauge_gain(t: &Tables, rate: i32, fight: &Fight) -> i32 {
    if rate == -1 {
        let ranks = [
            hp_rank(t, fight.hp_1000),
            time_rank(t, fight.duration),
            combo_rank(t, fight.best_combo),
        ];
        t.gauge[global_rank(t, ranks).min(5)]
    } else {
        (rate * 256 + 99) / 100
    }
}

/// Les récompenses d'une victoire (`0x020253C8`) : rangs, mention « PERFECT » (exactement
/// 1 000 PV sur 1 000), argent (`0x0202CBD0`) et expérience (`0x0202CB40`).
pub fn victory(t: &Tables, fight: &Fight) -> Results {
    let (rh, rt, rc) = (
        hp_rank(t, fight.hp_1000),
        time_rank(t, fight.duration),
        combo_rank(t, fight.best_combo),
    );
    let perfect = fight.hp_1000 == 1000;
    let part = |table: &[i32; 5], rank: u8| t.base * table[usize::from(rank)] / 100;
    let parts = fight.parts.min(4);
    let cash = (part(&t.hp_cash, rh) + part(&t.time_cash, rt) + part(&t.combo_cash, rc))
        * t.parts_cash[parts]
        / 100
        + if perfect { t.perfect_cash } else { 0 };
    let global = global_rank(t, [rh, rt, rc]);
    let exp = t.exp[global] * t.parts_exp[parts] / 100 + if perfect { t.perfect_exp } else { 0 };
    Results {
        hp_rank: rh,
        time_rank: rt,
        combo: fight.best_combo.clamp(0, 9999) as u16,
        perfect,
        illegal: fight.illegal,
        cash: cash.max(0) as u32,
        // Pièces illégales : le panneau remet l'expérience à 0 à sa création.
        exp: if fight.illegal { 0 } else { exp.max(0) as u32 },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Les conditions d'une mission : `sub_combo001` demande 180 (183 passe, 30 non), une
    /// limite de 60 s est manquée à 1 800 pas ; l'argent et l'expérience imposés remplacent
    /// ceux des rangs.
    #[test]
    fn a_mission_needs_its_combo_and_its_time() {
        let fight = |best_combo, duration| Fight {
            hp_1000: 1000,
            duration,
            best_combo,
            parts: 0,
            illegal: false,
        };
        let combo = Conditions {
            combo_goal: 180,
            time_limit: 120,
            imposed: Some((1500, 15)),
        };
        assert!(victory_holds(&combo, &fight(183, 1100)));
        assert!(!victory_holds(&combo, &fight(30, 300)));
        let timed = Conditions {
            time_limit: 60,
            ..Conditions::default()
        };
        assert!(victory_holds(&timed, &fight(0, 1799)));
        assert!(!victory_holds(&timed, &fight(0, 1800)));
        assert!(victory_holds(&Conditions::default(), &fight(0, 100_000)));
        let r = victory_under(&class_1(), &fight(183, 1100), &combo);
        assert_eq!((r.cash, r.exp, r.perfect), (1500, 15, true));
    }

    /// Le barème de la classe 1 (relu dans `cmn001.bin` et le programme), réduit aux
    /// combinaisons employées ici.
    fn class_1() -> Tables {
        Tables {
            hp: [90, 70, 50, 30],
            time: [50, 60, 70, 80],
            combo: [300, 250, 200, 150],
            exp: [14, 11, 11, 8, 5, 3],
            base: 300,
            perfect_cash: 200,
            perfect_exp: 10,
            hp_cash: [105, 91, 77, 63, 49],
            time_cash: [45, 39, 33, 27, 21],
            combo_cash: [30, 25, 20, 10, 0],
            parts_cash: [100, 100, 100, 84, 80],
            parts_exp: [100, 100, 100, 80, 75],
            global: vec![
                ([3, 0, 0, 0, 0], 0),
                ([2, 1, 0, 0, 0], 1),
                ([2, 0, 0, 0, 1], 2),
            ],
            gauge: [128, 90, 64, 51, 38, 26],
        }
    }

    /// Relevés 2 et 8 : victoire parfaite `$6.50` / 21, victoire à 999 PV `$4.50` / 11.
    #[test]
    fn the_probed_victories() {
        let t = class_1();
        let fight = |hp_1000| Fight {
            hp_1000,
            duration: 30 * 20,
            best_combo: 0,
            parts: 0,
            illegal: false,
        };
        let perfect = victory(&t, &fight(1000));
        assert_eq!(
            (
                perfect.hp_rank,
                perfect.time_rank,
                perfect.perfect,
                perfect.cash,
                perfect.exp
            ),
            (0, 0, true, 650, 21)
        );
        let touched = victory(&t, &fight(999));
        assert_eq!(
            (touched.perfect, touched.cash, touched.exp),
            (false, 450, 11)
        );
    }

    #[test]
    fn ranks_follow_the_thresholds() {
        let t = class_1();
        assert_eq!(
            [hp_rank(&t, 900), hp_rank(&t, 899), hp_rank(&t, 290)],
            [0, 1, 4]
        );
        assert_eq!(
            [time_rank(&t, 30 * 50 + 29), time_rank(&t, 30 * 51)],
            [0, 1]
        );
        assert_eq!(
            [combo_rank(&t, 0), combo_rank(&t, 150), combo_rank(&t, 300)],
            [4, 3, 0]
        );
        assert_eq!(global_rank(&t, [0, 0, 4]), 2);
        assert_eq!(
            global_rank(&t, [3, 3, 3]),
            5,
            "combinaison absente de la table réduite"
        );
    }

    #[test]
    fn hp_is_brought_to_a_thousand() {
        assert_eq!(hp_on_1000(1000, 1000), 1000);
        assert_eq!(hp_on_1000(999, 1000), 999);
        // 0,65 en virgule fixe vaut 2 662 (arrondi), et 2 662 × 1 000 / 4 096 = 649,9 : le jeu
        // compte bien 649 (relevé 9, scène « lente »).
        assert_eq!(hp_on_1000(650, 1000), 649);
        assert_eq!(hp_on_1000(1, 3), 333);
    }
}
