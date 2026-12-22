//! L'annonce du combat sur la carte (état 0x23, `AdvDirectorBattleIntroState`,
//! `AdvBattleIntroFxDraw`), le dessin de l'écran du haut (EXP-073, d3).
//!
//! Image : la carte est déjà noire derrière le portrait. Au premier tour de l'annonce, le fond
//! 1 est assombri et seuls les sprites se voient ; au deuxième, le jeu pose son décor
//! (`scenario/dive.lz`) par-dessus la mémoire de la carte ; ensuite, à chaque tour, deux fonds
//! de lignes de vitesse défilent vers le bas, le fond 3 joue ses 4 images en aller-retour,
//! des mélanges entrent et sortent par plages du compteur, le fond 3 grossit à la fin, et des
//! boules de lumière (les particules de la simulation) tournent puis s'envolent.
//!
//! Le compteur `n` (`D + 0x14370`) monte de 2 par tour ; chaque règle ci-dessous prend `n`
//! d'avant le pas, sauf le défilement et l'image du fond 3, qui prennent celui
//! d'après `[CRA][code lu]`.

use hadron_assets::DiveArt;
use hadron_raster::engine2d::{Affine, Registers};
use hadron_sim::adventure::Spark;

use crate::cell_anim::CellAnimation;
use crate::hud2d::Oam;

/// Les 60 premières cases de l'OAM du haut (`CellsToOam(…, 0, 0x3C)`).
const OAM_COUNT: usize = 60;
/// Les tuiles des sprites de l'annonce : caractère `0x200`.
const FIRST_CHAR: u16 = 0x200;
/// L'aller-retour des images du fond 3, par tranche de 2 du compteur sur 12.
const BG3_FRAMES: [usize; 6] = [0, 1, 2, 3, 2, 1];

/// Ce que l'annonce a posé dans les registres du haut (ils restent jusqu'à la prochaine
/// écriture).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct DiveRegisters {
    /// Les plans montrés (`SetVisibleLayersB` : bits 8 à 12 de `DISPCNT`).
    layers: u16,
    bldcnt: u16,
    bldalpha: u16,
    bldy: u16,
    /// L'échelle du fond 3 (fx32) et ses priorités changées (le fond 3 devant, n ≥ 0xA4).
    scale: i32,
    front: bool,
    /// Le compteur d'après le dernier pas (le défilement des fonds 0 et 1).
    after: i32,
}

/// L'annonce : son décor, la mémoire de la carte qu'il a recouverte, ses registres.
#[derive(Clone, Debug)]
pub struct Dive {
    art: DiveArt,
    /// La mémoire de la carte avant l'annonce (fonds, sprites, palette standard), remise au
    /// retour : le jeu recharge la carte (`AdvDirectorInit`), qui n'a pas changé entre-temps.
    saved: Option<(Vec<u8>, Vec<u8>, Vec<u8>)>,
    regs: DiveRegisters,
    loaded: bool,
    /// L'animation de la cellule de fond (`+0x1330` : une bande de lumière qui monte), posée à
    /// l'arrêt au chargement, mise en lecture au pas 100 (`+8` ← 1).
    band: Option<CellAnimation>,
}

impl Dive {
    pub fn new(art: DiveArt) -> Self {
        Self {
            art,
            saved: None,
            regs: DiveRegisters::default(),
            loaded: false,
            band: None,
        }
    }

    /// L'annonce commencée (son premier tour joué) : ses registres remplacent ceux de la carte.
    pub fn started(&self) -> bool {
        self.saved.is_some()
    }

    /// Le décor posé (deuxième tour) : ses sprites remplacent les chibis.
    pub fn loaded(&self) -> bool {
        self.loaded
    }

    /// Un pas de l'annonce, le compteur passé de `before` à `after` pendant le tour (rien s'il
    /// n'a pas bougé : l'assombrissement de la carte n'était pas fini). `bg`, `obj` : la mémoire
    /// des fonds et des sprites du haut ; `bg_ext` : ses palettes étendues ; `palette` : ses
    /// palettes standard (fonds, puis sprites).
    pub fn follow(
        &mut self,
        (before, after): (i32, i32),
        bg: &mut [u8],
        bg_ext: &mut [u8],
        obj: &mut [u8],
        palette: &mut [u8],
    ) {
        if before == after {
            return;
        }
        let r = &mut self.regs;
        match before {
            0 => {
                self.saved = Some((bg.to_vec(), obj.to_vec(), palette.to_vec()));
                // `G2x_SetBlendBrightness(…, 2, −16)` : le fond 1 assombri tout à fait ; la
                // couleur de fond noire ; les sprites seuls.
                (r.bldcnt, r.bldy) = (0x00C2, 16);
                palette[..2].fill(0);
                r.layers = 0x10;
            }
            1 => {
                self.art.place(bg, bg_ext, obj, &mut palette[0x200..0x400]);
                self.loaded = true;
                self.band = self.art.sequences.first().map(CellAnimation::new);
                r.layers = 0x12;
                r.scale = 0x1000;
            }
            n => {
                let blend = |eva: i32, evb: i32| (eva as u16 & 0x1F) | (evb as u16 & 0x1F) << 8;
                // Les mélanges sont écrits tout de suite dans les registres (`G2x_SetBlend…`),
                // le reste attend le VBlank : ce que montre ce dessin, le pas suivant l'a déjà
                // écrit, avec le compteur d'après celui-ci `[CRA][hypothèse vérifiée EXP-073]`
                // (sonde : `BLDY` = 0xE au pas de 0x16 à 0x18, montré avec le défilement du
                // pas d'avant).
                let m = after;
                if (0x14..0x24).contains(&m) {
                    // Le fond 1 sort de l'ombre.
                    (r.bldcnt, r.bldy) = (0x00C2, (0x10 - (m - 0x14)) as u16);
                    r.layers = 0x12;
                } else if (0x32..0x41).contains(&m) {
                    // Le fond 0 entre, par-dessus le fond 1 et les sprites.
                    let i = (0xF - (m - 0x32)) * 2 + 1;
                    (r.bldcnt, r.bldalpha) = (0x1241, blend(0x1F - i, i));
                    r.layers = 0x13;
                } else if (0x50..0x58).contains(&m) {
                    // Le fond 3 entre, par-dessus les fonds 0, 1 et les sprites.
                    (r.bldcnt, r.bldalpha) = (0x1348, blend(m - 0x50, 0x1F - (m - 0x50)));
                    r.layers = 0x1B;
                } else if (0xAE..0xBA).contains(&m) {
                    (r.bldcnt, r.bldalpha) = (0x1348, blend(m - 0xAE + 7, 0x18 - (m - 0xAE)));
                    r.layers = 0x1B;
                }
                r.after = after;
                if n == 100
                    && let Some(band) = self.band.as_mut()
                {
                    band.active = true;
                }
                self.art
                    .place_bg3_frame(BG3_FRAMES[(after % 12 / 2) as usize], bg);
                // L'échelle et les priorités du fond 3 se voient aussi un pas plus tôt (relevé
                // `map2d_p` : les priorités changées à l'image 33 650, l'échelle 1,25 à 33 652).
                if (0xA4..0xC2).contains(&m) {
                    r.scale = 0x1000 + (m - 0xA4) * 0x200;
                    r.front = true;
                } else if m < 0xA4 {
                    r.scale = 0x1000;
                }
            }
        }
    }

    /// Le retour sur la carte : sa mémoire remise, l'annonce oubliée.
    pub fn restore(&mut self, bg: &mut [u8], obj: &mut [u8], palette: &mut [u8]) {
        if let Some((b, o, p)) = self.saved.take() {
            bg.copy_from_slice(&b);
            obj.copy_from_slice(&o);
            palette.copy_from_slice(&p);
        }
        self.loaded = false;
        self.band = None;
        self.regs = DiveRegisters::default();
    }

    /// Les registres du haut pendant l'annonce, sur ceux de la carte (`map`) : mode 3, les
    /// plans, les fonds 0, 1 et 3 de l'annonce (le 2 garde la carte), leur défilement, l'échelle
    /// du fond 3 autour de (128, 128) et les mélanges `[CRA][CONFIRMÉ EXP-073 : relevé
    /// map2d_o]`.
    pub fn registers(&self, map: Registers) -> Registers {
        let r = &self.regs;
        let front = u16::from(r.front);

        // `AffineScaleMatrices` puis `SetBg3AffineB(…, 0x80, 0x80, 0, 0)` : la matrice inverse
        // (`FX_Div` arrondi), le point de départ `(centre − m × centre) >> 4`.
        // L'échelle n'est posée qu'au chargement (n = 1) : 1,0 avant.
        let inv = (((1i64 << 44) / i64::from(r.scale.max(0x1000)) + 0x80000) >> 20) as i32;
        let start = ((0x80 << 12) - inv * 0x80) >> 4;
        let scroll = |step: i32| ((r.after - 2).max(0) * step) as u16 & 0x1FF;
        Registers {
            dispcnt: (map.dispcnt & !0x1F07) | 3 | u32::from(r.layers) << 8,
            bgcnt: [0x8084 | front, 0x8393, map.bgcnt[2], 0x421D & !front],
            hofs: [0, 0, map.hofs[2], 0],
            vofs: [scroll(0x10), scroll(8), map.vofs[2], 0],
            affine: [
                map.affine[0],
                Affine {
                    pa: (inv >> 4) as i16,
                    pb: 0,
                    pc: 0,
                    pd: (inv >> 4) as i16,
                    x: start,
                    y: start,
                },
            ],
            bldcnt: r.bldcnt,
            bldalpha: r.bldalpha,
            bldy: r.bldy,
            ..map
        }
    }

    /// `AdvBattleIntroFxDraw` : dans les cases 0 à 59, la cellule de fond (première page de la
    /// séquence 0), puis chaque particule vivante sur sa cellule, en sa place ; caractères
    /// `0x200` de plus, la priorité des particules augmentée de la leur.
    pub fn draw(&self, sparks: &[Spark], oam: &mut Oam) {
        oam.begin(0, OAM_COUNT);
        let shift = |oam: &mut Oam, from: usize, prio: u16| {
            let end = oam.next_free();
            for entry in &mut oam.entries[from..end] {
                let a2 = entry[2];
                let tile = ((a2 & 0x3FF) + FIRST_CHAR) & 0x3FF;
                let p = (((a2 >> 10) & 3) + prio) & 3;
                entry[2] = (a2 & !0x0FFF) | p << 10 | tile;
            }
        };
        if let Some(p) = self.band.as_ref().map(|b| b.placement) {
            if let Some(c) = self.art.cells.cells.get(usize::from(p.cell)) {
                oam.draw_cell(c, i32::from(p.x), i32::from(p.y));
            }
            shift(oam, 0, 0);
        }
        for s in sparks.iter().filter(|s| s.state != 0) {
            let from = oam.next_free();
            if let Some(c) = self.art.cells.cells.get(s.size.max(0) as usize) {
                oam.draw_cell(c, s.px, s.py);
            }
            shift(oam, from, u16::from(s.prio));
        }
        oam.finish();
    }

    /// `AnimCellStep(…, 2,0)` après l'envoi de l'OAM, à la fin du tour.
    pub fn tick(&mut self) {
        if let Some(band) = self.band.as_mut() {
            band.step(0x2000);
        }
    }
}
