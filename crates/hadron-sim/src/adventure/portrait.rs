//! Le portrait des répliques de l'aventure (12.4 c2, EXP-073) : la logique de son entrée, de son
//! changement et de sa sortie (`AdvPortraitRequest`, `AdvPortraitPrepareSpeaker`,
//! `AdvPortraitBuildFileName`, `AdvPortraitTransitionStep`) `[CRA][code lu]`. Le dessin (les
//! tuiles, la place à l'écran, l'assombrissement de la carte) vient avec la partie d.
//!
//! Image : un acteur qui entre sur le côté de la scène avant de parler. Tant qu'il glisse, la
//! fenêtre du message attend ; quand l'orateur change, l'ancien sort et le nouveau entre.

use std::sync::Arc;

use super::{PortraitAnim, PortraitData};

/// Les champs du directeur que tient le portrait (`D + 0x374` à `D + 0x38A`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Portrait {
    /// Le nom du fichier demandé (`+0x374`, `portrait/<nom>.lz` ; vide : aucun).
    pub name: String,
    /// Le compteur de la transition (`+0x380`, 0 à 16).
    pub counter: u8,
    /// Le portrait est à l'écran (`+0x381`).
    pub shown: bool,
    /// Une demande est en cours (`+0x382`) : la frappe, les répliques et `BattleStart` attendent.
    pub busy: bool,
    /// La séquence de la bouche à poser (`+0x383`) et la demande (`+0x384`).
    pub mouth: u8,
    pub mouth_pending: bool,
    /// Le genre de la demande (`+0x385`) : 0 une entrée, 1 une sortie, 2 un changement.
    pub kind: u8,
    /// Le mode (`+0x386`) : 0 et 1 d'un coup, 2 et 3 en fondu, 4 et 5 glissé (par la droite ou la
    /// gauche) ; la parité dit le côté.
    pub mode: u8,
    /// Le mode de sortie demandé (`+0x387`, 6 à 8) et celui du changement (`+0x388`).
    pub out_mode: u8,
    pub change_mode: u8,
    /// Le dernier orateur (`+0x389`, n° du tableau de la carte ; `None` : 0xFF).
    pub last: Option<usize>,
    /// Le dernier côté donné (`+0x38A`, 1 ou 2) : il alterne.
    pub side: u8,
    /// Son animation (`+0x487C`), du chargement à l'extinction, et le nom du portrait chargé
    /// (pendant un changement, l'ancien sort sous son nom alors que `name` est déjà le nouveau).
    pub anim: Option<PortraitAnim>,
    pub loaded: String,
    /// Sa place x (`+0x28` du portrait, `AdvPortraitSetPos` ; y : 0x60) : 0x80 au repos, glissé
    /// de ±(16 − compteur)² par les modes 4 et 5 (±256 au chargement) `[CRA][code lu]`.
    pub x: i32,
    /// Semi-transparent (`+0x4880`, portrait `+4`) pendant un fondu (modes 2 et 3), le mélange
    /// du moteur du haut étant (compteur, 16 − compteur) (`G2x_SetBlendAlpha`) `[CRA][code lu]`.
    pub semi: bool,
    /// En priorité 2 (`+0x4884`, portrait `+8`) : posé au chargement de l'annonce du combat,
    /// derrière les particules qui tournent devant lui (`AdvPortraitDraw`) `[CRA][code lu]`.
    pub behind: bool,
    /// L'assombrissement de la carte (`AdvMapDarkenStep`) : une demande en cours (`+0x390`),
    /// vers le sombre (`+0x391`), la carte sombre (`+0x392`), le niveau (`+0x393`, 0 à 0x1F),
    /// le genre (`+0x394` : 0 jusqu'à 0x12, 1 jusqu'à 0).
    pub darken: Darken,
}

/// L'assombrissement de la carte derrière un portrait (`D + 0x390` à `+0x394`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Darken {
    pub request: bool,
    pub darker: bool,
    pub dark: bool,
    pub level: u8,
    pub deep: bool,
}

impl Default for Darken {
    /// `AdvDirectorInit` : la carte claire (0x1F), aucune demande.
    fn default() -> Self {
        Self {
            request: false,
            darker: false,
            dark: false,
            level: 0x1F,
            deep: false,
        }
    }
}

impl Darken {
    /// Une demande : vers le sombre (`darker`) ou le clair ; `deep` : jusqu'au noir.
    pub fn ask(&mut self, darker: bool, deep: bool) {
        self.request = true;
        self.darker = darker;
        self.deep = deep;
    }

    /// `AdvMapDarkenStep` : un cran par tour vers la borne ; arrivé, la demande levée.
    pub fn step(&mut self) {
        if !self.request {
            return;
        }
        let low = if self.deep { 0 } else { 0x12 };
        if self.darker {
            self.level = self.level.saturating_sub(1);
            if self.level <= low {
                self.level = low;
                self.dark = true;
                self.request = false;
            }
        } else {
            self.level += 1;
            if self.level >= 0x1F {
                self.level = 0x1F;
                self.dark = false;
                self.request = false;
            }
        }
    }
}

impl Default for Portrait {
    /// `AdvDirectorInit` : aucun portrait, mode 2, sortie 7, côté 1.
    fn default() -> Self {
        Self {
            name: String::new(),
            counter: 0,
            shown: false,
            busy: false,
            mouth: 0,
            mouth_pending: false,
            kind: 0,
            mode: 2,
            out_mode: 7,
            change_mode: 0,
            last: None,
            side: 1,
            anim: None,
            loaded: String::new(),
            x: 0x80,
            semi: false,
            behind: false,
            darken: Darken::default(),
        }
    }
}

/// Le nom d'un portrait selon la fiche de l'orateur : la base (champ 2), le suffixe de
/// l'expression (champ expression + 3) et celui par défaut (champ 3).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PortraitKey {
    pub base: String,
    pub suffix: String,
    pub fallback: String,
}

/// `AdvSceneStateParity` : 1 pour les modes 1, 3, 5 ; 2 pour les autres.
fn parity(mode: u8) -> u8 {
    if matches!(mode, 1 | 3 | 5) { 1 } else { 2 }
}

impl Portrait {
    /// `AdvPortraitBuildFileName` pour l'orateur `actor` : « base_suffixe » ; sans suffixe pour
    /// l'expression, celui par défaut, ou le nom en cours si l'orateur parle déjà. `None` : pas
    /// de portrait (aucune base, ou l'expression 0xF).
    pub fn file_name(&self, actor: usize, key: Option<&PortraitKey>) -> Option<String> {
        let key = key?;
        if key.base.is_empty() {
            return None;
        }
        let same = self.last == Some(actor);
        Some(if key.suffix.is_empty() {
            if same {
                self.name.clone()
            } else {
                format!("{}_{}", key.base, key.fallback)
            }
        } else {
            format!("{}_{}", key.base, key.suffix)
        })
    }

    /// `AdvPortraitPrepareSpeaker` : le côté de l'orateur (`side`, `+0x60` du personnage : donné
    /// une fois, en alternant), le mode d'entrée (1 ou 0 selon le côté ; 5 ou 4 si l'orateur
    /// change), puis le nom, et l'orateur retenu.
    pub fn prepare(
        &mut self,
        actor: usize,
        side: &mut u8,
        key: Option<&PortraitKey>,
    ) -> (u8, Option<String>) {
        let Some(k) = key.filter(|k| !k.base.is_empty()) else {
            return (8, None);
        };
        if *side == 0 {
            if self.last.is_none() {
                self.mode = 1;
            }
            let s = if self.side == 2 { 1 } else { 2 };
            *side = s;
            self.side = s;
        }
        let changed = self.last != Some(actor);
        let mode = match (*side, changed) {
            (1, false) => 1,
            (1, true) => 5,
            (2, false) => 0,
            (2, true) => 4,
            _ => 8,
        };
        let name = self.file_name(actor, Some(k));
        self.last = Some(actor);
        (mode, name)
    }

    /// `AdvPortraitRequest(nom, mode)` : rend faux si une demande est déjà en cours (ou la bouche
    /// en attente). Modes 0 à 5 : une entrée, ou un changement si un autre portrait est là (le
    /// même : rien) ; 6 à 8 : la sortie du portrait montré.
    pub fn request(&mut self, name: &str, mode: u8) -> bool {
        if self.busy || self.mouth_pending {
            return false;
        }
        self.busy = true;
        if mode < 6 {
            if !self.shown || self.name.is_empty() {
                self.kind = 0;
            } else if self.name == name {
                self.kind = 0;
                self.busy = false;
            } else {
                // `AdvPortraitModeTransition` : 0 pour 0 et 1, 2 pour 2 et 3, 1 pour 4 et 5.
                let transition = match mode {
                    2 | 3 => 2,
                    4 | 5 => 1,
                    _ => 0,
                };
                let odd = parity(self.mode) == 1;
                self.change_mode = match (odd, transition) {
                    (true, 0) => 1,
                    (true, 1) => 5,
                    (true, _) => 3,
                    (false, 0) => 0,
                    (false, 1) => 4,
                    (false, _) => 2,
                };
                self.kind = 2;
            }
            self.name = name.to_owned();
            self.mode = mode;
        } else if !self.shown {
            self.busy = false;
        } else {
            self.kind = 1;
            self.out_mode = mode;
            self.last = None;
            let odd = parity(self.mode) == 1;
            self.mode = match (odd, mode) {
                (true, 6) => 1,
                (true, 7) => 3,
                (true, _) => 5,
                (false, 6) => 0,
                (false, 7) => 2,
                (false, _) => 4,
            };
        }
        true
    }

    /// La bouche du portrait montré (`AdvMsgTypeStep`) : ouverte pendant l'écriture (séquence
    /// impaire), fermée à une attente ou à la fin (paire) ; un changement est demandé
    /// (`+0x384`), et bloque les demandes jusqu'à `AdvPortraitApplyPendingSeq`.
    pub fn mouth(&mut self, open: bool) {
        if !self.shown || (self.mouth % 2 == 1) == open {
            return;
        }
        self.mouth = (self.mode % 2) * 2 + u8::from(open);
        self.mouth_pending = true;
    }

    /// `AdvPortraitApplyPendingSeq`, en fin de tour : l'animation finie
    /// (`AdvMultiCellAnimsDone`), la séquence de la bouche posée.
    pub fn apply_mouth(&mut self) {
        if !(self.mouth_pending && self.shown) {
            return;
        }
        let Some(a) = self.anim.as_mut() else {
            // Un portrait sans données (archive absente) : tenu pour fini. Une garde contre un
            // fichier manquant ; chaque portrait des scripts a son archive.
            self.mouth_pending = false;
            return;
        };
        if a.done() {
            *a = a.restarted(usize::from(self.mouth));
            self.mouth_pending = false;
        }
    }

    /// La sortie demandée par `End` (`AdvScriptCmdEnd`, le portrait montré) : glissée, du côté
    /// du mode en cours.
    pub fn leave_at_end(&mut self) {
        if self.shown {
            self.kind = 1;
            self.out_mode = 8;
            self.busy = true;
            self.mouth_pending = false;
            self.mode = if parity(self.mode) == 1 { 5 } else { 4 };
        }
    }

    /// `AdvPortraitTransitionStep` (un tour) : le compteur monte de 2 à l'entrée (16 d'un coup
    /// pour les modes 0 et 1), descend à la sortie (2 en glissé, 4 en fondu) ; une entrée finie
    /// (16) lève la demande, une sortie finie (0) éteint le portrait (le nom oublié, sauf pour
    /// un changement, qui entre ensuite).
    pub fn step(&mut self, data: impl Fn(&str) -> Option<Arc<PortraitData>>) {
        if !self.busy {
            return;
        }
        let mode = if self.kind == 2 {
            self.change_mode
        } else {
            self.mode
        };
        // (glissé, fondu) : 4 et 5 glissés, 2 et 3 en fondu, 0 et 1 d'un coup.
        let (slide, fade) = (matches!(mode, 4 | 5), matches!(mode, 2 | 3));
        // Le sens du glissé (`0x100` / `0x100`, signé) et la place d'un compteur.
        let sign = match mode {
            4 => 1,
            5 => -1,
            _ => 0,
        };
        let slid = |counter: u8| sign * (16 - i32::from(counter)).pow(2) + 0x80;
        if self.kind == 1 || (self.kind == 2 && (slide || fade)) {
            // La carte s'éclaircit quand le portrait sort.
            let d = &mut self.darken;
            if d.dark && self.kind == 1 && !d.request {
                d.ask(false, false);
            }
            if self.shown {
                if self.counter != 0 {
                    if fade {
                        self.counter = self.counter.saturating_sub(4);
                        self.semi = true;
                    } else if slide {
                        self.counter = self.counter.saturating_sub(2);
                        self.x = slid(self.counter);
                    } else {
                        self.counter = 0;
                    }
                    if self.counter == 0 {
                        // `AdvPortraitFree`.
                        self.anim = None;
                        self.shown = false;
                        self.semi = false;
                        if self.kind == 2 {
                            self.kind = 0;
                        } else {
                            self.name.clear();
                        }
                    }
                }
            } else {
                self.busy = false;
            }
        } else {
            // La carte s'assombrit quand un portrait entre.
            let d = &mut self.darken;
            if !d.dark && !d.request {
                d.ask(true, false);
            }
            if self.kind == 2 {
                self.anim = None;
                self.counter = 0;
                self.shown = false;
            }
            if !self.shown && self.counter < 16 {
                // `AdvPortraitLoad` : l'animation part sur la séquence de la bouche fermée du
                // côté du mode.
                if self.counter == 0 {
                    self.anim = data(&self.name)
                        .map(|d| PortraitAnim::start(d, usize::from(self.mode % 2) * 2));
                    self.loaded = self.name.clone();
                    self.semi = fade;
                    self.x = sign * 0x100 + 0x80;
                }
                self.counter = if slide || fade { self.counter + 2 } else { 16 };
                if slide {
                    self.x = slid(self.counter);
                }
                if self.counter > 15 {
                    self.busy = false;
                    self.counter = 16;
                    self.shown = true;
                    self.semi = false;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(base: &str) -> PortraitKey {
        PortraitKey {
            base: base.into(),
            suffix: String::new(),
            fallback: "w".into(),
        }
    }

    #[test]
    fn a_new_speaker_slides_in_in_eight_tours() {
        let mut p = Portrait::default();
        let mut side = 0;
        let (mode, name) = p.prepare(3, &mut side, Some(&key("saki")));
        assert_eq!((mode, name.as_deref()), (4, Some("saki_w")));
        assert_eq!(side, 2);
        assert!(p.request("saki_w", mode));
        let mut tours = 0;
        while p.busy {
            p.step(|_| None);
            tours += 1;
        }
        assert_eq!((tours, p.shown, p.counter), (8, true, 16));
        // Le même portrait redemandé : rien.
        assert!(p.request("saki_w", 1));
        assert!(!p.busy);
    }

    #[test]
    fn end_slides_the_portrait_out_then_forgets_it() {
        let mut p = Portrait::default();
        p.request("saki_w", 4);
        while p.busy {
            p.step(|_| None);
        }
        p.leave_at_end();
        let mut tours = 0;
        while p.busy {
            p.step(|_| None);
            tours += 1;
        }
        // 8 tours de glissé, puis un tour qui lève la demande.
        assert_eq!((tours, p.shown, p.name.as_str()), (9, false, ""));
    }
}
