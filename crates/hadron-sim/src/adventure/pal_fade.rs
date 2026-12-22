//! Les fondus de palette du directeur (`D + 0x894`, six niveaux de 0x20 octets ; EXP-073).
//!
//! Image : six variateurs de lumière, un par famille de couleurs (la carte, la mer, le
//! portrait, le texte, le panneau, les chibis). La commande `PalFade` du script en tourne
//! plusieurs à la fois (un « groupe ») vers une teinte : le noir, le blanc, le sépia, le gris
//! ou le négatif. Un niveau vaut 0 quand les couleurs sont intactes, 0x1F quand la teinte est
//! complète. Ici, seulement les niveaux ; les couleurs se mélangent dans le client.
//!
//! `[CRA][code lu : AdvScriptCmdPalFade, AdvPalFadeGroupStart, PalFadeLevelStart,
//! PalFadeLevelStep, AdvPalFadesStep, AdvDirectorMapLoadStates, AdvDirectorInit]`.

/// La table des groupes (`0x02156DE4`, 4 lignes de 6 mots) : les niveaux que tourne chaque
/// groupe. 0 : la carte et la mer ; 1 : le niveau n° 2 (palette `D + 0x48E0`) ; 2 : la carte, la
/// mer et les chibis ; 3 : tout. Les scripts n'emploient que les groupes 0 et 2.
const GROUPS: [[bool; 6]; 4] = [
    [true, true, false, false, false, false],
    [false, false, true, false, false, false],
    [true, true, false, false, false, true],
    [true, true, true, true, true, true],
];

/// Les niveaux par ce qu'ils teignent (`AdvPalFadesInit`).
pub const MAP: usize = 0;
pub const SEA: usize = 1;
pub const CHIBIS: usize = 5;

/// Le mode « garder le mélange d'avant » de `PalFadeLevelStart`.
pub const KEEP: u8 = 6;

/// Un niveau de fondu (`PalFadeLevel`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PalFadeLevel {
    /// En cours (`+0`), fini à ce tour (`+4`, baissé au tour suivant), aller-retour (`+8`).
    pub active: bool,
    pub done: bool,
    pub ping_pong: bool,
    /// Le niveau (`+0xC`, 20.12), son départ et son arrivée (`+0x10`, `+0x14`, 0 à 0x1F).
    pub level: i32,
    pub start: i32,
    pub target: i32,
    /// Le mélange de `PaletteBlend` (`+0x18`) : 0 noir, 1 blanc, 2 sépia, 3 gris, 4 négatif.
    pub blend_mode: u8,
    /// Le pas par tour (`+0x1C`, 20.12).
    pub step: i32,
}

/// Une borne de `PalFadeLevelStart` : 0 à 0x1F, −1 gardé.
fn bound(v: i32) -> i32 {
    if v >= 0x20 {
        0x1F
    } else if v < -1 {
        0
    } else {
        v
    }
}

impl PalFadeLevel {
    /// `PalFadeLevelStart` : de `start` (−1 : d'où il est) à `target` en `duration` tours ;
    /// rien si les deux sont égaux.
    pub fn start(&mut self, mode: u8, start: i32, target: i32, duration: i32, ping_pong: bool) {
        if start == target {
            return;
        }
        self.active = true;
        self.done = false;
        let (start, target) = (bound(start), bound(target));
        if mode != KEEP {
            self.blend_mode = mode;
        }
        // −1 : le niveau courant, arrondi à l'entier.
        self.start = if start == -1 { self.level >> 12 } else { start };
        self.level = self.start << 12;
        self.target = target;
        // `Div32Signed` arrondit vers zéro, comme `/`.
        self.step = (self.target - self.start) * 0x1000 / if duration == 0 { 1 } else { duration };
        // Un pas nul (départ et arrivée égaux) : un pas énorme, fini au premier tour.
        if self.step == 0 {
            self.step = 0xFF_FFFF;
        }
        self.ping_pong = ping_pong;
    }

    /// `PalFadeLevelStep` : un pas ; sorti des bornes, il s'y pose et s'arrête (ou repart en
    /// sens inverse).
    pub fn step(&mut self) {
        self.done = false;
        if !self.active {
            return;
        }
        self.level = self.level.wrapping_add(self.step);
        let at = self.level >> 12;
        let (low, high) = (self.start.min(self.target), self.start.max(self.target));
        // Le bord franchi : celui du départ ou celui de l'arrivée.
        let edge = if at < low {
            low
        } else if at > high {
            high
        } else {
            return;
        };
        if self.ping_pong {
            self.step = -self.step;
        } else {
            self.active = false;
            self.done = true;
        }
        self.level = edge << 12;
    }

    /// Sa tâche de palette s'applique à ce tour (`PalFadeJobApply`) : en cours ou juste fini.
    pub fn applies(&self) -> bool {
        self.active || self.done
    }

    /// La force du mélange pour `PaletteBlend` : 0x1F (couleurs intactes) à 0 (teinte pleine).
    pub fn strength(&self) -> i32 {
        0x1F - (self.level >> 12)
    }
}

/// Les six niveaux et le dernier fondu commandé.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PalFades {
    pub levels: [PalFadeLevel; 6],
    /// Le dernier fondu du script (`0x020D08F0` : groupe, mode, arrivée, durée ; le départ y
    /// vaut toujours −1 et l'aller-retour 0), rejoué au retour d'un écran.
    pub last: Option<(u8, u8, i32, i32)>,
}

impl PalFades {
    /// `AdvPalFadeGroupStart` : le même fondu sur chaque niveau du groupe.
    // (Un groupe au-delà de 3 lirait après la table. Sans effet : les scripts n'emploient que
    // les groupes 0 et 2, test `content::every_script_command_form_is_one_we_play`.)
    fn group_start(&mut self, group: u8, mode: u8, start: i32, target: i32, duration: i32) {
        let Some(picks) = GROUPS.get(usize::from(group)) else {
            return;
        };
        for (level, _) in self.levels.iter_mut().zip(picks).filter(|(_, p)| **p) {
            level.start(mode, start, target, duration, false);
        }
    }

    /// `AdvScriptCmdPalFade` : le groupe vers `target` en `duration` tours, depuis où il est ;
    /// vrai si le script passe à la commande suivante. Avec `wait`, la commande reste jusqu'à
    /// ce que le niveau témoin (le n° 2 pour le groupe 1, sinon la carte) soit arrivé.
    pub fn command(&mut self, group: u8, mode: u8, target: i32, duration: i32, wait: bool) -> bool {
        let witness = self.levels[if group == 1 { 2 } else { MAP }];
        if witness.active {
            return false;
        }
        if target == witness.level >> 12 && wait {
            return true;
        }
        self.last = Some((group, mode, target, duration));
        self.group_start(group, mode, -1, target, duration);
        !wait
    }

    /// `AdvPalFadesStep` : un pas de chaque niveau ; pendant un assombrissement de la carte
    /// (`darkening`, `D + 0x390`), toutes les tâches s'appliquent (drapeau « fini » levé).
    pub fn step(&mut self, darkening: bool) {
        for level in &mut self.levels {
            level.step();
            level.done |= darkening;
        }
    }

    /// Le retour d'un écran (`AdvDirectorInit`) : les niveaux à zéro (la fiche effacée), puis
    /// le dernier fondu rejoué depuis les couleurs intactes.
    pub fn come_back(&mut self) {
        self.levels = Default::default();
        if let Some((group, mode, target, duration)) = self.last {
            self.group_start(group, mode, -1, target, duration);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Les tours joués jusqu'à ce que la commande laisse passer le script.
    fn tours(f: &mut PalFades, group: u8, mode: u8, target: i32, duration: i32) -> u32 {
        let mut n = 0;
        while !f.command(group, mode, target, duration, true) {
            f.step(false);
            n += 1;
        }
        n
    }

    /// Le jour 16 (`3C 08 02 00 1F 50 01`, puis `3C 08 02 00 00 0F 01`) : au noir en 40 tours,
    /// retour en 7 ; la carte, la mer et les chibis, pas le portrait.
    #[test]
    fn the_hotel_room_fades_to_black_and_back() {
        let mut f = PalFades::default();
        // Un niveau ne s'arrête qu'en dépassant sa borne : 31 / 40 par tour, arrondi vers
        // le bas, n'atteint 32 qu'au 42e tour.
        assert_eq!(tours(&mut f, 2, 0, 0x1F, 0x50 >> 1), 42);
        assert_eq!(f.levels[MAP].level >> 12, 0x1F);
        assert_eq!(f.levels[CHIBIS].level >> 12, 0x1F);
        assert_eq!(f.levels[2].level, 0);
        assert_eq!(tours(&mut f, 2, 0, 0, 0xF >> 1), 8);
        assert_eq!(f.levels[MAP].level, 0);
    }

    /// Le jour 18 (`3C 08 00 05 00 01 00`, puis `3C 08 00 06 00 01 00`) : le négatif posé
    /// sans attendre ; la seconde commande attend qu'il soit fini, puis le retire. Un fondu
    /// d'un tour en dure deux : plein au premier, arrêté au second (la borne dépassée).
    #[test]
    fn the_flash_goes_negative_then_back_without_waiting() {
        let mut f = PalFades::default();
        assert!(f.command(0, 4, 0x1F, 0, false));
        f.step(false);
        assert_eq!(f.levels[MAP].level >> 12, 0x1F);
        assert!(!f.command(0, KEEP, 0, 0, false), "le niveau bouge encore");
        f.step(false);
        assert!(!f.levels[MAP].active && f.levels[MAP].applies());
        assert!(f.command(0, KEEP, 0, 0, false));
        f.step(false);
        f.step(false);
        assert!(!f.levels[MAP].active);
        assert_eq!(
            (f.levels[MAP].level, f.levels[MAP].blend_mode),
            (0, 4),
            "le mode 6 garde le négatif"
        );
        assert!(!f.levels[CHIBIS].applies(), "le groupe 0 laisse les chibis");
    }

    /// Le retour d'un écran rejoue le dernier fondu depuis zéro (le sépia du jour 22).
    #[test]
    fn coming_back_replays_the_last_fade() {
        let mut f = PalFades::default();
        assert_eq!(tours(&mut f, 2, 2, 0x1F, 0), 2);
        f.come_back();
        assert!(f.levels[MAP].active);
        assert_eq!(f.levels[MAP].level, 0);
        f.step(false);
        assert_eq!(
            (f.levels[MAP].level >> 12, f.levels[MAP].blend_mode),
            (0x1F, 2)
        );
    }
}
