//! Le carnet `free.log` du combat libre de la borne (`free_probe.lua`, 12.5, EXP-073) : ses
//! tours d'écran, lus par le juge de la logique (`hadron-assets`) et par celui des images
//! (`hadron-client`).

use hadron_sim::adventure::Pad;

/// Un tour d'écran relevé : la manette lue, les images du tour d'avant, les mots de l'état à
/// l'entrée du pas, puis les sons et les tirages faits pendant le tour.
pub struct Tour {
    pub image: i64,
    pub frames: i32,
    pub pad: Pad,
    /// L'état du stylet (`TouchState`, `0x020C85CC`) : le relevé d'avant puis le courant (x, y,
    /// posé, validité), puis le couvercle.
    pub touch: [u16; 9],
    pub words: Vec<i64>,
    pub sounds: Vec<u8>,
    pub draws: Vec<u16>,
}

impl Tour {
    /// Le stylet du tour (`TouchState`) : posé au relevé d'avant, posé au courant (couvercle
    /// ouvert), et sa place.
    pub fn touch(&self) -> hadron_sim::garage::Touch {
        let t = &self.touch;
        hadron_sim::garage::Touch {
            was_down: t[2] != 0,
            down: t[6] != 0 && t[8] == 0,
            x: i32::from(t[4]),
            y: i32::from(t[5]),
        }
    }
}

/// Un passage dans le choix de l'arène : ses tours, le générateur à son ouverture, le nom
/// rendu (ligne `AN`, absente quand on quitte).
#[derive(Default)]
pub struct ArenaVisit {
    pub tours: Vec<Tour>,
    pub seed: Option<u32>,
    pub chosen: Option<String>,
}

/// Une ligne `AP` ou `EP` : l'image, les tics, 16 mots de manette, 9 du stylet, puis l'état.
pub fn tour(f: &[&str]) -> Tour {
    let hex = |v: &str| i64::from(u32::from_str_radix(v, 16).expect("hexa") as i32);
    let g: Vec<u16> = f[3..19]
        .iter()
        .map(|v| u16::from_str_radix(v, 16).expect("manette"))
        .collect();
    Tour {
        image: f[1].parse().expect("image"),
        frames: f[2].parse().expect("tics"),
        // (`g_pad` : `+2` appuyées, `+4` relâchées, `+6` tenues, `+8` les compteurs.)
        pad: Pad {
            pen: None,
            pressed: g[1],
            released: g[2],
            held: g[3],
            counters: std::array::from_fn(|k| g[4 + k]),
        },
        touch: std::array::from_fn(|k| f[19 + k].parse().expect("stylet")),
        words: f[28..].iter().map(|v| hex(v)).collect(),
        sounds: Vec::new(),
        draws: Vec::new(),
    }
}

/// Les passages dans le choix de l'arène d'un carnet.
pub fn arena_visits(text: &str) -> Vec<ArenaVisit> {
    let mut visits: Vec<ArenaVisit> = Vec::new();
    // Vrai tant que l'écran du choix de l'arène tourne (entre `A` et `AX`).
    let mut open = false;
    for line in text.lines() {
        let f: Vec<&str> = line.split(';').collect();
        match (f[0], open) {
            ("A", _) => {
                // Un tour qui charge des vignettes lourdes (5 ou 6 images) : la sonde croit l'écran
                // quitté puis rouvert ; c'est le même passage.
                let image: i64 = f[1].parse().expect("image");
                let last = visits.last().and_then(|v| v.tours.last());
                if last.is_none_or(|t| image - t.image > 8) {
                    visits.push(ArenaVisit::default());
                }
                open = true;
            }
            ("AX", _) => open = false,
            ("AP", true) => visits.last_mut().expect("passage").tours.push(tour(&f)),
            ("RN", true) => {
                let v = visits.last_mut().expect("passage");
                v.seed
                    .get_or_insert(u32::from_str_radix(f[2], 16).expect("générateur"));
            }
            ("AN", true) => visits.last_mut().expect("passage").chosen = Some(f[2].to_owned()),
            ("S", true) => {
                let t = visits.last_mut().and_then(|v| v.tours.last_mut());
                t.expect("tour").sounds.push(f[3].parse().expect("son"));
            }
            ("X", true) => {
                let t = visits.last_mut().and_then(|v| v.tours.last_mut());
                t.expect("tour").draws.push(f[2].parse().expect("tirage"));
            }
            _ => {}
        }
    }
    visits
}

/// Un passage dans l'écran FREE BATTLE : ses tours, le générateur à son ouverture, et la
/// demande qu'il rend (ligne `EQ` : ses neuf mots, mes pièces, celles du CPU).
#[derive(Default)]
pub struct SetupVisit {
    pub tours: Vec<Tour>,
    pub seed: Option<u32>,
    pub request: Vec<i64>,
    pub mine: Vec<String>,
    pub cpu: Vec<String>,
}

/// Les passages dans l'écran FREE BATTLE d'un carnet. Un passage va de sa première ligne `E` à
/// sa ligne `EQ` : la sonde redit `E` après chaque liste ouverte ou fermée (un chargement).
pub fn setup_visits(text: &str) -> Vec<SetupVisit> {
    let mut visits: Vec<SetupVisit> = Vec::new();
    let mut open = false;
    for line in text.lines() {
        let f: Vec<&str> = line.split(';').collect();
        match (f[0], open) {
            ("E", false) => {
                visits.push(SetupVisit::default());
                open = true;
            }
            ("EP", true) => visits.last_mut().expect("passage").tours.push(tour(&f)),
            ("RN", true) => {
                let v = visits.last_mut().expect("passage");
                v.seed
                    .get_or_insert(u32::from_str_radix(f[2], 16).expect("générateur"));
            }
            ("S", true) => {
                let t = visits.last_mut().and_then(|v| v.tours.last_mut());
                t.expect("tour").sounds.push(f[3].parse().expect("son"));
            }
            ("X", true) => {
                let t = visits.last_mut().and_then(|v| v.tours.last_mut());
                t.expect("tour").draws.push(f[2].parse().expect("tirage"));
            }
            ("EQ", true) => {
                let v = visits.last_mut().expect("passage");
                v.request = f[2]
                    .split(',')
                    .map(|w| i64::from_str_radix(w, 16).expect("hexa"))
                    .collect();
                let names = |s: &str| s.split(',').map(str::to_owned).collect::<Vec<_>>();
                v.mine = names(f[3]);
                v.cpu = names(f[4]);
                open = false;
            }
            _ => {}
        }
    }
    visits
}
