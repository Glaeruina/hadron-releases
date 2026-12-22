//! *Polish Robo* : la 3D de l'établi (EXP-067, Garage, G5 partie d4) — les modèles de touche,
//! le cadrage de chaque tache et la caméra.
//!
//! Image : chaque pièce a une « housse » invisible faite de boîtes (le modèle de touche). Pour
//! viser une tache, le jeu réunit les boîtes des os de cette tache, prend le milieu de
//! l'ensemble et y pointe la caméra ; elle y glisse en 15 images.
//!
//! En vrai `[CRA][code lu ; fiche docs/re/systems/garage-polish.md]` : les fichiers
//! `model_hi/<pièce>_parts_hit/<modèle>_HB.nsbmdlz` (à défaut, le modèle visible) ; l'os de chaque
//! forme (tables `Robo + 0x2A54`…, écrites en dur) ; le point visé (`0x02008DD4` : les coins
//! minimum et maximum de chaque boîte placés par la matrice de dessin de son os, réunis, leur
//! milieu, plus le décalage de la tache) ; la distance (doublée pour les grosses pièces) et les
//! angles (table `0x020AF298`) de la tache ; la vue d'ensemble (`EndFramingCopyOut`).

use hadron_assets::Loadout;
use hadron_formats::Model;
use hadron_rom::Rom;
use hadron_sim::garage::polish::{NONE, Polish, SPOT_GROUP, Wiggle};
use hadron_sim::part_view::{Framing, MenuCamera, PART_LENS};

/// L'os de chaque forme `polygonN` des cinq modèles de touche (corps, gun, bombe, pod,
/// jambes), écrit en dur par `EndRoboFind*Nodes`.
pub(crate) const SHAPE_JOINTS: [&[(usize, usize)]; 5] = [
    &[(6, 2), (5, 3), (3, 5), (4, 8), (2, 13), (0, 14), (1, 17)],
    &[(0, 9), (1, 9), (2, 9), (3, 9), (4, 9), (5, 10)],
    &[(0, 6), (1, 6), (2, 6), (3, 6), (4, 6), (5, 7)],
    &[(0, 11), (1, 11), (2, 11), (3, 11), (4, 11)],
    &[
        (0, 16),
        (1, 15),
        (2, 15),
        (3, 15),
        (4, 15),
        (5, 15),
        (6, 19),
        (7, 18),
        (8, 18),
        (9, 18),
        (10, 18),
        (11, 18),
    ],
];

/// Les angles de la caméra de chaque tache (table `0x020AF298` + 4 : quatre u16).
const SPOT_ANGLES: [[u16; 4]; 12] = [
    [0x400, 0, 0, 0],
    [0, 0, 0, 0],
    [0, 0, 0, 0],
    [0, 0x10, 0, 0],
    [0, 0x400, 0, 0],
    [0, 0xFFF0, 0, 0],
    [0, 0xFC00, 0, 0],
    [0xFC00, 0x400, 0, 0],
    [0xF800, 0x400, 0, 0],
    [0xFC00, 0xFC00, 0, 0],
    [0xF800, 0xFC00, 0, 0],
    [0x1000, 0x8000, 0, 0],
];

/// La pièce (0 corps à 4 jambes) et les os de chaque segment (`EndRoboInitSegmentJoints`,
/// écrit en dur).
const SEGMENT_JOINTS: [(usize, &[usize]); 12] = [
    (0, &[3]),
    (0, &[2]),
    (0, &[13]),
    (0, &[5]),
    (2, &[6, 7]),
    (0, &[8]),
    (1, &[9, 10]),
    (0, &[14]),
    (4, &[15, 16]),
    (0, &[17]),
    (4, &[18, 19]),
    (3, &[11]),
];

/// L'os de chaque tache (table `0x020AF298`, premier mot).
const SPOT_BONES: [usize; 12] = [3, 2, 13, 5, 6, 8, 9, 14, 15, 17, 18, 11];

/// Une boîte de touche : son os et ses coins minimum et maximum (repère de l'os, fx).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HitBox {
    pub joint: usize,
    pub min: [i32; 3],
    pub max: [i32; 3],
}

/// Le chemin du modèle de touche d'un modèle visible : `<pièce>_parts/X.nsbmdlz` →
/// `<pièce>_parts_hit/X_HB.nsbmdlz` (le corps `SP_07_H` → `SP_07_HB`) ; ceux de *POSE*
/// (`pose`, `0x020FBE38`) : `X_HP` (le corps `SP_07_HP`).
fn hit_path(visible: &str, body: bool, pose: bool) -> String {
    let stem = visible.trim_end_matches(".nsbmdlz");
    let (dir, name) = stem.rsplit_once('/').unwrap_or(("", stem));
    let letter = if pose { "P" } else { "B" };
    let suffix = if body { "" } else { "_H" };
    format!("{dir}_hit/{name}{suffix}{letter}.nsbmdlz")
}

/// Le modèle de touche d'une pièce (de l'établi, ou de *POSE* : `pose`), ou à défaut son
/// modèle visible.
pub(crate) fn hit_model(rom: &Rom, visible: &str, body: bool, pose: bool) -> anyhow::Result<Model> {
    let bytes = hadron_assets::plain_file(rom, &hit_path(visible, body, pose))
        .or_else(|_| hadron_assets::plain_file(rom, visible))?;
    hadron_formats::read_models(&bytes)?
        .into_iter()
        .next()
        .ok_or_else(|| anyhow::anyhow!("{visible} : aucun modèle"))
}

/// Les boîtes des cinq modèles de touche du Robo `loadout` : une par forme `polygonN`, son os
/// d'après la table, ses coins d'après ses sommets (`0x02031B64`).
pub fn hit_boxes(rom: &Rom, loadout: &Loadout) -> anyhow::Result<[Vec<HitBox>; 5]> {
    let paths = [
        hadron_assets::hi_body_model_path(rom, &loadout.body)?,
        hadron_assets::hi_part_model_path(rom, hadron_assets::PartKind::Gun, &loadout.gun)?,
        hadron_assets::hi_part_model_path(rom, hadron_assets::PartKind::Bomb, &loadout.bomb)?,
        hadron_assets::hi_part_model_path(rom, hadron_assets::PartKind::Pod, &loadout.pod)?,
        hadron_assets::hi_part_model_path(rom, hadron_assets::PartKind::Legs, &loadout.legs)?,
    ];
    let mut out: [Vec<HitBox>; 5] = Default::default();
    for (k, path) in paths.iter().enumerate() {
        let model = hit_model(rom, path, k == 0, false)?;
        // La table est indexée par le rang de `polygonN` dans le modèle visible
        // (`EndRoboFind*Nodes`), et lue au rang de la forme du modèle de touche : l'os d'une
        // forme de touche est celui de la forme visible de même rang.
        let visible = hadron_formats::read_models(&hadron_assets::plain_file(rom, path)?)?
            .into_iter()
            .next()
            .ok_or_else(|| anyhow::anyhow!("{path} : aucun modèle"))?;
        for (i, piece) in model.pieces.iter().enumerate() {
            let Some(n) = visible
                .pieces
                .get(i)
                .map_or("", |p| p.name.as_str())
                .strip_prefix("polygon")
                .and_then(|v| v.parse::<usize>().ok())
            else {
                continue;
            };
            let Some(&(_, joint)) = SHAPE_JOINTS[k].iter().find(|(p, _)| *p == n) else {
                continue;
            };
            let (mut min, mut max) = ([i32::MAX; 3], [i32::MIN; 3]);
            for v in piece.primitives.iter().flat_map(|p| &p.vertices) {
                for a in 0..3 {
                    min[a] = min[a].min(v.position[a]);
                    max[a] = max[a].max(v.position[a]);
                }
            }
            out[k].push(HitBox { joint, min, max });
        }
    }
    Ok(out)
}

/// `MTX_MultVec43` : `v · M` (lignes de la DS), produits sur 64 bits, `>> 12`, puis la
/// translation.
fn mult_vec43(v: [i32; 3], m: &[i32; 12]) -> [i32; 3] {
    std::array::from_fn(|c| {
        let sum = (0..3)
            .map(|r| i64::from(v[r]) * i64::from(m[3 * r + c]))
            .sum::<i64>();
        (sum >> 12) as i32 + m[9 + c]
    })
}

/// Ce que le cadrage lit dans la fiche du corps : la taille (`+0x24`), et pour les 8 groupes de
/// taches la distance (`+0x44 + 4 g`) et le décalage (`+0x84 + 0xC g`).
#[derive(Clone, Copy, Debug)]
pub struct FramingSheet {
    pub size: i32,
    pub distances: [i32; 8],
    pub offsets: [[i32; 3]; 8],
}

impl FramingSheet {
    pub fn load(rom: &Rom, body: &str) -> anyhow::Result<Self> {
        let b = hadron_assets::plain_file(rom, &format!("perform/body/{body}.bin"))?;
        let word = |at: usize| i32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]]);
        Ok(Self {
            size: word(0x24),
            distances: std::array::from_fn(|g| word(0x44 + 4 * g)),
            offsets: std::array::from_fn(|g| std::array::from_fn(|a| word(0x84 + 0xC * g + 4 * a))),
        })
    }
}

/// Les cadrages de l'établi : la vue d'ensemble, et de quoi cadrer chaque tache sur le
/// squelette du moment.
#[derive(Clone, Debug)]
pub struct PolishFramings {
    pub overview: Framing,
    sheet: FramingSheet,
    boxes: [Vec<HitBox>; 5],
    big: [bool; 12],
    offset: [i32; 3],
}

/// Les grosses pièces, dont la tache double sa distance (`BrushSpotFrame`).
const BIG: [(usize, &str); 6] = [
    (4, "bomb031"),
    (4, "bomb044"),
    (6, "gun025"),
    (6, "gun046"),
    (11, "pod035"),
    (11, "pod048"),
];

impl PolishFramings {
    /// Pour le Robo `loadout` : la fiche `sheet`, les boîtes `boxes`, la place `offset`
    /// (`Robo + 0x2B88`).
    pub fn new(
        loadout: &Loadout,
        sheet: &FramingSheet,
        boxes: &[Vec<HitBox>; 5],
        offset: [i32; 3],
    ) -> Self {
        let end = hadron_sim::ending::Framing::of(hadron_fx::Fx32::from_raw(sheet.size));
        let overview = Framing {
            target: [0, end.aim_height.raw(), 0],
            distance: end.distance.raw(),
            angles: [0; 4],
            lens: PART_LENS,
        };
        let names = [&loadout.gun, &loadout.bomb, &loadout.pod];
        let big = std::array::from_fn(|spot| {
            BIG.iter()
                .any(|&(s, n)| s == spot && names.iter().any(|name| name.as_str() == n))
        });
        Self {
            overview,
            sheet: *sheet,
            boxes: boxes.clone(),
            big,
            offset,
        }
    }

    /// Le cadrage de la tache `spot` (`BrushSpotFrame`), le Robo posé par `joints` et la
    /// table des segments de `polish` : pour chaque segment de l'os de la tache, les os du
    /// segment de la tache (le second omis quand ce segment est le 4 ou le 6), les boîtes de
    /// sa pièce, leurs coins placés ; le milieu de l'ensemble, plus le décalage de la tache.
    pub fn spot(&self, polish: &Polish, spot: usize, joints: &[[i32; 12]; 20]) -> Framing {
        let table = &polish.segments.table;
        let (mut min, mut max) = ([i32::MAX; 3], [i32::MIN; 3]);
        let (part, seg_joints) = SEGMENT_JOINTS[spot];
        for &seg in table.bones[SPOT_BONES[spot]].iter().filter(|&&s| s != NONE) {
            let take = if seg == 4 || seg == 6 { 1 } else { 2 };
            // La liste des formes n'est vidée qu'une fois par segment (`0x02008DD4`) : au
            // second os, les formes du premier y sont encore, placées par la matrice du second.
            let mut listed: Vec<usize> = Vec::new();
            for &joint in seg_joints.iter().take(take) {
                listed.push(joint);
                for b in self.boxes[part]
                    .iter()
                    .filter(|b| listed.contains(&b.joint))
                {
                    for corner in [b.min, b.max] {
                        let p = mult_vec43(corner, &joints[joint]);
                        for a in 0..3 {
                            let v = p[a] + self.offset[a];
                            min[a] = min[a].min(v);
                            max[a] = max[a].max(v);
                        }
                    }
                }
            }
        }
        let g = SPOT_GROUP[spot];
        let empty = min[0] == i32::MAX;
        let target: [i32; 3] = std::array::from_fn(|a| {
            let middle = if empty { 0 } else { (min[a] + max[a]) >> 1 };
            middle + self.sheet.offsets[g][a]
        });
        Framing {
            target,
            distance: self.sheet.distances[g] << u32::from(self.big[spot]),
            angles: SPOT_ANGLES[spot],
            lens: PART_LENS,
        }
    }
}

/// La caméra de l'établi : remise à zéro à l'ouverture, posée d'un coup sur la vue d'ensemble,
/// puis glissant (15 images) à chaque changement de mode ou de tache.
#[derive(Clone, Debug)]
pub struct PolishCamera {
    pub cam: MenuCamera,
    mode: i32,
    spot: u16,
    updates: u32,
}

impl PolishCamera {
    pub fn open(framings: &PolishFramings) -> Self {
        let mut cam = MenuCamera::default();
        cam.glide_to(framings.overview);
        cam.step(hadron_sim::part_view::TWEEN_FRAMES);
        Self {
            cam,
            mode: 1,
            spot: NONE,
            updates: 0,
        }
    }

    /// Un tour : la transition avance (`ViewCamTweenUpdate`, avant les touches), puis une
    /// nouvelle transition si le mode ou la tache a changé à ce tour, cadrée sur le squelette
    /// `joints` de ce moment.
    pub fn tour(
        &mut self,
        polish: &Polish,
        framings: &PolishFramings,
        joints: &[[i32; 12]; 20],
        frames: i32,
    ) {
        // La transition n'avance qu'aux tours où l'établi a tourné (pas pendant les fondus).
        if polish.updates != self.updates {
            self.updates = polish.updates;
            self.cam.step(frames);
        }
        if polish.view_mode != self.mode || polish.spot != self.spot {
            self.mode = polish.view_mode;
            self.spot = polish.spot;
            let to = if polish.view_mode == 2 && polish.spot != NONE {
                framings.spot(polish, usize::from(polish.spot), joints)
            } else {
                framings.overview
            };
            self.cam.glide_to(to);
            // Le dessin recalcule l'œil sur l'orbite (`ViewCamUpdateByMode`).
            self.cam.step(0);
        }
    }
}

/// Le squelette du Robo de l'établi : les os au repos (l'os de base déplacé par la pose) et
/// les rotations de la pose n° 12 ; les pivots de `BrushPartWiggle` s'y ajoutent
/// `[CRA][CONFIRMÉ EXP-067 G5 d4 : 20 os sur 20]`.
#[derive(Clone, Debug)]
pub struct PolishSkeleton {
    joints: [crate::garage_robo::Joint; 20],
    rotations: [[i32; 9]; 20],
}

/// `MTX_Concat33` : `a · b`, produits sur 64 bits, `>> 12`.
fn concat33(a: &[i32; 9], b: &[i32; 9]) -> [i32; 9] {
    std::array::from_fn(|k| {
        let (r, c) = (k / 3, k % 3);
        ((0..3)
            .map(|i| i64::from(a[3 * r + i]) * i64::from(b[3 * i + c]))
            .sum::<i64>()
            >> 12) as i32
    })
}

impl PolishSkeleton {
    pub fn load(rom: &Rom, body: &str) -> anyhow::Result<Self> {
        let path = hadron_assets::hi_body_model_path(rom, body)?;
        let model = hadron_formats::read_models(&hadron_assets::plain_file(rom, &path)?)?
            .into_iter()
            .next()
            .ok_or_else(|| anyhow::anyhow!("{path} : aucun modèle"))?;
        let sheet = hadron_assets::plain_file(rom, &format!("perform/body/{body}.bin"))?;
        let body_type = i16::from_le_bytes([sheet[0x20], sheet[0x21]]);
        let (joints, rotations) = crate::garage_robo::polish_pose(rom, &model, body_type)?;
        Ok(Self { joints, rotations })
    }

    /// Les rotations des os, pivots compris : `RotX(x) · RotY(y) · pose` pour un os qui a
    /// pivoté (`MTX_RotY33`, `MTX_Concat33`, `MTX_RotX33`, `MTX_Concat33`).
    pub fn rotations(&self, wiggle: &[Wiggle; 20]) -> [[i32; 9]; 20] {
        std::array::from_fn(|k| {
            let w = wiggle[k];
            if w.x == 0 && w.y == 0 {
                return self.rotations[k];
            }
            let (ay, ax) = (
                hadron_fx::Angle::from_raw(w.y),
                hadron_fx::Angle::from_raw(w.x),
            );
            let (sy, cy) = (ay.sin().raw(), ay.cos().raw());
            let (sx, cx) = (ax.sin().raw(), ax.cos().raw());
            let rot_y = [cy, 0, -sy, 0, 0x1000, 0, sy, 0, cy];
            let rot_x = [0x1000, 0, 0, 0, cx, sx, 0, -sx, cx];
            concat33(&rot_x, &concat33(&rot_y, &self.rotations[k]))
        })
    }

    /// Les 20 matrices de dessin (`+0xB8`), pivots compris.
    pub fn matrices(&self, wiggle: &[Wiggle; 20]) -> [[i32; 12]; 20] {
        let identity = [0x1000, 0, 0, 0, 0x1000, 0, 0, 0, 0x1000, 0, 0, 0];
        crate::garage_robo::draw_matrices(&self.joints, &self.rotations(wiggle), &identity)
    }
}

/// Les 20 matrices de dessin du Robo de l'établi au repos de la pose (sans pivot).
pub fn polish_joints(rom: &Rom, body: &str) -> anyhow::Result<[[i32; 12]; 20]> {
    Ok(PolishSkeleton::load(rom, body)?.matrices(&[Wiggle::default(); 20]))
}

/// Le décalage du Robo de l'établi (`Robo + 0x2B88`) : (0, levée du bassin, 0), la levée de
/// `crate::ending::pelvis_lift` pour la hauteur posée de l'os de base `joints[0]` et sa hauteur
/// de repos dans le modèle du corps `[CRA][CONFIRMÉ EXP-067 G5 d4 : 11 092 relevé]`.
pub fn polish_offset(rom: &Rom, body: &str, joints: &[[i32; 12]; 20]) -> anyhow::Result<[i32; 3]> {
    let path = hadron_assets::hi_body_model_path(rom, body)?;
    let model = hadron_formats::read_models(&hadron_assets::plain_file(rom, &path)?)?
        .into_iter()
        .next()
        .ok_or_else(|| anyhow::anyhow!("{path} : aucun modèle"))?;
    let rest = model
        .bones
        .iter()
        .find(|b| b.name == "jnt_base")
        .and_then(|b| b.translation)
        .map_or(0, |t| t[1]);
    Ok([0, crate::ending::pelvis_lift(joints[0][10], rest), 0])
}

/// Le chercheur de la logique (`hadron_sim::garage::polish::Picker`) par le rayon du stylet :
/// au dessin du tour, la caméra avancée de ce tour (`PolishCamera::tour`, sans double pas) et
/// le squelette des pivots du moment ; la forme touchée donne son os, l'os sa tache
/// (`HiRoboJoint + 0x1DC`, `BrushPickApply`).
pub struct RayPicker<'a> {
    pub robo: &'a crate::garage_robo::ShownRobo,
    pub camera: &'a mut PolishCamera,
    pub framings: &'a PolishFramings,
    pub skeleton: &'a PolishSkeleton,
    pub frames: i32,
}

impl hadron_sim::garage::polish::Picker for RayPicker<'_> {
    fn pick(&mut self, polish: &Polish, x: i32, y: i32) -> Option<u16> {
        let joints = self.skeleton.matrices(&polish.wiggle);
        self.camera
            .tour(polish, self.framings, &joints, self.frames);
        let joint = self.robo.pick(&self.camera.cam, &joints, x, y)?;
        Some(polish.segments.table.bones[joint][0])
    }
}

/// La saleté montrée par l'établi : le niveau de chaque tache, rangé par pièce.
pub fn shown_dirt(polish: &Polish) -> hadron_assets::DirtLevels {
    let level = |s: usize| polish.segments.save_level(s) as u8;
    hadron_assets::DirtLevels {
        body: hadron_sim::garage::polish::BODY_SPOTS.map(level),
        gun: level(6),
        bomb: level(4),
        pod: level(11),
        legs: [level(8), level(10)],
    }
}

/// La 3D de l'établi pour le client : le Robo (rechargé quand la saleté d'une tache change de
/// niveau), la caméra, les cadrages, le squelette.
pub struct PolishView {
    loadout: Loadout,
    garage_diorama: Option<String>,
    offset: [i32; 3],
    dirt: hadron_assets::DirtLevels,
    robo: crate::garage_robo::ShownRobo,
    /// Le Robo d'avant un changement de saleté, gardé un tour : ses textures sont encore en
    /// mémoire vidéo à la première image de la nouvelle 3D (le jeu verse les nouvelles au
    /// VBlank suivant) `[CRA][CONFIRMÉ EXP-073 B4 : captures du concours]`.
    stale: Option<crate::garage_robo::ShownRobo>,
    pub(crate) camera: PolishCamera,
    framings: PolishFramings,
    skeleton: PolishSkeleton,
}

impl PolishView {
    /// À l'ouverture de l'établi `polish` sur le Robo `loadout` (le socle du Garage :
    /// `garage_diorama` ; aucun pour le concours de nettoyage).
    pub fn open(
        rom: &Rom,
        loadout: &Loadout,
        polish: &Polish,
        garage_diorama: Option<&str>,
    ) -> anyhow::Result<Self> {
        let sheet = FramingSheet::load(rom, &loadout.body)?;
        let boxes = hit_boxes(rom, loadout)?;
        let joints = polish_joints(rom, &loadout.body)?;
        let offset = polish_offset(rom, &loadout.body, &joints)?;
        let framings = PolishFramings::new(loadout, &sheet, &boxes, offset);
        let skeleton = PolishSkeleton::load(rom, &loadout.body)?;
        let dirt = shown_dirt(polish);
        let robo = crate::garage_robo::ShownRobo::load_polish(
            rom,
            loadout,
            &dirt,
            garage_diorama,
            offset,
        )?;
        Ok(Self {
            loadout: loadout.clone(),
            garage_diorama: garage_diorama.map(str::to_owned),
            offset,
            dirt,
            camera: PolishCamera::open(&framings),
            robo,
            stale: None,
            framings,
            skeleton,
        })
    }

    /// Le chercheur du rayon pour le tour qui vient (`frames` images).
    pub fn picker(&mut self, frames: i32) -> RayPicker<'_> {
        RayPicker {
            robo: &self.robo,
            camera: &mut self.camera,
            framings: &self.framings,
            skeleton: &self.skeleton,
            frames,
        }
    }

    /// Après le tour : la caméra avance (une fois par tour de l'établi), le Robo rechargé si sa
    /// saleté a changé de niveau.
    pub fn after_tour(&mut self, rom: &Rom, polish: &Polish, frames: i32) -> anyhow::Result<()> {
        let joints = self.skeleton.matrices(&polish.wiggle);
        self.camera.tour(polish, &self.framings, &joints, frames);
        let dirt = shown_dirt(polish);
        self.stale = None;
        if dirt != self.dirt {
            let robo = crate::garage_robo::ShownRobo::load_polish(
                rom,
                &self.loadout,
                &dirt,
                self.garage_diorama.as_deref(),
                self.offset,
            )?;
            self.stale = Some(std::mem::replace(&mut self.robo, robo));
            self.dirt = dirt;
        }
        Ok(())
    }

    /// L'image 3D du tour : le Robo posé par ses pivots, l'éclat, la caméra de l'établi.
    pub fn render(&mut self, polish: &Polish) -> crate::hd::Painted {
        self.pose(polish);
        self.robo.render()
    }

    /// La première image de la 3D du tour quand sa saleté vient de changer : la nouvelle pose,
    /// les textures d'avant ; `None` sinon (la même image que [`PolishView::render`]).
    pub fn render_stale(&mut self, polish: &Polish) -> Option<crate::hd::Painted> {
        let mut old = self.stale.take()?;
        std::mem::swap(&mut self.robo, &mut old);
        let image = self.render(polish);
        std::mem::swap(&mut self.robo, &mut old);
        self.stale = Some(old);
        Some(image)
    }

    /// La liste des polygones du tour (pour les juges), comme [`PolishView::render`].
    pub fn draw_list(&mut self, polish: &Polish) -> crate::software::DrawList {
        self.pose(polish);
        self.robo.draw_list()
    }

    /// Les matrices de dessin des 20 os (pour les juges).
    pub fn joints(&self, polish: &Polish) -> [[i32; 12]; 20] {
        self.skeleton.matrices(&polish.wiggle)
    }

    fn pose(&mut self, polish: &Polish) {
        use hadron_sim::garage::polish::Gloss;
        self.robo
            .set_draw_matrices(&self.skeleton.matrices(&polish.wiggle));
        self.robo
            .set_gloss((polish.gloss.flags & Gloss::SHOWN != 0).then_some(polish.gloss.pos));
        self.robo
            .set_projection(crate::part_view::camera_projection(&self.camera.cam));
    }
}
