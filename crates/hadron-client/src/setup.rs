//! Le réglage d'un combat et la recette qui le prépare (Phase 8, sous-étape 7, palier 2).
//!
//! Image : le **réglage** est la fiche de match (où, avec quel Robo, quel handicap) ; la
//! **recette** ([`load_fight`]) va chercher dans la ROM tout ce qu'il faut pour ce match.
//! La ligne de commande et le banc d'essai remplissent la même fiche et suivent la même
//! recette : le banc lance donc exactement le combat que la ligne de commande lancerait
//! (ADR-0011).

use std::sync::Arc;

use anyhow::Context;
use hadron_rom::Rom;
use hadron_sim::ai::Profile;
use hadron_sim::handicap::Handicap;

use crate::animation::Actor;
use crate::training::{Arena, load_actors, load_arena};
use hadron_assets::Loadout;
use hadron_assets::Venue;
use hadron_assets::load_launch;
use hadron_assets::{OurParams, load_our_params};
use hadron_sim::training::launch::LaunchData;
use hadron_sim::training::mind::FoeMind;
use hadron_sim::training::{FusionChoice, OneHp};

/// L'arène par défaut : celle du garage, où ont été faits la plupart des relevés.
pub const DEFAULT_ARENA: &str = "stage018";

/// Le réglage d'un combat.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Setup {
    /// La fiche de l'arène (`stage018`, `stage001`…).
    pub arena: String,
    /// Notre Robo : corps et quatre pièces.
    pub loadout: Loadout,
    /// Le handicap de l'adversaire (EXP-033).
    pub handicap: Handicap,
    /// Option d'essai : partir avec 1 PV (nous, l'adversaire).
    pub one_hp: OneHp,
    /// La Fusion pure : permise ou non, jauge pleine au départ ou non.
    pub fusion: FusionChoice,
    /// Option d'essai : l'apparition du canon imposée (0 « pop », 1 toupie, 2 chute) ;
    /// `None` : tirée au hasard, comme le jeu (EXP-053).
    pub cannon_intro: Option<u8>,
    /// Option d'essai : la fiche d'IA de l'adversaire (`perform/commander` : `freHFA`,
    /// `cmd045`…) à la place de celle de l'arène ; seule l'IA change, pas son Robo.
    /// `None` : celle de l'arène (`try001` au garage, `cmd002` dans `stage001`).
    pub foe_ai: Option<String>,
    /// Option d'essai du banc : les réglages d'IA de l'adversaire retouchés un par un (panneau
    /// « Réglages de l'IA »), à la place de ceux de la fiche. `None` : la fiche telle quelle.
    pub foe_tuning: Option<Profile>,
    /// Option d'essai, avec `foe_ai` : l'adversaire entier de la fiche, son Robo (corps et
    /// quatre pièces) et son arène, à la place de l'arène choisie et de son adversaire.
    pub foe_whole: bool,
    /// La sauvegarde (EXP-066) : la saleté de départ de nos pièces en vrai combat y est lue
    /// ([`hadron_assets::StartDirt`]). `None` : pièces propres (les relevés de l'arène de test).
    pub save: Option<Arc<hadron_formats::Save>>,
}

impl Default for Setup {
    fn default() -> Self {
        Self {
            arena: DEFAULT_ARENA.to_owned(),
            loadout: Loadout::default(),
            handicap: Handicap::Off,
            one_hp: OneHp::default(),
            fusion: FusionChoice::default(),
            cannon_intro: None,
            foe_ai: None,
            foe_tuning: None,
            foe_whole: false,
            save: None,
        }
    }
}

impl Setup {
    /// Vérifie que l'arène et les cinq fiches de l'équipement existent ; sinon, l'erreur
    /// donne la liste des fiches de la famille en faute.
    pub fn check(&self, rom: &Rom) -> anyhow::Result<()> {
        let names = hadron_assets::stage_names(rom);
        if !names.contains(&self.arena) {
            anyhow::bail!(
                "arène {} : fiche inconnue (fiches de la ROM : {})",
                self.arena,
                names.join(", ")
            );
        }
        self.loadout.check(rom)?;
        if let Some(ai) = &self.foe_ai {
            let names = hadron_assets::sheet_names(rom, "commander");
            if !names.contains(ai) {
                anyhow::bail!("IA {ai} : fiche inconnue (fiches perform/commander de la ROM)");
            }
        }
        Ok(())
    }
}

/// Tout ce qu'un combat lit dans la ROM, prêt à confier à la partie graphique.
pub struct Fight {
    /// Les deux Robos assemblés et leurs animations (le nôtre, puis l'adversaire).
    pub actors: (Actor, Actor),
    /// L'arène : modèle affiché, collisions, ce qui bouge, de quoi poser notre Robo.
    pub arena: Arena,
    /// Les réglages des deux Robos, le lieu, le handicap.
    pub params: OurParams,
    /// Le lancement depuis le cube, si l'arène en a un (EXP-034). Un film n'en veut pas :
    /// au client de le retirer.
    pub launch_data: Option<Arc<LaunchData>>,
    /// L'ouverture d'une arène sans lancement : l'esprit de l'adversaire et le trajet de
    /// l'intro ; avec un lancement, c'est lui qui crée l'esprit. Un film n'en veut pas (il
    /// impose la manette de l'adversaire) : au client de la retirer.
    pub opening: Option<Opening>,
    /// La scène pour le rastériseur logiciel (Phase 9, ADR-0012) ; `None` si elle n'a pas pu
    /// être préparée (le client dessine alors tout sur la carte graphique).
    pub software: Option<Box<crate::software::SoftwareScene>>,
    /// La scène de fin du combat (EXP-041), jouée après le verdict avec le dessin fidèle ;
    /// `None` si elle n'a pas pu être préparée.
    pub ending: Option<Box<crate::ending::Ending>>,
    /// Le son du combat (EXP-057, palier 5) ; `None` s'il n'a pas pu être préparé.
    pub sound: Option<hadron_assets::BattleSound>,
}

/// L'ouverture d'un combat sans lancement (EXP-062) : l'esprit de l'adversaire du profil de
/// l'affiche (`try001` pour l'arène de test, EXP-059) et le trajet de l'intro de l'arène.
#[derive(Clone, Debug)]
pub struct Opening {
    pub mind: FoeMind,
    pub intro: Option<Arc<hadron_sim::camera::IntroPath>>,
}

impl Opening {
    /// Pose l'esprit et l'ouverture dans un combat neuf (`Training::open_without_launch`).
    pub fn apply(&self, training: &mut hadron_sim::training::Training) {
        training.mind = Some(self.mind.clone());
        training.open_without_launch(self.intro.clone());
    }
}

/// Prépare le combat de `setup` : vérifie la fiche, puis lit dans la ROM le lieu, les deux
/// Robos, l'arène, les réglages et le lancement.
pub fn load_fight(rom: &Rom, setup: &Setup) -> anyhow::Result<Fight> {
    setup.check(rom)?;
    let loadout = &setup.loadout;
    // L'adversaire entier (`foe_whole`) : son Robo et son arène, lus dans sa fiche.
    let whole = match (&setup.foe_ai, setup.foe_whole) {
        (Some(ai), true) => Some(
            hadron_assets::load_commander_robo(rom, ai)
                .with_context(|| format!("adversaire {ai}"))?,
        ),
        _ => None,
    };
    let arena_name = whole.as_ref().map_or(&setup.arena, |(_, stage)| stage);
    let mut venue = Venue::load(rom, arena_name).with_context(|| format!("arène {arena_name}"))?;
    // L'IA imposée remplace celle de l'affiche : l'ouverture (ci-dessous) et le lancement
    // (`load_launch`) la lisent tous deux dans l'affiche.
    if let Some(ai) = &setup.foe_ai {
        venue.foe_profile = ai.clone();
    }
    if let Some((foe, _)) = whole {
        foe.check(rom).context("Robo de l'adversaire")?;
        venue.set_foe(rom, foe).context("Robo de l'adversaire")?;
    }
    let actors =
        load_actors(rom, &venue, loadout).with_context(|| format!("équipement {loadout}"))?;
    let arena =
        load_arena(rom, &venue, loadout).with_context(|| format!("arène {}", venue.name))?;
    let mut params = OurParams {
        handicap: setup.handicap,
        one_hp: setup.one_hp,
        ..load_our_params(rom, &venue, loadout).with_context(|| format!("réglages {loadout}"))?
    };
    params.fusion.soul = setup.fusion.soul(params.fusion.soul.max);
    // La saleté de départ : celle de la sauvegarde (EXP-063, EXP-066).
    if let Some(game) = setup.save.as_ref().and_then(|save| save.game.as_ref()) {
        hadron_assets::StartDirt::of(rom, game, loadout).apply(&mut params.fusion);
    }
    // Les réglages de l'IA : ceux retouchés dans le banc, sinon ceux de la fiche.
    let profile = match setup.foe_tuning {
        Some(profile) => profile,
        None => hadron_assets::load_ai_profile(rom, &venue.foe_profile).context("profil d'IA")?,
    };
    // Le lancement ne dépend que du corps (son squelette dans le dé), et de l'IA qu'il donne
    // à l'esprit de l'adversaire.
    let launch_data = match venue.launch {
        Some(_) => {
            let mut data = load_launch(rom, &venue, &loadout.body)
                .context("lancement")?
                .with_cannon_intro(setup.cannon_intro);
            data.foe_profile = Some(profile);
            Some(Arc::new(data))
        }
        None => None,
    };
    let opening = match venue.launch {
        Some(_) => None,
        None => Some(Opening {
            mind: FoeMind::new(
                profile,
                Some(
                    hadron_assets::load_charge_params(
                        rom,
                        &hadron_assets::body_sheet(&venue.foe_body),
                        0,
                    )
                    .context("attaque chargée de l'adversaire")?,
                ),
            ),
            intro: match venue.intro.as_deref() {
                Some(name) => Some(Arc::new(
                    hadron_assets::load_intro_path(rom, name).context("trajet de l'intro")?,
                )),
                None => None,
            },
        }),
    };
    // Le seul dessin du combat (l'ancien, par la carte graphique, est retiré) : sans lui, pas de
    // combat.
    let software = Some(Box::new(
        crate::software::SoftwareScene::load(rom, &venue, loadout)
            .context("préparation du rastériseur logiciel")?,
    ));
    // La scène de fin (EXP-041), préparée d'avance comme la scène logicielle ; si elle ne se
    // prépare pas, le combat finit sur l'écran blanc, comme avant.
    let start_dirt = params.fusion.dirt.as_ref().map_or(
        hadron_assets::DirtLevels::CLEAN,
        hadron_assets::DirtLevels::of_dirt,
    );
    let ending = crate::ending::Ending::load(rom, &venue, loadout, &start_dirt)
        .inspect_err(|error| eprintln!("scène de fin indisponible ({error:#})"))
        .ok()
        .map(Box::new);
    // Le son du combat : nos pupitres, ceux de l'adversaire, la table de l'arène.
    let foe = venue.foe_loadout();
    let sound = hadron_assets::BattleSound::new(rom, [loadout, &foe], &venue.name)
        .inspect_err(|error| eprintln!("son indisponible ({error:#})"))
        .ok();
    Ok(Fight {
        actors,
        arena,
        params,
        launch_data,
        opening,
        software,
        ending,
        sound,
    })
}
