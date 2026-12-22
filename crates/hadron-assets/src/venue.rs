//! Le lieu d'un combat : l'arène, la place de départ de chaque Robo et l'adversaire qu'on y
//! affronte (Phase 8, sous-étape 5, palier 0 ; toutes les arènes : sous-étape 6, palier 1).
//!
//! Image : l'affiche d'un match. Elle dit **où** on se bat (l'arène), **qui** on affronte (le
//! corps et les pièces de l'adversaire) et **où** chacun se tient au coup de sifflet. Le
//! client lit l'affiche au lancement, au lieu d'avoir une seule salle écrite en dur.
//!
//! Trois sortes d'affiches :
//! - [`Venue::garage`] : l'arène de test du garage (`stage018`, touche R), celle de presque
//!   tous nos relevés ; on y commence posé, sans cube ;
//! - [`Venue::real`] : le vrai combat de la sauvegarde `vrai-combat-depart.State` (arène
//!   `stage001`, adversaire `TF_01`), celui du lancement depuis le cube ;
//! - [`Venue::from_stage`] : n'importe quelle autre arène, d'après sa fiche et ses repères
//!   (EXP-036) ; on y commence posé, contre l'adversaire du garage (choix L2, en attendant le
//!   banc d'essai de la sous-étape 7).

use hadron_fx::{Angle, Fx32, Vec3};
use hadron_rom::Rom;
use hadron_sim::camera::{Camera, CameraParams, FIGHT_YAW_SPEED, IntroPath};
use hadron_sim::motion::MotionParams;
use hadron_sim::training::launch::{LAUNCH_CAMERA, LaunchSite};
use hadron_sim::training::{CAMERA_PARAMS, FLOOR, OUR_START, TARGET_START};
use hadron_sim::walk::ice_motion;

use crate::training::{ARENA_COLLISION, ARENA_MODEL, TARGET_BODY, TARGET_LEG_SHEET, TARGET_PARTS};
use crate::{Loadout, PartKind, StageLayout};

/// L'inclinaison voulue de la caméra (`cam + 0x78`) dans un combat de rue : `0xD00`, contre
/// `0x1C00` ailleurs ; posée au départ du combat (`0x020E747C`) selon la fiche + 0x17C
/// `[CRA][CONFIRMÉ EXP-036]` (relevé 4 : `0x020E7750`, code lu).
pub const STREET_PITCH: u16 = 0xD00;

/// La caméra d'un combat de rue au premier pas du combat (mode 6) : la caméra de départ de
/// toutes les arènes ([`LAUNCH_CAMERA`]), plus rasante, puis les trois pas de l'intro (mode
/// 1, trajet `intro` nommé par la fiche) ; la vitesse du lacet (+36) est écrite hors
/// d'`UpdateCamera` avant le 3ᵉ, et le balancement la retourne si le lacet dépasse déjà
/// une borne `[CRA][CONFIRMÉ EXP-036]` (relevé 3 : identique au jeu dans 3 arènes ; relevé
/// 4 : l'écrivain `0x020E851C`).
pub fn street_start_camera(params: &CameraParams, intro: &IntroPath) -> Camera {
    let mut camera = Camera {
        pitch: Angle::from_raw(STREET_PITCH),
        ..LAUNCH_CAMERA
    };
    camera.intro(params, intro);
    camera.intro(params, intro);
    camera.yaw_speed = FIGHT_YAW_SPEED;
    camera.intro(params, intro);
    camera
}

/// L'affiche d'un combat. `Clone` et non plus `Copy` : les chemins sont des `String` lues
/// dans la ROM (un `&'static str` ne peut désigner qu'un texte écrit dans le programme).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Venue {
    /// Le nom de la fiche de l'arène, celui que l'on tape (`--arena stage001`).
    pub name: String,
    /// Le modèle des collisions de l'arène (`stageNNN_HIT`).
    pub collision: String,
    /// Le modèle affiché de l'arène.
    pub model: String,
    /// Le fichier de la caméra de l'intro, nommé par la fiche (`stage001_BEG`).
    pub intro: Option<String>,
    /// Les rails de la caméra de la scène de fin, nommés par la fiche : victoire
    /// (`stage001_WIN`), défaite (`stageXXX_DOW`) (EXP-041).
    pub victory: Option<String>,
    pub down: Option<String>,
    /// La place de départ de notre Robo, puis celle de l'adversaire.
    pub our_start: Vec3,
    pub foe_start: Vec3,
    /// Le corps de l'adversaire (nom de sa fiche : `TF_01` → `perform/body/TF_01.bin`).
    /// Comme ses pièces et ses jambes, un `String` : le banc d'essai peut mettre là
    /// l'adversaire entier d'une fiche `commander` (`--ai-whole`).
    pub foe_body: String,
    /// Le profil d'IA de l'adversaire (sa fiche `perform/commander`) : `cmd002` pour `TF_01`
    /// dans le vrai combat, `try001` pour `SP_05` au garage (EXP-058) ; ailleurs, celui de
    /// `SP_05` (choix L2, comme son corps). Un `String` : le banc d'essai peut en imposer un
    /// autre, choisi parmi les fiches de la ROM (`Setup::foe_ai` du client).
    pub foe_profile: String,
    /// Les pièces qu'on dessine sur l'adversaire.
    pub foe_parts: [(PartKind, String); 4],
    /// La fiche de jambes qui donne ses réglages à l'adversaire.
    pub foe_legs: String,
    /// Les pièces de l'adversaire quand elles ne sont pas celles de son corps : celles de sa
    /// fiche `commander`, que `MatchSetupFromRequest` recopie dans la fiche de match
    /// (EXP-058) ; elles remplacent alors ses pistolet, bombe, pod et jambes de réglages
    /// ([`Venue::foe_loadout`], [`crate::load_foe_params`]). `None` : les pièces ordinaires.
    pub foe_gear: Option<Loadout>,
    /// Les places du lancement depuis le cube (EXP-034), si le combat commence ainsi ;
    /// `None` : les deux Robos sont posés à leur place de départ.
    pub launch: Option<LaunchSite>,
    /// Les bornes du balancement du lacet de la caméra (fiche + 0x168, + 0x16A) ; (0, 0) :
    /// le lacet tourne sans fin (garage, `stage001`).
    pub yaw_bounds: (u16, u16),
    /// Combat de rue (fiche + 0x17C) : caméra en mode 6, plus rasante, sans vue REAR
    /// `[CRA][CONFIRMÉ EXP-036]` (relevés 3 et 4, code lu).
    pub street: bool,
    /// Les réglages d'`IntegrateMotion` sur la glace de l'arène (fiche + 0x170, + 0x174) ;
    /// seule `stage013` a un sol de glace (`msh_ice`).
    pub ice: MotionParams,
    /// La vitesse des tapis (fiche + 0x164) ; 0 : pas de tapis.
    pub belt_speed: Fx32,
    /// La partition du son du décor (fiche + 0xA0, + 0x100 ; EXP-057) ; vide sans 2ᵉ bruit.
    pub decor_cues: hadron_sim::arena::DecorCues,
    /// La musique du combat, nommée par la fiche (`SEQ_BASIC`… ; `STOP` au garage).
    pub music: Option<String>,
    /// Les dégâts bruts d'un coup de lave (fiche + 0x160) : 100, ou 3 000 dans l'acide de
    /// `stage042` à `stage046` `[CRA][CONFIRMÉ EXP-052]`.
    pub lava_damage: i16,
    /// Les Robos partent **en l'air** de leur repère (drapeau `S + 1` = 2) : ils se posent au
    /// premier pas, et l'atterrissage sur une pente leur laisse un petit élan
    /// `[CRA][CONFIRMÉ EXP-036]` (`stage030` : x = −3 ; premier pas identique au jeu dans
    /// 4 arènes de rue ; garage : EXP-062). Faux avec le lancement.
    pub start_airborne: bool,
    /// L'archive des débris d'une caisse cassée, nommée par la fiche (`stage/stageKIBAKO.lz`,
    /// `stage/stageICE.lz`) ; `None` : la fiche n'en nomme pas (EXP-047, palier 4).
    pub debris: Option<String>,
}

/// Des pièces écrites dans le programme, en noms possédés (`String`) pour l'affiche.
fn owned_parts(parts: [(PartKind, &str); 4]) -> [(PartKind, String); 4] {
    parts.map(|(kind, path)| (kind, path.to_owned()))
}

/// La glace d'une arène qui n'en a pas (fiche + 0x170 = 1,0, + 0x174 = 0).
const NO_ICE: MotionParams = ice_motion(Fx32::ONE, Fx32::ZERO);

/// Pourquoi une arène ne peut pas servir de lieu de combat.
#[derive(Debug, thiserror::Error)]
pub enum VenueError {
    /// La fiche ou un fichier qu'elle nomme ne se lit pas.
    #[error(transparent)]
    Asset(#[from] crate::AssetError),
    /// La fiche ne nomme pas de collisions (`stage997` à `stage999`).
    #[error("{0} : la fiche ne nomme aucune collision, ce n'est pas une arène de combat")]
    NoCollision(String),
    /// Les collisions n'ont pas le repère de départ d'un joueur.
    #[error("{arena} : repère {marker} absent des collisions")]
    NoMarker { arena: String, marker: &'static str },
}

/// L'archive des débris de caisse du garage et de `stage001` (case `+0x60` de leur fiche).
const KIBAKO: &str = "stage/stageKIBAKO.lz";

/// Les dégâts bruts d'un coup de lave au garage et dans `stage001` (fiche + 0x160 : 100,
/// comme `cmn001 + 0x3A`).
const LAVA_DAMAGE: i16 = 100;

impl Venue {
    /// Le pistolet de l'adversaire, par le nom de sa fiche : celui de ses pièces si l'affiche
    /// les donne (`foe_gear`), sinon le Basic Gun (`gun001`), y compris pour `SP_05` du garage
    /// sous ses pièces factices `[CRA][CONFIRMÉ EXP-022]`. La simulation
    /// ([`crate::load_foe_params`]) et le dessin de ses balles suivent la même règle.
    pub fn foe_gun(&self) -> &str {
        self.foe_gear
            .as_ref()
            .map_or(crate::OUR_GUN, |gear| &gear.gun)
    }

    /// Les pièces dessinées de l'adversaire, prêtées (`&String` → `&str`) sans recopier le
    /// tableau.
    pub fn foe_part_paths(&self) -> [(PartKind, &str); 4] {
        self.foe_parts
            .each_ref()
            .map(|(kind, path)| (*kind, path.as_str()))
    }

    /// Les pièces dessinées de l'adversaire sont-elles les pièces factices du garage
    /// ([`TARGET_PARTS`]) ?
    pub fn foe_has_target_parts(&self) -> bool {
        self.foe_part_paths() == TARGET_PARTS
    }

    /// L'équipement de l'adversaire, par les noms de ses fiches : l'adversaire d'entraînement
    /// du garage (`SP_05`) porte les pièces factices `gun999`, `bomb999`, `pod999`, `leg999` ;
    /// les autres, le corps du lieu et les pièces standard (`gun001`…) `[CRA][CONFIRMÉ EXP-058]`
    /// (relevé `match_loadout.lua`, fiche de match + 0x68 : garage, et `TF_01` dans le vrai
    /// combat de `stage001`).
    // décision : ce choix ne vaut que pour les essais hors de `--game` (`--arena`) ; dans le jeu,
    // la fiche de l'adversaire impose ses pièces (`foe_gear`).
    pub fn foe_loadout(&self) -> Loadout {
        if let Some(gear) = &self.foe_gear {
            gear.clone()
        } else if self.foe_body == TARGET_BODY {
            Loadout {
                body: TARGET_BODY.to_owned(),
                gun: "gun999".to_owned(),
                bomb: "bomb999".to_owned(),
                pod: "pod999".to_owned(),
                legs: "leg999".to_owned(),
            }
        } else {
            Loadout::new(&self.foe_body)
        }
    }

    /// Met dans l'affiche l'adversaire `foe` (le Robo d'une fiche `commander`) : le corps et
    /// les pièces qu'on dessine, sa fiche de jambes, et l'équipement que lit la simulation
    /// (`foe_gear`). Rien ne change si c'est déjà l'adversaire de l'affiche (celui du garage
    /// garde ainsi ses modèles factices à part, `TARGET_PARTS`).
    pub fn set_foe(&mut self, rom: &Rom, foe: Loadout) -> Result<(), crate::AssetError> {
        if foe == self.foe_loadout() {
            return Ok(());
        }
        self.foe_parts = foe.part_models(rom)?;
        self.foe_body.clone_from(&foe.body);
        self.foe_legs = format!("perform/leg/{}.bin", foe.legs);
        self.foe_gear = Some(foe);
        Ok(())
    }

    /// L'arène de test du garage (`stage018`), contre `SP_05` : les valeurs relevées depuis
    /// la Phase 5 (voir [`OUR_START`], [`TARGET_PARTS`]…). Les deux Robos y partent en l'air à
    /// `y = 0`, comme dans toute arène sans lancement, et se posent au premier pas
    /// `[CRA][CONFIRMÉ EXP-062]` (`arena_test_ai_combat.log` : `S + 1` = 2 et `y = 0` jusqu'au
    /// premier pas ; [`OUR_START`] est la place d'après, sur le sol).
    pub fn garage() -> Venue {
        Venue {
            name: "stage018".to_owned(),
            collision: ARENA_COLLISION.to_owned(),
            model: ARENA_MODEL.to_owned(),
            intro: Some("stage001_BEG".to_owned()),
            victory: Some("stage001_WIN".to_owned()),
            down: Some("stageXXX_DOW".to_owned()),
            our_start: Vec3::new(OUR_START.x, Fx32::ZERO, OUR_START.z),
            foe_start: Vec3::new(TARGET_START.x, Fx32::ZERO, TARGET_START.z),
            foe_body: TARGET_BODY.to_owned(),
            foe_profile: "try001".to_owned(),
            foe_parts: owned_parts(TARGET_PARTS),
            foe_legs: TARGET_LEG_SHEET.to_owned(),
            foe_gear: None,
            launch: None,
            yaw_bounds: (0, 0),
            street: false,
            ice: NO_ICE,
            belt_speed: Fx32::ZERO,
            decor_cues: Default::default(),
            music: Some("STOP".to_owned()),
            lava_damage: LAVA_DAMAGE,
            start_airborne: true,
            debris: Some(KIBAKO.to_owned()),
        }
    }

    /// Le vrai combat de `vrai-combat-depart.State` : arène `stage001` (fichier
    /// `stage/stage001_HIT.lz` chargé au lancement `[CRA][CONFIRMÉ EXP-024]`), adversaire
    /// `TF_01` (lignes `N` de `launch_trace.log` : `TF_01_H`).
    ///
    /// Pièces de l'adversaire : le jeu ne charge qu'un seul jeu de fiches de pièces pour les
    /// deux Robos (`leg001`, `gun001`, `bomb001`, `pod001`) et un seul modèle par pièce
    /// (lignes `L` de `hurt_real.log`) ; ses coups de genres 3 et 4 (bombe, pod) le montrent
    /// armé (EXP-024) : il porterait donc les pièces Standard, comme nous `[CRA][vérifiée : adversaire joué avec ses pièces, juges de l'IA, EXP-062]`.
    ///
    /// Places de départ, quand le combat ne commence pas par le lancement (films) : là où
    /// les deux Robos sont sortis de leur cube dans `launch_trace.log` (image 4082 ; visée à
    /// gauche, lignes `F`), posés au sol (0,1 : la hauteur où ils s'arrêtent ensuite, image
    /// 4742). Avec le lancement, c'est le vol du cube qui les place (EXP-034).
    pub fn real() -> Venue {
        Venue {
            name: "stage001".to_owned(),
            collision: "stage/stage001_HIT.lz/stg.nsbmd".to_owned(),
            model: "stage/stage001.lz/stg.nsbmd".to_owned(),
            intro: Some("stage001_BEG".to_owned()),
            victory: Some("stage001_WIN".to_owned()),
            down: Some("stageXXX_DOW".to_owned()),
            // x = −8,21 ; z = −38,17.
            our_start: Vec3::new(Fx32::from_raw(-33_618), FLOOR, Fx32::from_raw(-156_340)),
            // x = −70,29 ; z = −50,81.
            foe_start: Vec3::new(Fx32::from_raw(-287_896), FLOOR, Fx32::from_raw(-208_108)),
            foe_body: "TF_01".to_owned(),
            foe_profile: "cmd002".to_owned(),
            foe_parts: owned_parts([
                (PartKind::Legs, "model_lo/leg_parts/LLG_STANDARD.nsbmdlz"),
                (PartKind::Gun, "model_lo/gun_parts/LGU_BASIC.nsbmdlz"),
                (PartKind::Bomb, "model_lo/bomb_parts/LBM_STANDARD.nsbmdlz"),
                (PartKind::Pod, "model_lo/pod_parts/LPO_STANDARD.nsbmdlz"),
            ]),
            foe_legs: "perform/leg/leg001.bin".to_owned(),
            foe_gear: None,
            launch: Some(LaunchSite::STAGE001),
            yaw_bounds: (0, 0),
            street: false,
            ice: NO_ICE,
            belt_speed: Fx32::ZERO,
            decor_cues: Default::default(),
            music: Some("SEQ_BASIC".to_owned()),
            lava_damage: LAVA_DAMAGE,
            start_airborne: false,
            debris: Some(KIBAKO.to_owned()),
        }
    }

    /// L'affiche d'une arène quelconque, d'après son plan (fiche et repères, EXP-036) :
    /// - départs = repères `nul_1p` et `nul_2p`, **tels quels** : dans les arènes sans
    ///   lancement (fiche + 0x178 = 0 : le garage et les combats de rue), le premier
    ///   `UpdateRobo` du jeu trouve les Robos exactement là, puis le suivi du sol les pose
    ///   `[CRA][CONFIRMÉ EXP-036]` (relevé 1 : 5 arènes) ;
    /// - arènes à lancement (fiche + 0x178 = 1) : le combat commence par le lancement depuis
    ///   le cube, les dés partant des repères ([`LaunchSite`]) ;
    /// - adversaire : celui du garage, `SP_05` (choix L2).
    pub fn from_stage(layout: &StageLayout) -> Result<Venue, VenueError> {
        let collision = layout
            .collision
            .clone()
            .ok_or_else(|| VenueError::NoCollision(layout.name.clone()))?;
        // La place d'un repère, comme le jeu la prend : l'origine s'il manque (`nul_1P` de
        // `stage028` et `stage044`, relevé 13).
        let start = |marker: &'static str| -> Result<Vec3, VenueError> { Ok(layout.place(marker)) };
        // Arène à cube (fiche + 0x178 = 1, H-048) : départs des dés = les repères, canon sur
        // `nul_cannon` (vrai dans `stage001`, EXP-034 ; base du canon relevée sur `nul_cannon`
        // dans quatre arènes à cube, `[CRA][CONFIRMÉ EXP-036]`).
        let launch = if layout.launch {
            Some(LaunchSite {
                starts: [start("nul_1p")?, start("nul_2p")?],
                cannon: start("nul_cannon")?,
            })
        } else {
            None
        };
        Ok(Venue {
            name: layout.name.clone(),
            collision,
            model: layout.model.clone(),
            intro: layout.intro.clone(),
            victory: layout.victory.clone(),
            down: layout.down.clone(),
            our_start: start("nul_1p")?,
            foe_start: start("nul_2p")?,
            foe_body: TARGET_BODY.to_owned(),
            foe_profile: "try001".to_owned(),
            foe_parts: owned_parts(TARGET_PARTS),
            foe_legs: TARGET_LEG_SHEET.to_owned(),
            foe_gear: None,
            launch,
            yaw_bounds: layout.yaw_bounds,
            street: layout.street,
            ice: ice_motion(layout.ice.0, layout.ice.1),
            belt_speed: layout.belt_speed,
            decor_cues: layout.decor_cues,
            music: layout.music.clone(),
            lava_damage: layout.lava_damage,
            start_airborne: launch.is_none(),
            debris: layout.debris.clone(),
        })
    }

    /// Les réglages de la caméra dans cette arène : ceux de toutes les arènes
    /// ([`CAMERA_PARAMS`]), avec les bornes du lacet de la fiche.
    pub fn camera_params(&self) -> CameraParams {
        CameraParams {
            yaw_max: self.yaw_bounds.0,
            yaw_min: self.yaw_bounds.1,
            ..CAMERA_PARAMS
        }
    }

    /// L'affiche de l'arène `name` : les deux arènes relevées gardent leurs valeurs
    /// ([`Venue::garage`], [`Venue::real`]) ; les autres sont lues dans la ROM.
    /// La partie d'entraînement du garage (l'arène de test `stage018`, mode 2 du combat), d'où
    /// l'on revient au garage par START (« START Back ») ; ailleurs, un vrai combat. `stage018`
    /// est toujours [`Venue::garage`] ([`Venue::load`]).
    pub fn is_training(&self) -> bool {
        self.name == "stage018"
    }

    pub fn load(rom: &Rom, name: &str) -> Result<Venue, VenueError> {
        match name {
            "stage018" => Ok(Venue::garage()),
            "stage001" => Ok(Venue::real()),
            _ => Venue::from_stage(&crate::load_stage(rom, name)?),
        }
    }
}
