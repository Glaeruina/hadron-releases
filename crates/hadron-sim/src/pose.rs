//! La pose d'un Robo : le résultat d'animation de chaque os (EXP-019, relevé 10).
//! Référence : `docs/experiments/EXP-019-tir.md`, « Poste 1 ».
//!
//! Image : un dessin animé pour marionnette. Pour chaque os, l'animation donne, image par
//! image, un déplacement, une rotation et une échelle. Le jeu avance l'image d'une quantité
//! qui peut être à virgule (« image 26,56 ») : il trace alors le geste **entre** l'image 26 et
//! l'image 27, puis redresse la rotation pour que ses axes restent de longueur 1.
//!
//! Dans le jeu, c'est la NitroSystem qui fait ce calcul, os par os, pendant la mise à jour du
//! Robo (`0x020F4CC0`), et range le résultat dans un tampon de 22 mots (`[rs + 0xB4]`). On
//! garde ses nombres un pour un : rotation en 9 `fx32` **dans l'ordre de la DS** (ligne par
//! ligne, convention « position × matrice »), sans transposer.
//!
//! Ce module ne connaît pas les fichiers : il reçoit des nombres ([`Clip`]). La lecture des
//! animations (`.nsbca`) vit dans `hadron-assets`.
//!
//! Pas encore écrit : l'enchaînement des os en matrices (la puce géométrique), le choix de
//! l'animation et l'avance de l'image.

use hadron_fx::geometry::{Command, Matrix44};
use hadron_fx::{Fx32, Vec3};

/// Une coordonnée (déplacement ou échelle) au fil des images, en `fx32`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Channel {
    /// La même valeur à chaque image.
    Constant(i32),
    /// Une valeur par image (pas de 1, celui de toutes les animations de Robo).
    Curve(Vec<i32>),
}

impl Channel {
    /// La valeur de l'image `frame` (la dernière au-delà de la fin).
    fn at(&self, frame: usize) -> i32 {
        match self {
            Channel::Constant(v) => *v,
            Channel::Curve(values) => values.get(frame).or(values.last()).copied().unwrap_or(0),
        }
    }
}

/// Une rotation lue dans l'animation : 9 `fx32` dans l'ordre de la DS.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RotationSample {
    pub matrix: [i32; 9],
    /// Vient d'une forme compressée (à pivot), qui a ses trois lignes ; sinon, d'une matrice
    /// de la table complète, dont la ligne 2 a été recalculée. L'interpolation en dépend.
    pub compressed: bool,
}

/// La rotation d'un os au fil des images.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Rotation {
    /// Constante (ou prise au modèle) : jamais interpolée.
    Constant([i32; 9]),
    /// Une rotation par image.
    Curve(Vec<RotationSample>),
}

/// La piste d'un os : `None` = absent (drapeau « échelle 1 », « pas de rotation » ou « pas
/// de déplacement »). Ce qui est « pris au modèle » est déjà résolu en valeurs constantes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct JointTrack {
    pub translation: Option<[Channel; 3]>,
    pub rotation: Option<Rotation>,
    pub scale: Option<[Channel; 3]>,
    /// Les inverses de l'échelle, rangés à côté d'elle dans les fichiers (animation ou os du
    /// modèle) : la compensation d'échelle Maya les lit tels quels (EXP-053). `None` : pas
    /// d'échelle, ou inverses inconnus (alors 1,0).
    pub inverse_scale: Option<[Channel; 3]>,
}

/// Une animation prête à jouer : son nombre d'images et une piste par os du modèle.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Clip {
    pub frame_count: u16,
    pub joints: Vec<JointTrack>,
    /// Le bassin est corrigé pour le corps (H-036) : bit 4 des drapeaux de la piste de l'os 1
    /// (`jnt_kosi`), que le jeu recopie dans `[S + 0x50]` au démarrage de l'animation
    /// (`0x020FA2EC` → `0x0203314C`) `[CRA][CONFIRMÉ EXP-025]` (relevé 5 : allumé pour les
    /// animations communes et les transformations de `UG_05`, éteint pour celles de `SP_03`,
    /// qui animent ce déplacement). Selon la NitroSystem, ce bit dirait « déplacement pris au
    /// modèle » `[DS][HYPOTHÈSE, hors d'atteinte : lecture du SDK non vérifiable ici ; l'effet côté CRA est confirmé]`.
    pub rescale_pelvis: bool,
    /// Interpoler entre deux images : bit 0 des options de l'animation (`+0x08` de son
    /// en-tête) ; sinon, l'image entière inférieure `[CRA][CONFIRMÉ EXP-025]` (relevé 9).
    pub interpolate: bool,
    /// Les os d'accroche reçoivent leur échelle de repos au dessin : bit 10 des drapeaux de la
    /// piste de `jnt_kosi` (recopiés dans `[S + 0x50]`, « échelle prise au modèle »), que lit
    /// le rappel `DrawSecondPassCallback` (`0x020FA408`) `[CRA][code lu, EXP-053]` : vrai pour
    /// les animations du combat, faux pour les `DICE_*`, qui animent cette échelle.
    pub rest_scales: bool,
}

/// Le résultat d'animation d'un os (le tampon de la NitroSystem, `[rs + 0xB4]`).
///
/// Un champ absent selon [`JointResult::flags`] vaut 0 ici ; le jeu, lui, y laisse la valeur
/// de l'os précédent (tampon réutilisé). Les comparaisons ignorent donc ces champs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct JointResult {
    /// Bits du jeu : 1 = échelle 1 (pas d'échelle), 2 = pas de rotation, 4 = pas de
    /// déplacement. Les bits 3 à 6 (échelles « Ex », compensation) ne sont pas rangés ici :
    /// la compensation Maya est faite à l'envoi ([`Compensation`], EXP-053).
    pub flags: u32,
    pub scale: [i32; 3],
    /// Ordre de la DS (ligne par ligne).
    pub rotation: [i32; 9],
    pub translation: [i32; 3],
    /// L'inverse de l'échelle, lu dans le fichier (1,0 si l'échelle est absente) : ce que
    /// l'os laisse à ses enfants dans la compensation Maya. Pas dans le tampon du jeu (qui ne
    /// garde que celui du parent) : les comparaisons au tampon l'ignorent.
    pub inverse_scale: [i32; 3],
}

/// Drapeau « échelle 1 ».
pub const SCALE_ONE: u32 = 1;
/// Drapeau « pas de rotation ».
pub const ROTATION_ZERO: u32 = 2;
/// Drapeau « pas de déplacement ».
pub const TRANSLATION_ZERO: u32 = 4;

impl Clip {
    /// Le résultat d'animation de l'os `joint` à l'image `frame` (`fx32` : 4 096 = 1 image).
    ///
    /// Règles `[CRA][CONFIRMÉ EXP-019]` (1 960 résultats identiques, relevé 10) :
    /// - image négative : l'image 0 (EXP-025) ;
    /// - animation sans interpolation ([`Clip::interpolate`]) : l'image entière inférieure ;
    /// - image entière, ou **dernière image** : l'image telle quelle (pas de retour à 0) ;
    /// - sinon, entre l'image n et n + 1, avec la fraction f (12 bits) : déplacement et
    ///   échelle `a + ((b − a)·f >> 12)` ; rotation : voir [`rotation_between`].
    pub fn joint(&self, joint: usize, frame: i32) -> JointResult {
        let Some(track) = self.joints.get(joint) else {
            return JointResult {
                flags: SCALE_ONE | ROTATION_ZERO | TRANSLATION_ZERO,
                ..JointResult::default()
            };
        };
        // L'image se découpe en une partie entière (n) et une fraction (f, sur 4 096).
        // Une image négative compte comme l'image 0 `[CRA][CONFIRMÉ EXP-025]` (relevé 3 :
        // `TF_01`, dont la vulnérabilité dépasse la durée de base du pistolet, passe par des
        // horloges de `WPN_STIFF` négatives, −4 100 puis −2 050 ; le bout du canon du jeu ne
        // bouge pas pendant ce temps, et n'est reproduit qu'ainsi). Sans cela, `−2 050 & 0xFFF`
        // mélangerait les images 0 et 1.
        let frame = frame.max(0);
        let whole = (frame >> 12) as usize;
        // Sans interpolation (EXP-025, relevé 9), l'image entière inférieure.
        let fraction = if self.interpolate { frame & 0xFFF } else { 0 };
        // Sur une image entière ou la dernière, on ne mélange pas : `next` = None.
        let next =
            (fraction != 0 && whole + 1 < usize::from(self.frame_count)).then_some(whole + 1);

        let mut out = JointResult {
            inverse_scale: [4096; 3],
            ..JointResult::default()
        };
        // Déplacement et échelle : chaque coordonnée, mélangée si besoin.
        let mix = |channels: &[Channel; 3]| -> [i32; 3] {
            std::array::from_fn(|k| {
                let a = channels[k].at(whole);
                next.map_or(a, |n| lerp(a, channels[k].at(n), fraction))
            })
        };
        match &track.translation {
            Some(channels) => out.translation = mix(channels),
            None => out.flags |= TRANSLATION_ZERO,
        }
        match &track.scale {
            Some(channels) => out.scale = mix(channels),
            None => out.flags |= SCALE_ONE,
        }
        // Les inverses, mélangés comme l'échelle `[HYPOTHÈSE, hors d'atteinte : aucune animation de Robo n'interpole]` (les animations des Robos ne
        // sont pas interpolées : EXP-025).
        if let Some(channels) = &track.inverse_scale {
            out.inverse_scale = mix(channels);
        }
        match &track.rotation {
            Some(Rotation::Constant(m)) => out.rotation = *m,
            Some(Rotation::Curve(samples)) => {
                let at = |i: usize| {
                    samples
                        .get(i)
                        .or(samples.last())
                        .copied()
                        .unwrap_or_default()
                };
                let a = at(whole);
                out.rotation = next.map_or(a.matrix, |n| rotation_between(a, at(n), fraction));
            }
            None => out.flags |= ROTATION_ZERO,
        }
        out
    }
}

/// `a + ((b − a)·f >> 12)`, la différence multipliée sur 64 bits, puis tronquée.
///
/// La formule `(a·(1 − f) + b·f) >> 12` donne les mêmes 1 960 résultats du relevé 10 : les
/// deux ne sont pas départagées `[HYPOTHÈSE, hors d'atteinte : les deux formules donnent les mêmes résultats sur tous les relevés]` (celle-ci, la plus simple, est gardée).
fn lerp(a: i32, b: i32, f: i32) -> i32 {
    a + ((i64::from(b - a) * i64::from(f)) >> 12) as i32
}

/// Le mélange de deux rotations d'une courbe au pas de 2 ou 4, à une image entière
/// (`0x020A7CFC`) `[CRA][code lu ; CONFIRMÉ EXP-047]` : `weight` fois la première plus la
/// seconde, ligne par ligne, **sans division** (1 : image impaire au pas de 2, ou reste 2 au
/// pas de 4 ; 3 : reste 1 ou 3 au pas de 4, la plus proche en premier) ; lignes 0 et 1 ramenées
/// à la longueur 1 (`VEC_Normalize`) ; ligne 2 : de même si les deux rotations sont des formes
/// compressées, sinon le produit vectoriel **tronqué** des lignes 0 et 1.
///
/// Image : deux flèches posées bout à bout donnent la direction entre les deux ; on ne garde
/// que la direction, en la ramenant à la longueur 1.
pub fn rotation_blend(
    first: RotationSample,
    second: RotationSample,
    weight: i32,
) -> RotationSample {
    let row = |m: [i32; 9], r: usize| [m[3 * r], m[3 * r + 1], m[3 * r + 2]];
    let summed = |r: usize| {
        let (x, y) = (row(first.matrix, r), row(second.matrix, r));
        Vec3::from_raw(std::array::from_fn(|k| {
            x[k].wrapping_mul(weight).wrapping_add(y[k])
        }))
        .normalize()
        .raw()
    };
    let (r0, r1) = (summed(0), summed(1));
    let compressed = first.compressed && second.compressed;
    let r2 = if compressed {
        summed(2)
    } else {
        cross_trunc(r0, r1)
    };
    RotationSample {
        matrix: [
            r0[0], r0[1], r0[2], r1[0], r1[1], r1[2], r2[0], r2[1], r2[2],
        ],
        compressed,
    }
}

/// La rotation entre deux images d'une courbe `[CRA][CONFIRMÉ EXP-019]` :
/// - deux formes compressées : les **trois** lignes interpolées, puis chacune ramenée à la
///   longueur 1 (`VEC_Normalize`) ;
/// - sinon (au moins une matrice de la table) : lignes 0 et 1 interpolées et normalisées,
///   ligne 2 = leur produit vectoriel **tronqué** (cas mixte jamais distingué
///   `[HYPOTHÈSE, hors d'atteinte : cas mixte jamais relevé]`).
///
/// Une courbe s'interpole même quand les deux images désignent la même rotation.
fn rotation_between(a: RotationSample, b: RotationSample, f: i32) -> [i32; 9] {
    // La ligne `r` d'une matrice rangée ligne par ligne.
    let row = |m: [i32; 9], r: usize| [m[3 * r], m[3 * r + 1], m[3 * r + 2]];
    // Une ligne mélangée puis ramenée à la longueur 1.
    let mixed = |r: usize| {
        let (x, y) = (row(a.matrix, r), row(b.matrix, r));
        Vec3::from_raw(std::array::from_fn(|k| lerp(x[k], y[k], f)))
            .normalize()
            .raw()
    };
    let (r0, r1) = (mixed(0), mixed(1));
    let r2 = if a.compressed && b.compressed {
        mixed(2)
    } else {
        cross_trunc(r0, r1)
    };
    [
        r0[0], r0[1], r0[2], r1[0], r1[1], r1[2], r2[0], r2[1], r2[2],
    ]
}

/// Produit vectoriel `u × v`, chaque composante `(p·q − s·t) >> 12` sur 64 bits, **tronquée**
/// (vers −∞). Ce n'est pas `VEC_CrossProduct`, qui arrondit (`hadron_fx::Vec3::cross`).
pub fn cross_trunc(u: [i32; 3], v: [i32; 3]) -> [i32; 3] {
    let c = |p: i32, q: i32, s: i32, t: i32| {
        ((i64::from(p) * i64::from(q) - i64::from(s) * i64::from(t)) >> 12) as i32
    };
    [
        c(u[1], v[2], u[2], v[1]),
        c(u[2], v[0], u[0], v[2]),
        c(u[0], v[1], u[1], v[0]),
    ]
}

// --- Poste 3b : la recette envoyée à la puce géométrique (relevé 11) ---------------------

/// Une instruction d'os du programme d'assemblage du corps (`0x06`, `0x26`, `0x46`, `0x66`) :
/// reprendre une case, appliquer l'os, ranger dans une case.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BoneStep {
    pub joint: u8,
    pub restore: Option<u8>,
    pub store: Option<u8>,
    /// L'os parent, et les drapeaux de l'instruction : bit 0 = compenser l'échelle du parent,
    /// bit 1 = noter son échelle pour ses enfants (règle Maya, EXP-053).
    pub parent: u8,
    pub flags: u8,
}

/// Un os que le jeu range pour y accrocher une pièce (rappels `0x020FA320` et `0x020FA460`) :
/// au second passage, son échelle est remplacée par celle de repos du modèle, puis sa
/// matrice est rangée dans une case de la pile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Attachment {
    pub joint: u8,
    pub slot: u8,
    pub rest_scale: [i32; 3],
}

/// Un morceau du modèle dessiné par la recette (instruction « dessine » du programme), avec la
/// matrice courante juste après l'os `after_step` (numéro dans [`BodyRig::steps`]) : dans les
/// programmes des corps, chaque « dessine » suit un os, sans autre reprise de matrice entre
/// les deux (`hadron model`, `SP_07`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PieceDraw {
    pub after_step: usize,
    pub piece: u8,
    /// L'agrandissement des positions en cours (`agrandit` … `réduit` du programme : l'`up_scale`
    /// de l'en-tête, 4,0 pour `SP_03`), appliqué à la matrice des positions du morceau seul
    /// (`MTX_SCALE`) `[CRA][CONFIRMÉ EXP-073]` (le corps de l'adversaire du rêve, polygones
    /// relevés) ; `None` hors d'une telle paire.
    pub scale: Option<i32>,
}

/// Ce qu'il faut savoir du corps pour poser ses os.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BodyRig {
    /// Les instructions d'os du programme, dans l'ordre.
    pub steps: Vec<BoneStep>,
    /// Coudes (cases 30 et 29), genoux (28 et 27), dos (26) `[CRA]` (code lu, relevé 11).
    pub attachments: Vec<Attachment>,
    /// Hauteur de repos de `jnt_base` (`[S + 0x3A34]`, 7,4397 pour `SP_07`).
    pub pelvis_rest_height: i32,
    /// Le point des yeux (`S + 0x3A9C`) : la translation de repos **locale** de `jnt_kataR`,
    /// rangée par la recherche des os (`0x020FAC10` → `0x020339AC`) `[CRA][CONFIRMÉ EXP-025]`
    /// (relevé 6 : `SP_07` (−7 406 ; 7 839 ; 0), `SP_03` (−12 157 ; 14 336 ; 0)…).
    pub eye_offset: [i32; 3],
    /// Les morceaux dessinés, dans l'ordre du programme (Phase 9, EXP-038 : la matrice des
    /// directions de chaque morceau éclaire ses sommets).
    pub draws: Vec<PieceDraw>,
    /// Le modèle suit la règle d'échelle Maya (octet 0x15 de son en-tête = 1) : compensation
    /// de l'échelle du parent (EXP-053).
    pub maya: bool,
}

/// Case de la pile où le coude droit est rangé : le pistolet s'y pose.
pub const RIGHT_ELBOW_SLOT: u8 = 29;
/// Case de la pile où le coude gauche est rangé : la bombe s'y pose, et son point de départ
/// (`bombe + 0x3C`) est la position de cette case (`0x020FA7E4` : `MTX_RESTORE 30`, le modèle
/// de la bombe dessiné, puis la position courante lue) `[CRA]` (code lu ; EXP-028).
pub const LEFT_ELBOW_SLOT: u8 = 30;
/// Case où le jeu range le bout du canon (`MTX_RESTORE 0x19` avant `UpdateGun`).
pub const MUZZLE_SLOT: u8 = 25;

/// La base du dessin du Robo (second passage) : rotation `S + 0x104` (ordre de la DS),
/// position montée de la correction du bassin, échelle du corps (`[body + 0x244]`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Base {
    pub rotation: [i32; 9],
    pub translation: [i32; 3],
    pub scale: [i32; 3],
}

/// Hauteur des animations communes : elles sont faites pour un bassin à 5,1875 (`0x5300`).
const REFERENCE_PELVIS: i32 = 0x5300;

/// Le décalage du bassin (`S + 0x314`) à partir de la translation animée de `jnt_base` :
/// chaque coordonnée × l'échelle du corps (arrondie, `0x02033804`), puis la hauteur
/// remplacée par `FX_Div(y × hauteur de repos, 5,1875)` (multiplication arrondie)
/// `[CRA]` (code lu `0x020F4D5C`–`0x020F4DB8` ; formule de H-036).
///
/// Le jeu ne corrige la hauteur que si `[S + 0x50] & 4` `[INCONNU]` : toujours vrai dans nos
/// relevés.
pub fn pelvis_offset(animated: [i32; 3], body_scale: i32, rest_height: i32) -> [i32; 3] {
    let scaled = animated.map(|v| {
        Fx32::from_raw(v)
            .mul_round(Fx32::from_raw(body_scale))
            .raw()
    });
    let y = Fx32::from_raw(scaled[1])
        .mul_round(Fx32::from_raw(rest_height))
        .div(Fx32::from_raw(REFERENCE_PELVIS));
    [scaled[0], y.raw(), scaled[2]]
}

/// La hauteur du bassin que le calcul de pose (`0x020F4CC0`) range en `S + 0x318` : celle
/// du décalage du bassin ([`pelvis_offset`]) si l'animation demande la correction, sinon la
/// hauteur animée mise à l'échelle du corps. `frame` : l'image (fx32) de `clip`.
/// `[CRA][CONFIRMÉ EXP-032]` (relevé 7 : `SB_M` pendant la scène de la Fusion pure).
pub fn pelvis_height(rig: &BodyRig, clip: &Clip, frame: i32, body_scale: i32) -> i32 {
    let animated = clip.joint(0, frame).translation;
    if clip.rescale_pelvis {
        pelvis_offset(animated, body_scale, rig.pelvis_rest_height)[1]
    } else {
        Fx32::from_raw(animated[1])
            .mul_round(Fx32::from_raw(body_scale))
            .raw()
    }
}

/// La recette du second passage du calcul de pose (`0x020F4CC0`), telle que la NitroSystem
/// l'envoie à la puce `[CRA][CONFIRMÉ EXP-019]` (relevé 11) :
/// 1. `MTX_MODE` 2, `MTX_IDENTITY`, puis la base : `MTX_MULT_4x3` (rotation, translation),
///    `MTX_SCALE` ;
/// 2. pour chaque instruction d'os : `MTX_RESTORE` (si l'instruction reprend une case) ;
///    selon le résultat d'animation, `MTX_MULT_4x3` (rotation et déplacement),
///    `MTX_TRANS` (déplacement seul) ou `MTX_MULT_3x3` (rotation seule) ; `MTX_SCALE` si
///    l'échelle n'est pas 1 ; pour un os d'accroche, l'échelle de repos (toujours envoyée)
///    puis `MTX_STORE` dans sa case ; `MTX_STORE` si l'instruction range.
///
/// `joint(i)` : le résultat d'animation de l'os i ([`Clip::joint`]).
///
/// Pas encore écrit : la retouche de l'épaule droite qui vise (`jnt_kataR`, sous conditions,
/// jamais relevée) et l'inclinaison d'un os selon la vitesse (états 8 à 10). Le remplacement
/// de l'échelle n'a lieu que si `[S + 0x50] & 0x400` ([`Clip::rest_scales`] ; faux dans les
/// `DICE_*`, EXP-053) : toujours vrai dans nos
/// relevés.
pub fn body_commands(
    rig: &BodyRig,
    joint: impl Fn(usize) -> JointResult,
    base: &Base,
    rest_scales: bool,
) -> Vec<Command> {
    let mut out = base_commands(base).to_vec();
    let mut compensation = Compensation::new(rig.maya);
    for step in &rig.steps {
        push_step(&mut out, rig, step, &joint, &mut compensation, rest_scales);
    }
    out
}

/// La compensation d'échelle « Maya » (règle d'échelle 1 du modèle) `[CRA][code lu :
/// JntScaleMaya 0x020AA014, SendJointMaya 0x020AA164 ; EXP-053]`.
///
/// Image : un ballon (l'épaule) qu'on gonfle, et une main (le coude) qu'on veut garder à sa
/// taille. L'épaule note sur un carnet « je suis gonflée de tant » (en fait l'inverse : « pour
/// revenir, multiplie par tant ») ; la main lit le carnet de son parent et annule ce
/// gonflement juste après s'être placée, avant de tourner.
///
/// En vrai : un os dont l'instruction a le bit 1 range l'inverse de son échelle (lu dans le
/// fichier) sous son numéro, ou « échelle 1 » ; un os dont l'instruction a le bit 0 reçoit
/// l'inverse rangé par son parent, sauf s'il est « échelle 1 » ; il est alors envoyé
/// `MTX_TRANS`, `MTX_SCALE` (cet inverse), puis sa rotation seule (`MTX_MULT_3x3`), puis son
/// échelle. Le carnet du jeu est commun à tous les dessins (`0x020DF2D0`) ; chaque os y est
/// écrit avant que ses enfants ne le lisent, un carnet par modèle suffit.
#[derive(Clone, Debug)]
pub struct Compensation {
    maya: bool,
    /// Par numéro d'os : l'inverse de son échelle, `None` = « échelle 1 » (ou jamais écrit).
    inverses: Vec<Option<[i32; 3]>>,
}

impl Compensation {
    /// Un carnet vide ; `maya` : le modèle suit la règle Maya (sinon rien n'est compensé).
    pub fn new(maya: bool) -> Self {
        Self {
            maya,
            inverses: Vec::new(),
        }
    }

    /// La lecture de l'échelle d'un os (`JntScaleMaya`) : `bone`, `parent`, `flags` de son
    /// instruction ; `result` : son résultat (avant tout rappel qui changerait l'échelle).
    /// Rend l'inverse de l'échelle du parent à appliquer, s'il y en a un.
    pub fn read(
        &mut self,
        bone: u8,
        parent: u8,
        flags: u8,
        result: &JointResult,
    ) -> Option<[i32; 3]> {
        if !self.maya {
            return None;
        }
        if flags & 2 != 0 {
            let i = usize::from(bone);
            if self.inverses.len() <= i {
                self.inverses.resize(i + 1, None);
            }
            self.inverses[i] = (result.flags & SCALE_ONE == 0).then_some(result.inverse_scale);
        }
        if flags & 1 == 0 {
            return None;
        }
        self.inverses.get(usize::from(parent)).copied().flatten()
    }
}

/// Le début de la recette : mode 2 (position et directions), identité, la base du Robo
/// (rotation et position), son échelle (position seulement).
fn base_commands(base: &Base) -> [Command; 4] {
    let r = base.rotation;
    let t = base.translation;
    [
        Command::Mode(2),
        Command::Identity,
        Command::Mult43([
            r[0], r[1], r[2], r[3], r[4], r[5], r[6], r[7], r[8], t[0], t[1], t[2],
        ]),
        Command::Scale(base.scale),
    ]
}

/// Les commandes d'une instruction d'os de la recette (voir [`body_commands`]).
fn push_step(
    out: &mut Vec<Command>,
    rig: &BodyRig,
    step: &BoneStep,
    joint: &impl Fn(usize) -> JointResult,
    compensation: &mut Compensation,
    rest_scales: bool,
) {
    if let Some(slot) = step.restore {
        out.push(Command::Restore(slot.into()));
    }
    let mut result = joint(usize::from(step.joint));
    // La lecture de l'échelle (compensation Maya), avant le rappel du jeu : c'est l'inverse
    // de l'échelle **animée** que l'os laisse à ses enfants (EXP-053).
    let parent_inverse = compensation.read(step.joint, step.parent, step.flags, &result);
    let attachment = rig.attachments.iter().find(|a| a.joint == step.joint);
    // Le rappel du jeu (avant l'envoi) : l'échelle de repos, si l'animation le demande
    // ([`Clip::rest_scales`]).
    if let Some(a) = attachment.filter(|_| rest_scales) {
        result.flags &= !SCALE_ONE;
        result.scale = a.rest_scale;
    }
    push_joint_compensated(out, &result, parent_inverse);
    // Le rappel du jeu (après l'envoi) : ranger l'os d'accroche.
    if let Some(a) = attachment {
        out.push(Command::Store(a.slot.into()));
    }
    if let Some(slot) = step.store {
        out.push(Command::Store(slot.into()));
    }
}

/// Un morceau du corps tel que la puce le dessine : ses matrices de position et des
/// directions au moment du « dessine » (Phase 9, EXP-038).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DrawnPiece {
    pub piece: u8,
    pub position: Matrix44,
    pub vector: Matrix44,
}

/// Les matrices de chaque morceau du corps dessiné, mêmes entrées que [`pose_points`] : la
/// recette de [`body_commands`] jouée os par os sur la puce géométrique imitée, la matrice
/// courante notée après l'os de chaque « dessine » ([`BodyRig::draws`]). La matrice des
/// directions ne voit ni l'échelle du corps ni celle des os (`MTX_SCALE` ne touche que la
/// position, [`hadron_fx::geometry`]).
#[allow(clippy::too_many_arguments)]
pub fn draw_matrices(
    rig: &BodyRig,
    clip: &Clip,
    frame: i32,
    position: Vec3,
    rotation: [i32; 9],
    body_scale: i32,
    transforming: bool,
) -> Vec<DrawnPiece> {
    draw_engine(
        rig,
        clip,
        frame,
        position,
        rotation,
        body_scale,
        transforming,
    )
    .0
}

/// Comme [`draw_matrices`], avec la puce telle que la recette du corps la laisse : ses cases
/// rangées (coudes 30 et 29, genoux 28 et 27, dos 26) sont celles que reprend ensuite le
/// dessin des pièces (`0x020FA7E4`, Phase 9, EXP-038 : pistolet, bombe, pod, jambes,
/// réacteurs).
#[allow(clippy::too_many_arguments)]
pub fn draw_engine(
    rig: &BodyRig,
    clip: &Clip,
    frame: i32,
    position: Vec3,
    rotation: [i32; 9],
    body_scale: i32,
    transforming: bool,
) -> (Vec<DrawnPiece>, hadron_fx::geometry::GeometryEngine) {
    let joint = |i: usize| clip.joint(i, frame);
    let base = draw_base(
        rig,
        clip,
        frame,
        position,
        rotation,
        body_scale,
        transforming,
    );
    let mut ge = hadron_fx::geometry::GeometryEngine::default();
    for command in &base_commands(&base) {
        ge.execute(command);
    }
    let mut drawn = Vec::with_capacity(rig.draws.len());
    let mut compensation = Compensation::new(rig.maya);
    for (i, step) in rig.steps.iter().enumerate() {
        let mut commands = Vec::new();
        push_step(
            &mut commands,
            rig,
            step,
            &joint,
            &mut compensation,
            clip.rest_scales,
        );
        for command in &commands {
            ge.execute(command);
        }
        // Les morceaux dessinés juste après cet os, avec la matrice courante.
        for draw in rig.draws.iter().filter(|d| d.after_step == i) {
            let mut position = ge.position;
            if let Some(s) = draw.scale {
                position.scale([s; 3]);
            }
            drawn.push(DrawnPiece {
                piece: draw.piece,
                position,
                vector: ge.vector,
            });
        }
    }
    (drawn, ge)
}

/// Ce que la NitroSystem envoie à la puce pour un os, selon son résultat d'animation :
/// `MTX_MULT_4x3` (rotation et déplacement), `MTX_TRANS` (déplacement seul) ou
/// `MTX_MULT_3x3` (rotation seule), puis `MTX_SCALE` si l'échelle n'est pas 1
/// `[CRA][CONFIRMÉ EXP-019]` (relevé 11). Commun au corps, à la caméra de l'intro et, dans le
/// client, aux os des autres modèles (pièces, arène : Phase 9, EXP-038).
pub fn push_joint(out: &mut Vec<Command>, result: &JointResult) {
    push_joint_compensated(out, result, None);
}

/// Comme [`push_joint`], avec la compensation de l'échelle du parent (règle Maya,
/// `SendJointMaya` `0x020AA164`) : `parent_inverse` = l'inverse de l'échelle du parent
/// ([`Compensation::read`]) ; alors `MTX_TRANS` (si l'os se déplace), `MTX_SCALE` (cet inverse),
/// `MTX_MULT_3x3` (si l'os tourne), puis `MTX_SCALE` de l'os `[CRA][code lu, EXP-053]`.
pub fn push_joint_compensated(
    out: &mut Vec<Command>,
    result: &JointResult,
    parent_inverse: Option<[i32; 3]>,
) {
    let (rot, tr) = (result.rotation, result.translation);
    if let Some(inverse) = parent_inverse {
        if result.flags & TRANSLATION_ZERO == 0 {
            out.push(Command::Translate(tr));
        }
        out.push(Command::Scale(inverse));
        if result.flags & ROTATION_ZERO == 0 {
            out.push(Command::Mult33(rot));
        }
        if result.flags & SCALE_ONE == 0 {
            out.push(Command::Scale(result.scale));
        }
        return;
    }
    let has_rotation = result.flags & ROTATION_ZERO == 0;
    let has_translation = result.flags & TRANSLATION_ZERO == 0;
    match (has_rotation, has_translation) {
        (true, true) => out.push(Command::Mult43([
            rot[0], rot[1], rot[2], rot[3], rot[4], rot[5], rot[6], rot[7], rot[8], tr[0], tr[1],
            tr[2],
        ])),
        (false, true) => out.push(Command::Translate(tr)),
        (true, false) => out.push(Command::Mult33(rot)),
        (false, false) => {}
    }
    if result.flags & SCALE_ONE == 0 {
        out.push(Command::Scale(result.scale));
    }
}

/// La recette du pistolet posé sur le coude droit (`0x020FA7E4`, puis le modèle du
/// pistolet) : reprendre la case du coude, ranger en case 0 (l'os `msh_hijiR`, sans
/// transformation), déplacer jusqu'au bout du canon (l'os `nul_shot`), ranger en case 25
/// `[CRA][CONFIRMÉ EXP-019]` (relevé 11 ; qui range en case 25 : le rappel `0x020FA710` du
/// pistolet, docs/re/systems/draw-list.md, code lu).
pub fn gun_commands(muzzle: [i32; 3]) -> [Command; 4] {
    [
        Command::Restore(RIGHT_ELBOW_SLOT.into()),
        Command::Store(0),
        Command::Translate(muzzle),
        Command::Store(MUZZLE_SLOT.into()),
    ]
}

/// Les points que ce Robo tire de sa pose : ceux de [`aim_points`], et le point de départ de
/// sa bombe.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PosePoints {
    /// Le bout du canon (case 25, `pistolet + 0x30`).
    pub muzzle: Vec3,
    /// Le centre du corps (`S + 0x308`).
    pub center: Vec3,
    /// Le point de départ de la bombe (case 30, `bombe + 0x3C`), écrit par le rappel
    /// `0x020FA830` pendant l'animation du Robo, entre `UpdateRobo` et `UpdateBomb`
    /// `[CRA][CONFIRMÉ EXP-028]` (relevé `bomb_start_writers.lua` ; film `pickup_bombe` : 161
    /// pas identiques sans souffleur). Le modèle de la bombe dessiné entre-temps ne déplace
    /// rien : les 50 modèles `model_lo/bomb_parts` n'ont qu'un os, sans transformation.
    pub bomb_start: Vec3,
}

/// Comme [`aim_points`], avec le point de départ de la bombe ([`PosePoints`]).
#[allow(clippy::too_many_arguments)]
pub fn pose_points(
    rig: &BodyRig,
    clip: &Clip,
    frame: i32,
    position: Vec3,
    rotation: [i32; 9],
    body_scale: i32,
    muzzle: [i32; 3],
    transforming: bool,
) -> PosePoints {
    let (muzzle_point, center, ge) = pose_engine(
        rig,
        clip,
        frame,
        position,
        rotation,
        body_scale,
        muzzle,
        transforming,
    );
    let b = ge.position_stack[usize::from(LEFT_ELBOW_SLOT)].to_4x3();
    PosePoints {
        muzzle: muzzle_point,
        center,
        bomb_start: Vec3::from_raw([b[9], b[10], b[11]]),
    }
}

/// Les deux points de visée que le pistolet de ce Robo tire de sa pose : le **bout du
/// canon** (case 25, `pistolet + 0x30`) et le **centre du corps** (`S + 0x308` = position +
/// décalage du bassin, `VEC_Add` en `0x020F9C5C`).
///
/// `clip` et `frame` : l'animation et l'image posées ([`crate::animation::Animator`]) ;
/// `position` : la position du Robo ; `rotation` : `S + 0x104` ; `body_scale` :
/// `[body + 0x244]` ; `muzzle` : l'os `nul_shot` du pistolet ; `transforming` : le Robo est en
/// transformation (`S + 4` = 7) au moment du dessin.
///
/// La correction du bassin n'a lieu que si l'animation le demande ([`Clip::rescale_pelvis`]).
/// En transformation `[CRA][CONFIRMÉ EXP-025]` (relevés 3 et 5, `UG_05`, `SP_03`) : la base du
/// dessin n'est **pas** remontée (`0x020F4DC4` : la remontée n'est ajoutée que si `S + 4` ≠ 7,
/// ou si `[S + 0x2D0]` = 2, jamais vu `[INCONNU]`) ; le centre prend la **moitié** du décalage
/// (`0x020F9C38` : `VEC_MultAdd(0x800, décalage, position)`, tronqué).
#[allow(clippy::too_many_arguments)]
pub fn aim_points(
    rig: &BodyRig,
    clip: &Clip,
    frame: i32,
    position: Vec3,
    rotation: [i32; 9],
    body_scale: i32,
    muzzle: [i32; 3],
    transforming: bool,
) -> (Vec3, Vec3) {
    let (muzzle, center, _) = pose_engine(
        rig,
        clip,
        frame,
        position,
        rotation,
        body_scale,
        muzzle,
        transforming,
    );
    (muzzle, center)
}

/// Le décalage du bassin (`S + 0x314`) pour l'animation `clip` à l'image `frame`, et la hauteur
/// animée mise à l'échelle du corps : [`pelvis_offset`] ; sans le bit 4 (`[S + 0x50] & 4`,
/// `0x020F4D84`), ni correction ni remontée : la hauteur reste celle de l'animation, mise à
/// l'échelle. Le centre du corps (`S + 0x308`) = position + ce décalage (hors transformation).
pub fn body_offset(rig: &BodyRig, clip: &Clip, frame: i32, body_scale: i32) -> ([i32; 3], i32) {
    let animated = clip.joint(0, frame).translation;
    let mut offset = pelvis_offset(animated, body_scale, rig.pelvis_rest_height);
    let scaled_y = Fx32::from_raw(animated[1])
        .mul_round(Fx32::from_raw(body_scale))
        .raw();
    if !clip.rescale_pelvis {
        offset[1] = scaled_y;
    }
    (offset, scaled_y)
}

/// La base du dessin : la rotation du Robo, sa position montée de l'écart entre la hauteur
/// corrigée et la hauteur animée du bassin (mise à l'échelle du corps), `0x020F4DBC`–
/// `0x020F4DD4`, et l'échelle du corps.
fn draw_base(
    rig: &BodyRig,
    clip: &Clip,
    frame: i32,
    position: Vec3,
    rotation: [i32; 9],
    body_scale: i32,
    transforming: bool,
) -> Base {
    let (offset, scaled_y) = body_offset(rig, clip, frame, body_scale);
    let p = position.raw();
    let lift = if transforming || !clip.rescale_pelvis {
        0
    } else {
        offset[1] - scaled_y
    };
    Base {
        rotation,
        translation: [p[0], p[1] + lift, p[2]],
        scale: [body_scale; 3],
    }
}

/// La pose entière passée à la puce géométrique : le bout du canon, le centre du corps, et la
/// puce (ses cases rangées).
#[allow(clippy::too_many_arguments)]
fn pose_engine(
    rig: &BodyRig,
    clip: &Clip,
    frame: i32,
    position: Vec3,
    rotation: [i32; 9],
    body_scale: i32,
    muzzle: [i32; 3],
    transforming: bool,
) -> (Vec3, Vec3, hadron_fx::geometry::GeometryEngine) {
    let joint = |i: usize| clip.joint(i, frame);
    let (offset, _) = body_offset(rig, clip, frame, body_scale);
    let base = draw_base(
        rig,
        clip,
        frame,
        position,
        rotation,
        body_scale,
        transforming,
    );
    let mut ge = hadron_fx::geometry::GeometryEngine::default();
    for command in body_commands(rig, joint, &base, clip.rest_scales)
        .iter()
        .chain(gun_commands(muzzle).iter())
    {
        ge.execute(command);
    }
    let m = ge.position_stack[usize::from(MUZZLE_SLOT)].to_4x3();
    let offset = Vec3::from_raw(offset);
    let center = if transforming {
        Vec3::mul_add(Fx32::from_raw(0x800), offset, position)
    } else {
        position + offset
    };
    (Vec3::from_raw([m[9], m[10], m[11]]), center, ge)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ONE: i32 = 4096;
    const IDENTITY: [i32; 9] = [ONE, 0, 0, 0, ONE, 0, 0, 0, ONE];

    fn walk_clip() -> Clip {
        Clip {
            rescale_pelvis: true,
            interpolate: true,
            rest_scales: true,
            frame_count: 3,
            joints: vec![JointTrack {
                translation: Some([
                    Channel::Constant(0),
                    Channel::Curve(vec![0, 4096, 8192]),
                    Channel::Constant(-5),
                ]),
                rotation: Some(Rotation::Constant(IDENTITY)),
                scale: None,
                inverse_scale: None,
            }],
        }
    }

    /// Image 0,5 : à mi-chemin ; une constante ne bouge pas ; l'échelle absente est signalée.
    #[test]
    fn a_half_frame_is_halfway() {
        let r = walk_clip().joint(0, 2048);
        assert_eq!(r.translation, [0, 2048, -5]);
        assert_eq!(r.rotation, IDENTITY);
        assert_eq!(r.flags, SCALE_ONE);
    }

    /// Une image négative (horloge de `WPN_STIFF` de `TF_01`, EXP-025) : l'image 0, sans
    /// mélange avec l'image 1.
    #[test]
    fn a_negative_frame_is_frame_zero() {
        for frame in [-4100, -2050, -1] {
            assert_eq!(
                walk_clip().joint(0, frame).translation,
                [0, 0, -5],
                "{frame}"
            );
        }
    }

    /// Sur la dernière image (2,5 sur 3 images), pas de retour vers l'image 0.
    #[test]
    fn the_last_frame_is_not_blended() {
        assert_eq!(
            walk_clip().joint(0, 2 * 4096 + 2048).translation,
            [0, 8192, -5]
        );
    }

    /// Un os hors de l'animation : rien (les trois drapeaux).
    #[test]
    fn a_missing_joint_is_empty() {
        assert_eq!(walk_clip().joint(7, 0).flags, 7);
    }

    /// Le produit vectoriel tronque : −9,1 donne −10 (relevé 10, `jnt_momoL`, image 26,56).
    #[test]
    fn the_cross_product_truncates() {
        // (−320 × −316 − 34 × 4 071) >> 12 = −37 294 >> 12 = −9,1 → −10 (arrondi : −9).
        assert_eq!(cross_trunc([4083, -320, 34], [321, 4071, -316])[0], -10);
    }
}
