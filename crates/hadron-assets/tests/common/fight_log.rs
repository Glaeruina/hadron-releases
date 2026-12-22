//! Le carnet d'un combat (`garage.log` de `npc_film.lua`) : ses tours et ses deux Robos, lus par
//! les juges de la logique (`hadron-assets`) et par ceux de la boucle (`hadron-client`).

use hadron_sim::training::Training;

use super::{Bytes, hex};

/// Un tour de combat relevé : image, tour, phase, générateur, les deux Robos, nos touches.
pub struct FightTour<'a> {
    pub image: i64,
    pub phase: i32,
    pub rand: u32,
    pub robos: Vec<Vec<&'a str>>,
    pub held: Option<u16>,
    /// La jauge de Fusion pure de chaque Robo (lignes `QS`, M6-b : `garage_film.lua`), vide
    /// dans les relevés d'avant.
    pub souls: Vec<SoulSeen>,
}

/// La jauge de Fusion pure d'un Robo (`S + 0x2C8`) : automatique (`+4`), état (`+8`), jauge
/// (`+0xC`), permise (`+0x20`).
pub type SoulSeen = (i32, i32, i32, i32);

pub fn fights(text: &str) -> Vec<Vec<FightTour<'_>>> {
    let mut out: Vec<Vec<FightTour>> = Vec::new();
    for line in text.lines() {
        let f: Vec<&str> = line.split(';').collect();
        match f[0] {
            // Un départ de match (3 champs) ; à 4 champs, un changement du bloc de partie
            // (*Polish Robo*, garage_film.lua) qui porte la même lettre.
            "M" if f.len() == 3 => out.push(Vec::new()),
            "K" => out.last_mut().expect("combat").push(FightTour {
                image: f[1].parse().expect("image"),
                phase: f[3].parse().expect("phase"),
                rand: hex(f[4]),
                robos: Vec::new(),
                held: None,
                souls: Vec::new(),
            }),
            "QS" => {
                if let Some(t) = out.last_mut().and_then(|c| c.last_mut()) {
                    let w = |k: usize| u32::from_str_radix(f[2 + k], 16).expect("mot") as i32;
                    t.souls.push((w(1), w(2), w(3), w(8)));
                }
            }
            "Q" => {
                if let Some(t) = out.last_mut().and_then(|c| c.last_mut()) {
                    t.robos.push(f[2..].to_vec());
                }
            }
            "J" => {
                if let Some(t) = out.last_mut().and_then(|c| c.last_mut()) {
                    t.held = Some(hex(f[2]) as u16);
                }
            }
            _ => {}
        }
    }
    out
}

/// Place, élan, état d'animation, PV.
pub type Seen = ([i32; 3], [i32; 3], i32, i32);

pub fn seen_game(words: &[&str]) -> Seen {
    let b = Bytes::robo(words);
    (
        b.vec(0x70).raw(),
        b.vec(0x7C).raw(),
        b.i32(0x48),
        b.i32(0x34),
    )
}

/// La jauge des deux Robos de `t`, comme les lignes `QS` (sans Fusion : `(0, 0, 0, 0)`).
pub fn souls_ours(t: &Training) -> [SoulSeen; 2] {
    let seen = |f: Option<&hadron_sim::training::Fusion>| {
        f.map_or((0, 0, 0, 0), |f| {
            (
                i32::from(f.soul.automatic),
                f.soul.state.raw(),
                f.soul.gauge,
                i32::from(f.soul.allowed),
            )
        })
    };
    let foe = t.foe.as_ref().expect("adversaire");
    [seen(t.fusion.as_ref()), seen(foe.fusion.as_ref())]
}

pub fn seen_ours(t: &Training) -> [Seen; 2] {
    let foe = t.foe.as_ref().expect("adversaire");
    [
        (
            t.mover.walker.position.raw(),
            t.mover.walker.velocity.raw(),
            t.animator.state,
            t.health.hp,
        ),
        (
            foe.mover.walker.position.raw(),
            foe.mover.walker.velocity.raw(),
            foe.animator.state,
            foe.health.hp,
        ),
    ]
}
