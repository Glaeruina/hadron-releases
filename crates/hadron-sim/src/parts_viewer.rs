//! La visionneuse des pièces : l'écran Items (mode objets, `PartsViewerMain(1)`, [`ItemsScreen`])
//! et l'écran Battle Data (mode pièces, `PartsViewerMain(0)`, [`BattleDataScreen`]) ; EXP-067,
//! parties c.
//!
//! Image : une vitrine. La croix fait défiler la liste des objets possédés ; chaque fois que la
//! ligne choisie change, l'objet montré en bas change aussi. B ferme la vitrine : deux fondus au
//! noir, puis retour à la carte. A ne fait rien. Pendant un fondu, les touches ne comptent pas.
//!
//! Ici, seule la logique de l'écran ; l'objet en 3D (sa file de chargement, son mouvement) vit
//! dans sa propre simulation, que le client mène au même tour.
//!
//! Fiche : `docs/re/systems/parts-viewer.md`.

use crate::adventure::{ChoiceList, keys, step};
use crate::fade::{STEP_EIGHTH, ScreenFade};
use crate::garage::Pick;

/// Les lignes visibles : fenêtre de `0x70` pixels, lignes de 12 + 8 (interligne 8,
/// `ListMenuSetWindowRect(0x36, 0x3C, 0xB0, 0x70)`, `ListMenuSetRowSpacing(8)`).
pub const VISIBLE: i32 = 0x70 / (12 + 8);

/// Les sons permis de la liste (`ListMenuSetSeFlags(6)`) : 4 le déplacement, 2 le retour ; pas
/// le 1 (A muet).
const SE_FLAGS: u8 = 6;

/// Les sons communs demandés par la liste (`SoundCommonSePlay(1, n)`, `ListMenuPlaySe`).
pub mod sounds {
    pub const BACK: u8 = 8;
    pub const MOVE: u8 = 9;
}

/// L'écran (structure `PartsViewer` de l'atlas) : ce qui compte pour la logique.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ItemsScreen {
    /// La liste des objets (`ListMenu`).
    pub list: ChoiceList,
    /// La ligne montrée en bas (`+0x3A84`, la valeur de l'entrée = son rang dans la liste).
    pub selected: i32,
    /// La sortie demandée (code −1 en `+8`).
    pub leaving: bool,
    /// Les fondus du moteur A, l'écran du bas (`+0x44`), et du moteur B, l'écran du haut
    /// (`+0x74`).
    pub fades: [ScreenFade; 2],
    /// Amélioration PC (13.6, Items au large) : les objets en grille, sur tant de colonnes ; la
    /// croix va dans ses quatre sens. `None` : la liste du jeu.
    pub grid: Option<i32>,
    /// Ce que la souris désigne dans la grille (un objet : `Line`, la molette), pris au tour.
    pub picked: Option<Pick>,
}

/// Ce qu'un tour a fait.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tour {
    /// Les sons demandés, dans l'ordre.
    pub sounds: Vec<u8>,
    /// La ligne choisie a changé : la montrer (`PartsViewerShowSelected(…, ligne, 0)`).
    pub shown: Option<i32>,
    /// Mode pièces : la liste reconstruite (onglet ou fiche de joueur changé).
    pub rebuilt: bool,
    /// Mode pièces : l'onglet a changé, la 3D passe à l'écran voisin (`HubSceneStepScreen`).
    pub stepped: bool,
    /// L'écran est fini : ce tour va jusqu'au bout (fondus, dessin), puis retour à la carte.
    pub done: bool,
}

impl ItemsScreen {
    /// L'écran ouvert sur une liste de `count` objets, curseur et ligne du haut à 0, les deux
    /// fondus d'entrée lancés (depuis le blanc si `white`, sinon le noir :
    /// `SystemScreenSetupDisplay`, comme System).
    pub fn new(count: i32, white: bool) -> Self {
        let mut fades = [ScreenFade::new(0), ScreenFade::new(1)];
        for fade in &mut fades {
            fade.start(false, white, STEP_EIGHTH);
        }
        Self {
            list: ChoiceList::rows(count, VISIBLE, 0, 0),
            selected: 0,
            leaving: false,
            fades,
            grid: None,
            picked: None,
        }
    }

    /// Un tour de la boucle (`PartsViewerMain`), avec les touches tenues et appuyées lues à la
    /// fin du tour d'avant, et `free_cam_held` : la scène du bas en caméra libre (son mode 10)
    /// avec L, X ou Y tenu (`RoboViewerFreeCamKeyHeld`), que mène la simulation du présentoir.
    pub fn tour(&mut self, held: u16, pressed: u16, free_cam_held: bool) -> Tour {
        let mut tour = Tour::default();
        // Ce que la liste a fait au dernier pas ne vaut que pour ce tour (le pas peut être sauté).
        self.list.redrawn = false;
        self.list.moved = false;
        // Le pas ne joue que les deux fondus au repos, et sans caméra libre tenue.
        if !self.fades[0].active && !self.fades[1].active && !free_cam_held {
            self.step(held, pressed, &mut tour);
        }
        self.picked = None;
        for fade in &mut self.fades {
            fade.step();
        }
        tour
    }

    /// Le pas de la grille de `columns` colonnes, à la place de `ListMenuUpdate` : la même cadence
    /// (un pas au premier tour tenu, puis après 18 tours, tous les 3) ; gauche et droite vont d'un
    /// objet à l'autre, haut et bas d'une rangée à l'autre dans la même colonne, toujours en
    /// boucle.
    fn grid_step(&mut self, held: u16, pressed: u16, columns: i32) -> Option<i32> {
        let list = &mut self.list;
        let arrows = keys::UP | keys::DOWN | keys::LEFT | keys::RIGHT;
        if held & arrows == 0 || pressed & arrows != 0 {
            list.held_tours = 0;
        }
        let c = list.held_tours;
        let turn = held & arrows != 0 && (c == 0 || (c > 17 && (c - 18) % 3 == 0));
        list.held_tours += i32::from(held & arrows != 0);
        let (n, at) = (list.count, list.cursor);
        let to = match self.picked {
            _ if n < 1 => at,
            Some(Pick::Line(k)) => (k as i32).min(n - 1),
            Some(Pick::Step(by)) => (at + by).rem_euclid(n),
            _ if !turn => at,
            _ if held & keys::LEFT != 0 => (at - 1).rem_euclid(n),
            _ if held & keys::RIGHT != 0 => (at + 1).rem_euclid(n),
            _ => {
                let rows = (n + columns - 1) / columns;
                let by = if held & keys::UP != 0 { -1 } else { 1 };
                // La dernière rangée peut être plus courte : sautée si la colonne y manque.
                let mut to = at;
                loop {
                    to = (to + by * columns).rem_euclid(rows * columns);
                    if to < n {
                        break to;
                    }
                }
            }
        };
        list.go_to(to);
        (pressed & keys::B != 0).then_some(step::CANCELLED)
    }

    /// `PartsViewerItemsStep`.
    fn step(&mut self, held: u16, pressed: u16, tour: &mut Tour) {
        if self.leaving {
            // Sortie : finie quand le fondu du bas est allé au noir (les deux sont au repos ici).
            tour.done = self.fades[0].out;
            return;
        }
        let answer = match self.grid {
            Some(columns) => self.grid_step(held, pressed, columns),
            None => self.list.update(held, pressed),
        };
        // Un pas de la liste qui a bougé le curseur : le son de déplacement, s'il y a plus d'une
        // ligne (`ListMenuPlaySe(2)`).
        if self.list.moved && SE_FLAGS & 4 != 0 && self.list.count > 1 {
            tour.sounds.push(sounds::MOVE);
        }
        if answer == Some(step::CANCELLED) {
            if SE_FLAGS & 2 != 0 {
                tour.sounds.push(sounds::BACK);
            }
            // Les deux fondus vers le noir (`ScreenFadeStartSimple(…, 1, 0, 0x2000)`).
            for fade in &mut self.fades {
                fade.start(true, false, STEP_EIGHTH);
            }
            self.leaving = true;
        }
        // A rend la valeur de la ligne : la visionneuse l'ignore. La ligne choisie a-t-elle
        // changé ? (`ListMenuSelectedValue`, la valeur = le rang.)
        if self.list.cursor != self.selected {
            self.selected = self.list.cursor;
            tour.shown = Some(self.selected);
        }
    }
}

/// Les lignes visibles du mode pièces : fenêtre de `0x48` pixels
/// (`ListMenuSetWindowRect(0x2E, 0x70, 0xB0, 0x48)`), lignes de 12 + 8.
pub const PARTS_VISIBLE: i32 = 0x48 / (12 + 8);

/// Les genres des six onglets (`+0x3A74` → genre) : corps, gun, bombes, pods, jambes, arènes.
pub const TAB_GENRES: [u32; 6] = [5, 8, 9, 10, 11, 12];

/// La visionneuse en mode pièces : l'écran Battle Data (`PartsViewerMain(0)`, EXP-067, Battle
/// Data, partie c).
///
/// Image : la même vitrine qu'Items, avec six tiroirs (gauche et droite) et trois carnets de
/// résultats (R). Changer de tiroir remet la liste en haut ; changer de carnet garde la ligne.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BattleDataScreen {
    /// La liste des pièces de l'onglet (`ListMenu`).
    pub list: ChoiceList,
    /// La valeur de la ligne montrée (`+0x3A84`) : son rang, ou celui de l'objet `item_nd`
    /// pour la ligne « NO DATA ».
    pub selected: i32,
    /// L'onglet, 0 à 5 (`+0x3A74`).
    pub tab: usize,
    /// La fiche de joueur, 0 *Story*, 1 *Multiplayer*, 2 *Nintendo WFC* (`+0x3A70`).
    pub sheet: usize,
    /// Le code de sortie (`+8`) : 0 à l'ouverture, 1 après un changement d'onglet ou de
    /// fiche, −1 après B.
    pub exit_code: i32,
    /// La sortie en cours (`+4`) : levé par B, baissé quand les deux fondus sont allés au noir.
    pub exiting: bool,
    /// Les fondus du moteur A (le bas, `+0x44`) et du moteur B (le haut, `+0x74`).
    pub fades: [ScreenFade; 2],
    /// Le nombre de pièces possédées de chaque onglet (`PartListCountInGroup(genre, 2, 0)`).
    counts: [i32; 6],
    /// La valeur de la ligne « NO DATA » : le rang de l'objet `item_nd` dans son catalogue.
    no_data: i32,
    /// Amélioration PC (13.6) : ce que la souris désigne (un onglet : `Entry`, une ligne : `Line`,
    /// la molette), pris au tour.
    pub picked: Option<Pick>,
}

impl BattleDataScreen {
    /// L'écran ouvert sur les corps et la fiche *Story*, les deux fondus d'entrée lancés
    /// (depuis le blanc si `white`, sinon le noir).
    pub fn new(counts: [i32; 6], no_data: i32, white: bool) -> Self {
        let mut fades = [ScreenFade::new(0), ScreenFade::new(1)];
        for fade in &mut fades {
            fade.start(false, white, STEP_EIGHTH);
        }
        let mut s = Self {
            list: ChoiceList::default(),
            selected: 0,
            tab: 0,
            sheet: 0,
            exit_code: 0,
            exiting: false,
            fades,
            counts,
            no_data,
            picked: None,
        };
        s.build_list(0, 0);
        s
    }

    /// `PartsViewerBuildPartList` : la liste de l'onglet, curseur et ligne du haut reçus ;
    /// sans pièce, une seule ligne « NO DATA ».
    fn build_list(&mut self, cursor: i32, top: i32) {
        let count = self.counts[self.tab];
        self.list = ChoiceList::rows(count.max(1), PARTS_VISIBLE, cursor, top);
        self.selected = self.value();
    }

    /// La valeur de la ligne du curseur (`ListMenuSelectedValue`).
    fn value(&self) -> i32 {
        if self.counts[self.tab] == 0 {
            self.no_data
        } else {
            self.list.cursor
        }
    }

    /// Le genre de l'onglet.
    pub fn genre(&self) -> u32 {
        TAB_GENRES[self.tab]
    }

    /// Un tour de la boucle (`PartsViewerMain(0)`), avec les touches tenues et appuyées lues à
    /// la fin du tour d'avant.
    pub fn tour(&mut self, held: u16, pressed: u16) -> Tour {
        let mut tour = Tour::default();
        self.list.redrawn = false;
        self.list.moved = false;
        if !self.fades[0].active && !self.fades[1].active {
            self.step(held, pressed, &mut tour);
        }
        self.picked = None;
        for fade in &mut self.fades {
            fade.step();
        }
        tour
    }

    /// `PartsViewerPartsStep`.
    fn step(&mut self, held: u16, pressed: u16, tour: &mut Tour) {
        if self.exiting {
            // `PartsViewerExitFadeStep` : les deux fondus au repos ici ; au noir, la sortie
            // finit ; sinon ils partent vers le noir.
            if self.fades.iter().all(|f| f.out) {
                self.exiting = false;
            } else if self.fades.iter().all(|f| !f.out) {
                for fade in &mut self.fades {
                    fade.start(true, false, STEP_EIGHTH);
                }
            }
            return;
        }
        if self.exit_code < 0 {
            tour.done = true;
            return;
        }
        let answer = self.list.update(held, pressed);
        let count = self.list.count;
        match self.picked {
            Some(Pick::Line(k)) => self.list.go_to((k as i32).min(count - 1)),
            Some(Pick::Step(by)) => self.list.go_to((self.list.cursor + by).rem_euclid(count)),
            _ => {}
        }
        if self.list.moved && SE_FLAGS & 4 != 0 && self.list.count > 1 {
            tour.sounds.push(sounds::MOVE);
        }
        if answer == Some(step::CANCELLED) {
            if SE_FLAGS & 2 != 0 {
                tour.sounds.push(sounds::BACK);
            }
            // Les fondus partiront au tour suivant (`PartsViewerExitFadeStep`).
            self.exit_code = -1;
            self.exiting = true;
            return;
        }
        if self.value() != self.selected {
            self.selected = self.value();
            tour.shown = Some(self.selected);
        }
        // R l'emporte sur gauche, gauche sur droite.
        let sheet = pressed & keys::R != 0;
        let clicked = match self.picked {
            Some(Pick::Entry(k)) => Some(k.clamp(0, 5) as usize).filter(|k| *k != self.tab),
            _ => None,
        };
        if !sheet && clicked.is_none() && pressed & (keys::LEFT | keys::RIGHT) == 0 {
            return;
        }
        if sheet {
            self.sheet = (self.sheet + 1) % 3;
        } else if let Some(tab) = clicked {
            self.tab = tab;
        } else if pressed & keys::LEFT != 0 {
            self.tab = (self.tab + 5) % 6;
        } else {
            self.tab = (self.tab + 1) % 6;
        }
        tour.sounds.push(sounds::MOVE);
        self.exit_code = 1;
        tour.rebuilt = true;
        // R garde le curseur (`ListMenuGetCursor`), un onglet repart en haut.
        let (cursor, top) = if sheet {
            (self.list.cursor, self.list.top)
        } else {
            (0, 0)
        };
        self.build_list(cursor, top);
        if !sheet {
            // `PartsViewerShowSelected(…, 1)` : la 3D passe à l'écran voisin.
            tour.shown = Some(self.selected);
            tour.stepped = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adventure::keys;

    /// Les tours jusqu'à ce que les fondus d'entrée soient finis.
    fn opened(count: i32) -> ItemsScreen {
        let mut s = ItemsScreen::new(count, false);
        while s.fades.iter().any(|f| f.active) {
            assert_eq!(
                s.tour(keys::DOWN, keys::DOWN, false),
                Tour::default(),
                "touches lues pendant le fondu"
            );
        }
        s
    }

    #[test]
    fn down_shows_the_next_line_and_wraps() {
        let mut s = opened(5);
        let t = s.tour(keys::DOWN, keys::DOWN, false);
        assert_eq!((t.sounds, t.shown), (vec![sounds::MOVE], Some(1)));
        s.tour(0, 0, false);
        // Haut, haut : la première, puis la dernière (la liste boucle).
        s.tour(keys::UP, keys::UP, false);
        s.tour(0, 0, false);
        assert_eq!(s.tour(keys::UP, keys::UP, false).shown, Some(4));
    }

    /// 13.6 : la grille de quatre colonnes, dix objets (la dernière rangée en a deux). Témoin : la
    /// liste du jeu ne connaît ni gauche, ni droite, ni la souris.
    #[test]
    fn the_grid_goes_four_ways_and_takes_the_mouse() {
        let mut s = opened(10);
        let go = |s: &mut ItemsScreen, key: u16, pick: Option<Pick>| {
            s.picked = pick;
            s.tour(key, key, false);
            assert!((s.list.top..s.list.top + s.list.visible).contains(&s.list.cursor));
            s.tour(0, 0, false);
            s.selected
        };
        assert_eq!(go(&mut s, keys::RIGHT, None), 0, "le témoin");
        assert_eq!(go(&mut s, 0, Some(Pick::Line(7))), 0, "le témoin");
        s.grid = Some(4);
        assert_eq!(go(&mut s, keys::RIGHT, None), 1);
        assert_eq!(go(&mut s, keys::DOWN, None), 5);
        assert_eq!(go(&mut s, keys::DOWN, None), 9);
        assert_eq!(go(&mut s, keys::DOWN, None), 1, "en boucle");
        assert_eq!(go(&mut s, 0, Some(Pick::Line(7))), 7);
        assert_eq!(go(&mut s, keys::DOWN, None), 3, "pas d'objet 11 : sautée");
        assert_eq!(go(&mut s, keys::UP, None), 7);
        assert_eq!(go(&mut s, 0, Some(Pick::Step(3))), 0, "la molette boucle");
        assert_eq!(go(&mut s, keys::LEFT, None), 9);
        // Tenue : un pas, puis dès le 19ᵉ tour un pas tous les trois tours.
        for k in 0..25 {
            s.tour(keys::RIGHT, if k == 0 { keys::RIGHT } else { 0 }, false);
        }
        assert_eq!(s.selected, 3);
    }

    #[test]
    fn a_does_nothing_and_b_leaves_after_the_fades() {
        let mut s = opened(5);
        assert_eq!(s.tour(keys::A, keys::A, false), Tour::default());
        let t = s.tour(0, keys::B, false);
        assert_eq!((t.sounds, t.done), (vec![sounds::BACK], false));
        let mut tours = 0;
        while !s.tour(0, 0, false).done {
            tours += 1;
            assert!(tours < 100, "la sortie ne vient pas");
        }
        assert!(s.fades.iter().all(|f| !f.active && f.out));
    }
}

#[cfg(test)]
mod battle_data_tests {
    use super::*;

    fn opened(counts: [i32; 6]) -> BattleDataScreen {
        let mut s = BattleDataScreen::new(counts, 99, false);
        while s.fades.iter().any(|f| f.active) {
            s.tour(0, 0);
        }
        s
    }

    /// 13.6 : la souris désigne une ligne, un onglet ; la molette boucle. Témoin : l'onglet déjà
    /// ouvert, cliqué, ne remet pas la liste en haut.
    #[test]
    fn the_mouse_picks_a_line_and_a_tab() {
        let mut s = opened([5, 4, 4, 4, 2, 3]);
        let go = |s: &mut BattleDataScreen, pick: Pick| {
            s.picked = Some(pick);
            s.tour(0, 0)
        };
        assert_eq!(go(&mut s, Pick::Line(4)).shown, Some(4));
        assert!((s.list.top..s.list.top + s.list.visible).contains(&4));
        assert_eq!(
            go(&mut s, Pick::Step(1)).shown,
            Some(0),
            "la molette boucle"
        );
        go(&mut s, Pick::Line(2));
        assert_eq!(
            (go(&mut s, Pick::Entry(0)), s.selected),
            (Tour::default(), 2)
        );
        let t = go(&mut s, Pick::Entry(5));
        assert_eq!((s.tab, s.list.count, s.selected), (5, 3, 0));
        assert!(t.stepped && t.rebuilt && t.shown == Some(0));
        assert_eq!(s.tour(0, 0), Tour::default(), "prise une fois");
    }

    #[test]
    fn r_keeps_the_cursor_a_tab_does_not() {
        let mut s = opened([5, 4, 4, 4, 2, 0]);
        s.tour(keys::DOWN, keys::DOWN);
        s.tour(0, 0);
        let t = s.tour(0, keys::R);
        assert_eq!(
            (s.sheet, s.list.cursor, t.rebuilt, t.stepped),
            (1, 1, true, false)
        );
        let t = s.tour(0, keys::LEFT);
        // Gauche depuis les corps : les arènes, vides ici : « NO DATA ».
        assert_eq!((s.tab, s.list.count, s.selected), (5, 1, 99));
        assert_eq!(
            (t.sounds, t.shown, t.stepped),
            (vec![sounds::MOVE], Some(99), true)
        );
    }
}
