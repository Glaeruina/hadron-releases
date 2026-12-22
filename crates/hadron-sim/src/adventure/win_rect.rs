//! Le rectangle de fenêtre animé de l'écran du haut (`WinRectAnim`, `D + 0x990` ;
//! `WinRectAnimInit`, `WinRectAnimStart`, `WinRectAnimStep`), que pilote `WindowRect` (0x3D)
//! `[CRA][code lu ; 12.4 c2, EXP-073]`.
//!
//! Image : un cache noir dont les quatre bords glissent ensemble, d'un pas fixe par tour, pour
//! ne laisser voir qu'un rectangle de la scène (ou plus rien).

/// Le rectangle (`fx32` ; gauche, haut, droite, bas), son départ, son arrivée et son pas.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WinRect {
    pub active: bool,
    /// Le dernier pas a écrit WIN0 du haut (le rectangle, dedans tous les plans ou aucun sous
    /// 3 pixels, dehors aucun) et c'est la dernière écriture de WIN0 : une réplique qui pose
    /// ses fenêtres l'efface.
    pub written: bool,
    pub rect: [i32; 4],
    pub to: [i32; 4],
    pub step: [i32; 4],
}

impl Default for WinRect {
    /// `WinRectAnimInit` : tout l'écran (0, 0, 255, 192), au repos.
    fn default() -> Self {
        Self {
            active: false,
            written: false,
            rect: [0, 0, 0xFF000, 0xC0000],
            to: [0; 4],
            step: [0; 4],
        }
    }
}

impl WinRect {
    /// Le rectangle en pixels.
    pub fn pixels(&self) -> [i32; 4] {
        self.rect.map(|v| v >> 12)
    }

    /// `WinRectAnimStart` depuis le rectangle courant vers `to` (pixels) en `tours` tours (0 :
    /// d'un coup, au premier pas).
    pub fn start(&mut self, tours: i32, to: [i32; 4]) {
        self.active = true;
        self.to = to.map(|v| v << 12);
        for i in 0..4 {
            let span = self.to[i] - self.rect[i];
            // `Div32Signed` : le quotient arrondi vers zéro.
            self.step[i] = if tours == 0 { span } else { span / tours };
        }
    }

    /// `WinRectAnimStep` : les bords avancent ; un bord arrivé (ou dépassé) est posé sur son
    /// arrivée ; tous arrivés, l'animation s'arrête ; WIN0 du haut est écrit. Rend vrai s'il l'a
    /// été (l'animation en cours).
    pub fn step(&mut self) -> bool {
        if !self.active {
            return false;
        }
        self.written = true;
        for i in 0..4 {
            self.rect[i] += self.step[i];
        }
        let cur = self.pixels();
        if cur[2] < cur[0] {
            self.rect[0] = self.to[0];
            self.rect[2] = self.to[2];
        }
        if cur[3] < cur[1] {
            self.rect[1] = self.to[1];
            self.rect[3] = self.to[3];
        }
        let mut done = true;
        for (i, &at) in cur.iter().enumerate() {
            let to = self.to[i] >> 12;
            let moving = (self.step[i] < 0 || at < to) && (self.step[i] > 0 || to < at);
            if moving {
                done = false;
            } else {
                self.rect[i] = self.to[i];
            }
        }
        if done {
            self.active = false;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rect_closes_in_the_given_tours() {
        let mut w = WinRect::default();
        w.start(4, [128, 96, 128, 96]);
        let mut tours = 0;
        while w.active {
            w.step();
            tours += 1;
        }
        assert_eq!((tours, w.pixels()), (4, [128, 96, 128, 96]));
    }
}
