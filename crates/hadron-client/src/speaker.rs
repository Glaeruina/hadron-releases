//! Le haut-parleur (EXP-057, palier 5, pas 5c) : les points de son de la DS envoyés à la carte
//! son du PC par `cpal`.
//!
//! Image : le jeu remplit un seau (les points d'un tour, à chaque pas), la carte son le vide
//! à son propre rythme, sur son propre fil d'exécution. Les deux horloges ne battent jamais
//! exactement pareil (et le jeu peut prendre du retard) : on garde un peu d'avance dans le
//! seau (50 ms), on la refait après un manque, et on jette le plus vieux si le seau déborde
//! (plus de 150 ms d'avance : le son resterait en retard sur l'image).
//!
//! Avant le seau, notre rééchantillonneur (`hadron_audio::resample`) change nos 32 728 points
//! par seconde en ceux de la carte (48 000, le plus souvent).

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use anyhow::Context;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample};
use hadron_audio::resample::Resampler;

/// Le seau partagé entre le jeu et le fil de la carte : points (gauche, droite) entre −1 et 1.
type Bucket = Arc<Mutex<VecDeque<[f32; 2]>>>;

/// La sortie son ouverte.
pub struct Speaker {
    bucket: Bucket,
    /// Posé par la carte quand elle a trouvé le seau vide : l'avance est à refaire.
    starved: Arc<AtomicBool>,
    resampler: Resampler,
    /// L'avance gardée (50 ms) et le trop-plein (150 ms), en points de la carte.
    cushion: usize,
    overflow: usize,
    /// La sortie demandée à l'ouverture (`None` : celle du système), pour [`Self::follow`].
    wanted: Option<String>,
    /// La carte joue tant que ce flux existe (`Drop` l'arrête).
    _stream: cpal::Stream,
}

/// Les noms des sorties son du système, dans son ordre (vide si aucune).
pub fn output_devices() -> Vec<String> {
    let Ok(devices) = cpal::default_host().output_devices() else {
        return Vec::new();
    };
    devices
        .filter_map(|d| d.description().ok().map(|d| d.name().to_owned()))
        .collect()
}

impl Speaker {
    /// Ouvre la sortie son nommée `wanted` (amélioration PC), sinon celle du système (aussi
    /// quand la sortie nommée n'est plus branchée), à son format préféré.
    pub fn open(wanted: Option<&str>) -> anyhow::Result<Self> {
        let host = cpal::default_host();
        let named = wanted.and_then(|name| {
            (host.output_devices().ok()?)
                .find(|d| d.description().is_ok_and(|desc| desc.name() == name))
        });
        let device = match named {
            Some(device) => device,
            None => host.default_output_device().context("aucune sortie son")?,
        };
        let supported = device.default_output_config()?;
        let rate = supported.sample_rate();
        let config = supported.config();
        let bucket: Bucket = Arc::default();
        // Au départ, rien dans le seau : la première livraison refait l'avance.
        let starved = Arc::new(AtomicBool::new(true));
        let stream = match supported.sample_format() {
            SampleFormat::F32 => stream::<f32>(&device, &config, &bucket, &starved)?,
            SampleFormat::I16 => stream::<i16>(&device, &config, &bucket, &starved)?,
            SampleFormat::U16 => stream::<u16>(&device, &config, &bucket, &starved)?,
            other => anyhow::bail!("format de sortie son non pris en charge : {other}"),
        };
        stream.play()?;
        Ok(Speaker {
            bucket,
            starved,
            resampler: Resampler::new(rate),
            cushion: rate as usize / 20,
            overflow: rate as usize * 3 / 20,
            wanted: wanted.map(str::to_owned),
            _stream: stream,
        })
    }

    /// Rouvre la sortie si le réglage `wanted` a changé depuis l'ouverture (le menu AUDIO) ;
    /// en cas d'échec, la sortie d'avant reste, sans nouvel essai jusqu'au prochain changement.
    pub fn follow(&mut self, wanted: &Option<String>) {
        if self.wanted == *wanted {
            return;
        }
        match Speaker::open(wanted.as_deref()) {
            Ok(speaker) => *self = speaker,
            Err(error) => {
                eprintln!("sortie son {wanted:?} indisponible ({error:#})");
                self.wanted = wanted.clone();
            }
        }
    }

    /// Livre les points d'un ou plusieurs tours du jeu (32 728 par seconde).
    pub fn play(&mut self, points: &[[i16; 2]]) {
        let ready = self.resampler.push(points);
        let mut bucket = self.bucket.lock().expect("seau du son");
        if self.starved.swap(false, Ordering::Relaxed) {
            bucket.extend(std::iter::repeat_n([0.0; 2], self.cushion));
        }
        let to_f32 = |s: i16| f32::from(s) / 32_768.0;
        bucket.extend(ready.iter().map(|&[l, r]| [to_f32(l), to_f32(r)]));
        // décision : le trop-plein de la sortie son du PC jette des points (un petit saut dans le
        // son, rare) ; ralentir ou presser le rééchantillonnage serait plus doux, si on l'entend
        // (Phase 13).
        if bucket.len() > self.overflow {
            let extra = bucket.len() - self.cushion;
            bucket.drain(..extra);
        }
    }
}

/// Le flux de la carte, au format d'échantillon `T` : chaque appel vide le seau dans le
/// tampon de la carte, image par image (gauche, droite, puis silence sur les autres voies).
fn stream<T>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    bucket: &Bucket,
    starved: &Arc<AtomicBool>,
) -> anyhow::Result<cpal::Stream>
where
    T: SizedSample + FromSample<f32>,
{
    let channels = usize::from(config.channels);
    let (bucket, starved) = (Arc::clone(bucket), Arc::clone(starved));
    let stream = device.build_output_stream(
        config,
        move |data: &mut [T], _| {
            let mut bucket = bucket.lock().expect("seau du son");
            for frame in data.chunks_mut(channels) {
                let point = bucket.pop_front().unwrap_or_else(|| {
                    starved.store(true, Ordering::Relaxed);
                    [0.0; 2]
                });
                for (k, sample) in frame.iter_mut().enumerate() {
                    *sample = T::from_sample(point.get(k).copied().unwrap_or(0.0));
                }
            }
        },
        |error| eprintln!("sortie son : {error}"),
        None,
    )?;
    Ok(stream)
}
