//! Les langues de la ROM Europe posées sur la ROM USA (13.4, EXP-076). Sans l'une des deux ROM,
//! le test l'annonce et se termine.

use hadron_formats::read_messages;
use hadron_rom::Rom;

use crate::files::{repo_root, rom_path};

/// Les deux ROM, la USA à soi (elle va être modifiée) ; `None` si l'une manque.
fn roms() -> Option<(Rom, Rom)> {
    let read = |path: std::path::PathBuf| {
        let rom = std::fs::read(&path)
            .ok()
            .and_then(|b| Rom::from_bytes(b).ok());
        if rom.is_none() {
            eprintln!("{} absente : test ignoré.", path.display());
        }
        rom
    };
    Some((
        read(rom_path())?,
        read(repo_root().join("rom/cra-europe.nds"))?,
    ))
}

/// Parmi les messages à partir du numéro `from`, combien sont identiques (octet pour octet) dans
/// `usa` et `ours`, au même numéro (sur combien).
fn same_texts(usa: &[u8], ours: &[u8], from: usize) -> (usize, usize) {
    let (usa, ours) = (read_messages(usa).unwrap(), read_messages(ours).unwrap());
    let same = usa
        .iter()
        .zip(&ours)
        .skip(from)
        .filter(|(a, b)| a.raw == b.raw)
        .count();
    (same, usa.len() - from)
}

/// Le président Halburn : la ROM USA lui donne le dessin de son majordome ; celui d'Europe a les mêmes
/// cellules et les mêmes animations (la simulation ne voit pas la différence), d'autres pixels.
#[test]
fn halburn_is_no_longer_drawn_as_his_butler() {
    use hadron_assets::{load_chibi_art, load_chibi_tracks};
    let Some((mut rom, europe)) = roms() else {
        return;
    };
    let draw = |rom: &Rom, name: &str| {
        let art = load_chibi_art(rom, name).expect("dessin");
        (format!("{:?}", art.cells), (art.tiles, art.palette))
    };
    let tracks =
        |rom: &Rom, name: &str| format!("{:?}", load_chibi_tracks(rom, name).expect("animations"));
    let (butler, usa, moves) = (draw(&rom, "jiiya"), draw(&rom, "lam"), tracks(&rom, "lam"));
    assert!(usa == butler, "la ROM USA : le même dessin");
    assert!(hadron_assets::use_europe_chibi(&mut rom, &europe, "lam"));
    let ours = draw(&rom, "lam");
    assert!(
        ours.0 == usa.0 && tracks(&rom, "lam") == moves,
        "découpe, animations"
    );
    assert!(ours.1 != usa.1, "le même dessin");
    assert!(draw(&rom, "jiiya") == butler, "le majordome");
    // La passante : même règle ; elle n'a pas bougé avec Halburn.
    let (usa, moves) = (draw(&rom, "woman"), tracks(&rom, "woman"));
    assert!(hadron_assets::use_europe_chibi(&mut rom, &europe, "woman"));
    let ours = draw(&rom, "woman");
    assert!(ours.0 == usa.0 && tracks(&rom, "woman") == moves);
    assert!(ours.1 != usa.1, "le même dessin");
    assert!(!hadron_assets::use_europe_chibi(
        &mut rom, &europe, "absent"
    ));
}

#[test]
fn french_files_land_on_the_usa_numbers() {
    let Some((mut rom, europe)) = roms() else {
        return;
    };
    let usa = |rom: &Rom, path: &str| rom.file(path).unwrap().data.to_vec();
    let (usa_system, usa_advice) = (
        usa(&rom, "msg/msg_system.cbmg"),
        usa(&rom, "msg/advice.cbmg"),
    );
    let replaced = hadron_assets::use_europe_language(&mut rom, &europe, "fr").unwrap();
    eprintln!("{replaced} fichiers remplacés");
    // 572 textes et 143 images traduits, moins ceux sans fichier de base, plus la police.
    assert!(replaced > 700, "{replaced} fichiers remplacés seulement");

    // Renumérotés : posé par la même fonction, l'anglais d'Europe (`_en`, souvent mot pour mot
    // celui des USA) retombe sur les textes des USA aux mêmes numéros, à partir du message
    // inséré par l'Europe (avant, rien ne bouge). Erreur volontaire : les fichiers tels que
    // l'Europe les range, sans renumérotation.
    let (mut english, europe_again) = roms().unwrap();
    hadron_assets::use_europe_language(&mut english, &europe_again, "en").unwrap();
    for (path, usa, from) in [
        ("msg/msg_system.cbmg", &usa_system, 234),
        ("msg/advice.cbmg", &usa_advice, 0),
    ] {
        let (same, total) = same_texts(usa, english.file(path).unwrap().data, from);
        let raw = europe.file(&format!("{path}_en")).unwrap().data;
        let (shifted, _) = same_texts(usa, raw, from);
        eprintln!("{path} : {same} / {total} textes identiques ; sans renumérotation : {shifted}");
        assert!(same * 2 > total, "{path} : {same} / {total}");
        assert!(
            shifted * 10 < same,
            "{path} : juge trop indulgent ({shifted} / {total})"
        );
    }

    // Le « No. » d'Europe rangé après les messages des USA : « n° » en français.
    let system = read_messages(rom.file("msg/msg_system.cbmg").unwrap().data).unwrap();
    assert!(
        system[hadron_assets::NUMBER_PREFIX]
            .raw
            .starts_with(b"n\xB0")
    );

    // La police : celle d'Europe ; un fichier non traduit : celui des USA.
    let font = "msg/nitro_font_latin_L.lz";
    assert_eq!(
        rom.file(font).unwrap().data,
        europe.file(font).unwrap().data
    );
    let model = "model_hi/body_parts/SV_01_H.nsbmdlz";
    let id = rom.file(model).unwrap().id;
    assert_eq!(
        rom.file(model).unwrap().data,
        rom.file_data(id.into()).unwrap()
    );
}
