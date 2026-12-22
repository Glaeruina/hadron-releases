//! Le présentoir des pièces de Battle Data (et du Garage) : la file de tâches qui charge le Robo
//! d'exposition, une tâche par tour (EXP-067, Battle Data, partie d2e1).
//!
//! Image : un magasinier qui monte une figurine pièce par pièce. Il va chercher chaque modèle à
//! la réserve par cartons de `0x2800` octets, un carton par tour ; tant que le dernier carton
//! n'est pas arrivé et déballé, il attend. Puis il assemble le squelette, prend la pose,
//! braque la caméra, lance l'animation de la pièce, et quand tout est rangé en mémoire vidéo, la
//! figurine apparaît d'un coup.
//!
//! Ce que fait le jeu `[CRA][code lu ; CONFIRMÉ EXP-067]` (fiche `docs/re/systems/part-view.md`) :
//! - chaque tour : `FrameStart` fait un pas de la lecture par tranches (`ChunkedLoadStep` : une
//!   tranche lue ; le pas qui suit la dernière décompresse le tout et finit), puis
//!   `HubSceneUpdate` lance la première tâche de la file (`JobQueueRunHead`), ôtée si elle rend
//!   vrai ;
//! - une lecture de `n` octets prend `⌈n / 0x2800⌉ + 1` pas (`ChunkedLoadStart`) ; la tâche
//!   « modèle » rend vrai quand elle est finie (`ChunkedLoadIsDone`), les autres tout de suite ;
//! - l'attente de la VRAM marque les cinq pièces prêtes (`EndRoboPartsMarkReady(1, 0x1F)` : état
//!   4) ; le son 23 si une pièce autre que le corps devient prête alors qu'une animation de
//!   pièce est en cours.
//!
//! Ici, seulement la file, la lecture et les drapeaux du Robo ; la caméra, la pose et le dessin
//! suivent les événements qu'un tour rend.

use std::collections::VecDeque;

use crate::ending::ease;

const ONE: i32 = 0x1000;

/// `(v × k + 0x800) >> 12` sur 64 bits signés.
fn times(v: i32, k: i32) -> i32 {
    ((i64::from(v) * i64::from(k) + 0x800) >> 12) as i32
}

/// `VEC_Lerp` sur une composante : `a·(1 − w) + b·w`, chaque produit arrondi.
fn lerp(a: i32, b: i32, w: i32) -> i32 {
    times(a, ONE - w) + times(b, w)
}

/// `RotTweenLerpAngle` : deux angles de 16 bits mélangés avec le poids `w`, comme signés si
/// leur écart est d'au plus `0x8000`, sinon comme non signés.
pub(crate) fn lerp_angle(w: i32, a: u16, b: u16) -> u16 {
    let (sa, sb) = (i32::from(a as i16), i32::from(b as i16));
    let mixed = if (sa - sb).abs() < 0x8001 {
        sa * (ONE - w) + sb * w
    } else {
        i32::from(a) * (ONE - w) + i32::from(b) * w
    };
    // Sur 32 bits comme l'ARM : `<< 4` déborde quand l'angle visé est 0x8000 depuis l'autre
    // moitié du tour (la caméra qui passe derrière le Robo : le pod de l'établi).
    (mixed.wrapping_mul(0x10) >> 0x10) as u16
}

/// Un cadrage de la caméra des menus (`ViewCamFrameByKind`) : point visé, distance, angles
/// (inclinaison, lacet, roulis, et un 4ᵉ), champ (sinus, cosinus), près, loin.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Framing {
    pub target: [i32; 3],
    pub distance: i32,
    pub angles: [u16; 4],
    pub lens: [i32; 4],
}

/// Le champ des pièces (`0x424` / `0xF74`, près 1,0, loin 500,0) et celui des arènes (`0x5BC` /
/// `0xEF0`, près 0,5).
pub const PART_LENS: [i32; 4] = [0x424, 0xF74, 0x1000, 0x1F_4000];
pub const ARENA_LENS: [i32; 4] = [0x5BC, 0xEF0, 0x800, 0x1F_4000];

/// Le cadrage d'un corps de taille `size` (`perform/body +0x24`) : `ViewCamFrameByKind(…, 5)`
/// par `ViewCamFramingEye` `[CRA][code lu ; CONFIRMÉ EXP-067]` : le point visé sur une orbite de
/// lacet `0xD000` à taille × `0x590` de l'origine, à la moitié de la taille ; la distance du
/// cadrage de fin ; angles (0, `0x1000`).
pub fn body_framing(size: i32) -> Framing {
    let near = times(size, 0x590);
    let y = hadron_fx::Angle::from_raw(0xD000);
    let framing = crate::ending::Framing::of(hadron_fx::Fx32::from_raw(size));
    Framing {
        target: [
            times(near, y.sin().raw()),
            framing.aim_height.raw(),
            times(near, y.cos().raw()),
        ],
        distance: framing.distance.raw(),
        angles: [0, 0x1000, 0, 0],
        lens: PART_LENS,
    }
}

/// Le cadrage des jambes (`ViewCamFrameByKind(…, 11)`) pour un corps de taille `size` : le
/// point visé (0, taille × `0x2A8`, 0), distance 21,0, angles (`0x900`, `0x1600`).
pub fn legs_framing(size: i32) -> Framing {
    Framing {
        target: [0, times(size, 0x2A8), 0],
        distance: 0x15000,
        angles: [0x900, 0x1600, 0, 0],
        lens: PART_LENS,
    }
}

/// Le cadrage d'une arène (`ViewCamFrameByKind(…, 12)`) : l'origine, distance 29,0, angles
/// (`0x1000`, 0), le champ des arènes.
pub fn arena_framing() -> Framing {
    Framing {
        target: [0; 3],
        distance: 0x1D000,
        angles: [0x1000, 0, 0, 0],
        lens: ARENA_LENS,
    }
}

/// La distance et les angles du cadrage du gun, de la bombe et du pod (`ViewCamFrameByKind`, 8
/// à 10) ; le point visé est un os du corps (`EndRoboJointRestPos`) décalé de côté.
pub fn part_framing(part: Part, target: [i32; 3]) -> Framing {
    let (distance, angles) = match part {
        Part::Gun => (0x1A000, [0xC00, 0x1400, 0, 0]),
        Part::Bomb => (0x18000, [0xC00, 0xFA00, 0, 0]),
        _ => (0x1B000, [0x1C00, 0xF200, 0, 0]),
    };
    Framing {
        target,
        distance,
        angles,
        lens: PART_LENS,
    }
}

/// La transition de 15 images de la caméra (`ViewCamTweenStart(0x80000, …, 0xF)`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct CamTween {
    clock: i32,
    from: Framing,
    to: Framing,
}

/// La durée des transitions de la caméra du présentoir, en images.
pub const TWEEN_FRAMES: i32 = 15;

/// La caméra des menus (`ViewCam`) du présentoir.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MenuCamera {
    pub eye: [i32; 3],
    pub target: [i32; 3],
    pub up: [i32; 3],
    pub distance: i32,
    pub angles: [u16; 4],
    pub lens: [i32; 4],
    tween: Option<CamTween>,
}

impl Default for MenuCamera {
    /// `ViewCamInitDefault` : l'œil (0 ; 10,0 ; 37,0) à 30,0 du point visé, angles nuls ; le
    /// point visé s'en déduit (`ViewCamUpdateByMode(1)` : (0 ; 10,0 ; 7,0)).
    fn default() -> Self {
        Self {
            eye: [0, 10 * ONE, 37 * ONE],
            target: [0, 10 * ONE, 7 * ONE],
            up: [0, ONE, 0],
            distance: 30 * ONE,
            angles: [0; 4],
            lens: PART_LENS,
            tween: None,
        }
    }
}

impl MenuCamera {
    /// La caméra en transition (bit 8 de ses drapeaux).
    pub fn moving(&self) -> bool {
        self.tween.is_some()
    }

    /// Un cadrage qui glisse depuis la caméra courante (`ViewCamTweenStart`) ; le champ change
    /// tout de suite.
    pub fn glide_to(&mut self, to: Framing) {
        let from = Framing {
            target: self.target,
            distance: self.distance,
            angles: self.angles,
            lens: self.lens,
        };
        self.lens = to.lens;
        self.tween = Some(CamTween { clock: 0, from, to });
    }

    /// Un cadrage immédiat (`ViewCamFrameByKind(0, …)`) : l'œil sur son orbite.
    pub fn frame_now(&mut self, to: Framing) {
        self.target = to.target;
        self.distance = to.distance;
        self.angles = to.angles;
        self.lens = to.lens;
        self.tween = None;
        self.update_orbit();
    }

    /// Un tour (`ViewCamTweenUpdate` puis `ViewCamUpdateByMode(0)`) qui a duré `frames`
    /// images : l'horloge avance des images écoulées ; poids en sinus ; à la fin, les valeurs
    /// visées ; puis l'œil sur son orbite.
    pub fn step(&mut self, frames: i32) {
        if let Some(tw) = self.tween.as_mut() {
            tw.clock += frames;
            if tw.clock < TWEEN_FRAMES {
                let w = ease(tw.clock, TWEEN_FRAMES);
                let (a, b) = (tw.from, tw.to);
                self.target = std::array::from_fn(|k| lerp(a.target[k], b.target[k], w));
                self.distance = lerp(a.distance, b.distance, w);
                for k in 0..3 {
                    self.angles[k] = lerp_angle(w, a.angles[k], b.angles[k]);
                }
            } else {
                self.target = tw.to.target;
                self.distance = tw.to.distance;
                self.angles = tw.to.angles;
                self.tween = None;
            }
        }
        self.update_orbit();
    }

    /// `ViewCamUpdateOrbit` (roulis nul) : l'œil à `distance` du point visé, incliné de
    /// l'angle 0 et tourné du lacet 1, chaque produit arrondi ; le haut vertical.
    fn update_orbit(&mut self) {
        let (p, y) = (
            hadron_fx::Angle::from_raw(self.angles[0]),
            hadron_fx::Angle::from_raw(self.angles[1]),
        );
        let (sp, cp) = (p.sin().raw(), p.cos().raw());
        let (sy, cy) = (y.sin().raw(), y.cos().raw());
        let flat = times(cp, self.distance);
        let t = self.target;
        self.eye = [
            t[0] + times(flat, sy),
            times(sp, self.distance) + t[1],
            t[2] + times(flat, cy),
        ];
        self.up = [0, ONE, 0];
    }
}

/// La maquette des menus (`MenuModel`, `G + 0xF018`) `[CRA][code lu ; CONFIRMÉ EXP-067 G6 d3]` :
/// l'horloge de ses quatre animations (fx32, en boucle : chaque lecteur la prend modulo sa
/// longueur), active (drapeau 4 : `MenuModelSetMode(0 ou 2)`), qui tourne (drapeaux 8 et
/// `0x400` : la liste des dioramas), son lacet (`+0xE`), ses animations arrêtées par une
/// transition de caméra (`0x021017E4`), et les dessins d'avant sa remise en marche.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MenuModel {
    pub clock: i32,
    pub active: bool,
    pub spin: bool,
    pub yaw: u16,
    pub stopped: bool,
    pub wait: i32,
    /// La ligne de la liste des dioramas que la maquette montre (aucune : le diorama porté),
    /// et celle qui attend la tâche du modèle.
    pub line: Option<usize>,
    pub pending: Option<usize>,
    /// La ligne dont le fond est posé sur BG1 (`PartViewJobDioramaBg`).
    pub bg: Option<usize>,
    /// Le nombre de fonds posés par cette tâche : les listes de tiroirs y posent celui du diorama
    /// porté.
    pub backs: u32,
}

impl Default for MenuModel {
    fn default() -> Self {
        Self {
            clock: 0,
            active: true,
            spin: false,
            yaw: 0,
            stopped: false,
            wait: 0,
            line: None,
            pending: None,
            bg: None,
            backs: 0,
        }
    }
}

impl MenuModel {
    /// `MenuModelUpdateDraw`, un dessin, la maquette dans le mode `mode` de *DIORAMA* (1 :
    /// *OFF*, drapeau 4 éteint) : `MenuModelSpinStep` (lacet − `0x40`), puis, active, les
    /// animations avancent d'une image.
    pub fn draw_step(&mut self, mode: u8) {
        if self.spin {
            self.yaw = self.yaw.wrapping_sub(0x40);
        }
        if self.wait > 0 {
            self.wait -= 1;
            if self.wait == 0 {
                self.active = true;
            }
        } else if self.active && mode != 1 && !self.stopped {
            self.clock += ONE;
        }
    }
}

/// Les pièces du Robo, dans l'ordre de ses mots d'état (`+0` à `+0x10`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Body,
    Gun,
    Bomb,
    Pod,
    Legs,
}

impl Part {
    pub const ALL: [Part; 5] = [Part::Body, Part::Gun, Part::Bomb, Part::Pod, Part::Legs];

    /// La pièce montrée par l'écran (le genre : 5, 8 à 11).
    pub fn of_screen(screen: u32) -> Option<Part> {
        Some(match screen {
            5 => Part::Body,
            8 => Part::Gun,
            9 => Part::Bomb,
            10 => Part::Pod,
            11 => Part::Legs,
            _ => return None,
        })
    }

    /// La pose de l'écran de cette pièce (`EndPoseToMotionCase`) : 1 corps et jambes, 2 gun,
    /// 3 bombe, 4 pod.
    pub fn pose(self) -> i32 {
        match self {
            Part::Body | Part::Legs => 1,
            Part::Gun => 2,
            Part::Bomb => 3,
            Part::Pod => 4,
        }
    }
}

/// Une tâche de la file du présentoir (`PartViewJob*`, `GarageInfoSetActive`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Job {
    /// La lecture par tranches du modèle de la pièce (`PartViewJob*StartLoad`).
    StartLoad(Part),
    /// Le modèle préparé, la lecture finie (`PartViewJob*Model`).
    Model(Part),
    /// Le squelette articulé (`PartViewJobBodySkeleton`, bit 1).
    Skeleton,
    /// La pose de l'écran de la pièce (`PartViewJob*Pose` ; bit 2 sauf pour le corps).
    Pose(Part),
    /// Le cadrage de la caméra sur la pièce, transition de 15 images (`PartViewJob*CamFrame`,
    /// bit 4).
    CamFrame(Part),
    /// Le cadrage d'après la taille du corps (`PartViewCamTweenToFraming`, changement de corps).
    CamTween,
    /// Le panneau actif (`GarageInfoSetActive`).
    SetActive,
    /// L'animation de la pièce, une fois (`PartViewJob*AnimStart`).
    AnimStart(Part),
    /// L'attente des copies vers la VRAM, puis les pièces prêtes (`PartViewJobWaitVramMarkReady`).
    WaitVram,
    /// Une tâche vide (`JobQueueNoopJob`, trois avant un changement d'arène).
    Noop,
    /// Garage (mode 7, EXP-067 G2) : la salissure de la pièce (`PartViewJob*LoadDirt`, lue d'un
    /// coup), ses textures et ses palettes situées (`…LocateTex`, `…LocatePlt`), ses couleurs
    /// (`…Colors`), ses couleurs d'après l'équipement (`GarageJob…LoadoutColors`).
    Dirt(Part),
    Tex(Part),
    Plt(Part),
    Colors(Part),
    LoadoutColors(Part),
    /// Les animations arrêtées (`PartViewJobStopAnims`), la pose de repos (`PartViewJobPoseReturn`).
    StopAnims,
    /// `0x020FB0D0` : `EndRoboPoseReturn(0)` (*POSE*, les pièces de base).
    PoseKeep,
    PoseReturn,
    /// La caméra en orbite sur le Robo (`GarageJobCamOrbitRobo`).
    CamOrbit,
    /// La fin d'une préparation du Garage : une tâche rendue et le fondu n° `0x29`
    /// (`GarageJobReleaseFade29`).
    ReleaseFade29,
    /// Le plateau tournant : le modèle de l'arène (`TurntableJobLoadModel`), ses 4 animations
    /// relancées (`TurntableJobBindAnims`), le fond et l'angle remis à 0 (`TurntableJobLoadBg`),
    /// la rotation lancée (`TurntableJobStartTurning`), le plateau actif (`TurntableJobActivate`).
    TableModel,
    TableAnims,
    TableBg,
    TableTurn,
    TableActivate,
    /// Garage, le Robo rechargé en entier (`GarageRoboReloadJobs`, EXP-067 G4) : le fond de la
    /// maquette (`PartViewJobDioramaBg`), son modèle (`0x02102038`), ses animations
    /// (`0x0210201C`), son mode (`0x02101FC4`), lus d'un coup ; les couleurs d'après
    /// l'équipement (`0x020FB054`) ; la fin, selon le cas 0 à 3 (`0x020E3014`, `0x020E2FFC`,
    /// `0x020E2FB8`, `0x020E2F74`) : les pièces prêtes, la pose de repos, puis (cas 0, 2, 3) une
    /// tâche du Garage rendue et le fondu d'entrée.
    DioramaBg,
    DioramaModel,
    DioramaAnims,
    DioramaMode,
    /// La liste des dioramas : la maquette de la ligne mise à tourner (`0x02101FA4`) et la
    /// caméra cadrée sur elle (`0x02101FE4` : `ViewCamFrameByKind(0, 13, fiche)`, immédiat).
    DioSpin,
    DioFrame(Framing),
    RoboColors,
    ReloadEnd(u8),
}

impl Job {
    /// L'adresse du rappel de la tâche (`ov000`), comme le relevé la note.
    pub fn address(self) -> u32 {
        let by_part = |p: Part, a: [u32; 5]| a[p as usize];
        match self {
            Job::StartLoad(p) => by_part(
                p,
                [
                    0x020F_AF0C,
                    0x020F_A9F4,
                    0x020F_A688,
                    0x020F_A310,
                    0x020F_9FA4,
                ],
            ),
            Job::Model(p) => by_part(
                p,
                [
                    0x020F_AED4,
                    0x020F_A9BC,
                    0x020F_A650,
                    0x020F_A2D8,
                    0x020F_9F6C,
                ],
            ),
            Job::Skeleton => 0x020F_AD38,
            Job::Pose(p) => by_part(
                p,
                [
                    0x020F_AD08,
                    0x020F_A870,
                    0x020F_A4F8,
                    0x020F_A18C,
                    0x020F_9E20,
                ],
            ),
            Job::CamFrame(p) => by_part(
                p,
                [
                    0x020F_AC20,
                    0x020F_A780,
                    0x020F_A408,
                    0x020F_A09C,
                    0x020F_9D30,
                ],
            ),
            Job::CamTween => 0x020F_AB28,
            Job::SetActive => 0x0200_1CC4,
            Job::AnimStart(p) => {
                by_part(p, [0, 0x020F_A848, 0x020F_A4D0, 0x020F_A164, 0x020F_9DF8])
            }
            Job::WaitVram => 0x020F_AAEC,
            Job::Noop => 0x020E_43A4,
            Job::Dirt(p) => by_part(
                p,
                [
                    0x020F_AEAC,
                    0x020F_A994,
                    0x020F_A628,
                    0x020F_A2B0,
                    0x020F_9F44,
                ],
            ),
            Job::Tex(p) => by_part(
                p,
                [
                    0x020F_AE78,
                    0x020F_A960,
                    0x020F_A5F4,
                    0x020F_A27C,
                    0x020F_9F10,
                ],
            ),
            Job::Plt(p) => by_part(
                p,
                [
                    0x020F_AE44,
                    0x020F_A92C,
                    0x020F_A5C0,
                    0x020F_A248,
                    0x020F_9EDC,
                ],
            ),
            Job::Colors(p) => by_part(
                p,
                [
                    0x020F_ADEC,
                    0x020F_A8F4,
                    0x020F_A57C,
                    0x020F_A210,
                    0x020F_9EA4,
                ],
            ),
            Job::LoadoutColors(p) => by_part(
                p,
                [
                    0x020F_AD54,
                    0x020F_A8AC,
                    0x020F_A534,
                    0x020F_A1C8,
                    0x020F_9E5C,
                ],
            ),
            Job::StopAnims => 0x020F_B038,
            Job::PoseKeep => 0x020F_B0D0,
            Job::PoseReturn => 0x020F_B0F0,
            Job::CamOrbit => 0x020F_AFF8,
            Job::ReleaseFade29 => 0x020E_5BDC,
            Job::TableModel => 0x0210_75B8,
            Job::TableAnims => 0x0210_759C,
            Job::TableBg => 0x0210_75E8,
            Job::TableTurn => 0x0210_755C,
            Job::TableActivate => 0x0210_757C,
            Job::DioramaBg => 0x0210_20B4,
            Job::DioramaModel => 0x0210_2038,
            Job::DioramaAnims => 0x0210_201C,
            Job::DioramaMode => 0x0210_1FC4,
            Job::DioSpin => 0x0210_1FA4,
            Job::DioFrame(_) => 0x0210_1FE4,
            Job::RoboColors => 0x020F_B054,
            Job::ReloadEnd(case) => {
                [0x020E_3014, 0x020E_2FFC, 0x020E_2FB8, 0x020E_2F74][usize::from(case & 3)]
            }
        }
    }
}

/// L'image d'une animation qui boucle (la pose), de longueur `length` (20.12).
pub fn loop_frame(clock: i32, length: i32) -> i32 {
    if length > 0 { clock % length } else { 0 }
}

/// L'image d'une animation jouée une fois (une pièce), tenue sur sa dernière image
/// (`length` − 1/4096).
pub fn held_frame(clock: i32, length: i32) -> i32 {
    clock.min(length - 1).max(0)
}

/// Le plateau tournant des arènes (objet `+0x18` de la scène) `[CRA][code lu]`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Turntable {
    /// Les drapeaux : 4 actif (dessiné), 8 en rotation, `0x400` vers les angles décroissants,
    /// `0x800` vers les croissants.
    pub flags: u32,
    /// L'angle (`+6`), autour de Y.
    pub angle: i16,
    /// Les bornes du balancement : −(fiche `+0x168`), fiche `+0x16A` ; nulles : il tourne sans
    /// fin.
    pub bounds: (i16, i16),
    /// L'horloge de ses 4 animations (20.12), relancées ensemble.
    pub clock: i32,
}

impl Turntable {
    /// Les bornes d'une fiche `perform/stage` : les s16 `+0x168` et `+0x16A`.
    pub fn bounds_of(back: u16, forth: i16) -> (i16, i16) {
        ((back as i16).wrapping_neg(), forth)
    }

    /// `TurntableStepSwing` : en rotation, l'angle avance de ±`0x40` et change de sens aux
    /// bornes.
    fn step_swing(&mut self) {
        if self.flags & 8 == 0 {
            return;
        }
        let (low, high) = self.bounds;
        let bounded = low != 0 || high != 0;
        if self.flags & 0x400 != 0 {
            self.angle = self.angle.wrapping_sub(0x40);
            if bounded && self.angle < low {
                self.angle = low;
                self.flags = 0x80C;
            }
        } else if self.flags & 0x800 != 0 {
            self.angle = self.angle.wrapping_add(0x40);
            if bounded && high < self.angle {
                self.angle = high;
                self.flags = 0x40C;
            }
        }
    }

    /// Le défilement de BG1 du moteur A (`TurntableScrollBg`) : l'angle (16 bits) sur 128.
    pub fn bg_scroll(&self) -> i32 {
        i32::from(self.angle as u16 >> 7)
    }

    /// Le plateau tourne (bit 8 et un sens) : seul cas où son pas réécrit le défilement de BG1
    /// (`TurntableStepSwing` → `TurntableScrollBg`) `[CRA][code lu]`.
    pub fn turning(&self) -> bool {
        self.flags & 8 != 0 && self.flags & 0xC00 != 0
    }
}

/// La taille d'une tranche de la lecture (`ChunkedLoadStart`).
pub const CHUNK: u32 = 0x2800;

/// Les pas d'une lecture de `size` octets : une tranche par pas, puis le pas qui décompresse.
pub fn load_steps(size: u32) -> u32 {
    size.div_ceil(CHUNK) + 1
}

/// Ce qu'un tour du présentoir a fait.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tour {
    /// La tâche lancée ce tour, et si elle est finie (ôtée de la file).
    pub ran: Option<(Job, bool)>,
    /// Le son 23 (une pièce animée prête).
    pub sound: bool,
    /// Garage : la tâche de fin de préparation a tourné (une tâche rendue, le fondu `0x29`).
    pub release_fade: bool,
    /// Garage : la fin d'un rechargement complet a tourné, avec son cas.
    pub reload_end: Option<u8>,
}

/// La fiche montée sur la maquette des menus quand elle se met en marche
/// (`MenuModelSetMode(0)`) : celle dont la musique est jouée (`PlaySoundA` du nom écrit en
/// `+0x80` de la fiche `perform/diorama`) si le drapeau de son de la maquette est mis
/// (`MenuModelSetSoundFlag`, `+8`) `[CRA][code lu]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModelMusic {
    /// Le diorama porté par le Robo (`GarageMenuModelLoadLoadoutDiorama`).
    Worn,
    /// La ligne de la liste des dioramas (*Change Diorama*).
    Line(usize),
    /// Le socle des pièces `DIO_PARTS` (`MenuModelLoadPartsDiorama` : sans musique).
    Parts,
    /// L'établi de *Polish Robo* `DIO_BRUSH` (`SEQ_POLISH`).
    Brush,
}

/// Un pas de son du Garage, dans l'ordre du jeu : la musique d'une maquette mise en marche, la
/// pile des musiques (`SoundBgmStatePush`, `SoundBgmStatePop`), ou une autre demande (les sons
/// d'ambiance des maquettes).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SoundStep {
    Music(ModelMusic),
    Push,
    Pop,
    Request(crate::sound::SoundRequest),
    /// La maquette démontée (`MenuModelUnmountDiorama`, `MenuModelFree`) : ses sons d'ambiance
    /// arrêtés (`MenuModelStopSounds`). Traduit par le Garage, qui sait lesquels.
    Unmount,
}

/// Une voie des sons d'ambiance d'une maquette (fiche `perform/diorama`) `[CRA][code lu]` :
/// l'archive de séquences (`+0x90`), le rang de son nom (`+0x94` ou `+0xA4`) dans cette archive
/// et dans l'archive 3 (que vise l'arrêt, `SoundSeqStopByArcName(3, nom)`), ses images de
/// départ (`+0xB4`, 48) et d'arrêt (`+0x174`, 32), dans l'ordre (0 : fin de liste).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AmbientVoice {
    pub arc: u8,
    pub index: Option<u16>,
    pub stop_index: Option<u16>,
    pub starts: [i16; 48],
    pub stops: [i16; 32],
}

/// Les sons d'ambiance d'une maquette : ses deux voies, et la longueur de sa première animation
/// (`dio.nsbca`, 20.12), dont l'image les déclenche (`MenuModelSoundCuesStep`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ambient {
    pub voices: [AmbientVoice; 2],
    pub length: i32,
}

impl Ambient {
    /// `MenuModelSoundCuesStep` à l'image `frame` de la première animation, avec les compteurs
    /// `next` (prochain départ, prochain arrêt, par voie) : voie 0, `SoundCuePlayByName(1, …)` ;
    /// voie 1, `SoundCuePlayByName(10, …)` s'il ne joue pas déjà ; à une image d'arrêt,
    /// `SoundSeqStopByArcName(3, …)`.
    pub fn step(&self, frame: i32, next: &mut [[usize; 2]; 2], out: &mut Vec<SoundStep>) {
        use crate::sound::SoundRequest;
        for (v, voice) in self.voices.iter().enumerate() {
            let [start, stop] = &mut next[v];
            if let Some(&at) = voice.starts.get(*start)
                && at > 0
                && i32::from(at) <= frame
            {
                if let Some(index) = voice.index {
                    let (mode, arc) = (if v == 0 { 1 } else { 10 }, voice.arc);
                    out.push(SoundStep::Request(if v == 0 {
                        SoundRequest::Cue { mode, arc, index }
                    } else {
                        SoundRequest::CueIfIdle { mode, arc, index }
                    }));
                }
                *start += 1;
            }
            if let Some(&at) = voice.stops.get(*stop)
                && at > 0
                && i32::from(at) <= frame
            {
                if let Some(index) = voice.stop_index {
                    out.push(SoundStep::Request(SoundRequest::CueStop { arc: 3, index }));
                }
                *stop += 1;
            }
        }
    }
}

/// Le présentoir : la file, la lecture en cours, et l'état du Robo.
#[derive(Clone, Debug, Default)]
pub struct PartView {
    /// Une pièce animée devenue prête pendant l'ouverture d'une annonce
    /// ([`PartView::open_announce`]), rendue au premier tour.
    ready_at_open: bool,
    /// Le drapeau de son de la maquette (`+8`, `MenuModelSetSoundFlag`) : posé par le Garage
    /// des modes 0, 1 et 7 (`GarageSceneCreate`) ; jamais dans Battle Data.
    pub sound: bool,
    /// Les pas de son depuis le dernier tour du Garage (qui les prend) : les musiques de la
    /// maquette, et la pile que le Garage y ajoute dans l'ordre.
    pub music: Vec<SoundStep>,
    pub queue: VecDeque<Job>,
    /// Les pas restants de la lecture en cours (`None` : aucune).
    loading: Option<u32>,
    /// La taille compressée du modèle de chaque pièce du Robo d'exposition.
    sizes: [u32; 5],
    /// Le modèle de chaque pièce est chargé (ses drapeaux valent 3).
    loaded: [bool; 5],
    /// Les mots d'état des pièces (4 : prête et dessinée).
    pub states: [i32; 5],
    /// Les bits du Robo (`+0x2BBC`) : 1 squelette, 2 pose, 4 cadrage.
    pub bits: u32,
    /// La pose en cours (`+0x2B94`).
    pub pose: i32,
    /// Les animations en cours (`+0x2B74` à `+0x2B84`).
    pub anim_on: [bool; 5],
    /// Le lecteur d'une pièce vide (« ??? ») : il joue l'animation du modèle vide
    /// (`PO_DUMMY.nsbcalz`…) sans lever le drapeau `anim_on` (ni le son 23) `[CRA][relevé ;
    /// CONFIRMÉ EXP-067 G2 d5d]`.
    pub dummy_playing: [bool; 5],
    /// Le Robo dans sa pose de menu (`EndRoboPoseReturn` : ses os chargés des matrices de la
    /// pose du menu), depuis la tâche `PoseReturn` jusqu'à une autre pose ou au rechargement
    /// du corps `[CRA][code lu ; CONFIRMÉ EXP-067 G2 d6]`.
    pub menu_pose: bool,
    /// Le panneau actif (`GarageInfo +0x14`).
    pub active: bool,
    /// Les horloges des animations (20.12, images avancées) : la pose du corps, puis
    /// l'animation de chaque pièce ; avancées d'une image à chaque dessin de leur pièce prête
    /// (`AnimAdvanceClamp` dans `EndDraw*`) ; la boucle de la pose et la fin d'une animation
    /// (tenue sur sa dernière image) se règlent avec leur longueur ([`loop_frame`],
    /// [`held_frame`]).
    pub clocks: [i32; 5],
    /// Le socle des pièces monté (`MenuModelLoadPartsDiorama` ; démonté aux arènes).
    pub floor: bool,
    /// La maquette des menus du Garage (`G + 0xF018`) : ses animations et sa rotation ; la
    /// caméra de la vitrine qui la cadre dans la liste des dioramas (distincte de celle du
    /// Garage, que la liste ne touche pas).
    pub model: MenuModel,
    pub list_camera: MenuCamera,
    /// Le défilement horizontal de BG1 du bas (le fond de la maquette, `SetBg1ScrollA`).
    pub bg1_scroll: u16,
    /// Le plateau tournant des arènes.
    pub table: Turntable,
    /// La caméra des menus, et le cadrage de la pièce montrée (calculé par l'appelant).
    pub camera: MenuCamera,
    framing: Framing,
    /// Le point visé de chaque image de la pose du corps, si le cadrage vise un os (gun, bombe,
    /// pod du Garage) : la tâche de cadrage prend celui de l'image où en est le corps.
    pub aim_frames: Vec<[i32; 3]>,
    /// Le Robo habillé (`init_mode` ≠ 0 : le Garage) : essayer une pièce charge aussi sa
    /// salissure, ses textures, ses palettes et ses couleurs.
    pub dressed: bool,
    /// La taille compressée de l'archive de salissure de chaque pièce (`…_HD.lz`, lue par
    /// tranches ; 0 : aucune).
    pub dirt_sizes: [u32; 5],
    /// Les pièces vides (`*_dummy` : `gun999`…, montrées pour une pièce « ??? ») : aucune
    /// animation ne s'y lance.
    pub dummy: [bool; 5],
    /// La file des grosses copies vers la VRAM (`QueueVramCopyLarge`) : les octets qui restent
    /// (vidée de `0x5000` à chaque fin de tour, `VramCopyLargeQueueFlush`), et ce qu'y met la
    /// tâche des couleurs du rechargement en cours `[CRA][code lu ; CONFIRMÉ EXP-067 G4 c]`.
    pub vram_pending: u32,
    reload_vram: u32,
}

impl PartView {
    /// `into`, avec le drapeau de son et les musiques en attente de cette vitrine-ci (une
    /// vitrine refaite garde la même maquette).
    pub fn carried_to(&mut self, into: PartView) -> PartView {
        PartView {
            sound: self.sound,
            music: std::mem::take(&mut self.music),
            ..into
        }
    }

    /// `MenuModelSetMode(0)`, pour le son : la musique de la fiche `sheet` demandée si le
    /// drapeau de son est mis.
    pub fn model_on(&mut self, sheet: ModelMusic) {
        if self.sound {
            self.music.push(SoundStep::Music(sheet));
        }
    }

    /// L'ouverture de l'écran de la pièce `shown` (`HubSceneOpenScreen`, mode 3), le Robo
    /// d'exposition fait des pièces de tailles `sizes` : la file vidée, les pièces libérées,
    /// les drapeaux remis à zéro, puis les tâches.
    pub fn open(&mut self, shown: Part, sizes: [u32; 5], framing: Framing) {
        self.framing = framing;
        // Le socle remonté ; le plateau éteint (`UiFlagsSet4OrClear(0)`).
        self.floor = true;
        self.table.flags = 0;
        self.queue.clear();
        self.loading = None;
        self.sizes = sizes;
        self.loaded = [false; 5];
        self.states = [0; 5];
        self.bits = 0;
        self.pose = 0;
        self.anim_on = [false; 5];
        self.dummy_playing = [false; 5];
        // `HubSceneOpenScreen` : les modes 0, 3 et 8 ouvrent le panneau actif (le cadrage
        // glisse alors depuis la caméra courante) `[CRA][code lu]`.
        self.active = true;
        for p in Part::ALL {
            self.add(Job::StartLoad(p));
            self.add(Job::Model(p));
        }
        self.add(Job::Skeleton);
        self.add(Job::Pose(shown));
        self.add(Job::CamFrame(shown));
        self.add(Job::SetActive);
        if shown != Part::Body {
            self.add(Job::AnimStart(shown));
        }
        self.add(Job::WaitVram);
    }

    /// La fermeture de l'écran (`HubSceneCloseScreen(1, …)`, modes 0 et 3) : la file vidée, les
    /// pièces « pas prêtes » et libérées (squelette et pose avec elles), le plateau éteint, le
    /// socle démonté ; la caméra reste où elle est, et la prochaine ouverture glisse depuis elle
    /// `[CRA][code lu ; CONFIRMÉ EXP-073 : boutique de pièces, deuxième rayon ouvert]`.
    pub fn close(&mut self) {
        self.queue.clear();
        self.loading = None;
        self.loaded = [false; 5];
        self.states = [0; 5];
        self.bits &= 4;
        self.pose = 0;
        self.anim_on = [false; 5];
        self.dummy_playing = [false; 5];
        self.table.flags = 0;
        self.floor = false;
    }

    /// L'annonce d'une pièce obtenue (`HubSceneOpenScreen`, mode 4, EXP-073) : sans socle ni
    /// file, tout dans le tour de l'ouverture : les modèles lus, le squelette, la pose de la
    /// pièce (et son animation, sauf pour le corps), le cadrage (le panneau inactif : depuis la caméra par
    /// défaut, transition de 15 images), le panneau actif, les pièces prêtes `[CRA][code lu]`.
    pub fn open_announce(shown: Part, framing: Framing) -> Self {
        let mut view = Self {
            framing,
            loaded: [true; 5],
            ..Self::default()
        };
        let mut jobs = vec![Job::Skeleton, Job::Pose(shown)];
        if shown != Part::Body {
            jobs.push(Job::AnimStart(shown));
        }
        jobs.extend([Job::CamFrame(shown), Job::SetActive, Job::WaitVram]);
        view.queue.extend(jobs);
        while !view.queue.is_empty() {
            view.ready_at_open |= view.run_job().sound;
        }
        view
    }

    /// L'annonce d'une arène obtenue (`HubSceneOpenScreenFresh`, écran 12, mode 4, AJ6) : la
    /// fiche et le fond chargés dans le tour de l'ouverture, le cadrage des arènes posé d'un coup
    /// (le panneau inactif), puis cinq tâches aux tours suivants `[CRA][code lu]`.
    pub fn open_announce_arena(bounds: (i16, i16)) -> Self {
        let mut view = Self::default();
        view.table.bounds = bounds;
        view.camera.frame_now(arena_framing());
        view.add_all([
            Job::TableModel,
            Job::TableAnims,
            Job::SetActive,
            Job::TableTurn,
            Job::TableActivate,
        ]);
        view
    }

    /// L'annonce d'un diorama obtenu (`HubSceneOpenScreenFresh`, écran 13, mode 4, AJ6) sur la
    /// ligne `line` : la fiche lue, le cadrage `framing` posé d'un coup
    /// (`ViewCamFrameByKind(0, 13, …)`), le fond posé dans le tour de l'ouverture
    /// (`PartViewJobDioramaBg`), puis quatre tâches aux tours suivants `[CRA][code lu]`.
    pub fn open_announce_diorama(line: usize, framing: Framing) -> Self {
        let mut view = Self::default();
        view.list_camera.frame_now(framing);
        // `MenuModelSetMode(1)` : la maquette éteinte jusqu'à sa tâche `DioramaMode`.
        view.model.active = false;
        view.model.pending = Some(line);
        view.model.yaw = 0;
        view.model.bg = Some(line);
        view.bg1_scroll = crate::garage::diorama::bg1_scroll(view.list_camera.angles[1]);
        view.add_all([
            Job::DioramaModel,
            Job::DioramaAnims,
            Job::DioSpin,
            Job::DioramaMode,
        ]);
        view
    }

    /// L'ouverture de l'écran des arènes (`HubSceneOpenScreen`, écran 12) sur l'arène aux bornes
    /// `bounds` : les pièces libérées, le socle démonté, le plateau éteint ; la caméra glisse
    /// tout de suite vers le cadrage des arènes ; puis les tâches du plateau.
    pub fn open_arena(&mut self, bounds: (i16, i16)) {
        self.queue.clear();
        self.loading = None;
        self.loaded = [false; 5];
        self.states = [0; 5];
        // Les pièces libérées (`EndRoboReleaseParts`) emportent squelette et pose ; le bit du
        // cadrage reste.
        self.bits &= 4;
        self.pose = 0;
        self.anim_on = [false; 5];
        self.dummy_playing = [false; 5];
        self.floor = false;
        self.table.flags = 0;
        self.table.bounds = bounds;
        self.camera.glide_to(arena_framing());
        self.add_all([
            Job::TableModel,
            Job::TableAnims,
            Job::TableBg,
            Job::SetActive,
            Job::TableTurn,
            Job::TableActivate,
        ]);
    }

    /// Une autre arène (`HubSceneSwapShownPart`, écran 12) : le plateau démonté et éteint,
    /// trois tâches vides, puis ses tâches (sans le panneau).
    pub fn swap_arena(&mut self, bounds: (i16, i16)) {
        self.table.flags = 0;
        self.table.bounds = bounds;
        self.add_all([
            Job::Noop,
            Job::Noop,
            Job::Noop,
            Job::TableModel,
            Job::TableAnims,
            Job::TableBg,
            Job::TableTurn,
            Job::TableActivate,
        ]);
    }

    /// `HubSceneSwapShownPartReset` sur une arène (le choix de l'arène de la borne) : la file
    /// de tâches vidée d'abord, puis [`PartView::swap_arena`] `[CRA][code lu]`.
    pub fn swap_arena_reset(&mut self, bounds: (i16, i16)) {
        self.queue.clear();
        self.loading = None;
        self.swap_arena(bounds);
    }

    /// Une autre pièce du même écran (`HubSceneSwapShownPart(0, …)`, mode 3), de taille
    /// `size` : la file gardée ; la pièce libérée et rechargée.
    pub fn swap(&mut self, shown: Part, size: u32, framing: Framing) {
        self.framing = framing;
        let k = shown as usize;
        self.sizes[k] = size;
        self.loaded[k] = false;
        if self.dressed {
            // Mode 7 : les couleurs d'après l'équipement de la pièce ôtées de la file.
            self.queue.retain(|j| *j != Job::LoadoutColors(shown));
        }
        if shown == Part::Body {
            // `EndBodyRelease`, toutes les pièces « pas prêtes » (`EndRoboPartsMarkReady(0,
            // 0x1F)`), puis le cadrage s'il manque, le corps, le squelette, le cadrage d'après
            // la taille du corps, la pose.
            // Le squelette et la pose partent avec le corps (bit 1 effacé, pose 0, animation
            // du corps arrêtée) `[CRA][CONFIRMÉ EXP-067]`.
            self.states = [0; 5];
            self.bits &= !1;
            self.pose = 0;
            self.anim_on[0] = false;
            if self.bits & 4 == 0 {
                self.add(Job::CamFrame(Part::Body));
            }
            self.add(Job::StartLoad(Part::Body));
            self.add(Job::Model(Part::Body));
            self.dress(Part::Body);
            self.add(Job::Skeleton);
            self.add(Job::CamTween);
            self.add(Job::Pose(Part::Body));
        } else {
            self.states[k] = 0;
            self.anim_on[k] = false;
            self.dummy_playing[k] = false;
            self.add(Job::StartLoad(shown));
            self.add(Job::Model(shown));
            // `PartViewQueueMissingSteps`.
            if self.bits & 1 == 0 {
                self.add(Job::Skeleton);
            }
            if self.bits & 2 == 0 {
                self.add(Job::Pose(shown));
            }
            if self.bits & 4 == 0 {
                self.add(Job::CamFrame(shown));
            }
            self.dress(shown);
            self.add(Job::AnimStart(shown));
        }
        self.add(Job::WaitVram);
    }

    /// Robo habillé : la salissure, les textures, les palettes, les couleurs de la pièce.
    fn dress(&mut self, part: Part) {
        if self.dressed {
            self.add_all([
                Job::Dirt(part),
                Job::Tex(part),
                Job::Plt(part),
                Job::Colors(part),
            ]);
        }
    }

    /// Le Robo du Garage (mode 7), toutes ses pièces chargées, de tailles `sizes` (modèles) et
    /// `dirt_sizes` (archives de salissure), son squelette en place (bit 0) ; le socle du
    /// diorama toujours dessiné (`GarageDraw3D` : `MenuModelUpdateDraw` à chaque tour).
    pub fn garage(sizes: [u32; 5], dirt_sizes: [u32; 5]) -> Self {
        Self {
            sizes,
            dirt_sizes,
            bits: 1,
            floor: true,
            model: MenuModel::default(),
            list_camera: MenuCamera::default(),
            bg1_scroll: 0,
            loaded: [true; 5],
            states: [4; 5],
            dressed: true,
            menu_pose: true,
            ..Self::default()
        }
    }

    /// L'ouverture d'un écran de pièce dans le Garage (`HubSceneOpenScreen`, mode 7) : les
    /// pièces « pas prêtes », les bits de la pose et du cadrage effacés, le panneau inactif ;
    /// puis l'arrêt des animations, la pose, le cadrage, le panneau, l'animation de la pièce, la
    /// VRAM.
    pub fn open_garage(&mut self, shown: Part, framing: Framing) {
        // `MenuModelLoadPartsDiorama` : la maquette démontée, le socle des pièces monté et mis
        // en marche.
        self.music.push(SoundStep::Unmount);
        self.model_on(ModelMusic::Parts);
        self.framing = framing;
        self.states = [0; 5];
        self.bits &= !6;
        self.active = false;
        self.queue
            .retain(|j| *j != Job::PoseReturn && *j != Job::WaitVram);
        self.add_all([
            Job::StopAnims,
            Job::Pose(shown),
            Job::CamFrame(shown),
            Job::SetActive,
        ]);
        if shown != Part::Body {
            self.add(Job::AnimStart(shown));
        }
        self.add(Job::WaitVram);
    }

    /// Mode 3 (pages *Enemy*, EXP-070) : l'écran de la pièce `shown` ouvert sur le Robo montré
    /// (`GaragePartListOpenKind` : `EndRoboStopAllAnims`, puis `HubSceneOpenScreen` en mode 7,
    /// sans vider la file), ni maquette changée ni pièce rechargée ; les pièces « pas prêtes »
    /// (`EndRoboPartsMarkReady(0, 0x1F)`) : leurs animations n'avancent plus jusqu'à la tâche
    /// de la VRAM ; puis la file du mode 7, une tâche par tour : l'arrêt des animations (au tour
    /// même de l'ouverture), la pose de la pièce, le cadrage (la caméra courante glisse alors
    /// vers `framing`), le panneau, l'animation de la pièce (sauf le corps), la VRAM, qui rend
    /// les pièces prêtes. La pose, lancée au tour d'après l'arrêt, ne respire donc qu'à partir
    /// de la VRAM ; le panneau inactif (mode 7), le cadrage part de la caméra par défaut
    /// `[CRA][code lu ; CONFIRMÉ EXP-070 : relevé `npc_jobs.lua`, captures des fiches]`.
    pub fn open_view_only(&mut self, shown: Part, framing: Framing) {
        self.active = false;
        self.anim_on = [false; 5];
        self.dummy_playing = [false; 5];
        self.pose = 0;
        self.framing = framing;
        self.states = [0; 5];
        self.queue
            .retain(|j| *j != Job::PoseReturn && *j != Job::WaitVram);
        self.add_all([
            Job::StopAnims,
            Job::Pose(shown),
            Job::CamFrame(shown),
            Job::SetActive,
        ]);
        if shown != Part::Body {
            self.add(Job::AnimStart(shown));
        }
        self.add(Job::WaitVram);
    }

    /// L'écran de pièce refermé (`HubSceneCloseScreen`) : le panneau inactif.
    pub fn close_garage(&mut self) {
        self.active = false;
    }

    /// Le retour d'une liste (`GarageFadeEndReload…`, `GarageQueueBodyReload`) : la pièce portée
    /// (de taille `size`) rechargée, « pas prête » (toutes pour le corps), puis la fin de
    /// préparation.
    pub fn reload_garage(&mut self, part: Part, size: u32, dirt: u32) {
        let k = part as usize;
        self.dirt_sizes[k] = dirt;
        if part == Part::Body {
            // Le corps libéré emporte son squelette `[CRA][CONFIRMÉ EXP-067 G2 d5d]`.
            self.states = [0; 5];
            self.bits &= !1;
        } else {
            self.states[k] = 0;
        }
        self.sizes[k] = size;
        self.loaded[k] = false;
        // La pièce essayée libérée (`EndGunRelease` …) : son animation arrêtée, comme celle du
        // corps (`EndBodyAnimStop`).
        self.anim_on[k] = false;
        self.anim_on[0] = false;
        self.dummy_playing[k] = false;
        self.pose = 0;
        self.queue
            .retain(|j| *j != Job::WaitVram && *j != Job::CamFrame(part) && *j != Job::CamTween);
        self.add_all([
            Job::StartLoad(part),
            Job::Model(part),
            Job::Dirt(part),
            Job::Tex(part),
            Job::Plt(part),
            Job::Colors(part),
            Job::Skeleton,
            Job::PoseReturn,
            Job::WaitVram,
            Job::CamOrbit,
            Job::ReleaseFade29,
        ]);
    }

    /// Une pièce posée (`GarageFadeEndEquip…`) : retour au Robo du menu.
    pub fn equip_garage(&mut self, part: Part) {
        self.queue
            .retain(|j| *j != Job::WaitVram && *j != Job::CamFrame(part) && *j != Job::CamTween);
        self.add_all([
            Job::StopAnims,
            Job::PoseReturn,
            Job::CamOrbit,
            Job::WaitVram,
        ]);
    }

    /// *POSE*, X (`GarageDioEvent(0xF)`, `(0x10)`) : le gun, la bombe, le pod et les jambes
    /// libérés puis rechargés (tailles `sizes`, archives `dirt`) ; le Robo entier « pas prêt »
    /// (`EndRoboPartsMarkReady(0, 0x1F)`) jusqu'à la fin de la file.
    pub fn swap_parts_garage(&mut self, sizes: [u32; 4], dirt: [u32; 4]) {
        self.states = [0; 5];
        self.anim_on = [false; 5];
        self.dummy_playing = [false; 5];
        for k in 0..4 {
            self.sizes[k + 1] = sizes[k];
            self.dirt_sizes[k + 1] = dirt[k];
            self.loaded[k + 1] = false;
        }
        let parts = [Part::Gun, Part::Bomb, Part::Pod, Part::Legs];
        for p in parts {
            self.add_all([Job::StartLoad(p), Job::Model(p)]);
        }
        for p in parts {
            self.add_all([Job::Dirt(p), Job::Tex(p), Job::Plt(p)]);
        }
        for p in parts {
            self.add(Job::LoadoutColors(p));
        }
        self.add_all([Job::PoseKeep, Job::WaitVram]);
    }

    /// La liste des dioramas, une ligne montrée : la maquette démontée et éteinte, la file
    /// remise à zéro, puis neuf tâches (trois vides, le modèle, les animations, le fond, la
    /// rotation, le cadrage `framing`, la mise en marche) `[CRA][relevé EXP-067 G6 d3 : la
    /// file de la vitrine, 24 changements de ligne]`.
    pub fn preview_diorama(&mut self, line: usize, framing: Framing) {
        self.model.pending = Some(line);
        self.model.active = false;
        self.model.spin = false;
        self.model.wait = 0;
        self.queue.clear();
        self.add_all([
            Job::Noop,
            Job::Noop,
            Job::Noop,
            Job::DioramaModel,
            Job::DioramaAnims,
            Job::DioramaBg,
            Job::DioSpin,
            Job::DioFrame(framing),
            Job::DioramaMode,
        ]);
    }

    /// L'écran des dioramas ouvert dans la vitrine de la boutique de dioramas
    /// (`HubSceneOpenScreen`, écran 13, modes 0 et 1) sur la ligne `line` : la maquette éteinte,
    /// la file vidée, puis cinq tâches (le modèle, les animations, le fond, la rotation, la mise
    /// en marche) ; la caméra est cadrée par l'appelant `[CRA][code lu]`.
    pub fn open_diorama_shop(&mut self, line: usize) {
        self.model.pending = Some(line);
        self.model.active = false;
        self.model.spin = false;
        self.model.wait = 0;
        self.queue.clear();
        self.add_all([
            Job::DioramaModel,
            Job::DioramaAnims,
            Job::DioramaBg,
            Job::DioSpin,
            Job::DioramaMode,
        ]);
    }

    /// *Random Select* (`GarageRandomRoboBuild`) : les cinq pièces libérées puis rechargées,
    /// de tailles `sizes`.
    pub fn random_garage(&mut self, sizes: [u32; 5], dirt_sizes: [u32; 5]) {
        self.sizes = sizes;
        self.dirt_sizes = dirt_sizes;
        self.loaded = [false; 5];
        self.states = [0; 5];
        self.bits &= 4;
        self.queue.clear();
        for p in Part::ALL {
            self.add(Job::StartLoad(p));
            self.add(Job::Model(p));
        }
        self.add(Job::Skeleton);
        for p in Part::ALL {
            self.add_all([Job::Dirt(p), Job::Tex(p), Job::Plt(p)]);
        }
        for p in Part::ALL {
            self.add(Job::LoadoutColors(p));
        }
        self.add_all([Job::PoseReturn, Job::WaitVram]);
    }

    /// Le Robo rechargé en entier (`GarageRoboReloadJobs(cas)`, EXP-067 G4) : le diorama
    /// démonté, les pièces libérées « pas prêtes », la file remise à zéro (`JobQueueInit`) puis
    /// 33 tâches, la dernière selon le cas (0 : liste ouverte, 1 : ligne de l'aperçu, 2 : clavier
    /// ouvert, 3 : retour au menu).
    pub fn reload_robo(&mut self, sizes: [u32; 5], dirt_sizes: [u32; 5], vram: u32, case: u8) {
        self.reload_vram = vram;
        self.sizes = sizes;
        self.dirt_sizes = dirt_sizes;
        self.loaded = [false; 5];
        self.states = [0; 5];
        self.anim_on = [false; 5];
        self.dummy_playing = [false; 5];
        self.bits &= 4;
        // Le diorama démonté et caché (`MenuModelSetMode(1)`) jusqu'à la tâche `DioramaMode` :
        // pendant ce temps, la puce ne reçoit rien `[CRA][CONFIRMÉ EXP-067 G4 d6]`, et ses
        // animations n'avancent pas `[CRA][CONFIRMÉ EXP-074 : drawers]`.
        self.floor = false;
        self.model.active = false;
        self.queue.clear();
        self.add_all([Job::DioramaBg, Job::DioramaModel]);
        for p in Part::ALL {
            self.add_all([Job::StartLoad(p), Job::Model(p)]);
        }
        self.add_all([Job::Skeleton, Job::DioramaAnims, Job::DioramaMode]);
        for p in Part::ALL {
            self.add_all([Job::Dirt(p), Job::Tex(p), Job::Plt(p)]);
        }
        self.add_all([Job::RoboColors, Job::ReloadEnd(case)]);
    }

    /// `VramCopyLargeQueueFlush` (fin de tour) : `0x5000` octets de la file partent.
    pub fn frame_end(&mut self) {
        self.vram_pending = self.vram_pending.saturating_sub(0x5000);
    }

    /// `GarageJobQueueRunToIdle` : toute la file d'un coup, lectures comprises (sans son).
    pub fn flush(&mut self) {
        while !self.queue.is_empty() {
            self.loading = None;
            self.run_job();
            // Chaque passage vide aussi une tranche des grosses copies (`VramCopyLargeQueueFlush`).
            self.frame_end();
        }
    }

    /// `JobQueueAddJob` : une tâche déjà en file en est ôtée avant d'être ajoutée au bout (la
    /// tâche vide, `JobQueueNoopJob`, s'ajoute sans ôter ses doublons) `[CRA][code lu ;
    /// CONFIRMÉ EXP-067]`.
    fn add(&mut self, job: Job) {
        if job != Job::Noop {
            self.queue.retain(|j| *j != job);
        }
        self.queue.push_back(job);
    }

    /// [`Self::add`] pour chaque tâche, dans l'ordre.
    fn add_all(&mut self, jobs: impl IntoIterator<Item = Job>) {
        for job in jobs {
            self.add(job);
        }
    }

    /// Un tour qui a duré `frames` images : le pas de la lecture (`FrameStart`), la première
    /// tâche, puis la caméra (`HubSceneUpdate`).
    pub fn tour(&mut self, frames: i32) -> Tour {
        let mut tour = self.run_head();
        // Le son de la pièce prête à l'ouverture d'une annonce `[CRA][CONFIRMÉ EXP-073 : relevé
        // du son du jour 1, 14 annonces]`.
        tour.sound |= std::mem::take(&mut self.ready_at_open);
        self.camera.step(frames);
        // `TurntableDraw` : le balancement, puis, actif, ses animations avancent.
        self.table.step_swing();
        if self.table.flags & 4 != 0 {
            self.table.clock += ONE;
        }
        self.advance_anims();
        tour
    }

    /// `EndDrawRobot` : chaque pièce prête avance son animation d'une image, puis est dessinée.
    pub fn advance_anims(&mut self) {
        for k in 0..5 {
            if self.states[k] & 4 != 0 && (self.anim_on[k] || self.dummy_playing[k]) {
                self.clocks[k] += ONE;
            }
        }
    }

    /// Le pas de la lecture, puis la première tâche de la file.
    fn run_head(&mut self) -> Tour {
        self.frame_start();
        self.run_job()
    }

    /// `FrameStart` : un pas de la lecture par tranches (`ChunkedLoadStep`).
    pub fn frame_start(&mut self) {
        let done = match self.loading.as_mut() {
            Some(steps) => {
                *steps -= 1;
                *steps == 0
            }
            None => true,
        };
        if done {
            self.loading = None;
        }
    }

    /// `JobQueueRunHead` : la première tâche, ôtée si elle a fini.
    pub fn run_job(&mut self) -> Tour {
        let mut tour = Tour::default();
        let Some(&job) = self.queue.front() else {
            return tour;
        };
        let finished = match job {
            Job::StartLoad(p) => {
                self.loading = Some(load_steps(self.sizes[p as usize]));
                true
            }
            Job::Model(p) => {
                let ok = self.loading.is_none();
                self.loaded[p as usize] |= ok;
                if p == Part::Body {
                    self.menu_pose = false;
                }
                ok
            }
            Job::Skeleton => {
                self.bits |= 1;
                true
            }
            Job::Pose(p) => {
                if p != Part::Body {
                    self.bits |= 2;
                }
                self.pose = p.pose();
                self.anim_on[0] = true;
                self.menu_pose = false;
                self.clocks[0] = 0;
                true
            }
            Job::CamFrame(_) | Job::CamTween => {
                // `PartViewJob…CamFrame` : panneau inactif (`*links.active_flag` nul, ainsi posé
                // par `HubSceneOpenScreen` en mode 7), la caméra d'abord remise par défaut
                // (`ViewCamInitDefault`), puis la transition de 15 images `[CRA][code lu ;
                // CONFIRMÉ EXP-070 : captures des fiches]`.
                if matches!(job, Job::CamFrame(_)) && !self.active {
                    self.camera = MenuCamera::default();
                }
                let mut to = self.framing;
                if !self.aim_frames.is_empty() {
                    let frame = (self.clocks[0] / ONE) as usize % self.aim_frames.len();
                    to.target = self.aim_frames[frame];
                }
                self.camera.glide_to(to);
                self.bits |= 4;
                true
            }
            Job::SetActive => {
                self.active = true;
                true
            }
            Job::AnimStart(p) => {
                self.anim_on[p as usize] = !self.dummy[p as usize];
                self.dummy_playing[p as usize] = self.dummy[p as usize];
                self.clocks[p as usize] = 0;
                true
            }
            Job::Noop | Job::TableModel | Job::Colors(_) | Job::LoadoutColors(_) => true,
            Job::DioramaModel => {
                // `MenuModelLoadDiorama` après `MenuModelUnmountDiorama` (une autre ligne de la
                // liste, ou le Robo rechargé).
                self.music.push(SoundStep::Unmount);
                if let Some(line) = self.model.pending.take() {
                    self.model.line = Some(line);
                }
                true
            }
            Job::DioramaAnims => {
                // `MenuModelLoadDioramaAnims` : les quatre lecteurs relancés à l'image 0.
                self.model.clock = 0;
                true
            }
            Job::DioramaBg => {
                // `PartViewJobDioramaBg` : la rotation de la maquette remise à 0, BG1 calé sur
                // le lacet de la caméra de la vitrine.
                self.model.yaw = 0;
                self.model.bg = self.model.line;
                self.model.backs += 1;
                self.bg1_scroll = crate::garage::diorama::bg1_scroll(self.list_camera.angles[1]);
                true
            }
            Job::DioramaMode => {
                // `MenuModelSetMode(0)` : le diorama remonté se montre.
                self.floor = true;
                self.model.active = true;
                self.model_on(self.model.line.map_or(ModelMusic::Worn, ModelMusic::Line));
                true
            }
            Job::DioSpin => {
                self.model.spin = true;
                true
            }
            Job::DioFrame(f) => {
                self.list_camera.frame_now(f);
                true
            }
            Job::RoboColors => {
                // `EndRoboColorsFromLoadout` : les textures salies en file.
                self.vram_pending += self.reload_vram;
                true
            }
            Job::ReloadEnd(_) if self.vram_pending > 0 => false,
            Job::ReloadEnd(case) => {
                // `PartViewJobWaitVramMarkReady`, puis `PartViewJobPoseReturn`.
                for (k, state) in self.states.iter_mut().enumerate() {
                    if self.loaded[k] {
                        *state |= 4;
                    }
                }
                self.pose = 0;
                self.menu_pose = true;
                tour.reload_end = Some(case);
                true
            }
            Job::CamOrbit => {
                // `GarageJobCamOrbitRobo` : le contrôleur du Garage en orbite sur le Robo du
                // menu, la caméra fixe des menus, sans transition `[CRA][code lu ; CONFIRMÉ
                // EXP-067 G2 d5b]`.
                self.camera = MenuCamera::default();
                true
            }
            Job::Dirt(p) => {
                // `EndRobo…DirtArchiveLoad(…, 1)` : la lecture par tranches de l'archive.
                let size = self.dirt_sizes[p as usize];
                if size > 0 {
                    self.loading = Some(load_steps(size));
                }
                true
            }
            // Les textures et les palettes de la salissure attendent la fin de la lecture.
            Job::Tex(_) | Job::Plt(_) => self.loading.is_none(),
            Job::StopAnims => {
                // `EndRoboStopAllAnims` : `EndBodyAnimStop` remet aussi la pose (`+0x2B94`) à 0
                // `[CRA][code lu ; CONFIRMÉ EXP-067 G2 d5d]`.
                self.anim_on = [false; 5];
                self.dummy_playing = [false; 5];
                self.pose = 0;
                true
            }
            Job::PoseKeep => true,
            Job::PoseReturn => {
                self.pose = 0;
                self.menu_pose = true;
                true
            }
            Job::ReleaseFade29 => {
                tour.release_fade = true;
                true
            }
            Job::TableAnims => {
                self.table.clock = 0;
                true
            }
            Job::TableBg => {
                self.table.angle = 0;
                true
            }
            Job::TableTurn => {
                self.table.flags = (self.table.flags | 0x408) & !0x800;
                true
            }
            Job::TableActivate => {
                self.table.flags |= 4;
                true
            }
            Job::WaitVram if self.vram_pending > 0 => false,
            Job::WaitVram => {
                let mut newly = false;
                for (k, state) in self.states.iter_mut().enumerate() {
                    if self.loaded[k] {
                        newly |= k > 0 && *state & 4 == 0;
                        *state |= 4;
                    } else {
                        *state = 0;
                    }
                }
                tour.sound = newly && self.anim_on[1..].iter().any(|&on| on);
                true
            }
        };
        if finished {
            self.queue.pop_front();
        }
        tour.ran = Some((job, finished));
        tour
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_angle_tween_behind_the_robo_wraps_like_the_arm() {
        // De 0x400 vers 0x8000 (le pod de l'établi) : la branche non signée, au poids plein,
        // déborde sur 32 bits comme l'ARM au lieu d'arrêter le client.
        assert_eq!(lerp_angle(ONE, 0x400, 0x8000), 0x8000);
        assert_eq!(lerp_angle(0, 0x400, 0x8000), 0x400);
    }
}
