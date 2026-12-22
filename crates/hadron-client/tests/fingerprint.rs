//! 12.4, jour 1, partie d1 (EXP-073) : l'empreinte d'une image, la même que celle de l'outil de
//! BizHawk `HadronFrames` (`tools/bizhawk-frames`).
//!
//! Image : au lieu de garder la photo de chaque image du jeu (58 038 au jour 1), le relevé n'en
//! garde qu'un « code-barres » de 16 chiffres. Deux images identiques ont le même ; une seule
//! couleur changée le change. On calcule le même code sur nos images et on compare.
//!
//! L'empreinte : FNV-1a 64 bits sur les octets R, G, B de chaque pixel, ligne par ligne, de
//! l'image 256 × 384 de BizHawk (l'écran du haut, puis celui du bas, sans écart). Dans le
//! relevé (`frames.log`), la ligne `F;n + 1` est l'image n d'un film parti de l'allumage.
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use crate::files::{repo_root, trace};

/// Le relevé des empreintes du jour 1 (`story_releve.sh`).
pub const DAY1_FRAMES: &str = "traces/story/day1/releve/frames.log";

/// L'empreinte de nos deux écrans (RGBA, 256 × 192 chacun ; l'alpha n'y entre pas).
pub fn fingerprint(top: &[u8], bottom: &[u8]) -> u64 {
    const PRIME: u64 = 0x0000_0100_0000_01B3;
    let mut hash: u64 = 0xCBF2_9CE4_8422_2325;
    for pixel in top
        .as_chunks::<4>()
        .0
        .iter()
        .chain(bottom.as_chunks::<4>().0)
    {
        for &byte in &pixel[..3] {
            hash = (hash ^ u64::from(byte)).wrapping_mul(PRIME);
        }
    }
    hash
}

/// Les empreintes d'un relevé, rangées par image du film (`v[n]` : l'image n ; 0 : aucune).
pub fn game_fingerprints(path: &str) -> Option<Vec<u64>> {
    let text = trace(path)?;
    let mut out = Vec::new();
    for line in text.lines() {
        let f: Vec<&str> = line.split(';').collect();
        if f[0] != "F" || f.len() < 5 {
            continue;
        }
        let image = f[1].parse::<usize>().expect("image") - 1;
        if out.len() <= image {
            out.resize(image + 1, 0);
        }
        out[image] = u64::from_str_radix(f[4], 16).expect("empreinte");
    }
    Some(out)
}

/// Les empreintes des captures d'un relevé (`<dossier><image sur 5 chiffres>.png`, une par
/// image du film), rangées comme [`game_fingerprints`] (`v[n]` : l'image n ; 0 : aucune), à
/// partir de l'image `from`.
pub fn captured_fingerprints(dir: &str, from: i64) -> Vec<u64> {
    let mut out = vec![0; from.max(0) as usize];
    for n in from.max(0).. {
        let path = repo_root().join(format!("{dir}{n:05}.png"));
        let Some((top, bottom)) = capture(&path) else {
            break;
        };
        out.push(fingerprint(&top, &bottom));
    }
    out
}

/// Le premier écart entre la suite du jeu et la nôtre : l'image du jeu où commence le dessin
/// qui diffère, et le rang de notre dessin à sa place.
#[derive(Debug, PartialEq, Eq)]
pub struct Mismatch {
    pub game_image: usize,
    pub ours: usize,
}

/// Compare, sans tenir compte du temps, les images du jeu de `first` à `last` (empreintes
/// `game`, rangées par image) à nos dessins successifs `ours` : les suites d'images identiques
/// écrasées de part et d'autre (un dessin montré trois images n'en compte qu'un), les deux
/// suites de dessins différents doivent être les mêmes, dans le même ordre. Rend le nombre de
/// dessins différents comparés, ou le premier écart.
///
/// Image : deux films du même spectacle, l'un filmé plus lentement ; on ne compare pas image
/// par image, mais la suite des plans.
pub fn compare_runs(
    game: &[u64],
    first: usize,
    last: usize,
    ours: &[u64],
) -> Result<usize, Mismatch> {
    let mut theirs: Vec<(usize, u64)> = Vec::new();
    for (image, &f) in game.iter().enumerate().take(last + 1).skip(first) {
        if theirs.last().is_none_or(|&(_, g)| g != f) {
            theirs.push((image, f));
        }
    }
    let mut mine: Vec<(usize, u64)> = Vec::new();
    for (k, &f) in ours.iter().enumerate() {
        if mine.last().is_none_or(|&(_, g)| g != f) {
            mine.push((k, f));
        }
    }
    for (i, &(image, f)) in theirs.iter().enumerate() {
        match mine.get(i) {
            Some(&(_, g)) if g == f => {}
            other => {
                return Err(Mismatch {
                    game_image: image,
                    ours: other.map_or(ours.len(), |&(k, _)| k),
                });
            }
        }
    }
    if let Some(&(k, _)) = mine.get(theirs.len()) {
        return Err(Mismatch {
            game_image: last + 1,
            ours: k,
        });
    }
    Ok(theirs.len())
}

/// Les deux écrans d'une image (haut, bas), en RGBA.
pub type Screens = (Vec<u8>, Vec<u8>);

/// Une capture de BizHawk (256 × 384), coupée en ses deux écrans RGBA.
pub(crate) fn capture(path: &std::path::Path) -> Option<Screens> {
    let mut rgba = image::open(path).ok()?.to_rgba8().into_raw();
    let bottom = rgba.split_off(256 * 192 * 4);
    Some((rgba, bottom))
}

/// Les vraies captures du jour 1 refaites par `story_shots.sh` (nommées par leur image du film),
/// avec leur empreinte.
fn day1_captures() -> Vec<(usize, Screens)> {
    let mut out = Vec::new();
    for dir in ["traces/story/day1/shots", "traces/story/day1/fights/shots"] {
        let Ok(entries) = std::fs::read_dir(repo_root().join(dir)) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let image = path
                .file_stem()
                .and_then(|s| s.to_str())
                .and_then(|s| s.parse::<usize>().ok());
            if let (Some(image), Some(screens)) = (image, capture(&path)) {
                out.push((image, screens));
            }
        }
    }
    out.sort_by_key(|(image, _)| *image);
    out
}

/// L'empreinte calculée ici sur une vraie capture est celle que l'outil de BizHawk a notée pour
/// cette image pendant le relevé.
#[test]
fn our_fingerprint_matches_the_game_tool() {
    let Some(game) = game_fingerprints(DAY1_FRAMES) else {
        return;
    };
    let captures = day1_captures();
    if captures.is_empty() {
        eprintln!("captures du jour 1 absentes : test ignoré.");
        return;
    }
    for (image, (top, bottom)) in &captures {
        assert_eq!(
            fingerprint(top, bottom),
            game[*image],
            "image {image} : empreinte"
        );
    }
    eprintln!(
        "{} captures du jour 1 : empreintes identiques à celles du relevé",
        captures.len()
    );
}

/// Témoin : une seule composante d'un seul pixel changée d'une unité, l'empreinte change.
#[test]
fn one_changed_pixel_changes_the_fingerprint() {
    let (top, mut bottom) = (vec![0u8; 256 * 192 * 4], vec![0u8; 256 * 192 * 4]);
    let before = fingerprint(&top, &bottom);
    bottom[4 * (256 * 191 + 255) + 2] = 1;
    assert_ne!(fingerprint(&top, &bottom), before);
    // L'alpha n'y entre pas.
    bottom[4 * (256 * 191 + 255) + 2] = 0;
    bottom[3] = 255;
    assert_eq!(fingerprint(&top, &bottom), before);
}

/// La comparaison des suites : le temps n'y compte pas, l'ordre et chaque dessin si.
#[test]
fn runs_ignore_timing_but_not_order() {
    // Le jeu, rangé par image : 0 (rien), puis A A B B B C.
    let game = [0, 1, 1, 2, 2, 2, 3];
    assert_eq!(compare_runs(&game, 1, 6, &[1, 2, 3]), Ok(3));
    assert_eq!(compare_runs(&game, 1, 6, &[1, 1, 1, 2, 3, 3]), Ok(3));
    // Un dessin manquant, inversé, ou en trop.
    assert_eq!(
        compare_runs(&game, 1, 6, &[1, 3]),
        Err(Mismatch {
            game_image: 3,
            ours: 1
        })
    );
    assert_eq!(
        compare_runs(&game, 1, 6, &[1, 3, 2]),
        Err(Mismatch {
            game_image: 3,
            ours: 1
        })
    );
    assert_eq!(
        compare_runs(&game, 1, 6, &[1, 2, 3, 4]),
        Err(Mismatch {
            game_image: 7,
            ours: 3
        })
    );
    assert_eq!(
        compare_runs(&game, 1, 6, &[1, 2]),
        Err(Mismatch {
            game_image: 6,
            ours: 2
        })
    );
}
