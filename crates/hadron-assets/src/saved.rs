//! Ce que la carte retient de la sauvegarde (étape 11.2, partie b1, EXP-066) : le joueur, le
//! Robo de la fiche du bas et sa saleté, les icônes permises du menu, la variable 0x1B.
//!
//! Image : la sauvegarde est un cahier ; ce module est la page de résumé que la carte garde
//! sous les yeux. Pour la saleté, il faut aussi le catalogue des pièces, rangé dans le
//! programme ARM9 : la case d'une pièce est à son rang dans ce catalogue.

use std::collections::HashMap;

use hadron_formats::{GameBlock, PartFamily, Save, SaveHeader, SystemBlock};
use hadron_rom::Rom;

use crate::garage::{DRAWER_NAME_SIZE, DRAWER_NAMES_AT};
use crate::{AssetError, DirtLevels, Loadout, plain_file};

/// Le catalogue de chaque sorte de pièce dans le programme ARM9 : adresse de sa table et
/// nombre de lignes (`PartName`, `PartCatalogCount`) ; une ligne fait 20 octets et commence
/// par l'adresse du nom [CRA][code lu ; CONFIRMÉ EXP-066].
pub(crate) const fn catalog(family: PartFamily) -> (u32, usize) {
    match family {
        PartFamily::Body => (0x020C_25E8, 58),
        PartFamily::Gun => (0x020C_2F48, 63),
        PartFamily::Bomb => (0x020C_1D64, 53),
        PartFamily::Pod => (0x020C_2188, 56),
        PartFamily::Legs => (0x020C_151C, 27),
    }
}

/// Le rang de la pièce `name` dans son catalogue (`PartIndexByName`), `None` si elle n'y est
/// pas.
pub fn part_index(rom: &Rom, family: PartFamily, name: &str) -> Option<usize> {
    let (table, count) = catalog(family);
    // Le nom : à l'adresse rangée en tête de la ligne.
    (0..count).find(|&k| {
        arm9_word(rom, table + 20 * k as u32).and_then(|at| arm9_text(rom, at)) == Some(name)
    })
}

/// La pièce que le jeu donne au départ d'une partie neuve : la première du catalogue dont
/// l'attribut (`+0xC` de la ligne, `PartCatalogAttrFlags`) porte les bits 1 (marquée) et 2
/// (possédée) (`OwnedPartsSetupForMode(0)`, puis `FindEquippedPartName(famille, 3)`)
/// [CRA][code lu ; CONFIRMÉ EXP-066 : la seule de chaque famille].
// Le filtre des pièces (`PartAllowMaskIsAllowed`) est inactif ici : `SaveGameBlockInitNew` le
// remet à neuf (`PartAllowMasksReset`) `[CRA][code lu]`.
pub fn starting_part(rom: &Rom, family: PartFamily) -> Option<usize> {
    let (table, count) = catalog(family);
    (0..count).find(|&k| arm9_word(rom, table + 20 * k as u32 + 0xC).is_some_and(|a| a & 3 == 3))
}

/// Un mot de 32 bits du programme ARM9, lu à son adresse en mémoire.
pub(crate) fn arm9_word(rom: &Rom, addr: u32) -> Option<u32> {
    let at = addr.checked_sub(rom.header().arm9.ram_address)? as usize;
    let b = rom.arm9_data().get(at..at + 4)?;
    Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

/// Un texte du programme ARM9, terminé par un `00`, lu à son adresse en mémoire.
pub(crate) fn arm9_text(rom: &Rom, addr: u32) -> Option<&str> {
    let at = addr.checked_sub(rom.header().arm9.ram_address)? as usize;
    let tail = rom.arm9_data().get(at..)?;
    std::str::from_utf8(tail.split(|&b| b == 0).next()?).ok()
}

/// Le nom par défaut du joueur d'une partie neuve (`PlayerNameSet`, `0x020BB484`).
const DEFAULT_NAME: u32 = 0x020B_B484;
/// Les corps d'un genre à part dans leur case de saleté (`DirtSetBodyLevel` : noms en
/// `0x020BBD5C`, `0x020BBD64`, `0x020BBD6C`).
const BODY_KINDS: [(u32, u8); 3] = [(0x020B_BD5C, 1), (0x020B_BD64, 1), (0x020B_BD6C, 2)];
/// Ce que `SaveGameBlockInitNew` ajoute aux compteurs des pièces de départ (`DirtAddByKind`,
/// `0xAF0`) : sous le premier palier, elles restent au niveau 1 [CRA][CONFIRMÉ EXP-066].
const STARTING_DIRT: u16 = 0xAF0;

/// Ce que le démarrage du jeu fait d'une puce lue (`SaveLoadAllOnBoot`) : sans partie, une
/// partie neuve (`SaveGameBlockInitNew`), le bloc système gardé s'il existe, mais avec le nom
/// par défaut ; sans bloc système, celui-ci remis à neuf (`SaveSystemBlockReset`) ; le bloc E600
/// remis à neuf (`SaveBlockE600Clear`). Une puce
/// abîmée (`broken`) arrive ici sans aucun bloc.
///
/// La partie neuve, octet pour octet celle du jeu : classe du nom, saleté, possession, fiches
/// d'équipement, noms des tiroirs, premier parcours d'arcade, fiche de joueur ; le reste à zéro.
pub fn complete_save(rom: &Rom, mut save: Save) -> Result<Save, AssetError> {
    if save.game.is_some() {
        return Ok(save);
    }
    let name = arm9_text(rom, DEFAULT_NAME)
        .ok_or_else(|| AssetError::MissingFile("nom par défaut (programme ARM9)".to_owned()))?;
    let mut system = save.system.take().unwrap_or(SystemBlock {
        header: SaveHeader {
            magic: [0; 16],
            version: 0,
        },
        unknown_14: [0; 12],
        player_name: [0; 13],
        key_config: 0,
        garage_hand: 0,
        camera_option: 6,
        crc: 0,
    });
    system.player_name = [0; 13];
    let n = name.len().min(12);
    system.player_name[..n].copy_from_slice(&name.as_bytes()[..n]);

    let mut game = GameBlock::zeroed();
    let mut kit = Vec::new();
    for family in PartFamily::ALL {
        for index in 0..catalog(family).1 {
            game.set_clean_part(family, index, 0);
        }
        let index = starting_part(rom, family)
            .ok_or_else(|| AssetError::NotInCatalog(format!("{family:?} de départ")))?;
        game.set_clean_part(family, index, STARTING_DIRT);
        let name = arm9_word(rom, catalog(family).0 + 20 * index as u32)
            .and_then(|at| arm9_text(rom, at))
            .ok_or_else(|| AssetError::NotInCatalog(format!("{family:?} n° {index}")))?;
        kit.push(name);
    }
    for (at, kind) in BODY_KINDS {
        let name = arm9_text(rom, at)
            .ok_or_else(|| AssetError::MissingFile("corps à genre (programme ARM9)".to_owned()))?;
        if let Some(index) = part_index(rom, PartFamily::Body, name) {
            game.set_body_kind(index, kind);
        }
    }
    // La possession (`OwnedPartsSetupForMode(0)`), puis les 9 fiches d'équipement
    // (`SaveGaragesInitDefault`) : chacune la fiche par défaut, avec le premier diorama
    // possédé (`FindEquippedPartName(0xD, 3)` : drapeaux `& 3 == 3`).
    let mut block = game.to_bytes();
    setup_owned(rom, &mut block, 1, 2)?;
    let diorama = (0..DIORAMA_CATALOG.1)
        .find(|&k| block[DIORAMA_FLAGS + k] & 3 == 3)
        .and_then(|k| arm9_word(rom, DIORAMA_CATALOG.0 + 20 * k as u32))
        .and_then(|at| arm9_text(rom, at))
        .ok_or_else(|| AssetError::NotInCatalog("diorama de départ".to_owned()))?;
    kit.push(diorama);
    let record = crate::default_loadout(rom, &kit)?;
    for set in 0..9 {
        let at = 0xB28 + 0x3D0 * set;
        block[at..at + record.len()].copy_from_slice(&record);
    }
    set_name_class(&mut block, &system.player_name);
    // Les noms des huit tiroirs (`GarageNameSlotsInitDefault`) : « Garage 1 » à « Garage 8 ».
    let path = "msg/msg_system.cbmg";
    let messages = hadron_formats::read_messages(&plain_file(rom, path)?).map_err(|source| {
        AssetError::Format {
            path: path.to_owned(),
            source,
        }
    })?;
    for k in 0..8 {
        let name = messages
            .get(0x95 + k)
            .ok_or_else(|| AssetError::MissingFile(format!("{path}, nom du tiroir {}", k + 1)))?;
        let at = DRAWER_NAMES_AT + DRAWER_NAME_SIZE * k;
        let n = name.text.len().min(DRAWER_NAME_SIZE - 1);
        block[at..at + n].copy_from_slice(&name.text.as_bytes()[..n]);
    }
    // `ModeOwnedPartsGet` range dans le bloc les adresses (console) des drapeaux des dioramas et
    // des objets ; nous ne les lisons pas, la console si.
    for (at, flags) in [(0x218, DIORAMA_FLAGS), (0x21C, ITEM_FLAGS)] {
        let address = GAME_BLOCK_ADDRESS + flags as u32;
        block[at..at + 4].copy_from_slice(&address.to_le_bytes());
    }
    // `ArcadeRecordsReset` : le premier parcours ouvert ; `PlayRecordClear` : deux mots à 1.
    block[ARCADE_FLAGS] = 1;
    block[STORY_RECORD + 0x270] = 1;
    block[STORY_RECORD + 0x278] = 1;
    let game = GameBlock::from_bytes(&block).map_err(|source| AssetError::Format {
        path: "partie neuve".to_owned(),
        source,
    })?;
    save.system = Some(system);
    save.game = Some(game);
    save.records = Some(hadron_formats::new_records());
    Ok(save)
}

/// L'adresse du bloc de partie dans la mémoire de la console (`SaveGameBlockGet`).
const GAME_BLOCK_ADDRESS: u32 = 0x020C_B4E8;

/// Range dans le bloc de partie (`+0x28`) la classe de longueur du nom du joueur
/// (`TextLengthClass`) : 1 jusqu'à 4 lettres, 2 jusqu'à 8, sinon 4. Elle décide des dioramas que
/// les boîtes de la boutique peuvent donner (`DioramaDrawFromBox`) `[CRA][code lu ; CONFIRMÉ
/// EXP-074 : 4 pour `ABCDEFABCDEF`, 2 pour `Player`]`.
pub fn set_name_class(block: &mut [u8], name: &[u8]) {
    block[0x28] = match name.iter().take_while(|&&b| b != 0).count() {
        0..=4 => 1,
        5..=8 => 2,
        _ => 4,
    };
}

/// Les corps que le mode 9 retire (`OwnedPartsAddByName(5, …, −99)`) puis ceux qu'il marque
/// (`PartFlagsAddBitsByName(…, 1)`) : noms en `0x020BB5A4` à `0x020BB5D4`, 8 octets chacun.
const MODE9_BODIES_DROPPED: u32 = 0x020B_B5A4;
const MODE9_BODIES_MARKED: u32 = 0x020B_B5C4;

/// La partie que voit une démo du Garage (`grg01`, `grg02`), d'après la partie chargée `game` :
/// au mode de jeu 9, le jeu lit ses propres tables (`GameModeSetupStartState`) ; nous les posons
/// aux places de celles de l'histoire, pour que le Garage les lise comme d'habitude
/// `[CRA][code lu ; CONFIRMÉ EXP-067 G7]` :
/// - la fiche d'équipement 0 : celle de la démo (`crate::demo_loadout`) ;
/// - la possession (`OwnedPartsSetupForMode(4)`) : tout effacé, puis chaque ligne des
///   catalogues 5 et 8 à 14 marquée (bit 1) si son attribut porte `0x01`, possédée si son
///   attribut porte `0x80` (`OwnedPartsAddCount(+1)` : `0x0B`, plus 4 et le nombre + 1 pour les
///   dioramas et les objets) ; puis quatre corps retirés (−99 : bits 1 et 2 ôtés) et trois
///   marqués ;
/// - la saleté (`PartRecordsResetDirt(0)`) : toutes les pièces propres (niveau 1), les corps à
///   genre gardés.
///
/// Le reste (nom, argent, tiroirs…) est celui de `game`.
pub fn demo_game(rom: &Rom, game: &GameBlock, demo: usize) -> Result<GameBlock, AssetError> {
    let record = crate::demo_loadout(rom, demo)?;
    let mut block = crate::with_demo_loadout(&game.to_bytes(), &record);
    setup_owned(rom, &mut block, 1, 0x80)?;
    for &(genre, flags_at, _) in &OWNED_TABLES {
        if genre == 5 {
            for (first, bits) in [(MODE9_BODIES_DROPPED, None), (MODE9_BODIES_MARKED, Some(1))] {
                for n in 0..4 - usize::from(bits.is_some()) {
                    let name = arm9_text(rom, first + 8 * n as u32)
                        .ok_or_else(|| AssetError::MissingFile("corps du mode 9".to_owned()))?;
                    let k = part_index(rom, PartFamily::Body, name)
                        .ok_or_else(|| AssetError::NotInCatalog(name.to_owned()))?;
                    match bits {
                        // −99 : le nombre (au plus 1 avec le bit 2) reste sous 1.
                        None => block[flags_at + k] &= !3,
                        Some(b) => block[flags_at + k] |= b,
                    }
                }
            }
        }
    }
    let mut out = GameBlock::from_bytes(&block).map_err(|source| AssetError::Format {
        path: "partie de la démo".to_owned(),
        source,
    })?;
    for family in PartFamily::ALL {
        for index in 0..catalog(family).1 {
            out.set_clean_part(family, index, 0);
        }
    }
    Ok(out)
}

/// Ce que la carte retient de la sauvegarde.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedGame {
    /// Nom, argent, expérience (la fiche du bas, `CommanderPanelDrawStats`).
    pub player: (String, u32, i32),
    /// La fiche d'équipement n° 0 (`SaveLoadoutRecordGet(0)`) et la saleté de ses pièces.
    pub loadout: Loadout,
    pub dirt: DirtLevels,
    /// Les icônes permises du menu de la carte (`AdvMainMenuItemEnabled`).
    pub menu_enabled: [bool; 7],
    /// La variable de partie 0x1B : 0 sans le bouton « Open/Close Menu », 1 avec, plus de 1
    /// avec aussi la jauge (`CommanderPanelDraw`).
    pub panel_stage: i32,
}

/// Le résumé de la sauvegarde `save` ; une erreur si elle n'a pas de partie (la partie neuve,
/// étape 11.2, partie b2) ou si une pièce équipée manque au catalogue.
pub fn read_saved_game(rom: &Rom, save: &Save) -> Result<SavedGame, AssetError> {
    let (Some(system), Some(game)) = (&save.system, &save.game) else {
        return Err(AssetError::NoSavedGame);
    };
    let [body, gun, bomb, pod, legs] = game.loadout_names(0);
    let loadout = Loadout {
        body,
        gun,
        bomb,
        pod,
        legs,
    };
    let dirt = dirt_levels(rom, game, &loadout)?;
    let panel_stage = game.game_var(0x1B);
    // Entrées 0, 3, 4 : variable 0x1B > 0 ; 1, 5, 6 : toujours ; 2 : au moins un objet
    // (genre 0xE, `PartListCountInGroup`).
    let unlocked = panel_stage > 0;
    let items = part_counts(rom, &game.to_bytes())
        .iter()
        .any(|((genre, _), &n)| *genre == 14 && n > 0);
    let menu_enabled = [unlocked, true, items, unlocked, unlocked, true, true];
    Ok(SavedGame {
        player: (
            system.player_name(),
            u32::try_from(game.money).unwrap_or(0),
            game.exp,
        ),
        loadout,
        dirt,
        menu_enabled,
        panel_stage,
    })
}

/// Les niveaux de saleté des pièces de `loadout`, chacune à son rang dans le catalogue.
fn dirt_levels(rom: &Rom, game: &GameBlock, loadout: &Loadout) -> Result<DirtLevels, AssetError> {
    let names = [
        &loadout.body,
        &loadout.gun,
        &loadout.bomb,
        &loadout.pod,
        &loadout.legs,
    ];
    // Le rang de chaque pièce, dans l'ordre de `PartFamily::ALL` ; la première pièce absente
    // du catalogue arrête tout (`collect` d'une suite de `Result`).
    let lines = PartFamily::ALL
        .into_iter()
        .zip(names)
        .map(|(family, name)| {
            part_index(rom, family, name).ok_or_else(|| AssetError::NotInCatalog(name.clone()))
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(dirt_of_lines(game, std::array::from_fn(|k| lines[k])))
}

/// Les niveaux de saleté des pièces aux rangs `lines` du catalogue de chaque genre (corps,
/// gun, bombe, pod, jambes), lus dans la partie `game`.
pub fn dirt_of_lines(game: &GameBlock, lines: [usize; 5]) -> DirtLevels {
    let levels: [_; 5] =
        std::array::from_fn(|k| game.part_dirt(PartFamily::ALL[k], lines[k]).levels);
    DirtLevels {
        body: std::array::from_fn(|k| levels[0][k]),
        gun: levels[1][0],
        bomb: levels[2][0],
        pod: levels[3][0],
        legs: [levels[4][0], levels[4][1]],
    }
}

/// La saleté de nos pièces au départ d'un vrai combat : leurs compteurs dans la sauvegarde
/// (`RoboSetupPartDirt` : pour notre Robo, les cases des pièces nommées dans le match, à leur
/// rang dans le catalogue) `[CRA][code lu ; CONFIRMÉ EXP-063, EXP-066]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StartDirt {
    /// Le genre de la case du corps (`+0x00`).
    pub body_kind: i8,
    pub body: [u16; 7],
    pub gun: u16,
    pub bomb: u16,
    pub pod: u16,
    pub legs: [u16; 2],
}

impl StartDirt {
    /// Les compteurs des pièces de `loadout` dans le bloc de partie `game`.
    // décision : une pièce absente du catalogue (une fiche d'essai, hors de `--game`) part propre ;
    // le jeu n'en équipe jamais.
    pub fn of(rom: &Rom, game: &GameBlock, loadout: &Loadout) -> Self {
        let counters = |family: PartFamily, name: &str| -> Vec<u16> {
            part_index(rom, family, name)
                .map_or_else(Vec::new, |index| game.part_dirt(family, index).counters)
        };
        // Les compteurs d'une pièce, 0 s'il manque.
        let at = |v: &[u16], k: usize| v.get(k).copied().unwrap_or(0);
        let body = counters(PartFamily::Body, &loadout.body);
        let legs = counters(PartFamily::Legs, &loadout.legs);
        Self {
            body_kind: part_index(rom, PartFamily::Body, &loadout.body)
                .map_or(0, |index| game.body_kind(index) as i8),
            body: std::array::from_fn(|k| at(&body, k)),
            gun: at(&counters(PartFamily::Gun, &loadout.gun), 0),
            bomb: at(&counters(PartFamily::Bomb, &loadout.bomb), 0),
            pod: at(&counters(PartFamily::Pod, &loadout.pod), 0),
            legs: [at(&legs, 0), at(&legs, 1)],
        }
    }

    /// Pose ces compteurs sur la Fusion de notre Robo (niveaux recalculés, photo d'avant la
    /// fusion comprise), si sa saleté est active (vrai combat ; coupée au garage).
    pub fn apply(&self, fusion: &mut hadron_sim::training::Fusion) {
        let Some(dirt) = fusion.dirt.as_mut() else {
            return;
        };
        dirt.body.kind = self.body_kind;
        dirt.body.counters = self.body;
        dirt.gun.counter = self.gun;
        dirt.bomb.counter = self.bomb;
        dirt.pod.counter = self.pod;
        dirt.legs.counters = self.legs;
        dirt.refresh(&fusion.rules);
        fusion.before = *dirt;
    }
}

/// La table des titres du joueur (`PlayRecordTitleMsgId`, `0x020BB824`) : 15 rangs de `0x14`
/// octets, n° de message dans les colonnes 0 à 3 (`RankTableRowCount`) `[CRA][code lu]`.
const TITLE_TABLE: u32 = 0x020B_B824;
/// La fiche de joueur n° 2 dans le bloc E600 (`PlayRecordGet(2)`, `0x020CAAA4`) : un compteur
/// (`s16` en `+0`), le rang (`+0x26C`) et la colonne (`+0x270`) de la table des titres.
const RECORD_2: usize = 0x290;

/// `PlayRecordGetTitleMsg(2)` : le n° du titre du joueur dans `msg_system`. Moins de 10 au
/// compteur : `0x2E` ; de 1000 à 1100 : `0x30` ; sinon la case (rang, colonne) de la table, le
/// rang hors de 0 à 14 lu comme 0, une colonne hors de 0 à 3 comme 1 `[CRA][code lu]`.
pub fn player_title_message(rom: &Rom, records: Option<&[u8]>) -> u32 {
    let field = |at: usize, n: usize| records.and_then(|r| r.get(RECORD_2 + at..RECORD_2 + at + n));
    let word = |at| field(at, 4).map_or(0, |b| i32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    // Le compteur, signé sur 16 bits, comparé sans signe (un négatif compte comme très grand).
    let count = field(0, 2).map_or(0, |b| i16::from_le_bytes([b[0], b[1]])) as i32 as u32;
    let rank = match word(0x26C) {
        r @ 0..=14 => r as u32,
        _ => 0,
    };
    let column = match word(0x270) {
        c @ 0..=3 => c as u32,
        _ => 1,
    };
    let cell = arm9_word(rom, TITLE_TABLE + 0x14 * rank + 4 * column).unwrap_or(0);
    match count {
        0..10 => 0x2E,
        1000..0x44D => 0x30,
        _ => cell,
    }
}

/// Le catalogue des objets (catégorie `0xE` : `PartName`, `PartCatalogCount`) : 30 lignes de 20
/// octets, l'adresse du nom en tête `[CRA][code lu]`.
const ITEM_CATALOG: (u32, usize) = (0x020C_1738, 30);

/// L'octet de drapeaux des objets dans le bloc de partie, en mode histoire (`ModeOwnedPartsGet` :
/// `0x020CB58D` = bloc `0x020CB4E8` + `0xA5`, un octet par objet ; `PartFlags(…, 0xE)`)
/// `[CRA][code lu]`.
const ITEM_FLAGS: usize = 0xA5;
/// Le catalogue des dioramas (catégorie 13 : l'adresse du nom de sa première ligne, 62 lignes)
/// et leurs drapeaux dans la partie (`ModeOwnedPartsGet` : pointeur `+0x134`, `0x020CB511` ; les
/// nombres possédés suivent) `[CRA][code lu ; CONFIRMÉ EXP-067 G6 a]`.
pub const DIORAMA_CATALOG: (u32, usize) = (0x020C_2A70, 62);
pub(crate) const DIORAMA_FLAGS: usize = 0x29;

/// Une ligne de la liste d'Items : la ligne du catalogue, le nom de la fiche (`ITM04`), le
/// nom affiché (`Cleaning Cloth`) et la description (`msg/parts_info`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ItemRow {
    pub line: usize,
    pub file: String,
    pub name: String,
    pub description: String,
}

/// La liste de l'écran Items (`PartsViewerBuildPartList(0xE)`) d'après les drapeaux des objets
/// (`flags` : un octet par ligne du catalogue, bloc de partie + `0xA5`) : les objets dont le
/// bit 1 est posé et qui ont un groupe (1 à 20), rangés par groupe puis dans l'ordre du
/// catalogue (`PartListCountInGroup`, `PartInfoGetByListPositionByFlags`). Chaque ligne du
/// catalogue (`0x020C1734`, 20 octets) porte son groupe (`+0`), l'adresse de son nom de fiche
/// (`+4`), le n° de son nom affiché dans `msg/parts_name` (`+8`) et celui de sa description
/// dans `msg/parts_info` (`+0xC`, `PartInfoDescGetByName`) `[CRA][code lu ; CONFIRMÉ EXP-067]`.
pub fn item_rows(rom: &Rom, flags: &[u8]) -> Result<Vec<ItemRow>, AssetError> {
    catalog_rows(rom, 0xE, flags)
}

/// Le catalogue d'un genre de la visionneuse (5, 8 à 12, `0xE`) : celui de la famille de pièces,
/// les arènes (`0x020C1990`, 49 lignes) ou les objets `[CRA][code lu]`.
pub fn genre_catalog(genre: u32) -> Option<(u32, usize)> {
    Some(match genre {
        5 => catalog(PartFamily::Body),
        8 => catalog(PartFamily::Gun),
        9 => catalog(PartFamily::Bomb),
        10 => catalog(PartFamily::Pod),
        11 => catalog(PartFamily::Legs),
        12 => (0x020C_1990, 49),
        13 => DIORAMA_CATALOG,
        0xE => ITEM_CATALOG,
        _ => return None,
    })
}

/// La table des pièces possédées du mode histoire (`ModeOwnedPartsGet` : bloc de partie +
/// `0xE4`, `0x020CB5CC`) et la place de chaque genre (`PartFlags`) : un octet par ligne du
/// catalogue `[CRA][code lu ; CONFIRMÉ EXP-067]`.
pub fn part_flags(game: &GameBlock, genre: u32) -> &[u8] {
    let at = match genre {
        5 => 0,
        8 => 0x3A,
        9 => 0x79,
        10 => 0xAE,
        11 => 0xE6,
        12 => 0x101,
        0xE => return game.bytes(ITEM_FLAGS, ITEM_CATALOG.1),
        13 => return game.bytes(DIORAMA_FLAGS, DIORAMA_CATALOG.1),
        _ => return &[],
    };
    let count = genre_catalog(genre).map_or(0, |(_, n)| n);
    game.bytes(0xE4 + at, count)
}

/// La saleté des pièces possédées, telle que le script de l'aventure la teste (`PartDirt`
/// mode 0, nom « ALL ») : `PartDirtScore` (`0x02043174`) sur les cinq familles, soit pour
/// chaque pièce du catalogue possédée (drapeaux `& 3 == 3`, table de `part_flags`), la somme
/// de ses niveaux de saleté au-dessus de 1 (niveau − 1 ; 1 = propre). `block` : le bloc de
/// partie (0x56B8 octets) `[CRA][code lu ; CONFIRMÉ EXP-071]`.
pub fn owned_dirt(block: &[u8]) -> i32 {
    let families = [
        (PartFamily::Body, 0),
        (PartFamily::Gun, 0x3A),
        (PartFamily::Bomb, 0x79),
        (PartFamily::Pod, 0xAE),
        (PartFamily::Legs, 0xE6),
    ];
    let mut score = 0;
    for (family, flags) in families {
        let (table, size, count, levels) = family.dirt_layout();
        for line in 0..catalog(family).1 {
            if block[0xE4 + flags + line] & 3 != 3 {
                continue;
            }
            let at = table + size * line + levels;
            // Des octets signés (`ldrsb`) ; seuls les niveaux au-dessus de 1 comptent.
            score += block[at..at + count]
                .iter()
                .map(|&l| i32::from(l as i8) - 1)
                .filter(|&d| d > 0)
                .sum::<i32>();
        }
    }
    score
}

/// La table des sujets de combat (`0x020BA1B4`, 80 lignes de 0x1C octets : `+0` le groupe, `+8`
/// le nom de la fiche `perform/subject`), l'état de chacun dans la partie (bloc + `0x2E88`,
/// `0x020CE370`, un octet par ligne) et la table des noms de drapeaux de pièces (`0x020C13F8`,
/// 36 paires nom, bit) `[CRA][code lu ; EXP-072]`.
pub(crate) const SUBJECTS: u32 = 0x020B_A1B4;
pub(crate) const SUBJECT_COUNT: usize = 80;
pub(crate) const SUBJECT_FLAGS: usize = 0x2E88;
const PART_FLAG_NAMES: u32 = 0x020C_13F8;
const PART_FLAG_NAME_COUNT: u32 = 36;

/// Le bit d'attribut du catalogue que désigne un nom de drapeau de pièce (`PartFlagBitByName`,
/// table `0x020C13F8` : `LEGAL` = 4, `ILLEGAL` = 8, `R_WS`…) ; `None` si `name` n'en est pas un
/// (c'est alors un nom de pièce) `[CRA][code lu]`.
pub(crate) fn part_flag_bit(rom: &Rom, name: &str) -> Option<u32> {
    (0..PART_FLAG_NAME_COUNT).find_map(|k| {
        let at = PART_FLAG_NAMES + 8 * k;
        (arm9_word(rom, at).and_then(|p| arm9_text(rom, p)) == Some(name))
            .then(|| arm9_word(rom, at + 4).unwrap_or(0))
    })
}

/// L'état de chaque sujet de combat, tel que le range `SubjectBattle` en mode 1, par (groupe,
/// rang dans le groupe à partir de 0) : 3 si le bit 2 de son octet de partie est levé, 2 si
/// c'est le bit 1, sinon 1 si le joueur possède les cinq pièces que demande sa fiche (`+0x30`
/// corps, `+0x40` gun, `+0x50` bombe, `+0x60` pod, `+0x70` jambes : un nom de pièce, ou un nom
/// de drapeau, `R_WS`, `LEGAL`… : une pièce possédée du genre qui porte ces drapeaux de
/// catalogue), 0 sinon (`AdvScriptCmdSubjectBattle`, `SubjectTableFindNth`, `0x02043A20`)
/// `[CRA][code lu ; EXP-072]`. `block` : le bloc de partie (0x56B8 octets).
pub fn subject_states(rom: &Rom, block: &[u8]) -> HashMap<(i32, i32), i32> {
    let mut states = HashMap::new();
    let mut rank_in_group: HashMap<i32, i32> = HashMap::new();
    for row in 0..SUBJECT_COUNT {
        let at = SUBJECTS + 0x1C * row as u32;
        let group = arm9_word(rom, at).unwrap_or(0) as i32;
        let rank = rank_in_group.entry(group).or_insert(0);
        let key = (group, *rank);
        *rank += 1;
        let bits = block.get(SUBJECT_FLAGS + row).copied().unwrap_or(0);
        let state = if bits & 2 != 0 {
            3
        } else if bits & 1 != 0 {
            2
        } else {
            let name = arm9_word(rom, at + 8)
                .and_then(|p| arm9_text(rom, p))
                .unwrap_or("");
            i32::from(subject_parts_owned(rom, block, name))
        };
        states.insert(key, state);
    }
    states
}

/// Les cinq pièces que demande la fiche de règles `rules` sont-elles possédées
/// (`SubjectPartsOwned`, `0x02043A20`) : un nom de pièce, ou de drapeau (voir
/// [`subject_states`]).
pub(crate) fn subject_parts_owned(rom: &Rom, block: &[u8], rules: &str) -> bool {
    // Possédée : ses drapeaux `& 3 == 3` (`0x02043C04`, mode 3).
    let owned = |genre: u32, line: usize| {
        OWNED_TABLES
            .iter()
            .find(|(g, _, _)| *g == genre)
            .and_then(|&(_, at, _)| block.get(at + line))
            .is_some_and(|&f| f & 3 == 3)
    };
    let sheet = plain_file(rom, &format!("perform/subject/{rules}.bin")).unwrap_or_default();
    [(5, 0x30), (8, 0x40), (9, 0x50), (10, 0x60), (11, 0x70)]
        .into_iter()
        .all(|(genre, off): (u32, usize)| {
            let raw = sheet.get(off..off + 0x10).unwrap_or(&[]);
            let end = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
            let wanted = std::str::from_utf8(&raw[..end]).unwrap_or("");
            let count = genre_catalog(genre).map_or(0, |(_, n)| n);
            match part_flag_bit(rom, wanted).filter(|&b| b != 0) {
                Some(b) => {
                    (0..count).any(|k| catalog_attr(rom, genre, k) & b == b && owned(genre, k))
                }
                None => catalog_line(rom, genre, wanted).is_some_and(|k| owned(genre, k)),
            }
        })
}

/// L'expérience (`+0x1C`), le niveau et la classe de la partie `block` (`ExpToClassLevel`) :
/// les variables de script 0x17 à 0x19 ; `None` au-delà du dernier seuil.
pub fn class_vars(rom: &Rom, block: &[u8]) -> Option<[i32; 3]> {
    let exp = i32::from_le_bytes(block.get(0x1C..0x20)?.try_into().ok()?);
    let start = crate::adventure::panel_bottom::CLASS_TABLE;
    let thresholds: [[i32; 9]; 16] = std::array::from_fn(|c| {
        std::array::from_fn(|l| arm9_word(rom, start + 4 * (9 * c + l) as u32).unwrap_or(0) as i32)
    });
    let (class, level) = hadron_sim::adventure::class_level(exp, &thresholds)?;
    Some([exp, i32::from(level), class as i32])
}

/// Les valeurs système que `SystemValueGet` lit dans la partie (`AdvScriptSystemValue`,
/// `0x0213D6BC`), calculées à l'entrée d'une carte `[CRA][code lu]` ; les autres (variables,
/// tirage, argent) le sont par le directeur. `block` : le bloc de partie (0x56B8 octets).
/// - 2 à 8, 0xB à 0xF, 0x17 à 0x1A : au moins *seuil* pièces des genres demandés dont les
///   drapeaux de partie portent *bits* (2 : possédée ; 4) et le catalogue *attribut*
///   (`PartListCountInGroupAttr`, groupes 1 à 20) ;
/// - 0xA : tous les sujets du groupe 0 réussis (bit 1 de leur octet) ; 0x12 : plus de 49 sujets
///   réussis ; 0x10 : le record `+0xB1C` au-dessus de 379 ; 0x13 : la classe au-delà de 11 ;
/// - 0x15, 0x16, 0xFB à 0x104 : les drapeaux de l'arcade (`+0x2EEC`) ; 0x3C à 0x3E : les mots
///   `+0xB1C`, `+0xB20`, `+0xB24`.
// Le n° 0x14 (trois corps nommés dans ov003) n'est pas calculé : aucun script ne le lit, test
// `content::every_script_command_form_is_one_we_play`.
pub fn system_values(rom: &Rom, block: &[u8]) -> HashMap<u16, i32> {
    let word = |at: usize| {
        block
            .get(at..at + 4)
            .map_or(0, |b| i32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    };
    // `PartListCountInGroupAttr(genre, bits, attribut, 0)`, sommé sur les genres du masque.
    let count = |genres: &[u32], bits: u8, attr: u32| -> i32 {
        let mut n = 0;
        for &genre in genres {
            let (Some((table, lines)), Some(&(_, flags_at, _))) = (
                genre_catalog(genre),
                OWNED_TABLES.iter().find(|t| t.0 == genre),
            ) else {
                continue;
            };
            for k in 0..lines {
                let group = arm9_word(rom, table + 20 * k as u32 - 4).unwrap_or(0);
                let flags = block.get(flags_at + k).copied().unwrap_or(0);
                if (1..=20).contains(&group)
                    && flags & bits == bits
                    && catalog_attr(rom, genre, k) & attr == attr
                {
                    n += 1;
                }
            }
        }
        n
    };
    const ROBO: [u32; 5] = [5, 8, 9, 10, 11];
    // (n°, genres, bits de partie, attribut du catalogue, seuil).
    let counts: [(u16, &[u32], u8, u32, i32); 16] = [
        (2, &[8], 2, 0, 40),
        (3, &[11], 2, 0, 10),
        (4, &[5], 2, 0, 40),
        (5, &[10], 2, 0, 30),
        (6, &[9], 2, 0, 30),
        (7, &[12], 2, 0, 30),
        (8, &[13], 2, 0, 30),
        (0xB, &[9], 4, 0, 20),
        (0xC, &[8], 4, 0, 20),
        (0xD, &[10], 4, 0, 20),
        (0xE, &[11], 4, 0, 10),
        (0xF, &[5], 4, 0, 20),
        (0x17, &ROBO, 2, 8, 15),
        (0x18, &ROBO, 4, 8, 10),
        (0x19, &ROBO, 2, 8, 20),
        (0x1A, &ROBO, 4, 8, 20),
    ];
    let mut values: HashMap<u16, i32> = counts
        .iter()
        .map(|&(n, genres, bits, attr, at_least)| {
            (n, i32::from(count(genres, bits, attr) >= at_least))
        })
        .collect();
    let won = |row: usize| block.get(SUBJECT_FLAGS + row).is_some_and(|&b| b & 2 != 0);
    let group0: Vec<usize> = (0..SUBJECT_COUNT)
        .filter(|&row| arm9_word(rom, SUBJECTS + 0x1C * row as u32) == Some(0))
        .collect();
    values.insert(0xA, i32::from(group0.iter().all(|&row| won(row))));
    values.insert(
        0x12,
        i32::from((0..SUBJECT_COUNT).filter(|&row| won(row)).count() > 0x31),
    );
    values.insert(0x10, i32::from(word(0xB1C) > 0x17B));
    let class = class_vars(rom, block).map_or(0, |[_, _, c]| c);
    values.insert(0x13, i32::from(class > 0xB));
    let arcade = word(ARCADE_FLAGS) & 0xFFFF;
    values.insert(0x15, i32::from(arcade & 0x400 != 0));
    values.insert(0x16, i32::from(arcade & 0x800 != 0));
    for k in 0..10u16 {
        values.insert(0xFB + k, (arcade >> k) & 1);
    }
    values.insert(0x3C, word(0xB1C));
    values.insert(0x3D, word(0xB20));
    values.insert(0x3E, word(COUNTDOWN));
    values
}

/// Les drapeaux de l'arcade (`ArcadeFlagsSet`, u16) et le compteur `+0xB24`
/// (`SaveCountdownB24Get`) dans le bloc de partie.
pub const ARCADE_FLAGS: usize = 0x2EEC;
pub const COUNTDOWN: usize = 0xB24;

/// Ce que `SystemFlagSet` a posé hors des variables, rendu au bloc de partie : le compteur
/// `+0xB24` (n° 0x3E) et les drapeaux de l'arcade (n° 0xFB à 0x104, ajoutés à ceux du bloc).
pub fn store_system_values(block: &mut [u8], system: &HashMap<u16, i32>) {
    use hadron_sim::adventure::director::SYSTEM_SET;
    if let Some(&v) = system.get(&(0x3E | SYSTEM_SET)) {
        block[COUNTDOWN..COUNTDOWN + 4].copy_from_slice(&v.to_le_bytes());
    }
    let mut flags = u16::from_le_bytes([block[ARCADE_FLAGS], block[ARCADE_FLAGS + 1]]);
    for k in 0..10u16 {
        if system
            .get(&((0xFB + k) | SYSTEM_SET))
            .is_some_and(|&v| v != 0)
        {
            flags |= 1 << k;
        }
    }
    block[ARCADE_FLAGS..ARCADE_FLAGS + 2].copy_from_slice(&flags.to_le_bytes());
}

/// Le rang de la ligne nommée `name` (`ITM04`, `item_nd`…) dans le catalogue du genre
/// (`PartInfoGetByName`).
pub fn catalog_line(rom: &Rom, genre: u32, name: &str) -> Option<usize> {
    let (table, count) = genre_catalog(genre)?;
    (0..count).find(|&k| {
        arm9_word(rom, table + 20 * k as u32).and_then(|at| arm9_text(rom, at)) == Some(name)
    })
}

/// Le groupe de la pièce `name` (`PartOrderClass`, `PartInfo + 0xC` : l'intitulé
/// `PartGroupLabel`), le mot rangé juste avant son nom dans la fiche du catalogue.
pub fn part_group(rom: &Rom, genre: u32, name: &str) -> Option<u32> {
    let (table, _) = genre_catalog(genre)?;
    let k = catalog_line(rom, genre, name)?;
    arm9_word(rom, table + 20 * k as u32 - 4)
}

/// Les tables des pièces possédées du bloc de partie : (genre, place des drapeaux, place des
/// nombres pour 13 et 14) `[CRA][code lu]`.
pub(crate) const OWNED_TABLES: [(u32, usize, Option<usize>); 8] = [
    (5, 0xE4, None),
    (8, 0xE4 + 0x3A, None),
    (9, 0xE4 + 0x79, None),
    (10, 0xE4 + 0xAE, None),
    (11, 0xE4 + 0xE6, None),
    (12, 0xE4 + 0x101, None),
    (13, DIORAMA_FLAGS, Some(DIORAMA_FLAGS + 0x3E)),
    (0xE, ITEM_FLAGS, Some(ITEM_FLAGS + 0x1E)),
];

/// La place des drapeaux de possession du genre `genre` dans le bloc de partie (5, 8 à 14).
pub fn owned_flags_at(genre: u32) -> Option<usize> {
    OWNED_TABLES.iter().find(|t| t.0 == genre).map(|t| t.1)
}

/// `OwnedPartsSetupForMode` (cas 0 : `marked` 1, `owned` 2 ; cas 4 : 1 et `0x80`) dans le bloc
/// de partie `block` : la possession effacée, puis chaque ligne des catalogues 5 et 8 à 14
/// marquée (bit 1) si son attribut porte `marked`, possédée si son attribut porte `owned`
/// (`OwnedPartsAddCount(+1)` : `0x0B`, plus 4 et le nombre + 1 pour les dioramas et les
/// objets) `[CRA][code lu]`.
fn setup_owned(rom: &Rom, block: &mut [u8], marked: u32, owned: u32) -> Result<(), AssetError> {
    for &(genre, flags_at, count_at) in &OWNED_TABLES {
        let (table, count) = genre_catalog(genre).expect("catalogue connu");
        block[flags_at..flags_at + count].fill(0);
        if let Some(c) = count_at {
            block[c..c + count].fill(0);
        }
        for k in 0..count {
            let attr = arm9_word(rom, table + 20 * k as u32 + 0xC)
                .ok_or_else(|| AssetError::NotInCatalog(format!("genre {genre}, ligne {k}")))?;
            if attr & marked != 0 {
                block[flags_at + k] |= 1;
            }
            if attr & owned != 0 {
                match count_at {
                    Some(c) => {
                        block[c + k] = (block[c + k] + 1).min(99);
                        block[flags_at + k] |= 0x0F;
                    }
                    None => block[flags_at + k] |= 0x0B,
                }
            }
        }
    }
    Ok(())
}

/// Donne `n` pièces nommées `name` du genre `genre` (5, 8 à 14 ; `n` négatif : en retire) dans
/// le bloc de partie `block` (`OwnedPartsAddByName`, `OwnedPartsAddCount`) : dioramas et
/// objets ont un nombre (0 à 99), les autres pièces sont possédées ou non ; possédée, ses
/// drapeaux reçoivent `0xB` (et 4 pour les dioramas et les objets), sinon perdent leurs bits 1
/// et 2. Rend vrai si le nombre a changé `[CRA][code lu ; CONFIRMÉ EXP-071]` (`ITM05` : `+0xAA`
/// 00 → 0F, `+0xC8` 0 → 1).
///
/// *SP_07* retiré (une seule fois dans le jeu, au jour 7 : notre Robo devient *SF_01*) emporte
/// *SP_08* et *SP_09* et marque *SF_02* et *SF_03* ; le *Super* (`ITM05`) arrivé à une borne repart
/// neuf (`+0x2E84`) `[CRA][code lu, OwnedPartsAddByName, OwnedPartsAddCount]`. Les tirages de
/// dioramas par nom (`RNDALL`, `RND1` à `RND4`) ne servent à aucun script (`script_cover`).
pub fn give_part(rom: &Rom, block: &mut [u8], genre: u32, name: &str, n: i32) -> bool {
    let Some(&(_, flags_at, count_at)) = OWNED_TABLES.iter().find(|t| t.0 == genre) else {
        return false;
    };
    let Some(k) = catalog_line(rom, genre, name) else {
        return false;
    };
    let n = n.clamp(-99, 99);
    if n == 0 {
        return false;
    }
    let (now, before) = match count_at {
        Some(c) => {
            let before = i32::from(block[c + k] as i8);
            let now = (before + n).clamp(0, 99);
            if name == "ITM05" && now != before + n {
                block[0x2E84..0x2E88].fill(0);
            }
            block[c + k] = now as u8;
            (now, before)
        }
        None => {
            let before = i32::from(block[flags_at + k] & 2 != 0);
            ((before + n).clamp(0, 1), before)
        }
    };
    if genre == 5 && name == "SP_07" && n < 0 {
        for (other, marked) in [("SP_08", 0), ("SP_09", 0), ("SF_02", 1), ("SF_03", 1)] {
            if let Some(k) = catalog_line(rom, genre, other) {
                match marked {
                    0 => block[flags_at + k] &= !3,
                    _ => block[flags_at + k] |= marked,
                }
            }
        }
    }
    if now < 1 {
        block[flags_at + k] &= !3;
    } else {
        block[flags_at + k] |= if count_at.is_some() { 0xF } else { 0xB };
    }
    now != before
}

/// Le compteur de chaque pièce des catalogues (genre 5, 8 à 14, nom) dans le bloc de partie, tel
/// que `PartInfoGetByName` le rend (`+0x30`) : le nombre possédé pour les dioramas et les objets
/// (13, 14), sinon 1 si possédée (bit 1 des drapeaux) `[CRA][code lu]`.
pub fn part_counts(rom: &Rom, block: &[u8]) -> HashMap<(u32, String), i32> {
    let mut counts = HashMap::new();
    for &(genre, flags_at, count_at) in &OWNED_TABLES {
        let Some((table, lines)) = genre_catalog(genre) else {
            continue;
        };
        for k in 0..lines {
            let name = arm9_word(rom, table + 20 * k as u32).and_then(|at| arm9_text(rom, at));
            let n = match count_at {
                Some(c) => block.get(c + k).map_or(0, |&n| i32::from(n as i8)),
                None => block.get(flags_at + k).map_or(0, |f| i32::from(f & 2 != 0)),
            };
            if let Some(name) = name {
                counts.insert((genre, name.to_owned()), n);
            }
        }
    }
    counts
}

/// Le nom affiché de la pièce nommée `name` (`SP_07`) du genre `genre` (5, 8 à 13) :
/// `PartInfoGetByName`, son message (`+8` de la ligne du catalogue) dans `msg/parts_name`, ses
/// balises développées (`expand_message_codes`) : la tête de mort des pièces et des arènes
/// « Illegal », l'icône de Chick, le diamant de Carat, AIRS et ARS `[CRA][code lu ; CONFIRMÉ
/// EXP-071, EXP-073 AJ3 : « You got the Carat◆ »]`.
pub fn part_display_name(rom: &Rom, genre: u32, name: &str) -> Option<String> {
    let (table, _) = genre_catalog(genre)?;
    let k = catalog_line(rom, genre, name)?;
    let n = arm9_word(rom, table + 4 + 20 * k as u32)? as usize;
    let bytes = crate::plain_file(rom, crate::PARTS_NAME_FILE).ok()?;
    let messages = hadron_formats::read_messages(&bytes).ok()?;
    Some(crate::expand_message_codes(&messages.get(n)?.raw))
}

/// Le nom et la description de la pièce nommée `name` du genre `genre`, quel que soit son
/// groupe : les messages `+8` (`msg/parts_name`) et `+0xC` (`msg/parts_info`) de sa ligne du
/// catalogue `[CRA][code lu : PartInfoGetByNameOrDefault ; CONFIRMÉ EXP-073 : « Random Select »,
/// la fiche `stage999` du choix de l'arène, hors des groupes 1 à 20 des listes]`.
pub fn part_texts(rom: &Rom, genre: u32, name: &str) -> Option<(String, String)> {
    let (table, _) = genre_catalog(genre)?;
    let at = table + 20 * catalog_line(rom, genre, name)? as u32;
    let bytes = crate::plain_file(rom, PARTS_INFO_FILE).ok()?;
    let infos = hadron_formats::read_messages(&bytes).ok()?;
    Some((
        part_display_name(rom, genre, name)?,
        infos.get(arm9_word(rom, at + 8)? as usize)?.text.clone(),
    ))
}

/// Les lignes de la liste de la visionneuse pour le genre `genre` (5, 8 à 12 : Battle Data ;
/// `0xE` : Items), d'après ses drapeaux (`flags`, un octet par ligne du catalogue) : voir
/// [`item_rows`].
pub fn catalog_rows(rom: &Rom, genre: u32, flags: &[u8]) -> Result<Vec<ItemRow>, AssetError> {
    let read = |path: &str| {
        hadron_formats::read_messages(&crate::plain_file(rom, path)?).map_err(|source| {
            AssetError::Format {
                path: path.to_owned(),
                source,
            }
        })
    };
    let messages = read(crate::PARTS_NAME_FILE)?;
    let infos = read(PARTS_INFO_FILE)?;
    let Some((names, count)) = genre_catalog(genre) else {
        return Ok(Vec::new());
    };
    let line_at = |k: usize| names - 4 + 20 * k as u32;
    let mut rows: Vec<(u32, ItemRow)> = (0..count)
        .filter(|&k| flags.get(k).is_some_and(|f| f & 2 != 0))
        .filter_map(|k| {
            let group = arm9_word(rom, line_at(k))?;
            let file = arm9_text(rom, arm9_word(rom, line_at(k) + 4)?)?.to_owned();
            let name = messages.get(arm9_word(rom, line_at(k) + 8)? as usize)?;
            let name = crate::expand_message_codes(&name.raw);
            let description = infos
                .get(arm9_word(rom, line_at(k) + 0xC)? as usize)?
                .text
                .clone();
            (1..=20).contains(&group).then_some((
                group,
                ItemRow {
                    line: k,
                    file,
                    name,
                    description,
                },
            ))
        })
        .collect();
    // Le tri est stable : à groupe égal, l'ordre du catalogue.
    rows.sort_by_key(|(group, _)| *group);
    Ok(rows.into_iter().map(|(_, row)| row).collect())
}

/// Les descriptions des pièces (`PartsInfoMsgLoad`).
pub const PARTS_INFO_FILE: &str = "msg/parts_info.cbmg";

/// L'objet `name` (`ITM27`…) est-il possédé : le bit 1 de ses drapeaux (`PartInfoGetByName`,
/// `flag_bit1`).
pub fn item_owned(rom: &Rom, game: &GameBlock, name: &str) -> bool {
    let (table, count) = ITEM_CATALOG;
    (0..count)
        .find(|&k| {
            arm9_word(rom, table + 20 * k as u32).and_then(|at| arm9_text(rom, at)) == Some(name)
        })
        .is_some_and(|k| game.bytes(ITEM_FLAGS + k, 1)[0] & 2 != 0)
}

/// Ce qui débloque les entrées de Notes (`AdviceListBuild`), lu dans la partie : le jour
/// (`0x020D0828`, bloc + `0x5340`), les variables 0x38, 0x3B, 0x3C et les objets ITM27
/// (*Movies*) et ITM08 (*Mission Battle*). Sans partie : rien de débloqué.
pub fn notes_progress(rom: &Rom, save: &Save) -> hadron_sim::notes::Progress {
    let Some(game) = &save.game else {
        return hadron_sim::notes::Progress::default();
    };
    let b = game.bytes(0x5340, 4);
    hadron_sim::notes::Progress {
        day: i32::from_le_bytes([b[0], b[1], b[2], b[3]]),
        var_38: game.game_var(0x38) as u32,
        var_3b: game.game_var(0x3B) as u32,
        var_3c: game.game_var(0x3C) as u32,
        itm27: item_owned(rom, game, "ITM27"),
        itm08: item_owned(rom, game, "ITM08"),
    }
}

/// Les textes-arguments de la fiche du héros (`AdviceScreenRun`, `TextSetStringArg` 0 à 3) : le
/// nom du joueur, son titre (`CommonMsgGetText(1, …)` : `msg_system`), le record du meilleur
/// combat (`+0xB1C` du bloc de partie, MAX Combo) et le mot `+0xB20` (Dungeon Arena), chacun
/// écrit sur 4 caractères (`%4d`) `[CRA][code lu]`. Sans partie : rien.
pub fn hero_sheet_args(rom: &Rom, save: &Save) -> Result<Vec<String>, AssetError> {
    let (Some(system), Some(game)) = (&save.system, &save.game) else {
        return Ok(vec![String::new(); 4]);
    };
    let path = "msg/msg_system.cbmg";
    let messages =
        hadron_formats::read_messages(&crate::plain_file(rom, path)?).map_err(|source| {
            AssetError::Format {
                path: path.to_owned(),
                source,
            }
        })?;
    let title = player_title_message(rom, save.records.as_deref());
    let title = messages
        .get(title as usize)
        .map(|m| m.text.clone())
        .unwrap_or_default();
    let number = |at: usize| {
        let b = game.bytes(at, 4);
        format!("{:4}", i32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    };
    Ok(vec![
        system.player_name(),
        title,
        number(0xB1C),
        number(0xB20),
    ])
}

/// Une fiche de résultats (`PlayRecordGet`, `0x27C` octets) : n° 0 *Story* dans le bloc de
/// partie (`+0x5438`, `0x020D0920`), n° 1 *Multiplayer* et 2 *Nintendo WFC* dans le bloc E600
/// (`+0x14`, `+0x290`) `[CRA][code lu ; CONFIRMÉ EXP-067]`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayRecord(Vec<u8>);

impl PlayRecord {
    /// Taille d'une fiche.
    pub const SIZE: usize = 0x27C;

    /// La fiche n° `sheet` (0 à 2) de la partie `game` et du bloc E600 `records` (en-tête
    /// compris) ; une fiche absente vaut zéro partout.
    pub fn read(game: &GameBlock, records: Option<&[u8]>, sheet: usize) -> Self {
        let bytes = match sheet {
            1 | 2 => records
                .and_then(|r| r.get([0x14, 0x290][sheet - 1]..)?.get(..Self::SIZE))
                .map(<[u8]>::to_vec),
            _ => Some(game.bytes(0x5438, Self::SIZE).to_vec()),
        };
        Self(bytes.unwrap_or_else(|| vec![0; Self::SIZE]))
    }

    fn word(&self, at: usize) -> i32 {
        i32::from(i16::from_le_bytes([self.0[at], self.0[at + 1]]))
    }

    /// Les victoires (`PlayRecordStat2Get`, *Wins*).
    pub fn wins(&self) -> i32 {
        self.word(2)
    }

    /// Les défaites (`PlayRecordStat4Get`, *Losses*).
    pub fn losses(&self) -> i32 {
        self.word(4)
    }

    /// *Times Used* de la ligne `line` du catalogue du genre (`PlayRecordPartCounter`).
    pub fn times_used(&self, genre: u32, line: usize) -> i32 {
        let at = match genre {
            5 => 6,
            8 => 0x7A,
            9 => 0xF8,
            10 => 0x162,
            11 => 0x1D2,
            12 => 0x208,
            _ => return 0,
        };
        match genre_catalog(genre) {
            Some((_, count)) if line < count => self.word(at + 2 * line),
            _ => 0,
        }
    }
}

/// La fiche *Story* dans le bloc de partie (`PlayRecordGet(0)`, `0x020D0920`).
const STORY_RECORD: usize = 0x5438;

/// Le compteur s16 d'usage de la ligne `index` du genre `genre` dans la fiche *Story*
/// (`PlayRecordPartCounter`), et la place du genre dans la table des pièces de la partie
/// (`PartFlags`, depuis `+0xE4`).
fn usage_slot(genre: u32) -> Option<(usize, usize)> {
    Some(match genre {
        5 => (6, 0),
        8 => (0x7A, 0x3A),
        9 => (0xF8, 0x79),
        10 => (0x162, 0xAE),
        11 => (0x1D2, 0xE6),
        12 => (0x208, 0x101),
        _ => return None,
    })
}

/// Les drapeaux de catalogue de la ligne `index` du genre (`PartCatalogAttrFlags` : `+0xC`).
pub fn catalog_attr(rom: &Rom, genre: u32, index: usize) -> u32 {
    genre_catalog(genre)
        .and_then(|(table, _)| arm9_word(rom, table + 20 * index as u32 + 0xC))
        .unwrap_or(0)
}

/// La classe du corps n° `index` (`PlayRecordBodyClass`) : 13 pour `SP_04`, 14 pour une pièce
/// interdite ou militaire (bits `0x18`), sinon celle du premier bit de classe testé, 0 sans
/// aucun `[CRA][code lu]`.
fn body_class(rom: &Rom, index: usize) -> i32 {
    if part_index(rom, PartFamily::Body, "SP_04") == Some(index) {
        return 13;
    }
    let a = catalog_attr(rom, 5, index);
    if a & 0x18 != 0 {
        return 14;
    }
    // Dans l'ordre des tests du jeu ; le premier bit (`0x40000`) laisse la classe à 0.
    const BITS: [(u32, i32); 13] = [
        (0x4_0000, 0),
        (0x8_0000, 1),
        (0x20_0000, 2),
        (0x40_0000, 3),
        (0x100_0000, 4),
        (0x80_0000, 5),
        (0x10_0000, 6),
        (0x800_0000, 7),
        (0x200_0000, 8),
        (0x400_0000, 9),
        (0x1000_0000, 10),
        (0x2000_0000, 11),
        (0x4000_0000, 12),
    ];
    BITS.iter()
        .find(|(bit, _)| a & bit != 0)
        .map_or(0, |&(_, c)| c)
}

/// La classe du gun n° `index` (`PlayRecordGunClass`) : 3 interdit ou militaire (`0x18`),
/// 0 court (`0x100`), 2 long (`0x400` sans `0x200`), sinon 1 `[CRA][code lu]`.
fn gun_class(rom: &Rom, index: usize) -> i32 {
    let a = catalog_attr(rom, 8, index);
    if a & 0x18 != 0 {
        3
    } else if a & 0x100 != 0 {
        0
    } else if a & 0x200 == 0 && a & 0x400 != 0 {
        2
    } else {
        1
    }
}

fn get16(block: &[u8], at: usize) -> i16 {
    i16::from_le_bytes([block[at], block[at + 1]])
}

fn set16(block: &mut [u8], at: usize, v: i16) {
    block[at..at + 2].copy_from_slice(&v.to_le_bytes());
}

fn get32(block: &[u8], at: usize) -> i32 {
    i32::from_le_bytes(block[at..at + 4].try_into().expect("4 octets"))
}

/// Le record de combo de la partie (bloc + `0xB1C`, de 0 à 9 999) après un combat de l'histoire
/// (`SaveBestCombatValueSet`, appelé par `ComputeCombatRewards` avec le plus gros combo du
/// combat, gagné ou perdu) `[CRA][code lu ; CONFIRMÉ EXP-073 : photo de la partie de
/// mis_combo]` : le plus grand des deux.
pub fn store_best_combo(block: &mut [u8], combo: i32) {
    let best = get32(block, 0xB1C).max(combo).clamp(0, 9_999);
    block[0xB1C..0xB20].copy_from_slice(&best.to_le_bytes());
}

/// La jauge de Fusion pure gardée dans la partie (bloc + `0xB18`, de 0 à 256 : `ModeRatingGet`
/// en modes de jeu 0, 1, 3 et 4), celle d'où part notre Robo (`UpperLoopSeed`).
pub fn fusion_gauge(block: &[u8]) -> i32 {
    get32(block, 0xB18).clamp(0, 256)
}

/// Range `gauge` comme jauge gardée de la partie (`ModeRatingSet`, bornée de 0 à 256) : la
/// jauge de fin d'un combat (`CombatResult + 0x28`, `UpperLoopComputeRewards`).
pub fn set_fusion_gauge(block: &mut [u8], gauge: i32) {
    block[0xB18..0xB1C].copy_from_slice(&gauge.clamp(0, 256).to_le_bytes());
}

/// La jauge de Fusion pure gardée dans la partie (`ModeRatingPtr` : bloc + `0xB18`, de 0 à
/// 256) augmentée de `gain` par le panneau de fin d'une victoire (`EndPanelApplyRewards` :
/// `ModeRatingAdd(CombatRewards.rank_rate)`) `[CRA][code lu ; CONFIRMÉ EXP-073 : photos de la
/// partie des missions gagnées, 0 → 52]`.
pub fn add_fusion_gauge(block: &mut [u8], gain: i32) {
    let gauge = (get32(block, 0xB18) + gain).clamp(0, 256);
    block[0xB18..0xB1C].copy_from_slice(&gauge.to_le_bytes());
}

/// La fiche *Story* de la partie en mémoire `block` (0x56B8 octets) après un combat
/// (`PlayRecordAddBattle`, appelé par `ComputeCombatRewards`) : un combat de plus, une victoire
/// ou une défaite selon `verdict` (rien de plus pour un match nul ; bornés à 9 999), un usage de plus (borné à 999) pour chacune des six
/// lignes : les cinq pièces de `loadout` et l'arène `arena` (`PlayRecordAddPartUse` : la
/// dernière classe de corps et de gun jouée retenue en `+0x274`, `+0x278` ; la pièce marquée
/// utilisée, bit 4 de la table des pièces : `PartLegalFlagSyncFromRecord`), puis les classes
/// favorites (`PlayRecordUpdateFavorites`) `[CRA][code lu ; CONFIRMÉ EXP-070 : relevé des
/// blocs]`.
pub fn add_battle_record(
    rom: &Rom,
    block: &mut [u8],
    loadout: &Loadout,
    arena: &str,
    verdict: hadron_sim::bout::Verdict,
) {
    let r = STORY_RECORD;
    let bump = |block: &mut [u8], at: usize, cap: i16| {
        let v = get16(block, at).saturating_add(1).min(cap);
        set16(block, at, v);
    };
    bump(block, r, 9999);
    match verdict {
        hadron_sim::bout::Verdict::Win => bump(block, r + 2, 9999),
        hadron_sim::bout::Verdict::Loss => bump(block, r + 4, 9999),
        hadron_sim::bout::Verdict::Draw => {}
    }
    let lines = [
        (5, part_index(rom, PartFamily::Body, &loadout.body)),
        (8, part_index(rom, PartFamily::Gun, &loadout.gun)),
        (9, part_index(rom, PartFamily::Bomb, &loadout.bomb)),
        (10, part_index(rom, PartFamily::Pod, &loadout.pod)),
        (11, part_index(rom, PartFamily::Legs, &loadout.legs)),
        (12, catalog_line(rom, 12, arena)),
    ];
    for (genre, index) in lines {
        // `PartIndexIsValid` : une ligne hors du catalogue ne compte pas.
        let (Some(index), Some((at, flags))) = (index, usage_slot(genre)) else {
            continue;
        };
        bump(block, r + at + 2 * index, 999);
        match genre {
            5 => block[r + 0x274..r + 0x278].copy_from_slice(&body_class(rom, index).to_le_bytes()),
            8 => block[r + 0x278..r + 0x27C].copy_from_slice(&gun_class(rom, index).to_le_bytes()),
            _ => {}
        }
        if get16(block, r + at + 2 * index) > 0 {
            block[0xE4 + flags + index] |= 4;
        }
    }
    // Les favoris : la classe la plus jouée (sommes des usages), la dernière jouée l'emportant
    // à égalité ou au-dessus.
    let favorite = |block: &[u8],
                    classes: usize,
                    count: usize,
                    base: usize,
                    class: &dyn Fn(usize) -> i32,
                    keep: usize,
                    last: usize| {
        let mut sums = vec![0i32; classes];
        for k in 0..count {
            let c = class(k) as usize;
            if let Some(s) = sums.get_mut(c) {
                *s += i32::from(get16(block, r + base + 2 * k));
            }
        }
        let sum = |c: i32| sums.get(c as usize).copied().unwrap_or(0);
        let mut best = get32(block, r + keep);
        for c in 0..classes as i32 {
            if sum(best) < sum(c) {
                best = c;
            }
        }
        let last = get32(block, r + last);
        if sum(best) <= sum(last) { last } else { best }
    };
    let body = favorite(block, 15, 0x3A, 6, &|k| body_class(rom, k), 0x26C, 0x274);
    block[r + 0x26C..r + 0x270].copy_from_slice(&body.to_le_bytes());
    let gun = favorite(block, 4, 0x3F, 0x7A, &|k| gun_class(rom, k), 0x270, 0x278);
    block[r + 0x270..r + 0x274].copy_from_slice(&gun.to_le_bytes());
}

/// La saleté des pièces portées `loadout` écrite dans la partie en mémoire `block` : pour
/// chacune, ses compteurs, leurs niveaux et le niveau de la pièce (le jeu les écrit pendant le
/// combat, `DirtAddByKind` sur la table `+0x220`) `[CRA][CONFIRMÉ EXP-070 : relevé des blocs]`.
pub fn store_dirt(rom: &Rom, block: &mut [u8], loadout: &Loadout, dirt: &hadron_sim::dirt::Dirt) {
    let parts = [
        (
            PartFamily::Body,
            &loadout.body,
            dirt.body.counters.to_vec(),
            dirt.body.levels.to_vec(),
            dirt.body.level,
        ),
        (
            PartFamily::Gun,
            &loadout.gun,
            vec![dirt.gun.counter],
            vec![dirt.gun.level],
            dirt.gun.level,
        ),
        (
            PartFamily::Bomb,
            &loadout.bomb,
            vec![dirt.bomb.counter],
            vec![dirt.bomb.level],
            dirt.bomb.level,
        ),
        (
            PartFamily::Pod,
            &loadout.pod,
            vec![dirt.pod.counter],
            vec![dirt.pod.level],
            dirt.pod.level,
        ),
        (
            PartFamily::Legs,
            &loadout.legs,
            dirt.legs.counters.to_vec(),
            dirt.legs.levels.to_vec(),
            dirt.legs.level,
        ),
    ];
    for (family, name, counters, levels, overall) in parts {
        let Some(index) = part_index(rom, family, name) else {
            continue;
        };
        let (table, size, count, at_levels) = family.dirt_layout();
        let at = table + size * index;
        let first = if family == PartFamily::Body { 2 } else { 0 };
        for (k, c) in counters.iter().take(count).enumerate() {
            block[at + first + 2 * k..at + first + 2 * k + 2].copy_from_slice(&c.to_le_bytes());
        }
        for (k, l) in levels.iter().take(count).enumerate() {
            block[at + at_levels + k] = *l as u8;
        }
        block[at + at_levels + count] = overall as u8;
    }
}
