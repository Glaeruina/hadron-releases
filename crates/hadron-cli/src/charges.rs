//! `hadron charges` : l'inventaire des attaques chargées (Phase 8, sous-étape 3, pas 1).
//!
//! Image : avant d'ouvrir le moteur, on relève les réglages inscrits sur la plaque de chaque
//! machine. Pour chaque fiche `perform/body/<corps>.bin`, une ligne :
//! - l'animation de la case 32 de sa table (`ATK_…`, une par corps ou presque) ;
//! - les champs `0x240`, `0x248`, puis le bloc `0x270..0x2A3` ([`ChargeBlock`]), chacun
//!   affiché dans l'unité que suggèrent ses valeurs : `fx32` en décimal, angles en degrés
//!   (65 536 crans = 360°), compteurs tels quels. Rôles et unités : code lu (EXP-031,
//!   [`ChargeBlock`]).
//!
//! Suivent : les fiches dont le bloc est identique (un relevé vaudra pour toutes), les
//! valeurs prises par chaque champ, et la vérification des zones à zéro. Avec `--redux`, les
//! champs que le patch Redux change, fiche par fiche (à recouper avec son readme).

use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use anyhow::Context;
use hadron_formats::{BODY_SIZE, Body, ChargeBlock, fx_to_f32, read_exact};
use hadron_rom::Rom;

/// La case de la table des animations qui porte l'animation d'attaque (`ATK_SP07` pour
/// `SP_07`) `[CRA]` : relevé des 62 tables `body_motion_lo`, 2026-11-17.
const ATTACK_SLOT: usize = 32;

/// Comment afficher un champ.
#[derive(Clone, Copy)]
enum Unit {
    /// Entier tel quel.
    Raw,
    /// `fx32` : 4 096 = 1,0.
    Fx,
    /// Angle en crans : 65 536 = un tour.
    Angle,
}

/// Les champs affichés : en-tête de colonne (le décalage), unité, valeur. Noms des rôles :
/// voir [`ChargeBlock`] (EXP-031).
fn fields(body: &Body) -> [(&'static str, Unit, i64); 21] {
    let c: &ChargeBlock = &body.charge;
    [
        ("240", Unit::Fx, body.value_240.into()),
        ("248", Unit::Fx, body.value_248.into()),
        ("flags", Unit::Raw, c.flags.into()),
        ("figé", Unit::Raw, c.frozen_phases.into()),
        ("dégâts", Unit::Raw, c.damage.into()),
        ("anim", Unit::Raw, c.alt_animation.into()),
        ("projV", Unit::Fx, c.knock_speed.into()),
        ("proj°", Unit::Angle, signed(c.knock_angle)),
        ("vire°", Unit::Angle, signed(c.max_turn)),
        ("v0", Unit::Fx, c.phase_speed[0].into()),
        ("v1", Unit::Fx, c.phase_speed[1].into()),
        ("v2", Unit::Fx, c.phase_speed[2].into()),
        ("pas0", Unit::Raw, c.phase_steps[0].into()),
        ("pas1", Unit::Raw, c.phase_steps[1].into()),
        ("pas2", Unit::Raw, c.phase_steps[2].into()),
        ("a0°", Unit::Angle, signed(c.phase_angle[0])),
        ("a1°", Unit::Angle, signed(c.phase_angle[1])),
        ("a2°", Unit::Angle, signed(c.phase_angle[2])),
        ("rayon", Unit::Fx, c.sphere_radius.into()),
        ("avant", Unit::Fx, c.sphere_forward.into()),
        ("haut", Unit::Fx, c.sphere_lift.into()),
    ]
}

/// Un angle `u16` (un tour = 65 536 crans) lu comme signé : −20° plutôt que 340°, pour
/// l'affichage et pour trier les valeurs prises.
fn signed(angle: u16) -> i64 {
    // `as i16` garde les 16 bits et les relit en complément à deux : 61 895 → −3 641.
    i64::from(angle as i16)
}

/// Une valeur dans son unité, sur 7 caractères.
fn show(unit: Unit, value: i64) -> String {
    match unit {
        Unit::Raw => format!("{value:>7}"),
        // `fx_to_f32` prend un `i32` : les champs `fx32` en sont tous.
        Unit::Fx => format!("{:>7.3}", fx_to_f32(value as i32)),
        Unit::Angle => format!("{:>7.1}", value as f64 * 360.0 / 65_536.0),
    }
}

/// Les fiches `body` d'une ROM, par nom court, avec leurs octets.
fn load(rom: &Rom) -> anyhow::Result<BTreeMap<String, (Vec<u8>, Body)>> {
    let mut bodies = BTreeMap::new();
    for file in rom.files() {
        let Some(name) = file
            .path
            .strip_prefix("perform/body/")
            .and_then(|p| p.strip_suffix(".bin"))
        else {
            continue;
        };
        let bytes = crate::plain_file(rom, file.path)?;
        let body: Body = read_exact(&bytes, BODY_SIZE).with_context(|| file.path.to_string())?;
        bodies.insert(name.to_owned(), (bytes, body));
    }
    Ok(bodies)
}

pub fn run(rom: &Rom, redux: Option<&Path>) -> anyhow::Result<()> {
    let bodies = load(rom)?;

    // 1. Une ligne par corps.
    let first = &bodies.values().next().context("aucune fiche")?.1;
    let header: Vec<String> = fields(first)
        .iter()
        .map(|(name, _, _)| format!("{name:>7}"))
        .collect();
    println!("{:<6} {:<9} {}", "corps", "case 32", header.join(""));
    for (name, (_, body)) in &bodies {
        let table = hadron_assets::body_motion_names(rom, name)
            .with_context(|| format!("table de {name}"))?;
        let attack = table.get(ATTACK_SLOT).map_or("-", String::as_str);
        let values: Vec<String> = fields(body)
            .iter()
            .map(|&(_, unit, value)| show(unit, value))
            .collect();
        println!("{name:<6} {attack:<9} {}", values.join(""));
    }

    // 2. Les blocs identiques : `ChargeBlock` dérive `Hash` et `Eq`, il sert de clé d'un
    //    `HashMap` (un `BTreeMap` voudrait `Ord`, et ordonner deux blocs n'a pas de sens).
    let mut twins: HashMap<&ChargeBlock, Vec<&str>> = HashMap::new();
    for (name, (_, body)) in &bodies {
        twins.entry(&body.charge).or_default().push(name);
    }
    // Les noms arrivent dans l'ordre alphabétique (celui du `BTreeMap` des fiches) ; on trie
    // les groupes pour une sortie stable d'une exécution à l'autre.
    let mut copies: Vec<String> = twins
        .values()
        .filter(|names| names.len() > 1)
        .map(|names| names.join(" = "))
        .collect();
    copies.sort();
    println!(
        "\n{} blocs différents pour {} fiches ; copies : {}",
        twins.len(),
        bodies.len(),
        copies.join(" ; ")
    );

    // 3. Les valeurs prises par chaque champ (peu de valeurs : un choix parmi des genres ?).
    println!("\nvaleurs prises (nombre, plus petite, plus grande) :");
    for (column, &(field, unit, _)) in fields(first).iter().enumerate() {
        let mut seen: Vec<i64> = bodies
            .values()
            .map(|(_, body)| fields(body)[column].2)
            .collect();
        seen.sort();
        seen.dedup();
        let few = if seen.len() <= 8 {
            let list: Vec<String> = seen.iter().map(i64::to_string).collect();
            format!("  [{}]", list.join(" "))
        } else {
            String::new()
        };
        println!(
            "  {field:>4} : {:>2} valeurs, {} à {}{few}",
            seen.len(),
            show(unit, seen[0]).trim(),
            show(unit, seen[seen.len() - 1]).trim(),
        );
    }

    // 4. La zone supposée vide, vérifiée sur les octets bruts.
    let busy: Vec<&str> = bodies
        .iter()
        .filter(|(_, (bytes, _))| bytes[0x24C..0x270].iter().any(|&b| b != 0))
        .map(|(name, _)| name.as_str())
        .collect();
    println!(
        "zone 0x24C..0x270 : {}",
        if busy.is_empty() {
            "à zéro dans toutes les fiches".to_owned()
        } else {
            format!("non nulle dans {}", busy.join(", "))
        }
    );

    // 5. Ce que Redux change, champ par champ.
    if let Some(path) = redux {
        let redux_rom = crate::open(path)?;
        let redux = load(&redux_rom)?;
        println!("\nchangements de Redux (avant → après) :");
        for (name, (_, body)) in &bodies {
            let Some((_, patched)) = redux.get(name) else {
                println!("  {name} : absent de Redux");
                continue;
            };
            // L'animation de la case 32, avant et après le patch.
            let attack = |rom: &Rom| {
                hadron_assets::body_motion_names(rom, name)
                    .ok()
                    .and_then(|table| table.get(ATTACK_SLOT).cloned())
                    .unwrap_or_default()
            };
            let (before, after) = (attack(rom), attack(&redux_rom));
            let mut changes: Vec<String> = Vec::new();
            if before != after {
                changes.push(format!("case 32 {before}→{after}"));
            }
            changes.extend(
                fields(body)
                    .iter()
                    .zip(fields(patched).iter())
                    .filter(|(before, after)| before.2 != after.2)
                    .map(|(&(field, unit, before), &(_, _, after))| {
                        format!(
                            "{field} {}→{}",
                            show(unit, before).trim(),
                            show(unit, after).trim()
                        )
                    }),
            );
            if !changes.is_empty() {
                println!("  {name:<6} {}", changes.join(", "));
            }
        }
    }
    Ok(())
}
