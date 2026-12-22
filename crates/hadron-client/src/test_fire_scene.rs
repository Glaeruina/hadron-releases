//! L'entraînement du Garage, *Test Fire*, dans le client (EXP-067, Garage, G3 partie e).
//!
//! Image : la porte du fond de la cabine d'essayage. Le Garage rend sa fiche de sortie (les
//! pièces à essayer, où revenir) ; on monte le combat de l'arène de test avec ces pièces, le
//! joueur s'y bat jusqu'à Start, puis le Garage se rouvre avec la même fiche. Le dessin est
//! celui des démos de l'écran-titre (`DemoSession`), jugé identique au jeu (EXP-068).

use hadron_assets::{Loadout, Venue};
use hadron_rom::Rom;
use hadron_sim::Buttons;
use hadron_sim::bout::Phase;
use hadron_sim::garage::{Parts, TestFireExit};
use hadron_sim::training::Training;

use crate::software::SoftwareScene;

/// Les pièces du combat : les fiches des cinq lignes du catalogue que la fiche de sortie nomme.
pub fn loadout(parts: &Parts, exit: &TestFireExit) -> Loadout {
    let file = |slot: usize| parts.catalogs[slot].lines[exit.lines[slot]].file.clone();
    Loadout {
        body: file(0),
        gun: file(1),
        bomb: file(2),
        pod: file(3),
        legs: file(4),
    }
}

/// Un entraînement qui joue, un tour toutes les deux images.
pub struct TrialSession {
    pub training: Training,
    scene: SoftwareScene,
    /// La fiche que le Garage a rendue : le Garage se rouvrira avec elle ; `None` : parti de la
    /// boutique de pièces (EXP-073), qui se rouvrira.
    pub exit: Option<TestFireExit>,
    /// Les deux images montrées (chacune : haut, bas) : celles du tour d'avant, comme
    /// `DemoSession`.
    shown: Option<[(Vec<u8>, Vec<u8>); 2]>,
    /// Les écrans du dernier tour joué, pas encore montrés : le témoin, puis le tour entier.
    pending: Option<[(Vec<u8>, Vec<u8>); 2]>,
    /// Les recettes haute définition des écrans du haut montrés et en attente (13.5).
    shown_hd: crate::hd::Recipes,
    pending_hd: crate::hd::Recipes,
    /// Les chiffres du HUD « un seul écran » montrés et en attente (13.5), au même rythme que
    /// les images .
    shown_hud: Option<crate::hud_wide::HudValues>,
    pending_hud: Option<crate::hud_wide::HudValues>,
}

impl TrialSession {
    /// Le combat monté avec les pièces `ours` (`UpperLoopC`, demande 3 : `sys_trial`).
    /// `game` : la partie, dont la saleté des pièces teinte notre Robo ; `system` : les touches et
    /// la caméra du joueur ; `exit` : la fiche du
    /// Garage à rouvrir (`None` : la boutique).
    pub fn new(
        rom: &Rom,
        ours: &Loadout,
        game: &hadron_formats::GameBlock,
        system: &hadron_formats::SystemBlock,
        exit: Option<TestFireExit>,
    ) -> anyhow::Result<Self> {
        let ours = ours.clone();
        let mut training = hadron_assets::test_fire::start(rom, &ours, Some(game))?;
        let (keys, rear) = hadron_assets::battle_options(rom, Some(system))?;
        training.set_options(keys, rear);
        let scene = SoftwareScene::load(rom, &Venue::garage(), &ours)?;
        Ok(Self {
            exit,
            ..Self::with(training, scene)
        })
    }

    /// Un combat déjà monté, joué et dessiné comme l'entraînement (le combat libre de la borne,
    /// qui s'ouvre lui aussi sans lancement : `KioskSession`).
    pub fn with(training: Training, scene: SoftwareScene) -> Self {
        Self {
            training,
            scene,
            exit: None,
            shown: None,
            pending: None,
            shown_hd: Default::default(),
            pending_hd: Default::default(),
            shown_hud: None,
            pending_hud: None,
        }
    }

    /// Un tour : le pas, le dessin, puis la manette tenue à la fin du tour (que le tour suivant
    /// lit). Vrai au tour où le combat est quitté (Start : la mise en page 5 de la pause).
    pub fn tour(&mut self, held: Buttons) -> bool {
        let before = self.training.clone();
        self.training.tick();
        // À l'entraînement, la 3D d'un tour arrive une image avant sa 2D (comme dans le vrai
        // combat, EXP-051) : la première image montre la nouvelle 3D avec la 2D d'avant (le
        // témoin de `two_screens`), la seconde le tour entier `[CRA][CONFIRMÉ EXP-067 G3 e]`.
        if let Some([mut witness, same]) = self.pending.take() {
            let bottom = self.scene.bottom_before_next(&self.training);
            let second = (same.0, bottom.unwrap_or(same.1));
            // Au premier tour, l'écran du bas n'a encore jamais été dessiné : le témoin n'en a
            // pas (image vide), il prend celui du tour.
            if witness.1.is_empty() {
                witness.1.clone_from(&second.1);
            }
            self.shown = Some([witness, second]);
            self.shown_hd = std::mem::take(&mut self.pending_hd);
            self.shown_hud = self.pending_hud.take();
        }
        let list = self.scene.draw_list_with(&self.training, None);
        let (screens, recipes) =
            (self.scene).two_screens_shots(&list, &before, &self.training, None);
        (self.pending, self.pending_hd) = (Some(screens), recipes);
        self.pending_hud = self.scene.hud();
        self.training.read_input(held, false);
        matches!(self.training.bout.phase, Phase::Left { .. })
    }

    /// Les chiffres du HUD « un seul écran » de l'image montrée (13.5).
    pub fn hud(&self) -> Option<crate::hud_wide::HudValues> {
        self.shown_hud.clone()
    }

    /// Les deux écrans (RGBA, 256 × 192) à la première image du tour (`first`) ou à la seconde ;
    /// noirs avant le premier dessin.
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
