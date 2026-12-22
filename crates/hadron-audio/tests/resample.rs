//! Notre rééchantillonneur (`hadron_audio::resample`), jugé contre `blip_buf` (`blip.rs`), celui
//! de melonDS, et contre la sinusoïde idéale.

use std::f64::consts::TAU;

use hadron_audio::resample::Resampler;

use crate::blip::{Blip, UNITS_PER_MIX};

const MIX_RATE: f64 = 33_513_982.0 / 1024.0;

/// Une seconde de points de la puce : une note pure de `hertz`.
fn note(hertz: f64) -> Vec<[i16; 2]> {
    (0..MIX_RATE as usize)
        .map(|k| {
            let v = ((k as f64 / MIX_RATE * hertz * TAU).sin() * 16_000.0).round() as i16;
            [v, -v]
        })
        .collect()
}

/// La hauteur de la note dans `sound`, et ce qui n'est pas elle (bruit, sifflements), au milieu
/// du son.
fn level(sound: &[f64], rate: f64, hertz: f64) -> (f64, f64) {
    // Un nombre entier de périodes, pour toutes les notes multiples de 10 Hz.
    let n = rate as usize / 2;
    let sound = &sound[n / 2..n / 2 + n];
    let wave = |f: fn(f64) -> f64, k: usize| f(k as f64 / rate * hertz * TAU);
    let part = |f: fn(f64) -> f64| {
        let dot: f64 = sound.iter().enumerate().map(|(k, s)| s * wave(f, k)).sum();
        dot * 2.0 / n as f64
    };
    let (a, b) = (part(f64::sin), part(f64::cos));
    let rest: f64 = (sound.iter().enumerate())
        .map(|(k, s)| (s - a * wave(f64::sin, k) - b * wave(f64::cos, k)).powi(2))
        .sum();
    (a.hypot(b), (rest * 2.0 / n as f64).sqrt())
}

fn decibels(ratio: f64) -> f64 {
    20.0 * ratio.log10()
}

fn ours(points: &[[i16; 2]], rate: u32) -> Vec<f64> {
    let mut resampler = Resampler::new(rate);
    let out = resampler.push(points);
    out.iter().map(|p| f64::from(p[0])).collect()
}

fn blip(points: &[[i16; 2]], rate: u32) -> Vec<f64> {
    let mut blip = Blip::new(rate);
    let mut last = 0;
    let mut out = Vec::new();
    for lot in points.chunks(1_094) {
        for (k, point) in lot.iter().enumerate() {
            blip.add_delta((k as u32 + 1) * UNITS_PER_MIX, i32::from(point[0]) - last);
            last = i32::from(point[0]);
        }
        blip.end_frame(lot.len() as u32 * UNITS_PER_MIX);
        out.extend(blip.read_all().into_iter().map(f64::from));
    }
    out
}

/// Du grave à l'aigu, une note sort aussi forte que par `blip_buf` (à 0,25 dB près, inaudible),
/// sans plus d'impuretés.
#[test]
fn notes_come_out_as_loud_and_as_clean_as_with_blip_buf() {
    for rate in [44_100, 48_000] {
        for hertz in [60.0, 440.0, 2_000.0, 5_000.0, 8_000.0, 11_000.0, 14_000.0] {
            let points = note(hertz);
            let (loud, noise) = level(&ours(&points, rate), f64::from(rate), hertz);
            let (blip_loud, blip_noise) = level(&blip(&points, rate), f64::from(rate), hertz);
            let gap = decibels(loud / blip_loud);
            assert!(gap.abs() < 0.25, "{rate} Hz, note {hertz} : {gap:+.2} dB");
            // Plus haut, les deux laissent passer les reflets de l'escalier au-delà de 18 kHz.
            let (noise, blip_noise) = (decibels(noise / loud), decibels(blip_noise / blip_loud));
            assert!(
                hertz > 8_000.0 || noise < blip_noise.max(-85.0),
                "{rate} Hz, note {hertz} : impuretés {noise:.1} dB, blip_buf {blip_noise:.1} dB"
            );
        }
    }
}

/// Une seconde de points donne une seconde de son, et le découpage en lots ne change rien.
#[test]
fn lots_of_any_size_give_the_same_sound() {
    let points = note(440.0);
    for rate in [16_000, 44_100, 48_000, 192_000] {
        let whole = Resampler::new(rate).push(&points);
        // Moins que la demi-largeur du filtre n'attend encore ses marches d'après.
        let missing = rate as usize - whole.len();
        assert!(missing <= 32, "{rate} Hz : il manque {missing} points");
        let mut resampler = Resampler::new(rate);
        let lots: Vec<_> = (points.chunks(1).take(50))
            .chain(points[50..].chunks(1_094))
            .flat_map(|lot| resampler.push(lot))
            .collect();
        assert!(whole == lots, "{rate} Hz");
    }
}

/// Un son constant part à sa hauteur puis revient à 0 (le continu est retiré), et un son au
/// maximum est borné sans changer de signe.
#[test]
fn a_constant_level_fades_and_a_full_one_is_clamped() {
    let out = Resampler::new(48_000).push(&vec![[8_000, -8_000]; MIX_RATE as usize]);
    assert!(out.iter().any(|p| p[0] > 7_000 && p[1] < -7_000));
    assert_eq!(out[out.len() - 1], [0, 0]);
    let square: Vec<_> = (0..2_000)
        .map(|k| [if k / 40 % 2 == 0 { i16::MAX } else { i16::MIN }; 2])
        .collect();
    let out = Resampler::new(48_000).push(&square);
    // Au milieu de chaque palier, loin des angles : le bon signe.
    for k in (20..2_000).step_by(40) {
        let at = (k as f64 * 48_000.0 / MIX_RATE) as usize;
        assert_eq!(
            out[at][0] > 0,
            k / 40 % 2 == 0,
            "palier {k} : {}",
            out[at][0]
        );
    }
}
