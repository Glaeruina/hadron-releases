//! Les deux moteurs 2D de la DS (A et B), en logiciel : des registres et de la mémoire 2D, plus
//! l'image de la puce 3D pour le moteur A, jusqu'aux 256 × 192 pixels d'un écran `[DS]`.
//!
//! Image : chaque moteur est un imprimeur qui pose des calques transparents les uns sur les
//! autres, une ligne de l'écran à la fois. Il a jusqu'à quatre fonds (BG0 à BG3 : des
//! mosaïques de tuiles de 8 × 8, ou des images tournées et agrandies), des sprites (OBJ : des
//! petits dessins posés n'importe où), et, pour le moteur A, l'image 3D à la place de BG0.
//! Chaque calque a une priorité (0 devant, 3 derrière) ; derrière tout, la couleur de fond
//! (la couleur 0 de la palette). Des fenêtres (rectangles WIN0, WIN1, et la forme des sprites
//! « fenêtre ») disent quels calques se voient où. Pour chaque pixel, le moteur garde les
//! **deux** calques du dessus ; il peut alors les mélanger (transparence, réglée par `BLDCNT` et
//! `BLDALPHA`), ou éclaircir / assombrir celui du dessus (`BLDY`). Enfin la luminosité maître
//! (`MASTER_BRIGHT`) éclaircit ou assombrit tout l'écran.
//!
//! Couleurs : 6 bits par canal, comme dans melonDS : une couleur 15 bits de palette passe à 6
//! bits par `c << 1` (pas de `+ 1`, à la différence de la 3D) ; les mélanges se font en 6 bits ;
//! la sortie passe à 8 bits par `(c << 2) | (c >> 4)` `[DS][SOURCE melonDS]`, vu sur les
//! captures de BizHawk `[CRA][CONFIRMÉ EXP-040]` (palier A). Un pixel en cours de travail est
//! un mot de 32 bits : rouge bits 0 à 5, vert 8 à 13, bleu 16 à 21, et dans l'octet du haut les
//! « drapeaux » du calque qui l'a posé : `0x01 << n` pour le fond n, `0x10` un sprite normal,
//! `0x80` un sprite semi-transparent, `0xC0 | alpha` un sprite bitmap, `0x20` la couleur de
//! fond, `0x40 | alpha` (alpha 0 à 31) un pixel 3D.
//!
//! **Le mélange de la 3D** `[DS][SOURCE melonDS]` : un pixel 3D d'alpha > 0 se pose comme un
//! calque (un pixel d'alpha 0 n'est pas posé : on voit ce qui est derrière). S'il est au-dessus
//! et que le calque de dessous est une « seconde cible » de `BLDCNT` (bits 8 à 13), il est
//! **toujours** fondu avec lui selon son propre alpha, `(c3D · (a + 1) + c · (31 − a) + 16) / 32`
//! (alpha 31 : la 3D seule), quels que soient l'effet choisi dans `BLDCNT`, la première cible
//! (bit 0) et le bit « effets » des fenêtres. Sinon il suit la règle commune (première cible
//! = bit 0 de `BLDCNT`). Dans CRA, c'est ainsi que les bords anticrénelés et les polygones
//! translucides de la 3D se fondent dans le fond de l'arène (BG1, seconde cible : `BLDCNT` =
//! `0x0240`) `[CRA][CONFIRMÉ EXP-040]`.
//!
//! Le moment des choses, comme melonDS (copie de BizHawk 2.11.1) : les sprites d'une ligne se
//! préparent pendant la ligne précédente ; l'état des fenêtres (dedans ou dehors) se garde
//! d'une ligne à l'autre et d'une image à l'autre ; les fonds tournés avancent leur point de
//! départ d'une ligne à l'autre. On dessine une image entière avec des registres fixes (CRA
//! n'en écrit aucun pendant l'affichage, `[CRA][CONFIRMÉ EXP-040]`, palier A) ; l'état gardé
//! d'une image à l'autre (fenêtres) est pris comme si l'image précédente avait eu les mêmes
//! registres (sans effet pour les fenêtres de CRA, qui ne passent pas le bord de l'écran ;
//! vérifié : les juges des deux écrans en 2D, dont `day1_map_diagnostic`, identiques au jeu sur
//! 40 302 images de la carte, fenêtre animée comprise).
//!
//! Non imités : les modes d'affichage 2 (mémoire vidéo) et 3 (file d'attente) (écran noir ici),
//! la capture d'écran (`DISPCAPCNT`) ; CRA ne s'en sert pas en combat (relevé du palier A).
//!
//! Règles `[DS][SOURCE melonDS]` (rendu logiciel `GPU2D_Soft.cpp` et `GPU2D.cpp` de melonDS au
//! commit `c055ed51`, celui de BizHawk 2.11.1 : `DrawScanline`, `DrawScanline_BGOBJ`,
//! `DrawScanlineBGMode`, `DrawBG_3D`, `DrawBG_Text`, `DrawBG_Affine`, `DrawBG_Extended`,
//! `DrawBG_Large`, `DrawSprites`, `DrawSprite_Normal`, `DrawSprite_Rotscale`,
//! `InterleaveSprites`, `ApplySpriteMosaicX`, `ColorComposite`, `ColorBlend4`, `ColorBlend5`,
//! `ColorBrightnessUp` / `Down`, `CalculateWindowMask`, `CheckWindows`,
//! `UpdateMosaicCounters`, écritures des registres), écrites en nos mots ; sens des registres
//! `[DS][SOURCE GBATEK]`. ADR-0012 : code dérivé de melonDS.

use crate::render::{HEIGHT, Image, WIDTH};

/// Lequel des deux moteurs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    /// Le moteur A (registres `0x04000000`) : il a la 3D, plus de mémoire vidéo, et des bases
    /// de tuiles et de cartes dans `DISPCNT`.
    A,
    /// Le moteur B (registres `0x04001000`).
    B,
}

impl Unit {
    /// Le masque d'adresse de la mémoire des fonds (512 Kio pour A, 128 Kio pour B).
    fn bg_mask(self) -> u32 {
        match self {
            Unit::A => 0x7_FFFF,
            Unit::B => 0x1_FFFF,
        }
    }

    /// Le masque d'adresse de la mémoire des sprites (256 Kio pour A, 128 Kio pour B).
    fn obj_mask(self) -> u32 {
        match self {
            Unit::A => 0x3_FFFF,
            Unit::B => 0x1_FFFF,
        }
    }
}

/// Les paramètres d'un fond tourné (BG2 ou BG3) : la matrice `PA … PD` (8 bits de fraction) et
/// le point de départ `X`, `Y` (28 bits signés, 8 bits de fraction).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Affine {
    pub pa: i16,
    pub pb: i16,
    pub pc: i16,
    pub pd: i16,
    pub x: i32,
    pub y: i32,
}

/// Les registres d'un moteur, tels que melonDS les garde après leur écriture.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Registers {
    /// `DISPCNT` (32 bits). Pour B, les bits que B n'a pas sont effacés (masque `0xC0B1FFF7` de
    /// melonDS).
    pub dispcnt: u32,
    /// `BG0CNT` à `BG3CNT`.
    pub bgcnt: [u16; 4],
    /// `BGxHOFS`, `BGxVOFS` (gardés sur 16 bits comme melonDS ; seuls 9 bits servent).
    pub hofs: [u16; 4],
    pub vofs: [u16; 4],
    /// BG2 et BG3 tournés.
    pub affine: [Affine; 2],
    /// `WIN0H`, `WIN1H` (x1 bits 8 à 15, x2 bits 0 à 7), `WIN0V`, `WIN1V` (y1, y2).
    pub win_h: [u16; 2],
    pub win_v: [u16; 2],
    /// `WININ` (WIN0 bits 0 à 5, WIN1 bits 8 à 13), `WINOUT` (dehors 0 à 5, fenêtre des
    /// sprites 8 à 13). Bit n = fond n visible, bit 4 = sprites, bit 5 = effets.
    pub winin: u16,
    pub winout: u16,
    /// `MOSAIC` : fonds (largeur bits 0 à 3, hauteur 4 à 7), sprites (8 à 11, 12 à 15), en
    /// pixels moins 1.
    pub mosaic: u16,
    /// `BLDCNT` (14 bits) : premières cibles bits 0 à 5, effet bits 6 et 7 (0 aucun, 1 mélange,
    /// 2 éclaircir, 3 assombrir), secondes cibles bits 8 à 13.
    pub bldcnt: u16,
    /// `BLDALPHA` : EVA bits 0 à 4, EVB bits 8 à 12 (sur 16, bornés à 16).
    pub bldalpha: u16,
    /// `BLDY` : EVY bits 0 à 4 (borné à 16).
    pub bldy: u16,
    /// `MASTER_BRIGHT` : facteur bits 0 à 4 (borné à 16), sens bits 14 et 15 (1 éclaircir,
    /// 2 assombrir).
    pub master_bright: u16,
}

impl Registers {
    /// Les registres lus dans un bloc de `0x70` octets (adresses `0x04000000` + 0 à `0x6F`
    /// pour A, `0x04001000` + … pour B, petit-boutiste), avec les règles d'écriture de melonDS
    /// (masques, signe des points de départ des fonds tournés). Un bloc plus court lit 0.
    pub fn from_bytes(unit: Unit, bytes: &[u8]) -> Self {
        let h16 = |o: usize| half(bytes, o);
        let word = |o: usize| u32::from(h16(o)) | (u32::from(h16(o + 2)) << 16);
        // Le point de départ : 28 bits, le bit 27 recopié au-dessus (le signe).
        let reference = |o: usize| ((word(o) << 4) as i32) >> 4;
        let affine = |o: usize| Affine {
            pa: h16(o) as i16,
            pb: h16(o + 2) as i16,
            pc: h16(o + 4) as i16,
            pd: h16(o + 6) as i16,
            x: reference(o + 8),
            y: reference(o + 12),
        };
        let mut dispcnt = word(0);
        if unit == Unit::B {
            dispcnt &= 0xC0B1_FFF7;
        }
        Self {
            dispcnt,
            bgcnt: [h16(0x08), h16(0x0A), h16(0x0C), h16(0x0E)],
            hofs: [h16(0x10), h16(0x14), h16(0x18), h16(0x1C)],
            vofs: [h16(0x12), h16(0x16), h16(0x1A), h16(0x1E)],
            affine: [affine(0x20), affine(0x30)],
            win_h: [h16(0x40), h16(0x42)],
            win_v: [h16(0x44), h16(0x46)],
            winin: h16(0x48),
            winout: h16(0x4A),
            mosaic: h16(0x4C),
            bldcnt: h16(0x50) & 0x3FFF,
            bldalpha: h16(0x52) & 0x1F1F,
            bldy: h16(0x54),
            master_bright: h16(0x6C),
        }
    }

    /// EVA, EVB et EVY, bornés à 16 (comme à l'écriture dans melonDS).
    fn factors(&self) -> (u32, u32, u32) {
        let clamp = |v: u16| u32::from(v & 0x1F).min(16);
        (
            clamp(self.bldalpha),
            clamp(self.bldalpha >> 8),
            clamp(self.bldy),
        )
    }
}

/// La mémoire 2D d'un moteur, telle qu'il la voit. Une adresse au-delà d'une tranche lit 0
/// (banque non attribuée).
#[derive(Clone, Copy, Debug)]
pub struct Memory<'a> {
    /// Sa palette standard : 256 couleurs des fonds puis 256 des sprites (1 Kio ; `0x05000000`
    /// pour A, `0x05000400` pour B).
    pub palette: &'a [u8],
    /// Son OAM (1 Kio : 128 sprites de 8 octets, les paramètres de rotation entrelacés).
    pub oam: &'a [u8],
    /// La mémoire des fonds depuis `0x06000000` (A) ou `0x06200000` (B).
    pub bg_vram: &'a [u8],
    /// La mémoire des sprites depuis `0x06400000` (A) ou `0x06600000` (B).
    pub obj_vram: &'a [u8],
    /// Les palettes étendues des fonds : 4 emplacements de 16 palettes de 256 couleurs (32 Kio).
    pub bg_ext_palettes: &'a [u8],
    /// Les palettes étendues des sprites : 16 palettes de 256 couleurs (8 Kio).
    pub obj_ext_palettes: &'a [u8],
}

/// Un octet d'une tranche, 0 au-delà.
fn byte(mem: &[u8], i: usize) -> u8 {
    mem.get(i).copied().unwrap_or(0)
}

/// Un demi-mot (16 bits, petit-boutiste) d'une tranche, 0 au-delà.
fn half(mem: &[u8], i: usize) -> u16 {
    u16::from_le_bytes([byte(mem, i), byte(mem, i + 1)])
}

/// Une couleur 15 bits passée à 6 bits par canal (`c << 1`), avec les drapeaux `flag` dans
/// l'octet du haut (`DrawPixel_Normal`).
fn pixel6(color: u16, flag: u32) -> u32 {
    let c = u32::from(color);
    let r = (c & 0x001F) << 1;
    let g = (c & 0x03E0) >> 4;
    let b = (c & 0x7C00) >> 9;
    r | (g << 8) | (b << 16) | flag
}

/// Le mélange de deux couleurs par EVA et EVB (sur 16), arrondi, borné à 63 (`ColorBlend4`).
fn blend4(val1: u32, val2: u32, eva: u32, evb: u32) -> u32 {
    let r = ((val1 & 0x3F) * eva + (val2 & 0x3F) * evb + 0x8) >> 4;
    let g = (((val1 & 0x3F00) * eva + (val2 & 0x3F00) * evb + 0x800) >> 4) & 0x7F00;
    let b = (((val1 & 0x3F_0000) * eva + (val2 & 0x3F_0000) * evb + 0x8_0000) >> 4) & 0x7F_0000;
    r.min(0x3F) | g.min(0x3F00) | b.min(0x3F_0000) | 0xFF00_0000
}

/// Le mélange d'un pixel 3D `val1` sur `val2` selon l'alpha 3D (bits 24 à 28 de `val1`, sur
/// 32 après `+ 1`), arrondi, borné à 63 ; alpha 31 rend la 3D seule (`ColorBlend5`).
pub fn blend5(val1: u32, val2: u32) -> u32 {
    let eva = ((val1 >> 24) & 0x1F) + 1;
    let evb = 32 - eva;
    if eva == 32 {
        return val1;
    }
    let r = ((val1 & 0x3F) * eva + (val2 & 0x3F) * evb + 0x10) >> 5;
    let g = (((val1 & 0x3F00) * eva + (val2 & 0x3F00) * evb + 0x1000) >> 5) & 0x7F00;
    let b = (((val1 & 0x3F_0000) * eva + (val2 & 0x3F_0000) * evb + 0x10_0000) >> 5) & 0x7F_0000;
    r.min(0x3F) | g.min(0x3F00) | b.min(0x3F_0000) | 0xFF00_0000
}

/// Éclaircir vers le blanc de `factor` / 16, avec l'arrondi `bias` (`ColorBrightnessUp`).
/// Rouge et bleu sont calculés ensemble dans un seul mot, comme melonDS.
fn brightness_up(val: u32, factor: u32, bias: u32) -> u32 {
    let rb = val & 0x3F_003F;
    let g = val & 0x3F00;
    let rb = rb + ((((0x3F_003F - rb) * factor + bias * 0x01_0001) >> 4) & 0x3F_003F);
    let g = g + ((((0x3F00 - g) * factor + bias * 0x100) >> 4) & 0x3F00);
    rb | g | 0xFF00_0000
}

/// La luminosité maître `bright` (`MASTER_BRIGHT` : facteur bits 0 à 4 borné à 16, sens bits 14
/// et 15) appliquée au pixel `val` (6 bits par canal).
pub fn master_brightness(val: u32, bright: u16) -> u32 {
    let bright = u32::from(bright);
    let factor = (bright & 0x1F).min(16);
    match bright >> 14 {
        1 => brightness_up(val, factor, 0),
        2 => brightness_down(val, factor, 0xF),
        _ => val,
    }
}

/// Assombrir vers le noir de `factor` / 16, avec l'arrondi `bias` (`ColorBrightnessDown`).
fn brightness_down(val: u32, factor: u32, bias: u32) -> u32 {
    let rb = val & 0x3F_003F;
    let g = val & 0x3F00;
    let rb = rb - (((rb * factor + bias * 0x01_0001) >> 4) & 0x3F_003F);
    let g = g - (((g * factor + bias * 0x100) >> 4) & 0x3F00);
    rb | g | 0xFF00_0000
}

/// Largeur et hauteur d'un sprite, par `forme | taille << 2` (attributs 0 et 1).
const SPRITE_WIDTH: [u32; 16] = [8, 16, 8, 8, 16, 32, 8, 8, 32, 32, 16, 8, 64, 64, 32, 8];
const SPRITE_HEIGHT: [u32; 16] = [8, 8, 16, 8, 16, 8, 32, 8, 32, 16, 32, 8, 64, 32, 64, 8];

/// L'écran fini : 256 × 192 pixels, 6 bits par canal (rouge bits 0 à 5, vert 8 à 13, bleu 16
/// à 21), avant le passage à 8 bits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Screen {
    pub pixels: Vec<u32>,
}

impl Screen {
    /// L'écran en RGBA de 8 bits par canal, comme les captures de BizHawk : chaque canal de 6
    /// bits devient `(c << 2) | (c >> 4)`.
    pub fn to_rgba8(&self) -> Vec<u8> {
        let eight = |c: u32| (((c & 0x3F) << 2) | ((c & 0x3F) >> 4)) as u8;
        self.pixels
            .iter()
            .flat_map(|&p| [eight(p), eight(p >> 8), eight(p >> 16), 255])
            .collect()
    }
}

/// Ce que le moteur dessine : lequel, ses registres, sa mémoire, et (moteur A) l'image 3D.
#[derive(Clone, Copy, Debug)]
pub struct Engine<'a> {
    pub unit: Unit,
    /// Le moteur est allumé (`POWCNT1` : bit 1 pour A, 9 pour B). Un moteur B éteint montre
    /// un écran blanc ; un moteur A éteint dessine quand même (melonDS : seules ses écritures
    /// de registres sont ignorées).
    pub enabled: bool,
    pub registers: Registers,
    pub memory: Memory<'a>,
    /// L'image de la puce 3D (BG0 du moteur A si le bit 3 de `DISPCNT` est mis) ; sans image,
    /// la 3D est transparente.
    pub layer3d: Option<&'a Image>,
}

/// La dernière composition d'un écran (A ou B) sur ce fil : ses entrées, copiées, et son
/// résultat.
///
/// Image : un cuisinier qui garde sous une cloche le dernier plat servi ; si la commande
/// suivante est exactement la même, il sert une copie au lieu de recuisiner. La composition ne
/// dépend que de ses entrées (registres, mémoire vidéo, image 3D) : la copie est l'écran que
/// le calcul aurait rendu. Dans un menu, une image sur deux environ ne change rien (mesuré
/// sur trois juges le 2026-12-12 : 28 400 compositions sur 58 000).
#[derive(Default)]
struct Last {
    enabled: bool,
    registers: Registers,
    /// Les six mémoires, dans l'ordre de [`Last::memory`].
    memory: [Vec<u8>; 6],
    layer3d: Option<Vec<u32>>,
    /// L'écran rendu ; `None` avant la première composition.
    screen: Option<Screen>,
}

impl Last {
    /// Les mémoires d'un moteur, dans un ordre fixe.
    fn memory<'a>(engine: &Engine<'a>) -> [&'a [u8]; 6] {
        let m = &engine.memory;
        [
            m.palette,
            m.oam,
            m.bg_vram,
            m.obj_vram,
            m.bg_ext_palettes,
            m.obj_ext_palettes,
        ]
    }

    /// L'écran gardé, si `engine` a exactement les entrées de la composition gardée.
    fn screen_for(&self, engine: &Engine) -> Option<Screen> {
        let same = self.enabled == engine.enabled
            && self.registers == engine.registers
            && self.layer3d.as_deref() == engine.layer3d.map(|i| &i.pixels[..])
            && self
                .memory
                .iter()
                .zip(Self::memory(engine))
                .all(|(kept, now)| kept[..] == *now);
        if same { self.screen.clone() } else { None }
    }

    /// Garde les entrées de `engine` et l'écran qu'elles ont donné (les tampons réutilisés).
    fn store(&mut self, engine: &Engine, screen: &Screen) {
        self.enabled = engine.enabled;
        self.registers = engine.registers;
        for (kept, now) in self.memory.iter_mut().zip(Self::memory(engine)) {
            kept.clear();
            kept.extend_from_slice(now);
        }
        match (&mut self.layer3d, engine.layer3d) {
            (Some(kept), Some(now)) => {
                kept.clear();
                kept.extend_from_slice(&now.pixels);
            }
            (kept, now) => *kept = now.map(|i| i.pixels.clone()),
        }
        match &mut self.screen {
            Some(kept) => kept.pixels.clone_from(&screen.pixels),
            kept => *kept = Some(screen.clone()),
        }
    }
}

thread_local! {
    /// La dernière composition de chaque écran (A, B), propre à chaque fil : les tests qui
    /// rejouent plusieurs films en parallèle ne se mêlent pas.
    static LAST: std::cell::RefCell<[Last; 2]> = std::cell::RefCell::default();
}

impl Engine<'_> {
    /// Dessine l'image entière (voir [`Self::compose`]) ; les mêmes entrées que la composition
    /// précédente du même écran sur ce fil rendent son écran, sans le recomposer ([`Last`]).
    pub fn draw(&self) -> Screen {
        crate::zone!("composition 2D");
        let unit = usize::from(self.unit == Unit::B);
        if let Some(screen) = LAST.with_borrow(|last| last[unit].screen_for(self)) {
            return screen;
        }
        let screen = self.compose();
        LAST.with_borrow_mut(|last| last[unit].store(self, &screen));
        screen
    }

    /// Dessine l'image entière, ligne par ligne, dans l'ordre de melonDS.
    fn compose(&self) -> Screen {
        crate::zone!("2D : composition calculée");
        let mut frame = Frame::new(self);
        // L'état des fenêtres laissé par l'image précédente, supposée faite avec les mêmes
        // registres : on rejoue une image « à blanc » (lignes 0 à 262 pour le haut et le bas,
        // lignes 0 à 191 pour la gauche et la droite) (même vérification que plus haut).
        let drawn = self.registers.dispcnt & 0x80 == 0 && (self.unit == Unit::A || self.enabled);
        {
            crate::zone!("2D : fenêtres à blanc");
            for vcount in 0..263 {
                frame.check_windows(vcount);
                if vcount < 192 && drawn && self.registers.dispcnt & 0xE000 != 0 {
                    frame.scan_windows();
                }
            }
        }
        let mut out = vec![0u32; WIDTH * HEIGHT];
        // VCOUNT 262 de l'image précédente : les sprites de la ligne 0. Puis la fin du VBlank
        // (ligne 0) : points de départ des fonds tournés et mosaïque des fonds remis.
        frame.draw_sprites(0);
        frame.vblank_end();
        for line in 0..HEIGHT as u32 {
            frame.check_windows(line);
            let row = &mut out[line as usize * WIDTH..][..WIDTH];
            frame.draw_scanline(line, row);
            if line < 191 {
                frame.draw_sprites(line + 1);
            }
        }
        Screen { pixels: out }
    }
}

/// L'état du moteur pendant une image : tampons de ligne et compteurs que melonDS garde d'une
/// ligne à l'autre.
struct Frame<'e, 'a> {
    engine: &'e Engine<'a>,
    /// Les deux calques du dessus de chaque pixel : `[0..256]` celui du dessus, `[256..512]`
    /// celui de dessous (`BGOBJLine`). Le second n'est pas effacé d'une ligne à l'autre, comme
    /// dans melonDS.
    line: [u32; 512],
    /// La ligne 3D en cours (alpha 0 = rien).
    line3d: [u32; WIDTH],
    /// Pour chaque pixel, les calques visibles selon les fenêtres (bits 0 à 5).
    window_mask: [u8; WIDTH],
    /// Les sprites de la ligne : couleur (bits 0 à 15 : n° de couleur, bit 12 = palette
    /// standard, bit 15 = couleur directe), priorité (16, 17), pixel présent (18), mosaïque
    /// (20), drapeaux de calque (24 à 31) (`OBJLine`).
    obj_line: [u32; WIDTH],
    /// La forme des sprites « fenêtre » sur la ligne.
    obj_window: [u8; WIDTH],
    /// Nombre de sprites sur la ligne.
    sprites: u32,
    /// Dedans ou dehors de WIN0 et WIN1 : bit 0 = entre le haut et le bas, bit 1 = entre la
    /// gauche et la droite ; dedans si les deux.
    win_active: [u32; 2],
    /// Points de départ des fonds tournés pour la ligne en cours.
    affine_x: [i32; 2],
    affine_y: [i32; 2],
    /// Mosaïque verticale des fonds et des sprites.
    bg_mosaic_y: u32,
    bg_mosaic_y_max: u32,
    obj_mosaic_y: u32,
    obj_mosaic_y_count: u32,
}

impl<'e, 'a> Frame<'e, 'a> {
    fn new(engine: &'e Engine<'a>) -> Self {
        Self {
            engine,
            line: [0; 512],
            line3d: [0; WIDTH],
            window_mask: [0xFF; WIDTH],
            obj_line: [0; WIDTH],
            obj_window: [0; WIDTH],
            sprites: 0,
            win_active: [0; 2],
            affine_x: [0; 2],
            affine_y: [0; 2],
            bg_mosaic_y: 0,
            bg_mosaic_y_max: 0,
            obj_mosaic_y: 0,
            obj_mosaic_y_count: 0,
        }
    }

    fn regs(&self) -> &Registers {
        &self.engine.registers
    }

    fn mem(&self) -> &Memory<'a> {
        &self.engine.memory
    }

    /// Les tailles de mosaïque (`MOSAIC`) : fonds (x, y), sprites (x, y).
    fn mosaic_sizes(&self) -> [u32; 4] {
        let m = u32::from(self.regs().mosaic);
        [m & 0xF, (m >> 4) & 0xF, (m >> 8) & 0xF, (m >> 12) & 0xF]
    }

    /// Fin du VBlank (ligne 0) : points de départ des fonds tournés recopiés des registres,
    /// mosaïque des fonds remise à zéro (`Unit::VBlankEnd`).
    fn vblank_end(&mut self) {
        let affine = self.regs().affine;
        self.affine_x = affine.map(|a| a.x);
        self.affine_y = affine.map(|a| a.y);
        self.bg_mosaic_y = 0;
        self.bg_mosaic_y_max = self.mosaic_sizes()[1];
    }

    /// Au début de chaque ligne `vcount` (0 à 262, gardée sur 8 bits) : on entre dans une
    /// fenêtre à sa ligne du haut, on en sort à sa ligne du bas (le bas l'emporte)
    /// (`CheckWindows`).
    fn check_windows(&mut self, vcount: u32) {
        let line = vcount & 0xFF;
        for k in 0..2 {
            let v = u32::from(self.regs().win_v[k]);
            let (y1, y2) = (v >> 8, v & 0xFF);
            if line == y2 {
                self.win_active[k] &= !1;
            } else if line == y1 {
                self.win_active[k] |= 1;
            }
        }
    }

    /// Le passage de gauche à droite sur une ligne : on entre dans une fenêtre à sa colonne de
    /// gauche, on en sort à sa colonne de droite (la droite l'emporte) ; l'état se garde d'une
    /// ligne à l'autre. Rend, pour chaque fenêtre active, où elle couvre la ligne.
    fn scan_windows(&mut self) -> [[bool; WIDTH]; 2] {
        let mut inside = [[false; WIDTH]; 2];
        for k in [1, 0] {
            if self.regs().dispcnt & (1 << (13 + k)) == 0 {
                continue;
            }
            let h = u32::from(self.regs().win_h[k]);
            let (x1, x2) = (h >> 8, h & 0xFF);
            for (i, inside) in inside[k].iter_mut().enumerate() {
                let i = i as u32;
                if i == x2 {
                    self.win_active[k] &= !2;
                } else if i == x1 {
                    self.win_active[k] |= 2;
                }
                *inside = self.win_active[k] == 3;
            }
        }
        inside
    }

    /// Les calques visibles de chaque pixel de la ligne : dehors (`WINOUT` bas), puis la
    /// fenêtre des sprites, puis WIN1, puis WIN0 par-dessus (`CalculateWindowMask`).
    fn window_mask(&mut self) {
        crate::zone!("2D : masque des fenêtres");
        let (winin, winout) = (self.regs().winin, self.regs().winout);
        let dispcnt = self.regs().dispcnt;
        self.window_mask = [winout as u8; WIDTH];
        if dispcnt & (1 << 15) != 0 {
            for i in 0..WIDTH {
                if self.obj_window[i] != 0 {
                    self.window_mask[i] = (winout >> 8) as u8;
                }
            }
        }
        let inside = self.scan_windows();
        for (k, bits) in [(1, (winin >> 8) as u8), (0, winin as u8)] {
            if dispcnt & (1 << (13 + k)) == 0 {
                continue;
            }
            for (mask, &inside) in self.window_mask.iter_mut().zip(&inside[k]) {
                if inside {
                    *mask = bits;
                }
            }
        }
    }

    /// Une ligne de l'écran (`DrawScanline`), écrite dans `row` en 6 bits par canal.
    fn draw_scanline(&mut self, line: u32, row: &mut [u32]) {
        let engine = self.engine;
        let dispcnt = self.regs().dispcnt;
        // Un moteur B éteint : ligne blanche.
        if engine.unit == Unit::B && !engine.enabled {
            row.fill(0x3F3F3F);
            return;
        }
        // La ligne 3D, décalée par `BG0HOFS` (9 bits ; `GPU3D::GetLine`).
        if engine.unit == Unit::A {
            self.line3d = [0; WIDTH];
            if let Some(image) = engine.layer3d {
                let src = &image.pixels[line as usize * WIDTH..][..WIDTH];
                let xpos = usize::from(self.regs().hofs[0] & 0x1FF);
                if xpos & 0x100 != 0 {
                    // Décalage négatif : la ligne 3D commence plus loin à droite.
                    let start = 512 - xpos;
                    self.line3d[start..].copy_from_slice(&src[..WIDTH - start]);
                } else {
                    self.line3d[..WIDTH - xpos].copy_from_slice(&src[xpos..]);
                }
            }
        }
        let mode = (dispcnt >> 16) & if engine.unit == Unit::B { 1 } else { 3 };
        self.draw_bg_obj(line);
        self.update_mosaic_counters(line);
        match mode {
            1 => {
                for (o, &p) in row.iter_mut().zip(&self.line[..WIDTH]) {
                    *o = p;
                }
            }
            // Écran coupé : blanc.
            0 => row.fill(0x3F3F3F),
            // Mémoire vidéo, file d'attente : non imités (noir).
            _ => row.fill(0),
        }
        // La luminosité maître (sauf écran coupé).
        if mode != 0 {
            let bright = self.regs().master_bright;
            row.iter_mut()
                .for_each(|p| *p = master_brightness(*p, bright));
        }
        for p in row.iter_mut() {
            *p &= 0x3F_3F3F;
        }
    }

    /// Mosaïque verticale des sprites : le compteur avance à chaque ligne et, quand il atteint
    /// la hauteur de mosaïque, la ligne lue par les sprites saute à la suivante
    /// (`UpdateMosaicCounters`).
    fn update_mosaic_counters(&mut self, line: u32) {
        if self.obj_mosaic_y_count == self.mosaic_sizes()[3] {
            self.obj_mosaic_y_count = 0;
            self.obj_mosaic_y = line + 1;
        } else {
            self.obj_mosaic_y_count = (self.obj_mosaic_y_count + 1) & 0xF;
        }
    }

    /// Fonds et sprites d'une ligne, puis le mélange (`DrawScanline_BGOBJ`).
    fn draw_bg_obj(&mut self, line: u32) {
        let dispcnt = self.regs().dispcnt;
        // Écran forcé blanc (bit 7) : plus rien d'autre, même pas la mosaïque.
        if dispcnt & (1 << 7) != 0 {
            self.line[..WIDTH].fill(0xFF3F_3F3F);
            return;
        }
        // La couleur de fond : couleur 0 des fonds, drapeau 0x20 ; seul le calque du dessus
        // est rempli.
        let backdrop = pixel6(half(self.mem().palette, 0), 0x2000_0000);
        self.line[..WIDTH].fill(backdrop);
        if dispcnt & 0xE000 != 0 {
            self.window_mask();
        } else {
            self.window_mask = [0xFF; WIDTH];
        }
        self.apply_sprite_mosaic_x();
        {
            crate::zone!("2D : fonds");
            match dispcnt & 7 {
                6 => self.draw_mode6(line),
                7 => self.draw_mode7(line),
                mode => self.draw_mode(mode, line),
            }
        }
        // Les effets de couleur, pixel par pixel.
        crate::zone!("2D : mélange");
        for i in 0..WIDTH {
            self.line[i] = self.composite(i, self.line[i], self.line[256 + i]);
        }
        // Mosaïque verticale des fonds.
        if self.bg_mosaic_y >= self.bg_mosaic_y_max {
            self.bg_mosaic_y = 0;
            self.bg_mosaic_y_max = self.mosaic_sizes()[1];
        } else {
            self.bg_mosaic_y += 1;
        }
    }

    /// Le mélange d'un pixel (`ColorComposite`) : `val1` le calque du dessus, `val2` celui de
    /// dessous, drapeaux dans l'octet du haut.
    fn composite(&self, i: usize, val1: u32, val2: u32) -> u32 {
        let regs = self.regs();
        let blend_cnt = u32::from(regs.bldcnt);
        let (eva, evb, evy) = regs.factors();
        let mut flag1 = val1 >> 24;
        let flag2 = val2 >> 24;
        // Le calque de dessous, en bit de « seconde cible » de BLDCNT : sprite (bit 12), 3D =
        // BG0 (bit 8), fond n (bit 8 + n), couleur de fond (bit 13).
        let target2 = if flag2 & 0x80 != 0 {
            0x1000
        } else if flag2 & 0x40 != 0 {
            0x0100
        } else {
            flag2 << 8
        };
        let effect;
        let (mut a, mut b) = (eva, evb);
        if flag1 & 0x80 != 0 && blend_cnt & target2 != 0 {
            // Sprite semi-transparent (ou bitmap, avec son propre alpha) sur une seconde
            // cible : toujours mélangé, même hors des fenêtres d'effets.
            effect = 1;
            if flag1 & 0x40 != 0 {
                a = flag1 & 0x1F;
                b = 16 - a;
            }
        } else if flag1 & 0x40 != 0 && blend_cnt & target2 != 0 {
            // Pixel 3D sur une seconde cible : mélangé selon l'alpha 3D.
            effect = 4;
        } else {
            // La règle commune : le calque du dessus doit être une première cible, et les
            // fenêtres autoriser les effets.
            if flag1 & 0x80 != 0 {
                flag1 = 0x10;
            } else if flag1 & 0x40 != 0 {
                flag1 = 0x01;
            }
            let mut e = 0;
            if blend_cnt & flag1 != 0 && self.window_mask[i] & 0x20 != 0 {
                e = (blend_cnt >> 6) & 3;
                if e == 1 && blend_cnt & target2 == 0 {
                    e = 0;
                }
            }
            effect = e;
        }
        match effect {
            1 => blend4(val1, val2, a, b),
            2 => brightness_up(val1, evy, 0x8),
            3 => brightness_down(val1, evy, 0x7),
            4 => blend5(val1, val2),
            _ => val1,
        }
    }

    /// Pose un pixel de couleur 15 bits sur la ligne : l'ancien calque du dessus descend
    /// (`DrawPixel_Normal`).
    fn put(&mut self, i: usize, color: u16, flag: u32) {
        self.line[256 + i] = self.line[i];
        self.line[i] = pixel6(color, flag);
    }

    /// Le fond n doit-il être dessiné avec la mosaïque ? (bit 6 de `BGxCNT` et largeur > 0)
    fn mosaic_bg(&self, n: usize) -> bool {
        self.regs().bgcnt[n] & 0x40 != 0 && self.mosaic_sizes()[0] > 0
    }

    /// Modes 0 à 5 : pour chaque priorité, de 3 (derrière) à 0 (devant) : BG3, BG2, BG1,
    /// BG0, puis les sprites de cette priorité (`DrawScanlineBGMode`).
    fn draw_mode(&mut self, mode: u32, line: u32) {
        let dispcnt = self.regs().dispcnt;
        for prio in (0..4).rev() {
            let prio_of = |f: &Self, n: usize| u32::from(f.regs().bgcnt[n] & 3);
            if prio_of(self, 3) == prio && dispcnt & 0x0800 != 0 {
                match mode {
                    3.. => self.draw_bg_extended(line, 3),
                    1.. => self.draw_bg_affine(line, 3),
                    _ => self.draw_bg_text(line, 3),
                }
            }
            if prio_of(self, 2) == prio && dispcnt & 0x0400 != 0 {
                match mode {
                    5 => self.draw_bg_extended(line, 2),
                    2 | 4 => self.draw_bg_affine(line, 2),
                    _ => self.draw_bg_text(line, 2),
                }
            }
            if prio_of(self, 1) == prio && dispcnt & 0x0200 != 0 {
                self.draw_bg_text(line, 1);
            }
            if prio_of(self, 0) == prio && dispcnt & 0x0100 != 0 {
                if self.engine.unit == Unit::A && dispcnt & 0x8 != 0 {
                    self.draw_bg_3d();
                } else {
                    self.draw_bg_text(line, 0);
                }
            }
            if dispcnt & 0x1000 != 0 && self.sprites != 0 {
                self.interleave_sprites(0x4_0000 | (prio << 16));
            }
        }
    }

    /// Mode 6 : BG2 « grand » bitmap, BG0 (3D seulement), sprites.
    fn draw_mode6(&mut self, line: u32) {
        let dispcnt = self.regs().dispcnt;
        for prio in (0..4).rev() {
            if u32::from(self.regs().bgcnt[2] & 3) == prio && dispcnt & 0x0400 != 0 {
                self.draw_bg_large(line);
            }
            if u32::from(self.regs().bgcnt[0] & 3) == prio
                && dispcnt & 0x0100 != 0
                && self.engine.unit == Unit::A
                && dispcnt & 0x8 != 0
            {
                self.draw_bg_3d();
            }
            if dispcnt & 0x1000 != 0 && self.sprites != 0 {
                self.interleave_sprites(0x4_0000 | (prio << 16));
            }
        }
    }

    /// Mode 7 (sans usage connu) : BG0 et BG1 texte seulement, comme melonDS.
    fn draw_mode7(&mut self, line: u32) {
        let dispcnt = self.regs().dispcnt;
        for prio in (0..4).rev() {
            if u32::from(self.regs().bgcnt[1] & 3) == prio && dispcnt & 0x0200 != 0 {
                self.draw_bg_text(line, 1);
            }
            if u32::from(self.regs().bgcnt[0] & 3) == prio && dispcnt & 0x0100 != 0 {
                if self.engine.unit == Unit::A && dispcnt & 0x8 != 0 {
                    self.draw_bg_3d();
                } else {
                    self.draw_bg_text(line, 0);
                }
            }
            if dispcnt & 0x1000 != 0 && self.sprites != 0 {
                self.interleave_sprites(0x4_0000 | (prio << 16));
            }
        }
    }

    /// La 3D comme calque BG0 : chaque pixel d'alpha > 0, là où les fenêtres montrent BG0,
    /// est posé tel quel, son alpha gardé dans les drapeaux (`0x40 | alpha`) (`DrawBG_3D`).
    fn draw_bg_3d(&mut self) {
        for i in 0..WIDTH {
            let c = self.line3d[i];
            if c >> 24 == 0 || self.window_mask[i] & 0x01 == 0 {
                continue;
            }
            self.line[256 + i] = self.line[i];
            self.line[i] = c | 0x4000_0000;
        }
    }

    /// Les adresses de départ des tuiles et de la carte d'un fond (`BGxCNT` ; plus les bases de
    /// `DISPCNT` pour le moteur A).
    fn bases(&self, bgcnt: u32) -> (u32, u32) {
        let tileset = (bgcnt & 0x003C) << 12;
        let tilemap = (bgcnt & 0x1F00) << 3;
        match self.engine.unit {
            Unit::B => (tileset, tilemap),
            Unit::A => {
                let d = self.regs().dispcnt;
                (
                    ((d & 0x0700_0000) >> 8) + tileset,
                    ((d & 0x3800_0000) >> 11) + tilemap,
                )
            }
        }
    }

    /// Une couleur des palettes de fond : standard (n° 0 à 255) ou étendue (`slot`, `pal`).
    fn bg_color(&self, ext: Option<(u32, u32)>, index: u32) -> u16 {
        match ext {
            None => half(self.mem().palette, 2 * index as usize),
            Some((slot, pal)) => half(
                self.mem().bg_ext_palettes,
                (slot * 0x2000 + pal * 0x200 + 2 * index) as usize,
            ),
        }
    }

    /// Un fond texte : carte de cases de 8 × 8, tuiles de 16 ou 256 couleurs, retournements,
    /// palettes étendues, défilement, mosaïque (`DrawBG_Text`).
    fn draw_bg_text(&mut self, line: u32, bgnum: usize) {
        let mosaic = self.mosaic_bg(bgnum);
        let regs = *self.regs();
        let bgcnt = u32::from(regs.bgcnt[bgnum]);
        let mask = self.engine.unit.bg_mask();
        let vram = self.mem().bg_vram;
        let mut xoff: u16 = regs.hofs[bgnum];
        let mut yoff: u16 = regs.vofs[bgnum].wrapping_add(line as u16);
        if bgcnt & 0x40 != 0 {
            // Mosaïque verticale : on relit la ligne du haut du bloc.
            yoff = yoff.wrapping_sub(self.bg_mosaic_y as u16);
        }
        let yoff = u32::from(yoff);
        // Un fond de 512 de large : la moitié droite est le bloc de carte suivant (2 Kio).
        let wide_x_mask = if bgcnt & 0x4000 != 0 { 0x100 } else { 0 };
        let extpal = regs.dispcnt & 0x4000_0000 != 0;
        // L'emplacement de palette étendue : BG0 et BG1 peuvent prendre ceux de BG2 et BG3.
        let slot = if bgnum < 2 && bgcnt & 0x2000 != 0 {
            2 + bgnum as u32
        } else {
            bgnum as u32
        };
        let (tileset, mut tilemap) = self.bases(bgcnt);
        // La rangée de cases de la ligne (et le bloc du bas pour un fond de 512 de haut).
        if bgcnt & 0x8000 != 0 {
            tilemap += (yoff & 0x1F8) << 3;
            if bgcnt & 0x4000 != 0 {
                tilemap += (yoff & 0x100) << 3;
            }
        } else {
            tilemap += (yoff & 0xF8) << 3;
        }
        let block = self.mosaic_sizes()[0] as usize + 1;
        let mosaic_x = |i: usize| (i % block) as u32;
        // La case de la carte sous la colonne x du fond.
        let entry = |xpos: u32| {
            let addr = (tilemap + ((xpos & 0xF8) >> 2) + ((xpos & wide_x_mask) << 3)) & mask;
            u32::from(half(vram, addr as usize))
        };
        let tile_row = |tile: u32| {
            if tile & 0x0800 != 0 {
                7 - (yoff & 7)
            } else {
                yoff & 7
            }
        };
        let deep = bgcnt & 0x80 != 0;
        // La case en cours : son entrée, sa palette, l'adresse de sa rangée de pixels.
        let load = |xpos: u32| {
            let tile = entry(xpos);
            if deep {
                let pal = if extpal {
                    Some((slot, tile >> 12))
                } else {
                    None
                };
                (
                    tile,
                    pal,
                    0,
                    tileset + ((tile & 0x3FF) << 6) + (tile_row(tile) << 3),
                )
            } else {
                (
                    tile,
                    None,
                    (tile & 0xF000) >> 8,
                    tileset + ((tile & 0x3FF) << 5) + (tile_row(tile) << 2),
                )
            }
        };
        let (mut tile, mut pal, mut pal_base, mut pixels) = (0, None, 0, 0);
        if xoff & 7 != 0 || mosaic {
            (tile, pal, pal_base, pixels) = load(u32::from(xoff));
        }
        let mut last_xpos = u32::from(xoff);
        for i in 0..WIDTH {
            let xpos = if mosaic {
                u32::from(xoff).wrapping_sub(mosaic_x(i))
            } else {
                u32::from(xoff)
            };
            if (!mosaic && xpos & 7 == 0) || (mosaic && (xpos >> 3) != (last_xpos >> 3)) {
                (tile, pal, pal_base, pixels) = load(xpos);
                last_xpos = xpos;
            }
            if self.window_mask[i] & (1 << bgnum) != 0 {
                let tile_x = if tile & 0x0400 != 0 {
                    7 - (xpos & 7)
                } else {
                    xpos & 7
                };
                let color = if deep {
                    u32::from(byte(vram, ((pixels + tile_x) & mask) as usize))
                } else {
                    let b = u32::from(byte(vram, ((pixels + (tile_x >> 1)) & mask) as usize));
                    if tile_x & 1 != 0 { b >> 4 } else { b & 0xF }
                };
                if color != 0 {
                    let c = self.bg_color(pal, pal_base + color);
                    self.put(i, c, 0x0100_0000 << bgnum);
                }
            }
            xoff = xoff.wrapping_add(1);
        }
    }

    /// Le décalage de mosaïque horizontale du pixel i (fonds) : 0 au début de chaque bloc.
    fn bg_mosaic_offset(&self, i: usize) -> i32 {
        (i % (self.mosaic_sizes()[0] as usize + 1)) as i32
    }

    /// Le point du fond tourné sous le pixel i de la ligne (mosaïque comprise), et le point de
    /// départ de la ligne.
    fn affine_point(&self, k: usize, mosaic: bool, i: usize, x: i32, y: i32) -> (i32, i32) {
        if mosaic {
            let a = self.regs().affine[k];
            let im = self.bg_mosaic_offset(i);
            (
                x.wrapping_sub(im.wrapping_mul(i32::from(a.pa))),
                y.wrapping_sub(im.wrapping_mul(i32::from(a.pc))),
            )
        } else {
            (x, y)
        }
    }

    /// Le point de départ d'un fond tourné pour la ligne, mosaïque verticale comprise.
    fn affine_start(&self, k: usize, bgcnt: u32) -> (i32, i32) {
        let a = self.regs().affine[k];
        let (mut x, mut y) = (self.affine_x[k], self.affine_y[k]);
        if bgcnt & 0x40 != 0 {
            let my = self.bg_mosaic_y as i32;
            x = x.wrapping_sub(my.wrapping_mul(i32::from(a.pb)));
            y = y.wrapping_sub(my.wrapping_mul(i32::from(a.pd)));
        }
        (x, y)
    }

    /// Le fond tourné avance d'une ligne : son point de départ prend `PB`, `PD`.
    fn affine_next_line(&mut self, k: usize) {
        let a = self.regs().affine[k];
        self.affine_x[k] = self.affine_x[k].wrapping_add(i32::from(a.pb));
        self.affine_y[k] = self.affine_y[k].wrapping_add(i32::from(a.pd));
    }

    /// Masque des coordonnées et largeur d'une rangée (en cases, puissance de 2) d'un fond
    /// tourné selon sa taille (bits 14 et 15 de `BGxCNT`).
    fn affine_size(bgcnt: u32) -> (u32, u32) {
        match bgcnt & 0xC000 {
            0x0000 => (0x0_7800, 7),
            0x4000 => (0x0_F800, 8),
            0x8000 => (0x1_F800, 9),
            _ => (0x3_F800, 10),
        }
    }

    /// Un fond tourné à cases de 8 bits, 256 couleurs (`DrawBG_Affine`).
    fn draw_bg_affine(&mut self, _line: u32, bgnum: usize) {
        let k = bgnum - 2;
        let mosaic = self.mosaic_bg(bgnum);
        let bgcnt = u32::from(self.regs().bgcnt[bgnum]);
        let (coord_mask, yshift) = Self::affine_size(bgcnt);
        // Bit 13 : le fond se répète ; sinon, hors du fond = transparent.
        let overflow = if bgcnt & 0x2000 != 0 {
            0
        } else {
            !(coord_mask | 0x7FF)
        };
        let a = self.regs().affine[k];
        let (mut x, mut y) = self.affine_start(k, bgcnt);
        let mask = self.engine.unit.bg_mask();
        let vram = self.mem().bg_vram;
        let (tileset, tilemap) = self.bases(bgcnt);
        let yshift = yshift - 3;
        for i in 0..WIDTH {
            if self.window_mask[i] & (1 << bgnum) != 0 {
                let (fx, fy) = self.affine_point(k, mosaic, i, x, y);
                if (fx | fy) as u32 & overflow == 0 {
                    let (ux, uy) = (fx as u32, fy as u32);
                    let at =
                        tilemap + (((uy & coord_mask) >> 11) << yshift) + ((ux & coord_mask) >> 11);
                    let tile = u32::from(byte(vram, (at & mask) as usize));
                    let (tx, ty) = ((fx >> 8) as u32 & 7, (fy >> 8) as u32 & 7);
                    let addr = (tileset + (tile << 6) + (ty << 3) + tx) & mask;
                    let color = u32::from(byte(vram, addr as usize));
                    if color != 0 {
                        let c = self.bg_color(None, color);
                        self.put(i, c, 0x0100_0000 << bgnum);
                    }
                }
            }
            x = x.wrapping_add(i32::from(a.pa));
            y = y.wrapping_add(i32::from(a.pc));
        }
        self.affine_next_line(k);
    }

    /// Un fond tourné « étendu » : cases de 16 bits (retournements, palettes étendues), ou
    /// image bitmap de 256 couleurs ou en couleurs directes (`DrawBG_Extended`).
    fn draw_bg_extended(&mut self, _line: u32, bgnum: usize) {
        let k = bgnum - 2;
        let mosaic = self.mosaic_bg(bgnum);
        let bgcnt = u32::from(self.regs().bgcnt[bgnum]);
        let a = self.regs().affine[k];
        let (mut x, mut y) = self.affine_start(k, bgcnt);
        let mask = self.engine.unit.bg_mask();
        let vram = self.mem().bg_vram;
        let extpal = self.regs().dispcnt & 0x4000_0000 != 0;
        if bgcnt & 0x80 != 0 {
            // Bitmap.
            let (xmask, ymask, yshift) = match bgcnt & 0xC000 {
                0x0000 => (0x0_7FFF, 0x0_7FFF, 7),
                0x4000 => (0x0_FFFF, 0x0_FFFF, 8),
                0x8000 => (0x1_FFFF, 0x0_FFFF, 9),
                _ => (0x1_FFFF, 0x1_FFFF, 9),
            };
            let (ofx, ofy) = if bgcnt & 0x2000 != 0 {
                (0, 0)
            } else {
                (!xmask, !ymask)
            };
            let base = (bgcnt & 0x1F00) << 6;
            let direct = bgcnt & 0x4 != 0;
            for i in 0..WIDTH {
                if self.window_mask[i] & (1 << bgnum) != 0 {
                    let (fx, fy) = self.affine_point(k, mosaic, i, x, y);
                    let (ux, uy) = (fx as u32, fy as u32);
                    if ux & ofx == 0 && uy & ofy == 0 {
                        let cell = (((uy & ymask) >> 8) << yshift) + ((ux & xmask) >> 8);
                        if direct {
                            let addr = (base + (cell << 1)) & mask;
                            let color = half(vram, addr as usize);
                            if color & 0x8000 != 0 {
                                self.put(i, color, 0x0100_0000 << bgnum);
                            }
                        } else {
                            let color = u32::from(byte(vram, ((base + cell) & mask) as usize));
                            if color != 0 {
                                let c = self.bg_color(None, color);
                                self.put(i, c, 0x0100_0000 << bgnum);
                            }
                        }
                    }
                }
                x = x.wrapping_add(i32::from(a.pa));
                y = y.wrapping_add(i32::from(a.pc));
            }
        } else {
            // Cases de 16 bits.
            let (coord_mask, yshift) = Self::affine_size(bgcnt);
            let overflow = if bgcnt & 0x2000 != 0 {
                0
            } else {
                !(coord_mask | 0x7FF)
            };
            let (tileset, tilemap) = self.bases(bgcnt);
            let yshift = yshift - 3;
            for i in 0..WIDTH {
                if self.window_mask[i] & (1 << bgnum) != 0 {
                    let (fx, fy) = self.affine_point(k, mosaic, i, x, y);
                    if (fx | fy) as u32 & overflow == 0 {
                        let (ux, uy) = (fx as u32, fy as u32);
                        let cell =
                            (((uy & coord_mask) >> 11) << yshift) + ((ux & coord_mask) >> 11);
                        let tile = u32::from(half(vram, ((tilemap + (cell << 1)) & mask) as usize));
                        let pal = if extpal {
                            Some((bgnum as u32, tile >> 12))
                        } else {
                            None
                        };
                        let mut tx = (fx >> 8) as u32 & 7;
                        let mut ty = (fy >> 8) as u32 & 7;
                        if tile & 0x0400 != 0 {
                            tx = 7 - tx;
                        }
                        if tile & 0x0800 != 0 {
                            ty = 7 - ty;
                        }
                        let addr = (tileset + ((tile & 0x3FF) << 6) + (ty << 3) + tx) & mask;
                        let color = u32::from(byte(vram, addr as usize));
                        if color != 0 {
                            let c = self.bg_color(pal, color);
                            self.put(i, c, 0x0100_0000 << bgnum);
                        }
                    }
                }
                x = x.wrapping_add(i32::from(a.pa));
                y = y.wrapping_add(i32::from(a.pc));
            }
        }
        self.affine_next_line(k);
    }

    /// Le grand bitmap de 256 couleurs du mode 6 (BG2 ; `DrawBG_Large`).
    fn draw_bg_large(&mut self, _line: u32) {
        let mosaic = self.mosaic_bg(2);
        let bgcnt = u32::from(self.regs().bgcnt[2]);
        let (xmask, ymask, yshift) = match bgcnt & 0xC000 {
            0x0000 => (0x1_FFFF, 0x3_FFFF, 9),
            0x4000 => (0x3_FFFF, 0x1_FFFF, 10),
            0x8000 => (0x1_FFFF, 0x0_FFFF, 9),
            _ => (0x1_FFFF, 0x1_FFFF, 9),
        };
        let (ofx, ofy) = if bgcnt & 0x2000 != 0 {
            (0, 0)
        } else {
            (!xmask, !ymask)
        };
        let a = self.regs().affine[0];
        let (mut x, mut y) = self.affine_start(0, bgcnt);
        let mask = self.engine.unit.bg_mask();
        let vram = self.mem().bg_vram;
        for i in 0..WIDTH {
            if self.window_mask[i] & (1 << 2) != 0 {
                let (fx, fy) = self.affine_point(0, mosaic, i, x, y);
                let (ux, uy) = (fx as u32, fy as u32);
                if ux & ofx == 0 && uy & ofy == 0 {
                    let addr = ((((uy & ymask) >> 8) << yshift) + ((ux & xmask) >> 8)) & mask;
                    let color = u32::from(byte(vram, addr as usize));
                    if color != 0 {
                        let c = self.bg_color(None, color);
                        self.put(i, c, 0x0100_0000 << 2);
                    }
                }
            }
            x = x.wrapping_add(i32::from(a.pa));
            y = y.wrapping_add(i32::from(a.pc));
        }
        self.affine_next_line(0);
    }

    /// Mosaïque horizontale des sprites, après leur dessin : dans un bloc, un pixel de sprite
    /// « mosaïque » reprend la couleur du premier (`ApplySpriteMosaicX`).
    fn apply_sprite_mosaic_x(&mut self) {
        let size = self.mosaic_sizes()[2] as usize;
        if size == 0 {
            return;
        }
        let mut last = self.obj_line[0];
        for i in 1..WIDTH {
            let current = self.obj_line[i];
            if last & current & 0x10_0000 == 0 || i % (size + 1) == 0 {
                last = current;
            } else {
                self.obj_line[i] = last;
            }
        }
    }

    /// Pose les pixels de sprites de priorité `prio` (bits 16 à 18 : priorité et « présent »),
    /// là où les fenêtres montrent les sprites (`InterleaveSprites`).
    fn interleave_sprites(&mut self, prio: u32) {
        let dispcnt = self.regs().dispcnt;
        let palette = self.mem().palette;
        let ext = self.mem().obj_ext_palettes;
        for i in 0..WIDTH {
            let pixel = self.obj_line[i];
            if pixel & 0x7_0000 != prio || self.window_mask[i] & 0x10 == 0 {
                continue;
            }
            let color = if pixel & 0x8000 != 0 {
                (pixel & 0x7FFF) as u16
            } else if dispcnt & 0x8000_0000 == 0 || pixel & 0x1000 != 0 {
                half(palette, 0x200 + 2 * (pixel & 0xFF) as usize)
            } else {
                half(ext, 2 * (pixel & 0xFFF) as usize)
            };
            self.put(i, color, pixel & 0xFF00_0000);
        }
    }

    /// Prépare les sprites de la ligne `line` : de la priorité 3 à 0, du sprite 127 au 0 (le
    /// dernier posé l'emporte : priorité 0, puis le plus petit numéro) (`DrawSprites`).
    fn draw_sprites(&mut self, line: u32) {
        crate::zone!("2D : sprites");
        if line == 0 {
            self.obj_mosaic_y = 0;
            self.obj_mosaic_y_count = 0;
        }
        self.sprites = 0;
        self.obj_line = [0; WIDTH];
        self.obj_window = [0; WIDTH];
        if self.regs().dispcnt & 0x1000 == 0 {
            return;
        }
        let oam = self.mem().oam;
        for prio in (0..4u16).rev() {
            for num in (0..128usize).rev() {
                let attr = [
                    half(oam, num * 8),
                    half(oam, num * 8 + 2),
                    half(oam, num * 8 + 4),
                ];
                if (attr[2] >> 10) & 3 != prio {
                    continue;
                }
                let window = (attr[0] >> 10) & 3 == 2;
                let sprite_line = if attr[0] & 0x1000 != 0 && !window {
                    self.obj_mosaic_y
                } else {
                    line
                };
                let size = usize::from((attr[0] >> 14) | ((attr[1] & 0xC000) >> 12));
                let (width, height) = (SPRITE_WIDTH[size], SPRITE_HEIGHT[size]);
                let top = u32::from(attr[0] & 0xFF);
                // x sur 9 bits signés.
                let xpos = ((u32::from(attr[1]) << 23) as i32) >> 23;
                if attr[0] & 0x0100 != 0 {
                    // Sprite tourné (zone doublée si bit 9).
                    let (mut bw, mut bh) = (width, height);
                    if attr[0] & 0x0200 != 0 {
                        bw <<= 1;
                        bh <<= 1;
                    }
                    if (line.wrapping_sub(top) & 0xFF) >= bh {
                        continue;
                    }
                    let ypos = (sprite_line.wrapping_sub(top) & 0xFF) as i32;
                    if xpos <= -(bw as i32) {
                        continue;
                    }
                    self.draw_sprite_rotscale(attr, window, [bw, bh, width, height], xpos, ypos);
                } else {
                    // Bit 9 sans rotation : sprite caché.
                    if attr[0] & 0x0200 != 0 {
                        continue;
                    }
                    if (line.wrapping_sub(top) & 0xFF) >= height {
                        continue;
                    }
                    let ypos = (sprite_line.wrapping_sub(top) & 0xFF) as i32;
                    if xpos <= -(width as i32) {
                        continue;
                    }
                    self.draw_sprite_normal(attr, window, width, height, xpos, ypos);
                }
                self.sprites += 1;
            }
        }
    }

    /// Écrit un pixel de sprite : couleur non nulle → pixel posé (ou forme de fenêtre) ; nulle
    /// → seulement le drapeau de mosaïque, si rien n'est encore là.
    fn sprite_pixel(&mut self, x: usize, color: u32, attr: u32, window: bool, opaque: bool) {
        if opaque {
            if window {
                self.obj_window[x] = 1;
            } else {
                self.obj_line[x] = color | attr;
            }
        } else if !window && self.obj_line[x] == 0 {
            self.obj_line[x] = attr & 0x18_0000;
        }
    }

    /// Un sprite sans rotation (`DrawSprite_Normal`) : `ypos` = sa rangée sur la ligne.
    fn draw_sprite_normal(
        &mut self,
        attr: [u16; 3],
        window: bool,
        width: u32,
        height: u32,
        xpos: i32,
        mut ypos: i32,
    ) {
        let [a0, a1, a2] = attr.map(u32::from);
        let dispcnt = self.regs().dispcnt;
        let mut pixel_attr = ((a2 & 0x0C00) << 6) | 0xC_0000;
        let tile = a2 & 0x3FF;
        let mode = if window { 0 } else { (a0 >> 10) & 3 };
        let wmask = width - 8;
        if a0 & 0x1000 != 0 && !window {
            pixel_attr |= 0x10_0000;
        }
        let mask = self.engine.unit.obj_mask();
        let vram = self.mem().obj_vram;
        if a1 & 0x2000 != 0 {
            ypos = height as i32 - 1 - ypos;
        }
        let ypos = ypos as u32;
        let (mut xoff, mut x, mut xend) = (0u32, xpos, width);
        if xpos >= 0 {
            if xpos as u32 + xend > 256 {
                xend = 256 - xpos as u32;
            }
        } else {
            xoff = xpos.unsigned_abs();
            x = 0;
        }
        let mut x = x as usize;
        let flip = a1 & 0x1000 != 0;
        if mode == 3 {
            // Sprite bitmap (couleurs directes) : alpha = bits 12 à 15 de l'attribut 2, + 1.
            let alpha = a2 >> 12;
            if alpha == 0 {
                return;
            }
            pixel_attr |= 0xC000_0000 | ((alpha + 1) << 24);
            let mut addr = if dispcnt & 0x40 != 0 {
                if dispcnt & 0x20 != 0 {
                    return; // réservé : rien
                }
                (tile << (7 + ((dispcnt >> 22) & 1))) + ypos * width * 2
            } else if dispcnt & 0x20 != 0 {
                ((tile & 0x1F) << 4) + ((tile & 0x3E0) << 7) + ypos * 256 * 2
            } else {
                ((tile & 0xF) << 4) + ((tile & 0x3F0) << 7) + ypos * 128 * 2
            };
            let stride: u32 = if flip {
                addr = addr.wrapping_add((width - 1) << 1).wrapping_sub(xoff << 1);
                (-2i32) as u32
            } else {
                addr += xoff << 1;
                2
            };
            while xoff < xend {
                let color = u32::from(half(vram, (addr & mask) as usize));
                addr = addr.wrapping_add(stride);
                self.sprite_pixel(x, color, pixel_attr, window, color & 0x8000 != 0);
                xoff += 1;
                x += 1;
            }
            return;
        }
        let deep = a0 & 0x2000 != 0;
        let mut addr = tile;
        if dispcnt & 0x10 != 0 {
            // Mappage 1D : n° de tuile × écart, puis les rangées de tuiles du sprite à la suite.
            addr <<= (dispcnt >> 20) & 3;
            addr += ((ypos >> 3) * (width >> 3)) << u32::from(deep);
        } else {
            // Mappage 2D : rangées de 32 tuiles.
            addr += (ypos >> 3) * 0x20;
        }
        pixel_attr |= if mode == 1 { 0x8000_0000 } else { 0x1000_0000 };
        if deep {
            // 256 couleurs : 8 octets par rangée de tuile, 64 par tuile.
            addr = (addr << 5) + ((ypos & 7) << 3);
            if !window {
                pixel_attr |= if dispcnt & 0x8000_0000 == 0 {
                    0x1000
                } else {
                    (a2 & 0xF000) >> 4
                };
            }
            let stride: u32 = if flip {
                addr = addr
                    .wrapping_add((((width - 1) & wmask) << 3) + ((width - 1) & 7))
                    .wrapping_sub(((xoff & wmask) << 3) + (xoff & 7));
                u32::MAX // −1
            } else {
                addr += ((xoff & wmask) << 3) + (xoff & 7);
                1
            };
            while xoff < xend {
                let color = u32::from(byte(vram, (addr & mask) as usize));
                addr = addr.wrapping_add(stride);
                self.sprite_pixel(x, color, pixel_attr, window, color != 0);
                xoff += 1;
                x += 1;
                if xoff & 7 == 0 {
                    // Fin d'une tuile : la suivante est 64 octets plus loin (8 déjà faits).
                    addr = addr.wrapping_add(56u32.wrapping_mul(stride));
                }
            }
        } else {
            // 16 couleurs : 4 octets par rangée, deux pixels par octet (gauche = bits bas).
            addr = (addr << 5) + ((ypos & 7) << 2);
            if !window {
                pixel_attr |= 0x1000 | ((a2 & 0xF000) >> 8);
            }
            if flip {
                addr = addr
                    .wrapping_add((((width - 1) & wmask) << 2) + (((width - 1) & 7) >> 1))
                    .wrapping_sub(((xoff & wmask) << 2) + ((xoff & 7) >> 1));
            } else {
                addr += ((xoff & wmask) << 2) + ((xoff & 7) >> 1);
            }
            while xoff < xend {
                let b = u32::from(byte(vram, (addr & mask) as usize));
                let color = if flip {
                    if xoff & 1 != 0 {
                        addr = addr.wrapping_sub(1);
                        b & 0xF
                    } else {
                        b >> 4
                    }
                } else if xoff & 1 != 0 {
                    addr = addr.wrapping_add(1);
                    b >> 4
                } else {
                    b & 0xF
                };
                self.sprite_pixel(x, color, pixel_attr, window, color != 0);
                xoff += 1;
                x += 1;
                if xoff & 7 == 0 {
                    addr = if flip {
                        addr.wrapping_sub(28)
                    } else {
                        addr.wrapping_add(28)
                    };
                }
            }
        }
    }

    /// Un sprite tourné et agrandi (`DrawSprite_Rotscale`) : `sizes` = largeur et hauteur de
    /// sa zone (doublée ou non), puis du dessin ; `ypos` = sa rangée dans la zone.
    fn draw_sprite_rotscale(
        &mut self,
        attr: [u16; 3],
        window: bool,
        sizes: [u32; 4],
        xpos: i32,
        ypos: i32,
    ) {
        let [a0, a1, a2] = attr.map(u32::from);
        let [mut bound_w, bound_h, width, height] = sizes;
        let dispcnt = self.regs().dispcnt;
        let oam = self.mem().oam;
        // Les quatre paramètres du groupe n : demi-mots 3, 7, 11, 15 du bloc de 32 octets n.
        let group = ((a1 >> 9) & 0x1F) as usize;
        let param = |k: usize| i32::from(half(oam, group * 32 + 6 + k * 8) as i16);
        let (rot_a, rot_b, rot_c, rot_d) = (param(0), param(1), param(2), param(3));
        let mut pixel_attr = ((a2 & 0x0C00) << 6) | 0xC_0000;
        let tile = a2 & 0x3FF;
        let mode = if window { 0 } else { (a0 >> 10) & 3 };
        let mask = self.engine.unit.obj_mask();
        let vram = self.mem().obj_vram;
        let center_x = (bound_w >> 1) as i32;
        let center_y = (bound_h >> 1) as i32;
        if a0 & 0x1000 != 0 && !window {
            pixel_attr |= 0x10_0000;
        }
        let (mut xoff, mut x) = (0u32, xpos);
        if xpos >= 0 {
            if xpos as u32 + bound_w > 256 {
                bound_w = 256 - xpos as u32;
            }
        } else {
            xoff = xpos.unsigned_abs();
            x = 0;
        }
        let mut x = x as usize;
        // Le point du dessin sous le premier pixel (8 bits de fraction), depuis le centre.
        let mut rot_x = (xoff as i32 - center_x)
            .wrapping_mul(rot_a)
            .wrapping_add((ypos - center_y).wrapping_mul(rot_b))
            .wrapping_add((width << 7) as i32);
        let mut rot_y = (xoff as i32 - center_x)
            .wrapping_mul(rot_c)
            .wrapping_add((ypos - center_y).wrapping_mul(rot_d))
            .wrapping_add((height << 7) as i32);
        let (width, height) = (width << 8, height << 8);
        if mode == 3 {
            let alpha = a2 >> 12;
            if alpha == 0 {
                return;
            }
            pixel_attr |= 0xC000_0000 | ((alpha + 1) << 24);
            let (addr, ytile) = if dispcnt & 0x40 != 0 {
                if dispcnt & 0x20 != 0 {
                    return;
                }
                (tile << (7 + ((dispcnt >> 22) & 1)), (width >> 8) * 2)
            } else if dispcnt & 0x20 != 0 {
                (((tile & 0x1F) << 4) + ((tile & 0x3E0) << 7), 256 * 2)
            } else {
                (((tile & 0xF) << 4) + ((tile & 0x3F0) << 7), 128 * 2)
            };
            while xoff < bound_w {
                let (ux, uy) = (rot_x as u32, rot_y as u32);
                if ux < width && uy < height {
                    let at = (addr + (uy >> 8) * ytile + ((ux >> 8) << 1)) & mask;
                    let color = u32::from(half(vram, at as usize));
                    self.sprite_pixel(x, color, pixel_attr, window, color & 0x8000 != 0);
                }
                rot_x = rot_x.wrapping_add(rot_a);
                rot_y = rot_y.wrapping_add(rot_c);
                xoff += 1;
                x += 1;
            }
            return;
        }
        let deep = a0 & 0x2000 != 0;
        let (mut addr, mut ytile) = (tile, 0x20);
        if dispcnt & 0x10 != 0 {
            addr <<= (dispcnt >> 20) & 3;
            ytile = (width >> 11) << u32::from(deep);
        }
        pixel_attr |= if mode == 1 { 0x8000_0000 } else { 0x1000_0000 };
        let (addr, ytile) = (addr << 5, ytile << 5);
        if deep && !window {
            pixel_attr |= if dispcnt & 0x8000_0000 == 0 {
                0x1000
            } else {
                (a2 & 0xF000) >> 4
            };
        } else if !deep && !window {
            pixel_attr |= 0x1000 | ((a2 & 0xF000) >> 8);
        }
        while xoff < bound_w {
            let (ux, uy) = (rot_x as u32, rot_y as u32);
            if ux < width && uy < height {
                let color = if deep {
                    let at = addr
                        + (uy >> 11) * ytile
                        + ((uy & 0x700) >> 5)
                        + (ux >> 11) * 64
                        + ((ux & 0x700) >> 8);
                    u32::from(byte(vram, (at & mask) as usize))
                } else {
                    let at = addr
                        + (uy >> 11) * ytile
                        + ((uy & 0x700) >> 6)
                        + (ux >> 11) * 32
                        + ((ux & 0x700) >> 9);
                    let b = u32::from(byte(vram, (at & mask) as usize));
                    if ux & 0x100 != 0 { b >> 4 } else { b & 0xF }
                };
                self.sprite_pixel(x, color, pixel_attr, window, color != 0);
            }
            rot_x = rot_x.wrapping_add(rot_a);
            rot_y = rot_y.wrapping_add(rot_c);
            xoff += 1;
            x += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Un moteur B minimal : 1 Kio de palette, le reste vide.
    fn engine<'a>(registers: Registers, memory: Memory<'a>) -> Engine<'a> {
        Engine {
            unit: Unit::B,
            enabled: true,
            registers,
            memory,
            layer3d: None,
        }
    }

    #[test]
    fn blends_round_like_melonds() {
        // 3D d'alpha 15 (sur 32 : 16) : la moitié de chaque couleur, arrondie.
        let top = 0x4F00_003F; // rouge 63, alpha 15
        assert_eq!(blend5(top, 0x0000_0001) & 0x3F_3F3F, 32);
        // Alpha 31 : la 3D seule (drapeaux gardés).
        assert_eq!(blend5(0x5F00_0010, 0x3F), 0x5F00_0010);
        // EVA 8, EVB 8 : (63 · 8 + 1 · 8 + 8) / 16 = 32.
        assert_eq!(blend4(0x3F, 0x01, 8, 8) & 0x3F, 32);
        // Éclaircir de 16 / 16 : blanc.
        assert_eq!(brightness_up(0, 16, 0) & 0x3F_3F3F, 0x3F_3F3F);
        assert_eq!(brightness_down(0x3F_3F3F, 16, 0xF) & 0x3F_3F3F, 0);
    }

    /// La mémoire de la composition : les mêmes entrées rendent le même écran ; une couleur
    /// changée est recomposée ; revenir aux premières entrées aussi (une seule composition
    /// gardée).
    #[test]
    fn the_same_inputs_give_the_same_screen() {
        let mut red = vec![0u8; 0x400];
        red[0] = 0x1F;
        let mut blue = red.clone();
        blue[1] = 0x7C;
        let registers = Registers {
            dispcnt: 0x0001_0000,
            ..Registers::default()
        };
        let draw = |palette: &[u8]| {
            let memory = Memory {
                palette,
                oam: &[],
                bg_vram: &[],
                obj_vram: &[],
                bg_ext_palettes: &[],
                obj_ext_palettes: &[],
            };
            let screen = engine(registers, memory).draw();
            assert_eq!(
                screen,
                engine(registers, memory).compose(),
                "comme le calcul"
            );
            screen.pixels[0]
        };
        assert_eq!(draw(&red), 62);
        assert_eq!(draw(&red), 62, "gardée");
        assert_eq!(draw(&blue), 62 | (62 << 16), "une couleur changée");
        assert_eq!(draw(&red), 62, "revenue");
    }

    #[test]
    fn backdrop_fills_an_empty_screen() {
        let mut palette = vec![0u8; 0x400];
        palette[0] = 0x1F; // rouge 31
        let memory = Memory {
            palette: &palette,
            oam: &[],
            bg_vram: &[],
            obj_vram: &[],
            bg_ext_palettes: &[],
            obj_ext_palettes: &[],
        };
        let registers = Registers {
            dispcnt: 0x0001_0000,
            ..Registers::default()
        };
        let screen = engine(registers, memory).draw();
        assert!(screen.pixels.iter().all(|&p| p == 62));
        assert_eq!(screen.to_rgba8()[..4], [251, 0, 0, 255]);
    }

    #[test]
    fn text_tile_and_window() {
        // BG0 : 16 couleurs, carte à 0x800, tuiles à 0 ; tuile 1 pleine de la couleur 1.
        let mut vram = vec![0u8; 0x1000];
        vram[32..64].fill(0x11);
        for e in 0..32 * 32 {
            vram[0x800 + 2 * e] = 1;
        }
        let mut palette = vec![0u8; 0x400];
        palette[2] = 0x00;
        palette[3] = 0x7C; // couleur 1 : bleu 31
        let memory = Memory {
            palette: &palette,
            oam: &[],
            bg_vram: &vram,
            obj_vram: &[],
            bg_ext_palettes: &[],
            obj_ext_palettes: &[],
        };
        // WIN0 de x 10 à 20, toutes les lignes ; BG0 seulement dedans.
        let registers = Registers {
            dispcnt: 0x0001_2100,
            bgcnt: [0x0100, 0, 0, 0],
            win_h: [0x0A14, 0],
            win_v: [0x00C0, 0],
            winin: 0x0001,
            winout: 0x0000,
            ..Registers::default()
        };
        let screen = engine(registers, memory).draw();
        let row = &screen.pixels[..WIDTH];
        assert_eq!(row[9], 0);
        assert_eq!(row[10], 62 << 16);
        assert_eq!(row[19], 62 << 16);
        assert_eq!(row[20], 0);
    }

    #[test]
    fn layer3d_blends_by_its_own_alpha_over_a_second_target() {
        // Écran du moteur A, mode 0, BG0 = 3D ; couleur de fond bleu 31 (62 en 6 bits).
        let palette = [0x00, 0x7C];
        let memory = Memory {
            palette: &palette,
            oam: &[],
            bg_vram: &[],
            obj_vram: &[],
            bg_ext_palettes: &[],
            obj_ext_palettes: &[],
        };
        // Pixel (0, 0) : rouge 63, alpha 15 ; pixel (1, 0) : alpha 0 (rien de dessiné).
        let mut pixels = vec![0u32; WIDTH * HEIGHT];
        pixels[0] = 0x0F00_003F;
        pixels[1] = 0x0000_003F;
        let image = Image { pixels };
        let draw = |bldcnt: u16| {
            Engine {
                unit: Unit::A,
                enabled: true,
                registers: Registers {
                    dispcnt: 0x0001_0108,
                    bldcnt,
                    ..Registers::default()
                },
                memory,
                layer3d: Some(&image),
            }
            .draw()
        };
        // La couleur de fond en seconde cible (bit 13), sans effet ni première cible : la 3D
        // se fond quand même, à (alpha + 1) / 32 : (63 · 16 + 16) / 32 = 32, (62 · 16 + 16) / 32
        // = 31.
        let screen = draw(0x2000);
        assert_eq!(screen.pixels[0], 32 | (31 << 16));
        // Alpha 0 : la 3D n'est pas posée, on voit le fond.
        assert_eq!(screen.pixels[1], 62 << 16);
        // Sans seconde cible : la 3D telle quelle.
        assert_eq!(draw(0).pixels[0], 63);
    }

    #[test]
    fn sprite_horizontal_flip_mirrors_its_row() {
        // Moteur B, sprites en mappage 1D ; tuile 0 : seul le pixel de gauche de la rangée 0
        // porte la couleur 1 (rouge 31 dans la palette des sprites).
        let mut palette = vec![0u8; 0x400];
        palette[0x202] = 0x1F;
        let mut vram = vec![0u8; 32];
        vram[0] = 0x01;
        // Sprite 1 en x = 16, retourné (bit 12 de l'attribut 1) ; les autres en (0, 0).
        let mut oam = vec![0u8; 0x400];
        oam[8 + 2..8 + 4].copy_from_slice(&(0x1000u16 | 16).to_le_bytes());
        let memory = Memory {
            palette: &palette,
            oam: &oam,
            bg_vram: &[],
            obj_vram: &vram,
            bg_ext_palettes: &[],
            obj_ext_palettes: &[],
        };
        let registers = Registers {
            dispcnt: 0x0001_1010,
            ..Registers::default()
        };
        let row = engine(registers, memory).draw().pixels;
        assert_eq!((row[0], row[1]), (62, 0));
        assert_eq!((row[16], row[23]), (0, 62));
    }
}
