//! Le pistolet : la rafale d'un tir et le vol des balles (EXP-019).
//! Référence : `docs/experiments/EXP-019-tir.md`.
//!
//! Image : un métronome et dix cases. Le **métronome** donne le rythme du tir : des salves,
//! une attente, puis une vulnérabilité. Chaque salve fait naître des balles, rangées dans
//! **dix cases** ; à chaque pas, une balle en vol tourne un peu vers sa cible (au plus
//! quelques degrés), avance, et s'arrête si le décor est juste devant elle.
//!
//! Dans le jeu, tout cela vit dans l'objet pistolet (`S + 0xD08`), mis à jour une fois par pas
//! par `UpdateGun` (`0x020FC664`), **après** le Robo (`UpdateRobo`). On garde les champs du jeu
//! un pour un, avec leur taille : c'est ce qui permet la comparaison au bit près avec les
//! relevés.
//!
//! **La touche** (EXP-020) : à chaque pas, chaque balle est comparée à la **sphère de touche**
//! de l'adversaire (centre = le point visé, rayon = sa fiche `body + 0x23C`). Une balle qui
//! touche dépose un coup dans la boîte aux lettres de l'adversaire ([`Mailbox`]) et s'arrête.
//! Trois chemins mènent à la touche (code lu, `UpdateGun`) :
//! 1. **à bout portant** : la cible est déjà près du canon quand la balle naît (et on la voit) ;
//! 2. **contre le décor** : la balle s'arrête dans un mur tout près de la cible ;
//! 3. **en vol** : la traînée de la balle (une gélule en 4 morceaux, seulement si la phase a
//!    une traînée) ou sa position passe assez près du centre.
//!
//! Pas encore écrit : le retour d'une balle qui vise son propre Robo (`track_self`, jamais
//! relevé) ; sons, effets et objets cassables.
//!
//! Ce module ne connaît pas les fichiers : il reçoit des nombres ([`GunParams`]). La lecture
//! des fiches vit dans `hadron-assets`.

use hadron_fx::{Angle, Fx32, Vec3};

use crate::Rand;
use crate::camera::angle_between;
use crate::collision::{CollisionWorld, spheres_meet};
use crate::effects::EffectKind;
use crate::hit::{Blow, HitParams, Mailbox};
use crate::sound::RoboSound;

/// Nombre de cases de balles d'un pistolet.
pub const BULLET_SLOTS: usize = 10;
/// Nombre de points de la traînée d'une balle (historique circulaire de ses positions).
pub const TRAIL_POINTS: usize = 64;
/// La verticale, `(0, 1, 0)`.
const UP_Y: Vec3 = Vec3::new(Fx32::ZERO, Fx32::ONE, Fx32::ZERO);

/// Le genre de tir. Le jeu range 1 (sol) ou 2 (air) dans `pistolet + 0x04`, 0 pour « rien ».
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ShotKind {
    /// Tir au sol : bloc de la fiche à `+0x0AC`.
    Ground,
    /// Tir en l'air : bloc de la fiche à `+0x150`.
    Air,
}

impl ShotKind {
    /// La valeur du jeu (`pistolet + 0x04`).
    pub fn raw(self) -> i16 {
        match self {
            ShotKind::Ground => 1,
            ShotKind::Air => 2,
        }
    }

    /// Depuis la valeur du jeu. Le jeu teste « 0 ? », puis « 1 ? », et prend le bloc « air »
    /// pour toute autre valeur : on fait de même.
    pub fn from_raw(raw: i16) -> Option<ShotKind> {
        match raw {
            0 => None,
            1 => Some(ShotKind::Ground),
            _ => Some(ShotKind::Air),
        }
    }
}

/// Une phase du vol d'une balle (une « tranche » de la fiche, `0x30` octets).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PhaseParams {
    /// « Nez » : le segment testé contre le décor mesure `speed + nose` (`+0x00`).
    pub nose: Fx32,
    /// Une balle arrêtée reste `stop_time + 2` pas avant d'être libérée (`+0x08`).
    pub stop_time: u8,
    /// Vise notre propre Robo au lieu de l'adversaire (`+0x09`).
    pub track_self: bool,
    /// La balle s'éteint pendant cette phase si son tireur est mis à terre par une balle
    /// (`+0x0A`, lu par `GunQuenchBullets`, `0x020FC020`) : voir [`Gun::quench`]
    /// `[CRA][code lu ; CONFIRMÉ EXP-046]` (scène `surcharge`).
    pub quench: bool,
    /// Durée de la phase, en pas ; 0 = phase sautée (`+0x0C`).
    pub duration: i16,
    /// Virage maximal par pas autour de la verticale (`+0x0E`).
    pub yaw_rate: u16,
    /// Virage maximal par pas vers le haut ou le bas (`+0x10`).
    pub pitch_rate: u16,
    /// Distance parcourue par pas (`+0x14`).
    pub speed: Fx32,
    /// La fiche du coup de cette phase (`+0x18..+0x2F`), passée à `AddHit` (EXP-020).
    pub hit: HitParams,
}

/// Un bloc de tir de la fiche `gun` (`docs/re/formats/perform.md`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ShotParams {
    /// Rotation de la direction de départ autour de la verticale (`+0x00`).
    pub yaw_offset: Angle,
    /// La saleté que chaque tir ajoute au pistolet (`+0x0C`, `SoilRobo` genre 2).
    pub soil: u16,
    /// Rotation de la direction de départ vers le haut ou le bas (`+0x02`).
    pub pitch_offset: Angle,
    /// Délai, en pas, entre l'appui sur B et le début du tir : c'est le Robo qui le décompte
    /// (`+0x04`, lu par `UpdateRobo` en `0x020F6168`).
    pub startup: u8,
    /// Nombre de salves d'un tir (`+0x05`).
    pub volleys: u8,
    /// Balles par salve (`+0x06`).
    pub per_volley: u8,
    /// L'éventail d'une salve s'ouvre autour de la verticale, sinon de l'horizontale (`+0x07`).
    pub fan_around_up: bool,
    /// Intervalle : `interval + 1` pas d'une salve à la suivante (`+0x08`).
    pub interval: u8,
    /// Vulnérabilité de base, en pas (`+0x09`).
    pub recovery: u8,
    /// Phase où la dispersion s'applique (`+0x0A`).
    pub spread_range: u8,
    /// Garder la hauteur dans la visée de départ (`+0x0B`).
    pub keep_height: bool,
    /// Amplitude de la dispersion au hasard (`+0x0E`).
    pub spread: u16,
    /// Angle de la première balle d'une salve (`+0x10`).
    pub fan_base: i16,
    /// Angle ajouté pour chaque balle suivante (`+0x12`).
    pub fan_step: i16,
    /// Les trois phases du vol (`+0x14`).
    pub phases: [PhaseParams; 3],
}

/// Les réglages d'un pistolet porté par un corps donné.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct GunParams {
    /// Bloc du tir au sol.
    pub ground: ShotParams,
    /// Bloc du tir en l'air.
    pub air: ShotParams,
    /// Attente entre la dernière salve et la vulnérabilité, tir au sol seulement (fiche `gun`
    /// `+0x09C`).
    pub last_volley_wait: u8,
    /// Une balle ne tourne pas vers une cible située derrière elle (fiche `gun` `+0x09D`).
    pub homing_front_only: bool,
    /// Multiplicateur 8.8 de la vulnérabilité (fiche `body` `+0x18A`, lu signé par le jeu).
    pub stun_time: i16,
    /// La phase du vol dont le début joue le second son du pistolet (fiche `gun` `+0x0AB`) ;
    /// 0 = jamais.
    pub sound_phase: u8,
}

impl GunParams {
    /// Le bloc qui correspond au genre de tir.
    pub fn block(&self, kind: ShotKind) -> &ShotParams {
        match kind {
            ShotKind::Ground => &self.ground,
            ShotKind::Air => &self.air,
        }
    }
}

/// Les trois points que lit `UpdateGun` à chaque pas. Dans le jeu, ils viennent des os animés
/// des Robos `[CRA][CONFIRMÉ EXP-019]` (relevé 11 ; calculés par `pose`, juge `anim_film` : le
/// bout du canon et le centre du corps comme ceux de l'`UpdateGun` du jeu).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Aim {
    /// Le bout du canon, d'où partent les balles (`pistolet + 0x30`).
    pub muzzle: Vec3,
    /// Le point visé : le centre du corps de l'adversaire (`[pistolet + 0x2118] + 4`).
    pub target: Vec3,
    /// Le centre de notre corps (`[pistolet + 0x2114] + 4`).
    pub own_center: Vec3,
}

/// Ce que la touche lit et écrit pendant un pas du pistolet (EXP-020). Le centre de la cible
/// est [`Aim::target`].
#[derive(Debug)]
pub struct Strike<'a> {
    /// Rayon de la sphère de touche de la cible (`fx32 [fiche body + 0x23C]`, `0x020E5104`).
    pub radius: Fx32,
    /// Notre ligne de vue vers la cible (`S + 0`, 5ᵉ argument d'`UpdateGun`) : seule la touche
    /// « à bout portant » en dépend `[CRA][CONFIRMÉ EXP-020]` (relevé 2 : égal à `S + 0` sur
    /// 326 pas).
    pub in_sight: bool,
    /// Notre attaque effective au pistolet (`s16 [objet + 0x79C]`, EXP-007).
    pub attack: i32,
    /// La boîte aux lettres de la cible (`objet de la cible + 0x70`).
    pub mailbox: &'a mut Mailbox,
    /// Les coups déjà portés aux caisses pendant ce tour par l'autre Robo : le jeu n'a qu'un
    /// compteur de PV par caisse, le nôtre ne bouge qu'au tour suivant.
    pub crate_hits: &'a [CrateHit],
}

/// L'état d'une case de balle (`case + 0x05`).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum BulletState {
    /// 0 : case libre (ses autres champs gardent les valeurs de la balle précédente).
    #[default]
    Free,
    /// 1 : en vol.
    Flying,
    /// 2 : arrêtée (contre le décor).
    Stopped,
}

impl BulletState {
    /// La valeur du jeu.
    pub fn raw(self) -> u8 {
        match self {
            BulletState::Free => 0,
            BulletState::Flying => 1,
            BulletState::Stopped => 2,
        }
    }
}

/// Une case de balle (`0x330` octets à partir de `pistolet + 0x134`), champ pour champ.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Bullet {
    /// `+0x00` : le bloc de tir de la balle ; `None` tant que la case n'a jamais servi.
    pub kind: Option<ShotKind>,
    /// `+0x04` : numéro de la case.
    pub slot: u8,
    /// `+0x05` : état.
    pub state: BulletState,
    /// `+0x06` : phase du vol (0 à 2).
    pub phase: u8,
    /// `+0x07` : âge dans la phase, en pas.
    pub age: u8,
    /// `+0x08` : rang de la balle dans sa salve.
    pub index_in_volley: u8,
    /// `+0x09` : a touché (sous-étape 3).
    pub has_hit: u8,
    /// `+0x0A` : âge total + 1 ; sert d'indice dans la traînée.
    pub life: i16,
    /// `+0x0C` : numéro du tir qui l'a fait naître.
    pub shot_number: u32,
    /// `+0x10` : 1 si tirée en l'air, 0 au sol.
    pub airborne: i32,
    /// `+0x14` : pas écoulés depuis l'arrêt.
    pub stopped_for: i32,
    /// `+0x18` : position.
    pub position: Vec3,
    /// `+0x24` : direction (longueur 1).
    pub direction: Vec3,
    /// `+0x30` : traînée, les 64 dernières positions (indice = `life` modulo 64).
    pub trail: [Vec3; TRAIL_POINTS],
}

impl Default for Bullet {
    // Écrit à la main : Rust ne fournit `Default` pour les tableaux que jusqu'à 32 cases.
    fn default() -> Self {
        Bullet {
            kind: None,
            slot: 0,
            state: BulletState::Free,
            phase: 0,
            age: 0,
            index_in_volley: 0,
            has_hit: 0,
            life: 0,
            shot_number: 0,
            airborne: 0,
            stopped_for: 0,
            position: Vec3::ZERO,
            direction: Vec3::ZERO,
            trail: [Vec3::ZERO; TRAIL_POINTS],
        }
    }
}

impl Bullet {
    /// Range la position dans la traînée, puis vieillit la balle (`life + 1`).
    fn record_trail(&mut self) {
        // Le jeu prend le reste signé de `life / 64` ; `life` reste positif (une balle vit
        // au plus quelques centaines de pas).
        self.trail[(self.life as u16 as usize) % TRAIL_POINTS] = self.position;
        self.life = self.life.wrapping_add(1);
    }
}

/// L'objet pistolet (`S + 0xD08`) : l'en-tête, champ pour champ, puis les dix cases.
/// `[CRA][CONFIRMÉ EXP-019]` pour les champs comparés au relevé 4.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Gun {
    /// `+0x03` : numéro du tir, sur 7 bits (augmenté à chaque début de tir).
    pub shot_number: u8,
    /// `+0x04` : le tir en cours, `None` si le pistolet est libre.
    pub kind: Option<ShotKind>,
    /// `+0x06` : salves déjà tirées. Égal au nombre de salves : phase d'attente ; au-delà :
    /// phase de vulnérabilité.
    pub volleys_done: u16,
    /// `+0x08` : pas écoulés depuis la dernière salve ; mis à 256 au début du tir, pour que
    /// la première salve parte tout de suite.
    pub since_volley: i16,
    /// `+0x0A` : décompte de l'attente, puis de la vulnérabilité.
    pub timer: i16,
    /// `+0x10` : marque de la balle qui a touché (sous-étape 3) ; remis à 0 à chaque pas.
    pub hit_mark: i32,
    /// `+0x14` : durée de la vulnérabilité, gardée pendant toute la phase.
    pub recovery: i32,
    /// `+0x18` : balles tirées pendant ce tir.
    pub fired: i32,
    /// `+0x24` : l'opposé de la direction de la salve, pendant le seul pas de la salve
    /// (recul ?), sinon zéro.
    pub recoil: Vec3,
    /// `+0x134` : les dix cases de balles.
    pub bullets: [Bullet; BULLET_SLOTS],
    /// Les coups portés aux caisses pendant ce pas (vidé au début de chaque pas) : l'appelant
    /// les retire des PV des caisses de son monde ([`CrateHit`]).
    pub crate_hits: Vec<CrateHit>,
    /// Les effets nés pendant ce pas (vidé au début de chaque pas), dans l'ordre du jeu :
    /// l'appelant les fait naître dans le carnet **du tireur**
    /// ([`crate::effects::RoboEffects::spawn`]) `[CRA][code lu : appels 12 à 16 de
    /// RoboEffectSpawn, docs/re/systems/effects.md]`.
    pub effects: Vec<EffectBirth>,
    /// Les sons demandés pendant ce pas (vidé au début de chaque pas), dans l'ordre du jeu :
    /// tous sur le pupitre **du tireur** `[CRA][code lu : UpdateGun, EXP-057]`.
    pub sounds: Vec<GunSound>,
}

/// Un son demandé pendant le pas du pistolet (EXP-057) : une case du pupitre du tireur, ou
/// une caisse que ce coup vient de laisser sous 1 PV (`BulletHitCrate` : la case 6 de la table
/// de l'arène, `0x02025D70`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GunSound {
    Robo(RoboSound),
    CrateBroken,
}

/// Note le coup `hit` porté à une caisse ; s'il la laisse sous 1 PV (ses PV du monde, moins
/// les coups déjà portés pendant ce pas), la caisse cassée s'entend aussitôt, avant le son du
/// choc qui suit (`DamageCrate` rend 4) `[CRA][code lu ; CONFIRMÉ EXP-057]`. `others` : les
/// coups de l'autre Robo à ce tour ([`Strike::crate_hits`]).
fn hit_crate(
    others: &[CrateHit],
    crate_hits: &mut Vec<CrateHit>,
    sounds: &mut Vec<GunSound>,
    world: &CollisionWorld,
    hit: CrateHit,
) {
    let earlier: i32 = others
        .iter()
        .chain(crate_hits.iter())
        .filter(|h| h.object == hit.object)
        .map(|h| h.damage)
        .sum();
    let left = world.objects[hit.object].hp - earlier - hit.damage;
    crate_hits.push(hit);
    if left < 1 {
        sounds.push(GunSound::CrateBroken);
    }
}

/// Un effet né pendant le pas du pistolet : son genre et sa place (argument 1,0).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct EffectBirth {
    pub kind: EffectKind,
    pub position: Vec3,
}

/// Une balle arrêtée par une caisse (`msh_wbox`) lui retire des PV (`0x02025D40` →
/// `0x0202EE80`) `[CRA][CONFIRMÉ EXP-036]` (code lu ; relevé 20) : dégâts = dégâts de la
/// fiche du coup de la phase × attaque du tireur (`smulbb`, deux 16 bits signés) >> 8. Deux
/// endroits : le canon dans le décor (phase 0, `0x020FC9F4`) et la balle arrêtée en vol
/// (`0x020FCFF4`). À 0 PV ou moins, la caisse casse : un effet (`0x02035650`, 6) au centre de
/// sa boîte monté de 3,5 (`[combat + 0x2C8]`, pas écrit : dessin).
///
/// À **chaque** coup, la caisse est aussi bousculée : `DamageCrate` (`0x0202EE80`) range
/// `objet + 0x20` = direction × 2,0 ([`CrateHit::kick`]) `[CRA][code lu ; CONFIRMÉ EXP-046]`
/// (scène `canon_caisse`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct CrateHit {
    /// L'objet de collision touché.
    pub object: usize,
    pub damage: i32,
    /// La bousculade (`objet + 0x20`) : la direction du coup, remise à la longueur 1
    /// (`VEC_NormalizeOrUp`), × 2,0 (`VEC_Scale`). Canon dans la caisse : du bout du canon vers
    /// le centre du tireur (`0x020FC9B0`–`0x020FC9C4`) ; balle arrêtée : la direction de la
    /// balle (`case + 0x24`, `0x020FCFAC`–`0x020FCFC4`). Image : la caisse fait un saut de 2
    /// unités le long du coup pendant un tour, puis revient à sa place
    /// ([`crate::arena::ArenaMotion::kick`]).
    pub kick: Vec3,
}

/// La bousculade d'une caisse touchée dans la direction `direction` (voir [`CrateHit::kick`]).
fn crate_kick(direction: Vec3) -> Vec3 {
    direction.normalize_or_up().scale(Fx32::from_raw(0x2000))
}

/// Les dégâts d'une balle à une caisse : `(dégâts × attaque) >> 8`, en 16 bits signés.
fn crate_damage(damage: i16, attack: i32) -> i32 {
    (i32::from(damage) * i32::from(attack as i16)) >> 8
}

/// Ce que le Robo demande à son pistolet pendant son pas (`0x020FC0D4`) ; le pistolet fait
/// son propre pas juste après.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GunOrder {
    /// Fin du délai : le tir commence, au sol ou en l'air.
    Start(ShotKind),
    /// Le tir est interrompu (par exemple à l'atterrissage d'un tir en l'air).
    Cancel,
    /// Le tir commence, puis un coup lu au même pas l'interrompt aussitôt (deux appels de
    /// `0x020FC0D4` au même `UpdateRobo`) : le pistolet passe tout de suite à la reprise.
    StartThenCancel(ShotKind),
}

impl Gun {
    /// Un tir est-il en cours (`0x020FC00C` : `pistolet + 4` ≠ 0) ?
    pub fn is_busy(&self) -> bool {
        self.kind.is_some()
    }

    /// Le tir en est-il à la vulnérabilité ? (`0x020FBF9C` ne rend −1,0 que sinon : le Robo
    /// s'arrête net et passe à l'état 19 pendant cette phase.)
    pub fn in_recovery(&self, params: &GunParams) -> bool {
        self.kind
            .is_some_and(|kind| self.volleys_done == u16::from(params.block(kind).volleys) + 1)
    }

    /// La saleté que l'ordre `order` ajoute au pistolet : celle du bloc de tir s'il en démarre
    /// un (`GunOrder`, `0x020FC0D4` : `SoilRobo` genre 2, pistolet au repos), 0 sinon (un tir
    /// déjà en cours, ou une annulation) `[CRA][code lu]`.
    pub fn soil_of(&self, order: GunOrder, params: &GunParams) -> u16 {
        match order {
            GunOrder::Start(kind) | GunOrder::StartThenCancel(kind) if self.kind.is_none() => {
                params.block(kind).soil
            }
            _ => 0,
        }
    }

    /// Applique un ordre du Robo.
    pub fn obey(&mut self, order: GunOrder, params: &GunParams) {
        match order {
            GunOrder::Start(kind) => self.start(Some(kind), params),
            GunOrder::Cancel => self.start(None, params),
            GunOrder::StartThenCancel(kind) => {
                self.start(Some(kind), params);
                self.start(None, params);
            }
        }
    }

    /// Les balles s'éteignent (`GunQuenchBullets`, `0x020FC020`) : appelé pendant l'`UpdateRobo`
    /// du **tireur** quand une balle de l'adversaire le met à terre depuis debout (genre de
    /// coup 1 ou 2, DOWN qui commence), avant l'annulation du tir.
    ///
    /// Image : le Robo renversé lâche ses tirs ; chaque balle encore vivante dont la phase en
    /// cours le prévoit ([`PhaseParams::quench`], octet `+0x0A` de la tranche) disparaît d'un
    /// coup, avec une petite étincelle (`OVER_LOAD`) à sa place.
    ///
    /// Détail exact `[CRA][code lu ; CONFIRMÉ EXP-046]` (scène `surcharge`, 8 balles de
    /// `GU_TRAP` éteintes) : les dix cases dans l'ordre ; une case vivante (`+0x05` ≠ 0, en vol
    /// comme arrêtée) dont la tranche de sa phase (`+0x06`) a l'octet `+0x0A` non nul est
    /// libérée (`+0x05` = 0 ; ses autres champs restent). Rend les places des balles éteintes,
    /// dans l'ordre des cases : l'appelant y fait naître un `OVER_LOAD` chacune, dans le carnet
    /// du tireur. C'est un effet de **jeu** : une balle éteinte ne touche plus.
    pub fn quench(&mut self, params: &GunParams) -> Vec<Vec3> {
        let mut places = Vec::new();
        for bullet in &mut self.bullets {
            let Some(kind) = bullet.kind else { continue };
            if bullet.state == BulletState::Free {
                continue;
            }
            // Une case vivante a toujours une phase de 0 à 2 (elle est libérée après la 3ᵉ).
            let phase = &params.block(kind).phases[usize::from(bullet.phase).min(2)];
            if phase.quench {
                bullet.state = BulletState::Free;
                places.push(bullet.position);
            }
        }
        places
    }

    /// Démarre un tir (`0x020FC0D4`, appelé par `UpdateRobo` à la fin du délai), ou l'annule
    /// avec `None`. `[CRA]` code lu ; démarrage `[CONFIRMÉ EXP-019]` (relevé 4), annulation
    /// jamais relevée.
    ///
    /// - Démarrer pendant un tir ne fait rien.
    /// - Annuler un tir dont des salves restent à tirer saute à la vulnérabilité, avec la
    ///   valeur de la fiche **sans** le multiplicateur du corps.
    pub fn start(&mut self, request: Option<ShotKind>, params: &GunParams) {
        match request {
            Some(kind) => {
                if self.kind.is_some() {
                    return;
                }
                self.kind = Some(kind);
                self.timer = 0;
                self.volleys_done = 0;
                self.since_volley = 0x100;
                self.shot_number = self.shot_number.wrapping_add(1) & 0x7F;
            }
            None => {
                let Some(kind) = self.kind else { return };
                let block = params.block(kind);
                if self.volleys_done <= u16::from(block.volleys) {
                    self.timer = i16::from(block.recovery);
                    self.volleys_done = u16::from(block.volleys) + 1;
                }
            }
        }
    }

    /// Un pas d'`UpdateGun` : la rafale (une salve peut faire naître des balles), puis le vol
    /// de chaque balle et sa touche contre la cible. Rend `true` si une salve est partie à ce
    /// pas. Sans `strike` (pas de cible), aucune balle ne touche.
    pub fn step(
        &mut self,
        params: &GunParams,
        aim: &Aim,
        world: &CollisionWorld,
        rand: &mut Rand,
        mut strike: Option<&mut Strike<'_>>,
    ) -> bool {
        // Un drapeau par case (`sp + 0x194`, remis à 0 au début du pas) : « cette balle touche
        // quoi qu'il arrive », levé à bout portant ou contre le décor.
        let mut forced = [false; BULLET_SLOTS];
        self.hit_mark = 0;
        self.recoil = Vec3::ZERO;
        self.crate_hits.clear();
        self.effects.clear();
        self.sounds.clear();
        let volley = self.burst(params, aim, world, strike.as_deref(), &mut forced);
        let crate_hits = &mut self.crate_hits;
        let effects = &mut self.effects;
        let sounds = &mut self.sounds;
        for (slot, bullet) in self.bullets.iter_mut().enumerate() {
            // `let … else` : une case qui n'a jamais servi n'a pas de bloc ; rien à faire.
            let Some(kind) = bullet.kind else { continue };
            let block = params.block(kind);
            // `as_deref_mut` prête la cible à chaque balle tour à tour (un prêt par tour de
            // boucle), sans la donner pour de bon à la première.
            let marked = match bullet.state {
                BulletState::Free => false,
                BulletState::Flying => fly(
                    bullet,
                    block,
                    params,
                    aim,
                    world,
                    rand,
                    strike.as_deref_mut(),
                    &mut forced[slot],
                    crate_hits,
                    effects,
                    sounds,
                ),
                BulletState::Stopped => {
                    rest(bullet, block, aim, strike.as_deref_mut(), effects, sounds)
                }
            };
            // La balle a touché une cible qui recevait les coups : l'en-tête garde sa marque,
            // `numéro du tir × 10 + rang dans la salve`.
            if marked {
                self.hit_mark = (bullet.shot_number as i32)
                    .wrapping_mul(10)
                    .wrapping_add(i32::from(bullet.index_in_volley));
            }
        }
        volley
    }

    /// La partie « métronome » d'`UpdateGun`.
    fn burst(
        &mut self,
        params: &GunParams,
        aim: &Aim,
        world: &CollisionWorld,
        strike: Option<&Strike<'_>>,
        forced: &mut [bool; BULLET_SLOTS],
    ) -> bool {
        let Some(kind) = self.kind else { return false };
        let block = params.block(kind);
        let volleys = u16::from(block.volleys);

        // Phase 1 : les salves.
        if self.volleys_done < volleys {
            // Le jeu compare d'abord, puis augmente : le pas de la salve n'augmente pas le
            // compteur, d'où `interval + 1` pas d'une salve à la suivante.
            if self.since_volley < i16::from(block.interval) {
                self.since_volley = self.since_volley.wrapping_add(1);
                return false;
            }
            self.fire_volley(kind, block, aim, world, strike, forced);
            self.since_volley = 0;
            self.volleys_done = self.volleys_done.wrapping_add(1);
            if self.volleys_done >= volleys {
                match kind {
                    // Au sol : l'attente commence.
                    ShotKind::Ground => self.timer = i16::from(params.last_volley_wait),
                    // En l'air : pas d'attente, la vulnérabilité commence tout de suite.
                    ShotKind::Air => {
                        self.volleys_done = self.volleys_done.wrapping_add(1);
                        self.start_recovery(block, params.stun_time);
                    }
                }
            }
            return true;
        }

        // Phase 2 : l'attente ; à sa fin, la vulnérabilité commence.
        self.timer = self.timer.wrapping_sub(1);
        if self.volleys_done == volleys {
            if self.timer <= 0 {
                self.volleys_done = self.volleys_done.wrapping_add(1);
                self.start_recovery(block, params.stun_time);
            }
            return false;
        }

        // Phase 3 : la vulnérabilité ; à sa fin, le pistolet est libre.
        if self.timer <= 0 {
            self.kind = None;
            self.volleys_done = 0;
            self.recovery = 0;
            self.fired = 0;
        }
        false
    }

    /// Vulnérabilité = `(recovery × stun_time) >> 8`, rangée en 32 bits (`+0x14`) et en 16
    /// bits pour le décompte (`+0x0A`), comme dans le jeu.
    fn start_recovery(&mut self, block: &ShotParams, stun_time: i16) {
        self.recovery = i32::from(block.recovery).wrapping_mul(i32::from(stun_time)) >> 8;
        self.timer = self.recovery as i16;
    }

    /// Une salve (`0x020FC708`–`0x020FCA60`) : `per_volley` balles naissent au bout du canon.
    ///
    /// Image : on vise (du canon vers la cible), on vérifie que le canon n'est pas déjà dans
    /// un mur (segment du centre du Robo jusqu'au canon), puis chaque balle prend une case.
    fn fire_volley(
        &mut self,
        kind: ShotKind,
        block: &ShotParams,
        aim: &Aim,
        world: &CollisionWorld,
        strike: Option<&Strike<'_>>,
        forced: &mut [bool; BULLET_SLOTS],
    ) {
        let mut aim_line = aim.target - aim.muzzle;
        if !block.keep_height {
            aim_line.y = Fx32::ZERO;
        }
        let start_direction = aim_line.normalize_or_up();
        // Canon dans le décor : la balle naît déjà arrêtée, au point touché.
        let blocked = world.cast_ray(aim.own_center, aim.muzzle);

        for index in 0..block.per_volley {
            let slot = self.pick_slot();
            let bullet = &mut self.bullets[slot];
            bullet.kind = Some(kind);
            bullet.airborne = i32::from(kind == ShotKind::Air);
            bullet.slot = slot as u8;
            bullet.state = BulletState::Flying;
            bullet.age = 0;
            bullet.phase = 0;
            bullet.position = aim.muzzle;
            // Touche « à bout portant » (`0x020FC868`–`0x020FC8B8`) : le centre de la cible est
            // à moins de `rayon + nez de la phase 0` du canon, le canon n'est pas dans le décor
            // et on voit la cible. La balle est alors marquée : elle touchera à son premier pas.
            if let Some(strike) = strike {
                let near = (aim.target - bullet.position).length();
                if near < strike.radius + block.phases[0].nose
                    && blocked.is_none()
                    && strike.in_sight
                {
                    forced[slot] = true;
                }
            }
            let mut direction = start_direction.rotate_y(block.yaw_offset);
            let axis = direction.cross(UP_Y);
            rotate(&mut direction, axis, block.pitch_offset);
            bullet.direction = direction;
            bullet.life = 0;
            bullet.has_hit = 0;
            bullet.index_in_volley = index;
            bullet.shot_number = u32::from(self.shot_number);
            bullet.trail[0] = bullet.position;
            self.fired = self.fired.wrapping_add(1);
            bullet.life = 1;
            if let Some(hit) = blocked {
                bullet.position = hit.point;
                bullet.state = BulletState::Stopped;
                bullet.age = 0;
                bullet.trail[0] = hit.point;
                // Une caisse entre le centre et le canon : elle prend les dégâts de la
                // phase 0 (`0x020FC9C8`–`0x020FC9F4`).
                if let Some(strike) = strike
                    && world.objects[hit.object].is_wbox()
                {
                    let crate_hit = CrateHit {
                        object: hit.object,
                        damage: crate_damage(block.phases[0].hit.damage, strike.attack),
                        kick: crate_kick(aim.own_center - aim.muzzle),
                    };
                    hit_crate(
                        strike.crate_hits,
                        &mut self.crate_hits,
                        &mut self.sounds,
                        world,
                        crate_hit,
                    );
                }
                // Le son du choc, une fois par balle (`0x020FCA00`).
                self.sounds.push(GunSound::Robo(RoboSound::GunHitWall));
                // Le choc contre le décor, une fois par balle (appel 12, `0x020FCA24`) ; le
                // jeu relit le point dans le bloc résultat après la caisse : le même
                // `[CRA][CONFIRMÉ EXP-046]` (scène `canon_caisse`).
                self.effects.push(EffectBirth {
                    kind: EffectKind::GunWallHit,
                    position: hit.point,
                });
            }
        }
        // L'étoile du canon, une fois par salve d'au moins une balle, après les chocs
        // (appel 13, `0x020FCAEC`).
        if block.per_volley >= 1 {
            // Le son de la salve, juste avant (`0x020FCAB0`).
            self.sounds.push(GunSound::Robo(RoboSound::GunVolley));
            self.effects.push(EffectBirth {
                kind: EffectKind::GunFire,
                position: aim.muzzle,
            });
        }
        self.recoil = -start_direction;
    }

    /// La case d'une nouvelle balle : la première libre ; sinon la plus vieille (la première
    /// en cas d'égalité). Le jeu suit la plus vieille **avant** de regarder si la case est
    /// libre, ce qui ne change pas le résultat.
    fn pick_slot(&self) -> usize {
        let (mut oldest, mut oldest_life) = (0, 0i32);
        for (slot, bullet) in self.bullets.iter().enumerate() {
            if i32::from(bullet.life) > oldest_life {
                oldest_life = i32::from(bullet.life);
                oldest = slot;
            }
            if bullet.state == BulletState::Free {
                return slot;
            }
        }
        oldest
    }
}

/// Un pas d'une balle en vol (`0x020FCD0C`–`0x020FD558`). Rend `true` si elle a touché une
/// cible qui recevait les coups (le pistolet garde alors sa marque).
#[allow(clippy::too_many_arguments)] // les arguments mêmes d'`UpdateGun`, un par un
fn fly(
    bullet: &mut Bullet,
    block: &ShotParams,
    params: &GunParams,
    aim: &Aim,
    world: &CollisionWorld,
    rand: &mut Rand,
    strike: Option<&mut Strike<'_>>,
    forced: &mut bool,
    crate_hits: &mut Vec<CrateHit>,
    effects: &mut Vec<EffectBirth>,
    sounds: &mut Vec<GunSound>,
) -> bool {
    let phase = block.phases[usize::from(bullet.phase)];
    // On passe des copies (rang, phase, âge) : prêter toute la balle en lecture pendant qu'on
    // modifie sa direction serait refusé par Rust (deux prêts qui se chevauchent).
    let (index, phase_number, age) = (bullet.index_in_volley, bullet.phase, bullet.age);
    spread(&mut bullet.direction, block, index, phase_number, age, rand);
    let goal = if phase.track_self {
        aim.own_center
    } else {
        aim.target
    };
    turn_toward(
        &mut bullet.direction,
        goal - bullet.position,
        params.homing_front_only,
        &phase,
        1,
    );
    bullet.direction = bullet.direction.normalize_or_up();

    // Avancer, puis regarder `speed + nose` devant l'ancienne position.
    let from = bullet.position;
    bullet.position = Vec3::mul_add(phase.speed, bullet.direction, from);
    // `sp + 0x158` dans le jeu : le dernier vecteur calculé ; c'est lui qu'`AddHit` recevra.
    // Ici le déplacement du pas (longueur `speed`).
    let mut last = bullet.position - from;
    let probe = Vec3::mul_add(phase.speed + phase.nose, bullet.direction, from);
    if let Some(hit) = world.cast_ray(from, probe) {
        // Arrêtée, reposée à `nose` devant la surface touchée.
        bullet.state = BulletState::Stopped;
        bullet.stopped_for = 0;
        bullet.position = Vec3::mul_add(phase.nose, hit.normal, hit.point);
        // Touche « contre le décor » (`0x020FCE64`–`0x020FCFA8`) : le dernier bout de trajet,
        // de `from` au point d'arrêt, passe-t-il près du centre ? Le drapeau est levé (ou
        // baissé !) seulement si le centre n'est pas en arrière de `from`.
        if let Some(strike) = strike.as_deref() {
            let segment = bullet.position - from;
            last = segment;
            if segment.is_nonzero() {
                let dir = segment.normalize();
                last = dir;
                let r = strike.radius;
                match nearest(aim.target, from, bullet.position, dir) {
                    Nearest::BeforeStart => {}
                    Nearest::PastEnd => *forced = distance(aim.target, bullet.position) < r,
                    Nearest::Between(p) => *forced = distance(aim.target, p) < r + phase.nose,
                }
            }
            // Arrêtée par une caisse : elle prend les dégâts de la phase
            // (`0x020FCFC8`–`0x020FCFF4`).
            if world.objects[hit.object].is_wbox() {
                let crate_hit = CrateHit {
                    object: hit.object,
                    damage: crate_damage(phase.hit.damage, strike.attack),
                    kick: crate_kick(bullet.direction),
                };
                hit_crate(strike.crate_hits, crate_hits, sounds, world, crate_hit);
            }
        }
        // Le son du choc (`0x020FD000`), puis le choc contre le décor, au point touché (pas la
        // place reculée de la balle) (appel 14, `0x020FD024`).
        sounds.push(GunSound::Robo(RoboSound::GunHitWall));
        effects.push(EffectBirth {
            kind: EffectKind::GunWallHit,
            position: hit.point,
        });
    }
    bullet.record_trail();
    // Touche « en vol » (`0x020FD06C`–`0x020FD444`).
    let marked = match strike {
        Some(strike) => touch_in_flight(
            bullet, &phase, aim.target, strike, *forced, &mut last, sounds,
        ),
        None => false,
    };
    // L'éclat de la touche, à la place de la balle, si la boîte de la cible était ouverte
    // (appel 15, `0x020FD414`).
    if marked {
        effects.push(EffectBirth {
            kind: EffectKind::Hit,
            position: bullet.position,
        });
    }

    if bullet.state != BulletState::Flying {
        return marked;
    }
    // Les phases : à la fin d'une phase, on passe à la suivante qui dure (les phases de durée
    // 0 sont sautées) ; après la dernière, la balle disparaît.
    bullet.age = bullet.age.wrapping_add(1);
    if i32::from(bullet.age) < i32::from(phase.duration) {
        return marked;
    }
    bullet.phase += 1;
    // Le second son du pistolet, au passage à sa phase (`0x020FD50C`), avant le saut des
    // phases de durée nulle.
    if bullet.phase == params.sound_phase {
        sounds.push(GunSound::Robo(RoboSound::GunPhase));
    }
    while bullet.phase < 3 && block.phases[usize::from(bullet.phase)].duration == 0 {
        bullet.phase += 1;
    }
    if bullet.phase >= 3 {
        bullet.state = BulletState::Free;
    }
    bullet.age = 0;
    marked
}

/// La touche d'une balle en vol, après son avance (`0x020FD06C`–`0x020FD444`).
///
/// 1. la gélule de la traînée (si la phase en a une) ;
/// 2. la position actuelle, à moins de `rayon + nez` du centre (sauf balle arrêtée) ;
/// 3. une balle qui a déjà touché, ou arrêtée dans le décor après son 2ᵉ pas, ne touche plus…
///    sauf si son drapeau est levé (bout portant, décor).
///
/// Si elle touche : un coup dans la boîte aux lettres de la cible, et la balle s'arrête.
fn touch_in_flight(
    bullet: &mut Bullet,
    phase: &PhaseParams,
    center: Vec3,
    strike: &mut Strike<'_>,
    forced: bool,
    last: &mut Vec3,
    sounds: &mut Vec<GunSound>,
) -> bool {
    let mut hit = sweep_trail(bullet, phase, center, strike.radius, last);
    let near = distance(center, bullet.position) < strike.radius + phase.nose;
    if near && bullet.state != BulletState::Stopped {
        hit = true;
    }
    let mut lands = hit && bullet.has_hit == 0;
    if bullet.life > 2 && bullet.state == BulletState::Stopped {
        lands = false;
    }
    if !lands && !forced {
        return false;
    }
    deposit(bullet, phase, strike, *last);
    bullet.state = BulletState::Stopped;
    bullet.stopped_for = 0;
    bullet.has_hit = 1;
    let open = strike.mailbox.open != 0;
    // Le son de la touche (`0x020FD420`), ou celui du coup qui ne prend pas (`0x020FD444`).
    sounds.push(GunSound::Robo(touch_sound(open)));
    open
}

/// Le son d'une balle qui touche : boîte de la cible ouverte ou fermée.
fn touch_sound(open: bool) -> RoboSound {
    if open {
        RoboSound::GunHitRobo
    } else {
        RoboSound::GunHitGuarded
    }
}

/// Le coup d'une balle (appel d'`AddHit` depuis `UpdateGun`) : genre = tir au sol (1) ou en
/// l'air (2), facteur 256, type 0.
fn deposit(bullet: &Bullet, phase: &PhaseParams, strike: &mut Strike<'_>, direction: Vec3) {
    let blow = Blow {
        // `airborne + 1`, rangé sur 16 bits par `AddHit`.
        kind: bullet.airborne.wrapping_add(1) as i16,
        direction,
        attack: strike.attack,
        scale: 0x100,
        class: 0,
    };
    strike.mailbox.add(&blow, &phase.hit);
}

/// La gélule de la traînée (`0x020FD074`–`0x020FD300`, et sa copie pour les balles arrêtées
/// `0x020FD628`–`0x020FD8C0`) `[CRA][CONFIRMÉ EXP-026]` (relevé 5, `GU_V_LASER` : en vol, la
/// traînée touche alors que la tête est trop loin ; arrêtée, elle touche l'adversaire qui y
/// entre ; films identiques au jeu).
///
/// Image : la traînée (les positions passées) est coupée en au plus 4 morceaux de `pas`
/// positions, `pas = (stop_time + 3) / 4`, du plus récent au plus ancien ; on cherche sur chaque
/// morceau le point le plus proche du centre. Un bout compte à moins de `rayon`, un point entre
/// les deux à moins de `rayon + nez` (asymétrie du jeu, reproduite telle quelle).
fn sweep_trail(
    bullet: &Bullet,
    phase: &PhaseParams,
    center: Vec3,
    radius: Fx32,
    last: &mut Vec3,
) -> bool {
    let spacing = (i32::from(phase.stop_time) + 3) / 4;
    if spacing == 0 {
        return false;
    }
    // L'indice de la position la plus récente ; `(i + 64) & 63` comme le jeu.
    let newest = i32::from(bullet.life) - 1;
    let at = |i: i32| bullet.trail[(i.wrapping_add(0x40) & 0x3F) as usize];
    for k in 0..4 {
        let older = newest.wrapping_sub(spacing.wrapping_mul(k + 1));
        let newer = newest.wrapping_sub(spacing.wrapping_mul(k));
        // Le dernier morceau va jusqu'à la naissance (`trail[0]`). Quand le début du morceau
        // est déjà avant la naissance, le jeu prend la position **la plus récente** comme autre
        // bout (et non `newer`) : curiosité lue dans le code, gardée.
        let (a, b, final_piece) = if older > 0 {
            (at(newer), at(older), false)
        } else if newer > 0 {
            (at(newest), bullet.trail[0], true)
        } else {
            (bullet.trail[0], bullet.trail[0], true)
        };
        let piece = a - b;
        *last = piece;
        if piece.is_nonzero() {
            let dir = piece.normalize();
            *last = dir;
            let hit = match nearest(center, b, a, dir) {
                Nearest::BeforeStart => distance(center, b) < radius,
                Nearest::PastEnd => distance(center, a) < radius,
                Nearest::Between(p) => distance(center, p) < radius + phase.nose,
            };
            if hit {
                return true;
            }
        }
        if final_piece {
            break;
        }
    }
    false
}

/// Où tombe, sur le segment `start → end` de direction `dir` (longueur 1), le point le plus
/// proche de `center` ? Par les produits scalaires, comme le jeu (`VEC_DotProduct`).
enum Nearest {
    /// Avant `start`.
    BeforeStart,
    /// Après `end`.
    PastEnd,
    /// Entre les deux, à ce point (`VEC_MultAdd`).
    Between(Vec3),
}

fn nearest(center: Vec3, start: Vec3, end: Vec3, dir: Vec3) -> Nearest {
    let along = center.dot(dir);
    let from = start.dot(dir);
    if along < from {
        Nearest::BeforeStart
    } else if along > end.dot(dir) {
        Nearest::PastEnd
    } else {
        Nearest::Between(Vec3::mul_add(along - from, dir, start))
    }
}

/// `VEC_Mag(center − point)`, l'ordre exact du jeu.
fn distance(center: Vec3, point: Vec3) -> Fx32 {
    (center - point).length()
}

/// Un pas d'une balle arrêtée (`0x020FD55C`–`0x020FD980`) : elle reste `stop_time + 2` pas,
/// moins si sa traînée a fini de s'effacer ; sa traînée peut encore toucher la cible (une fois).
/// Rend `true` si elle a touché une cible qui recevait les coups.
fn rest(
    bullet: &mut Bullet,
    block: &ShotParams,
    aim: &Aim,
    strike: Option<&mut Strike<'_>>,
    effects: &mut Vec<EffectBirth>,
    sounds: &mut Vec<GunSound>,
) -> bool {
    let phase = usize::from(bullet.phase).min(2);
    let stopped_for = bullet.stopped_for;
    bullet.stopped_for = stopped_for.wrapping_add(1);
    if stopped_for > i32::from(block.phases[phase].stop_time) {
        bullet.state = BulletState::Free;
    }
    // La traînée dure au plus la somme des phases restantes.
    let duration = |p: usize| i32::from(block.phases[p].duration);
    let limit = match bullet.phase {
        0 => duration(2) + (duration(0) + duration(1)),
        1 => duration(1) + duration(2),
        _ => duration(2),
    };
    bullet.age = bullet.age.wrapping_add(1);
    if i32::from(bullet.age) > limit {
        bullet.state = BulletState::Free;
    }
    bullet.record_trail();
    // La traînée contre la cible, même si la case vient d'être libérée (le jeu ne regarde pas
    // l'état ici) ; la balle ne bouge plus et ne change pas d'état si elle touche.
    let Some(strike) = strike else { return false };
    let params = block.phases[phase];
    let mut last = Vec3::ZERO;
    if !sweep_trail(bullet, &params, aim.target, strike.radius, &mut last) || bullet.has_hit != 0 {
        return false;
    }
    deposit(bullet, &params, strike, last);
    bullet.has_hit = 1;
    let marked = strike.mailbox.open != 0;
    // L'éclat de la touche, au centre de la cible, si sa boîte était ouverte (appel 16,
    // `0x020FD950`) ; puis le son de la touche (`0x020FD95C`), ou celui du coup qui ne prend
    // pas.
    if marked {
        effects.push(EffectBirth {
            kind: EffectKind::Hit,
            position: aim.target,
        });
    }
    sounds.push(GunSound::Robo(touch_sound(marked)));
    marked
}

/// La dispersion (`0x020FC4EC`), une seule fois : au premier pas de la phase `spread_range`.
///
/// Image : un éventail fixe (chaque balle d'une salve un peu plus tournée que la précédente),
/// puis deux petits coups de pouce au hasard, l'un vers le côté, l'autre vers le haut.
/// **Les deux tirages ont lieu même si l'amplitude vaut 0** : il faut les faire aussi, sinon
/// le générateur se décale (EXP-019, relevé 4 : 2 tirages par balle).
fn spread(
    direction: &mut Vec3,
    block: &ShotParams,
    index: u8,
    phase: u8,
    age: u8,
    rand: &mut Rand,
) {
    if block.spread_range != phase || age != 0 {
        return;
    }
    let (side, over) = fan(direction, block, index);
    for axis in [side, over] {
        // Un tirage de 1 à 4096, mis à l'échelle de l'amplitude (produit 64 bits arrondi),
        // centré sur 0.
        let draw = i64::from(rand.draw(0xFFF)) + 1;
        let scaled = ((draw * i64::from(block.spread) + 0x800) >> 12) as i32;
        let angle = scaled.wrapping_sub(i32::from(block.spread) >> 1);
        rotate(direction, axis, Angle::from_raw(angle as u16));
    }
}

/// L'éventail d'une salve (le début de `BulletSpread`, sans tirage) : la balle `index` tournée
/// de `fan_base + index × fan_step` ; rend les deux axes « côté » et « dessus ».
fn fan(direction: &mut Vec3, block: &ShotParams, index: u8) -> (Vec3, Vec3) {
    if !direction.is_nonzero() {
        *direction = Vec3::UP_Z;
    }
    // Deux axes à angle droit autour de la direction : « côté » et « dessus ».
    let side = UP_Y.cross(*direction).normalize_or_up();
    let over = side.cross(*direction);
    let fan = i32::from(block.fan_step)
        .wrapping_mul(i32::from(index))
        .wrapping_add(i32::from(block.fan_base));
    let fan_axis = if block.fan_around_up { over } else { side };
    rotate(
        direction,
        fan_axis,
        Angle::from_raw(fan.wrapping_neg() as u16),
    );
    (side, over)
}

/// Le virage vers le but (`0x020FC21C`, notre nom `TurnToward`) : au plus `yaw_rate` autour
/// de la verticale, puis au plus `pitch_rate` vers le haut ou le bas, chacun × `times` (1 pour
/// un pas de vol ; la durée d'une phase entière pour les prédictions de l'IA).
fn turn_toward(
    direction: &mut Vec3,
    want: Vec3,
    front_only: bool,
    phase: &PhaseParams,
    times: i32,
) {
    let ahead = want.is_nonzero() && (!front_only || want.dot(*direction).raw() > 0);
    if !ahead && !phase.track_self {
        return;
    }
    // Le jeu normalise `want` sans vérifier qu'il est non nul (`track_self` et but atteint
    // pile) : le vecteur nul reste nul (division par 0 du matériel, EXP-024), et la suite
    // tourne alors vers (0, 0, 1) à plat, sans pente `[HYPOTHÈSE, hors d'atteinte : chemin jamais relevé]` (chemin du code lu,
    // jamais relevé : `track_self` n'existe pas sur le Basic Gun).
    let want = want.normalize();

    // 1. Autour de la verticale : on compare les deux directions vues de dessus.
    let mut want_flat = Vec3::new(want.x, Fx32::ZERO, want.z);
    if !want_flat.is_nonzero() {
        want_flat = Vec3::UP_Z;
    }
    let flat = Vec3::new(direction.x, Fx32::ZERO, direction.z);
    if flat.is_nonzero() {
        let max = i32::from(phase.yaw_rate).wrapping_mul(times);
        // Le signe du produit vectoriel dit de quel côté tourner.
        let sign = if want_flat.cross(flat).y.raw() < 0 {
            1
        } else {
            -1
        };
        let gap = i32::from(angle_between(want_flat, flat).raw());
        let turn = if gap > max { max & 0xFFFF } else { gap };
        *direction = direction.rotate_y(Angle::from_raw(turn.wrapping_mul(sign) as u16));
    }

    // 2. Vers le haut ou le bas : on compare les inclinaisons, autour de l'axe « côté ».
    let axis = UP_Y.cross(*direction);
    let flat = Vec3::new(direction.x, Fx32::ZERO, direction.z);
    let want_flat = Vec3::new(want.x, Fx32::ZERO, want.z);
    // Le but est-il derrière, vu de dessus (plus d'un quart de tour) ?
    let behind = angle_between(flat, want_flat).raw() > 0x4000;
    let pitch = |v: Vec3| Angle::atan2(v.y, (v.x * v.x + v.z * v.z).sqrt()).raw();
    let mut ours = pitch(*direction);
    if behind {
        ours = 0x4000u16.wrapping_sub(ours);
    }
    let theirs = pitch(want);
    let gap = i32::from(ours.wrapping_add(0x8000)) - i32::from(theirs.wrapping_add(0x8000));
    let max = i32::from(phase.pitch_rate).wrapping_mul(times);
    let turn = if gap.wrapping_abs() > max {
        let sign = if gap > 0 { 1 } else { -1 };
        (max & 0xFFFF).wrapping_mul(sign)
    } else {
        gap
    };
    rotate(direction, axis, Angle::from_raw(turn as u16));
}

/// `VEC_RotateAxis` en place : si l'axe est nul ou parallèle au vecteur, le jeu ne touche pas
/// au vecteur.
fn rotate(v: &mut Vec3, axis: Vec3, angle: Angle) {
    if let Some(turned) = v.rotate_axis(axis, angle) {
        *v = turned;
    }
}

/// Le tireur dont l'IA prédit les balles : son pistolet, tel que la fin du pas précédent l'a
/// laissé.
#[derive(Clone, Copy, Debug)]
pub struct Shooter<'a> {
    pub gun: &'a Gun,
    pub params: &'a GunParams,
    /// Il est en l'air (`S + 1` = 2) : un tir partirait du bloc « air ».
    pub airborne: bool,
    /// Le bout de son canon (`pistolet + 0x30`).
    pub muzzle: Vec3,
    /// Le centre de son corps (`S + 0x308`), visé par une phase `track_self`.
    pub own_center: Vec3,
}

impl Shooter<'_> {
    /// En combien de pas un tir qui partirait maintenant toucherait une boule de rayon `radius`
    /// posée en `target` (`AiPredictGunHitSteps`, `0x02103A74`) `[CRA][code lu]` ; 0 : aucune
    /// balle de la salve ne la toucherait.
    ///
    /// Image : un brouillon du vol, à grands traits. Chaque balle de la salve part du canon,
    /// et chaque phase de son vol est faite **d'un seul coup** : un virage (les vitesses de
    /// virage × la durée de la phase), puis un segment droit de `vitesse × durée`. Si la cible
    /// est près du segment (et qu'aucun mur ne les sépare), on compte les pas jusqu'à elle ;
    /// un mur sur le segment arrête la balle.
    pub fn shot_steps(&self, target: Vec3, radius: Fx32, world: &CollisionWorld) -> i32 {
        let block = self.params.block(if self.airborne {
            ShotKind::Air
        } else {
            ShotKind::Ground
        });
        // La visée de départ, comme une vraie salve ; sa hauteur perdue sert aussi de
        // direction voulue à la phase 0.
        let mut aim = target - self.muzzle;
        if !block.keep_height {
            aim.y = Fx32::ZERO;
        }
        let mut start = aim.normalize_or_up().rotate_y(block.yaw_offset);
        let axis = start.cross(UP_Y);
        rotate(&mut start, axis, block.pitch_offset);
        for index in 0..block.per_volley {
            let (mut want, mut direction, mut position) = (aim, start, self.muzzle);
            let mut steps = 0i32;
            for (k, phase) in block.phases.iter().enumerate() {
                if phase.duration < 1 {
                    break;
                }
                let duration = i32::from(phase.duration);
                let length = Fx32::from_raw(phase.speed.raw().wrapping_mul(duration));
                if phase.track_self {
                    want = self.own_center - position;
                }
                if usize::from(block.spread_range) == k {
                    fan(&mut direction, block, index);
                }
                turn_toward(
                    &mut direction,
                    want,
                    self.params.homing_front_only,
                    phase,
                    duration,
                );
                let gap = (target - position).length();
                let reach = radius + phase.nose;
                let once = direction.normalize_or_up();
                let end = Vec3::mul_add(length, once, position);
                if gap < reach + length {
                    // Le point du segment le plus proche de la cible.
                    let d = once.normalize();
                    let (t, from, to) = (target.dot(d), position.dot(d), end.dot(d));
                    let near = if t < from {
                        target - position
                    } else if to < t {
                        target - end
                    } else {
                        target - Vec3::mul_add(t - from, d, position)
                    };
                    if near.length() < reach {
                        if world.cast_ray(position, target).is_some() {
                            // Un mur entre la balle et la cible : cette balle-ci s'arrête.
                            break;
                        }
                        // `Div32Signed` (arrondie vers zéro) ; une vitesse nulle : jamais vue.
                        let n = (gap - phase.nose - radius)
                            .raw()
                            .checked_div(phase.speed.raw())
                            .unwrap_or(0)
                            .wrapping_add(1);
                        return steps.wrapping_add(if n < 0 { 1 } else { n });
                    }
                }
                if world.cast_ray(position, end).is_some() {
                    break;
                }
                direction = once.normalize_or_up();
                position = Vec3::mul_add(length, direction, position);
                want = target - position;
                steps = steps.wrapping_add(duration);
            }
        }
        0
    }

    /// En combien de pas une des balles en vol toucherait une boule de rayon `radius` qui part
    /// de `target` et avance de `velocity` par pas (`AiPredictBulletHitSteps`, `0x021045D8`)
    /// `[CRA][code lu]` : le plus petit nombre de pas des balles qui touchent ; −1 si des balles
    /// volent sans toucher ; −2 sans balle en vol.
    ///
    /// Chaque balle finit sa phase en cours tout droit, puis fait chacune des suivantes d'un
    /// seul coup (dispersion de la phase, avec ses deux tirages ; virage × la durée ; segment).
    /// La cible et la balle sont deux boules qui bougent ([`spheres_meet`], rayon de la balle :
    /// le « nez » de sa phase **en cours**) ; une rencontre compte si aucun mur ne coupe la
    /// balle avant elle. Le virage vise depuis la place **actuelle** de la balle, pas depuis sa
    /// place avancée (code lu : `case + 0x18`, recopié tel quel).
    pub fn bullet_steps(
        &self,
        target: Vec3,
        velocity: Vec3,
        radius: Fx32,
        world: &CollisionWorld,
        rand: &mut Rand,
    ) -> i32 {
        let (mut best, mut flying) = (None::<i32>, false);
        for bullet in &self.gun.bullets {
            if bullet.state != BulletState::Flying {
                continue;
            }
            let Some(kind) = bullet.kind else { continue };
            flying = true;
            let block = self.params.block(kind);
            let current = usize::from(bullet.phase);
            let Some(nose) = block.phases.get(current).map(|p| p.nose) else {
                continue;
            };
            let (mut aim, mut position) = (target, bullet.position);
            let mut direction = bullet.direction;
            let mut total = 0i32;
            let mut hit = false;
            for (k, phase) in block.phases.iter().enumerate().skip(current) {
                let steps = if k == current {
                    i32::from(phase.duration) - i32::from(bullet.age)
                } else {
                    let index = bullet.index_in_volley;
                    spread(&mut direction, block, index, k as u8, 0, rand);
                    let goal = if phase.track_self {
                        self.own_center
                    } else {
                        aim
                    };
                    let duration = i32::from(phase.duration);
                    turn_toward(
                        &mut direction,
                        goal - bullet.position,
                        self.params.homing_front_only,
                        phase,
                        duration,
                    );
                    if direction.is_nonzero() {
                        direction = direction.normalize();
                    }
                    duration
                };
                if steps <= 0 {
                    continue;
                }
                let times = |v: Vec3| Vec3::from_raw(v.raw().map(|c| c.wrapping_mul(steps)));
                let aim_move = times(velocity);
                let bullet_move = times(direction.scale(phase.speed));
                if let Some(t) = spheres_meet(aim, aim_move, radius, position, bullet_move, nose) {
                    let meet = Vec3::mul_add(t, bullet_move, position);
                    if world.cast_ray(position, meet).is_none() {
                        total = total.wrapping_add(t.raw().wrapping_mul(steps));
                        hit = true;
                        break;
                    }
                }
                aim += aim_move;
                position += bullet_move;
                total = total.wrapping_add(steps.wrapping_mul(0x1000));
            }
            if hit && best.is_none_or(|b| total < b) {
                best = Some(total);
            }
        }
        match best {
            Some(total) => total >> 12,
            None if flying => -1,
            None => -2,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Le Basic Gun sur `SP_07` (fiches `gun001` et `SP_07`, EXP-019).
    fn basic() -> GunParams {
        let phase = PhaseParams {
            nose: Fx32::from_raw(0x3000),
            stop_time: 0,
            track_self: false,
            quench: true,
            duration: 13,
            yaw_rate: 182,
            pitch_rate: 182,
            speed: Fx32::from_raw(0x4666),
            hit: HitParams {
                damage: 26,
                hit_1a: 280,
                ..HitParams::default()
            },
        };
        let straight = PhaseParams {
            duration: 68,
            yaw_rate: 0,
            pitch_rate: 0,
            ..phase
        };
        let unused = PhaseParams {
            nose: Fx32::ZERO,
            duration: 0,
            yaw_rate: 0,
            pitch_rate: 0,
            speed: Fx32::ZERO,
            ..phase
        };
        let ground = ShotParams {
            yaw_offset: Angle::ZERO,
            soil: 0,
            pitch_offset: Angle::ZERO,
            startup: 3,
            volleys: 3,
            per_volley: 1,
            fan_around_up: false,
            interval: 5,
            recovery: 20,
            spread_range: 0,
            keep_height: true,
            spread: 0,
            fan_base: 0,
            fan_step: 0,
            phases: [phase, straight, unused],
        };
        GunParams {
            ground,
            air: ShotParams {
                recovery: 22,
                ..ground
            },
            last_volley_wait: 5,
            homing_front_only: true,
            stun_time: 256,
            sound_phase: 0,
        }
    }

    /// Un adversaire immobile à 100 devant, dans une arène vide.
    fn aim() -> Aim {
        Aim {
            muzzle: Vec3::from_raw([0, 0x8000, 0]),
            target: Vec3::from_raw([0, 0x8000, 100 << 12]),
            own_center: Vec3::from_raw([0, 0x6000, -0x2000]),
        }
    }

    /// Les pas où une salve part, et le pas où le pistolet redevient libre.
    fn run(kind: ShotKind) -> (Vec<u32>, u32) {
        let params = basic();
        let world = CollisionWorld::default();
        let mut rand = Rand::from_seed(0);
        let mut gun = Gun::default();
        gun.start(Some(kind), &params);
        let mut volleys = Vec::new();
        for step in 0..200 {
            if gun.step(&params, &aim(), &world, &mut rand, None) {
                volleys.push(step);
            }
            if gun.kind.is_none() {
                return (volleys, step);
            }
        }
        panic!("le tir ne finit pas");
    }

    /// Une caisse à 30 PV : un coup de 15 la laisse debout, sauf si l'autre Robo lui en a déjà
    /// pris 20 à ce tour (un seul compteur de PV dans le jeu).
    #[test]
    fn a_crate_hit_by_both_robos_breaks_once_empty() {
        let world = CollisionWorld {
            objects: vec![crate::collision::CollisionObject {
                bone: 0,
                name: "msh_wbox1".to_owned(),
                triangles: Vec::new(),
                min: Vec3::ZERO,
                max: Vec3::ZERO,
                offset: Vec3::ZERO,
                previous: Vec3::ZERO,
                rotation: None,
                belt: None,
                shown: 1,
                hp: 30,
            }],
        };
        let hit = |damage| CrateHit {
            object: 0,
            damage,
            kick: Vec3::ZERO,
        };
        for (others, broken) in [(vec![], false), (vec![hit(20)], true)] {
            let (mut hits, mut sounds) = (Vec::new(), Vec::new());
            hit_crate(&others, &mut hits, &mut sounds, &world, hit(15));
            assert_eq!(sounds.contains(&GunSound::CrateBroken), broken);
        }
    }

    /// Au sol : salves aux pas 0, 6, 12 ; attente 5 ; vulnérabilité 20 (relevé 4 : 4442,
    /// 4454, 4466, puis libre au pas 4516, soit 37 pas après la première salve).
    #[test]
    fn ground_burst_rhythm() {
        assert_eq!(run(ShotKind::Ground), (vec![0, 6, 12], 37));
    }

    /// En l'air : pas d'attente, vulnérabilité 22 dès la dernière salve.
    #[test]
    fn air_burst_has_no_wait() {
        assert_eq!(run(ShotKind::Air), (vec![0, 6, 12], 12 + 22));
    }

    /// Démarrer pendant un tir ne change rien ; annuler saute à la vulnérabilité.
    #[test]
    fn start_is_ignored_while_busy_and_cancel_skips_to_recovery() {
        let params = basic();
        let mut gun = Gun::default();
        gun.start(Some(ShotKind::Ground), &params);
        gun.step(
            &params,
            &aim(),
            &CollisionWorld::default(),
            &mut Rand::from_seed(0),
            None,
        );
        let before = gun.clone();
        gun.start(Some(ShotKind::Air), &params);
        assert_eq!(gun, before);
        gun.start(None, &params);
        assert_eq!((gun.volleys_done, gun.timer), (4, 20));
    }

    /// Les balles éteintes (EXP-046) : seules les cases vivantes (en vol ou arrêtées) dont la
    /// phase le prévoit ; leurs places rendues dans l'ordre des cases.
    #[test]
    fn quench_frees_the_live_bullets_whose_phase_allows_it() {
        let mut params = basic();
        params.ground.phases[1].quench = false;
        let mut gun = Gun::default();
        let cases = [
            (BulletState::Flying, 0),
            (BulletState::Stopped, 0),
            (BulletState::Flying, 1),
            (BulletState::Free, 0),
        ];
        for (slot, (state, phase)) in cases.into_iter().enumerate() {
            let bullet = &mut gun.bullets[slot];
            bullet.kind = Some(ShotKind::Ground);
            bullet.state = state;
            bullet.phase = phase;
            bullet.position = Vec3::from_raw([slot as i32, 0, 0]);
        }
        let places = gun.quench(&params);
        assert_eq!(places, [Vec3::ZERO, Vec3::from_raw([1, 0, 0])]);
        let states: Vec<_> = gun.bullets[..4].iter().map(|b| b.state).collect();
        use BulletState::{Flying, Free};
        assert_eq!(states, [Free, Free, Flying, Free]);
    }

    /// Une balle droit devant : 2 tirages au hasard à sa naissance, 13 pas de phase 0, 68 de
    /// phase 1, puis elle disparaît, après avoir parcouru 81 × 4,4 ≈ 356 unités.
    #[test]
    fn a_bullet_lives_its_phases_then_vanishes() {
        let params = basic();
        let world = CollisionWorld::default();
        let mut rand = Rand::from_seed(0);
        let mut gun = Gun::default();
        gun.start(Some(ShotKind::Ground), &params);
        gun.step(&params, &aim(), &world, &mut rand, None);
        let mut expected = Rand::from_seed(0);
        expected.draw(0xFFF);
        expected.draw(0xFFF);
        assert_eq!(rand.state(), expected.state());
        let bullet = gun.bullets[0];
        assert_eq!(
            (bullet.state, bullet.phase, bullet.age, bullet.life),
            (BulletState::Flying, 0, 1, 2)
        );
        let mut steps = 1;
        while gun.bullets[0].state == BulletState::Flying {
            // Une seule salve : on arrête le métronome pour ne suivre que la première balle.
            gun.kind = None;
            gun.step(&params, &aim(), &world, &mut rand, None);
            steps += 1;
        }
        assert_eq!(steps, 13 + 68);
        let z = gun.bullets[0].position.z.to_f64();
        assert!((z - 81.0 * 4.4).abs() < 0.5, "distance parcourue : {z}");
    }

    /// Un mur à 20 devant : la balle s'arrête à 3,0 (son nez) devant lui, puis sa case est
    /// libérée deux pas plus tard.
    #[test]
    fn a_bullet_stops_before_a_wall() {
        use crate::collision::{CollisionObject, Triangle};
        let wall_z = 20 << 12;
        let big = 50 << 12;
        // Deux triangles verticaux face au tireur, normale vers −z. Vus depuis la normale, les
        // sommets doivent tourner dans le sens que le jeu attend (sinon : face « de dos »).
        let corner = |x: i32, y: i32| Vec3::from_raw([x, y, wall_z]);
        let normal = Vec3::from_raw([0, 0, -0x1000]);
        let triangles = vec![
            Triangle {
                normal,
                vertices: [corner(-big, -big), corner(big, big), corner(big, -big)],
            },
            Triangle {
                normal,
                vertices: [corner(-big, -big), corner(-big, big), corner(big, big)],
            },
        ];
        let world = CollisionWorld {
            objects: vec![CollisionObject {
                bone: 1,
                name: "msh_wall".to_owned(),
                triangles,
                min: Vec3::from_raw([-big, -big, wall_z]),
                max: Vec3::from_raw([big, big, wall_z]),
                offset: Vec3::ZERO,
                previous: Vec3::ZERO,
                rotation: None,
                belt: None,
                shown: 1,
                hp: 210,
            }],
        };
        let params = basic();
        let mut rand = Rand::from_seed(0);
        let mut gun = Gun::default();
        gun.start(Some(ShotKind::Ground), &params);
        let mut states = Vec::new();
        for _ in 0..8 {
            gun.step(&params, &aim(), &world, &mut rand, None);
            gun.kind = None;
            states.push(gun.bullets[0].state);
        }
        let stopped_at = states
            .iter()
            .position(|s| *s == BulletState::Stopped)
            .unwrap();
        assert_eq!(
            states[stopped_at..stopped_at + 3],
            [
                BulletState::Stopped,
                BulletState::Stopped,
                BulletState::Free
            ]
        );
        let z = gun.bullets[0].position.z.to_f64();
        assert!((z - 17.0).abs() < 0.2, "arrêt à {z}");
    }

    /// La cible du Robo d'essai : `SP_05`, rayon 3,7 ; notre attaque 312 (`SP_07`, EXP-007).
    fn strike(mailbox: &mut Mailbox, in_sight: bool) -> Strike<'_> {
        Strike {
            radius: Fx32::from_raw(15_155),
            in_sight,
            attack: 312,
            mailbox,
            crate_hits: &[],
        }
    }

    /// Droit sur une cible à 100 : la balle s'arrête au 22ᵉ pas, le premier où elle est à
    /// moins de `rayon + nez` = 6,7 du centre (z = 22 × 4,4 = 96,8), et dépose 31 bruts.
    #[test]
    fn a_bullet_hits_the_target_ahead() {
        let params = basic();
        let world = CollisionWorld::default();
        let mut rand = Rand::from_seed(0);
        let mut mailbox = Mailbox {
            open: 1,
            ..Mailbox::default()
        };
        let mut gun = Gun::default();
        gun.start(Some(ShotKind::Ground), &params);
        let mut steps = 0;
        while gun.bullets[0].state != BulletState::Stopped {
            mailbox.clear();
            gun.step(
                &params,
                &aim(),
                &world,
                &mut rand,
                Some(&mut strike(&mut mailbox, true)),
            );
            gun.kind = None;
            steps += 1;
        }
        assert_eq!(steps, 22);
        assert_eq!(gun.bullets[0].has_hit, 1);
        assert_eq!((mailbox.kind, mailbox.damage, mailbox.hit_1a), (1, 31, 280));
        // La marque : tir n° 1, première balle de la salve.
        assert_eq!(gun.hit_mark, 10);
        let z = gun.bullets[0].position.z.to_f64();
        assert!((z - 96.8).abs() < 0.05, "arrêt à {z}");
    }

    /// Une balle très rapide (20 par pas) et une cible à 5 du canon : la position du premier
    /// pas est déjà loin derrière ; seule la touche « à bout portant » la fait toucher, et
    /// seulement si on voit la cible.
    #[test]
    fn point_blank_needs_the_line_of_sight() {
        let mut params = basic();
        params.ground.phases[0].speed = Fx32::from_raw(20 << 12);
        params.ground.phases[0].yaw_rate = 0;
        params.ground.phases[0].pitch_rate = 0;
        let world = CollisionWorld::default();
        let close = Aim {
            target: Vec3::from_raw([0, 0x8000, 5 << 12]),
            ..aim()
        };
        for in_sight in [true, false] {
            let mut rand = Rand::from_seed(0);
            let mut mailbox = Mailbox::default();
            let mut gun = Gun::default();
            gun.start(Some(ShotKind::Ground), &params);
            gun.step(
                &params,
                &close,
                &world,
                &mut rand,
                Some(&mut strike(&mut mailbox, in_sight)),
            );
            assert_eq!(mailbox.damage != 0, in_sight, "vue : {in_sight}");
            assert_eq!(gun.bullets[0].has_hit != 0, in_sight);
            // Boîte fermée (`open` = 0) : le coup est déposé, mais le pistolet ne marque rien.
            assert_eq!(gun.hit_mark, 0);
        }
    }

    /// Sans cible, rien ne touche : la balle file à travers le point visé.
    #[test]
    fn no_strike_no_hit() {
        let params = basic();
        let world = CollisionWorld::default();
        let mut rand = Rand::from_seed(0);
        let mut gun = Gun::default();
        gun.start(Some(ShotKind::Ground), &params);
        for _ in 0..30 {
            gun.step(&params, &aim(), &world, &mut rand, None);
            gun.kind = None;
        }
        assert_eq!(gun.bullets[0].state, BulletState::Flying);
        assert_eq!(gun.bullets[0].has_hit, 0);
    }
}
