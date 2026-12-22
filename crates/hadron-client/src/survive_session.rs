//! La survie dans la boucle du client (12.5, S3, EXP-073) : `UpperLoopB` en demande 6 (l'état
//! du jeu `0x30`), ouverte par la commande `SurvivalBattle` de la porte du commissariat.
//!
//! Image : on descend dans le donjon. À chaque palier, l'écran de l'escalier : *Yes* lance le
//! combat suivant, l'abandon rend la carte avec la récompense. Une défaite rend la carte sans
//! récompense.
//!
//! En vrai : comme l'arcade, cette séance ne joue pas les combats elle-même. Elle tient le fil
//! (`hadron_sim::survive::Series` : la file tirée à l'entrée, les victoires) et dit à la boucle
//! quel adversaire vient ([`SurviveTour::Fight`]) ; la boucle monte une séance de combat
//! ordinaire réglée pour la survie (`FreeBattleSession::set_survive`) et lui rend son issue
//! ([`SurviveSession::fight_done`]).

use std::sync::Arc;

use hadron_assets::SurviveTables;
use hadron_rom::Rom;
use hadron_sim::Rand;
use hadron_sim::adventure::Pad;
use hadron_sim::survive::{Outcome, Series};

use crate::stairs_scene::{StairsArtSet, StairsScene};

/// Ce que la survie lit dans la ROM.
pub struct SurviveAssets {
    pub rom: Arc<Rom>,
    pub set: StairsArtSet,
    pub tables: SurviveTables,
    /// Les images du panneau du bas des combats de la série.
    pub hud: Arc<hadron_assets::stairs_screen::SurviveHudArt>,
}

impl SurviveAssets {
    pub fn load(rom: Arc<Rom>) -> anyhow::Result<Self> {
        Ok(Self {
            set: StairsArtSet::load(&rom)?,
            tables: SurviveTables::load(&rom)?,
            hud: Arc::new(hadron_assets::stairs_screen::load_survive_hud_art(&rom)?),
            rom,
        })
    }
}

/// Ce qu'un tour de la survie demande à la boucle.
pub enum SurviveTour {
    /// Le palier continue : les sons communs du tour.
    Running(Vec<u8>),
    /// Le combat suivant part : son adversaire (une fiche `perform/commander`).
    Fight(String),
    /// La série est finie : ce qu'elle rend.
    Done(Outcome),
}

/// La luminosité que l'écran d'avant laisse au fondu d'entrée du palier : la carte éteinte, puis
/// une scène de fin (mesuré sur les 12 paliers de `surv_ten`).
const AFTER_MAP: i32 = -16;
const AFTER_FIGHT: i32 = -17;

/// La survie ouverte.
pub struct SurviveSession {
    pub series: Series,
    /// Le dernier palier ouvert ; `closed` : il a rendu son résultat (sa dernière image, au
    /// noir, reste montrée jusqu'au combat).
    stairs: Option<Box<StairsScene>>,
    closed: bool,
    /// L'adversaire choisi à la sortie du palier : son combat part au tour suivant.
    next: Option<String>,
    /// Aucun combat joué encore (le premier palier suit la carte).
    first: bool,
    /// La table de saleté à part de la série (mode de jeu 2) : une copie de la partie où ses
    /// combats écrivent la saleté de nos pièces ; `None` tant qu'aucun n'a fini (le premier
    /// part de pièces propres).
    pub dirt: Option<Vec<u8>>,
    /// La jauge de Fusion pure de la série (0 à 256), pleine à l'entrée
    /// (`GameModeSetupStartState`, mode 2 : `ModeRatingSet(0x100)`).
    pub gauge: i32,
}

impl SurviveSession {
    /// `UpperLoopInitFromRequest`, demande 6 : la file tirée dans le générateur commun `rand`.
    pub fn open(rand: &mut Rand) -> Self {
        Self {
            series: Series::new(rand),
            stairs: None,
            closed: false,
            next: None,
            first: true,
            dirt: None,
            gauge: 0x100,
        }
    }

    /// Un combat de la série vient de finir (`UpperLoopAfterEndScene`, genre 2) ; `quit` :
    /// quitté par *Quit* (de l'écran d'avant-combat ou du menu de pause), sans combat perdu.
    pub fn fight_done(&mut self, won: bool, quit: bool) {
        self.first = false;
        if quit {
            self.series.quit();
        } else {
            self.series.fight_done(won);
        }
    }

    /// Un tour, de `frames` images, hors des combats (que la boucle joue).
    pub fn tour(
        &mut self,
        assets: &SurviveAssets,
        pad: &mut Pad,
        frames: i32,
        rand: &mut Rand,
    ) -> SurviveTour {
        if self.series.defeated {
            return SurviveTour::Done(self.series.outcome(&assets.tables.rewards));
        }
        if let Some(name) = self.next.take() {
            return SurviveTour::Fight(name);
        }
        // `UpperLoopStateSeriesStairs` : le palier, ouvert sur les victoires.
        if std::mem::take(&mut self.closed) {
            self.stairs = None;
        }
        let (wins, first) = (self.series.wins, self.first);
        let stairs = self.stairs.get_or_insert_with(|| {
            let from = if first { AFTER_MAP } else { AFTER_FIGHT };
            Box::new(StairsScene::new(
                &assets.set,
                wins,
                &assets.tables.rewards,
                from,
            ))
        });
        let result = stairs.tour(&assets.set, pad, frames);
        let sounds = stairs.screen.sounds.clone();
        match result {
            None => SurviveTour::Running(sounds),
            // Le combat : l'adversaire choisi (`SurviveLoadFoeSheet`, un chef tiré à 2 dans le
            // générateur commun).
            Some(hadron_sim::stairs::result::FIGHT) => {
                self.closed = true;
                let foe = self.series.next_foe(rand);
                self.next = Some(assets.tables.name(foe).to_owned());
                SurviveTour::Running(sounds)
            }
            Some(_) => {
                self.closed = true;
                SurviveTour::Done(self.series.outcome(&assets.tables.rewards))
            }
        }
    }

    /// Un combat part-il au prochain tour ? Son adversaire.
    pub fn fight_due(&self) -> Option<&str> {
        self.next.as_deref()
    }

    /// Le stylet du prochain tour : posé à ce tour en ce point de l'écran du bas, ou tenu.
    pub fn touch(&mut self, landed: Option<(i32, i32)>, held: bool) {
        if let Some(stairs) = self.stairs.as_mut() {
            (stairs.screen.touch_down, stairs.screen.touch_held) = (landed, held);
        }
    }

    /// Le palier au large (13.6) et ce que montre son HUD ; `None` avant le premier.
    pub fn wide_shots(&self) -> Option<crate::garage_scene::Shots> {
        self.stairs.as_ref().map(|s| s.wide_shots())
    }

    pub fn hud_values(&self, assets: &SurviveAssets) -> Option<crate::garage_hud::GarageHudValues> {
        (self.stairs.as_ref()).map(|s| s.hud_values(&assets.set, &assets.tables.rewards))
    }

    /// Les deux écrans (haut, bas), RGBA : ceux du dernier palier ; `None` avant le premier.
    pub fn images(&self) -> Option<(Vec<u8>, Vec<u8>)> {
        self.stairs.as_ref().map(|s| s.images())
    }
}
