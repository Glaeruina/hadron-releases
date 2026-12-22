//! Les PV de départ et le handicap contre le jeu (EXP-033).
//!
//! - Relevé 1 (`tools/bizhawk-lua/handicap_probe.lua`) : le bit `0x400000` forcé au coup
//!   d'envoi ; la fiche lue par le jeu (ligne `B`, après ce que le script y a forcé) donne
//!   le réglage [`HpOverride`], appliqué à des PV de fiche normaux ; le résultat doit être
//!   les PV des deux Robos à la sortie de la fonction (ligne `X`).
//! - Relevé 2 (`tools/bizhawk-lua/handicap_choice.lua`) : les quatre choix (six scènes, deux
//!   sauvegardes) ; les facteurs lus par le programme principal (ligne `F`) doivent être ceux
//!   de [`Handicap::story_factors`] pour le choix attendu, et donnent les PV de la fiche
//!   ([`sheet_hp`], comparés à `prep + 0x34` et `+0x38` de la ligne `B`), puis ceux des
//!   Robos ([`start_hp`], comparés à la ligne `X`).
//!
//! Sans les relevés, le test l'annonce et se termine.

use std::path::PathBuf;

use hadron_sim::handicap::{Handicap, HpFactors, HpOverride, sheet_hp, start_hp};

/// Le bit du réglage de l'étape 3, dans `prep + 0xC0`.
const OVERRIDE_BIT: u32 = 0x40_0000;

fn read(name: &str) -> Option<String> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("../../traces/{name}.log"));
    let text = std::fs::read_to_string(&path);
    if text.is_err() {
        eprintln!("{} absent : relevé ignoré.", path.display());
    }
    text.ok()
}

fn num(f: &str) -> i32 {
    f.parse().expect("nombre")
}

/// Le mot `prep + offset` d'une ligne `B` dont les mots commencent au champ `first`.
fn word(f: &[&str], first: usize, offset: usize) -> u32 {
    u32::from_str_radix(f[first + offset / 4], 16).expect("mot en hexadécimal")
}

/// Le réglage de l'étape 3 décrit par une ligne `B`, si son bit est levé.
fn override_of(f: &[&str], first: usize) -> Option<HpOverride> {
    (word(f, first, 0xC0) & OVERRIDE_BIT != 0).then(|| HpOverride {
        robo: word(f, first, 0x24) as usize,
        value_30: word(f, first, 0x30) as i32,
        value_34: word(f, first, 0x34) as i32,
    })
}

#[test]
fn the_forced_override_matches_the_game() {
    let Some(text) = read("handicap_probe") else {
        return;
    };
    const FIRST: usize = 7; // B;scène;image;r10;r1;r2;prep;mots…
    let mut sheet = None;
    let (mut scenes, mut forced) = (0, 0);
    for line in text.lines() {
        let f: Vec<&str> = line.split(';').collect();
        match f[0] {
            "B" => sheet = Some(override_of(&f, FIRST)),
            "X" => {
                let over = sheet.take().expect("ligne B avant la ligne X");
                let game = [num(f[4]), num(f[5])];
                assert_eq!(
                    start_hp([HpFactors::PLAIN; 2], over),
                    game,
                    "scène {}",
                    f[1]
                );
                scenes += 1;
                forced += usize::from(over.is_some());
            }
            _ => {}
        }
    }
    assert_eq!((scenes, forced), (3, 2));
}

#[test]
fn the_story_handicap_matches_the_game() {
    let Some(text) = read("handicap_choice") else {
        return;
    };
    const FIRST: usize = 6; // B;scène;image;lr;r10;prep;mots…
    let (mut factors, mut sheet) = (None, None);
    let mut seen = vec![];
    for line in text.lines() {
        let f: Vec<&str> = line.split(';').collect();
        match f[0] {
            // F;scène;image;r5;[r5+4];[r5+8];r11;[r11+0x28];[r11+0x2C];r8;[r8+0x28];[r8+0x2C]
            "F" => {
                let robo = |i: usize| {
                    let a = match num(f[4 + i]) {
                        0 => num(f[7 + i]),
                        a => a,
                    };
                    HpFactors {
                        a,
                        handicap: num(f[10 + i]),
                    }
                };
                factors = Some([robo(0), robo(1)]);
            }
            "B" => {
                let fs = factors.expect("ligne F avant la ligne B");
                let written = [0x34, 0x38].map(|o| word(&f, FIRST, o) as i32);
                assert_eq!(fs.map(sheet_hp), written, "fiche, scène {}", f[1]);
                sheet = Some(override_of(&f, FIRST));
            }
            "X" => {
                let fs = factors.take().expect("ligne F avant la ligne X");
                let over = sheet.take().expect("ligne B avant la ligne X");
                let game = [num(f[3]), num(f[4])];
                assert_eq!(start_hp(fs, over), game, "PV, scène {}", f[1]);
                seen.push((fs, game[1]));
            }
            _ => {}
        }
    }
    // Les choix confirmés dans l'ordre des scènes : combat-handicap25 (curseur sur « No
    // handicap ») avec 0 et 1 bas ; combat-handicap75 (curseur sur « HP down 50% », menu en
    // boucle) avec 0 à 3 bas. Les facteurs du jeu sont ceux de `story_factors`.
    use Handicap::{Down25, Down50, Down75, Off};
    let expected = [Off, Down25, Down50, Down75, Off, Down25]
        .map(|h| (h.story_factors(), 1000 - (256 - h.factor()) * 1000 / 256));
    assert_eq!(seen, expected);
}
