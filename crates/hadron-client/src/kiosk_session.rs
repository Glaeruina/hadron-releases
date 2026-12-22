//! Le combat libre de la borne dans la boucle du client (12.5, L3d, EXP-073) : `UpperLoopB` en
//! demande `0xB` (l'état du jeu `0x2F`), ouvert par la commande `StartRequest11` de la borne de
//! la salle d'arcade.
//!
//! Image : une salle d'entraînement à trois pièces. Le vestibule (le choix de l'arène), l'atelier
//! (l'écran FREE BATTLE, où l'on règle le Robo d'en face), le ring (le combat, sans arbitre). On
//! passe de l'une à l'autre : l'atelier ramène au vestibule par EXIT, le ring ramène à l'atelier
//! ou au vestibule par son menu de pause, et *Quit* rend la carte.
//!
//! En vrai : les trois états d'`UpperLoopB` (6, `0x12`, `0xE`). Les deux écrans sont les scènes
//! déjà jugées ([`ArenaSelectScene`], [`FreeSetupScene`]) ; le combat se monte sans fiche de
//! commandant ([`hadron_assets::start_kiosk_fight`]) et se joue comme l'essai de tir du Garage
//! ([`TrialSession`]) : pas de lancement depuis le cube, pas de scène de fin. **Le générateur du
//! jeu passe d'un écran à l'autre puis au combat**, sans graine propre.

use std::sync::Arc;

use anyhow::Context;
use hadron_assets::{BattleRules, KioskFight, Loadout};
use hadron_formats::GameBlock;
use hadron_rom::Rom;
use hadron_sim::adventure::Pad;
use hadron_sim::bout::Phase;
use hadron_sim::free_setup::{FreeSetup, Settings};
use hadron_sim::garage::{Parts, Touch};
use hadron_sim::sound::SoundRequest;
use hadron_sim::{Buttons, Rand};

use crate::arena_select_scene::{ArenaSelectArtSet, ArenaSelectScene};
use crate::free_setup_scene::{FreeSetupArtSet, FreeSetupScene};
use crate::software::SoftwareScene;
use crate::test_fire_scene::TrialSession;

/// Ce que le menu de pause du combat rend (`Phase::Left`) : *Quit* (la carte), *Back to Stage
/// Selection*, *Back to Customization* (les phases 9, 10 et 11 de l'arbitre, moins 1)
/// `[CRA][CONFIRMÉ EXP-073 : juge kiosk::]`.
const LEFT_QUIT: i32 = 8;
const LEFT_TO_ARENAS: i32 = 9;

/// La pièce où l'on est.
enum Room {
    Arenas(Box<ArenaSelectScene>),
    Setup(Box<FreeSetupScene>),
    Fight(Box<TrialSession>),
}

/// La pièce où l'on entre au prochain tour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Door {
    Arenas,
    Setup,
    Fight,
}

/// Le combat libre de la borne, ouvert.
pub struct KioskSession {
    rom: Arc<Rom>,
    /// La partie à l'entrée : les arènes possédées.
    game: GameBlock,
    arena_set: ArenaSelectArtSet,
    setup_set: FreeSetupArtSet,
    parts: Parts,
    rules: BattleRules,
    /// Les touches et la caméra du joueur (`hadron_assets::battle_options`).
    options: (hadron_sim::KeyConfig, bool),
    /// La pièce montrée (la dernière, éteinte, jusqu'au premier tour de la suivante) ; `None`
    /// avant le premier tour.
    room: Option<Room>,
    pub next: Option<Door>,
    /// L'arène choisie (une fiche `perform/stage`).
    pub stage: String,
    /// Nos pièces et celles du CPU (la ligne de chaque catalogue), et les réglages gardés d'un
    /// passage dans l'atelier au suivant.
    pub mine: [usize; 5],
    pub cpu: [usize; 5],
    pub kept: Option<Settings>,
    /// Les sons du dernier tour.
    pub sounds: Vec<SoundRequest>,
    /// Les deux Robos (nous, le CPU) et l'arène du combat en cours, pour leurs pupitres de son.
    pub fighting: Option<([Loadout; 2], String)>,
    /// Le compteur d'`OS_GetTick` (bas 32 bits) à ce tour, posé par `Adventure` : la graine que
    /// le générateur reçoit à la sortie de chaque combat.
    pub tick: u32,
    /// Essai : les graines posées après les combats suivants, à la place du compteur (un juge y
    /// met celles d'un relevé : le compteur de la console n'est pas imitable au cycle près).
    pub reseeds: std::collections::VecDeque<u32>,
    /// Le HUD du Garage au large sur les listes de pièces (13.6) : choisi ; et ce que la souris y
    /// désigne, pris au tour.
    pub garage_hud: bool,
    pub garage_pick: Option<hadron_sim::garage::Pick>,
}

/// Les fiches des cinq pièces aux lignes `lines` des catalogues.
fn loadout_of(parts: &Parts, lines: [usize; 5]) -> Loadout {
    let file = |slot: usize| parts.catalogs[slot].lines[lines[slot]].file.clone();
    Loadout {
        body: file(0),
        gun: file(1),
        bomb: file(2),
        pod: file(3),
        legs: file(4),
    }
}

impl KioskSession {
    /// `UpperLoopInitFromRequest`, demande `0xB` : ce que les deux écrans lisent pour la partie
    /// de `save`. Le vestibule s'ouvre au premier tour.
    pub fn open(rom: Arc<Rom>, save: &hadron_formats::Save) -> anyhow::Result<Self> {
        let game = save.game.clone().context("pas de partie")?;
        let saved = hadron_assets::read_saved_game(&rom, save)?;
        let parts = hadron_assets::garage_parts(&rom, &game, &saved.loadout)?;
        let arenas = hadron_assets::load_arena_select(&rom, &game);
        Ok(Self {
            arena_set: ArenaSelectArtSet::load(&rom, &arenas)?,
            setup_set: FreeSetupArtSet::load(&rom, save)?,
            rules: hadron_assets::load_battle_rules(&rom, hadron_assets::KIOSK_RULES)?,
            options: hadron_assets::battle_options(&rom, save.system.as_ref())?,
            // Au premier passage dans l'atelier, le CPU porte notre Robo.
            mine: parts.equipped,
            cpu: parts.equipped,
            kept: None,
            parts,
            rom,
            game,
            room: None,
            next: Some(Door::Arenas),
            stage: String::new(),
            sounds: Vec::new(),
            fighting: None,
            tick: 0,
            reseeds: Default::default(),
            garage_hud: false,
            garage_pick: None,
        })
    }

    /// Entre dans la pièce `door` ; le combat part du générateur `rand` tel qu'il est.
    fn enter(&mut self, door: Door, rand: &Rand) -> anyhow::Result<()> {
        self.fighting = None;
        self.room = Some(match door {
            Door::Arenas => Room::Arenas(Box::new(ArenaSelectScene::new(
                &self.arena_set,
                hadron_assets::load_arena_select(&self.rom, &self.game),
            ))),
            Door::Setup => Room::Setup(Box::new(FreeSetupScene::new(
                &self.setup_set,
                FreeSetup::new(self.parts.clone(), self.mine, self.cpu, self.kept),
            ))),
            Door::Fight => {
                let ours = loadout_of(&self.parts, self.mine);
                let cpu = loadout_of(&self.parts, self.cpu);
                let sheet = self.kept.unwrap_or_default().ai_sheet();
                let fight = KioskFight {
                    stage: &self.stage,
                    ours: &ours,
                    cpu: &cpu,
                    ai_sheet: &sheet,
                    unlocked: self.game.game_var(0x1B) == 2,
                    kept: hadron_assets::fusion_gauge(&self.game.to_bytes()),
                };
                let mut training =
                    hadron_assets::start_kiosk_fight(&self.rom, &fight, &self.rules, rand.state())?;
                training.set_options(self.options.0, self.options.1);
                let venue = hadron_assets::kiosk_venue(&self.rom, &self.stage, &cpu, &sheet)?;
                let mut scene = SoftwareScene::load(&self.rom, &venue, &ours)?;
                scene.set_real_fight();
                // Le tableau à quatre lignes du menu de pause (la mise en page du mode 7).
                scene
                    .set_pause_layout(hadron_sim::pause::layout_of_mode(hadron_assets::KIOSK_MODE));
                // `UpperLoopSeed` : la musique empilée ; `FightFlowStepInit` : le jeu de sons du
                // combat (`Adventure` y branche les pupitres, `Self::fighting`).
                self.sounds.push(SoundRequest::BgmPush);
                self.sounds.push(SoundRequest::SetLoad(3));
                self.fighting = Some(([ours, cpu], self.stage.clone()));
                Room::Fight(Box::new(TrialSession::with(training, scene)))
            }
        });
        Ok(())
    }

    /// Pose le compteur de temps du tour qui vient (la graine d'après-combat).
    pub fn at_tick(&mut self, tick: u32) -> &mut Self {
        self.tick = tick;
        self
    }

    /// Un tour de `frames` images : la manette `pad` et le stylet `touch` pour les deux écrans,
    /// les touches tenues `held` pour le combat. Vrai quand la borne rend la carte.
    pub fn tour(
        &mut self,
        pad: &mut Pad,
        touch: Touch,
        held: Buttons,
        frames: i32,
        rand: &mut Rand,
    ) -> anyhow::Result<bool> {
        self.sounds.clear();
        let pick = self.garage_pick.take();
        if let Some(door) = self.next.take() {
            self.enter(door, rand)?;
        }
        match self.room.as_mut().context("aucune pièce ouverte")? {
            // `UpperLoopStatePrebattleMenu` (état 6) : 1 une arène choisie, 2 la sortie.
            Room::Arenas(scene) => {
                scene.screen.touch = touch;
                let hud = self.garage_hud;
                (scene.screen.wide, scene.screen.picked) = (hud, pick.filter(|_| hud));
                let result = scene.tour(&self.arena_set, pad, frames, rand);
                self.sounds.extend_from_slice(&scene.screen.sounds);
                match result {
                    None => {}
                    Some(1) => {
                        self.stage = scene.screen.chosen.clone().context("arène choisie")?;
                        self.next = Some(Door::Setup);
                    }
                    Some(_) => return Ok(true),
                }
            }
            // `UpperLoopStateRivalPick` (état `0x12`) : 1 START, 2 EXIT ; les pièces et les
            // réglages sont rendus dans les deux cas.
            Room::Setup(scene) => {
                scene.screen.touch = touch;
                let hud = self.garage_hud && scene.list_session().is_none_or(|s| s.hud_ready());
                (scene.screen.whole_list, scene.screen.picked) = (hud, pick.filter(|_| hud));
                let result = scene.tour(&mut self.setup_set, pad, frames, rand)?;
                let s = &scene.screen;
                self.sounds.extend_from_slice(&s.sounds);
                if let Some(result) = result {
                    (self.cpu, self.mine, self.kept) =
                        (s.loadouts[0], s.loadouts[1], Some(s.settings));
                    self.next = Some(if result == 1 {
                        Door::Fight
                    } else {
                        Door::Arenas
                    });
                }
            }
            // Les états `0xE` et `0xF` : le combat, quitté par son menu de pause seulement.
            Room::Fight(fight) => {
                let left = fight.tour(held);
                self.sounds.extend_from_slice(&fight.training.sounds);
                if left {
                    // Le retour de `BattleFlowLoop` : tout s'arrête, le jeu de sons des écrans,
                    // la musique dépilée `[CRA][CONFIRMÉ EXP-073 : relevé du son de free_custom]`.
                    self.sounds.push(SoundRequest::StopEverything);
                    self.sounds.push(SoundRequest::SetLoad(2));
                    self.sounds
                        .push(SoundRequest::Music(hadron_sim::sound::Music::Resume));
                    // Au retour de `BattleFlowLoop`, `UpperLoopSeed` resème le générateur avec le
                    // compteur de temps (`RandSeed(ReadTickCounter())`), comme après un combat
                    // de l'histoire `[CRA][CONFIRMÉ EXP-073 : free.log, lignes RN d'après-combat]`.
                    let seed = self.reseeds.pop_front().unwrap_or(self.tick);
                    *rand = Rand::from_seed(seed);
                    match fight.training.bout.phase {
                        Phase::Left { result: LEFT_QUIT } => return Ok(true),
                        Phase::Left {
                            result: LEFT_TO_ARENAS,
                        } => self.next = Some(Door::Arenas),
                        _ => self.next = Some(Door::Setup),
                    }
                }
            }
        }
        Ok(false)
    }

    /// Le combat en cours, pour les juges.
    pub fn training(&self) -> Option<&hadron_sim::training::Training> {
        match self.room.as_ref()? {
            Room::Fight(fight) => Some(&fight.training),
            _ => None,
        }
    }

    /// La liste de pièces ouverte et ce qu'elle lit (le HUD au large, 13.6).
    pub fn garage_shown(
        &self,
    ) -> Option<(
        &crate::garage_scene::GarageSession,
        &crate::garage_scene::GarageAssets,
    )> {
        match self.room.as_ref()? {
            Room::Setup(scene) => Some((scene.list_session()?, &self.setup_set.garage)),
            _ => None,
        }
    }

    /// L'écran FREE BATTLE ou sa liste au large, sous leur HUD (13.6).
    pub fn wide_shots(&self, first: bool) -> Option<crate::garage_scene::Shots> {
        match self.room.as_ref()? {
            Room::Arenas(scene) => Some(scene.wide_shots()),
            Room::Setup(scene) => scene.wide_shots(first),
            _ => None,
        }
    }

    /// Ce que montre ce HUD.
    pub fn garage_hud(&self) -> Option<crate::garage_hud::GarageHudValues> {
        match self.room.as_ref()? {
            Room::Arenas(scene) => Some(scene.hud_values(&self.arena_set)),
            Room::Setup(scene) => scene.hud_values(&self.setup_set),
            _ => None,
        }
    }

    /// Les chiffres du HUD du combat en cours (13.5).
    pub fn fighting(&self) -> bool {
        matches!(self.room, Some(Room::Fight(_)))
    }

    pub fn hud(&self) -> Option<crate::hud_wide::HudValues> {
        match self.room.as_ref()? {
            Room::Fight(fight) => fight.hud(),
            _ => None,
        }
    }

    /// Nos cinq pièces et celles du CPU, telles que l'atelier les a laissées.
    pub fn our_loadout(&self) -> Loadout {
        loadout_of(&self.parts, self.mine)
    }

    pub fn cpu_loadout(&self) -> Loadout {
        loadout_of(&self.parts, self.cpu)
    }

    /// Range dans la partie `block` les pièces de MY ROBO, si l'atelier les a changées : les
    /// noms de la fiche d'équipement n° 0, le Robo porté (`UpperLoopStateRivalPick`, au retour
    /// de l'écran FREE BATTLE) `[CRA][CONFIRMÉ EXP-073 : photos de la partie de free_mine,
    /// `leg001` devenu `leg006` entre les images 1 000 et 1 250]`. Vrai si elles ont changé.
    // Écrit à la sortie de la borne et non au retour de l'écran : rien ne lit la partie entre
    // les deux (on n'enregistre pas depuis la borne) `[CRA][code lu]`.
    pub fn store(&self, block: &mut [u8]) -> bool {
        if self.mine == self.parts.equipped {
            return false;
        }
        let mut parts = self.parts.clone();
        parts.equipped = self.mine;
        hadron_assets::store_garage(block, &parts);
        true
    }

    /// Les deux écrans (haut, bas), RGBA, à la première image du tour ou à la seconde ; `None`
    /// avant le premier tour.
    pub fn images(&self, first: bool) -> Option<(Vec<u8>, Vec<u8>)> {
        self.images_hd(first).map(|(images, _)| images)
    }

    /// Comme [`Self::images`], avec les recettes haute définition (le combat, 13.5).
    pub fn images_hd(&self, first: bool) -> Option<crate::garage_scene::Shots> {
        Some(match self.room.as_ref()? {
            Room::Arenas(scene) => scene.images_hd(first),
            Room::Setup(scene) => scene.images_hd(first),
            Room::Fight(fight) => (fight.images(first), fight.hd_images(first)),
        })
    }
}
