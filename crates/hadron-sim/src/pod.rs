//! Le pod (Phase 8, sous-étape 2, EXP-030). Écrit à partir du code lu (`objdump`, rien de
//! copié) et vérifié contre les relevés de `tools/bizhawk-lua/pod_trace.lua`.
//!
//! Image : un petit aéroglisseur téléguidé. On le lâche (L) : il prend un court **élan**
//! tout droit, puis **flotte** à hauteur fixe au-dessus du sol, comme posé sur un ressort
//! amorti, et **tourne** doucement vers l'adversaire ; quand il l'a en face et assez près, il
//! **fonce** ; il **glisse** (ou rebondit) le long des murs ; il **explose** quand il frôle
//! l'adversaire, quand sa vie est finie, ou quand il n'y a plus de sol dessous. L'explosion est
//! celle des bombes (même code, même forme de fiche).
//!
//! Deux fonctions du jeu, deux méthodes ici :
//! - [`Pod::launch`] : le lancer (`LaunchPod`, `0x020F1950`), appelé par le Robo pendant son
//!   pas ;
//! - [`Pod::step`] : le pas du pod (`UpdatePod`, `0x020F20A0`), appelé par la boucle du combat
//!   après le Robo et sa bombe.
//!
//! L'objet pod du jeu est en `S + 0x3428` `[CRA][CONFIRMÉ EXP-030]` : un en-tête, puis trois
//! **cases** de `0xF0` octets à partir de `+0x1B0`. On garde leurs champs un pour un, avec leur
//! taille, pour comparer au bit près avec les relevés.
//!
//! Pas écrit (côté Robo, son ou dessin) : sons 28, 29 et 30, `0x020471CC`, drapeau
//! `[Robo + 0x750] |= 0x800`, `0x020EBF5C`, `0x020E4FAC` à la fin d'un lancer ; le vecteur
//! `+0x0C` de l'en-tête (écrit hors du pod).

use hadron_fx::{Angle, Fx32, Vec3};

use crate::bomb::{Blast, BlastParams, Sphere, Victims, blast_step, div_int};
use crate::camera::angle_between;
use crate::collision::CollisionWorld;
use crate::hit::HitParams;
use crate::sound::RoboSound;

/// Nombre de cases de l'objet pod (boucles de `LaunchPod` et `UpdatePod` : `< 3`).
pub const POD_SLOTS: usize = 3;

/// Le genre des coups de pod (`0x020EA2A4`, 1ᵉʳ argument sur la pile : 4) `[CRA]`.
const POD_KIND: i16 = 4;

/// Le facteur 8.8 « 100 % » (256) des facteurs de charge.
const FULL: i32 = 0x100;

/// La verticale, `(0, 1, 0)`.
const UP_Y: Vec3 = Vec3::new(Fx32::ZERO, Fx32::ONE, Fx32::ZERO);

/// 5,0 (`0x5000`) : le fil à plomb part de 5 au-dessus du pod, et le pod flotte à 5 au-dessus
/// du sol, plus la hauteur de la fiche.
const FIVE: Fx32 = Fx32::from_int(5);

/// Le fil à plomb descend jusqu'à 256,0 sous le pod (`0x100000`).
const PLUMB_DEPTH: Fx32 = Fx32::from_int(256);

/// L'amortissement du ressort vertical : `0xD00` = 0,8125.
const DAMPING: Fx32 = Fx32::from_raw(0xD00);

/// Le pas d'écart avec le mur après un contact (`VEC_MultAdd` avec `f` = 16, soit 16/4096).
const WALL_NUDGE: Fx32 = Fx32::from_raw(16);

/// Âge au-delà duquel le pod vire et rebondit (`âge > 3`).
const STEADY_AGE: u16 = 3;

// ---- Réglages ------------------------------------------------------------------------------

/// Les réglages d'un pod, traduits de la fiche `pod` (`hadron_formats::Pod`). Les paires
/// `[_; 2]` se lisent `[sol, air]` (lancer) ou `[lent, rapide]` (croisière).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct PodParams {
    /// Pods en vol au plus (`0x0A0`).
    pub max_in_flight: u16,
    /// La saleté que chaque lancer ajoute au pod (fiche `+0x2E`, `SoilRobo` genre 4, à la fin
    /// de `LaunchPod`).
    pub soil: u16,
    /// Pods par lancer (`0x0A2`).
    pub per_launch: u16,
    /// Ouverture de l'éventail (`0x0A4`).
    pub fan: u16,
    /// Vie en croisière, en pas (`0x0A6`).
    pub life: i16,
    /// Cylindre de la fusée : rayon à plat (`0x0A8`) et demi-hauteur (`0x0AC`).
    pub fuse_radius: Fx32,
    pub fuse_half_height: Fx32,
    /// Angle de départ d'un pod seul, ou du premier de l'éventail (`0x0B0`, `0x0B2`).
    pub first_angle: [u16; 2],
    /// Angle du dernier pod de l'éventail (`0x0B4`, `0x0B6`).
    pub last_angle: [u16; 2],
    /// Demi-tour de plus pour les pods du milieu (`0x0B8`).
    pub middle_turn: u16,
    /// Le mode rapide est permis (`0x0BC` non nul).
    pub fast_allowed: bool,
    /// Virage maximal par pas (`0x0C0`).
    pub turn: u16,
    /// Vitesse en croisière (`0x0C4`, `0x0C8`).
    pub speed: [Fx32; 2],
    /// Hauteur visée au-dessus du sol, en plus de 5,0 (`0x0CC`, `0x0D0`).
    pub hover: [Fx32; 2],
    /// Angle maximal avec l'adversaire pour le mode rapide (`0x0D4`).
    pub fast_angle: u16,
    /// Pause en entrant en mode rapide, en pas (`0x0D6`).
    pub fast_pause: u16,
    /// Distance à plat du mode rapide (`0x0D8`).
    pub fast_distance: Fx32,
    /// Inclinaison de la vitesse d'élan (`0x0DC`, `0x0DE`).
    pub tilt: [u16; 2],
    /// Pas d'élan (`0x0E0`, `0x0E2`).
    pub lead_steps: [u16; 2],
    /// Vitesse d'élan (`0x0E4`, `0x0E8`).
    pub lead_speed: [Fx32; 2],
    /// Rebond sur les murs au lieu du glissement (`0x0EC` non nul).
    pub bounce: bool,
    /// Rayon de la bulle contre le décor (`0x0F0`).
    pub bubble: Fx32,
    /// Le pod se charge (`0x0F4` non nul) : L tenu remplit la charge, le geste part au
    /// relâchement (côté Robo, EXP-030).
    pub charge: bool,
    /// Pas de charge (`0x0F6`) ; facteurs des dégâts et de la taille à pleine charge (`0x0F8`,
    /// `0x0FA`).
    pub charge_steps: u16,
    pub charged_damage: u16,
    pub charged_size: u16,
    /// Le type des coups (`0x0FF`).
    pub class: u8,
    /// L'explosion (`0x100`) et la fiche du coup (`0x114`).
    pub blast: BlastParams,
    pub hit: HitParams,
}

// ---- L'objet pod ---------------------------------------------------------------------------

/// L'état d'une case (`case + 0x00`) `[CRA][CONFIRMÉ EXP-030]` (relevé 2).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum PodState {
    /// 0 : libre.
    #[default]
    Free,
    /// 1 : en vol (élan, puis croisière).
    Flying,
    /// 2 : explosion.
    Blasting,
}

impl PodState {
    /// Depuis la valeur du jeu (`None` pour une valeur inconnue).
    pub fn from_raw(raw: u8) -> Option<PodState> {
        Some(match raw {
            0 => PodState::Free,
            1 => PodState::Flying,
            2 => PodState::Blasting,
            _ => return None,
        })
    }
}

/// Une case de pod (`0xF0` octets à partir de `pod + 0x1B0`), champ pour champ.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct PodSlot {
    /// `+0x00` : état.
    pub state: PodState,
    /// `+0x01` : numéro de la case.
    pub index: u8,
    /// `+0x03` : mode rapide.
    pub fast: bool,
    /// `+0x04` : pas de pause restants.
    pub pause: u8,
    /// `+0x05` : pas d'élan restants.
    pub lead: u8,
    /// `+0x06` : marque du lancer (`(pods en vol << 5) & 0x60 | lancers & 0x7F`) ; rôle
    /// `[INCONNU]` (jamais relue dans le code du pod).
    pub mark: u16,
    /// `+0x08` : facteur des dégâts, 8.8.
    pub damage_scale: u16,
    /// `+0x0A` : facteur de taille de l'explosion, 8.8.
    pub size: u16,
    /// `+0x0C` : vie restante.
    pub life: i16,
    /// `+0x0E` : âge, en pas (remis à 0 par un mur).
    pub age: u16,
    /// `+0x10` : position.
    pub position: Vec3,
    /// `+0x1C` : vitesse.
    pub velocity: Vec3,
    /// `+0x28` : direction (unitaire).
    pub direction: Vec3,
    /// `+0x34` : l'explosion.
    pub blast: Blast,
}

/// L'objet pod (`S + 0x3428`) : les champs de l'en-tête que le pod écrit, puis les cases.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Pod {
    /// `+0x00` : pods en vol.
    pub in_flight: u8,
    /// `+0x04` : lancers depuis le début (modulo 32).
    pub launches: u8,
    /// `+0x08` : charge.
    pub charge: u16,
    /// `+0x18` : la croix gardée par le Robo à l'entrée du geste (écrite hors du pod) ; le
    /// lancer part dans sa direction si elle n'est pas nulle (EXP-030).
    pub aim: Vec3,
    /// `+0x24` : direction reçue au dernier lancer.
    pub last_direction: Vec3,
    /// `+0x1B0` : les cases.
    pub slots: [PodSlot; POD_SLOTS],
}

/// Ce que le pod lit hors de lui pendant un pas : les deux Robos tels que `GetHitSphere`
/// (`0x020E5104`) les rend : le lanceur (`[pod + 0x38]`) et l'adversaire (`[pod + 0x3C]`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PodSurroundings {
    pub own: Sphere,
    pub foe: Sphere,
}

/// Le facteur 8.8 d'un pod selon la charge (`0x020F1A38`–`0x020F1A7C`) :
/// `(pleine − 256) × charge / pas + 256`, gardé sur 16 bits.
fn charge_factor(full: u16, charge: u16, steps: u16) -> u16 {
    let span = (i32::from(full) - FULL).wrapping_mul(i32::from(charge));
    (div_int(span, i32::from(steps)) + FULL) as u16
}

impl Pod {
    /// Un pas de charge, L tenu (`0x020F5FEC`–`0x020F6030`, côté Robo) `[CRA][CONFIRMÉ
    /// EXP-030]` (film `pickup_pod_charge`) : la charge repart de 0 si L vient d'être appuyé
    /// (`restart`), monte d'un cran, et ne dépasse pas `charge_steps`.
    pub fn charge_step(&mut self, restart: bool, params: &PodParams) {
        if restart {
            self.charge = 0;
        }
        self.charge = self.charge.wrapping_add(1).min(params.charge_steps);
    }

    /// Le Robo entre dans le geste (`0x020F6094`, `0x020F635C`–`0x020F6384`) : il garde sa
    /// croix ; un pod sans charge voit aussi sa charge remise à 0.
    pub fn ready(&mut self, cross: Vec3, reset_charge: bool) {
        if reset_charge {
            self.charge = 0;
        }
        self.aim = cross;
    }

    /// L'objet tel qu'il est dans la mémoire du jeu (petit-boutiste, `b` commençant en
    /// `S + 0x3428`), pour les relevés : chaque champ lu à son décalage.
    pub fn from_memory(b: &[u8]) -> Pod {
        let u16_at = |o: usize| u16::from_le_bytes([b[o], b[o + 1]]);
        let i32_at = |o: usize| i32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]);
        let vec_at = |o: usize| Vec3::from_raw([i32_at(o), i32_at(o + 4), i32_at(o + 8)]);
        let slot = |o: usize| PodSlot {
            state: PodState::from_raw(b[o]).expect("état de case connu"),
            index: b[o + 1],
            fast: b[o + 3] != 0,
            pause: b[o + 4],
            lead: b[o + 5],
            mark: u16_at(o + 6),
            damage_scale: u16_at(o + 8),
            size: u16_at(o + 0xA),
            life: u16_at(o + 0xC) as i16,
            age: u16_at(o + 0xE),
            position: vec_at(o + 0x10),
            velocity: vec_at(o + 0x1C),
            direction: vec_at(o + 0x28),
            blast: Blast::from_memory(&b[o + 0x34..]),
        };
        Pod {
            in_flight: b[0],
            launches: b[4],
            charge: u16_at(8),
            aim: vec_at(0x18),
            last_direction: vec_at(0x24),
            slots: std::array::from_fn(|i| slot(0x1B0 + 0xF0 * i)),
        }
    }

    /// Le lancer (`LaunchPod`, `0x020F1950`) `[CRA]` (code lu ; un pod au sol
    /// `[CONFIRMÉ EXP-030]`, relevé 2). Rend `false` si le lancer est refusé (trop de pods en
    /// vol).
    ///
    /// - `direction` : la direction donnée par le Robo (sa face, mise à plat ?) ;
    /// - `air` : le Robo est en l'air (choisit les réglages « air ») ;
    /// - `own_center` : le centre du lanceur (`0x020E5068`), d'où partent les pods.
    pub fn launch(
        &mut self,
        params: &PodParams,
        direction: Vec3,
        air: bool,
        own_center: Vec3,
        sounds: &mut Vec<RoboSound>,
    ) -> bool {
        if u16::from(self.in_flight) >= params.max_in_flight {
            return false;
        }
        let a = usize::from(air);
        let count = i32::from(params.per_launch);
        let fan = i32::from(params.fan);
        for k in 0..count {
            // La première case libre ; aucune : fin du lancer.
            let Some(i) = self.slots.iter().position(|s| s.state == PodState::Free) else {
                break;
            };
            let mark =
                ((u16::from(self.in_flight) << 5) & 0x60) | (u16::from(self.launches) & 0x7F);
            let slot = &mut self.slots[i];
            slot.state = PodState::Flying;
            slot.index = i as u8;
            slot.life = params.life;
            slot.age = 0;
            slot.size = charge_factor(params.charged_size, self.charge, params.charge_steps);
            slot.damage_scale =
                charge_factor(params.charged_damage, self.charge, params.charge_steps);
            slot.mark = mark;
            self.in_flight = self.in_flight.wrapping_add(1);
            slot.position = own_center;
            // La direction reçue, à plat, unitaire.
            let mut flat = direction;
            flat.y = Fx32::ZERO;
            slot.direction = flat.normalize_or_up();
            slot.fast = false;
            slot.pause = 0;
            // L'éventail : la direction tourne autour de la verticale selon le rang `k`.
            let fan_angle = if fan > 0x8000 {
                // Grande ouverture : premier à `a/2`, deuxième derrière, troisième à `−a/2`.
                match k {
                    0 => Some(div_int(fan, 2)),
                    1 => Some(0x8000),
                    2 => Some(div_int(-fan, 2)),
                    // Plus de 3 pods : jamais (3 cases) ; le jeu garderait un vieux registre.
                    _ => None,
                }
            } else if count == 2 {
                Some(div_int(fan, 2) - fan * k)
            } else if count == 3 {
                Some(div_int(fan, 2) * (1 - k))
            } else {
                None
            };
            if let Some(angle) = fan_angle {
                slot.direction = slot.direction.rotate_y(Angle::from_raw(angle as u16));
            }
            // La vitesse d'élan : la direction inclinée vers le haut (autour de « direction ×
            // verticale »), unitaire, × la vitesse d'élan.
            let axis = slot.direction.cross(UP_Y);
            let tilted = slot
                .direction
                .rotate_axis(axis, Angle::from_raw(params.tilt[a]))
                .unwrap_or(slot.direction);
            slot.velocity = tilted.normalize_or_up().scale(params.lead_speed[a]);
            slot.lead = params.lead_steps[a] as u8;
            // La direction de croisière : celle reçue (sans la mettre à plat), unitaire, puis
            // tournée de `−θ`.
            let theta = if count > 1 {
                let span = i32::from(params.first_angle[a].wrapping_sub(params.last_angle[a]));
                let mut t = div_int(span * k, count - 1) as u16;
                if k != 0 && k != count - 1 {
                    t = t.wrapping_add(params.middle_turn << 15);
                }
                t.wrapping_add(params.last_angle[a])
            } else {
                params.first_angle[a]
            };
            slot.direction = direction
                .normalize_or_up()
                .rotate_y(Angle::from_raw(theta.wrapping_neg()));
        }
        // Le son du lancer, une fois (`0x020F1D98`).
        sounds.push(RoboSound::PodFire);
        self.charge = 0;
        self.last_direction = direction;
        self.launches = self.launches.wrapping_add(1) & 31;
        true
    }

    /// Le pas du pod (`UpdatePod`, `0x020F20A0`) `[CRA]` (code lu ; vol au sol en ligne
    /// droite, fusée et explosion `[CONFIRMÉ EXP-030]`, relevé 2) : chaque case, dans l'ordre.
    pub fn step(
        &mut self,
        params: &PodParams,
        around: &PodSurroundings,
        world: &CollisionWorld,
        victims: &mut Victims<'_>,
        sounds: &mut Vec<RoboSound>,
    ) {
        for slot in &mut self.slots {
            match slot.state {
                PodState::Free => {}
                PodState::Flying => fly(slot, params, around, world, sounds),
                PodState::Blasting => {
                    if slot.blast.active {
                        // Le son de l'explosion, à chaque boule née (`0x020F28A4`).
                        let born = blast_step(
                            &mut slot.blast,
                            &params.blast,
                            slot.size,
                            slot.damage_scale,
                            params.class,
                            &params.hit,
                            POD_KIND,
                            around.own,
                            around.foe,
                            victims,
                        );
                        if born {
                            sounds.push(RoboSound::Pod1);
                        }
                    } else {
                        // L'explosion est finie : la case se libère.
                        slot.state = PodState::Free;
                        self.in_flight = self.in_flight.wrapping_sub(1);
                    }
                }
            }
        }
    }
}

/// Le pod explose : état 2, vitesse verticale nulle, explosion préparée à sa position avec sa
/// vitesse (`0x020EA770`).
fn explode(slot: &mut PodSlot) {
    slot.state = PodState::Blasting;
    slot.velocity.y = Fx32::ZERO;
    slot.blast.start(slot.position, slot.velocity);
}

/// La fusée de proximité : un cylindre debout autour du centre de l'adversaire. À plat, les
/// carrés sont comparés (chaque carré arrondi à part, somme sur 32 bits) ; en hauteur, l'écart
/// absolu `[CRA][CONFIRMÉ EXP-030]` (relevé 2 : rayon 10,0).
fn fuse_reached(position: Vec3, foe: Vec3, params: &PodParams) -> bool {
    let p = position - foe;
    let flat = Fx32::from_raw((p.x * p.x).raw().wrapping_add((p.z * p.z).raw()));
    flat < params.fuse_radius * params.fuse_radius && p.y.wrapping_abs() < params.fuse_half_height
}

/// Un pas en vol (état 1), `0x020F2134`–`0x020F283C`.
fn fly(
    slot: &mut PodSlot,
    params: &PodParams,
    around: &PodSurroundings,
    world: &CollisionWorld,
    sounds: &mut Vec<RoboSound>,
) {
    // Le mode du début du pas choisit la vitesse et la hauteur (d'où un pas de retard).
    let m = usize::from(slot.fast);
    let before = slot.position;
    let foe = around.foe.center;

    if slot.lead == 0 {
        // ---- Croisière ----
        // Vers l'adversaire, à plat.
        let mut to_foe = foe - slot.position;
        to_foe.y = Fx32::ZERO;
        // Mode rapide : assez près, et l'adversaire à moins de `fast_angle` de la direction.
        if params.fast_allowed
            && to_foe.length() < params.fast_distance
            && angle_between(to_foe, slot.direction).raw() < params.fast_angle
        {
            if !slot.fast {
                slot.pause = params.fast_pause as u8;
            }
            slot.fast = true;
        } else {
            slot.fast = false;
        }
        // Le virage : vers l'adversaire, au plus `turn` par pas, dans le sens donné par le
        // produit vectoriel ; seulement après 3 pas d'âge.
        let mut heading = slot.direction;
        heading.y = Fx32::ZERO;
        if heading.is_nonzero() {
            let side = to_foe.cross(heading);
            let sign: i32 = if side.y < Fx32::ZERO { 1 } else { -1 };
            if slot.age > STEADY_AGE {
                let gap = i32::from(angle_between(to_foe, heading).raw());
                let step = gap.min(i32::from(params.turn));
                let rotation = Angle::from_raw(step.wrapping_mul(sign) as u16);
                slot.direction = slot.direction.rotate_y(rotation);
            }
        }
        slot.direction = slot.direction.normalize_or_up();
        // La vitesse : à plat seulement (la hauteur est au ressort) ; nulle pendant une pause.
        if slot.pause == 0 {
            let v = slot.direction.scale(params.speed[m]);
            slot.velocity.x = v.x;
            slot.velocity.z = v.z;
        } else {
            slot.pause -= 1;
            slot.velocity = Vec3::ZERO;
        }
        slot.position += slot.velocity;
        if fuse_reached(slot.position, foe, params) {
            explode(slot);
        }
        // La vie : à 0, le pod explose (même s'il vient d'exploser).
        slot.life = slot.life.wrapping_sub(1);
        if slot.life == 0 {
            explode(slot);
        }
    } else {
        // ---- Élan : tout droit ----
        slot.position += slot.velocity;
        slot.lead -= 1;
        if fuse_reached(slot.position, foe, params) {
            explode(slot);
        }
    }

    // ---- Murs : la bulle, de l'ancienne position (à la nouvelle hauteur) à la nouvelle ----
    let after = slot.position;
    let from = Vec3::new(before.x, after.y, before.z);
    if let Some(hit) = world.sweep_sphere(from, after, params.bubble)
        && slot.velocity.dot(hit.normal) < Fx32::ZERO
    {
        // Contre le mur, un cheveu devant, à la hauteur d'avant le pas.
        slot.position = Vec3::mul_add(WALL_NUDGE, hit.normal, hit.center);
        slot.position.y = before.y;
        if slot.age > STEADY_AGE {
            // Le son du choc, si le pod va assez de face contre le mur (`0x020F262C`).
            if slot.direction.dot(hit.normal).raw() < -0x800 {
                sounds.push(RoboSound::PodHitWall);
            }
            slot.age = 0;
            // Glisser (on retire la part vers le mur) ou rebondir (on l'inverse).
            let r = if params.bounce { 2 } else { 1 };
            let push = |v: Vec3| {
                let f = Fx32::from_raw(v.dot(hit.normal).raw().wrapping_neg().wrapping_mul(r));
                Vec3::mul_add(f, hit.normal, v)
            };
            slot.velocity = push(slot.velocity);
            slot.direction = push(slot.direction);
            slot.direction.y = Fx32::ZERO;
            slot.direction = slot.direction.normalize_or_up();
        }
    }
    slot.age = slot.age.wrapping_add(1);

    // ---- Sol : un fil à plomb de 5 au-dessus à 256 en dessous ----
    let at = slot.position;
    let top = Vec3::new(at.x, at.y + FIVE, at.z);
    let bottom = Vec3::new(at.x, at.y - PLUMB_DEPTH, at.z);
    let Some(ground) = world.cast_ray(top, bottom) else {
        // Plus de sol : le pod explose.
        explode(slot);
        return;
    };
    if ground.distance < FIVE {
        // Le sol est au-dessus du pod : on l'y remet, 5 au-dessus.
        if slot.lead == 0 {
            slot.position = ground.point;
            slot.position.y += FIVE;
        }
        slot.velocity.y = Fx32::ZERO;
        slot.position.y = ground.point.y + FIVE;
    }
    if slot.lead == 0 {
        // Le ressort : la vitesse verticale reçoit 1/16 de l'écart à la hauteur visée
        // (arrondi), puis est amortie (× 0,8125, arrondi) `[CRA][CONFIRMÉ EXP-030]`.
        let target = ground.point.y + params.hover[m] + FIVE;
        let gap = i64::from((target - slot.position.y).raw());
        let pull = (((gap << 8) + 0x800) >> 12) as i32;
        slot.velocity.y = Fx32::from_raw(slot.velocity.y.raw().wrapping_add(pull)) * DAMPING;
    }
}
