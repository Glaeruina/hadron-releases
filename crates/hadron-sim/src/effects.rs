//! Le carnet des effets d'un Robo : les petits modèles animés qui naissent quand une salve part,
//! qu'une balle frappe, que le Robo heurte le bord de l'arène… (Phase 9, sous-étape 5, EXP-046 ;
//! [effects.md]).
//!
//! Image : une boîte à confettis. Quand il se passe quelque chose de visible, le jeu y glisse un
//! confetti (un effet) posé à un endroit précis ; chaque confetti vit quelques pas en jouant
//! son animation, puis disparaît. La boîte ne tient que 15 confettis à la fois ; le plus récent
//! est toujours sur le dessus. À côté, une case à part tient un seul `KABE_HIT` (le choc contre
//! le bord invisible de l'arène).
//!
//! Ce ne sont que des données (ADR-0001) : la simulation fait naître et vieillir les effets
//! aux mêmes pas et aux mêmes places que le jeu (choix du développeur, 2026-11-20) ; le client
//! les dessine.
//!
//! Ce que fait le jeu `[CRA][code lu, EXP-046]` : l'objet des effets `E = S + 0x3A4` ; une
//! liste chaînée de 15 nœuds (`RoboEffectsInit`, `0x020F1048`) ; `RoboEffectSpawn`
//! (`0x020F0B10`) prend un nœud libre et le met **en tête** ; `UpdateRoboEffects` (`0x020F0964`,
//! à la fin de l'`UpdateRobo` du Robo, juste avant le dessin) fait vieillir chaque nœud.
//!
//! [effects.md]: ../../../docs/re/systems/effects.md

use hadron_fx::{Fx32, Vec3};

/// Le nombre de nœuds de la liste : une naissance échoue quand ils sont tous pris
/// `[CRA][code lu : RoboEffectsInit]`.
pub const EFFECT_NODES: usize = 15;

/// Le genre d'un effet de la liste (`nœud + 0x0C`) et le modèle `model_lo/effect/<nom>` que
/// le client dessine `[CRA][code lu : LoadRoboEffectNames, RoboEffectSpawn]`. Le genre 4
/// (`KABE_HIT`) n'est pas dans la liste : voir [`WallHit`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EffectKind {
    /// 0 : `GUN_FIRE`, l'étoile au bout du canon à chaque salve.
    GunFire,
    /// 1 : `HIDAN`, l'éclat d'une touche.
    Hit,
    /// 2 : `OVER_LOAD`, la balle éteinte quand son tireur est mis à terre.
    Overload,
    /// 3 : `GUN_KABE_HIT`, le choc d'une balle (ou d'une ruée) contre le décor.
    GunWallHit,
    /// 5 : `SB_OFF`, la fin de la Fusion pure ; suit le centre du Robo.
    SoulOff,
}

impl EffectKind {
    /// La valeur du jeu (`nœud + 0x0C`).
    pub fn raw(self) -> u32 {
        match self {
            EffectKind::GunFire => 0,
            EffectKind::Hit => 1,
            EffectKind::Overload => 2,
            EffectKind::GunWallHit => 3,
            EffectKind::SoulOff => 5,
        }
    }

    /// Le genre d'une valeur du jeu (`nœud + 0x0C`) ; `None` pour 4 (`KABE_HIT`, hors de la
    /// liste) et au-delà de 5 (jamais appelé).
    pub fn from_raw(raw: u32) -> Option<Self> {
        match raw {
            0 => Some(EffectKind::GunFire),
            1 => Some(EffectKind::Hit),
            2 => Some(EffectKind::Overload),
            3 => Some(EffectKind::GunWallHit),
            5 => Some(EffectKind::SoulOff),
            _ => None,
        }
    }

    /// La durée de vie à la naissance, en pas : 4, 8 pour `GUN_KABE_HIT`, 30 pour `SB_OFF`
    /// `[CRA][code lu : RoboEffectSpawn]`.
    pub fn life(self) -> i16 {
        match self {
            EffectKind::GunWallHit => 8,
            EffectKind::SoulOff => 30,
            _ => 4,
        }
    }
}

/// Un effet de la liste, champ pour champ (nœud de `0x34` octets).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Effect {
    /// `+0x0C` : le genre.
    pub kind: EffectKind,
    /// `+0x08` : les pas qui lui restent.
    pub life: i16,
    /// `+0x10` : l'image de son animation (fx32), 0 à la naissance.
    pub frame: Fx32,
    /// `+0x14` : son échelle, la même sur les trois axes.
    pub scale: Fx32,
    /// `+0x18` : sa place.
    pub position: Vec3,
}

/// La case `KABE_HIT` (`E + 0x30C`) : un seul choc à la fois contre le bord de l'arène, tourné
/// selon sa direction ; durée 0 = pas de choc en cours `[CRA][code lu]`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct WallHit {
    /// `E + 0x314` : les pas qui restent.
    pub life: i16,
    /// `E + 0x31C` : l'image (fx32), qui avance de 0,5 par pas.
    pub frame: Fx32,
    /// `E + 0x324` : la place.
    pub position: Vec3,
    /// `E + 0x334` : la direction (le modèle porte (0, 0, 1) sur elle au dessin).
    pub direction: Vec3,
}

impl WallHit {
    /// La durée à la naissance `[CRA][code lu]`.
    pub const LIFE: i16 = 8;
    /// L'échelle du dessin, 8,0 `[CRA][code lu]`.
    pub const SCALE: Fx32 = Fx32::from_raw(0x8000);
}

/// La longueur de l'animation de chaque genre, en images : celle de son animation de texture
/// (`.nsbta`), à défaut celle de son squelette (`.nsbca`) ; `None` : pas d'animation, l'image
/// ne reboucle pas `[CRA][code lu : UpdateRoboEffects]`. Lue dans les fichiers par
/// `hadron-assets` (la simulation n'ouvre pas de fichiers).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct EffectLengths {
    /// Par genre de la liste, dans l'ordre de [`EffectKind::raw`] : 0, 1, 2, 3, (4 inutilisé), 5.
    pub kinds: [Option<u16>; 6],
    /// `KABE_HIT` : celle de son animation de texture seulement.
    pub wall: Option<u16>,
    /// Le halo de charge, hors de la liste ([`ChargeGlow`]).
    pub charge: ChargeLengths,
}

/// Le carnet des effets d'un Robo (l'objet `E`).
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct RoboEffects {
    /// La liste, **du plus récent au plus ancien** (l'ordre du dessin) ; au plus
    /// [`EFFECT_NODES`].
    pub list: Vec<Effect>,
    /// La case `KABE_HIT`.
    pub wall: WallHit,
}

impl RoboEffects {
    /// Fait naître un effet (`RoboEffectSpawn`, genres de la liste) : en tête de la liste,
    /// image 0, durée de son genre, échelle 5,0 (genre 5 : `argument / 10`, division vers
    /// zéro) ; rend `false` si les 15 nœuds sont pris `[CRA][code lu]`.
    pub fn spawn(&mut self, kind: EffectKind, position: Vec3, argument: i32) -> bool {
        if self.list.len() >= EFFECT_NODES {
            return false;
        }
        let scale = match kind {
            EffectKind::SoulOff => Fx32::from_raw(argument / 10),
            _ => Fx32::from_raw(0x5000),
        };
        self.list.insert(
            0,
            Effect {
                kind,
                life: kind.life(),
                frame: Fx32::ZERO,
                scale,
                position,
            },
        );
        true
    }

    /// Fait naître un `KABE_HIT` (`RoboEffectSpawn`, genre 4) si le précédent est fini (durée
    /// ≤ 0) ; rend `true` s'il est né (le jeu ne joue son son qu'alors) `[CRA][code lu]`.
    pub fn spawn_wall(&mut self, position: Vec3, direction: Vec3) -> bool {
        if self.wall.life > 0 {
            return false;
        }
        self.wall = WallHit {
            life: WallHit::LIFE,
            frame: Fx32::ZERO,
            position,
            direction,
        };
        true
    }

    /// Un pas (`UpdateRoboEffects`), à la fin du pas du Robo, `center` = son centre (`objet +
    /// 4`) : chaque effet perd un pas de vie (retiré à 0 ou moins, l'ordre des autres gardé) ;
    /// sinon son image avance de 1,0 et revient à 0 quand elle atteint la longueur de son
    /// animation ; `SB_OFF` reprend le centre du Robo. Puis le `KABE_HIT` en cours : un pas de
    /// moins, image + 0,5 (rebouclée de même) `[CRA][code lu]`.
    pub fn step(&mut self, center: Vec3, lengths: &EffectLengths) {
        let wrap = |frame: i32, length: Option<u16>| match length {
            Some(n) if frame >= i32::from(n) << 12 => 0,
            _ => frame,
        };
        self.list.retain_mut(|effect| {
            effect.life -= 1;
            if effect.life < 1 {
                return false;
            }
            let length = lengths.kinds[effect.kind.raw() as usize];
            effect.frame = Fx32::from_raw(wrap(effect.frame.raw() + 0x1000, length));
            if effect.kind == EffectKind::SoulOff {
                effect.position = center;
            }
            true
        });
        if self.wall.life > 0 {
            self.wall.life -= 1;
            self.wall.frame = Fx32::from_raw(wrap(self.wall.frame.raw() + 0x800, lengths.wall));
        }
    }
}

/// Les longueurs des deux animations du halo de charge (`model_lo/effect/charge`), en images.
/// Lues dans les fichiers par `hadron-assets`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct ChargeLengths {
    /// L'animation de matériau (`.nsbmalz`), rangée dans la case `+0x6C` de l'objet de rendu
    /// (`0x02025098`, argument 2) `[CRA][code lu : LoadRoboEffectNames]`.
    pub material: u16,
    /// L'animation de squelette (`.nsbcalz`, case `+0x64`, argument 4).
    pub skeleton: u16,
}

/// Le halo de charge d'un Robo (modèle `charge`, `E + 0x5A0`) : ses deux horloges.
///
/// Image : un manège qui ne tourne que pendant qu'on charge, et d'autant plus vite que la
/// charge est avancée. On ne le remet jamais à zéro : une nouvelle charge le reprend là où la
/// précédente l'avait laissé.
///
/// Ce que fait le jeu `[CRA][code lu]` : `ChargeEffect` (`0x020F06C8`), appelé avec une charge
/// `a` et son maximum `b` (tous deux `u16`), ne fait rien si `a` = 0 ; sinon le pas vaut
/// `FX_Div(a << 12, b << 12)` (= a / b), et les horloges des cases `+0x6C` (matériau) et
/// `+0x64` (squelette) avancent de **4 × pas** ; chacune revient à 0 quand elle atteint la
/// longueur de son animation ; puis le modèle est dessiné. Deux appelants hors du jeu sans fil :
/// la visée d'une bombe qui se charge (`UpdateBomb`, `0x020EB2DC` : charge **avant** son
/// plafond) et la fin d'`UpdateRobo` (`0x020F9CB0`, si la charge du pod `S + 0x3430` n'est pas
/// nulle). Horloges à 0 au chargement des modèles (`RoboEffectsInit`, `0x020F1048`), jamais
/// remises à 0 ensuite (aucun autre écrivain vu).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct ChargeGlow {
    /// L'image de l'animation de matériau (case `+0x6C`), `fx32`.
    pub material: Fx32,
    /// L'image de l'animation de squelette (case `+0x64`), `fx32`.
    pub skeleton: Fx32,
}

impl ChargeGlow {
    /// Un appel de `ChargeEffect` avec la charge `charge` sur `steps` : rend `true` si le halo
    /// est dessiné (à ses nouvelles images), `false` si la charge est nulle.
    pub fn advance(&mut self, charge: u16, steps: u16, lengths: &ChargeLengths) -> bool {
        if charge == 0 {
            return false;
        }
        let step = Fx32::from_raw(i32::from(charge) << 12)
            .div(Fx32::from_raw(i32::from(steps) << 12))
            .raw();
        // `add r1, r1, r0, lsl #2` : quatre pas, sans arrondi ; comparaison signée (`movge`).
        let wrap = |frame: Fx32, length: u16| {
            let frame = frame.raw().wrapping_add(step.wrapping_shl(2));
            Fx32::from_raw(if frame >= i32::from(length) << 12 {
                0
            } else {
                frame
            })
        };
        self.material = wrap(self.material, lengths.material);
        self.skeleton = wrap(self.skeleton, lengths.skeleton);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GLOW: ChargeLengths = ChargeLengths {
        material: 10,
        skeleton: 20,
    };

    /// Charge nulle : rien ne bouge, rien n'est dessiné.
    #[test]
    fn an_empty_charge_draws_nothing() {
        let mut glow = ChargeGlow::default();
        assert!(!glow.advance(0, 30, &GLOW));
        assert_eq!(glow, ChargeGlow::default());
    }

    /// Le manège tourne d'autant plus vite que la charge monte : 4 × a / b par appel.
    #[test]
    fn the_glow_speeds_up_with_the_charge() {
        let mut glow = ChargeGlow::default();
        assert!(glow.advance(15, 30, &GLOW));
        assert_eq!(glow.skeleton, Fx32::from_int(2));
        assert!(glow.advance(30, 30, &GLOW));
        assert_eq!(glow.skeleton, Fx32::from_int(6));
        // À pleine charge, la bombe passe la charge d'avant son plafond (31 sur 30) : un peu
        // plus de 4 images ; FX_Div arrondit 31 / 30 à 0x1089.
        assert!(glow.advance(31, 30, &GLOW));
        assert_eq!(glow.skeleton.raw(), 6 * 0x1000 + 4 * 0x1089);
    }

    /// Chaque horloge reboucle à 0 (pas au reste) quand elle atteint sa propre longueur.
    #[test]
    fn each_clock_wraps_to_zero_on_its_own_length() {
        let mut glow = ChargeGlow {
            material: Fx32::from_int(8),
            skeleton: Fx32::from_int(8),
        };
        assert!(glow.advance(1, 1, &GLOW));
        assert_eq!(glow.material, Fx32::ZERO);
        assert_eq!(glow.skeleton, Fx32::from_int(12));
    }

    fn at(x: i32) -> Vec3 {
        Vec3::from_raw([x, 0, 0])
    }

    const FOUR: EffectLengths = EffectLengths {
        kinds: [Some(4); 6],
        wall: Some(4),
        charge: ChargeLengths {
            material: 4,
            skeleton: 4,
        },
    };

    /// Un `GUN_FIRE` vit 4 pas : dessiné aux images 1, 2, 3 (la mise à jour passe avant le
    /// dessin), retiré au 4ᵉ.
    #[test]
    fn a_gun_fire_lives_four_steps() {
        let mut e = RoboEffects::default();
        assert!(e.spawn(EffectKind::GunFire, at(7), 0x1000));
        let mut frames = Vec::new();
        for _ in 0..4 {
            e.step(Vec3::ZERO, &FOUR);
            frames.extend(e.list.iter().map(|x| x.frame.raw() >> 12));
        }
        assert_eq!(frames, [1, 2, 3]);
        assert!(e.list.is_empty());
    }

    /// Le plus récent en tête ; la 16ᵉ naissance échoue.
    #[test]
    fn newest_first_and_fifteen_at_most() {
        let mut e = RoboEffects::default();
        for i in 0..15 {
            assert!(e.spawn(EffectKind::Hit, at(i), 0x1000));
        }
        assert!(!e.spawn(EffectKind::Hit, at(99), 0x1000));
        assert_eq!(e.list[0].position, at(14));
        assert_eq!(e.list[14].position, at(0));
    }

    /// L'image reboucle sur la longueur de l'animation ; `SB_OFF` suit le centre et prend
    /// l'échelle argument / 10.
    #[test]
    fn frames_wrap_and_soul_off_follows() {
        let mut e = RoboEffects::default();
        e.spawn(EffectKind::SoulOff, at(1), 0x32000);
        assert_eq!(e.list[0].scale.raw(), 0x5000);
        let lengths = EffectLengths {
            kinds: [None, None, None, None, None, Some(3)],
            wall: None,
            charge: ChargeLengths::default(),
        };
        let frames: Vec<i32> = (0..5)
            .map(|_| {
                e.step(at(42), &lengths);
                e.list[0].frame.raw() >> 12
            })
            .collect();
        assert_eq!(frames, [1, 2, 0, 1, 2]);
        assert_eq!(e.list[0].position, at(42));
    }

    /// Un seul `KABE_HIT` à la fois ; son image avance de 0,5.
    #[test]
    fn one_wall_hit_at_a_time() {
        let mut e = RoboEffects::default();
        assert!(e.spawn_wall(at(1), at(1)));
        assert!(!e.spawn_wall(at(2), at(1)));
        e.step(Vec3::ZERO, &FOUR);
        assert_eq!(e.wall.frame.raw(), 0x800);
        for _ in 0..7 {
            e.step(Vec3::ZERO, &FOUR);
        }
        assert_eq!(e.wall.life, 0);
        assert!(e.spawn_wall(at(2), at(1)));
    }
}
