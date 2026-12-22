//! L'écran d'avant-combat contre le jeu (EXP-070, 11.4) : chaque passage par l'écran dans les
//! deux films (`npc_film.lua`, lignes `RQ` la demande, `RT` l'écran à l'entrée de
//! `ReadyScreenStep`, `RG` la manette lue) est rejoué par `hadron_sim::ready`, tour par tour.
//!
//! Image : l'antichambre filmée ; on la refait porte par porte et on compare chaque tour.
//!
//! Sans relevé, le test l'annonce et s'arrête.

use hadron_sim::ready::Ready;

const FILMS: [&str; 3] = [
    "traces/npc/lose/npc_film.log",
    "traces/npc/win/npc_film.log",
    // La sortie par *Quit*, *Yes* (2026-12-02).
    "traces/npc/quit/npc_film.log",
];

/// Un tour relevé : image, les champs de l'écran, la manette appuyée (`g_pad + 2`).
struct Line {
    image: i64,
    fields: Vec<i64>,
    pressed: u16,
}

/// Les passages par l'écran : la demande (ses mots) et ses tours.
fn sessions(text: &str) -> Vec<(Vec<u32>, Vec<Line>)> {
    let mut out: Vec<(Vec<u32>, Vec<Line>)> = Vec::new();
    for line in text.lines() {
        let f: Vec<&str> = line.split(';').collect();
        match f[0] {
            "RQ" => out.push((
                f[2..]
                    .iter()
                    .map(|w| u32::from_str_radix(w, 16).expect("mot"))
                    .collect(),
                Vec::new(),
            )),
            "RT" => out.last_mut().expect("demande").1.push(Line {
                image: f[1].parse().expect("image"),
                fields: f[2..].iter().map(|v| v.parse().expect("champ")).collect(),
                pressed: 0,
            }),
            "RG" => {
                let w1 = u32::from_str_radix(f[1], 16).expect("mot");
                // `g_pad` relevé en mots de 32 bits : le demi-mot `+2` (appuyées) est le haut du
                // premier mot.
                out.last_mut()
                    .expect("demande")
                    .1
                    .last_mut()
                    .expect("tour")
                    .pressed = (w1 >> 16) as u16;
            }
            _ => {}
        }
    }
    out
}

/// Nos champs dans l'ordre de la ligne `RT` (sans `FramesSinceLastTick`).
fn ours(r: &Ready) -> Vec<i64> {
    vec![
        r.result.into(),
        i64::from(r.ready),
        r.effects.into(),
        r.index.into(),
        r.state.into(),
        r.row.into(),
        r.question.into(),
        r.page.into(),
        r.kind_a.into(),
        r.kind_b.into(),
        i64::from(r.quit_allowed),
    ]
}

#[test]
fn the_ready_screen_matches_the_game_tour_by_tour() {
    for film in FILMS {
        let Ok(text) = std::fs::read_to_string(crate::files::repo_root().join(film)) else {
            eprintln!("relevé {film} absent : test sauté");
            return;
        };
        let mut total = 0;
        for (n, (request, lines)) in sessions(&text).into_iter().enumerate() {
            let back = (request[2] != 0).then_some(request[3] as i32);
            let mut ready = Ready::new(request[0] as i32, back);
            for (k, line) in lines.iter().enumerate() {
                let game = &line.fields[..11];
                assert_eq!(
                    ours(&ready),
                    game,
                    "{film}, passage {n}, tour {k} (image {}) : nous {:?} jeu {game:?}",
                    line.image,
                    ours(&ready)
                );
                let frames = line.fields[11] as i32;
                ready.step(line.pressed, frames);
                total += 1;
            }
        }
        eprintln!("{film} : {total} tours identiques");
    }
}
