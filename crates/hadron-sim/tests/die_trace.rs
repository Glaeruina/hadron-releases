//! Les dés avant le tir contre le jeu (EXP-034, palier 3, pas 3b) : les huit lancements du
//! relevé 3 (`tools/bizhawk-lua/cube_flight.lua`).
//!
//! Le relevé donne, pour chaque appel du gestionnaire (`0x020EE770`), ses touches (ligne `I`),
//! puis chaque dé entier à l'entrée de sa mise à jour (lignes `D`, dé 0 puis dé 1). Le test joue
//! le canon avec les touches, et pour chaque dé : compare **tous** ses champs aux octets du jeu,
//! lui donne sa place de repos relevée (le bout du canon : calculé au pas 3b2), le met à jour ;
//! puis le rafraîchissement d'après l'appel. Jusqu'au tir (dés au mode 4 : le vol, pas 3c).
//!
//! Le relevé ne note pas la phase de l'arbitre : le minuteur du canon (75 tours) est lancé
//! quand le jeu, à l'appel suivant, est à l'état 4.
//!
//! Journal local (hors dépôt) : `traces/cube_flight.log` ; sans lui, le test l'annonce et
//! s'arrête.

use std::path::PathBuf;

use hadron_fx::{Matrix33, Vec3};
use hadron_sim::Buttons;
use hadron_sim::Rand;
use hadron_sim::die::{Die, Surroundings};
use hadron_sim::launch::{CANNON_TURNS, CannonRig, Launcher, Stage};

/// Tailles des corps (`body + 0x248`) : `SP_07` (3,5), `TF_01` (6,0).
const SIZES: [hadron_fx::Fx32; 2] = [
    hadron_fx::Fx32::from_raw(0x3800),
    hadron_fx::Fx32::from_raw(0x6000),
];

/// Le squelette du canon (`cannonbotDS`, translations de repos lues par `hadron model`) :
/// joueur 1 = `msh_armR` / `msh_canonR`, joueur 2 = `…L`.
const RIG: CannonRig = CannonRig {
    arms: [[-16286, 40960, 0], [16411, 40960, 0]],
    canons: [[-28755, 0, 16465], [28630, 0, 16465]],
};

fn hex(s: &str) -> u32 {
    u32::from_str_radix(s, 16).expect("hexadécimal")
}

/// Le dé du jeu, en octets (`0x1EC`).
struct Dump(Vec<u8>);

impl Dump {
    fn parse(words: &[&str]) -> Self {
        Self(words.iter().flat_map(|w| hex(w).to_le_bytes()).collect())
    }
    fn u8(&self, at: usize) -> u8 {
        self.0[at]
    }
    fn u16(&self, at: usize) -> u16 {
        u16::from_le_bytes([self.0[at], self.0[at + 1]])
    }
    fn i32(&self, at: usize) -> i32 {
        i32::from_le_bytes(self.0[at..at + 4].try_into().expect("4 octets"))
    }
    fn vec(&self, at: usize) -> Vec3 {
        Vec3::from_raw([self.i32(at), self.i32(at + 4), self.i32(at + 8)])
    }
    fn matrix(&self, at: usize) -> Matrix33 {
        Matrix33(std::array::from_fn(|i| self.i32(at + 4 * i)))
    }
}

/// Les écarts entre notre dé et celui du jeu : (champ, nous, jeu).
fn differences(d: &Die, g: &Dump) -> Vec<(&'static str, String, String)> {
    let mut out = Vec::new();
    let mut check = |name: &'static str, ours: String, game: String| {
        if ours != game {
            out.push((name, ours, game));
        }
    };
    let f = |v: &dyn std::fmt::Debug| format!("{v:?}");
    check("position +0x00", f(&d.position), f(&g.vec(0x00)));
    check("repos +0x0C", f(&d.rest), f(&g.vec(0x0C)));
    check("vitesse +0x18", f(&d.velocity), f(&g.vec(0x18)));
    check("+0x24", f(&d.damping.to_bits()), f(&(g.i32(0x24) as u32)));
    check(
        "angles +0x28 +0x2C",
        f(&d.tilt_angles),
        f(&[g.u16(0x28), g.u16(0x2C)]),
    );
    check(
        "+0x2A +0x2E",
        f(&d.tilt_pads),
        f(&[g.u16(0x2A), g.u16(0x2E)]),
    );
    check(
        "rotation +0x30 +0x34",
        f(&d.spin.map(f32::to_bits)),
        f(&[g.i32(0x30) as u32, g.i32(0x34) as u32]),
    );
    check(
        "échelle +0x38",
        f(&d.scale),
        f(&[g.i32(0x38), g.i32(0x3C), g.i32(0x40)]),
    );
    check("rayon +0x44", f(&d.radius), f(&g.i32(0x44)));
    check("cible +0x48", f(&d.scale_target), f(&g.i32(0x48)));
    check("+0x4C", f(&d.flags), f(&g.u8(0x4C)));
    check("face +0x4D", f(&d.face), f(&(g.u8(0x4D) as i8)));
    check("inclinaison +0x50", f(&d.tilt), f(&g.matrix(0x50)));
    check("façon +0x74", f(&d.turning), f(&g.u8(0x74)));
    check("rebonds +0x75", f(&d.bounces), f(&g.u8(0x75)));
    check("+0x76", f(&d.pad_76), f(&[g.u8(0x76), g.u8(0x77)]));
    check("puissant +0x78", f(&d.boosted), f(&g.i32(0x78)));
    check("orientation +0x7C", f(&d.orientation), f(&g.matrix(0x7C)));
    check("base +0xA0", f(&d.base), f(&g.matrix(0xA0)));
    check("axe +0xC4", f(&d.axis), f(&g.vec(0xC4)));
    check("angle +0xD0", f(&d.spin_angle), f(&g.u16(0xD0)));
    check("minuteur +0xD4", f(&d.timer), f(&g.u16(0xD4)));
    check("attente +0xD6", f(&d.wait), f(&g.u16(0xD6)));
    check("mode +0xD8", f(&d.mode), f(&g.i32(0xD8)));
    check("actif +0xDC", f(&i32::from(d.active)), f(&g.i32(0xDC)));
    check("normale +0xE4", f(&d.normal), f(&g.vec(0xE4)));
    out
}

/// Rejoue une scène jusqu'au tir ; rend le nombre de dés comparés.
fn replay(scene: &str, lines: &[Vec<&str>]) -> usize {
    let mut launcher = Launcher::new(SIZES).with_rig(RIG);
    let mut compared = 0;
    // Un appel commencé (ses dés pas encore tous joués) : le rafraîchir avant le suivant.
    let mut open_call = false;
    for f in lines.iter().filter(|f| f[1] == scene) {
        match f[0] {
            "I" => {
                if open_call {
                    launcher.refresh();
                }
                let game_stage = f[3].parse::<i32>().expect("état");
                if game_stage == Stage::Cannon.code() && launcher.stage == Stage::Free {
                    launcher.start_cannon(CANNON_TURNS);
                }
                if launcher.stage == Stage::Fired || game_stage >= Stage::Fired.code() {
                    break;
                }
                assert_eq!(
                    launcher.stage.code(),
                    game_stage,
                    "{scene} image {} : état",
                    f[2]
                );
                launcher.manage(
                    [
                        Buttons::from_bits(hex(f[4]) as u16),
                        Buttons::from_bits(hex(f[5]) as u16),
                    ],
                    &mut Vec::new(),
                );
                open_call = true;
            }
            "D" => {
                let index: usize = f[3].parse().expect("dé");
                let game = Dump::parse(&f[5..]);
                let die = &mut launcher.dice[index];
                let gaps = differences(die, &game);
                assert!(
                    gaps.is_empty(),
                    "{scene} image {} dé {index} (mode {}) différent du jeu : {gaps:#?}",
                    f[2],
                    die.mode
                );
                compared += 1;
                let other_damping = launcher.dice[1 - index].damping;
                let die = &mut launcher.dice[index];
                die.update(
                    &mut Surroundings {
                        world: None,
                        rand: &mut Rand::from_seed(0),
                        other_damping,
                    },
                    index,
                    &mut Vec::new(),
                );
            }
            _ => {}
        }
    }
    compared
}

#[test]
fn the_dice_follow_the_game_until_the_shot() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../traces/cube_flight.log");
    let Ok(text) = std::fs::read_to_string(&path) else {
        eprintln!("{} absent : test ignoré.", path.display());
        return;
    };
    let lines: Vec<Vec<&str>> = text.lines().map(|l| l.split(';').collect()).collect();
    let mut scenes: Vec<&str> = Vec::new();
    for f in &lines {
        if f.len() > 1 && !scenes.contains(&f[1]) {
            scenes.push(f[1]);
        }
    }
    for scene in scenes {
        let compared = replay(scene, &lines);
        eprintln!("{scene} : {compared} dés identiques au jeu avant le tir");
        assert!(compared > 100, "{scene} : trop peu de dés comparés");
    }
}
