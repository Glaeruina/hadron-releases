//! Le carnet du concours de nettoyage (`brush_film.lua`, 12.5 B2 à B4) : un tour par ligne `K`
//! (`BrushSceneUpdate`), suivi de l'établi (`U`), des horloges (`T`), du stylet (`P`) et de la
//! manette (`G`) ; le résultat (`R`) à la fermeture.

/// Un tour du carnet.
pub struct BrushTour {
    /// L'image de BizHawk où le tour commence (depuis le début du film).
    pub image: i64,
    /// Les images du tour (`FramesSinceLastTick`).
    pub frames: i32,
    pub rand: u32,
    /// L'établi au début du tour (`U` sans « actif », ni gestionnaire, ni occupation) : mode,
    /// tache, drapeaux, chiffon, usure, Normal, Super, Dirty, les 12 compteurs.
    pub polish: Vec<i64>,
    /// L'occupation de l'établi (`+0x5C`).
    pub busy: i64,
    /// L'horloge du tout propre posée (`T` : `+0x78` non nul).
    pub clean: bool,
    /// Les deux relevés du stylet (`TouchState`).
    pub touch: [i64; 8],
    /// `g_pad` (16 mots).
    pub pad: [u16; 16],
}

impl BrushTour {
    /// Le stylet du tour : (posé avant, posé, x, y) et le déplacement depuis le relevé d'avant.
    pub fn stylus(&self) -> (bool, bool, i32, i32, (i32, i32)) {
        let p = &self.touch;
        (
            p[2] == 1,
            p[6] == 1,
            p[4] as i32,
            p[5] as i32,
            ((p[4] - p[0]) as i32, (p[5] - p[1]) as i32),
        )
    }
}

/// Les tours du carnet et le résultat (`R` : tout propre, Super, Normal, Dirty, usure, durée).
pub fn read_brush_log(text: &str) -> (Vec<BrushTour>, Option<[i64; 6]>) {
    let mut tours = Vec::new();
    let mut result = None;
    let mut cur: Option<BrushTour> = None;
    for line in text.lines() {
        let f: Vec<&str> = line.split(';').collect();
        match f[0] {
            "K" => {
                if let Some(t) = cur.take() {
                    tours.push(t);
                }
                cur = Some(BrushTour {
                    image: f[1].parse().expect("image"),
                    frames: f[2].parse().expect("images"),
                    rand: u32::from_str_radix(f[3], 16).expect("générateur"),
                    polish: Vec::new(),
                    busy: 0,
                    clean: false,
                    touch: [0; 8],
                    pad: [0; 16],
                });
            }
            "U" => {
                let t = cur.as_mut().expect("tour");
                let n = |k: usize| f[k].parse::<i64>().unwrap_or(0);
                t.polish = vec![n(2), n(3), i64::from_str_radix(f[4], 16).expect("drapeaux")];
                t.polish.extend((5..10).map(n));
                t.polish.extend((12..24).map(n));
                t.busy = n(11);
            }
            "T" => {
                let t = cur.as_mut().expect("tour");
                t.clean = f[3] != "0" || f[4] != "0";
            }
            "P" => {
                let t = cur.as_mut().expect("tour");
                for k in 0..8 {
                    t.touch[k] = f[k + 1].parse().expect("stylet");
                }
            }
            "G" => {
                let t = cur.as_mut().expect("tour");
                for k in 0..16 {
                    t.pad[k] = u16::from_str_radix(f[k + 1], 16).expect("manette");
                }
            }
            "R" => {
                result = Some(std::array::from_fn(|k| f[k + 2].parse().expect("résultat")));
            }
            _ => {}
        }
    }
    tours.extend(cur);
    (tours, result)
}
