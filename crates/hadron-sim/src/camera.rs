//! La caméra du combat (`UpdateCamera`, `0x020E8FB4`, ov2). Référence :
//! docs/re/systems/camera.md (EXP-017, relevés 10 à 12 et 20).
//!
//! Deux vues, que Select fait alterner :
//! - **vue de dessus** (mode 4) : un caméraman tient sa caméra penchée vers le sol et tourne
//!   lentement sur lui-même comme un essuie-glace (le **lacet**). À chaque pas, il cherche
//!   l'endroit d'où les deux Robos rentrent juste dans l'image, puis il fait **la moitié du
//!   chemin** vers cet endroit : la caméra glisse au lieu de sauter ;
//! - **vue REAR** (mode 5) : le caméraman marche derrière notre Robo et regarde l'adversaire.
//!   Il tourne la tête seulement si l'adversaire sort d'un cône devant lui.
//!
//! Pourquoi c'est dans la simulation : la croix se lit **par rapport à la caméra** (H-034).
//! L'angle de la caméra change la direction de marche, donc le combat lui-même.

use hadron_fx::geometry::{Command, GeometryEngine};
use hadron_fx::{Angle, Fx32, Vec3};

use crate::pose::{BoneStep, Clip, push_joint};

/// Ce qui ne change pas pendant le combat : les réglages de l'image. `[CRA][CONFIRMÉ EXP-017]`
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct CameraParams {
    /// `cam + 0x00` / `cam + 0x04` : leur quotient sert de pente du champ de vision
    /// (relevé : 1380 / 3857, sinus et cosinus de ≈ 19,7°).
    pub fov_sin: Fx32,
    pub fov_cos: Fx32,
    /// `cam + 0x94` : distance minimale entre la caméra et le Robo le plus proche, le long
    /// de la direction de visée.
    pub margin: Fx32,
    /// Bornes du balancement du lacet (`u16 [[arg] + 0x168]` et `+ 0x16A`) ; 0 et 0 = pas de
    /// borne, le lacet tourne sans fin.
    pub yaw_max: u16,
    pub yaw_min: u16,
}

/// Les deux vues que Select fait alterner (relevé 20). `[CRA][CONFIRMÉ EXP-017]`
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum CameraView {
    /// Mode 4 : vue de dessus qui cadre les deux Robos. La vue habituelle du combat
    /// (`[monde + 0x9444]`).
    #[default]
    Overhead,
    /// Mode 5 : derrière notre Robo, vers l'adversaire (« REAR » écrit à l'écran).
    Rear,
}

/// Un Robo vu par la caméra : ses pieds (position) et la hauteur du point visé au-dessus
/// (`[Robo + 0x324]`, ≈ 7,44 pour les deux Robos de nos relevés).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Subject {
    pub position: Vec3,
    pub height: Fx32,
}

impl Subject {
    /// Le point visé : la position, plus la hauteur.
    pub fn aim(self) -> Vec3 {
        Vec3::new(
            self.position.x,
            self.position.y + self.height,
            self.position.z,
        )
    }
}

/// L'état de la caméra, d'un pas à l'autre (une fiche de `0x98` octets dans le jeu).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Camera {
    /// L'œil (`cam + 0x14`) et le point visé (`cam + 0x20`).
    pub eye: Vec3,
    pub target: Vec3,
    /// Inclinaison vers le sol (`u16 cam + 0x70`, recopiée de `cam + 0x78` à chaque pas).
    pub pitch: Angle,
    /// L'angle que la croix utilise (`u16 cam + 0x72`) : direction œil − cible, vue de dessus.
    pub angle: Angle,
    /// Lacet (`u16 cam + 0x76`) et sa vitesse, en crans par pas (`s16 cam + 0x88`).
    pub yaw: Angle,
    pub yaw_speed: i16,
    /// Distance entre l'œil voulu et le milieu des deux Robos (`cam + 0x6C`, vue de dessus).
    pub distance: Fx32,
    /// La vue en cours (le mode passé à `UpdateCamera`).
    pub view: CameraView,
    /// Compteur du fondu entre deux vues (`cam + 0x90`) : 12,0 au passage en REAR, 24,0 au
    /// retour, −1,0 par pas. Tant qu'il est positif, l'image mélange l'ancienne place de la
    /// caméra et la nouvelle.
    pub fade: Fx32,
    /// Horloge de l'intro (`cam + 0x8C`) : l'image du trajet de la caméra ([`IntroPath`]),
    /// +1,0 par pas de l'intro.
    pub clock: Fx32,
}

/// Le trajet de la caméra de l'intro (mode 1) : l'os `msh_camera` du modèle
/// `stage/stageNNN_BEG.lz/stg.nsbmd`, animé par `stg.nsbca` du même fichier.
///
/// Image : la caméra est fixée au bout d'un bras articulé invisible ; l'animation fait bouger
/// le bras, la caméra suit et regarde droit devant elle.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IntroPath {
    /// Les instructions d'os du programme du modèle, de la première à celle de `msh_camera`
    /// comprise (le rappel du jeu lit la puce juste après celle-ci).
    pub steps: Vec<BoneStep>,
    /// L'animation du trajet (120 images pour `stage001`).
    pub clip: Clip,
}

impl IntroPath {
    /// L'œil et le point visé que l'os donne à l'image `frame` (`0x020330E4` → `0x02033014`,
    /// rappel `0x02032F54`) `[CRA]` (code lu) : le modèle est passé à la puce depuis
    /// l'identité (échelle 1, aucun déplacement), os par os ; juste après l'os de la caméra,
    /// l'œil = la translation de la matrice de position, le point visé = l'œil − la ligne 2 de
    /// la matrice de direction (la caméra regarde le long du −Z de l'os :
    /// `MTX_MultVec33((0 ; 0 ; 1,0))`, puis `VEC_MultAdd(−1,0, …, œil)`, exacts tous deux).
    pub fn eye_and_target(&self, frame: Fx32) -> (Vec3, Vec3) {
        let (eye, target, _) = self.pose(frame);
        (eye, target)
    }

    /// Comme [`IntroPath::eye_and_target`], avec le haut que le rappel rend aussi : l'axe Y de
    /// l'os, `MTX_MultVec33((0 ; 1,0 ; 0), direction)` (vecteur constant `0x020B1380`), soit
    /// la ligne 1 de la matrice de direction, exacte `[CRA][code lu, 0x02032F54]`. La scène de
    /// fin ne s'en sert pas (`hadron_sim::ending`).
    pub fn pose(&self, frame: Fx32) -> (Vec3, Vec3, Vec3) {
        self.pose_based(frame, 0x1000, Vec3::ZERO)
    }

    /// Comme [`IntroPath::pose`], le modèle passé avec une translation et une échelle de base
    /// (`PassModelNoDraw` : `GlbSetBaseTrans`, `GlbSetBaseScale`, puis `GlbFlushP`) : le
    /// modèle de caméra des pages *Enemy*, mis à l'échelle du corps et placé sur son os de base
    /// (`GarageViewOnlyCamSetup`, EXP-070).
    pub fn pose_based(&self, frame: Fx32, scale: i32, trans: Vec3) -> (Vec3, Vec3, Vec3) {
        let mut commands = vec![Command::Mode(2), Command::Identity];
        if trans != Vec3::ZERO || scale != 0x1000 {
            commands.push(Command::Translate(trans.raw()));
            commands.push(Command::Scale([scale; 3]));
        }
        for step in &self.steps {
            if let Some(slot) = step.restore {
                commands.push(Command::Restore(slot.into()));
            }
            push_joint(
                &mut commands,
                &self.clip.joint(usize::from(step.joint), frame.raw()),
            );
            if let Some(slot) = step.store {
                commands.push(Command::Store(slot.into()));
            }
        }
        let mut ge = GeometryEngine::default();
        for command in &commands {
            ge.execute(command);
        }
        let p = ge.position.to_4x3();
        let v = ge.vector.to_4x3();
        let eye = Vec3::from_raw([p[9], p[10], p[11]]);
        let forward = Vec3::from_raw([v[6], v[7], v[8]]);
        let up = Vec3::from_raw([v[3], v[4], v[5]]);
        (eye, eye - forward, up)
    }

    /// La dernière image du trajet, où l'horloge s'arrête (`nombre d'images << 12`).
    pub fn end(&self) -> Fx32 {
        Fx32::from_raw(i32::from(self.clip.frame_count) << 12)
    }
}

/// L'œil de la caméra de la scène de la Fusion pure : (0 ; 7,0 ; 32,0).
pub const SCENE_EYE: Vec3 = Vec3::from_raw([0, 0x7000, 0x20000]);
/// Le point visé de la caméra de la scène : (0 ; 7,0 ; 0).
pub const SCENE_TARGET: Vec3 = Vec3::from_raw([0, 0x7000, 0]);

/// La vitesse du lacet pendant le combat, en crans par pas : une constante du code
/// (`0x020E887C`), 0 pendant tout le lancement.
pub const FIGHT_YAW_SPEED: i16 = 36;

/// Le plus long pas de l'œil en mode 2 (canon et vol) : 8,0.
const CANNON_MAX_STRIDE: Fx32 = Fx32::from_raw(0x8000);

/// Le fondu se mesure sur 24 pas (`0x18000`) ; Select vers REAR le démarre à mi-chemin.
const FADE_FULL: Fx32 = Fx32::from_raw(0x18000);
const FADE_TO_REAR: Fx32 = Fx32::from_raw(0xC000);

impl Camera {
    /// Un pas de caméra. `ours` = notre Robo (celui que la vue REAR suit), `other` =
    /// l'adversaire.
    ///
    /// Ordre du jeu : lacet (dans toutes les vues), puis la vue en cours, puis le fondu.
    pub fn step(&mut self, params: &CameraParams, ours: Subject, other: Subject) {
        let (eye_before, target_before) = (self.eye, self.target);
        self.swing_yaw(params);
        match self.view {
            CameraView::Overhead => {
                // L'angle d'abord, avec l'œil et la cible **d'avant** ce pas.
                let to_eye = self.eye - self.target;
                self.angle = Angle::atan2(to_eye.x, to_eye.z);
                self.frame(params, ours.aim(), other.aim());
            }
            CameraView::Rear => self.follow_behind(ours, other),
        }
        self.fade_in(eye_before, target_before);
    }

    /// Un pas de l'intro (mode 1 d'`UpdateCamera`, `0x020E91AC`) `[CRA]` (code lu) :
    /// 1. comme dans tous les modes, le lacet avance de sa vitesse (0 pendant le lancement) ;
    /// 2. l'horloge avance de 1,0, sans dépasser la dernière image du trajet ;
    /// 3. l'œil et le point visé sont pris à l'os de la caméra à cette image
    ///    ([`IntroPath::eye_and_target`]) ; l'angle de la croix est tiré de la nouvelle place
    ///    (`0x02023E28`) et le lacet prend cet angle ;
    /// 4. le fondu, comme dans tous les modes.
    ///
    /// La place calculée avant (`0x020243D4`, depuis des angles et `cam + 0x6C`) est
    /// aussitôt écrasée : elle ne sert à rien ici et n'est pas écrite.
    pub fn intro(&mut self, params: &CameraParams, path: &IntroPath) {
        let (eye_before, target_before) = (self.eye, self.target);
        self.swing_yaw(params);
        self.clock = (self.clock + Fx32::ONE).min(path.end());
        let (eye, target) = path.eye_and_target(self.clock);
        self.look_from(eye, target);
        self.yaw = self.angle;
        self.fade_in(eye_before, target_before);
    }

    /// Un pas pendant le canon et le vol des dés (mode 2 d'`UpdateCamera`, `0x020E9248`) ;
    /// `cannon_base` : la base du canon (`M + 0x00`), d'où se mesure `cam + 0x6C`. `[CRA]`
    /// (code lu) :
    /// 1. comme dans tous les modes, le lacet avance de sa vitesse ;
    /// 2. l'os de la caméra est lu à la **dernière** image du trajet (l'horloge ne bouge
    ///    pas) ; le point lointain = point visé de fin + 64 × (point visé − œil) de fin, à 65
    ///    unités devant l'œil ;
    /// 3. œil voulu = moitié du chemin entre l'œil de fin et l'œil actuel ; point visé =
    ///    moitié du chemin entre le point lointain et le point visé actuel (`VEC_Lerp` 0,5) ;
    /// 4. l'œil n'avance pas de plus de 8,0 par pas : la direction est gardée, la longueur
    ///    plafonnée (`VEC_Mag`, `VEC_NormalizeOrUp`, `VEC_MultAdd`) ;
    /// 5. œil et point visé confondus : le point visé passe à `z` de l'œil + 1,0 ;
    /// 6. on pose la place (angle de la croix), puis `cam + 0x6C` = distance de l'œil à la
    ///    base du canon `[CRA][code lu]` (mode 2 d'`UpdateCamera`, `0x020E8FB4` : distance du
    ///    point `[[objet + 0x1CBC] + 0x87C4]` à l'œil) ; le
    ///    lacet prend l'angle ; le fondu.
    ///
    /// Le regard pile vertical (`y` de la direction = ±1,0) ne change que le vecteur « haut »
    /// de l'affichage : rien ici.
    pub fn cannon(&mut self, params: &CameraParams, path: &IntroPath, cannon_base: Vec3) {
        let (eye_before, target_before) = (self.eye, self.target);
        self.swing_yaw(params);
        let (end_eye, end_target) = path.eye_and_target(path.end());
        let far = Vec3::mul_add(Fx32::from_int(64), end_target - end_eye, end_target);
        let half = Fx32::from_raw(0x800);
        let mut eye = end_eye.lerp(self.eye, half);
        let mut target = far.lerp(self.target, half);
        let stride = eye - self.eye;
        if stride.is_nonzero() {
            let length = stride.length().min(CANNON_MAX_STRIDE);
            eye = Vec3::mul_add(length, stride.normalize_or_up(), self.eye);
        }
        if !(eye - target).is_nonzero() {
            target.z = eye.z + Fx32::ONE;
        }
        self.look_from(eye, target);
        self.distance = cannon_base.distance(eye);
        self.yaw = self.angle;
        self.fade_in(eye_before, target_before);
    }

    /// Un pas dés posés (mode 3 d'`UpdateCamera`, `0x020E93F0`) : `a` = le Robo de cette
    /// caméra, `b` = l'autre. `[CRA]` (code lu) : comme la vue de dessus (mode 4), le
    /// cadrage des deux points visés, mais **sans** recalculer l'angle de la croix avant ;
    /// après, le lacet prend cet angle (`cam + 0x76` = `cam + 0x72`).
    pub fn frame_both(&mut self, params: &CameraParams, a: Subject, b: Subject) {
        let (eye_before, target_before) = (self.eye, self.target);
        self.swing_yaw(params);
        self.frame(params, a.aim(), b.aim());
        self.yaw = self.angle;
        self.fade_in(eye_before, target_before);
    }

    /// Un pas dé ouvert (mode 7 d'`UpdateCamera`, `0x020E946C`) : le cadrage du mode 3 avec
    /// **le Robo de cette caméra deux fois** (A et B = ses pieds + sa hauteur visée) : la
    /// caméra ne cadre que lui. `[CRA]` (code lu)
    pub fn frame_own(&mut self, params: &CameraParams, own: Subject) {
        self.frame_both(params, own, own);
    }

    /// Le combat commence : le lacet reçoit sa vitesse ([`FIGHT_YAW_SPEED`]). Le gestionnaire
    /// des phases 3 et 4 l'écrit dans les deux fiches (`0x020E8880`) dans le tour où il passe
    /// à la phase 5, **après** le pas de caméra de ce tour `[CRA][CONFIRMÉ EXP-034]`
    /// (relevé 8) ; le lacet tourne au pas suivant.
    pub fn start_fight(&mut self) {
        self.yaw_speed = FIGHT_YAW_SPEED;
    }

    /// Poser l'œil et le point visé tels quels (`0x02023E28`) : l'angle de la croix
    /// (`cam + 0x72`) = `FX_Atan2` de œil − point visé, vu de dessus.
    fn look_from(&mut self, eye: Vec3, target: Vec3) {
        let to_eye = eye - target;
        self.angle = Angle::atan2(to_eye.x, to_eye.z);
        self.eye = eye;
        self.target = target;
    }

    /// La caméra de la scène de la Fusion pure (mode 8 d'`UpdateCamera`, `0x020E94E4`) : une
    /// **autre** fiche, posée telle quelle à chaque tour de la chronologie : œil
    /// [`SCENE_EYE`], point visé [`SCENE_TARGET`], pas de fondu ; même objectif que la
    /// nôtre (`cam + 0..0x10`). Un trépied fixe devant un petit théâtre autour de l'origine,
    /// loin de l'arène. `[CRA][CONFIRMÉ EXP-032]` (relevé 6 : les 47 tours du film `fusion`).
    pub fn scene(&self) -> Camera {
        Camera {
            eye: SCENE_EYE,
            target: SCENE_TARGET,
            fade: Fx32::ZERO,
            ..*self
        }
    }

    /// Select tout juste appuyé : on change de vue et on lance le fondu (`0x020E73D8`, juste
    /// après le pas de caméra, dans le même tour de boucle). `[CRA][CONFIRMÉ EXP-017]`
    pub fn toggle_view(&mut self) {
        (self.view, self.fade) = match self.view {
            CameraView::Overhead => (CameraView::Rear, FADE_TO_REAR),
            CameraView::Rear => (CameraView::Overhead, FADE_FULL),
        };
    }

    /// L'essuie-glace : le lacet avance de sa vitesse ; s'il dépasse une borne, la vitesse
    /// change de signe (le dépassement est gardé, le retour commence au pas suivant).
    fn swing_yaw(&mut self, params: &CameraParams) {
        self.yaw = self.yaw + Angle::from_raw(self.yaw_speed as u16);
        if params.yaw_max == 0 && params.yaw_min == 0 {
            return;
        }
        // Comparaisons sur 16 bits signés : le lacet se balance autour de 0.
        let yaw = self.yaw.raw() as i16;
        let turn_back = if self.yaw_speed >= 0 {
            yaw > params.yaw_max as i16
        } else {
            yaw < (params.yaw_min as i16).wrapping_neg()
        };
        if turn_back {
            self.yaw_speed = self.yaw_speed.wrapping_neg();
        }
    }

    /// Le fondu (fin commune d'`UpdateCamera`) : la nouvelle place est tirée vers celle
    /// d'avant ce pas, d'autant plus que le compteur est haut. `t = (24 − c) / 24` :
    /// c = 24 → on ne bouge pas du tout ; c = 12 → la moitié du chemin.
    fn fade_in(&mut self, eye_before: Vec3, target_before: Vec3) {
        if self.fade.raw() <= 0 {
            return;
        }
        // Le jeu calcule `t` deux fois, à l'identique : une seule suffit.
        let t = (FADE_FULL - self.fade).div(FADE_FULL);
        self.target = target_before.lerp(self.target, t);
        self.eye = eye_before.lerp(self.eye, t);
        self.fade -= Fx32::ONE;
    }

    /// Le cadrage de la vue de dessus (`0x02023A28`, main).
    fn frame(&mut self, params: &CameraParams, a: Vec3, b: Vec3) {
        // 1. Les trois axes de la caméra : `forward` (visée), `right`, `up`.
        let forward = Vec3::new(Fx32::ZERO, Fx32::ZERO, Fx32::ONE)
            .rotate_x(self.pitch)
            .rotate_y(self.yaw + Angle::HALF);
        let world_up = Vec3::new(Fx32::ZERO, Fx32::ONE, Fx32::ZERO);
        let right = world_up.cross(forward).normalize_or_up();
        let up = forward.cross(right).normalize_or_up();

        // 2. Chaque Robo dans ces axes : de côté (r), en hauteur (u), en profondeur (f).
        let (ra, ua, fa) = (a.dot(right), a.dot(up), a.dot(forward));
        let (rb, ub, fb) = (b.dot(right), b.dot(up), b.dot(forward));

        // 3. La profondeur de l'œil : assez loin pour que les deux Robos rentrent dans le
        //    champ, de côté (pente × 0,9375) comme en hauteur (pente × 0,625), et jamais à
        //    moins de `margin` du plus proche. Plus petit = plus en arrière.
        let slope = params.fov_sin.div(params.fov_cos);
        let half = Fx32::from_raw(0x800);
        let fit = |gap: Fx32, factor: i32| {
            let spread = gap
                .wrapping_abs()
                .div(slope.mul_round(Fx32::from_raw(factor)));
            (fa + fb - spread).mul_round(half)
        };
        let depth = (fa.min(fb) - params.margin)
            .min(fit(ra - rb, 0xF00))
            .min(fit(ua - ub, 0xA00));

        // 4. La position de côté et en hauteur qui centre les deux Robos à cette profondeur
        //    (règle de trois, ×16 puis ÷16 pour garder des chiffres).
        let inverse = Fx32::from_raw(0x10000).div(fa + fb - depth - depth);
        let center = |pa: Fx32, pb: Fx32| {
            let sum = pb.mul_round(fa) + pa.mul_round(fb) - (pa + pb).mul_round(depth);
            Fx32::from_raw(sum.mul_round(inverse).raw() >> 4)
        };
        let mut eye = Vec3::mul_add(center(ra, rb), right, Vec3::ZERO);
        eye = Vec3::mul_add(center(ua, ub), up, eye);
        eye = Vec3::mul_add(depth, forward, eye);

        let middle = a.lerp(b, half);
        self.distance = (eye - middle).length();
        let target = Vec3::mul_add(Fx32::ONE, forward, eye);

        // 5. La moitié du chemin depuis la position d'avant.
        self.eye = self.eye.lerp(eye, half);
        self.target = self.target.lerp(target, half);
    }

    /// La vue REAR (`0x02023EFC`, main). `[CRA][CONFIRMÉ EXP-017]` (relevé 20 : 153 pas
    /// identiques, `tests/select_trace.rs`), sauf trois branches jamais parcourues, lues dans
    /// le code (`[HYPOTHÈSE, hors d'atteinte : branches jamais parcourues]`) : la limite à 45° (étape 2), le demi-tour exact (dans
    /// `turn_step`) et l'œil remonté sous les pieds (étape 5).
    ///
    /// Quand une rotation est impossible (axe nul, ou vecteur le long de l'axe), le jeu ne
    /// touche pas à la case de sortie : on garde ce qu'elle contenait (`unwrap_or`).
    fn follow_behind(&mut self, ours: Subject, other: Subject) {
        let (a, b) = (ours.aim(), other.aim());
        let world_up = Vec3::new(Fx32::ZERO, Fx32::ONE, Fx32::ZERO);
        let flat = |v: Vec3| Vec3::new(v.x, Fx32::ZERO, v.z);
        // La direction de visée d'avant ce pas.
        let before = (self.target - self.eye).normalize_or_up();

        // 1. Où la caméra voudrait regarder : depuis un point à 64 derrière notre Robo (à
        //    l'opposé de l'adversaire) et 48 plus haut, vers l'adversaire.
        let away = (a - b).normalize_or_up();
        let mut ideal_eye = Vec3::mul_add(Fx32::from_int(64), away, a);
        ideal_eye.y = (ideal_eye.y + Fx32::from_int(48)).max(a.y);
        let mut wanted = (b - ideal_eye).normalize_or_up();

        // 2. Jamais penchée de plus de 45° (0x2000) vers le haut ou le bas.
        let level = flat(wanted);
        if angle_between(level, wanted).raw() > 0x2000 {
            let axis = level.cross(wanted);
            wanted = level
                .rotate_axis(axis, Angle::from_raw(0x2000))
                .unwrap_or(wanted)
                .normalize_or_up();
        }

        // 3. De haut en bas : la moitié de l'écart d'inclinaison (mesurée depuis la
        //    verticale), en prenant le plus court chemin ; rien si c'est minuscule.
        let gap = (angle_between(world_up, wanted) - angle_between(world_up, before)).raw();
        let half_gap = if gap <= 0x8000 {
            gap >> 1
        } else {
            0u16.wrapping_sub((0u16.wrapping_sub(gap)) >> 1)
        };
        let tilted = if half_gap > 0x20 && half_gap < 0xFFE0 {
            // Case jamais remplie par le jeu si la rotation échoue : `[INCONNU]`, on garde
            // l'ancienne visée.
            before
                .rotate_axis(world_up.cross(before), Angle::from_raw(half_gap))
                .unwrap_or(before)
                .normalize_or_up()
        } else {
            before
        };

        // 4. De gauche à droite : zone morte de 0xC00 (≈ 17°) ; au-delà, un huitième de
        //    l'écart en trop, entre 0x80 et 0x300 par pas (0 si moins de 0x50).
        let from = flat(before).normalize_or_up();
        let to = if flat(wanted).is_nonzero() {
            flat(wanted).normalize_or_up()
        } else {
            flat(a - b).normalize_or_up()
        };
        let turn = turn_step(Angle::acos(from.dot(to)).raw());
        let look = tilted
            .rotate_axis(from.cross(to), Angle::from_raw(turn))
            .unwrap_or(wanted)
            .normalize_or_up();

        // 5. L'œil : à 40 en arrière des pieds de notre Robo, le long de la visée relevée de
        //    0xC00 (≈ 17°). S'il passe sous les pieds, on le remonte le long de la visée.
        let raised = look
            .rotate_axis(world_up.cross(look), Angle::from_raw(0xC00))
            .unwrap_or(world_up)
            .normalize_or_up();
        let feet = ours.position;
        let mut eye = Vec3::mul_add(Fx32::from_int(-40), raised, feet);
        if eye.y < feet.y {
            let rise = feet.y.raw().wrapping_sub(eye.y.raw());
            eye.y = feet.y;
            eye.x += slide(look.x, rise, look.y);
            eye.z += slide(look.z, rise, look.y);
        }

        // 6. La cible juste devant l'œil, puis l'angle de la croix, avec la **nouvelle** place.
        self.eye = eye;
        self.target = Vec3::mul_add(Fx32::ONE, look, eye);
        let to_eye = self.eye - self.target;
        self.angle = Angle::atan2(to_eye.x, to_eye.z);
    }
}

/// L'angle entre deux directions (`0x02024D5C`) : chacune ramenée à une longueur de 1, puis
/// l'arc cosinus de leur produit scalaire.
pub(crate) fn angle_between(a: Vec3, b: Vec3) -> Angle {
    Angle::acos(a.normalize_or_up().dot(b.normalize_or_up()))
}

/// Le virage horizontal d'un pas en vue REAR, depuis l'écart `raw` (0 à `0x8000`).
fn turn_step(raw: u16) -> u16 {
    if raw == 0x8000 {
        // Demi-tour exact : un peu moins d'un demi-tour, sans doute pour choisir un côté.
        return 0x7F00;
    }
    if raw <= 0xC00 {
        return 0;
    }
    match (raw - 0xC00) >> 3 {
        s if s > 0x300 => 0x300,
        s if s < 0x50 => 0,
        s if s < 0x80 => 0x80,
        s => s,
    }
}

/// Le décalage qui garde l'œil sur la ligne de visée quand on le remonte de `rise` :
/// `(composante × rise) / montée de la visée`, en entiers (multiplication sur 32 bits,
/// division arrondie vers zéro, `0x02093D10`).
fn slide(along: Fx32, rise: i32, climb: Fx32) -> Fx32 {
    let product = along.raw().wrapping_mul(rise);
    // Division par 0 : non relevée (`[INCONNU]`), on ne décale pas.
    Fx32::from_raw(product.checked_div(climb.raw()).unwrap_or(0))
}
