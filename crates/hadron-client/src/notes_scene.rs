//! L'écran Notes dans le client (EXP-067, Notes, partie d) : la logique de `hadron_sim::notes`
//! et le dessin des deux écrans, comme le jeu.
//!
//! Image : la simulation dit ce qui a changé à chaque tour (liste refaite, lignes redessinées,
//! onglets qui glissent) ; la scène refait les mêmes gestes sur sa mémoire vidéo que le jeu sur
//! la sienne : ouvrir et fermer des cases de texte, y écrire, ranger les sprites.
//!
//! Fiche : `docs/re/systems/notes-screen.md`.

use std::collections::HashMap;

use hadron_assets::{NotesBottomArt, NotesObjArt, NotesScreenArt, NotesTexts, PortraitArt};
use hadron_sim::notes::{CHARACTERS, FIRST_PORTRAIT, NotesScreen, TAB_IN, Tour, UNKNOWN};

use crate::cell_anim::CellAnimation;
use crate::hud2d::{Oam, affine_matrices, scroll_thumb};
use crate::portrait::{MAX_OBJS, Portrait};
use crate::text::{Align, Pitch};
use crate::text_layer::{TextBox, TextLayer};

/// Le système de texte de l'écran du haut (`TextSysCreateBitmapMode`) : cases d'OAM 0 à 59,
/// cases de texte dès la tuile `0x305` (`0x18280` / 128), palette 13 `[CRA][CONFIRMÉ EXP-067]`.
pub mod top_text {
    pub const FIRST_OAM: usize = 0;
    pub const OAM_COUNT: usize = 0x3C;
    pub const FIRST_TILE: usize = 0x18280 / 128;
    pub const PALETTE: u16 = 13;
    /// La boîte de l'onglet `n` (`AdviceTabTitlesDraw`).
    pub fn tab_box(n: i32) -> super::TextBox {
        super::TextBox {
            x: 13 * n + 12,
            y: 4 * n + 0x2C,
            width: 184,
            height: 16,
        }
    }
    /// La fenêtre de la liste (`ListMenuSetWindowRect(0x2C, 0x58, 0xB8, 0x50)`) et l'écart de
    /// deux lignes (police de 12, `ListMenuSetRowSpacing(8)`).
    pub const LIST_BOX: super::TextBox = super::TextBox {
        x: 0x2C,
        y: 0x58,
        width: 0xB8,
        height: 0x50,
    };
    pub const ROW_STEP: u32 = 12 + 8;
    /// L'encre de la ligne du curseur, des autres lignes, du titre de l'onglet courant et des
    /// autres.
    pub const INK_CURSOR: u8 = 8;
    pub const INK_OTHER: u8 = 9;
}

/// Le système de texte de l'écran du bas (`TextSysCreateBitmapMode`, mêmes réglages que celui du
/// haut, sur le moteur B) et la fiche (`AdviceScreenRun`) `[CRA][code lu]` : effacée puis écrite
/// à l'encre 8 dans une case neuve, d'un coup à l'ouverture, sinon 3 caractères par tour
/// (`TextSetTypeDelay(-3)`, `TextLowerUpdate` dans le dessin du tour).
pub mod bottom_text {
    use super::TextBox;
    pub const INK: u8 = 8;
    pub const TYPED_PER_TOUR: usize = 3;
    /// La boîte de la fiche, et celle de *Characters* (le portrait à droite) ; à l'ouverture,
    /// toujours la première.
    pub const ENTRY_BOX: TextBox = TextBox {
        x: 0x20,
        y: 8,
        width: 0xB8,
        height: 0x90,
    };
    pub const CHARACTER_BOX: TextBox = TextBox {
        x: 0x10,
        y: 0x14,
        width: 0x80,
        height: 0x90,
    };
}

/// Les cellules (`AdviceDrawCells`, `AdviceScreenLoadRes`) `[CRA][code lu ; CONFIRMÉ EXP-067]`.
pub mod cells {
    /// Le gestionnaire d'OAM des cellules du haut (`+0xA1C` : cases 68 à 127, groupes affines
    /// 0 à 3) et celui du curseur du texte (cases 60 à 67).
    pub const TOP_OAM: (usize, usize) = (0x44, 0x3C);
    pub const CURSOR_OAM: (usize, usize) = (0x3C, 8);
    /// La barre de défilement (cellule `0xE` en x = `0xE8`, étirée, sur `0x68` pixels depuis
    /// y = `0x4C`), le fond d'une ligne (`0xC` en (`0x24`, `0x60` + `0x14` × ligne)), l'icône
    /// (`0xF` en (`0x14`, `0x14`)), le titre (`0xD` en (`0x80`, 8)).
    pub const BAR: (usize, i32, i32, i32) = (0xE, 0xE8, 0x4C, 0x68);
    pub const ROW: (usize, i32, i32, i32) = (0xC, 0x24, 0x60, 0x14);
    pub const ICON: (usize, i32, i32) = (0xF, 0x14, 0x14);
    pub const TITLE: (usize, i32, i32) = (0xD, 0x80, 8);
    /// Les places des 6 animations (séquences 1 à 6 de `cell.NANR`) : flèche haut, flèche bas,
    /// « B Back », « A Confirm » en haut ; flèches L et R des pages en bas.
    pub const ANIMS: [(i32, i32); 6] = [
        (0x80, 0x50),
        (0x80, 0xB0),
        (0xAC, 0xBB),
        (0xE6, 0xBB),
        (0x48, 0xB0),
        (0xB8, 0xB0),
    ];
    /// Le curseur de la liste : séquence 0, vitesse 0,5 (`TextSysCursorAnimSpeed(0x800)`) avancée
    /// de 2,0 par image (`TextSysCursorAnimStep`) : une page par image, la vitesse 1,0 de notre
    /// lecteur ; devant la ligne du curseur (la fenêtre − 12, + 2, `ListMenuUpdate`) ; ses sprites
    /// en palette 0 (`TextSysCursorDrawToOamManager` remplace celle de la cellule).
    pub const CURSOR_SPEED: i32 = 0x1000;
    /// La couleur qui pulse : couleurs 12 à 15 de la palette étendue 0 des sprites, d'après les
    /// couleurs 12 à 15 de la palette 1 de `plt.NCLR` (`+0x218`).
    pub const PULSE_AT: usize = 0x18;
    pub const PULSE_FROM: usize = 0x218;
    /// Le gestionnaire d'OAM des cellules du bas (`+0xA64` : cases 76 à 127 du moteur B) ;
    /// `AdviceDrawCells` ajoute `0x200` au n° de tuile de chacune (sur 10 bits) : `char.NCGR`
    /// est en `0x10000` de la mémoire des sprites du bas.
    pub const BOTTOM_OAM: (usize, usize) = (0x4C, 0x34);
    pub const BOTTOM_TILES: u16 = 0x200;
    /// Les cellules 2 et 3 entre les flèches L et R des pages (`AdviceDrawCells`).
    pub const PAGE_CELLS: [(usize, i32, i32); 2] = [(2, 0x58, 0xB0), (3, 0xA8, 0xB0)];
}

/// Le compteur de pages du bas (`AdviceDrawEntryBgCells`) `[CRA][code lu]` : les pages de
/// l'animation `down_page` dessinées en cases de BG1, le cadre avec ses tuiles réservées décalées
/// de `0x14`, le chiffre sans décalage.
pub mod page_counter {
    pub const FRAME_OFFSET: u16 = 0x14;
    /// (cadre, chiffre) : une liste de rubriques, puis selon le nombre de pages (le chiffre
    /// suit la page montrée).
    pub fn pages(topics: bool, page: i32, pages: i32) -> (usize, usize) {
        let page = page.max(0) as usize;
        match (topics, pages) {
            (true, _) => (8, 0),
            (false, 2) => (7, 2 + page),
            (false, 3) => (7, 4 + page),
            _ => (9, 1),
        }
    }
}

/// Le portrait de l'écran du bas (`AdviceScreenSetup`, `AdviceScreenRun`) `[CRA][code lu]` :
/// ses sprites dans les cases 60 à 75 du moteur B (`CellsToOam(…, 0x3C, 0x10, …)`), sa place
/// recalculée à chaque tour.
pub mod portrait_place {
    pub const OAM: (usize, usize) = (0x3C, super::MAX_OBJS);
    /// Hors de l'écran à l'installation (`AdvPortraitSetPos(0x180, 0x60)`).
    pub const START: (i32, i32) = (0x180, 0x60);
    pub const Y: i32 = 0x60;

    /// La place x : `0x90` + (16 − le glissement du premier onglet)² en *Characters* (la liste
    /// du niveau 1), `0x90` + 16² hors de *Characters* ; un carré au-delà de `0x80` vaut `0xF0`
    /// (hors de l'écran).
    pub fn x(characters: bool, first_tab: i32) -> i32 {
        let v = if characters { 16 - first_tab } else { 16 };
        let square = if v * v > 0x80 { 0xF0 } else { v * v };
        square + 0x90
    }
}

/// Ce que l'écran lit dans la ROM, décodé une fois : les fonds des deux écrans, les sprites, les
/// textes, les portraits (ceux de la table de *Characters* et celui de l'installation).
#[derive(Clone, Debug)]
pub struct NotesArt {
    pub top: NotesScreenArt,
    pub bottom: NotesBottomArt,
    pub obj: NotesObjArt,
    pub texts: NotesTexts,
    pub portraits: HashMap<String, PortraitArt>,
}

impl NotesArt {
    pub fn load(rom: &hadron_rom::Rom) -> Result<Self, hadron_assets::AssetError> {
        Ok(Self {
            top: hadron_assets::load_notes_top(rom)?,
            bottom: hadron_assets::load_notes_bottom(rom)?,
            obj: hadron_assets::load_notes_obj(rom)?,
            texts: hadron_assets::load_notes_texts(rom)?,
            portraits: {
                let tables = hadron_assets::load_advice_tables(rom)?;
                let mut names = tables.portrait_names();
                names.push(FIRST_PORTRAIT.to_owned());
                names
                    .into_iter()
                    .map(|name| {
                        let art = hadron_assets::load_portrait(rom, &name)?;
                        Ok((name, art))
                    })
                    .collect::<Result<_, hadron_assets::AssetError>>()?
            },
        })
    }
}

/// Les registres du moteur A (l'écran du haut) pendant Notes, fixes `[CRA][CONFIRMÉ EXP-067]`
/// (états 2D relevés) : BG1, BG3 et les sprites, 256 couleurs et palettes étendues, mélange des
/// premières cibles BG1 et sprites sur BG0, BG2, BG3 et la toile de fond (8/16 et 8/16).
pub mod top_registers {
    pub const DISPCNT: u32 = 0xC021_1A18;
    pub const BG_CONTROL: [u16; 4] = [0x3880, 0x2185, 0x4086, 0x2387];
    pub const BLDCNT: u16 = 0x0D42;
    pub const BLDALPHA: u16 = 0x0808;
}

/// Les registres du moteur B (l'écran du bas) pendant Notes, fixes `[CRA][CONFIRMÉ EXP-067]`
/// (71 états relevés) : BG1, BG3 et les sprites, 256 couleurs et palettes étendues ; mélange de
/// BG0 et BG1 sur BG2, BG3 et les sprites (8/16 et 8/16), posé après le fondu d'entrée comme en
/// haut.
pub mod bottom_registers {
    pub const DISPCNT: u32 = 0xC021_1A10;
    pub const BG_CONTROL: [u16; 4] = [0x091D, 0x0184, 0xC48A, 0x0387];
    pub const BLDCNT: u16 = 0x1C43;
    pub const BLDALPHA: u16 = 0x0808;
}

/// La luminosité des deux écrans (le registre `MASTER_BRIGHT` à la fin de l'image) pendant les
/// fondus bloquants de Notes `[CRA][CONFIRMÉ EXP-067]` (lignes `B` des carnets, cinq séances) :
/// `since_first` images après le premier dessin, `before_exit` images avant la sortie (l'image où
/// `AdviceScreenFree` commence). À l'entrée : −16 pendant 3 images de plus, puis −14 à −4 de 2
/// en 2 (`ScreensFadeInBlocking(0, 2)`), puis 0 dès le premier tour de la boucle ; à la sortie
/// (`ScreensFadeOutBlocking(0, 2)`) : −2 six images avant, puis −2 par image jusqu'à −14.
pub fn fade_brightness(since_first: i64, before_exit: i64) -> i32 {
    if before_exit < 0 {
        -16
    } else if before_exit <= 6 {
        (-2 * (7 - before_exit)) as i32
    } else if since_first <= 3 {
        -16
    } else if since_first <= 9 {
        (-16 + 2 * (since_first - 3)) as i32
    } else {
        0
    }
}

/// Le mélange (`BLDCNT`, `BLDALPHA`) est posé après le fondu d'entrée (`SetBlendDefaultA(2,
/// 0xD)`, `SetBlendDefaultB(3, 0x1C)`, avant la boucle) : jusque-là `BLDCNT` vaut 0 (état relevé
/// à l'image 150). Le registre à la fin de l'image `since_first` images après le premier dessin
/// le porte à partir de 11 `[CRA][CONFIRMÉ EXP-067]` (captures des deux films).
pub fn entry_blending(since_first: i64) -> bool {
    since_first >= 11
}

/// La mémoire 2D de l'écran du haut (moteur A) que la scène écrit.
#[derive(Clone, Debug)]
pub struct NotesTop {
    /// Les fonds (128 Kio) et leurs palettes étendues (32 Kio), posés une fois.
    pub bg: Vec<u8>,
    pub bg_ext: Vec<u8>,
    /// La mémoire des sprites (128 Kio), ses palettes étendues (8 Kio) et l'OAM.
    pub obj: Vec<u8>,
    pub obj_ext: Vec<u8>,
    pub oam: Oam,
    /// Les palettes standard (fonds puis sprites, `0x400` octets) : la palette 13 des sprites
    /// porte les couleurs de la police.
    // La palette 14 des sprites (posée par le système de texte) reste vide : aucun sprite du
    // haut de Notes ne s'en sert `[CRA][code lu]`.
    pub palette: Vec<u8>,
    text: TextLayer,
}

/// La mémoire 2D de l'écran du bas (moteur B) que la scène écrit.
#[derive(Clone, Debug)]
pub struct NotesBottom {
    /// Les fonds (128 Kio) et leurs palettes étendues (32 Kio).
    pub bg: Vec<u8>,
    pub bg_ext: Vec<u8>,
    /// Le tampon de la carte `down_bg1_adv` en mémoire principale : le compteur de pages y est
    /// dessiné, et il garde les cases d'un dessin à l'autre (un cadre plus petit laisse ce que
    /// le précédent débordait).
    adv_map: Vec<u16>,
    /// Les copies mises en file vers les fonds (`QueueVramCopy` : place, octets), parties au
    /// retour de balayage suivant.
    queued: Vec<(usize, Vec<u8>)>,
    /// La mémoire des sprites (128 Kio : `char.NCGR` en `0x10000`, les cases de texte), l'OAM et
    /// les palettes standard (la palette 13 des sprites : la police).
    pub obj: Vec<u8>,
    pub oam: Oam,
    pub palette: Vec<u8>,
    /// Les palettes étendues des sprites du bas (8 Kio : `plt.NCLR`, comme en haut).
    pub obj_ext: Vec<u8>,
    text: TextLayer,
    /// Les cellules du tour (cases 76 à 127), en attente du retour de balayage suivant.
    pending_cells: Option<Vec<[u16; 4]>>,
    /// Le portrait, ses sprites du tour (cases 60 à 75) en attente du retour de balayage, et
    /// ses tuiles et sa palette mises en file (`AdvPortraitQueueGfx`).
    portrait: Portrait,
    pending_portrait: Option<Vec<[u16; 4]>>,
    queued_portrait: Option<(Vec<u8>, Vec<u8>)>,
    /// La fiche en cours d'écriture, et ses caractères déjà écrits ; `starting` : le message
    /// vient d'être posé, le prochain dessin n'écrit encore rien.
    entry_text: String,
    typed: usize,
    starting: bool,
}

/// L'écran Notes.
#[derive(Clone, Debug)]
pub struct NotesScene {
    pub screen: NotesScreen,
    pub top: NotesTop,
    pub bottom: NotesBottom,
    bottom_art: NotesBottomArt,
    texts: NotesTexts,
    obj: NotesObjArt,
    portraits: HashMap<String, PortraitArt>,
    /// Les textes-arguments (`TextSetStringArg` 0 à 3) : nom du joueur, titre, meilleur combat,
    /// arène des donjons.
    pub args: Vec<String>,
    /// Les 6 animations de cellules (`+0x984`) et celle du curseur du texte.
    anims: Vec<CellAnimation>,
    cursor: CellAnimation,
    /// La couleur qui pulse : les 4 couleurs (`+4`) et la phase (`+0xC`) ; les couleurs mises en
    /// file au tour d'avant, posées dans la mémoire au début du tour suivant.
    pulse: [u16; 4],
    phase: i32,
    queued_pulse: Option<[u16; 4]>,
    /// Le curseur et les cellules du tour (cases 60 à 127 et l'attribut affine des cases 0 à 3),
    /// en attente du retour de balayage suivant.
    pending_cells: Option<(Vec<[u16; 4]>, [u16; 4])>,
    /// Le glissement des onglets au début du dessin du dernier tour, avant son pas (ce que note
    /// le carnet du jeu, à l'entrée d'`AdviceScreenFrame`).
    pub drawn_tabs: [i32; 3],
}

impl NotesScene {
    /// La scène au départ d'une séance : les onglets et la liste écrits (`AdviceTabTitlesDraw`,
    /// `AdviceListBuild`) dans un système de texte neuf, puis le premier dessin.
    pub fn new(screen: NotesScreen, art: &NotesArt, args: Vec<String>) -> Self {
        let (obj, texts) = (art.obj.clone(), art.texts.clone());
        let mut bg = vec![0; 0x20000];
        let mut bg_ext = vec![0; 0x8000];
        art.top
            .place(&mut bg, &mut bg_ext, &hadron_assets::notes_place::TOP_SLOTS);
        let mut palette = vec![0; 0x400];
        for (k, c) in texts.colors.iter().enumerate() {
            let at = 0x200 + 32 * top_text::PALETTE as usize + 2 * k;
            palette[at..at + 2].copy_from_slice(&c.to_le_bytes());
        }
        let mut top_obj = vec![0; 0x20000];
        top_obj[..obj.tiles.len()].copy_from_slice(&obj.tiles);
        let mut obj_ext = vec![0; 0x2000];
        let n = obj.palettes.len().min(0x2000);
        obj_ext[..n].copy_from_slice(&obj.palettes[..n]);
        let anims = (1..=6)
            .map(|k| {
                let mut a = CellAnimation::new(&obj.sequences[k]);
                a.start(0x1000);
                a
            })
            .collect();
        let mut cursor = CellAnimation::new(&obj.sequences[0]);
        cursor.start(cells::CURSOR_SPEED);
        let pulse = std::array::from_fn(|k| {
            let at = cells::PULSE_FROM + 2 * k;
            u16::from_le_bytes([obj.palettes[at], obj.palettes[at + 1]])
        });
        let mut bottom_bg = vec![0; 0x20000];
        let mut bottom_ext = vec![0; 0x8000];
        art.bottom.screen.place(
            &mut bottom_bg,
            &mut bottom_ext,
            &hadron_assets::notes_place::BOTTOM_SLOTS,
        );
        let adv_map = art
            .bottom
            .screen
            .bg1
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| u16::from_le_bytes(*b))
            .collect();
        let mut s = Self {
            screen,
            bottom: NotesBottom {
                bg: bottom_bg,
                bg_ext: bottom_ext,
                adv_map,
                queued: Vec::new(),
                obj: {
                    let mut obj_b = vec![0; 0x20000];
                    obj_b[0x10000..0x10000 + obj.tiles.len()].copy_from_slice(&obj.tiles);
                    obj_b
                },
                oam: {
                    let mut oam = Oam::default();
                    for entry in &mut oam.entries {
                        entry[..3].fill(crate::hud2d::HIDDEN);
                    }
                    oam
                },
                palette: palette.clone(),
                obj_ext: obj_ext.clone(),
                text: TextLayer::new(
                    top_text::FIRST_OAM,
                    top_text::OAM_COUNT,
                    top_text::FIRST_TILE,
                    top_text::PALETTE,
                ),
                pending_cells: None,
                portrait: {
                    let mut p = Portrait::load(&art.portraits[FIRST_PORTRAIT], 0);
                    (p.x, p.y) = portrait_place::START;
                    p
                },
                pending_portrait: None,
                queued_portrait: Some((
                    art.portraits[FIRST_PORTRAIT].tiles.clone(),
                    art.portraits[FIRST_PORTRAIT].palette.clone(),
                )),
                entry_text: String::new(),
                typed: 0,
                starting: false,
            },
            bottom_art: art.bottom.clone(),
            top: NotesTop {
                bg,
                bg_ext,
                palette,
                obj: top_obj,
                obj_ext,
                // Un gestionnaire d'OAM neuf : ses cases toutes à `0x00C0` ; ensuite, une case
                // qui ne sert plus n'est cachée que par son attribut 0 et garde les deux autres
                // (`NNS_G2dResetOamManagerBuffer`) `[CRA][CONFIRMÉ EXP-067]`.
                oam: {
                    let mut oam = Oam::default();
                    for entry in &mut oam.entries {
                        entry[..3].fill(crate::hud2d::HIDDEN);
                    }
                    oam
                },
                text: TextLayer::new(
                    top_text::FIRST_OAM,
                    top_text::OAM_COUNT,
                    top_text::FIRST_TILE,
                    top_text::PALETTE,
                ),
            },
            texts,
            obj,
            portraits: art.portraits.clone(),
            args,
            anims,
            cursor,
            pulse,
            phase: 0,
            queued_pulse: None,
            pending_cells: None,
            drawn_tabs: [0; 3],
        };
        s.write_tabs_and_list();
        // La fiche de l'entrée choisie, d'un coup, dans la première boîte.
        s.write_entry_text(bottom_text::ENTRY_BOX, usize::MAX);
        // `AdviceScreenLoadRes` : la page 0 du compteur dans le tampon, ses tuiles en file ;
        // `AdviceScreenSetup` : la carte `down_bg1_adv` en file ; `AdviceScreenRun` : le compteur
        // d'une page (la copie de la carte, en file, part avec le tampon de ce moment).
        let pages = &s.bottom_art.pages;
        pages.draw_to_map(0, 0, &mut s.bottom.adv_map);
        s.queue_page_tiles(0, 0);
        s.draw_page_counter(1, 1);
        s.queue_bg1(false);
        s.frame();
        s
    }

    /// La fiche de l'entrée montrée (sa page), ou « ??? » : les cases du bas fermées
    /// (`TextSlotCloseAll`, `TextClearPage` sans case ne fait rien), une case neuve dans `area`
    /// (`TextSetBox`, `TextSlotOpenNext`), le message posé ; `typed` caractères déjà écrits.
    fn write_entry_text(&mut self, area: TextBox, typed: usize) {
        let shown = self.screen.shown;
        self.bottom.entry_text = if shown == UNKNOWN {
            "???".to_owned()
        } else {
            let page = self.screen.entry(shown).pages[self.screen.page.max(0) as usize];
            self.texts.message(page, &self.args)
        };
        let text = &mut self.bottom.text;
        while text.close_last() {}
        text.set_box(area);
        text.open_next(&mut self.bottom.obj);
        self.bottom.typed = typed;
        self.bottom.starting = typed == 0;
        self.type_entry_text(0);
    }

    /// `TextLowerUpdate` : `more` caractères de plus écrits (tant que la fiche n'est pas finie).
    /// Le premier après `TextSetMessage` (état du texte remis à 0) n'écrit rien : la fiche
    /// commence au dessin suivant `[CRA][CONFIRMÉ EXP-067]` (sinon un tour d'avance sur le jeu).
    fn type_entry_text(&mut self, more: usize) {
        if more > 0 && std::mem::take(&mut self.bottom.starting) {
            return;
        }
        let total = self.bottom.entry_text.chars().count();
        if self.bottom.typed > total && more > 0 {
            return;
        }
        self.bottom.typed = self.bottom.typed.saturating_add(more);
        let bottom = &mut self.bottom;
        if let Some(canvas) = bottom.text.current(bottom_text::INK) {
            canvas.print_typed(
                &mut bottom.obj,
                &self.texts.font,
                &bottom.entry_text,
                Pitch::Proportional,
                bottom.typed,
            );
        }
    }

    /// `CellAnimSetQueueCellChars` : les tuiles de la page `page` du compteur, en file.
    fn queue_page_tiles(&mut self, page: usize, offset: u16) {
        let at = hadron_assets::notes_place::TILES_AT;
        let copies = self.bottom_art.pages.tile_copies(page, offset);
        let copies: Vec<_> = copies.map(|(to, src)| (at + to, src.to_vec())).collect();
        self.bottom.queued.extend(copies);
    }

    /// `AdviceDrawEntryBgCells(page, pages)` : hors de *Characters* (le jeu regarde la liste du
    /// niveau 1), le cadre puis le chiffre dessinés dans le tampon de `down_bg1_adv`, leurs
    /// tuiles en file ; une liste de rubriques (sa première entrée en ouvre une) montre le
    /// cadre 8.
    fn draw_page_counter(&mut self, page: i32, pages: i32) {
        if self.screen.state.list[1] == CHARACTERS {
            return;
        }
        let topics = self.screen.entry(0).kind > 0;
        let (frame, number) = page_counter::pages(topics, page, pages);
        for (p, offset) in [(frame, page_counter::FRAME_OFFSET), (number, 0)] {
            let art = &self.bottom_art.pages;
            art.draw_to_map(p, offset, &mut self.bottom.adv_map);
            self.queue_page_tiles(p, offset);
        }
    }

    /// `AdviceQueuePageGfx` : la carte de BG1 du bas en file, `down_bg1_chr` en *Characters*,
    /// sinon le tampon de `down_bg1_adv`.
    fn queue_bg1(&mut self, characters: bool) {
        let bytes = if characters {
            self.bottom_art.bg1_characters.clone()
        } else {
            self.bottom
                .adv_map
                .iter()
                .flat_map(|e| e.to_le_bytes())
                .collect()
        };
        let at = hadron_assets::notes_place::BG1_MAP_AT;
        self.bottom.queued.push((at, bytes));
    }

    /// L'écran du haut en RGBA (256 × 192) avec la luminosité `brightness` (−16 à 16) et, si
    /// `blending`, le mélange de l'écran, comme les captures de BizHawk.
    pub fn top_image(&self, brightness: i32, blending: bool) -> Vec<u8> {
        use hadron_raster::engine2d::{Engine, Memory, Registers, Unit};
        let top = &self.top;
        let oam = top.oam.to_bytes();
        let registers = Registers {
            dispcnt: top_registers::DISPCNT,
            bgcnt: top_registers::BG_CONTROL,
            bldcnt: if blending { top_registers::BLDCNT } else { 0 },
            bldalpha: if blending { top_registers::BLDALPHA } else { 0 },
            master_bright: crate::system_scene::master_bright(brightness),
            ..Registers::default()
        };
        Engine {
            unit: Unit::A,
            enabled: true,
            registers,
            memory: Memory {
                palette: &top.palette,
                oam: &oam,
                bg_vram: &top.bg,
                obj_vram: &top.obj,
                bg_ext_palettes: &top.bg_ext,
                obj_ext_palettes: &top.obj_ext,
            },
            layer3d: None,
        }
        .draw()
        .to_rgba8()
    }

    /// L'écran du bas en RGBA (256 × 192), comme [`Self::top_image`] (moteur B).
    pub fn bottom_image(&self, brightness: i32, blending: bool) -> Vec<u8> {
        use hadron_raster::engine2d::{Engine, Memory, Registers, Unit};
        let bottom = &self.bottom;
        let oam = bottom.oam.to_bytes();
        let registers = Registers {
            dispcnt: bottom_registers::DISPCNT,
            bgcnt: bottom_registers::BG_CONTROL,
            bldcnt: if blending {
                bottom_registers::BLDCNT
            } else {
                0
            },
            bldalpha: if blending {
                bottom_registers::BLDALPHA
            } else {
                0
            },
            master_bright: crate::system_scene::master_bright(brightness),
            ..Registers::default()
        };
        Engine {
            unit: Unit::B,
            enabled: true,
            registers,
            memory: Memory {
                palette: &bottom.palette,
                oam: &oam,
                bg_vram: &bottom.bg,
                obj_vram: &bottom.obj,
                bg_ext_palettes: &bottom.bg_ext,
                obj_ext_palettes: &bottom.obj_ext,
            },
            layer3d: None,
        }
        .draw()
        .to_rgba8()
    }

    /// Le texte d'une ligne de la liste (`AdviceListBuild`) : son nom (le message 1 pour le nom
    /// 0), « test » s'il est vide, « ??? » pour une ligne non débloquée.
    fn row_text(&self, value: i32) -> String {
        if value == UNKNOWN {
            return "???".to_owned();
        }
        let name = self.screen.entry(value).name;
        if name == 0 {
            return self.texts.message(1, &self.args);
        }
        let text = self.texts.message(name, &self.args);
        if text.is_empty() {
            "test".to_owned()
        } else {
            text
        }
    }

    /// `ListMenuDrawRows` : une case neuve dans la fenêtre, les lignes visibles l'une sous
    /// l'autre, encre 8 sous le curseur, 9 ailleurs.
    fn draw_rows(&mut self) {
        let list = self.screen.list;
        let rows: Vec<(String, u8)> = (list.top..list.top + list.visible)
            .map(|row| {
                let value = self.screen.rows.get(row as usize).copied().unwrap_or(0);
                let ink = if row == list.cursor {
                    top_text::INK_CURSOR
                } else {
                    top_text::INK_OTHER
                };
                (self.row_text(value), ink)
            })
            .collect();
        let text = &mut self.top.text;
        text.set_box(top_text::LIST_BOX);
        text.open_next(&mut self.top.obj);
        for (k, (line, ink)) in rows.iter().enumerate() {
            if let Some(canvas) = text.current(*ink) {
                let y = top_text::ROW_STEP * k as u32;
                canvas.draw_line(
                    &mut self.top.obj,
                    &self.texts.font,
                    line,
                    Pitch::Proportional,
                    Align::Left,
                    y,
                );
            }
        }
    }

    /// `AdviceTabTitlesDraw` puis `AdviceListBuild` : trois cases d'onglets (le titre de
    /// l'entrée choisie à chaque niveau, priorité 3 − n, encre 9 sauf l'onglet du niveau
    /// courant), puis la liste.
    fn write_tabs_and_list(&mut self) {
        let state = self.screen.state;
        for n in 0..3 {
            let title = self
                .screen
                .chosen_name(n)
                .map(|name| self.texts.message(name, &self.args));
            let text = &mut self.top.text;
            text.set_box(top_text::tab_box(n as i32));
            text.open_next(&mut self.top.obj);
            if let Some(title) = title {
                text.priority = 3 - n as u16;
                let ink = if n as i32 != state.level - 1 {
                    top_text::INK_OTHER
                } else {
                    top_text::INK_CURSOR
                };
                if let Some(canvas) = text.current(ink) {
                    canvas.draw_line(
                        &mut self.top.obj,
                        &self.texts.font,
                        &title,
                        Pitch::Proportional,
                        Align::Left,
                        0,
                    );
                }
                text.priority = 0;
                // Le titre suit le glissement de son onglet (`v² − 0x100`, avant le pas du tour).
                let v = state.tabs[n];
                text.set_offset(n + 1, v * v - 0x100, 0);
            }
        }
        self.draw_rows();
    }

    /// Un tour : la logique, les gestes du texte qu'elle demande, la couleur qui pulse
    /// (`frames` : les images depuis le tour d'avant, `FramesSinceLastTick`), puis le dessin.
    pub fn tour(&mut self, held: u16, pressed: u16, touch: bool, frames: i32) -> Tour {
        // Ce que le tour d'avant a laissé en attente est parti au retour de balayage.
        self.vblank();
        let t = self.screen.tour(held, pressed, touch);
        if t.rebuilt {
            // `ListMenuHideCursorClearText`, les trois onglets fermés, puis tout refait. Un pas
            // de la liste dans le même tour (lignes redessinées) n'en laisse rien : les cases
            // rouvertes aux mêmes tuiles sont effacées.
            for _ in 0..4 {
                self.top.text.close_last();
            }
            self.write_tabs_and_list();
        } else if self.screen.list.redrawn {
            // `ListMenuUpdate` : un pas de haut ou bas redessine les lignes (`TextBoxResetCurrent`
            // ferme la case, `ListMenuDrawRows` en ouvre une neuve).
            self.top.text.close_last();
            self.draw_rows();
        }
        if t.text {
            // La carte de BG1 en file, puis le compteur redessiné : la copie part au retour de
            // balayage avec le tampon d'après le dessin.
            let state = &self.screen.state;
            let characters = state.list[state.level as usize] == CHARACTERS;
            let area = if characters {
                bottom_text::CHARACTER_BOX
            } else {
                bottom_text::ENTRY_BOX
            };
            self.write_entry_text(area, 0);
            self.draw_page_counter(self.screen.page, self.screen.pages);
            self.queue_bg1(characters);
        }
        if t.portrait {
            self.load_portrait();
        }
        // `AdvPortraitSetPos`, d'après le glissement d'avant le pas du tour.
        let state = &self.screen.state;
        let x = portrait_place::x(state.list[1] == CHARACTERS, state.tabs[0]);
        let portrait = &mut self.bottom.portrait;
        (portrait.x, portrait.y) = (x, portrait_place::Y);
        self.pulse_tick(frames);
        self.frame();
        t
    }

    /// `AdvPortraitFree` puis `AdvPortraitLoad(nom, 0)` : le portrait de l'entrée montrée,
    /// ses tuiles et sa palette en file.
    fn load_portrait(&mut self) {
        let name = self
            .screen
            .tables()
            .portrait_name(self.screen.shown, self.screen.portrait);
        let Some(art) = name.and_then(|n| self.portraits.get(&n)) else {
            return;
        };
        self.bottom.portrait = Portrait::load(art, 0);
        self.bottom.queued_portrait = Some((art.tiles.clone(), art.palette.clone()));
    }

    /// `PalColorPulseTick` (`+4`, `0x18`, `0x10`, `+0xC`) : la phase avance de 4 par image (0
    /// à 199 en boucle), la quatrième couleur refaite, les quatre envoyées en file
    /// (`QueueVramCopy`) : elles arrivent dans la mémoire vidéo un tour plus tard que l'OAM de ce
    /// tour `[CRA][CONFIRMÉ EXP-067]`.
    fn pulse_tick(&mut self, frames: i32) {
        self.phase += frames * 4;
        if self.phase > 199 {
            self.phase = 0;
        }
        let rate = (self.phase - 100).abs();
        self.pulse[3] = crate::system_scene::pulse_color(self.pulse[1], self.pulse[2], rate);
        self.queued_pulse = Some(self.pulse);
    }

    /// Un retour de balayage : ce que le dernier tour a laissé en attente part dans la mémoire
    /// vidéo : la couleur qui pulse (`QueueVramCopy`), le curseur de la liste et les cellules
    /// (leurs gestionnaires d'OAM, `TextSysFlushOam` et `AdviceOamToHw` : cases 60 à 127 et le
    /// groupe affine 0) ; le texte, lui, est déjà parti `[CRA][CONFIRMÉ EXP-067]` (6 451
    /// captures, 71 états). Au début de chaque tour, et pendant les fondus bloquants (aucun
    /// tour).
    pub fn vblank(&mut self) {
        for (at, bytes) in self.bottom.queued.drain(..) {
            self.bottom.bg[at..at + bytes.len()].copy_from_slice(&bytes);
        }
        if let Some(colors) = self.queued_pulse.take() {
            for (k, c) in colors.iter().enumerate() {
                let at = cells::PULSE_AT + 2 * k;
                self.top.obj_ext[at..at + 2].copy_from_slice(&c.to_le_bytes());
            }
        }
        if let Some((entries, affine)) = self.pending_cells.take() {
            let (first, count) = (cells::CURSOR_OAM.0, cells::CURSOR_OAM.1 + cells::TOP_OAM.1);
            self.top.oam.entries[first..first + count].copy_from_slice(&entries);
            for (k, a) in affine.iter().enumerate() {
                self.top.oam.entries[k][3] = *a;
            }
        }
        if let Some(entries) = self.bottom.pending_cells.take() {
            let (first, count) = cells::BOTTOM_OAM;
            self.bottom.oam.entries[first..first + count].copy_from_slice(&entries);
        }
        if let Some(entries) = self.bottom.pending_portrait.take() {
            let (first, count) = portrait_place::OAM;
            self.bottom.oam.entries[first..first + count].copy_from_slice(&entries);
        }
        if let Some((tiles, palette)) = self.bottom.queued_portrait.take() {
            self.bottom.obj[..tiles.len()].copy_from_slice(&tiles);
            self.bottom.obj_ext[..palette.len()].copy_from_slice(&palette);
        }
    }

    /// Une cellule de `cell.NCER`.
    fn cell(&self, n: usize) -> Option<&hadron_formats::Cell> {
        self.obj.cells.cells.get(n)
    }

    /// Le curseur de la liste (`TextSysCursorDrawToOamManager`) et les cellules du haut
    /// (`AdviceDrawCells`), les onglets glissant d'un cran.
    fn draw_cells(&mut self) {
        let list = self.screen.list;
        // Le curseur, à sa place plus celle de sa page (dessiné s'il est à l'écran).
        let (cx, cy) = (
            top_text::LIST_BOX.x - 12 + i32::from(self.cursor.placement.x),
            top_text::LIST_BOX.y
                + 2
                + top_text::ROW_STEP as i32 * (list.cursor - list.top)
                + i32::from(self.cursor.placement.y),
        );
        let cursor_cell = self.cell(usize::from(self.cursor.placement.cell)).cloned();
        let mut copy = self.top.oam.clone();
        let oam = &mut copy;
        oam.begin(cells::CURSOR_OAM.0, cells::CURSOR_OAM.1);
        if let Some(cell) = cursor_cell
            && (-0x10..0x100).contains(&cx)
            && (-0x10..0xC0).contains(&cy)
        {
            let first = oam.next_free();
            oam.draw_cell(&cell, cx, cy);
            let end = oam.next_free();
            for entry in &mut oam.entries[first..end] {
                entry[2] &= 0x0FFF;
            }
        }
        oam.finish();
        // La barre de défilement : la part visible (échelle verticale) et sa place
        // (`ScrollBarThumbCalc`).
        let (count, visible, top) = (list.count, list.visible, list.top);
        let (scale, pos) = scroll_thumb(count, visible, top, cells::BAR.3);
        let (inverse, direct) = affine_matrices(0, 0x1000, scale);
        let mut draws: Vec<(usize, i32, i32)> = Vec::new();
        for row in 0..count.min(visible) {
            if list.cursor - list.top != row {
                draws.push((
                    cells::ROW.0,
                    cells::ROW.1,
                    cells::ROW.2 + cells::ROW.3 * row,
                ));
            }
        }
        draws.push(cells::ICON);
        draws.push(cells::TITLE);
        let selected = self.screen.selected();
        let opens = self.screen.entry(selected).kind != -1;
        let shown = [top != 0, top + visible < count, true, opens];
        for (k, show) in shown.iter().enumerate() {
            if *show {
                let a = &self.anims[k].placement;
                let (x, y) = cells::ANIMS[k];
                draws.push((usize::from(a.cell), x + i32::from(a.x), y + i32::from(a.y)));
            }
        }
        // Les onglets : grisés selon le glissement d'avant le pas, placés d'après celui d'après.
        let level = self.screen.state.level;
        let before = self.screen.state.tabs;
        let dims: Vec<usize> = (0..3)
            .map(|n| {
                let v = before[n];
                let n32 = n as i32;
                if n32 < level {
                    if v == TAB_IN && n != 2 {
                        if n32 == level - 1 {
                            usize::from(before.get(n + 1).is_some_and(|&w| w > 8))
                        } else {
                            1
                        }
                    } else {
                        0
                    }
                } else {
                    usize::from(v == 0 && n32 != level - 1)
                }
            })
            .collect();
        self.screen.frame();
        for (n, dim) in dims.iter().enumerate() {
            let shift = TAB_IN - self.screen.state.tabs[n];
            let n32 = n as i32;
            draws.push((
                (2 - n) * 2 + 0x10 + dim,
                13 * n32 + 0x34 - shift * shift,
                4 * n32 + 0x33,
            ));
        }
        let bar = self.cell(cells::BAR.0).cloned();
        let placed: Vec<(hadron_formats::Cell, i32, i32)> = draws
            .into_iter()
            .filter_map(|(n, x, y)| self.cell(n).cloned().map(|c| (c, x, y)))
            .collect();
        // Dessinées sur une copie : la mémoire montre encore celles d'avant jusqu'au retour de
        // balayage suivant.
        let mut oam = copy;
        oam.begin_groups(cells::TOP_OAM.0, cells::TOP_OAM.1, 0);
        if let Some(bar) = bar {
            let group = oam.add_group(inverse);
            oam.draw_cell_matrix(&bar, cells::BAR.1, pos + cells::BAR.2, direct, group);
        }
        for (cell, x, y) in &placed {
            oam.draw_cell(cell, *x, *y);
        }
        oam.finish();
        let (first, count) = (cells::CURSOR_OAM.0, cells::CURSOR_OAM.1 + cells::TOP_OAM.1);
        self.pending_cells = Some((
            oam.entries[first..first + count].to_vec(),
            std::array::from_fn(|k| oam.entries[k][3]),
        ));
        self.draw_bottom_cells();
    }

    /// Les cellules du bas (`AdviceDrawCells`, gestionnaire `+0xA64`) : si l'entrée choisie a
    /// une deuxième page, les flèches L et R (animations 4 et 5) puis les cellules 2 et 3 ;
    /// chaque n° de tuile décalé de `0x200`. Comme en haut, pour le retour de balayage suivant.
    fn draw_bottom_cells(&mut self) {
        let selected = self.screen.selected();
        let paged = selected != UNKNOWN && self.screen.entry(selected).pages[1] != 0;
        let mut draws: Vec<(usize, i32, i32)> = Vec::new();
        if paged {
            // Les flèches : la cellule montrée par leur animation, décalée de sa place.
            for k in 4..6 {
                let a = &self.anims[k].placement;
                let (x, y) = cells::ANIMS[k];
                draws.push((usize::from(a.cell), x + i32::from(a.x), y + i32::from(a.y)));
            }
            draws.extend(cells::PAGE_CELLS);
        }
        let placed: Vec<(hadron_formats::Cell, i32, i32)> = draws
            .into_iter()
            .filter_map(|(n, x, y)| self.cell(n).cloned().map(|c| (c, x, y)))
            .collect();
        let (first, count) = cells::BOTTOM_OAM;
        let mut oam = self.bottom.oam.clone();
        oam.begin(first, count);
        for (cell, x, y) in &placed {
            oam.draw_cell(cell, *x, *y);
        }
        // Le décalage des tuiles, sur les 10 bits du n° de tuile (attribut 2).
        let end = oam.next_free();
        for entry in &mut oam.entries[first..end] {
            let tile = (entry[2] & 0x3FF).wrapping_add(cells::BOTTOM_TILES) & 0x3FF;
            entry[2] = (entry[2] & !0x3FF) | tile;
        }
        oam.finish();
        self.bottom.pending_cells = Some(oam.entries[first..first + count].to_vec());
    }

    /// Le dessin d'un tour (`AdviceScreenFrame`) : l'OAM du texte (bâtie par `TextUpperUpdate`,
    /// avant les cellules : avec les décalages d'avant), puis les onglets glissent
    /// (`AdviceDrawCells`) et les titres suivent (`TextSlotSetOffset`, pour le tour suivant)
    /// `[CRA][CONFIRMÉ EXP-067]`. Le curseur et les cellules sont dessinés pour le retour de
    /// balayage suivant ([`Self::vblank`]) ; le titre d'un onglet suit le glissement d'avant le
    /// pas du tour.
    fn frame(&mut self) {
        // `AdvPortraitDraw(…, 0)` : le portrait d'abord, sans mosaïque.
        let mut oam = self.bottom.oam.clone();
        let (first, count) = portrait_place::OAM;
        oam.begin(first, count);
        self.bottom.portrait.draw(&mut oam, false);
        oam.finish();
        self.bottom.pending_portrait = Some(oam.entries[first..first + count].to_vec());
        self.type_entry_text(bottom_text::TYPED_PER_TOUR);
        self.bottom.text.build_oam(&mut self.bottom.oam);
        self.top.text.build_oam(&mut self.top.oam);
        let before = self.screen.state.tabs;
        self.drawn_tabs = before;
        self.draw_cells();
        for (n, &v) in before.iter().enumerate() {
            let shift = TAB_IN - v;
            self.top.text.set_offset(n + 1, -shift * shift, 0);
        }
        // Après l'envoi de l'OAM : le curseur et les 6 animations avancent.
        self.cursor.tick();
        self.bottom.portrait.tick();
        for a in &mut self.anims {
            a.tick();
        }
    }
}

/// Le portrait `p` seul, de face comme il est dessiné à ce tour, son milieu en (128, 96) :
/// 256 × 192 pixels, l'alpha nul autour de lui.
fn portrait_pixels(p: &Portrait) -> Vec<[u8; 4]> {
    use hadron_raster::engine2d::{Engine, Memory, Registers, Unit};
    let mut p = p.clone();
    (p.x, p.y) = (128, 96);
    (p.semi_transparent, p.priority_2) = (false, false);
    let mut oam = Oam::default();
    for entry in &mut oam.entries {
        entry[..3].fill(crate::hud2d::HIDDEN);
    }
    oam.begin(0, MAX_OBJS);
    p.draw(&mut oam, false);
    oam.finish();
    let mut obj = vec![0; 0x20000];
    obj[..p.art.tiles.len()].copy_from_slice(&p.art.tiles);
    let mut colors = vec![0; 0x2000];
    colors[..p.art.palette.len()].copy_from_slice(&p.art.palette);
    // La toile de fond : une couleur que sa palette n'a pas.
    let used = |c: u16| (p.art.palette.as_chunks::<2>().0.iter()).any(|b| *b == c.to_le_bytes());
    let back = (0x7C1Fu16..0x7FFF).find(|&c| !used(c)).unwrap_or(0x7C1F);
    let mut palette = vec![0; 0x400];
    palette[..2].copy_from_slice(&back.to_le_bytes());
    let image = Engine {
        unit: Unit::B,
        enabled: true,
        registers: Registers {
            // Les sprites seuls.
            dispcnt: bottom_registers::DISPCNT & !0x0F00,
            bgcnt: bottom_registers::BG_CONTROL,
            ..Registers::default()
        },
        memory: Memory {
            palette: &palette,
            oam: &oam.to_bytes(),
            bg_vram: &[],
            obj_vram: &obj,
            bg_ext_palettes: &[],
            obj_ext_palettes: &colors,
        },
        layer3d: None,
    }
    .draw()
    .to_rgba8();
    // (Le coin du haut à gauche : jamais peint par un portrait.)
    let pixels = image.as_chunks::<4>().0;
    let empty = pixels[0];
    (pixels.iter())
        .map(|p| if *p == empty { [0; 4] } else { *p })
        .collect()
}

/// Notes au large (13.6, maquette N1) : le bord gauche de la place du portrait (pixels de l'image
/// au large), à droite de la fiche du personnage : il ne mord jamais dessus.
const PORTRAIT_FROM: i32 = 205;
/// Le bas de cette fiche.
const SHEET_BOTTOM: usize = 172;

/// Où poser un portrait au large (`pixels` : son premier dessin, le bord gauche de l'image rendu) :
/// au milieu de sa place ; un plus large (un pan de manteau) passe derrière la fiche et au-delà du
/// bord de l'écran, autant d'un côté que de l'autre.
fn portrait_left(pixels: &[[u8; 4]]) -> i32 {
    let columns = (pixels.iter().enumerate())
        .filter(|(_, p)| p[3] > 0)
        .map(|(k, _)| (k % 256) as i32);
    let (from, to) = columns.fold((256, 0), |(a, b), x| (a.min(x), b.max(x + 1)));
    let room = crate::screen::WIDE_WIDTH as i32 - PORTRAIT_FROM;
    PORTRAIT_FROM + (room - (to - from)) / 2 - from
}

impl NotesScene {
    /// Le décor de l'écran du haut seul (BG3), 256 × 192.
    fn decor(&self) -> Vec<u8> {
        use hadron_raster::engine2d::{Engine, Memory, Registers, Unit};
        Engine {
            unit: Unit::A,
            enabled: true,
            registers: Registers {
                dispcnt: top_registers::DISPCNT & !0x1700,
                bgcnt: top_registers::BG_CONTROL,
                ..Registers::default()
            },
            memory: Memory {
                palette: &self.top.palette,
                oam: &[0; 0x400],
                bg_vram: &self.top.bg,
                obj_vram: &[],
                bg_ext_palettes: &self.top.bg_ext,
                obj_ext_palettes: &[],
            },
            layer3d: None,
        }
        .draw()
        .to_rgba8()
    }

    /// La fiche telle qu'elle est écrite à ce tour (les retours à la ligne ne comptent pas).
    fn typed_text(&self) -> String {
        crate::text::typed_part(&self.bottom.entry_text, self.bottom.typed)
    }
}

/// Le minutage d'une séance hors de ses tours `[CRA][CONFIRMÉ EXP-067]` (quatre séances) : le
/// premier tour de la boucle 9 images après le premier dessin (le fondu d'entrée bloquant), puis
/// un tour par image ; `AdviceScreenFree` 10 images après le tour de la sortie (le fondu de
/// sortie bloquant).
pub mod session_timing {
    pub const FIRST_LOOP_TOUR: i64 = 9;
    pub const FREE_AFTER_EXIT: i64 = 10;
}

/// Une séance de Notes menée image par image, comme `AdviceScreenRun` (EXP-067, partie e2) :
/// le premier dessin, les fondus bloquants (aucun tour, la manette lue à chaque fin d'image),
/// les tours de la boucle, la sortie.
///
/// Image : un chef d'orchestre qui bat la mesure à chaque image (1/60 s) : pendant les fondus,
/// il attend en comptant ; ensuite, à chaque battement, l'écran joue un tour.
#[derive(Clone, Debug)]
pub struct NotesSession {
    pub scene: NotesScene,
    /// Les sons demandés à la dernière image (sons communs, pages tournées).
    pub sounds: Vec<hadron_sim::sound::SoundRequest>,
    /// Les images depuis le premier dessin (0 : le premier dessin).
    pub frame: i64,
    /// L'image du tour de la sortie, et le code rendu (`AdviceScreenRun`).
    exit: Option<(i64, i32)>,
    /// Le stylet lu à la dernière fin d'image (le tour suivant le voit).
    touching: bool,
    /// Au large (13.6) : le décor du jeu, peint une fois ; le portrait montré (personnage, n°) et
    /// son bord gauche.
    decor: Vec<u8>,
    portrait_at: std::cell::Cell<Option<((i32, i32), i32)>>,
}

impl NotesSession {
    /// La séance ouverte : la scène installée et son premier dessin ([`NotesScene::new`]), puis
    /// le premier retour de balayage (pendant le fondu d'entrée).
    pub fn new(mut scene: NotesScene) -> Self {
        scene.vblank();
        Self {
            decor: scene.decor(),
            portrait_at: Default::default(),
            scene,
            sounds: Vec::new(),
            frame: 0,
            exit: None,
            touching: false,
        }
    }

    /// L'image suivante, la manette `pad` lue à sa fin avec `keys` et le stylet `touch` ;
    /// `frames` : les images depuis le tour d'avant (`FramesSinceLastTick`, 1 sans retard : la
    /// couleur qui pulse en avance d'autant). Rend le code de sortie à l'image
    /// d'`AdviceScreenFree` (rien n'y est plus dessiné).
    pub fn frame(
        &mut self,
        pad: &mut hadron_sim::adventure::Pad,
        keys: u16,
        touch: bool,
        frames: u16,
    ) -> Option<i32> {
        self.frame += 1;
        self.sounds.clear();
        let f = self.frame;
        match self.exit {
            Some((at, code)) if f >= at + session_timing::FREE_AFTER_EXIT => return Some(code),
            // Les fondus bloquants : aucun tour, ce qui attend part au retour de balayage.
            Some(_) => self.scene.vblank(),
            None if f < session_timing::FIRST_LOOP_TOUR => self.scene.vblank(),
            None => {
                let tour = self
                    .scene
                    .tour(pad.held, pad.pressed, self.touching, i32::from(frames));
                if let Some(code) = tour.exit {
                    self.exit = Some((f, code));
                }
                use hadron_sim::sound::SoundRequest;
                let common = tour.sounds.iter().map(|&n| SoundRequest::Screen(n));
                let cues = tour
                    .cues
                    .iter()
                    .map(|&(mode, arc, index)| SoundRequest::Cue {
                        mode,
                        arc,
                        index: index.into(),
                    });
                self.sounds.extend(common.chain(cues));
            }
        }
        // `FrameEnd` : `ReadPad`, à chaque image.
        pad.read(keys, 1);
        self.touching = touch;
        None
    }

    /// La luminosité des deux écrans à l'image `f`.
    fn brightness_at(&self, f: i64) -> i32 {
        let before_exit = self
            .exit
            .map_or(i64::MAX, |(at, _)| at + session_timing::FREE_AFTER_EXIT - f);
        fade_brightness(f, before_exit)
    }

    /// Notes au large, sous son HUD (13.6, maquette N1) : le décor du jeu répété sur toute la
    /// largeur, et le portrait du personnage, qui glisse comme sur la DS. Une image de 342 pixels.
    pub fn wide_shots(&self) -> crate::garage_scene::Shots {
        const WIDTH: usize = crate::screen::WIDE_WIDTH as usize;
        let mut out = crate::shop_wide::repeated(&self.decor);
        let portrait = &self.scene.bottom.portrait;
        let slide = portrait.x - portrait_place::x(true, TAB_IN);
        if slide < WIDTH as i32 - PORTRAIT_FROM {
            let pixels = portrait_pixels(portrait);
            let id = (self.scene.screen.shown, self.scene.screen.portrait);
            let left = match self.portrait_at.get() {
                Some((shown, left)) if shown == id => left,
                _ => portrait_left(&pixels),
            };
            self.portrait_at.set(Some((id, left)));
            for (k, p) in pixels.into_iter().enumerate() {
                let x = (k % 256) as i32 + left + slide;
                // Un geste qui s'étire passe derrière la fiche ; dessous, il se voit.
                let from = if k / 256 < SHEET_BOTTOM {
                    PORTRAIT_FROM - 2
                } else {
                    0
                };
                if p[3] > 0 && (from..WIDTH as i32).contains(&x) {
                    out[k / 256 * WIDTH + x as usize] = p;
                }
            }
        }
        let bright = self.brightness_at(self.frame);
        crate::shop_wide::brighten(&mut out, bright);
        // L'écran du bas de la DS, que Maj gauche tenue montre en grand.
        let blending = entry_blending(self.frame);
        let bottom = self.scene.bottom_image(bright, blending);
        ((out.into_flattened(), bottom), [None, None])
    }

    /// Ce que le HUD au large montre de ce tour.
    pub fn hud_values(&self) -> crate::garage_hud::GarageHudValues {
        let scene = &self.scene;
        let screen = &scene.screen;
        let state = &screen.state;
        let level = state.level as usize;
        let characters = state.list[level] == CHARACTERS && level > 0;
        let tab = |n: usize| {
            let name = screen.chosen_name(n).filter(|_| state.tabs[n] > 0)?;
            Some((scene.texts.message(name, &scene.args), state.tabs[n]))
        };
        crate::garage_hud::GarageHudValues {
            notes: Some(crate::garage_hud::NotesValues {
                level,
                tabs: (0..3).map_while(tab).collect(),
                rows: screen.rows.iter().map(|&v| scene.row_text(v)).collect(),
                line: screen.list.cursor.max(0) as usize,
                characters,
                text: scene.typed_text(),
                page: screen.page.max(0) as usize,
                pages: screen.pages.max(1) as usize,
                kind: screen.entry(screen.selected()).kind,
            }),
            light: 1.0 - self.brightness_at(self.frame).unsigned_abs() as f32 / 16.0,
            ..Default::default()
        }
    }

    /// Les deux écrans de l'image (RGBA, 256 × 192) : la luminosité des fondus bloquants et le
    /// mélange posé après le fondu d'entrée.
    pub fn images(&self) -> (Vec<u8>, Vec<u8>) {
        self.images_at(self.frame)
    }

    /// Comme [`Self::images`], la luminosité et le mélange de l'image `f` (comptée depuis le
    /// premier dessin) : une capture du jeu montre le tour de deux images avant elle avec la
    /// luminosité d'une image avant (EXP-067, partie d1d).
    pub fn images_at(&self, f: i64) -> (Vec<u8>, Vec<u8>) {
        let brightness = self.brightness_at(f);
        let blending = entry_blending(f);
        (
            self.scene.top_image(brightness, blending),
            self.scene.bottom_image(brightness, blending),
        )
    }
}
