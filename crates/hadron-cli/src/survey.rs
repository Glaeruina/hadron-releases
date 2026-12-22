//! `hadron formats` : inventaire des formats présents dans la ROM (EXP-003).
//!
//! Pour chaque fichier, on **ouvre les enveloppes** : un flux LZ10 est décompressé,
//! une archive NARC est ouverte et chacun de ses fichiers est visité à son tour.
//! Le contenu final est classé par sa **signature** (ses 4 premiers octets).

use std::collections::BTreeMap;

use hadron_rom::{LZ10_MAGIC, NARC_MAGIC, Narc, Rom, decompress_lz10_strict};

/// Au-delà, on arrête d'ouvrir des enveloppes (garde-fou contre un fichier piégé).
const MAX_DEPTH: usize = 4;

/// Nom de la ligne qui regroupe les contenus sans signature lisible.
const NO_SIGNATURE: &str = "(sans signature)";

/// Ce qu'on sait d'une signature : combien de fichiers, combien d'octets, où.
#[derive(Default)]
struct Stats {
    files: usize,
    bytes: u64,
    /// Enveloppes ouvertes pour l'atteindre (« brut », « LZ10 », « LZ10 > NARC »…).
    envelopes: BTreeMap<String, usize>,
    /// Dossier de premier niveau, dans la ROM, du fichier d'origine.
    dirs: BTreeMap<String, usize>,
    /// Pour la ligne « sans signature » : les 4 premiers octets en hexadécimal.
    prefixes: BTreeMap<String, usize>,
}

/// L'inventaire complet.
#[derive(Default)]
struct Survey {
    by_signature: BTreeMap<String, Stats>,
    lz10_opened: usize,
    narc_opened: usize,
}

/// Fait l'inventaire de la ROM et l'affiche.
pub fn run(rom: &Rom) {
    let mut survey = Survey::default();
    for file in rom.files() {
        // `split_once` coupe au premier `/` : « model_hi/body_parts/x » → « model_hi ».
        let dir = file.path.split_once('/').map_or("(racine)", |(dir, _)| dir);
        survey.visit(file.data, "", dir, 0);
    }
    survey.print();
}

impl Survey {
    /// Visite un contenu : ouvre son enveloppe s'il en a une, sinon le compte.
    fn visit(&mut self, data: &[u8], envelope: &str, dir: &str, depth: usize) {
        if depth < MAX_DEPTH {
            if let Some(inner) = try_lz10(data) {
                self.lz10_opened += 1;
                self.visit(&inner, &wrap(envelope, "LZ10"), dir, depth + 1);
                return;
            }
            if data.starts_with(NARC_MAGIC)
                && let Ok(narc) = Narc::from_bytes(data.to_vec())
            {
                self.narc_opened += 1;
                for inner in narc.files() {
                    self.visit(inner.data, &wrap(envelope, "NARC"), dir, depth + 1);
                }
                return;
            }
        }

        let (signature, readable) = signature(data);
        let key = if readable {
            signature.clone()
        } else {
            NO_SIGNATURE.to_owned()
        };
        // `entry(...).or_default()` : la ligne de cette signature, créée vide si elle manque.
        let stats = self.by_signature.entry(key).or_default();
        stats.files += 1;
        stats.bytes += data.len() as u64;
        let envelope = if envelope.is_empty() {
            "brut"
        } else {
            envelope
        };
        *stats.envelopes.entry(envelope.to_owned()).or_default() += 1;
        *stats.dirs.entry(dir.to_owned()).or_default() += 1;
        if !readable {
            *stats.prefixes.entry(signature).or_default() += 1;
        }
    }

    fn print(&self) {
        let total: usize = self.by_signature.values().map(|s| s.files).sum();
        println!(
            "{total} contenus après ouverture de {} flux LZ10 et {} archives NARC.\n",
            self.lz10_opened, self.narc_opened
        );

        // Les signatures, de la plus fréquente à la plus rare.
        let mut rows: Vec<_> = self.by_signature.iter().collect();
        rows.sort_by_key(|(_, stats)| std::cmp::Reverse(stats.files));

        for (signature, stats) in rows {
            println!(
                "{signature:<16} {:>6} fichiers {:>11} octets",
                stats.files, stats.bytes
            );
            println!("    enveloppes : {}", top(&stats.envelopes, 4));
            println!("    dossiers   : {}", top(&stats.dirs, 5));
            if !stats.prefixes.is_empty() {
                println!("    débuts     : {}", top(&stats.prefixes, 8));
            }
        }
    }
}

/// Le contenu décompressé, si `data` ressemble à un flux LZ10 et se décompresse.
///
/// Un fichier peut commencer par `0x10` par hasard : on exige que la décompression
/// réussisse **et** tombe sur la fin du fichier, à 3 octets de bourrage près
/// (`decompress_lz10_strict`). C'est un indice fort, pas une preuve.
///
/// Première version (fausse) : « la sortie doit être plus grosse que l'entrée ».
/// Elle écartait 168 vrais fichiers LZ10, que la compression avait fait grossir.
fn try_lz10(data: &[u8]) -> Option<Vec<u8>> {
    if data.first() != Some(&LZ10_MAGIC) {
        return None;
    }
    decompress_lz10_strict(data).ok()
}

/// `"LZ10"` à la racine, `"LZ10 > NARC"` ensuite.
fn wrap(envelope: &str, layer: &str) -> String {
    if envelope.is_empty() {
        layer.to_owned()
    } else {
        format!("{envelope} > {layer}")
    }
}

/// Les 4 premiers octets : en texte s'ils sont tous des lettres ou chiffres
/// ASCII (`BMD0`, `RGCN`…), sinon en hexadécimal. Le booléen dit lequel.
fn signature(data: &[u8]) -> (String, bool) {
    match data.get(..4) {
        Some(four) if four.iter().all(u8::is_ascii_alphanumeric) => {
            (String::from_utf8_lossy(four).into_owned(), true)
        }
        Some(four) => (
            four.iter()
                .map(|b| format!("{b:02X}"))
                .collect::<Vec<_>>()
                .join(" "),
            false,
        ),
        None => (format!("({} octets)", data.len()), false),
    }
}

/// Les `n` entrées les plus fréquentes : `"a 12, b 3, …"`.
fn top(counts: &BTreeMap<String, usize>, n: usize) -> String {
    let mut entries: Vec<_> = counts.iter().collect();
    entries.sort_by_key(|(_, count)| std::cmp::Reverse(**count));
    let mut text: Vec<String> = entries
        .iter()
        .take(n)
        .map(|(name, count)| format!("{name} {count}"))
        .collect();
    if entries.len() > n {
        text.push(format!("… (+{})", entries.len() - n));
    }
    text.join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_signatures() {
        assert_eq!(signature(b"BMD0\xFE\xFF"), ("BMD0".to_owned(), true));
        assert_eq!(signature(&[0, 1, 2, 3]), ("00 01 02 03".to_owned(), false));
        assert_eq!(signature(b"ab"), ("(2 octets)".to_owned(), false));
    }

    #[test]
    fn opens_lz10_envelope() {
        // « ab » + référence (recul 2, longueur 6) = « abababab » : 8 octets pour 9 en
        // entrée. Plus court qu'en entrée, mais c'est bien du LZ10 : accepté.
        let mut compressed = vec![0x10, 0x08, 0x00, 0x00, 0x20, b'a', b'b', 0x30, 0x01];
        assert_eq!(try_lz10(&compressed).as_deref(), Some(&b"abababab"[..]));

        // Avec 4 octets de trop à la fin : ce n'est plus un flux qui occupe le fichier.
        compressed.extend_from_slice(&[0, 0, 0, 0]);
        assert_eq!(try_lz10(&compressed), None);

        // Un fichier qui commence par 0x10 sans être du LZ10 (flux tronqué).
        assert_eq!(try_lz10(&[0x10, 0xFF, 0x00, 0x00, 0x00, 1, 2]), None);
    }
}
