//! La 3D de *Diorama* (EXP-067, Garage, G6 partie d3) : la maquette et le Robo du Garage tels
//! que `GarageDraw3D` les dessine pendant *View Diorama*, *Pose Robo* et la liste *Change
//! Diorama*.
//!
//! Image : un photographe qui suit la figurine d'un bout à l'autre de la séance. La simulation
//! dit où en sont la pose, la caméra et la maquette ; ici, on garde ce que le modèle du Robo
//! retient d'un tour à l'autre (l'image de l'animation de chaque pièce, l'émission laissée par
//! la lueur) et l'on règle le Robo prêt à dessiner (`ShownRobo`) avant chaque image.

use hadron_assets::{DirtLevels, Loadout};
use hadron_rom::Rom;
use hadron_sim::garage::Garage;
use hadron_sim::part_view::MenuCamera;

use crate::garage_robo::{PartPlayer, ShownRobo};

/// Les pièces de base de *POSE* (X : `0x02115F2C` à `0x02115F44`).
const BASE_PARTS: [&str; 4] = ["gun998", "bomb998", "pod998", "leg998"];

/// Ce que le Robo du Garage retient d'un tour à l'autre, et les Robos déjà chargés.
pub struct DioView {
    loadout: Loadout,
    dirt: DirtLevels,
    pose: Vec<u8>,
    /// Le diorama porté à l'entrée du Garage (les numéros de polygone de la maquette).
    entry: String,
    /// Le lecteur de chaque pièce et les émissions de la lueur (`EndPartAnims`,
    /// `PoseJointGlowStep`), portés par un Robo de suivi.
    tracker: ShownRobo,
    shown: [bool; 4],
    glowing: Option<usize>,
    base: bool,
    /// Les départs de chaque pièce que les lecteurs suivent (`Garage::part_starts`).
    starts: Option<[u32; 4]>,
    /// Les Robos chargés, par (diorama de la maquette, pièces de base).
    robos: Vec<((String, bool), ShownRobo)>,
}

/// Ce que l'image d'un tour lit (de la simulation et du suivi).
#[derive(Clone)]
pub struct DioFrame {
    pub diorama: String,
    pub mode: u8,
    pub clock: i32,
    pub yaw: u16,
    pub robo: bool,
    pub base: bool,
    pub draw: [[i32; 12]; 20],
    pub players: [PartPlayer; 4],
    pub emissions: Vec<(usize, u8, u16)>,
    pub camera: MenuCamera,
    /// La pose spéciale en cours : le corps joué par son mouvement.
    pub special: Option<SpecialFrame>,
}

/// La pose spéciale montrée par un dessin (`EndDrawBody`).
#[derive(Clone)]
pub struct SpecialFrame {
    pub clip: hadron_sim::pose::Clip,
    pub frame: i32,
    pub place: [i32; 3],
    /// La rotation de la base (*TURN*).
    pub turn: [i32; 9],
    /// Les pièces posées par les os, le corps seul par le mouvement.
    pub split: bool,
}

impl DioView {
    /// À l'entrée du Garage (`GarageEnterTopMenu`) : le Robo de l'équipement `loadout`, sali
    /// selon `dirt`, devant le diorama porté `entry` ; chaque pièce dans son sens rangé `dirs`.
    pub fn new(
        rom: &Rom,
        loadout: &Loadout,
        dirt: &DirtLevels,
        entry: &str,
        dirs: [bool; 4],
    ) -> anyhow::Result<Self> {
        let pose = hadron_assets::plain_file(rom, crate::garage_robo::POSE_FILE)?;
        let mut tracker = ShownRobo::load_garage(rom, loadout, dirt, &pose, entry)?;
        tracker.request_parts(dirs);
        Ok(Self {
            loadout: loadout.clone(),
            dirt: *dirt,
            pose,
            entry: entry.to_owned(),
            tracker,
            shown: dirs,
            glowing: None,
            base: false,
            starts: None,
            robos: Vec::new(),
        })
    }

    /// Après chaque tour de `garage` : les pièces demandées dans un autre sens, les pièces de
    /// base (lecteurs et émissions neufs), la lueur (le lâcher la remet à 0, `0x020EAD14`), puis
    /// le dessin du Robo prêt fait avancer ses animations. Rend ce que l'image du tour lit, si
    /// la 3D de *Diorama* est montrée.
    pub fn tour(&mut self, garage: &Garage) -> Option<DioFrame> {
        // Un rechargement du Robo entier : ses pièces repartent fermées et jouent leur sens rangé
        // (`EndRoboPoseReturn`) `[CRA][code lu ; CONFIRMÉ EXP-074 : drawers]`.
        let before = self.starts.replace(garage.part_starts);
        for (k, &start) in garage.part_starts.iter().enumerate() {
            if before.is_none_or(|b| b[k] != start) {
                let mut players = self.tracker.part_players();
                players[k] = PartPlayer::default();
                self.tracker.set_part_players(players);
                self.shown[k] = garage.dio_dirs.unwrap_or_default()[k];
                self.tracker.request_part(k, self.shown[k]);
            }
        }
        if let Some(d) = &garage.dio {
            for (k, (&now, &was)) in d.part_shown.iter().zip(&self.shown).enumerate() {
                if now != was {
                    self.tracker.request_part(k, now);
                }
            }
            self.shown = d.part_shown;
            if d.base_parts != self.base {
                self.base = d.base_parts;
                self.tracker.set_part_players(Default::default());
                self.tracker.set_emissions(Vec::new());
                self.glowing = None;
            }
            match d.glow {
                Some((j, _, level)) => {
                    self.tracker.set_glow(j, level);
                    self.glowing = Some(j);
                }
                None => {
                    if let Some(j) = self.glowing.take() {
                        self.tracker.set_glow(j, 0);
                    }
                }
            }
        }
        let ready = garage.view.states[0] & 4 != 0;
        if ready {
            self.tracker.advance_parts();
        }
        let model = garage.view.model;
        let worn = |line: usize| garage.parts.dioramas.lines[line].file.clone();
        let posed = garage.pose_robo.as_ref();
        // Le menu et les listes de tiroirs (genres 6 et 7) : le Robo posé, à sa place, sous la
        // caméra que le décor ou *Diorama* a laissée (`Garage::dio_cam`), sinon celle du menu
        // `[CRA][CONFIRMÉ EXP-067 G6 d4 : captures du menu ; EXP-074 : drawers]`.
        let in_menu = garage.dio.is_none()
            && (!garage.in_list || garage.list.slot > 5)
            && garage.polish.is_none();
        // Le décor démonté pendant un rechargement du Robo (`MenuModelSetMode(1)`).
        let hidden = u8::from(!garage.view.floor);
        let menu_cam = |c: &hadron_sim::garage::diorama::Cam| {
            let (eye, target, up) = c.latch.unwrap_or((c.eye, c.target, c.up));
            (eye, target, up)
        };
        let shown_cam = match (&garage.dio, &garage.dio_cam) {
            (Some(d), _) => Some((menu_cam(&d.cam), d.mode)),
            (None, Some(c)) if in_menu && !garage.part_cam => Some((menu_cam(c), hidden)),
            (None, _) if in_menu => {
                let v = &garage.view.camera;
                Some(((v.eye, v.target, v.up), hidden))
            }
            _ => None,
        };
        match (shown_cam.zip(posed), dio_list(garage)) {
            (Some((((eye, target, up), mode), r)), _) => {
                // `ViewCamCtrlApply` : la caméra montrée figée (`+8`, la seconde caméra `+0x1B4`)
                // si elle existe, sinon la courante.
                let mut camera = MenuCamera::default();
                camera.eye = eye;
                camera.target = target;
                camera.up = up;
                Some(DioFrame {
                    diorama: worn(garage.parts.diorama),
                    mode,
                    clock: model.clock,
                    yaw: model.yaw,
                    robo: ready,
                    base: self.base,
                    draw: std::array::from_fn(|k| r.bones[k].draw),
                    players: self.tracker.part_players(),
                    emissions: self.tracker.emissions(),
                    camera,
                    special: garage.special_shown.and_then(|(stage, frame)| {
                        let clips = garage.pose_input.as_ref()?.special.as_ref()?;
                        Some(SpecialFrame {
                            clip: clips.clip(stage).clone(),
                            frame,
                            place: garage.robo_place,
                            turn: r.bones[0].rot,
                            split: garage.special_split,
                        })
                    }),
                })
            }
            // La liste : la maquette de la ligne seule, sous la caméra de la vitrine.
            (None, true) => Some(DioFrame {
                diorama: worn(model.line.unwrap_or(garage.parts.diorama)),
                mode: if model.active { 0 } else { 1 },
                clock: model.clock,
                yaw: model.yaw,
                robo: false,
                base: false,
                draw: [[0; 12]; 20],
                players: Default::default(),
                emissions: Vec::new(),
                camera: garage.view.list_camera,
                special: None,
            }),
            (None, false) => None,
        }
    }

    /// Après un tour : la place des repères de la maquette (`nul_pos1` à 3) que le dessin de ce
    /// tour relève, pour placer le Robo au tour suivant (`EndRoboPlaceOnMenuModel`).
    pub fn nul_positions(&mut self, rom: &Rom, garage: &Garage) -> anyhow::Result<[[i32; 3]; 3]> {
        let model = garage.view.model;
        let line = if dio_list(garage) {
            model.line.unwrap_or(garage.parts.diorama)
        } else {
            garage.parts.diorama
        };
        let f = DioFrame {
            diorama: garage.parts.dioramas.lines[line].file.clone(),
            mode: 0,
            clock: model.clock,
            yaw: model.yaw,
            robo: false,
            base: self.base,
            draw: [[0; 12]; 20],
            players: Default::default(),
            emissions: Vec::new(),
            camera: MenuCamera::default(),
            special: None,
        };
        Ok(self.robo(rom, &f)?.floor_nul_positions())
    }

    /// Le Robo réglé pour l'image `f` (chargé au premier besoin).
    pub fn robo(&mut self, rom: &Rom, f: &DioFrame) -> anyhow::Result<&mut ShownRobo> {
        let key = (f.diorama.clone(), f.base);
        let i = match self.robos.iter().position(|(k, _)| *k == key) {
            Some(i) => i,
            None => {
                let mut loadout = self.loadout.clone();
                if f.base {
                    [loadout.gun, loadout.bomb, loadout.pod, loadout.legs] =
                        BASE_PARTS.map(str::to_owned);
                }
                let mut robo = ShownRobo::load_garage_changed(
                    rom,
                    &loadout,
                    &self.dirt,
                    &self.pose,
                    &self.entry,
                    &f.diorama,
                )?;
                robo.load_hits(rom, &loadout, true)?;
                self.robos.push((key, robo));
                self.robos.len() - 1
            }
        };
        let robo = &mut self.robos[i].1;
        robo.set_draw_matrices(&f.draw);
        robo.set_special(f.special.as_ref());
        robo.set_floor_mode(f.mode);
        robo.set_floor_clock(f.clock, f.yaw);
        robo.set_part_players(f.players);
        robo.set_emissions(f.emissions.clone());
        robo.set_robo_shown(f.robo);
        robo.set_camera(&f.camera);
        Ok(robo)
    }
}

/// Le rayon du stylet de *POSE* pour la simulation : le Robo du Garage (ses modèles de touche)
/// tel que le dernier dessin l'a chargé.
pub struct DioPicker<'a>(pub Option<&'a ShownRobo>);

impl hadron_sim::garage::polish::Picker for DioPicker<'_> {
    fn pick(&mut self, _: &hadron_sim::garage::polish::Polish, _: i32, _: i32) -> Option<u16> {
        None
    }

    fn pick_pose(
        &mut self,
        robo: &hadron_sim::garage::pose_robo::PoseRobo,
        cam: &hadron_sim::garage::pose_edit::GestureCam,
        x: i32,
        y: i32,
    ) -> Option<(usize, [i32; 3])> {
        let shown = self.0?;
        let mut camera = MenuCamera::default();
        camera.eye = cam.eye;
        camera.up = cam.up;
        camera.target = cam.target;
        let draw = std::array::from_fn(|k| robo.bones[k].draw);
        shown.pick_pose(&camera, &draw, x, y)
    }
}

impl DioView {
    /// Le chercheur du rayon de *POSE* pour le tour qui vient : le Robo du dernier dessin.
    pub fn picker(&mut self, rom: &Rom, garage: &Garage) -> DioPicker<'_> {
        if garage.dio.is_none() {
            return DioPicker(None);
        }
        let f = DioFrame {
            diorama: garage.parts.dioramas.lines[garage.parts.diorama]
                .file
                .clone(),
            mode: 0,
            clock: 0,
            yaw: 0,
            robo: true,
            base: self.base,
            draw: [[0; 12]; 20],
            players: Default::default(),
            emissions: Vec::new(),
            camera: MenuCamera::default(),
            special: None,
        };
        DioPicker(self.robo(rom, &f).ok().map(|r| &*r))
    }
}

/// La liste *Change Diorama* est ouverte (genre 5).
pub fn dio_list(garage: &Garage) -> bool {
    garage.in_list && garage.list.slot == 5
}
