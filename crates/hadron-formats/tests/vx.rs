//! Le juge de la vidéo VX (EXP-068, partie g3), contre le relevé de g1
//! (`traces/movies/g1/`, `tools/bizhawk-lua/movie_film.lua`) : pour chaque image décodée par
//! le jeu, ses plans Y et UV (`yuv_<passage>_<écran>.bin`) et le RGB555 envoyé à l'écran
//! (`rgb_…`). Passages relevés : 0 le film d'ouverture (MOV007, 28 images), 4 le film n° 3
//! (MOV002, 212 images). Sans la ROM ou sans le relevé, chaque test l'annonce et s'arrête.

use hadron_formats::{VX_PITCH, VxFilm, VxTables};

use crate::files::{repo_root, rom};

/// Les films de la ROM.
const FILMS: [&str; 7] = [
    "MOV001", "MOV002", "MOV003", "MOV004", "MOV005", "MOV006", "MOV007",
];

/// Les tables du décodeur, lues dans la DTCM de la ROM.
fn tables() -> Option<VxTables> {
    let dtcm = rom()?.arm9_autoload(0x027E_0000).expect("DTCM");
    Some(VxTables::from_dtcm(dtcm).expect("tables"))
}

/// Un fichier binaire du relevé ; `None` (et un message) s'il manque.
fn dumped(name: &str) -> Option<Vec<u8>> {
    let path = repo_root().join("traces/movies/g1").join(name);
    let bytes = std::fs::read(&path).ok();
    if bytes.is_none() {
        eprintln!("{} absent : test ignoré.", path.display());
    }
    bytes
}

/// Les deux passages relevés et leurs deux écrans : (passage, écran).
const RUNS: [(u32, char); 4] = [(0, 'U'), (0, 'D'), (4, 'U'), (4, 'D')];

const W: usize = 256;
const H: usize = 192;
/// Une image du relevé YUV : le plan Y puis le plan UV, au pas de `VX_PITCH`.
const YUV_SIZE: usize = VX_PITCH * H * 3 / 2;

#[test]
fn every_film_opens_ends_on_its_seek_table_and_decodes() {
    let Some(rom) = rom() else {
        return;
    };
    for name in FILMS {
        for screen in ['U', 'D'] {
            let path = format!("movie/{name}_{screen}.avivx");
            let bytes = rom.file(&path).expect("film").data;
            let film = VxFilm::parse(bytes).expect(&path);
            assert_eq!(film.frames().len(), film.header.frame_count as usize);
            assert_eq!((film.header.width, film.header.height), (256, 192));
            assert_eq!(film.header.audio_streams, 0, "{path} : pas de son");
            // La fin de la dernière image : sa place dans le fichier, plus sa longueur.
            let last = film.frames().last().expect("au moins une image");
            let end = last.as_ptr() as usize + last.len() - bytes.as_ptr() as usize;
            assert_eq!(end, film.header.seek_table_offset as usize, "{path}");
            // Toutes ses images se décodent (les films de l'histoire n'ont pas de relevé :
            // seulement des types connus, des masques valides).
            let tables = tables().expect("tables");
            let mut decoder = hadron_formats::VxDecoder::new(&film.header, &tables);
            for (k, video) in film.frames().iter().enumerate() {
                decoder
                    .decode_frame(video)
                    .unwrap_or_else(|e| panic!("{path} image {k} : {e}"));
            }
        }
    }
}

/// Nos couleurs depuis les plans du jeu, comparées au RGB555 du jeu ; rend le nombre
/// d'images différentes. `dither` = false : le témoin, sans tramage.
fn colors_differ(tables: &VxTables, dither: bool) -> Option<usize> {
    let mut wrong = 0;
    for (run, screen) in RUNS {
        let yuv = dumped(&format!("yuv_{run}_{screen}.bin"))?;
        let rgb = dumped(&format!("rgb_{run}_{screen}.bin"))?;
        let frames = yuv.len() / YUV_SIZE;
        assert_eq!(rgb.len(), frames * W * H * 2);
        let mut ours = vec![0u16; W * H];
        for k in 0..frames {
            let frame = &yuv[k * YUV_SIZE..(k + 1) * YUV_SIZE];
            let (mut luma, chroma) = (frame[..VX_PITCH * H].to_vec(), &frame[VX_PITCH * H..]);
            if !dither {
                // Le témoin : on « détrame » en rajoutant 4 aux pixels que le jeu trame,
                // ce qui revient à les convertir sans le −4.
                for y in 0..H {
                    for x in 0..W {
                        if (x + y) % 2 == 1 {
                            luma[y * VX_PITCH + x] = luma[y * VX_PITCH + x].saturating_add(4);
                        }
                    }
                }
            }
            tables.to_rgb555(&luma, chroma, W, H, &mut ours);
            let theirs = &rgb[k * W * H * 2..(k + 1) * W * H * 2];
            let same = ours
                .iter()
                .zip(theirs.as_chunks::<2>().0)
                .all(|(&a, b)| a == u16::from_le_bytes([b[0], b[1]]));
            wrong += usize::from(!same);
        }
    }
    Some(wrong)
}

#[test]
fn our_colors_are_the_games() {
    let Some(tables) = tables() else {
        return;
    };
    let Some(wrong) = colors_differ(&tables, true) else {
        return;
    };
    assert_eq!(wrong, 0, "images aux couleurs différentes");
    // Le témoin : sans le tramage, des images diffèrent.
    assert!(
        colors_differ(&tables, false).unwrap() > 0,
        "le témoin devait échouer"
    );
}

/// Les débuts de flux de chaque image décodée par le jeu, par passage et par écran (lignes `D`
/// de `movie.log`), et le nombre de bits lus avant chaque macrobloc (`mb.log`, accroche
/// `0x01FF872C` : 8 × (r1 − début) − (r2 + 16)).
struct GameBits {
    /// (passage, écran, rang) → bits lus avant chaque macrobloc.
    starts: std::collections::HashMap<(u32, char, usize), Vec<i64>>,
}

fn game_bits() -> Option<GameBits> {
    let movie = String::from_utf8(dumped("movie.log")?).ok()?;
    let mb = String::from_utf8(dumped("mb.log")?).ok()?;
    // Le début du flux de chaque image : par passage (lignes M), écran et rang.
    let mut begin = std::collections::HashMap::new();
    let mut run = -1i64;
    let mut order = Vec::new(); // (passage, écran, rang) dans l'ordre des décodages
    for line in movie.lines() {
        let f: Vec<&str> = line.split(';').collect();
        match f[0] {
            "M" => run += 1,
            "D" => {
                let key = (
                    run as u32,
                    f[2].chars().next()?,
                    f[3].parse::<usize>().ok()?,
                );
                begin.insert(key, i64::from_str_radix(f[4], 16).ok()?);
                order.push(key);
            }
            _ => {}
        }
    }
    // mb.log : 192 lignes par image décodée, dans l'ordre des décodages.
    let mut starts = std::collections::HashMap::new();
    let lines: Vec<&str> = mb.lines().collect();
    for (k, key) in order.iter().enumerate() {
        let start = begin[key];
        let bits = lines[192 * k..192 * (k + 1)]
            .iter()
            .map(|l| {
                let f: Vec<&str> = l.split(';').collect();
                let r1 = i64::from_str_radix(f[2], 16).unwrap();
                let r2: i64 = f[3].parse().unwrap();
                8 * (r1 - start) - (r2 + 16)
            })
            .collect();
        starts.insert(*key, bits);
    }
    Some(GameBits { starts })
}

/// Décode un film et le compare au jeu, image par image : rend le premier écart.
fn first_difference(
    tables: &VxTables,
    game: &GameBits,
    run: u32,
    film: &str,
    screen: char,
) -> Option<String> {
    let rom = rom()?;
    let bytes = rom
        .file(&format!("movie/{film}_{screen}.avivx"))
        .expect("film")
        .data;
    let film = VxFilm::parse(bytes).expect("film");
    let yuv = dumped(&format!("yuv_{run}_{screen}.bin"))?;
    let mut decoder = hadron_formats::VxDecoder::new(&film.header, tables);
    for (k, video) in film.frames().iter().enumerate() {
        let ours = match decoder.decode_frame(video) {
            Ok(starts) => starts,
            Err(e) => return Some(format!("image {k} : {e}")),
        };
        let theirs = &game.starts[&(run, screen, k)];
        if let Some(mb) = (0..192).find(|&i| ours[i] as i64 != theirs[i]) {
            return Some(format!(
                "image {k}, macrobloc {mb} ({}, {}) : bits lus avant lui {} (jeu {}) ; macrobloc d'avant parti de {} (jeu {})",
                mb % 16,
                mb / 16,
                ours[mb],
                theirs[mb],
                ours[mb.saturating_sub(1)],
                theirs[mb.saturating_sub(1)]
            ));
        }
        let frame = &yuv[k * YUV_SIZE..(k + 1) * YUV_SIZE];
        let (luma, chroma) = decoder.picture();
        let first_wrong = |ours: &[u8], theirs: &[u8], rows: usize| {
            (0..rows * VX_PITCH)
                .find(|&i| ours[i] != theirs[i])
                .map(|i| (i % VX_PITCH, i / VX_PITCH))
        };
        if let Some((x, y)) = first_wrong(luma, &frame[..VX_PITCH * H], H) {
            return Some(format!(
                "image {k} : luminance différente en ({x}, {y}), macrobloc {} ; nous {} jeu {}",
                (y / 16) * 16 + x / 16,
                luma[y * VX_PITCH + x],
                frame[y * VX_PITCH + x]
            ));
        }
        if let Some((x, y)) = first_wrong(chroma, &frame[VX_PITCH * H..], H / 2) {
            return Some(format!(
                "image {k} : chrominance différente à l'octet ({x}, {y}), macrobloc {} ; nous {} jeu {}",
                (y / 8) * 16 + x / 16,
                chroma[y * VX_PITCH + x],
                frame[VX_PITCH * H + y * VX_PITCH + x]
            ));
        }
    }
    None
}

#[test]
fn our_decoder_paints_what_the_game_paints() {
    let (Some(tables), Some(game)) = (tables(), game_bits()) else {
        return;
    };
    let mut wrong = Vec::new();
    for (run, film) in [(0, "MOV007"), (4, "MOV002")] {
        for screen in ['U', 'D'] {
            if let Some(why) = first_difference(&tables, &game, run, film, screen) {
                wrong.push(format!("{film}_{screen} : {why}"));
            }
        }
    }
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}
