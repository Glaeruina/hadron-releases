//! Des points de la puce (un tous les 1 024 cycles, ≈ 32 728 par seconde) à ceux de la carte son
//! (48 000 par seconde, le plus souvent). Ce n'est pas une partie de la DS : la console envoie
//! ses points tels quels au haut-parleur.
//!
//! Image : la puce dessine un escalier (chaque point reste affiché jusqu'au suivant). On ne peut
//! pas relever l'escalier au vol, aux instants de la carte : ses angles donneraient des
//! sifflements. On le regarde donc à travers un verre dépoli (le filtre) : chaque point de sortie
//! est une moyenne pesée des marches voisines, et la pesée laisse passer tout ce que la carte
//! peut jouer.
//!
//! Le filtre est un sinus cardinal sous une fenêtre de Blackman, la méthode des manuels de
//! traitement du signal. Flottants permis : c'est la toute dernière étape, rien de la simulation
//! ne relit ces points. Le temps, lui, est compté en entiers : aucune dérive.

use std::f64::consts::PI;

use crate::chip::MIX_CYCLES;

/// Les cycles de l'ARM7 par seconde.
const ARM7_CLOCK: u64 = 33_513_982;

/// La demi-largeur du filtre, en points de sortie.
const HALF_WIDTH: f64 = 16.0;

/// La coupure, en part de la fréquence de sortie (0,5 = le plus aigu possible) : 21,6 kHz à
/// 48 000 Hz, au-dessus de tout ce que la puce produit (16,4 kHz).
const CUTOFF: f64 = 0.45;

/// Les positions calculées entre deux points d'entrée ; entre deux positions, une droite.
const PHASES: usize = 256;

/// Les tranches de l'intégrale d'une marche.
const SLICES: usize = 32;

/// Le filtre qui retire le continu (un décalage constant, inaudible, qui claquerait à chaque
/// arrêt du son) coupe sous cette fréquence, en hertz.
const DC_CUTOFF: f64 = 14.0;

/// La part du point de sortie précédent gardée dans chaque point : les aigus un peu adoucis
/// (−1 dB à 5 kHz, −3 dB à 14 kHz), comme dans le son de melonDS, notre référence. Valeur réglée
/// sur la mesure (`tests/resample.rs`).
const SOFTNESS: f32 = 0.235;

/// Le rééchantillonneur d'un flux stéréo sans trou : chaque lot est posé à la suite du précédent.
#[derive(Debug, Clone)]
pub struct Resampler {
    /// Les poids : `PHASES + 1` lignes de `2 * half + 1` marches.
    weights: Vec<f32>,
    /// Les marches regardées de chaque côté de l'instant de sortie.
    half: usize,
    /// Les points d'entrée encore utiles.
    history: Vec<[i16; 2]>,
    /// L'instant du prochain point de sortie depuis le début de `history`, dans une unité où un
    /// point d'entrée dure `step_in` et un point de sortie [`ARM7_CLOCK`].
    next: u64,
    step_in: u64,
    /// Le dernier point adouci de chaque côté ([`SOFTNESS`]).
    soft: [f32; 2],
    /// Le continu suivi de chaque côté, et la part de l'écart rattrapée à chaque point.
    mean: [f32; 2],
    mean_rate: f32,
}

impl Resampler {
    pub fn new(sample_rate: u32) -> Self {
        let step_in = MIX_CYCLES * u64::from(sample_rate);
        // Un point de sortie, mesuré en points d'entrée.
        let step_out = ARM7_CLOCK as f64 / step_in as f64;
        let reach = HALF_WIDTH * step_out;
        let half = reach.ceil() as usize;
        // La réponse du filtre à la distance `x`, en points d'entrée.
        let kernel = |x: f64| {
            let u = x / reach;
            if u.abs() >= 1.0 {
                return 0.0;
            }
            let window = 0.42 + 0.5 * (PI * u).cos() + 0.08 * (2.0 * PI * u).cos();
            let angle = 2.0 * PI * CUTOFF * x / step_out;
            let sinc = if angle == 0.0 {
                1.0
            } else {
                angle.sin() / angle
            };
            sinc * window
        };
        let mut weights = Vec::with_capacity((PHASES + 1) * (2 * half + 1));
        for phase in 0..=PHASES {
            let at = half as f64 + phase as f64 / PHASES as f64;
            // Le poids d'une marche : le filtre additionné sur toute sa durée.
            let row: Vec<f64> = (0..=2 * half)
                .map(|k| {
                    (0..SLICES)
                        .map(|s| kernel(at - k as f64 - (s as f64 + 0.5) / SLICES as f64))
                        .sum()
                })
                .collect();
            // Ramenés à 1 en tout : un son constant garde sa hauteur.
            let total: f64 = row.iter().sum();
            weights.extend(row.iter().map(|w| (w / total) as f32));
        }
        Resampler {
            weights,
            half,
            history: vec![[0; 2]; half],
            next: half as u64 * step_in,
            step_in,
            soft: [0.0; 2],
            mean: [0.0; 2],
            mean_rate: (2.0 * PI * DC_CUTOFF / f64::from(sample_rate)) as f32,
        }
    }

    /// Ajoute `points` à la suite et rend les points de sortie prêts (gauche, droite).
    pub fn push(&mut self, points: &[[i16; 2]]) -> Vec<[i16; 2]> {
        self.history.extend_from_slice(points);
        let taps = 2 * self.half + 1;
        let mut out = Vec::new();
        loop {
            // La marche sous l'instant de sortie, et la place de l'instant dans cette marche.
            let under = (self.next / self.step_in) as usize;
            let first = under - self.half;
            let Some(steps) = self.history.get(first..first + taps) else {
                // Les marches d'après ne sont pas encore là ; celles d'avant ne servent plus.
                self.history.drain(..first);
                self.next -= first as u64 * self.step_in;
                return out;
            };
            let place = (self.next % self.step_in) as f32 / self.step_in as f32 * PHASES as f32;
            // Le `min` : l'arrondi peut donner `PHASES` tout rond.
            let phase = (place as usize).min(PHASES - 1);
            let between = place - phase as f32;
            let (low, high) = self.weights[phase * taps..][..2 * taps].split_at(taps);
            let mut sum = [0.0f32; 2];
            for ((step, a), b) in steps.iter().zip(low).zip(high) {
                let weight = a + (b - a) * between;
                sum[0] += f32::from(step[0]) * weight;
                sum[1] += f32::from(step[1]) * weight;
            }
            for ((value, soft), mean) in sum.iter_mut().zip(&mut self.soft).zip(&mut self.mean) {
                *soft = *value + (*soft - *value) * SOFTNESS;
                *value = *soft - *mean;
                *mean += *value * self.mean_rate;
            }
            // `as i16` borne aux limites des 16 bits.
            out.push(sum.map(|value| value.round() as i16));
            self.next += ARM7_CLOCK;
        }
    }
}
