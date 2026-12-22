//! Le directeur sur le vrai script de la carte (EXP-071, 12.2 b ; fiche
//! `docs/re/systems/adventure-script.md`) `[CRA][code lu]` : le programme du jour, le passage
//! sur ses déclencheurs (`AdvScriptPollTriggers`) et la traduction d'une commande en [`Op`].
//!
//! Image : le programme est le classeur du jour ouvert sur la carte. Sa première partie, les
//! déclencheurs, est une liste de « si… alors va à la page N » que le directeur relit à chaque
//! tour de promenade ; quand l'un répond, le lecteur part de sa page. Le directeur traduit
//! ensuite chaque note qui agit en geste sur la carte.

use std::collections::HashMap;

use super::scene::{Battle, Op, Toward};
use super::vm::{Vm, World};
use super::{Actor, DEFAULT_SPEAKER, Field, SceneState};
use crate::Rand;

/// La marque des valeurs système posées par `SystemFlagSet` dans [`super::SceneState::system`].
pub const SYSTEM_SET: u16 = 0x8000;

/// La taille d'un déclencheur (`AdvScriptPollTriggers` avance de l'octet 1, toujours 0x20).
pub const TRIGGER: usize = 0x20;
/// Le nombre de variables de partie (`0x020CE40C`, 0x400 octets) et de variables d'origine
/// (`0x020CE80C`).
pub const VARS: usize = 256;

/// La clé des messages communs dans `Program::messages` (`global/global_message`, le fichier
/// `script2/global/global_message/global.mlz`) : les répliques de n° haut nul.
pub const GLOBAL_MESSAGES: &str = "global/global_message";

/// Le script du jour pour la carte, chargé, et ce que le directeur en garde.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Program {
    /// Le lecteur : le code, la commande courante (`D + 8`), la pile, le tirage gardé.
    pub vm: Vm,
    /// Les déclencheurs, bruts ; l'octet 3 d'une `Condition` garde son résultat (1 ou 2), que
    /// le jeu écrit dans le fichier chargé.
    pub triggers: Vec<[u8; TRIGGER]>,
    /// N° de personnage du script → n° du tableau de la carte (`D + 0x1D0`, 0xFF : aucun).
    pub actors: [u8; 256],
    /// Les répliques développées de chaque étiquette (`script2/<étiquette>/<carte>.mlz`).
    pub messages: HashMap<String, Vec<Vec<char>>>,
    /// La plaque du nom de chaque personnage de la carte (`AdvScriptActorTextField(n, 1)` : le
    /// nom de sa fiche `perform/actor`).
    pub plates: HashMap<usize, String>,
    /// Un `JumpOnce` est parti (`D + 0x2ED` du script n° 0) : il ne partira plus.
    pub entered: bool,
    /// Un passage entier des déclencheurs est fait : le drapeau que le jeu pose alors est celui
    /// du script suivant (`D + 0x2EE`), jamais chargé ; rangé avec la partie, sans effet.
    pub polled: bool,
    /// Le dernier déclencheur parti (`D + 4`) : le passage suivant reprend après lui.
    pub cursor: Option<usize>,
    /// Les variables d'origine (`ScriptTempVarGet`).
    pub temps: Vec<i32>,
    /// Les noms des variables 0x36 et 0x37 (`D + 0x1120`, `D + 0x1127`).
    pub names: [Vec<u8>; 2],
    /// La fiche `perform/actor` de chaque nom que le script fait apparaître (EXP-072).
    pub sheets: HashMap<String, ActorSheet>,
    /// Les séquences (`cell.NANR`) de chaque fichier chibi de ces fiches (EXP-072).
    pub tracks: HashMap<String, std::sync::Arc<[super::Track]>>,
    /// Le temps de l'animation de chaque portrait que peuvent demander les orateurs de la carte
    /// (`portrait/<nom>.lz`, par nom).
    pub portraits: HashMap<String, std::sync::Arc<super::PortraitData>>,
}

/// Ce que le chargement lit de la fiche `perform/actor/<NOM>.bin` d'un personnage (`AdvActorSetup`)
/// `[CRA][code lu ; fichiers lus, EXP-072]`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ActorSheet {
    /// Le fichier chibi (`+0`).
    pub chibi: String,
    /// La plaque du nom (`+9`).
    pub plate: String,
    /// La boîte de collision (`+0x4B`).
    pub rect: usize,
    /// Les champs de texte n° 0 à 0x13 (`AdvScriptActorTextField` : 1 la plaque, 2 la base du
    /// portrait, 3 et plus les suffixes des expressions ; 0x12 toujours vide).
    pub texts: Vec<String>,
}

impl ActorSheet {
    /// La clé du portrait pour l'expression `expression` (`None` : 0xF, aucune).
    pub fn portrait_key(&self, expression: i32) -> Option<super::PortraitKey> {
        if expression == 0xF {
            return None;
        }
        let field = |n: i32| {
            usize::try_from(n)
                .ok()
                .and_then(|n| self.texts.get(n))
                .cloned()
                .unwrap_or_default()
        };
        Some(super::PortraitKey {
            base: field(2),
            suffix: field(expression + 3),
            fallback: field(3),
        })
    }
}

impl Program {
    /// Un programme sans personnages traduits ni répliques, son lecteur arrêté.
    pub fn new(code: std::sync::Arc<[u8]>, triggers: Vec<[u8; TRIGGER]>) -> Self {
        let mut vm = Vm::new(code, 0);
        vm.pc = None;
        Self {
            vm,
            triggers,
            actors: [0xFF; 256],
            messages: HashMap::new(),
            plates: HashMap::new(),
            entered: false,
            polled: false,
            cursor: None,
            temps: vec![-1; VARS],
            names: [Vec::new(), Vec::new()],
            sheets: HashMap::new(),
            tracks: HashMap::new(),
            portraits: HashMap::new(),
        }
    }

    /// `AdvScriptActorIndex` : le n° de la carte d'un n° du script (0xFF donne 1).
    pub fn actor(&self, n: i32) -> Option<usize> {
        if n == 0xFF {
            return Some(1);
        }
        let i = *self.actors.get(usize::try_from(n).ok()?)?;
        (i != 0xFF).then_some(usize::from(i))
    }

    /// `AdvScriptFindLabelAt` : la dernière étiquette dont la cible précède `at` (un décalage
    /// dans le code ; −1, aucune origine, donne la dernière de la table).
    pub fn label_at(&self, at: i32) -> &str {
        label_at(&self.triggers, at)
    }

    /// `AdvScriptCmdCondition` : la variable 9 / 100 dans le masque de l'octet 4, et la
    /// variable 6 (le jour) dans les bits des octets 5 et suivants ; le résultat (1 oui, 2 non)
    /// gardé dans l'octet 3.
    pub fn condition(&mut self, i: usize, vars: &[i32]) -> u8 {
        let t = &mut self.triggers[i];
        if t[3] == 0 {
            let get = |n: usize| vars.get(n).copied().unwrap_or(0);
            let chapter = (get(9) / 100) as u32;
            let day = get(6) as u32;
            // Un décalage de 32 et plus donne 0 sur ARM (`lsl` par registre).
            let in_chapter = 1u32
                .checked_shl(chapter & 0xFF)
                .is_some_and(|b| u32::from(t[4]) & b != 0);
            // Le mot à `5 + (jour / 32) × 4` (hors du déclencheur : 0, jamais vu).
            let at = 5 + (day >> 5) as usize * 4;
            let word = t
                .get(at..at + 4)
                .map_or(0, |w| u32::from_le_bytes([w[0], w[1], w[2], w[3]]));
            let in_day = word & (1 << (day & 0x1F)) != 0;
            t[3] = if in_chapter && in_day { 1 } else { 2 };
        }
        t[3]
    }

    /// Le juge statique « tout le script lu » (reste-a-faire.md, point 1) : chaque commande du
    /// code, hors contrôle (joué par le lecteur), traduite hors contexte (variables à 0, aucun
    /// personnage) ; rend la place et la raison de chaque commande que le directeur ne sait pas
    /// encore jouer. Ne dit pas si la traduction est juste, seulement si elle existe.
    pub fn untranslated(&mut self) -> Vec<(u32, String)> {
        let Program {
            vm,
            triggers,
            actors,
            messages,
            plates,
            temps,
            names,
            sheets,
            ..
        } = self;
        let code = vm.code_arc();
        let (mut vars, mut rand, mut money) = (vec![0; VARS], Rand::from_seed(0), 0);
        // Les valeurs système de la partie toutes à 0 : traduites, sans partie à lire.
        let mut system: HashMap<u16, i32> = (0..=0x104).map(|n| (n, 0)).collect();
        let (subjects, part_counts) = (HashMap::new(), HashMap::new());
        let mut c = Ctx {
            vm,
            world: FieldWorld {
                vars: &mut vars,
                temps,
                names,
                table: actors,
                actors: &[],
                player: 0,
                money: &mut money,
                money_set: &mut false,
                gauge: &mut 0,
                gauge_set: &mut false,
                dirt: 0,
                subjects: &subjects,
                part_counts: &part_counts,
                passages: &[],
                rand: &mut rand,
                system: &mut system,
                clean_price: [0; 3],
                class_vars: None,
            },
            program: ProgramView {
                sheets,
                triggers,
                messages,
                plates,
                table: actors,
            },
        };
        let mut missing = Vec::new();
        let mut at = 0usize;
        while at + 1 < code.len() && code[at + 1] != 0 {
            let op = code[at];
            // Le contrôle (`SetVar`, `SetVarYield`, sauts, appels, comparaisons) : le lecteur.
            if !matches!(op, 0x1E | 0x36 | 0x44..=0x4E)
                && let Err(e) = c.decode(at as u32)
            {
                missing.push((at as u32, e));
            }
            at += usize::from(code[at + 1]);
        }
        missing
    }

    /// Les résultats gardés des `Condition` oubliés (le fichier rechargé, `AdvScriptLoadDay`).
    pub fn reload(&mut self) {
        for t in self.triggers.iter_mut().filter(|t| t[0] == 1) {
            t[3] = 0;
        }
    }
}

/// La cible d'un déclencheur (`+0x1C`).
pub fn target(t: &[u8; TRIGGER]) -> u32 {
    u32::from_le_bytes([t[0x1C], t[0x1D], t[0x1E], t[0x1F]])
}

/// Ce que le lecteur voit du jeu pendant un tour : les variables de partie, les personnages.
pub struct FieldWorld<'a> {
    vars: &'a mut Vec<i32>,
    temps: &'a mut Vec<i32>,
    names: &'a mut [Vec<u8>; 2],
    table: &'a [u8; 256],
    actors: &'a [Actor],
    player: usize,
    money: &'a mut i32,
    money_set: &'a mut bool,
    gauge: &'a mut i32,
    gauge_set: &'a mut bool,
    dirt: i32,
    subjects: &'a HashMap<(i32, i32), i32>,
    part_counts: &'a HashMap<(u32, String), i32>,
    passages: &'a [Option<(i32, i32)>],
    rand: &'a mut Rand,
    system: &'a mut HashMap<u16, i32>,
    clean_price: [i32; 3],
    class_vars: Option<[i32; 3]>,
}

impl FieldWorld<'_> {
    fn slot(vars: &mut [i32], n: i32) -> Option<&mut i32> {
        vars.get_mut(usize::try_from(n).ok()?)
    }
}

impl World for FieldWorld<'_> {
    fn var(&mut self, n: i32) -> i32 {
        // Les variables calculées (`AdvScriptResolveOperand`) : 5 l'orientation du joueur, 0xE
        // le nombre de membres du groupe du joueur (`AdvPartyCount`), 0xF à 0x13 leurs n° de
        // script (`AdvPartyScriptIdAt`, 0xFF au-delà).
        // 0x17 à 0x19 : l'expérience, le niveau et la classe (`ExpToClassLevel`), pris dans la
        // partie à l'entrée de la carte.
        // 0x1C : la jauge de Fusion pure gardée (`ModeRatingGet`).
        // (0x15 et 0x16, le nombre de combats et de victoires : aucun script ne les lit.)
        let computed = match n {
            0x1C => Some(*self.gauge),
            5 => Some(self.actors.get(self.player).map_or(0, |a| a.facing)),
            0xE..=0x13 => {
                let order = party_scripts(self.actors, self.player, self.table);
                Some(if n == 0xE {
                    order.len() as i32
                } else {
                    order
                        .get((n - 0xF) as usize)
                        .map_or(0xFF, |&s| i32::from(s))
                })
            }
            0x17..=0x19 => self.class_vars.map(|c| c[(n - 0x17) as usize]),
            _ => None,
        };
        if let (Some(v), Some(slot)) = (computed, Self::slot(self.vars, n)) {
            *slot = v;
        }
        Self::slot(self.vars, n).map_or(0, |v| *v)
    }
    fn set_var(&mut self, n: i32, value: i32) {
        if n == 0x1C {
            // `AdvScriptApplyVarOp` : `ModeRatingSet`, de 0 à 256 (les repas, les bonus).
            *self.gauge = value.clamp(0, 256);
            *self.gauge_set = true;
        }
        if let Some(slot) = Self::slot(self.vars, n) {
            *slot = value;
        }
    }
    fn draw(&mut self, below: i32) -> i32 {
        i32::from(self.rand.draw(below as u32))
    }
    fn actor_cell(&mut self, actor: i32) -> Option<(i32, i32)> {
        let i = if actor == 0xFF {
            1
        } else {
            usize::from(*self.table.get(usize::try_from(actor).ok()?)?)
        };
        let a = self.actors.get(i)?;
        Some((a.x >> 15, a.y >> 15))
    }
    fn money(&mut self) -> i32 {
        *self.money
    }
    fn set_money(&mut self, value: i32) {
        *self.money = value;
        *self.money_set = true;
    }
    fn temp(&mut self, n: i32) -> i32 {
        Self::slot(self.temps, n).map_or(-1, |v| *v)
    }
    fn set_temp(&mut self, n: i32, value: i32) {
        if let Some(slot) = Self::slot(self.temps, n) {
            *slot = value;
        }
    }
    fn set_name(&mut self, slot: usize, text: &[u8]) {
        self.names[slot] = text.to_vec();
    }
    fn passage_cell(&mut self, k: i32) -> Option<(i32, i32)> {
        usize::try_from(k)
            .ok()
            .and_then(|k| self.passages.get(k).copied().flatten())
    }
}

/// Le lecteur et le monde d'un tour, empruntés ensemble au [`Field`].
pub struct Ctx<'a> {
    pub vm: &'a mut Vm,
    pub world: FieldWorld<'a>,
    program: ProgramView<'a>,
}

/// Ce que la traduction lit du programme.
struct ProgramView<'a> {
    triggers: &'a [[u8; TRIGGER]],
    messages: &'a HashMap<String, Vec<Vec<char>>>,
    plates: &'a HashMap<usize, String>,
    table: &'a [u8; 256],
    sheets: &'a HashMap<String, ActorSheet>,
}

impl Field {
    /// Le lecteur et le monde, si la carte a un programme.
    pub fn ctx(&mut self) -> Option<Ctx<'_>> {
        let Field {
            scene,
            actors,
            player,
            rand,
            ..
        } = self;
        let SceneState {
            program,
            vars,
            money,
            dirt,
            subjects,
            part_counts,
            passages,
            system,
            clean_price,
            class_vars,
            money_set,
            gauge,
            gauge_set,
            ..
        } = scene;
        let Program {
            vm,
            triggers,
            actors: table,
            messages,
            plates,
            temps,
            names,
            sheets,
            ..
        } = program.as_mut()?;
        Some(Ctx {
            vm,
            world: FieldWorld {
                vars,
                temps,
                names,
                table,
                actors,
                player: *player,
                money,
                money_set,
                gauge,
                gauge_set,
                dirt: *dirt,
                subjects,
                part_counts,
                passages,
                rand,
                system,
                clean_price: *clean_price,
                class_vars: *class_vars,
            },
            program: ProgramView {
                sheets,
                triggers,
                messages,
                plates,
                table,
            },
        })
    }

    /// Le numéro de la commande qui suivra la courante.
    pub(super) fn peek_code(&mut self) -> Option<u8> {
        let mut c = self.ctx()?;
        let at = c.peek()?;
        Some(c.vm.code_at(at))
    }

    /// La commande suivante (`AdvScriptPeekNextCmd`) : ses octets.
    pub(super) fn peek_command(&mut self) -> Option<Vec<u8>> {
        let mut c = self.ctx()?;
        let at = c.peek()?;
        Some(c.vm.command(at).to_vec())
    }

    /// La commande suivante (`AdvScriptPeekNextCmd`) si c'est une réplique : son orateur et la
    /// clé de son portrait.
    pub(super) fn peek_talk(&mut self) -> Option<(usize, Option<super::PortraitKey>)> {
        let mut c = self.ctx()?;
        let at = c.peek()?;
        c.talk_at(at)
    }

    /// La commande suivante si c'est un `PartGive` de mode 0 : le genre et le nom de la pièce.
    pub(super) fn peek_part_give(&mut self) -> Option<(u32, String)> {
        let mut c = self.ctx()?;
        let at = c.peek()?;
        let cmd = c.vm.command(at).to_vec();
        (cmd[0] == 0x31 && cmd[2] == 0 && cmd[3] < 8).then(|| {
            (
                [5, 8, 9, 10, 11, 12, 13, 14][usize::from(cmd[3])],
                c.battle_name(&cmd, 0x10, 4),
            )
        })
    }

    /// La réplique en cours (la commande courante) : son orateur et la clé de son portrait.
    pub(super) fn current_talk(&mut self) -> Option<(usize, Option<super::PortraitKey>)> {
        let mut c = self.ctx()?;
        let at = c.vm.pc?;
        c.talk_at(at)
    }

    /// Le numéro de la dernière commande passée hors contrôle (`D + 0x30`).
    pub(super) fn last_code(&mut self) -> Option<u8> {
        let vm = &self.scene.program.as_ref()?.vm;
        vm.last.map(|at| vm.code_at(at))
    }

    /// `AdvScriptAdvance`.
    pub(super) fn advance_vm(&mut self) {
        if let Some(p) = self.scene.program.as_mut() {
            p.vm.advance();
        }
    }

    /// La commande à la place `at`, traduite pour le directeur ; `Err` : ce que le directeur ne
    /// sait pas encore jouer (la commande, en clair).
    pub(super) fn decode(&mut self, at: u32) -> Result<Op, String> {
        let mut c = self.ctx().ok_or("aucun programme")?;
        c.decode(at)
    }
}

impl Ctx<'_> {
    /// `AdvScriptPeekNextCmd` : la place de la commande qui suivra la courante ; les deux
    /// tableaux de variables, l'argent et la jauge remis comme avant le coup d'œil.
    fn peek(&mut self) -> Option<u32> {
        let w = &self.world;
        let saved = (
            w.vars.clone(),
            w.temps.clone(),
            (*w.money, *w.money_set),
            (*w.gauge, *w.gauge_set),
        );
        let at = self.vm.peek(&mut self.world);
        let w = &mut self.world;
        (*w.vars, *w.temps) = (saved.0, saved.1);
        (*w.money, *w.money_set) = saved.2;
        (*w.gauge, *w.gauge_set) = saved.3;
        at
    }

    /// Le texte n° `id` du fichier `file` (`MsgGetText`) : celui chargé, commun (n° haut nul) ou
    /// de l'étiquette ; un n° de l'autre sorte rend [`super::scene::NO_TEXT`].
    fn message(&self, file: &str, id: i32) -> Option<&Vec<char>> {
        if (id >> 16 == 0) != (file == GLOBAL_MESSAGES) {
            return None;
        }
        self.program.messages.get(file)?.get((id & 0xFFFF) as usize)
    }

    /// `text` avec ses arguments (`TextSetNumberArg`, `TextSetStringArg`) : les nombres sont les
    /// variables 0x2A à 0x2D, les sous-messages les n° des variables 0x2E à 0x31, pris dans le
    /// fichier `file` `[CRA][code lu ; CONFIRMÉ EXP-073 : le prix d'ANDRO]`.
    fn expand(&mut self, text: &[char], file: &str) -> Vec<char> {
        use super::scene::{MONEY_ARG, NO_TEXT, NUMBER_ARG, STRING_ARG, with_args};
        if !text
            .iter()
            .any(|c| [NUMBER_ARG, MONEY_ARG, STRING_ARG].contains(c))
        {
            return text.to_vec();
        }
        let numbers = [0x2A, 0x2B, 0x2C, 0x2D].map(|n| self.world.var(n));
        let strings = [0x2E, 0x2F, 0x30, 0x31].map(|n| {
            let id = self.world.var(n);
            self.message(file, id).cloned().unwrap_or(NO_TEXT.to_vec())
        });
        with_args(text, numbers, &strings)
    }

    /// Un opérande résolu (`AdvScriptResolveOperand`).
    fn operand(&mut self, kind: u8, value: i32) -> Result<i32, String> {
        self.vm
            .operand(&mut self.world, kind, value)
            .ok_or_else(|| format!("genre d'opérande {kind}"))
    }

    /// `AdvScriptSystemValue` (`0x0213D6BC`) : la valeur système n° `n` `[CRA][code lu]`.
    /// Celles qui viennent des variables et du tirage sont calculées ici ; celles qui viennent de
    /// la partie sont lues dans [`super::SceneState::system`] ; les n° sans rôle rendent 0.
    // Le n° 0x14 (trois corps nommés dans ov003) et 0x33 (libérer les personnages) ne sont pas
    // écrits : aucun script ne les lit, test `content::every_script_command_form_is_one_we_play`.
    fn system_value(&mut self, n: u16) -> Result<i32, String> {
        let bit = |v: i32, k: u16| i32::from(v & (1 << (k & 0x1F)) != 0);
        Ok(match n {
            1 => i32::from(self.world.var(0x38) != 0),
            9 => i32::from(self.world.var(0x39) != 0),
            0x11 => i32::from(*self.world.money > 49_999),
            // Les drapeaux de 0x3A (posés par `SystemFlagSet` 1 à 0x20).
            0x1B => i32::from((self.world.var(0x3A) as u32).count_ones() > 11),
            0x1C => i32::from(self.world.var(0x3A) as u32 & 0x3C0_0000 == 0x3C0_0000),
            0x1D => bit(self.world.var(0x3A), 27),
            0x1E | 0x1F => {
                let v = self.world.var(0x3A) as u32;
                let all = (0..=0x1C).filter(|&k| k != 0x13).all(|k| v & (1 << k) != 0);
                i32::from(all && v & 0x8000_0000 != 0)
            }
            0x20 => {
                let mut on = 0;
                for k in (100..0x6C).chain(0x96..0xAC) {
                    on += self.system_value(k)?;
                }
                i32::from(on > 0xE)
            }
            // Les noms des variables 0x36 et 0x37 posés et égaux (le même adversaire que la
            // dernière fois).
            0x32 => {
                let [a, b] = &self.world.names;
                i32::from(!a.is_empty() && !b.is_empty() && a == b)
            }
            100..=0x6B => bit(self.world.var(0x3B), n - 100),
            0x96..=0xAB => bit(self.world.var(0x3C), n - 0x96),
            // Un tirage parmi les `n − 200` variables qui suivent 0x3D : `RandNext(0xFFFF)`, le
            // reste de la division (`Div32Signed`).
            0xCA..=0xDC => {
                let r = self.world.draw(0xFFFF);
                self.world.var(0x3D + r % (i32::from(n) - 200))
            }
            2..=8
            | 0xA
            | 0xB..=0xF
            | 0x10
            | 0x12
            | 0x13
            | 0x15..=0x1A
            | 0x3C..=0x3E
            | 0xFB..=0x104 => *self
                .world
                .system
                .get(&n)
                .ok_or_else(|| format!("valeur système 0x{n:X} non calculée"))?,
            0x14 | 0x33 => return Err(format!("valeur système 0x{n:X}")),
            _ => 0,
        })
    }

    /// `AdvScriptCmdSystemFlagSet` (`0x0213D1D0`) : la valeur système n° `n` posée
    /// `[CRA][code lu]` : 1 à 0x20 le bit n − 1 de la variable 0x3A (toujours à 1) ; 0x64 à
    /// 0x6B et 0x96 à 0xAB le bit de 0x3B ou 0x3C mis au bit 0 de `value` ; 0x3E le compteur
    /// `+0xB24`, borné à 0..1 000 ; 0xFB à 0x104 un drapeau de l'arcade ; les autres, rien.
    fn system_flag_set(&mut self, n: u16, value: i32) -> Result<(), String> {
        let mut put = |var: i32, k: u16, on: bool| {
            let v = self.world.var(var);
            let b = 1 << (k & 0x1F);
            self.world.set_var(var, if on { v | b } else { v & !b });
        };
        match n {
            1..=0x20 => put(0x3A, n - 1, true),
            100..=0x6B => put(0x3B, n - 100, value & 1 != 0),
            0x96..=0xAB => put(0x3C, n - 0x96, value & 1 != 0),
            // Rangées aussi sous `n | SYSTEM_SET` : ce que le script a posé, gardé d'une carte à
            // l'autre et rendu au bloc de partie quand la carte est rangée.
            0x3E | 0xFB..=0x104 => {
                let v = if n == 0x3E { value.clamp(0, 1000) } else { 1 };
                self.world.system.insert(n, v);
                self.world.system.insert(n | SYSTEM_SET, v);
            }
            0x33 => return Err("valeur système 0x33 (libérer les personnages)".into()),
            _ => {}
        }
        Ok(())
    }

    /// Un personnage de la carte désigné par un opérande (`None` : 0xFF, ou hors du tableau :
    /// le jeu passe la commande).
    fn actor(&mut self, kind: u8, value: i32) -> Result<Option<usize>, String> {
        let n = self.operand(kind, value)?;
        if n == 0xFF {
            return Ok(None);
        }
        Ok(usize::try_from(n)
            .ok()
            .and_then(|n| self.program.table.get(n))
            .filter(|&&i| i != 0xFF)
            .map(|&i| usize::from(i)))
    }

    /// La clé du portrait du personnage `actor` (n° du tableau de la carte) pour une
    /// expression (`AdvScriptActorTextField` sur sa fiche).
    fn portrait_key(&self, actor: usize, expression: i32) -> Option<super::PortraitKey> {
        let name = &self.world.actors.get(actor)?.name;
        self.program.sheets.get(name)?.portrait_key(expression)
    }

    /// La réplique (`Talk` 0x1A) en `at` : son orateur et la clé de son portrait.
    pub(super) fn talk_at(&mut self, at: u32) -> Option<(usize, Option<super::PortraitKey>)> {
        let cmd = self.vm.command(at).to_vec();
        if cmd[0] != 0x1A {
            return None;
        }
        let speaker = self
            .actor(cmd[2], i32::from(u16::from_le_bytes([cmd[4], cmd[5]])))
            .ok()??;
        Some((speaker, self.portrait_key(speaker, i32::from(cmd[6] as i8))))
    }

    /// Un texte rangé dans la commande à partir de l'octet `from`.
    fn text(cmd: &[u8], from: usize) -> String {
        let rest = cmd.get(from..).unwrap_or(&[]);
        let end = rest.iter().position(|&b| b == 0).unwrap_or(rest.len());
        String::from_utf8_lossy(&rest[..end]).into_owned()
    }

    /// Un nom de `BattleStart` : la variable de `+word` (un texte du code), ou −1 : le texte de
    /// la commande en `+inline`.
    fn battle_name(&mut self, cmd: &[u8], word: usize, inline: usize) -> String {
        let n = i32::from_le_bytes([cmd[word], cmd[word + 1], cmd[word + 2], cmd[word + 3]]);
        if n == -1 {
            return Self::text(cmd, inline);
        }
        let at = self.world.var(n);
        String::from_utf8_lossy(self.vm.text_at(at)).into_owned()
    }

    fn decode(&mut self, at: u32) -> Result<Op, String> {
        let cmd = self.vm.command(at).to_vec();
        let i8_at = |k: usize| i32::from(cmd[k] as i8);
        let word = |k: usize| i32::from_le_bytes([cmd[k], cmd[k + 1], cmd[k + 2], cmd[k + 3]]);
        let half = |k: usize| i32::from(i16::from_le_bytes([cmd[k], cmd[k + 1]]));
        let (b2, b3) = (cmd[2], cmd[3]);
        // L'orientation des 4 bits hauts (4 : gardée, −1).
        let facing = |b: u8| if b >> 4 == 4 { -1 } else { i32::from(b >> 4) };
        let unknown = || format!("commande 0x{:02X} {:02X?}", cmd[0], cmd);
        Ok(match cmd[0] {
            // `CameraFocus` : −2 plus personne, −1 la case de deux variables (pas écrit),
            // sinon le personnage n° +2.
            0x0B => match b2 as i8 {
                -2 => Op::CameraFocus {
                    actor: None,
                    cell: None,
                },
                // La case des variables `+4` et `+8` : le centre (x × 8 px, (y − 2) × 8 px).
                -1 => Op::CameraFocus {
                    actor: None,
                    cell: Some((
                        self.world.var(word(4)) << 15,
                        (self.world.var(word(8)) - 2) * 0x8000,
                    )),
                },
                _ => Op::CameraFocus {
                    actor: self.actor(0, i32::from(b2))?,
                    cell: None,
                },
            },
            0x0C => {
                let (actor, cell, last) = match b2 as i8 {
                    -2 => (None, None, true),
                    -1 => (
                        None,
                        Some((
                            self.world.var(word(8)) << 15,
                            (self.world.var(word(0xC)) - 2) * 0x8000,
                        )),
                        false,
                    ),
                    _ => (self.actor(0, i32::from(b2))?, None, false),
                };
                Op::PanPoint {
                    actor,
                    cell,
                    last,
                    speed: word(4) << 5,
                }
            }
            0x0D => Op::PanPause {
                pause: i32::from(u16::from_le_bytes([b2, b3])),
            },
            0x0E => Op::PanRun { wait: b2 != 0 },
            0x10 => Op::Spawn {
                n: b2,
                name: Self::text(&cmd, 3),
                mask: word(0xC) as u32,
            },
            0x13 => match self.actor(b3, i32::from(b2))? {
                Some(actor) => Op::SetPlayer { actor },
                None => Op::Skip,
            },
            0x14 if b2 >> 4 != 0 => match self.actor(b3 & 0xF, i8_at(4))? {
                Some(actor) => Op::WarpArrival { actor },
                None => Op::Skip,
            },
            0x15 => Op::DoorForce {
                door: usize::try_from(self.operand(b3, word(4))?).unwrap_or(usize::MAX),
                mode: b2,
            },
            0x1F => Op::CellObjSet {
                cell: usize::try_from(self.operand(cmd[5], word(8))?).unwrap_or(usize::MAX),
                kind: b2,
                page: self.operand(cmd[6], word(0xC))?,
                target: self.operand(cmd[7], word(0x10))?,
            },
            0x21 => match self.actor(cmd[4], i32::from(b2))? {
                Some(actor) => Op::TalkTurn { actor, mode: b3 },
                None => Op::Skip,
            },
            0x09 => Op::Fade {
                kind: b2,
                length: b3,
            },
            0x0A if b2 <= 1 => Op::Bars { on: b2 == 1 },
            0x12 => match self.actor(cmd[4], i32::from(b2))? {
                Some(actor) => Op::Show {
                    actor,
                    present: b3 != 0,
                },
                None => Op::Skip,
            },
            0x14 if b2 >> 4 == 0 => {
                let Some(actor) = self.actor(b3 & 0xF, i8_at(4))? else {
                    return Ok(Op::Skip);
                };
                Op::Warp {
                    actor,
                    x: self.operand(cmd[5] >> 4, i8_at(6))?,
                    y: self.operand(cmd[5] & 0xF, i8_at(7))?,
                    facing: facing(b3),
                }
            }
            0x1A => {
                let Some(speaker) =
                    self.actor(b2, i32::from(u16::from_le_bytes([cmd[4], cmd[5]])))?
                else {
                    return Ok(Op::Skip);
                };
                let id = self.operand(b3, word(8))?;
                // L'étiquette : celle de la réplique, ou de l'endroit où la variable du message
                // a été posée.
                let origin = if b3 == 1 {
                    self.world.temp(word(8))
                } else {
                    at as i32
                };
                let label = label_at(self.program.triggers, origin);
                // `AdvMsgEnsureFileForId` : un n° haut nul est un message commun.
                let file = if id >> 16 == 0 {
                    GLOBAL_MESSAGES
                } else {
                    label
                };
                let text = self
                    .message(file, id)
                    .ok_or_else(|| format!("réplique 0x{id:X} de « {label} » introuvable"))?
                    .clone();
                let text = self.expand(&text, file);
                let plate = self
                    .program
                    .plates
                    .get(&speaker)
                    .map_or(DEFAULT_SPEAKER, String::as_str)
                    .to_owned();
                let portrait = self.portrait_key(speaker, i32::from(cmd[6] as i8));
                Op::Talk {
                    speaker,
                    text,
                    plate,
                    portrait,
                }
            }
            // `Choice` : deux ou trois réponses (−3 *Yes*, −2 *No*, sinon une réplique de
            // l'étiquette de la commande, ou commune pour un n° haut nul) ; une troisième (`+0x10`
            // ≠ −1) : la liste de trois lignes (`AdvMsgMenuLoad(menu, 1)`) `[CRA][code lu ;
            // EXP-073]`. La grande liste dès qu'une réponse dépasse 6 lettres.
            0x1D => {
                let label = label_at(self.program.triggers, at as i32);
                // Le texte d'une réponse écrite (ses arguments posés, sans ses codes) ; `None` :
                // *Yes* ou *No*.
                let mut text = |id: i32| {
                    if (-3..=-1).contains(&id) {
                        return None;
                    }
                    let file = if id >> 16 == 0 {
                        GLOBAL_MESSAGES
                    } else {
                        label
                    };
                    let t = self.message(file, id)?.clone();
                    let t = self.expand(&t, file);
                    Some(t.iter().filter(|c| !c.is_control()).collect::<String>())
                };
                let answers = [text(word(8)), text(word(0xC)), text(word(0x10))];
                Op::Choice {
                    var: word(4),
                    // (*Yes* et *No* n'ont pas 7 lettres.)
                    big: answers.iter().flatten().any(|t| t.chars().count() > 6),
                    answers,
                    three: word(0x10) != -1,
                }
            }
            0x20 => match self.actor(cmd[5], i32::from(b2))? {
                Some(actor) => Op::Anim {
                    actor,
                    sequence: i32::from(b3),
                    mode: cmd[4],
                    delay: half(6),
                },
                None => Op::Skip,
            },
            0x23 => {
                let Some(actor) = self.actor(b2, i8_at(4))? else {
                    return Ok(Op::Skip);
                };
                let value = self.operand(b3, i8_at(5))?;
                let toward = if b3 == 7 || b3 == 1 {
                    match self.actor(0, value)? {
                        Some(t) => Toward::Actor(t),
                        None => return Ok(Op::Skip),
                    }
                } else {
                    Toward::Facing(value)
                };
                Op::Face { actor, toward }
            }
            0x26 => {
                let Some(actor) = self.actor(b3 & 0xF, i8_at(4))? else {
                    return Ok(Op::Skip);
                };
                Op::Place {
                    actor,
                    kind: b2 & 0xF,
                    relative: b2 >> 4 != 0,
                    x: self.operand(cmd[5] >> 4, i8_at(6))?,
                    y: self.operand(cmd[5] & 0xF, i8_at(7))?,
                    facing: facing(b3),
                }
            }
            // `ActorMove` vers un passage d'arrivée (genres 2 et 3).
            0x27 if matches!(b2 >> 4, 2 | 3) => {
                let Some(actor) = self.actor(b3 & 0xF, i8_at(4))? else {
                    return Ok(Op::Skip);
                };
                let f = facing(b3);
                Op::MoveMarker {
                    actor,
                    x: self.operand(cmd[5] >> 4, i8_at(6))?,
                    y: self.operand(cmd[5] & 0xF, i8_at(7))?,
                    facing: if f == -1 { 5 } else { f },
                    speed: half(8) << 5,
                    walk: b2 >> 4 == 3,
                }
            }
            // `ActorMove` vers une case absolue (genre 0) ou relative (genre 1).
            0x27 if b2 >> 4 <= 1 => {
                let Some(actor) = self.actor(b3 & 0xF, i8_at(4))? else {
                    return Ok(Op::Skip);
                };
                // `AdvActorRouteAddMove` : −1 → 5 (aucune orientation imposée) ; vitesse =
                // durée × 32.
                let f = facing(b3);
                Op::Move {
                    actor,
                    x: self.operand(cmd[5] >> 4, i8_at(6))?,
                    y: self.operand(cmd[5] & 0xF, i8_at(7))?,
                    facing: if f == -1 { 5 } else { f },
                    speed: half(8) << 5,
                    relative: b2 >> 4 == 1,
                }
            }
            // `ActorRouteTurn` : le personnage (genre `+2`, n° `+4`), l'orientation (genre `+3`,
            // `+5` ; genre 7 : un personnage à regarder), la durée `+6`.
            0x28 => match self.actor(b2, i8_at(4))? {
                Some(actor) => {
                    let value = self.operand(b3, i8_at(5))?;
                    let toward = if b3 == 7 { self.actor(0, value)? } else { None };
                    Op::RouteTurn {
                        actor,
                        facing: value,
                        duration: half(6),
                        toward,
                    }
                }
                None => Op::Skip,
            },
            0x29 => match self.actor(b2 & 0xF, i8_at(3))? {
                Some(actor) => Op::Behavior {
                    actor,
                    mode: b2 >> 4,
                },
                None => Op::Skip,
            },
            // `ActorWaitIdle` (le genre 10 laisse aussi passer un personnage sorti de l'écran).
            0x2A => match self.actor(b2 & 0xF, i8_at(3))? {
                Some(actor) => Op::WaitIdle {
                    actor,
                    off_screen: b2 >> 4 == 10,
                },
                None => Op::Skip,
            },
            // `PartyFollow` : le personnage (genre `+3`, n° `+5`) ; son meneur (genre `+4`,
            // n° `+6`) pour les modes 0 et 2 ; un meneur absent (0xFF) : rien.
            0x25 if b2 <= 2 => match self.actor(b3, i8_at(5))? {
                Some(actor) => {
                    let leader = if b2 == 1 {
                        None
                    } else {
                        match self.actor(cmd[4], i8_at(6))? {
                            Some(l) => Some(l),
                            None => return Ok(Op::Skip),
                        }
                    };
                    Op::PartyFollow {
                        actor,
                        leader,
                        mode: b2,
                    }
                }
                None => Op::Skip,
            },
            // `PartyFormation` : la formation (genre `+2`, `+5`), traduite en code de rangement
            // (`AdvScriptCmdPartyFormation`), la case (genres `+3` et `+4`, `+6` et `+7`) ; une
            // formation hors table : rien.
            0x41 => {
                const CODES: [i32; 20] = [
                    1, 6, 0xB, 0x10, 2, 3, 4, 5, 7, 8, 9, 10, 0xC, 0xD, 0xE, 0xF, 0x11, 0x12, 0x13,
                    0x14,
                ];
                let n = self.operand(b2, i8_at(5))?;
                let x = self.operand(b3, i8_at(6))?;
                let y = self.operand(cmd[4], i8_at(7))?;
                match usize::try_from(n).ok().and_then(|n| CODES.get(n)) {
                    Some(&code) => Op::PartyFormation { code, x, y },
                    None => Op::Skip,
                }
            }
            // `Nop` : avance, rend 1.
            0x18 => Op::Skip,
            0x07 => Op::SetDay { day: half(2) },
            0x08 => Op::ChangeMap {
                name: Self::text(&cmd, 2),
            },
            0x3D => Op::WindowRect {
                vars: [half(4), half(6), half(8), half(0xA)],
                cells: b2 & 0xF == 0,
                tours: i32::from(b3 >> 1),
                wait: b2 >> 4 != 0,
            },
            0x2B if u16::from_le_bytes([b2, b3]) < 8 => Op::PlayMovie { n: b2 },
            0x32 => Op::ShopOpen {
                genre: b2,
                name: Self::text(&cmd, 4),
            },
            // `AdvScriptCmdBrushBattle` : l'octet `+2` n'est pas lu (1 partout).
            0x3A => Op::BrushBattle(super::BrushRequest {
                list: Self::text(&cmd, 0xC),
                rank_var: word(4),
                gain_var: word(8),
            }),
            0x35 => Op::ArcadeRun { var: word(4) },
            // `StartRequest11` : ni argument ni résultat.
            0x42 => Op::KioskBattle,
            // `AdvScriptCmdSurvivalBattle` : trois numéros de variable de 16 bits (`+2` le
            // résultat, `+4` les victoires, `+6` la récompense).
            0x43 => {
                let half = |k: usize| i32::from(i16::from_le_bytes([cmd[k], cmd[k + 1]]));
                Op::SurvivalBattle(super::SurviveRequest {
                    result_var: half(2),
                    wins_var: half(4),
                    money_var: half(6),
                })
            }
            0x2C => Op::Wait(u32::from(u16::from_le_bytes([b2, b3]))),
            0x2D => Op::Battle(Battle {
                commander: self.battle_name(&cmd, 8, 0x10),
                rules: self.battle_name(&cmd, 0xC, 0x20),
                result_var: word(4),
                mission: None,
            }),
            // `Bgm` : « STOP » (−1, la musique arrêtée), « CURRENT » (la musique de la carte,
            // `None`), sinon un nom (`ScriptBgmNameToSeq`, −1 si inconnu).
            0x33 => Op::Bgm {
                mode: b2,
                seq: match Self::text(&cmd, 8).as_str() {
                    "STOP" => Some(-1),
                    "CURRENT" => None,
                    name => Some(bgm_seq(name)),
                },
            },
            0x34 if b2 == 0 => Op::Sound {
                name: Self::text(&cmd, 8),
                fade: self.operand(cmd[3], word(4))?,
            },
            // `SystemValueGet` : la valeur système n° `+2` (`AdvScriptSystemValue`) rangée dans la
            // variable `+4`, tout de suite (EXP-073).
            0x37 => {
                let v = self.system_value(u16::from_le_bytes([b2, b3]))?;
                self.world.set_var(word(4), v);
                Op::Skip
            }
            // `SystemFlagSet` : la valeur système n° `+2` posée, d'après l'opérande (genre `+7`,
            // valeur `+8`), tout de suite (EXP-073).
            0x38 => {
                let value = self.operand(cmd[7], word(8))?;
                self.system_flag_set(u16::from_le_bytes([b2, b3]), value)?;
                Op::Skip
            }
            // `SubjectBattle` : le sujet (groupe `+3` ou la variable `+8`, rang `+4` ou la
            // variable `+0xC`, compté depuis 1). Mode 1 : son état dans la variable `+0x10` ; un
            // sujet introuvable ne range rien (EXP-072). Mode 0 : sa mission (la carte sort avec
            // le code 0x15, le résultat ira dans la variable `+0x10`) ; un sujet introuvable
            // range 0 et le script continue (EXP-073, missions.md).
            0x2E => {
                let group = if word(8) == -1 {
                    i32::from(b3)
                } else {
                    self.world.var(word(8))
                };
                let rank = if word(0xC) == -1 {
                    i32::from(cmd[4])
                } else {
                    self.world.var(word(0xC))
                };
                let state = self.world.subjects.get(&(group, rank - 1)).copied();
                match (b2, state) {
                    (0, Some(_)) => Op::Battle(Battle {
                        commander: String::new(),
                        rules: String::new(),
                        result_var: word(0x10),
                        mission: Some((group, rank - 1)),
                    }),
                    (0, None) => {
                        self.world.set_var(word(0x10), 0);
                        Op::Skip
                    }
                    (_, state) => {
                        if let Some(state) = state {
                            self.world.set_var(word(0x10), state);
                        }
                        Op::Skip
                    }
                }
            }
            // `PartDirt` mode 0 : 1 dans la variable `+0x10` (brute, sans résolution) si les
            // pièces possédées sont sales, 0 sinon ; aucune annonce. Genre `+3` hors de 0 à 4
            // (ici 0xD) : les cinq familles ; nom « ALL » : tout le catalogue. Les scripts
            // n'emploient que ce genre et ce nom (comptage d'EXP-071).
            0x39 if b2 == 0 && b3 > 4 && Self::text(&cmd, 4) == "ALL" => {
                self.world
                    .set_var(word(0x10), i32::from(self.world.dirt != 0));
                Op::Skip
            }
            // `PartDirt` mode 3 : le prix du nettoyage dans la variable `+0x10` (brute) :
            // `PartDirtPrice`, le score de saleté des cinq familles × `cmn001 + 0x6F4`, borné
            // par `+0x6F8` et `+0x6FC` `[CRA][code lu]` (EXP-073).
            0x39 if b2 == 3 && b3 > 4 && Self::text(&cmd, 4) == "ALL" => {
                let [factor, low, high] = self.world.clean_price;
                let price = (self.world.dirt * factor).max(low).min(high);
                self.world.set_var(word(0x10), price);
                Op::Skip
            }
            // `PartDirt` mode 1 : toutes les pièces au niveau de l'opérande (genre `+0xF`, valeur
            // `+0x10`) ; la pièce équipée est touchée (« ALL »), d'où l'annonce (état 0x24)
            // `[CRA][code lu]` (EXP-073).
            // Seulement « ALL » et les niveaux 0 et 1 (propres) : les seuls des 73 emplois, test
            // `content::every_script_command_form_is_one_we_play` ; un niveau plus haut demanderait le
            // compte des pièces possédées.
            0x39 if b2 == 1 && b3 > 4 && Self::text(&cmd, 4) == "ALL" => {
                let level = self.operand(cmd[0xF], word(0x10))?;
                if level > 1 {
                    return Err(format!("PartDirt mode 1, niveau {level}"));
                }
                Op::DirtSet { level }
            }
            // `PartGive` mode 0 : le genre `+3` (0 à 7 → 5, 8 à 14), le nom en clair (`+4`) ou
            // dans la variable `+0x10`, le nombre (genre `+0xD`, valeur `+0x14`).
            // `PartGive` mode 2 : le compteur de la pièce (`PartInfoGetByName`) écrit tel quel
            // dans la variable `+0x14`, puis la suite ; une pièce absente du catalogue : la
            // suite seule `[CRA][code lu ; CONFIRMÉ EXP-072]`. (Le nom « ALL », le compte d'un
            // groupe : aucun script ne l'emploie.)
            0x31 if b2 == 2 && b3 < 8 && Self::text(&cmd, 4) != "ALL" => {
                let genre = [5, 8, 9, 10, 11, 12, 13, 14][usize::from(b3)];
                let name = self.battle_name(&cmd, 0x10, 4);
                if let Some(&count) = self.world.part_counts.get(&(genre, name)) {
                    self.world.set_var(word(0x14), count);
                }
                Op::Skip
            }
            // `PortraitShow` (forme 0x17) : l'orateur (genre `+4`, valeur `+2`) et son expression
            // (`+3`) ; 0xFF : la suite `[CRA][code lu ; EXP-073]`.
            0x17 => match self.actor(cmd[4], i32::from(b2))? {
                Some(actor) => Op::PortraitShow {
                    actor,
                    portrait: self.portrait_key(actor, i32::from(b3 as i8)),
                },
                None => Op::Skip,
            },
            // `Bg3AutoScroll` : `D + 0x2FC` = `+2` (la mer du haut défile seule) `[CRA][code lu ;
            // EXP-073]`.
            0x06 => Op::SeaScroll { on: b2 != 0 },
            // `ActorSetSolid` : le personnage (genre `+4`, valeur `+2`) solide (`+0x65`), sauf en
            // mode 6 (`+3`) ; rien pour 0xFF ou un personnage absent du tableau `[CRA][code lu ;
            // EXP-073]`.
            0x22 => match self.actor(cmd[4], i32::from(b2))? {
                Some(actor) => Op::SetSolid {
                    actor,
                    solid: b3 != 6,
                },
                None => Op::Skip,
            },
            // `PartGive` mode 1 : la pièce retirée (`OwnedPartsAddByName` avec −nombre), sans
            // annonce `[CRA][code lu ; EXP-073]`.
            0x31 if b2 == 1 && b3 < 8 => Op::PartTake {
                genre: [5, 8, 9, 10, 11, 12, 13, 14][usize::from(b3)],
                name: self.battle_name(&cmd, 0x10, 4),
                count: self.operand(cmd[0xD], word(0x14))?,
            },
            0x31 if b2 == 0 && b3 < 8 => Op::PartGive {
                genre: [5, 8, 9, 10, 11, 12, 13, 14][usize::from(b3)],
                name: self.battle_name(&cmd, 0x10, 4),
                count: self.operand(cmd[0xD], word(0x14))?,
            },
            0x3B => Op::Mosaic {
                to: i32::from(b2 & 0xF),
                length: i32::from(b3),
                wait: b2 >> 4 != 0,
            },
            // `PalFade` : le mode `+3` donne le mélange (0 et 2 noir, 1 blanc, 3 gris, 4 sépia,
            // 5 négatif, 6 celui d'avant) et l'arrivée (`+4` pour 0 et 1, 0 pour 6 : le retour
            // aux couleurs, 0x1F sinon) ; la durée `+5` / 2, l'attente `+6` `[CRA][code lu ;
            // EXP-073]`.
            0x3C => Op::PalFade {
                group: b2,
                mode: match b3 {
                    1 => 1,
                    3 => 3,
                    4 => 2,
                    5 => 4,
                    6 => 6,
                    _ => 0,
                },
                target: match b3 {
                    6 => 0,
                    0 | 1 => i32::from(cmd[4]),
                    _ => 0x1F,
                },
                duration: i32::from(cmd[5] >> 1),
                wait: cmd[6] != 0,
            },
            // `BgScrollStop`, `BgScrollPreset` (groupe `+2` = 1 : les fonds 1 et 2 et les
            // sprites ; préréglage `+3` = 11 : dix points fixes ; durée d'une étape `+4`, la
            // vitesse `+6` ne servant qu'aux préréglages à direction) et `BgScrollRun` (`+2` = 2 :
            // en boucle) `[CRA][code lu ; EXP-073]`.
            // Les autres groupes, préréglages et modes ne sont pas traduits : aucun script ne
            // les emploie, test `content::every_script_command_form_is_one_we_play`.
            0x3E => Op::BgScrollStop,
            0x3F if b2 == 1 && b3 == 0x0B => Op::BgScrollSway {
                frames: i32::from(u16::from_le_bytes([cmd[4], cmd[5]])),
            },
            0x40 if b2 == 2 => Op::BgScrollLoop,
            0x64 => Op::End,
            _ => return Err(unknown()),
        })
    }
}

/// [`Program::label_at`] sur une table de déclencheurs.
fn label_at(triggers: &[[u8; TRIGGER]], at: i32) -> &str {
    let mut label: &[u8] = &[];
    for t in triggers.iter().filter(|t| t[0] == 0) {
        if at as u32 <= target(t) {
            break;
        }
        label = &t[2..];
    }
    let end = label.iter().position(|&b| b == 0).unwrap_or(label.len());
    std::str::from_utf8(&label[..end]).unwrap_or("")
}

/// `ScriptBgmNameToSeq` : le n° de séquence d'une musique des scripts, d'après la table de
/// l'ARM9 (`0x020BACA4`, 28 paires nom et n°, comparaison exacte) ; −1 si inconnu
/// `[CRA][code lu]`.
pub fn bgm_seq(name: &str) -> i32 {
    const TABLE: [(&str, i32); 28] = [
        ("NAME", 18),
        ("HOME", 16),
        ("SLEEP", 20),
        ("WORLD", 17),
        ("SCHOOL", 21),
        ("ROBOSTA", 22),
        ("SHOP", 23),
        ("NEOBRAIN", 24),
        ("RIVAL", 25),
        ("FUKASHI", 26),
        ("CRIME", 27),
        ("POLICE", 28),
        ("MUSOH", 29),
        ("DRAMA", 30),
        ("PRECON", -1),
        ("CHAMP", 19),
        ("SHIP", 31),
        ("ISLAND", 32),
        ("WOODS", 33),
        ("HAPPEN", 34),
        ("HAPPEN2", 35),
        ("HAPPEN3", 36),
        ("BOSS", 37),
        ("ABDUCT", 38),
        ("EPILOGUE", 39),
        ("ENDING", 40),
        ("ENDING_LP", 41),
        ("TITLE", 52),
    ];
    TABLE
        .iter()
        .find(|(n, _)| *n == name)
        .map_or(-1, |&(_, seq)| seq)
}

/// L'ordre du groupe du joueur (`AdvPartyRecordOrder`, sans ranger les suiveurs) : la tête (en
/// remontant les meneurs du joueur), puis ses suiveurs tant que chacun suit bien le précédent,
/// 10 au plus, en n° de script (le premier n° du tableau `+0x1D0` qui désigne le personnage).
pub(super) fn party_scripts(actors: &[Actor], player: usize, table: &[u8; 256]) -> Vec<u8> {
    if actors.is_empty() {
        return Vec::new();
    }
    // `AdvActorsLinkFollowers` : chaque meneur reçoit son (dernier) suiveur.
    let mut follower: Vec<u8> = actors.iter().map(|a| a.follower).collect();
    for (k, a) in actors.iter().enumerate() {
        if !a.name.is_empty()
            && a.leader != 0xFF
            && let Some(f) = follower.get_mut(usize::from(a.leader))
        {
            *f = k as u8;
        }
    }
    let mut head = player;
    while let Some(l) = actors.get(head).map(|a| a.leader).filter(|&l| l != 0xFF) {
        head = usize::from(l);
    }
    let script_of = |i: usize| -> u8 {
        (0..0x3C)
            .find(|&n| usize::from(table[n]) == i)
            .map_or(0, |n| n as u8)
    };
    let mut order = vec![script_of(head)];
    let mut at = head;
    for _ in 0..9 {
        let f = usize::from(follower.get(at).copied().unwrap_or(0xFF));
        if f == 0xFF || actors.get(f).map(|a| a.leader) != Some(at as u8) {
            break;
        }
        at = f;
        order.push(script_of(at));
    }
    order
}
