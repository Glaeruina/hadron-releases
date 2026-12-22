//! Les questions du menu de la carte (état `0xE` du directeur) et la fenêtre du message qui les
//! porte (EXP-067, Save ; fiche `docs/re/systems/save-menu.md`) `[CRA][code lu ; CONFIRMÉ
//! EXP-067]`.
//!
//! Image : quelqu'un vous parle sans quitter la carte. Une fenêtre se déplie en haut, morceau
//! par morceau ; une plaque avec le nom de l'orateur se pose dessus ; la question s'écrit, un
//! petit cadre s'ouvre avec les réponses, on choisit. Pour « Save », *Yes* fait patienter le
//! temps que le jeu écrive la cartouche, tranche par tranche, puis annonce « Save complete. ».
//!
//! Ce module tient l'état ; le rythme (un pas par tour, dans l'ordre d'`AdvDirectorRun`) est
//! donné par [`super::Field::tour`].
//!
//! Non simulé : l'échec de l'écriture.

use std::sync::Arc;

use super::keys;
use super::sounds;
use crate::cell_anim::{CellPlayer, CellSequence};
use crate::sound::SoundRequest;

/// Les morceaux de la plaque de la fenêtre (`AdvMsgWindowParts`, `0x02156CE4`, lue dans la
/// ROM) : l'ouverture se lit depuis l'entrée 1, la fermeture aussi ; −1 = fin.
const OPENING: [i8; 13] = [1, 1, 2, 2, 3, 4, 5, 6, 7, 8, -1, -1, 0];
const CLOSING: [i8; 13] = [7, 6, 5, 4, 3, 2, 1, 0, -1, -1, -1, -1, 0];

/// Les messages de Save (`msg_system`) : la question, l'écriture, sa réussite.
pub const MESSAGE_QUESTION: u16 = 0x154;
pub const MESSAGE_SAVING: u16 = 0x155;
pub const MESSAGE_COMPLETE: u16 = 0x149;
pub const MESSAGE_FAILED: u16 = 0x14D;
/// Exit to Title : la liste (« Save and quit. », « Quit without saving. ») et la seconde
/// question (« Are you sure you want to quit without saving? ») ; *Yes* et *No*.
pub const MESSAGE_SAVE_AND_QUIT: u16 = 0x14A;
pub const MESSAGE_QUIT: u16 = 0x14B;
pub const MESSAGE_SURE: u16 = 0x14C;
pub const MESSAGE_YES: u16 = 0x138;
pub const MESSAGE_NO: u16 = 0x139;

/// L'orateur sans script (`AdvScriptGetSpeakerName`) : sa plaque est `name/hero.lz`.
pub const DEFAULT_SPEAKER: &str = "hero";

/// Les étapes de Save (`save_step`, `AdvDirector + 0x330`), et les réponses de la liste qui y
/// sont écrites.
pub mod step {
    pub const NONE: i32 = -1;
    pub const YES: i32 = 1;
    pub const NO: i32 = 2;
    pub const CANCELLED: i32 = 0xFFFF;
    pub const STORE: i32 = 10;
    pub const WRITE: i32 = 15;
    /// La première sauvegarde : les blocs E600, puis système, avant celui de la partie.
    pub const WAIT_RECORDS: i32 = 30;
    pub const WAIT_SYSTEM: i32 = 40;
    pub const WAIT: i32 = 50;
    pub const DONE: i32 = 100;
    pub const BACK: i32 = 1000;
    /// Exit to Title : *Yes* sur « Are you sure… ».
    pub const CONFIRMED: i32 = 4;
}

/// Les durées des animations de la fenêtre, lues dans la ROM par `hadron-assets` : la plaque
/// de l'orateur (`name/hero.lz`, séquence 0) et le cadre d'une liste de deux choix
/// (`scenario/msg_menu.lz`, séquence 0).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DialogAnims {
    pub plate: CellSequence,
    pub list_frame: CellSequence,
    /// La séquence 1 de `msg_menu` : le cadre d'une question à trois réponses
    /// (`AdvMsgMenuLoad(menu, 1)`).
    pub list_frame3: CellSequence,
}

/// Ce qu'un tour a demandé au dessin de la fenêtre (EXP-067, Save, partie d1), dans l'ordre du
/// tour : le morceau de la fenêtre, le cadre de la liste, puis la plaque.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DialogDraws {
    /// La source recopiée (0 à 8, `windowN.NSCR`) par `AdvNameTagCopyMapPart`.
    pub window_part: Option<u8>,
    /// Le cadre de la liste chargé (`AdvMsgMenuLoad` : dessiné dans la carte de travail, qui
    /// part entière vers BG0), et la page dont les tuiles sont recopiées ce tour.
    pub list_loaded: bool,
    pub list_page: Option<i32>,
    /// De même pour la plaque de l'orateur (`AdvNameTagLoad`, `AdvNameTagDrawToBg`).
    pub plate_loaded: bool,
    pub plate_page: Option<i32>,
    /// Les textes (partie d2) : la case de la fenêtre ouverte à la fin de son ouverture
    /// (`TextSlotOpenNext`) ; un message du menu écrit dans la boîte de la fenêtre (n° de
    /// `msg_system` : la question 0x154, « Saving... » 0x155, « Save complete. » 0x149 :
    /// `TextClearPage`, `TextSlotCloseLast`, `TextSetBox`, `TextSlotOpenNext`, l'écriture).
    pub window_opened: bool,
    pub message: Option<u16>,
    /// Les lignes de la liste écrites dans leur case : à l'ouverture (`ListMenuDrawRows`), ou
    /// redessinées (`TextBoxResetCurrent` puis `ListMenuDrawRows`) ; la liste fermée à la
    /// réponse (`ListMenuHideCursorClearText`, puis la boîte de la fenêtre).
    pub list_opened: bool,
    pub list_redrawn: bool,
    pub list_closed: bool,
    /// Exit to Title : la liste sans question (`AdvMsgMenuChoiceOpen(0, …)` : `TextClearPage`,
    /// `TextSlotCloseLast`), puis, à son ouverture dans la grande boîte, la dernière case
    /// fermée d'abord (`TextSlotCloseLast`) ; à sa fermeture (`0x14`), la case rouverte
    /// (`TextSlotOpenNext`).
    pub text_cleared: bool,
    /// La page effacée seule, la case gardée (`TextApplyPendingPageReset` : une réplique finie
    /// par `08 "P "` et suivie de `BattleStart`).
    pub page_cleared: bool,
    pub list_replaces_slot: bool,
    pub slot_reopened: bool,
    /// La dernière case fermée (`TextSlotCloseLast`, avant de replier la fenêtre), et un morceau
    /// de la fermeture (`TextClearPage`, `TextSlotCloseLast`).
    pub slot_closed: bool,
    pub window_closing: bool,
    /// Le curseur du texte (partie d3), dans l'ordre du tour : ses images rechargées
    /// (`TextCurLoadCursorRes` : 0 `cursor6`, 1 `cursor4`, séquence 0), sa place
    /// (`TextCurSetCursorPos`, `ListMenuUpdate`), sa séquence (`TextCurSetCursorAnimSeq`).
    pub cursor_res: Option<u8>,
    pub cursor_pos: Option<(i32, i32)>,
    pub cursor_seq: Option<u8>,
}

/// Le curseur rangé hors de l'écran (`TextCurSetCursorPos(0, 0x100)`) et sa place pendant
/// l'écriture et l'attente de A (`(0xEA, 0xA9)`).
pub(super) const CURSOR_AWAY: (i32, i32) = (0, 0x100);
pub(super) const CURSOR_CORNER: (i32, i32) = (0xEA, 0xA9);

/// La fenêtre du message (états 5 et 6, `AdvMsgWindowAnimStep`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Window {
    /// Le rang du morceau posé (`+0x310`), remis à 0 à la fin.
    pub part: u8,
    /// Fermée (`+0x311`).
    pub closed: bool,
}

/// La plaque du nom de l'orateur (`AdvNameTagRequestSpeaker`, `AdvNameTagUpdate`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NameTag {
    /// 0 apparition, 1 disparition, 2 changement (`+0x312`).
    pub mode: u8,
    /// Une demande est en cours (`+0x313`).
    pub request: bool,
    /// Le nom montré (`+0x314`, vide : aucun).
    pub name: String,
    /// Les tours de l'animation en cours (`+0x320`) : 0 avant le premier, qui charge la plaque.
    pub frames: u8,
    /// Le lecteur de la plaque chargée (aucun : jamais chargée, ou libérée).
    pub player: Option<CellPlayer>,
}

impl NameTag {
    /// `AdvNameTagRequestSpeaker(0)` : montrer l'orateur, s'il n'est pas déjà montré.
    pub fn show(&mut self, speaker: &str) {
        if self.request {
            return;
        }
        if self.name.is_empty() {
            self.name = speaker.to_owned();
            self.mode = 0;
            self.request = true;
        } else if self.name != speaker {
            self.name = speaker.to_owned();
            self.mode = 2;
            self.request = true;
        }
    }

    /// `AdvNameTagRequestSpeaker(1)` : cacher la plaque montrée.
    pub fn hide(&mut self) {
        if !self.request && !self.name.is_empty() {
            self.name.clear();
            self.mode = 1;
            self.request = true;
        }
    }

    /// `AdvNameTagUpdate`, une fois par tour : la demande en cours avance d'un pas.
    fn update(&mut self, plate: &CellSequence, draws: &mut DialogDraws) {
        if !self.request {
            return;
        }
        if self.mode == 0 {
            if self.frames == 0 {
                // `AdvNameTagLoad` (« hero » si le nom est vide) : la plaque repart de sa première
                // page, à 2,0.
                if self.name.is_empty() {
                    self.name = DEFAULT_SPEAKER.to_owned();
                }
                self.player = Some(CellPlayer::started(0x2000));
                draws.plate_loaded = true;
            }
            let p = self.player.as_mut().expect("plaque chargée");
            if p.active {
                self.frames = self.frames.wrapping_add(1);
                draws.plate_page = Some(p.page);
                p.tick(plate, 0x1000);
            } else {
                // Posée : figée en aller-retour, prête à repartir à l'envers à la disparition.
                p.forced_mode = 3;
                p.active = true;
                self.request = false;
                self.frames = 0;
            }
        } else {
            match self.player.as_mut() {
                Some(p) if p.active => {
                    self.frames = self.frames.wrapping_add(1);
                    draws.plate_page = Some(p.page);
                    p.tick(plate, 0x1000);
                }
                _ => {
                    // `AdvNameTagCellsRelease` ; un changement enchaîne sur l'apparition.
                    self.player = None;
                    self.frames = 0;
                    if self.mode == 2 {
                        self.mode = 0;
                    } else {
                        self.request = false;
                    }
                }
            }
        }
    }

    /// La page de la plaque (`AnimCellCurrentPage`), 0 sans plaque chargée.
    fn page(&self) -> i32 {
        self.player.map_or(0, |p| p.page)
    }
}

/// La liste de choix du programme (`ListMenu*`, `0x020DD264`) : deux choix pour les questions
/// de la carte ; l'écran Notes s'en sert aussi pour ses lignes ([`Self::rows`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ChoiceList {
    /// Les entrées (`+0x978`), les lignes visibles (`+0x97C`), le curseur (`+0x980`), la ligne
    /// du haut (`+0x988`), les tours de haut ou bas tenus (`+0x994`), l'annulation par B
    /// permise (`+0x984`).
    pub count: i32,
    pub visible: i32,
    pub cursor: i32,
    pub top: i32,
    pub held_tours: i32,
    pub cancelable: bool,
    /// Les lignes redessinées au dernier pas (un pas de haut ou bas, même sans bouger).
    pub redrawn: bool,
    /// Le curseur a bougé au dernier pas (le son de déplacement, `ListMenuPlaySe(2)`).
    pub moved: bool,
    /// Sa boîte (`ListMenuSetWindowRect` : x, y, largeur, hauteur) et ses deux textes (n° de
    /// `msg_system`).
    pub area: (i32, i32, u32, u32),
    pub items: [u16; 3],
}

impl ChoiceList {
    /// `ListMenuClear`, deux ou trois `ListMenuAddItem` (valeurs 1 à `count`), `ListMenuOpen`
    /// dans une fenêtre de 48 px de haut à l'interligne 4 (lignes de 12 + 4 px) : la petite
    /// boîte à droite après une question (200, 128 − 16 × `count`, 40 × 48), la grande sinon
    /// (16, 138, 216 × 48).
    fn open(cancelable: bool, big: bool, items: [u16; 3], count: i32) -> Self {
        let area = if big {
            (16, 138, 216, 48)
        } else {
            (200, 128 - 16 * count, 40, 48)
        };
        Self {
            area,
            items,
            count,
            visible: count.min(48 / (12 + 4)),
            cursor: 0,
            top: 0,
            held_tours: 0,
            cancelable,
            redrawn: false,
            moved: false,
        }
    }

    /// Une liste de `count` lignes rouverte sur un curseur gardé (`ListMenuClear` : B permis ;
    /// `ListMenuOpen` : `visible` lignes au plus, curseur et ligne du haut de départ, tenue à 0).
    pub fn rows(count: i32, visible: i32, cursor: i32, top: i32) -> Self {
        Self {
            count,
            visible: count.min(visible),
            cursor,
            top,
            cancelable: true,
            ..Self::default()
        }
    }

    /// Amélioration PC (13.6) : le curseur posé d'un coup sur la ligne `to` (la souris, une grille),
    /// la ligne du haut juste assez déplacée pour qu'elle se voie.
    pub fn go_to(&mut self, to: i32) {
        if to != self.cursor {
            self.cursor = to;
            self.top = self.top.clamp((to - self.visible + 1).max(0), to);
            (self.moved, self.redrawn) = (true, true);
        }
    }

    /// La place du curseur devant la ligne du curseur (x − 12, y + 2 ; 12 + 4 pixels par
    /// ligne), et caché (`ListMenuHideCursorClearText` : y = 200).
    fn cursor_place(&self) -> (i32, i32) {
        let (x, y, _, _) = self.area;
        (x - 12, y + 2 + 16 * (self.cursor - self.top))
    }

    fn cursor_hidden(&self) -> (i32, i32) {
        (self.area.0 - 12, 200)
    }

    /// `ListMenuUpdate` : haut et bas (un pas au premier tour tenu, puis après 18 tours, tous
    /// les 3 ; la liste boucle, mais pas pendant la répétition), A rend la valeur de l'entrée
    /// (son rang + 1), B `0xFFFF` si l'annulation est permise.
    pub fn update(&mut self, held: u16, pressed: u16) -> Option<i32> {
        let mut turn = false;
        self.moved = false;
        if held & (keys::UP | keys::DOWN) == 0 {
            self.held_tours = 0;
        } else {
            let c = self.held_tours;
            turn = c == 0 || (c > 17 && (c - 18) % 3 == 0);
            self.held_tours += 1;
        }
        if held & keys::UP != 0 && turn {
            if self.cursor < 1 {
                if self.held_tours < 18 {
                    self.moved = true;
                    self.cursor = self.count - 1;
                    if self.visible <= self.count {
                        self.top = self.count - self.visible;
                    }
                }
            } else {
                self.moved = true;
                self.cursor -= 1;
                if self.cursor < self.top && self.top > 0 {
                    self.top -= 1;
                }
            }
        }
        self.redrawn = turn;
        if held & keys::DOWN != 0 && turn {
            if self.cursor < self.count - 1 {
                self.moved = true;
                self.cursor += 1;
                let bottom = self.top + self.visible;
                if bottom <= self.cursor && bottom < self.count {
                    self.top += 1;
                }
            } else if self.held_tours < 18 {
                self.moved = true;
                self.cursor = 0;
                if self.visible <= self.count {
                    self.top = 0;
                }
            }
        }
        if pressed & keys::A != 0 {
            return Some(self.cursor + 1);
        }
        if pressed & keys::B != 0 && self.cancelable {
            return Some(step::CANCELLED);
        }
        None
    }
}

/// Tout ce que la carte garde pour ses questions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dialog {
    pub anims: Arc<DialogAnims>,
    pub window: Window,
    pub name_tag: NameTag,
    /// La liste ouverte (états `0x12`) et le lecteur de son cadre (cellule 0 de `msg_menu`).
    pub list: ChoiceList,
    /// Les réponses écrites d'une question de script (une réplique de son étiquette), à la
    /// place des textes de `list.items` ; `None` : le texte système.
    pub answers: [Option<String>; 3],
    /// Une question à trois réponses (`AdvMsgMenuLoad(menu, 1)` : la cellule et la séquence 1
    /// du cadre, trois lignes) `[CRA][code lu ; EXP-073]`.
    pub three: bool,
    pub list_frame: CellPlayer,
    /// L'étape de Save, et la réponse de la liste (`+0x330`, [`step`]).
    pub save_step: i32,
    /// Les pas qui restent à la tâche d'écriture de la sauvegarde (`BackupTaskStep`, un par
    /// tour) : 0 = libre.
    pub write_left: u16,
    /// Vrai au tour où le jeu range l'état de la carte (`AdvDirectorStateStore`, étape 10),
    /// puis au tour où il demande l'écriture du bloc de partie (`SaveGameBlockWrite`) : le
    /// client range alors la carte, puis écrit la sauvegarde.
    pub store_requested: bool,
    pub write_requested: bool,
    /// Posés par le client : la partie n'a jamais été sauvée (`SaveGameStateGet` = 0 : trois
    /// blocs à écrire) ; l'écriture a raté (`BackupLastResult` = 0).
    pub first_save: bool,
    pub write_failed: bool,
    /// Ce que le tour a demandé au dessin de la fenêtre.
    pub draws: DialogDraws,
    /// Les fenêtres 2D du haut posées par une réplique (`AdvScriptCmdTalk`, à la préparation de
    /// son message : `WININ` et `WINOUT` à `0x3F`, la fenêtre 0 de (0, 0) à (255, 192)) ;
    /// remises par `AdvDirectorInit` (le retour sur la carte : `WINOUT` à `0x20`)
    /// `[CRA][code lu ; CONFIRMÉ EXP-070 : états 2D et captures du film de la défaite]`.
    pub talk_windows: bool,
}

/// Les pas de la tâche d'écriture d'un bloc de `size` octets (`BackupWriteTaskStep`) : la
/// préparation (signature, version, CRC), les tranches de 0x100 octets des deux copies, la fin.
const fn write_tours(size: u16) -> u16 {
    1 + 2 * size.div_ceil(0x100) + 1
}

/// Ceux des blocs E600, système et de partie `[CRA][CONFIRMÉ EXP-067, EXP-074]`.
pub const RECORDS_WRITE_TOURS: u16 = write_tours(0xCD4);
pub const SYSTEM_WRITE_TOURS: u16 = write_tours(0x34);
pub const GAME_BLOCK_WRITE_TOURS: u16 = write_tours(0x56B8);

impl Default for Dialog {
    fn default() -> Self {
        Self {
            anims: Arc::default(),
            window: Window {
                part: 0,
                closed: true,
            },
            name_tag: NameTag::default(),
            list: ChoiceList::default(),
            answers: [None, None, None],
            three: false,
            list_frame: CellPlayer {
                page: 0,
                time: 0,
                speed: 0x1000,
                active: false,
                reverse: false,
                forced_mode: 0,
            },
            save_step: step::NONE,
            write_left: 0,
            store_requested: false,
            write_requested: false,
            first_save: false,
            write_failed: false,
            draws: DialogDraws::default(),
            talk_windows: false,
        }
    }
}

impl Dialog {
    /// `AdvMsgWindowAnimStep` (états 5 et 6) : rend l'état suivant (`back` une fois fini :
    /// `0xE` pour les questions du menu, `0xC` pour une partition) ; `speaker` : la plaque de
    /// l'orateur (`AdvScriptGetSpeakerName`).
    pub(super) fn window_step(&mut self, state: i32, back: i32, speaker: &str) -> i32 {
        let mut done = false;
        if state == 5 {
            let next = usize::from(self.window.part) + 1;
            if OPENING[next] == -1 {
                if !self.name_tag.request {
                    self.window.closed = false;
                    self.draws.window_opened = true;
                    done = true;
                }
            } else {
                self.window.part = next as u8;
                self.draws.window_part = Some(OPENING[next] as u8);
            }
            if !self.name_tag.request
                && (!self.window.closed || OPENING[usize::from(self.window.part)] > 5)
            {
                self.name_tag.show(speaker);
            }
        } else if !self.name_tag.request || self.name_tag.page() < 3 {
            let next = usize::from(self.window.part) + 1;
            if CLOSING[next] == -1 {
                self.window.closed = true;
                done = true;
            } else {
                self.window.part = next as u8;
                self.draws.window_part = Some(CLOSING[next] as u8);
                self.draws.window_closing = true;
            }
        }
        if done {
            self.window.part = 0;
            back
        } else {
            state
        }
    }

    /// `AdvMsgMenuChoiceStep` (états `0x10` à `0x15`, sans script) : rend l'état suivant. Avec
    /// une question (`0x10`) : le cadre s'anime, la liste dans la petite boîte (`0x12`), le
    /// cadre rejoue à l'envers (`0x11`) ; sans question (`0x13`) : la liste dans la grande
    /// boîte (`0x15`), sans animation (`0x14`).
    /// `out` reçoit les sons de la liste (`ListMenuPlaySe`) : 9 le curseur qui bouge, 7 pour A,
    /// 8 pour B.
    pub(super) fn choice_step(
        &mut self,
        state: i32,
        held: u16,
        pressed: u16,
        out: &mut Vec<SoundRequest>,
        back: i32,
        cancelable: bool,
    ) -> i32 {
        if state == 0x12 || state == 0x15 {
            let answer = self.list.update(held, pressed);
            if self.list.moved {
                out.push(SoundRequest::Screen(sounds::MOVE));
            }
            match answer {
                Some(step::CANCELLED) => out.push(SoundRequest::Screen(sounds::BACK)),
                Some(_) => out.push(SoundRequest::Screen(sounds::OK)),
                None => {}
            }
            self.draws.list_redrawn = self.list.redrawn;
            self.draws.cursor_pos = Some(self.list.cursor_place());
            let Some(answer) = answer else {
                return state;
            };
            self.draws.list_closed = true;
            // `ListMenuHideCursorClearText` : le curseur descend en y = 200, hors de l'écran.
            self.draws.cursor_pos = Some(self.list.cursor_hidden());
            self.save_step = answer;
            if state == 0x12 {
                // Le cadre rejoue son animation à l'envers.
                self.list_frame.forced_mode = 3;
                self.list_frame.active = true;
            }
            return state - 1;
        }
        if self.list_frame.active {
            // `AdvMsgMenuQueueChars` (la page d'avant le pas), puis le pas.
            self.draws.list_page = Some(self.list_frame.page);
            let anim = if self.three {
                &self.anims.list_frame3
            } else {
                &self.anims.list_frame
            };
            self.list_frame.tick(anim, 0x1000);
            return state;
        }
        if state == 0x10 || state == 0x13 {
            let big = state == 0x13;
            let items = self.list.items;
            self.list = ChoiceList::open(cancelable, big, items, 2 + i32::from(self.three));
            self.draws.list_opened = true;
            self.draws.list_replaces_slot = big;
            self.draws.cursor_seq = Some(0);
            self.draws.cursor_pos = Some(self.list.cursor_place());
            state + 2
        } else {
            self.draws.slot_reopened = state == 0x14;
            back
        }
    }

    /// La question d'une partition (`AdvScriptCmdChoice`, `AdvMsgMenuLoad`) : *Yes* / *No* ou
    /// les réponses écrites, le cadre qui repart, l'état `0x10` ; la question est la réplique
    /// déjà écrite.
    pub(super) fn open_script_choice(
        &mut self,
        big: bool,
        answers: [Option<String>; 3],
        three: bool,
    ) -> i32 {
        self.list.items = [MESSAGE_YES, MESSAGE_NO, 0];
        self.answers = answers;
        self.three = three;
        self.list_frame = CellPlayer::started(0x2000);
        self.draws.list_loaded = true;
        self.draws.list_page = Some(0);
        self.save_step = step::NONE;
        if big {
            // Une réponse longue : la grande liste, sans l'animation du cadre.
            self.list_frame.active = false;
            0x13
        } else {
            0x10
        }
    }

    /// `AdvMsgMenuChoiceOpen` avec une question (`n`, écrite dans la boîte de la fenêtre) :
    /// le cadre de la liste repart, dessiné dans la carte de travail, ses tuiles de la première
    /// page recopiées.
    fn open_question(&mut self, n: u16, items: [u16; 2]) -> i32 {
        self.list.items = [items[0], items[1], 0];
        self.answers = [None, None, None];
        self.three = false;
        self.list_frame = CellPlayer::started(0x2000);
        self.draws.list_loaded = true;
        self.draws.list_page = Some(0);
        self.draws.message = Some(n);
        0x10
    }

    /// `AdvMainMenuSaveQuitState` (état `0xE`) pour Save (choix 6) et Exit to Title (choix 5,
    /// puis 8 pendant la seconde question, remis à 5 en revenant) : un pas ; `pressed` : les
    /// touches appuyées lues à la fin du tour d'avant. Rend l'état suivant (`0xD` : retour à la
    /// roue), s'il faut rallumer les icônes du menu, et si la carte doit partir vers
    /// l'écran-titre (code de sortie `0x16`).
    pub(super) fn save_step(
        &mut self,
        pressed: u16,
        choice: &mut i8,
        out: &mut Vec<SoundRequest>,
    ) -> (i32, bool, bool) {
        self.write_requested = false;
        self.store_requested = false;
        match self.save_step {
            s if s < 0 => {
                if self.window.closed {
                    return (5, false, false);
                }
                self.name_tag.show(DEFAULT_SPEAKER);
                if *choice == 6 {
                    let items = [MESSAGE_YES, MESSAGE_NO];
                    return (self.open_question(MESSAGE_QUESTION, items), false, false);
                }
                // Exit to Title : `AdvMsgMenuChoiceOpen(0, « Save and quit. », « Quit without
                // saving. »)` : la page effacée, la case fermée ; le cadre dessiné, sa première
                // page recopiée, mais éteint aussitôt.
                self.list.items = [MESSAGE_SAVE_AND_QUIT, MESSAGE_QUIT, 0];
                self.answers = [None, None, None];
                self.three = false;
                self.list_frame = CellPlayer::started(0x2000);
                self.list_frame.active = false;
                self.draws.list_loaded = true;
                self.draws.list_page = Some(0);
                self.draws.text_cleared = true;
                (0x13, false, false)
            }
            step::YES if *choice == 8 => {
                self.save_step = step::CONFIRMED;
                (0xE, false, false)
            }
            step::NO if *choice == 5 => {
                *choice = 8;
                let items = [MESSAGE_YES, MESSAGE_NO];
                (self.open_question(MESSAGE_SURE, items), false, false)
            }
            step::YES => {
                self.draws.message = Some(MESSAGE_SAVING);
                self.save_step = step::STORE;
                (0xE, false, false)
            }
            step::STORE => {
                self.draws.cursor_res = Some(1);
                self.draws.cursor_pos = Some(CURSOR_CORNER);
                self.draws.cursor_seq = Some(1);
                // `AdvDirectorStateStore`, l'état du directeur à 0 : fait par le client.
                self.store_requested = true;
                self.save_step = step::WRITE;
                (0xE, false, false)
            }
            step::WRITE => {
                // Le client écrit tous les blocs d'un coup ; l'attente est celle du jeu.
                self.write_requested = true;
                self.write_failed = false;
                (self.save_step, self.write_left) = if self.first_save {
                    (step::WAIT_RECORDS, RECORDS_WRITE_TOURS)
                } else {
                    (step::WAIT, GAME_BLOCK_WRITE_TOURS)
                };
                (0xE, false, false)
            }
            step::WAIT_RECORDS if self.write_left == 0 && !self.write_failed => {
                (self.save_step, self.write_left) = (step::WAIT_SYSTEM, SYSTEM_WRITE_TOURS);
                (0xE, false, false)
            }
            step::WAIT_SYSTEM if self.write_left == 0 && !self.write_failed => {
                (self.save_step, self.write_left) = (step::WAIT, GAME_BLOCK_WRITE_TOURS);
                (0xE, false, false)
            }
            step::WAIT_RECORDS | step::WAIT_SYSTEM | step::WAIT => {
                if self.write_left == 0 {
                    let (message, sound) = if self.write_failed {
                        (MESSAGE_FAILED, sounds::SAVE_FAILED)
                    } else {
                        (MESSAGE_COMPLETE, sounds::SAVE_OK)
                    };
                    self.draws.cursor_pos = Some(CURSOR_AWAY);
                    self.draws.cursor_res = Some(0);
                    self.draws.cursor_seq = Some(1);
                    self.draws.message = Some(message);
                    out.push(SoundRequest::Screen(sound));
                    self.save_step = step::DONE;
                }
                (0xE, false, false)
            }
            step::DONE => {
                // Le code `08 'P'` du texte attend A ou B appuyés, le curseur dans le coin
                // (`TextHandleWaitCode`), rangé quand la touche arrive.
                if pressed & (keys::A | keys::B) != 0 {
                    self.draws.cursor_pos = Some(CURSOR_AWAY);
                    self.save_step = step::BACK;
                } else {
                    self.draws.cursor_pos = Some(CURSOR_CORNER);
                }
                (0xE, false, false)
            }
            _ => {
                // *No*, B, ou la fin de *Yes* : la plaque cachée et les icônes rallumées si une
                // plaque est montrée (ou en cours de demande sans nom), puis la fenêtre
                // fermée, puis la roue.
                let brighten = !self.name_tag.name.is_empty() != self.name_tag.request;
                if brighten {
                    self.name_tag.hide();
                }
                if !self.window.closed {
                    self.draws.slot_closed = true;
                    return (6, brighten, false);
                }
                // La fenêtre fermée : vers l'écran-titre (*Yes* sur « Are you sure… », ou la
                // fin de « Save and quit. »), sinon la roue ; le choix 8 redevient 5.
                let s = self.save_step;
                let exit =
                    (*choice == 8 && s == step::CONFIRMED) || (*choice == 5 && s == step::BACK);
                if *choice != 6 {
                    *choice = 5;
                }
                self.save_step = step::NONE;
                (if exit { 0xE } else { 0xD }, brighten, exit)
            }
        }
    }

    /// Ce qui avance à chaque tour hors des états : la plaque (`AdvNameTagUpdate`).
    pub(super) fn name_tag_update(&mut self) {
        self.name_tag.update(&self.anims.plate, &mut self.draws);
    }

    /// Un pas de la tâche d'écriture (`BackupTaskStep`, une fois par tour).
    pub(super) fn backup_step(&mut self) {
        self.write_left = self.write_left.saturating_sub(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writing_the_game_block_takes_176_tours() {
        assert_eq!(
            [
                RECORDS_WRITE_TOURS,
                SYSTEM_WRITE_TOURS,
                GAME_BLOCK_WRITE_TOURS
            ],
            [28, 4, 176]
        );
    }

    #[test]
    fn the_list_wraps_on_a_press_but_not_while_repeating() {
        let mut l = ChoiceList::open(true, false, [MESSAGE_YES, MESSAGE_NO, 0], 2);
        // Haut sur Yes : No (bouclage au premier tour tenu).
        assert_eq!(l.update(keys::UP, keys::UP), None);
        assert_eq!(l.cursor, 1);
        // Haut tenu : la répétition ne boucle pas, le curseur reste sur Yes une fois arrivé.
        for _ in 0..40 {
            l.update(keys::UP, 0);
        }
        assert_eq!(l.cursor, 0);
        assert_eq!(l.update(0, keys::A), Some(step::YES));
        assert_eq!(l.update(0, keys::B), Some(step::CANCELLED));
    }
}
