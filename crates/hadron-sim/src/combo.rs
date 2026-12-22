//! L'objet « combo » d'un Robo (`S + 0x39D0`, Phase 9, EXP-040) : les dégâts récents, le
//! nombre de coups enchaînés et la marque (HIT, DOWN, REBIRTH) que l'étiquette du HUD affiche.
//!
//! Image : un ardoisier qui note les coups reçus. Chaque coup qui retire des PV s'ajoute à
//! l'ardoise et relance un sablier de 90 tours ; quand le sablier est vide, on efface tout. À
//! côté, un panneau (la marque) qu'on retourne sur « HIT », « DOWN » ou « REBIRTH », avec son
//! propre sablier de 90 tours.
//!
//! Code lu dans le désassemblage permanent `[CRA][code lu]` : `0x020FB4E0` (un coup),
//! `0x020FB4CC` (une marque), `0x020FB47C` (le décompte, à la fin de chaque `UpdateRobo`,
//! `0x020F9CBC`), `0x020FB444` (fin : relevé terminé, verdict du combat). Jamais vu dans un
//! relevé : seules les étiquettes sans coup reçu ont été comparées au jeu.

/// Les tours que durent un combo sans nouveau coup, et une marque (`0x5A`).
pub const HOLD: i32 = 90;

/// Les marques de l'étiquette (`combo + 0x18`).
pub const MARK_HIT: i32 = 1;
pub const MARK_DOWN: i32 = 2;
pub const MARK_REBIRTH: i32 = 3;

/// L'objet combo, champ pour champ.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Combo {
    /// `+0x00` : le genre du dernier coup (`boîte + 0x02`).
    pub last_kind: i16,
    /// `+0x02` : coups comptés dans ce combo (un de plus quand le genre change).
    pub hits: i16,
    /// `+0x04` : le plus gros combo du combat (dégâts).
    pub best: i32,
    /// `+0x08` : les dégâts du combo, à partir du 3ᵉ coup compté (0 avant).
    pub shown: i32,
    /// `+0x0C` : somme des compteurs des boîtes reçues (`boîte + 0x10`) ; rôle `[INCONNU]`.
    pub counts: i32,
    /// `+0x10` : les dégâts du combo en cours : la **traînée** de la barre de PV.
    pub damage: i32,
    /// `+0x14` : tours restants avant d'effacer le combo.
    pub timer: i32,
    /// `+0x18` : la marque affichée (0 : aucune).
    pub mark: i32,
    /// `+0x1C` : tours restants avant d'effacer la marque.
    pub mark_timer: i32,
    /// `+0x20` : 30 quand le record vient d'être battu ; décompté ailleurs `[INCONNU]`.
    pub record_flash: i32,
    /// `+0x24` : total des combos d'au moins 3 coups terminés (statistique).
    pub total: i32,
}

impl Combo {
    /// Un coup qui retire `damage` PV (`0x020FB4E0`, appelé juste après la soustraction des
    /// PV, debout `0x020F8460` comme à terre `0x020F8954`, jamais pendant le KO) : genre
    /// `kind` (`boîte + 0x02`), compteur `count` (`boîte + 0x10`).
    pub fn add(&mut self, damage: i32, kind: i16, count: i32) {
        if damage < 1000 {
            self.counts = self.counts.wrapping_add(count);
            self.damage = self.damage.wrapping_add(damage);
        }
        self.timer = HOLD;
        if self.last_kind != kind {
            self.last_kind = kind;
            self.hits = self.hits.wrapping_add(1);
        }
        if self.hits >= 3 {
            self.shown = self.damage;
            if self.damage > self.best {
                self.best = self.damage;
                self.record_flash = 30;
            }
        } else {
            self.shown = 0;
        }
    }

    /// Pose la marque `mark` pour 90 tours (`0x020FB4CC`).
    pub fn mark(&mut self, mark: i32) {
        self.mark = mark;
        self.mark_timer = HOLD;
    }

    /// Le décompte de chaque tour (`0x020FB47C`) : le combo s'efface quand son sablier est
    /// vide (les dégâts montrés `+0x08` restent), la marque de même.
    pub fn tick(&mut self) {
        if self.timer > 0 {
            self.timer -= 1;
        } else {
            self.counts = 0;
            self.damage = 0;
            self.timer = 0;
            self.hits = 0;
            self.last_kind = 0;
        }
        if self.mark_timer > 0 {
            self.mark_timer -= 1;
        } else {
            self.mark_timer = 0;
            self.mark = 0;
        }
    }

    /// La fin d'un combo (`0x020FB444` : relevé terminé, verdict du combat) : un combo d'au
    /// moins 3 coups s'ajoute au total ; tout le reste repart de zéro, la marque s'efface au
    /// décompte suivant.
    pub fn end(&mut self) {
        if self.hits >= 3 {
            self.total = self.total.wrapping_add(self.damage);
        }
        self.mark_timer = 0;
        self.timer = 0;
        self.hits = 0;
        self.last_kind = 0;
        self.damage = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_trail_lasts_ninety_turns_after_the_last_hit() {
        let mut c = Combo::default();
        c.add(26, 1, 1);
        c.tick();
        assert_eq!((c.damage, c.timer), (26, 89));
        for _ in 0..89 {
            c.tick();
        }
        assert_eq!(c.damage, 26, "sablier vide, pas encore effacé");
        c.tick();
        assert_eq!(c.damage, 0);
    }

    #[test]
    fn a_combo_counts_from_the_third_change_of_kind() {
        let mut c = Combo::default();
        c.add(10, 1, 1);
        c.add(10, 1, 2);
        assert_eq!((c.hits, c.shown), (1, 0));
        c.add(10, 2, 3);
        c.add(10, 1, 4);
        assert_eq!((c.hits, c.shown, c.best), (3, 40, 40));
    }

    #[test]
    fn a_mark_fades_after_ninety_turns() {
        let mut c = Combo::default();
        c.mark(MARK_HIT);
        for _ in 0..90 {
            c.tick();
        }
        assert_eq!(c.mark, MARK_HIT);
        c.tick();
        assert_eq!(c.mark, 0);
    }
}
