//! Le son d'un combat de bout en bout (EXP-057, palier 5) : la musique du vrai combat de
//! `stage001`, de la demande aux points de la puce. Sans ROM : test ignoré.

use hadron_assets::{BattleSound, Loadout};
use hadron_sim::sound::{Music, SoundRequest};

use crate::files::rom;

/// Le jingle `SEQ_BATTLESTART`, puis la musique de l'arène (`SEQ_BASIC`) : chacune sonne, et
/// la musique de l'arène joue encore après 10 s.
#[test]
fn the_stage001_music_plays() {
    let Some(rom) = rom() else { return };
    let (ours, foe) = (Loadout::default(), Loadout::new("TF_01"));
    let mut sound = BattleSound::new(rom, [&ours, &foe], "stage001").expect("son du combat");
    let mut points = Vec::new();
    // Le jingle, puis 3 s.
    sound
        .turn(&[SoundRequest::Music(Music::BattleStart)], &mut points)
        .expect("tour");
    for _ in 0..90 {
        sound.turn(&[], &mut points).expect("tour");
    }
    let jingle = points.split_off(0);
    assert!(jingle.iter().any(|p| *p != jingle[0]), "jingle muet");
    // La musique de l'arène, puis 10 s.
    sound
        .turn(&[SoundRequest::Music(Music::Arena)], &mut points)
        .expect("tour");
    for _ in 0..300 {
        sound.turn(&[], &mut points).expect("tour");
    }
    let last_second = &points[points.len() - 32_728..];
    assert!(
        last_second.iter().any(|p| *p != last_second[0]),
        "SEQ_BASIC muette après 10 s"
    );
    assert_ne!(sound.arm7.playing(), 0, "aucun lecteur ne joue");
}
