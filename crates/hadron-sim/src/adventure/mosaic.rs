//! La mosaïque de l'écran du haut de la carte (`D + 0x954`, `MosaicAnim`, EXP-070).
//!
//! Image : un verre dépoli qui grossit puis s'efface. La commande `Mosaic` du script choisit
//! le sens et la vitesse ; à chaque tour, la taille avance d'un pas, et une table la traduit en
//! taille de pavés pour les fonds et les sprites (registre `MOSAIC` du moteur B).
//!
//! `[CRA][code lu : AdvScriptCmdMosaic, func_0203884c, MosaicAnimStep ; CONFIRMÉ EXP-070 :
//! captures du film de la défaite]`.

/// La ligne 1 de la table des tailles (`0x020B1408`, ligne `+0x1C` posée à 1 par la commande) :
/// pour chaque niveau (taille >> 12), largeur et hauteur des pavés moins un.
const SIZES: [(u16, u16); 15] = [
    (0, 0),
    (1, 0),
    (1, 1),
    (2, 1),
    (2, 2),
    (3, 2),
    (3, 3),
    (4, 3),
    (4, 4),
    (5, 4),
    (5, 5),
    (6, 5),
    (6, 6),
    (7, 6),
    (7, 7),
];

/// L'animation de mosaïque du directeur (pas de tremblement ni d'aller-retour sur la carte).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mosaic {
    /// La taille bouge (`+4`), elle monte (`+8`), son pas (`+0xC`), ses bornes (`+0x20`,
    /// `+0x24`), elle-même (`+0x28`, 20.12).
    pub active: bool,
    pub rising: bool,
    pub step: i32,
    pub min: i32,
    pub max: i32,
    pub size: i32,
    /// Le bit mosaïque des quatre fonds allumé (`SetBgNMosaicB(1)`).
    pub backgrounds: bool,
    /// Le registre `MOSAIC` rangé (fonds : octet bas ; sprites : octet haut).
    pub register: u16,
}

impl Mosaic {
    /// `AdvScriptCmdMosaic` : vers le niveau `to` en `length / 2` tours ; vrai si le script passe
    /// à la commande suivante. Le code passe la borne haute déjà décalée de 12 bits à
    /// `func_0203884c`, qui la plafonne à 14 : la mosaïque va donc toujours au niveau 14 quand
    /// elle monte, et redescend de là.
    pub fn command(&mut self, to: i32, length: i32, wait: bool) -> bool {
        if self.active {
            return false;
        }
        let current = self.size >> 12;
        let (rising, low, high) = if current < to {
            (true, current, to << 12)
        } else {
            (false, to, current << 12)
        };
        if high == low << 12 && wait {
            return true;
        }
        let low = (low << 12).max(0);
        let high = high.min(0xE);
        self.active = true;
        self.rising = rising;
        self.step = (high - low) * 0x1000 / (length >> 1);
        self.min = low << 12;
        self.max = (high + 1) * 0x1000 - 1;
        self.backgrounds = true;
        !wait
    }

    /// `MosaicAnimStep` (au début de chaque tour d'`AdvDirectorRun`).
    pub fn step(&mut self) {
        if !self.active {
            return;
        }
        if self.rising {
            self.size += self.step;
            if self.size > self.max {
                self.size = self.max;
                self.active = false;
            } else if self.size < self.min {
                self.size = self.min;
            }
        } else {
            self.size -= self.step;
            if self.size < self.min {
                self.size = self.min;
                self.active = false;
            } else if self.size > self.max {
                self.size = self.max;
            }
        }
        let (w, h) = SIZES[(self.size >> 12) as usize];
        let byte = w | (h << 4);
        self.register = byte | (byte << 8);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Les deux mosaïques de la défaite (`3B 04 04 3C`, puis `3B 04 00 1E`) : montée au niveau
    /// 14 en 33 tours, descente à 0 en 17.
    #[test]
    fn the_defeat_mosaics_rise_to_fourteen_and_fall_back() {
        let mut m = Mosaic::default();
        assert!(m.command(4, 0x3C, false));
        let mut tours = 0;
        while m.active {
            m.step();
            tours += 1;
        }
        assert_eq!((tours, m.size >> 12, m.register), (33, 14, 0x7777));
        assert!(m.command(0, 0x1E, false));
        let mut tours = 0;
        while m.active {
            m.step();
            tours += 1;
        }
        assert_eq!((tours, m.size, m.register), (17, 0, 0));
    }
}
