//! Le juge de l'horloge du son (EXP-057, palier 5, pas 5b) : le combat de `stage001` du relevé
//! de la puce (`traces/launch_film_stage001_puce_son.log`), rejoué par [`Arm7`] seul.
//!
//! Image : au palier 4, chaque écriture et chaque mélange étaient placés là où le relevé les
//! avait vus. Ici, on ne donne à l'horloge que ce que fait l'ARM9 (appels à NitroSystem, envois)
//! à ses instants relevés ; tics, lecture des commandes, écritures et mélanges, l'horloge les
//! place elle-même. On compare :
//!
//! - ses écritures, dans l'ordre, à celles du vrai pilote (le juge du séquenceur) ;
//! - ses points, mélange par mélange, aux points exacts du juge de la puce (identiques à
//!   melonDS et au WAV).
//!
//! Départ : le premier tour du juge du séquenceur (pilote au repos), au même musicien et à la
//! même puce ; le temps 0 de l'horloge est l'entrée de ce tour (ligne `aU`). Sans ROM ou sans
//! relevé : test ignoré.

use std::sync::Arc;

use hadron_audio::chip::MIX_CYCLES;
use hadron_audio::clock::{ARRIVAL, TIC_CYCLES};
use hadron_audio::nitro::Nitro;
use hadron_audio::tables::DriverTables;
use hadron_audio::{Arm7, Samples};
use hadron_formats::read_sound_archive;

use crate::chip_film::{PATH, chip_film};
use crate::driver_film::{Arm9, arm9_events};
use crate::files::{rom, trace};
use crate::nitro_film::apply_call;

/// `SndHeapFlushAndWaitForArm7` : l'envoi qui réveille l'ARM7.
const HEAP_FLUSH: u32 = 0x020A_DB84;

/// Le premier mélange compté après l'entrée du tour de départ, en cycles. Le relevé date les
/// mélanges, pas les cycles : c'est la valeur qui accorde le mieux nos points aux points exacts
/// (plateau de 1 160 à 1 230 ; à 1 024, les départs de note tombent un mélange trop tôt).
const MIX_PHASE: u64 = 1_200;

#[test]
fn the_clock_plays_the_stage001_fight_like_the_chip() {
    let Some(film) = chip_film() else { return };
    let (Some(rom), Some(log)) = (rom(), trace(PATH)) else {
        return;
    };
    let sdat: Arc<[u8]> = Arc::from(rom.file("music/sound_data.sdat").expect("archive son").data);
    let archive = read_sound_archive(&sdat).expect("archive son lisible");
    let samples = Samples::from_sdat(&sdat, &archive).expect("ondes");
    let tables = DriverTables::from_arm7(rom.arm7_data()).expect("tables du pilote");

    // Le temps de l'horloge : celui du relevé, décalé pour que les envois d'avant le départ
    // restent positifs.
    const SHIFT: u64 = 100_000_000;
    let start = &film.replay;
    let t0 = start.entered;
    // Les entrées des tours à tic, à partir du départ. Les cycles du relevé dérivent par
    // rapport à l'horloge de l'ARM7 (≈ 0,03 cycle par tic) : chaque instant relevé est compté
    // depuis l'entrée du dernier tour à tic, posée sur notre tic correspondant.
    let mut entered = 0;
    let tics: Vec<u64> = log
        .lines()
        .map(|l| l.split(';').collect::<Vec<_>>())
        .filter_map(|f| match f[0] {
            "aU" => {
                entered = f[4].parse::<u64>().expect("cycles");
                None
            }
            "aM" if f[4] == "1" && entered >= t0 => Some(entered),
            _ => None,
        })
        .collect();
    let first_tic = tics[0];
    let at = |cycles: u64| -> u64 {
        match tics.partition_point(|&e| e <= cycles) {
            0 => cycles + SHIFT - t0,
            k => SHIFT + (first_tic - t0) + (k as u64 - 1) * TIC_CYCLES + (cycles - tics[k - 1]),
        }
    };

    let mut arm7 = Arm7::new(tables, samples);
    arm7.sequencer = film.musician.clone();
    arm7.chip = film.chip.clone();
    arm7.record_writes();
    // Le tour de départ est fait tout de suite : par le tic, ou par le réveil.
    let wake = (!start.tic).then_some(SHIFT);
    arm7.set_clock(SHIFT, at(first_tic), SHIFT + MIX_PHASE, wake);
    for (cycles, batch) in &start.mail {
        arm7.send_at(at(*cycles), batch.clone());
    }
    let mut points: Vec<[i16; 2]> = Vec::new();

    // Les tours du relevé : (lecture selon notre règle, lecture relevée). Un envoi est lu au
    // premier tour dont la lecture relevée le suit de plus de 1 500 cycles (pas 3f2, vérifiée
    // sur tous les envois) ; notre règle (`ARRIVAL` après l'envoi) peut se tromper quand
    // l'envoi tombe là où son arrivée varie : ces envois-là sont replacés juste entre les deux
    // lectures, et comptés.
    let mut reads: Vec<(u64, u64)> = Vec::new();
    let mut costs: Vec<u64> = Vec::new();
    for f in log.lines().map(|l| l.split(';').collect::<Vec<_>>()) {
        match f[0] {
            "aU" => costs.push(f[4].parse::<u64>().expect("cycles") + 484),
            "aW" => {
                *costs.last_mut().expect("tour") += match f[4] {
                    "V" => 82,
                    "X" => 59,
                    "S" => 119,
                    other => panic!("écriture {other}"),
                }
            }
            "aP" => reads.push((*costs.last().expect("tour"), f[4].parse().expect("cycles"))),
            _ => {}
        }
    }
    // L'instant d'un envoi sur notre horloge, replacé s'il le faut.
    let placed = |sent: u64| -> u64 {
        let k = reads.partition_point(|&(_, read)| read <= sent + 1_500);
        let (ours_before, ours) = (at(reads[k - 1].0), at(reads[k].0));
        // De quoi couvrir l'écart entre nos tics et les entrées relevées des tours (±64).
        const MARGIN: u64 = 100;
        at(sent).clamp(ours_before + MARGIN - ARRIVAL, ours - MARGIN - ARRIVAL)
    };
    let mut moved = 0;

    let mut nitro = start.nitro.clone();
    let mut undated = start.undated.clone();
    let (mut sends, mut wakes, mut ours_woke) = (0, 0, 0);
    for (cycles, event) in &arm9_events(&log)[start.next_event..] {
        // L'horloge avance jusqu'à l'instant de ce que fait l'ARM9.
        if at(*cycles) > arm7.now() {
            arm7.run(at(*cycles) - arm7.now(), &mut points)
                .expect("horloge");
        }
        match event {
            Arm9::Main { .. } => {
                if let Some(n) = nitro.as_mut() {
                    n.main(arm7.playing());
                    undated.extend(n.take_sent());
                }
            }
            Arm9::Call { kind, caller, args } => {
                if let Some(n) = nitro.as_mut() {
                    apply_call(n, kind, *caller, args);
                    undated.extend(n.take_sent());
                }
            }
            Arm9::GroupVolume { group, volume } => {
                if let Some(n) = nitro.as_mut() {
                    n.set_group_volume(*group, *volume);
                }
            }
            Arm9::Flush { caller } => {
                let wake = *caller == HEAP_FLUSH;
                // Notre NitroSystem réveille l'ARM7 aux mêmes envois que le jeu (le
                // chargement des sons, lui, n'est pas joué : il réveille sans nous).
                if nitro.as_mut().is_some_and(Nitro::take_woke) {
                    assert!(wake, "réveil de trop à {cycles}");
                    ours_woke += 1;
                }
                wakes += usize::from(wake);
                let sent = placed(*cycles);
                moved += usize::from(sent != at(*cycles) && !undated.is_empty());
                for batch in undated.drain(..) {
                    arm7.send_at(sent, batch);
                    sends += 1;
                }
                if wake {
                    arm7.send(Vec::new(), true);
                }
            }
        }
    }
    // Jusqu'au dernier point exact.
    let missing = film.points.len().saturating_sub(points.len()) as u64;
    arm7.run(missing * MIX_CYCLES, &mut points)
        .expect("horloge");

    // 1. Les écritures, dans l'ordre.
    let ours = arm7.take_recorded();
    let theirs: Vec<_> = film
        .writes
        .iter()
        .flat_map(|(_, w)| w.iter().copied())
        .collect();
    let n = ours.len().min(theirs.len());
    if let Some(k) = (0..n).find(|&k| ours[k] != theirs[k]) {
        // Le tour du pilote où tombe cette écriture.
        let mut seen = 0;
        let turn = film
            .writes
            .iter()
            .find(|(_, w)| {
                seen += w.len();
                seen > k
            })
            .map(|(number, _)| *number);
        panic!(
            "écriture {k} (tour {turn:?} du pilote) : nous {:?}, le pilote {:?}",
            &ours[k..(k + 3).min(n)],
            &theirs[k..(k + 3).min(n)]
        );
    }

    // 2. Les points : combien sont identiques au bit près, et l'écart moyen des autres (sur
    // 32 768, l'échelle d'un point).
    let m = points.len().min(film.points.len());
    let (mut same, mut gap, mut worst) = (0usize, 0i64, 0i32);
    for (ours, exact) in points[..m].iter().zip(&film.points[..m]) {
        if ours == exact {
            same += 1;
        }
        for side in 0..2 {
            let d = (i32::from(ours[side]) - i32::from(exact[side])).abs();
            gap += i64::from(d);
            worst = worst.max(d);
        }
    }
    println!(
        "{sends} envois ({moved} replacés), {wakes} réveils (dont {ours_woke} par notre NitroSystem), {n} écritures sur {} identiques au pilote ; {same} points sur {m} identiques aux points exacts ({:.1} %), écart moyen {:.2}, le plus grand {worst}",
        theirs.len(),
        100.0 * same as f64 / m as f64,
        gap as f64 / (2 * m) as f64
    );
    assert_eq!(n, theirs.len(), "écritures manquantes");
    // La règle de l'arrivée : seuls les envois de la zone floue sont replacés (mesure du pas
    // 5b : 4 sur 1 188, dont 3 à moins de 100 cycles de la limite).
    assert!(moved <= 4, "envois replacés : {moved} sur {sends}");
    assert!(m > 1_000_000, "trop peu de points comparés : {m}");
    // Garde-fou : la mesure du pas 5b (83,7 %).
    assert!(same * 100 > m * 83, "points identiques : {same} sur {m}");
}
