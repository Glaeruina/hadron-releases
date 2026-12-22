//! Le lecteur des scripts de l'aventure : le contrôle (variables, comparaisons, sauts, appels)
//! d'`AdvScriptRun` (EXP-071, 12.2 ; fiches `docs/re/formats/nsf0.md`,
//! `docs/re/systems/adventure-script.md`) `[CRA][code lu]`.
//!
//! Image : un lecteur de partition, le doigt sur la note courante, avec une pile de huit
//! marque-pages pour les appels. Il joue seul les notes de contrôle ; dès qu'il tombe sur une
//! note qui agit (parler, marcher, un son…), il s'arrête et la tend au directeur, qui la joue
//! sur un ou plusieurs tours, puis le fait avancer ([`Vm::advance`]).
//!
//! En vrai : le code d'un script `NSF0` (de `+0x10` à la fin), des commandes « numéro (octet 0),
//! longueur (octet 1), opérandes ». Les adresses (`pc`, sauts, pile) sont des décalages depuis
//! le début du code.

use std::sync::Arc;

/// Le nombre de cases de la pile des appels (`AdvScriptCallPush` : huit, 0 = libre).
const CALLS: usize = 8;

/// Les variables de partie et ce que les opérandes peuvent lire du monde
/// (`AdvScriptResolveOperand`, `AdvScriptApplyVarOp`).
pub trait World {
    /// La variable de partie n° `n` (`GameVarGet` ; les variables calculées sont rafraîchies
    /// par le monde : tirage 0xB, orientation du joueur 5…).
    fn var(&mut self, n: i32) -> i32;
    /// Pose la variable n° `n` (`GameVarSet`).
    fn set_var(&mut self, n: i32, value: i32);
    /// Un tirage dans `0..below` du générateur commun (`RandNext`).
    fn draw(&mut self, below: i32) -> i32;
    /// La case (x, y) du personnage n° `actor` du script (`AdvScriptActorIndex`, puis `+0x68`,
    /// `+0x6C` en `fx32` >> 15) ; `None` s'il n'est pas sur la carte (le jeu lit alors 0).
    fn actor_cell(&mut self, actor: i32) -> Option<(i32, i32)>;
    /// L'argent (`SaveMoneyGet`).
    fn money(&mut self) -> i32;
    /// Pose l'argent de la partie (`SetVar` de destination 4 : `SaveMoneySet`).
    fn set_money(&mut self, _value: i32) {}
    /// La variable d'origine n° `n` (`ScriptTempVarGet`, tableau `0x020CE80C`) : la place, dans
    /// le code, du `SetVar` qui a posé un n° de message dans la variable `n` (−1 : aucune).
    /// Une réplique y retrouve l'étiquette de son fichier de messages.
    fn temp(&mut self, _n: i32) -> i32 {
        -1
    }
    /// Pose la variable d'origine n° `n` (`ScriptTempVarSet`).
    fn set_temp(&mut self, _n: i32, _value: i32) {}
    /// Un nom recopié par `SetVar` dans les variables 0x36 (`slot` 0, `D + 0x1120`) ou 0x37
    /// (1, `D + 0x1127`) depuis une variable texte (0x32 à 0x35).
    fn set_name(&mut self, _slot: usize, _text: &[u8]) {}
    /// La case d'arrivée (x, y) du passage n° `k` de la carte courante
    /// (`MapTableFindReturnWarp(carte, k)`, `+8` et `+0xC`) ; `None` si le passage n'a pas
    /// de retour (EXP-072).
    fn passage_cell(&mut self, _k: i32) -> Option<(i32, i32)> {
        None
    }
}

/// Pourquoi le lecteur s'arrête.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop {
    /// Une commande qui agit, à cette place : au directeur de la jouer, puis d'appeler
    /// [`Vm::advance`].
    Act(u32),
    /// `SetVarYield` : la main est rendue jusqu'au tour suivant (le lecteur a déjà avancé).
    Yield,
    /// `End`, ou plus de script : le lecteur est arrêté.
    Ended,
    /// Un genre d'opérande que ce lecteur ne sait pas encore lire (à la place `at`).
    Unsupported { at: u32, kind: u8 },
    /// Un `Call` avec la pile pleine : le jeu rejoue ce `Call` sans fin (il se fige) ; nous
    /// nous arrêtons là.
    CallStackFull(u32),
}

/// Le lecteur : la place courante, la pile des appels, la dernière commande « qui agit ».
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Vm {
    /// Le code du script.
    code: Arc<[u8]>,
    /// La commande courante (`D + 8`) ; `None` : arrêté.
    pub pc: Option<u32>,
    /// La pile des appels (`D + 0xC`) : l'adresse de chaque `Call`, 0 pour une case libre.
    pub calls: [u32; CALLS],
    /// La dernière commande passée hors contrôle (`D + 0x30`, la « commande d'avant »).
    pub last: Option<u32>,
    /// Le tirage gardé de la variable 0xB (`D + 0x1A8`) : tiré à la première lecture, oublié
    /// à chaque `SetVar`.
    pub draw: Option<i32>,
    /// Le code de chaque commande lue depuis le dernier vidage, contrôle compris (ce que voit
    /// `AdvScriptDispatchCmd`) ; le coup d'œil n'y écrit pas.
    pub seen: Vec<u8>,
    /// Les 16 premiers octets de chacune de ces commandes (ce que relève `story_film.lua`,
    /// lignes `SC` : la commande et le début de la suivante si elle est plus courte).
    pub seen_bytes: Vec<[u8; 16]>,
}

impl Vm {
    /// Un lecteur posé sur `at` (la cible d'un déclencheur).
    pub fn new(code: Arc<[u8]>, at: u32) -> Self {
        Self {
            code,
            pc: Some(at),
            calls: [0; CALLS],
            last: None,
            draw: None,
            seen: Vec::new(),
            seen_bytes: Vec::new(),
        }
    }

    /// Le code du script, partagé.
    pub fn code_arc(&self) -> Arc<[u8]> {
        self.code.clone()
    }

    /// Les octets de la commande à la place `at`.
    pub fn command(&self, at: u32) -> &[u8] {
        let at = at as usize;
        &self.code[at..at + usize::from(self.code[at + 1])]
    }

    /// Le numéro de la commande à la place `at`.
    pub fn code_at(&self, at: u32) -> u8 {
        self.code[at as usize]
    }

    /// Un mot de 32 bits signé d'une commande, à `offset` octets de son début.
    pub fn word(&self, at: u32, offset: usize) -> i32 {
        let c = self.command(at);
        i32::from_le_bytes([c[offset], c[offset + 1], c[offset + 2], c[offset + 3]])
    }

    /// Le texte rangé dans le code à la place `at` (jusqu'au premier zéro) : ce que désigne une
    /// variable texte (0x32 à 0x35, posée par `SetVarYield` sur sa propre commande).
    pub fn text_at(&self, at: i32) -> &[u8] {
        let rest = usize::try_from(at)
            .ok()
            .and_then(|at| self.code.get(at..))
            .unwrap_or(&[]);
        &rest[..rest.iter().position(|&b| b == 0).unwrap_or(rest.len())]
    }

    /// Passe à la commande suivante (`AdvScriptAdvance`) : retient la commande quittée si elle
    /// n'est pas du contrôle (`SetVar`, 0x44 à 0x4E) ; `End` arrête le lecteur.
    pub fn advance(&mut self) {
        let Some(at) = self.pc else {
            return;
        };
        let code = self.code_at(at);
        if code != 0x1E && !(0x44..=0x4E).contains(&code) {
            self.last = Some(at);
        }
        if code == 0x64 {
            self.pc = None;
            self.last = None;
        } else {
            self.pc = Some(at + u32::from(self.code[at as usize + 1]));
        }
    }

    /// Joue les commandes de contrôle jusqu'à la prochaine qui agit, un `SetVarYield` ou la fin.
    pub fn run(&mut self, world: &mut impl World) -> Stop {
        self.control(world, false)
    }

    /// `AdvScriptPeekNextCmd` : la prochaine commande utile après la courante, en jouant les
    /// variables, sauts, appels et comparaisons sur une copie du lecteur (le tirage gardé
    /// excepté, que le jeu ne restaure pas). Les variables du monde sont écrites : à l'appelant
    /// de les restaurer (le jeu remet les deux tableaux de variables et l'argent). `None` : plus
    /// de script, ou une boucle d'appels sans fin.
    pub fn peek(&mut self, world: &mut impl World) -> Option<u32> {
        let mut copy = self.clone();
        copy.pc = Some(self.next_of(self.pc?));
        let stop = copy.control(world, true);
        self.draw = copy.draw;
        match stop {
            Stop::Act(at) => Some(at),
            _ => None,
        }
    }

    /// La place de la commande qui suit celle en `at` (`AdvScriptNextCmd`).
    fn next_of(&self, at: u32) -> u32 {
        at + u32::from(self.code[at as usize + 1])
    }

    /// `AdvScriptApplyVarOp`, pour une destination variable : la variable d'origine suit un n°
    /// de message (genre 0xA : la place de ce `SetVar`), se recopie d'une variable posée
    /// (`=` depuis le genre 1), sinon s'efface ; une variable texte recopiée dans 0x36 ou 0x37
    /// y pose son texte.
    fn track_origin(
        &self,
        world: &mut impl World,
        at: u32,
        op: u8,
        from_kind: u8,
        to: i32,
        from: i32,
    ) {
        if from_kind == 0xA {
            world.set_temp(to, at as i32);
        } else if op == 0 {
            let origin = if from_kind == 1 { world.temp(from) } else { -1 };
            world.set_temp(to, origin);
        }
        if from_kind == 1 && (0x32..0x36).contains(&from) && (to == 0x36 || to == 0x37) {
            let text = self.text_at(world.var(from)).to_vec();
            world.set_name(usize::from(to == 0x37), &text);
        }
    }

    /// Les commandes de contrôle ; `peek` : le coup d'œil (`SetVarYield` s'y arrête comme une
    /// commande qui agit, un `Call` sur pile pleine s'y répète sans fin).
    fn control(&mut self, world: &mut impl World, peek: bool) -> Stop {
        loop {
            let Some(at) = self.pc else {
                return Stop::Ended;
            };
            if !peek {
                self.seen.push(self.code_at(at));
                let mut bytes = [0u8; 16];
                let tail = &self.code[(at as usize).min(self.code.len())..];
                let n = tail.len().min(16);
                bytes[..n].copy_from_slice(&tail[..n]);
                self.seen_bytes.push(bytes);
            }
            match self.code_at(at) {
                // `SetVar` : opération +2 (0 poser, 1 ajouter, 2 retrancher) ; genres de la
                // destination (4 bits hauts de +3) et de la source (4 bits bas) ; +4, +8.
                0x1E => {
                    let c = self.command(at);
                    let (op, kinds) = (c[2], c[3]);
                    let (to_kind, from_kind) = (kinds >> 4, kinds & 0xF);
                    let Some(to) = self.operand(world, to_kind, self.word(at, 4)) else {
                        return Stop::Unsupported { at, kind: to_kind };
                    };
                    let Some(from) = self.operand(world, from_kind, self.word(at, 8)) else {
                        return Stop::Unsupported {
                            at,
                            kind: from_kind,
                        };
                    };
                    let value = match op {
                        1 => to.wrapping_add(from),
                        2 => to.wrapping_sub(from),
                        _ => from,
                    };
                    match to_kind {
                        1 => {
                            let (to, from) = (self.word(at, 4), self.word(at, 8));
                            self.track_origin(world, at, op, from_kind, to, from);
                            world.set_var(to, value);
                        }
                        // L'argent (`SaveMoneySet`, et `D + 0x110B` levé) `[CRA][code lu ;
                        // EXP-073]`.
                        4 => world.set_money(value),
                        // Les autres genres (un littéral, une case…) : rien n'est écrit
                        // (`AdvScriptApplyVarOp`).
                        _ => {}
                    }
                    // `AdvScriptCmdSetVar` oublie le tirage gardé (le coup d'œil, non).
                    if !peek {
                        self.draw = None;
                    }
                    self.advance();
                }
                // `SetVarYield` : `v[+4] = +8`, tel quel, puis la main rendue.
                0x36 if !peek => {
                    world.set_var(self.word(at, 4), self.word(at, 8));
                    self.advance();
                    return Stop::Yield;
                }
                // `Goto`.
                0x44 => self.pc = Some(self.word(at, 4) as u32),
                // `Call` : l'adresse du `Call` dans la première case libre (0 = libre : un `Call`
                // à la place 0 serait perdu, comme dans le jeu), puis le saut.
                0x45 => {
                    let Some(free) = self.calls.iter().position(|&c| c == 0) else {
                        return Stop::CallStackFull(at);
                    };
                    self.calls[free] = at;
                    self.pc = Some(self.word(at, 4) as u32);
                }
                // `Return` : la dernière case occupée, vidée ; puis la commande après le `Call`.
                0x46 => {
                    if let Some(top) = self.calls.iter().rposition(|&c| c != 0) {
                        self.pc = Some(self.calls[top]);
                        self.calls[top] = 0;
                    }
                    self.advance();
                }
                // Les comparaisons : genres +2 et +3, valeurs +4 et +8, destination +0xC.
                0x49..=0x4E => match self.compare(world, at) {
                    Ok(true) => self.pc = Some(self.word(at, 0xC) as u32),
                    Ok(false) => self.advance(),
                    Err(kind) => return Stop::Unsupported { at, kind },
                },
                // `End` : le directeur la joue (fermer la fenêtre…), puis le lecteur s'arrête.
                _ => return Stop::Act(at),
            }
        }
    }

    /// `AdvScriptEvalCompare` : deux variables texte (0x32 à 0x35) se comparent par leur texte
    /// (égalité seulement) ; une seule : faux ; sinon les nombres. `Err` : un genre inconnu.
    fn compare(&mut self, world: &mut impl World, at: u32) -> Result<bool, u8> {
        let c = self.command(at);
        let (code, kinds) = (c[0], [c[2], c[3]]);
        let raw = [self.word(at, 4), self.word(at, 8)];
        let text = |k: usize| kinds[k] == 1 && (0x32..0x36).contains(&raw[k]);
        let mut v = [0; 2];
        for k in 0..2 {
            v[k] = self.operand(world, kinds[k], raw[k]).ok_or(kinds[k])?;
        }
        Ok(match (text(0), text(1)) {
            (true, true) => self.text_at(v[0]) == self.text_at(v[1]),
            (false, false) => match code {
                0x49 => v[0] == v[1],
                0x4A => v[0] != v[1],
                0x4B => v[0] > v[1],
                0x4C => v[0] < v[1],
                0x4D => v[0] >= v[1],
                _ => v[0] <= v[1],
            },
            _ => false,
        })
    }

    /// Un opérande selon son genre (`AdvScriptResolveOperand`) : 0 et 7 littéral, 1 variable de
    /// partie, 2 et 3 x et y du personnage dont le numéro est dans la variable, 5 et 6 x et y
    /// du personnage n° `value`, 4 l'argent, 8 et 9 x et y de la case d'arrivée du passage
    /// n° `value`, 0xA et au-delà tel quel (le `default` du `switch`) ; `None` pour un passage
    /// sans retour.
    pub fn operand(&mut self, world: &mut impl World, kind: u8, value: i32) -> Option<i32> {
        match kind {
            0 | 7 | 0xA.. => Some(value),
            1 => {
                // La variable 0xB : le tirage gardé, posé dans la variable avant d'être lu.
                if value == 0xB {
                    let draw = *self.draw.get_or_insert_with(|| world.draw(100));
                    world.set_var(0xB, draw);
                }
                Some(world.var(value))
            }
            2 | 3 | 5 | 6 => {
                let actor = if kind < 5 { world.var(value) } else { value };
                let (x, y) = world.actor_cell(actor).unwrap_or((0, 0));
                Some(if kind == 2 || kind == 5 { x } else { y })
            }
            4 => Some(world.money()),
            // La case d'arrivée du passage n° `value` : x (8) ou y (9) (EXP-072).
            8 | 9 => world
                .passage_cell(value)
                .map(|(x, y)| if kind == 8 { x } else { y }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Un monde de 256 variables, sans personnages.
    struct Vars([i32; 256]);

    impl World for Vars {
        fn var(&mut self, n: i32) -> i32 {
            self.0[n as usize]
        }
        fn set_var(&mut self, n: i32, value: i32) {
            self.0[n as usize] = value;
        }
        fn draw(&mut self, _below: i32) -> i32 {
            42
        }
        fn actor_cell(&mut self, _actor: i32) -> Option<(i32, i32)> {
            None
        }
        fn money(&mut self) -> i32 {
            0
        }
    }

    /// Une commande : numéro, longueur, puis les mots donnés.
    fn cmd(code: u8, b2: u8, b3: u8, words: &[i32]) -> Vec<u8> {
        let mut c = vec![code, (4 + 4 * words.len()) as u8, b2, b3];
        for w in words {
            c.extend(w.to_le_bytes());
        }
        c
    }

    #[test]
    fn plays_variables_calls_and_jumps() {
        // 00 v[1] = 5 ; 0c v[1] += 2 ; 18 Call 34 ; 20 si v[1] == 7 → 3c ; 30 End
        // 34 Wait (agit) ; 38 Return ; 3c Wait (agit) ; 40 End
        let code: Vec<u8> = [
            cmd(0x1E, 0, 0x10, &[1, 5]),
            cmd(0x1E, 1, 0x10, &[1, 2]),
            cmd(0x45, 0, 0, &[0x34]),
            cmd(0x49, 1, 0, &[1, 7, 0x3C]),
            cmd(0x64, 0, 0, &[]),
            cmd(0x2C, 0, 0, &[]),
            cmd(0x46, 0, 0, &[]),
            cmd(0x2C, 0, 0, &[]),
            cmd(0x64, 0, 0, &[]),
        ]
        .concat();
        let mut vm = Vm::new(Arc::from(code), 0);
        let mut vars = Vars([0; 256]);
        assert_eq!(vm.run(&mut vars), Stop::Act(0x34));
        assert_eq!(vars.0[1], 7);
        vm.advance();
        // Le `Return` reprend après le `Call`, la comparaison saute.
        assert_eq!(vm.run(&mut vars), Stop::Act(0x3C));
        assert_eq!(vm.calls, [0; CALLS]);
        vm.advance();
        assert_eq!(vm.run(&mut vars), Stop::Act(0x40));
        vm.advance();
        assert_eq!(vm.run(&mut vars), Stop::Ended);
    }

    /// Le coup d'œil saute le contrôle jusqu'à la prochaine commande qui agit (en écrivant les
    /// variables : à l'appelant de les remettre) ; un n° de message posé (genre 0xA) retient sa
    /// place, qu'une copie de variable à variable transmet.
    #[test]
    fn peeks_past_control_and_tracks_message_origins() {
        struct Temps(Vars, [i32; 256]);
        impl World for Temps {
            fn var(&mut self, n: i32) -> i32 {
                self.0.var(n)
            }
            fn set_var(&mut self, n: i32, value: i32) {
                self.0.set_var(n, value)
            }
            fn draw(&mut self, below: i32) -> i32 {
                self.0.draw(below)
            }
            fn actor_cell(&mut self, actor: i32) -> Option<(i32, i32)> {
                self.0.actor_cell(actor)
            }
            fn money(&mut self) -> i32 {
                0
            }
            fn temp(&mut self, n: i32) -> i32 {
                self.1[n as usize]
            }
            fn set_temp(&mut self, n: i32, value: i32) {
                self.1[n as usize] = value;
            }
        }
        // 00 Wait (agit) ; 04 v[2] = message 0x10000 (genre 0xA) ; 10 v[3] = v[2] ;
        // 1c si v[2] == 0x10000 → 30 ; 2c End ; 30 Wait (agit)
        let code: Vec<u8> = [
            cmd(0x2C, 0, 0, &[]),
            cmd(0x1E, 0, 0x1A, &[2, 0x10000]),
            cmd(0x1E, 0, 0x11, &[3, 2]),
            cmd(0x49, 1, 0, &[2, 0x10000, 0x30]),
            cmd(0x64, 0, 0, &[]),
            cmd(0x2C, 0, 0, &[]),
        ]
        .concat();
        let mut vm = Vm::new(Arc::from(code), 0);
        let mut w = Temps(Vars([0; 256]), [-1; 256]);
        assert_eq!(vm.peek(&mut w), Some(0x30));
        assert_eq!(vm.pc, Some(0), "le lecteur n'a pas bougé");
        assert_eq!((w.1[2], w.1[3]), (4, 4), "l'origine suit la copie");
    }

    /// Neuf appels imbriqués : le neuvième trouve la pile pleine.
    #[test]
    fn stops_on_a_full_call_stack() {
        // Un `Call` qui s'appelle lui-même, à la place 4 (la place 0 serait « libre »).
        let code = [cmd(0x2C, 0, 0, &[]), cmd(0x45, 0, 0, &[4])].concat();
        let mut vm = Vm::new(Arc::from(code), 4);
        assert_eq!(vm.run(&mut Vars([0; 256])), Stop::CallStackFull(4));
        assert_eq!(vm.calls, [4; CALLS]);
    }
}
