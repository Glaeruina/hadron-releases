//! La puce géométrique contre le jeu (EXP-019, relevé 11, `tools/bizhawk-lua/gx_probe.lua`).
//!
//! Le relevé note, pendant le calcul de la pose de notre Robo, **chaque mot** écrit dans la
//! file de commandes de la puce (`0x04000400`, lignes `G;…;00;…`) ou directement dans ses
//! registres de matrices (`0x04000440` à `0x04000470`). On rejoue tout cela dans
//! [`GeometryEngine`], puis on compare avec les matrices que le jeu relit (lignes `M`) :
//! - `gauche` et `dos` : la matrice de position du moment (le jeu met la projection à
//!   l'identité avant de lire la matrice de découpe : il relit donc la position) ;
//! - `canon` : la case 25 (`0x19`) de la pile, que le jeu reprend juste avant `UpdateGun`.
//!
//! Sans `traces/gx_probe.log`, le test l'annonce et se termine.

use std::collections::VecDeque;

use hadron_fx::geometry::GeometryEngine;

use crate::files::trace;

/// Nombre de paramètres de chaque commande de la puce [DS][SOURCE GBATEK, « DS 3D Geometry
/// Commands »] ; `None` pour un numéro inconnu.
fn parameters(command: u8) -> Option<usize> {
    Some(match command {
        0x00 | 0x11 | 0x15 | 0x41 => 0,
        0x10 | 0x12 | 0x13 | 0x14 => 1,
        0x16 | 0x18 => 16,
        0x17 | 0x19 => 12,
        0x1A => 9,
        0x1B | 0x1C => 3,
        0x20..=0x2B => match command {
            0x23 => 2,
            _ => 1,
        },
        0x30..=0x33 => 1,
        0x34 => 32,
        0x40 | 0x50 | 0x60 | 0x72 => 1,
        0x70 => 3,
        0x71 => 2,
        _ => return None,
    })
}

/// Exécute une commande complète ; on ne s'occupe que des matrices.
fn execute(ge: &mut GeometryEngine, command: u8, p: &[i32]) {
    let a = |n: usize| -> Vec<i32> { p[..n].to_vec() };
    match command {
        0x10 => ge.set_mode(p[0] as u32),
        0x11 => ge.push(),
        0x12 => ge.pop(p[0] as u32),
        0x13 => ge.store(p[0] as u32),
        0x14 => ge.restore(p[0] as u32),
        0x15 => ge.identity(),
        0x16 => ge.load_4x4(&a(16).try_into().unwrap()),
        0x17 => ge.load_4x3(&a(12).try_into().unwrap()),
        0x18 => ge.mult_4x4(&a(16).try_into().unwrap()),
        0x19 => ge.mult_4x3(&a(12).try_into().unwrap()),
        0x1A => ge.mult_3x3(&a(9).try_into().unwrap()),
        0x1B => ge.scale([p[0], p[1], p[2]]),
        0x1C => ge.translate([p[0], p[1], p[2]]),
        _ => {}
    }
}

/// La file de commandes : un mot de commandes (jusqu'à 4 numéros, octet du bas d'abord), puis
/// les paramètres de chacune, dans l'ordre.
#[derive(Default)]
struct Fifo {
    /// Les commandes du mot en cours, avec leurs paramètres déjà reçus.
    pending: VecDeque<(u8, Vec<i32>)>,
}

impl Fifo {
    fn word(&mut self, ge: &mut GeometryEngine, value: i32) {
        if self.pending.is_empty() {
            // Un nouveau mot de commandes. Les octets nuls sont des « rien » (NOP).
            for k in 0..4 {
                let command = (value as u32 >> (8 * k)) as u8;
                if command != 0 {
                    parameters(command).unwrap_or_else(|| panic!("commande {command:#04X}"));
                    self.pending.push_back((command, Vec::new()));
                }
            }
        } else {
            self.pending.front_mut().unwrap().1.push(value);
        }
        // Exécute, dans l'ordre, les commandes dont tous les paramètres sont arrivés.
        while let Some((command, params)) = self.pending.front() {
            if params.len() < parameters(*command).unwrap() {
                break;
            }
            let (command, params) = self.pending.pop_front().unwrap();
            execute(ge, command, &params);
        }
    }
}

#[test]
fn the_geometry_engine_replays_the_game() {
    let Some(text) = trace("traces/gx_probe.log") else {
        return;
    };
    let mut ge = GeometryEngine::default();
    let mut fifo = Fifo::default();
    // Écritures directes dans un registre : un paramètre par écriture (registre → commande).
    let mut direct: Option<(u8, Vec<i32>)> = None;
    let mut checked = std::collections::BTreeMap::<&str, usize>::new();
    let mut skipped = 0;
    for line in text.lines() {
        let f: Vec<&str> = line.split(';').collect();
        match f[0] {
            "G" => {
                let offset = u8::from_str_radix(f[2], 16).unwrap();
                let value: i32 = f[3].parse().unwrap();
                // Écritures notées depuis l'ITCM (`0x01FF8628`) et l'entrée des interruptions
                // du BIOS (`0xFFFF0014`), une seule fois (image 4462), au milieu d'un vidage
                // du tampon, avec des valeurs de contrôle de DMA (`0x5014…`) : une
                // interruption que le guet confond avec une écriture dans nos registres
                // (hors d'atteinte : comportement du guet de l'émulateur, jamais éclairci ; ces
                // écritures sont sautées). Toutes les vraies commandes viennent du programme principal.
                let pc = u32::from_str_radix(f[4], 16).unwrap();
                if !(0x0200_0000..0x0240_0000).contains(&pc) {
                    skipped += 1;
                    continue;
                }
                if offset == 0 {
                    fifo.word(&mut ge, value);
                    continue;
                }
                // 0x04000440 + 4·k : la commande 0x10 + k.
                let command = 0x10 + (offset - 0x40) / 4;
                let (cmd, params) = direct.get_or_insert((command, Vec::new()));
                assert_eq!(*cmd, command, "écritures directes mêlées");
                if parameters(command).unwrap() > 0 {
                    params.push(value);
                }
                if params.len() >= parameters(command).unwrap() {
                    let (command, params) = direct.take().unwrap();
                    execute(&mut ge, command, &params);
                }
            }
            "M" => {
                let game: Vec<i32> = f[3..15].iter().map(|s| s.parse().unwrap()).collect();
                let ours = match f[2] {
                    "canon" => ge.position_stack[0x19].to_4x3(),
                    _ => ge.position.to_4x3(),
                };
                assert_eq!(ours.to_vec(), game, "matrice {} de l'image {}", f[2], f[1]);
                *checked.entry(f[2]).or_default() += 1;
            }
            _ => {}
        }
    }
    eprintln!("matrices identiques : {checked:?} ; écritures écartées : {skipped}");
    assert_eq!(skipped, 5);
    assert!(checked.values().all(|&n| n > 0));
}
