//! `blip_buf` 1.1.0 (Shay Green, LGPL 2.1), tel que melonDS l'emploie dans BizHawk 2.11.1
//! (`src/blip-buf/blip_buf.c` du commit `c055ed51`). **Outil de test seulement** : il refait le
//! WAV de BizHawk au bit près à partir de nos points (palier 4, partie 4c, `chip_film.rs`). Le jeu
//! livré emploie notre rééchantillonneur, `hadron_audio::resample`, jugé contre lui (`resample.rs`).
//!
//! Image : chaque fois que la sortie de la puce change, on pose une petite « marche » à
//! l'instant exact, lissée par un filtre (la table `STEP`) ; à la fin de chaque image, on lit les
//! points prêts en additionnant les marches (l'intégrateur), avec un léger filtre qui retire le
//! continu. Tout est en entiers : déterministe.

/// Les bits de la partie fractionnaire du temps (`time_bits` = 32 + 20).
const TIME_BITS: u32 = 52;
const PRE_SHIFT: u32 = 32;
const FRAC_BITS: u32 = TIME_BITS - PRE_SHIFT;
const BASS_SHIFT: u32 = 9;
const HALF_WIDTH: usize = 8;
const BUF_EXTRA: usize = HALF_WIDTH * 2 + 2;
const PHASE_BITS: u32 = 5;
const PHASE_COUNT: usize = 1 << PHASE_BITS;
const DELTA_BITS: u32 = 15;

/// La marche lissée, 33 phases de 8 coefficients (`bl_step`).
#[rustfmt::skip]
const STEP: [[i32; HALF_WIDTH]; PHASE_COUNT + 1] = [
    [43, -115, 350, -488, 1136, -914, 5861, 21022],
    [44, -118, 348, -473, 1076, -799, 5274, 21001],
    [45, -121, 344, -454, 1011, -677, 4706, 20936],
    [46, -122, 336, -431, 942, -549, 4156, 20829],
    [47, -123, 327, -404, 868, -418, 3629, 20679],
    [47, -122, 316, -375, 792, -285, 3124, 20488],
    [47, -120, 303, -344, 714, -151, 2644, 20256],
    [46, -117, 289, -310, 634, -17, 2188, 19985],
    [46, -114, 273, -275, 553, 117, 1758, 19675],
    [44, -108, 255, -237, 471, 247, 1356, 19327],
    [43, -103, 237, -199, 390, 373, 981, 18944],
    [42, -98, 218, -160, 310, 495, 633, 18527],
    [40, -91, 198, -121, 231, 611, 314, 18078],
    [38, -84, 178, -81, 153, 722, 22, 17599],
    [36, -76, 157, -43, 80, 824, -241, 17092],
    [34, -68, 135, -3, 8, 919, -476, 16558],
    [32, -61, 115, 34, -60, 1006, -683, 16001],
    [29, -52, 94, 70, -123, 1083, -862, 15422],
    [27, -44, 73, 106, -184, 1152, -1015, 14824],
    [25, -36, 53, 139, -239, 1211, -1142, 14210],
    [22, -27, 34, 170, -290, 1261, -1244, 13582],
    [20, -20, 16, 199, -335, 1301, -1322, 12942],
    [18, -12, -3, 226, -375, 1331, -1376, 12293],
    [15, -4, -19, 250, -410, 1351, -1408, 11638],
    [13, 3, -35, 272, -439, 1361, -1419, 10979],
    [11, 9, -49, 292, -464, 1362, -1410, 10319],
    [9, 16, -63, 309, -483, 1354, -1383, 9660],
    [7, 22, -75, 322, -496, 1337, -1339, 9005],
    [6, 26, -85, 333, -504, 1312, -1280, 8355],
    [4, 31, -94, 341, -507, 1278, -1205, 7713],
    [3, 35, -102, 347, -506, 1238, -1119, 7082],
    [1, 40, -110, 350, -499, 1190, -1021, 6464],
    [0, 43, -115, 350, -488, 1136, -914, 5861],
];

/// Le temps de `blip_buf` compte en unités du `BlipTimer` de melonDS : 512 par mélange, soit
/// 2 cycles de l'ARM7 (33 513 982 / 2 par seconde).
pub const CLOCK_RATE: u64 = 16_756_991;

/// Les unités entre deux points de la puce.
pub const UNITS_PER_MIX: u32 = 512;

/// Les points que le tampon peut tenir entre deux lectures (`blip_new(8192)` dans melonDS).
const CAPACITY: usize = 8192;

/// Un côté (gauche ou droite) : `blip_t` et son tampon.
#[derive(Debug, Clone)]
pub struct Blip {
    factor: u64,
    offset: u64,
    avail: usize,
    integrator: i32,
    buf: Vec<i32>,
}

impl Blip {
    /// Un côté vide, réglé pour rendre `sample_rate` points par seconde (`blip_new`,
    /// `blip_set_rates`, `blip_clear`) : facteur arrondi au-dessus, décalage d'un demi.
    pub fn new(sample_rate: u32) -> Self {
        let factor =
            ((u128::from(sample_rate) << TIME_BITS).div_ceil(u128::from(CLOCK_RATE))) as u64;
        Blip {
            factor,
            offset: factor / 2,
            avail: 0,
            integrator: 0,
            buf: vec![0; CAPACITY + BUF_EXTRA],
        }
    }

    /// Repris d'un état relevé (`aB` : facteur, décalage, intégrateur, début du tampon), après
    /// une fin d'image (rien de prêt).
    pub fn resume(factor: u64, offset: u64, integrator: i32, pending: &[i32]) -> Self {
        let mut buf = vec![0; CAPACITY + BUF_EXTRA];
        buf[..pending.len()].copy_from_slice(pending);
        Blip {
            factor,
            offset,
            avail: 0,
            integrator,
            buf,
        }
    }

    /// Coefficient `k` de la ligne `row`, en lisant au-delà de la ligne comme le C (le tableau
    /// est d'un seul tenant).
    fn step(row: usize, k: isize) -> i32 {
        let flat = row as isize * HALF_WIDTH as isize + k;
        STEP[flat as usize / HALF_WIDTH][flat as usize % HALF_WIDTH]
    }

    /// Une marche de hauteur `delta` à l'instant `time` (en unités du `BlipTimer`).
    pub fn add_delta(&mut self, time: u32, delta: i32) {
        let fixed = (u64::from(time)
            .wrapping_mul(self.factor)
            .wrapping_add(self.offset)
            >> PRE_SHIFT) as u32;
        let out = self.avail + (fixed >> FRAC_BITS) as usize;
        let phase_shift = FRAC_BITS - PHASE_BITS;
        let phase = (fixed >> phase_shift) as usize & (PHASE_COUNT - 1);
        let interp = (fixed >> (phase_shift - DELTA_BITS)) as i32 & ((1 << DELTA_BITS) - 1);
        let delta2 = delta.wrapping_mul(interp) >> DELTA_BITS;
        let delta = delta - delta2;
        for k in 0..HALF_WIDTH {
            let k2 = k as isize;
            let add = Self::step(phase, k2)
                .wrapping_mul(delta)
                .wrapping_add(Self::step(phase, k2 + HALF_WIDTH as isize).wrapping_mul(delta2));
            self.buf[out + k] = self.buf[out + k].wrapping_add(add);
        }
        let rev = PHASE_COUNT - phase;
        for k in 0..HALF_WIDTH {
            let j = (HALF_WIDTH - 1 - k) as isize;
            let add = Self::step(rev, j)
                .wrapping_mul(delta)
                .wrapping_add(Self::step(rev, j - HALF_WIDTH as isize).wrapping_mul(delta2));
            self.buf[out + HALF_WIDTH + k] = self.buf[out + HALF_WIDTH + k].wrapping_add(add);
        }
    }

    /// Fin d'une image de `time` unités : les points entiers deviennent prêts.
    pub fn end_frame(&mut self, time: u32) {
        let off = u64::from(time)
            .wrapping_mul(self.factor)
            .wrapping_add(self.offset);
        self.avail += (off >> TIME_BITS) as usize;
        self.offset = off & ((1 << TIME_BITS) - 1);
    }

    /// Lit tous les points prêts.
    pub fn read_all(&mut self) -> Vec<i16> {
        let count = self.avail;
        let mut out = Vec::with_capacity(count);
        let mut sum = self.integrator;
        for k in 0..count {
            let mut s = sum >> DELTA_BITS;
            sum = sum.wrapping_add(self.buf[k]);
            // CLAMP : hors de 16 bits, la borne du bon signe.
            if s as i16 as i32 != s {
                s = (s >> 16) ^ 0x7FFF;
            }
            out.push(s as i16);
            sum = sum.wrapping_sub(s << (DELTA_BITS - BASS_SHIFT));
        }
        self.integrator = sum;
        // remove_samples : ce qui dépasse (les queues des marches) revient au début.
        self.buf.copy_within(count..count + BUF_EXTRA, 0);
        self.buf[BUF_EXTRA..BUF_EXTRA + count].fill(0);
        self.avail = 0;
        out
    }
}

/// Le facteur de melonDS pour 44 100 Hz (relevé au palier 4 : lignes `aB`, `AC793A1565E`).
#[test]
fn the_factor_is_the_one_melonds_uses() {
    assert_eq!(Blip::new(44_100).factor, 0xAC7_93A1_565E);
}
