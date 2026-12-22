//! L'annonce d'une pièce obtenue dans le client (EXP-071, 12.2 d3) : l'écran du bas
//! d'`AdvDirectorPartGetState` quand il montre la pièce.
//!
//! Image : la fiche d'Items prêtée à la carte. Le fond du bas change de motif (la variante
//! « objet » du panneau), la plaque reçoit le nom, la boîte tape la description trois lettres
//! par tour, et l'objet, chargé en cinq tours, tourne sur lui-même en ralentissant jusqu'à
//! nous faire face.
//!
//! Ce que fait le jeu `[CRA][code lu]` : `HubSceneInit` en mode 4, `HubSceneOpenScreenFresh`
//! (la fiche, le texte de la pièce : `GarageInfoWritePartText`), puis `CommanderPanelLoad(…, 0,
//! 1)` qui recharge BG1 en variante « objet » ; à chaque tour, `HubSceneUpdate` (une tâche, la
//! caméra, l'objet) et `TextUpperUpdate`. Le haut (la petite fenêtre « You got the … ») est
//! dessiné par la carte ([`crate::map_scene::MapScene::write_part_text`]).

use hadron_assets::CommanderPanelArt;
use hadron_formats::{Cell, Font};
use hadron_raster::render::Renderer;
use hadron_sim::item_view::{ItemScene, ItemSetup};

use hadron_rom::Rom;
use hadron_sim::part_view::{Part, PartView};

use crate::adventure_flow::ItemsAssets;
use crate::battle_data_scene::{AllParts, BattleDataArt, BattleDataBottom};
use crate::garage_hud::{GAUGES, PartCard, Received, ReceivedKind, ReceivedValues};
use crate::item_view::ItemLook;
use crate::items_scene::{ItemsArt, ItemsBottom, type_description, write_part_text};
use crate::map_scene::MapScene;
use crate::part_view::{PartViewLook, TableLook};
use crate::shop_wide::{FULL, Window, eased};

/// La palette du panneau (BG2) pendant l'annonce : `0x100` octets de `bg_m_ex.NCLR` depuis
/// `0x100` (la variante 0 ; Items prend la 2), posés en `0x100`, sans les couleurs de
/// `item_back` `[CRA][CONFIRMÉ EXP-071 : palette relevée]`.
const PANEL_PALETTE_FROM: usize = 0x100;

/// `BG1CNT` pendant l'annonce (`GarageInfoSetBgControls` : 32 × 32 cases, au bloc de carte
/// `0x1D`) `[CRA][CONFIRMÉ EXP-071 : registres relevés]`.
const BG1_CONTROL: u16 = 0x1D83;

/// L'écran du bas de l'annonce : la fiche, l'objet, et l'image de l'objet du dernier tour.
pub struct PartAnnounce {
    bottom: ItemsBottom,
    pub item: ItemScene,
    badge_cell: Option<Cell>,
    font: Font,
    renderer: Renderer,
    layer: Option<crate::hd::Painted>,
    /// L'écran du bas de la première image du dernier tour : la 2D du tour d'avant, l'objet
    /// déjà le nouveau (la puce 3D montre l'objet une image avant la 2D ; une image vide n'a
    /// pas d'avance) `[CRA][CONFIRMÉ EXP-067 et EXP-071]`.
    first: Option<(Vec<u8>, crate::hd::Recipe)>,
    /// A, B appuyés ou L tenu pendant la frappe : le reste de la description d'un coup au
    /// tour suivant (`TextPrintf`, comme les répliques).
    fast: bool,
}

impl PartAnnounce {
    /// La fiche ouverte sur l'objet nommé `name` (sa description `description`, ses réglages
    /// `setup`) : les fonds d'Items, BG1 en variante « objet » du panneau `panel`, le texte de
    /// la pièce.
    pub fn new(
        art: &ItemsArt,
        panel: &CommanderPanelArt,
        name: &str,
        description: &str,
        setup: ItemSetup,
    ) -> Self {
        let mut bottom = ItemsBottom::new(art);
        write_part_text(&mut bottom.text, &mut bottom.obj, &art.font, name);
        bottom.description = description.to_owned();
        bottom.typed = 0;
        let from = &art.bottom.panel_palette[PANEL_PALETTE_FROM..PANEL_PALETTE_FROM + 0x100];
        bottom.palette[0x100..0x200].copy_from_slice(from);
        panel.place_itemback(&mut bottom.bg, &mut bottom.palette);
        bottom.bg_control[1] = BG1_CONTROL;
        Self {
            bottom,
            item: ItemScene::open_announce(setup),
            badge_cell: art
                .info_obj
                .cells_256
                .cells
                .get(crate::items_scene::panel::BADGE_CELL)
                .cloned(),
            font: art.font.clone(),
            renderer: Renderer::new(),
            layer: None,
            first: None,
            fast: false,
        }
    }

    /// Un tour (`HubSceneUpdate`, puis le texte du bas et ses sprites), avec la manette du
    /// tour (`pad` : touches appuyées, tenues), l'objet peint d'après son modèle `look` ;
    /// `before` : la 2D du tour d'avant et sa luminosité (`None` au tour qui ouvre la fiche).
    pub fn tour(
        &mut self,
        pad: (u16, u16),
        look: Option<&ItemLook>,
        before: Option<(ItemsBottom, i32)>,
    ) {
        self.item.tour(0, 0, false, false);
        let b = &mut self.bottom;
        let length = b.description.chars().count();
        if self.fast && b.typed < length {
            b.typed = length.saturating_sub(crate::items_scene::bottom_text::TYPED_PER_TOUR);
        }
        let typing = b.typed < length;
        type_description(
            &mut b.text,
            &mut b.obj,
            &self.font,
            &b.description,
            &mut b.typed,
        );
        let (pressed, held) = pad;
        use hadron_sim::adventure::keys;
        if typing && (pressed & (keys::A | keys::B) != 0 || held & keys::L != 0) {
            self.fast = true;
        }
        b.text.build_oam(&mut b.oam);
        b.draw_badge(self.badge_cell.as_ref());
        let layer = look
            .filter(|_| self.item.drawn() && self.item.model().is_some())
            .map(|look| {
                look.render_list(&mut self.renderer, &adventure(look.draw_list(&self.item)))
            });
        self.first = before.map(|(bottom, brightness)| {
            bottom.image(brightness, layer.as_ref().or(self.layer.as_ref()))
        });
        self.layer = layer;
    }

    /// La 2D de l'écran du bas, telle qu'elle est avant le tour suivant.
    pub fn bottom_2d(&self) -> ItemsBottom {
        self.bottom.clone()
    }

    /// L'écran du bas de la première image du dernier tour, s'il diffère de la seconde.
    pub fn first_image(&self) -> Option<&(Vec<u8>, crate::hd::Recipe)> {
        self.first.as_ref()
    }

    /// L'écran du bas du dernier tour en RGBA (256 × 192), à la luminosité `brightness`, et sa
    /// recette haute définition (13.5).
    pub fn image(&self, brightness: i32) -> (Vec<u8>, crate::hd::Recipe) {
        self.bottom.image(brightness, self.layer.as_ref())
    }
}

/// L'annonce d'une pièce de Robo (genres 5, 8 à 11, EXP-073) : la fiche du Garage sur l'écran
/// du bas, comme le bas de Battle Data, sans socle ni liste.
///
/// Image : la vitrine de Battle Data qu'on aurait sortie du magasin pour la poser sur la table.
/// La même plaque, les mêmes jauges, la même description tapée ; la pièce seule en 3D, montée
/// d'un coup.
///
/// Ce que fait le jeu `[CRA][code lu]` (`AdvDirectorPartGetState`, `HubSceneOpenScreen` en
/// mode 4) : le panneau d'informations (`GarageInfoBgLoadAll`, `GarageInfoSpritesSetup`), le
/// texte de la pièce, puis `CommanderPanelLoad(…, 0, 1)` qui recharge BG1 en variante
/// « objet » ; le présentoir monté dans le tour ([`PartView::open_announce`]).
pub struct RoboAnnounce {
    bottom: BattleDataBottom,
    view: PartView,
    look: Look,
    renderer: Renderer,
    layer: Option<crate::hd::Painted>,
    /// L'écran du bas de la première image du dernier tour (la 2D d'avant, la 3D nouvelle).
    first: Option<(Vec<u8>, crate::hd::Recipe)>,
    /// A, B appuyés ou L tenu pendant la frappe : le reste de la description d'un coup au
    /// tour suivant (comme l'annonce d'un objet).
    fast: bool,
    /// Le dernier tour a été lourd (la fin de la description écrite d'un coup, ou A ou B qui
    /// termine l'annonce) : sa première image dépend de la durée du tour sur la console.
    filled: bool,
}

/// Ce que la vitrine de l'annonce dessine : le Robo d'exposition d'une pièce, ou une arène sur
/// son plateau.
enum Look {
    Robo(Box<PartViewLook>),
    Table(Box<TableLook>),
}

impl RoboAnnounce {
    /// La fiche ouverte sur la pièce `row` de l'onglet `tab` de `parts`, son nom `name` écrit
    /// avec ses icônes, son Robo d'exposition lu dans la ROM.
    pub fn new(
        rom: &Rom,
        assets: &PartsAssets,
        panel: &CommanderPanelArt,
        (tab, row): (usize, usize),
    ) -> anyhow::Result<Self> {
        let parts = &assets.parts;
        let setup = &parts.setups[tab][row];
        let r = &parts.rows[tab][row];
        let mut bottom = BattleDataBottom::new(&assets.art);
        bottom.show(
            &assets.art,
            tab,
            true,
            parts.stats[tab].get(row).copied(),
            (&r.name, &r.description),
        );
        // Une arène (AJ6) : ni `CommanderPanelLoad` ni BG1 de l'objet ; son fond chargé dans le
        // tour de l'ouverture (`TurntableJobLoadBg`) ; la vitrine en tâches aux tours suivants.
        if tab == 5 {
            let back = hadron_assets::load_stage_background(rom, &r.file)?;
            let colors: Vec<u8> = back.palette.iter().flat_map(|c| c.to_le_bytes()).collect();
            hadron_assets::place_back(
                &mut bottom.bg,
                &mut bottom.palette,
                &back.tiles,
                &back.map,
                &colors,
            );
            return Ok(Self {
                bottom,
                view: PartView::open_announce_arena(setup.bounds),
                look: Look::Table(Box::new(TableLook::load(rom, &setup.stage)?)),
                renderer: Renderer::new(),
                layer: None,
                first: None,
                fast: false,
                filled: false,
            });
        }
        let part = Part::ALL[tab];
        panel.place_itemback(&mut bottom.bg, &mut bottom.palette);
        bottom.bg_control[1] = BG1_CONTROL;
        let n = &setup.names;
        // `EndRoboAllDirtSetup` puis `EndRoboColorsFromLoadout` : la pièce annoncée passe par
        // la saleté au niveau propre, les pièces de remplissage (`SP_05`, `*999`) gardent les
        // textures de leur modèle ; aucun socle ne pose ses lampes : celle de la fiche de la
        // carte reste `[CRA][hypothèse vérifiée EXP-073]` (images 5 467 et 5 531 : 0 pixel
        // d'écart ; 7 292 sous les lampes de `DIO_PARTS`, 938 avec les `*999` salies, 580 avec
        // `SP_05` sali).
        let dummy = std::array::from_fn(|k| k != tab);
        let look = PartViewLook::load_garage(
            rom,
            [&n[0], &n[1], &n[2], &n[3], &n[4]],
            &hadron_assets::DirtLevels::CLEAN,
            dummy,
            "DIO_PARTS",
        )?
        .with_lamps(crate::garage_robo::map_lamps());
        Ok(Self {
            bottom,
            view: PartView::open_announce(part, setup.framing),
            look: Look::Robo(Box::new(look)),
            renderer: Renderer::new(),
            layer: None,
            first: None,
            fast: false,
            filled: false,
        })
    }

    /// Un tour (`HubSceneUpdate` : le présentoir, puis le panneau ; à la fin, le texte), qui a
    /// duré `frames` images, avec la manette du tour (`pad` : appuyées, tenues) ; `before` : la
    /// 2D du tour d'avant et sa luminosité. Rend vrai si une pièce animée est devenue prête (son
    /// son, `EndRoboPartsMarkReady`).
    pub fn tour(
        &mut self,
        art: &BattleDataArt,
        pad: (u16, u16),
        frames: i32,
        before: Option<(BattleDataBottom, i32)>,
    ) -> bool {
        // BG1 défile avec le plateau tournant (`TurntableScrollBg`, 0 sans plateau) : un registre
        // de la 2D, celui d'avant le tour à la première image.
        let scroll_before = self.view.table.bg_scroll();
        let ready = self.view.tour(frames).sound;
        let layer = Some(match &self.look {
            Look::Robo(look) => {
                look.render(&mut self.renderer, &adventure(look.draw_list(&self.view)))
            }
            Look::Table(look) => {
                look.render(&mut self.renderer, &adventure(look.draw_list(&self.view)))
            }
        });
        self.bottom.panel_step(art);
        // Les lettres écrites d'un coup à ce tour (A, B ou L pendant la frappe).
        let left = if std::mem::take(&mut self.fast) {
            self.bottom.type_rest()
        } else {
            0
        };
        let typing = self.bottom.typing();
        self.bottom.type_step(art);
        use hadron_sim::adventure::keys;
        let (pressed, held) = pad;
        // Les tours lourds : la fin de la description écrite d'un coup, ou A ou B qui termine
        // l'annonce (la description finie).
        self.filled = left > 0 || (!typing && pressed & (keys::A | keys::B) != 0);
        self.fast = typing && (pressed & (keys::A | keys::B) != 0 || held & keys::L != 0);
        // La 3D d'un tour paraît une image avant sa 2D. Aux tours lourds (la fin de la
        // description écrite d'un coup, A ou B qui termine l'annonce), elle paraît ou non en
        // avance selon la durée réelle du tour sur la console (l'échange avant ou après la
        // ligne 192) : un défaut de minutage, non imité, qui garde l'avance `[CRA][hypothèse
        // vérifiée EXP-073]` (jour 1 : 29, 49 et 55 lettres en avance le matin ; 69, 72, puis
        // 49, 50, 45 et 45 l'après-midi, non).
        self.first = before
            .map(|(bottom, brightness)| bottom.image(brightness, scroll_before, layer.as_ref()));
        self.layer = layer;
        ready
    }

    /// L'écran du bas du dernier tour en RGBA, à la luminosité `brightness`, et sa recette.
    pub fn image(&self, brightness: i32) -> (Vec<u8>, crate::hd::Recipe) {
        self.bottom
            .image(brightness, self.view.table.bg_scroll(), self.layer.as_ref())
    }
}

/// Une liste de la 3D de l'aventure : ses translucides triés par la puce
/// ([`crate::software::DrawList::auto_translucent_sort`]).
pub fn adventure(mut list: crate::software::DrawList) -> crate::software::DrawList {
    list.auto_translucent_sort = true;
    list
}

/// L'annonce d'un diorama (genre 13, AJ6 : le cadeau du président) : l'écran 13 de la fiche du
/// Garage, comme la vitrine de la boutique de dioramas.
///
/// Image : la maquette posée sur la table du Garage, qui tourne lentement ; derrière elle son
/// décor, qui défile avec elle ; seule la plaque du nom, sans description.
///
/// Ce que fait le jeu `[CRA][code lu]` (`AdvDirectorPartGetState`, `HubSceneOpenScreenFresh`,
/// écran 13, mode 4) : la fiche, le cadrage et le fond dans le tour de l'ouverture, puis la
/// maquette en quatre tâches ([`PartView::open_announce_diorama`]) ; ni `CommanderPanelLoad`,
/// ni fenêtre ; à chaque tour, la rotation range le défilement de BG1, écrit au tour suivant
/// (`MenuModelScrollBgByYaw`).
pub struct DioAnnounce {
    bottom: BattleDataBottom,
    view: PartView,
    floor: crate::garage_robo::FloorLook,
    renderer: Renderer,
    layer: Option<crate::hd::Painted>,
    first: Option<(Vec<u8>, crate::hd::Recipe)>,
    bg1_x: u16,
    pending_bg1_x: Option<u16>,
    /// La liste des polygones du dernier tour (les juges de la puce).
    pub last_list: Option<crate::software::DrawList>,
}

impl DioAnnounce {
    /// La fiche ouverte sur le diorama `file` (son nom `name`), chargé à la place de la
    /// maquette d'avant, dont la mémoire vidéo était `under`.
    pub fn new(
        rom: &Rom,
        art: &BattleDataArt,
        file: &str,
        name: &str,
        under: Option<&hadron_assets::VideoMemory>,
    ) -> anyhow::Result<Self> {
        let rows = hadron_assets::catalog_rows(rom, 0xD, &[0x0F; 0x100])?;
        let line = hadron_assets::diorama_files(rom)
            .iter()
            .position(|f| f == file)
            .ok_or_else(|| anyhow::anyhow!("diorama {file} absent"))?;
        let entry = crate::item_shop_scene::DioramaEntry::load(rom, &rows, file.to_owned());
        let mut bottom = BattleDataBottom::new(art);
        bottom.show_diorama(art, name);
        // `GarageInfoSetBgControls(0)`, comme une pièce.
        bottom.bg_control[1] = BG1_CONTROL;
        if let Some(back) = &entry.back {
            back.place_back(&mut bottom.bg, &mut bottom.palette[..0x200]);
        }
        let framing = hadron_sim::part_view::Framing {
            target: [0, entry.frame.1, 0],
            distance: entry.frame.0,
            angles: [0x1000, 0, 0, 0],
            lens: hadron_sim::part_view::MenuCamera::default().lens,
        };
        let view = PartView::open_announce_diorama(line, framing);
        Ok(Self {
            bottom,
            // `PartViewJobDioramaBg` (dans l'ouverture) remet BG1 au lacet de la caméra.
            bg1_x: view.bg1_scroll,
            view,
            floor: crate::garage_robo::FloorLook::load_over(rom, file, under)?,
            renderer: Renderer::new(),
            layer: None,
            first: None,
            pending_bg1_x: None,
            last_list: None,
        })
    }

    /// Un tour (`HubSceneUpdate` : une tâche, la maquette, puis le panneau) qui a duré `frames`
    /// images ; `before` : la 2D du tour d'avant et sa luminosité.
    pub fn tour(
        &mut self,
        art: &BattleDataArt,
        frames: i32,
        before: Option<(BattleDataBottom, i32)>,
    ) {
        if let Some(x) = self.pending_bg1_x.take() {
            self.bg1_x = x;
        }
        self.view.tour(frames);
        let model = &mut self.view.model;
        model.draw_step(0);
        if model.spin {
            self.pending_bg1_x = Some(hadron_sim::garage::diorama::bg1_scroll(model.yaw));
        }
        let pose = crate::garage_robo::FloorPose {
            clock: model.clock,
            yaw: model.yaw,
            mode: if model.line.is_some() && model.active {
                0
            } else {
                1
            },
        };
        let list = adventure(self.floor.draw_list(&self.view.list_camera, pose));
        let layer = Some(self.floor.render(&mut self.renderer, &list));
        self.last_list = Some(list);
        self.bottom.panel_step(art);
        // Le texte (le nom sur la plaque ; aucune description à taper).
        self.bottom.type_step(art);
        let x = i32::from(self.bg1_x);
        self.first = before.map(|(bottom, brightness)| bottom.image(brightness, x, layer.as_ref()));
        self.layer = layer;
    }

    /// L'écran du bas du dernier tour en RGBA, à la luminosité `brightness`, et sa recette.
    pub fn image(&self, brightness: i32) -> (Vec<u8>, crate::hd::Recipe) {
        self.bottom
            .image(brightness, i32::from(self.bg1_x), self.layer.as_ref())
    }
}

/// Ce que l'annonce d'une pièce de Robo lit, une fois : l'art du bas de Battle Data et toutes
/// les pièces.
pub struct PartsAssets {
    pub art: BattleDataArt,
    pub parts: AllParts,
}

impl PartsAssets {
    pub fn load(rom: &Rom) -> anyhow::Result<Self> {
        Ok(Self {
            art: BattleDataArt::load(rom)?,
            parts: AllParts::load(rom)?,
        })
    }
}

/// L'annonce en cours : un objet (la fiche d'Items) ou une pièce de Robo.
pub enum Announce {
    Item(Box<PartAnnounce>),
    Robo(Box<RoboAnnounce>),
    Dio(Box<DioAnnounce>),
}

/// La 2D du bas d'avant un tour, selon la fiche.
#[derive(Clone)]
pub enum Bottom2d {
    Item(ItemsBottom),
    Robo(BattleDataBottom),
}

impl Announce {
    fn bottom_2d(&self) -> Bottom2d {
        match self {
            Announce::Item(a) => Bottom2d::Item(a.bottom_2d()),
            Announce::Robo(a) => Bottom2d::Robo(a.bottom.clone()),
            Announce::Dio(a) => Bottom2d::Robo(a.bottom.clone()),
        }
    }

    fn first_image(&self) -> Option<&(Vec<u8>, crate::hd::Recipe)> {
        match self {
            Announce::Item(a) => a.first_image(),
            Announce::Robo(a) => a.first.as_ref(),
            Announce::Dio(a) => a.first.as_ref(),
        }
    }

    /// Les lettres de la description déjà écrites.
    fn typed(&self) -> usize {
        match self {
            Announce::Item(a) => a.bottom.typed,
            Announce::Robo(a) => a.bottom.typed(),
            Announce::Dio(a) => a.bottom.typed(),
        }
    }

    /// La 3D du dernier tour, pour la carte graphique.
    fn scene(&self) -> Option<&std::sync::Arc<crate::hd::Hd3d>> {
        let layer = match self {
            Announce::Item(a) => &a.layer,
            Announce::Robo(a) => &a.layer,
            Announce::Dio(a) => &a.layer,
        };
        layer.as_ref()?.hd.as_ref()
    }

    fn image(&self, brightness: i32) -> (Vec<u8>, crate::hd::Recipe) {
        match self {
            Announce::Item(a) => a.image(brightness),
            Announce::Robo(a) => a.image(brightness),
            Announce::Dio(a) => a.image(brightness),
        }
    }
}

/// Ce que l'annonce lit : les objets (Items), les pièces de Robo, la ROM (le Robo d'exposition
/// de la pièce annoncée, lu à l'ouverture de sa fiche). Sans eux, la vue du Robo reste en bas.
#[derive(Clone, Copy, Default)]
pub struct AnnounceAssets<'a> {
    pub items: Option<&'a ItemsAssets>,
    pub parts: Option<&'a PartsAssets>,
    pub rom: Option<&'a Rom>,
}

/// L'annonce menée après chaque tour de la carte (la boucle du client et les juges de la
/// carte) : la fiche ouverte quand la pièce paraît (le texte du haut écrit avec), refermée
/// quand la vue du Robo revient.
#[derive(Default)]
pub struct Announcer {
    pub announce: Option<Announce>,
    /// La pièce montrée (genre, fichier) dont la fiche est ouverte.
    key: Option<(u32, String)>,
    /// L'écran du haut de la première image du dernier tour (la 2D d'avant le tour).
    top: Option<Vec<u8>>,
    /// La mémoire vidéo laissée par le dernier diorama annoncé : le suivant (les deux cadeaux
    /// du président) se charge à sa place, par-dessus.
    dio_vram: Option<hadron_assets::VideoMemory>,
    /// Au large (13.6, maquette O1) : ce que dit la fiche, le voile sur la carte (0 à 1), le cadrage
    /// de l'objet (d'après son premier dessin), et l'écran de ce tour, fait à la première demande.
    received: Option<Received>,
    veil: f32,
    /// La fiche au large est à l'écran : jusqu'à ce que le jeu ferme la sienne, même le voile tombé.
    posed: bool,
    framing: Option<Window>,
    /// Les tours depuis ce premier dessin.
    framed: i32,
    wide: std::cell::OnceCell<Option<crate::garage_scene::Shots>>,
}

/// La place de l'objet au large : au milieu, ou à gauche de ses jauges.
const STAGE: [f32; 4] = [56.0, 10.0, 230.0, 104.0];
const STAGE_LEFT: [f32; 4] = [14.0, 22.0, 164.0, 92.0];
/// Les tours où le cadrage d'un Robo suit la caméra du jeu, qui rejoint la pièce après le premier
/// dessin ; ensuite il ne bouge plus (la pose respire).
const SETTLING: i32 = 24;
/// Les tours que met la fiche à se poser ou à partir.
const VEIL_TOURS: f32 = 5.0;

/// La 2D d'avant un tour de l'annonce : l'écran du haut, la fiche du bas, sa luminosité.
pub type Before = (Vec<u8>, Bottom2d, i32);

impl Announcer {
    /// Pendant l'annonce, la 2D d'avant le tour (sa première image la montre encore).
    pub fn before(&self, map: &MapScene) -> Option<Before> {
        self.announce
            .as_ref()
            .map(|a| (map.top_shown(), a.bottom_2d(), map.brightness()[0]))
    }

    /// Un tour de l'annonce, après celui de la carte `map` qui a duré `frames` images, avec la
    /// manette que le tour a lue (`pad`) et la 2D d'avant le tour (`before`). Une autre pièce
    /// montrée (les pièces données à la suite) ouvre sa propre fiche. Rend vrai si la pièce
    /// animée du Robo est devenue prête (son son).
    pub fn tour(
        &mut self,
        map: &mut MapScene,
        assets: AnnounceAssets,
        pad: (u16, u16),
        frames: i32,
        before: Option<Before>,
    ) -> bool {
        let shown = map.field.scene.part_get.shown.clone();
        if shown != self.key {
            // Le plateau d'une arène, la rotation d'un diorama laissent leur défilement à BG1
            // (voir `panel_bg1_hofs`).
            match &self.announce {
                Some(Announce::Robo(a)) if matches!(a.look, Look::Table(_)) => {
                    map.panel_bg1_hofs = a.view.table.bg_scroll() as u16;
                }
                Some(Announce::Dio(a)) => map.panel_bg1_hofs = a.pending_bg1_x.unwrap_or(a.bg1_x),
                _ => {}
            }
            self.key = shown.clone();
            self.received = (shown.as_ref())
                .and_then(|(genre, file)| received(&assets, *genre, file))
                .or(self
                    .received
                    .take()
                    .filter(|_| shown.is_none() && self.veil > 0.0));
            (self.framing, self.framed) = (None, 0);
            self.announce = shown.as_ref().and_then(|(genre, file)| {
                Self::open(map, assets, *genre, file, self.dio_vram.as_ref())
            });
            if let Some(Announce::Dio(a)) = &self.announce {
                self.dio_vram = Some(a.floor.vram.clone());
            }
        }
        let (top, before) = match before {
            Some((top, bottom, brightness)) => (Some(top), Some((bottom, brightness))),
            None => (None, None),
        };
        self.top = top;
        let ready = self.step(assets, &shown, pad, frames, before);
        self.follow(map);
        ready
    }

    /// Au large : le voile avance, et le cadrage se prend au premier dessin de l'objet.
    fn follow(&mut self, map: &MapScene) {
        self.wide = Default::default();
        let part_get = &map.field.scene.part_get;
        // La fiche part dès que A la ferme, avec la petite fenêtre du jeu (sauf si une autre suit).
        let leaving = part_get.step == 1 && part_get.next.is_none();
        let here = map.wide && self.announce.is_some() && !leaving;
        let step = if here { 1.0 } else { -1.0 } / VEIL_TOURS;
        self.veil = if map.wide {
            (self.veil + step).clamp(0.0, 1.0)
        } else {
            0.0
        };
        self.posed = map.wide && (self.announce.is_some() || self.veil > 0.0);
        let robo =
            matches!(&self.announce, Some(Announce::Robo(a)) if matches!(a.look, Look::Robo(_)));
        if (self.framing.is_none() || (robo && self.framed < SETTLING))
            && let Some(scene) = self.announce.as_ref().and_then(Announce::scene)
            && let Some(seen) = crate::items_scene::seen_box(&scene.list)
        {
            let to = Window::fitted(seen, self.stage(), 1.0);
            self.framing = Some(self.framing.map_or(to, |from| from.toward(&to, 0.5)));
            self.framed += 1;
        }
    }

    fn stage(&self) -> [f32; 4] {
        let gauges = (self.received.as_ref()).is_some_and(|r| r.kind.has_gauges());
        if gauges { STAGE_LEFT } else { STAGE }
    }

    /// La fiche au large est-elle à l'écran (posée, qui arrive ou qui part) ?
    pub fn posed(&self) -> bool {
        self.posed
    }

    /// Ce que le HUD au large montre de ce tour ([`crate::garage_hud`]).
    pub fn hud_values(&self) -> Option<crate::garage_hud::GarageHudValues> {
        self.posed.then(|| crate::garage_hud::GarageHudValues {
            received: Some(ReceivedValues {
                received: self.received.clone(),
                typed: self.announce.as_ref().map_or(usize::MAX, Announce::typed),
                veil: self.veil,
            }),
            light: 1.0,
            ..Default::default()
        })
    }

    /// L'annonce au large, sous son HUD : l'objet sur la carte assombrie ; en bas, l'écran du jeu
    /// (celui qu'on regarde en tenant sa touche). `None` sans annonce ou hors du large.
    pub fn wide_shots(&self, map: &MapScene) -> Option<crate::garage_scene::Shots> {
        if !self.posed {
            return None;
        }
        self.wide.get_or_init(|| self.wide_shot(map)).clone()
    }

    fn wide_shot(&self, map: &MapScene) -> Option<crate::garage_scene::Shots> {
        let stage @ [x, y, w, h] = self.stage();
        let t = eased(self.veil);
        let middle = (x + w / 2.0, y + h / 2.0);
        let back = crate::shop_wide::veiled(&map.top_behind_part()?, middle, t);
        // L'objet grandit en arrivant, et rapetisse en partant.
        let window = self.framing.map_or(FULL, |f| f.shrunk(stage, t.max(0.05)));
        let scene = (self.announce.as_ref())
            .and_then(Announce::scene)
            .filter(|_| self.framing.is_some() && t > 0.0);
        let (top, recipe) = crate::shop_wide::shot(&[], &window, &back, scene, 0);
        let (bottom, _) = match &self.announce {
            Some(a) => a.image(map.brightness()[0]),
            None => map.bottom_shot(),
        };
        // (Une seule recette : [`crate::screen::HdScreens`].)
        Some(((top, bottom), [recipe, None]))
    }

    /// Le tour de la fiche ouverte.
    fn step(
        &mut self,
        assets: AnnounceAssets,
        shown: &Option<(u32, String)>,
        pad: (u16, u16),
        frames: i32,
        before: Option<(Bottom2d, i32)>,
    ) -> bool {
        match (self.announce.as_mut(), before) {
            (Some(Announce::Item(a)), before) => {
                let look = assets
                    .items
                    .zip(shown.as_ref())
                    .and_then(|(items, (_, file))| items.looks.get(file));
                let before = before.and_then(|(b, l)| match b {
                    Bottom2d::Item(b) => Some((b, l)),
                    Bottom2d::Robo(_) => None,
                });
                a.tour(pad, look, before);
                false
            }
            (Some(Announce::Robo(a)), before) => {
                if let Some(parts) = assets.parts {
                    let before = before.and_then(|(b, l)| match b {
                        Bottom2d::Robo(b) => Some((b, l)),
                        Bottom2d::Item(_) => None,
                    });
                    a.tour(&parts.art, pad, frames, before)
                } else {
                    false
                }
            }
            (Some(Announce::Dio(a)), before) => {
                if let Some(parts) = assets.parts {
                    let before = before.and_then(|(b, l)| match b {
                        Bottom2d::Robo(b) => Some((b, l)),
                        Bottom2d::Item(_) => None,
                    });
                    a.tour(&parts.art, frames, before);
                }
                false
            }
            (None, _) => false,
        }
    }

    /// La fiche de la pièce de genre `genre` au fichier `file`, son texte du haut écrit.
    fn open(
        map: &mut MapScene,
        assets: AnnounceAssets,
        genre: u32,
        file: &str,
        dio_under: Option<&hadron_assets::VideoMemory>,
    ) -> Option<Announce> {
        if genre == 0xE {
            let items = assets.items?;
            let k = items.rows.iter().position(|r| r.file == file)?;
            let row = &items.rows[k];
            let a = PartAnnounce::new(
                &items.art,
                map.panel(),
                &row.name,
                &row.description,
                items.setups[k].clone(),
            );
            map.write_part_text(&got_message(&items.got, &row.name));
            return Some(Announce::Item(Box::new(a)));
        }
        let (parts, rom, items) = (assets.parts?, assets.rom?, assets.items?);
        if genre == 0xD {
            let name = hadron_assets::part_display_name(rom, genre, file)
                .unwrap_or_else(|| file.to_owned());
            return match DioAnnounce::new(rom, &parts.art, file, &name, dio_under) {
                Ok(a) => {
                    map.write_part_text(&got_message(&items.got, &name));
                    Some(Announce::Dio(Box::new(a)))
                }
                Err(e) => {
                    eprintln!("annonce de {file} : {e}");
                    None
                }
            };
        }
        let at = parts.parts.find(genre, file)?;
        let name = &parts.parts.rows[at.0][at.1].name;
        let a = match RoboAnnounce::new(rom, parts, map.panel(), at) {
            Ok(a) => a,
            Err(e) => {
                eprintln!("annonce de {file} : {e}");
                return None;
            }
        };
        map.write_part_text(&got_message(&items.got, name));
        Some(Announce::Robo(Box::new(a)))
    }

    /// La première image du dernier tour dépend-elle de la durée du tour sur la console (un tour
    /// lourd de l'annonce d'une pièce, voir [`RoboAnnounce`]) ? Le jeu montre alors l'une
    /// ou l'autre image.
    pub fn first_image_depends_on_timing(&self) -> bool {
        matches!(self.announce.as_ref(), Some(Announce::Robo(a)) if a.filled)
    }

    /// Le dernier tour a-t-il une première image à part (l'annonce et sa 3D) ?
    pub fn has_first_image(&self) -> bool {
        self.top.is_some()
            && self
                .announce
                .as_ref()
                .is_some_and(|a| a.first_image().is_some())
    }

    /// Les deux écrans du dernier tour (`first` : sa première image, si elle diffère).
    pub fn screens(&self, map: &MapScene, first: bool) -> (Vec<u8>, Vec<u8>) {
        self.screens_hd(map, first).0
    }

    /// Comme [`Self::screens`], avec les recettes haute définition des écrans (13.5).
    pub fn screens_hd(&self, map: &MapScene, first: bool) -> crate::garage_scene::Shots {
        if first
            && let (Some(top), Some(bottom)) = (
                &self.top,
                self.announce.as_ref().and_then(|a| a.first_image()),
            )
        {
            return ((top.clone(), bottom.0.clone()), [None, bottom.1.clone()]);
        }
        let (bottom, hd) = match &self.announce {
            Some(a) => a.image(map.brightness()[0]),
            None => map.bottom_shot(),
        };
        ((map.top_shown(), bottom), [None, hd])
    }
}

/// Ce que dit la fiche au large de la pièce de genre `genre` au fichier `file`.
fn received(assets: &AnnounceAssets, genre: u32, file: &str) -> Option<Received> {
    let items = assets.items?;
    let card = |name: &str, description: &str| PartCard {
        name: name.to_owned(),
        description: description.to_owned(),
        ..Default::default()
    };
    let (kind, card) = match genre {
        0xE => {
            let row = items.rows.iter().find(|r| r.file == file)?;
            (ReceivedKind::Item, card(&row.name, &row.description))
        }
        0xD => {
            let name = hadron_assets::part_display_name(assets.rom?, genre, file);
            let name = name.unwrap_or_else(|| file.to_owned());
            (ReceivedKind::Diorama, card(&name, ""))
        }
        _ => {
            let parts = &assets.parts?.parts;
            let (tab, k) = parts.find(genre, file)?;
            let row = &parts.rows[tab][k];
            let stats = parts.stats[tab].get(k);
            // L'attaque chargée et le style : d'un corps seulement.
            let word = |at: usize| usize::try_from(stats.filter(|_| tab == 0)?[at]).ok();
            let gauges = GAUGES.get(tab).map_or(0, |g| g.len());
            let card = PartCard {
                style: word(5),
                charge: word(4),
                gauges: stats.map_or(Vec::new(), |v| v[..gauges].to_vec()),
                ..card(&row.name, &row.description)
            };
            (ReceivedKind::Part(tab), card)
        }
    };
    Some(Received {
        kind,
        got: got_words(&items.got),
        card,
    })
}

/// Le message de l'annonce sans le nom de la pièce, que la fiche au large écrit à part : ses autres
/// lignes (« You got the »).
fn got_words(raw: &[u8]) -> String {
    const NAME: &str = "\u{1}";
    let message = got_message(raw, NAME);
    let lines = message.lines().filter(|l| !l.contains(NAME));
    lines.collect::<Vec<_>>().join(" ").trim().to_owned()
}

/// Le message de l'annonce (`msg_system` 0x156) développé (`TextExpandMessageCodes`) : la balise
/// de l'argument texte 0 (`1A 05 01 00 13`) devient le nom `name` ; les autres balises sont
/// sautées.
pub fn got_message(raw: &[u8], name: &str) -> String {
    let (mut out, mut k) = (String::new(), 0);
    while k < raw.len() && raw[k] != 0 {
        if raw[k] != 0x1A {
            out.push(char::from(raw[k]));
            k += 1;
            continue;
        }
        let len = raw.get(k + 1).map_or(2, |&l| usize::from(l).max(2));
        if raw.get(k + 2..k + 5) == Some(&[1, 0, 0x13]) {
            out.push_str(name);
        }
        k += len;
    }
    out
}

#[cfg(test)]
mod tests {
    /// Tout ce que le jeu peut donner tient dans la fiche au large, dans les cinq langues.
    #[test]
    fn every_received_thing_fits_in_every_language() {
        use super::*;
        use crate::enhancements::Language;
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let read =
            |name: &str| Some(Rom::from_bytes(std::fs::read(root.join(name)).ok()?).expect(name));
        let Some(usa) = read("rom/cra-usa.nds") else {
            eprintln!("ROM absente : test ignoré.");
            return;
        };
        let europe = read("rom/cra-europe.nds");
        for language in Language::ALL {
            let mut rom = usa.clone();
            if let Some(code) = language.suffix() {
                let Some(europe) = &europe else { continue };
                hadron_assets::use_europe_language(&mut rom, europe, code).expect("langue");
            }
            let art = crate::hud_wide::HudArt::load(&rom).expect("images");
            let items = ItemsAssets::load(&rom).expect("Items");
            let parts = PartsAssets::load(&rom).expect("pièces");
            let assets = AnnounceAssets {
                items: Some(&items),
                parts: Some(&parts),
                rom: Some(&rom),
            };
            let mut all: Vec<(u32, String)> =
                items.rows.iter().map(|r| (0xE, r.file.clone())).collect();
            let dioramas = hadron_assets::diorama_files(&rom);
            all.extend(dioramas.iter().map(|f| (0xD, f.clone())));
            for (tab, genre) in [5, 8, 9, 10, 11, 12].into_iter().enumerate() {
                let rows = parts.parts.rows[tab].iter();
                all.extend(rows.map(|r| (genre, r.file.clone())));
            }
            assert!(all.len() > 250, "{} choses", all.len());
            let mut out = Vec::new();
            for (genre, file) in &all {
                let r = received(&assets, *genre, file).expect("une fiche");
                assert!(!r.got.is_empty(), "{language:?}");
                out.extend(crate::garage_hud::received_overflow(&r, &art, language));
            }
            assert!(out.is_empty(), "{language:?} :\n{}", out.join("\n"));
        }
    }

    #[test]
    fn the_string_argument_takes_the_part_name() {
        let raw = b"You got the\n\x1a\x05\x01\x00\x13.";
        assert_eq!(
            super::got_message(raw, "Super Cloth"),
            "You got the\nSuper Cloth."
        );
        assert_eq!(super::got_words(raw), "You got the");
    }
}
