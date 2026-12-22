//! Le combat libre de la borne (12.5, EXP-073 ; `docs/re/systems/combat-libre.md`) : ce que
//! ses écrans lisent dans la ROM et dans la partie.

use std::sync::Arc;

use hadron_formats::GameBlock;
use hadron_rom::Rom;
use hadron_sim::Rand;
use hadron_sim::arena_select::{ArenaCell, ArenaSelect, RANDOM_RULE};
use hadron_sim::training::Training;
use hadron_sim::training::mind::FoeMind;

use crate::saved::{arm9_text, arm9_word, genre_catalog, part_flags};
use crate::{BattleRules, CLEAN, Loadout, Venue, VenueError, body_sheet};

/// Les règles du combat libre de la borne (`perform/subject/sys_free.bin`) et le mode de son
/// match (`Match + 0xCC`) `[CRA][CONFIRMÉ EXP-073]`.
pub const KIOSK_RULES: &str = "sys_free";
pub const KIOSK_MODE: u8 = 7;

/// Le genre des arènes dans les catalogues du programme (catégorie `0xC`).
const ARENAS: u32 = 12;

/// L'écran du choix de l'arène pour la partie `game` `[CRA][code lu ; CONFIRMÉ EXP-073]`.
///
/// Image : on feuillette le catalogue des 49 arènes du programme et on ne garde que celles que
/// la partie a vues **et** possède (drapeaux 3, `PartListCountInGroup(0xC, 3, 0)`).
///
/// - Les cases suivent l'ordre de la liste (`PartInfoGetByListPositionByFlags`) : par groupe
///   (1 à 20, le mot d'avant le nom dans la ligne de 20 octets), puis par rang du catalogue.
/// - Le tirage de *Random Select* (`PartRandomPick(0xC, 3, 0x1C)`) suit, lui, le rang du
///   catalogue seul, et ne garde que les arènes dont les attributs (`+0xC` de la ligne)
///   croisent `0x1C`.
pub fn load_arena_select(rom: &Rom, game: &GameBlock) -> ArenaSelect {
    let (table, count) = genre_catalog(ARENAS).expect("le catalogue des arènes");
    let flags = part_flags(game, ARENAS);
    let word = |at: u32| arm9_word(rom, at).unwrap_or(0);
    // (groupe, fichier, attributs) de chaque arène possédée, dans l'ordre du catalogue.
    let owned: Vec<(u32, String, u32)> = (0..count)
        .filter(|&k| flags.get(k).copied().unwrap_or(0) & 3 == 3)
        .map(|k| {
            let at = table + 20 * k as u32;
            let file = arm9_text(rom, word(at)).unwrap_or("").to_owned();
            (word(at - 4), file, word(at + 0xC))
        })
        .collect();
    let mut listed: Vec<&(u32, String, u32)> =
        owned.iter().filter(|a| (1..=20).contains(&a.0)).collect();
    // (Tri stable : le rang du catalogue départage les arènes d'un même groupe.)
    listed.sort_by_key(|a| a.0);
    let cells = listed
        .into_iter()
        .map(|a| ArenaCell {
            file: a.1.clone(),
            usable: true,
        })
        .collect();
    let random = owned
        .iter()
        .filter(|a| a.2 & RANDOM_RULE != 0)
        .map(|a| a.1.clone())
        .collect();
    ArenaSelect::new(cells, random)
}

/// Les places en mémoire vidéo du moteur B au choix de l'arène (`ArenaSelectBgLoadAll`,
/// `ArenaSelectThumbLoad` ; registres relevés : `BG0CNT` à `BG3CNT` = `0x1883`, `0x1991`,
/// `0x5A12`, `0x5B10`) `[CRA][code lu ; CONFIRMÉ EXP-073 : états 2D,
/// traces/teleport/free_quit/probe2d]`.
pub mod arena_vram {
    /// Les tuiles du fond 0 sont en 0 ; ici celles des trois autres plans (`bg1_s.NCGR`).
    pub const SHARED_TILES: usize = 0x10000;
    /// Les cartes des plans 0 à 3.
    pub const MAPS: [usize; 4] = [0xC000, 0xC800, 0xD000, 0xD800];
    /// La vignette de la case `n` (0 à 5) : ses tuiles dans la mémoire des sprites, son rang
    /// dans la palette étendue des sprites.
    pub const fn thumb_tiles(n: usize) -> usize {
        0x10000 + n * 0x1000
    }
    pub const fn thumb_palette(n: usize) -> usize {
        n + 1
    }
}

/// La vignette d'une arène (`versus/stage/stage_thumbnail.lz/<arène>.NCER`, `.NCGR`, `.NCLR`).
#[derive(Clone, Debug)]
pub struct ArenaThumb {
    pub tiles: Vec<u8>,
    pub palette: Vec<u8>,
    pub cells: hadron_formats::CellBank,
}

/// Les images du choix de l'arène (`versus/stage/bg.lz`, `obj.lz`, `stage_thumbnail.lz`).
///
/// Image : en bas, quatre calques. Le fond 0 est le décor ; le fond 1, le bandeau de l'invite,
/// qui glisse ; le fond 2, le présentoir des vignettes, et le fond 3, la boîte des messages :
/// ces deux-là s'ouvrent en grandissant (des fonds affines). Par-dessus, les sprites : le cadre,
/// les boutons, les vignettes.
#[derive(Clone, Debug)]
pub struct ArenaSelectArt {
    /// La palette des fonds et celle des sprites (256 couleurs chacune, octets).
    pub bg_palette: Vec<u8>,
    pub obj_palette: Vec<u8>,
    pub bg0_tiles: Vec<u8>,
    pub shared_tiles: Vec<u8>,
    pub maps: [Vec<u8>; 4],
    /// Les sprites : le cadre (séquence 0), *Back* (cellules 7, 8), *Confirm* (9, 10),
    /// l'ascenseur (`0xD`), le bandeau (`0xF`).
    pub obj: crate::SpriteBank,
    /// Les vignettes, par nom d'arène.
    pub thumbs: std::collections::HashMap<String, ArenaThumb>,
}

impl ArenaSelectArt {
    /// La mémoire du moteur B à l'ouverture de l'écran : `bg` les fonds, `obj` les sprites,
    /// `palette` les palettes standard, `bg_ext` et `obj_ext` les palettes étendues (celle des
    /// fonds posée aux quatre rangs, `QueueVramCopy(0x21, 0 … 0x6000)`).
    pub fn place(
        &self,
        bg: &mut [u8],
        obj: &mut [u8],
        palette: &mut [u8],
        bg_ext: &mut [u8],
        obj_ext: &mut [u8],
    ) {
        put(bg, 0, &self.bg0_tiles);
        put(bg, arena_vram::SHARED_TILES, &self.shared_tiles);
        for (at, map) in arena_vram::MAPS.into_iter().zip(&self.maps) {
            put(bg, at, map);
        }
        put(palette, 0, &self.bg_palette);
        for rank in 0..4 {
            put(bg_ext, 0x2000 * rank, &self.bg_palette);
        }
        put(obj, 0, &self.obj.tiles);
        put(obj_ext, 0, &self.obj_palette);
    }

    /// `ArenaSelectThumbLoad` : la vignette de l'arène `file` dans la case `n` ; rend faux si
    /// elle n'existe pas (la case reste cachée).
    pub fn place_thumb(&self, file: &str, n: usize, obj: &mut [u8], obj_ext: &mut [u8]) -> bool {
        let Some(thumb) = self.thumbs.get(file) else {
            return false;
        };
        put(obj, arena_vram::thumb_tiles(n), &thumb.tiles);
        put(
            obj_ext,
            0x200 * arena_vram::thumb_palette(n),
            &thumb.palette,
        );
        true
    }
}

fn put(dst: &mut [u8], at: usize, src: &[u8]) {
    let n = src.len().min(dst.len().saturating_sub(at));
    dst[at..at + n].copy_from_slice(&src[..n]);
}

/// Lit les images du choix de l'arène, et les vignettes des arènes `files`.
pub fn load_arena_select_art<'a>(
    rom: &Rom,
    files: impl IntoIterator<Item = &'a str>,
) -> Result<ArenaSelectArt, crate::AssetError> {
    use crate::stairs_screen::Archive;
    let bg = Archive {
        rom,
        path: "versus/stage/bg.lz",
    };
    let obj = Archive {
        rom,
        path: "versus/stage/obj.lz",
    };
    let thumbs = Archive {
        rom,
        path: "versus/stage/stage_thumbnail.lz",
    };
    Ok(ArenaSelectArt {
        bg_palette: bg.palette("bg_s.NCLR", 256)?,
        obj_palette: obj.palette("obj_s.NCLR", 256)?,
        bg0_tiles: bg.tiles("bg0_s.NCGR")?,
        shared_tiles: bg.tiles("bg1_s.NCGR")?,
        maps: [
            bg.map("bg0_s.NSCR")?,
            bg.map("bg1_s.NSCR")?,
            bg.map("bg2_s.NSCR")?,
            bg.map("bg3_s.NSCR")?,
        ],
        obj: crate::sprite_bank_in(rom, obj.path, "obj_s")?,
        thumbs: files
            .into_iter()
            .map(|file| {
                Ok((
                    file.to_owned(),
                    ArenaThumb {
                        tiles: thumbs.tiles(&format!("{file}.NCGR"))?,
                        palette: thumbs.palette(&format!("{file}.NCLR"), 256)?,
                        cells: thumbs.cells(&format!("{file}.NCER"))?,
                    },
                ))
            })
            .collect::<Result<_, crate::AssetError>>()?,
    })
}

/// Les places en mémoire vidéo de l'écran FREE BATTLE (`FreeBattleBgLoadAll` ; registres
/// relevés : moteur A, en bas, `BG0CNT` à `BG2CNT` = `0x1F83`, `0x9D8D`, `0x9B8E` ; moteur B, en
/// haut, `0x1883`, `0x9991`, `0x9B92`) `[CRA][code lu ; CONFIRMÉ EXP-073 : états 2D,
/// traces/teleport/free_custom/probe2d]`.
pub mod setup_vram {
    /// Moteur A : les tuiles des étagères, les cartes du décor, de mon étagère (BG1) et de
    /// celle du CPU (BG2), hautes de deux écrans.
    pub const A_SHELF_TILES: usize = 0xC000;
    pub const A_MAPS: [usize; 3] = [0xF800, 0xE800, 0xD800];
    /// Moteur B, de même.
    pub const B_SHELF_TILES: usize = 0x10000;
    pub const B_MAPS: [usize; 3] = [0xC000, 0xC800, 0xD800];
}

/// Les images de l'écran FREE BATTLE (`free/bg.lz`, `free/obj.lz`).
///
/// Image : sur chaque écran un décor (BG0) et deux étagères hautes de deux écrans, la mienne
/// (BG1) et celle du CPU (BG2) : une seule est devant la vitre, l'autre attend au-dessus ou en
/// dessous, et R les fait glisser. Les sprites (une seule feuille pour les deux écrans) : le
/// titre, les étiquettes des étagères, les icônes des rangées, le curseur, les couvercles, les
/// boutons.
#[derive(Clone, Debug)]
pub struct FreeSetupArt {
    /// La palette des fonds et celle des sprites (256 couleurs chacune, octets).
    pub bg_palette: Vec<u8>,
    pub obj_palette: Vec<u8>,
    /// Le décor du bas (`bg0_m`) et celui du haut (`bg0_s`) : tuiles, carte.
    pub back_bottom: (Vec<u8>, Vec<u8>),
    pub back_top: (Vec<u8>, Vec<u8>),
    /// Les tuiles des étagères (`bg1.NCGR`), la carte de la mienne, celle du CPU.
    pub shelf_tiles: Vec<u8>,
    pub shelf_mine: Vec<u8>,
    pub shelf_cpu: Vec<u8>,
    pub obj: crate::SpriteBank,
}

impl FreeSetupArt {
    /// La mémoire du moteur A (l'écran du bas) : la palette standard des fonds, la palette
    /// étendue des sprites.
    pub fn place_bottom(
        &self,
        bg: &mut [u8],
        obj: &mut [u8],
        palette: &mut [u8],
        obj_ext: &mut [u8],
    ) {
        use setup_vram::*;
        put(bg, 0, &self.back_bottom.0);
        put(bg, A_SHELF_TILES, &self.shelf_tiles);
        for (at, map) in
            A_MAPS
                .into_iter()
                .zip([&self.back_bottom.1, &self.shelf_mine, &self.shelf_cpu])
        {
            put(bg, at, map);
        }
        put(palette, 0, &self.bg_palette);
        put(obj, 0, &self.obj.tiles);
        put(obj_ext, 0, &self.obj_palette);
    }

    /// La mémoire du moteur B (l'écran du haut) : la palette des fonds aux trois premiers rangs
    /// de la palette étendue (`QueueVramCopy(0x21, 0, 0x2000, 0x4000)`).
    pub fn place_top(&self, bg: &mut [u8], obj: &mut [u8], bg_ext: &mut [u8], obj_ext: &mut [u8]) {
        use setup_vram::*;
        put(bg, 0, &self.back_top.0);
        put(bg, B_SHELF_TILES, &self.shelf_tiles);
        for (at, map) in
            B_MAPS
                .into_iter()
                .zip([&self.back_top.1, &self.shelf_mine, &self.shelf_cpu])
        {
            put(bg, at, map);
        }
        for rank in 0..3 {
            put(bg_ext, 0x2000 * rank, &self.bg_palette);
        }
        put(obj, 0, &self.obj.tiles);
        put(obj_ext, 0, &self.obj_palette);
    }
}

/// Lit les images de l'écran FREE BATTLE.
pub fn load_free_setup_art(rom: &Rom) -> Result<FreeSetupArt, crate::AssetError> {
    use crate::stairs_screen::Archive;
    let bg = Archive {
        rom,
        path: "free/bg.lz",
    };
    let obj = Archive {
        rom,
        path: "free/obj.lz",
    };
    Ok(FreeSetupArt {
        bg_palette: bg.palette("bg.NCLR", 256)?,
        obj_palette: obj.palette("obj.NCLR", 256)?,
        back_bottom: (bg.tiles("bg0_m.NCGR")?, bg.map("bg0_m.NSCR")?),
        back_top: (bg.tiles("bg0_s.NCGR")?, bg.map("bg0_s.NSCR")?),
        shelf_tiles: bg.tiles("bg1.NCGR")?,
        shelf_mine: bg.map("bg1_my.NSCR")?,
        shelf_cpu: bg.map("bg2_com.NSCR")?,
        obj: crate::sprite_bank_in(rom, obj.path, "obj")?,
    })
}

/// Ce que les deux écrans de la borne rendent pour un combat : l'arène, notre Robo, celui du
/// CPU et sa fiche d'IA (`fre***`) ; de la partie : la variable `0x1B` (`unlocked` : elle vaut 2)
/// et la jauge gardée `kept` (bloc + `0xB18`, 0 à 256).
#[derive(Clone, Copy, Debug)]
pub struct KioskFight<'a> {
    pub stage: &'a str,
    pub ours: &'a Loadout,
    pub cpu: &'a Loadout,
    pub ai_sheet: &'a str,
    pub unlocked: bool,
    pub kept: i32,
}

/// Le lieu d'un combat de la borne : l'arène `stage`, le Robo `cpu` en face, sa fiche d'IA. Le
/// client y lit aussi de quoi dessiner le combat.
///
/// Les Robos partent des repères `nul_1p` et `nul_2p` de l'arène, tels quels, même dans une
/// arène à cube (`stage001`) : l'affiche du plan, pas celle du vrai combat.
pub fn kiosk_venue(
    rom: &Rom,
    stage: &str,
    cpu: &Loadout,
    ai_sheet: &str,
) -> Result<Venue, VenueError> {
    let mut venue = Venue::from_stage(&crate::load_stage(rom, stage)?)?;
    venue.foe_profile = ai_sheet.to_owned();
    venue.set_foe(rom, cpu.clone())?;
    Ok(venue)
}

/// Le combat de la borne, ouvert (phase 0 au premier tour) `[CRA][CONFIRMÉ EXP-073]`.
///
/// Image : un entraînement sur mesure. L'arène `stage` vient du premier écran ; le Robo du CPU
/// (`cpu`) et son caractère (`ai_sheet`, une fiche `fre***`) viennent du second. Les pièces
/// partent **propres**, quelle que soit leur saleté dans la partie.
///
/// Le combat part **sans lancement depuis le cube**, comme l'essai de tir du Garage
/// ([`crate::test_fire::start`]) : deux tours d'ouverture, puis le combat. `seed` est le
/// générateur du jeu au départ du match ; `rules` les règles `sys_free` (ni KO ni temps).
pub fn start_kiosk_fight(
    rom: &Rom,
    fight: &KioskFight,
    rules: &BattleRules,
    seed: u32,
) -> Result<Training, VenueError> {
    let KioskFight {
        stage,
        ours,
        cpu,
        ai_sheet,
        unlocked,
        kept,
    } = *fight;
    let venue = kiosk_venue(rom, stage, cpu, ai_sheet)?;
    let params = crate::load_our_params(rom, &venue, ours)?;
    // `GameModeSetupStartState`, mode de jeu 3 (celui de la borne) : `PartRecordsResetDirt(0)`,
    // sans `ModeRatingSet` `[CRA][code lu ; CONFIRMÉ EXP-073 : captures de free_fight]` :
    // - la saleté des pièces repart de zéro (celle de la partie, posée ici, fait dévier le
    //   dessin de notre Robo au 168ᵉ tour du combat relevé) ;
    // - la jauge de Fusion pure n'est pas remplie : notre départ est la jauge gardée de la
    //   partie (`ModeRatingGet`, mode de jeu 3 : bloc + `0xB18`), montrée seulement quand la
    //   partie a débloqué la Fusion (variable `0x1B` à 2) ; avant, ni jauge ni invite.
    // La Fusion pure interdite aux deux Robos (match en mode 7) et rien ne salit (`free.bin`
    // `+0xC` = 0) : `crate::fusion_prep`, demande `0xB` `[CRA][code lu, EXP-074]`, posée plus bas.
    let prep = crate::fusion_prep(rom, crate::Request::Kiosk, rules, ai_sheet, unlocked, kept)?;
    let terrain = crate::load_terrain(rom, &venue, &ours.body)?;
    let motion = crate::load_arena_motion(rom, &venue.model, venue.belt_speed, &terrain.world)?;
    let gun_model = crate::gun_model_path(rom, &ours.gun)?;
    let poser = crate::load_body_poser(rom, &ours.body, &gun_model)?;
    let mut training = params
        .duel()
        .with_terrain(Arc::new(terrain))
        .with_arena(motion)
        .with_poser(Arc::new(poser))
        .with_start_hp(rules.start_hp);
    training.time_limit = rules.time_limit;
    training.game_mode = KIOSK_MODE;
    // `duel` permet le KO ; `sys_free` l'interdit (`MatchSetNoKo`).
    training.bout.no_ko = rules.no_ko;
    training.mind = Some(FoeMind::new(
        crate::load_ai_profile(rom, ai_sheet)?,
        Some(crate::load_charge_params(
            rom,
            &body_sheet(&venue.foe_body),
            CLEAN,
        )?),
    ));
    training.rand = Rand::from_seed(seed);
    prep.apply(&mut training);
    let intro = match venue.intro.as_deref() {
        Some(name) => Some(Arc::new(crate::load_intro_path(rom, name)?)),
        None => None,
    };
    training.open_without_launch(intro);
    Ok(training)
}
