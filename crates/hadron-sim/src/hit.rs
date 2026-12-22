//! La touche : la boîte aux lettres des coups reçus (EXP-020).
//! Référence : `docs/experiments/EXP-020-touche.md`.
//!
//! Image : chaque Robo a une **boîte aux lettres** (`objet du Robo + 0x70`, l'objet étant
//! `S + 0x304`). Pendant un pas, une balle qui le touche y **dépose** un coup (`AddHit`,
//! `0x020F13A4`) : le genre du coup, sa direction, ses dégâts bruts… Si deux balles touchent
//! dans le même pas, leurs dégâts **s'additionnent** dans la boîte. Plus tard dans le même
//! pas, le Robo touché ouvre sa boîte (`UpdateRobo`, sous-étape 3, palier 2) : il retire ses PV,
//! puis la vide (`0x020F1384`).
//!
//! Ordre d'un pas `[CRA][CONFIRMÉ EXP-020]` (relevé 2) : notre Robo, notre pistolet (il remplit
//! la boîte de l'adversaire), puis le Robo adverse (il la lit), puis son pistolet.

use hadron_fx::Vec3;

use crate::react::LavaHit;

/// La « fiche du coup » d'une phase du vol : les champs `+0x18..+0x2F` d'une tranche de la
/// fiche `gun`, tels qu'`AddHit` les lit (`[r3 + 0x00..0x17]`).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct HitParams {
    /// `+0x18` : dégâts de base de la phase (lu signé).
    pub damage: i16,
    /// `+0x1A` : l'usure qu'ajoute le coup (cumulée dans la boîte, puis versée au seau
    /// `S + 0x28` par la réaction) `[CRA][code lu]` (aussi lue par l'IA, `0x02105148`).
    pub hit_1a: i16,
    /// `+0x1C` : fx32, recopié ; rôle `[INCONNU]`.
    pub hit_1c: i32,
    /// `+0x20` : recopié ; rôle `[INCONNU]`.
    pub hit_20: u16,
    /// `+0x22` : étourdissement `[COMMUNAUTÉ Redux]`, recopié.
    pub hitstun: u16,
    /// `+0x24` : recopié ; rôle `[INCONNU]`.
    pub hit_24: u16,
    /// `+0x28` : fx32, recopié ; rôle `[INCONNU]`.
    pub hit_28: i32,
    /// `+0x2C` : recopié ; rôle `[INCONNU]`.
    pub hit_2c: u16,
    /// `+0x2E` : recopié ; rôle `[INCONNU]`.
    pub hit_2e: u16,
}

/// Ce que l'attaquant ajoute à un coup, en plus de la fiche du coup.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Blow {
    /// Le genre du coup (`+0x02`) : 1 = balle tirée au sol, 2 = en l'air (`airborne + 1`).
    pub kind: i16,
    /// Vers où va le coup ; `AddHit` le normalise (`0x02024900`).
    pub direction: Vec3,
    /// L'attaque effective de l'attaquant pour cette arme (`objet + 0x79C` pour le pistolet,
    /// EXP-007) : 312 pour `SP_07` au Basic Gun.
    pub attack: i32,
    /// Un facteur 8.8 sur tout le coup (256 = 100 % : toujours 256 pour une balle).
    pub scale: u16,
    /// Le type du coup (`+0x14`) : 3 = coup qui peut ne rien retirer (EXP-007) ; 0 pour une
    /// balle.
    pub class: u8,
}

/// La boîte aux lettres des coups reçus (`objet du Robo + 0x70`), champ pour champ.
/// `[CRA][CONFIRMÉ EXP-020]` pour les 8 premiers mots (relevé 2, lignes `E`).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Mailbox {
    /// `+0x00` : 1 quand le Robo peut recevoir un coup (écrit à chaque pas par `UpdateRobo`,
    /// `0x020F9824`) ; 0 par exemple quand il se relève. Ajouté au compteur à chaque coup ;
    /// le pistolet ne marque la balle (`pistolet + 0x10`) que si cet octet est non nul.
    pub open: u8,
    /// `+0x02` : genre du dernier coup (0 = boîte vide).
    pub kind: i16,
    /// `+0x04` : direction du dernier coup (longueur 1).
    pub direction: Vec3,
    /// `+0x10` : compteur (augmenté de `open` à chaque coup).
    pub count: i32,
    /// `+0x14` : type du dernier coup.
    pub class: u8,
    /// `+0x18` : dégâts bruts, **cumulés** sur le pas.
    pub damage: i16,
    /// `+0x1A` : cumulé sur le pas ; rôle `[INCONNU]`.
    pub hit_1a: i16,
    /// `+0x1C` : dernier coup ; rôle `[INCONNU]`.
    pub hit_1c: i32,
    /// `+0x20`.
    pub hit_20: u16,
    /// `+0x22` : étourdissement du dernier coup `[COMMUNAUTÉ Redux]`.
    pub hitstun: u16,
    /// `+0x24`.
    pub hit_24: u16,
    /// `+0x28`.
    pub hit_28: i32,
    /// `+0x2C`.
    pub hit_2c: u16,
    /// `+0x2E`.
    pub hit_2e: u16,
}

impl Mailbox {
    /// Dépose un coup (`AddHit`, `0x020F13A4`) `[CRA]` code lu ; dégâts, direction et
    /// compteur `[CONFIRMÉ EXP-020]` (relevé 2).
    ///
    /// Les multiplications sont celles de l'ARM : 32 bits, le dépassement est perdu
    /// (`wrapping_mul`), et `>> 8` garde le signe (décalage arithmétique, comme `asr`).
    pub fn add(&mut self, blow: &Blow, hit: &HitParams) {
        let scale = i32::from(blow.scale);
        self.kind = blow.kind;
        // Dégâts bruts : `((base × attaque) >> 8 × facteur) >> 8`, ajoutés à ceux du pas.
        // Le résultat est rangé sur 16 bits (`strh`) : `as i16` garde les 16 bits du bas.
        let raw = (i32::from(hit.damage).wrapping_mul(blow.attack) >> 8).wrapping_mul(scale);
        self.damage = (i32::from(self.damage) + (raw >> 8)) as i16;
        self.hit_1a =
            (i32::from(self.hit_1a) + (i32::from(hit.hit_1a).wrapping_mul(scale) >> 8)) as i16;
        self.hit_1c = hit.hit_1c.wrapping_mul(scale) >> 8;
        // Les autres champs sont recopiés tels quels.
        self.hit_20 = hit.hit_20;
        self.hitstun = hit.hitstun;
        self.hit_24 = hit.hit_24;
        self.hit_28 = hit.hit_28;
        self.hit_2c = hit.hit_2c;
        self.hit_2e = hit.hit_2e;
        // La direction est copiée, puis normalisée sur place (longueur nulle → `(0, 0, 1)`).
        self.direction = blow.direction.normalize_or_up();
        self.class = blow.class;
        self.count = self.count.wrapping_add(i32::from(self.open));
    }

    /// Le Robo se dépose un **coup de lave** (genre 6) dans sa propre boîte, à la fin de son
    /// pas (`0x020F9870`–`0x020F98C8`), quand il a touché un objet `msh_dmg` `[CRA][CONFIRMÉ
    /// EXP-036]` (relevé 16 : boîte avant et après chaque dépôt, `stage009`) :
    /// - genre 6 ; dégâts bruts += `lava.damage` (100) ; `+0x1A` = −1 (le seau d'usure part
    ///   à −1 : DOWN direct) ;
    /// - `+0x28` = `lava.launch` (6,0), `+0x2C` = `0x4000` (90° : projection vers le haut),
    ///   `+0x2E` = `lava.weight` ;
    /// - direction = le regard du Robo (`sp + 0x148` = `S + 0xF4`), recopié **sans**
    ///   normalisation ; ni compteur, ni type, ni `+0x1C`..`+0x24` touchés.
    ///
    /// `S + 3` est aussi réécrit (depuis `S + 0x3A28` ou `S + 0x3A2A` selon `body + 0x1AC`) :
    /// rôle `[INCONNU]`, pas écrit.
    pub fn lava(&mut self, lava: &LavaHit, look: Vec3) {
        self.kind = 6;
        self.damage = self.damage.wrapping_add(lava.damage);
        self.hit_1a = -1;
        self.hit_28 = i32::from(lava.launch);
        self.hit_2c = 0x4000;
        self.hit_2e = lava.weight as u16;
        self.direction = look;
    }

    /// Vide la boîte (`0x020F1384`), à la fin du traitement des coups. Seuls le genre, les
    /// deux cumuls et le compteur sont remis à 0 ; le reste garde le dernier coup.
    pub fn clear(&mut self) {
        self.kind = 0;
        self.hit_1a = 0;
        self.damage = 0;
        self.count = 0;
    }
}

/// Une attaque ou une défense effective (EXP-007) : `((valeur × saleté) >> 8 × facteur) >> 8`,
/// deux troncatures successives. `valeur` vient de la fiche `body` (`+0x198` pour l'attaque au
/// pistolet), `saleté` du niveau de saleté de la pièce (256 aux niveaux 1 et 2), `facteur` de
/// `cmn001` (307 pour le pistolet en combat normal) `[CRA][CONFIRMÉ EXP-007]`.
pub fn effective(value: i16, dirt: u16, factor: u16) -> i32 {
    let dirty = i32::from(value).wrapping_mul(i32::from(dirt)) >> 8;
    dirty.wrapping_mul(i32::from(factor)) >> 8
}

/// Les PV d'un Robo au début d'un combat (`S + 0x34`, entier) `[CRA][CONFIRMÉ EXP-007]`.
pub const START_HP: i32 = 1000;

/// Ce que le Robo touché retire de ses PV pour le contenu de sa boîte, sur le chemin normal
/// (`0x020F8404`–`0x020F844C`, dans `UpdateRobo`) `[CRA][CONFIRMÉ EXP-007]`, PV après le coup
/// `[CONFIRMÉ EXP-020]` (relevés 1 et 2).
///
/// Image : la facture. Les dégâts bruts de la boîte, multipliés par la défense du Robo touché
/// (`u16 [objet + 0x7A4]`, 8.8 : 256 = 100 %) ; au moins 1, sauf pour un coup de type 3.
///
/// Le jeu n'arrive ici que si la boîte n'est pas vide et si le Robo peut perdre des PV : ni
/// invulnérable (`S + 9`…), ni à terre (`S + 4` = 10 ou 11 : un autre chemin, où les dégâts
/// sont multipliés par `body + 0x190`) `[CRA][code lu ; CONFIRMÉ EXP-022]` ; ces conditions viennent de
/// la réaction (sous-étape 4) : c'est à l'appelant de décider.
pub fn damage(mailbox: &Mailbox, defense: u16) -> i32 {
    let taken = i32::from(mailbox.damage).wrapping_mul(i32::from(defense)) >> 8;
    if taken >= 1 {
        taken
    } else if mailbox.class == 3 {
        0
    } else {
        1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// EXP-007 : brut 32 sur une défense de 261 → 32 ; brut 64 sur 512 → 128 ; minimum 1,
    /// sauf type 3.
    #[test]
    fn damage_is_raw_times_defense_at_least_one() {
        let with = |damage: i16, class: u8| Mailbox {
            kind: 1,
            damage,
            class,
            ..Mailbox::default()
        };
        assert_eq!(damage(&with(32, 0), 261), 32);
        assert_eq!(damage(&with(64, 0), 512), 128);
        assert_eq!(damage(&with(0, 0), 256), 1);
        assert_eq!(damage(&with(0, 3), 256), 0);
    }

    fn basic_gun_phase_1() -> HitParams {
        HitParams {
            damage: 26,
            hit_1a: 280,
            hit_1c: 819,
            hit_20: 0,
            hitstun: 10,
            hit_24: 256,
            hit_28: 0x2000,
            hit_2c: 6372,
            hit_2e: 256,
        }
    }

    /// Le premier coup du relevé 1 (EXP-020) : brut 31, `+0x1A` = 280, compteur 1.
    #[test]
    fn a_basic_gun_bullet_deposits_31() {
        let mut mailbox = Mailbox {
            open: 1,
            ..Mailbox::default()
        };
        let blow = Blow {
            kind: 1,
            direction: Vec3::from_raw([-7194, -392, -16518]),
            attack: 312,
            scale: 256,
            class: 0,
        };
        mailbox.add(&blow, &basic_gun_phase_1());
        assert_eq!(mailbox.damage, 31);
        assert_eq!(mailbox.hit_1a, 280);
        assert_eq!(mailbox.hit_1c, 819);
        assert_eq!(mailbox.count, 1);
        assert_eq!(mailbox.direction, Vec3::from_raw([-1635, -89, -3754]));
    }

    /// Deux balles dans le même pas : les dégâts s'additionnent ; vider remet à zéro.
    #[test]
    fn two_bullets_in_one_step_add_up() {
        let mut mailbox = Mailbox::default();
        let blow = Blow {
            kind: 1,
            direction: Vec3::UP_Z,
            attack: 312,
            scale: 256,
            class: 0,
        };
        mailbox.add(&blow, &basic_gun_phase_1());
        mailbox.add(&blow, &basic_gun_phase_1());
        assert_eq!(mailbox.damage, 62);
        assert_eq!(mailbox.hit_1a, 560);
        mailbox.clear();
        assert_eq!((mailbox.kind, mailbox.damage, mailbox.hit_1a), (0, 0, 0));
    }

    /// EXP-007 : attaque effective du `SP_07` au pistolet (261, saleté 256, facteur 307).
    #[test]
    fn effective_attack_of_sp07() {
        assert_eq!(effective(261, 256, 307), 312);
        // Pistolet sali au niveau 4 (205) : 25 bruts au lieu de 31 (EXP-007, essai 13).
        assert_eq!((26 * effective(261, 205, 307)) >> 8, 25);
    }
}
