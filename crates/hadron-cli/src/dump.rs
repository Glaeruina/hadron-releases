//! `hadron dump <rom> <chemin>` : affiche des fiches `perform` en JSON lisible.
//!
//! - Un fichier (`perform/gun/gun001.bin`) : un objet JSON.
//! - Un dossier (`perform/gun`) : un objet JSON `{ "gun001.bin": {...}, ... }`.
//!
//! Seuls les champs compris sont affichés ; les zones `unknown_*` sont sautées.

use std::io::{ErrorKind, Write};

use anyhow::bail;
use hadron_formats::{
    BODY_SIZE, BOMB_SIZE, Body, Bomb, COMMANDER_SIZE, COMMON_SIZE, Commander, Common, GUN_SIZE,
    Gun, LEG_SIZE, Leg, POD_SIZE, Pod, SUBJECT_SIZE, Subject, read_exact,
};
use hadron_rom::Rom;
use serde_json::{Map, Value};

/// Point d'entrée de la sous-commande.
pub fn run(rom: &Rom, path: &str) -> anyhow::Result<()> {
    let path = path.trim_end_matches('/');
    let json = match rom.file(path) {
        // Un fichier précis.
        Some(file) => decode(file.path, file.data)?,
        // Sinon, tous les fichiers du dossier, rangés par nom.
        None => {
            let prefix = format!("{path}/");
            let mut map = Map::new();
            for file in rom.files().filter(|f| f.path.starts_with(&prefix)) {
                let name = file.path[prefix.len()..].to_owned();
                map.insert(name, decode(file.path, file.data)?);
            }
            if map.is_empty() {
                bail!("{path} : ni un fichier ni un dossier de la ROM");
            }
            Value::Object(map)
        }
    };
    // Comme `hadron ls` : un tuyau fermé (`hadron dump … | head`) n'est pas un échec.
    let mut out = std::io::stdout().lock();
    match writeln!(out, "{}", serde_json::to_string_pretty(&json)?) {
        Err(e) if e.kind() != ErrorKind::BrokenPipe => Err(e.into()),
        _ => Ok(()),
    }
}

/// Décode une fiche selon son dossier, puis la convertit en valeur JSON.
fn decode(path: &str, data: &[u8]) -> anyhow::Result<Value> {
    // Le dossier : `perform/gun/gun001.bin` → `perform/gun`.
    let dir = path.rsplit_once('/').map_or("", |(dir, _)| dir);
    let value = match dir {
        "perform/body" => serde_json::to_value(read_exact::<Body>(data, BODY_SIZE)?)?,
        "perform/gun" => serde_json::to_value(read_exact::<Gun>(data, GUN_SIZE)?)?,
        "perform/bomb" => serde_json::to_value(read_exact::<Bomb>(data, BOMB_SIZE)?)?,
        "perform/pod" => serde_json::to_value(read_exact::<Pod>(data, POD_SIZE)?)?,
        "perform/leg" => serde_json::to_value(read_exact::<Leg>(data, LEG_SIZE)?)?,
        "perform/commander" => {
            serde_json::to_value(read_exact::<Commander>(data, COMMANDER_SIZE)?)?
        }
        "perform/common" => serde_json::to_value(read_exact::<Common>(data, COMMON_SIZE)?)?,
        "perform/subject" => serde_json::to_value(read_exact::<Subject>(data, SUBJECT_SIZE)?)?,
        _ => bail!("{path} : format pas encore pris en charge par `dump`"),
    };
    Ok(value)
}
