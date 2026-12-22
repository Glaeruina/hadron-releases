//! Ce qui bouge dans une arène (Phase 8, sous-étape 6, palier 3 ; EXP-036).
//!
//! Image : le décor est une maquette fixe (le monde des collisions, ses triangles au repos) ;
//! certaines pièces sont montées sur des vérins. `ArenaMotion` est le tableau de commande des
//! vérins : à chaque pas, il décide où en est chaque pièce, puis écrit sa translation dans
//! l'objet de collision (sa matrice), comme le jeu.
//!
//! Pour l'instant, une seule sorte de vérin : le **bloc qui descend** (`msh_push`, le centre de
//! `stage014`), un cycle de 301 pas déclenché par un Robo qui le touche
//! (`0x0202EB8C`–`0x0202ED5C`, main) `[CRA][CONFIRMÉ EXP-036]` (code lu ; relevés 8 à 10) :
//! - pas 1 à 29 : il tremble, décalage = −2 × sin(pas × `0x1555`, sur 15 bits) ;
//! - pas 30 : décalage nul ;
//! - pas 31 à 130 : il descend de 614 par pas (100 pas : −61 400, ≈ −15 unités) ;
//! - pas 131 à 250 : il reste en bas ;
//! - pas 251 à 300 : il remonte de 1 229 par pas ;
//! - pas 301 : remis au repos (compteur −1, décalage nul), prêt à repartir.
//!
//! Le compteur n'avance que si le combat a vraiment commencé (`monde + 0x87F4` ≠ 0 : à partir
//! du 2ᵉ tour de la phase 5 dans le relevé 10, quand les deux Robos sont sortis de leur dé).

use crate::sound::{SoundRequest, StageSound};
use hadron_fx::{Angle, Fx32, Vec3};

use hadron_fx::geometry::{Command, GeometryEngine};

use crate::collision::CollisionWorld;
use crate::pose::{BoneStep, Channel, Clip, Rotation, push_joint};

/// La rotation identité (fx32, ordre de la DS).
const IDENTITY: [i32; 9] = [0x1000, 0, 0, 0, 0x1000, 0, 0, 0, 0x1000];

/// Le pas d'angle du tremblement (`0x0202ED60`).
const SHAKE_STEP: u32 = 0x1555;
/// Le tremblement dure jusqu'à ce pas (inclus).
const SHAKE_END: i32 = 29;
/// Pas de la descente (inclus) et sa vitesse (`0x0202ED6C`).
const DOWN: (i32, i32) = (31, 130);
const DOWN_SPEED: i32 = 614;
/// Pas de la remontée (inclus) et sa vitesse (`0x0202ED70`).
const UP: (i32, i32) = (251, 300);
const UP_SPEED: i32 = 1229;
/// À ce pas, le bloc revient au repos (`0x0202ED74`).
const CYCLE_END: i32 = 301;

/// Un bloc qui descend : son objet de collision, ses champs `+0x38` (mis en route), `+0x3C`
/// (compteur ; −1 = au repos) et `+0x44` (décalage vertical).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lift {
    pub object: usize,
    /// La translation de repos de l'objet (celle de son os).
    pub rest: Vec3,
    pub armed: bool,
    pub counter: i32,
    pub offset: Fx32,
}

impl Lift {
    /// Un pas du cycle (`counting` : l'interrupteur `monde + 0x87F4`).
    fn step(&mut self, counting: bool) {
        if !self.armed || self.counter < 0 || !counting {
            return;
        }
        self.counter += 1;
        let c = self.counter;
        if (1..=SHAKE_END).contains(&c) {
            // L'angle sur 15 bits (`and 0x7FFF`) : le sinus reste positif, le bloc rebondit.
            let angle = Angle::from_raw(((c as u32).wrapping_mul(SHAKE_STEP) & 0x7FFF) as u16);
            self.offset = Fx32::from_raw(-(angle.sin().raw() << 1));
        } else if c == SHAKE_END + 1 {
            self.offset = Fx32::ZERO;
        } else if (DOWN.0..=DOWN.1).contains(&c) {
            self.offset -= Fx32::from_raw(DOWN_SPEED);
        } else if (UP.0..=UP.1).contains(&c) {
            self.offset += Fx32::from_raw(UP_SPEED);
        } else if c >= CYCLE_END {
            self.counter = -1;
            self.offset = Fx32::ZERO;
        }
    }
}

/// Les pièces que l'animation du décor (`stg.nsbca`) fait bouger : l'objet de collision suit
/// l'os du même nom, une image d'animation par pas, en boucle (`stage015` : le muret
/// `msh_obj1`, allers-retours de ±36,875 en 3 600 pas) `[CRA][CONFIRMÉ EXP-036]` (relevés 8
/// et 11 : translation de l'objet = celle de l'os, au bit près, dès le 2ᵉ tour du combat).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DecorMotion {
    pub clip: Clip,
    /// Les instructions d'os du programme du décor, dans l'ordre : de quoi rejouer sa pose
    /// dans la puce, comme son dessin ([`DecorMotion::poses`]).
    pub steps: Vec<BoneStep>,
    pub glides: Vec<Glide>,
    /// L'animation de visibilité du décor (`stg.nsbva`), s'il en a une.
    pub visibility: Option<Visibility>,
    /// Les objets de collision qui prennent la visibilité de l'os du même nom.
    pub shows: Vec<Show>,
    /// L'image d'animation en cours (la même pour les os et la visibilité : relevé 14).
    pub frame: u16,
}

/// L'animation de visibilité du décor : une case par (image, os), 32 par mot.
///
/// Image : un tableau de cases à cocher, une ligne par image ; décochée, la pièce disparaît
/// de l'écran **et** des collisions. À chaque tour, avant les Robos, le jeu range dans le mot
/// `+0x00` de l'objet de collision le mot qui porte la case de son os, réduit à cette case
/// `[CRA][CONFIRMÉ EXP-036]` (relevé 14 : 603 tours de la bûche de `stage033` identiques,
/// visibilité et position prises à la même image ; écrivain `0x0202EB48`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Visibility {
    pub frame_count: u16,
    pub bone_count: u16,
    pub words: Vec<u32>,
}

impl Visibility {
    /// Le mot de la case de l'os `bone` à l'image `frame`, réduit à cette case : 0 = caché.
    /// La case est le bit `(image × os + os) mod 32` du mot `(image × os + os) / 32`.
    pub fn word(&self, frame: u16, bone: usize) -> u32 {
        if frame >= self.frame_count || bone >= usize::from(self.bone_count) {
            return 0;
        }
        let index = usize::from(frame) * usize::from(self.bone_count) + bone;
        self.words
            .get(index / 32)
            .map_or(0, |word| word & (1 << (index % 32)))
    }
}

/// Un objet de collision qui prend la visibilité de l'os du même nom du décor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Show {
    pub object: usize,
    /// L'os du décor.
    pub joint: usize,
}

/// Un objet de collision qui suit l'os du même nom du décor animé.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Glide {
    pub object: usize,
    /// L'os du décor.
    pub joint: usize,
    /// La translation-monde de repos de l'os (le dessin déplace l'os de l'écart avec elle).
    pub rest: Vec3,
}

impl DecorMotion {
    /// Le décor animé `clip`, joué par le programme d'os `steps` (os du décor `bones`, leur
    /// parent `parents`, et la translation-monde de repos de chacun, `rests`), et les objets de
    /// collision `world` qui le suivent : ceux dont l'os du même nom, **ou l'un de ses
    /// ancêtres**, a une courbe de déplacement ou de rotation (`stage011`, `stage012` : objets
    /// qui tournent en avançant ; `stage044` : neuf plateformes emportées par deux os animés
    /// dont elles sont les enfants `[CRA][CONFIRMÉ EXP-062]`, objets de collision relevés).
    pub fn new(
        clip: Clip,
        steps: Vec<BoneStep>,
        bones: &[String],
        parents: &[Option<usize>],
        rests: &[Vec3],
        world: &CollisionWorld,
    ) -> Self {
        let curved = |joint: usize| {
            clip.joints.get(joint).is_some_and(|track| {
                let curve =
                    |axes: &[Channel; 3]| axes.iter().any(|a| matches!(a, Channel::Curve(_)));
                track.translation.as_ref().is_some_and(curve)
                    || matches!(track.rotation, Some(Rotation::Curve(_)))
            })
        };
        // L'os ou l'un de ses ancêtres bouge (la chaîne s'arrête à la racine, ou à un os qui se
        // désigne lui-même ; au plus autant de pas que d'os).
        let moving = |joint: usize| {
            let mut at = Some(joint);
            for _ in 0..=bones.len() {
                let Some(j) = at else { return false };
                if curved(j) {
                    return true;
                }
                at = parents.get(j).copied().flatten().filter(|&p| p != j);
            }
            false
        };
        let glides = world
            .objects
            .iter()
            .enumerate()
            .filter_map(|(object, o)| {
                let joint = bones.iter().position(|b| *b == o.name)?;
                moving(joint).then_some(Glide {
                    object,
                    joint,
                    rest: rests[joint],
                })
            })
            .collect();
        Self {
            clip,
            steps,
            glides,
            ..Self::default()
        }
    }

    /// La matrice de chaque os suivi à l'image en cours, `(os, rotation, translation)` :
    /// le programme d'os du décor passé à la puce depuis l'identité, la matrice de position
    /// relue juste après l'os, comme `ArenaBoneCallback` (`ReadCurrentMatrix`, `0x0202EB68`)
    /// `[CRA][code lu]`. Pour un parent sans rotation, c'est exactement la rotation de la courbe
    /// et la translation du parent + la sienne (relevé 13 d'EXP-036, `stage028`).
    fn poses(&self) -> Vec<(usize, [i32; 9], Vec3)> {
        let frame = i32::from(self.frame) << 12;
        let mut ge = GeometryEngine::default();
        ge.execute(&Command::Mode(2));
        ge.execute(&Command::Identity);
        let mut out = Vec::new();
        let mut commands = Vec::new();
        for step in &self.steps {
            if let Some(slot) = step.restore {
                ge.execute(&Command::Restore(slot.into()));
            }
            commands.clear();
            push_joint(
                &mut commands,
                &self.clip.joint(usize::from(step.joint), frame),
            );
            for command in &commands {
                ge.execute(command);
            }
            let joint = usize::from(step.joint);
            if self.glides.iter().any(|g| g.joint == joint) {
                let m = ge.position.to_4x3();
                let rotation = std::array::from_fn(|k| m[k]);
                out.push((joint, rotation, Vec3::from_raw([m[9], m[10], m[11]])));
            }
            if let Some(slot) = step.store {
                ge.execute(&Command::Store(slot.into()));
            }
        }
        out
    }

    /// Le même décor, avec son animation de visibilité : chaque objet de collision dont un
    /// os du décor `bones` porte le nom la suit (`msh_area`, sans os du décor, reste à 1).
    pub fn with_visibility(
        mut self,
        visibility: Visibility,
        bones: &[String],
        world: &CollisionWorld,
    ) -> Self {
        self.shows = world
            .objects
            .iter()
            .enumerate()
            .filter_map(|(object, o)| {
                let joint = bones.iter().position(|b| *b == o.name)?;
                Some(Show { object, joint })
            })
            .collect();
        self.visibility = Some(visibility);
        self
    }

    /// L'os `joint` du décor est-il dessiné à l'image en cours ? (Vrai sans visibilité.)
    pub fn is_visible(&self, joint: usize) -> bool {
        self.is_visible_at(self.frame, joint)
    }

    /// [`DecorMotion::is_visible`] à l'image `frame` (celle du dessin, [`DecorMotion::drawn_frame`]).
    pub fn is_visible_at(&self, frame: u16, joint: usize) -> bool {
        self.visibility
            .as_ref()
            .is_none_or(|v| v.word(frame, joint) != 0)
    }

    /// L'image du décor que montre un dessin : la pose des collisions, ou le cran suivant quand
    /// le jeu dessine sans avancer ses animations après le pas qui les a avancées (`ahead` : la
    /// pause, le ralenti du KO, la scène de la Fusion pure, le fondu de sortie). `ArenaAnimStep`
    /// avance le squelette et la visibilité du décor avec ses textures et ses matériaux
    /// `[CRA][code lu ; CONFIRMÉ M6-c0 : relevé hadron18, le dôme de stage036 pendant le fondu
    /// de la scène de Fusion automatique, polygones relevés aux images 11 862, 11 866, 11 870]`.
    pub fn drawn_frame(&self, ahead: bool) -> u16 {
        if ahead {
            (self.frame + 1) % self.clip.frame_count.max(1)
        } else {
            self.frame
        }
    }
}

/// L'horloge d'une animation du décor qui ne fait bouger aucun objet de collision : les
/// textures (`stg.nsbta`) et les matériaux (`stg.nsbma`) du décor dessiné.
///
/// Image : une pendule par animation, toutes remontées au même instant et poussées du même
/// cran ; chacune revient au début de son cadran (sa longueur) indépendamment des autres.
///
/// Ce que fait le jeu `[CRA][code lu ; CONFIRMÉ EXP-047]` : `ArenaAnimStep` (`0x02026570`,
/// appelé après chaque pas du combat, `0x020E693C`) avance d'une image les **quatre**
/// animations du décor (squelette, visibilité, texture, matériau : `arène + 0x80`, `+0x8C`,
/// `+0x98`, `+0xA4` vues de cette fonction) ; chacune reboucle en **retirant** sa longueur.
/// Relevé 1 (`decor_clock.lua`) : les horloges valent 0 au premier pas du combat et gagnent
/// 1,0 par pas ensemble (`stage015` : squelette et texture ; `stage022` : texture et
/// matériau), comme [`DecorMotion::frame`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AnimClock {
    /// L'image en cours.
    pub frame: u16,
    /// La longueur de l'animation, en images.
    pub length: u16,
}

impl AnimClock {
    /// Une horloge à 0 pour une animation de `length` images.
    pub fn new(length: u16) -> Self {
        Self { frame: 0, length }
    }

    /// Un cran : une image de plus ; à la longueur, on retire la longueur (`subge`).
    pub fn step(&mut self) {
        self.frame = self.frame.wrapping_add(1);
        if self.frame >= self.length {
            self.frame -= self.length;
        }
    }
}

/// Les débris de la caisse qui vient de casser (modèle `stageKIBAKO` ou `stageICE` : une
/// explosion et cinq éclats), dessinés avec le décor.
///
/// Image : un feu d'artifice posé sur la caisse, qui dure une trentaine de pas. Il n'y en a
/// qu'un à la fois : une autre caisse qui casse le rallume ailleurs.
///
/// Ce que fait le jeu `[CRA][code lu ; EXP-047]` : à chaque balle qui laisse une caisse à 0 PV
/// ou moins (`DamageCrate` répond 4), `BulletHitCrate` (`0x02025D40`) remet l'horloge
/// `arène + 0x294` à 0, joue le bruit (`StageSePlay`, son 6) et range la place
/// ([`crate::collision::CollisionObject::debris_place`]) en `arène + 0x2C8` ;
/// `ArenaAnimStep` avance l'horloge d'une image par pas et l'éteint (−1,0) quand elle atteint
/// la longueur du squelette des débris ; −1,0 au chargement.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Debris {
    /// L'image en cours (dessinée de 1 à la longueur − 1).
    pub frame: u16,
    /// La place de l'effet (`arène + 0x2C8`).
    pub place: Vec3,
}

/// La partition du son du décor (fiche d'arène + 0xA0, + 0x100) : 24 images de départ, 24
/// images d'arrêt, en 20.12 ; une valeur ≤ 0 termine la liste (−1 dans les fiches) `[CRA][code
/// lu : ArenaAnimStep ; CONFIRMÉ EXP-057]`. Par défaut, que des zéros : ce que contiennent
/// les fiches sans 2ᵉ bruit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DecorCues {
    pub starts: [i32; DECOR_CUES],
    pub stops: [i32; DECOR_CUES],
}

/// Le nombre de cases de chaque liste de la partition.
pub const DECOR_CUES: usize = 24;

/// Le fondu de l'arrêt du son du décor (`StageSeStop(…, 7, 15)`).
const DECOR_STOP_FADE: i32 = 15;

/// Ce qui bouge dans une arène.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ArenaMotion {
    pub lifts: Vec<Lift>,
    /// Le décor animé, s'il fait bouger des objets de collision.
    pub decor: Option<DecorMotion>,
    /// La vitesse des tapis (fiche + 0x164) ; 0 : pas de tapis.
    pub belt_speed: Fx32,
    /// Les caisses (`msh_wbox`) : une caisse sans PV est éteinte à chaque tour.
    pub crates: Vec<usize>,
    /// La translation de repos de chaque caisse (même ordre que [`ArenaMotion::crates`]).
    pub crate_rests: Vec<Vec3>,
    /// Les caisses bousculées au tour d'avant (objet, bousculade : [`ArenaMotion::kick`]), à
    /// appliquer au prochain [`ArenaMotion::apply`], une seule fois.
    pub kicks: Vec<(usize, Vec3)>,
    /// L'horloge de l'animation de texture du décor (`stg.nsbta`), s'il en a une.
    pub textures: Option<AnimClock>,
    /// L'horloge de l'animation de matériau du décor (`stg.nsbma`), s'il en a une.
    pub materials: Option<AnimClock>,
    /// Les horloges des textures et des matériaux ont déjà pris le cran des tours qui dessinent
    /// sans pas ([`ArenaMotion::draw_without_step`]).
    pub drawn_ahead: bool,
    /// Les débris de la dernière caisse cassée, tant qu'ils jouent.
    pub debris: Option<Debris>,
    /// La longueur de l'animation des débris (squelette de `stageKIBAKO`, 30 images) ; 0 :
    /// pas de débris (ils s'éteignent au premier pas).
    pub debris_length: u16,
    /// La partition du son du décor, et où elle en est : la prochaine case des départs
    /// (`arène + 0x10`) et des arrêts (`+ 0x14`), remises à 0 quand le décor reboucle.
    pub cues: DecorCues,
    pub next_start: usize,
    pub next_stop: usize,
    /// Un bloc `msh_push` a levé le drapeau du son (`monde + 0x87F8`, `PushPieceStep`) ; le
    /// passage du décor joue le son et le baisse.
    pub push_sounded: bool,
    /// Les sons de l'arène demandés par le dernier [`ArenaMotion::advance`] (EXP-057).
    pub sounds: Vec<SoundRequest>,
    /// Les objets portés par le décor ont déjà été posés une fois ([`ArenaMotion::unposed`]).
    pub posed: bool,
}

impl ArenaMotion {
    /// Les pièces mobiles du monde `world`, au repos : un bloc par objet `msh_push`.
    pub fn new(world: &CollisionWorld) -> Self {
        let lifts = world
            .objects
            .iter()
            .enumerate()
            .filter(|(_, o)| o.is_push())
            .map(|(object, o)| Lift {
                object,
                rest: o.offset,
                armed: false,
                counter: -1,
                offset: Fx32::ZERO,
            })
            .collect();
        let (crates, crate_rests) = world
            .objects
            .iter()
            .enumerate()
            .filter(|(_, o)| o.is_wbox())
            .map(|(object, o)| (object, o.offset))
            .unzip();
        Self {
            lifts,
            crates,
            crate_rests,
            ..Self::default()
        }
    }

    /// Une balle vient de bousculer la caisse `object` (`objet + 0x20` = `kick`, écrit par
    /// `DamageCrate`, `0x0202EE80`) : au passage suivant du décor, la translation de son os
    /// prend la bousculade **en plus**, puis elle est remise à zéro (`PushPieceStep`,
    /// `0x0202EBC4`–`0x0202EC14`) ; les matrices de son objet de collision suivent l'os. La
    /// caisse fait donc un saut de 2 unités pendant un tour, et peut pousser un Robo collé à
    /// elle `[CRA][code lu ; CONFIRMÉ EXP-046]` (scène `canon_caisse` : notre Robo repoussé de
    /// 1,87 puis de 0,125 au tour qui suit chacun des deux premiers tirs dans la caisse).
    /// Deux coups au même tour : le dernier l'emporte (`VEC_Scale` écrit, n'ajoute pas).
    pub fn kick(&mut self, object: usize, kick: Vec3) {
        self.kicks.retain(|&(o, _)| o != object);
        self.kicks.push((object, kick));
    }

    /// La même arène, avec son décor animé : toujours gardé, même s'il ne fait bouger ni
    /// n'éteint aucun objet de collision, car le dessin le joue aussi (le ciel qui tourne de
    /// `stage017`, os `msh_obj8` sans collision : jeté avant EXP-047, il restait au repos).
    pub fn with_decor(mut self, decor: DecorMotion) -> Self {
        self.decor = Some(decor);
        self
    }

    /// La même arène, avec les horloges de ses animations de texture et de matériau (leurs
    /// longueurs ; `None` : pas d'animation).
    pub fn with_drawn_clocks(mut self, textures: Option<u16>, materials: Option<u16>) -> Self {
        self.textures = textures.map(AnimClock::new);
        self.materials = materials.map(AnimClock::new);
        self
    }

    /// Un tour qui dessine sans pas (le départ, `PhaseHandlerDrawOnly`) : le jeu dessine
    /// l'arène pendant `CombatTick`, puis avance ses horloges (`ArenaAnimStep`, juste après) ;
    /// les tours sans pas dessinent donc avec le cran pris après le dernier dessin du combat,
    /// une fois pour toutes (plus rien ne les avance) `[CRA][code lu ; CONFIRMÉ EXP-068]`
    /// (démo 2, `stage022` : le sable des 30 images du fondu de fin).
    pub fn draw_without_step(&mut self) {
        if self.drawn_ahead {
            return;
        }
        self.drawn_ahead = true;
        for clock in [&mut self.textures, &mut self.materials]
            .into_iter()
            .flatten()
        {
            clock.step();
        }
    }

    /// La même arène, avec la longueur de l'animation de ses débris de caisse.
    pub fn with_debris(mut self, length: u16) -> Self {
        self.debris_length = length;
        self
    }

    /// Une balle vient de laisser la caisse `object` à 0 PV ou moins : les débris (re)partent
    /// de l'image 0, à sa place dans le monde `world` (matrices du pas où elle casse).
    pub fn break_crate(&mut self, world: &CollisionWorld, object: usize) {
        self.debris = Some(Debris {
            frame: 0,
            place: world.objects[object].debris_place(),
        });
    }

    /// La même arène, avec la partition du son de son décor.
    pub fn with_decor_cues(mut self, cues: DecorCues) -> Self {
        self.cues = cues;
        self
    }

    /// La même arène, avec la vitesse de ses tapis.
    pub fn with_belts(mut self, speed: Fx32) -> Self {
        self.belt_speed = speed;
        self
    }

    /// Rien ne bouge dans cette arène.
    pub fn is_still(&self) -> bool {
        self.lifts.is_empty()
            && self.decor.is_none()
            && self.belt_speed == Fx32::ZERO
            && self.crates.is_empty()
            && self.textures.is_none()
            && self.materials.is_none()
    }

    /// Un Robo touche l'objet `object` (`0x0202EE00`) : un bloc au repos se met en route
    /// (compteur 0, décalage nul).
    pub fn touch(&mut self, object: usize) {
        if let Some(lift) = self.lifts.iter_mut().find(|l| l.object == object)
            && lift.counter == -1
        {
            lift.armed = true;
            lift.counter = 0;
            lift.offset = Fx32::ZERO;
        }
    }

    /// Le pas des pièces, au début du tour, avant les Robos : chaque bloc avance (si
    /// `counting`). Une fois par tour ; puis [`ArenaMotion::apply`] sur chaque monde.
    ///
    /// Les sons (EXP-057), dans l'ordre d'`ArenaAnimStep` : la partition du décor (un départ,
    /// puis un arrêt au plus), puis le son d'un bloc qui vient de lever son drapeau.
    pub fn advance(&mut self, counting: bool) {
        self.sounds.clear();
        // Les blocs d'abord : leur drapeau (`PushPieceStep`, `0x0202ED2C`–`0x0202ED48`), levé au
        // début du tremblement et au début de la remontée, fait jouer le son **au même tour**
        // `[CRA][CONFIRMÉ EXP-057]` (`stage014`, 3 sons au tour près).
        for lift in &mut self.lifts {
            lift.step(counting);
            if counting && (lift.counter == 1 || lift.counter == UP.0) {
                self.push_sounded = true;
            }
        }
        if let Some(decor) = &mut self.decor
            && counting
        {
            // En boucle `[HYPOTHÈSE, hors d'atteinte : un cycle de 3 600 pas, plus long que nos relevés]`.
            decor.frame = (decor.frame + 1) % decor.clip.frame_count.max(1);
            // Le compteur du squelette que lit la partition (`[arène + 0x80]`) avance dès le
            // premier tour du combat, `ArenaAnimStep` l'augmentant sans condition : il a un tour
            // d'avance sur notre pose (`frame`, celle des collisions, qui part au 2ᵉ tour)
            // `[CRA][hypothèse vérifiée EXP-057]` (4 départs et 4 arrêts de `stage016`, au tour
            // près). Au premier tour du combat, le jeu compare déjà sa partition (compteur 1)
            // et nous pas. Sans effet : aucune fiche n'a de case si tôt (la plus petite : 117),
            // test `content::no_decor_cue_falls_on_the_first_tour`.
            let length = decor.clip.frame_count.max(1);
            let clock = (decor.frame + 1) % length;
            // Le compteur reboucle : la partition repart du début.
            if clock == 0 {
                (self.next_start, self.next_stop) = (0, 0);
            }
            let at = i32::from(clock) << 12;
            // La prochaine case d'une liste, si l'image du décor l'a atteinte.
            let due = |list: &[i32; DECOR_CUES], next: usize| {
                list.get(next).is_some_and(|&cue| 0 < cue && cue <= at)
            };
            if due(&self.cues.starts, self.next_start) {
                self.sounds.push(SoundRequest::Stage(StageSound::Decor));
                self.next_start += 1;
            }
            if due(&self.cues.stops, self.next_stop) {
                self.sounds.push(SoundRequest::StageStop {
                    sound: StageSound::Decor,
                    fade: DECOR_STOP_FADE,
                });
                self.next_stop += 1;
            }
        }
        // Le son du bloc levé à ce tour, après la partition (`0x0202677C`).
        if counting && self.push_sounded {
            self.push_sounded = false;
            self.sounds.push(SoundRequest::Stage(StageSound::Decor));
        }
        // Les textures et les matériaux, au même cran (`ArenaAnimStep`), puis les débris.
        if counting {
            for clock in [&mut self.textures, &mut self.materials]
                .into_iter()
                .flatten()
            {
                clock.step();
            }
            if let Some(debris) = &mut self.debris {
                debris.frame += 1;
                if debris.frame >= self.debris_length {
                    self.debris = None;
                }
            }
        }
    }

    /// Les objets portés par le décor animé, avant le premier pas de l'arène : leur matrice
    /// n'est pas encore calculée (translation nulle, sans rotation) `[CRA][hypothèse vérifiée,
    /// EXP-062]` (`stage044`, premier tour du combat : la plateforme `msh_obj2`, à +5,0 au
    /// repos, est à 0 pour la prédiction de l'attaque chargée de l'IA, à +5,0 ensuite).
    pub fn unposed(&self, world: &mut CollisionWorld) {
        for glide in self.decor.iter().flat_map(|d| &d.glides) {
            let object = &mut world.objects[glide.object];
            (object.offset, object.previous, object.rotation) = (Vec3::ZERO, Vec3::ZERO, None);
        }
    }

    /// Les matrices des objets après [`ArenaMotion::advance`] : chaque objet garde sa
    /// translation d'avant, puis prend la nouvelle.
    pub fn apply(&self, world: &mut CollisionWorld) {
        for object in &mut world.objects {
            object.previous = object.offset;
        }
        // Les caisses : à leur place de repos, plus leur bousculade du tour d'avant.
        for (&object, &rest) in self.crates.iter().zip(&self.crate_rests) {
            let kick = self
                .kicks
                .iter()
                .find(|&&(o, _)| o == object)
                .map_or(Vec3::ZERO, |&(_, k)| k);
            world.objects[object].offset = rest + kick;
        }
        for lift in &self.lifts {
            world.objects[lift.object].offset =
                lift.rest + Vec3::new(Fx32::ZERO, lift.offset, Fx32::ZERO);
        }
        if let Some(decor) = &self.decor {
            for (joint, rotation, translation) in decor.poses() {
                for glide in decor.glides.iter().filter(|g| g.joint == joint) {
                    let object = &mut world.objects[glide.object];
                    object.offset = translation;
                    // L'identité reste `None` : le chemin exact des objets sans rotation.
                    object.rotation = (rotation != IDENTITY).then_some(rotation);
                }
            }
            // La visibilité, à la même image (écrite juste avant la position dans le jeu).
            if let Some(visibility) = &decor.visibility {
                for show in &decor.shows {
                    world.objects[show.object].shown = visibility.word(decor.frame, show.joint);
                }
            }
        }
        // Le passage du décor (`0x0202EB2C`–`0x0202EB40`) : une caisse sans PV voit sa case
        // de visibilité forcée à 0, au dessin comme dans le mot `+0x00` : elle sort des
        // collisions `[CRA][CONFIRMÉ EXP-036]` (code lu ; relevé 20).
        for &object in &self.crates {
            if world.objects[object].hp <= 0 {
                world.objects[object].shown = 0;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collision::CollisionObject;

    /// Les débris partent de l'image 0, sont dessinés de 1 à la longueur − 1, puis s'éteignent.
    #[test]
    fn the_debris_play_once() {
        let world = CollisionWorld {
            objects: vec![CollisionObject {
                bone: 0,
                name: "msh_wbox1".to_owned(),
                triangles: Vec::new(),
                min: Vec3::from_raw([-0x1000, 0, -0x1000]),
                max: Vec3::from_raw([0x1000, 0x2000, 0x1000]),
                offset: Vec3::from_raw([0x8000, 0, 0]),
                previous: Vec3::ZERO,
                rotation: None,
                belt: None,
                shown: 1,
                hp: 0,
            }],
        };
        let mut motion = ArenaMotion::new(&world).with_debris(3);
        motion.break_crate(&world, 0);
        // Milieu de la boîte (0 ; 1,0 ; 0), 3,5 plus haut, déplacé de 8,0 en x.
        assert_eq!(
            motion.debris.map(|d| d.place.raw()),
            Some([0x8000, 0x1000 + 0x3800, 0])
        );
        let frames: Vec<Option<u16>> = (0..3)
            .map(|_| {
                motion.advance(true);
                motion.debris.map(|d| d.frame)
            })
            .collect();
        assert_eq!(frames, [Some(1), Some(2), None]);
    }

    /// L'horloge des textures avance avec le combat, reboucle en retirant sa longueur, et
    /// attend l'interrupteur comme le reste du décor.
    #[test]
    fn the_texture_clock_runs_with_the_fight() {
        let mut motion = ArenaMotion::default().with_drawn_clocks(Some(3), None);
        assert!(!motion.is_still());
        motion.advance(false);
        assert_eq!(motion.textures.map(|c| c.frame), Some(0));
        let frames: Vec<u16> = (0..4)
            .map(|_| {
                motion.advance(true);
                motion.textures.map_or(99, |c| c.frame)
            })
            .collect();
        assert_eq!(frames, [1, 2, 0, 1]);
        assert_eq!(motion.materials, None);
    }

    fn lift() -> Lift {
        Lift {
            object: 0,
            rest: Vec3::ZERO,
            armed: true,
            counter: 0,
            offset: Fx32::ZERO,
        }
    }

    #[test]
    fn the_lift_shakes_like_the_record() {
        // Relevé 10 : −4 092, −7 090, −8 192, −7 096, −4 104, −12, puis de nouveau −4 092.
        let mut l = lift();
        let mut seen = Vec::new();
        for _ in 0..7 {
            l.step(true);
            seen.push(l.offset.raw());
        }
        assert_eq!(seen, [-4092, -7090, -8192, -7096, -4104, -12, -4092]);
    }

    #[test]
    fn the_lift_goes_down_then_up_then_rests() {
        let mut l = lift();
        for _ in 0..130 {
            l.step(true);
        }
        assert_eq!(l.offset.raw(), -61_400, "100 pas de −614");
        for _ in 130..300 {
            l.step(true);
        }
        assert_eq!(l.offset.raw(), -61_400 + 50 * 1229, "50 pas de +1 229");
        l.step(true);
        assert_eq!((l.counter, l.offset.raw()), (-1, 0), "au repos");
    }

    /// Un sol plat à y = 0 (un objet `msh_obj9`, os 1 du décor), et un décor dont la
    /// visibilité allume l'os 1 à l'image 0 et l'éteint à l'image 1.
    fn floor_with_visibility() -> (CollisionWorld, ArenaMotion) {
        use crate::collision::{CollisionObject, Triangle};
        let big = 50 << 12;
        let corner = |x: i32, z: i32| Vec3::from_raw([x, 0, z]);
        let normal = Vec3::from_raw([0, 0x1000, 0]);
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
                name: "msh_obj9".to_owned(),
                triangles,
                min: Vec3::from_raw([-big, 0, -big]),
                max: Vec3::from_raw([big, 0, big]),
                offset: Vec3::ZERO,
                previous: Vec3::ZERO,
                rotation: None,
                belt: None,
                shown: 1,
                hp: 210,
            }],
        };
        // 2 images × 2 os : cases 0 (os 0, image 0), 1 (os 1, image 0), 2, 3 (image 1).
        let visibility = Visibility {
            frame_count: 2,
            bone_count: 2,
            words: vec![0b0011],
        };
        let bones = ["nul_base".to_owned(), "msh_obj9".to_owned()];
        let decor = DecorMotion {
            clip: Clip {
                frame_count: 2,
                ..Clip::default()
            },
            ..DecorMotion::default()
        }
        .with_visibility(visibility, &bones, &world);
        let motion = ArenaMotion::new(&world).with_decor(decor);
        (world, motion)
    }

    #[test]
    fn a_hidden_object_is_skipped_by_the_collisions() {
        let (mut world, mut motion) = floor_with_visibility();
        let (above, below) = (
            Vec3::from_raw([0, 10 << 12, 0]),
            Vec3::from_raw([0, -(10 << 12), 0]),
        );
        let radius = Fx32::from_int(2);

        // Image 0 : allumé (le mot garde sa case, bit 1) ; le trait et la bulle le touchent.
        motion.apply(&mut world);
        assert_eq!(world.objects[0].shown, 0b0010);
        assert!(world.cast_ray(above, below).is_some());
        assert!(world.sweep_sphere(above, below, radius).is_some());
        assert!(motion.decor.as_ref().unwrap().is_visible(1));

        // Image 1 : éteint (case 3 vide) ; le trait et la bulle passent à travers.
        motion.advance(true);
        motion.apply(&mut world);
        assert_eq!(world.objects[0].shown, 0);
        assert!(world.cast_ray(above, below).is_none());
        assert!(world.sweep_sphere(above, below, radius).is_none());
        assert!(!motion.decor.as_ref().unwrap().is_visible(1));
    }

    #[test]
    fn the_lift_waits_for_the_fight() {
        let mut l = lift();
        l.step(false);
        assert_eq!((l.counter, l.offset.raw()), (0, 0));
    }
}
