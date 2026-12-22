//! Les démos de combat de l'écran-titre (EXP-068, partie f) : la table des démos du programme
//! ARM9, et le match qu'une de ses lignes prépare.
//!
//! Image : une démo est un vrai combat où notre Robo joue seul, avec des touches enregistrées,
//! contre l'IA du jeu. La ligne de la table est la fiche du spectacle : qui se bat (deux fiches
//! `perform/commander`, qui donnent aussi l'arène), avec quelle graine, quelles touches, et
//! combien de temps avant le fondu de fin.
//!
//! Les films de combos de Notes (*Movies*) sont des démos d'une autre fiche
//! (`perform/combo/cmb001` à `cmb022`) : [`Demo::combo`].

use std::sync::Arc;

use hadron_formats::FormatError;
use hadron_rom::Rom;
use hadron_sim::Rand;
use hadron_sim::training::Training;
use hadron_sim::training::mind::FoeMind;

use crate::saved::{arm9_text, arm9_word};
use crate::{AssetError, Loadout, Venue, VenueError, body_sheet, plain_file};

/// La table des démos (`g_demoTable`) : des lignes de `0x3C` octets (`DemoEntry`), jouées
/// l'une après l'autre par l'écran-titre `[CRA][code lu, EXP-068]`.
const DEMO_TABLE: u32 = 0x020B_BEC0;
const DEMO_LINE: u32 = 0x3C;
/// Le nombre de démos de combat (rang 0 puis 1 en alternance, `Main`).
pub const DEMO_COUNT: usize = 2;
/// La ligne suivante de la table : le dernier film de *Movies*, « Soulboost » ([`Demo::combo`]).
const SOULBOOST_LINE: usize = 2;

/// Les règles des démos : la fiche n° 2 de la table qui commence par `sys_trial`
/// (`BattleSeriesLoadTrialSheet(2)`, demande `0xC`, `0x020AF5FC`) `[CRA][code lu]`.
const DEMO_RULES: &str = "perform/subject/sys_demo.bin";
/// La fiche de combat des démos : la n° 6 de la table qui commence par `scenario`
/// (`BattleSeriesLoadScenario(6)`, `0x020AF6FC`), dont `0x30` octets sont recopiés dans la
/// série (`UpperLoopState + 0xD9C`, la `battle_entry` de la fiche de match) `[CRA][code lu]`.
const DEMO_BATTLE: &str = "perform/rule/demo.bin";

/// Une ligne de la table des démos (`DemoEntry`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DemoLine {
    /// La fiche de notre Robo (`dem001`, `dem003`).
    pub ours: String,
    /// La fiche de l'adversaire, mené par l'IA (`dem002`, `dem004`).
    pub foe: String,
    /// La graine du combat (`+0x10`).
    pub seed: u32,
    /// Les touches enregistrées : `title/<nom>.binlz` (`btl01`, `btl02`).
    pub replay: String,
    /// La durée avant le fondu de fin, en secondes (`+0x34`).
    pub seconds: u32,
    /// Pas d'icône « Touch to Start!! » sur l'écran du bas (`+0x38` non nul).
    pub no_icon: bool,
}

/// Le nombre de films de combos de *Movies* : `perform/combo/cmb%03d`, 1 à 21, puis « Soulboost ».
pub const COMBO_FILMS: usize = 22;
/// L'adversaire des films de combos : la fiche d'IA sans action (`0x020B7334`).
const COMBO_FOE: &str = "freOFF";

impl DemoLine {
    /// La ligne de rang `rank` (0 ou 1), lue dans le programme ARM9.
    pub fn load(rom: &Rom, rank: usize) -> Result<Self, AssetError> {
        let missing = || AssetError::NotInArm9(format!("g_demoTable, ligne {rank}"));
        if rank > SOULBOOST_LINE {
            return Err(missing());
        }
        let at = DEMO_TABLE + DEMO_LINE * rank as u32;
        // Les noms : 8 octets terminés par un `00` ; les nombres : des mots de 32 bits.
        let text = |offset| {
            arm9_text(rom, at + offset)
                .map(str::to_owned)
                .ok_or_else(missing)
        };
        let word = |offset| arm9_word(rom, at + offset).ok_or_else(missing);
        Ok(Self {
            ours: text(0x00)?,
            foe: text(0x08)?,
            seed: word(0x10)?,
            replay: text(0x14)?,
            seconds: word(0x34)?,
            no_icon: word(0x38)? != 0,
        })
    }
}

/// Une démo prête à jouer : sa ligne, notre Robo, et l'affiche (l'arène et l'adversaire des
/// fiches, sans lancement).
#[derive(Clone, Debug)]
pub struct Demo {
    pub line: DemoLine,
    /// Notre Robo : le corps et les quatre pièces de sa fiche.
    pub ours: Loadout,
    /// L'arène de notre fiche et l'adversaire de la sienne (son Robo, son IA) ; ni cube ni
    /// lancement : la fiche de match du mode 9 baisse le drapeau `0x80000`.
    pub venue: Venue,
    /// La limite de temps du match, en secondes ([`Training::time_limit`]).
    pub time_limit: u32,
    /// Un film de combo (match en mode 10) : seul l'adversaire a un cerveau, les deux Robos ont la
    /// Fusion de la fiche de combat, la nôtre vide.
    pub combo: bool,
}

impl Demo {
    /// La démo de rang `rank` (0 ou 1) `[CRA][code lu ; EXP-068]` : `UpperLoopSeed` (série 9)
    /// prend les deux fiches de la ligne ; `MatchSetupFromRequest` (mode 9) en tire les Robos et
    /// l'arène (celle de notre fiche).
    pub fn load(rom: &Rom, rank: usize) -> Result<Self, VenueError> {
        let line = DemoLine::load(rom, rank)?;
        let (ours, stage) = crate::load_commander_robo(rom, &line.ours)?;
        let (foe, _) = crate::load_commander_robo(rom, &line.foe)?;
        let mut venue = Venue::load(rom, &stage)?;
        // Sans lancement, les Robos partent des repères de l'arène (pas des places de
        // `Venue::real`, relevées après un lancement dans `stage001`).
        if let Some(site) = venue.launch.take() {
            [venue.our_start, venue.foe_start] = site.starts;
        }
        venue.foe_profile.clone_from(&line.foe);
        venue.set_foe(rom, foe)?;
        Ok(Self {
            line,
            ours,
            venue,
            time_limit: time_limit(rom)?,
            combo: false,
        })
    }

    /// Le film de combo `n` (1 à 22) de Notes. Le dernier, « Soulboost » (état `0x2C`), est une démo
    /// de combat de l'écran-titre : la demande `0xC` et la troisième ligne de leur table
    /// (`0x020BBF38`) `[CRA][code lu ; CONFIRMÉ EXP-074 : notes_soulboost]` ; la fiche `cmb022` de la
    /// ROM, aux places hors de son arène, n'est jamais jouée. Les autres (`GameFlowLoop`, états
    /// `0x17` à `0x2B` : la demande `0xE`, `MatchSetupFromRequest` en mode 10) : la fiche de 132 octets
    /// `perform/combo/cmb%03d` donne les touches (`title/<nom>.binlz`, `+0x00`), l'arène (`+0x08`),
    /// les pièces des deux Robos (`+0x14`, `+0x3C`), leurs places (`+0x64`, `+0x70`), la durée en
    /// secondes (`+0x7C`) et la graine (`+0x80`) `[CRA][code lu ; CONFIRMÉ EXP-074 :
    /// notes_movies]`.
    pub fn combo(rom: &Rom, n: usize) -> Result<Self, VenueError> {
        if n == COMBO_FILMS {
            return Self::load(rom, SOULBOOST_LINE);
        }
        let path = format!("perform/combo/cmb{n:03}.bin");
        let sheet = plain_file(rom, &path)?;
        if sheet.len() != COMBO_SIZE {
            return Err(AssetError::Format {
                path,
                source: FormatError::WrongSize {
                    expected: COMBO_SIZE,
                    found: sheet.len(),
                },
            }
            .into());
        }
        let text = |at: usize, len: usize| hadron_formats::text(&sheet[at..at + len]);
        let word = |at: usize| {
            i32::from_le_bytes([sheet[at], sheet[at + 1], sheet[at + 2], sheet[at + 3]])
        };
        let loadout = |at: usize| Loadout {
            body: text(at, 8),
            gun: text(at + 8, 8),
            bomb: text(at + 16, 8),
            pod: text(at + 24, 8),
            legs: text(at + 32, 8),
        };
        let place = |at: usize| hadron_fx::Vec3::from_raw([word(at), word(at + 4), word(at + 8)]);
        let mut venue = Venue::load(rom, &text(0x08, 12))?;
        venue.launch = None;
        venue.foe_profile = COMBO_FOE.to_owned();
        venue.set_foe(rom, loadout(0x3C))?;
        (venue.our_start, venue.foe_start) = (place(0x64), place(0x70));
        Ok(Self {
            line: DemoLine {
                ours: String::new(),
                foe: COMBO_FOE.to_owned(),
                seed: word(0x80) as u32,
                replay: text(0x00, 8),
                seconds: word(0x7C) as u32,
                no_icon: true,
            },
            ours: loadout(0x14),
            venue,
            time_limit: time_limit(rom)?,
            combo: true,
        })
    }

    /// Le combat de la démo, ouvert (phase 0 au premier tour), comme `CombatMain` en mode 9 :
    /// la graine de la ligne, puis l'ouverture sans lancement de l'arène de test (un tirage,
    /// deux tours sans pas, la caméra sur le trajet de l'intro) `[CRA][code lu ; CONFIRMÉ
    /// EXP-068]` (les lignes `AI` et `C` des deux carnets). Notre Robo attend sa manette ;
    /// l'adversaire, l'esprit du profil de sa fiche.
    ///
    /// Le reste vient des règles du mode 9 `[CRA][code lu]` : la Fusion pure permise et pleine
    /// au départ pour les deux (`ModeRatingGet()` = 0x100 en mode de jeu 8, fiche adverse
    /// `+0xA0` = 256), la saleté coupée (`S + 0x32C` = 0 dans les carnets, comme dans l'arène
    /// de test), le KO permis (`sys_demo [3]` = 0).
    // Les PV imposés par les règles (`sys_demo [1]`, `[2]` = 0x100, soit 1 000) sont ceux du
    // duel : `sys_demo` est la seule fiche des démos, et ses deux valeurs valent 0x100.
    pub fn start(&self, rom: &Rom) -> Result<Training, AssetError> {
        let body = self.ours.body.as_str();
        let mut params = crate::load_our_params(rom, &self.venue, &self.ours)?;
        params.fusion.dirt = None;
        // Un film de combo : notre jauge part vide (aucun départ dans sa demande).
        if self.combo {
            params.fusion.soul.gauge = 0;
        }
        if let Some(fusion) = &mut params.foe.fusion {
            fusion.dirt = None;
        }
        let terrain = crate::load_terrain(rom, &self.venue, body)?;
        let motion = crate::load_arena_motion(
            rom,
            &self.venue.model,
            self.venue.belt_speed,
            &terrain.world,
        )?;
        let gun_model = crate::gun_model_path(rom, &self.ours.gun)?;
        let poser = crate::load_body_poser(rom, body, &gun_model)?;
        let mut training = params
            .duel()
            .with_terrain(Arc::new(terrain))
            .with_arena(motion)
            .with_poser(Arc::new(poser));
        training.time_limit = self.time_limit;
        training.demo_seconds = Some(self.line.seconds);
        // Les deux cerveaux ont une fiche (`MatchSetupSetTryName` 0 et 1) : seul l'adversaire
        // pense, mais le nôtre relève les repères comme lui.
        // (Un film de combo : notre Robo n'en a pas.)
        training.mind = Some(FoeMind {
            our_profile: if self.combo {
                None
            } else {
                Some(crate::load_ai_profile(rom, &self.line.ours)?)
            },
            ..FoeMind::new(
                crate::load_ai_profile(rom, &self.line.foe)?,
                Some(crate::load_charge_params(
                    rom,
                    &body_sheet(&self.venue.foe_body),
                    crate::CLEAN,
                )?),
            )
        });
        training.rand = Rand::from_seed(self.line.seed);
        let intro = match self.venue.intro.as_deref() {
            Some(name) => Some(Arc::new(crate::load_intro_path(rom, name)?)),
            None => None,
        };
        training.open_without_launch(intro);
        // Un film de combo : `MatchStart` (drapeau `0x4000`) range les places de la fiche sans
        // recalculer le centre des corps (`RoboPlaceAt`), resté à l'origine pour les deux : la
        // poussée des deux tours d'ouverture les croit l'un dans l'autre et les écarte
        // `[CRA][code lu ; CONFIRMÉ EXP-074 : notes_movies]`.
        if self.combo {
            // Le mode du match : `SEQ_BATTLESTART` avant le premier tour (pas en mode 9).
            training.game_mode = 10;
            training.centers = Some(Default::default());
        }
        Ok(training)
    }
}

/// La taille d'une fiche `perform/combo`.
const COMBO_SIZE: usize = 0x84;

/// Les touches enregistrées d'une démo (`title/<nom>.binlz`, chargées par `PadReplayBegin(1)`) :
/// des enregistrements de 10 octets, la manette (`u16`) puis l'état du stylet (`x`, `y`, posé,
/// un mot de plus, `u16` chacun) `[CRA][code lu ; CONFIRMÉ EXP-068]`. Passé la fin, le jeu
/// rend 0.
#[derive(Clone, Debug)]
pub struct Replay(Vec<u8>);

impl Replay {
    /// Les touches `title/<name>.binlz` (`btl01`, `btl02`).
    pub fn load(rom: &Rom, name: &str) -> Result<Self, AssetError> {
        plain_file(rom, &format!("title/{name}.binlz")).map(Self)
    }

    /// Le mot de 16 bits `at` de l'enregistrement `n` (0 passé la fin).
    fn half(&self, n: usize, at: usize) -> u16 {
        let i = n * 10 + at;
        self.0
            .get(i..i + 2)
            .map_or(0, |b| u16::from_le_bytes([b[0], b[1]]))
    }

    /// La manette de l'enregistrement `n`.
    pub fn buttons(&self, n: usize) -> hadron_sim::Buttons {
        hadron_sim::Buttons::from_bits(self.half(n, 0))
    }

    /// La manette de l'enregistrement `n`, en mot brut (`PadReplayRead`).
    pub fn pad_word(&self, n: usize) -> u16 {
        self.half(n, 0)
    }

    /// Le relevé du stylet de l'enregistrement `n`, `[x, y, posé, validité]`
    /// (`PadReplayReadTouch` ; zéros passé la fin). Au Garage (démos `grg01`, `grg02`), le tour
    /// n (1 le premier de la boucle) lit la manette de l'enregistrement n − 1 et le stylet de
    /// l'enregistrement n `[CRA][code lu ; CONFIRMÉ EXP-067 G7]`.
    pub fn sample(&self, n: usize) -> [u16; 4] {
        std::array::from_fn(|k| self.half(n, 2 + 2 * k))
    }

    /// Le stylet posé dans l'enregistrement `n`.
    pub fn touched(&self, n: usize) -> bool {
        self.half(n, 6) != 0
    }

    /// Ce que lit la fin du tour `k` du combat, pour le tour k + 1 (`ReadCombatPad`) : la
    /// manette de l'enregistrement 2k + 1, le stylet de celui d'après `[CRA][CONFIRMÉ EXP-068]`
    /// (f-b, f-c2). La lecture d'avant la boucle prend l'enregistrement 0 ; chaque tour en
    /// consomme deux, `ReadPad` lisant l'autre à l'image du milieu.
    pub fn turn_input(&self, k: usize) -> (hadron_sim::Buttons, bool) {
        (self.buttons(2 * k + 1), self.touched(2 * k + 2))
    }
}

/// La limite de temps des démos (`MatchSetupFromRequest`, mode 9) : celle des règles
/// (`sys_demo`, mot 8) si elles en imposent une, sinon (−2) celle de la fiche de combat (`+4`) ;
/// −1 (sans limite) et 0 (pas de pendule) donnent 0 `[CRA][code lu]` (120 s : la pendule part
/// de 3 600).
fn time_limit(rom: &Rom) -> Result<u32, AssetError> {
    let word = |path: &str, at: usize| -> Result<i32, AssetError> {
        let bytes = plain_file(rom, path)?;
        bytes
            .get(at..at + 4)
            .map(|b| i32::from_le_bytes([b[0], b[1], b[2], b[3]]))
            .ok_or_else(|| AssetError::Format {
                path: path.to_owned(),
                source: FormatError::WrongSize {
                    expected: at + 4,
                    found: bytes.len(),
                },
            })
    };
    let limit = match word(DEMO_RULES, 0x20)? {
        -2 => word(DEMO_BATTLE, 4)?,
        limit => limit,
    };
    Ok(limit.max(0) as u32)
}
