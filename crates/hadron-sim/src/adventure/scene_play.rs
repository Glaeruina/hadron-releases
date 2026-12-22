//! Le script joué par la carte (EXP-070, EXP-071) : les déclencheurs (`AdvScriptPollTriggers`),
//! les commandes, la machine à écrire (état 7) et le trajet imposé (`AdvActorScriptPathStep`),
//! dans l'ordre d'`AdvDirectorRun` `[CRA][code lu]` (fiche `docs/re/systems/adventure-script.md`).

use super::director::target;
use super::scene::{Op, Script, Toward, Typer, keeps_window};
use super::vm::{Stop, World};
use super::{DEFAULT_SPEAKER, Field, SceneState, bits, keys};

/// Les boîtes de parole (`AdvActorHitRect`, mode 2 : table de l'overlay 3 en `0x021569AC`, une
/// par orientation), en cases depuis (x − 16, y − 32) `[CRA][lu dans la ROM]`.
pub(super) const TALK_RECTS: [[i32; 4]; 4] =
    [[1, 4, 2, 1], [0, 2, 1, 2], [3, 2, 1, 2], [1, 1, 2, 1]];

/// La division du jeu vers zéro (`Div32Signed`).
fn div8(v: i32) -> i32 {
    v / 8
}

impl Field {
    /// L'état où reviennent la fenêtre et la liste, et la plaque de l'orateur : une partition en
    /// cours (`0xC`, la plaque de son orateur), sinon les questions du menu (`0xE`, `hero`).
    pub(super) fn dialog_return(&self) -> (i32, String) {
        match &self.scene.script {
            Some(s) => (0xC, s.plate.clone()),
            None => (0xE, DEFAULT_SPEAKER.to_owned()),
        }
    }

    /// `AdvActorFacingToward` : l'orientation de `from` vers `to`, selon l'axe dominant.
    fn facing_toward(&self, from: usize, to: usize) -> i32 {
        let (a, b) = (&self.actors[from], &self.actors[to]);
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        if dx.abs() <= dy.abs() {
            if dy < 1 { 3 } else { 0 }
        } else if dx < 1 {
            1
        } else {
            2
        }
    }

    /// `AdvActorCanTalkTo` : la boîte de parole du joueur (devant lui, allongée par-dessus les
    /// cases de numéro 1), recouvre-t-elle la boîte du personnage `target` ?
    fn can_talk_to(&self, me: usize, target: usize) -> bool {
        let a = &self.actors[me];
        let [rx, ry, rw, rh] = TALK_RECTS[a.facing.clamp(0, 3) as usize];
        let mut x = div8((a.x >> 12) + rx * 8 - 16);
        let mut y = div8((a.y >> 12) + ry * 8 - 32);
        let (w, h) = (rw, rh);
        if a.vel_x < 0 {
            x += 1;
        }
        if a.vel_y < 0 {
            y += 1;
        }
        let (sx, sy) = match a.facing {
            0 => (0, 1),
            1 => (-1, 0),
            2 => (1, 0),
            _ => (0, -1),
        };
        // Au plus 64 cases d'allongement (le jeu boucle jusqu'à une case libre) : plus que la
        // largeur d'une carte, la case libre est toujours trouvée avant.
        for _ in 0..64 {
            let mut count = 0;
            for j in 0..h {
                for i in 0..w {
                    match self.grid.tile_at((x + i) * 8, (y + j) * 8) {
                        0 => count = 2,
                        1 => count += 1,
                        _ => {}
                    }
                }
            }
            if count > 1 {
                break;
            }
            x += sx;
            y += sy;
        }
        let b = &self.actors[target];
        if target == usize::from(a.index) || !b.has_sprite || b.free == 0 {
            return false;
        }
        let r = b.rect_px();
        let (mut bx, mut by) = (div8(r[0]), div8(r[1]));
        let (bw, bh) = (div8(r[2]), div8(r[3]));
        if b.vel_x > 0 {
            bx += 1;
        }
        if b.vel_y > 0 {
            by += 1;
        }
        x < bx + bw && bx < x + w && y < by + bh && by < y + h
    }

    /// `AdvActorWarp` sans changer de place : l'orientation, la traîne remplie de sa place.
    pub(super) fn warp_in_place(&mut self, i: usize, facing: i32) {
        let a = &mut self.actors[i];
        if facing >= 0 {
            a.facing = facing;
        }
        a.facing_plus1 = a.facing as i8 + 1;
        let (x, y) = (a.x, a.y);
        a.trail = std::array::from_fn(|k| if k % 2 == 0 { x } else { y });
    }

    /// `AdvScriptPollTriggers` (état 0) : les déclencheurs du programme dans l'ordre, depuis
    /// celui d'après le dernier parti ; le premier qui répond lance sa scène. `Condition` règle
    /// ceux qui la suivent (`D + 0x1C0`, 1 au début du passage) ; `JumpOnce` part une seule fois.
    /// Rend vrai si une scène commence.
    pub(super) fn poll_triggers(&mut self) -> bool {
        let Some(p) = self.scene.program.as_ref() else {
            return false;
        };
        if self.scene.script.is_some() {
            return false;
        }
        // `D + 0x1A6` : les passages permis, sauf au tour où part une zone posée sur un
        // passage (`AreaTrigger`, `+3` non nul) (EXP-072, sonde `warp_probe.lua`).
        self.warps_enabled = true;
        let (count, start) = (p.triggers.len(), p.cursor.map_or(0, |c| c + 1));
        let mut condition = 1;
        for i in start..count {
            let SceneState { program, vars, .. } = &mut self.scene;
            let p = program.as_mut().expect("programme");
            let t = p.triggers[i];
            let fired = match t[0] {
                1 => {
                    condition = p.condition(i, vars);
                    false
                }
                // `JumpOnce` (`+4` nul) ; il efface aussi les contacts du joueur (`+0x9A`),
                // que la marche ne suit pas encore.
                2 if condition == 1 && t[4] == 0 && !p.entered => {
                    p.entered = true;
                    true
                }
                3 if condition == 1 => self.talk_trigger(t[2]),
                4 if condition == 1 => self.area_trigger(i, &t),
                // `Label` (0) ne sert qu'aux répliques.
                _ => false,
            };
            if fired {
                if t[0] == 4 && t[3] != 0 {
                    self.warps_enabled = false;
                }
                let p = self.scene.program.as_mut().expect("programme");
                p.cursor = Some(i);
                p.vm.pc = Some(target(&t));
                self.scene.script = Some(Script::new(DEFAULT_SPEAKER));
                return true;
            }
        }
        let p = self.scene.program.as_mut().expect("programme");
        p.cursor = None;
        p.polled = true;
        false
    }

    /// `AdvScriptCmdTalkTrigger` pour le personnage n° `n` du script : A nouvellement appuyé,
    /// le joueur libre au mode 0, face au personnage présent ; il devient l'interlocuteur, se
    /// tourne vers le joueur, le joueur s'arrête.
    fn talk_trigger(&mut self, n: u8) -> bool {
        let p = self.player;
        let Some(npc) = self
            .scene
            .program
            .as_ref()
            .and_then(|prog| prog.actor(i32::from(n)))
        else {
            return false;
        };
        let player = &self.actors[p];
        if self.pad.pressed & keys::A == 0
            || player.free == 0
            || player.mode != 0
            || npc >= self.actors.len()
            || !self.can_talk_to(p, npc)
            || !self.actors[npc].present
        {
            return false;
        }
        let facing = match self.actors[p].facing {
            0 => 3,
            1 => 2,
            2 => 1,
            _ => 0,
        };
        let t = &self.actors[npc];
        self.scene.interlocutor = Some((npc, t.facing, t.mode));
        if t.talk_turn != 0 {
            self.warp_in_place(npc, facing);
            self.update_walk_anim(npc);
        }
        let t = &mut self.actors[npc];
        if t.free == 0 || t.mode != 0 {
            t.anim_held = true;
        }
        self.actors[p].move_bits = 0;
        true
    }

    /// `AdvScriptRun` (état `0xC`) : le lecteur joue le contrôle, le directeur chaque commande
    /// qui agit, tant qu'elles rendent 1 ; une commande qui rend 0 efface le dernier
    /// déclencheur parti (`D + 4`), pas `End` (2).
    pub(super) fn run_script(&mut self) {
        // Vrai si la dernière commande a rendu 0 (la suite au tour suivant).
        let mut waited = false;
        while let Some(mut c) = self.ctx() {
            let stop = c.vm.run(&mut c.world);
            let seen = std::mem::take(&mut c.vm.seen);
            let bytes = std::mem::take(&mut c.vm.seen_bytes);
            self.scene.played.extend(seen);
            self.scene.played_bytes.extend(bytes);
            match stop {
                Stop::Act(at) => match self.decode(at) {
                    Ok(op) => {
                        let end = matches!(op, Op::End);
                        if self.exec(op) {
                            continue;
                        }
                        waited = !end;
                    }
                    Err(e) => self.abandon_script(&e),
                },
                Stop::Yield => waited = true,
                Stop::Ended => {}
                other => self.abandon_script(&format!("{other:?}")),
            }
            break;
        }
        if waited && let Some(p) = self.scene.program.as_mut() {
            p.cursor = None;
        }
        let ended = self
            .scene
            .program
            .as_ref()
            .is_none_or(|p| p.vm.pc.is_none());
        if self.scene.script.is_some() && ended && self.state == 0 {
            self.scene.script = None;
        }
    }

    /// Une commande que le directeur ne sait pas encore jouer : la scène est abandonnée, la
    /// carte rendue au joueur.
    // Filet de sécurité, jamais atteint : toutes les commandes des 2 262 scripts sont traduites
    // (juge `script_cover::every_script_command_translates`).
    fn abandon_script(&mut self, why: &str) {
        eprintln!("script de l'aventure : {why} ; scène abandonnée");
        if let Some(p) = self.scene.program.as_mut() {
            p.vm.pc = None;
            p.vm.calls = [0; 8];
        }
        self.scene.script = None;
        self.scene.interlocutor = None;
        self.state = 0;
    }

    fn script(&mut self) -> &mut Script {
        self.scene.script.as_mut().expect("partition en cours")
    }

    /// L'interlocuteur oublié s'il est le personnage `i`.
    pub(super) fn forget_interlocutor(&mut self, i: usize) {
        if self.scene.interlocutor.is_some_and(|(n, _, _)| n == i) {
            self.scene.interlocutor = None;
        }
    }

    /// L'interlocuteur relâché par une commande qui le prend (`ActorPlace`, `ActorMove`,
    /// `SetBehavior`, `ActorWaitIdle`) : son mode à rétablir oublié, son animation relancée.
    fn release_interlocutor(&mut self, i: usize) {
        if self.scene.interlocutor.is_some_and(|(n, _, _)| n == i) {
            if let Some(Some(c)) = self.chibis.get_mut(usize::from(self.actors[i].index)) {
                c.active = true;
            }
            self.actors[i].anim_held = false;
            self.scene.interlocutor = None;
        }
    }

    fn chibi_of(&mut self, i: usize) -> Option<&mut super::Chibi> {
        let n = usize::from(self.actors[i].index);
        self.chibis.get_mut(n).and_then(Option::as_mut)
    }

    /// La plaque est montrée ou cachée et aucune demande ne court (`+0x314`, `+0x313`) : la
    /// fenêtre peut se fermer ; sinon la plaque est d'abord cachée. Rend vrai si la fenêtre est
    /// fermée.
    fn close_window(&mut self) -> bool {
        let tag = &self.dialog.name_tag;
        let shown = !tag.name.is_empty();
        let req = tag.request;
        if (!shown && !req) || (shown && req) {
            if self.dialog.window.closed {
                return true;
            }
            self.dialog.draws.slot_closed = true;
            self.state = 6;
        } else if !req && shown {
            self.dialog.name_tag.hide();
        }
        false
    }

    /// Une commande ; rend vrai pour passer à la suivante dans le même appel.
    pub(super) fn exec(&mut self, op: Op) -> bool {
        match op {
            Op::Skip => {
                self.advance_vm();
                true
            }
            Op::Bars { on } => {
                // `AdvScriptCmdCinescoBars` (bandes `[D + 0x10FC]` : `+0` montrées, `+4` en
                // cours, `+8` compteur) `[CRA][code lu]`.
                let bars = &mut self.scene.bars_anim;
                let top_out = self.fades[1].out;
                if bars.is_none() || top_out {
                    // Déjà dans l'état voulu, ou l'écran du haut au noir : aussitôt.
                    if self.scene.bars == on || top_out {
                        self.scene.bars = on;
                        *bars = None;
                        self.advance_vm();
                        return true;
                    }
                    // Sinon l'animation part (le compteur à 0) ; la main est rendue.
                    *bars = Some(0);
                    return false;
                }
                // L'animation : 16 tours à l'allumage (montrées au 10e), 12 au retrait
                // (cachées au premier) ; au bout, la commande passe.
                let (total, switch) = if on { (16, 10) } else { (12, 0) };
                let count = bars.unwrap_or(0);
                if count >= total {
                    *bars = None;
                    self.advance_vm();
                    return true;
                }
                if count == switch {
                    self.scene.bars = on;
                }
                *bars = Some(count + 1);
                false
            }
            Op::Face { actor, toward } => {
                // `AdvScriptCmdActorFace` : rien pour un personnage absent (`+0x61`), comme
                // l'aide invisible `CLEAR` (sinon son animation repart et tire une vitesse)
                // `[CRA][code lu ; CONFIRMÉ EXP-073 : movie7, image 421]`.
                if !self.actors[actor].present {
                    self.advance_vm();
                    return true;
                }
                self.forget_interlocutor(actor);
                let a = &self.actors[actor];
                if a.vel_x != 0 || a.vel_y != 0 {
                    return false;
                }
                let facing = match toward {
                    Toward::Actor(t) => self.facing_toward(actor, t),
                    Toward::Facing(f) => f,
                };
                let a = &mut self.actors[actor];
                a.facing = facing;
                a.facing_plus1 = facing as i8 + 1;
                self.update_walk_anim(actor);
                self.advance_vm();
                true
            }
            Op::Talk {
                speaker,
                text,
                plate,
                portrait,
            } => self.talk(speaker, text, plate, portrait),
            Op::Choice {
                var,
                big,
                answers,
                three,
            } => self.choice(var, big, answers, three),
            Op::Anim {
                actor,
                sequence,
                mode,
                delay,
            } => self.anim(actor, sequence, mode, delay),
            Op::End => {
                let tag = &self.dialog.name_tag;
                let shown = !tag.name.is_empty();
                let req = tag.request;
                if (!shown && !req) || (shown && req) {
                    if !self.dialog.window.closed {
                        self.dialog.draws.slot_closed = true;
                        self.state = 6;
                    } else {
                        self.state = 0;
                        // `AdvScriptReleaseActors` : les côtés des orateurs effacés (`+0x60`),
                        // aucun dernier orateur (`+0x389`), le dernier côté donné à 1 (`+0x38A` :
                        // le prochain orateur entre par la droite) `[CRA][hypothèse vérifiée
                        // EXP-073]` (image 5 158 : l'orateur à droite).
                        for a in &mut self.actors {
                            a.portrait_side = 0;
                        }
                        self.scene.portrait.last = None;
                        self.scene.portrait.side = 1;
                        if let Some((n, facing, mode)) = self.scene.interlocutor.take() {
                            self.actors[n].mode = mode;
                            if self.actors[n].talk_turn == 2 {
                                self.actors[n].facing = facing;
                                self.update_walk_anim(n);
                            }
                        }
                        // Les 8 cases de la pile des appels vidées (`D + 0xC` à `+0x28`) : une
                        // scène finie dans un `Call`, sans `Return` (un combat quitté depuis
                        // l'avant-combat), n'y laisse rien `[CRA][code lu]`.
                        if let Some(p) = self.scene.program.as_mut() {
                            p.vm.calls = [0; 8];
                        }
                        self.advance_vm();
                    }
                } else if !req && shown {
                    self.dialog.name_tag.hide();
                }
                // Le portrait montré sort (glissé).
                self.scene.portrait.leave_at_end();
                // `AdvActorsResumeAnims`.
                for i in 0..self.actors.len() {
                    if self.actors[i].anim_held {
                        self.actors[i].anim_held = false;
                        if let Some(c) = self.chibi_of(i) {
                            c.active = true;
                        }
                    }
                }
                false
            }
            Op::Place {
                actor,
                kind,
                relative,
                x,
                y,
                facing,
            } => {
                self.release_interlocutor(actor);
                self.reset_place(actor, kind, relative, x, y, facing);
                self.advance_vm();
                true
            }
            Op::PartyFormation { code, x, y } => {
                self.formation(code, x, y);
                self.advance_vm();
                true
            }
            Op::PartyFollow {
                actor,
                leader,
                mode,
            } => {
                // `AdvScriptCmdPartyFollow`.
                self.release_interlocutor(actor);
                let go = match leader {
                    None => {
                        // Mode 1 : détaché, une fois pile sur une case.
                        if !self.actors[actor].aligned() {
                            false
                        } else {
                            let old = self.actors[actor].leader;
                            if let Some(l) = self.actors.get_mut(usize::from(old)) {
                                l.follower = 0xFF;
                            }
                            let a = &mut self.actors[actor];
                            a.free = 1;
                            a.leader = 0xFF;
                            a.move_bits = 0;
                            true
                        }
                    }
                    Some(l) => {
                        let a = &mut self.actors[actor];
                        a.free = 0;
                        a.to_target = 0;
                        a.leader = l as u8;
                        self.actors[l].follower = actor as u8;
                        if mode == 2 {
                            self.fall_in(actor);
                        }
                        true
                    }
                };
                // `AdvPartyRecordOrder`, puis la tête du groupe (`+0x110A`).
                self.record_party_order();
                self.scene.party_head = self.party_member_at(self.player, 0).unwrap_or(0xFF);
                if go {
                    self.advance_vm();
                }
                go
            }
            Op::Move {
                actor,
                x,
                y,
                facing,
                speed,
                relative,
            } => {
                self.release_interlocutor(actor);
                let a = &mut self.actors[actor];
                // `AdvActorRouteAddMove` genre 1 : depuis la case du pas d'avant, ou la sienne.
                let (bx, by) = match (relative, a.route.steps.last()) {
                    (false, _) => (0, 0),
                    (true, Some(s)) => (s.x, s.y),
                    (true, None) => (a.x >> 15, a.y >> 15),
                };
                a.route.steps.push(super::RouteStep {
                    x: bx + x,
                    y: by + y,
                    facing,
                    speed,
                    ..Default::default()
                });
                self.advance_vm();
                true
            }
            Op::MoveMarker {
                actor,
                x,
                y,
                facing,
                speed,
                walk,
            } => {
                // `AdvActorRouteAddMove` genres 2 et 3 (`AdvMapFindArrivalWarp` : aucun passage
                // d'arrivée sur cette case, rien n'est ajouté).
                self.release_interlocutor(actor);
                if let Some(w) = self.scene.arrivals.iter().find(|w| w.x == x && w.y == y) {
                    let w = *w;
                    let step = |x, y| super::RouteStep {
                        x,
                        y,
                        facing,
                        speed,
                        ..Default::default()
                    };
                    let goal = if walk {
                        // `MapTableFindNearestWarp` : le passage de la carte le plus proche de la
                        // case (Manhattan, sous 100) ; son recul sert de base.
                        // (Aucun passage à moins de 100 cases : le jeu lirait une adresse
                        // nulle ; ici la base 0. Sans effet : chaque arrivée des 181 cartes en
                        // a un, test `content::every_arrival_has_a_warp_nearby`.)
                        let mut best = (100, 0);
                        for m in &self.warps {
                            let d = (m.y - y).abs() + (m.x - x).abs();
                            if d < best.0 {
                                best = (d, m.reach);
                            }
                        }
                        self.actors[actor].route.steps.push(step(x, y));
                        self.actors[actor].mode = 9;
                        w.points(best.1, true).0
                    } else {
                        // `AdvActorWarp` : posé au premier point (en retrait), tourné vers
                        // l'entrée ; il marchera jusqu'à la case.
                        let (first, second, f) = w.points(w.cross, false);
                        let a = &mut self.actors[actor];
                        a.x = first[0] << 12;
                        a.y = first[1] << 12;
                        self.warp_in_place(actor, f);
                        second
                    };
                    self.update_walk_anim(actor);
                    self.actors[actor]
                        .route
                        .steps
                        .push(step(goal[0] >> 3, goal[1] >> 3));
                }
                self.advance_vm();
                true
            }
            Op::RouteTurn {
                actor,
                facing,
                duration,
                toward,
            } => {
                // `0x0213EFC8` : la case du pas reprend celle du pas d'avant (ou la sienne).
                // (Un personnage à regarder hors du tableau, 0xFF, n'est pas suivi ; le jeu
                // lirait après le tableau. Sans effet : chaque cible est un personnage que le
                // script fait apparaître, test `content::every_turn_toward_an_actor_names_a_spawned_one`.)
                self.release_interlocutor(actor);
                let a = &mut self.actors[actor];
                let (x, y) = a
                    .route
                    .steps
                    .last()
                    .map_or((a.x >> 15, a.y >> 15), |s| (s.x, s.y));
                a.route.steps.push(super::RouteStep {
                    x,
                    y,
                    facing: match (toward, facing) {
                        (Some(_), _) => 4,
                        (None, -1) => 5,
                        (None, f) => f,
                    },
                    speed: 0,
                    turn: Some(duration),
                    toward: toward.unwrap_or(0),
                });
                self.advance_vm();
                true
            }
            Op::Behavior { actor, mode } => {
                let mut token = self.scene.token;
                self.script().delay_ready(Some(0x29), false, 3, &mut token);
                self.scene.token = token;
                self.release_interlocutor(actor);
                if self.actors[actor].mode != 9 {
                    self.actors[actor].mode = mode;
                }
                self.advance_vm();
                true
            }
            Op::WaitIdle { actor, off_screen } => {
                // `AdvScriptCmdActorWaitIdle` de genre 10 (`2A 04 A7`) : le personnage présent
                // passe à son retour au mode 0 ; vu à l'écran puis sorti de l'écran (`+0xDB`),
                // il passe aussi, après l'attente du mode 4 (aucune si la suite est une autre
                // telle attente, `End` ou `Wait`). Un personnage du mode 9 est alors caché.
                let mut go = true;
                if self.actors[actor].present {
                    self.release_interlocutor(actor);
                    let a = &self.actors[actor];
                    let (x, y) = (a.x >> 12, a.y >> 12);
                    let (cx, cy) = (self.camera.x, self.camera.y);
                    let on_screen = cx < x + 16 && x - 16 < cx + 256 && cy < y && y - 32 < cy + 192;
                    let mut gone = false;
                    if on_screen {
                        self.actors[actor].seen = true;
                    } else if off_screen {
                        gone = self.actors[actor].seen;
                    }
                    go = false;
                    if self.actors[actor].mode == 0 || gone {
                        let next = self.peek_command();
                        let code = next.as_ref().map(|c| c[0]);
                        let kind_ten = next
                            .as_ref()
                            .is_some_and(|c| c[0] == 0x2A && c[2] >> 4 == 10);
                        let mut token = self.scene.token;
                        let ready = self.script().delay_ready(code, kind_ten, 4, &mut token);
                        self.scene.token = token;
                        if ready || !gone {
                            go = true;
                            if self.actors[actor].mode == 9 {
                                self.actors[actor].present = false;
                            }
                            self.script().counter = 0;
                        }
                    }
                }
                if go {
                    self.advance_vm();
                }
                go
            }
            Op::Warp {
                actor,
                x,
                y,
                facing,
            } => {
                self.forget_interlocutor(actor);
                let a = &mut self.actors[actor];
                a.mode = 0;
                a.route.step = 0;
                a.route.steps.clear();
                a.route.wait = 0;
                a.move_bits = 0;
                a.present = true;
                a.route.forced = false;
                a.vel_x = 0;
                a.vel_y = 0;
                a.move_order = 0;
                a.x = (x * 8) << 12;
                a.y = (y * 8) << 12;
                self.warp_in_place(actor, facing);
                self.update_walk_anim(actor);
                let a = &mut self.actors[actor];
                a.free = 1;
                a.to_target = 0;
                self.advance_vm();
                true
            }
            Op::Sound { name, fade } => {
                // `ScriptSePlay` : « STOP » arrête les bruitages (`SoundBgmPlayersStopFade(fade)` :
                // les applaudissements du trophée de Midheart) ; sinon le n° commun du nom
                // (`TextSeNameToIndex`), `SoundCommonSePlay(1, n)`, et avec `fade` > 0
                // `CommonSeStop(n, fade)` ; un nom inconnu ne joue rien `[CRA][code lu]`.
                use crate::sound::SoundRequest;
                if name == "STOP" {
                    self.sounds.push(SoundRequest::EffectsStopFade(fade));
                } else if let Some(n) = se_index(&name) {
                    self.sounds.push(SoundRequest::Screen(n));
                    if fade > 0 {
                        self.sounds.push(SoundRequest::ScreenStop { n, fade });
                    }
                }
                self.script().counter = 0;
                self.advance_vm();
                true
            }
            Op::Bgm { mode, seq } => {
                let seq = seq.unwrap_or(self.scene.map_music);
                // `AdvScriptCmdBgm` : mode 3, seulement rangée (variables 0x1D = 1, 0x1E) ;
                // sinon la musique arrêtée (−1) ou jouée (jeu de sons 2), le drapeau `D + 0x2FD`
                // (1 ou 0 selon les modes 1 et 2), la séquence `D + 0x300`. La commande rend
                // `D + 0x10D4` == 1 : le fondu du haut (`fade_b`) est une sortie ; sinon, la main
                // est rendue pour ce tour (la commande déjà passée).
                if mode == 3 {
                    self.scene.vars[0x1D] = 1;
                    self.scene.vars[0x1E] = seq;
                } else {
                    // « STOP » : `SoundBgmStop` `[CRA][CONFIRMÉ EXP-073 : relevé du son du jour
                    // 1, image 2 082]`.
                    // (Un nom inconnu, −1, arrête la musique comme « STOP », sans le
                    // `SoundSetLoad(2)` que le jeu fait avant `SoundBgmPlay(−1)`. Sans effet :
                    // les scripts ne nomment que des musiques connues, test
                    // `content::every_script_music_is_known`.)
                    if seq < 0 {
                        self.sounds.push(crate::sound::SoundRequest::Music(
                            crate::sound::Music::Stop { fade: 0 },
                        ));
                    } else {
                        self.sounds.push(crate::sound::SoundRequest::SetLoad(2));
                        self.sounds.push(crate::sound::SoundRequest::Bgm(seq));
                    }
                    match mode {
                        1 => self.scene.music_flag = 1,
                        2 => self.scene.music_flag = 0,
                        _ => {}
                    }
                    // Pendant les événements automatiques du chargement (`D + 0x1C4`) : 1 → 3,
                    // 0 → 2 `[CRA][code lu ; CONFIRMÉ : relevé tobe21_yes, la partie écrite]`.
                    if self.scene.auto_events && self.scene.music_flag < 2 {
                        self.scene.music_flag += 2;
                    }
                    self.scene.music_seq = seq;
                }
                self.script().counter = 0;
                self.advance_vm();
                self.fades[1].out
            }
            Op::Wait(n) => {
                let s = self.script();
                if s.counter < n {
                    s.counter += 2;
                    false
                } else {
                    s.counter = 0;
                    self.advance_vm();
                    true
                }
            }
            // Une mission (`AdvScriptCmdSubjectBattle`, mode 0) : ni attente du portrait, ni
            // musique empilée ; l'état du jeu passe à 0x15 et le script s'arrête là
            // `[CRA][code lu ; CONFIRMÉ EXP-073 : relevés mis_*]`.
            Op::Battle(battle) if battle.mission.is_some() => {
                self.script().battle = Some(battle);
                self.advance_vm();
                self.leaving = Some(super::MISSION);
                false
            }
            Op::Battle(battle) => {
                // `AdvScriptCmdBattleStart` attend la fin d'une demande de portrait.
                let p = &self.scene.portrait;
                if p.busy || p.mouth_pending {
                    return false;
                }
                // Un portrait montré : l'annonce du combat sur la carte (état 0x23), la carte
                // assombrie jusqu'au noir ; sinon l'état du jeu `0x020CEC0C` = 1 (le combat) :
                // la carte part en fondu, et le directeur ne joue plus ses états pendant un
                // fondu (le script s'arrête là).
                let shown = p.shown;
                // La musique de la carte empilée (`SoundBgmStatePush`), avant l'annonce
                // `[CRA][code lu ; CONFIRMÉ EXP-073 : relevé du son du jour 1, image 33 445]`.
                self.sounds.push(crate::sound::SoundRequest::BgmPush);
                self.script().battle = Some(battle);
                self.advance_vm();
                self.dialog.save_step = super::step::NONE;
                if shown {
                    self.state = 0x23;
                    self.scene.portrait.darken.ask(true, true);
                } else {
                    self.leaving = Some(super::BATTLE);
                }
                false
            }
            Op::Mosaic { to, length, wait } => {
                let go = self.scene.mosaic.command(to, length, wait);
                if go {
                    self.advance_vm();
                }
                go
            }
            Op::PalFade {
                group,
                mode,
                target,
                duration,
                wait,
            } => {
                let go = self
                    .scene
                    .pal_fades
                    .command(group, mode, target, duration, wait);
                if go {
                    self.advance_vm();
                }
                go
            }
            Op::BgScrollStop => {
                // Masque 0x7F : la secousse du texte comme le tangage.
                self.scene.bg_scroll.reset();
                self.scene.map_scroll.reset();
                self.advance_vm();
                true
            }
            Op::BgScrollSway { frames } => {
                self.scene.scroll_kept = Some(frames);
                self.scene
                    .map_scroll
                    .preset(&super::bg_scroll::SWAY, frames);
                self.advance_vm();
                true
            }
            Op::BgScrollLoop => {
                // Le premier trajet actif (le n° 0, la secousse, avant le n° 1), s'il n'est pas
                // encore parti : tous en boucle et en route.
                let s = &mut self.scene;
                let first = if s.bg_scroll.active {
                    Some(&s.bg_scroll)
                } else {
                    s.map_scroll.active.then_some(&s.map_scroll)
                };
                if first.is_some_and(|p| p.fresh()) {
                    s.bg_scroll.run(true);
                    s.map_scroll.run(true);
                }
                self.advance_vm();
                true
            }
            Op::Fade { kind, length } => {
                // `AdvScriptCmdScreenFade` : le fondu de l'écran du haut ; durée 1 à 5 : 8, 16,
                // 20, 30 ou 60 tours, sinon la durée elle-même.
                // Un fondu lancé rend 0 : la commande suivante attend le tour d'après sa fin (le
                // directeur ne joue pas ses états pendant un fondu).
                let out = kind >= 2;
                let white = kind == 1 || kind == 3;
                // Une sortie remet la variable 0x1A à 0 ; la durée 0 ne lance rien et lève
                // `no_entry_fade` (`D + 0xE40`).
                if out && let Some(v) = self.scene.vars.get_mut(0x1A) {
                    *v = 0;
                }
                self.scene.no_entry_fade = length == 0;
                let mut started = false;
                if length != 0 && !self.fades[1].active {
                    let tours = match length {
                        1..=5 => [8, 16, 20, 30, 60][usize::from(length) - 1],
                        n => i32::from(n),
                    };
                    started = self.fades[1].start(out, white, 0x10000 / tours);
                }
                self.advance_vm();
                !started
            }
            Op::PartGive { genre, name, count } => self.part_give(genre, name, count),
            Op::DirtSet { level } => self.dirt_set(level),
            Op::PortraitShow { actor, portrait } => {
                // `AdvPortraitPrepareSpeaker` et `AdvPortraitRequest`, quand aucun portrait n'est
                // en cours ni en attente (`D + 0x382`, `D + 0x384`) ; la commande rend 0.
                let p = &self.scene.portrait;
                if !p.busy && !p.mouth_pending {
                    let mut side = self.actors[actor].portrait_side;
                    let p = &mut self.scene.portrait;
                    let (mode, name) = p.prepare(actor, &mut side, portrait.as_ref());
                    p.request(&name.unwrap_or_default(), mode);
                    self.actors[actor].portrait_side = side;
                    self.advance_vm();
                }
                false
            }
            Op::SeaScroll { on } => {
                self.scene.sea_auto = on;
                self.advance_vm();
                true
            }
            Op::SetSolid { actor, solid } => {
                // Seulement s'il est présent sur la carte (`+0x61`).
                if let Some(a) = self.actors.get_mut(actor).filter(|a| a.present) {
                    a.solid = solid;
                }
                self.advance_vm();
                true
            }
            Op::PartTake { genre, name, count } => {
                self.scene.add_parts(genre, name, -count);
                self.advance_vm();
                true
            }
            Op::Spawn { n, name, mask } => self.spawn(n, name, mask),
            Op::SetPlayer { actor } => {
                self.player = actor;
                self.scene.party_head = self.party_member_at(actor, 0).unwrap_or(0xFF);
                self.advance_vm();
                true
            }
            Op::CameraFocus { actor, cell } => {
                // `AdvScriptCmdCameraFocus` : le parcours vidé ; un personnage : suivi, le
                // centre sur lui ; une case : le centre posé là ; sinon (ou 0xFF) : plus de suivi,
                // le centre gardé.
                let pan = &mut self.scene.pan;
                pan.clear();
                pan.last_actor = None;
                pan.free = true;
                if let Some(c) = cell {
                    pan.center = c;
                } else if let Some(a) = actor {
                    pan.free = false;
                    pan.center = (self.actors[a].x, self.actors[a].y);
                    self.followed = a;
                }
                self.advance_vm();
                true
            }
            Op::PanPoint {
                actor,
                cell,
                last,
                speed,
            } => {
                let (x, y) = if last {
                    self.scene.pan.last_point()
                } else if let Some(c) = cell {
                    c
                } else if let Some(a) = actor {
                    (self.actors[a].x, self.actors[a].y)
                } else {
                    self.scene.pan.center
                };
                let pan = &mut self.scene.pan;
                pan.last_actor = if last || cell.is_some() { None } else { actor };
                pan.points.push(super::PanPoint {
                    x,
                    y,
                    pause: 0,
                    speed,
                });
                self.advance_vm();
                true
            }
            Op::WindowRect {
                vars,
                cells,
                tours,
                wait,
            } => {
                // `AdvScriptCmdWindowRect` : rien tant que l'animation court ; sinon les bords
                // (des cases depuis le coin de la vue, ou des pixels), bornés à l'écran et
                // rangés ; un autre rectangle, ou sans attente : l'animation part ; la variable
                // 0x1A dit si la fenêtre est fermée (moins de 2 px).
                if self.scene.win_rect.active {
                    return false;
                }
                let v = |n: i32| {
                    usize::try_from(n)
                        .ok()
                        .and_then(|n| self.scene.vars.get(n))
                        .copied()
                        .unwrap_or(0)
                };
                let mut r = vars.map(v);
                if cells {
                    let (cx, cy) = (self.camera.x, self.camera.y);
                    r = [cx + r[0] * 8, cy + r[1] * 8, cx + r[2] * 8, cy + r[3] * 8];
                }
                r[0] = r[0].clamp(0, 0xFF);
                r[2] = r[2].clamp(0, 0xFF);
                r[1] = r[1].clamp(0, 0xC0);
                r[3] = r[3].clamp(0, 0xC0);
                if r[2] < r[0] {
                    r.swap(0, 2);
                }
                if r[3] < r[1] {
                    r.swap(1, 3);
                }
                let same = r == self.scene.win_rect.pixels();
                let go = if !same || !wait {
                    self.scene.win_rect.start(tours, r);
                    !wait
                } else {
                    if r == [0, 0, 0xFF, 0xBF] {
                        self.scene.token = 0;
                    }
                    true
                };
                let closed = (r[0] - r[2]).abs() < 2 || (r[1] - r[3]).abs() < 2;
                if let Some(x) = self.scene.vars.get_mut(0x1A) {
                    *x = i32::from(closed);
                }
                if go {
                    self.advance_vm();
                }
                go
            }
            Op::SetDay { day } => {
                // `AdvScriptCmdSetDay` : le jour (0 : le suivant), la variable 6, la musique de
                // la carte permise (`D + 0x2FD` = 0), l'état 0x1B ; la commande n'avance pas
                // (la scène est rechargée). Puis la sortie en fondu de l'écran du haut.
                let current = self.scene.vars.get(6).copied().unwrap_or(0);
                let day = if day == 0 { current + 1 } else { day };
                self.scene.day = day as u16;
                if let Some(v) = self.scene.vars.get_mut(6) {
                    *v = day;
                }
                self.scene.music_flag = 0;
                self.state = 0x1B;
                self.fades[1].start(true, false, crate::fade::STEP_EIGHTH);
                false
            }
            Op::ChangeMap { name } => {
                // `AdvScriptCmdChangeMap` : la carte visée, aucun passage franchi, la variable 9
                // reprend la 7, l'état 0x19 ; le script s'arrête là (la commande n'avance pas).
                // Puis `AdvDirectorScriptState` lance la sortie en fondu de l'écran du haut.
                self.record_party_order();
                self.named_map = Some(name);
                self.crossed = None;
                if let Some(&v) = self.scene.vars.get(7)
                    && let Some(nine) = self.scene.vars.get_mut(9)
                {
                    *nine = v;
                }
                self.state = 0x19;
                self.fades[1].start(true, false, crate::fade::STEP_EIGHTH);
                self.bgm_stop_if_changed();
                false
            }
            Op::PlayMovie { n } => {
                // `AdvScriptCmdPlayMovie` : l'écran du haut au noir (fondu au repos en sortie)
                // et un premier appel déjà compté (`D + 0x2D8`), ou aucune sortie : l'état du jeu
                // 0xD + n, la carte s'éteint ; sinon le compteur monte. Rend toujours 0.
                let f = self.fades[1];
                let counter = self.script().counter;
                if (!f.active && f.out && counter != 0) || !f.out {
                    self.script().counter = 0;
                    self.advance_vm();
                    self.dialog.save_step = super::step::NONE;
                    self.leaving = Some(0xD + n);
                } else {
                    self.script().counter += 1;
                }
                false
            }
            Op::ShopOpen { genre, name } => {
                // `AdvScriptCmdShopOpen` : le genre et la fiche rangés, l'état du jeu 6 (la carte
                // s'éteint), la commande avance ; rend 0.
                self.scene.shop = Some((genre, name));
                self.advance_vm();
                self.leaving = Some(super::SHOP);
                false
            }
            Op::BrushBattle(request) => {
                // `AdvScriptCmdBrushBattle` : la demande retenue, l'état du jeu `0x2E` (la carte
                // s'éteint), la commande avance ; rend 0 `[CRA][code lu]`.
                self.scene.brush = Some(request);
                self.advance_vm();
                self.leaving = Some(super::BRUSH);
                false
            }
            Op::ArcadeRun { var } => {
                // `AdvScriptCmdArcadeRun` : la variable du résultat retenue, l'état du jeu `0xC`
                // (la carte s'éteint), la commande avance ; rend 0 `[CRA][code lu]`.
                self.scene.arcade = Some(var);
                self.advance_vm();
                self.leaving = Some(super::ARCADE);
                false
            }
            Op::SurvivalBattle(request) => {
                // `AdvScriptCmdSurvivalBattle` : les trois variables retenues, l'état du jeu
                // `0x30` (la carte s'éteint), la commande avance ; rend 0 `[CRA][code lu]`.
                self.scene.survive = Some(request);
                self.advance_vm();
                self.leaving = Some(super::SURVIVE);
                false
            }
            Op::KioskBattle => {
                // `StartRequest11` : l'état du jeu `0x2F` (la carte s'éteint), la commande
                // avance ; rend 0 `[CRA][code lu ; CONFIRMÉ EXP-073 : juge kiosk_flow]`.
                self.advance_vm();
                self.leaving = Some(super::KIOSK);
                false
            }
            Op::PanPause { pause } => {
                let pan = &mut self.scene.pan;
                let (x, y) = pan.last_point();
                pan.points.push(super::PanPoint {
                    x,
                    y,
                    pause,
                    speed: 0,
                });
                self.advance_vm();
                true
            }
            Op::PanRun { wait } => {
                // `AdvScriptCmdCameraPanRun` : lancé (la caméra ne suit plus) ; avec `wait`, la
                // commande attend la fin, puis la caméra suit le personnage du dernier point.
                let pan = &mut self.scene.pan;
                pan.running = true;
                pan.free = true;
                if !wait {
                    self.advance_vm();
                    return true;
                }
                if pan.index < pan.points.len() {
                    return false;
                }
                if let Some(a) = pan.last_actor.take() {
                    pan.free = false;
                    self.followed = a;
                }
                pan.clear();
                self.script().counter = 0;
                self.advance_vm();
                true
            }
            Op::WarpArrival { actor } => self.warp_arrival(actor),
            Op::TalkTurn { actor, mode } => self.talk_turn(actor, mode),
            Op::DoorForce { door, mode } => self.door_force(door, mode),
            Op::CellObjSet {
                cell,
                kind,
                page,
                target,
            } => self.cell_obj_set(cell, kind, page, target),
            Op::Show { actor, present } => {
                self.forget_interlocutor(actor);
                self.actors[actor].present = present;
                self.actors[actor].to_target = 0;
                self.advance_vm();
                true
            }
        }
    }

    /// La fin de la liste d'une question (`AdvMsgMenuChoiceStep`, la liste fermée) : la réponse
    /// écrite dans sa variable ; une réplique ou une question qui suit est prise tout de suite,
    /// sinon le portrait sort (le second passage ferme la fenêtre).
    pub(super) fn choice_closed(&mut self) {
        let Some(var) = self.scene.script.as_mut().and_then(|s| s.choice_var.take()) else {
            return;
        };
        let answer = self.dialog.save_step;
        if let Some(mut c) = self.ctx() {
            c.world.set_var(var, answer);
        }
        if keeps_window(self.peek_code()) {
            self.script().second_pass = false;
            self.advance_vm();
        } else {
            self.scene.portrait.request("SAKI", 8);
        }
    }

    /// `AdvDirectorBattleIntroState` (état 0x23), la logique : l'assombrissement fini, la musique
    /// coupée, puis le son de l'annonce ; le compteur monte de 2 par tour ; à 186 l'écran du
    /// haut part en fondu vers le blanc ; ce fondu fini, le combat (`0x020CEC0C` = 1).
    // Les dessins (décor, mélanges, défilements, zoom du fond 3, sprites) : le client
    // (`hadron_client::map_dive`, EXP-073 d3).
    pub(super) fn battle_intro_state(&mut self) {
        if self.scene.portrait.darken.request {
            return;
        }
        match self.scene.battle_intro {
            0 => {
                // `SoundBgmStop(0xF)` `[CRA][code lu ; CONFIRMÉ EXP-073 : relevé du son du jour
                // 1, images 33 481 et 48 276]`.
                self.sounds.push(crate::sound::SoundRequest::Music(
                    crate::sound::Music::Stop { fade: 15 },
                ));
                self.scene.battle_intro = 1;
            }
            1 => {
                // Le son de l'annonce : `SoundCuePlay(10, 1, 0x1E)` (même relevé, images
                // 33 483 et 48 278).
                self.sounds.push(crate::sound::SoundRequest::Cue {
                    mode: 10,
                    arc: 1,
                    index: 0x1E,
                });
                // Les 60 particules remises à zéro, champ par champ (le reste garde l'annonce
                // d'avant).
                self.scene.portrait.behind = true;
                self.scene.sparks.resize(60, Spark::default());
                self.scene.sparks.iter_mut().for_each(Spark::reset);
                self.scene.battle_intro = 2;
            }
            n => {
                for spark in &mut self.scene.sparks {
                    spark.step();
                }
                // Une particule de plus tous les 4 (de 4 à 0x4C), dans la première des 20
                // premières places libres.
                if 1 < n && n < 0x50 && n % 4 == 0 {
                    let rand = &mut self.rand;
                    if let Some(s) = self
                        .scene
                        .sparks
                        .iter_mut()
                        .take(0x14)
                        .find(|s| s.state == 0)
                    {
                        s.spawn(rand);
                    }
                }
                let f = self.fades[1];
                // Hors des plages des dessins (0x14, 0x32, 0x50, 0xAE), le combat part dès
                // l'écran du haut éteint.
                let drawing = (0x14..0x24).contains(&n)
                    || (0x32..0x41).contains(&n)
                    || (0x50..0x58).contains(&n)
                    || (0xAE..0xBA).contains(&n);
                if (0xBA..0xBC).contains(&n) {
                    self.fades[1].start(true, true, crate::fade::STEP_EIGHTH);
                } else if !drawing && f.out && !f.active {
                    // Le combat demandé, et `SoundSetLoad(2)` à chaque tour d'ici au départ.
                    self.sounds.push(crate::sound::SoundRequest::SetLoad(2));
                    self.leaving = Some(super::BATTLE);
                    return;
                }
                self.scene.battle_intro += 2;
            }
        }
    }

    /// `AdvActorResetPlace` : le trajet et les modes effacés, montré, libre, solide sauf le genre
    /// 6, posé en cases (absolu ou relatif), tourné (sauf −1).
    pub(super) fn reset_place(
        &mut self,
        actor: usize,
        kind: u8,
        relative: bool,
        x: i32,
        y: i32,
        facing: i32,
    ) {
        let a = &mut self.actors[actor];
        a.mode = 0;
        a.route = super::Route::default();
        a.seen = false;
        a.present = true;
        a.free = 1;
        a.to_target = 0;
        a.solid = kind != 6;
        if relative {
            a.x += x * 0x8000;
            a.y += y * 0x8000;
        } else {
            a.x = x << 15;
            a.y = y << 15;
        }
        if facing != -1 {
            a.facing = facing;
            a.facing_plus1 = facing as i8 + 1;
            self.update_walk_anim(actor);
        }
    }

    /// `AdvActorsLinkFollowers`, puis `AdvPartyMemberAt(i, n)` : la tête du groupe de `i` (en
    /// remontant les meneurs), puis `n` crans de suiveurs ; `None` au-delà.
    pub(super) fn party_member_at(&mut self, i: usize, n: usize) -> Option<usize> {
        for k in 0..self.actors.len() {
            let a = &self.actors[k];
            if !a.name.is_empty() && a.leader != 0xFF {
                let l = usize::from(a.leader);
                if let Some(l) = self.actors.get_mut(l) {
                    l.follower = k as u8;
                }
            }
        }
        let mut head = i;
        while let Some(l) = self
            .actors
            .get(head)
            .map(|a| a.leader)
            .filter(|&l| l != 0xFF)
        {
            head = usize::from(l);
        }
        let mut at = head;
        for _ in 0..n {
            at = usize::from(self.actors.get(at)?.follower);
            if at == 0xFF {
                return None;
            }
        }
        Some(at)
    }

    /// `AdvPartyRecordOrder` : la tête du groupe du joueur (rangée en `+0x110A`), puis ses
    /// suiveurs (tant que chacun suit bien le précédent), en n° de script (`+0x1D0` inversé).
    pub(super) fn record_party_order(&mut self) {
        self.scene.party_order.clear();
        if self.actors.is_empty() {
            return;
        }
        let Some(head) = self.party_member_at(self.player, 0) else {
            return;
        };
        self.scene.party_head = head;
        let script_of = |i: usize, table: &[u8; 256]| -> u8 {
            (0..0x3C)
                .find(|&n| usize::from(table[n]) == i)
                .map_or(0, |n| n as u8)
        };
        let Some(table) = self.scene.program.as_ref().map(|p| p.actors) else {
            return;
        };
        self.scene.party_order.push(script_of(head, &table));
        let mut at = head;
        for _ in 0..9 {
            let f = self.actors[at].follower;
            if f == 0xFF || self.actors.get(usize::from(f)).map(|a| a.leader) != Some(at as u8) {
                break;
            }
            at = usize::from(f);
            self.scene.party_order.push(script_of(at, &table));
        }
    }

    /// `0x02143B90` pour une formation (`code` 1 à 0x14) autour de la case (`bx`, `by`) : la
    /// direction (imposée par le code, sinon l'orientation de la tête), la distance (4 pour 1 à
    /// 5, 7 pour 6 à 10, 0 pour 11 à 15, −1 pour 16 à 20) ; chaque membre, de la tête à son
    /// dernier suiveur, reçoit sa place des tables de l'overlay (`0x02156D4C` à `0x02156DC8`,
    /// selon la taille du groupe), tournée selon la direction ; il est posé (non solide),
    /// marche jusqu'à sa place, s'y tourne (la direction, ou pour 11 à 20 son orientation de la
    /// table tournée), puis passe au mode 7 `[CRA][code lu]`.
    fn formation(&mut self, code: i32, bx: i32, by: i32) {
        // Les places (x, y en cases) et orientations des membres, pour 1, 2 et 3 membres.
        const PLACES: [&[(i32, i32)]; 3] =
            [&[(0, 0)], &[(-2, 0), (2, 0)], &[(0, 0), (-2, 3), (2, 3)]];
        const FACINGS: [&[i32]; 3] = [&[3], &[2, 1], &[0, 2, 1]];
        const TURNS: [i32; 8] = [0, 2, 3, 1, 0, 2, 3, 1];
        let Some(head) = self.party_member_at(self.player, 0) else {
            return;
        };
        let mut size = 0;
        let mut at = head;
        while size < 10 {
            let f = self.actors[at].follower;
            if f == 0xFF {
                break;
            }
            if size > 2 {
                size = 2;
                break;
            }
            size += 1;
            at = usize::from(f);
        }
        // (Un groupe de 4 tomberait hors des tables du jeu, qui y lirait la pile ; rangé ici
        // comme un groupe de 3. Sans effet : `PartyFormation` n'a que deux emplois, aucun avec
        // quatre membres `[CRA][balayage des scripts, M6-c0]`.)
        let size = size.min(2);
        let forced = match code {
            2 | 7 | 12 | 17 => 0,
            3 | 8 | 13 | 18 => 3,
            4 | 9 | 14 | 19 => 2,
            5 | 10 | 15 | 20 => 1,
            _ => -1,
        };
        let dist = match code {
            1..=5 => 4,
            6..=10 => 7,
            16..=20 => -1,
            _ => 0,
        };
        let turned = code >= 11;
        let dir = if forced == -1 {
            self.actors[head].facing
        } else {
            forced
        };
        let (ox, oy) = match dir {
            0 => (0, -dist),
            1 => (dist, 0),
            2 => (-dist, 0),
            _ => (0, dist),
        };
        let mut member = head;
        for k in 0..=size {
            let (x, y) = PLACES[size][k];
            let (x, y) = match dir {
                0 => (-x, -y),
                1 => (y, -x),
                2 => (-y, x),
                _ => (x, y),
            };
            let (tx, ty) = (x + ox + bx, y + oy + by);
            let a = &self.actors[member];
            let (ax, ay) = (a.x >> 15, a.y >> 15);
            let turn = if self.scene.vars.get(0x1F).copied().unwrap_or(0) != 0 {
                -1
            } else if dir == 0 || dir == 3 {
                match (tx == ax, (ty - ay).signum()) {
                    (true, _) | (_, 0) => -1,
                    (_, 1) => 0,
                    _ => 3,
                }
            } else {
                match (ty == ay, (tx - ax).signum()) {
                    (true, _) | (_, 0) => -1,
                    (_, 1) => 2,
                    _ => 1,
                }
            };
            let facing = if turned {
                let at = (0..4).find(|&i| TURNS[i] == FACINGS[size][k]).unwrap_or(4);
                let shift = match dir {
                    0 => 2,
                    1 => 1,
                    2 => 3,
                    _ => 0,
                };
                TURNS.get(at + shift).copied().unwrap_or(dir)
            } else {
                dir
            };
            self.reset_place(member, 6, true, 0, 0, turn);
            let a = &mut self.actors[member];
            a.route.steps.push(super::RouteStep {
                x: tx,
                y: ty,
                facing: 5,
                speed: 0x100 << 5,
                ..Default::default()
            });
            a.route.steps.push(super::RouteStep {
                x: tx,
                y: ty,
                facing: if facing == -1 { 5 } else { facing },
                speed: 0,
                turn: Some(1),
                toward: 0,
            });
            self.forget_interlocutor(member);
            if self.actors[member].mode != 9 {
                self.actors[member].mode = 7;
            }
            let f = self.actors[member].follower;
            if f == 0xFF {
                break;
            }
            member = usize::from(f);
        }
    }

    /// `0x02143B90` en formation 0 (`PartyFollow` mode 2) : le suiveur posé (non solide), qui
    /// marche jusqu'à 3 cases × son rang derrière la tête du groupe (selon l'orientation de la
    /// tête), se tourne vers elle, puis passe au mode 7.
    fn fall_in(&mut self, actor: usize) {
        let Some(head) = self.party_member_at(actor, 0) else {
            return;
        };
        let mut rank = 0;
        let mut k = head;
        while rank <= 9 {
            let f = usize::from(self.actors[k].follower);
            if f == actor {
                rank += 1;
                break;
            }
            if f == 0xFF {
                break;
            }
            rank += 1;
            k = f;
        }
        let h = &self.actors[head];
        let facing = h.facing;
        let (mut tx, mut ty) = (h.x >> 15, h.y >> 15);
        match facing {
            0 => ty -= 3 * rank,
            1 => tx += 3 * rank,
            2 => tx -= 3 * rank,
            3 => ty += 3 * rank,
            _ => {}
        }
        let a = &self.actors[actor];
        let (ax, ay) = (a.x >> 15, a.y >> 15);
        let (dx, dy) = (tx - ax, ty - ay);
        // Tourné dans le sens de sa marche, sauf variable 0x1F levée.
        let turn = if self.scene.vars.get(0x1F).copied().unwrap_or(0) != 0 {
            -1
        } else if facing == 0 || facing == 3 {
            match (tx == ax, dy.signum()) {
                (true, _) | (_, 0) => -1,
                (_, 1) => 0,
                _ => 3,
            }
        } else {
            match (ty == ay, dx.signum()) {
                (true, _) | (_, 0) => -1,
                (_, 1) => 2,
                _ => 1,
            }
        };
        if actor == head {
            return;
        }
        self.reset_place(actor, 6, true, 0, 0, turn);
        let a = &mut self.actors[actor];
        a.route.steps.push(super::RouteStep {
            x: tx,
            y: ty,
            facing: 5,
            speed: 0x100 << 5,
            ..Default::default()
        });
        a.route.steps.push(super::RouteStep {
            x: tx,
            y: ty,
            facing: 4,
            speed: 0,
            turn: Some(1),
            toward: head,
        });
        // `AdvActorSetBehavior(7)`.
        self.forget_interlocutor(actor);
        if self.actors[actor].mode != 9 {
            self.actors[actor].mode = 7;
        }
    }

    /// `AdvScriptCmdTalk` (0x1A).
    fn talk(
        &mut self,
        speaker: usize,
        text: Vec<char>,
        plate: String,
        portrait: Option<super::PortraitKey>,
    ) -> bool {
        if !self.script().second_pass {
            let prev = self.last_code();
            let mut token = self.scene.token;
            let ready = self.script().delay_ready(prev, false, 1, &mut token)
                && self.script().delay_ready(Some(0x1A), false, 2, &mut token);
            self.scene.token = token;
            if !ready {
                return false;
            }
            // Le portrait (aucune demande en cours) : un autre que celui à l'écran est demandé,
            // et la fenêtre attend ; aucun : celui à l'écran sort.
            let mut wait = false;
            if !self.scene.portrait.busy {
                if self.scene.portrait.mouth_pending {
                    wait = true;
                } else {
                    let p = &mut self.scene.portrait;
                    match p.file_name(speaker, portrait.as_ref()) {
                        None => {
                            p.request("", 8);
                        }
                        Some(name) if name != p.name => {
                            wait = true;
                            let mut side = self.actors[speaker].portrait_side;
                            let (mode, name) = p.prepare(speaker, &mut side, portrait.as_ref());
                            self.actors[speaker].portrait_side = side;
                            p.request(&name.unwrap_or_default(), mode);
                        }
                        Some(_) => {}
                    }
                    // L'orateur repart de la première page de sa séquence, figé (sauf 0xC à
                    // 0xE).
                    if let Some(c) = self.chibi_of(speaker)
                        && !(12..=14).contains(&c.sequence)
                    {
                        let seq = c.sequence as i32;
                        c.restart(seq);
                        c.active = false;
                    }
                }
            }
            if !wait {
                // `AdvScriptGetSpeakerName` : la plaque est celle de l'orateur de la commande de
                // texte courante, dès l'ouverture de la fenêtre (état 5).
                self.script().plate = plate.clone();
                if self.dialog.window.closed {
                    // La fenêtre fermée a emporté sa page.
                    self.script().carried.clear();
                    self.script().fresh_window = true;
                    // La fenêtre attend que le portrait ait presque fini d'entrer.
                    let p = &self.scene.portrait;
                    if !p.busy || p.counter > 13 {
                        self.state = 5;
                    }
                } else {
                    self.dialog.name_tag.show(&plate);
                    let question = matches!(self.peek_code(), Some(0x1C | 0x1D));
                    let s = self.script();
                    let mut typer = Typer::new(super::scene::with_end_wait(text, question));
                    typer.carried = std::mem::take(&mut s.carried);
                    // La page continuée n'est pas effacée, ni celle d'une fenêtre qui vient de
                    // s'ouvrir `[CRA][CONFIRMÉ EXP-073 : sonde, images 27 825 et 51 812]`.
                    let fresh = std::mem::take(&mut s.fresh_window);
                    typer.page_reset_pending = typer.carried.is_empty() && !fresh;
                    s.typer = Some(typer);
                    s.speaker = Some(speaker);
                    s.counter = 0;
                    self.state = 7;
                    self.dialog.talk_windows = true;
                    self.scene.win_rect.written = false;
                    // `TextCurSetCursorAnimSeq(1)`.
                    self.dialog.draws.cursor_seq = Some(1);
                }
            }
            return false;
        }
        // Le second passage : une commande qui n'est ni une réplique ni une question ferme la
        // fenêtre ; une réplique aussi, d'un autre orateur, si l'un des deux n'a pas de
        // portrait.
        let next = self.peek_code();
        let mut close = !matches!(next, Some(0x1A | 0x19 | 0x17 | 0x16 | 0x1D | 0x1C));
        if next == Some(0x1A)
            && let Some((other, key)) = self.peek_talk()
        {
            let p = &self.scene.portrait;
            close = other != speaker
                && (p.file_name(other, key.as_ref()).is_none()
                    || p.file_name(speaker, portrait.as_ref()).is_none());
        }
        let go = !close || self.close_window();
        if go {
            let mut token = self.scene.token;
            let ready = self.script().delay_ready(next, false, 0, &mut token);
            self.scene.token = token;
            if ready {
                let s = self.script();
                s.counter = 0;
                s.second_pass = false;
                self.advance_vm();
                if let Some(c) = self.chibi_of(speaker) {
                    c.active = true;
                }
                return true;
            }
        }
        false
    }

    fn choice(&mut self, var: i32, big: bool, answers: [Option<String>; 3], three: bool) -> bool {
        if !self.script().second_pass {
            if self.dialog.window.closed {
                self.state = 5;
                return false;
            }
            self.state = self.dialog.open_script_choice(big, answers, three);
            // La liste de la question remplace la page (`TextBoxResetCurrent`) : la réplique
            // suivante repart d'une page neuve `[CRA][hypothèse vérifiée EXP-073]` (image 7 666).
            self.script().carried.clear();
            self.script().second_pass = true;
            self.script().choice_var = Some(var);
            return false;
        }
        let answer = self.dialog.save_step;
        if let Some(mut c) = self.ctx() {
            c.world.set_var(var, answer);
        }
        let go = keeps_window(self.peek_code()) || self.close_window();
        if go {
            self.script().second_pass = false;
            self.advance_vm();
        }
        go
    }

    /// `AdvScriptCmdPartDirt` (0x39) mode 1, « ALL » : les niveaux posés (le client les écrit
    /// dans la partie), le score à 0, la commande passée ; la pièce équipée étant touchée,
    /// l'écran du bas s'éteint et se rallume sur le Robo (état 0x24, `+0x1114` = 0). Rend 0.
    /// Pendant les événements du chargement (`D + 0x1C4`), sans annonce : rend 1.
    fn dirt_set(&mut self, level: i32) -> bool {
        self.scene.dirt_sets.push(level);
        self.scene.dirt = 0;
        self.advance_vm();
        if self.scene.auto_events {
            return true;
        }
        self.fades[0].start(true, false, crate::fade::STEP_EIGHTH);
        self.scene.part_get.next = None;
        self.scene.part_get.step = 1;
        self.state = 0x24;
        false
    }

    /// `AdvScriptCmdPartGive` (0x31) mode 0 : au premier appel, l'écran du bas s'éteint vers la
    /// fiche de la pièce (état 0x24) ; rappelé quand elle est montrée, il attend A ou B (le
    /// message finit par `" \bW "`, écrit d'un coup) ; alors l'écran s'éteint vers la vue du
    /// Robo, la pièce est donnée, et le script passe à la suite. Rend toujours 0.
    fn part_give(&mut self, genre: u32, name: String, count: i32) -> bool {
        // Pendant les événements du chargement (`D + 0x1C4`) : donnée sans rien montrer.
        if self.scene.auto_events {
            self.scene.add_parts(genre, name, count);
            self.advance_vm();
            return true;
        }
        match self.scene.part_get.step {
            0 => {
                self.fades[0].start(true, false, crate::fade::STEP_EIGHTH);
                self.scene.part_get.next = Some((genre, name));
                self.scene.part_get.step = 1;
                self.state = 0x24;
            }
            2 if self.pad.pressed & (keys::A | keys::B) != 0 => {
                self.fades[0].start(true, false, crate::fade::STEP_EIGHTH);
                // Un autre `PartGive` de mode 0 qui suit : sa fiche vient aussitôt, sans retour
                // à la carte (`+0x1114` = 1, `+0x1118`, `+0x111C`).
                self.scene.part_get.next = self.peek_part_give();
                self.scene.part_get.step = 1;
                // La petite fenêtre du haut repart par la gauche ; l'attente finie, le curseur
                // du texte n'est plus montré.
                self.scene.part_get.start_slide(0, super::scene::SLIDE_SPAN);
                self.dialog.draws.cursor_pos = Some((0x100, 0xC0));
                self.state = 0x24;
                self.scene.add_parts(genre, name, count);
                self.advance_vm();
            }
            _ => {}
        }
        false
    }

    /// `AdvDirectorPartGetState` (état 0x24), joué l'écran du bas au repos : éteint, il change de
    /// fiche (la pièce, avec le son 0x26, ou la vue du Robo) et se rallume ; la pièce montrée,
    /// le script reprend (état 0xC) ; le Robo revenu et rallumé, aussi.
    pub(super) fn part_get_state(&mut self) {
        let fade = self.fades[0];
        match self.scene.part_get.step {
            1 if !fade.active && fade.out => {
                let pg = &mut self.scene.part_get;
                pg.shown = pg.next.take();
                if pg.shown.is_some() {
                    pg.step = 2;
                    // La petite fenêtre du haut arrive par la droite (`SetBgScrollB(0x100, 0)`).
                    pg.start_slide(-super::scene::SLIDE_SPAN, 0);
                    self.sounds.push(crate::sound::SoundRequest::Screen(0x26));
                } else {
                    pg.step = 0;
                }
                self.fades[0].start(false, false, crate::fade::STEP_EIGHTH);
            }
            // La fiche montrée : le script reprend, le curseur du texte posé au coin de la
            // petite fenêtre, séquence 1 (`TextCurSetCursorPos(0xB8, 0x60)`).
            2 => {
                self.state = 0xC;
                self.dialog.draws.cursor_pos = Some((0xB8, 0x60));
                self.dialog.draws.cursor_seq = Some(1);
            }
            _ => {}
        }
        let fade = self.fades[0];
        if self.scene.part_get.step == 0 && !fade.active && !fade.out {
            // Les fenêtres de la carte reviennent (`SetWin0B(0, 0, 0xFF, 0xC0)`), le curseur
            // hors de l'écran, séquence 0.
            self.scene.part_get.window = None;
            self.state = 0xC;
            self.dialog.draws.cursor_pos = Some((0x100, 0xC0));
            self.dialog.draws.cursor_seq = Some(0);
        }
    }

    /// `AdvScriptCmdActorAnim` (0x20).
    pub(super) fn anim(&mut self, actor: usize, sequence: i32, mode: u8, delay: i32) -> bool {
        if !self.actors[actor].present || !self.actors[actor].has_sprite {
            // Gardée (`+0x1E0`), rejouée au chargement des sprites (EXP-072) : le seul endroit
            // du jeu qui la relit (`AdvActorsLoadChibiSprites`, `0x0212EEC8` ; l'autre accès,
            // `0x0213FD28`, est cette écriture) `[CRA][code lu]`.
            self.actors[actor].deferred_anim = Some((sequence, mode, delay));
            self.script().counter = 0;
            self.advance_vm();
            return true;
        }
        self.forget_interlocutor(actor);
        let counter = self.script().counter;
        let Some(c) = self.chibi_of(actor) else {
            self.advance_vm();
            return true;
        };
        let same = c.sequence as i32 == sequence;
        let active = c.active;
        if (same && active && mode != 0) || counter != 0 {
            if mode == 2 && active {
                return false;
            }
            let s = self.script();
            if (s.counter as i32) < delay {
                s.counter += 2;
                return false;
            }
            s.counter = 0;
            self.advance_vm();
            return true;
        }
        let started = usize::try_from(sequence).is_ok_and(|q| q < c.tracks.len());
        if started {
            c.restart(sequence);
            c.once = false;
            match mode {
                0 => c.active = false,
                1 | 2 => {
                    if mode == 2 {
                        c.once = true;
                    }
                    c.active = true;
                    self.script().counter += 2;
                }
                _ => {}
            }
        }
        if mode == 2 && started {
            return false;
        }
        self.script().counter = 0;
        self.advance_vm();
        true
    }

    /// `AdvMsgTypeStep` (état 7) : la réplique s'écrit ; finie, le script reprend.
    pub(super) fn type_step(&mut self) {
        // `AdvMsgTypeStep` : rien tant qu'une demande de portrait est en cours.
        if self.scene.portrait.busy {
            return;
        }
        let (pressed, held) = (self.pad.pressed, self.pad.held);
        let Some(s) = self.scene.script.as_mut() else {
            return;
        };
        s.second_pass = false;
        // Une réplique finie qui attend la sortie du portrait est rejouée à chaque tour.
        let (finished, page_reset) = match s.typer.as_mut() {
            Some(t) => {
                // `TextHandleWaitCode` : le curseur dans le coin à chaque appel pendant une
                // attente (`W`, `P`), rangé hors de l'écran quand A ou B la relâche.
                let was_waiting = t.waiting;
                let finished = t.print(pressed, held);
                if let Some(pattern) = t.shake.take() {
                    self.scene.bg_scroll.shake(pattern);
                }
                // Le son cité par le message (`08 "E"`, `SoundCommonSePlay(1, n)`).
                if let Some(n) = t.sound.take() {
                    self.sounds.push(crate::sound::SoundRequest::Screen(n));
                }
                // La bouche : fermée à une attente, ouverte pendant l'écriture ; rien au tour où
                // une attente est relâchée (l'écriture y rend 3, que `AdvMsgTypeStep` ne traite
                // pas) `[CRA][hypothèse vérifiée EXP-073]` (la bouche de `tama_w` après la page
                // tournée, image 4 446 : ouverte un tour plus tard).
                let released = was_waiting && !t.waiting;
                // Un message dont l'orateur ne parle pas (`08 "K0"`) n'ouvre pas la bouche
                // `[CRA][code lu ; CONFIRMÉ EXP-073 : le « Hmm... » de la scène d'IBUKI]`.
                let open = !t.waiting && !finished;
                if !released && (t.talking || !open) {
                    self.scene.portrait.mouth(open);
                }
                let cursor = if t.waiting {
                    Some(super::dialog::CURSOR_CORNER)
                } else {
                    was_waiting.then_some(super::dialog::CURSOR_AWAY)
                };
                if cursor.is_some() {
                    self.dialog.draws.cursor_pos = cursor;
                }
                (finished, t.page_reset_pending)
            }
            None => (s.speaker.is_some(), false),
        };
        if !finished {
            return;
        }
        // La réplique finie : la bouche fermée.
        self.scene.portrait.mouth(false);
        let next = self.peek_code();
        let next_talk = if next == Some(0x1A) {
            self.peek_talk()
        } else {
            None
        };
        let current = self.current_talk();
        let Some(s) = self.scene.script.as_mut() else {
            return;
        };
        // La page reste à l'écran si aucun effacement n'est en attente (une fin `W`).
        s.carried = match s.typer.take() {
            Some(t) if !page_reset => t.page(),
            _ => Vec::new(),
        };
        // `AdvMsgTypeStep` : suivie de `BattleStart` (0x2D), la réplique applique tout de suite
        // l'effacement de page demandé par son dernier `08 "P "` (`TextApplyPendingPageReset`) ;
        // la fenêtre reste ouverte, vide `[CRA][CONFIRMÉ EXP-070 : captures]`.
        if next == Some(0x2D) && page_reset {
            self.dialog.draws.page_cleared = true;
        }
        s.second_pass = true;
        // L'orateur reprend son animation.
        if let Some(n) = s.speaker
            && let Some(c) = self.chibi_of(n)
        {
            c.active = true;
        }
        let p = &self.scene.portrait;
        let advance = match next {
            Some(0x2D) => Some(false),
            // Une autre réplique : passée tout de suite si les deux orateurs diffèrent et ont
            // chacun un portrait ; sinon le second passage décide.
            Some(0x1A) => Some(match (current, next_talk) {
                (Some((a, ka)), Some((b, kb))) => {
                    a != b
                        && p.file_name(b, kb.as_ref()).is_some()
                        && p.file_name(a, ka.as_ref()).is_some()
                }
                _ => false,
            }),
            Some(0x19 | 0x17 | 0x16 | 0x1D | 0x1C) => Some(true),
            // Le reste : le portrait sort d'abord (la demande refusée, la réplique attend).
            _ => self.scene.portrait.request("SAKI", 8).then_some(false),
        };
        let Some(advance) = advance else {
            return;
        };
        let s = self.scene.script.as_mut().expect("partition");
        s.speaker = None;
        if advance {
            s.second_pass = false;
            self.advance_vm();
        }
        self.state = 0xC;
    }

    /// `AdvActorScriptPathStep` : le personnage `i` sur son trajet imposé.
    pub(super) fn route_step(&mut self, i: usize) {
        let a = &self.actors[i];
        if a.mode == 0 {
            return;
        }
        let (x, y) = (a.x, a.y);
        let count = a.route.steps.len();
        let cur = a.route.steps.get(a.route.step).copied();
        let mut go = true;
        if let Some(s) = cur
            && s.turn.is_none()
            && !a.route.passed
        {
            let (dx, dy) = (s.x * 0x8000 - x, s.y * 0x8000 - y);
            if (a.vel_x > 0 && dx < 0)
                || (a.vel_x < 0 && dx > 0)
                || (a.vel_y > 0 && dy < 0)
                || (a.vel_y < 0 && dy > 0)
            {
                go = false;
            }
        }
        // L'orientation 4 : vers le personnage `+0x14` (`AdvActorFacingToward`).
        let toward = cur
            .filter(|s| s.facing == 4)
            .map(|s| self.facing_toward(i, s.toward));
        let a = &mut self.actors[i];
        a.move_bits = 0;
        if !go {
            return;
        }
        let mut dist = (0, 0);
        if let Some(s) = cur {
            if s.facing == 5 {
                a.route.forced_facing = a.facing;
                a.route.forced = false;
            } else {
                a.route.forced_facing = toward.unwrap_or(s.facing);
                a.route.forced = true;
            }
            if let Some(duration) = s.turn {
                // Genre 0x28 : tourné vers l'orientation imposée, immobile, `+0xDE` monte de 2
                // par tour ; le pas suivant quand il atteint la durée.
                if a.route.forced_facing != a.facing {
                    a.facing = a.route.forced_facing;
                    a.facing_plus1 = a.facing as i8 + 1;
                    self.update_walk_anim(i);
                }
                let a = &mut self.actors[i];
                a.route.wait += 2;
                if duration <= a.route.wait {
                    a.route.step += 1;
                    a.route.wait = 0;
                }
            } else {
                dist = (s.x * 0x8000 - x, s.y * 0x8000 - y);
                a.walk_speed = s.speed;
                let (ax, ay) = (dist.0.abs(), dist.1.abs());
                if ax != 0 && ax < a.walk_speed {
                    a.walk_speed = ax;
                }
                if ay != 0 && ay < a.walk_speed {
                    a.walk_speed = ay;
                }
                let last = a.route.step + 1 == count;
                if (last && ax == 0 && ay == 0)
                    || (!last && ax <= a.walk_speed && ay <= a.walk_speed)
                {
                    a.route.step += 1;
                    a.route.passed = true;
                }
                if a.walk_speed > 0x2000 {
                    a.move_bits |= bits::RUN;
                }
            }
        }
        let mut unlink = None;
        let a = &mut self.actors[i];
        if a.route.step >= count {
            if a.mode == 8 {
                a.route.step = 0;
            } else {
                dist = (0, 0);
                if a.route.wait == 0 {
                    a.route.wait = 2;
                } else {
                    // L'orientation imposée du dernier pas (gardée : 5 la remet à la sienne).
                    a.facing = a.route.forced_facing;
                    a.facing_plus1 = a.facing as i8 + 1;
                    if a.mode == 9 {
                        a.present = false;
                    }
                    a.route.step = 0;
                    a.route.wait = 0;
                    a.mode = 0;
                    a.route.steps.clear();
                    a.route.forced = false;
                    a.solid = true;
                    // Un suiveur qui n'allait pas vers une cible est détaché de son meneur.
                    if a.leader != 0xFF && a.to_target == 0 {
                        unlink = Some(usize::from(a.leader));
                        a.free = 1;
                        a.leader = 0xFF;
                        a.to_target = 0;
                    }
                }
            }
        }
        if let Some(l) = unlink.and_then(|l| self.actors.get_mut(l)) {
            l.follower = 0xFF;
        }
        if unlink.is_some() && i == self.player {
            self.scene.party_head = self.party_member_at(i, 0).unwrap_or(0xFF);
        }
        let a = &mut self.actors[i];
        // `AdvActorFlagMoveDirs`.
        let speed = a.walk_speed;
        if dist.1 < 0 && speed <= dist.1.abs() {
            a.move_bits |= bits::UP;
        }
        if dist.1 > 0 && speed <= dist.1.abs() {
            a.move_bits |= bits::DOWN;
        }
        if dist.0 > 0 && speed <= dist.0.abs() {
            a.move_bits |= bits::RIGHT;
        }
        if dist.0 < 0 && speed <= dist.0.abs() {
            a.move_bits |= bits::LEFT;
        }
    }
}

/// `TextSeNameToIndex` : le n° commun d'un son nommé par un script ou un message (table de
/// 31 entrées en `0x020BAD84`) `[CRA][code lu]`.
pub fn se_index(name: &str) -> Option<u8> {
    const TABLE: [(&str, u8); 31] = [
        ("CLOSET", 41),
        ("FALLBED", 46),
        ("DOOR", 42),
        ("SCHOOLDOOR", 43),
        ("ELEVATOR", 53),
        ("CHIME", 44),
        ("SHOHJI", 45),
        ("MANDOWN", 46),
        ("KNOCK", 47),
        ("RUNAWAY", 48),
        ("DIVE", 49),
        ("SIREN", 50),
        ("PARROTCRY", 51),
        ("FOOT", 52),
        ("AIR_DOOR", 53),
        ("CLAP", 54),
        ("TELEPHON", 55),
        ("ATTKHIGE", 1),
        ("TURNTBL", 58),
        ("SAKIENE", 59),
        ("HELI", 56),
        ("GET", 57),
        ("ATTK_M_L", 2),
        ("SHIP_WIS", 66),
        ("SEAWAVE", 60),
        ("EXPLO", 3),
        ("UP_MONEY", 61),
        ("DOWN_MONEY", 62),
        ("UP_SOUL", 63),
        ("DOWN_SOUL", 64),
        ("EAT", 65),
    ];
    TABLE.iter().find(|(n, _)| *n == name).map(|&(_, i)| i)
}

#[cfg(test)]
mod tests {
    #[test]
    fn script_sounds_are_named_like_the_game_table() {
        assert_eq!(super::se_index("DIVE"), Some(49));
        assert_eq!(super::se_index("EXPLO"), Some(3));
        assert_eq!(super::se_index("NOPE"), None);
    }
}

/// Une particule de l'annonce du combat sur la carte (`D + 0x130B0`, 0x50 octets ; création
/// `0x02132DB8`, pas `0x02132EA8`, place `0x02132C50`) `[CRA][code lu]`.
///
/// Image : une boule de lumière qui tourne autour d'un centre sur une ellipse (deux phases
/// d'angle, une par axe), en se resserrant d'abord, puis tourne de plus en plus vite et
/// s'envole vers le haut.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Spark {
    /// L'état (`+0`) : 0 libre, 1 l'arrivée, 3 la ronde, 4 l'envol.
    pub state: u8,
    /// L'angle parcouru (`+4`), le compteur (`+8`), la vitesse verticale (`+0xC`), le pas du
    /// compteur (`+0x10`), le pas d'angle (`+0x14`), la borne (`+0x18`), le nombre d'arrivées
    /// (`+0x1C`).
    pub angle: i32,
    pub t: i32,
    pub vy: i32,
    pub m: i32,
    pub turn: i32,
    pub limit: i32,
    pub k: i32,
    /// Le centre (`+0x20`, `+0x24`), les rayons (`+0x28`, `+0x2C`), les phases (`+0x30`,
    /// `+0x34`).
    pub cx: i32,
    pub y: i32,
    pub rx: i32,
    pub ry: i32,
    pub a: i32,
    pub b: i32,
    /// La cellule (`+0x38`, aussi la taille pendant l'arrivée), la place à l'écran (`+0x44`,
    /// `+0x48`), la priorité ajoutée (`+0x4D`).
    pub size: i32,
    pub px: i32,
    pub py: i32,
    pub prio: u8,
}

impl Spark {
    /// Remise à zéro au chargement de l'annonce (son deuxième tour) : seuls ces champs.
    pub fn reset(&mut self) {
        self.state = 0;
        self.t = 0;
        self.angle = 0;
        self.vy = 0;
        self.px = 300;
        self.size = 0;
        self.prio = 0;
        self.k = 0;
    }

    /// `0x02132DB8` : la place prise, ses tirages (rayons, phases, hauteur, pas d'angle) ; le
    /// compteur, l'angle, la vitesse et le nombre d'arrivées restent ceux d'avant.
    fn spawn(&mut self, rand: &mut crate::Rand) {
        self.state = 1;
        self.size = 6;
        self.cx = 0x80;
        self.y = 0x60;
        self.rx = self.cx - (i32::from(rand.draw(0x30)) + 0x10);
        self.ry = self.y - ((i32::from(rand.draw(0x50)) + 0x70) - self.y);
        self.a = i32::from(rand.draw(0x100));
        self.b = (self.a + i32::from(rand.draw(0x40))) & 0xFF;
        self.y = i32::from(rand.draw(0xA0)) + 0x20;
        self.turn = i32::from(rand.draw(1)) + 1;
        self.place();
        self.limit = self.size;
        self.size = 7;
        self.m = 4;
    }

    /// `0x02132C50` : la place sur l'ellipse, la cellule (le huitième de tour de la phase x,
    /// depuis le bas) et la priorité (derrière le portrait sur la moitié du tour) ; cachée
    /// (y = 0xE0) hors de l'écran.
    fn place(&mut self) {
        let u = (self.angle + self.a) & 0xFF;
        let w = (self.angle + self.b) & 0xFF;
        let trig = |v: i32| hadron_fx::Angle::from_raw((v << 8) as u16);
        self.px = (-(trig(u).cos().raw() * self.rx) >> 12) + self.cx;
        self.py = (-(trig(w).sin().raw() * self.ry) >> 12) + self.y;
        let mut d = u - 0xC0;
        if d < -0x7F {
            d = u + 0x40;
        }
        if d == 0x80 {
            d = 0x7E;
        } else if d == -0x80 {
            d = -0x7E;
        }
        // `Div32Signed` (vers zéro), puis `FX_Abs`.
        self.size = (d / 0x10).abs();
        self.prio = if !(-0x40..=0x40).contains(&d) { 2 } else { 1 };
        if self.y < -0x60 || self.py < -0x1F || self.py > 0xDF {
            self.py = 0xE0;
        }
    }

    /// `0x02132EA8`, une place.
    fn step(&mut self) {
        match self.state {
            1 => {
                self.t += 2;
                if self.m != 0 && self.t % self.m == 0 {
                    if self.limit < self.size {
                        self.size -= 1;
                    } else {
                        self.t = 0;
                        if self.k < 0x32 {
                            self.m = 0;
                            self.k += 2;
                        } else {
                            self.angle = 0;
                        }
                        self.state = 3;
                    }
                }
                return;
            }
            3 => {}
            4 => {
                if !(-0x5F..=0xFF).contains(&self.y) {
                    self.state = 0;
                    return;
                }
                self.y -= self.vy;
                if self.turn > 4 {
                    self.vy += 2;
                }
            }
            _ => return,
        }
        // La ronde et l'envol : la place, l'angle avance ; le pas d'angle grandit de 2 toutes
        // les 20 ; à 10, l'envol.
        self.place();
        self.angle += self.turn;
        if self.turn < 10 {
            if self.t % 0x14 == 0 {
                self.turn += if self.turn < 1 { -2 } else { 2 };
            }
        } else {
            self.state = 4;
        }
        self.t += 2;
    }
}
