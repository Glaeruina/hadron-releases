//! Les messages `GSEM` (`msg/*.cbmg`, `script2/**/*.mlz`) : le format BMG de Nintendo, ses
//! étiquettes rangées à l'envers (`GSEM` = `MESG`, `1FNI` = `INF1`) `[CRA][CONFIRMÉ EXP-014]`.
//!
//! Image : un recueil de phrases avec sa table des matières. `INF1` est la table (pour chaque
//! message, où commence son texte) ; `DAT1` est le recueil (les textes, chacun fini par un
//! `00`). Au milieu d'un texte, l'octet `0x1A` ouvre une **balise** (une commande pour
//! l'afficheur : couleur, icône…), suivie de sa longueur totale.
//!
//! Décodé pour `msg/parts_name.cbmg` (Phase 8, sous-étape 7) : encodage 1 (un octet par
//! caractère), entrées d'`INF1` de 4 octets, balises `1A 05 00 00 00` `[CRA]` (octets lus) ;
//! le rôle de ces balises est `[INCONNU]`.

use std::io::Cursor;
use std::ops::Range;

use binrw::BinRead;

use crate::FormatError;

/// L'en-tête du fichier (0x20 octets).
#[derive(BinRead, Debug)]
#[br(little, magic = b"GSEM1gmb")]
struct Header {
    /// 0x08 : taille totale du fichier `[CONFIRMÉ EXP-003]`.
    size: u32,
    /// 0x0C : nombre de sections (2 : `INF1`, `DAT1`) `[CONFIRMÉ EXP-003]`.
    sections: u32,
    /// 0x10 : encodage des textes (1 = un octet par caractère, `parts_name`) `[CONFIRMÉ
    /// EXP-014]` ; 0x11 à 0x1F : `[INCONNU]` (à zéro dans `parts_name`).
    #[br(pad_after = 15)]
    encoding: u8,
}

/// Un message : son texte, sans les balises.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message {
    /// Le texte affichable (`Sniper Gun`).
    pub text: String,
    /// Le texte portait au moins une balise `0x1A` (`Hadron Gun` en a une, de rôle
    /// `[INCONNU]` : peut-être la marque des pièces « Illegal »).
    pub tagged: bool,
    /// Les octets du message tels quels, balises comprises, sans le `00` final : ce que
    /// l'afficheur du jeu développe (`TextExpandMessageCodes`).
    pub raw: Vec<u8>,
}

/// Lit tous les messages d'un fichier `GSEM`, dans l'ordre de la table `INF1`.
pub fn read_messages(bytes: &[u8]) -> Result<Vec<Message>, FormatError> {
    let header = Header::read(&mut Cursor::new(bytes)).map_err(|_| FormatError::WrongMagic {
        expected: "GSEM1gmb".to_owned(),
    })?;
    if header.size as usize != bytes.len() {
        return Err(FormatError::WrongSize {
            expected: header.size as usize,
            found: bytes.len(),
        });
    }
    // 1 (CP1252) et 3 (Shift-JIS : l'ASCII y tient sur un octet ; les scripts de l'aventure,
    // `script2/**/*.mlz`, EXP-070) : un octet par caractère pour les textes américains.
    if header.encoding != 1 && header.encoding != 3 {
        return Err(FormatError::UnsupportedTextEncoding(header.encoding));
    }
    let (inf, dat) = sections(bytes, header.sections)?;
    let (inf, dat) = (&bytes[inf], &bytes[dat]);
    // `INF1` : nombre d'entrées, taille d'une entrée, 4 octets `[INCONNU]`, puis les entrées ;
    // chacune commence par l'adresse de son texte dans `DAT1`.
    let count = u16_at(inf, 0)? as usize;
    let entry = u16_at(inf, 2)? as usize;
    (0..count)
        .map(|i| message_at(dat, u32_at(inf, 8 + i * entry)? as usize))
        .collect()
}

/// Le message qui commence à `start` dans `DAT1`.
fn message_at(dat: &[u8], start: usize) -> Result<Message, FormatError> {
    let mut text = String::new();
    let mut tagged = false;
    let mut at = start;
    loop {
        match *dat.get(at).ok_or(FormatError::OutOfBounds("texte"))? {
            0 => break,
            // Une balise : `0x1A`, sa longueur totale (ces deux octets compris), sa charge.
            0x1A => {
                let length = *dat.get(at + 1).ok_or(FormatError::OutOfBounds("balise"))?;
                tagged = true;
                at += usize::from(length.max(2));
            }
            // Encodage 1 : un octet par caractère, lu comme du Latin-1 `[HYPOTHÈSE]` (seul
            // l'ASCII apparaît dans `parts_name`).
            byte => {
                text.push(char::from(byte));
                at += 1;
            }
        }
    }
    Ok(Message {
        text,
        tagged,
        raw: dat[start..at].to_vec(),
    })
}

/// Où sont, dans le fichier, les contenus de `INF1` et de `DAT1`. Les sections se suivent à
/// partir de 0x20 : étiquette (4 octets, à l'envers), taille (en-tête de 8 octets compris),
/// contenu.
fn sections(bytes: &[u8], count: u32) -> Result<(Range<usize>, Range<usize>), FormatError> {
    let mut inf = None;
    let mut dat = None;
    let mut at = 0x20;
    for _ in 0..count {
        let tag = bytes
            .get(at..at + 4)
            .ok_or(FormatError::OutOfBounds("section"))?;
        let size = u32_at(bytes, at + 4)? as usize;
        bytes
            .get(at + 8..at + size)
            .ok_or(FormatError::OutOfBounds("section"))?;
        match tag {
            b"1FNI" => inf = Some(at + 8..at + size),
            b"1TAD" => dat = Some(at + 8..at + size),
            _ => {}
        }
        at += size;
    }
    let inf = inf.ok_or(FormatError::OutOfBounds("section INF1 absente"))?;
    let dat = dat.ok_or(FormatError::OutOfBounds("section DAT1 absente"))?;
    Ok((inf, dat))
}

/// Range le message `index` de la table `INF1` en dernier : chacun des suivants prend le numéro
/// d'avant ; le fichier garde sa taille. Sert à ramener un fichier de la ROM Europe aux numéros
/// des USA, quand l'Europe a inséré un message (`msg_system` : 234, `advice` : 0 ; EXP-076) :
/// le message inséré reste lisible, au numéro libre après ceux des USA.
pub fn move_message_last(bytes: &mut [u8], index: usize) -> Result<(), FormatError> {
    let (inf, _) = sections(bytes, u32_at(bytes, 0x0C)?)?;
    let count = u16_at(bytes, inf.start)? as usize;
    let entry = u16_at(bytes, inf.start + 2)? as usize;
    let first = inf.start + 8;
    if index >= count || first + count * entry > inf.end {
        return Err(FormatError::OutOfBounds("message à retirer"));
    }
    // `rotate_left` : la tranche tourne d'un cran, la première entrée passe au bout.
    bytes[first + index * entry..first + count * entry].rotate_left(entry);
    Ok(())
}

fn u16_at(bytes: &[u8], at: usize) -> Result<u16, FormatError> {
    let b = bytes
        .get(at..at + 2)
        .ok_or(FormatError::OutOfBounds("u16"))?;
    Ok(u16::from_le_bytes([b[0], b[1]]))
}

fn u32_at(bytes: &[u8], at: usize) -> Result<u32, FormatError> {
    let b = bytes
        .get(at..at + 4)
        .ok_or(FormatError::OutOfBounds("u32"))?;
    Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Un petit fichier fabriqué à la main : deux messages, le second avec une balise.
    fn sample() -> Vec<u8> {
        let texts: &[u8] = b"\0Basic Gun\0Hadron\x1a\x05\0\0\0\0";
        let mut inf = Vec::new();
        inf.extend_from_slice(b"1FNI");
        inf.extend_from_slice(&24u32.to_le_bytes());
        inf.extend_from_slice(&2u16.to_le_bytes());
        inf.extend_from_slice(&4u16.to_le_bytes());
        inf.extend_from_slice(&0u32.to_le_bytes());
        inf.extend_from_slice(&1u32.to_le_bytes());
        inf.extend_from_slice(&11u32.to_le_bytes());
        let mut dat = Vec::new();
        dat.extend_from_slice(b"1TAD");
        dat.extend_from_slice(&(8 + texts.len() as u32).to_le_bytes());
        dat.extend_from_slice(texts);
        let mut file = Vec::new();
        file.extend_from_slice(b"GSEM1gmb");
        file.extend_from_slice(&((0x20 + inf.len() + dat.len()) as u32).to_le_bytes());
        file.extend_from_slice(&2u32.to_le_bytes());
        file.push(1);
        file.extend_from_slice(&[0; 15]);
        file.extend(inf);
        file.extend(dat);
        file
    }

    #[test]
    fn reads_texts_and_skips_tags() {
        let messages = read_messages(&sample()).unwrap();
        assert_eq!(
            messages,
            [
                Message {
                    text: "Basic Gun".to_owned(),
                    tagged: false,
                    raw: b"Basic Gun".to_vec(),
                },
                Message {
                    text: "Hadron".to_owned(),
                    tagged: true,
                    raw: b"Hadron   ".to_vec(),
                },
            ]
        );
    }

    #[test]
    fn moving_a_message_last_renumbers_the_next_ones() {
        let mut file = sample();
        move_message_last(&mut file, 0).unwrap();
        let texts: Vec<String> = read_messages(&file)
            .unwrap()
            .into_iter()
            .map(|m| m.text)
            .collect();
        assert_eq!(texts, ["Hadron", "Basic Gun"]);
        // Erreur volontaire : un numéro au-delà de la table.
        assert!(move_message_last(&mut file, 2).is_err());
    }

    #[test]
    fn refuses_other_encodings() {
        let mut file = sample();
        file[0x10] = 2;
        assert!(matches!(
            read_messages(&file),
            Err(FormatError::UnsupportedTextEncoding(2))
        ));
    }
}
