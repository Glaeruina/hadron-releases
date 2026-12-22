//! L'IA de l'adversaire, celle du jeu (Phase 10).
//!
//! Image : un joueur invisible devant une seconde console. À chaque tour, il regarde la
//! situation, lance parfois un dé (le **générateur commun du combat**), puis appuie sur les
//! boutons d'une manette virtuelle. Il ne touche jamais au Robo autrement : ses boutons sont lus
//! comme ceux d'un joueur `[CRA][CONFIRMÉ EXP-060]` (H-069).
//!
//! En vrai : un [`Brain`] par adversaire, réglé par son [`Profile`] (la fiche
//! `perform/commander`, préparée par `hadron-assets`). [`Brain::think`] est appelé une fois par
//! tour, **avant** l'arbitre du lancement et ses dés (ils lisent le générateur tel que l'IA l'a
//! laissé, EXP-061). Selon l'état du Robo (`S + 2`, [`Situation`]), comme `AiBrainThinkStep`
//! (`0x021091BC`) :
//! - 0, avant le tir : la visée du canon ([`Brain::aim_cannon`], `AiLauncherAimPad`) ;
//! - 1, dans le dé en vol : rien ;
//! - 2, dans le dé ouvert : A au hasard ;
//! - 3, sorti : le combat, [`Brain::fight`] ([`combat`]), écrit décision par décision
//!   (sous-étape 10.4, palier 5).

pub mod charge;
pub mod combat;
pub mod maneuvers;
pub mod navigation;
pub mod senses;
pub mod steering;
pub mod threats;
pub mod waypoints;
pub mod weapons;

use hadron_fx::{Fx32, Vec3};

use crate::collision::CollisionWorld;
use crate::launch::{Barrel, Launcher, Stage};
use crate::{Buttons, Rand};

/// Les réglages d'un adversaire, tirés de sa fiche `perform/commander` (`docs/re/formats/
/// perform.md`) ; seuls ceux que le cerveau sait déjà employer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Profile {
    /// `+ 0x0AC` : la visée du canon (mode 0 à 5).
    pub aim_mode: i32,
    /// `+ 0x0B0` : non nul : la visée corrigée dans les 30 derniers tours du canon.
    pub aim_fix: i32,
    /// `+ 0x0B4` : 0 vise tout de suite ; 1 vise au hasard jusqu'aux 30 derniers tours ; 2
    /// n'agit pas avant eux ; ensuite, le mode.
    pub aim_wait: i32,
    /// `+ 0x344` : six pourcentages de réaction ; leur moyenne règle aussi A dans le dé.
    pub react_percent: [i32; 6],
    /// `+ 0x0B8` : bouger et sauter permis (0 : jamais ; ni saut ni croix).
    pub can_move: i32,
    /// `+ 0x280` : le pod (`AiDecidePodThrow`).
    pub pod: PodAi,
    /// `+ 0x218` : la bombe (`AiDecideBombThrow`).
    pub bomb: BombAi,
    /// `+ 0x12C` : le pistolet (`AiDecideGunShot`).
    pub gun: GunAi,
    /// `+ 0x0D0` : quatre règles de cinq octets signés pour toucher l'écran (la Fusion pure,
    /// `AiDecideFusionTouch`) : ses PV au plus ce pourcentage, ceux de l'autre au plus ce
    /// pourcentage, au moins ces secondes de combat, son attaque chargée toucherait, son tir
    /// toucherait ; 0 : sans condition ; une règle toute à 0 ne compte pas.
    pub fusion_rules: [[i8; 5]; 4],
    /// `+ 0x0C8` : l'attaque chargée permise (0 : jamais).
    pub can_charge: i32,
    /// `+ 0x39C` : le délai posé après une décision de l'attaque chargée.
    pub charge_delay: i32,
    /// `+ 0x3A4` : la chance (fx32) de l'attaque chargée, par classe du mouvement de l'autre.
    pub charge_chance: [i32; 6],
    /// `+ 0x35C`, `+ 0x360` : le saut au hasard, au sol (pas entre deux essais, chance fx32).
    pub random_jump: Chance,
    /// `+ 0x368`, `+ 0x36C` : le second appui en l'air pendant un saut (airdash).
    pub air_press: Chance,
    /// `+ 0x33C` : les pas avant le tir qui suit un saut d'esquive des balles (`+0x5EC`).
    pub shot_after_dodge: i32,
    /// `+ 0x340` : les pas entre deux réactions aux balles (`+0x6C`, `react_to_bullets`) et
    /// entre deux examens des menaces après l'une d'elles.
    pub threat_scan_steps: i32,
    /// `+ 0x0E4` : par mode, les trois distances de la note d'un repère (montée de la
    /// première à la deuxième, descente jusqu'à la troisième, [`waypoints::distance_score`]).
    pub waypoint_score: [[i32; 3]; 3],
    /// `+ 0x120` : par situation de Fusion, la pause de la navigation (0 : jamais).
    pub waypoint_pause: [i32; 3],
    /// `+ 0x108` : par mode, la pénalité d'un repère (fx32) : `[0]` si le rayon de l'**autre**
    /// Robo vers lui touche le décor, `[1]` sinon.
    pub waypoint_penalty: [[i32; 2]; 3],
    /// `+ 0x3A0` : le facteur de la portée de l'attaque chargée prédite (fx32 : le rayon de sa
    /// boule × ce facteur, [`charge::ChargeForecast::predict`]).
    pub charge_reach_factor: i32,
    /// `+ 0x0CC`, `+ 0x0CE` : le pourcentage des délais et des chances, au sol, puis pendant
    /// l'élan de transformation ([`combat::scale`]).
    pub scale_percent: [i16; 2],
    /// Les plafonds des délais des armes (`AiClampActionDelays`) : attaque chargée (`+ 0x398`),
    /// pistolet au sol et en l'air (`+ 0x12C`), bombe (`+ 0x218`), pod (`+ 0x280`).
    pub charge_delay_cap: i32,
    pub gun_delay_cap: [i32; 2],
    pub bomb_delay_cap: i32,
    pub pod_delay_cap: i32,
    /// `+ 0x374` : l'attaque en airdash (`AiAirdashAttackStep`).
    pub airdash: AirdashAi,
    /// `+ 0x38C` : la fuite (`AiEscapeManeuverStep`).
    pub escape: EscapeAi,
}

/// Un essai au hasard de la fiche : les pas entre deux essais, et la chance (pourcentage fx32,
/// `AiRandPercentFx`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Chance {
    pub steps: i32,
    pub chance: i32,
}

/// `commander + 0x0BC`, `+ 0x134` à `+ 0x217` : le pistolet. Les trois manières de tirer :
/// 0 au sol, 1 sauté (le tir qui suit un saut), 2 en l'air.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GunAi {
    /// `+ 0x0BC` : permis (0 : jamais).
    pub allowed: i32,
    /// `+ 0x134` : le délai reposé après une décision, au sol et en l'air (mode « diviser »).
    pub retry: [i32; 2],
    /// `+ 0x13C` : le tir sauté : la fraction de la hauteur du saut (8.8).
    pub jump_height: i32,
    /// `+ 0x140`, `+ 0x164` : par manière, la courbe de chance selon la distance de l'autre :
    /// trois distances et les chances en ces points (fx32), droite entre deux points.
    pub curve_distance: [[i32; 3]; 3],
    pub curve_chance: [[i32; 3]; 3],
    /// `+ 0x188`, `+ 0x1D0` : par manière, la chance (fx32) par classe du mouvement de
    /// l'autre, selon qu'une touche est prédite ou non.
    pub chance_hit: [[i32; 6]; 3],
    pub chance_miss: [[i32; 6]; 3],
}

/// `commander + 0x0C0`, `+ 0x21C` à `+ 0x27F` : la bombe.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BombAi {
    /// `+ 0x0C0` : permise (0 : jamais).
    pub allowed: i32,
    /// `+ 0x21C` : le délai reposé après une décision (mis à l'échelle, mode « diviser »).
    pub retry: i32,
    /// `+ 0x220` : la distance à plat de l'autre au-delà de laquelle il ne lance pas (fx32).
    pub max_distance: i32,
    /// `+ 0x224`, `+ 0x23C` : la chance (fx32) par classe du mouvement de l'autre, selon qu'il
    /// est en vue ou non.
    pub chance_seen: [i32; 6],
    pub chance_unseen: [i32; 6],
    /// `+ 0x254` : les poids des durées de charge, de 1 à 30 pas (octets signés).
    pub charge_weights: [i8; 30],
    /// `+ 0x274` : le mode de visée (0 : où va l'autre ; 1 : vers nous ; 2 : loin de nous ; 3, 4 :
    /// de biais).
    pub aim_mode: i32,
    /// `+ 0x278` : l'avance du point visé dans cette direction (fx32).
    pub aim_lead: i32,
    /// `+ 0x27C` : la charge minimale (pas).
    pub min_charge: i32,
}

/// `commander + 0x0C4`, `+ 0x284` à `+ 0x33B` : le pod.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PodAi {
    /// `+ 0x0C4` : permis (0 : jamais).
    pub allowed: i32,
    /// `+ 0x284` : le délai reposé après une décision (mis à l'échelle, mode « diviser »).
    pub retry: i32,
    /// `+ 0x288` : la distance à plat de l'autre au-delà de laquelle il ne lance pas (fx32).
    pub max_distance: i32,
    /// `+ 0x28C`, `+ 0x290` : le pas de côté : sa longueur (fx32) et deux angles (lus signés).
    pub strafe_length: i32,
    pub strafe_angles: [i16; 2],
    /// `+ 0x294`, `+ 0x2AC` : la chance (fx32) par classe du mouvement de l'autre, selon qu'un
    /// pas de côté est possible ou non.
    pub chance_seen: [i32; 6],
    pub chance_unseen: [i32; 6],
    /// `+ 0x2C4` : les poids des durées de charge, de 1 à 30 pas.
    pub charge_weights: [i32; 30],
}

/// `commander + 0x374` : l'attaque en airdash.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AirdashAi {
    /// 0 : jamais ; 1 : selon l'usure de l'autre (pas écrit) ; sinon, toujours.
    pub mode: i32,
    /// Les distances (fx32 brut) de l'autre entre lesquelles elle part.
    pub min_distance: i32,
    pub max_distance: i32,
    /// La distance de l'autre au-delà de laquelle A reste tenu (`+0x5E0`).
    pub param: i32,
    /// L'angle de la croix (0 : vers l'autre).
    pub angle: i16,
    /// Non nul : un tir suit (`+0x5E4` = 100).
    pub flag: i32,
}

/// `commander + 0x38C` : la fuite.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EscapeAi {
    /// 0 : jamais ; 1 : selon ce que fait l'autre (pas écrit) ; sinon, toujours.
    pub mode: i32,
    /// La distance (fx32 brut) de l'autre sous laquelle elle part.
    pub distance: i32,
    /// La distance de l'autre en deçà de laquelle la fuite continue en airdash (`+0x5E0`).
    pub param: i32,
}

impl Profile {
    /// La chance d'appuyer sur A dans le dé ouvert : la moitié de la moyenne des six
    /// pourcentages (`AiProfileAverage`, division arrondie vers 0, puis `asr #1`).
    pub fn die_chance(&self) -> i32 {
        let sum = self
            .react_percent
            .iter()
            .fold(0i32, |s, &p| s.wrapping_add(p));
        (sum / 6) >> 1
    }
}

/// Les bornes des visées sûres (`AiBrain + 0x6CC` à `+ 0x6D2`), cherchées une fois par
/// [`Brain::scan_safe_aim`] ; toutes nulles avant.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AimBounds {
    pub pitch_hi: i16,
    pub pitch_lo: i16,
    pub yaw_hi: i16,
    pub yaw_lo: i16,
}

/// Où en est le Robo de l'IA (`S + 2`), avec ce que le cerveau regarde.
pub enum Situation<'a> {
    /// 0 : avant le tir, devant son canon.
    Cannon {
        launcher: &'a Launcher,
        /// Son numéro de joueur (1 pour l'adversaire).
        player: usize,
        /// Les collisions de l'arène (les sols qui blessent) ; `None` : aucune.
        world: Option<&'a CollisionWorld>,
        /// Les boutons tenus par l'autre Robo (`S + 0x3AC0`), copiés en mode 4.
        other_held: Buttons,
    },
    /// 1 : dans le dé, en vol.
    Flying,
    /// 2 : dans le dé ouvert.
    InDie,
    /// 3 : sorti, il se bat.
    Fighting,
}

/// Les 9 positions de la croix du lancement (`0x02109C68`) : droite, gauche, haut, bas, puis
/// les diagonales, puis rien.
const AIM_PADS: [u16; 9] = [0x10, 0x20, 0x40, 0x80, 0x50, 0xA0, 0x90, 0x60, 0];

/// Les 30 derniers tours du canon : la visée y attend (`aim_wait`) et s'y corrige (`aim_fix`).
const LAST_TICKS: i32 = 0x1F;

/// Le cerveau d'un adversaire (`AiBrain`, `0x6F4` octets dans le jeu) ; seuls les champs
/// employés.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Brain {
    pub profile: Profile,
    /// `+ 0x6C0` : la case de la croix choisie (dans [`AIM_PADS`]).
    pub aim_index: usize,
    /// `+ 0x6C4` : les tours qu'il la garde encore.
    pub aim_hold: i32,
    pub bounds: AimBounds,
    /// Ses boutons du tour d'avant : le jeu relit `S + 0x20` (bit 0 = A), égal à eux dans les
    /// 834 tours relevés dans le dé (EXP-061).
    pub last_pad: Buttons,
    /// Ce qui sert au combat ([`Brain::fight`]).
    pub combat: combat::Combat,
}

impl Brain {
    /// Un cerveau neuf (`AiBrainsCreate` met tout à 0).
    pub fn new(profile: Profile) -> Self {
        Self {
            profile,
            aim_index: 0,
            aim_hold: 0,
            bounds: AimBounds::default(),
            last_pad: Buttons::NONE,
            combat: combat::Combat::default(),
        }
    }

    /// Un tour de réflexion : les boutons de sa manette virtuelle.
    pub fn think(&mut self, situation: Situation, rand: &mut Rand) -> Buttons {
        let pad = match situation {
            Situation::Cannon {
                launcher,
                player,
                world,
                other_held,
            } => Buttons::from_bits(self.aim_cannon(launcher, player, world, other_held, rand)),
            Situation::Flying | Situation::Fighting => Buttons::NONE,
            // A tenu au tour d'avant : il le relâche, sans tirage.
            Situation::InDie if self.last_pad.contains(Buttons::A) => Buttons::NONE,
            Situation::InDie if percent(rand, self.profile.die_chance()) => Buttons::A,
            Situation::InDie => Buttons::NONE,
        };
        self.last_pad = pad;
        pad
    }

    /// La croix qui vise le canon (`AiLauncherAimPad`, `0x021086E0`) : le mode du profil, les
    /// visées sûres, puis la correction de fin.
    fn aim_cannon(
        &mut self,
        launcher: &Launcher,
        player: usize,
        world: Option<&CollisionWorld>,
        other_held: Buttons,
        rand: &mut Rand,
    ) -> u16 {
        let other = player ^ 1;
        // Tours restants du canon (`u16` moins `u16`, comparé en signé).
        let remaining = i32::from(launcher.duration) - i32::from(launcher.ticks);
        let mut pad = 0;
        if self.profile.aim_wait == 0 || remaining < LAST_TICKS {
            match self.profile.aim_mode {
                0 => self.aim_index = 8,
                1 | 5 => pad = self.random_aim(rand),
                2 => {
                    if self.aim_hold < 1 {
                        // Vers le point de chute du dé adverse, à 12,0 près.
                        let near = Fx32::from_raw(0xC000);
                        let (mine, theirs) = (
                            landing(launcher, player, &launcher.barrels[player], false),
                            landing(launcher, other, &launcher.barrels[other], false),
                        );
                        if mine.x < theirs.x - near {
                            pad = 0x10;
                        } else if theirs.x + near < mine.x {
                            pad = 0x20;
                        }
                        if theirs.z + near < mine.z {
                            pad |= 0x40;
                        } else if mine.z < theirs.z - near {
                            pad |= 0x80;
                        }
                        self.match_index(pad);
                    } else {
                        pad = self.held_aim();
                    }
                }
                3 => {
                    if self.aim_hold < 1 {
                        // Selon la direction du canon adverse.
                        let dir = Launcher::direction(&launcher.barrels[other]);
                        pad = if dir.x.raw() < 1 { 0x10 } else { 0x20 };
                        pad |= if dir.z.raw() < 1 { 0x80 } else { 0x40 };
                        self.match_index(pad);
                    } else {
                        pad = self.held_aim();
                    }
                }
                4 => {
                    // La croix de l'autre joueur.
                    pad = other_held.bits() & 0xF0;
                    self.match_index(pad);
                }
                _ => {}
            }
        } else if self.profile.aim_wait == 1 {
            pad = self.random_aim(rand);
        } else if self.profile.aim_wait == 2 {
            return 0;
        }
        self.scan_safe_aim(launcher, player, world);
        if self.profile.aim_fix != 0 && self.profile.aim_mode != 4 && remaining < LAST_TICKS {
            pad = self.fix_aim(pad, &launcher.barrels[player]);
        }
        pad
    }

    /// Modes 1 et 5 : une case au hasard (`RandNext(9)`), gardée de 10 à 24 tours
    /// (`RandNext(15) + 10`).
    fn random_aim(&mut self, rand: &mut Rand) -> u16 {
        if self.aim_hold < 1 {
            self.aim_index = usize::from(rand.draw(9));
            self.aim_hold = i32::from(rand.draw(15)) + 10;
        }
        self.held_aim()
    }

    /// La case gardée, un tour de moins.
    fn held_aim(&mut self) -> u16 {
        self.aim_hold -= 1;
        AIM_PADS[self.aim_index]
    }

    /// La case de la croix `pad`, si elle est dans [`AIM_PADS`] (sinon la case ne change pas).
    fn match_index(&mut self, pad: u16) {
        if let Some(i) = AIM_PADS.iter().rposition(|&p| p == pad) {
            self.aim_index = i;
        }
    }

    /// Les visées sûres (`AiLauncherScanSafeAim`, `0x02108C64`), une fois, au stade 3 ou 4 du
    /// canon, dé posé : de 8 000, la visée monte (puis descend) par pas de 1 500 (haut-bas)
    /// ou de 1 000 (gauche-droite), l'autre restant à 8 000 ; la première dont le dé, tiré
    /// vite, retombe sur un sol qui blesse arrête la recherche, et la borne revient à mi-chemin
    /// de 8 000. Sans sol qui blesse : 17 500 et −1 500, 17 000 et −1 000.
    fn scan_safe_aim(
        &mut self,
        launcher: &Launcher,
        player: usize,
        world: Option<&CollisionWorld>,
    ) {
        let fresh = self.bounds == AimBounds::default();
        let die = launcher.dice[player].position;
        if !matches!(launcher.stage, Stage::Free | Stage::Cannon) || !fresh || die == Vec3::ZERO {
            return;
        }
        let base = launcher.barrels[player];
        // Le dé tiré avec cette visée retombe-t-il sur un sol qui blesse ? Un rayon vertical
        // de 256,0 à −256,0 au point de chute.
        let hurts = |pitch: i32, yaw: i32| {
            let Some(world) = world else { return false };
            let barrel = Barrel {
                pitch: pitch as u16,
                yaw: yaw as u16,
                ..base
            };
            let at = landing(launcher, player, &barrel, true);
            let (top, bottom) = (Fx32::from_raw(0x10_0000), Fx32::from_raw(-0x10_0000));
            world
                .cast_ray(Vec3::new(at.x, top, at.z), Vec3::new(at.x, bottom, at.z))
                .is_some_and(|hit| world.objects[hit.object].is_dmg())
        };
        const MID: i32 = 8000;
        // Haut-bas vers le haut, puis vers le bas ; la seconde moitié reprend la borne haute
        // (littéral : `8000 − pitch_hi`, comme le jeu).
        let mut hi = 0x445C;
        for a in (MID..16_000).step_by(1500) {
            if hurts(a, MID) {
                hi = a - 1500;
                hi -= (hi - MID) / 2;
                break;
            }
        }
        self.bounds.pitch_hi = hi as i16;
        let mut lo = -1500;
        for a in (0..=MID).rev().step_by(1500) {
            if hurts(a, MID) {
                lo = a + 1500 + (MID - hi) / 2;
                break;
            }
        }
        self.bounds.pitch_lo = lo as i16;
        let mut hi = 17_000;
        for a in (MID..16_000).step_by(1000) {
            if hurts(MID, a) {
                hi = a - 1000;
                hi -= (hi - MID) / 2;
                break;
            }
        }
        self.bounds.yaw_hi = hi as i16;
        let mut lo = -1000;
        for a in (0..=MID).rev().step_by(1000) {
            if hurts(MID, a) {
                lo = a + 1000;
                lo += (MID - lo) / 2;
                break;
            }
        }
        self.bounds.yaw_lo = lo as i16;
    }

    /// La correction de fin (`aim_fix`) : hors des bornes sûres, la croix ramène la visée (et
    /// la case passe à 8, « rien ») ; près d'une borne, elle n'appuie plus vers elle. La visée
    /// prévue ajoute 1 500 avec haut (`0x40`), retire 1 500 avec bas, et ne regarde gauche-droite
    /// (± 1 000) que sans haut ni bas : littéral, même si haut **baisse** la visée du canon.
    fn fix_aim(&mut self, mut pad: u16, barrel: &Barrel) -> u16 {
        let (pitch, yaw) = (i32::from(barrel.pitch as i16), i32::from(barrel.yaw as i16));
        let wrap = |v: i32| i32::from(v as i16);
        let (mut next_pitch, mut next_yaw) = (pitch, yaw);
        if pad & 0x40 != 0 {
            next_pitch = wrap(pitch + 1500);
        } else if pad & 0x80 != 0 {
            next_pitch = wrap(pitch - 1500);
        } else if pad & 0x10 != 0 {
            next_yaw = wrap(yaw + 1000);
        } else if pad & 0x20 != 0 {
            next_yaw = wrap(yaw - 1000);
        }
        let b = self.bounds;
        let (p_hi, p_lo, y_hi, y_lo) = (
            i32::from(b.pitch_hi),
            i32::from(b.pitch_lo),
            i32::from(b.yaw_hi),
            i32::from(b.yaw_lo),
        );
        if p_hi < pitch {
            pad = (pad | 0xC0) ^ 0x80;
            self.aim_index = 8;
        } else if p_hi < next_pitch {
            pad &= !0x80;
        } else if pitch < p_lo {
            pad = (pad | 0xC0) ^ 0x40;
            self.aim_index = 8;
        } else if next_pitch < p_lo {
            pad &= !0x40;
        }
        if y_hi < yaw {
            pad = (pad & !0x20) | 0x10;
            self.aim_index = 8;
        } else if y_hi < next_yaw {
            pad &= !0x20;
        } else if yaw < y_lo {
            pad = (pad & !0x10) | 0x20;
            self.aim_index = 8;
        } else if next_yaw < y_lo {
            pad &= !0x10;
        }
        pad
    }
}

/// Un tirage « sur 100 » (`AiRandPercent`, `0x021049BC`) : vrai si `1 + RandNext(100)` ne
/// dépasse pas `p`, borné à 0..100. Il tire même quand `p` vaut 0.
fn percent(rand: &mut Rand, p: i32) -> bool {
    let p = p.clamp(0, 100);
    // Le jeu : `1 + tirage <= p`.
    i32::from(rand.draw(100)) < p
}

/// `AiRandPercentFx` (`0x021049F8`) : la même chose avec un pourcentage fx32, borné à 0..100,0,
/// dont seule la partie entière compte.
fn percent_fx(rand: &mut Rand, p: i32) -> bool {
    let p = p.clamp(0, 0x64000) >> 12;
    i32::from(rand.draw(100)) < p
}

/// Où retomberait le dé du joueur `player` tiré avec la visée de `barrel`
/// (`CubePredictDieLanding`, `0x020EC5CC`) : `y` = 0,03 (`0x80`). Le nombre de tours de vol
/// `n` est le premier où `y₀ − n² × 0,134 + n × (4 × dir.y)` ne reste plus positif, plus un ;
/// puis le dé avance de `n × vitesse × 4` le long de la direction couchée (`dir.x`, `dir.z`),
/// vitesse 1,375 (`0x1600`), ou 2,5 (`0x2800`) pour la recherche des visées sûres (`fast`).
/// Produits arrondis (`+ 0x800 >> 12`).
fn landing(launcher: &Launcher, player: usize, barrel: &Barrel, fast: bool) -> Vec3 {
    let die = launcher.dice[player].position;
    let dir = Launcher::direction(barrel);
    let rise_speed = dir.y.mul_round(Fx32::from_raw(0x4000));
    let mut n: i32 = 0;
    loop {
        let fall =
            Fx32::from_raw(n.wrapping_mul(n).wrapping_mul(0x1000)).mul_round(Fx32::from_raw(0x226));
        let rise = rise_speed.mul_round(Fx32::from_raw(n << 12));
        let height = die
            .y
            .raw()
            .wrapping_sub(fall.raw())
            .wrapping_add(rise.raw());
        n += 1;
        if height <= 0 {
            break;
        }
    }
    let (x, z) = if Vec3::new(dir.x, Fx32::ZERO, dir.z).length() == Fx32::ZERO {
        (die.x, die.z)
    } else {
        let speed = if fast { 0x2800 } else { 0x1600 };
        let travel = Fx32::from_raw(n.wrapping_mul(speed)).mul_round(Fx32::from_raw(0x4000));
        (
            die.x + dir.x.mul_round(travel),
            die.z + dir.z.mul_round(travel),
        )
    };
    Vec3::new(x, Fx32::from_raw(0x80), z)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile() -> Profile {
        // cmd002 (TF_01) : visée au hasard, corrigée, tout de suite.
        Profile {
            aim_mode: 1,
            aim_fix: 1,
            aim_wait: 0,
            react_percent: [3, 0, 3, 3, 45, 0],
            ..Profile::default()
        }
    }

    #[test]
    fn die_chance_is_half_the_average() {
        // (3 + 0 + 3 + 3 + 45 + 0) / 6 = 9, puis 9 >> 1 = 4.
        assert_eq!(profile().die_chance(), 4);
    }

    #[test]
    fn a_held_in_the_die_is_released_without_a_draw() {
        let mut brain = Brain::new(profile());
        brain.last_pad = Buttons::A;
        let mut rand = Rand::from_seed(1234);
        assert_eq!(brain.think(Situation::InDie, &mut rand), Buttons::NONE);
        assert_eq!(rand, Rand::from_seed(1234), "aucun tirage");
    }

    #[test]
    fn fix_pushes_back_inside_the_bounds() {
        // Bornes nulles (recherche pas encore faite) et canon à 8 000 : la visée dépasse les
        // deux bornes hautes ; la croix ramène vers le haut (0x40) et la droite (0x10), comme
        // les 0x50 relevés pendant l'intro (EXP-061).
        let mut brain = Brain::new(profile());
        let barrel = Launcher::new([Fx32::ONE; 2]).barrels[1];
        assert_eq!(brain.fix_aim(0, &barrel), 0x50);
        assert_eq!(brain.aim_index, 8);
    }
}
