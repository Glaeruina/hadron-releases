//! L'en-tête de départ d'un film : l'état du jeu au début de son premier pas (ligne
//! `#;départ`, `tools/bizhawk-lua/start_header.lua`, intermède « ménage et optimisation »,
//! palier 4).
//!
//! Image : la photo de l'échiquier avant de rejouer une partie. Sans elle, un test recompte
//! les coups depuis le début du relevé pour deviner où en sont les pièces ; avec elle, il les
//! pose directement. La photo est prise dans le code du jeu, à l'entrée d'`UpdateCamera` du
//! premier pas du film : un tour du jeu à cheval sur deux images de l'émulateur ne la fausse
//! pas.

use std::sync::Arc;

use hadron_fx::Vec3;
use hadron_sim::training::{ArenaGate, Training};

use crate::FilmError;

/// L'état du jeu au début du premier pas d'un film.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Start {
    /// L'image de l'émulateur où l'en-tête a été pris.
    pub frame: u32,
    /// La poussée du sol de nos deux Robos (`S + 0xA0`, EXP-036) : nous, puis l'adversaire.
    pub push: [Vec3; 2],
    /// Le compteur des réacteurs de nos deux Robos (`u16 S + 0x38AC`, EXP-050).
    pub jets: [u16; 2],
    /// L'image (`fx32`) des quatre animations du décor : squelette, visibilité, texture,
    /// matériau (EXP-047) ; `None` sans animation dans la case.
    pub clocks: [Option<i32>; 4],
    /// Les tours de la phase 5 (le combat) commencés, celui du premier pas compris.
    pub fight_turns: u32,
}

impl Start {
    /// L'en-tête du relevé `text`, s'il en a un (les relevés d'avant le palier 4 n'en ont
    /// pas).
    pub fn find(text: &str) -> Result<Option<Self>, FilmError> {
        for (i, line) in text.lines().enumerate() {
            if let Some(rest) = line.strip_prefix("#;départ;") {
                return Self::parse(rest)
                    .map(Some)
                    .map_err(|what| FilmError::Bad { line: i + 1, what });
            }
        }
        Ok(None)
    }

    /// `rest` : la ligne sans son début `#;départ;` (image, puis champs `nom=valeur`).
    fn parse(rest: &str) -> Result<Self, String> {
        let mut fields = rest.split(';');
        let frame = fields
            .next()
            .and_then(|f| f.parse().ok())
            .ok_or("image attendue")?;
        // Une liste de nombres séparés par des virgules (« - » : absent).
        let numbers = |value: &str| -> Result<Vec<Option<i64>>, String> {
            value
                .split(',')
                .map(|v| match v {
                    "-" => Ok(None),
                    _ => v
                        .parse()
                        .map(Some)
                        .map_err(|_| format!("nombre attendu, lu « {v} »")),
                })
                .collect()
        };
        let (mut push, mut jets, mut clocks, mut fight_turns) = (None, None, None, None);
        for field in fields {
            let (name, value) = field
                .split_once('=')
                .ok_or_else(|| format!("champ « nom=valeur » attendu, lu « {field} »"))?;
            let n = numbers(value)?;
            let all = |count: usize| -> Result<Vec<i64>, String> {
                if n.len() != count || n.iter().any(Option::is_none) {
                    return Err(format!("{name} : {count} nombres attendus, lu « {value} »"));
                }
                Ok(n.iter().flatten().copied().collect())
            };
            match name {
                "poussée" => {
                    let w = all(6)?;
                    let v =
                        |k: usize| Vec3::from_raw([w[k] as i32, w[k + 1] as i32, w[k + 2] as i32]);
                    push = Some([v(0), v(3)]);
                }
                "réacteurs" => {
                    let w = all(2)?;
                    jets = Some([w[0] as u16, w[1] as u16]);
                }
                "horloges" => {
                    if n.len() != 4 {
                        return Err(format!("horloges : 4 cases attendues, lu « {value} »"));
                    }
                    clocks = Some(std::array::from_fn(|k| n[k].map(|v| v as i32)));
                }
                "combat" => fight_turns = Some(all(1)?[0] as u32),
                // Un champ ajouté plus tard ne casse pas les lecteurs d'aujourd'hui.
                _ => {}
            }
        }
        Ok(Self {
            frame,
            push: push.ok_or("champ poussée absent")?,
            jets: jets.ok_or("champ réacteurs absent")?,
            clocks: clocks.ok_or("champ horloges absent")?,
            fight_turns: fight_turns.ok_or("champ combat absent")?,
        })
    }

    /// Pose cet état dans `training`, déjà armé de son arène (`with_terrain`, `with_arena`).
    pub fn apply(&self, training: &mut Training) {
        training.mover.surface.push = self.push[0];
        training.jets.counter = self.jets[0];
        if let Some(foe) = &mut training.foe {
            foe.mover.surface.push = self.push[1];
            foe.jets.counter = self.jets[1];
        }
        // L'interrupteur des pièces mobiles et des tapis : fermé avant le combat, il s'ouvre
        // au 2ᵉ tour de la phase 5 (EXP-036, relevé 10).
        training.arena_gate = match self.fight_turns {
            0 => ArenaGate::Closed,
            1 => ArenaGate::OpensNextTurn,
            _ => ArenaGate::Open,
        };
        // Les horloges du décor, en images entières (le jeu les avance de 1,0 par pas). Le jeu
        // les avance après son pas (`ArenaAnimStep`, après `CombatTick`), nous au début du
        // nôtre (`ArenaMotion::advance`) : l'image que le jeu dessine au premier pas est celle
        // de l'en-tête ; si notre premier pas avance (interrupteur déjà ouvert), on part donc
        // d'une image plus tôt (vérifié sur `stage015` : en-tête 30, ancienne reconstruction 29).
        let early = u16::from(training.arena_gate == ArenaGate::Open);
        let frame = |k: usize, length: u16| {
            let length = length.max(1);
            self.clocks[k].map(|v| ((v >> 12) as u16 % length + length - early) % length)
        };
        let arena = &mut training.arena;
        if let Some(decor) = &mut arena.decor
            && let Some(f) = frame(0, decor.clip.frame_count)
        {
            decor.frame = f;
        }
        for (k, clock) in [(2, &mut arena.textures), (3, &mut arena.materials)] {
            if let Some(clock) = clock
                && let Some(f) = frame(k, clock.length)
            {
                clock.frame = f;
            }
        }
        // Les collisions à l'image du décor (`with_arena` les avait posées à l'image 0).
        if training.arena.decor.is_some() {
            if let Some(terrain) = &mut training.terrain {
                training.arena.apply(&mut Arc::make_mut(terrain).world);
            }
            if let Some(foe) = &mut training.foe {
                training
                    .arena
                    .apply(&mut Arc::make_mut(&mut foe.params.terrain).world);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LINE: &str =
        "#;départ;5231;poussée=1,2,3,-4,0,6;réacteurs=17,3;horloges=40960,-,8192,-;combat=12";

    #[test]
    fn the_header_is_read() {
        let text = format!("#;début;5229\n{LINE}\nC;5231;…\n");
        let start = Start::find(&text).unwrap().expect("en-tête");
        assert_eq!(start.frame, 5231);
        assert_eq!(start.push[0], Vec3::from_raw([1, 2, 3]));
        assert_eq!(start.push[1], Vec3::from_raw([-4, 0, 6]));
        assert_eq!(start.jets, [17, 3]);
        assert_eq!(start.clocks, [Some(40960), None, Some(8192), None]);
        assert_eq!(start.fight_turns, 12);
    }

    #[test]
    fn no_header_is_not_an_error_but_a_broken_one_is() {
        assert_eq!(Start::find("#;début;1\nC;2\n"), Ok(None));
        let broken = "x\n#;départ;5231;poussée=1,2;réacteurs=1,2;horloges=-,-,-,-;combat=0\n";
        assert_eq!(
            Start::find(broken),
            Err(FilmError::Bad {
                line: 2,
                what: "poussée : 6 nombres attendus, lu « 1,2 »".to_string()
            })
        );
    }
}
