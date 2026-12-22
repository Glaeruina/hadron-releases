//! Le générique de fin dans le client (12.6, G3, EXP-073) : le dessin des deux écrans autour de
//! la logique `hadron_sim::credits` `[CRA][code lu ; CONFIRMÉ EXP-073 : états 2D et captures,
//! traces/teleport/credits19/]`.
//!
//! Image : deux projecteurs (les moteurs A et B) à trois diapositives chacun (BG1 à BG3) ; la
//! logique dit quelle diapositive est posée, où elle glisse et combien elle est fondue ; ici, on
//! les glisse dans les projecteurs et on règle leurs boutons (registres). Par-dessus, les noms
//! de l'équipe en lettres aimantées (un sprite par lettre) et, à la fin, « END ».

use hadron_assets::CreditsArt;
use hadron_formats::Font;
use hadron_raster::engine2d::{Registers, Unit};
use hadron_sim::adventure::Pad;
use hadron_sim::credits::Credits;

use crate::garage_scene::EngineMemory;
use crate::hud_wide::HudSheet;
use crate::hud2d::Oam;
use crate::letters::LetterLine;
use crate::text::Align;

/// Les registres que la logique ne règle pas, relevés (`traces/teleport/credits19/screens/`) ;
/// préparés par `0x0205DB08`, `0x0205DA88` et l'état 0 de `CreditsSceneStep`.
mod registers {
    /// Moteur A : mode 0, BG0 en 3D (jamais visible : ni `WININ` ni `WINOUT` ne le montrent),
    /// sprites en 1D par 64 octets, palettes étendues des fonds ; la fenêtre WIN0 (bit 13).
    pub const DISPCNT_TOP: u32 = 0x4011_0018;
    pub const WINDOW: u32 = 0x2000;
    /// Moteur B : sprites en 1D par 128 octets, palettes étendues des fonds et des sprites.
    pub const DISPCNT_BOTTOM: u32 = 0xC021_0010;
    /// Les contrôles des BG avant le premier fond posé : priorités (BG1 0, BG2 1, BG3 3) et, en
    /// haut, le bit 13.
    pub const BGCNT_TOP: [u16; 4] = [0x3882, 0x2000, 0x2001, 0x2003];
    pub const BGCNT_BOTTOM: [u16; 4] = [0x091E, 0x0000, 0x0001, 0x089B];
    /// WIN0 (`WIN0H`) : x de 0 à 31, ou, les écrans échangés, de 224 à 255 ; toutes les lignes.
    pub const WIN0H: u16 = 0x0020;
    pub const WIN0H_SWAPPED: u16 = 0xE000;
    pub const WIN0V: u16 = 0x00C0;
    /// Dans WIN0 : BG2, BG3, sprites, effets ; dehors : BG1 en plus.
    pub const WININ_TOP: u16 = 0x003C;
    pub const WINOUT_TOP: u16 = 0x003E;
    pub const WININ_BOTTOM: u16 = 0x3F3F;
    pub const WINOUT_BOTTOM: u16 = 0x0020;
}

/// Les lettres de l'écran du haut (`0x0205DCCC`, système de texte en lettres-sprites) : après
/// les 26 cases d'OAM des objets animés, tuiles depuis `0xCD00` (OAM relevée : tuile `0x334`
/// par 64 octets), palette 13, priorité 0 `[CRA][CONFIRMÉ EXP-073]`.
mod letters {
    pub const FIRST_OAM: usize = 26;
    pub const FIRST_TILE: usize = 0xCD00 / 128;
    pub const PALETTE: u16 = 13;
}

/// Ce que le générique lit dans la ROM.
pub struct CreditsArtSet {
    pub art: CreditsArt,
    pub script: hadron_assets::CreditsScript,
    pub font: Font,
    /// Les couleurs de la police (`msg/font.lz/font.NCLR`), octets.
    pub font_colors: Vec<u8>,
    /// Les 26 fonds et « END » en images, pour le large ([`crate::credits_wide`]).
    pub(crate) layers: Vec<HudSheet>,
    pub(crate) end: HudSheet,
}

impl CreditsArtSet {
    pub fn load(rom: &hadron_rom::Rom) -> anyhow::Result<Self> {
        let (layers, end) = crate::credits_wide::load_layers(rom)?;
        Ok(Self {
            layers,
            end,
            art: hadron_assets::load_credits_art(rom)?,
            script: hadron_assets::load_credits_script(rom)?,
            font: hadron_formats::read_font(&hadron_assets::plain_file(
                rom,
                hadron_assets::END_FONT,
            )?)?,
            font_colors: hadron_formats::read_palette(&hadron_assets::plain_file(
                rom,
                "msg/font.lz/font.NCLR",
            )?)?
            .colors
            .iter()
            .flat_map(|c| c.to_le_bytes())
            .collect(),
        })
    }
}

/// Le générique.
pub struct CreditsScene {
    pub credits: Credits,
    engines: [EngineMemory; 2],
    /// Le contrôle de chaque BG des deux moteurs, et la ressource posée dessus.
    bgcnt: [[u16; 4]; 2],
    placed: [u32; 8],
    /// La luminosité des deux moteurs montrée : celle du pas d'avant (`SetBrightnessA` et
    /// `SetBrightnessB` passent par une copie posée au VBlank suivant ; captures : une image de
    /// plus que les autres registres) `[CRA][CONFIRMÉ EXP-073]`.
    brightness: [i32; 2],
    /// Le défilement des huit BG montré : lui aussi celui du pas d'avant.
    scroll: [(i32, i32); 8],
    /// Les couches visibles des deux moteurs montrées : celles du pas d'avant.
    visible: [u8; 2],
    /// Les sprites dessinés au dernier pas (les tuiles du haut, les deux OAM) : montrés au pas
    /// suivant, eux aussi posés au VBlank (`0x0205DC7C`, `TextUpperFlushOam`) `[CRA][CONFIRMÉ
    /// EXP-073]`.
    drawn: (Vec<u8>, Oam, Oam),
    /// Les images du générique au large (13.6), préparées à la première demande.
    pub(crate) wide: std::sync::OnceLock<std::sync::Arc<crate::credits_wide::CreditsSheets>>,
}

impl CreditsScene {
    /// Le générique de la ROM ; `skippable` : relancé depuis un menu (jamais depuis l'histoire).
    pub fn new(set: &CreditsArtSet, skippable: bool) -> Self {
        let script = set.script.clone();
        let credits = Credits::new(script.tracks, script.interrupt, script.init, skippable);
        let mut engines = [EngineMemory::new(0x20000), EngineMemory::new(0x20000)];
        // La police aux palettes 13 et 14 des sprites des deux moteurs ; « END » en bas.
        for e in &mut engines {
            let at = 0x200 + 32 * usize::from(letters::PALETTE);
            let n = set.font_colors.len().min(64);
            e.palette[at..at + n].copy_from_slice(&set.font_colors[..n]);
        }
        let art = &set.art;
        let bottom = &mut engines[1];
        bottom.obj[art.end_tiles_at..art.end_tiles_at + art.end_tiles.len()]
            .copy_from_slice(&art.end_tiles);
        let n = art.end_palette.len().min(32);
        bottom.palette[0x200..0x200 + n].copy_from_slice(&art.end_palette[..n]);
        let mut scene = Self {
            credits,
            engines,
            bgcnt: [registers::BGCNT_TOP, registers::BGCNT_BOTTOM],
            placed: [0; 8],
            brightness: [-16; 2],
            scroll: [(0, 0); 8],
            visible: [0x11, 0x10],
            drawn: (Vec::new(), Oam::default(), Oam::default()),
            wide: std::sync::OnceLock::new(),
        };
        scene.draw(set);
        scene.show_sprites();
        scene
    }

    /// Un pas (une image), `touching` : le stylet posé ; rend faux quand le générique est fini.
    pub fn tour(&mut self, set: &CreditsArtSet, pad: &Pad, touching: bool) -> bool {
        self.brightness = self.credits.brightness.map(|b| b.value);
        self.scroll = self.credits.display.bgs.map(|b| (b.x, b.y));
        self.visible = self.credits.display.visible;
        self.show_sprites();
        let going = self.credits.step(pad.pressed, touching);
        self.draw(set);
        going
    }

    /// Les sprites dessinés au pas d'avant montrés.
    fn show_sprites(&mut self) {
        let (obj, top, bottom) = std::mem::take(&mut self.drawn);
        if !obj.is_empty() {
            self.engines[0].obj = obj;
        }
        (self.engines[0].oam, self.engines[1].oam) = (top, bottom);
    }

    /// Pose dans la mémoire vidéo les fonds montrés qui ont changé, puis les sprites.
    fn draw(&mut self, set: &CreditsArtSet) {
        let display = &self.credits.display;
        for bg in 0..8 {
            let resource = display.bgs[bg].resource;
            if resource == self.placed[bg] || resource & 0xFFFF == 0 {
                continue;
            }
            self.placed[bg] = resource;
            let Some(art) = set.art.bgs.get((resource & 0xFFFF) as usize - 1) else {
                continue;
            };
            let (e, n) = (bg / 4, bg % 4);
            let m = &mut self.engines[e];
            self.bgcnt[e][n] = art.place(
                n,
                self.bgcnt[e][n],
                &mut m.bg,
                &mut m.palette,
                &mut m.bg_ext,
            );
        }
        // Le haut : les lettres des sprites de texte liés, dans l'ordre de leur liste, chacune à
        // la place de sa ligne plus le décalage de son sprite. `TextLayerBuildOam` ne pose que
        // les lettres dans −12 < x < 256 et −12 < y < 192, à la suite dans l'OAM ; chacune garde
        // sa tuile (son rang parmi toutes les lettres).
        let mut obj = self.engines[0].obj.clone();
        let mut oam = Oam::default();
        let (mut letters_count, mut next) = (0, letters::FIRST_OAM);
        for &n in &self.credits.upper {
            let (Some(line), Some(&(dx, dy))) = (set.art.lines.get(n), self.credits.offsets.get(n))
            else {
                continue;
            };
            let (x, y) = (line.x + dx, line.y + dy);
            let at = LetterLine {
                x,
                y,
                width: 256,
                align: Align::Left,
                ink: line.ink,
                first_tile: letters::FIRST_TILE + letters_count,
                first_oam: 0,
                palette: letters::PALETTE,
                priority: 0,
            };
            let mut scratch = Oam::default();
            let count = at.write(&mut obj, &mut scratch, &set.font, &line.text);
            letters_count += count;
            for entry in &scratch.entries[..count] {
                // La place vraie de la lettre : son x sur 9 bits, au plus 511 après la ligne.
                let lx = x + ((i32::from(entry[1] & 0x1FF) - x).rem_euclid(512));
                if !(-12 < lx && lx < 256 && -12 < y && y < 192) || next >= 128 {
                    continue;
                }
                let mut e = *entry;
                // Les tuiles comptées par 64 octets en haut (`DISPCNT` bits 20 et 21 = 1).
                e[2] = (e[2] & !0x3FF) | ((e[2] & 0x3FF) * 2) & 0x3FF;
                oam.entries[next] = e;
                next += 1;
            }
        }
        let top_oam = oam;
        // Le bas : « END », ses tuiles depuis `end_tiles_at` (par 128 octets).
        let mut oam = Oam::default();
        if self.credits.end_shown {
            let mut cell = set.art.end_cell.clone();
            let offset = (set.art.end_tiles_at / 128) as u16;
            for obj in &mut cell.objs {
                let a2 = obj.attributes[2];
                obj.attributes[2] = (a2 & !0x3FF) | ((a2 & 0x3FF) + offset) & 0x3FF;
            }
            oam.begin(0, letters::FIRST_OAM);
            let (x, y) = hadron_assets::CREDITS_END_PLACE;
            oam.draw_cell(&cell, x, y);
        }
        self.drawn = (obj, top_oam, oam);
    }

    /// Les deux écrans (haut, bas), RGBA : le moteur A en haut, sauf écrans échangés.
    pub fn images(&self) -> (Vec<u8>, Vec<u8>) {
        use registers::*;
        let c = &self.credits;
        let d = &c.display;
        let scroll = |e: usize| {
            let mut hofs = [0u16; 4];
            let mut vofs = [0u16; 4];
            for n in 0..4 {
                let (x, y) = self.scroll[4 * e + n];
                (hofs[n], vofs[n]) = (x as u16 & 0x1FF, y as u16 & 0x1FF);
            }
            (hofs, vofs)
        };
        let window = if (1..4).contains(&c.state) { WINDOW } else { 0 };
        let (hofs, vofs) = scroll(0);
        let top = self.engines[0].image_with(
            Unit::A,
            Registers {
                dispcnt: DISPCNT_TOP | window | u32::from(self.visible[0]) << 8,
                bgcnt: self.bgcnt[0],
                hofs,
                vofs,
                win_h: [if c.swapped { WIN0H_SWAPPED } else { WIN0H }, 0],
                win_v: [WIN0V, 0],
                winin: WININ_TOP,
                winout: WINOUT_TOP,
                bldcnt: d.blend[0].0,
                bldalpha: d.blend[0].1,
                ..Registers::default()
            },
            self.brightness[0],
            None,
        );
        let (hofs, vofs) = scroll(1);
        let bottom = self.engines[1].image_with(
            Unit::B,
            Registers {
                dispcnt: DISPCNT_BOTTOM | u32::from(self.visible[1]) << 8,
                bgcnt: self.bgcnt[1],
                hofs,
                vofs,
                winin: WININ_BOTTOM,
                winout: WINOUT_BOTTOM,
                bldcnt: d.blend[1].0,
                bldalpha: d.blend[1].1,
                ..Registers::default()
            },
            self.brightness[1],
            None,
        );
        if c.swapped {
            (bottom, top)
        } else {
            (top, bottom)
        }
    }
}
