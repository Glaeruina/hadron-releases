//! L'état de la carte rangé dans le bloc de partie (EXP-067, Save, partie e1 ; fiche
//! `docs/re/systems/save-menu.md`) : `AdvDirectorStateStore`, pour ce que notre simulation
//! connaît `[CRA][code lu ; CONFIRMÉ EXP-067]`.
//!
//! Image : avant d'écrire la cartouche, le jeu prend une photo de la carte (qui est où, tourné
//! vers où, par où le héros est passé) et la colle dans le carnet de la partie ; au retour, il
//! remet chacun à sa place d'après la photo.
//!
//! Le lecteur du script est rangé aussi (sa commande, sa pile, le dernier déclencheur parti, les
//! drapeaux « une fois », la table des personnages du script, les noms des variables 0x36 et
//! 0x37, la musique retenue, la mer, le côté de l'orateur), et repris d'une puce par
//! [`restore_script_state`] (l'après-jeu : la partie écrite par « à suivre » reprend la scène de
//! la chambre). Une partie relue recrée ses personnages d'après la photo, jamais d'après le script
//! ([`resume_map`]).

use hadron_rom::Rom;
use hadron_sim::adventure::{Actor, Door, Field, Route, RouteStep};

use crate::AssetError;

/// Où vont les choses dans le bloc de partie (adresse en mémoire − `0x020CB4E8`).
mod at {
    /// Les variables d'origine (`ScriptTempVarGet`, `0x020CE80C`, 256 mots).
    pub const TEMPS: usize = 0x3324;
    /// `g_mapStateStored` (`0x020CEC10`) ; le n° de la carte rangée (`0x020CEC18`).
    pub const STORED: usize = 0x3728;
    /// La carte visée (`0x020CEC14`, `D + 0x1A0` : celle que `AdvDirectorInit` recharge).
    pub const TARGET: usize = 0x372C;
    pub const MAP: usize = 0x3730;
    /// Les portes (`0x020CEC1C`, `D + 0xE44` ; 5 rangées, aucune carte n'en a plus).
    pub const DOORS: usize = 0x3734;
    pub const DOOR_SIZE: usize = 0x28;
    pub const DOOR_COUNT: usize = 5;
    /// Les ordres des cellules animées (`0x020CEDAC`, 10 mots).
    pub const CELLS: usize = 0x38C4;
    /// Les fiches des personnages (`0x020CEDD8`), de `0x6C` octets.
    pub const ACTORS: usize = 0x38F0;
    pub const ACTOR_SIZE: usize = 0x6C;
    /// L'état du directeur, le nombre de personnages, le personnage joué (`0x020D082C`,
    /// `0x020D0830`, `0x020D0834`).
    pub const STATE: usize = 0x5344;
    pub const COUNT: usize = 0x5348;
    pub const PLAYER: usize = 0x534C;
    /// La caméra suit un personnage (`AdvDirector + 0x4A0C`, 1 ; 0 : arrêtée sur sa place).
    pub const FOLLOWS: usize = 0x53B8;
    /// Le personnage suivi par la caméra (`AdvDirector + 0x4A10`) et sa place (`+ 0x4A04`,
    /// `+ 0x4A08`).
    pub const FOLLOWED: usize = 0x53BC;
    pub const FOLLOWED_X: usize = 0x53C0;
    pub const FOLLOWED_Y: usize = 0x53C4;
    /// Le lecteur du script (`AdvDirectorStateStore`, repris par `AdvScriptLoadDay`) : le n° du
    /// script (`0x020D0838`), les drapeaux « une fois » (`0x020D084C`, 10 mots, `D + 0x2ED`), la
    /// table des personnages du script (`0x020D0728`, `D + 0x1D0`), la commande en décalage
    /// dans le code (`0x020D0874`, 0 : aucune), le dernier déclencheur en décalage dans sa
    /// section (`0x020D0878`), les passages permis (`0x020D087C`, `D + 0x1A6`), la pile
    /// (`0x020D0880`, 8 mots).
    pub const SCRIPT_INDEX: usize = 0x5350;
    /// Les zones franchies retenues (`0x020D083C`, 4 mots, `D + 0x1B0` : le décalage du
    /// déclencheur dans sa section, −1 : aucune).
    pub const AREAS: usize = 0x5354;
    pub const ONCE: usize = 0x5364;
    pub const SCRIPT_ACTORS: usize = 0x5240;
    pub const PC: usize = 0x538C;
    pub const TRIGGER: usize = 0x5390;
    pub const WARPS: usize = 0x5394;
    pub const CALLS: usize = 0x5398;
    /// Le dernier côté donné du portrait (`0x020D08B1`, `D + 0x38A`) ; la musique retenue
    /// (`0x020D08CA` drapeau `D + 0x2FD`, `0x020D08CC` séquence `D + 0x300`) ; les noms des
    /// variables 0x36 et 0x37 (`0x020D08D4`, `0x020D08DB`, 7 octets, `D + 0x1120`, `D + 0x1127`) ;
    /// la mer qui défile seule (`0x020D08E2`, `D + 0x2FC`).
    pub const SIDE: usize = 0x53C9;
    /// Le dernier orateur (`0x020D08B0`, `D + 0x389`, 0xFF : aucun ; remis à 0xFF à la reprise).
    pub const LAST_SPEAKER: usize = 0x53C8;
    pub const MUSIC_FLAG: usize = 0x53E2;
    pub const MUSIC_SEQ: usize = 0x53E4;
    pub const NAMES: [usize; 2] = [0x53EC, 0x53F3];
    pub const SEA: usize = 0x53FA;
    /// L'interlocuteur, son orientation, son mode (`0x020D08E4`, `D + 0x1130` ; relus, puis
    /// aussitôt remis à −1). (L'étiquette des répliques, `0x53CA`, n'est pas écrite : chaque
    /// réplique la cherche de nouveau, `AdvScriptFindLabelAt`.)
    pub const HELD: usize = 0x53FC;
    /// Le dernier fondu de palette (`g_lastPalFade`, `0x020D08F0`, 6 mots : groupe, mode, départ
    /// −1, arrivée, durée, 0) ; le tangage retenu (`g_lastBgScrollPreset`, `0x020D0908` : n°,
    /// groupe, durée, vitesse ; `g_bgScrollKept`, `0x020D0910`).
    pub const PAL_FADE: usize = 0x5408;
    pub const SCROLL: usize = 0x5420;
    pub const SCROLL_KEPT: usize = 0x5428;
}

/// La taille d'un déclencheur dans sa section du fichier de script.
const TRIGGER_SIZE: usize = hadron_sim::adventure::director::TRIGGER;

/// Les pas d'un trajet (`+0xE8`).
const ROUTE_STEPS: usize = 10;

/// `MSL_Strcpy` : le texte et son `00` final ; la suite garde d'anciennes lettres, comme au jeu.
fn put_text(block: &mut [u8], at: usize, text: &[u8]) {
    block[at..at + text.len()].copy_from_slice(text);
    block[at + text.len()] = 0;
}

/// Le texte rangé en `at`, jusqu'à son `00` (au plus `max` octets).
fn get_text(block: &[u8], at: usize, max: usize) -> &[u8] {
    let bytes = &block[at..at + max];
    &bytes[..bytes.iter().position(|&b| b == 0).unwrap_or(max)]
}

fn put_i32(block: &mut [u8], at: usize, v: i32) {
    block[at..at + 4].copy_from_slice(&v.to_le_bytes());
}

fn put_i16(block: &mut [u8], at: usize, v: i32) {
    block[at..at + 2].copy_from_slice(&(v as i16).to_le_bytes());
}

/// Les bits `mask` (déjà décalés) du mot de 32 bits en `at` remplacés par `value << shift`.
fn put_bits(block: &mut [u8], at: usize, shift: u32, mask: u32, value: u32) {
    let word = u32::from_le_bytes(block[at..at + 4].try_into().expect("4 octets"));
    let word = (word & !(mask << shift)) | ((value & mask) << shift);
    block[at..at + 4].copy_from_slice(&word.to_le_bytes());
}

/// Les variables de partie : le jeu les tient dans le bloc même ; notre carte en garde une copie
/// (le script les écrit), rendue au bloc quand la carte est rangée ou qu'un écran les lit.
pub fn store_game_vars(block: &mut [u8], vars: &[i32]) {
    for (n, &v) in vars.iter().enumerate() {
        put_i32(block, crate::game_var_at(n), v);
    }
}

/// `AdvDirectorStateStore` dans `block` (le bloc de partie, 0x56B8 octets), l'état du
/// directeur valant `state` (Save le met à 0 : la partie reprendra à pied, menu fermé), et les
/// variables de partie de la carte.
pub fn store_map_state(block: &mut [u8], field: &Field, state: i32) {
    store_game_vars(block, &field.scene.vars);
    crate::store_system_values(block, &field.scene.system);
    block[at::STORED] = 1;
    put_i32(block, at::TARGET, field.map as i32);
    put_i32(block, at::MAP, field.map as i32);
    put_i32(block, at::STATE, state);
    put_i32(block, at::COUNT, field.actors.len() as i32);
    put_i32(block, at::PLAYER, field.player as i32);
    put_i32(block, at::FOLLOWED, field.followed as i32);
    let (pan, followed) = (&field.scene.pan, &field.actors[field.followed]);
    let (x, y) = if pan.free {
        pan.center
    } else {
        (followed.x, followed.y)
    };
    put_i32(block, at::FOLLOWS, i32::from(!pan.free));
    put_i32(block, at::FOLLOWED_X, x);
    put_i32(block, at::FOLLOWED_Y, y);
    store_doors(block, field);
    for (i, a) in field.actors.iter().enumerate() {
        // `AdvActorsSnapshotStore` : une fiche de 0x6C octets par personnage.
        let f = at::ACTORS + i * at::ACTOR_SIZE;
        // Son fichier chibi (le début de sa fiche `perform/actor`) et son nom.
        let sheets = field.scene.program.as_ref().map(|p| &p.sheets);
        if let Some(sheet) = sheets.and_then(|s| s.get(&a.name)) {
            put_text(block, f, sheet.chibi.as_bytes());
        }
        // (Vide : une carte montée d'une photo, dans un juge.)
        if !a.name.is_empty() {
            put_text(block, f + 9, a.name.as_bytes());
        }
        block[f + 0x19] = a.index;
        block[f + 0x1A] = a.leader;
        block[f + 0x1B] = a.move_order as u8;
        block[f + 0x1C] = a.move_bits;
        let flags = f + 0x24;
        put_bits(block, flags, 0, 1, u32::from(a.free));
        put_bits(block, flags, 1, 1, u32::from(a.solid));
        put_bits(block, flags, 2, 1, u32::from(a.route.forced));
        put_bits(block, flags, 3, 3, u32::from(a.talk_turn));
        put_bits(block, flags, 9, 3, u32::from(a.portrait_side));
        put_bits(block, flags, 15, 3, a.route.forced_facing as u32);
        put_i32(block, f + 0x20, a.chibi_mask as i32);
        put_bits(block, flags, 5, 1, u32::from(a.push_ready));
        put_bits(block, flags, 6, 1, u32::from(a.pushable));
        put_bits(block, flags, 7, 1, u32::from(a.present));
        put_bits(block, flags, 11, 3, a.facing as u32);
        put_bits(block, flags, 13, 3, a.prev_facing as u32);
        put_bits(block, flags, 17, 7, a.facing_plus1 as u32);
        put_bits(block, flags, 20, 3, u32::from(a.blocked_mark));
        put_bits(block, flags, 31, 1, u32::from(a.anim_held));
        // La séquence du chibi (`+8` du sprite) et son lecteur allumé.
        if let Some(Some(chibi)) = field.chibis.get(usize::from(a.index)) {
            put_bits(block, flags, 25, 0x3F, chibi.sequence as u32);
            put_bits(block, flags, 8, 1, u32::from(chibi.active));
        }
        block[f + 0x28] = (a.x >> 15) as u8;
        block[f + 0x29] = (a.y >> 15) as u8;
        block[f + 0x2A] = 0;
        for (k, t) in a.trail.iter().enumerate() {
            block[f + 0x2E + k] = (t >> 15) as u8;
        }
        block[f + 0x38] = a.walk_speed as u8;
        store_route(block, f, a);
    }
    store_script_state(block, field);
}

/// Les portes et les ordres des cellules animées. Une place sans porte garde les rectangles du
/// genre 0 (`AdvDirectorInit`).
fn store_doors(block: &mut [u8], field: &Field) {
    for n in 0..at::DOOR_COUNT {
        let d = at::DOORS + n * at::DOOR_SIZE;
        let door = field.doors.get(n);
        let shown = door.copied().unwrap_or_else(|| Door::new(0, 0));
        put_i32(block, d, i32::from(door.is_some()));
        put_i32(block, d + 4, i32::from(shown.open));
        put_i32(block, d + 8, i32::from(shown.triggered));
        put_i32(block, d + 0xC, i32::from(shown.forced));
        put_i32(block, d + 0x10, shown.cell as i32);
        // Sans porte, la place garde celle d'une carte d'avant.
        let place = door.map(|d| field.door_place(d));
        for (k, v) in place.into_iter().flat_map(|(x, y)| [x, y]).enumerate() {
            put_i16(block, d + 0x14 + 2 * k, v);
        }
        for (k, v) in shown.wall.into_iter().chain(shown.zone).enumerate() {
            put_i16(block, d + 0x18 + 2 * k, v);
        }
    }
    for n in 0..10 {
        let word = field.cells.get(n).map_or(0, |c| c.control);
        put_i32(block, at::CELLS + 4 * n, word as i32);
    }
}

/// Le mode et le trajet imposé d'un personnage dans sa fiche `f` : le pas courant, leur nombre,
/// l'attente, le départ, puis un mot par pas.
fn store_route(block: &mut [u8], f: usize, a: &Actor) {
    let (word, r) = (f + 0x3C, &a.route);
    put_bits(block, word, 0, 0xF, u32::from(a.mode));
    put_bits(block, word, 4, 0xF, r.step as u32);
    put_bits(block, word, 8, 0xF, r.steps.len() as u32);
    put_bits(block, word, 12, 0x7FFF, r.wait as u32);
    if let Some(first) = r.steps.first().filter(|s| s.turn.is_some()) {
        put_i16(block, f + 0x40, first.x);
        put_i16(block, f + 0x42, first.y);
    }
    for (k, s) in r.steps.iter().take(ROUTE_STEPS).enumerate() {
        let at = f + 0x44 + 4 * k;
        put_bits(block, at, 4, 0xF, s.facing as u32);
        match s.turn {
            None => {
                put_bits(block, at, 0, 0xF, 0);
                // La vitesse du jeu est la nôtre sans ses 5 bits (`× 0x20` au pas) ; il en range
                // l'octet haut.
                block[at + 1..at + 4].copy_from_slice(&[
                    s.x as u8,
                    s.y as u8,
                    (s.speed >> 5 >> 8) as u8,
                ]);
            }
            Some(turn) => {
                put_bits(block, at, 0, 0xF, 1);
                put_bits(block, at, 8, 0x3FF, turn as u32);
                put_bits(block, at, 18, 0x3F, s.toward as u32);
            }
        }
    }
}

/// Le trajet rangé dans la fiche `f` (`AdvActorsSnapshotRestore`, `AdvActorRouteFillPositions` :
/// un pas d'attente est à la case du pas d'avant, le premier au départ du trajet).
fn read_route(block: &[u8], f: usize) -> Route {
    let word = get_i32(block, f + 0x3C) as u32;
    let origin = |k: usize| i32::from(u16::from_le_bytes([block[f + k], block[f + k + 1]]));
    let (mut x, mut y) = (origin(0x40), origin(0x42));
    let flags = get_i32(block, f + 0x24) as u32;
    let steps = (0..((word >> 8) & 0xF) as usize)
        .map(|k| {
            let w = get_i32(block, f + 0x44 + 4 * k);
            let facing = i32::from(w as i8 >> 4);
            if w & 0xF == 0 {
                (x, y) = (i32::from((w >> 8) as i8), i32::from((w >> 16) as i8));
                RouteStep {
                    x,
                    y,
                    facing,
                    speed: (w >> 24) << 8 << 5,
                    ..RouteStep::default()
                }
            } else {
                RouteStep {
                    x,
                    y,
                    facing,
                    turn: Some(w << 14 >> 22),
                    toward: ((w >> 18) & 0x3F) as usize,
                    ..RouteStep::default()
                }
            }
        })
        .collect();
    Route {
        steps,
        step: ((word >> 4) & 0xF) as usize,
        forced_facing: ((flags >> 15) & 3) as i32,
        forced: flags & 4 != 0,
        passed: false,
        wait: ((word >> 12) & 0x7FFF) as i32,
    }
}

/// Le lecteur du script dans l'état rangé (voir [`at::PC`]) ; la pile en décalages dans le code,
/// comme au jeu (`AdvScriptCallPush`). Une carte n'a qu'un script, le n° 0 (`AdvScriptLoadDay` ne
/// remplit que la première des 10 places, le nombre `D + 0x1A5` vaut 1) `[CRA][code lu]`.
fn store_script_state(block: &mut [u8], field: &Field) {
    let scene = &field.scene;
    block[at::SIDE] = scene.portrait.side;
    block[at::LAST_SPEAKER] = scene.portrait.last.map_or(0xFF, |n| n as u8);
    for (k, area) in scene.areas.iter().enumerate() {
        put_i32(
            block,
            at::AREAS + 4 * k,
            area.map_or(-1, |n| (n * TRIGGER_SIZE) as i32),
        );
    }
    block[at::MUSIC_FLAG] = scene.music_flag;
    put_i32(block, at::MUSIC_SEQ, scene.music_seq);
    block[at::SEA] = u8::from(scene.sea_auto);
    let held = scene.interlocutor;
    for (k, v) in held
        .map_or([-1, -1, 0], |(a, facing, mode)| {
            [a as i32, facing, i32::from(mode)]
        })
        .into_iter()
        .enumerate()
    {
        put_i32(block, at::HELD + 4 * k, v);
    }
    let fade = scene.pal_fades.last;
    let words = fade.map_or([0; 6], |(group, mode, target, duration)| {
        [i32::from(group), i32::from(mode), -1, target, duration, 0]
    });
    for (k, v) in words.into_iter().enumerate() {
        put_i32(block, at::PAL_FADE + 4 * k, v);
    }
    // Le seul préréglage des scripts : le n° 11 du groupe 1, sa vitesse égale à sa durée.
    let [lo, hi] = (scene.scroll_kept.unwrap_or(0) as u16).to_le_bytes();
    let head = if scene.scroll_kept.is_some() {
        [11, 1]
    } else {
        [0, 3]
    };
    block[at::SCROLL..at::SCROLL + 6].copy_from_slice(&[head[0], head[1], lo, hi, lo, hi]);
    put_i32(
        block,
        at::SCROLL_KEPT,
        i32::from(scene.scroll_kept.is_some()),
    );
    block[at::WARPS] = u8::from(field.warps_enabled);
    let Some(p) = scene.program.as_ref() else {
        return;
    };
    for (n, &v) in p.temps.iter().enumerate() {
        put_i32(block, at::TEMPS + 4 * n, v);
    }
    put_i32(block, at::SCRIPT_INDEX, 0);
    let once = [p.entered, p.polled];
    for k in 0..10 {
        let flag = once.get(k).copied().unwrap_or(false);
        put_i32(block, at::ONCE + 4 * k, i32::from(flag));
    }
    block[at::SCRIPT_ACTORS..at::SCRIPT_ACTORS + 0x100].copy_from_slice(&p.actors);
    for (name, &at) in p.names.iter().zip(&at::NAMES) {
        let n = name.len().min(6);
        block[at..at + 7].fill(0);
        block[at..at + n].copy_from_slice(&name[..n]);
    }
    let pc = p.vm.pc.filter(|_| scene.script.is_some()).unwrap_or(0);
    put_i32(block, at::PC, pc as i32);
    put_i32(
        block,
        at::TRIGGER,
        p.cursor.map_or(0, |c| c * TRIGGER_SIZE) as i32,
    );
    for (k, &c) in p.vm.calls.iter().enumerate() {
        put_i32(block, at::CALLS + 4 * k, c as i32);
    }
}

/// `AdvScriptLoadDay` et `AdvDirectorInit` depuis l'état rangé d'une puce (après
/// [`restore_map_state`]) : les drapeaux « une fois », la table des personnages du script, les
/// noms des variables 0x36 et 0x37, la musique retenue, la mer, le côté de l'orateur ; si une
/// commande était en cours, le lecteur reposé dessus (sa pile, le dernier déclencheur parti, les
/// passages permis) : la scène reprend `[CRA][code lu ; CONFIRMÉ : relevé after_look]`.
pub fn restore_script_state(block: &[u8], field: &mut Field) {
    let scene = &mut field.scene;
    scene.portrait.side = block[at::SIDE];
    scene.music_flag = block[at::MUSIC_FLAG];
    scene.music_seq = get_i32(block, at::MUSIC_SEQ);
    scene.sea_auto = block[at::SEA] != 0;
    let word = |k: usize| get_i32(block, at::PAL_FADE + 4 * k);
    scene.pal_fades.last = (word(2) != 0).then(|| (word(0) as u8, word(1) as u8, word(3), word(4)));
    let frames = u16::from_le_bytes([block[at::SCROLL + 2], block[at::SCROLL + 3]]);
    scene.scroll_kept = (get_i32(block, at::SCROLL_KEPT) != 0).then_some(i32::from(frames));
    let Some(p) = scene.program.as_mut() else {
        return;
    };
    p.entered = get_i32(block, at::ONCE) != 0;
    p.polled = get_i32(block, at::ONCE + 4) != 0;
    p.actors
        .copy_from_slice(&block[at::SCRIPT_ACTORS..at::SCRIPT_ACTORS + 0x100]);
    for (name, &at) in p.names.iter_mut().zip(&at::NAMES) {
        *name = get_text(block, at, 7).to_vec();
    }
    let pc = get_i32(block, at::PC);
    if pc == 0 {
        return;
    }
    let mut calls = [0u32; 8];
    for (k, c) in calls.iter_mut().enumerate() {
        *c = get_i32(block, at::CALLS + 4 * k) as u32;
    }
    let cursor = usize::try_from(get_i32(block, at::TRIGGER)).unwrap_or(0) / TRIGGER_SIZE;
    field.warps_enabled = block[at::WARPS] != 0;
    for (k, area) in field.scene.areas.iter_mut().enumerate() {
        *area = usize::try_from(get_i32(block, at::AREAS + 4 * k))
            .ok()
            .map(|at| at / TRIGGER_SIZE);
    }
    field.resume_stored_script(pc as u32, calls, cursor);
}

/// Les variables d'origine rangées dans la partie (voir [`at::TEMPS`]).
pub(crate) fn script_temps(block: &[u8]) -> Vec<i32> {
    (0..256)
        .map(|n| get_i32(block, at::TEMPS + 4 * n))
        .collect()
}

/// `SaveGameBlockWrite` : le temps de jeu (bloc `+0x20`, 64 bits) augmenté de `ticks` tics du
/// compteur de la console (33 513 982 / 64 Hz) écoulés depuis la dernière lecture ou écriture.
pub fn add_play_time(block: &mut [u8], ticks: u64) {
    let now = u64::from_le_bytes(block[0x20..0x28].try_into().expect("8 octets"));
    block[0x20..0x28].copy_from_slice(&now.wrapping_add(ticks).to_le_bytes());
}

fn get_i32(block: &[u8], at: usize) -> i32 {
    i32::from_le_bytes(block[at..at + 4].try_into().expect("4 octets"))
}

/// La carte rangée dans `block` (`g_mapStateStored` et `MapGetCurrentId` rangé), s'il y en a
/// une.
pub fn stored_map(block: &[u8]) -> Option<usize> {
    (block[at::STORED] == 1).then(|| get_i32(block, at::MAP) as usize)
}

/// Le n° du personnage joué rangé dans la partie `block` (`g_mapStoredPlayer`), 0 s'il manque.
pub fn stored_player(block: &[u8]) -> usize {
    block.get(at::PLAYER..at::PLAYER + 4).map_or(0, |b| {
        usize::try_from(i32::from_le_bytes([b[0], b[1], b[2], b[3]])).unwrap_or(0)
    })
}

/// Les personnages de l'état rangé ont leur nom (celui du premier, le héros en général).
pub(crate) fn actors_named(block: &[u8]) -> bool {
    block[at::ACTORS + 9] != 0
}

/// La partie relue, montée d'après son état rangé (`AdvDirectorInit`, `AdvScriptLoadDay`) dans
/// `field`, la carte posée sans y entrer : les personnages recréés, les portes, les cellules, le
/// lecteur du script `[CRA][code lu]`.
pub fn resume_map(rom: &Rom, block: &[u8], field: &mut Field) -> Result<(), AssetError> {
    let count = usize::try_from(get_i32(block, at::COUNT))
        .unwrap_or(0)
        .min(0x3C);
    let mut actors = Vec::with_capacity(count);
    for i in 0..count {
        let name = get_text(block, at::ACTORS + i * at::ACTOR_SIZE + 9, 16);
        let name = String::from_utf8_lossy(name).into_owned();
        // Sa fiche, lue par son nom (`PerformListUser(0x12)`), même si le script du jour ne le
        // fait pas apparaître.
        let mut rect = 0;
        if let Some(p) = field.scene.program.as_mut().filter(|_| !name.is_empty()) {
            crate::script::load_actor(rom, p, &name)?;
            rect = p.sheets[&name].rect;
        }
        actors.push(Actor {
            index: block[at::ACTORS + i * at::ACTOR_SIZE + 0x19],
            rect,
            follower: 0xFF,
            name,
            ..Actor::default()
        });
    }
    field.mount_stored(actors);
    restore_map_state(block, field);
    restore_script_state(block, field);
    Ok(())
}

/// L'état rangé de la carte repris (`AdvActorsSnapshotRestore`, les portes) : si `block` porte
/// celui de la carte de `field` (`Field::map`) avec autant de personnages que `field`, chacun est
/// remis à sa place (sa case), avec ses orientations, ses drapeaux, sa traîne, son trajet, sa
/// vitesse de marche à 1,0, la séquence de son chibi (depuis sa première page) ; le personnage
/// joué et suivi, l'état du directeur, la caméra sur le personnage suivi. Rend vrai si la partie
/// a été reprise.
pub fn restore_map_state(block: &[u8], field: &mut Field) -> bool {
    if block[at::STORED] != 1
        || get_i32(block, at::MAP) != field.map as i32
        || get_i32(block, at::COUNT) != field.actors.len() as i32
    {
        return false;
    }
    let bits = |word: u32, shift: u32, mask: u32| (word >> shift) & mask;
    for (i, a) in field.actors.iter_mut().enumerate() {
        let f = at::ACTORS + i * at::ACTOR_SIZE;
        let flags = u32::from_le_bytes(block[f + 0x24..f + 0x28].try_into().expect("4 octets"));
        let char_at = |k: usize| i32::from(block[f + k] as i8);
        a.index = block[f + 0x19];
        a.chibi_mask = get_i32(block, f + 0x20) as u32;
        a.leader = block[f + 0x1A];
        a.move_order = char_at(0x1B);
        a.move_bits = block[f + 0x1C];
        a.free = bits(flags, 0, 1) as u8;
        a.solid = bits(flags, 1, 1) != 0;
        a.push_ready = bits(flags, 5, 1) != 0;
        a.pushable = bits(flags, 6, 1) != 0;
        a.talk_turn = bits(flags, 3, 3) as u8;
        a.portrait_side = bits(flags, 9, 3) as u8;
        a.route = read_route(block, f);
        a.present = bits(flags, 7, 1) != 0;
        a.facing = bits(flags, 11, 3) as i32;
        a.prev_facing = bits(flags, 13, 3) as i32;
        a.facing_plus1 = bits(flags, 17, 7) as i8;
        a.blocked_mark = bits(flags, 20, 3) as u8;
        a.anim_held = bits(flags, 31, 1) != 0;
        a.x = char_at(0x28) << 15;
        a.y = char_at(0x29) << 15;
        a.vel_x = char_at(0x2A);
        a.vel_y = char_at(0x2B);
        a.walk_speed = 0x1000;
        for k in 0..10 {
            a.trail[k] = char_at(0x2E + k) << 15;
        }
        a.mode = bits(u32::from(block[f + 0x3C]), 0, 0xF) as u8;
        if let Some(Some(chibi)) = field.chibis.get_mut(usize::from(a.index)) {
            chibi.sequence = bits(flags, 25, 0x3F) as usize;
            chibi.page = 0;
            chibi.time = 0;
            chibi.active = bits(flags, 8, 1) != 0;
        }
    }
    // Les portes viennent de la photo, pas de la fiche de la carte.
    field.doors = (0..at::DOOR_COUNT)
        .map(|n| at::DOORS + n * at::DOOR_SIZE)
        .take_while(|&at| get_i32(block, at) != 0)
        .map(|at| {
            let short = |k: usize| {
                let at = at + 0x18 + 2 * k;
                i32::from(i16::from_le_bytes([block[at], block[at + 1]]))
            };
            Door {
                open: get_i32(block, at + 4) != 0,
                triggered: get_i32(block, at + 8) != 0,
                forced: get_i32(block, at + 0xC) != 0,
                cell: get_i32(block, at + 0x10) as usize,
                kind: 0,
                wall: std::array::from_fn(short),
                zone: std::array::from_fn(|k| short(4 + k)),
            }
        })
        .collect();
    for (n, c) in field.cells.iter_mut().enumerate().take(10) {
        c.control = get_i32(block, at::CELLS + 4 * n) as u32;
    }
    field.state = get_i32(block, at::STATE);
    field.player = get_i32(block, at::PLAYER) as usize;
    field.stored_player = field.player;
    field.followed = get_i32(block, at::FOLLOWED) as usize;
    field.scene.pan.free = get_i32(block, at::FOLLOWS) == 0;
    field.scene.pan.center = (
        get_i32(block, at::FOLLOWED_X),
        get_i32(block, at::FOLLOWED_Y),
    );
    let f = &field.actors[field.followed];
    let (x, y) = if field.scene.pan.free {
        field.scene.pan.center
    } else {
        (f.x, f.y)
    };
    field.camera.follow(x, y);
    true
}
