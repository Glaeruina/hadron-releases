//! Les démos de combat de l'écran-titre dans le client (EXP-068, partie f-e).
//!
//! Image : un magnétoscope. Le combat de la démo est prêt dès le lancement (ADR-0008) ; quand
//! l'écran-titre attend trop, on en fait une copie neuve et on la joue avec la cassette des
//! touches enregistrées (`Replay`). Les vraies touches du joueur ne pilotent rien : A, B, Start
//! ou le stylet arrêtent seulement la cassette.

use hadron_assets::{Demo, Replay};
use hadron_rom::Rom;
use hadron_sim::Buttons;
use hadron_sim::bout::Phase;
use hadron_sim::training::Training;

use crate::software::SoftwareScene;

/// Une démo prête : son combat ouvert, sa scène de dessin, ses touches enregistrées.
#[derive(Clone)]
pub struct DemoAssets {
    training: Training,
    scene: SoftwareScene,
    replay: Replay,
    /// Notre équipement et l'arène (son adversaire) : les pupitres du son du combat.
    pub ours: hadron_assets::Loadout,
    pub venue: hadron_assets::Venue,
    /// Un film de Notes : la 3D d'un tour arrive une image avant sa 2D, comme à l'entraînement du
    /// Garage (dans les démos de l'écran-titre, en même temps) `[CRA][CONFIRMÉ EXP-074 :
    /// notes_movies, notes_soulboost]`.
    early_3d: bool,
}

impl DemoAssets {
    /// Les deux démos de combat de la table (`g_demoTable`, rangs 0 et 1).
    pub fn load_all(rom: &Rom) -> anyhow::Result<Vec<Self>> {
        (0..hadron_assets::DEMO_COUNT)
            .map(|rank| Self::load(rom, rank))
            .collect()
    }

    /// La démo de rang `rank`, comme la prépare le juge des captures (`demo_frames.rs`).
    pub fn load(rom: &Rom, rank: usize) -> anyhow::Result<Self> {
        Self::of(rom, Demo::load(rom, rank)?, false)
    }

    /// Le film de combo `n` (1 à 22) de Notes.
    pub fn combo(rom: &Rom, n: usize) -> anyhow::Result<Self> {
        Self::of(rom, Demo::combo(rom, n)?, true)
    }

    fn of(rom: &Rom, demo: Demo, early_3d: bool) -> anyhow::Result<Self> {
        let replay = Replay::load(rom, &demo.line.replay)?;
        let training = demo.start(rom)?;
        let mut scene = SoftwareScene::load(rom, &demo.venue, &demo.ours)?;
        if !demo.line.no_icon {
            scene.show_to_start(hadron_assets::load_to_start(rom)?);
        }
        Ok(Self {
            training,
            scene,
            replay,
            ours: demo.ours,
            venue: demo.venue,
            early_3d,
        })
    }
}

/// Comment une démo finit (`UpperLoopB` rend à `Main`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DemoEnd {
    /// Le temps de la ligne écoulé (résultat `0xC`) : `Main` voit 3, le film d'ouverture rejoue
    /// avant le titre.
    Played,
    /// Coupée par une vraie touche (résultat `0xB`) : le titre revient sans le film.
    Stopped,
}

/// Une démo qui joue, un tour toutes les deux images.
pub struct DemoSession {
    pub training: Training,
    scene: SoftwareScene,
    replay: Replay,
    /// Les tours joués.
    pub tour: usize,
    /// Les deux images montrées (chacune : haut, bas) : celles du tour d'avant, que l'on montre
    /// un tour après les avoir dessinées (la seconde attend le registre du tour suivant).
    shown: Option<[(Vec<u8>, Vec<u8>); 2]>,
    /// Les écrans du dernier tour joué, pas encore montrés : sa 3D sur la 2D d'avant, puis le tour
    /// entier.
    pending: Option<[(Vec<u8>, Vec<u8>); 2]>,
    /// Les recettes haute définition des écrans du haut montrés et en attente (13.5).
    shown_hd: crate::hd::Recipes,
    pending_hd: crate::hd::Recipes,
    /// Le HUD « un seul écran » montré et celui du dernier tour joué (13.6).
    shown_hud: Option<crate::hud_wide::HudValues>,
    pending_hud: Option<crate::hud_wide::HudValues>,
    early_3d: bool,
}

impl DemoSession {
    /// Une copie neuve de la démo `assets`.
    pub fn new(assets: &DemoAssets) -> Self {
        Self {
            training: assets.training.clone(),
            scene: assets.scene.clone(),
            replay: assets.replay.clone(),
            tour: 0,
            shown: None,
            pending: None,
            shown_hd: Default::default(),
            pending_hd: Default::default(),
            shown_hud: None,
            pending_hud: None,
            early_3d: assets.early_3d,
        }
    }

    /// Un tour du combat, comme le juge des captures : le pas, le dessin, puis la lecture des
    /// touches enregistrées ; `live` : les vraies touches tenues et le vrai stylet à la fin du
    /// tour, que le tour suivant regarde (`PadReplayLiveButtons`). Rend la fin de la démo.
    pub fn tour(&mut self, live: Buttons, touching: bool) -> Option<DemoEnd> {
        let before = self.training.clone();
        self.training.tick();
        // Les images du tour d'avant : la 2D avec sa 3D `[CRA][CONFIRMÉ EXP-068]` ; à la seconde,
        // le bas porte déjà le registre que ce tour vient d'écrire (`bottom_before_next`). Un
        // tour de retard à l'écran (33 ms), pour pouvoir la montrer juste.
        if let Some([early, whole]) = self.pending.take() {
            let bottom = self.scene.bottom_before_next(&self.training);
            let second = (whole.0.clone(), bottom.unwrap_or_else(|| whole.1.clone()));
            // (Au premier tour, l'écran du bas n'a encore jamais été dessiné.)
            let early_shown = self.early_3d && !early.1.is_empty();
            let first = if early_shown { early } else { whole };
            self.shown = Some([first, second]);
            let [early_hd, whole_hd] = std::mem::take(&mut self.pending_hd);
            let first_hd = if early_shown {
                early_hd
            } else {
                whole_hd.clone()
            };
            self.shown_hd = [first_hd, whole_hd];
            self.shown_hud = self.pending_hud.take();
        }
        let list = self.scene.draw_list_with(&self.training, None);
        let (screens, recipes) =
            (self.scene).two_screens_shots(&list, &before, &self.training, None);
        (self.pending, self.pending_hd) = (Some(screens), recipes);
        self.pending_hud = self.scene.hud();
        let (held, touched) = self.replay.turn_input(self.tour);
        self.training.read_input(held, touched);
        self.tour += 1;
        // Le stylet compte après 5 enregistrements rejoués : au tour k, 2k sont lus (`[CRA][code
        // lu]` : `PadReplayLiveTouchPressed`).
        let stop = Buttons::A | Buttons::B | Buttons::START;
        self.training.demo_live = (live & stop).bits() != 0 || (touching && 2 * self.tour >= 5);
        match self.training.bout.phase {
            Phase::Left { result: 0xB } => Some(DemoEnd::Stopped),
            Phase::Left { .. } => Some(DemoEnd::Played),
            // (Un KO rendrait le titre comme une démo coupée. Sans effet : une démo ne varie
            // pas, sa graine (`+0x10` de sa ligne), ses touches et l'IA fixées, et les deux
            // finissent au temps, juge `demo_flow::the_title_wait_plays_the_demos_in_the_order_of_main`.)
            Phase::Over(_) => Some(DemoEnd::Stopped),
            _ => None,
        }
    }

    /// Les chiffres du HUD « un seul écran » de l'image montrée (13.6) ; au premier tour, encore
    /// noir, une feuille vide (l'écran du haut seul).
    pub fn hud(&self) -> Option<crate::hud_wide::HudValues> {
        let hud = self.shown_hud.as_ref().or(self.pending_hud.as_ref())?;
        Some(crate::hud_wide::HudValues {
            demo: true,
            ..hud.clone()
        })
    }

    /// Les deux écrans (RGBA, 256 × 192) à la première image du tour (`first`) ou à la seconde.
    /// Les recettes haute définition (haut, bas) des écrans de [`Self::images`] (13.5).
    pub fn hd_images(&self, first: bool) -> crate::hd::Recipes {
        [self.shown_hd[usize::from(!first)].clone(), None]
    }

    pub fn images(&self, first: bool) -> (Vec<u8>, Vec<u8>) {
        let shown = self.shown.as_ref().map(|s| s[usize::from(!first)].clone());
        shown.unwrap_or_else(|| {
            let mut black = vec![0; 256 * 192 * 4];
            black.iter_mut().skip(3).step_by(4).for_each(|a| *a = 0xFF);
            (black.clone(), black)
        })
    }
}
