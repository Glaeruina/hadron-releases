//! Le panneau du bas d'un combat de survie (12.5, S3, EXP-073) : ce que le HUD pose en mode de
//! match 5 à la place du tableau des pièces (`HudSurvivePanelCreate`, `HudSoulPanelUpdate`), et
//! la jauge de Fusion pure des écrans (`SoulPanel`), que l'écran d'avant-combat et la scène de
//! fin emploient aussi `[CRA][code lu ; CONFIRMÉ EXP-073 : état 2D et captures de surv_lost,
//! surv_win]`.
//!
//! Image : un tableau de bord. Tout en haut la jauge de Fusion pure (dix segments entre deux
//! bouts, qui pulse quand elle est pleine) ; au milieu le compteur « n Defeated » ; dessous la
//! récompense ; en bas, à jauge pleine, la mention qui clignote : « Tap for Soulboost ».

use std::sync::Arc;

use hadron_assets::stairs_screen::{SoulArt, SurviveHudArt, hud_vram, vram};
use hadron_formats::Cell;
use hadron_raster::engine2d::{Engine, Memory, Registers, Unit};
use hadron_sim::stairs::{CountWidget, PrizeWidget};

use crate::cell_anim::CellAnimation;
use crate::hud2d::{Oam, gauge_segments};
use crate::survive_widgets::{Place, draw_count, draw_prize};

/// Les places de la jauge selon sa mise en page (table `0x020BEA4C`) : 0 en haut de l'écran (le
/// combat de survie, l'écran d'avant-combat), 1 en bas (la scène de fin).
pub const SOUL_LAYOUTS: [(i32, i32); 2] = [(0, -8), (0, 154)];
/// Les deux bouts (cellules 0 et 1, un tous les 40 pixels) et les dix segments (un tous les 16
/// pixels depuis 72 ; cellules 2 vide à 12 pleine).
const CAP_PITCH: i32 = 40;
const SEGMENTS_AT: (i32, i32) = (72, 16);
const SEGMENT_CELLS: usize = 2;
/// La pulsation : sa période (images), et les deux couleurs recopiées (la 15 du rang de la
/// jauge et du suivant, précédée de la 14 d'origine : 4 octets en `0x1C` du rang).
const PULSE_PERIOD: i32 = 0xF0;
const PULSE_AT: usize = 0x1C;
/// Le son commun de la jauge qui arrive pleine (`SoulPanelGaugeFillStep`).
pub const FULL_SOUND: u8 = 0x25;

/// La jauge de Fusion pure d'un écran (`SoulPanelGauge`).
#[derive(Clone, Debug)]
pub struct SoulPanel {
    /// Le décalage de tuile (son adresse dans la mémoire des sprites, par 128 octets), le rang
    /// de sa première palette, sa place.
    tile: u16,
    palette: usize,
    at: (i32, i32),
    /// Montrée (`+0x1C`) ; permise (`+0x20` : la pulsation à jauge pleine ; sinon dessinée avec
    /// les palettes éteintes, deux rangs plus loin).
    pub enabled: bool,
    pub full_effect: bool,
    /// Ses sprites montrés (`SoulPanelGaugeSetValue` : posée, ou cachée).
    pub shown: bool,
    /// La valeur montrée (0 à 256) ; sa cible et la montée en cours (`+0x2C`, `+0xB20`).
    pub value: i32,
    target: i32,
    rising: bool,
    pulse: bool,
    clock: i32,
    /// Le gris montré est celui de l'horloge d'avant le pas (le panneau de la scène de fin) :
    /// voir [`SoulPanel::update`].
    pub shows_previous_gray: bool,
    /// La pulsation vient de s'éteindre : ses couleurs remises au noir au prochain dessin.
    faded: bool,
}

impl SoulPanel {
    /// `SoulPanelCreate` : les tuiles en `tile_offset` (octets), les palettes depuis le rang
    /// `palette`, la mise en page `layout`.
    pub fn new(
        tile_offset: usize,
        palette: usize,
        layout: usize,
        enabled: bool,
        full_effect: bool,
    ) -> Self {
        Self {
            tile: (tile_offset / 128) as u16,
            palette,
            at: SOUL_LAYOUTS[layout.min(1)],
            enabled,
            full_effect,
            shown: false,
            value: 0,
            target: 0,
            rising: false,
            pulse: false,
            clock: 0,
            shows_previous_gray: false,
            faded: false,
        }
    }

    /// `SoulPanelGaugeLoadGraphics` : les tuiles et les quatre palettes posées dans la mémoire
    /// des sprites `obj` et leur palette standard `sprites` (`0x200` octets).
    pub fn place(&self, art: &SoulArt, obj: &mut [u8], sprites: &mut [u8]) {
        let at = usize::from(self.tile) * 128;
        let n = art.tiles.len().min(obj.len().saturating_sub(at));
        obj[at..at + n].copy_from_slice(&art.tiles[..n]);
        let at = 32 * self.palette;
        let n = art.palette.len().min(sprites.len().saturating_sub(at));
        sprites[at..at + n].copy_from_slice(&art.palette[..n]);
    }

    /// `SoulPanelGaugeSetValue(1, valeur)` : la valeur posée ; la pulsation allumée à 256 si
    /// la Fusion pure est permise, sinon éteinte (ses couleurs remises au noir).
    pub fn set_value(&mut self, value: i32) {
        if !self.enabled {
            return;
        }
        self.value = value;
        self.shown = true;
        let on = value >= 0x100 && self.full_effect;
        self.faded |= !on && self.pulse;
        self.set_pulse(on);
    }

    /// `SoulPanelGaugeSetValue(0, …)` : les sprites cachés, la pulsation éteinte.
    pub fn hide(&mut self) {
        self.shown = false;
        self.set_pulse(false);
    }

    /// `SoulPanelGaugeClearPending`, puis `SoulPanelGaugeSetValue` : la montée arrêtée, la
    /// valeur posée d'un coup (le saut du panneau de fin).
    pub fn settle(&mut self, value: i32) {
        self.rising = false;
        self.set_value(value);
    }

    /// `SoulPanelGaugeSetPulse` : éteinte, son horloge repart de zéro.
    fn set_pulse(&mut self, on: bool) {
        self.pulse = on;
        if !on {
            self.clock = 0;
        }
    }

    /// `SoulPanelGaugeSetTarget` : la jauge monte vers `target` (au plus 256), d'un cran par
    /// mise à jour.
    pub fn set_target(&mut self, target: i32) {
        if self.enabled {
            (self.target, self.rising) = (target.min(0x100), true);
        }
    }

    /// Le gris de la pulsation quand son horloge vaut `clock` : `|sin|` d'un tour par période,
    /// sur 31 niveaux (`SoulPanelGaugePulseTick`, `SoulPanelGaugePulseRecolor`).
    fn gray_at(clock: i32) -> u16 {
        let angle = (clock * 0xFFFF / PULSE_PERIOD) & 0xFFFF;
        let sin = i32::from(hadron_fx::SIN_COS[(angle >> 4) as usize][0]).abs();
        let level = ((sin * 0x1F) >> 12) as u16;
        level | level << 5 | level << 10
    }

    /// Le gris écrit dans les deux couleurs qui pulsent (la 15 du rang de la jauge et du
    /// suivant, chacune après la 14 d'origine) de la palette standard des sprites `sprites`.
    fn write_gray(&self, art: &SoulArt, sprites: &mut [u8], gray: u16) {
        for row in 0..2 {
            let at = 32 * (self.palette + row) + PULSE_AT;
            sprites[at..at + 2].copy_from_slice(&art.palette[32 * row + PULSE_AT..][..2]);
            sprites[at + 2..at + 4].copy_from_slice(&gray.to_le_bytes());
        }
    }

    /// `SoulPanelGaugeUpdate` : la pulsation (son horloge avance de `frames` images), puis la
    /// montée ; `sprites` : la palette standard des sprites, où le gris est écrit. Rend le son
    /// commun à jouer (la jauge arrivée pleine).
    pub fn update(&mut self, art: &SoulArt, frames: i32, sprites: &mut [u8]) -> Option<u8> {
        if std::mem::take(&mut self.faded) {
            self.write_gray(art, sprites, 0);
        }
        if self.pulse {
            // Le panneau de la scène de fin montre le gris du pas d'avant `[CRA][hypothèse
            // vérifiée M6-c0 : pulse_probe.lua, l'horloge +0xB14 relevée à chaque pas (hadron18,
            // surv_lost) ; avec elle, les captures des deux scènes au gris près]` (mécanisme de la
            // copie non lu) ; la jauge des combats et de l'escalier, celui du pas.
            let previous = self.clock;
            self.clock += frames;
            if self.clock > PULSE_PERIOD {
                self.clock -= PULSE_PERIOD;
            }
            let shown = if self.shows_previous_gray {
                previous
            } else {
                self.clock
            };
            self.write_gray(art, sprites, Self::gray_at(shown));
        }
        // `SoulPanelGaugeFillStep`.
        if !self.rising {
            return None;
        }
        if self.target <= self.value {
            self.rising = false;
            return None;
        }
        self.value += 1;
        if self.value < 0x100 {
            return None;
        }
        self.value = 0x100;
        if !self.full_effect {
            return None;
        }
        self.pulse = true;
        Some(FULL_SOUND)
    }

    /// `SoulPanelGaugeDraw` : les deux bouts (le second seulement à jauge pleine), puis les dix
    /// segments.
    pub fn draw(&self, art: &SoulArt, oam: &mut Oam) {
        if !self.enabled || !self.shown {
            return;
        }
        // (Sans Fusion pure permise : les palettes éteintes, deux rangs plus loin.)
        let palette = (self.palette + if self.full_effect { 0 } else { 2 }) as u16;
        let caps = if self.value < 0x100 { 1 } else { 2 };
        for n in 0..caps {
            let at = (self.at.0 + CAP_PITCH * n as i32, self.at.1);
            self.put(art, oam, n, at, palette + 1);
        }
        for (i, cell) in gauge_segments(SEGMENT_CELLS, self.value)
            .into_iter()
            .enumerate()
        {
            let at = (
                self.at.0 + SEGMENTS_AT.0 + SEGMENTS_AT.1 * i as i32,
                self.at.1,
            );
            self.put(art, oam, cell, at, palette);
        }
    }

    fn put(&self, art: &SoulArt, oam: &mut Oam, n: usize, (x, y): (i32, i32), palette: u16) {
        let Some(cell) = art.cells.cells.get(n) else {
            return;
        };
        let mut moved: Cell = cell.clone();
        for obj in &mut moved.objs {
            let a2 = obj.attributes[2];
            obj.attributes[2] = (a2 & 0x0C00) | ((a2 & 0x3FF) + self.tile) & 0x3FF | palette << 12;
        }
        oam.draw_cell(&moved, x, y);
    }
}

/// Les registres du moteur du bas (`HudSubScreenSetup`, mode 5 ; état 2D relevé) : mode 0, BG0
/// (256 couleurs, palette étendue, tuiles en `0x4000`) et les sprites (1D par 128 octets).
const DISPCNT: u32 = 0x4021_1110;
const BGCNT: [u16; 4] = [0x0087, 0x1990, 0x5A11, 0x5B1A];
/// La mention « Tap for Soulboost » (`func_ov002_020fdcbc`) ; les cases d'OAM du panneau.
const MARK_AT: (i32, i32) = (128, 176);
/// Les images que compte le premier dessin du panneau, après le chargement du combat.
const FIRST_DRAW_FRAMES: i32 = 11;
const PANEL_OAM: (usize, usize) = (4, 124);

/// Le panneau composé : la mémoire du moteur du bas, ses afficheurs, la jauge.
#[derive(Clone)]
pub struct SurvivePanelScreen {
    art: Arc<SurviveHudArt>,
    bg: Vec<u8>,
    obj: Vec<u8>,
    palette: Vec<u8>,
    bg_ext: Vec<u8>,
    count: CountWidget,
    prize: PrizeWidget,
    /// La récompense montrée (centimes).
    cents: i32,
    pub soul: SoulPanel,
    /// La mention : montrée à jauge pleine, son animation relancée quand elle paraît.
    mark: Option<CellAnimation>,
    oam: Oam,
    /// Le premier dessin n'est pas encore fait.
    first: bool,
}

impl SurvivePanelScreen {
    /// Les images du panneau (celles de la jauge servent aussi à l'écran d'avant-combat et à la
    /// scène de fin de la série).
    pub fn art(&self) -> &Arc<SurviveHudArt> {
        &self.art
    }

    /// La série montrée, pour le HUD au large (13.6).
    pub fn score(&self) -> crate::hud_wide::SurviveScore {
        crate::hud_wide::SurviveScore {
            wins: self.count.wins,
            cents: self.cents,
        }
    }

    /// `HudSurvivePanelCreate` : le fond, la mention, le compteur et le lot posés sur `wins`
    /// victoires, la jauge (montrée, Fusion pure permise) posée au taux `rate`.
    pub fn new(art: Arc<SurviveHudArt>, wins: i32, rewards: &[i32; 11], rate: i32) -> Self {
        let (mut bg, mut obj) = (vec![0u8; 0x20000], vec![0u8; 0x20000]);
        let (mut palette, mut bg_ext) = (vec![0u8; 0x400], vec![0u8; 0x8000]);
        art.place(&mut bg, &mut obj, &mut palette, &mut bg_ext);
        let mut soul = SoulPanel::new(hud_vram::SOUL_TILES, hud_vram::SOUL_PALETTE, 0, true, true);
        soul.set_value(rate);
        Self {
            art,
            bg,
            obj,
            palette,
            bg_ext,
            count: CountWidget::set(wins),
            prize: PrizeWidget::set(wins, rewards),
            cents: hadron_sim::survive::reward(rewards, wins),
            soul,
            mark: None,
            oam: Oam::default(),
            first: true,
        }
    }

    /// `HudSoulPanelUpdate` : un tour de `frames` images, la jauge au taux `rate` (0 à 256) ;
    /// rend l'écran (RGBA 256 × 192) sous la luminosité `master_bright`.
    pub fn draw(&mut self, rate: i32, frames: i32, master_bright: u16) -> Vec<u8> {
        // Le premier dessin suit le chargement du combat : `FrameTickUpdate` y borne les images
        // comptées à 11 `[CRA][code lu ; CONFIRMÉ EXP-073 : la première image des combats de
        // surv_lost et surv_win]`.
        let frames = if std::mem::take(&mut self.first) {
            FIRST_DRAW_FRAMES
        } else {
            frames
        };
        let art = &self.art;
        self.oam.begin(PANEL_OAM.0, PANEL_OAM.1);
        // `HudSurviveFullMarkUpdate`, `HudSurviveObjDraw` : la mention, à jauge pleine.
        if rate > 0xFF {
            let anim = self.mark.get_or_insert_with(|| {
                let mut a = CellAnimation::new(&art.mark.sequences[0]);
                a.start(0x1000);
                a
            });
            anim.step(frames << 12);
            if let Some(cell) = art.mark.cells.cells.get(usize::from(anim.placement.cell)) {
                self.oam.draw_cell(cell, MARK_AT.0, MARK_AT.1);
            }
        } else {
            self.mark = None;
        }
        let tile = |at: usize| (at / 128) as u16;
        draw_count(
            &mut self.oam,
            &art.count,
            Place {
                tile: tile(vram::HUD_COUNT_TILES),
                palette: vram::COUNT_PALETTE as u16,
            },
            &self.count,
        );
        draw_prize(
            &mut self.oam,
            &art.prize,
            Place {
                tile: tile(vram::HUD_PRIZE_TILES),
                palette: vram::PRIZE_PALETTE as u16,
            },
            &self.prize,
        );
        self.soul.set_value(rate);
        self.soul
            .update(&art.soul, frames, &mut self.palette[0x200..]);
        self.soul.draw(&art.soul, &mut self.oam);
        self.oam.finish();
        self.render(master_bright)
    }

    fn render(&self, master_bright: u16) -> Vec<u8> {
        let oam = self.oam.to_bytes();
        Engine {
            unit: Unit::B,
            enabled: true,
            registers: Registers {
                dispcnt: DISPCNT,
                bgcnt: BGCNT,
                master_bright,
                ..Registers::default()
            },
            memory: Memory {
                palette: &self.palette,
                oam: &oam,
                bg_vram: &self.bg,
                obj_vram: &self.obj,
                bg_ext_palettes: &self.bg_ext,
                obj_ext_palettes: &[],
            },
            layer3d: None,
        }
        .draw()
        .to_rgba8()
    }
}
