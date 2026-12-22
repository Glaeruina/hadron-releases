//! Le juge du format `NSF0` (EXP-071, 12.1 a) : chaque script de la ROM se lit, et sa structure
//! tient d'un bout à l'autre. Sans la ROM, le test l'annonce et s'arrête.

use std::collections::{BTreeMap, BTreeSet};

use hadron_formats::{Script, command_name};
use hadron_rom::{Narc, decompress_lz10};

use crate::files::rom;

/// Tous les scripts de `script2/day/` : (nom, octets décompressés). Les `.aslz` sont des
/// archives (LZ10 > NARC) de scripts eux-mêmes compressés (LZ10) ; les `.slz`, un seul script.
fn scripts() -> Option<Vec<(String, Vec<u8>)>> {
    let rom = rom()?;
    let mut out = Vec::new();
    for file in rom.files().filter(|f| f.path.starts_with("script2/day/")) {
        if file.path.ends_with(".aslz") {
            let narc = Narc::from_bytes(decompress_lz10(file.data).expect("LZ10")).expect("NARC");
            for inner in narc.files() {
                let name = format!("{}:{}", file.path, inner.path);
                out.push((name, decompress_lz10(inner.data).expect("LZ10 interne")));
            }
        } else if file.path.ends_with(".slz") {
            out.push((
                file.path.to_owned(),
                decompress_lz10(file.data).expect("LZ10"),
            ));
        }
    }
    Some(out)
}

#[test]
fn every_script_reads_and_holds_together() {
    let Some(scripts) = scripts() else {
        return;
    };
    // 46 archives (2 259 scripts) et 3 scripts seuls (EXP-003).
    assert_eq!(scripts.len(), 2262);
    let mut sizes: BTreeMap<u8, BTreeSet<usize>> = BTreeMap::new();
    let mut triggers = 0;
    let mut jumps = 0;
    for (name, bytes) in &scripts {
        let script = Script::parse(bytes).unwrap_or_else(|e| panic!("{name} : {e}"));
        let commands: Vec<_> = script.commands().map(Result::unwrap).collect();
        // Chaque déclencheur vise le début d'une commande.
        let starts: BTreeSet<u32> = commands.iter().map(|c| c.at).collect();
        for t in &script.triggers {
            assert!(t.code <= 4, "{name} : déclencheur {:#x}", t.code);
            assert!(starts.contains(&t.target), "{name} : cible {:#x}", t.target);
        }
        triggers += script.triggers.len();
        for c in &commands {
            sizes.entry(c.code).or_default().insert(c.bytes.len());
            // Chaque saut aussi (`Goto`, `Call`, les comparaisons).
            if let Some(to) = c.jump_target() {
                assert!(starts.contains(&to), "{name} : saut {:#x} → {to:#x}", c.at);
                jumps += 1;
            }
        }
    }
    assert_eq!(triggers, 137_977);
    assert_eq!(jumps, 539_373);
    // Chaque numéro employé a un nom (un traitement dans `AdvScriptDispatchCmd`).
    for code in sizes.keys() {
        assert!(
            command_name(*code).is_some(),
            "commande {code:#04x} sans nom"
        );
    }
    // Chaque numéro de commande a une seule longueur, dans toute la ROM : la longueur est une
    // propriété de la commande (le jeu la lit à chaque fois dans l'octet 1).
    for (code, lens) in &sizes {
        assert_eq!(lens.len(), 1, "commande {code:#04x} : longueurs {lens:?}");
    }
    // 63 numéros employés dans le code ; les déclencheurs (0 à 4) n'y sont jamais.
    assert_eq!(sizes.len(), 63);
    assert!(sizes.keys().all(|&c| c > 4));
}
