//! Les scripts de l'aventure `NSF0` (`script2/day/dayNNN/dayNNN_{1,2}.aslz`, et `director`,
//! `debug`, `default.slz` ; fiche `docs/re/formats/nsf0.md`) `[CRA][CONFIRMÉ EXP-071]`.
//!
//! Image : un classeur de partitions. La couverture (l'en-tête) dit combien il y a de
//! déclencheurs et où commencent les pages ; le sommaire (les déclencheurs) dit « si l'on parle
//! au personnage 0x14, aller page 0x208 » ; les pages (le code) sont des commandes à la suite,
//! chacune préfixée de son numéro et de sa longueur.
//!
//! Le sens des opérandes, commande par commande, vient ensuite (12.1 b) : ici, ils restent des
//! octets bruts.

use std::io::Cursor;

use binrw::BinRead;

use crate::FormatError;

/// La taille de l'en-tête, qui est aussi la place de la table des déclencheurs.
const HEADER_SIZE: u32 = 0x20;

/// La taille d'un déclencheur de la table (la même pour les cinq codes de la table).
const TRIGGER_SIZE: u8 = 0x20;

/// L'en-tête (0x20 octets).
#[derive(BinRead, Debug)]
// `magic` : binrw lit ces 8 octets et refuse le fichier s'ils diffèrent. Le jeu, lui, les compare
// sans tenir compte du résultat (`AdvScriptFileLoad`) ; les 2 262 fichiers les portent tous.
#[br(little, magic = b"NSF0048\0")]
struct Header {
    /// 0x0C : le nombre de déclencheurs de la table.
    // `magic` sur un champ : binrw lit d'abord la valeur donnée (0x08 : où commence la table,
    // toujours 0x20, juste après l'en-tête), la compare, puis la jette.
    #[br(magic = 0x20u32)]
    triggers: u32,
    /// 0x10 : où commence le code (= la fin de la table).
    // `assert` : binrw vérifie la condition pendant la lecture, et échoue sinon.
    #[br(assert(code_at == HEADER_SIZE + u32::from(TRIGGER_SIZE) * triggers))]
    code_at: u32,
    /// 0x14 : la taille du code (il va jusqu'à la fin du fichier) ; 0x18 à 0x1F : à zéro.
    // `pad_after` : saute les 8 octets qui suivent, sans les garder.
    #[br(pad_after = 8)]
    code_len: u32,
}

/// Un déclencheur de la table, que le jeu repasse à chaque tour (`AdvScriptRunAutoEvents`,
/// `AdvScriptRun`).
#[derive(BinRead, Clone, Debug, PartialEq, Eq)]
#[br(little)]
pub struct Trigger {
    /// Le code : 0 `Label` (un nom d'événement, `event/eve_…`), 1 `Condition`, 2 `JumpOnce`,
    /// 3 `TalkTrigger` (parler à un personnage), 4 `AreaTrigger`.
    pub code: u8,
    /// Les opérandes, bruts (0x02 à 0x1B), après la taille (0x01, toujours 0x20 : lue et
    /// comparée par `magic`).
    #[br(magic = 0x20u8)]
    pub operands: [u8; 26],
    /// 0x1C : où va le script, en octets depuis le début du code (toujours sur le début d'une
    /// commande, sur les 137 977 déclencheurs de la ROM).
    pub target: u32,
}

/// Une commande du code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Command<'a> {
    /// Sa place, en octets depuis le début du code (ce que visent les sauts et les déclencheurs).
    pub at: u32,
    /// Son numéro (`AdvScriptDispatchCmd` : octet 0).
    pub code: u8,
    /// Toute la commande, numéro et taille compris (octet 1 = sa longueur).
    pub bytes: &'a [u8],
}

/// Nos noms des commandes, par numéro (`AdvScriptDispatchCmd`, `tools/disasm/names.csv` :
/// `AdvScriptCmd<Nom>`). Les numéros que le `switch` ne traite pas (0x11, 0x24, 0x47, 0x48,
/// 0x4F à 0x63) n'en ont pas ; 0x0F, 0x16, 0x19 et 0x1C rejoignent la commande voisine.
const NAMES: [(u8, &str); 76] = [
    (0x00, "Label"),
    (0x01, "Condition"),
    (0x02, "JumpOnce"),
    (0x03, "TalkTrigger"),
    (0x04, "AreaTrigger"),
    (0x05, "SetMapId"),
    (0x06, "Bg3AutoScroll"),
    (0x07, "SetDay"),
    (0x08, "ChangeMap"),
    (0x09, "ScreenFade"),
    (0x0A, "CinescoBars"),
    (0x0B, "CameraFocus"),
    (0x0C, "CameraPanAddPoint"),
    (0x0D, "CameraPanPause"),
    (0x0E, "CameraPanRun"),
    (0x0F, "Cmd0F"),
    (0x10, "ActorSpawn"),
    (0x12, "ActorShow"),
    (0x13, "SetPlayerActor"),
    (0x14, "ActorWarp"),
    (0x15, "DoorForce"),
    (0x16, "Cmd16"),
    (0x17, "PortraitShow"),
    (0x18, "Nop"),
    (0x19, "Talk19"),
    (0x1A, "Talk"),
    (0x1B, "TalkClose"),
    (0x1C, "Choice1C"),
    (0x1D, "Choice"),
    (0x1E, "SetVar"),
    (0x1F, "MapCellObjSet"),
    (0x20, "ActorAnim"),
    (0x21, "ActorSetTalkTurn"),
    (0x22, "ActorSetSolid"),
    (0x23, "ActorFace"),
    (0x25, "PartyFollow"),
    (0x26, "ActorPlace"),
    (0x27, "ActorMove"),
    (0x28, "ActorRouteTurn"),
    (0x29, "SetBehavior"),
    (0x2A, "ActorWaitIdle"),
    (0x2B, "PlayMovie"),
    (0x2C, "Wait"),
    (0x2D, "BattleStart"),
    (0x2E, "SubjectBattle"),
    (0x2F, "Stall"),
    (0x30, "MapChange"),
    (0x31, "PartGive"),
    (0x32, "ShopOpen"),
    (0x33, "Bgm"),
    (0x34, "SePlay"),
    (0x35, "ArcadeRun"),
    (0x36, "SetVarYield"),
    (0x37, "SystemValueGet"),
    (0x38, "SystemFlagSet"),
    (0x39, "PartDirt"),
    (0x3A, "BrushBattle"),
    (0x3B, "Mosaic"),
    (0x3C, "PalFade"),
    (0x3D, "WindowRect"),
    (0x3E, "BgScrollStop"),
    (0x3F, "BgScrollPreset"),
    (0x40, "BgScrollRun"),
    (0x41, "PartyFormation"),
    (0x42, "StartRequest11"),
    (0x43, "SurvivalBattle"),
    (0x44, "Goto"),
    (0x45, "Call"),
    (0x46, "Return"),
    (0x49, "IfEq"),
    (0x4A, "IfNe"),
    (0x4B, "IfGt"),
    (0x4C, "IfLt"),
    (0x4D, "IfGe"),
    (0x4E, "IfLe"),
    (0x64, "End"),
];

/// Notre nom d'une commande ou d'un déclencheur (`None` : numéro sans traitement dans le jeu).
pub fn command_name(code: u8) -> Option<&'static str> {
    NAMES.iter().find(|(c, _)| *c == code).map(|(_, n)| *n)
}

impl Command<'_> {
    /// Un mot de 32 bits des opérandes, à `offset` octets du début de la commande.
    pub fn word(&self, offset: usize) -> Option<u32> {
        let b = self.bytes.get(offset..offset + 4)?;
        Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    /// Où saute la commande, en octets depuis le début du code : `Goto` et `Call` en `+4`, les
    /// comparaisons (`IfEq`… `IfLe`, `AdvScriptCmdCompareJump`) en `+0xC` `[CRA][code lu ;
    /// CONFIRMÉ EXP-071 : 539 373 sauts, tous sur un début de commande]`.
    pub fn jump_target(&self) -> Option<u32> {
        match self.code {
            0x44 | 0x45 => self.word(4),
            0x49..=0x4E => self.word(0xC),
            _ => None,
        }
    }
}

impl Trigger {
    /// Le nom d'un `Label` (`day/day000`, `event/eve_freebattle01`) : le texte des opérandes,
    /// jusqu'au premier zéro. `None` pour les autres déclencheurs.
    pub fn label(&self) -> Option<&str> {
        if self.code != 0 {
            return None;
        }
        let end = self.operands.iter().position(|&b| b == 0)?;
        std::str::from_utf8(&self.operands[..end]).ok()
    }
}

/// Un script lu : la table des déclencheurs et le code.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Script {
    /// Les déclencheurs, dans l'ordre de la table.
    pub triggers: Vec<Trigger>,
    /// Le code, tel quel (de `+0x10` à la fin du fichier).
    pub code: Vec<u8>,
}

impl Script {
    /// Lit un script décompressé. Vérifie la structure entière : l'en-tête, la taille de chaque
    /// déclencheur, et que les commandes, mises bout à bout, finissent pile au bout du fichier.
    pub fn parse(bytes: &[u8]) -> Result<Script, FormatError> {
        let mut cursor = Cursor::new(bytes);
        let header = Header::read(&mut cursor).map_err(|e| match e {
            // Une signature fausse : l'erreur la plus parlante.
            binrw::Error::BadMagic { .. } => FormatError::WrongMagic {
                expected: "NSF0048".to_owned(),
            },
            other => FormatError::Binrw(other),
        })?;
        // Le fichier fait exactement en-tête + table + code.
        let expected = (header.code_at + header.code_len) as usize;
        if bytes.len() != expected {
            return Err(FormatError::WrongSize {
                expected,
                found: bytes.len(),
            });
        }
        // La table suit l'en-tête : le curseur y est déjà. `(0..n).map(…).collect()` transforme
        // la suite de `Result` en un seul `Result<Vec<_>>` : la première erreur arrête tout.
        let triggers = (0..header.triggers)
            .map(|_| Trigger::read(&mut cursor))
            .collect::<Result<Vec<_>, _>>()?;
        let script = Script {
            triggers,
            code: bytes[header.code_at as usize..].to_vec(),
        };
        // Parcourir tout le code une fois : la première commande malformée est rendue en erreur.
        for command in script.commands() {
            command?;
        }
        Ok(script)
    }

    /// Les commandes du code, dans l'ordre. Chacune est un `Result` : une taille nulle, non
    /// multiple de 4, ou qui dépasse la fin, est une erreur (et la dernière rendue).
    pub fn commands(&self) -> impl Iterator<Item = Result<Command<'_>, FormatError>> {
        let mut at = 0usize;
        // `from_fn` : un itérateur écrit comme une fonction qu'on rappelle jusqu'à `None`.
        std::iter::from_fn(move || {
            let rest = self.code.get(at..).filter(|r| !r.is_empty())?;
            let (code, size) = (rest[0], usize::from(*rest.get(1).unwrap_or(&0)));
            if size == 0 || size % 4 != 0 || size > rest.len() {
                at = self.code.len(); // plus rien après une erreur
                return Some(Err(FormatError::UnknownValue {
                    field: "taille d'une commande NSF0",
                    value: size as u32,
                }));
            }
            let command = Command {
                at: at as u32,
                code,
                bytes: &rest[..size],
            };
            at += size;
            Some(Ok(command))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Un script minimal : un déclencheur `TalkTrigger` vers la deuxième commande, puis deux
    /// commandes (`Wait` de 4 octets, `End`).
    fn tiny() -> Vec<u8> {
        let mut b = b"NSF0048\0".to_vec();
        // table à 0x20, 1 déclencheur, code à 0x40, 8 octets de code, 8 octets à zéro
        for v in [0x20u32, 1, 0x40, 8, 0, 0] {
            b.extend(v.to_le_bytes());
        }
        let mut trigger = vec![3, 0x20, 0x14];
        trigger.resize(0x1C, 0);
        trigger.extend(4u32.to_le_bytes());
        b.extend(trigger);
        b.extend([0x2C, 4, 0x10, 0, 0x64, 4, 0, 0]);
        b
    }

    #[test]
    fn reads_the_table_and_walks_the_code() {
        let script = Script::parse(&tiny()).unwrap();
        assert_eq!(script.triggers.len(), 1);
        assert_eq!((script.triggers[0].code, script.triggers[0].target), (3, 4));
        let codes: Vec<_> = script
            .commands()
            .map(|c| c.map(|c| (c.at, c.code)).unwrap())
            .collect();
        assert_eq!(codes, [(0, 0x2C), (4, 0x64)]);
    }

    /// Témoin : une taille de commande qui ne tombe pas juste est refusée.
    #[test]
    fn refuses_a_command_that_overruns() {
        let mut bytes = tiny();
        bytes[0x45] = 8; // `End` annonce 8 octets, il n'en reste que 4
        assert!(matches!(
            Script::parse(&bytes),
            Err(FormatError::UnknownValue { value: 8, .. })
        ));
    }

    /// Témoin : un fichier plus long que ce qu'annonce l'en-tête est refusé.
    #[test]
    fn refuses_a_wrong_length() {
        let mut bytes = tiny();
        bytes.extend([0; 4]);
        assert!(matches!(
            Script::parse(&bytes),
            Err(FormatError::WrongSize { .. })
        ));
    }
}
