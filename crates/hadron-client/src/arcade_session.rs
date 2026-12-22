//! L'arcade dans la boucle du client (12.5, A3, EXP-073) : `ArcadeModeRun` (l'état du jeu `0xC`),
//! ouverte par la commande `ArcadeRun` d'une borne de la salle d'arcade.
//!
//! Image : on s'assoit à la borne. D'abord l'écran du choix du parcours ; B rend la carte (le
//! résultat vaut 0), *Yes* lance la série : cinq combats à la chaîne, chacun avec son ticket de
//! score ; une défaite arrête tout (−1) ; cinq victoires mènent au classement et à ses trophées
//! (le n° du parcours + 1).
//!
//! En vrai : cette séance ne joue pas les combats elle-même. Elle tient le fil (`S`, la fiche de
//! la série) et dit à la boucle quel adversaire vient ([`ArcadeTour::Fight`]) ; la boucle monte
//! alors une séance de combat ordinaire réglée pour l'arcade
//! (`FreeBattleSession::set_arcade`) et lui rend son issue ([`ArcadeSession::fight_done`]).

use std::sync::Arc;

use hadron_rom::Rom;
use hadron_sim::adventure::Pad;
use hadron_sim::arcade::{FightScore, Session, Trophy};

use crate::arcade_scene::{ArcadeArtSet, ArcadeResultsScene, ArcadeSelectScene};

/// Ce que l'arcade lit dans la ROM.
pub struct ArcadeAssets {
    pub rom: Arc<Rom>,
    pub set: Arc<ArcadeArtSet>,
}

impl ArcadeAssets {
    pub fn load(rom: Arc<Rom>) -> anyhow::Result<Self> {
        Ok(Self {
            set: Arc::new(ArcadeArtSet::load(&rom)?),
            rom,
        })
    }
}

/// Ce qu'un tour de l'arcade demande à la boucle.
pub enum ArcadeTour {
    /// L'arcade continue : les sons communs du tour.
    Running(Vec<u8>),
    /// Le combat suivant de la série part : son adversaire (une fiche `perform/commander`).
    Fight(String),
    /// L'arcade est finie : son résultat (0 : sortie sans jouer ; −1 : série perdue ou
    /// quittée ; sinon le n° du parcours + 1).
    Done(i32),
}

/// L'arcade ouverte.
pub struct ArcadeSession {
    select: ArcadeSelectScene,
    /// Le premier tour de l'écran : il compte les images de son chargement.
    first: bool,
    /// La série, une fois le parcours confirmé (la fiche `S`) ; `over` : un combat perdu ou
    /// quitté l'a finie.
    series: Option<Session>,
    over: bool,
    /// Les trophées acquis de chaque parcours, lus dans la partie à l'ouverture.
    flags: [u8; 10],
    /// Le classement, après cinq victoires.
    ranking: Option<Box<ArcadeResultsScene>>,
    /// La table de saleté à part de l'arcade (mode de jeu 2) : une copie de la partie où les
    /// combats de la série écrivent la saleté de nos pièces, au lieu de la partie ; `None` tant
    /// qu'aucun combat n'a fini (le premier part de pièces propres).
    pub dirt: Option<Vec<u8>>,
    /// La jauge de Fusion pure de la série (mode de jeu 2, 0 à 256) : pleine à l'ouverture
    /// (`GameModeSetupStartState` : `ModeRatingSet(0x100)`), puis celle que chaque combat laisse
    /// (sa jauge de fin, gain 0 de `sys_arcade`) `[CRA][code lu ; CONFIRMÉ EXP-074 :
    /// arcade_fusion]`.
    pub gauge: i32,
    /// La série vient de finir (`UpperLoopB` rend la main : sa musique dépilée), pas encore lu
    /// par la boucle.
    series_left: bool,
}

impl ArcadeSession {
    /// `ArcadeModeRun`, son début : le choix du parcours ouvert d'après la partie `block` (les
    /// parcours ouverts, leurs records, leurs trophées acquis).
    pub fn open(assets: &ArcadeAssets, block: &[u8]) -> Self {
        let count = hadron_sim::arcade::open_courses(hadron_assets::arcade_flags(block));
        let best = std::array::from_fn(|n| {
            let at = hadron_assets::ARCADE_BEST_SCORES + 4 * n;
            i32::from_le_bytes([block[at], block[at + 1], block[at + 2], block[at + 3]])
        });
        let flags = hadron_assets::arcade_course_flags(block);
        Self {
            select: ArcadeSelectScene::new(&assets.set, count, best, flags),
            first: true,
            series: None,
            over: false,
            flags,
            ranking: None,
            dirt: None,
            gauge: 0x100,
            series_left: false,
        }
    }

    /// La série en cours et les trophées déjà acquis de son parcours : ce qu'un combat d'arcade
    /// reçoit (`FreeBattleSession::set_arcade`).
    pub fn series(&self) -> Option<(&Session, u8)> {
        let s = self.series.as_ref()?;
        Some((s, self.flags[s.course]))
    }

    /// La série a-t-elle fini à ce tour (une seule réponse vraie) ? La boucle dépile alors la
    /// musique, comme la sortie d'`UpperLoopB`.
    pub fn take_series_left(&mut self) -> bool {
        std::mem::take(&mut self.series_left)
    }

    /// Un combat de la série vient de finir (`ArcadeEndPanelComputeScore`, puis
    /// `UpperLoopAfterEndScene`, genre 5) : son score rangé, ses pièces ajoutées s'il est gagné ;
    /// perdu ou quitté (`score` absent : aucun verdict), la série est finie.
    pub fn fight_done(&mut self, won: bool, score: Option<FightScore>, loadout: &[String; 5]) {
        let Some(series) = self.series.as_mut() else {
            return;
        };
        if let Some(score) = score {
            series.record_fight(won, score.score, loadout);
        }
        self.over |= !won;
    }

    /// Un tour, de `frames` images, hors des combats (que la boucle joue).
    pub fn tour(&mut self, assets: &ArcadeAssets, pad: &mut Pad, frames: i32) -> ArcadeTour {
        // Le classement (`ArcadeResultsRun` en mode 3) ; A sur le dernier trophée le quitte.
        if let Some(ranking) = self.ranking.as_mut() {
            let last = ranking
                .tour(&assets.rom, &assets.set, pad)
                .unwrap_or_else(|e| {
                    eprintln!("classement de l'arcade : {e:#}");
                    true
                });
            if !last {
                return ArcadeTour::Running(ranking.screen.sounds.clone());
            }
            let course = ranking.screen.session.course;
            return ArcadeTour::Done(hadron_sim::arcade::run_result(course, true));
        }
        // La série : le combat suivant, le classement après le cinquième, ou la fin.
        if let Some(series) = self.series.as_ref() {
            if self.over {
                self.series_left = true;
                return ArcadeTour::Done(hadron_sim::arcade::run_result(series.course, false));
            }
            let sheet = &assets.set.courses[series.course];
            if let Some(name) = sheet.commander_names().get(series.fought) {
                return ArcadeTour::Fight(name.clone());
            }
            self.ranking = Some(Box::new(ArcadeResultsScene::ranking(
                &assets.set,
                series,
                self.flags[series.course],
            )));
            self.series_left = true;
            return self.tour(assets, pad, frames);
        }
        // Le choix du parcours.
        let frames = if std::mem::take(&mut self.first) {
            hadron_sim::arcade_screen::LOAD_FRAMES
        } else {
            frames
        };
        let last = self.select.tour(&assets.set, pad, frames);
        let select = &self.select.screen.select;
        let sounds = select.sounds.clone();
        if !last {
            return ArcadeTour::Running(sounds);
        }
        if !select.confirmed {
            return ArcadeTour::Done(0);
        }
        // *Yes* : la série part sur le parcours visé (`S + 0`) ; son premier combat au tour
        // suivant.
        self.series = Some(Session::new(select.cursor.max(0) as usize));
        ArcadeTour::Running(sounds)
    }

    /// Ce que le parcours fini écrit dans la partie `block` (`ArcadeResultsRun` en mode 3, puis
    /// `ArcadeModeRun`) : le record, les trophées remis, leur argent, les drapeaux de l'arcade.
    /// Rend les trophées remis.
    pub fn store(&self, assets: &ArcadeAssets, block: &mut [u8]) -> Vec<Trophy> {
        let Some(series) = self.series.as_ref() else {
            return Vec::new();
        };
        let sheet = &assets.set.courses[series.course];
        let total = hadron_sim::arcade::results(series).total;
        let mut flags = block[hadron_assets::ARCADE_COURSE_FLAGS + series.course];
        let got = hadron_sim::arcade::trophies(total, &sheet.thresholds, &sheet.awards, &mut flags);
        hadron_assets::store_arcade_course(block, series, total, &got);
        got
    }

    /// Les deux écrans (haut, bas), RGBA ; `None` entre deux combats (la boucle garde la
    /// dernière image du combat).
    pub fn images(&self) -> Option<(Vec<u8>, Vec<u8>)> {
        self.images_hd().map(|(images, _)| images)
    }

    /// Comme [`Self::images`], avec les recettes haute définition (le trophée, 13.5).
    pub fn images_hd(&self) -> Option<crate::garage_scene::Shots> {
        match (&self.ranking, &self.series) {
            (Some(ranking), _) => Some(ranking.images_hd()),
            // (Le parcours choisi, avant le premier combat : encore l'écran du choix.)
            (None, Some(series)) if series.fought > 0 => None,
            _ => Some((self.select.images(), [None, None])),
        }
    }

    /// Le choix du parcours ou le classement au large (13.6), et ce que montre leur HUD ; `None`
    /// entre deux combats.
    pub fn wide_shots(&self, assets: &ArcadeAssets) -> Option<crate::garage_scene::Shots> {
        match (&self.ranking, &self.series) {
            (Some(ranking), _) => Some(ranking.wide_shots(&assets.set)),
            (None, Some(series)) if series.fought > 0 => None,
            _ => Some(self.select.wide_shots(&assets.set)),
        }
    }

    pub fn hud_values(&self, assets: &ArcadeAssets) -> Option<crate::garage_hud::GarageHudValues> {
        match (&self.ranking, &self.series) {
            (Some(ranking), _) => Some(ranking.hud_values(&assets.set)),
            (None, Some(series)) if series.fought > 0 => None,
            _ => Some(self.select.hud_values(&assets.set)),
        }
    }

    /// Le choix du parcours est montré au large (`wide`), et ce que la souris y désigne, pour le
    /// prochain tour.
    pub fn follow_hud(&mut self, wide: bool, pick: Option<hadron_sim::garage::Pick>) {
        let select = &mut self.select.screen.select;
        (select.wide, select.picked) = (wide, pick.filter(|_| wide));
    }

    /// Le classement vient de remettre un trophée à ce tour (son modèle est lu dans la ROM :
    /// la console s'y fige quatre images, un défaut que le client n'imite pas ; un juge s'y
    /// recale).
    pub fn trophy_loaded(&self) -> bool {
        self.ranking
            .as_ref()
            .is_some_and(|r| r.screen.new_model.is_some())
    }

    /// Le classement est-il ouvert ?
    pub fn ranking_open(&self) -> bool {
        self.ranking.is_some()
    }
}
