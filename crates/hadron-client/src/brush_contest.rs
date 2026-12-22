//! Le concours de nettoyage (12.5, B4 et B5) : les deux écrans de la scène `BrushContestRun`,
//! puis la séance jouée depuis la carte (`--game`).
//!
//! Image : l'établi du Garage (G5) posé sur deux écrans vides au lieu du menu du Garage, et sa
//! 3D (le Robo tiré sur le socle `DIO_BRUSH`) ; la luminosité est celle du fondu de la scène
//! ([`hadron_sim::garage::brush_scene::BrushScene`]). La séance tire le Robo, chronomètre, et
//! rend le rang, le gain et les chiffons à ranger dans la partie.

use std::sync::Arc;

use hadron_assets::{BrushLine, Loadout};
use hadron_rom::Rom;
use hadron_sim::Rand;
use hadron_sim::adventure::Pad;
use hadron_sim::garage::Touch;
use hadron_sim::garage::brush_scene::BrushScene;
use hadron_sim::garage::polish::Polish;

use crate::garage_polish::PolishArt;
use crate::garage_polish_screens::PolishScreens;
use crate::garage_polish_view::PolishView;
use crate::garage_scene::EngineMemory;

/// Les deux écrans du concours.
pub struct BrushContestScreens {
    pub screens: PolishScreens,
    pub view: PolishView,
}

impl BrushContestScreens {
    /// À l'ouverture de l'établi `polish` sur le Robo `loadout`.
    pub fn open(
        rom: &Rom,
        art: &PolishArt,
        loadout: &Loadout,
        polish: &Polish,
    ) -> anyhow::Result<Self> {
        // `BrushContestRun` : pas de Garage avant ; les mémoires vidées (`ResetDisplayEntry`).
        let (mut top, mut bottom) = (EngineMemory::new(0x20000), EngineMemory::new(0x10000));
        // `BrushSceneInit` : les deux systèmes de texte, palette 14 des sprites (`0xE`) : la
        // police, comme au Garage.
        let font = hadron_formats::read_palette(&hadron_assets::plain_file(
            rom,
            "msg/font.lz/font.NCLR",
        )?)?;
        for memory in [&mut top, &mut bottom] {
            for (k, c) in font.colors.iter().take(32).enumerate() {
                memory.palette[0x200 + 0x1C0 + 2 * k..][..2].copy_from_slice(&c.to_le_bytes());
            }
        }
        Ok(Self {
            screens: PolishScreens::open(art, &top, &bottom, polish),
            view: PolishView::open(rom, loadout, polish, None)?,
        })
    }

    /// Après un tour de l'établi (`frames` images).
    pub fn after_tour(
        &mut self,
        rom: &Rom,
        art: &PolishArt,
        polish: &Polish,
        frames: i32,
    ) -> anyhow::Result<()> {
        self.screens.after_tour(art, polish, frames);
        self.view.after_tour(rom, polish, frames)
    }
}

/// Ce que le concours charge une fois : la ROM et les images de l'établi.
pub struct BrushAssets {
    pub rom: Arc<Rom>,
    pub art: PolishArt,
    /// Les touches de la main gauche, en vigueur tant que l'établi est ouvert.
    pub left_keys: hadron_sim::KeyConfig,
}

impl BrushAssets {
    pub fn load(rom: Arc<Rom>) -> anyhow::Result<Self> {
        Ok(Self {
            art: PolishArt::load(&rom)?,
            left_keys: hadron_assets::key_configs(&rom)?[hadron_sim::KeyConfig::LEFT_HAND],
            rom,
        })
    }
}

/// La fin du concours (`GameFlowLoop`, état `0x2E`, après `BrushContestRun`) : le rang (0 pas
/// fini, 3 à 1) et le gain en centimes pour les deux variables de la demande ; les chiffons
/// *Normal*, *Super*, *Dirty* et l'usure du *Super* pour la partie (`BrushResultApplyCloths`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BrushOutcome {
    pub rank: i32,
    pub gain: i32,
    pub cloths: [i32; 3],
    pub wear: i32,
}

/// Le concours ouvert.
pub struct BrushSession {
    pub scene: BrushScene,
    pub screens: BrushContestScreens,
    line: BrushLine,
    /// Les images depuis l'ouverture (l'horloge `tick_start`), et à l'arrêt de l'horloge.
    frames: u64,
    clean_frames: Option<u64>,
    last_touch: Option<(i32, i32)>,
    /// La 2D du tour d'avant et sa luminosité : la première image d'un tour montre la 3D de ce
    /// tour avec la 2D du précédent (la 3D se voit une image avant la 2D, B4).
    before: (PolishScreens, i32),
    shown: [crate::garage_scene::Shots; 2],
    /// Au large (13.6) : le Robo propre, le bandeau du résultat s'ouvre seul, puis n'importe quelle
    /// touche rend la carte (sur la DS, rien n'est dit, et l'on sort par B).
    pub wide: bool,
    /// Le bandeau : ses tours d'ouverture ; puis l'appui qui le quitte.
    result: Option<i32>,
    leaving: bool,
}

/// Les tours que met le bandeau du résultat à s'ouvrir.
const RESULT_OPENS: i32 = 8;

impl BrushSession {
    /// `GameFlowLoop`, état `0x2E` : la liste `list` lue, un Robo tiré (jamais le dernier tiré,
    /// rangé dans `block` : `+0x38EC`), sali d'après sa ligne ; puis `BrushContestRun` : l'établi
    /// en mode 0 avec les chiffons de la partie et la main du joueur, le fondu d'entrée.
    pub fn open(
        assets: &BrushAssets,
        block: &mut [u8],
        list: &str,
        left_hand: bool,
        rand: &mut Rand,
    ) -> anyhow::Result<Self> {
        let rom = &assets.rom;
        let lines = hadron_assets::load_brush_list(rom, list)?;
        anyhow::ensure!(!lines.is_empty(), "{list} : liste vide");
        let k = hadron_assets::brush_pick(lines.len(), block[hadron_assets::BRUSH_LAST_PICK], rand);
        block[hadron_assets::BRUSH_LAST_PICK] = k as u8;
        let line = lines[k].clone();
        let (loadout, _) = hadron_assets::load_commander_robo(rom, &line.commander)?;
        let sheet = hadron_assets::polish_sheet(rom, &loadout.body)
            .ok_or_else(|| anyhow::anyhow!("{} : pas de fiche de corps", loadout.body))?;
        let rules = hadron_assets::polish_rules(rom)?;
        let cloths =
            hadron_assets::cloth_lines(rom).map(|l| i32::from(block[0xA5 + 0x1E + l] as i8));
        let wear = i32::from_le_bytes(block[0x2E84..0x2E88].try_into()?);
        let polish = Polish::open(
            rules,
            &sheet,
            &hadron_assets::brush_levels(&line),
            (cloths, wear),
            None,
            left_hand,
            rand,
        );
        let scene = BrushScene::open(polish);
        let screens = BrushContestScreens::open(rom, &assets.art, &loadout, &scene.polish)?;
        let brightness = scene.brightness();
        let mut session = Self {
            before: (screens.screens.clone(), brightness),
            scene,
            screens,
            line,
            frames: 0,
            clean_frames: None,
            last_touch: None,
            shown: Default::default(),
            wide: false,
            result: None,
            leaving: false,
        };
        session.paint(false);
        Ok(session)
    }

    /// Un tour (`BrushSceneUpdate`, `BrushSceneCheckExit`, `BrushSceneDraw`) de `frames`
    /// images, le stylet `touch` (son déplacement : `delta`, sinon depuis le tour d'avant) ;
    /// rend les sons, et la fin du concours au tour qui le ferme.
    pub fn tour(
        &mut self,
        assets: &BrushAssets,
        pad: &Pad,
        touch: Touch,
        delta: Option<(i32, i32)>,
        frames: i32,
        rand: &mut Rand,
    ) -> anyhow::Result<(Vec<u8>, Option<BrushOutcome>)> {
        let delta = delta.unwrap_or(match (touch.down, self.last_touch) {
            (true, Some((x, y))) => (touch.x - x, touch.y - y),
            _ => (0, 0),
        });
        self.last_touch = touch.down.then_some((touch.x, touch.y));
        self.frames += u64::try_from(frames.max(0))?;
        let before = (self.screens.screens.clone(), self.scene.brightness());
        let held = self.hold(pad, touch);
        let (pad, touch, delta) = match &held {
            Some(pad) => (pad, Touch::default(), (0, 0)),
            None => (pad, touch, delta),
        };
        let mut sounds = self.scene.update(pad, touch, delta, frames, rand).sounds;
        if self.scene.exit {
            return Ok((sounds, Some(self.outcome())));
        }
        let mut picker = self.screens.view.picker(frames);
        sounds.extend(self.scene.draw(touch, rand, &mut picker));
        if self.clean_frames.is_none() && self.scene.polish.clock_stopped {
            self.clean_frames = Some(self.frames);
        }
        self.screens
            .after_tour(&assets.rom, &assets.art, &self.scene.polish, frames)?;
        self.before = before;
        self.paint(true);
        Ok((sounds, None))
    }

    /// Au large, une fois le Robo propre : ce que l'établi lit à la place du joueur, rien, puis B
    /// quand le joueur quitte le bandeau. Le bandeau s'ouvre quand le message du jeu s'efface, ou
    /// dès qu'on presse une touche. `None` : l'établi lit le joueur.
    fn hold(&mut self, pad: &Pad, touch: Touch) -> Option<Pad> {
        if !self.wide || self.clean_frames.is_none() || self.scene.state > 1 {
            return None;
        }
        let pressed = pad.pressed != 0 || touch.pressed();
        let polish = &self.scene.polish;
        let quiet = polish.messages == 0 && polish.shown_message == 0;
        match &mut self.result {
            None if pressed || quiet => self.result = Some(0),
            None => {}
            Some(open) if *open < RESULT_OPENS => *open += 1,
            Some(_) => self.leaving |= pressed,
        }
        let mut held = Pad::default();
        if self.leaving {
            held.read(hadron_sim::Buttons::B.bits(), 1);
        }
        Some(held)
    }

    /// L'établi au large (13.6, maquette P3), sous son HUD : la 3D sur notre fond ; `None` sans la
    /// haute définition.
    pub fn wide_shots(&self, first: bool) -> Option<crate::garage_scene::Shots> {
        let ((top, _), recipes) = &self.shown[usize::from(!first)];
        let recipe = recipes[1].as_ref()?;
        let back = crate::garage_hud::bench_back();
        let wide = crate::garage_scene::over_back(recipe, recipe.scene.clone(), back);
        Some(((recipe.composite.clone(), top.clone()), [Some(wide), None]))
    }

    /// Ce que le HUD au large montre de ce tour.
    pub fn hud_values(&self, assets: &BrushAssets) -> crate::garage_hud::GarageHudValues {
        use crate::garage_hud::{ContestResult, GarageHudValues};
        let mut polish =
            crate::garage_scene::polish_values(&self.scene.polish, &assets.art.messages);
        polish.contest = true;
        if let Some(open) = self.result {
            let seconds = hadron_assets::brush_seconds_from_frames(self.clean_frames.unwrap_or(0));
            let (rank, _) = hadron_assets::brush_result(&self.line, true, seconds);
            polish.message = None;
            polish.result = Some(ContestResult {
                open: hadron_sim::ending::ease(open, RESULT_OPENS) as f32 / 4096.0,
                seconds,
                thresholds: self.line.thresholds,
                gains: self.line.gains,
                won: (3 - rank).clamp(0, 2) as usize,
            });
        }
        GarageHudValues {
            polish: Some(polish),
            light: 1.0 - self.scene.brightness().unsigned_abs().min(16) as f32 / 16.0,
            ..Default::default()
        }
    }

    /// Les deux images du tour : la première (la 3D de ce tour, la 2D du précédent ; à un
    /// changement de saleté, les textures d'avant) ou la seconde.
    pub fn images(&self, first: bool) -> (Vec<u8>, Vec<u8>) {
        self.shown[usize::from(!first)].0.clone()
    }

    /// Les recettes haute définition (haut, bas) des écrans de [`Self::images`] (13.5).
    pub fn hd_images(&self, first: bool) -> crate::hd::Recipes {
        self.shown[usize::from(!first)].1.clone()
    }

    /// Les deux images ; `from_before` : la première avec la 2D du tour d'avant (sinon, à
    /// l'ouverture, celle du moment).
    fn paint(&mut self, from_before: bool) {
        let polish = &self.scene.polish;
        let light = self.scene.brightness();
        let fresh = self.screens.view.render(polish);
        let early = self
            .screens
            .view
            .render_stale(polish)
            .unwrap_or_else(|| fresh.clone());
        let (two_d, b) = if from_before {
            (&self.before.0, self.before.1)
        } else {
            (&self.screens.screens, light)
        };
        let (early_bottom, early_hd) = two_d.bottom_image(b, &early);
        let (fresh_bottom, fresh_hd) = self.screens.screens.bottom_image(light, &fresh);
        self.shown = [
            ((two_d.top_image(b), early_bottom), [None, early_hd]),
            (
                (self.screens.screens.top_image(light), fresh_bottom),
                [None, fresh_hd],
            ),
        ];
    }

    /// La fin : tout propre ?, la durée (0 sinon), le rang et le gain de la ligne, les chiffons.
    fn outcome(&self) -> BrushOutcome {
        let polish = &self.scene.polish;
        let clean = polish.segments.all_clean();
        let seconds = match (clean, self.clean_frames) {
            (true, Some(f)) => hadron_assets::brush_seconds_from_frames(f),
            _ => 0,
        };
        let (rank, gain) = hadron_assets::brush_result(&self.line, clean, seconds);
        BrushOutcome {
            rank,
            gain,
            cloths: polish.counts,
            wear: polish.wear,
        }
    }
}
