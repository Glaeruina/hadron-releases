//! Les passages d'une carte à l'autre (EXP-072, étape 12.3 c2) : la sonde devant le joueur
//! (`AdvActorCheckMapWarp`), le fondu au noir et l'état 0x17 (`AdvFieldActorsUpdate`), puis la
//! fin de l'entrée (états 0x16 et 0x18 rendus à 0 quand le fondu est fini,
//! `AdvDirectorMapLoadStates`) `[CRA][code lu ; CONFIRMÉ EXP-072]`.
//!
//! Image : une porte de coulisse. Quand le héros la touche en marchant dans son sens, le jeu
//! retient la scène suivante, l'envoie quelques pas plus loin (où il disparaît), et baisse la
//! lumière ; le changement de décor se fait dans le noir.

use super::enter::Approach;
use super::{Field, HIT_RECTS, keys};
use crate::fade::STEP_EIGHTH;

/// La sonde de `AdvActorCheckMapWarp`, par boîte de personnage (`+0xA0`) : (x, y, largeur,
/// hauteur) en cases depuis (x − 16, y − 32) (table `0x02157124` de l'overlay 3) `[CRA][lu dans
/// la ROM]`.
const WARP_PROBES: [[i32; 4]; 4] = [[1, 2, 2, 2], [1, 0, 2, 4], [0, 1, 4, 2], [0, 0, 4, 4]];

/// Un passage de la carte (case de `0x20` octets de la table des cartes), tel que le lit le
/// jeu.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MapWarp {
    /// Le rectangle en cases (`+0x14`, `+0x18`, `+0x1C` : largeur × 16 + hauteur).
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    /// L'orientation qu'il faut avoir pour le franchir (`+0x10` >> 4).
    pub facing: i32,
    /// Le recul de la case visée au-delà du passage (`+0x1D`, signé).
    pub reach: i32,
    /// La valeur donnée à la variable de partie 0x14 (`+0x1F`, signé).
    pub var14: i32,
    /// La carte visée (`MapTableFindByName(+4)`).
    pub target: usize,
    /// L'arrivée sur la carte visée, lue dans ce même passage (`AdvMarkerApproachPoints`).
    pub arrival: Approach,
}

/// Un passage d'arrivée de la carte (`AdvMapCollectArrivalWarps`, liste `+0x138` du contexte :
/// pour chaque passage de la carte, celui qui en revient, `MapTableFindReturnWarp`), tel que le
/// lisent `AdvMapFindArrivalWarp` et `AdvMarkerApproachPoints` `[CRA][code lu]`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Arrival {
    /// La case d'arrivée (`+8`, `+0xC`).
    pub x: i32,
    pub y: i32,
    /// Le mot d'orientation (`+0x10`, signé) : 4 bits bas l'entrée, le reste la sortie.
    pub orient: i16,
    /// La distance d'approche (`+0x1E`) et le recul du passage (`+0x1D`), signés.
    pub reach: i32,
    pub cross: i32,
}

impl Arrival {
    /// `AdvMarkerApproachPoints(…, base, 1, out)` : le premier point (la case reculée de la
    /// distance, à l'opposé de l'orientation), le second (le premier avancé d'autant : la case),
    /// en pixels, et l'orientation (4 bits bas, ou le reste si `out`). Une distance au-delà de 2
    /// compte aussi `base`.
    pub fn points(&self, base: i32, out: bool) -> ([i32; 2], [i32; 2], i32) {
        let facing = if out {
            i32::from(self.orient >> 4)
        } else {
            i32::from(self.orient) & 0xF
        };
        let d = if self.reach > 2 {
            base + self.reach
        } else {
            self.reach
        };
        let (mut x, mut y) = (self.x, self.y);
        match facing {
            0 => y -= d,
            1 => x += d,
            2 => x -= d,
            3 => y += d,
            _ => {}
        }
        let first = [x << 3, y << 3];
        let mut second = first;
        match facing {
            0 => second[1] += d * 8,
            1 => second[0] -= d * 8,
            2 => second[0] += d * 8,
            3 => second[1] -= d * 8,
            _ => {}
        }
        (first, second, facing)
    }
}

impl Field {
    /// `AdvActorCheckMapWarp` : si la sonde devant le personnage `i` (libre) touche un passage
    /// dans son orientation, la carte visée est retenue, le personnage marche seul jusqu'à la
    /// case au-delà du passage, où il disparaîtra (`to_target` 2), et la variable 0x14 prend la
    /// valeur du passage.
    fn check_map_warp(&mut self, i: usize) -> bool {
        let a = &self.actors[i];
        if a.free == 0 {
            return false;
        }
        let [dx, dy, dw, dh] = WARP_PROBES[a.rect.min(3)];
        let x0 = (a.x >> 12) + dx * 8 - 16;
        let y0 = (a.y >> 12) + dy * 8 - 32;
        let (x1, y1) = (x0 + dw * 8, y0 + dh * 8);
        let Some(w) = self.warps.iter().copied().find(|w| {
            let (wx, wy) = (w.x * 8, w.y * 8);
            x0 < wx + w.w * 8 && x1 > wx && y0 < wy + w.h * 8 && y1 > wy && w.facing == a.facing
        }) else {
            return false;
        };
        self.next_map = Some((w.target, w.arrival));
        let (mut cx, mut cy) = (a.x >> 15, a.y >> 15);
        match w.facing {
            0 => cy += w.reach + 1,
            1 => cx -= w.reach,
            2 => cx += w.reach + 1,
            3 => cy -= w.reach,
            _ => {}
        }
        let a = &mut self.actors[i];
        a.target = [cx << 15, cy << 15];
        a.free = 0;
        a.to_target = 2;
        a.push_ready = false;
        if let Some(v) = self.scene.vars.get_mut(0x14) {
            *v = w.var14;
        }
        if w.reach < 3 {
            self.followers_trail_into_warp();
        }
        true
    }

    /// `AdvPartyFollowersTrailIntoWarp` : chaque suiveur de l'ordre du groupe, reposé (non
    /// solide, tourné vers la place mémorisée du membre d'avant), marche sur les cases des
    /// membres qui le précèdent (la tête : une case plus haut), puis disparaît (mode 9) ; le
    /// membre d'avant marche seul (`+0x64` = 2).
    fn followers_trail_into_warp(&mut self) {
        let order = self.scene.party_order.clone();
        let index = |s: &Self, n: u8| -> Option<usize> {
            let p = s.scene.program.as_ref()?;
            let i = usize::from(p.actors[usize::from(n)]);
            (i != 0xFF && i < s.actors.len()).then_some(i)
        };
        for k in 1..order.len() {
            let (Some(cur), Some(prev)) = (index(self, order[k]), index(self, order[k - 1])) else {
                continue;
            };
            self.actors[prev].to_target = 2;
            let (cx, cy) = (self.actors[cur].x, self.actors[cur].y);
            let p = &self.actors[prev];
            let dx = (p.trail[2] - cx) >> 15;
            let dy = (p.trail[3] - cy) >> 15;
            let facing = if dx == 0 || dy != 0 {
                if dy != 0 && dx == 0 { 3 } else { -1 }
            } else if dx > 0 {
                2
            } else {
                1
            };
            self.reset_place(cur, 6, true, 0, 0, facing);
            for j in (0..k).rev() {
                let Some(m) = index(self, order[j]) else {
                    continue;
                };
                let (mut jx, mut jy) = (self.actors[m].x >> 15, self.actors[m].y >> 15);
                if j == 0 {
                    jy -= 1;
                } else if let Some(mm) = index(self, order[j - 1]) {
                    let px = self.actors[mm].x >> 15;
                    if jy != cy >> 15 && jx == cx >> 15 {
                        if jx < px {
                            jx += 1;
                        } else if px < jx {
                            jx -= 1;
                        }
                    }
                }
                self.actors[cur].route.steps.push(super::RouteStep {
                    x: jx,
                    y: jy,
                    facing: 5,
                    speed: 0x100 << 5,
                    ..Default::default()
                });
            }
            self.forget_interlocutor(cur);
            if self.actors[cur].mode != 9 {
                self.actors[cur].mode = 9;
            }
        }
    }

    /// La tête d'`AdvFieldActorsUpdate` : le joueur qui franchit un passage lance le fondu au
    /// noir de l'écran du haut (pas de 1/8, après 4 tours, 8 si la case visée est à moins d'une
    /// case et demie) et l'état 0x17.
    pub(super) fn cross_warps(&mut self) {
        let busy = self.fades[1].active && matches!(self.state, 0x17 | 0x19 | 0x1B);
        // La tête du groupe du joueur (`D + 0x110A`).
        let p = self.scene.party_head;
        if busy || !self.warps_enabled || p >= self.actors.len() || !self.check_map_warp(p) {
            return;
        }
        let a = &self.actors[p];
        let near = (a.target[0] - a.x).abs() + (a.target[1] - a.y).abs() < 0x18000;
        self.fades[1].start_after(true, false, STEP_EIGHTH, if near { 8 } else { 4 });
        self.state = 0x17;
        self.record_party_order();
        self.bgm_stop_if_changed();
    }

    /// `AdvMapBgmStopIfChanged`, au départ vers une autre carte (passage franchi ou `ChangeMap`) :
    /// la musique coupée en fondu (0xF) si le script n'en retient pas une (`D + 0x2FD` nul) et
    /// que la carte visée en a une autre que la musique retenue (`D + 0x300`) `[CRA][code lu ;
    /// CONFIRMÉ EXP-073 : relevé du son du jour 1]`.
    pub(super) fn bgm_stop_if_changed(&mut self) {
        let table = &self.scene.map_musics;
        let music = match (&self.named_map, self.next_map) {
            // La carte par son nom (ou son fichier), comme son chargement.
            (Some(name), _) if self.state == 0x19 => table
                .iter()
                .find(|(n, file, _)| n == name.as_bytes() || file == name)
                .map(|m| m.2),
            (_, Some((target, _))) => table.get(target).map(|m| m.2),
            _ => None,
        };
        if let Some(music) = music
            && self.scene.music_flag == 0
            && self.scene.music_seq != music
        {
            self.sounds.push(crate::sound::SoundRequest::Music(
                crate::sound::Music::Stop { fade: 15 },
            ));
        }
    }

    /// Le passage à charger : la carte visée et l'arrivée, quand le fondu au noir d'un passage
    /// franchi est fini (`AdvDirectorMapLoadStates`, état 0x17) ; le jeu passe alors 7 tours à
    /// changer de carte, le dernier finissant par l'entrée ([`Field::enter`]).
    pub fn loading(&self) -> Option<(usize, Approach)> {
        (self.state == 0x17 && !self.fades[1].active)
            .then_some(self.next_map)
            .flatten()
    }

    /// Le jour à recharger (`SetDay`), quand le fondu au noir de l'état 0x1B est fini : le
    /// script `director` du jour joue ses événements automatiques, puis la carte (celle que
    /// vise un `ChangeMap` de ces événements, sinon la même) est chargée.
    pub fn loading_day(&self) -> Option<u16> {
        (self.state == 0x1B && !self.fades[1].active).then_some(self.scene.day)
    }

    /// La carte nommée par `ChangeMap` à charger, quand le fondu au noir de l'état 0x19 est fini
    /// (le changement se fait comme pour un passage, sans arrivée).
    pub fn loading_named(&self) -> Option<&str> {
        (self.state == 0x19 && !self.fades[1].active)
            .then_some(self.named_map.as_deref())
            .flatten()
    }

    /// `AdvScriptCmdAreaTrigger` pour le déclencheur n° `i` (octets `t`) : le joueur libre et
    /// présent dont la boîte (`AdvActorHitRect` mode 3 ; en mode « examiner », `+2`, étendue
    /// de la boîte devant lui, mode 4, et A demandé) touche la zone : un rectangle en cases
    /// (`+8` ± `+0xC`, `+0x10` ± `+0x14`, signes `+0x18` et `+0x19`, taille `+0x1A` × `+0x1B`)
    /// ou le passage n° `+8` (`+3` non nul). Une zone franchie est retenue (`D + 0x1B0`, 4
    /// places) et ne repart qu'après en être sorti ; le joueur perd ses directions (EXP-072).
    pub(super) fn area_trigger(&mut self, i: usize, t: &[u8; 0x20]) -> bool {
        let p = self.player;
        let Some(hero) = self.actors.get(p) else {
            return false;
        };
        if hero.free == 0 || !hero.present {
            return false;
        }
        let word = |at: usize| i32::from_le_bytes([t[at], t[at + 1], t[at + 2], t[at + 3]]);
        let (x0, y0, x1, y1) = if t[3] == 0 {
            let mut v = [word(8), word(0xC), word(0x10), word(0x14)];
            if let Some(mut c) = self.ctx() {
                for (k, kind) in [t[4], t[5], t[6], t[7]].into_iter().enumerate() {
                    v[k] = c.vm.operand(&mut c.world, kind, v[k]).unwrap_or(0);
                }
            }
            let x = v[0] + if t[0x18] == 1 { v[1] } else { -v[1] };
            let y = v[2] + if t[0x19] == 1 { v[3] } else { -v[3] };
            (x, y, x + i32::from(t[0x1A]), y + i32::from(t[0x1B]))
        } else {
            let Some(w) = usize::try_from(word(8))
                .ok()
                .and_then(|k| self.warps.get(k))
            else {
                return false;
            };
            (w.x, w.y, w.x + w.w, w.y + w.h)
        };
        // Les boîtes en `fx32` : celle du corps, et celle devant lui (orientation).
        let hero = &self.actors[p];
        let [bx, by, bw, bh] = HIT_RECTS[hero.rect.min(3)];
        let (mut x, mut y, mut w, mut h) = (
            ((bx * 8 - 16) << 12) + hero.x,
            ((by * 8 - 32) << 12) + hero.y,
            bw << 15,
            bh << 15,
        );
        let examine = t[2] != 0;
        if examine {
            let [fx, fy, fw, fh] = super::scene_play::TALK_RECTS[hero.facing.clamp(0, 3) as usize];
            let (px, py) = (
                ((fx * 8 - 16) << 12) + hero.x,
                ((fy * 8 - 32) << 12) + hero.y,
            );
            if x == px {
                h += fh << 15;
            }
            if y == py {
                w += fw << 15;
            }
            x = x.min(px);
            y = y.min(py);
        }
        let me = Some(i);
        let list = &mut self.scene.areas;
        let outside =
            x >= x1 * 0x8000 || x + w <= x0 * 0x8000 || y >= y1 * 0x8000 || y + h <= y0 * 0x8000;
        if outside {
            // L'oubli du jeu : seulement si la zone est en tête de la liste, qui glisse alors.
            for k in 0..3 {
                if (list[k].is_some() || list[k + 1].is_none()) && list[k] != me {
                    return false;
                }
                list[k] = list[k + 1];
                list[k + 1] = None;
            }
            return false;
        }
        // La première place vide, sauf si la zone est retenue avant.
        let mut free_slot = None;
        for (k, slot) in list.iter().enumerate() {
            if *slot == me {
                break;
            }
            if slot.is_none() {
                free_slot = Some(k);
                break;
            }
        }
        let fire = if examine {
            self.pad.pressed & keys::A != 0
        } else {
            free_slot.is_some()
        };
        if !fire {
            return false;
        }
        if !examine && let Some(k) = free_slot {
            self.scene.areas[k] = me;
        }
        self.actors[p].move_bits = 0;
        true
    }

    /// La tête d'`AdvDirectorMapLoadStates` hors chargement : les états 0x16 et 0x18 (la fin
    /// d'une entrée) rendus à 0 dès que le fondu de l'écran du haut est fini. Le tour qui finit
    /// le chargement ne la refait pas.
    pub(super) fn entry_states(&mut self) {
        if std::mem::take(&mut self.just_entered) {
            return;
        }
        if matches!(self.state, 0x16 | 0x18 | 0x1A) && !self.fades[1].active {
            self.state = 0;
        }
    }
}
