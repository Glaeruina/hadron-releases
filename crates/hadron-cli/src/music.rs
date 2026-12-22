//! `hadron music` : les morceaux de l'archive son, et le rendu d'un morceau dans un WAV, pour
//! comparer à l'oreille les améliorations PC du son (Phase 13, maquettes sonores).
//!
//! Image : on fait jouer la puce son « dans le vide », sans fenêtre ni carte son, et on
//! enregistre ce qui sort, comme un magnétophone branché sur la prise casque de la DS.

use std::path::Path;

use anyhow::Context;
use hadron_assets::{BattleSound, plain_file};
use hadron_audio::chip::Smoothing;
use hadron_audio::resample::Resampler;
use hadron_formats::read_sound_archive;
use hadron_rom::Rom;
use hadron_sim::sound::SoundRequest;

/// La fréquence du WAV : celle de la plupart des cartes son, comme le client.
const WAV_RATE: u32 = 48_000;

/// Sans `seq` : la liste des morceaux (numéro, nom). Avec : le morceau `seq` rendu pendant
/// `seconds` secondes dans `wav`, avec l'interpolation `smoothing` et la sortie en 16 bits si
/// `full_depth`.
pub fn run(
    rom: &Rom,
    seq: Option<i32>,
    wav: Option<&Path>,
    seconds: u32,
    smoothing: Smoothing,
    full_depth: bool,
) -> anyhow::Result<()> {
    let Some(seq) = seq else {
        let sdat = plain_file(rom, "music/sound_data.sdat")?;
        let archive = read_sound_archive(&sdat).context("archive son illisible")?;
        for (n, entry) in archive.sequences.iter().enumerate() {
            if let Some(entry) = entry {
                println!("{n:3} {}", entry.name.as_deref().unwrap_or("?"));
            }
        }
        return Ok(());
    };
    let wav = wav.context("--wav <fichier> attendu avec un numéro de morceau")?;

    let mut sound = BattleSound::screens(rom)?;
    sound.arm7.chip.smoothing = smoothing;
    sound.arm7.chip.full_depth = full_depth;
    let mut resampler = Resampler::new(WAV_RATE);
    let mut points = Vec::new();
    // Le jeu de sons des écrans (2), puis le morceau, comme `SoundBgmPlay` ; un tour = 2 images.
    let mut requests = vec![SoundRequest::SetLoad(2), SoundRequest::Bgm(seq)];
    let tours = seconds * 60 / 2;
    for _ in 0..tours {
        let mut out = Vec::new();
        sound.turn_frames(&requests, 2, &mut out)?;
        requests.clear();
        points.extend(resampler.push(&out));
    }
    write_wav(wav, &points)?;
    println!(
        "{} : morceau {seq}, {seconds} s, {smoothing:?}, {} bits",
        wav.display(),
        if full_depth { 16 } else { 10 }
    );
    Ok(())
}

/// Un WAV PCM 16 bits stéréo à [`WAV_RATE`] : l'en-tête RIFF de 44 octets, puis les points.
fn write_wav(path: &Path, points: &[[i16; 2]]) -> anyhow::Result<()> {
    let data = (points.len() * 4) as u32;
    let mut bytes = Vec::with_capacity(44 + data as usize);
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(36 + data).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16u32.to_le_bytes()); // taille du bloc fmt
    bytes.extend_from_slice(&1u16.to_le_bytes()); // PCM
    bytes.extend_from_slice(&2u16.to_le_bytes()); // 2 canaux
    bytes.extend_from_slice(&WAV_RATE.to_le_bytes());
    bytes.extend_from_slice(&(WAV_RATE * 4).to_le_bytes()); // octets par seconde
    bytes.extend_from_slice(&4u16.to_le_bytes()); // octets par point stéréo
    bytes.extend_from_slice(&16u16.to_le_bytes()); // bits par valeur
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&data.to_le_bytes());
    for p in points {
        bytes.extend_from_slice(&p[0].to_le_bytes());
        bytes.extend_from_slice(&p[1].to_le_bytes());
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, bytes).with_context(|| format!("impossible d'écrire {}", path.display()))
}
