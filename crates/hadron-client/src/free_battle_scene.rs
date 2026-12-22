//! Le combat libre de la ville du parc dans `--game` (EXP-070, 11.4).
//!
//! Image : la partie de cubes contre `boyc`. La carte rend la main avec la demande de combat ;
//! l'écran d'avant-combat (`ready_scene`) d'abord, où *Battle* lance le combat et *Quit* rend la
//! carte ; on monte le vrai combat (lancement depuis le cube, l'adversaire entier de sa fiche `cmd001` :
//! son Robo, son arène, son IA), le joueur se bat, puis la scène de fin (« VICTORY », ou
//! « TRY AGAIN? » après une défaite) ; à sa sortie, la carte reprend.
//!
//! Le combat est celui du client autonome (`setup::load_fight`, `--ai cmd001 --ai-whole`) ; le
//! lancement et les combats de la défaite sont identiques au jeu (`tests/npc_fight.rs`).
// La page *Enemy* d'entrée (mode 4), puis l'écran ; ses boutons *Garage* (mode 2, notre Robo)
// et *Enemy* (mode 3, le Robo de l'adversaire) ouvrent le Garage, qui ramène à l'écran sur
// leur bouton.
// Le son (EXP-070, relevés `npc_win`, `npc_lose`) : la page d'entrée et sa musique sont posées
// par `Adventure` ; ici, le départ de chaque combat (`push`, jeu de sons 3), la fin (tout
// s'arrête, jeu de sons 2), la pile de la scène de fin, les deux `pop` de la sortie.

use std::sync::Arc;

use anyhow::Context;
use hadron_assets::{DirtLevels, Loadout};
use hadron_rom::Rom;
use hadron_sim::Buttons;
use hadron_sim::bout::{Phase, Verdict};
use hadron_sim::sound::{Music, SoundRequest};
use hadron_sim::training::Training;
use hadron_sim::training::launch::{Launch, LaunchData};

use crate::ending::Ending;
use crate::ready_scene::{ReadyArt, ReadySession, ReadyTopArt};
use crate::setup::{Fight, Setup, load_fight};
use crate::software::SoftwareScene;

use crate::hd::Recipes;

/// Les recettes haute définition (haut, bas) des deux images d'un tour (13.5).
type TourRecipes = [Recipes; 2];

/// Celles des écrans du haut seuls (les combats : la 3D est en haut).
fn tops([first, second]: Recipes) -> TourRecipes {
    [[first, None], [second, None]]
}

/// Les images d'un tour de combat : un pas = deux images.
const FRAMES_PER_STEP: u32 = 2;

/// Un combat libre en cours.
pub struct FreeBattleSession {
    rom: Arc<Rom>,
    /// L'adversaire (`BattleStart` : la fiche `perform/commander/<nom>`).
    commander: String,
    /// Son arène (la fiche `perform/stage/<nom>` nommée par la sienne, `+0x050`).
    arena: String,
    /// De quoi remonter le combat (*TRY AGAIN? Yes*).
    fight: Fight,
    pub training: Training,
    launch: Option<Launch>,
    software: Box<SoftwareScene>,
    /// La liste de polygones du dernier tour de combat dessiné (pour les juges).
    pub last_list: Option<crate::software::DrawList>,
    ending: Option<Box<Ending>>,
    /// Les touches tenues au tour d'avant, pour les « nouvellement appuyées » de la fin.
    held_before: Buttons,
    /// Les deux images montrées (haut, bas) et celles du dernier tour pas encore montrées.
    shown: Option<[(Vec<u8>, Vec<u8>); 2]>,
    pending: Option<[(Vec<u8>, Vec<u8>); 2]>,
    /// Les recettes haute définition des écrans du haut montrés et en attente (13.5) : seulement
    /// avec `hd`, pendant le combat.
    shown_hd: TourRecipes,
    pending_hd: TourRecipes,
    /// Les chiffres du HUD « un seul écran » montrés et en attente (13.5), au même rythme que
    /// les images ; `None` hors d'un tour de combat (préparation, fin, résultats).
    shown_hud: Option<crate::hud_wide::HudValues>,
    pending_hud: Option<crate::hud_wide::HudValues>,
    /// L'issue, une fois la scène de fin sortie : la victoire.
    pub won: Option<bool>,
    /// La sortie par *Quit*, *Yes* (aucun combat fini).
    pub quit: bool,
    /// Les gains d'une victoire (argent en centièmes, expérience) : ceux du panneau des
    /// résultats (`hadron_sim::rewards::victory`).
    pub gains: Option<(u32, u32)>,
    /// L'écran d'avant-combat, tant qu'il est montré, et ce qu'il lit dans la ROM.
    ready: Option<Box<ReadySession>>,
    ready_art: Box<(ReadyArt, ReadyTopArt)>,
    /// Les sons du dernier tour (de l'écran d'avant-combat, ou du combat).
    pub sounds: Vec<SoundRequest>,
    /// Les demandes du départ du combat, rendues avec celles de son premier pas (le rêve).
    opening: Vec<SoundRequest>,
    /// Le Garage d'avant-combat ouvert (mode 2, 3 ou 4), et le bouton où l'écran reprend.
    garage: Option<(Box<crate::garage_scene::GarageSession>, i32, u8)>,
    /// Le HUD du Garage au large (13.6), s'il est choisi, et ce que la souris y désigne : posés par
    /// l'aventure avant chaque tour.
    pub garage_hud: bool,
    pub garage_pick: Option<hadron_sim::garage::Pick>,
    /// *Test Fire* lancé du Garage d'avant-combat (état `0xF` d'`UpperLoopB`), les pièces qu'on y
    /// essaie (les nôtres, puis le mannequin) et son arène ; à sa sortie, ce Garage se rouvre.
    trial: Option<(
        Box<crate::test_fire_scene::TrialSession>,
        [Loadout; 2],
        String,
    )>,
    /// La fiche qui rouvre le Garage là où on l'a quitté pour l'entraînement.
    garage_resume: Option<hadron_sim::garage::TestFireExit>,
    /// Ce que le Garage lit : notre Robo, celui de l'adversaire (chargés à la première vue).
    garage_ours: Option<Box<crate::garage_scene::GarageAssets>>,
    garage_foe: Option<Box<crate::garage_scene::GarageAssets>>,
    save: Option<Arc<hadron_formats::Save>>,
    /// Les touches et la caméra du joueur (`hadron_assets::battle_options`), et les touches de la
    /// main gauche à l'établi et au diorama du Garage d'avant-combat.
    options: (hadron_sim::KeyConfig, bool),
    left_keys: hadron_sim::KeyConfig,
    loadout: Loadout,
    /// Le Robo de l'adversaire (ses pupitres de son).
    foe_loadout: Loadout,
    /// Notre copie de la partie (`save`) a été changée par un Garage d'avant-combat.
    game_changed: bool,
    pad: hadron_sim::adventure::Pad,
    /// Le générateur commun du jeu (`g_rand`, `0x020C85B0`) `[CRA][CONFIRMÉ EXP-070 : relevé
    /// rand_seed]` : un combat part de son état (`UpperLoopSeed`, `RandState`, puis
    /// `RandSeed` au départ du combat) ; au retour de `BattleFlowLoop`, `UpperLoopSeed` le
    /// resème avec le compteur de temps (`RandSeed(ReadTickCounter())`) ; la carte en repart.
    pub rand: hadron_sim::Rand,
    /// Le compteur d'`OS_GetTick` (bas 32 bits) à ce tour, posé par `Adventure`.
    /// La graine du combat monté à la création (le rêve, sans écran d'avant-combat), tant
    /// qu'aucun tour n'a été joué : un réglage d'essai posé avant le premier tour le remonte.
    fresh_seed: Option<u32>,
    pub tick: u32,
    /// Essai : les graines posées après les combats suivants, à la place du compteur (un juge
    /// y met celles d'un relevé : le compteur de la console n'est pas imitable au cycle près).
    pub reseeds: std::collections::VecDeque<u32>,
    /// La sortie de la scène de fin a atteint le noir complet à un tour d'avant.
    darkest: bool,
    /// Pour les juges : la scène de fin suit les tours du relevé (leurs images, un pas par
    /// tour) au lieu de son calendrier (voir [`FreeBattleSession::follow_ending_tours`]).
    follow_tours: bool,
    /// Les images comptées par le fondu du grand mot au prochain tour de la scène de fin, si
    /// un juge les impose (voir [`FreeBattleSession::set_ending_tour_elapsed`]).
    tour_elapsed: Option<u32>,
    /// Les règles du `BattleStart` (la fiche `perform/subject`) : PV, temps, Robo imposé ; le
    /// rêve (`sys_dream`) n'a ni écran d'avant-combat ni scène de fin, et ne range rien dans la
    /// partie (EXP-073).
    pub rules: hadron_assets::BattleRules,
    /// Une mission (12.5, voir [`FreeBattleSession::set_mission`]) : ses conditions, et le
    /// texte de son objectif (la page *View Objective?* du menu de pause).
    conditions: Option<hadron_sim::rewards::Conditions>,
    objective: String,
    /// Le verdict du combat en cours une fois jugé (une mission : le KO sans le combo demandé
    /// ou hors du temps devient une défaite), gardé pour toute la scène de fin.
    judged: Option<Verdict>,
    /// Un combat d'arcade (12.5, voir [`FreeBattleSession::set_arcade`]), et sa page *Score*
    /// tant qu'elle est ouverte.
    arcade: Option<ArcadeFight>,
    score_page: Option<Box<crate::arcade_scene::ArcadeResultsScene>>,
    /// La table de saleté à part de l'arcade (une copie de la partie) : celle du départ de ce
    /// combat, et celle qu'il laisse au suivant, une fois le verdict tombé.
    dirt_table: Option<Arc<hadron_formats::Save>>,
    pub arcade_dirt: Option<Vec<u8>>,
    /// Un combat de la survie (12.5, voir [`FreeBattleSession::set_survive`]).
    survive: bool,
    /// La jauge de Fusion pure de la série, montrée par l'écran d'avant-combat et la scène de
    /// fin : ses images, son taux à l'entrée du combat (0 à 256).
    /// La jauge gardée de la série (l'arcade : pleine à l'entrée ; la survie), à la place de
    /// celle de la partie.
    series_kept: Option<i32>,
    /// La Fusion pure préparée pour ce combat (M6-b, `hadron_assets::fusion_prep`), reprise à
    /// chaque départ ; aussi le gain de jauge d'une victoire.
    prep: Option<hadron_assets::FusionPrep>,
    series_soul: Option<(
        std::sync::Arc<hadron_assets::stairs_screen::SurviveHudArt>,
        i32,
    )>,
}

/// Ce que la séance d'arcade donne à un de ses combats : les images de l'arcade, la séance du
/// parcours telle qu'elle est avant ce combat (la page *Score* la montre) et les trophées déjà
/// acquis du parcours.
struct ArcadeFight {
    set: Arc<crate::arcade_scene::ArcadeArtSet>,
    session: hadron_sim::arcade::Session,
    flags: u8,
}

impl FreeBattleSession {
    /// Le combat contre `commander` (celui du `BattleStart` du script) selon ses règles
    /// `rules`, notre Robo `loadout` (sauf si les règles l'imposent), la saleté de la partie de
    /// `save`, le générateur commun `rand` (celui de la carte au départ).
    pub fn new(
        rom: Arc<Rom>,
        commander: &str,
        rules: hadron_assets::BattleRules,
        loadout: Loadout,
        save: Option<Arc<hadron_formats::Save>>,
        rand: hadron_sim::Rand,
    ) -> anyhow::Result<Self> {
        Self::with_dirt_table(rom, commander, rules, loadout, save, rand, None)
    }

    /// Comme [`FreeBattleSession::new`], la saleté de départ de nos pièces lue dans `dirt_table`
    /// (une copie de la partie) au lieu de la partie : l'arcade tient la sienne à part, d'un
    /// combat de la série au suivant (mode de jeu 2, `ModePartRecordsGet`).
    pub fn with_dirt_table(
        rom: Arc<Rom>,
        commander: &str,
        rules: hadron_assets::BattleRules,
        loadout: Loadout,
        save: Option<Arc<hadron_formats::Save>>,
        rand: hadron_sim::Rand,
        dirt_table: Option<Arc<hadron_formats::Save>>,
    ) -> anyhow::Result<Self> {
        let loadout = rules.loadout.clone().unwrap_or(loadout);
        // Le rêve (`UpperLoopInitFromRequest`, demande 2) : `GameModeSet(6)`, puis
        // `OwnedPartsSetupForMode(3)`, qui tire `RandNext(3)` (une pièce de plus aux pièces du
        // mode si 0) avant que `UpperLoopSeed` lise la graine du combat `[CRA][code lu ;
        // CONFIRMÉ EXP-073 : rand_calls.lua, image 2 106]`.
        // La pièce ajoutée aux pièces possédées du mode 6 n'est pas tenue : aucun écran du rêve
        // ne montre les pièces possédées `[CRA][code lu]`.
        let mut rand = rand;
        if rules.dream {
            rand.draw(3);
        }
        // Notre configuration des touches (bloc système + 0x2D), que le panneau du rêve montre.
        let system = save.as_ref().and_then(|s| s.system.as_ref());
        let key_config = system.map_or(0, |b| usize::from(b.key_config));
        let options = hadron_assets::battle_options(&rom, system).context("réglages de System")?;
        let left_keys = hadron_assets::key_configs(&rom).context("réglages de System")?
            [hadron_sim::KeyConfig::LEFT_HAND];
        // Le rêve : la saleté du mode de jeu 6, remise à neuf à la demande du match
        // (`PartRecordsResetDirt(0)`) et jamais rangée dans la partie : les pièces propres.
        let save = if rules.dream { None } else { save };
        let setup = Setup {
            loadout: loadout.clone(),
            foe_ai: Some(commander.to_owned()),
            foe_whole: true,
            save: dirt_table.clone().or_else(|| save.clone()),
            ..Setup::default()
        };
        let mut fight = load_fight(&rom, &setup).context("combat libre")?;
        let mut software = fight
            .software
            .take()
            .context("dessin fidèle du combat indisponible")?;
        // Le mode 6 (le rêve) : le panneau des touches sur l'écran du bas (`HudInit`).
        if rules.game_mode() == 6 {
            let panel = hadron_assets::load_key_panel(&rom, key_config).context("panneau")?;
            software.show_key_panel(crate::key_panel::KeyPanelScreen::new(&panel));
        }
        // Le rêve rend la carte sans scène de fin (`UpperLoopB`, demande 2 : de l'état 0xE à la
        // sortie) `[CRA][CONFIRMÉ EXP-073]`.
        let ending = fight.ending.take().filter(|_| !rules.dream);
        let (training, launch) = start(
            &fight,
            &rules,
            options,
            rules.game_mode(),
            rand.state(),
            None,
        );
        let (foe_loadout, arena) =
            hadron_assets::load_commander_robo(&rom, commander).context("Robo de l'adversaire")?;
        let art = ReadyArt::load(&rom).context("écran d'avant-combat")?;
        let top =
            ReadyTopArt::load(&rom, &arena, &art.texts).context("écran d'avant-combat, haut")?;
        // Le rêve : le combat tout de suite (`UpperLoopB` part de l'état 0xE), ni page *Enemy*
        // ni écran d'avant-combat.
        let ready = (!rules.dream).then(|| Box::new(ReadySession::new(&art, &top, None)));
        let dream = rules.dream;
        Ok(Self {
            rom,
            commander: commander.to_owned(),
            arena,
            fight,
            training,
            launch,
            software,
            last_list: None,
            ending,
            held_before: Buttons::NONE,
            shown: None,
            pending: None,
            shown_hd: TourRecipes::default(),
            pending_hd: TourRecipes::default(),
            shown_hud: None,
            pending_hud: None,
            won: None,
            quit: false,
            gains: None,
            ready,
            ready_art: Box::new((art, top)),
            sounds: Vec::new(),
            opening: Vec::new(),
            garage: None,
            garage_hud: false,
            garage_pick: None,
            trial: None,
            garage_resume: None,
            garage_ours: None,
            garage_foe: None,
            save,
            options,
            left_keys,
            loadout,
            foe_loadout,
            game_changed: false,
            pad: hadron_sim::adventure::Pad::default(),
            fresh_seed: Some(rand.state()),
            rand,
            tick: 0,
            reseeds: Default::default(),
            darkest: false,
            follow_tours: false,
            tour_elapsed: None,
            rules,
            conditions: None,
            objective: String::new(),
            judged: None,
            arcade: None,
            score_page: None,
            dirt_table,
            arcade_dirt: None,
            survive: false,
            series_kept: None,
            prep: None,
            series_soul: None,
        })
        .map(|mut s| {
            // La Fusion pure préparée comme le jeu (M6-b) : le combat repart avec elle.
            (s.training, s.launch) = s.start_from(s.rand.state());
            if dream {
                // Le départ du combat, comme *Battle* (`BattleFlowLoop`, `FightFlowStepInit`),
                // rendu au premier tour `[CRA][CONFIRMÉ EXP-073 : relevé du son du jour 1,
                // images 2 110 et 2 127]`.
                s.opening = vec![SoundRequest::BgmPush, SoundRequest::SetLoad(3)];
            } else {
                // La page *Enemy* d'entrée (`UpperLoopB` état 8) avant l'écran.
                s.open_garage(4);
            }
            s
        })
    }

    /// Un tour : le pas (le lancement jusqu'au coup d'envoi, puis le combat), le dessin (la
    /// scène de fin après le verdict), puis la manette tenue à la fin du tour. Vrai au tour où
    /// la scène de fin est sortie (victoire, ou *No* après une défaite). `touch` : le stylet du
    /// tour (l'écran d'avant-combat et ses Garages le lisent) ; `frames` : les images du tour
    /// (`FramesSinceLastTick`, que l'écran d'avant-combat et ses Garages lisent aussi ; le
    /// combat avance d'un pas par tour).
    pub fn tour(&mut self, held: Buttons, touch: hadron_sim::garage::Touch, frames: u16) -> bool {
        self.fresh_seed = None;
        if self.garage.is_some() {
            self.garage_tour(held, touch, frames);
            return false;
        }
        if self.trial.is_some() {
            self.trial_tour(held);
            return false;
        }
        if self.score_page.is_some() {
            self.score_tour(held, frames);
            return false;
        }
        if let Some(ready) = self.ready.as_mut() {
            let pressed = held.bits() & !self.held_before.bits();
            self.held_before = held;
            ready.ready.touch_down = touch.pressed().then_some((touch.x, touch.y));
            if let Some((art, gauge)) = &self.series_soul {
                ready.ensure_soul(art, *gauge, self.prep.as_ref().is_none_or(|p| p.allowed));
            }
            let (art, top) = &*self.ready_art;
            let result = ready.tour(art, top, pressed, i32::from(frames));
            self.sounds.clone_from(&ready.ready.sounds);
            let (first, second) = if self.garage_hud {
                let wide = ready.wide_shots();
                (wide.clone(), wide)
            } else {
                (ready.images_hd(true), ready.images_hd(false))
            };
            self.shown_hd = [first.1, second.1];
            self.shown = Some([first.0, second.0]);
            self.shown_hud = None;
            match result {
                None => return false,
                Some(hadron_sim::ready::result::BATTLE) => {
                    self.begin_fight();
                    return false;
                }
                Some(hadron_sim::ready::result::LEAVE) => {
                    // Aucun combat : `Adventure` n'écrit pas la variable 0x72 et la partition du
                    // retour ne dit rien (relevé `npc_quit`, EXP-070).
                    self.won = Some(false);
                    self.quit = true;
                    // Les deux dépilements de la sortie, comme après un combat `[CRA][CONFIRMÉ :
                    // relevé du son de npc_quit, M6-a]` : 0x02016388 (relance la musique 17 de la
                    // carte) puis 0x0202B5B8, 23 et 34 images après *Yes*.
                    self.say_leave();
                    return true;
                }
                // *Score* (6, l'arcade) : la page des scores de la séance.
                Some(hadron_sim::ready::result::SCORE) if self.arcade.is_some() => {
                    let arcade = self.arcade.as_ref().expect("arcade");
                    self.score_page = Some(Box::new(
                        crate::arcade_scene::ArcadeResultsScene::score_page(
                            &arcade.set,
                            &arcade.session,
                            arcade.flags,
                        ),
                    ));
                    self.ready = None;
                    self.pad = hadron_sim::adventure::Pad::default();
                    return false;
                }
                // *Garage* (4) : le mode 2 ; *Enemy* (5) : le mode 3.
                Some(r) => {
                    self.ready = None;
                    let mode = if r == hadron_sim::ready::result::GARAGE {
                        2
                    } else {
                        3
                    };
                    self.open_garage(mode);
                    return false;
                }
            }
        }
        // Le panneau du bas de la survie compte les images du tour (la pulsation de sa jauge,
        // `TweenClockAdvance` : `FramesSinceLastTick`).
        if self.survive {
            self.software.set_tour_frames(i32::from(frames.max(1)));
        }
        let before = self.training.clone();
        match self.launch.as_mut().filter(|l| !l.done()) {
            Some(l) => l.tick(&mut self.training),
            None => {
                self.launch = None;
                self.training.tick();
            }
        }
        // Les sons du départ (le rêve), du pas, puis ceux de la scène de fin.
        self.sounds = std::mem::take(&mut self.opening);
        self.sounds.extend_from_slice(&self.training.sounds);
        let left = match self.training.bout.phase {
            // Le rêve, sans scène de fin : le tour du verdict dessine encore le combat (la fin
            // du fondu, au blanc), puis la carte reprend `[CRA][CONFIRMÉ EXP-073]`.
            Phase::Over(verdict) if self.ending.is_none() => {
                self.fight_screens(&before);
                self.ending_step(verdict, held, frames)
            }
            // Le tour du verdict dessine encore le combat (la fin de son fondu) avant le
            // chargement de la scène de fin `[CRA][CONFIRMÉ EXP-073 : captures du KO]`.
            Phase::Over(verdict) => {
                if !self.ending.as_ref().is_some_and(|e| e.running()) {
                    self.fight_screens(&before);
                }
                self.ending_step(verdict, held, frames)
            }
            // La fin du temps du rêve (mode 6) : le fondu fini, le match rend 3, perdu
            // (`PhaseHandlerDrawOnly`, EXP-073) ; la carte, sans scène de fin.
            Phase::Left { result: 3 } if self.rules.dream => {
                self.fight_screens(&before);
                self.ending_step(Verdict::Loss, held, frames)
            }
            // *Quit* du menu de pause, son fondu fini (le match rend 8) : la carte, sans scène
            // de fin.
            Phase::Left { .. } => {
                self.fight_screens(&before);
                self.leave_by_pause()
            }
            _ => {
                self.fight_screens(&before);
                false
            }
        };
        // Le stylet tenu : le toucher de la Fusion pure (M6-b).
        self.training.read_input(held, touch.down);
        self.held_before = held;
        left
    }

    /// L'état `0xD` d'`UpperLoopB`, le combat : *Battle* de l'écran d'avant-combat, ou Start dans
    /// son Garage (résultat 8). `UpperLoopSeed` : la musique empilée ; `FightFlowStepInit` : le
    /// jeu de sons du combat (`Adventure` y branche les pupitres, `Self::robos`).
    fn begin_fight(&mut self) {
        self.sounds.push(SoundRequest::BgmPush);
        self.sounds.push(SoundRequest::SetLoad(3));
        self.ready = None;
        let (training, launch) = self.start_from(self.rand.state());
        self.training = training;
        self.launch = launch;
        self.pending = None;
        self.pending_hd = TourRecipes::default();
        self.pending_hud = None;
        self.judged = None;
    }

    /// La sortie vers la carte : `UpperLoopB` puis `GameFlowLoop` dépilent la musique
    /// (`0x02016388`, `0x0202B5B8`). Une mission : `GameFlowLoop` (code 0x15) ne dépile pas, la
    /// carte n'ayant rien empilé `[CRA][code lu ; CONFIRMÉ : relevés du son de npc_quit et de
    /// mis_pause, M6-a]`.
    fn say_leave(&mut self) {
        self.sounds.push(SoundRequest::Music(Music::Resume));
        if self.conditions.is_none() {
            self.sounds.push(SoundRequest::Music(Music::Resume));
        }
    }

    /// *Quit* du menu de pause dans un combat de l'histoire ou une mission (`UpperLoopSeed`,
    /// issue 8, genres de série 1, 3 et 4) `[CRA][code lu ; CONFIRMÉ EXP-073 : relevé
    /// mis_pause, la variable du résultat à 2, une défaite de plus sur la fiche, la saleté
    /// inchangée]` : le résultat d'`UpperLoopB` vaut 2 (une défaite), `UpperLoopComputeRewards`
    /// compte le combat, la saleté d'avant le combat est remise (`UpperLoopRestoreLoadoutParts`),
    /// et la carte reprend, sans scène de fin ni *TRY AGAIN?*.
    fn leave_by_pause(&mut self) -> bool {
        // Le retour de `BattleFlowLoop`, comme à la fin du rêve : le générateur resemé, tout
        // s'arrête, le jeu de sons des écrans, la musique dépilée (0x0200149C), puis le seul
        // dépilement de `say_leave` (0x02016388) `[CRA][CONFIRMÉ : relevé du son de mis_pause,
        // M6-a : X, L2, deux dépilements à + 11 et + 23 images]`.
        let seed = self.reseeds.pop_front().unwrap_or(self.tick);
        self.rand = hadron_sim::Rand::from_seed(seed);
        self.sounds.push(SoundRequest::StopEverything);
        self.sounds.push(SoundRequest::SetLoad(2));
        self.sounds.push(SoundRequest::Music(Music::Resume));
        let fight = self.training.fight_record();
        if let Some(save) = self.save.as_ref()
            && let Some(game) = save.game.as_ref()
        {
            let mut block = game.to_bytes();
            hadron_assets::store_best_combo(&mut block, fight.best_combo);
            hadron_assets::add_battle_record(
                &self.rom,
                &mut block,
                &self.loadout,
                &self.arena,
                Verdict::Loss,
            );
            let mut save = (**save).clone();
            save.game = hadron_formats::GameBlock::from_bytes(&block).ok();
            self.save = Some(Arc::new(save));
            self.game_changed = true;
        }
        self.won = Some(false);
        self.say_leave();
        true
    }

    /// Pour les juges : le combat remonté depuis la graine `seed` (le lancement compris).
    pub fn restart(&mut self, seed: u32) {
        (self.training, self.launch) = self.start_from(seed);
    }

    /// Ce combat est une mission (`UpperLoopInitFromRequest`, demande 5) `[CRA][code lu ;
    /// CONFIRMÉ EXP-073]` : le match en mode 4 (le temps écoulé vaut défaite, le menu de pause
    /// propose l'objectif), la victoire jugée sous les conditions de la mission (combo, temps),
    /// la prime imposée, et le panneau de fin aux deux grands mots.
    pub fn set_mission(&mut self, mission: &hadron_assets::Mission) {
        let conditions = mission.conditions(&self.rules);
        self.conditions = Some(conditions);
        if let Some(ending) = self.ending.as_mut() {
            ending.mission = Some(conditions);
        }
        self.objective = hadron_assets::goal_text(&self.rom, mission, &self.rules)
            .inspect_err(|e| eprintln!("objectif de la mission illisible ({e:#})"))
            .unwrap_or_default();
        self.software.set_mission_pause(&self.objective);
        // Le Robo équipé de la partie réécrit d'après la feuille de règles
        // (`LoadoutReplaceInvalidParts`) : il reste ainsi dans la partie après la mission.
        if let Some(save) = self.save.as_ref()
            && let Some(game) = save.game.as_ref()
        {
            let mut block = game.to_bytes();
            let [body, gun, bomb, pod, legs] = hadron_assets::replace_forbidden_parts(
                &self.rom,
                &mut block,
                &self.rules.part_names,
                false,
            );
            let loadout = Loadout {
                body,
                gun,
                bomb,
                pod,
                legs,
            };
            // La partie réécrite même quand les règles imposent déjà ce Robo à la séance
            // (`sub_combo001` : `SF_01` au combat et dans la partie).
            let rewritten = block != game.to_bytes();
            if rewritten {
                let mut save = (**save).clone();
                save.game = hadron_formats::GameBlock::from_bytes(&block).ok();
                self.save = Some(Arc::new(save));
                self.game_changed = true;
            }
            if loadout != self.loadout {
                self.loadout = loadout;
                self.reload_fight();
            }
        }
        (self.training, self.launch) = self.start_from(self.rand.state());
    }

    /// Ce combat est un combat d'arcade (`UpperLoopInitFromRequest`, demande 4) `[CRA][code
    /// lu ; CONFIRMÉ EXP-073 : arcade_win, arcade_real, arcade_lost]`.
    ///
    /// Image : le même combat libre, joué à la borne. Quatre différences : le match en mode 3,
    /// l'écran d'avant-combat à cinq boutons (*Score* en plus), le ticket de score à la place
    /// du bulletin (et pas de « TRY AGAIN? »), et la saleté, jamais écrite dans la partie.
    ///
    /// `session` : la séance du parcours avant ce combat ; `flags` : les trophées déjà acquis.
    pub fn set_arcade(
        &mut self,
        set: Arc<crate::arcade_scene::ArcadeArtSet>,
        session: &hadron_sim::arcade::Session,
        flags: u8,
        gauge: i32,
    ) {
        let time_limit = set.courses[session.course].time_limit;
        // La jauge de la série (`ModeRatingGet`, mode de jeu 2).
        self.series_kept = Some(gauge.clamp(0, 256));
        if let Some(ending) = self.ending.as_mut() {
            // (Les pièces illégales sont comptées au verdict : le Garage d'avant-combat peut
            // encore changer notre Robo.)
            ending.arcade = Some(crate::ending::ArcadeEnding::new(
                set.clone(),
                session.course,
                time_limit,
                0,
            ));
        }
        self.arcade = Some(ArcadeFight {
            set,
            session: session.clone(),
            flags,
        });
        (self.training, self.launch) = self.start_from(self.rand.state());
    }

    /// Ce combat est un combat de la survie (`UpperLoopInitFromRequest`, demande 6) `[CRA][code
    /// lu ; CONFIRMÉ EXP-073 : surv_win, surv_lost]`.
    ///
    /// Image : le même combat libre, joué dans le donjon. Quatre différences : le match en mode
    /// 5 (son panneau du bas), pas de « TRY AGAIN? » après une défaite (la scène de fin en genre
    /// 2), la saleté tenue hors de la partie, et la jauge de Fusion pure de la série : permise,
    /// partie de `gauge` (0 à 256 ; pleine à l'entrée du donjon).
    ///
    /// `panel` : le panneau du bas du combat (le compteur et le lot de la série), s'il est chargé.
    pub fn set_survive(
        &mut self,
        gauge: i32,
        panel: Option<crate::survive_panel::SurvivePanelScreen>,
    ) {
        self.survive = true;
        if let Some(panel) = panel {
            self.series_soul = Some((panel.art().clone(), gauge));
            self.software.show_survive_panel(panel);
        }
        if let Some(ending) = self.ending.as_mut() {
            ending.no_retry = true;
        }
        self.series_kept = Some(gauge.clamp(0, 256));
        (self.training, self.launch) = self.start_from(self.rand.state());
    }

    /// La jauge de Fusion pure que ce combat laisse à la série (0 à 256) : celle de sa fin, plus
    /// le gain d'une victoire (`EndPanelApplyRewards` : `ModeRatingAdd`).
    pub fn series_gauge(&self) -> i32 {
        let left = self.gauge_left();
        let gain = if self.won == Some(true) {
            self.fusion_gain()
        } else {
            0
        };
        (left + gain).clamp(0, 256)
    }

    /// Le gain de jauge d'une victoire (`ComputeCombatRewards` : `rank_rate`) : le pourcentage
    /// des règles, sinon celui de la fiche de combat, sinon (−1) selon le rang global.
    fn fusion_gain(&self) -> i32 {
        match self.prep {
            Some(prep) => prep
                .gain(
                    &self.rom,
                    &self.rules,
                    &self.commander,
                    &self.training.fight_record(),
                )
                .inspect_err(|e| eprintln!("gain de jauge illisible ({e:#})"))
                .unwrap_or(0),
            None => self.rules.gauge_gain(),
        }
    }

    /// La jauge de Fusion pure du combat ramenée à 256, comme le jeu la range à la fin
    /// (`StoreCombatInfo` : `gauge << 8 / max`, `CombatResult + 0x28`).
    fn gauge_left(&self) -> i32 {
        self.training.fusion.as_ref().map_or(0, |f| {
            if f.soul.max > 0 {
                f.soul.gauge * 256 / f.soul.max
            } else {
                0
            }
        })
    }

    /// Ce combat fait-il partie d'une série (l'arcade, la survie) ? `UpperLoopB` ne rend alors
    /// la main qu'à la fin de la série, et la saleté est tenue hors de la partie.
    fn in_series(&self) -> bool {
        self.arcade.is_some() || self.survive
    }

    /// Les noms de nos cinq pièces dans la partie (corps, pistolet, bombe, pod, jambes).
    pub fn loadout_names(&self) -> Option<[String; 5]> {
        Some(self.save.as_ref()?.game.as_ref()?.loadout_names(0))
    }

    /// Le score du combat d'arcade, une fois le verdict tombé.
    pub fn arcade_score(&self) -> Option<hadron_sim::arcade::FightScore> {
        self.ending.as_ref()?.arcade.as_ref()?.score
    }

    /// Un tour de la page *Score* (`UpperLoopStateItemScreen` : `ArcadeResultsRun` en mode 1) ;
    /// à sa sortie, l'écran d'avant-combat revient sur son bouton.
    fn score_tour(&mut self, held: Buttons, frames: u16) {
        let (Some(page), Some(arcade)) = (self.score_page.as_mut(), self.arcade.as_ref()) else {
            self.score_page = None;
            return;
        };
        let done = page
            .tour(&self.rom, &arcade.set, &self.pad)
            .unwrap_or_else(|e| {
                eprintln!("page Score de l'arcade : {e:#}");
                true
            });
        self.pad.read(held.bits(), frames);
        self.held_before = held;
        self.sounds = page
            .screen
            .sounds
            .iter()
            .map(|&n| SoundRequest::Screen(n))
            .collect();
        let (images, hd) = if self.garage_hud {
            page.wide_shots(&arcade.set)
        } else {
            page.images_hd()
        };
        self.shown = Some([images.clone(), images]);
        self.shown_hd = [hd.clone(), hd];
        self.shown_hud = None;
        if done {
            self.score_page = None;
            let (art, top) = &*self.ready_art;
            self.ready = Some(Box::new(ReadySession::with_mode(
                art,
                top,
                4,
                Some(hadron_sim::ready::choice::HIDDEN),
            )));
        }
    }

    /// Le mode du match : 4 pour une mission (`UpperLoopSeed`, genre de série 3), 3 pour un
    /// combat d'arcade (genre de série 4), sinon celui des règles.
    /// La demande de ce combat (`UpperLoopInitFromRequest`) : la préparation de sa Fusion pure.
    fn request(&self) -> hadron_assets::Request {
        use hadron_assets::Request;
        if self.conditions.is_some() {
            Request::Mission
        } else if self.arcade.is_some() {
            Request::Arcade
        } else if self.survive {
            Request::Survive
        } else if self.rules.dream {
            Request::Dream
        } else {
            Request::Story
        }
    }

    /// Le départ du combat depuis la graine `seed`, la Fusion pure des deux Robos préparée comme
    /// le jeu (M6-b, EXP-074) : la demande, les règles, l'adversaire, la variable de partie
    /// `0x1B` et la jauge gardée (celle de la série, sinon celle de la partie, bloc + `0xB18`).
    fn start_from(&mut self, seed: u32) -> (Training, Option<Launch>) {
        self.software.forget_top_speed();
        // « TRY AGAIN? » permise (`RetryAllowedAt`) : hors du mode 2 (la survie), quand le mot
        // `+0x2C` des règles est non nul (`sys_battle1`, les boss du jour 18 : non)
        // `[CRA][code lu ; CONFIRMÉ EXP-074 : hadron18]` ; l'arcade a sa propre fin.
        let no_retry = self.survive || (self.arcade.is_none() && !self.rules.restore_dirt);
        if let Some(ending) = self.ending.as_mut() {
            ending.no_retry = no_retry;
        }
        let game = self.save.as_ref().and_then(|s| s.game.as_ref());
        let unlocked = game.is_some_and(|g| g.game_var(0x1B) == 2);
        let kept = self
            .series_kept
            .or_else(|| game.map(|g| hadron_assets::fusion_gauge(&g.to_bytes())))
            .unwrap_or(0);
        self.prep = hadron_assets::fusion_prep(
            &self.rom,
            self.request(),
            &self.rules,
            &self.commander,
            unlocked,
            kept,
        )
        .inspect_err(|e| eprintln!("Fusion pure non préparée ({e:#})"))
        .ok();
        // La jauge montrée (`BattleSeriesCopyScenarioParams`, `+0xDC0`) : l'écran d'avant-combat
        // et la scène de fin la dessinent, partie de la jauge gardée, comme dans la survie
        // `[CRA][CONFIRMÉ EXP-074 : hadron_lv4]`.
        if self.prep.as_ref().is_some_and(|p| p.shown) {
            let art = match self.series_soul.take() {
                Some((art, _)) => Some(art),
                None => hadron_assets::stairs_screen::load_survive_hud_art(&self.rom)
                    .inspect_err(|e| eprintln!("jauge de l'avant-combat absente ({e:#})"))
                    .ok()
                    .map(std::sync::Arc::new),
            };
            self.series_soul = art.map(|art| (art, kept.clamp(0, 256)));
        }
        start(
            &self.fight,
            &self.rules,
            self.options,
            self.mode(),
            seed,
            self.prep.as_ref(),
        )
    }

    fn mode(&self) -> u8 {
        if self.conditions.is_some() {
            4
        } else if self.arcade.is_some() {
            3
        } else if self.survive {
            5
        } else {
            self.rules.game_mode()
        }
    }

    /// Le mode de la demande de l'écran d'avant-combat : 4 pour l'arcade (cinq boutons, *Score*
    /// en plus), sinon 1.
    fn ready_mode(&self) -> i32 {
        if self.arcade.is_some() { 4 } else { 1 }
    }

    /// Pour les juges : le générateur après le départ du combat depuis la graine `seed` et son
    /// premier pas (comparé au générateur relevé au premier tour, pour remonter la graine).
    pub fn rand_after_first_step(&self, seed: u32) -> u32 {
        let (mut training, launch) = start(
            &self.fight,
            &self.rules,
            self.options,
            self.mode(),
            seed,
            self.prep.as_ref(),
        );
        match launch {
            Some(mut l) => l.tick(&mut training),
            None => {
                training.tick();
            }
        }
        training.rand.state()
    }

    /// Option d'essai (comme `--one-hp`) : les combats suivants partent avec ces PV à 1.
    pub fn set_one_hp(&mut self, one_hp: hadron_sim::training::OneHp) {
        self.fight.params.one_hp = one_hp;
        // Le combat déjà monté et pas encore joué (le rêve) : remonté avec l'option.
        if let Some(seed) = self.fresh_seed {
            self.restart(seed);
        }
    }

    /// Nos deux Robos (nous, l'adversaire), pour leurs pupitres de son.
    pub fn robos(&self) -> [&Loadout; 2] {
        match &self.trial {
            Some((_, [ours, foe], _)) => [ours, foe],
            None => [&self.loadout, &self.foe_loadout],
        }
    }

    /// L'arène du combat (celle de la fiche de l'adversaire ; à l'entraînement, celle de l'essai).
    pub fn arena(&self) -> &str {
        match &self.trial {
            Some((_, _, arena)) => arena,
            None => &self.arena,
        }
    }

    /// Le dessin d'un tour de combat (comme `TrialSession` : la 3D d'un tour arrive une image
    /// avant sa 2D).
    fn fight_screens(&mut self, before: &Training) {
        if let Some([mut witness, same]) = self.pending.take() {
            let bottom = self.software.bottom_before_next(&self.training);
            let second = (same.0, bottom.unwrap_or(same.1));
            if witness.1.is_empty() {
                witness.1.clone_from(&second.1);
            }
            self.shown = Some([witness, second]);
            self.shown_hd = std::mem::take(&mut self.pending_hd);
            self.shown_hud = self.pending_hud.take();
        }
        let list = self
            .software
            .draw_list_with(&self.training, self.launch.as_ref());
        let launch = self.launch.as_ref();
        let (screens, recipes) =
            (self.software).two_screens_shots(&list, before, &self.training, launch);
        (self.pending, self.pending_hd) = (Some(screens), tops(recipes));
        self.pending_hud = self.software.hud();
        self.last_list = Some(list);
    }

    /// La scène de fin (comme le client autonome) ; à sa sortie, l'issue : la victoire rend la
    /// carte, *TRY AGAIN? Yes* remonte le combat, *No* rend la carte.
    fn ending_step(&mut self, verdict: Verdict, held: Buttons, frames: u16) -> bool {
        // (Lu avant d'emprunter la scène de fin : un appel de méthode emprunte toute la séance,
        // un champ seulement ce champ.)
        let in_series = self.in_series();
        let fight = self.training.fight_record();
        // Une mission (`ComputeCombatRewards`) : le KO sans le combo demandé, ou hors du temps,
        // devient une défaite ; jugé une fois, au tour du verdict.
        let conditions = self.conditions;
        let verdict = *self.judged.get_or_insert_with(|| match conditions {
            Some(c)
                if verdict == Verdict::Win && !hadron_sim::rewards::victory_holds(&c, &fight) =>
            {
                Verdict::Loss
            }
            _ => verdict,
        });
        // La jauge de Fusion pure montrée par la scène de fin : celle du combat, puis avec le
        // gain d'une victoire (voir `series_gauge`).
        let soul_left = self.gauge_left();
        let soul_gain = if verdict == Verdict::Win {
            self.fusion_gain()
        } else {
            0
        };
        let soul_after = (soul_left + soul_gain).clamp(0, 256);
        let Some(ending) = self.ending.as_mut() else {
            // Sans scène de fin (le rêve) : la carte aussitôt, avec le retour de
            // `BattleFlowLoop` (le générateur resemé, tout s'arrête, le jeu de sons des écrans, la
            // musique dépilée) et la sortie d'`UpperLoopB` (dépilée encore) `[CRA][CONFIRMÉ
            // EXP-073 : relevé du son du jour 1, images 3 180 à 3 191]`.
            let seed = self.reseeds.pop_front().unwrap_or(self.tick);
            self.rand = hadron_sim::Rand::from_seed(seed);
            self.sounds.push(SoundRequest::StopEverything);
            self.sounds.push(SoundRequest::SetLoad(2));
            self.sounds.push(SoundRequest::Music(Music::Resume));
            self.won = Some(verdict == Verdict::Win);
            self.say_leave();
            return true;
        };
        let fresh = |b: Buttons| held.contains(b) && !self.held_before.contains(b);
        ending.press(
            fresh(Buttons::LEFT) || fresh(Buttons::RIGHT),
            fresh(Buttons::A),
        );
        if fresh(Buttons::B) {
            ending.refuse();
        }
        if ending.running() {
            // Image par image : le fond du bas défile à chaque image (les deux images du tour
            // diffèrent, EXP-070 : captures).
            let mut images = Vec::new();
            let count = if self.follow_tours {
                u32::from(frames.max(1))
            } else {
                FRAMES_PER_STEP
            };
            for i in 0..count {
                let sounds = if self.follow_tours {
                    ending.advance_at_tour(i + 1 == count, self.tour_elapsed)
                } else {
                    ending.advance(1)
                };
                for sound in sounds {
                    // `EndSceneMain` (`0x0200C888`) empile la musique juste avant de l'arrêter ;
                    // la fin du client autonome, sans pile, ne le dit pas.
                    if sound == SoundRequest::Music(Music::Stop { fade: 0 }) {
                        self.sounds.push(SoundRequest::BgmPush);
                    }
                    self.sounds.push(sound);
                }
                images.push(ending.screens_hd());
            }
            self.tour_elapsed = None;
            let second = images.pop().expect("seconde image");
            let first = images.pop().unwrap_or_else(|| second.clone());
            self.shown_hd = [first.1, second.1];
            self.shown = Some([first.0, second.0]);
            self.shown_hud = None;
        } else {
            // Le retour de `BattleFlowLoop` : le générateur commun resemé avec le compteur de
            // temps.
            let seed = self.reseeds.pop_front().unwrap_or(self.tick);
            self.rand = hadron_sim::Rand::from_seed(seed);
            // `CombatLoopBack` : tout s'arrête ; le jeu de sons des écrans.
            self.sounds.push(SoundRequest::StopEverything);
            self.sounds.push(SoundRequest::SetLoad(2));
            if let Some(dirt) = self
                .training
                .fusion
                .as_ref()
                .and_then(|f| f.settled_dirt())
                .as_ref()
                && let Err(error) = ending.set_dirt(&self.rom, &DirtLevels::of_dirt(dirt))
            {
                eprintln!("saleté de la scène de fin non reprise ({error:#})");
            }
            // L'arcade : la saleté du combat rangée dans sa table à part, que le combat suivant de
            // la série reprend `[CRA][vérifiée EXP-073 : notre Robo sali aux combats 3
            // et 5 d'arcade_win]`.
            if in_series
                && let Some(dirt) = self
                    .training
                    .fusion
                    .as_ref()
                    .and_then(|f| f.settled_dirt())
                    .as_ref()
                && let Some(game) = self
                    .dirt_table
                    .as_ref()
                    .or(self.save.as_ref())
                    .and_then(|s| s.game.as_ref())
            {
                let mut block = game.to_bytes();
                hadron_assets::store_dirt(&self.rom, &mut block, &self.loadout, dirt);
                self.arcade_dirt = Some(block);
            }
            // `ComputeCombatRewards` : la saleté (que le jeu écrit pendant le combat) et la fiche
            // *Story* rangées dans notre copie de la partie (EXP-070 : relevé des blocs).
            if let Some(save) = self.save.as_ref()
                && let Some(game) = save.game.as_ref()
            {
                let mut block = game.to_bytes();
                // La saleté du combat : une victoire la garde ; sinon, quand la fiche de règles
                // le demande (`+0x2C`), celle d'avant le combat est remise, que le combat soit
                // repris ou abandonné (`UpperLoopRestoreLoadoutParts`) : elle n'est pas écrite
                // `[CRA][code lu ; CONFIRMÉ EXP-073 : photos de la partie des missions perdues]`.
                // L'arcade (mode de jeu 2) tient sa saleté hors de la partie : jamais écrite
                // `[CRA][CONFIRMÉ EXP-073 : photos de la partie d'arcade_win]`.
                let kept = !in_series && (verdict == Verdict::Win || !self.rules.restore_dirt);
                if kept
                    && let Some(dirt) = self
                        .training
                        .fusion
                        .as_ref()
                        .and_then(|f| f.settled_dirt())
                        .as_ref()
                {
                    hadron_assets::store_dirt(&self.rom, &mut block, &self.loadout, dirt);
                }
                hadron_assets::store_best_combo(&mut block, fight.best_combo);
                hadron_assets::add_battle_record(
                    &self.rom,
                    &mut block,
                    &self.loadout,
                    &self.arena,
                    verdict,
                );
                // La jauge gardée (`UpperLoopComputeRewards`) : la jauge de fin du combat
                // (`ModeRatingSet`), puis le gain d'une victoire (le panneau de fin) ; une
                // défaite reprise ou quittée remet celle d'avant si les règles le demandent
                // (`UpperLoopRestoreLoadoutParts`, la même condition que la saleté) `[CRA][code
                // lu ; CONFIRMÉ EXP-074 : hadron18, hadron_lv4]`.
                // (L'arcade : sa jauge, posée pleine par `ArcadeModeRun`, est remise à la sortie.)
                // (La survie : la jauge de la série, voir `series_gauge`.)
                if kept {
                    hadron_assets::set_fusion_gauge(&mut block, soul_left);
                    if verdict == Verdict::Win {
                        hadron_assets::add_fusion_gauge(&mut block, soul_gain);
                    }
                }
                let mut save = (**save).clone();
                save.game = hadron_formats::GameBlock::from_bytes(&block).ok();
                self.save = Some(Arc::new(save));
                self.game_changed = true;
            }
            // La pose tirée dans le générateur commun que le retour vient de resemer (le jeu
            // n'en a qu'un : `RandSeed(ReadTickCounter())`, puis `EndChoosePoseAt`)
            // `[CRA][code lu ; CONFIRMÉ EXP-073 : rand_calls.lua, les cinq combats du jour 1]`.
            // L'arcade : les pièces illégales que nous portons à ce combat (le taux du score).
            if let Some(arcade) = ending.arcade.as_mut() {
                let names = self
                    .save
                    .as_ref()
                    .and_then(|s| s.game.as_ref())
                    .map(|g| g.loadout_names(0));
                arcade.illegal =
                    names.map_or(0, |n| hadron_assets::illegal_part_count(&self.rom, &n));
                // La jauge de la série que son panneau montre, la Fusion débloquée : celle de la fin
                // du combat (`ModeRatingGet`, déjà rangée : `StoreCombatInfo`) `[CRA][CONFIRMÉ
                // EXP-074 : arcade_fusion, la jauge vide après notre Fusion]`.
                arcade.gauge = self.prep.as_ref().filter(|p| p.shown).map(|_| soul_left);
            }
            // La jauge de Fusion pure de la série : ce que le combat a laissé, puis ses gains.
            if let Some((art, _)) = &self.series_soul {
                let allowed = self.prep.as_ref().is_none_or(|p| p.allowed);
                ending.set_soul(art.clone(), soul_left, soul_after, allowed);
            }
            ending.start(verdict, &mut self.rand, fight);
            self.darkest = false;
        }
        let Some(finale) = ending.finale() else {
            return false;
        };
        if finale.exit.is_none_or(|e| e > -17) {
            return false;
        }
        // Le noir complet atteint : le jeu quitte la scène au tour suivant `[CRA][vérifiée
        // EXP-070 : les deux fins du film de la défaite, captures du fondu]`.
        if !std::mem::replace(&mut self.darkest, true) {
            return false;
        }
        // La sortie de la scène de fin (`0x0200D5CC`) : sa musique dépilée.
        self.sounds.push(SoundRequest::Music(Music::Resume));
        let retry = finale.retry.is_some_and(|r| r.yes);
        if verdict != Verdict::Win && retry {
            // *TRY AGAIN? Yes* : l'écran d'avant-combat, une demande neuve (sans bouton de
            // retour : le curseur sur *Garage*) `[CRA][CONFIRMÉ EXP-070 : demande RQ relevée et
            // captures]`.
            ending.stop();
            // Le combat suivant part de la saleté que celui-ci a laissée dans la partie.
            self.reload_fight();
            let (art, top) = &*self.ready_art;
            self.ready = Some(Box::new(ReadySession::new(art, top, None)));
            self.pending = None;
            self.pending_hd = TourRecipes::default();
            self.pending_hud = None;
            return false;
        }
        self.won = Some(verdict == Verdict::Win);
        if verdict == Verdict::Win {
            self.gains = finale.panel.map(|p| (p.results.cash, p.results.exp));
        }
        // (Une série : `UpperLoopB` ne rend la main qu'à sa fin.)
        if !in_series {
            self.say_leave();
        }
        true
    }

    /// Ouvre le Garage d'avant-combat au mode `mode` (2 : notre Robo ; 3, 4 : celui de
    /// l'adversaire) ; sans sauvegarde ou s'il ne se charge pas, l'écran d'avant-combat.
    fn open_garage(&mut self, mode: u8) {
        let back = match mode {
            2 => hadron_sim::ready::choice::GARAGE,
            3 => hadron_sim::ready::choice::ENEMY,
            _ => hadron_sim::ready::choice::GARAGE,
        };
        // Le filtre des pièces des règles (`BattleRulesApplyPartLimits`) : les pièces interdites.
        let allowed = (mode == 2)
            .then(|| hadron_assets::allowed_parts(&self.rom, &self.rules.part_names, false));
        // Notre Robo avec la saleté du mode : celle de la série dans l'arcade et la survie (mode de
        // jeu 2, `ModePartRecordsGet`), celle de la partie ailleurs `[CRA][code lu]`.
        let table = self.dirt_table.as_ref().filter(|_| mode == 2);
        let polish = self.prep.as_ref().is_none_or(|p| p.dirt_active[0]);
        let opened = table.or(self.save.as_ref()).cloned().and_then(|save| {
            let rom = self.rom.clone();
            let commander = self.commander.clone();
            let slot = if mode == 2 {
                &mut self.garage_ours
            } else {
                &mut self.garage_foe
            };
            if slot.is_none() {
                let foe = (mode != 2)
                    .then(|| hadron_assets::load_commander_robo(&rom, &commander).ok())
                    .flatten()
                    .map(|(l, _)| l);
                let sheet = crate::garage_list::ViewOnlySheet::read(&rom, &commander).ok();
                let foe = foe.zip(sheet.map(|s| s.diorama));
                let foe = foe.as_ref().map(|(l, d)| (l, d.as_str()));
                *slot = crate::garage_scene::GarageAssets::load_for(&rom, &save, foe)
                    .inspect_err(|e| eprintln!("Garage d'avant-combat : {e:#}"))
                    .ok()
                    .map(Box::new);
                // Une pièce interdite par les règles est inutilisable (`PartInfo.forbidden`) mais
                // reste listée sous son nom si elle est possédée `[CRA][code lu ; CONFIRMÉ EXP-073 :
                // relevé mis_garage, « Basic Gun » possédé et interdit, montré par son nom]` ; A ne
                // la pose pas `[code lu, jamais relevé]`.
                if let (Some(assets), Some(allowed)) = (slot.as_mut(), allowed.as_ref()) {
                    for (catalog, allowed) in assets.parts.catalogs.iter_mut().zip(allowed) {
                        for (line, &ok) in catalog.lines.iter_mut().zip(allowed) {
                            line.forbidden = !ok;
                        }
                    }
                }
            }
            let assets = slot.as_mut()?;
            let rand = self.rand.state();
            let sheet = crate::garage_list::ViewOnlySheet::read(&rom, &commander).ok();
            // Au retour de l'entraînement, notre Garage reprend où on l'a quitté.
            let resume = self.garage_resume.take();
            let session = match resume.as_ref().filter(|_| mode == 2) {
                Some(exit) => crate::garage_scene::GarageSession::before_battle_ours(
                    assets,
                    rand,
                    polish,
                    Some(exit),
                ),
                None => crate::garage_scene::GarageSession::before_battle(
                    assets, rand, mode, polish, sheet,
                ),
            };
            session
                .inspect_err(|e| eprintln!("Garage d'avant-combat : {e:#}"))
                .ok()
        });
        match opened {
            Some(session) => {
                self.ready = None;
                self.pad = hadron_sim::adventure::Pad::default();
                self.garage = Some((Box::new(session), back, mode));
            }
            None => {
                let mode = self.ready_mode();
                let (art, top) = &*self.ready_art;
                self.ready = Some(Box::new(ReadySession::with_mode(
                    art,
                    top,
                    mode,
                    Some(back),
                )));
            }
        }
    }

    /// Un tour du Garage d'avant-combat ; à sa sortie, l'écran d'avant-combat sur son bouton
    /// (au mode 2, le combat remonté si notre Robo a changé).
    fn garage_tour(&mut self, held: Buttons, touch: hadron_sim::garage::Touch, frames: u16) {
        let Some((session, back, mode)) = self.garage.as_mut() else {
            return;
        };
        let assets = if *mode == 2 {
            self.garage_ours.as_mut()
        } else {
            self.garage_foe.as_mut()
        };
        let Some(assets) = assets else {
            self.garage = None;
            return;
        };
        let hud = self.garage_hud && session.hud_ready();
        session.follow_hud(hud);
        session.garage.picked = self.garage_pick.take().filter(|_| hud);
        let tour = session.tour(assets, &mut self.pad, touch, None, i32::from(frames));
        let keys = match session.garage.key_config() {
            0 => held.bits(),
            _ => self.left_keys.game_keys(held.bits()),
        };
        self.pad.read(keys, frames);
        self.held_before = held;
        let done = match tour {
            Ok(tour) => {
                self.sounds = tour
                    .sounds
                    .iter()
                    .map(|&n| SoundRequest::Screen(n))
                    .collect();
                // Ses demandes (l'arrêt des sons communs à la sortie…) ; ni la pile ni la
                // musique des maquettes : aux modes 2 à 4, la boucle supérieure tient la
                // musique (`SEQ_PREBATTLE`, relevés `npc_win`, `npc_lose`).
                self.sounds
                    .extend(tour.music.iter().filter_map(|s| match *s {
                        hadron_sim::part_view::SoundStep::Request(r) => Some(r),
                        _ => None,
                    }));
                tour.done
            }
            Err(e) => {
                eprintln!("Garage d'avant-combat : {e:#}");
                true
            }
        };
        // Au large, le HUD du Garage (13.6) : l'écran de la 3D seul, élargi.
        let hud = self.garage_hud && session.hud_ready();
        let shots = [true, false].map(|first| {
            (hud.then(|| session.wide_shots(first)).flatten())
                .unwrap_or_else(|| (session.images(first), session.hd_images(first)))
        });
        let [first, second] = shots;
        self.shown = Some([first.0, second.0]);
        self.shown_hd = [first.1, second.1];
        self.shown_hud = None;
        if !done {
            return;
        }
        let back = *back;
        let battle = session.garage.exit_code == hadron_sim::garage::exits::BATTLE;
        // *Test Fire* : les pièces à essayer, et où revenir.
        let trial = (session.garage.test_fire_exit()).map(|exit| {
            (
                crate::test_fire_scene::loadout(&session.garage.parts, &exit),
                exit,
            )
        });
        if *mode == 2 {
            // Comme le Garage de la carte : ce que la séance a changé, rangé dans notre copie de
            // la partie (rendue à la carte, `Self::game_block`) ; le Garage relu d'après elle à
            // sa prochaine ouverture, le combat remonté si notre Robo a changé.
            let stored = self.save.as_ref().and_then(|save| {
                let before = save.game.as_ref()?.to_bytes();
                let mut block = before.clone();
                crate::garage_scene::store_session(&mut block, &self.rom, &session.garage);
                // La saleté montrée est celle de la série, pas celle de la partie.
                if self.dirt_table.is_some() {
                    let dirt = hadron_assets::DIRT_RECORDS;
                    block[dirt.clone()].copy_from_slice(&before[dirt]);
                }
                if block == before {
                    return None;
                }
                let mut save = (**save).clone();
                save.game = hadron_formats::GameBlock::from_bytes(&block).ok();
                Some(save)
            });
            if let Some(save) = stored {
                match hadron_assets::read_saved_game(&self.rom, &save) {
                    Ok(saved) => {
                        self.save = Some(Arc::new(save));
                        self.game_changed = true;
                        self.garage_ours = None;
                        // La saleté de départ suit aussi la partie (l'établi a pu la changer).
                        self.loadout = saved.loadout;
                        self.reload_fight();
                    }
                    Err(e) => eprintln!("Garage d'avant-combat : {e:#}"),
                }
            }
        }
        self.garage = None;
        if battle {
            // Start au Garage (résultat 8) : l'état `0xD`, le combat, sans l'écran d'avant-combat
            // (`UpperLoopStateGarageBySeries`) `[CRA][code lu]`.
            self.begin_fight();
            return;
        }
        if let Some((ours, exit)) = trial
            && self.begin_trial(ours, exit)
        {
            return;
        }
        let mode = self.ready_mode();
        let (art, top) = &*self.ready_art;
        self.ready = Some(Box::new(ReadySession::with_mode(
            art,
            top,
            mode,
            Some(back),
        )));
    }

    /// *Test Fire* du Garage d'avant-combat (résultats 6 et 7 : l'état `0xF`, `UpperLoopC`) : le même
    /// entraînement que depuis la carte (`sys_trial`, le mannequin `try001`), avec les pièces
    /// `ours` ; faux s'il ne se monte pas `[CRA][code lu : UpperLoopStateGarageBySeries,
    /// UpperLoopC]`.
    fn begin_trial(&mut self, ours: Loadout, exit: hadron_sim::garage::TestFireExit) -> bool {
        // La saleté du mode, comme au Garage : celle de la série, sinon celle de la partie.
        let save = self.dirt_table.as_ref().or(self.save.as_ref());
        let Some((game, system)) = save.and_then(|s| s.game.as_ref().zip(s.system.as_ref())) else {
            eprintln!("Test Fire : ni partie ni bloc système dans la séance");
            return false;
        };
        match crate::test_fire_scene::TrialSession::new(&self.rom, &ours, game, system, Some(exit))
        {
            Ok(trial) => {
                // `BattleFlowLoop` : la musique empilée, le jeu de sons du combat (`Adventure` y
                // branche les pupitres, `Self::robos`).
                self.sounds.push(SoundRequest::BgmPush);
                self.sounds.push(SoundRequest::SetLoad(3));
                let venue = hadron_assets::Venue::garage();
                let robos = [ours, venue.foe_loadout()];
                self.trial = Some((Box::new(trial), robos, venue.name));
                true
            }
            Err(e) => {
                eprintln!("Test Fire : {e:#}");
                false
            }
        }
    }

    /// Un tour de l'entraînement ; quitté (Start), le Garage d'avant-combat se rouvre sur la même
    /// entrée, ou la même liste (`UpperLoopC` au genre 1 : l'état 9) `[CRA][code lu]`.
    fn trial_tour(&mut self, held: Buttons) {
        let Some((trial, ..)) = self.trial.as_mut() else {
            return;
        };
        let left = trial.tour(held);
        self.held_before = held;
        self.sounds.clone_from(&trial.training.sounds);
        self.shown = Some([trial.images(true), trial.images(false)]);
        self.shown_hd = [trial.hd_images(true), trial.hd_images(false)];
        self.shown_hud = trial.hud();
        if left {
            // La fin de `BattleFlowLoop` : tout s'arrête, les sons des écrans, la musique dépilée.
            self.sounds.push(SoundRequest::StopEverything);
            self.sounds.push(SoundRequest::SetLoad(2));
            self.sounds.push(SoundRequest::Music(Music::Resume));
            // Le générateur que l'entraînement laisse (`RandSeed(0)` à son départ).
            self.rand = trial.training.rand.clone();
            self.garage_resume = trial.exit;
            self.trial = None;
            self.open_garage(2);
        }
    }

    /// La partie telle que le combat libre l'a laissée (0x56B8 octets), si un Garage d'avant-combat
    /// ou un combat (saleté, fiche *Story*) y a rangé quelque chose.
    pub fn game_block(&self) -> Option<Vec<u8>> {
        self.game_changed
            .then(|| self.save.as_ref()?.game.as_ref().map(|g| g.to_bytes()))
            .flatten()
    }

    /// Le combat remonté avec notre Robo et notre partie du moment (l'option d'essai des PV
    /// gardée).
    fn reload_fight(&mut self) {
        let setup = Setup {
            loadout: self.loadout.clone(),
            foe_ai: Some(self.commander.clone()),
            foe_whole: true,
            one_hp: self.fight.params.one_hp,
            save: self.dirt_table.clone().or_else(|| self.save.clone()),
            ..Setup::default()
        };
        match load_fight(&self.rom, &setup) {
            Ok(mut fight) => {
                if let Some(software) = fight.software.take() {
                    self.software = software;
                    self.software.set_mission_pause(&self.objective);
                }
                if let Some(mut ending) = fight.ending.take() {
                    ending.mission = self.conditions;
                    ending.arcade = self.ending.as_mut().and_then(|e| e.arcade.take());
                    self.ending = Some(ending);
                }
                self.fight = fight;
            }
            Err(e) => eprintln!("combat libre, Robo changé : {e:#}"),
        }
    }

    /// Le lancement depuis le cube court encore (jusqu'au coup d'envoi).
    pub fn launching(&self) -> bool {
        self.ready.is_none()
            && self.garage.is_none()
            && self.trial.is_none()
            && self.launch.as_ref().is_some_and(|l| !l.done())
    }

    /// L'entraînement lancé du Garage d'avant-combat, en lecture.
    pub fn trial_session(&self) -> Option<&crate::test_fire_scene::TrialSession> {
        self.trial.as_ref().map(|(trial, ..)| &**trial)
    }

    /// Ce que montre le HUD au large de l'écran d'avant-combat, de sa page *Score* ou de la scène de
    /// fin (13.6), s'ils sont ouverts.
    pub fn ready_hud(&self) -> Option<crate::garage_hud::GarageHudValues> {
        if let (Some(page), Some(arcade)) = (&self.score_page, &self.arcade) {
            return Some(page.hud_values(&arcade.set));
        }
        let (art, top) = &*self.ready_art;
        match &self.ready {
            Some(ready) => Some(ready.hud_values(art, top)),
            None if self.shown_hud.is_none() => self.ending.as_ref()?.hud_values(),
            None => None,
        }
    }

    /// La page *Score* de l'arcade est ouverte.
    pub fn score_open(&self) -> bool {
        self.score_page.is_some()
    }

    /// L'écran d'avant-combat est montré.
    pub fn at_ready_screen(&self) -> bool {
        self.ready.is_some()
    }

    /// Le Garage d'avant-combat ouvert et ce qu'il lit (le HUD au large, 13.6).
    pub fn garage_shown(
        &self,
    ) -> Option<(
        &crate::garage_scene::GarageSession,
        &crate::garage_scene::GarageAssets,
    )> {
        let (session, _, mode) = self.garage.as_ref()?;
        let assets = if *mode == 2 {
            &self.garage_ours
        } else {
            &self.garage_foe
        };
        Some((session, assets.as_deref()?))
    }

    /// La séance du Garage d'avant-combat ouverte, en lecture.
    pub fn garage_session(&self) -> Option<&crate::garage_scene::GarageSession> {
        self.garage.as_ref().map(|(s, _, _)| &**s)
    }

    /// Pour les juges : le premier pas de la scène de fin en cours à l'image `frame` (depuis le
    /// verdict), la durée du chargement mesurée dans le relevé (non imitée par le client).
    pub fn set_ending_first_step(&mut self, frame: u32) {
        if let Some(ending) = self.ending.as_mut() {
            ending.set_first_step(frame);
        }
    }

    /// Pour les juges : le panneau de l'arcade créé `images` images après le verdict dans le
    /// relevé (la préparation de la scène, que suit l'horloge du panneau, vient juste après).
    pub fn set_ending_arcade_panel_created(&mut self, images: u32) {
        if let Some(ending) = self.ending.as_mut() {
            ending.set_prepared(hadron_sim::ending::prepared_after_arcade_panel(images));
        }
    }

    /// Pour les juges : la scène de fin joue les images de chaque tour (un tour d'une image
    /// compris) et fait son pas à la dernière, comme le jeu ; le premier pas reste celui de
    /// [`FreeBattleSession::set_ending_first_step`].
    pub fn follow_ending_tours(&mut self) {
        self.follow_tours = true;
    }

    /// Pour les juges (voir [`FreeBattleSession::follow_ending_tours`]) : les images que le
    /// fondu du grand mot compte au prochain tour (`Finale::frame_at_tour`).
    pub fn set_ending_tour_elapsed(&mut self, images: u32) {
        self.tour_elapsed = Some(images);
    }

    /// Pour les juges (voir [`FreeBattleSession::follow_ending_tours`]) : l'échange de tampons
    /// du tour qui vient de finir prend effet `images` images plus tard (`Ending::delay_swap`).
    pub fn delay_ending_swap(&mut self, images: u32) {
        if let Some(ending) = self.ending.as_mut() {
            ending.delay_swap(images);
        }
    }

    /// La scène de fin chargée (pour les juges : sa liste de polygones).
    pub fn end_scene_mut(&mut self) -> Option<&mut crate::ending::EndScene> {
        self.ending.as_deref_mut().map(|e| &mut e.scene)
    }

    /// L'état de la scène de fin en cours (pour les juges).
    pub fn finale(&self) -> Option<hadron_sim::ending::Finale> {
        self.ending.as_ref()?.finale()
    }

    /// Les vitrines du Garage d'avant-combat (notre Robo, celui de l'adversaire), pour les juges
    /// (garder leurs polygones).
    pub fn garage_painters_mut(
        &mut self,
    ) -> impl Iterator<Item = &mut crate::garage_list::ShowcasePainter> {
        [self.garage_ours.as_mut(), self.garage_foe.as_mut()]
            .into_iter()
            .flatten()
            .map(|a| &mut a.painter)
    }

    /// Le Garage d'avant-combat est ouvert (son mode).
    pub fn garage_mode(&self) -> Option<u8> {
        self.garage.as_ref().map(|(s, _, _)| {
            use hadron_sim::garage::flags;
            match s.garage.flags {
                f if f & flags::SHOWN != 0 => 4,
                f if f & flags::ENEMY != 0 => 3,
                _ => 2,
            }
        })
    }

    /// La dernière image du combat, dessinée au tour de sortie et pas encore montrée (le rêve :
    /// la fin du fondu, EXP-073) : à la première image du tour suivant ou à la seconde.
    pub fn exit_images(&self, first: bool) -> Option<(Vec<u8>, Vec<u8>)> {
        self.pending
            .as_ref()
            .map(|p| p[usize::from(!first)].clone())
    }

    /// Les chiffres du HUD « un seul écran » de l'image montrée (13.5) ; `None` hors d'un tour
    /// de combat.
    pub fn hud(&self) -> Option<crate::hud_wide::HudValues> {
        // Le rêve commence sans écran d'avant-combat : son premier tour, encore noir, a déjà le
        // HUD qui vient.
        let coming = || self.pending_hud.clone().filter(|_| self.rules.dream);
        self.shown_hud.clone().or_else(coming)
    }

    /// Les recettes haute définition (haut, bas) des écrans de [`Self::images`] (13.5).
    pub fn hd_images(&self, first: bool) -> Recipes {
        self.shown_hd[usize::from(!first)].clone()
    }

    /// Les deux écrans (RGBA, 256 × 192) à la première image du tour ou à la seconde ; noirs
    /// avant le premier dessin.
    pub fn images(&self, first: bool) -> (Vec<u8>, Vec<u8>) {
        let shown = self.shown.as_ref().map(|s| s[usize::from(!first)].clone());
        shown.unwrap_or_else(|| {
            let mut black = vec![0; 256 * 192 * 4];
            black.iter_mut().skip(3).step_by(4).for_each(|a| *a = 0xFF);
            (black.clone(), black)
        })
    }
}

/// Le combat monté (comme le client autonome) : les deux Robos, l'arène, les PV et le temps des
/// règles `rules` (l'option d'essai des PV à 1 par-dessus), le générateur parti de `seed`, le
/// lancement.
fn start(
    fight: &Fight,
    rules: &hadron_assets::BattleRules,
    (keys, rear): (hadron_sim::KeyConfig, bool),
    mode: u8,
    seed: u32,
    prep: Option<&hadron_assets::FusionPrep>,
) -> (Training, Option<Launch>) {
    let mut training = fight
        .params
        .duel()
        .with_start_hp(rules.start_hp)
        .with_hp(fight.params.one_hp.apply(rules.start_hp))
        .with_terrain(fight.arena.terrain.clone())
        .with_arena(fight.arena.motion.clone())
        .with_poser(fight.arena.poser.clone());
    training.time_limit = rules.time_limit;
    training.game_mode = mode;
    training.set_options(keys, rear);
    training.rand = hadron_sim::Rand::from_seed(seed);
    if let Some(prep) = prep {
        prep.apply(&mut training);
    }
    let launch = fight
        .launch_data
        .as_ref()
        .map(|data: &Arc<LaunchData>| Launch::start(data.clone(), &mut training));
    (training, launch)
}
