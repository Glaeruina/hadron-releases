//! Ce que plusieurs tests de films partagent : la vue du pistolet (en-tête et dix cases),
//! lue dans le client ou dans une ligne `O` du jeu (format de `gun_trace.lua`).

use hadron_fx::Vec3;
use hadron_sim::gun::{Gun, ShotKind};

/// Ce qu'on compare du pistolet : l'en-tête, puis l'état, la phase, l'âge, la position et
/// la direction de chaque case.
pub type GunView = (
    Option<ShotKind>,
    u16,
    i16,
    i16,
    i32,
    i32,
    Vec<(u8, u8, u8, Vec3, Vec3)>,
);

pub fn view(gun: &Gun) -> GunView {
    let cases = gun
        .bullets
        .iter()
        .map(|b| (b.state.raw(), b.phase, b.age, b.position, b.direction))
        .collect();
    (
        gun.kind,
        gun.volleys_done,
        gun.since_volley,
        gun.timer,
        gun.recovery,
        gun.fired,
        cases,
    )
}

/// La même vue, lue dans une ligne `O` (format de `gun_trace.lua`).
pub fn view_of_line(f: &[&str]) -> GunView {
    let n = |s: &str| s.parse::<i64>().expect("nombre") as i32;
    let bytes =
        |words: &[&str]| -> Vec<u8> { words.iter().flat_map(|w| n(w).to_le_bytes()).collect() };
    let i16_at = |b: &[u8], o: usize| i16::from_le_bytes([b[o], b[o + 1]]);
    let i32_at = |b: &[u8], o: usize| i32::from_le_bytes(b[o..o + 4].try_into().unwrap());
    let vec_at =
        |b: &[u8], o: usize| Vec3::from_raw([i32_at(b, o), i32_at(b, o + 4), i32_at(b, o + 8)]);
    let h = bytes(&f[3..19]);
    let cases = (0..10)
        .map(|slot| {
            let b = bytes(&f[28 + 12 * slot..40 + 12 * slot]);
            (
                b[0x05],
                b[0x06],
                b[0x07],
                vec_at(&b, 0x18),
                vec_at(&b, 0x24),
            )
        })
        .collect();
    (
        ShotKind::from_raw(i16_at(&h, 0x04)),
        i16_at(&h, 0x06) as u16,
        i16_at(&h, 0x08),
        i16_at(&h, 0x0A),
        i32_at(&h, 0x14),
        i32_at(&h, 0x18),
        cases,
    )
}
