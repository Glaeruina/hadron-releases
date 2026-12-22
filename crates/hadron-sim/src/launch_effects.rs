//! Les effets du lancement (Phase 9, EXP-053) : la fumée du tir du canon et la traînée des dés
//! en vol. Référence : `docs/experiments/EXP-053-des-et-canon.md`.
//!
//! Image : un petit carnet de 40 lignes. Au tir, chaque canon y inscrit six bouffées de fumée
//! qui partent en couronne ; pendant le vol, chaque dé y inscrit une flamme par tour, qui
//! tombe un peu et rapetisse. Chaque ligne vit quelques tours, puis s'efface. Le carnet est
//! lu du plus récent au plus ancien, pour le pas comme pour le dessin.
//!
//! En vrai `[CRA][code lu ; CONFIRMÉ EXP-053]` : l'objet `X` = `M + 0x4E4`, une réserve de 40
//! nœuds de `0x34` octets (`0x020ECCDC`), la liste `[X + 0x854]` (nouveau nœud en tête) et la
//! réserve libre `[X + 0x858]`. Naissance : `0x020ECADC` ; pas : `0x020EC89C` (à la fin de
//! chaque tour du gestionnaire des dés) ; dessin : `0x020EC7D4`. Le jeu ne fait plus ni pas ni
//! dessin une fois les deux dés posés (état 8).

use hadron_fx::{Fx32, Vec3};

/// Nombre de nœuds de la réserve (`0x020ECCDC` : 40 nœuds de `0x34` octets).
pub const LAUNCH_EFFECTS: usize = 40;

/// Les deux genres d'effet (`[nœud + 0xC]`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Puff {
    /// 0 : une bouffée de fumée du tir (modèle `GUN_KABE_HIT`, `X + 0x8D4`).
    Smoke,
    /// 1 : une flamme de la traînée d'un dé (modèle `GUN_FIRE`, `X + 0x85C`).
    Trail,
}

impl Puff {
    /// La valeur rangée par le jeu.
    pub const fn code(self) -> i32 {
        match self {
            Puff::Smoke => 0,
            Puff::Trail => 1,
        }
    }
}

/// Un effet vivant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LaunchEffect {
    pub kind: Puff,
    /// Tours qui lui restent (`s16 + 0x8`) : 31 pour la fumée, 12 pour la traînée.
    pub life: i16,
    /// L'image de son animation de texture (`+0x10`) : 0 pour la fumée.
    pub frame: i32,
    /// Son échelle (`+0x14`), 20.12 ; le dessin la multiplie par 5,0.
    pub scale: i32,
    /// Sa place (`+0x18`).
    pub position: Vec3,
    /// Sa vitesse (`+0x28`), fumée seulement (la traînée ne l'écrit pas).
    pub velocity: Vec3,
}

const EMPTY: LaunchEffect = LaunchEffect {
    kind: Puff::Smoke,
    life: 0,
    frame: 0,
    scale: 0,
    position: Vec3::ZERO,
    velocity: Vec3::ZERO,
};

/// La fumée : vitesse = direction normalisée × 0xD00 ; vie 31 ; +0x40 d'échelle par tour.
const SMOKE_SPEED: i32 = 0xD00;
const SMOKE_LIFE: i16 = 31;
const SMOKE_GROWTH: i32 = 0x40;
/// La traînée : vie 12, échelle de départ 0,25 ; par tour, image +0xD00 (3 / 4 d'image),
/// y − 0xC00, échelle − 0x30.
const TRAIL_LIFE: i16 = 12;
const TRAIL_SCALE: i32 = 0x400;
const TRAIL_FRAME_STEP: i32 = 0xD00;
const TRAIL_FALL: i32 = 0xC00;
const TRAIL_SHRINK: i32 = 0x30;

/// Le carnet des effets du lancement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LaunchEffects {
    /// Les effets vivants, du plus récent (`[X + 0x854]`) au plus ancien.
    nodes: [LaunchEffect; LAUNCH_EFFECTS],
    len: usize,
    /// L'opacité du modèle de la fumée (`MdlSetAlpha` sur le modèle **partagé** par toutes
    /// les bouffées) : la vie de la dernière bouffée qui l'a écrite ; 31 au départ (fichier).
    pub smoke_alpha: i16,
    /// La longueur de l'animation de texture de la traînée (`GUN_FIRE.nsbta`), en images :
    /// l'image y revient à 0 quand elle l'atteint. `None` : pas de bouclage.
    pub trail_frames: Option<i32>,
}

impl Default for LaunchEffects {
    fn default() -> Self {
        Self::new()
    }
}

impl LaunchEffects {
    /// Un carnet vide.
    pub const fn new() -> Self {
        Self {
            nodes: [EMPTY; LAUNCH_EFFECTS],
            len: 0,
            smoke_alpha: SMOKE_LIFE,
            trail_frames: None,
        }
    }

    /// Les effets vivants, du plus récent au plus ancien (l'ordre du pas et du dessin).
    pub fn iter(&self) -> impl Iterator<Item = &LaunchEffect> {
        self.nodes[..self.len].iter()
    }

    /// Nombre d'effets vivants.
    pub const fn len(&self) -> usize {
        self.len
    }

    /// Vrai s'il n'y en a aucun.
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// La naissance d'un effet (`0x020ECADC`), en tête du carnet, à la place `at` ; pour la
    /// fumée, dans la direction `dir`. Réserve vide : rien.
    pub fn spawn(&mut self, kind: Puff, at: Vec3, dir: Vec3) {
        if self.len == LAUNCH_EFFECTS {
            return;
        }
        let effect = match kind {
            Puff::Smoke => {
                self.smoke_alpha = SMOKE_LIFE;
                LaunchEffect {
                    kind,
                    life: SMOKE_LIFE,
                    frame: 0,
                    scale: Fx32::ONE.raw(),
                    position: at,
                    velocity: dir.normalize().scale(Fx32::from_raw(SMOKE_SPEED)),
                }
            }
            Puff::Trail => LaunchEffect {
                kind,
                life: TRAIL_LIFE,
                frame: 0,
                scale: TRAIL_SCALE,
                position: at,
                velocity: Vec3::ZERO,
            },
        };
        self.nodes.copy_within(0..self.len, 1);
        self.nodes[0] = effect;
        self.len += 1;
    }

    /// Le pas de tous les effets (`0x020EC89C`), du plus récent au plus ancien : un tour de vie
    /// de moins (à 0, l'effet s'efface) ; la fumée avance, grossit et pâlit ; la traînée
    /// tombe, rapetisse et avance son image (qui boucle sur la longueur de l'animation).
    pub fn step(&mut self) {
        let mut i = 0;
        while i < self.len {
            let effect = &mut self.nodes[i];
            effect.life -= 1;
            if effect.life <= 0 {
                self.nodes.copy_within(i + 1..self.len, i);
                self.len -= 1;
                continue;
            }
            match effect.kind {
                Puff::Smoke => {
                    effect.position += effect.velocity;
                    self.smoke_alpha = effect.life;
                    effect.scale += SMOKE_GROWTH;
                }
                Puff::Trail => {
                    effect.frame += TRAIL_FRAME_STEP;
                    effect.position.y -= Fx32::from_raw(TRAIL_FALL);
                    effect.scale -= TRAIL_SHRINK;
                    if let Some(frames) = self.trail_frames
                        && effect.frame >= frames << 12
                    {
                        effect.frame = 0;
                    }
                }
            }
            i += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_newest_comes_first_and_the_oldest_leaves_first() {
        let mut fx = LaunchEffects::new();
        let up = Vec3::from_raw([0, 0x1000, 0]);
        fx.spawn(Puff::Smoke, Vec3::ZERO, up);
        for _ in 0..5 {
            fx.step();
        }
        fx.spawn(Puff::Trail, Vec3::ZERO, Vec3::ZERO);
        fx.step();
        let kinds: Vec<Puff> = fx.iter().map(|e| e.kind).collect();
        assert_eq!(kinds, [Puff::Trail, Puff::Smoke]);
        // La flamme vit 12 tours : elle s'efface la première fois que sa vie tombe à 0.
        for _ in 0..10 {
            fx.step();
        }
        assert_eq!(fx.len(), 2);
        fx.step();
        assert_eq!(fx.iter().map(|e| e.kind).collect::<Vec<_>>(), [Puff::Smoke]);
    }

    #[test]
    fn the_smoke_flies_at_0xd00_and_grows() {
        let mut fx = LaunchEffects::new();
        fx.spawn(Puff::Smoke, Vec3::ZERO, Vec3::from_raw([0, 0x1000, 0]));
        fx.step();
        let e = fx.iter().next().unwrap();
        // Relevé 1 : vie 30, échelle 4 160, vitesse (0 ; 3 328 ; 0) après un pas.
        assert_eq!((e.life, e.scale), (30, 4160));
        assert_eq!(e.velocity, Vec3::from_raw([0, 3328, 0]));
        assert_eq!(e.position, Vec3::from_raw([0, 3328, 0]));
        assert_eq!(fx.smoke_alpha, 30);
    }

    #[test]
    fn a_full_book_takes_no_more() {
        let mut fx = LaunchEffects::new();
        for _ in 0..LAUNCH_EFFECTS + 3 {
            fx.spawn(Puff::Trail, Vec3::ZERO, Vec3::ZERO);
        }
        assert_eq!(fx.len(), LAUNCH_EFFECTS);
    }
}
