//! La réaction d'un Robo touché (EXP-022) : sursaut, usure, DOWN (le relevé : palier 4).
//! Référence : `docs/experiments/EXP-022-reaction.md`.
//!
//! Image : la boîte aux lettres (`crate::hit`) apporte la facture du coup. En l'ouvrant, le
//! Robo touché :
//! 1. paie ses PV ;
//! 2. verse le coup dans son **seau d'usure** (`S + 0x28`), un seau percé qui perd 2 par pas ;
//! 3. si le seau ne déborde pas, il **sursaute** : un petit recul, et quelques pas sans
//!    commandes ; s'il déborde, c'est le **DOWN** : projeté en arrière et vers le haut, puis
//!    couché au sol un moment.
//!
//! À terre, un coup coûte moins cher (`body + 0x190`) et **relance** la projection, sans
//! rallonger le temps au sol. Pendant quelques pas après s'être relevé, le Robo est
//! **invulnérable** (`S + 9`) : la boîte est jetée sans être lue.
//!
//! Ce module ne déplace pas le Robo : il décide. Le déplacement (le recul, la gravité, le sol)
//! est fait par `crate::walk::Mover`, dans l'ordre d'`UpdateRobo`.

use hadron_fx::{Angle, Fx32, Vec3};

use crate::Buttons;
use crate::combo::{Combo, MARK_HIT};
use crate::hit::{Mailbox, damage};

/// Les réglages de la réaction d'un Robo, lus dans sa fiche `body` (`[objet + 0x6C]`), dans
/// son objet et dans `cmn001` (`r7` d'`UpdateRobo`). `[CRA]` code lu (EXP-022) ; valeurs de
/// `SP_05` `[CONFIRMÉ EXP-022]` (relevé 1, lignes `F` et `M`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ReactParams {
    /// Taille du seau d'usure (`body + 0x184`, lu signé) : au-delà, DOWN. `SP_05` : 1 000.
    pub endurance: i16,
    /// Défense effective (`u16 [objet + 0x7A4]`, EXP-007). `SP_05` propre : 256.
    pub defense: u16,
    /// Multiplicateur 8.8 des reculs (`body + 0x188`). `SP_05` : 256.
    pub recoil: i16,
    /// Multiplicateur 8.8 de la durée du sursaut (`body + 0x18A`). `SP_05` : 256.
    pub stun_time: i16,
    /// Durée du DOWN, en pas (`body + 0x18C`). `SP_05` : 75.
    pub down_time: i16,
    /// Multiplicateurs 8.8 des dégâts reçus à terre, par genre de coup (`body + 0x190`,
    /// `[genre − 2]`). Le genre 6 (lave) lit une case **au-delà** de la table : `body + 0x198`,
    /// qui est aussi `power[0]` (multiplicateur d'attaque au pistolet) `[CRA]` code lu
    /// (`0x020F88B0`–`0x020F88D0`), jamais relevé.
    pub down_damage: [i16; 5],
    /// Durée du DOWN d'un coup de genre 6 (`cmn001 + 0x3C` : 30).
    pub long_down_time: i16,
    /// Pas d'invulnérabilité après un DOWN (`cmn001 + 0x000` : 60).
    pub guard_time: i16,
    /// `body + 0x1FA` = 1 : ni usure ni sursaut `[HYPOTHÈSE, hors d'atteinte : valeur jamais relevée]` (jamais vu ; `SP_05` : 8) ; ni
    /// coup de lave (`0x020F8D60`, `0x020F9658` : le drapeau `dmg` n'est pas lu).
    pub steady: bool,
    /// Le coup de lave (`cmn001 + 0x36..0x3B`), voir [`Mailbox::lava`].
    pub lava: LavaHit,
}

/// Le coup de lave, tel que `cmn001` le donne (`+0x36`, `+0x38`, `+0x3A`) `[CRA][CONFIRMÉ
/// EXP-036]` (relevé 16 : 24 576, 0, 100).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct LavaHit {
    /// Force de la projection (fx32 lu sur 16 bits signés), boîte `+0x28`.
    pub launch: i16,
    /// Recopié en `+0x2E` de la boîte.
    pub weight: i16,
    /// Dégâts bruts, ajoutés en `+0x18`.
    pub damage: i16,
}

/// Un décompte : `left` pas restants (`S + 0x24`) sur `total` (`S + 0x22`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Timer {
    pub left: i16,
    pub total: i16,
}

/// Le DOWN (`S + 4` = 10, ou 11 pour un coup de genre 6).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Down {
    /// Pas restants au sol (`S + 0x24`) et repère (`S + 0x22`) : en l'air, le jeu recopie le
    /// restant dans le repère à chaque pas ; au sol, le repère ne bouge plus.
    pub timer: Timer,
    /// `s8 S + 8` : la projection a été arrêtée net par un mur (une seule fois par
    /// projection : une relance remet ce drapeau à 0).
    pub stopped: bool,
    /// Variante `S + 4` = 11 (coup de genre 6) `[INCONNU]` : jamais vue.
    pub long: bool,
}

/// Ce que le Robo fait en ce moment à cause d'un coup (`S + 4` = 9 à 12).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Reaction {
    /// Le sursaut (`S + 4` = 9).
    Flinch(Timer),
    /// Projeté, puis couché (`S + 4` = 10 ou 11).
    Down(Down),
    /// Le relevé (`S + 4` = 12) : 15 pas, puis l'état normal (palier 4).
    GetUp(Timer),
}

impl Reaction {
    /// La valeur de `S + 4`.
    pub fn state(self) -> i8 {
        match self {
            Reaction::Flinch(_) => 9,
            Reaction::Down(d) if d.long => 11,
            Reaction::Down(_) => 10,
            Reaction::GetUp(_) => 12,
        }
    }

    /// Le décompte en cours (`S + 0x24` restants, `S + 0x22` repère).
    pub fn timer(self) -> Timer {
        match self {
            Reaction::Flinch(t) | Reaction::GetUp(t) => t,
            Reaction::Down(d) => d.timer,
        }
    }
}

/// Pas du relevé (constante du code, `0x020F7FC0`).
pub const GET_UP_STEPS: i16 = 15;

/// Ce qu'un Robo garde de ses combats d'un pas à l'autre.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Health {
    /// PV (`S + 0x34`).
    pub hp: i32,
    /// Le seau d'usure (`s16 S + 0x28`) ; −1 marque un DOWN décidé pendant ce pas.
    pub wear: i16,
    /// Pas d'invulnérabilité restants (`s8 S + 9`).
    pub guard: i8,
    /// `s8 S + 7` : le dernier recul allait contre le regard (coup reçu « de face »). Il choisit
    /// l'animation de la réaction.
    pub from_front: bool,
    /// Nombre de DOWN subis (`S + 0x58`).
    pub downs: i32,
    /// Les boutons tenus au dernier pas où le Robo couché pouvait marteler (`u16 S + 0x16`),
    /// « rien » compris.
    pub mash: Buttons,
    /// La secousse du martelage (`S + 0x60`) : pas restants, 4 au départ ; remise à 0 par
    /// un coup accepté (`0x020F8398`).
    pub shake: i32,
    /// L'objet combo (`S + 0x39D0`) : traînée et marque de l'étiquette du HUD (EXP-040).
    pub combo: Combo,
}

/// L'écart que la secousse ajoute à l'horloge du palier couché, selon la secousse restante
/// (1 à 4) au début du pas, en images `fx32` (table de l'overlay 2 en `0x02109A4C`,
/// lue par `0x020F4238`) `[CRA][CONFIRMÉ]` (code lu, relevé `mash_real`).
pub const MASH_SHAKE: [i32; 4] = [0x400, 0x1000, 0x800, 0x200];

/// L'écart ajouté à l'horloge du palier couché quand la secousse vaut `shake` au début du
/// pas : `MASH_SHAKE[shake − 1]`, rien sans secousse.
pub fn shake_offset(shake: i32) -> i32 {
    match shake {
        1..=4 => MASH_SHAKE[(shake - 1) as usize],
        _ => 0,
    }
}

impl Health {
    /// Un Robo neuf, au début d'un combat.
    pub fn new(hp: i32) -> Self {
        Self {
            hp,
            wear: 0,
            guard: 0,
            from_front: false,
            downs: 0,
            mash: Buttons::NONE,
            shake: 0,
            combo: Combo::default(),
        }
    }

    /// Ce qui s'use à chaque pas, juste avant l'ouverture de la boîte (`0x020F823C`–
    /// `0x020F8270`) : le seau perd 2 s'il contient plus de 1, l'invulnérabilité perd un pas.
    /// Rend `true` si le Robo est encore invulnérable **après** ce décompte.
    pub fn tick(&mut self) -> bool {
        if self.wear > 1 {
            self.wear -= 2;
        }
        if self.guard > 0 {
            self.guard -= 1;
        }
        self.guard > 0
    }

    /// Le martelage d'un Robo couché depuis un moment (`0x020F4238`) : chaque fois que les
    /// boutons tenus changent (et ne sont pas tous lâchés), le DOWN raccourcit de 2 pas. Une
    /// secousse en cours décompte d'un pas (son écart d'horloge : [`shake_offset`], ajouté
    /// par le chef d'orchestre) ; sans secousse, un changement en lance une de 4 pas. Les
    /// boutons sont gardés à chaque appel, « rien » compris. `[CRA][CONFIRMÉ]` code lu ;
    /// relevé `mash_real` (motif A, rien : 8 martelages identiques au jeu).
    pub fn mash(&mut self, held: Buttons, left: &mut i16) {
        let changed = held != self.mash && held != Buttons::NONE;
        if self.shake > 0 {
            self.shake -= 1;
            if changed {
                *left -= 2;
            }
        } else if changed {
            *left -= 2;
            self.shake = 4;
        }
        self.mash = held;
    }
}

/// Ce que l'ouverture de la boîte a décidé pour le mouvement du Robo.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Outcome {
    /// Boîte vide, ou jetée (invulnérable) : le pas continue comme si de rien n'était.
    Nothing,
    /// Le coup est payé, sans sursaut ni DOWN (`steady`).
    Absorbed,
    /// Un sursaut commence : nouvel élan (le recul) ; le Robo passe « en l'air » (`S + 1` = 2).
    Flinch { timer: Timer, velocity: Vec3 },
    /// Projeté : un DOWN commence (debout, `relaunch` faux) ou repart (déjà à terre).
    /// `facing` : le regard que le Robo prend aussitôt, face au coup (`sp + 0x13C`).
    Down {
        down: Down,
        velocity: Vec3,
        facing: Vec3,
        relaunch: bool,
    },
}

impl Outcome {
    /// Un coup lu debout fait annuler le tir du pistolet (`0x020F886C` :
    /// `0x020FC0D4(pistolet, 0)`) ; pas un coup jeté, ni un coup reçu à terre.
    pub fn cancels_gun(self) -> bool {
        match self {
            Outcome::Nothing => false,
            Outcome::Down { relaunch, .. } => !relaunch,
            Outcome::Absorbed | Outcome::Flinch { .. } => true,
        }
    }
}

/// Un vecteur couché à plat (hauteur nulle), puis remis à la longueur 1 (`VEC_NormalizeOrUp`).
fn flat_direction(v: Vec3) -> Vec3 {
    Vec3::new(v.x, Fx32::ZERO, v.z).normalize_or_up()
}

/// Une direction à plat relevée d'un angle : hauteur = sinus, x et z × cosinus (produits
/// arrondis, `smull` + `0x800`). Le jeu lit sinus et cosinus dans sa table (`angle >> 4`).
fn tilt(flat: Vec3, angle: Angle) -> Vec3 {
    let cos = angle.cos();
    Vec3::new(flat.x.mul_round(cos), angle.sin(), flat.z.mul_round(cos))
}

/// Une force (fx32 de la boîte) × un multiplicateur 8.8 du corps : `(force × m) >> 8`, produit
/// 32 bits (`mul`, dépassement perdu).
fn scaled(force: i32, factor: i16) -> Fx32 {
    Fx32::from_raw(force.wrapping_mul(i32::from(factor)) >> 8)
}

/// Ce que l'arbitre impose aux coups reçus (EXP-023), lu dans l'objet combat
/// (`[sp + 0x30C]` d'`UpdateRobo`) `[CRA][CONFIRMÉ EXP-023]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rules {
    /// Le drapeau « pas de KO » (`[combat + 0x24]`, levé au garage) : un Robo tombé à 0 PV
    /// garde un DOWN de durée normale (`0x020F86B4`, `0x020F8978`) ; le guetteur lui rend
    /// ensuite ses PV (`hadron_sim::bout`).
    pub no_ko: bool,
    /// La phase du combat vaut 6 (KO) ou 7 (`[combat + 0x34]`) : les coups ne retirent plus de
    /// PV (`0x020F83D8` debout, `0x020F8880` à terre), mais font toujours réagir (relevé 4 :
    /// une balle touche l'adversaire à terre pendant le ralenti, PV et décompte inchangés).
    pub spared: bool,
}

impl Rules {
    /// Le garage (relevé 1) : pas de KO, coups qui comptent.
    pub const GARAGE: Rules = Rules {
        no_ko: true,
        spared: false,
    };
}

/// Le Robo ouvre sa boîte aux lettres (`0x020F834C`), puis la vide (`0x020F1384`).
/// `[CRA]` code lu (EXP-022).
///
/// - `invulnerable` : ce que [`Health::tick`] vient de rendre (les autres raisons de jeter la
///   boîte, `S + 4` = 8 ou 6, la jauge `S + 0x2C8`, sont `[INCONNU]` : jamais vues) ;
/// - `look` : le regard du Robo pendant ce pas (`sp + 0x13C` d'`UpdateRobo`) ; il ne sert qu'à
///   savoir si le coup vient de face ;
/// - `lying` : le DOWN en cours, si le Robo est à terre (`S + 4` = 10 ou 11 **après** la
///   machine à états de ce pas).
///
/// - `rules` : ce que l'arbitre impose (KO permis, coups qui comptent).
///
/// Le genre 5 et les effets (sons, compteurs de statistiques) ne sont pas écrits.
pub fn open(
    mailbox: &mut Mailbox,
    health: &mut Health,
    params: &ReactParams,
    invulnerable: bool,
    look: Vec3,
    lying: Option<Down>,
    rules: Rules,
) -> Outcome {
    if mailbox.kind == 0 || invulnerable {
        mailbox.clear();
        return Outcome::Nothing;
    }
    // Un coup accepté arrête la secousse du martelage (`0x020F8398`).
    health.shake = 0;
    // La direction du coup, à plat (`0x020F8370`–`0x020F838C`).
    let flat = flat_direction(mailbox.direction);
    let outcome = match lying {
        None => standing(mailbox, health, params, flat, look, rules),
        Some(down) => on_the_ground(mailbox, health, params, flat, look, down, rules),
    };
    // La marque HIT : tout coup accepté, debout (sursaut, absorbé, DOWN) comme à terre,
    // pendant le KO aussi (`0x020F85E4`, `0x020F8640`, `0x020F8B34`) `[CRA][code lu]`.
    health.combo.mark(MARK_HIT);
    mailbox.clear();
    outcome
}

/// Debout (`0x020F83C0`–`0x020F887C`) : la facture, le seau, puis le sursaut ou le DOWN.
fn standing(
    mailbox: &mut Mailbox,
    health: &mut Health,
    params: &ReactParams,
    flat: Vec3,
    look: Vec3,
    rules: Rules,
) -> Outcome {
    // 1. La facture (`0x020F8404`–`0x020F844C`), sautée pendant le KO (`0x020F83D8`).
    if !rules.spared {
        let taken = damage(mailbox, params.defense);
        health.hp -= taken;
        health.combo.add(taken, mailbox.kind, mailbox.count);
    }

    // 2. Le seau (`0x020F8488`–`0x020F84D4`). Un corps « stable » n'y verse rien. Une usure
    //    négative, ou des PV épuisés, mènent droit au DOWN (−1).
    if params.steady {
        mailbox.hit_1a = 0;
    }
    if mailbox.hit_1a < 0 || health.hp <= 0 {
        health.wear = -1;
    } else {
        health.wear = health.wear.wrapping_add(mailbox.hit_1a);
        if health.wear >= params.endurance {
            health.wear = -1;
        } else if params.steady {
            return Outcome::Absorbed;
        } else {
            // 3. Le sursaut (`0x020F84EC`–`0x020F8610`).
            // Durée = sursaut du coup × multiplicateur du corps (produit 32 bits, rangé sur 16).
            let steps =
                (i32::from(mailbox.hitstun).wrapping_mul(i32::from(params.stun_time)) >> 8) as i16;
            // Recul = direction relevée de l'angle `+0x20`, × (`+0x1C` × recoil) >> 8. Le jeu
            // part d'un élan nul et y ajoute ce vecteur (`VEC_MultAdd`, produits tronqués).
            let up = tilt(flat, Angle::from_raw(mailbox.hit_20));
            let velocity = Vec3::mul_add(scaled(mailbox.hit_1c, params.recoil), up, Vec3::ZERO);
            // De face si le recul va contre le regard (`VEC_DotProduct` < 0).
            health.from_front = look.dot(velocity) < Fx32::ZERO;
            return Outcome::Flinch {
                timer: Timer {
                    left: steps,
                    total: steps,
                },
                velocity,
            };
        }
    }
    // 4. Le DOWN (`0x020F8644`–`0x020F885C`) : sa durée, la projection, un DOWN de plus.
    let long = mailbox.kind == 6;
    let mut left = if long {
        params.long_down_time
    } else {
        params.down_time
    };
    if health.hp <= 0 && !rules.no_ko {
        // À 0 PV, le Robo reste à terre 255 pas (`0x020F86A8`–`0x020F86C4`), sauf au garage
        // (drapeau « pas de KO ») `[CONFIRMÉ EXP-023]` (relevés 3 et 4).
        left = 0xFF;
    }
    let (velocity, facing) = launch(mailbox, health, params, flat, look);
    health.downs = health.downs.wrapping_add(1);
    Outcome::Down {
        down: Down {
            timer: Timer { left, total: left },
            stopped: false,
            long,
        },
        velocity,
        facing,
        relaunch: false,
    }
}

/// À terre (`0x020F8880`–`0x020F8B34`) : une facture réduite, puis une nouvelle projection ;
/// le temps au sol n'est pas rallongé.
fn on_the_ground(
    mailbox: &mut Mailbox,
    health: &mut Health,
    params: &ReactParams,
    flat: Vec3,
    look: Vec3,
    mut down: Down,
    rules: Rules,
) -> Outcome {
    // Le multiplicateur du genre du coup : `[0]` pour les genres 1 et 2, puis `[genre − 2]`
    // (le genre 6, la lave, déborde sur `body + 0x198`).
    let index = usize::try_from(mailbox.kind.max(2) - 2)
        .ok()
        .filter(|&i| i < params.down_damage.len())
        .unwrap_or_else(|| {
            // Au-delà du genre 6, le jeu lit encore plus loin dans la fiche : aucun genre
            // connu ne le fait ; mieux vaut s'arrêter net que d'inventer.
            panic!("coup de genre {} reçu à terre : inconnu", mailbox.kind)
        });
    // Brut × multiplicateur (`smulbb` : deux 16 bits signés), puis la défense ; au moins 1,
    // sauf pour un coup de type 3 (comme debout).
    // Pendant le KO, tout le bloc est sauté (`0x020F88E8`) : ni facture, ni 255 pas
    // `[CONFIRMÉ EXP-023]` (relevé 4, pas 4578).
    if !rules.spared {
        let raw = (i32::from(mailbox.damage) * i32::from(params.down_damage[index])) >> 8;
        let taken = raw.wrapping_mul(i32::from(params.defense)) >> 8;
        let taken = if taken >= 1 {
            taken
        } else if mailbox.class == 3 {
            0
        } else {
            1
        };
        health.hp -= taken;
        health.combo.add(taken, mailbox.kind, mailbox.count);
        if health.hp <= 0 && !rules.no_ko {
            // `0x020F896C`–`0x020F8990` : comme debout, 255 pas (sauf au garage).
            down.timer = Timer {
                left: 0xFF,
                total: 0xFF,
            };
        }
    }
    down.long = mailbox.kind == 6;
    let (velocity, facing) = launch(mailbox, health, params, flat, look);
    Outcome::Down {
        down: Down {
            stopped: false,
            ..down
        },
        velocity,
        facing,
        relaunch: true,
    }
}

/// La projection du DOWN, commune aux deux chemins : coup de face d'après la direction à
/// plat ; le regard se tourne face au coup (la direction à plat, retournée si le coup vient de
/// face, `VEC_Scale` par −1 puis `VEC_NormalizeOrUp`) ; projection = direction relevée de
/// l'angle `+0x2C`, × (`+0x28` × recoil) >> 8 (`VEC_Scale`, produits arrondis) ; le seau est
/// vidé. Rend (projection, regard).
fn launch(
    mailbox: &Mailbox,
    health: &mut Health,
    params: &ReactParams,
    flat: Vec3,
    look: Vec3,
) -> (Vec3, Vec3) {
    health.from_front = look.dot(flat) < Fx32::ZERO;
    let facing = if health.from_front {
        flat.scale(-Fx32::ONE)
    } else {
        flat
    }
    .normalize_or_up();
    health.wear = 0;
    let velocity =
        tilt(flat, Angle::from_raw(mailbox.hit_2c)).scale(scaled(mailbox.hit_28, params.recoil));
    (velocity, facing)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SP_05: ReactParams = ReactParams {
        endurance: 1000,
        defense: 256,
        recoil: 256,
        stun_time: 256,
        down_time: 75,
        // La 5ᵉ case (`body + 0x198`) n'est pas celle de `SP_05` (non relevée) : 256.
        down_damage: [77, 128, 128, 77, 256],
        long_down_time: 30,
        guard_time: 60,
        steady: false,
        lava: LavaHit {
            launch: 24576,
            weight: 0,
            damage: 100,
        },
    };

    /// La boîte d'une balle du Basic Gun, tirée au sol, phase 1 (EXP-022, relevé 1, pas 4450).
    fn basic_gun_box() -> Mailbox {
        Mailbox {
            open: 1,
            kind: 1,
            direction: Vec3::from_raw([-1403, 2762, -2679]),
            count: 1,
            class: 0,
            damage: 31,
            hit_1a: 280,
            hit_1c: 819,
            hit_20: 0,
            hitstun: 10,
            hit_24: 256,
            hit_28: 8192,
            hit_2c: 6372,
            hit_2e: 256,
        }
    }

    #[test]
    fn the_bucket_leaks_two_per_step_down_to_one() {
        let mut h = Health::new(1000);
        h.wear = 4;
        h.tick();
        assert_eq!(h.wear, 2);
        h.tick();
        assert_eq!(h.wear, 0);
        h.wear = 1;
        h.tick();
        assert_eq!(h.wear, 1, "à 1, le seau ne fuit plus");
    }

    #[test]
    fn a_basic_gun_bullet_makes_a_ten_step_flinch() {
        let mut mailbox = basic_gun_box();
        let mut h = Health::new(1000);
        let look = Vec3::from_raw([2107, 0, 3512]);
        let outcome = open(
            &mut mailbox,
            &mut h,
            &SP_05,
            false,
            look,
            None,
            Rules::GARAGE,
        );
        // Relevé 1, pas 4452 : PV 969, usure 280, sursaut 10, élan (−380, 0, −726), de face.
        assert_eq!((h.hp, h.wear, h.from_front), (969, 280, true));
        let Outcome::Flinch { timer, velocity } = outcome else {
            panic!("sursaut attendu : {outcome:?}");
        };
        assert_eq!((timer.left, timer.total), (10, 10));
        assert_eq!(velocity.raw(), [-380, 0, -726]);
        assert_eq!(mailbox.kind, 0, "la boîte est vidée");
    }

    #[test]
    fn an_invulnerable_robo_throws_the_box_away() {
        let mut mailbox = basic_gun_box();
        let mut h = Health::new(815);
        assert_eq!(
            open(
                &mut mailbox,
                &mut h,
                &SP_05,
                true,
                Vec3::ZERO,
                None,
                Rules::GARAGE
            ),
            Outcome::Nothing
        );
        assert_eq!((h.hp, h.wear, mailbox.kind), (815, 0, 0));
    }

    #[test]
    fn an_overflowing_bucket_means_down() {
        // La balle du pas 4621 arrive d'une autre direction que celle du pas 4450.
        let mut mailbox = Mailbox {
            direction: Vec3::from_raw([-2325, -665, -3306]),
            ..basic_gun_box()
        };
        let mut h = Health::new(876);
        h.wear = 958;
        let look = Vec3::from_raw([2107, 0, 3512]);
        let outcome = open(
            &mut mailbox,
            &mut h,
            &SP_05,
            false,
            look,
            None,
            Rules::GARAGE,
        );
        // Relevé 1, pas 4621 : PV 845, usure 0, DOWN de 75 pas, projection (−3 860 ; 4 696 ;
        // −5 490), un DOWN de plus.
        assert_eq!((h.hp, h.wear, h.downs), (845, 0, 1));
        let Outcome::Down { down, velocity, .. } = outcome else {
            panic!("DOWN attendu : {outcome:?}");
        };
        assert_eq!((down.timer.left, down.timer.total), (75, 75));
        assert_eq!(velocity.raw(), [-3860, 4696, -5490]);
        assert!(outcome.cancels_gun());
    }

    #[test]
    fn a_hit_on_the_ground_costs_less_and_relaunches() {
        let mut mailbox = basic_gun_box();
        let mut h = Health::new(845);
        let lying = Down {
            timer: Timer {
                left: 67,
                total: 67,
            },
            stopped: true,
            long: false,
        };
        let outcome = open(
            &mut mailbox,
            &mut h,
            &SP_05,
            false,
            Vec3::ZERO,
            Some(lying),
            Rules::GARAGE,
        );
        // (31 × 77) >> 8 = 9 PV ; le temps au sol n'est pas rallongé ; plus d'arrêt au mur.
        assert_eq!(h.hp, 836);
        let Outcome::Down { down, relaunch, .. } = outcome else {
            panic!("relance attendue : {outcome:?}");
        };
        assert_eq!((down.timer.left, down.stopped, relaunch), (67, false, true));
        assert!(!outcome.cancels_gun());
    }

    #[test]
    fn mashing_shortens_the_down() {
        let mut h = Health::new(500);
        let mut left = 40;
        h.mash(Buttons::A, &mut left);
        assert_eq!(left, 38, "A appuyé : −2");
        h.mash(Buttons::A, &mut left);
        assert_eq!(left, 38, "A tenu : rien");
        h.mash(Buttons::NONE, &mut left);
        assert_eq!(left, 38, "tout lâché : rien");
        h.mash(Buttons::B, &mut left);
        assert_eq!(left, 36);
    }

    #[test]
    fn mashing_shakes_the_clock() {
        let mut h = Health::new(500);
        let mut left = 40;
        // Le premier changement lance la secousse (4 pas), sans écart ce pas-là.
        h.mash(Buttons::A, &mut left);
        assert_eq!((left, h.shake), (38, 4));
        // Pendant la secousse : elle décompte, et un changement raccourcit quand même.
        let mut offsets = Vec::new();
        for held in [Buttons::NONE, Buttons::A, Buttons::NONE, Buttons::A] {
            offsets.push(shake_offset(h.shake));
            h.mash(held, &mut left);
        }
        assert_eq!(offsets, [0x200, 0x800, 0x1000, 0x400]);
        assert_eq!((left, h.shake), (34, 0), "deux A pendant la secousse");
        // Secousse finie : rien tenu ne la relance pas, A la relance.
        h.mash(Buttons::NONE, &mut left);
        assert_eq!(h.shake, 0);
        h.mash(Buttons::A, &mut left);
        assert_eq!((left, h.shake), (32, 4));
    }
}
