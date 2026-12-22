//! Le juge de la puce (EXP-057, palier 4, partie 4b) : le relevé `driver_film.lua` avec l'outil
//! C# et ses photos de melonDS (`traces/launch_film_stage001_puce_son.log`), rejoué mélange par
//! mélange.
//!
//! Image : toute la chaîne du son joue à côté du vrai (le juge de `driver_film.rs`), et notre
//! puce reçoit ce que notre musicien écrit dans les registres. Le relevé dit, pour chaque
//! écriture du vrai pilote, combien de mélanges melonDS avait faits depuis le début de l'image
//! (son `BlipTimer`, 512 par mélange) : on place nos écritures au même endroit. Puis, au début
//! et à la fin de chaque mise à jour des registres, on compare l'état de nos 16 voix et la
//! dernière sortie du mélangeur à la photo de melonDS.
//!
//! Le nombre de mélanges d'une image entière se déduit de l'état de `blip_buf` après l'image
//! (lignes `aB`) : son décalage avance de `BlipTimer × factor` puis perd sa partie entière (les
//! échantillons lus). Départ : le premier tour du juge de `driver_film.rs` (toutes les voix
//! muettes), voix copiées de la photo. Sans ROM ou sans relevé : test ignoré.
//!
//! Partie 4c : nos points passent aussi par `blip_buf` (`tests/blip.rs`, repris de l'état relevé à la
//! fin de l'image de départ), comme dans melonDS, et le son obtenu est comparé point par point
//! au WAV enregistré par BizHawk pendant le même relevé (`traces/audio/stage001_puce.wav`).

use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use hadron_audio::chip::{MIX_CYCLES, Voice};
use hadron_audio::{Chip, Samples, Sequencer, Write};
use hadron_formats::read_sound_archive;

use crate::blip::Blip;
use crate::driver_film::{Replay, replay};
use crate::files::{rom, trace};

pub(crate) const PATH: &str = "traces/launch_film_stage001_puce_son.log";

/// Le moment d'une ligne : (image, `BlipTimer`).
type When = (u32, u32);

/// L'état de `blip_buf` relevé après une image (`aB`) : facteur, décalage, intégrateur,
/// début du tampon.
type BlipState = (u64, u64, i32, Vec<i32>);

/// Une photo de melonDS (`aZ`).
struct Photo {
    when: When,
    last: [i16; 2],
    voices: [Voice; 16],
}

/// Un tour du relevé : la photo d'entrée, les écritures (sorte et valeurs, à l'entrée de la
/// fonction du SDK), l'instant de chaque écriture dans un registre (sorte, canal, instant : sur
/// l'instruction même), les bits de départ (canal → instant, octet écrit), la photo de sortie.
#[derive(Default)]
struct Turn {
    enter: Option<Photo>,
    writes: Vec<(String, Vec<u32>)>,
    stores: Vec<(String, u32, When)>,
    starts: HashMap<u32, (When, u32)>,
    leave: Option<Photo>,
}

fn hex(field: &str) -> u32 {
    u32::from_str_radix(field, 16).unwrap_or_else(|_| panic!("hexadécimal : {field}"))
}

fn photo(f: &[&str]) -> Photo {
    let frame = f[2].parse().unwrap();
    let last: Vec<i16> = f[6].split(',').map(|x| x.parse().unwrap()).collect();
    let mut voices = [Voice::default(); 16];
    for (n, v) in voices.iter_mut().enumerate() {
        let x: Vec<u32> = f[8 + n].split(',').map(hex).collect();
        *v = Voice {
            control: x[0],
            wave: None,
            timer_reload: x[2] as u16,
            loop_start: x[3],
            length: x[4],
            key_on: x[5] != 0,
            timer: x[6],
            pos: x[7] as i32,
            sample: x[8] as i16,
            adpcm: x[9] as i32,
            adpcm_index: x[10] as i32,
            adpcm_loop: x[11] as i32,
            adpcm_index_loop: x[12] as i32,
            adpcm_byte: x[13] as u8,
            // La puce de la DS n'interpole pas : rien n'y est tenu.
            history: [0; 7],
        };
    }
    Photo {
        when: (frame, hex(f[5])),
        last: [last[0], last[1]],
        voices,
    }
}

/// Nos écritures telles que le relevé les écrit (`aW` : sorte, valeurs ; l'adresse de l'onde
/// n'est pas comparée, `None`).
fn as_line(w: &Write) -> (&'static str, Vec<Option<u32>>) {
    let n = |x: u8| Some(u32::from(x));
    match *w {
        Write::Stop { channel } => ("X", vec![n(channel), Some(0)]),
        Write::Setup {
            channel,
            format,
            repeat,
            loop_start,
            length,
            volume,
            shift,
            timer,
            pan,
            ..
        } => (
            "S",
            vec![
                n(channel),
                None,
                n(format),
                n(repeat),
                Some(u32::from(loop_start)),
                Some(length),
                n(volume),
                n(shift),
                Some(u32::from(timer)),
                n(pan),
            ],
        ),
        Write::Timer { channel, timer } => ("T", vec![n(channel), Some(u32::from(timer))]),
        Write::Volume {
            channel,
            volume,
            shift,
        } => ("V", vec![n(channel), n(volume), n(shift)]),
        Write::Pan { channel, pan } => ("A", vec![n(channel), n(pan)]),
        Write::Start { channel } => ("start", vec![n(channel)]),
    }
}

/// Les champs d'une voix que melonDS montre (l'onde est à part).
fn compare(ours: &Voice, theirs: &Voice) -> Result<(), String> {
    let pairs: [(&str, i64, i64); 13] = [
        ("SOUNDxCNT", ours.control.into(), theirs.control.into()),
        (
            "minuteur rechargé",
            ours.timer_reload.into(),
            theirs.timer_reload.into(),
        ),
        (
            "début de boucle",
            ours.loop_start.into(),
            theirs.loop_start.into(),
        ),
        ("longueur", ours.length.into(), theirs.length.into()),
        ("départ noté", ours.key_on.into(), theirs.key_on.into()),
        ("minuteur", ours.timer.into(), theirs.timer.into()),
        ("position", ours.pos.into(), theirs.pos.into()),
        ("échantillon", ours.sample.into(), theirs.sample.into()),
        ("ADPCM", ours.adpcm.into(), theirs.adpcm.into()),
        (
            "ADPCM, index",
            ours.adpcm_index.into(),
            theirs.adpcm_index.into(),
        ),
        (
            "ADPCM, boucle",
            ours.adpcm_loop.into(),
            theirs.adpcm_loop.into(),
        ),
        (
            "ADPCM, index de boucle",
            ours.adpcm_index_loop.into(),
            theirs.adpcm_index_loop.into(),
        ),
        (
            "ADPCM, octet",
            ours.adpcm_byte.into(),
            theirs.adpcm_byte.into(),
        ),
    ];
    match pairs.iter().find(|(_, a, b)| a != b) {
        Some((name, a, b)) => Err(format!("{name} : nous {a:#x}, melonDS {b:#x}")),
        None => Ok(()),
    }
}

/// Ce que le juge de la puce établit, pour les juges qui le suivent (l'horloge, pas 5b) : nos
/// points, un par mélange, identiques à melonDS, depuis la photo de départ ; et les écritures
/// du pilote, tour par tour (numéro du tour, écritures), depuis le même tour.
pub(crate) struct ChipFilm {
    pub points: Vec<[i16; 2]>,
    pub writes: Vec<(u32, Vec<Write>)>,
    /// Le musicien et la puce au départ du juge.
    pub musician: Sequencer,
    pub chip: Chip,
    /// Ce que le juge du séquenceur rend au même départ.
    pub replay: Replay,
}

/// Le juge de la puce, joué une seule fois quel que soit le nombre de tests qui le demandent ;
/// `None` sans ROM ou sans relevé.
pub(crate) fn chip_film() -> Option<&'static ChipFilm> {
    static FILM: OnceLock<Option<ChipFilm>> = OnceLock::new();
    FILM.get_or_init(judge).as_ref()
}

#[test]
fn the_chip_mixes_like_melonds_in_the_stage001_fight() {
    chip_film();
}

fn judge() -> Option<ChipFilm> {
    let rom = rom()?;
    let log = trace(PATH)?;
    let sdat: Arc<[u8]> = Arc::from(rom.file("music/sound_data.sdat").expect("archive son").data);
    let archive = read_sound_archive(&sdat).expect("archive son lisible");
    let samples = Samples::from_sdat(&sdat, &archive).expect("ondes");

    // 1. Notre musicien sur le même relevé (et jugé au passage) : ses écritures par tour.
    let start_film = replay(PATH);
    let musician = start_film.start.clone();
    let ours = start_film.writes.clone();
    assert!(!ours.is_empty(), "le juge du séquenceur n'a rien rendu");

    // 2. Le relevé : tours, et l'état de blip_buf après chaque image.
    let mut turns: HashMap<u32, Turn> = HashMap::new();
    let mut blip: HashMap<u32, (u64, u64)> = HashMap::new(); // image d'après → (factor, offset)
    // (image d'après, côté) → (factor, offset, intégrateur, début du tampon)
    let mut resume: HashMap<(u32, usize), BlipState> = HashMap::new();
    for line in log.lines() {
        let f: Vec<&str> = line.split(';').collect();
        match f[0] {
            "aZ" => {
                let turn = turns.entry(f[3].parse().unwrap()).or_default();
                if f[4] == "U" {
                    turn.enter = Some(photo(&f));
                } else {
                    turn.leave = Some(photo(&f));
                }
            }
            "aW" => {
                let n = f.len();
                let values = f[5..n - 2].iter().map(|x| hex(x)).collect();
                turns
                    .entry(f[3].parse().unwrap())
                    .or_default()
                    .writes
                    .push((f[4].to_string(), values));
            }
            "aR" => {
                let n = f.len();
                let when = (f[2].parse().unwrap(), hex(f[n - 1]));
                let turn = turns.entry(f[3].parse().unwrap()).or_default();
                let channel = f[5].parse().unwrap();
                if f[4] == "B" {
                    let previous = turn.starts.insert(channel, (when, hex(f[6])));
                    assert!(
                        previous.is_none(),
                        "tour {} : deux départs du canal {channel}",
                        f[3]
                    );
                } else {
                    turn.stores.push((f[4].to_string(), channel, when));
                }
            }
            "aB" => {
                let frame: u32 = f[2].parse().unwrap();
                let factor = u64::from_str_radix(f[4], 16).unwrap();
                let offset = u64::from_str_radix(f[5], 16).unwrap();
                if f[3] == "L" {
                    blip.insert(frame, (factor, offset));
                }
                let pending: Vec<i32> = f[8].split(',').map(|x| x.parse().unwrap()).collect();
                let side = usize::from(f[3] == "R");
                let integrator = f[7].parse().unwrap();
                resume.insert((frame, side), (factor, offset, integrator, pending));
            }
            _ => {}
        }
    }
    // Les mélanges d'une image entière : (décalage d'avant + BlipTimer × factor) mod 2⁵² =
    // décalage d'après, BlipTimer multiple de 512 (une seule solution).
    let frame_mixes = |frame: u32| -> u32 {
        let (factor, before) = blip[&frame];
        let (_, after) = blip[&(frame + 1)];
        let mask = (1u64 << 52) - 1;
        let found: Vec<u32> = (0..8192u32)
            .filter(|&k| {
                before.wrapping_add((u64::from(k) * 512).wrapping_mul(factor)) & mask == after
            })
            .collect();
        assert_eq!(found.len(), 1, "image {frame} : mélanges {found:?}");
        found[0]
    };

    // 3. Le rejeu.
    let (first, _) = ours[0];
    let start = turns[&first].enter.as_ref().expect("photo de départ");
    let mut chip = Chip::new();
    chip.voices = start.voices;
    chip.last = start.last;
    let chip_at_start = chip.clone();
    assert!(
        chip.voices.iter().all(|v| v.control >> 31 == 0),
        "au départ du juge, une voix joue encore"
    );
    let (mut frame, mut timer) = start.when;
    let mut mixes = 0u64;
    // Partie 4c : nos points passent par blip_buf comme dans melonDS, à partir de la première
    // image entière (blip_buf repris de l'état relevé à la fin de l'image de départ).
    let mut blips: Option<[Blip; 2]> = None;
    let mut sound: Vec<[i16; 2]> = Vec::new();
    let first_frame = frame + 1;
    let mut points: Vec<[i16; 2]> = Vec::new();
    let mix = |chip: &mut Chip, blips: &mut Option<[Blip; 2]>, at: u32| {
        let before = chip.last;
        let out = chip.mix(&samples);
        if let Some(b) = blips.as_mut() {
            for side in 0..2 {
                if out[side] != before[side] {
                    b[side].add_delta(at, i32::from(out[side]) - i32::from(before[side]));
                }
            }
        }
        out
    };
    let mut advance = |chip: &mut Chip, to: When| {
        while frame < to.0 {
            // Le dernier BlipTimer de l'image : la photo suivante peut en être après.
            let end = frame_mixes(frame) * 512;
            for t in (timer..end).step_by(512) {
                points.push(mix(chip, &mut blips, t + 512));
                mixes += 1;
            }
            match blips.as_mut() {
                Some(b) => {
                    b[0].end_frame(end);
                    b[1].end_frame(end);
                    let (l, r) = (b[0].read_all(), b[1].read_all());
                    sound.extend(l.into_iter().zip(r).map(|(l, r)| [l, r]));
                }
                None => {
                    let side = |s: usize| {
                        let (factor, offset, integrator, pending) = &resume[&(frame + 1, s)];
                        Blip::resume(*factor, *offset, *integrator, pending)
                    };
                    blips = Some([side(0), side(1)]);
                }
            }
            frame += 1;
            timer = 0;
        }
        assert!(to.1 >= timer, "le temps recule : {to:?} après {timer}");
        for t in (timer..to.1).step_by(512) {
            points.push(mix(chip, &mut blips, t + 512));
            mixes += 1;
        }
        timer = to.1;
    };
    let (mut photos, mut writes, mut sounding) = (0, 0, 0);
    for (number, ours) in &ours {
        let turn = &turns[number];
        let at = |what: String| format!("tour {number}, {what}");
        let check = |chip: &Chip, photo: &Photo, label: &str| {
            for (n, (a, b)) in chip.voices.iter().zip(&photo.voices).enumerate() {
                compare(a, b)
                    .unwrap_or_else(|e| panic!("{}", at(format!("{label}, voix {n} : {e}"))));
            }
            assert_eq!(
                chip.last,
                photo.last,
                "{}",
                at(format!("{label}, dernière sortie"))
            );
        };
        let enter = turn.enter.as_ref().expect("photo d'entrée");
        advance(&mut chip, enter.when);
        check(&chip, enter, "entrée");
        let leave = turn.leave.as_ref().expect("photo de sortie");
        let (starts, others): (Vec<&Write>, Vec<&Write>) =
            ours.iter().partition(|w| matches!(w, Write::Start { .. }));
        assert_eq!(
            others.len(),
            turn.writes.len(),
            "{}",
            at("nombre d'écritures".into())
        );
        assert_eq!(
            others.len(),
            turn.stores.len(),
            "{}",
            at("écritures datées".into())
        );
        for ((w, (kind, values)), (store, channel, when)) in
            others.iter().zip(&turn.writes).zip(&turn.stores)
        {
            let (k, v) = as_line(w);
            let same = k == kind
                && k == store
                && v.len() == values.len()
                && v[0] == Some(*channel)
                && v.iter().zip(values).all(|(a, b)| a.is_none_or(|a| a == *b));
            assert!(
                same,
                "{}",
                at(format!(
                    "écriture : nous {w:?}, le pilote {kind} {values:x?}"
                ))
            );
            advance(&mut chip, *when);
            chip.write(w);
            writes += 1;
        }
        // Les bits de départ, chacun à son instant.
        for w in starts {
            let &Write::Start { channel } = w else {
                unreachable!()
            };
            let (when, byte) = turn
                .starts
                .get(&u32::from(channel))
                .copied()
                .unwrap_or_else(|| {
                    panic!(
                        "{}",
                        at(format!("départ du canal {channel} absent du relevé"))
                    )
                });
            assert_ne!(
                byte & 0x80,
                0,
                "{}",
                at(format!("départ du canal {channel}"))
            );
            advance(&mut chip, when);
            chip.write(w);
            writes += 1;
        }
        advance(&mut chip, leave.when);
        check(&chip, leave, "sortie");
        photos += 2;
        sounding += chip.voices.iter().filter(|v| v.control >> 31 != 0).count();
    }
    println!(
        "{photos} photos de melonDS, {writes} écritures, {mixes} mélanges ({:.1} s), {sounding} états de voix en marche identiques",
        mixes as f64 * MIX_CYCLES as f64 / 33_513_982.0
    );
    assert!(photos > 10_000, "trop peu de photos : {photos}");

    // 4. Partie 4c : nos points, passés par blip_buf, contre le WAV de BizHawk.
    if let Some(wav) = read_wav(WAV) {
        compare_wav(&wav, &sound, first_frame);
    }
    Some(ChipFilm {
        points,
        writes: ours,
        musician,
        chip: chip_at_start,
        replay: start_film,
    })
}

/// Partie 4c : `sound`, nos points passés par `blip_buf` depuis l'image `first_frame`, contre
/// le WAV.
fn compare_wav(wav: &[[i16; 2]], sound: &[[i16; 2]], first_frame: u32) {
    // Le WAV commence avant le relevé : on cherche où tombe notre premier passage animé.
    let window = 512;
    let k0 = (0..sound.len() - window)
        .find(|&k| sound[k..k + window].iter().any(|s| *s != sound[k]))
        .expect("notre son est plat");
    let found: Vec<usize> = (0..wav.len() - window)
        .filter(|&i| wav[i..i + window] == sound[k0..k0 + window])
        .collect();
    assert_eq!(
        found.len(),
        1,
        "notre son se retrouve {} fois dans le WAV",
        found.len()
    );
    let offset = found[0] - k0;
    let theirs = &wav[offset..(offset + sound.len()).min(wav.len())];
    if let Some(k) = (0..theirs.len()).find(|&k| theirs[k] != sound[k]) {
        panic!(
            "point {k} (image {}) : nous {:?}, le WAV {:?}",
            first_frame as usize + k / 735,
            &sound[k..(k + 4).min(sound.len())],
            &theirs[k..(k + 4).min(theirs.len())]
        );
    }
    println!(
        "{} points à 44 100 Hz ({:.1} s) identiques au WAV de BizHawk, depuis l'image {first_frame}",
        theirs.len(),
        theirs.len() as f64 / 44_100.0
    );
    assert!(theirs.len() > 1_000_000, "trop peu de points comparés");
}

const WAV: &str = "traces/audio/stage001_puce.wav";

/// Les points (gauche, droite) d'un WAV 16 bits stéréo.
fn read_wav(path: &str) -> Option<Vec<[i16; 2]>> {
    let bytes = std::fs::read(crate::files::repo_root().join(path)).ok()?;
    assert_eq!(&bytes[..4], b"RIFF", "{path} : pas un WAV");
    let mut at = 12;
    while at + 8 <= bytes.len() {
        let size = u32::from_le_bytes(bytes[at + 4..at + 8].try_into().unwrap()) as usize;
        if &bytes[at..at + 4] == b"data" {
            let data = &bytes[at + 8..(at + 8 + size).min(bytes.len())];
            let (pairs, _) = data.as_chunks::<4>();
            return Some(
                pairs
                    .iter()
                    .map(|p| {
                        [
                            i16::from_le_bytes([p[0], p[1]]),
                            i16::from_le_bytes([p[2], p[3]]),
                        ]
                    })
                    .collect(),
            );
        }
        at += 8 + size + size % 2;
    }
    panic!("{path} : pas de données");
}
