//! L'écran Notes, les conseils (`AdviceScreenRun`, EXP-067, Notes, partie c).
//!
//! Image : un classeur à intercalaires. La liste du haut choisit une entrée ; A ouvre une
//! rubrique (un intercalaire glisse en escalier), B remonte ; la fiche de l'entrée s'écrit en bas,
//! page par page (L, R, en boucle). En *Characters*, un grand portrait ; toucher l'écran passe au
//! suivant. Certaines entrées sortent vers d'autres écrans (films, missions).
//!
//! Le jeu lit ses listes dans l'overlay 3 : [`AdviceTables`] en garde les octets, et lit les
//! entrées **par adresse**, comme lui (une ligne « ??? » vaut 100 : le jeu lit alors la 100ᵉ
//! entrée de la liste, au-delà de sa fin, et nous aussi).
//!
//! Fiche : `docs/re/systems/notes-screen.md`.

use crate::adventure::{ChoiceList, keys, step};
use crate::garage::Pick;

/// Les 16 listes (adresse, entrées), posées au début d'`AdviceScreenRun` ; la liste 4 (celle de
/// *Mission Battle*) est vide.
pub const LISTS: [(u32, i32); 16] = [
    (0x0215_8ED0, 5),
    (0x0215_9F00, 0x28),
    (0x0215_9B48, 0x22),
    (0x0215_981C, 0x1D),
    (0, 0),
    (0x0215_8F5C, 6),
    (0x0215_934C, 0xC),
    (0x0215_949C, 0xF),
    (0x0215_9640, 0x11),
    (0x0215_9218, 0xB),
    (0x0215_9004, 6),
    (0x0215_90AC, 6),
    (0x0215_8E20, 1),
    (0x0215_8E3C, 1),
    (0x0215_9154, 7),
    (0x0215_8E7C, 3),
];

/// La taille d'une entrée.
const ENTRY: u32 = 0x1C;
/// La table des portraits de *Characters* (`AdvicePortraits`) : 15 noms par personnage.
const PORTRAITS_AT: u32 = 0x0215_A360;
const PORTRAIT_SLOTS: i32 = 15;
const PORTRAIT_CHARACTERS: i32 = 34;
/// Le portrait chargé à l'installation de l'écran, hors de l'écran (`AdviceScreenLoadRes`, la
/// chaîne en `0x0215AC30`) `[CRA][code lu]`.
pub const FIRST_PORTRAIT: &str = "saki_w";
/// La liste de *Characters*, et celle des films (*Movies*).
pub const CHARACTERS: i32 = 2;
const MOVIES: usize = 3;
/// La valeur d'une ligne « ??? ».
pub const UNKNOWN: i32 = 100;
/// La liste montre 4 lignes : fenêtre de `0x50` pixels, lignes de 12 + 8 (interligne).
const VISIBLE: i32 = 0x50 / (12 + 8);
/// Un onglet posé.
pub const TAB_IN: i32 = 16;

/// Les sons communs demandés par la liste (`SoundCommonSePlay(1, n)`, `ListMenuPlaySe`).
pub mod sounds {
    pub const OK: u8 = 7;
    pub const BACK: u8 = 8;
    pub const MOVE: u8 = 9;
    /// La page qui tourne : `SoundCuePlay(1, 2, 0x22)`.
    pub const PAGE_CUE: (u8, u8, u8) = (1, 2, 0x22);
}

/// Les codes de sortie (`AdviceScreenRun` les rend à `GameFlowLoop`).
pub mod exits {
    /// B au premier niveau : la carte.
    pub const BACK: i32 = -2;
    /// Un film de *Movies* (genre `0xFD`, puis `0xFC`).
    pub const MOVIE_D: i32 = -3;
    pub const MOVIE_C: i32 = -4;
    /// *Mission Battle* (`MissionCheckRun`).
    pub const MISSIONS: i32 = -5;
}

/// Les octets de l'overlay 3, chargé en `base`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AdviceTables {
    pub base: u32,
    pub code: Vec<u8>,
}

/// Une entrée d'une liste (`0x1C` octets).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Entry {
    /// Son adresse (gardée par la mémoire de l'écran, `+0x18` + 4 n).
    pub at: u32,
    /// Son n° (la valeur de sa ligne).
    pub id: u8,
    /// La règle du déblocage.
    pub unlock: u32,
    /// ≥ 0 : la liste qu'elle ouvre ; −1 : une fiche ; −2 à −5 : une sortie.
    pub kind: i8,
    /// Son nom, puis ses pages (n° de messages de `msg/advice.cbmg`, 0 : aucune).
    pub name: u32,
    pub pages: [u32; 3],
}

impl AdviceTables {
    pub fn new(base: u32, code: Vec<u8>) -> Self {
        Self { base, code }
    }

    /// Le mot à l'adresse `at` (0 hors de l'overlay).
    fn word(&self, at: u32) -> u32 {
        at.checked_sub(self.base)
            .and_then(|o| self.code.get(o as usize..o as usize + 4))
            .map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    /// L'entrée de valeur `value` de la liste `list` : adresse de la liste + `value` × `0x1C`.
    pub fn entry(&self, list: i32, value: i32) -> Entry {
        let base = LISTS.get(list as usize).map_or(0, |l| l.0);
        let at = base.wrapping_add((value as u32).wrapping_mul(ENTRY));
        let w = |k: u32| self.word(at + 4 * k);
        Entry {
            at,
            id: w(0) as u8,
            unlock: w(1),
            kind: w(2) as u8 as i8,
            name: w(3),
            pages: [w(4), w(5), w(6)],
        }
    }

    /// Le nom (pointeur) du portrait `slot` du personnage `character`, 0 si aucun.
    pub fn portrait(&self, character: i32, slot: i32) -> u32 {
        let at = PORTRAITS_AT
            .wrapping_add((character as u32).wrapping_mul(4 * PORTRAIT_SLOTS as u32))
            .wrapping_add(4 * slot as u32);
        self.word(at)
    }

    /// Le nom du portrait `slot` du personnage `character` (`kouji_w`, `saki_m`…) : la chaîne
    /// terminée par 0 que pointe la table ; `None` si aucun.
    pub fn portrait_name(&self, character: i32, slot: i32) -> Option<String> {
        let at = self.portrait(character, slot).checked_sub(self.base)? as usize;
        let bytes = self.code.get(at..)?;
        // Jusqu'au premier octet nul (les noms sont en ASCII).
        let end = bytes.iter().position(|&b| b == 0)?;
        Some(String::from_utf8_lossy(&bytes[..end]).into_owned())
    }

    /// Les noms de tous les portraits de la table, sans doublon, dans l'ordre de la table.
    pub fn portrait_names(&self) -> Vec<String> {
        let mut names: Vec<String> = Vec::new();
        for character in 0..PORTRAIT_CHARACTERS {
            for slot in 0..PORTRAIT_SLOTS {
                if let Some(name) = self.portrait_name(character, slot)
                    && !names.contains(&name)
                {
                    names.push(name);
                }
            }
        }
        names
    }

    /// Le rang de la première entrée de la liste des films débloquée par la variable 0x3C
    /// (`AdviceState + 0x68`).
    pub fn first_fc(&self) -> i32 {
        let (_, count) = LISTS[MOVIES];
        (0..count)
            .find(|&i| self.entry(MOVIES as i32, i).unlock == 0x0400_0000)
            .unwrap_or(count)
    }
}

/// Ce que la partie débloque (`AdviceListBuild`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Progress {
    /// Le jour de l'histoire (`0x020D0828`, bloc de partie + `0x5340`).
    pub day: i32,
    /// Les variables de partie 0x38, 0x3B, 0x3C.
    pub var_38: u32,
    pub var_3b: u32,
    pub var_3c: u32,
    /// Les objets ITM27 (*Movies*) et ITM08 (*Mission Battle*) possédés.
    pub itm27: bool,
    pub itm08: bool,
}

impl Progress {
    /// La ligne de l'entrée : sa valeur, [`UNKNOWN`] pour « ??? », `None` si elle n'en a pas.
    fn row(&self, e: &Entry, first_fc: i32) -> Option<i32> {
        let u = e.unlock;
        let id = i32::from(e.id);
        let mut shown = false;
        if u & 0xFF00_0000 == 0 {
            shown = u as i32 <= self.day;
        } else if u & 0x1000_0000 != 0 {
            shown = self.itm27;
        } else if u & 0x2000_0000 != 0 {
            shown = self.itm08;
        } else if u & 0x0100_0000 != 0 {
            if id != UNKNOWN {
                if self.var_3b & (1 << (id & 0x1F)) == 0 {
                    return Some(UNKNOWN);
                }
                shown = true;
            }
        } else if u & 0x0400_0000 != 0 {
            if id != UNKNOWN {
                if self.var_3c & (1 << ((id - first_fc) & 0x1F)) == 0 {
                    return Some(UNKNOWN);
                }
                shown = true;
            }
        } else {
            shown = u & 0x0A00_0000 != 0;
        }
        if u == 999 && self.var_38 != 0 {
            shown = true;
        }
        shown.then_some(id)
    }
}

/// La mémoire de l'écran (`AdviceState`, 0x6C octets) : `GameFlowLoop` la garde entre Notes et
/// les écrans qu'il ouvre, et la libère quand on revient sur la carte.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AdviceState {
    /// À la sortie −3, −4, −5 : l'entrée choisie (`+0`).
    pub exit_value: i32,
    /// Le niveau (`+4`) ; à chaque niveau, la liste montrée (`+8`), l'entrée choisie (`+0x18`),
    /// la ligne du curseur (`+0x30`) et le défilement (`+0x40`).
    pub level: i32,
    pub list: [i32; 4],
    pub chosen: [u32; 4],
    pub cursor: [i32; 4],
    pub scroll: [i32; 4],
    /// Le glissement des trois onglets (`+0x50` + 8 n), de 0 à [`TAB_IN`].
    pub tabs: [i32; 3],
    /// `+0x68`, voir [`AdviceTables::first_fc`].
    pub first_fc: i32,
}

/// Ce qu'un tour a fait.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tour {
    /// Les sons communs demandés, dans l'ordre, et les pages tournées (`sounds::PAGE_CUE`).
    pub sounds: Vec<u8>,
    pub cues: Vec<(u8, u8, u8)>,
    /// Les onglets et la liste refaits (A sur une rubrique, ou B).
    pub rebuilt: bool,
    /// Le texte du bas refait (nouvelle entrée ou nouvelle page), et le portrait rechargé.
    pub text: bool,
    pub portrait: bool,
    /// La sortie demandée : ce tour va jusqu'au bout (dessin compris), puis le fondu de sortie.
    pub exit: Option<i32>,
}

/// L'écran pendant une séance.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotesScreen {
    pub state: AdviceState,
    pub progress: Progress,
    /// Les valeurs des lignes de la liste courante, et la liste.
    pub rows: Vec<i32>,
    pub list: ChoiceList,
    /// Les sons permis de la liste (`ListMenuSetSeFlags` : 7, ou 6 sur une fiche).
    pub se_flags: u8,
    /// L'entrée dont le texte est montré (−1 : à refaire), son portrait, sa page et ses pages.
    pub shown: i32,
    pub portrait: i32,
    pub page: i32,
    pub pages: i32,
    /// Le stylet déjà compté (un portrait par appui).
    touch_latch: bool,
    tables: AdviceTables,
    /// Amélioration PC (13.6, Notes au large) : ce que la souris désigne (une ligne : `Line`, déjà choisie elle s'ouvre ; un intercalaire :
    /// `Entry`, on y remonte ; la molette), pris au tour.
    pub picked: Option<Pick>,
}

impl NotesScreen {
    /// Le départ d'une séance (`AdviceScreenRun` avant sa boucle) : la liste du niveau gardé,
    /// le texte de son entrée.
    pub fn new(mut state: AdviceState, tables: AdviceTables, progress: Progress) -> Self {
        state.first_fc = tables.first_fc();
        let mut s = Self {
            state,
            progress,
            rows: Vec::new(),
            list: ChoiceList::default(),
            se_flags: 7,
            shown: 0,
            portrait: 0,
            page: 0,
            pages: 1,
            touch_latch: false,
            tables,
            picked: None,
        };
        s.build_list();
        s.shown = s.selected();
        s
    }

    /// La liste montrée au niveau courant.
    fn current_list(&self) -> i32 {
        self.state.list[self.state.level as usize]
    }

    /// `ListMenuSelectedValue`.
    pub fn selected(&self) -> i32 {
        self.rows
            .get(self.list.cursor as usize)
            .copied()
            .unwrap_or(0)
    }

    /// L'entrée de valeur `value` de la liste courante.
    pub fn entry(&self, value: i32) -> Entry {
        self.tables.entry(self.current_list(), value)
    }

    /// Les tables de l'overlay (les noms des portraits, pour le dessin).
    pub fn tables(&self) -> &AdviceTables {
        &self.tables
    }

    /// Le nom (n° de message) de l'entrée retenue au niveau `n` (`AdviceState + 0x18` + 4 n),
    /// s'il y en a une : le titre de l'onglet `n`.
    pub fn chosen_name(&self, n: usize) -> Option<u32> {
        let at = *self.state.chosen.get(n)?;
        (at != 0).then(|| self.tables.word(at + 0xC))
    }

    /// `AdviceListBuild` : les lignes débloquées, la liste rouverte sur le curseur gardé.
    fn build_list(&mut self) {
        let list = self.current_list();
        let (_, count) = LISTS[list as usize];
        let first_fc = self.state.first_fc;
        self.rows = (0..count)
            .filter_map(|i| self.progress.row(&self.tables.entry(list, i), first_fc))
            .collect();
        let level = self.state.level as usize;
        self.list = ChoiceList::rows(
            self.rows.len() as i32,
            VISIBLE,
            self.state.cursor[level],
            self.state.scroll[level],
        );
        self.se_flags = 7;
    }

    /// Le curseur gardé au niveau courant (`ListMenuGetCursor`).
    fn keep_cursor(&mut self) {
        let level = self.state.level as usize;
        self.state.cursor[level] = self.list.cursor;
        self.state.scroll[level] = self.list.top;
    }

    /// Un tour de la boucle, jusqu'au dessin (non compris) : `held` et `pressed` lus par le jeu
    /// à la fin du tour d'avant, `touch` le stylet posé.
    pub fn tour(&mut self, held: u16, pressed: u16, touch: bool) -> Tour {
        let mut t = Tour::default();
        // La liste : les sons permis selon l'entrée choisie (une fiche ne joue pas le son de A).
        self.se_flags = if self.entry(self.selected()).kind != -1 {
            7
        } else {
            6
        };
        let picked = self.picked.take();
        let (at, count) = (self.list.cursor, self.list.count);
        let mut answer = self.list.update(held, pressed);
        match picked {
            Some(Pick::Line(k)) => self.list.go_to((k as i32).min(count - 1)),
            Some(Pick::Step(by)) => {
                let to = (self.list.cursor + by).rem_euclid(count.max(1));
                self.list.go_to(to);
            }
            _ => {}
        }
        if picked == Some(Pick::Line(at.max(0) as usize)) && !self.list.moved {
            answer = Some(at + 1);
        }
        if self.list.moved && self.se_flags & 4 != 0 && self.list.count > 1 {
            t.sounds.push(sounds::MOVE);
        }
        match answer {
            Some(step::CANCELLED) => {
                if self.se_flags & 2 != 0 {
                    t.sounds.push(sounds::BACK);
                }
                self.back(&mut t);
            }
            Some(_) => {
                if self.se_flags & 1 != 0 {
                    t.sounds.push(sounds::OK);
                }
                self.confirm(&mut t);
            }
            None => {}
        }
        if let Some(Pick::Entry(level)) = picked
            && (0..self.state.level).contains(&level)
        {
            t.sounds.push(sounds::BACK);
            while self.state.level > level {
                self.back(&mut t);
            }
        }
        self.refresh_text(pressed, &mut t);
        if self.current_list() == CHARACTERS {
            if !touch {
                self.touch_latch = false;
            } else if !self.touch_latch {
                self.touch_latch = true;
                loop {
                    self.portrait = next_slot(self.portrait);
                    if self.tables.portrait(self.shown, self.portrait) != 0 {
                        break;
                    }
                }
                t.portrait = true;
            }
        }
        t
    }

    /// B : la sortie au premier niveau, sinon un niveau plus haut.
    fn back(&mut self, t: &mut Tour) {
        if self.state.level == 0 {
            t.exit = Some(exits::BACK);
            return;
        }
        let level = self.state.level as usize;
        self.state.cursor[level] = 0;
        self.state.scroll[level] = 0;
        self.state.level -= 1;
        self.build_list();
        self.shown = -1;
        t.rebuilt = true;
    }

    /// A sur une ligne : une rubrique s'ouvre, ou une sortie ; rien sur une fiche.
    fn confirm(&mut self, t: &mut Tour) {
        let value = self.selected();
        let entry = self.entry(value);
        let kind = i32::from(entry.kind);
        self.state.exit_value = value;
        let level = self.state.level as usize;
        if kind == exits::BACK {
            t.exit = Some(kind);
        } else if (exits::MISSIONS..=exits::MOVIE_D).contains(&kind) {
            self.state.chosen[level] = entry.at;
            self.keep_cursor();
            if kind == exits::MOVIE_C {
                self.state.exit_value -= self.state.first_fc;
            }
            t.exit = Some(kind);
        } else if kind >= 0 {
            self.state.chosen[level] = entry.at;
            self.keep_cursor();
            self.state.level += 1;
            let level = self.state.level as usize;
            self.state.cursor[level] = 0;
            self.state.scroll[level] = 0;
            self.state.list[level] = kind;
            self.build_list();
            self.shown = -1;
            t.rebuilt = true;
        }
    }

    /// Le texte du bas : refait pour une nouvelle entrée, ou une page tournée (L, R), quand aucun
    /// onglet ne glisse.
    fn refresh_text(&mut self, pressed: u16, t: &mut Tour) {
        let selected = self.selected();
        if self.shown == selected && pressed & (keys::R | keys::L) == 0 {
            return;
        }
        if !self.state.tabs.iter().all(|&v| v == 0 || v == TAB_IN) {
            return;
        }
        if self.shown == selected {
            let mut page = if pressed & keys::R != 0 {
                self.page + 1
            } else {
                self.page - 1
            };
            if page >= self.pages {
                page = 0;
            } else if page < 0 {
                page = self.pages - 1;
            }
            let exists = self.entry(self.shown).pages[page as usize] != 0;
            if !exists || page == self.page {
                return;
            }
            t.cues.push(sounds::PAGE_CUE);
            self.page = page;
        } else {
            self.shown = selected;
            self.page = 0;
            self.portrait = 0;
        }
        t.text = true;
        if self.current_list() == CHARACTERS {
            while self.tables.portrait(self.shown, self.portrait) == 0 {
                self.portrait = next_slot(self.portrait);
            }
            t.portrait = true;
        }
        self.pages = if self.shown == UNKNOWN {
            self.page = 0;
            1
        } else {
            let pages = self.entry(self.shown).pages;
            if pages[1] == 0 {
                1
            } else if pages[2] == 0 {
                2
            } else {
                3
            }
        };
    }

    /// Le dessin d'un tour (`AdviceDrawCells`) fait glisser les onglets d'un cran : ceux des
    /// niveaux ouverts vers [`TAB_IN`], les autres vers 0.
    pub fn frame(&mut self) {
        for (n, v) in self.state.tabs.iter_mut().enumerate() {
            if (n as i32) < self.state.level {
                if *v != TAB_IN {
                    *v += 1;
                }
            } else if *v != 0 {
                *v -= 1;
            }
        }
    }
}

/// Le portrait suivant, en boucle sur les 15 places.
fn next_slot(slot: i32) -> i32 {
    if slot + 1 >= PORTRAIT_SLOTS {
        0
    } else {
        slot + 1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Une table faite à la main : la liste 0 avec deux fiches d'une et de trois pages.
    fn tables() -> AdviceTables {
        let base = 0x0215_8000;
        let mut code = vec![0; 0x3000];
        let at = (LISTS[0].0 - base) as usize;
        let mut put = |i: usize, words: [u32; 7]| {
            for (k, w) in words.iter().enumerate() {
                let o = at + i * 0x1C + 4 * k;
                code[o..o + 4].copy_from_slice(&w.to_le_bytes());
            }
        };
        put(0, [0, 0, 0xFF, 1, 2, 0, 0]);
        put(1, [1, 0, 0xFF, 3, 4, 5, 6]);
        put(2, [2, 5, 0xFF, 7, 8, 0, 0]);
        AdviceTables::new(base, code)
    }

    #[test]
    fn locked_entries_have_no_row_and_pages_turn_in_a_loop() {
        let mut s = NotesScreen::new(AdviceState::default(), tables(), Progress::default());
        // L'entrée 2 attend le jour 5 : pas de ligne (les entrées 3 et 4, nulles, ont la valeur 0).
        assert_eq!(&s.rows[..2], &[0, 1]);
        assert!(!s.rows.contains(&2));
        s.tour(keys::DOWN, keys::DOWN, false);
        assert_eq!((s.shown, s.page, s.pages), (1, 0, 3));
        let t = s.tour(0, keys::L, false);
        assert_eq!(
            (s.page, t.cues.len()),
            (2, 1),
            "L sur la page 0 : la dernière"
        );
        s.tour(0, keys::R, false);
        assert_eq!(s.page, 0, "R sur la dernière : la première");
        let t = s.tour(0, keys::B, false);
        assert_eq!(t.exit, Some(exits::BACK));
        assert_eq!(t.sounds, [sounds::BACK]);
    }
}
