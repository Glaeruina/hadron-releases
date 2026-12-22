//! La Fusion pure (*Soulboost*) (Phase 8, sous-étape 4, EXP-032). Écrite à partir du code lu
//! (`0x02101734..0x02101B00`, overlay 2 ; rien de copié) et des relevés
//! `tools/bizhawk-lua/soul_probe.lua`, `soul_real.lua` et `soul_scenes.lua`.
//!
//! Image : un **réservoir** par Robo. Quand il est plein et que le joueur touche l'écran, le
//! Robo se transforme (une petite scène gèle le combat), puis il frappe beaucoup plus fort
//! pendant que le réservoir se vide, d'une goutte par pas. Vide, il redevient normal, mais
//! couvert de boue (la saleté, voir le morceau 2) ; un **compte à rebours d'après-fusion**
//! démarre : au bout de 180 pas, on rince la boue petit à petit.
//!
//! Correspondance avec l'objet du jeu (`G = S + 0x2C8`) : voir chaque champ de [`Soul`].
//!
//! Pas écrit ici : la scène (morceau 3, `CombatMain`), les multiplicateurs (recalculés par
//! l'appelant selon [`Soul::mode`]), la saleté (morceau 2), les matériaux dorés et l'effet
//! lancé à 10 de jauge (`0x020F0B10`, genre 5 : dessin et son seulement).

use hadron_fx::{Angle, Fx32, Vec3};

/// Le mode des multiplicateurs pendant la fusion : la table de `cmn001` est lue à la colonne
/// `mode + 1` (`0x02101804`) ; 0 = combat normal, 1 = Fusion pure `[CRA][CONFIRMÉ EXP-032]`.
pub const FUSION_MODE: u16 = 1;

/// Pas d'après-fusion pendant lesquels la saleté reste telle quelle (`0xB4`)
/// `[CRA][CONFIRMÉ EXP-032]` (relevé 2 : 180 pas, puis le rinçage).
pub const AFTER_HOLD: i32 = 180;

/// La valeur de jauge qui lance l'effet d'alerte (`0x020F0B10`, genre 5) `[CRA]` code lu ;
/// appel vu au relevé 3.
pub const WARNING_GAUGE: i32 = 10;

/// La case de la table d'animations jouée sur le théâtre de la scène (`S + 0x250` =
/// `S + 0x1C8 + 4 × 34` ; `SB_M` pour `SP_07`) `[CRA][CONFIRMÉ EXP-032]` (relevé 7).
pub const STAGE_STATE: usize = 34;

/// Les derniers tours de la chronologie où la place du Robo glisse encore (`0x020E561C`).
const STAGE_GLIDE_TURNS: i32 = 12;

/// Le Robo sur le **théâtre** de la scène de la Fusion pure (EXP-032, relevé 7).
///
/// Image : pendant la scène, le Robo n'est pas dessiné dans l'arène mais sur une petite
/// scène autour de l'origine, devant la caméra fixe (mode 8). Il y entre en glissant (sa place
/// fait la moitié du chemin à chaque tour, pendant 13 tours), tourné de 45°, et y joue son
/// animation de transformation (`SB_*`) une seule fois, image par image.
///
/// Correspondance : place `S + 0x2F4`, image de l'objet d'animation `[S + 0x250]`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Stage {
    pub position: Vec3,
    /// L'image de l'animation de transformation (fx32 : +1,0 par tour).
    pub frame: i32,
    /// L'indice du Robo (0 : nous ; 1 : l'adversaire).
    pub robo: usize,
    /// La place et l'image du dernier dessin (celles d'avant [`Stage::after_draw`]) : ce que
    /// l'écran montre ; `None` avant le premier tour de la chronologie.
    pub shown: Option<(Vec3, i32)>,
    /// Le compteur de la chronologie au dernier dessin (ce qui règle l'aspect : normal, assombri
    /// aux tours 13 à 30, doré dès 31).
    pub shown_turn: i32,
    /// La hauteur du bassin de ce dernier dessin (`S + 0x318`), que l'IA lit à la place de
    /// celle de sa pose de combat tant qu'il est sur le théâtre `[CRA][CONFIRMÉ EXP-062]`
    /// (scène `charge`, profil `dbg001` : sa Fusion pure).
    pub shown_pelvis: i32,
}

impl Stage {
    /// Au départ de la scène (`0x020E6BE0..0x020E6C70`) : (−96 ; 0 ; 96) pour le Robo 0
    /// `[CRA][CONFIRMÉ EXP-032]` ; (96 ; 0 ; 96) pour le Robo 1 `[CRA]` code lu, jamais vu ;
    /// image 0 (`0x020EA234`).
    pub fn start(robo: usize) -> Self {
        let x = if robo == 0 { -0x60000 } else { 0x60000 };
        Stage {
            position: Vec3::from_raw([x, 0, 0x60000]),
            frame: 0,
            robo,
            shown: None,
            shown_turn: 0,
            shown_pelvis: 0,
        }
    }

    /// L'angle imposé pendant le dessin : `0xE000` (−45°) pour le Robo 0, `0x2000` pour le
    /// Robo 1.
    pub fn angle(&self) -> Angle {
        Angle::from_raw(if self.robo == 0 { 0xE000 } else { 0x2000 })
    }

    /// Le regard qui donne cette orientation (`rotation_of` : `FX_Atan2(x, z)` de ce regard
    /// rend [`Stage::angle`]).
    pub fn look(&self) -> Vec3 {
        let a = self.angle();
        Vec3::new(a.sin(), Fx32::ZERO, a.cos())
    }

    /// L'orientation imposée pendant le dessin (`0x020E55B0..0x020E55E0`) : `MTX_RotY33` de
    /// `0xE000` (−45°) pour le Robo 0, `0x2000` pour le Robo 1.
    pub fn rotation(&self) -> [i32; 9] {
        let angle = self.angle();
        let (s, c) = (angle.sin().raw(), angle.cos().raw());
        [c, 0, -s, 0, 4096, 0, s, 0, c]
    }

    /// Après le dessin d'un tour de chronologie de compteur `turn` : l'animation avance de 1,0
    /// sans dépasser sa fin (`0x020EA0EC`, `frames` = nombre d'images) ; la hauteur reçoit le
    /// bassin du dessin (`pelvis`, `S + 0x318`) ; jusqu'au tour 12, la place fait la moitié du
    /// chemin (divisions arrondies vers zéro) : `x/2 ± 4,0`, `y/2 − hauteur visée/2` (8,0 de
    /// moins si `steady`, `body + 0x1FA` = 1), `z/2` (`0x020E5624..0x020E56BC`).
    /// `[CRA][CONFIRMÉ EXP-032]` (relevé 7, Robo 0).
    pub fn after_draw(
        &mut self,
        turn: i32,
        frames: u16,
        pelvis: i32,
        aim_height: Fx32,
        steady: bool,
    ) {
        self.shown = Some((self.position, self.frame));
        self.shown_turn = turn;
        self.shown_pelvis = pelvis;
        self.frame = (self.frame + 0x1000).min(i32::from(frames) << 12);
        let [x, y, z] = self.position.raw();
        let y = y.wrapping_add(pelvis);
        if turn > STAGE_GLIDE_TURNS {
            return;
        }
        let side = if self.robo == 0 { 0x4000 } else { -0x4000 };
        let mut drop = -aim_height.raw() / 2;
        if steady {
            drop -= 0x8000;
        }
        self.position = Vec3::from_raw([x / 2 + side, y / 2 + drop, z / 2]);
    }
}

/// L'état de la jauge (`G + 0x08`).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum SoulState {
    /// 0 : au repos.
    #[default]
    Idle,
    /// 1 : activée par le toucher ; la scène attend la fin du fondu d'écran.
    Triggered,
    /// 2 : la scène de transformation (le combat est gelé).
    Scene,
    /// 3 : la fusion.
    Boosted,
}

impl SoulState {
    /// L'état tel que le jeu le range (0 à 3).
    pub fn raw(self) -> i32 {
        match self {
            SoulState::Idle => 0,
            SoulState::Triggered => 1,
            SoulState::Scene => 2,
            SoulState::Boosted => 3,
        }
    }

    /// L'état d'une valeur du jeu ; `None` hors de 0 à 3 (jamais vu).
    pub fn from_raw(raw: i32) -> Option<Self> {
        match raw {
            0 => Some(SoulState::Idle),
            1 => Some(SoulState::Triggered),
            2 => Some(SoulState::Scene),
            3 => Some(SoulState::Boosted),
            _ => None,
        }
    }
}

/// Ce que rend une mise à jour ([`Soul::update`], le retour de `0x02101920`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SoulUpdate {
    /// 0 : pas de fusion en cours (repos, activée, scène).
    Calm,
    /// 4 : fusion en cours ; l'appelant recalcule les multiplicateurs en [`Soul::mode`] et
    /// dessine le Robo doré.
    Boosted,
    /// 5 : la fusion vient de finir ; l'appelant remet les multiplicateurs en mode 0, rend les
    /// matériaux, photographie la saleté et salit chaque pièce (morceau 2).
    Ended,
}

/// La jauge d'un Robo (`G = S + 0x2C8`, 0x3C octets).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Soul {
    /// `G + 0x00` : en pause, la jauge ne baisse pas (`0x02101768`) `[CRA]` code lu, jamais vu.
    pub paused: bool,
    /// `G + 0x04` : mode automatique (préparation 2) : la boucle du combat active la fusion
    /// d'elle-même et la jauge ne baisse pas `[CRA]` code lu, jamais vu.
    pub automatic: bool,
    /// `G + 0x08` : l'état.
    pub state: SoulState,
    /// `G + 0x0C` : la jauge.
    pub gauge: i32,
    /// `G + 0x10` : le mode des multiplicateurs (0 normal, [`FUSION_MODE`]).
    pub mode: u16,
    /// `G + 0x14` : le maximum, `cmn001 + 0x80` (450).
    pub max: i32,
    /// `G + 0x18` : le compteur de la scène (morceau 3).
    pub scene_turn: i32,
    /// `G + 0x20` : la fusion est autorisée (débloquée dans l'histoire).
    pub allowed: bool,
    /// `G + 0x24` : le compteur d'après-fusion (0 = aucun).
    pub after: i32,
}

impl Soul {
    /// La jauge au départ d'un combat (`0x02101AD4`, puis `0x02101A9C` et `0x021017EC`)
    /// `[CRA]` code lu : `preparation` 0 = interdite, 1 = autorisée, 2 = autorisée et
    /// automatique ; jauge = `(max × fraction) >> 8` (`fraction` en 8.8, tirée de la
    /// préparation du combat).
    pub fn new(max: i32, preparation: i32, fraction: i32) -> Self {
        Soul {
            allowed: preparation != 0,
            automatic: preparation == 2,
            max,
            gauge: max.wrapping_mul(fraction) >> 8,
            ..Soul::default()
        }
    }

    /// La jauge est-elle prête (`0x021018B0`) : pleine et au repos. Ne regarde pas
    /// [`Soul::allowed`] `[CRA][code lu]` : `SoulReady` ne compare que la jauge à son maximum
    /// et l'état ; la permission, elle, est passée à `HudInit` (affichage, `0x020E5CAC`).
    pub fn is_ready(&self) -> bool {
        self.gauge >= self.max && self.state == SoulState::Idle
    }

    /// La fusion est-elle en cours avec de la jauge (`0x02101780`).
    pub fn is_boosted(&self) -> bool {
        self.state.raw() > 2 && self.gauge > 0
    }

    /// Tente l'activation (`0x021018DC`), appelée par `UpdateRobo` quand le stylet vient de
    /// toucher l'écran (`S + 0x3AC4`), à la place des armes. Réussit si la jauge est pleine,
    /// au repos et autorisée : état 1, mode `mode`. Rend `true` si elle a réussi.
    /// `[CRA][CONFIRMÉ EXP-032]` (relevés 1 à 3).
    pub fn try_activate(&mut self, mode: u16) -> bool {
        // Les trois conditions, dans l'ordre du jeu : pleine, au repos, autorisée.
        if self.gauge < self.max || self.state != SoulState::Idle || !self.allowed {
            return false;
        }
        self.state = SoulState::Triggered;
        self.mode = mode;
        true
    }

    /// Une mise à jour, une fois par pas du Robo (`0x02101920`, appelée en `0x020F9968`).
    ///
    /// `rinse` est appelée au-delà de [`AFTER_HOLD`] pas d'après-fusion : elle rapproche la
    /// saleté de sa photo d'avant la fusion (`0x0204922C`) et rend `true` s'il en restait
    /// (au moins un compteur au-dessus de sa photo) ; à `false`, l'après-fusion est fini.
    /// `[CRA][CONFIRMÉ EXP-032]` (relevés 1 et 2).
    pub fn update(&mut self, rinse: impl FnOnce() -> bool) -> SoulUpdate {
        // 1. L'après-fusion : +1 par pas ; au-delà de 180, on rince jusqu'à ce que ce soit
        //    propre, puis le compteur revient à 0.
        if self.after != 0 {
            self.after += 1;
            if self.after > AFTER_HOLD && !rinse() {
                self.after = 0;
            }
        }
        // 2. Pas de fusion en cours (repos, activée, scène) : rien d'autre.
        if self.state.raw() <= 2 {
            return SoulUpdate::Calm;
        }
        // 3. La fusion : une goutte par pas, sauf en pause ou en mode automatique.
        if !self.paused && !self.automatic {
            self.gauge -= 1;
        }
        // 4. Il reste de la jauge (0 compris) : la fusion continue.
        if self.gauge >= 0 {
            return SoulUpdate::Boosted;
        }
        // 5. Vide : tout revient à 0, et l'après-fusion commence.
        self.gauge = 0;
        self.state = SoulState::Idle;
        self.mode = 0;
        self.after = 1;
        SoulUpdate::Ended
    }

    /// La jauge vaut-elle la valeur de l'alerte (après [`Soul::update`]) : le jeu lance alors
    /// l'effet `0x020F0B10` (genre 5).
    pub fn warns(&self) -> bool {
        self.state == SoulState::Boosted && self.gauge == WARNING_GAUGE
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Une jauge pleine et autorisée, comme forcée par les relevés.
    fn full() -> Soul {
        Soul {
            gauge: 450,
            max: 450,
            allowed: true,
            ..Soul::default()
        }
    }

    #[test]
    fn activation_needs_full_idle_and_allowed() {
        let mut soul = full();
        assert!(soul.try_activate(FUSION_MODE));
        assert_eq!((soul.state, soul.mode), (SoulState::Triggered, 1));
        // Déjà activée : refusée.
        assert!(!soul.try_activate(FUSION_MODE));
        // Pas pleine, ou interdite : refusée (le témoin du relevé 1).
        let mut empty = Soul { gauge: 0, ..full() };
        assert!(!empty.try_activate(FUSION_MODE));
        let mut locked = Soul {
            allowed: false,
            ..full()
        };
        assert!(!locked.try_activate(FUSION_MODE));
    }

    #[test]
    fn fusion_drains_one_per_step_then_ends() {
        let mut soul = Soul {
            state: SoulState::Boosted,
            mode: FUSION_MODE,
            ..full()
        };
        // 450 → 0 : 450 pas « fusion », puis le pas qui passe sous 0 la finit.
        for _ in 0..450 {
            assert_eq!(soul.update(|| unreachable!()), SoulUpdate::Boosted);
        }
        assert_eq!(soul.gauge, 0);
        assert_eq!(soul.update(|| unreachable!()), SoulUpdate::Ended);
        assert_eq!(
            (soul.state, soul.mode, soul.gauge, soul.after),
            (SoulState::Idle, 0, 0, 1)
        );
    }

    #[test]
    fn after_fusion_holds_180_steps_then_rinses() {
        let mut soul = Soul {
            after: 1,
            ..Soul::default()
        };
        // 179 pas de tenue : le compteur monte jusqu'à 180 sans rincer.
        for _ in 0..179 {
            soul.update(|| panic!("rincé trop tôt"));
        }
        assert_eq!(soul.after, 180);
        // Deux rinçages qui trouvent encore de la boue, puis un qui n'en trouve plus.
        soul.update(|| true);
        soul.update(|| true);
        assert_eq!(soul.after, 182);
        soul.update(|| false);
        assert_eq!(soul.after, 0);
    }
}
