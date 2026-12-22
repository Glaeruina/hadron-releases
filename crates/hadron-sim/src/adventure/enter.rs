//! L'entrée sur une carte (EXP-072, étape 12.3 c1) : ce que fait le jeu entre le chargement du
//! script du jour et le premier tour (`AdvScriptLoadDay`, `AdvScriptRunAutoEvents`, les pas 4 à 6
//! d'`AdvDirectorMapLoadStates`) `[CRA][code lu ; CONFIRMÉ EXP-072]`.
//!
//! Image : une scène de théâtre qu'on monte avant le lever du rideau. Le script du jour joue
//! d'abord ses « événements du chargement » : chaque acteur entre en coulisse (`ActorSpawn`),
//! reçoit sa marque au sol (`ActorWarp`), le metteur en scène choisit qui joue le héros et où
//! regarde la caméra. Puis le héros est posé à la porte par laquelle il arrive, et il fait ses
//! premiers pas pendant que la lumière revient.

use super::director::target;
use super::scene::{Op, Script};
use super::vm::Stop;
use super::{Actor, Chibi, DEFAULT_SPEAKER, FIXED_SPEED_FILES, Field};
use crate::fade::ScreenFade;

/// Le passage par lequel on arrive (`D + 0x370`), tel que le lit `AdvMarkerApproachPoints` : la
/// case d'arrivée (`+8`, `+0xC`), l'orientation d'entrée (4 bits bas de `+0x10` : 0 bas,
/// 1 gauche, 2 droite, 3 haut) et la distance d'approche en cases (`+0x1E`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Approach {
    pub x: i32,
    pub y: i32,
    pub facing: i32,
    pub reach: i32,
}

impl Approach {
    /// Le départ et la cible (pixels) : la cible est la case d'arrivée, le départ `reach` cases
    /// en arrière dans le sens de l'entrée (`AdvMarkerApproachPoints`, distance de base 0).
    pub fn points(&self) -> ([i32; 2], [i32; 2]) {
        let d = self.reach;
        let (mut sx, mut sy) = (self.x, self.y);
        match self.facing {
            0 => sy -= d,
            1 => sx += d,
            2 => sx -= d,
            3 => sy += d,
            _ => {}
        }
        let start = [sx * 8, sy * 8];
        let mut goal = start;
        match self.facing {
            0 => goal[1] += d * 8,
            1 => goal[0] -= d * 8,
            2 => goal[0] += d * 8,
            3 => goal[1] -= d * 8,
            _ => {}
        }
        (start, goal)
    }
}

/// Les tours du chargement d'une carte joués après la lecture de son script (pas 3 à 6).
const LOAD_SCROLL_STEPS: usize = 4;

impl Field {
    /// L'entrée sur la carte dont le programme (le script du jour) est déjà posé : la table des
    /// personnages vidée, les événements du chargement joués, le passage `crossed` retenu pour
    /// l'arrivée, puis le pas 6 (un tirage pour la variable 0xC, la caméra sur le personnage
    /// suivi). Les deux tours suivants (la fin du chargement, l'état 0x18 ou 0x16) font déjà
    /// marcher les personnages : c'est [`Field::actors_update`].
    pub fn enter(&mut self, crossed: Option<Approach>) {
        let walked = self.state == 0x17;
        let new_day = self.state == 0x1B;
        // Le compteur des pas (`0x0216719C`) repart de 0 sur la nouvelle carte `[CRA][hypothèse
        // vérifiée EXP-073 : les 254 pas du relevé du son du jour 1 ; la cause (la mémoire de
        // l'overlay remise à zéro ?) n'est pas lue]`.
        self.footsteps = 0;
        self.load(crossed);
        // Le script est chargé au pas 2 : les pas 3 à 6 avancent déjà les trajets de défilement
        // qu'il vient de lancer (`BgScrollPathStep`, en tête de chaque tour) `[CRA][code lu ;
        // CONFIRMÉ EXP-073 : les captures du pont du bateau au jour 0]`.
        for _ in 0..LOAD_SCROLL_STEPS {
            self.scene.bg_scroll.step();
            self.scene.map_scroll.step();
        }
        // Pas 6 : le fondu d'entrée de l'écran du haut (rien s'il est déjà allumé : l'entrée
        // par le billet de `ChangeMap`), l'état 0x16 (passage à pied) ou 0x18, puis
        // `RandNext(100)` dans la variable 0xC (états 0x17 et 0x19 : un seul tirage).
        // `no_entry_fade` (un `ScreenFade` de durée 0 au chargement) : l'écran reste tel quel.
        if !self.scene.no_entry_fade {
            self.scene_fade_in(false);
        }
        self.state = if walked {
            0x16
        } else if new_day {
            0x1A
        } else {
            0x18
        };
        self.just_entered = true;
        // Un nouveau jour (état 0x1B) tire aussi la variable 0xD.
        for v in if new_day { &[0xC, 0xD][..] } else { &[0xC][..] } {
            let draw = i32::from(self.rand.draw(100));
            if let Some(x) = self.scene.vars.get_mut(*v) {
                *x = draw;
            }
        }
        self.follow_camera();
    }

    /// L'entrée d'une partie neuve, pendant `AdvDirectorInit` (sans état rangé, EXP-073 c1) : le
    /// même chargement que [`Field::enter`], sans passage franchi ; l'état 0 (posé au début de
    /// l'initialisation), pas de tirage pour la variable 0xC (fait plus tôt avec 0xD), la caméra
    /// sur le personnage suivi, puis `AdvDirectorFrameDraw` (l'avance des chibis : leurs
    /// tirages).
    pub fn enter_at_init(&mut self) {
        // `ScreenFadeInit`, avant le chargement : les deux fondus au repos, au bout d'une sortie
        // (+16) ; les bandes du chargement se posent donc d'un coup ; aucune entrée en fondu
        // (le relevé : `fade_a` et `fade_b` inactifs au premier tour).
        self.fades = [ScreenFade::new(0), ScreenFade::new(1)];
        self.load(None);
        self.state = 0;
        self.follow_camera();
        self.frame_draw(0, 2);
    }

    /// `AdvSceneFadeInStart` : la variable 0x1A à 1 (la fenêtre fermée par `WindowRect`),
    /// l'écran du haut rallumé d'un coup et le rectangle de fenêtre rouvert en 15 tours (la
    /// variable remise à 0) ; sinon le rectangle rouvert d'un coup et l'entrée en fondu.
    pub(super) fn scene_fade_in(&mut self, white: bool) {
        const FULL: [i32; 4] = [0, 0, 0xFF, 0xBF];
        if self.scene.vars.get(0x1A) == Some(&1) {
            self.fades[1].start(false, false, 0x10000);
            self.scene.win_rect.start(15, FULL);
            self.scene.vars[0x1A] = 0;
        } else {
            self.scene.win_rect.start(0, FULL);
            self.fades[1].start(false, white, crate::fade::STEP_EIGHTH);
        }
    }

    fn follow_camera(&mut self) {
        self.camera_update();
    }

    /// Le chargement commun : la table des personnages vidée, les événements du chargement
    /// joués, le passage `crossed` retenu, les chibis, les portes, la musique.
    fn load(&mut self, crossed: Option<Approach>) {
        // Pas 0 : la variable 9 reprend la 7 (`AdvDirectorMapLoadStates`).
        if let Some(&v) = self.scene.vars.get(7)
            && let Some(nine) = self.scene.vars.get_mut(9)
        {
            *nine = v;
        }
        self.crossed = crossed;
        self.next_map = None;
        self.named_map = None;
        // Les registres de fenêtre de la carte reposés (`WIN0V` 0xBF, `WINOUT` 0x20) : ce que
        // `Talk` avait ouvert ne survit pas au changement de carte `[CRA][CONFIRMÉ EXP-073]`
        // (l'état 2D de l'image 4 841, après le changement de 4 831).
        self.dialog.talk_windows = false;
        // Le portrait à son état de départ, dernier côté donné compris (1 : le prochain orateur
        // nouveau entre par la droite) `[CRA][hypothèse vérifiée EXP-073]` (le portrait de
        // `TAMA` après le changement de 4 831 : à droite, image 4 883).
        self.scene.portrait = super::Portrait::default();
        self.scene.areas = [None; 4];
        self.actors.clear();
        // Pas 2 : le joueur et le personnage suivi par la caméra sont le personnage 0.
        self.player = 0;
        self.followed = 0;
        // La scène de l'ancienne carte (celle qui a fait `ChangeMap`) est finie.
        self.scene.script = None;
        self.scene.interlocutor = None;
        // La caméra reprend le suivi (`AdvDirectorInit` : `+0x4A0C` = 1), sans parcours.
        self.scene.pan = super::CameraPan::default();
        // Pas 0 : les six fondus de palette et le dernier fondu effacés ; les trajets de
        // défilement effacés (`BgScrollPathReset`, masque 0x7F), le préréglage retenu oublié
        // `[CRA][code lu : AdvDirectorMapLoadStates]`.
        self.scene.pal_fades = super::PalFades::default();
        self.scene.bg_scroll = super::BgScroll::default();
        self.scene.map_scroll = super::BgScroll::default();
        self.scene.scroll_kept = None;
        self.run_load_events();
        self.load_chibi_sprites();
        // Pas 4 : le groupe recréé, puis les suiveurs posés à l'arrivée.
        self.relink_party();
        self.place_at_arrival();
        // Pas 5 : les portes.
        self.doors_enter();
        // `AdvMapPlayBgm` : la musique (le client la demande si la variable 0x1D était nulle,
        // [`Field::entry_music`]), puis 0x1D à 0 et 0x1E à −1.
        self.entry_music = self.scene.vars.get(0x1D).is_none_or(|&v| v == 0);
        self.entry_vars_done();
    }

    /// La fin d'`AdvMapPlayBgm` : la variable 0x1D à 0, la variable 0x1E à −1.
    pub(super) fn entry_vars_done(&mut self) {
        for (n, v) in [(0x1D, 0), (0x1E, -1)] {
            if let Some(x) = self.scene.vars.get_mut(n) {
                *x = v;
            }
        }
    }

    /// La carte reprise d'un état rangé (`AdvDirectorInit`, `g_mapStateStored` levé) : les
    /// personnages de la photo (`AdvActorsSnapshotRestore`), jamais ceux que ferait apparaître
    /// le script (`AdvScriptDispatchCmd` saute alors toutes ses commandes) ; leurs plaques et
    /// leurs sprites. Aucun tirage, aucune variable du chargement `[CRA][code lu]`.
    pub fn mount_stored(&mut self, actors: Vec<Actor>) {
        if let Some(p) = self.scene.program.as_mut() {
            p.plates = actors
                .iter()
                .enumerate()
                .map(|(rank, a)| {
                    let sheet = p.sheets.get(&a.name);
                    (rank, sheet.map(|s| s.plate.clone()).unwrap_or_default())
                })
                .collect();
        }
        self.actors = actors;
        self.load_chibi_sprites();
    }

    /// `AdvActorsLoadChibiSprites` : chaque personnage reçoit son sprite.
    fn load_chibi_sprites(&mut self) {
        // Les séquences à garder : celles de tous ceux qui partagent son fichier chibi (le
        // début de leur fiche, comparé en chaîne).
        let chibi = |a: &Actor| {
            self.scene
                .program
                .as_ref()
                .and_then(|p| p.sheets.get(&a.name))
                .map(|s| s.chibi.clone())
                .unwrap_or_default()
        };
        let files: Vec<String> = self.actors.iter().map(chibi).collect();
        let masks: Vec<u32> = files
            .iter()
            .map(|f| {
                files
                    .iter()
                    .zip(&self.actors)
                    .filter(|(g, _)| *g == f)
                    .fold(0, |m, (_, a)| m | a.chibi_mask)
            })
            .collect();
        for (a, mask) in self.actors.iter_mut().zip(masks) {
            a.has_sprite = true;
            a.chibi_mask = mask;
        }
        self.bind_chibis(&files);
    }

    /// La distance, en cases, entre un suiveur et son meneur à l'arrivée : 3, ou 0 si la
    /// variable 0x14 (posée par le passage franchi) n'est pas nulle.
    fn arrival_gap(&self) -> i32 {
        if self.scene.vars.get(0x14).copied().unwrap_or(0) == 0 {
            3
        } else {
            0
        }
    }

    /// `AdvPartyRelinkFollowers` (pas 4 du chargement) : chaque membre de l'ordre du groupe
    /// (`D + 0x1100`, n° de script) présent sur la carte suit le précédent, posé par
    /// `0x02144324` ; puis la tête du groupe.
    fn relink_party(&mut self) {
        let order = self.scene.party_order.clone();
        let index = |s: &Self, n: u8| -> Option<usize> {
            let p = s.scene.program.as_ref()?;
            let i = usize::from(p.actors[usize::from(n)]);
            (i != 0xFF && i < s.actors.len()).then_some(i)
        };
        for k in 1..order.len() {
            let (Some(prev), Some(cur)) = (index(self, order[k - 1]), index(self, order[k])) else {
                continue;
            };
            if self.actors[cur].name.is_empty() {
                continue;
            }
            let a = &mut self.actors[cur];
            a.present = true;
            a.leader = prev as u8;
            a.free = 0;
            a.to_target = 0;
            self.place_member(cur);
        }
        self.scene.party_head = self.party_member_at(self.player, 0).unwrap_or(0xFF);
    }

    /// `0x02144324` : sans passage franchi, le membre posé derrière son meneur, tourné comme
    /// lui ; avec un passage, posé au départ de l'approche (envoyé vers la case d'arrivée s'il
    /// marche librement).
    fn place_member(&mut self, i: usize) {
        match self.crossed {
            None => {
                let l = usize::from(self.actors[i].leader);
                let Some(lead) = self.actors.get(l) else {
                    return;
                };
                let gap = self.arrival_gap();
                let facing = lead.facing;
                let (mut x, mut y) = (lead.x, lead.y);
                match facing {
                    0 => y -= gap * 0x8000,
                    1 => x += gap * 0x8000,
                    2 => x -= gap * 0x8000,
                    3 => y += gap * 0x8000,
                    _ => {}
                }
                let a = &mut self.actors[i];
                a.x = (x >> 12) << 12;
                a.y = (y >> 12) << 12;
                self.warp_in_place(i, facing);
            }
            Some(c) => {
                let (start, goal) = c.points();
                let a = &mut self.actors[i];
                if a.free != 0 {
                    a.free = 0;
                    a.to_target = 1;
                    a.target = [goal[0] << 12, goal[1] << 12];
                }
                a.x = start[0] << 12;
                a.y = start[1] << 12;
                self.warp_in_place(i, c.facing);
            }
        }
        self.update_walk_anim(i);
    }

    /// `AdvActorsPlaceAtArrival` : après un passage franchi, chaque suiveur (ni libre ni en
    /// marche seule) rangé derrière son meneur, selon l'orientation de celui-ci ; puis la
    /// variable 0x14 à 0.
    fn place_at_arrival(&mut self) {
        if self.crossed.is_some() {
            let gap = self.arrival_gap();
            for i in 0..self.actors.len() {
                let a = &self.actors[i];
                if a.free != 0 || a.to_target != 0 {
                    continue;
                }
                let Some(lead) = self.actors.get(usize::from(a.leader)) else {
                    continue;
                };
                let (mut x, mut y) = (lead.x >> 12, lead.y >> 12);
                match lead.facing {
                    0 => y -= gap * 8,
                    1 => x += gap * 8,
                    2 => x -= gap * 8,
                    3 => y += gap * 8,
                    _ => {}
                }
                let facing = self.actors[i].facing;
                let a = &mut self.actors[i];
                a.x = x << 12;
                a.y = y << 12;
                self.warp_in_place(i, facing);
            }
        }
        if let Some(v) = self.scene.vars.get_mut(0x14) {
            *v = 0;
        }
    }

    /// Le reste d'`AdvActorsLoadChibiSprites` : chaque personnage reçoit l'animation de son
    /// fichier (`files`, dans l'ordre des personnages) ; le premier sprite d'un fichier le charge
    /// et garde son nom (la vitesse fixe de `deka`, `james`, `robo`, `boss`), ses homonymes le
    /// partagent sans nom (`AdvActorChibiSpriteBind`) ; l'animation de marche selon
    /// l'orientation, depuis sa première page, en boucle (`AdvActorUpdateWalkAnim`,
    /// `AdvActorSetChibiAnim`) ; puis l'`ActorAnim` différé, rejoué.
    fn bind_chibis(&mut self, files: &[String]) {
        self.chibis = vec![None; 60];
        let tracks = self
            .scene
            .program
            .as_ref()
            .map(|p| p.tracks.clone())
            .unwrap_or_default();
        for (i, file) in files.iter().enumerate() {
            let Some(t) = tracks.get(file) else { continue };
            let own = !files[..i].contains(file);
            let slot = usize::from(self.actors[i].index);
            if slot < self.chibis.len() {
                self.chibis[slot] = Some(Chibi {
                    tracks: t.clone(),
                    fixed_speed: own && FIXED_SPEED_FILES.contains(&file.as_str()),
                    fixed_file: FIXED_SPEED_FILES.contains(&file.as_str()),
                    sequence: 0,
                    page: 0,
                    time: 0,
                    speed: 0x1000,
                    active: true,
                    once: false,
                });
            }
            self.update_walk_anim(i);
            if let Some((sequence, mode, delay)) = self.actors[i].deferred_anim.take() {
                let saved = self.scene.script.replace(Script::new(DEFAULT_SPEAKER));
                self.anim(i, sequence, mode, delay);
                self.scene.script = saved;
                // Effacée après le rejeu, même s'il l'a gardée de nouveau (personnage absent).
                self.actors[i].deferred_anim = None;
            }
        }
    }

    /// `AdvScriptRunAutoEvents` : pour chaque `Condition` remplie, de la priorité 3 à 0, les
    /// commandes de son code tant qu'elles rendent 1.
    fn run_load_events(&mut self) {
        let Some(count) = self.scene.program.as_ref().map(|p| p.triggers.len()) else {
            return;
        };
        // Les commandes jouent hors de toute scène ; leur partition (délais, fenêtre) ne sert
        // que le temps du chargement.
        let saved = self.scene.script.replace(Script::new(DEFAULT_SPEAKER));
        self.scene.auto_events = true;
        for priority in (0..=3u8).rev() {
            for i in 0..count {
                let vars = self.scene.vars.clone();
                let p = self.scene.program.as_mut().expect("programme");
                let t = p.triggers[i];
                if t[0] != 1 || t[2] != priority || p.condition(i, &vars) != 1 {
                    continue;
                }
                p.vm.pc = Some(target(&t));
                while let Some(mut c) = self.ctx() {
                    let stop = c.vm.run(&mut c.world);
                    let seen = std::mem::take(&mut c.vm.seen);
                    let bytes = std::mem::take(&mut c.vm.seen_bytes);
                    self.scene.played.extend(seen);
                    self.scene.played_bytes.extend(bytes);
                    let Stop::Act(at) = stop else {
                        break;
                    };
                    match self.decode(at) {
                        // `End` rend 2 : l'événement s'arrête.
                        Ok(Op::End) => break,
                        Ok(op) => {
                            if !self.exec(op) {
                                break;
                            }
                        }
                        Err(e) => {
                            eprintln!("chargement de la carte : {e} ; événement arrêté");
                            break;
                        }
                    }
                }
            }
        }
        if let Some(p) = self.scene.program.as_mut() {
            p.vm.pc = None;
        }
        self.scene.auto_events = false;
        self.scene.script = saved;
    }

    /// `ActorSpawn` (0x10) : `AdvActorSetup`, puis le masque des séquences.
    pub(super) fn spawn(&mut self, n: u8, name: String, mask: u32) -> bool {
        let p = self.scene.program.as_mut().expect("programme");
        let slot = usize::from(n);
        if p.actors[slot] == 0xFF {
            p.actors[slot] = self.actors.len() as u8;
        }
        let rank = usize::from(p.actors[slot]);
        let sheet = p.sheets.get(&name).cloned().unwrap_or_default();
        p.plates.insert(rank, sheet.plate.clone());
        if rank == self.actors.len() {
            self.actors.push(Actor::default());
        }
        let a = &mut self.actors[rank];
        *a = Actor {
            index: rank as u8,
            free: 1,
            solid: true,
            rect: sheet.rect,
            leader: 0xFF,
            follower: 0xFF,
            talk_turn: 2,
            push_ready: true,
            has_sprite: a.has_sprite,
            chibi_mask: a.chibi_mask,
            name,
            ..Actor::default()
        };
        // `AdvActorWarp(0, 0, 0)` : orientation 0, la traîne sur (0, 0).
        self.warp_in_place(rank, 0);
        self.actors[rank].chibi_mask |= mask;
        self.advance_vm();
        true
    }

    /// `ActorWarp` (0x14) de genre « arrivée » : le personnage arrêté et montré ; s'il y a un
    /// passage franchi, posé à son départ et, s'il marchait librement, envoyé seul vers la case
    /// d'arrivée. (Le jeu ne le fait pas aux états 0x19 et 0x1B, mais l'état se lit 0 pendant le
    /// chargement : sonde `arrive_probe.lua`, EXP-072.)
    pub(super) fn warp_arrival(&mut self, actor: usize) -> bool {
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
        if let Some(c) = self.crossed {
            let (start, goal) = c.points();
            let a = &mut self.actors[actor];
            if a.free != 0 {
                a.free = 0;
                a.to_target = 1;
                a.target = [goal[0] << 12, goal[1] << 12];
            }
            a.x = start[0] << 12;
            a.y = start[1] << 12;
            self.warp_in_place(actor, c.facing);
            self.update_walk_anim(actor);
        }
        self.advance_vm();
        true
    }

    /// `ActorSetTalkTurn` (0x21).
    pub(super) fn talk_turn(&mut self, actor: usize, mode: u8) -> bool {
        self.forget_interlocutor(actor);
        let a = &mut self.actors[actor];
        if a.present {
            a.talk_turn = match mode {
                5 => 2,
                4 => 1,
                _ => 0,
            };
        }
        self.advance_vm();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// La carte 40 (`neo_labo_B`) : case (20, 12), entrée vers le bas, 4 cases : départ
    /// (160, 64), cible (160, 96) (relevé : le héros à (160, 68) deux pas de 2 pixels plus tard).
    #[test]
    fn the_approach_starts_behind_the_arrival_cell() {
        let c = Approach {
            x: 20,
            y: 12,
            facing: 0,
            reach: 4,
        };
        assert_eq!(c.points(), ([160, 64], [160, 96]));
        let left = Approach {
            x: 60,
            y: 29,
            facing: 1,
            reach: 3,
        };
        assert_eq!(left.points(), ([504, 232], [480, 232]));
    }
}
