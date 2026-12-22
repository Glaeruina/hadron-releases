//! `hadron-fx` contre les relevés réels d'EXP-010 (partie B) : chaque ligne du journal
//! `traces/fx_trace.log` (entrées et résultat du jeu) doit être reproduite au bit près.
//!
//! Le journal reste hors du dépôt (mesures locales) : sans lui, le test l'annonce et s'arrête.
//! Format d'une ligne : `image;fonction;entrées…;=;sorties…` (nombres décimaux signés).

use std::path::PathBuf;

use hadron_fx::{Angle, Fx32, Vec3, hardware};

/// Une ligne du journal : nom de la fonction, entrées, sorties.
struct Call {
    name: String,
    inputs: Vec<i64>,
    outputs: Vec<i64>,
}

/// Les appels relevés dans `traces/<name>`, ou `None` si le journal est absent.
fn read_trace(name: &str) -> Option<Vec<Call>> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../traces")
        .join(name);
    let text = std::fs::read_to_string(path).ok()?;
    let calls = text
        .lines()
        .filter_map(|line| {
            let fields: Vec<&str> = line.split(';').collect();
            let equals = fields.iter().position(|f| *f == "=")?;
            let numbers = |range: &[&str]| {
                range
                    .iter()
                    .map(|f| f.parse().unwrap())
                    .collect::<Vec<i64>>()
            };
            Some(Call {
                name: fields.get(1)?.to_string(),
                inputs: numbers(&fields[2..equals]),
                outputs: numbers(&fields[equals + 1..]),
            })
        })
        .collect();
    Some(calls)
}

/// Un `Fx32` à partir d'une valeur du journal.
fn fx(value: i64) -> Fx32 {
    Fx32::from_raw(i32::try_from(value).expect("valeur hors d'un i32"))
}

/// Un `Vec3` à partir de 3 valeurs du journal.
fn vec(values: &[i64]) -> Vec3 {
    Vec3::new(fx(values[0]), fx(values[1]), fx(values[2]))
}

/// Ce que `hadron-fx` calcule pour un appel relevé, dans le format des sorties du journal.
fn ours(call: &Call) -> Vec<i64> {
    let i = &call.inputs;
    let one = |v: Fx32| vec![i64::from(v.raw())];
    let three = |v: Vec3| v.raw().iter().map(|&c| i64::from(c)).collect();
    match call.name.as_str() {
        // FX_Div / FX_Inv : sorties = résultat, puis dénominateur relu dans le diviseur.
        "FX_Div" => vec![i64::from(fx(i[0]).div(fx(i[1])).raw()), i[1]],
        "FX_Inv" => vec![i64::from(fx(i[1]).inv().raw()), i[1]],
        // FX_Inv64 : le quotient brut (4096 · 2³²) / b, en deux mots de 32 bits (bas, haut).
        "FX_Inv64" => {
            let q = hardware::div_trunc(i[0] << 32, i[1]);
            vec![i64::from(q as i32), q >> 32]
        }
        "FX_Sqrt" => one(fx(i[0]).sqrt()),
        "VEC_Mag" => one(vec(&i[0..3]).length()),
        "VEC_Distance" => one(vec(&i[0..3]).distance(vec(&i[3..6]))),
        "VEC_DotProduct" => one(vec(&i[0..3]).dot(vec(&i[3..6]))),
        "VEC_CrossProduct" => three(vec(&i[0..3]).cross(vec(&i[3..6]))),
        "VEC_MultAdd" => three(Vec3::mul_add(fx(i[0]), vec(&i[1..4]), vec(&i[4..7]))),
        "VEC_Normalize" => three(vec(&i[0..3]).normalize()),
        "VEC_NormalizeOrUp" => three(vec(&i[0..3]).normalize_or_up()),
        "VEC_RotateY" | "VEC_RotateX" => {
            let angle = Angle::from_raw(u16::try_from(i[3]).expect("angle hors de 0..65535"));
            let v = vec(&i[0..3]);
            three(if call.name == "VEC_RotateY" {
                v.rotate_y(angle)
            } else {
                v.rotate_x(angle)
            })
        }
        // FX_Atan2 (EXP-017, relevé 11) : entrées y puis x ; sortie = angle (16 bits).
        "FX_Atan2" => vec![i64::from(Angle::atan2(fx(i[0]), fx(i[1])).raw())],
        other => panic!("fonction inconnue dans le journal : {other}"),
    }
}

#[test]
fn every_traced_call_matches_the_game() {
    check_trace("fx_trace.log");
}

/// Relevé 11 d'EXP-017 : `tools/bizhawk-lua/atan2_trace.lua`.
#[test]
fn every_traced_atan2_matches_the_game() {
    check_trace("atan2_trace.log");
}

fn check_trace(name: &str) {
    let Some(calls) = read_trace(name) else {
        eprintln!("traces/{name} absent : test ignoré.");
        return;
    };
    let mut per_function = std::collections::BTreeMap::<&str, usize>::new();
    for call in &calls {
        assert_eq!(
            ours(call),
            call.outputs,
            "{} {:?} : le jeu rend {:?}",
            call.name,
            call.inputs,
            call.outputs
        );
        *per_function.entry(call.name.as_str()).or_default() += 1;
    }
    for (name, n) in &per_function {
        eprintln!("{name:18} {n:5} appels reproduits au bit près");
    }
    eprintln!("total : {} appels", calls.len());
    assert!(!calls.is_empty(), "journal vide");
}
