//! La sauvegarde de la cartouche : 64 Kio, quatre blocs, chacun écrit en deux copies.
//!
//! Description et preuves : `docs/re/formats/save.md` (étape 11.2, partie a).
//!
//! Image : un cahier où chaque fiche est recopiée deux fois, avec en tête un mot de passe et
//! en pied un nombre de contrôle (CRC-32) calculé sur tout le reste. Une fiche dont le nombre
//! ne retombe pas juste est abîmée ; on lit alors sa photocopie.

use binrw::binrw;

use crate::{FormatError, read_exact, text};

/// Taille de la puce de sauvegarde, en octets [CRA][observation EXP-066] (zone `SRAM` de
/// BizHawk).
pub const SAVE_SIZE: usize = 0x10000;

/// La signature en tête de chaque bloc valide (comparée sur 16 octets par
/// `BackupMagicMatches`) [CRA][code lu].
pub const SAVE_MAGIC: [u8; 16] = *b"j7Y5bFE4VBhDq1G\0";

/// La seule version acceptée à la lecture (`BackupReadTaskStep`) [CRA][code lu].
pub const SAVE_VERSION: u32 = 5;

/// Les quatre blocs de la sauvegarde [CRA][code lu ; CONFIRMÉ EXP-066].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockKind {
    /// Le bloc système : nom du joueur, touches, options (`SaveSystemBlockRead`).
    System,
    /// Le bloc de partie : argent, pièces, équipements, variables… (`SaveGameBlockRead`).
    Game,
    /// Le bloc E600 (`SaveBlockE600Read`), rôle [INCONNU].
    E600,
    /// Le bloc BC00 (`SaveBlockBC00Read`), rôle [INCONNU] ; vide (`FF`) dans la sauvegarde du
    /// développeur.
    Bc00,
}

impl BlockKind {
    /// Taille du bloc, CRC compris.
    pub const fn size(self) -> usize {
        match self {
            Self::System => 0x34,
            Self::Game => 0x56B8,
            Self::E600 => 0xCD4,
            Self::Bc00 => 0x1424,
        }
    }

    /// Adresses des deux copies, dans l'ordre où le jeu les essaie.
    pub const fn copies(self) -> [usize; 2] {
        match self {
            Self::System => [0x0, 0x100],
            Self::Game => [0x200, 0x5F00],
            Self::E600 => [0xE600, 0xF300],
            Self::Bc00 => [0xBC00, 0xD100],
        }
    }
}

/// Ce que la lecture d'un bloc trouve (`BackupReadTaskStep`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockRead<'a> {
    /// Une copie valide : la première si elle l'est, sinon la seconde.
    Valid(&'a [u8]),
    /// Aucune copie valide, et la seconde n'a même pas la signature (cartouche neuve).
    Missing,
    /// Aucune copie valide, mais la seconde a la signature : le jeu lève alors son drapeau
    /// « sauvegarde abîmée » (`BackupCorruptFlag`).
    Corrupt,
}

/// Le CRC-32 de zlib (polynôme réfléchi `0xEDB88320`, départ et fin inversés), celui de
/// `Crc32Calc` [CRA][CONFIRMÉ EXP-066].
///
/// Calculé bit par bit, sans table : 22 Kio en tout, inutile d'aller plus vite.
pub fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &byte in bytes {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            // Le bit qui sort à droite décide si l'on « soustrait » (XOR) le polynôme.
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

/// Signature, CRC du bloc moins son dernier mot, version 5 : les trois épreuves de la lecture.
fn is_valid(block: &[u8]) -> bool {
    let (body, crc) = block.split_at(block.len() - 4);
    block[..16] == SAVE_MAGIC
        && crc32(body).to_le_bytes() == crc
        && block[0x10..0x14] == SAVE_VERSION.to_le_bytes()
}

/// Lit un bloc comme le jeu : la première copie, sinon la seconde. `save` fait
/// [`SAVE_SIZE`] octets (vérifié par [`read_save`]).
pub fn read_block(save: &[u8], kind: BlockKind) -> BlockRead<'_> {
    let [first, second] = kind.copies().map(|at| &save[at..at + kind.size()]);
    if is_valid(first) {
        BlockRead::Valid(first)
    } else if is_valid(second) {
        BlockRead::Valid(second)
    } else if second[..16] == SAVE_MAGIC {
        BlockRead::Corrupt
    } else {
        BlockRead::Missing
    }
}

/// L'en-tête commun des blocs.
#[binrw]
#[brw(little)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveHeader {
    /// 0x00 : [`SAVE_MAGIC`].
    pub magic: [u8; 16],
    /// 0x10 : [`SAVE_VERSION`].
    pub version: u32,
}

/// Le bloc système (0x34 octets ; en mémoire en `0x020C9208`) [CRA][code lu ; CONFIRMÉ
/// EXP-066].
#[binrw]
#[brw(little)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SystemBlock {
    /// 0x00.
    pub header: SaveHeader,
    /// 0x14 à 0x1F : nuls dans la sauvegarde du développeur, rôle [INCONNU].
    pub unknown_14: [u8; 12],
    /// 0x20 : nom du joueur, terminé par un `00` (la suite garde d'anciennes lettres).
    pub player_name: [u8; 13],
    /// 0x2D : configuration des touches, 0 à 3.
    pub key_config: u8,
    /// 0x2E : main du stylet au Garage : 0 *Righty*, 5 *Lefty* [CRA][CONFIRMÉ EXP-067].
    pub garage_hand: u8,
    /// 0x2F : option de caméra (6 par défaut).
    pub camera_option: u8,
    /// 0x30 : CRC-32 des 0x30 octets d'avant.
    pub crc: u32,
}

impl SystemBlock {
    /// Le nom du joueur, sans le `00` final ni ce qui le suit.
    pub fn player_name(&self) -> String {
        text(&self.player_name)
    }

    /// Le bloc lu dans ses 0x34 octets (sans contrôle : [`read_block`] juge les copies).
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, FormatError> {
        read_exact(bytes, BlockKind::System.size())
    }

    /// Les 0x34 octets du bloc, tels quels (l'en-tête et le CRC ne sont posés que par
    /// [`write_block`]).
    pub fn to_bytes(&self) -> Vec<u8> {
        use binrw::BinWrite;
        let mut out = std::io::Cursor::new(Vec::with_capacity(BlockKind::System.size()));
        // Écrire dans un Vec ne peut pas échouer.
        self.write(&mut out).expect("écriture en mémoire");
        out.into_inner()
    }
}

/// Écrit le bloc `block` du genre `kind` dans la puce `save` (`BackupWriteTaskStep`) : pose sa
/// signature, la version 5 et son CRC-32, puis l'écrit dans ses deux copies, la première puis
/// la seconde ; le reste de la puce ne change pas. Rend le bloc scellé, celui que garde aussi
/// la mémoire du jeu [CRA][code lu ; CONFIRMÉ EXP-067].
pub fn write_block(save: &mut [u8], kind: BlockKind, block: &[u8]) -> Result<Vec<u8>, FormatError> {
    for (expected, found) in [(SAVE_SIZE, save.len()), (kind.size(), block.len())] {
        if expected != found {
            return Err(FormatError::WrongSize { expected, found });
        }
    }
    let mut sealed = block.to_vec();
    sealed[..16].copy_from_slice(&SAVE_MAGIC);
    sealed[0x10..0x14].copy_from_slice(&SAVE_VERSION.to_le_bytes());
    let n = kind.size() - 4;
    let crc = crc32(&sealed[..n]);
    sealed[n..].copy_from_slice(&crc.to_le_bytes());
    for at in kind.copies() {
        save[at..at + kind.size()].copy_from_slice(&sealed);
    }
    Ok(sealed)
}

/// Le bloc de partie (0x56B8 octets ; en mémoire en `0x020CB4E8`) [CRA][code lu ; CONFIRMÉ
/// EXP-066]. Seul le début est découpé ; le reste l'est au fil des menus (étape 11.3).
#[binrw]
#[brw(little)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameBlock {
    /// 0x00.
    pub header: SaveHeader,
    /// 0x14 : état de la partie, 0 à 2 (0 : pas de partie, mène à la saisie du nom).
    pub state: i32,
    /// 0x18 : argent, au plus 9 999 999.
    pub money: i32,
    /// 0x1C : expérience, au plus 9 999.
    pub exp: i32,
    /// 0x20 : temps de jeu, en tics du compteur de la console.
    pub play_time: u64,
    /// 0x28 à 0x56B3 : pas encore découpé (voir `tools/disasm/structs.csv`, `SaveGameBlock`).
    #[br(count = BlockKind::Game.size() - 0x28 - 4)]
    pub rest: Vec<u8>,
    /// 0x56B4 : CRC-32 des 0x56B4 octets d'avant.
    pub crc: u32,
}

impl GameBlock {
    /// Le bloc lu dans ses 0x56B8 octets (sans contrôle : [`read_block`] juge les copies).
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, FormatError> {
        read_exact(bytes, BlockKind::Game.size())
    }

    /// Les 0x56B8 octets du bloc, tels quels (l'en-tête et le CRC ne sont reposés que par
    /// [`write_block`]).
    pub fn to_bytes(&self) -> Vec<u8> {
        use binrw::BinWrite;
        let mut out = std::io::Cursor::new(Vec::with_capacity(BlockKind::Game.size()));
        // Écrire dans un Vec ne peut pas échouer.
        self.write(&mut out).expect("écriture en mémoire");
        out.into_inner()
    }
}

/// Les cinq sortes de pièces qui ont une saleté.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PartFamily {
    Body,
    Gun,
    Bomb,
    Pod,
    Legs,
}

impl PartFamily {
    /// Dans l'ordre des fiches d'équipement (corps, pistolet, bombe, pod, jambes).
    pub const ALL: [Self; 5] = [Self::Body, Self::Gun, Self::Bomb, Self::Pod, Self::Legs];

    /// Où commence sa table de saleté dans le bloc de partie, la taille d'une case, le nombre
    /// de compteurs et où sont les niveaux dans la case (`PartInfoFill` : table des fiches de
    /// pièces en `+0x220`, `0x020CB708`) [CRA][code lu ; CONFIRMÉ EXP-066].
    pub const fn dirt_layout(self) -> (usize, usize, usize, usize) {
        match self {
            Self::Body => (0x220, 0x18, 7, 0x10),
            Self::Gun => (0x220 + 0x570, 4, 1, 2),
            Self::Bomb => (0x220 + 0x66C, 4, 1, 2),
            Self::Pod => (0x220 + 0x740, 4, 1, 2),
            Self::Legs => (0x220 + 0x820, 8, 2, 4),
        }
    }
}

/// La saleté d'une pièce dans la sauvegarde : ses compteurs et leurs niveaux (1 = propre).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartDirt {
    pub counters: Vec<u16>,
    pub levels: Vec<u8>,
}

impl GameBlock {
    /// Un bloc tout à zéro (en-tête et CRC compris), comme le fait `SaveGameBlockInitNew`
    /// avant de le remplir ; signature, version et CRC ne sont posés qu'à l'écriture.
    pub fn zeroed() -> Self {
        Self {
            header: SaveHeader {
                magic: [0; 16],
                version: 0,
            },
            state: 0,
            money: 0,
            exp: 0,
            play_time: 0,
            rest: vec![0; BlockKind::Game.size() - 0x28 - 4],
            crc: 0,
        }
    }

    /// `n` octets à la place `at` du bloc (décalage depuis son début, comme dans l'atlas), à
    /// partir de `0x28`.
    pub fn bytes(&self, at: usize, n: usize) -> &[u8] {
        &self.rest[at - 0x28..at - 0x28 + n]
    }

    fn bytes_mut(&mut self, at: usize, n: usize) -> &mut [u8] {
        &mut self.rest[at - 0x28..at - 0x28 + n]
    }

    /// Pose le nom n° `k` (0 corps à 4 jambes) de la fiche d'équipement n° `set`.
    pub fn set_loadout_name(&mut self, set: usize, k: usize, name: &str) {
        let slot = self.bytes_mut(0xB2C + 0x3D0 * set + 8 * k, 8);
        slot.fill(0);
        // Au plus 7 lettres : le `00` final reste.
        let n = name.len().min(7);
        slot[..n].copy_from_slice(&name.as_bytes()[..n]);
    }

    /// Met la pièce n° `index` du catalogue au niveau de saleté 1 (niveaux, et l'octet qui les
    /// suit : moyenne du corps et des jambes, copie du niveau des autres), tous ses compteurs à
    /// `counter` (`PartRecordsResetDirt`, puis `DirtAddByKind` pour les pièces de départ)
    /// [CRA][code lu ; CONFIRMÉ EXP-066]. `counter` doit rester sous le premier palier.
    pub fn set_clean_part(&mut self, family: PartFamily, index: usize, counter: u16) {
        let (table, size, count, levels) = family.dirt_layout();
        let at = table + size * index;
        let first = if family == PartFamily::Body { 2 } else { 0 };
        for k in 0..count {
            self.bytes_mut(at + first + 2 * k, 2)
                .copy_from_slice(&counter.to_le_bytes());
        }
        self.bytes_mut(at + levels, count + 1).fill(1);
    }

    /// Le genre (`+0x00`) de la case du corps n° `index` du catalogue (voir
    /// [`GameBlock::set_body_kind`]).
    pub fn body_kind(&self, index: usize) -> u8 {
        self.bytes(0x220 + 0x18 * index, 1)[0]
    }

    /// Pose le genre (`+0x00`) de la case du corps n° `index` du catalogue (`DirtSetBodyLevel` :
    /// 1 pour `MG_01` et `FV_02`, 2 pour `SP_03`, 0 sinon) [CRA][code lu ; CONFIRMÉ EXP-066].
    pub fn set_body_kind(&mut self, index: usize, kind: u8) {
        self.bytes_mut(0x220 + 0x18 * index, 1)[0] = kind;
    }

    fn u16_at(&self, at: usize) -> u16 {
        let b = self.bytes(at, 2);
        u16::from_le_bytes([b[0], b[1]])
    }

    /// La variable de partie n° `n`, 0 à 255 (`GameVarGet`, `+0x2F24`) [CRA][code lu].
    pub fn game_var(&self, n: usize) -> i32 {
        let b = self.bytes(0x2F24 + 4 * n, 4);
        i32::from_le_bytes([b[0], b[1], b[2], b[3]])
    }

    /// Les noms des cinq pièces de la fiche d'équipement n° `set`, 0 à 8 (corps, pistolet,
    /// bombe, pod, jambes : 8 octets chacun, `SaveLoadoutSetGet`, `+0xB2C + set × 0x3D0`)
    /// [CRA][code lu ; CONFIRMÉ EXP-065, EXP-066].
    pub fn loadout_names(&self, set: usize) -> [String; 5] {
        std::array::from_fn(|k| text(self.bytes(0xB2C + 0x3D0 * set + 8 * k, 8)))
    }

    /// Le niveau d'ensemble de la saleté de la pièce n° `index` de son catalogue : l'octet qui
    /// suit ses niveaux (corps `+0x17`, gun, bombe, pod `+3`, jambes `+6` de sa case), que
    /// montrent les lignes de la colonne des pièces du Garage (`GarageTierFrom…`)
    /// [CRA][code lu ; CONFIRMÉ EXP-067, G1 d].
    pub fn part_dirt_overall(&self, family: PartFamily, index: usize) -> u8 {
        let (table, size, count, levels) = family.dirt_layout();
        self.bytes(table + size * index + levels + count, 1)[0]
    }

    /// La saleté de la pièce n° `index` de son catalogue (`PartIndexByName`) : une case par
    /// pièce du catalogue, pas par numéro de fichier [CRA][code lu ; CONFIRMÉ EXP-066].
    pub fn part_dirt(&self, family: PartFamily, index: usize) -> PartDirt {
        let (table, size, count, levels) = family.dirt_layout();
        let at = table + size * index;
        // Les compteurs du corps commencent en +2 ; ceux des autres pièces, en +0.
        let first = if family == PartFamily::Body { 2 } else { 0 };
        PartDirt {
            counters: (0..count)
                .map(|k| self.u16_at(at + first + 2 * k))
                .collect(),
            levels: self.bytes(at + levels, count).to_vec(),
        }
    }
}

/// La sauvegarde telle que le jeu la retient au démarrage (`SaveLoadAllOnBoot`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Save {
    /// Le bloc système, `None` s'il manque : le jeu le remet alors à neuf.
    pub system: Option<SystemBlock>,
    /// Le bloc de partie, `None` s'il manque : le jeu en crée un neuf.
    pub game: Option<GameBlock>,
    /// Le bloc E600 tel quel (0xCD4 octets, en-tête compris ; en mémoire en `0x020CA814`), `None`
    /// s'il manque : il porte les fiches de joueur n° 1 et 2 (`PlayRecordGet` : `+0x14` et
    /// `+0x290`) `[CRA][code lu]`.
    pub records: Option<Vec<u8>>,
    /// Vrai si le jeu jugerait la sauvegarde abîmée : il remet tout à neuf et le dit
    /// (`SystemErrorScreenRun(1)`) ; `system` et `game` sont alors `None`.
    pub broken: bool,
}

/// Le bloc E600 d'une partie neuve (`SaveBlockE600Clear`, par `SaveResetAllDefaults`) : tout à
/// zéro, sauf `+0x510` = 1 et `+0x512` = 2 (u16) ; l'en-tête et le CRC sont posés à l'écriture
/// ([`write_block`]) `[CRA][code lu]`.
pub fn new_records() -> Vec<u8> {
    let mut block = vec![0; BlockKind::E600.size()];
    block[0x510..0x512].copy_from_slice(&1u16.to_le_bytes());
    block[0x512..0x514].copy_from_slice(&2u16.to_le_bytes());
    block
}

/// Lit la puce entière comme au démarrage du jeu [CRA][code lu, `SaveLoadAllOnBoot`].
///
/// Une sauvegarde est **abîmée** si l'un de ses blocs l'est ([`BlockRead::Corrupt`]), ou si
/// ses blocs système, partie et E600 ne sont ni tous là, ni tous absents, ni « le système
/// seul » (options réglées avant la première partie).
pub fn read_save(bytes: &[u8]) -> Result<Save, FormatError> {
    if bytes.len() != SAVE_SIZE {
        return Err(FormatError::WrongSize {
            expected: SAVE_SIZE,
            found: bytes.len(),
        });
    }
    let reads = [
        BlockKind::System,
        BlockKind::Game,
        BlockKind::E600,
        BlockKind::Bc00,
    ]
    .map(|kind| read_block(bytes, kind));
    let corrupt = reads.contains(&BlockRead::Corrupt);
    let [system, game, e600] = [0, 1, 2].map(|k| matches!(reads[k], BlockRead::Valid(_)));
    let allowed = (system && game && e600) || (!game && !e600);
    if corrupt || !allowed {
        return Ok(Save {
            system: None,
            game: None,
            records: None,
            broken: true,
        });
    }
    Ok(Save {
        system: parse(reads[0])?,
        game: parse(reads[1])?,
        records: match reads[2] {
            BlockRead::Valid(block) => Some(block.to_vec()),
            _ => None,
        },
        broken: false,
    })
}

/// Décode un bloc valide en `T` ; `None` pour un bloc absent. Générique (comme un template
/// C++) : une fermeture ne peut pas l'être, son type de retour se fixe au premier appel.
fn parse<T>(read: BlockRead) -> Result<Option<T>, FormatError>
where
    T: binrw::BinRead,
    for<'a> T::Args<'a>: Default,
{
    match read {
        BlockRead::Valid(block) => read_exact(block, block.len()).map(Some),
        _ => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Une puce vierge (`FF` partout, comme une mémoire flash effacée).
    fn blank() -> Vec<u8> {
        vec![0xFF; SAVE_SIZE]
    }

    /// Écrit un bloc valide (signature, version, CRC) dans la copie n° `copy`.
    fn put(save: &mut [u8], kind: BlockKind, copy: usize) {
        let at = kind.copies()[copy];
        let block = &mut save[at..at + kind.size()];
        block.fill(0);
        block[..16].copy_from_slice(&SAVE_MAGIC);
        block[0x10..0x14].copy_from_slice(&SAVE_VERSION.to_le_bytes());
        let n = kind.size() - 4;
        let crc = crc32(&block[..n]);
        block[n..].copy_from_slice(&crc.to_le_bytes());
    }

    fn full() -> Vec<u8> {
        let mut save = blank();
        for kind in [BlockKind::System, BlockKind::Game, BlockKind::E600] {
            put(&mut save, kind, 0);
            put(&mut save, kind, 1);
        }
        save
    }

    #[test]
    fn a_written_block_reads_back_and_leaves_the_rest() {
        let mut save = full();
        let before = save.clone();
        let mut system = read_save(&save).unwrap().system.unwrap();
        system.key_config = 3;
        system.garage_hand = 5;
        system.camera_option = 7;
        write_block(&mut save, BlockKind::System, &system.to_bytes()).unwrap();
        let back = read_save(&save).unwrap().system.unwrap();
        assert_eq!(back.crc, crc32(&system.to_bytes()[..0x30]));
        assert_eq!(
            back,
            SystemBlock {
                crc: back.crc,
                ..system
            }
        );
        // Les deux copies écrites, rien d'autre.
        for (i, (a, b)) in before.iter().zip(&save).enumerate() {
            let copy = BlockKind::System
                .copies()
                .iter()
                .any(|&at| (at..at + 0x34).contains(&i));
            assert!(a == b || copy, "octet {i:#X} changé hors des copies");
        }
        assert_eq!(save[..0x34], save[0x100..0x134]);
    }

    #[test]
    fn crc32_is_the_zlib_one() {
        // La valeur de contrôle classique du CRC-32 de zlib.
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    }

    #[test]
    fn a_damaged_first_copy_falls_back_to_the_second() {
        let mut save = full();
        save[0x200 + 0x18] ^= 1; // une lettre change : le CRC ne retombe plus juste
        let BlockRead::Valid(block) = read_block(&save, BlockKind::Game) else {
            panic!("seconde copie attendue");
        };
        assert_eq!(block.as_ptr(), save[0x5F00..].as_ptr());
        assert!(!read_save(&save).unwrap().broken);
    }

    #[test]
    fn both_copies_damaged_break_the_save() {
        let mut save = full();
        save[0x200 + 0x18] ^= 1;
        save[0x5F00 + 0x18] ^= 1;
        assert_eq!(read_block(&save, BlockKind::Game), BlockRead::Corrupt);
        let read = read_save(&save).unwrap();
        assert!(read.broken && read.system.is_none() && read.game.is_none());
    }

    #[test]
    fn which_mixes_of_blocks_are_allowed() {
        // Cartouche neuve : rien, sans erreur.
        let read = read_save(&blank()).unwrap();
        assert!(!read.broken && read.system.is_none() && read.game.is_none());
        // Le système seul (options réglées avant la première partie) : sans erreur.
        let mut save = blank();
        put(&mut save, BlockKind::System, 0);
        let read = read_save(&save).unwrap();
        assert!(!read.broken && read.system.is_some() && read.game.is_none());
        // La partie sans le bloc E600 : abîmée.
        let mut save = full();
        save[0xE600..0xE600 + 16].fill(0xFF);
        save[0xF300..0xF300 + 16].fill(0xFF);
        assert!(read_save(&save).unwrap().broken);
    }

    #[test]
    fn a_wrong_size_is_refused() {
        assert!(read_save(&[0; 100]).is_err());
    }

    /// La première sauvegarde sur une puce vierge : E600 neuf, système, partie ; relue entière.
    /// Erreur volontaire : sans E600, la même puce est abîmée.
    #[test]
    fn the_first_save_reads_back_whole() {
        let mut save = blank();
        let mut system = blank();
        put(&mut system, BlockKind::System, 0);
        let system = read_save(&system).unwrap().system.unwrap();
        let game = vec![0; BlockKind::Game.size()];
        write_block(&mut save, BlockKind::System, &system.to_bytes()).unwrap();
        write_block(&mut save, BlockKind::Game, &game).unwrap();
        assert!(read_save(&save).unwrap().broken, "sans E600 : abîmée");
        write_block(&mut save, BlockKind::E600, &new_records()).unwrap();
        let back = read_save(&save).unwrap();
        assert!(!back.broken && back.system.is_some() && back.game.is_some());
        let records = back.records.unwrap();
        assert_eq!(&records[0x510..0x514], &[1, 0, 2, 0]);
    }
}
