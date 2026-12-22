//! 12.5, B3 (EXP-073) : l'établi du concours de nettoyage contre le jeu, tour par tour.
//!
//! Relevé : `shop_releve.sh` avec `HADRON_TOOL=brush` sur les films du développeur
//! (`traces/brush/<film>-brush/shots/brush_film.log`, [brush_film.lua]) : à chaque tour de la
//! scène (`BrushSceneUpdate`) les images du tour et le générateur (`K`), l'établi (`U`), le
//! stylet (`P`) et la manette (`G`) ; le résultat à la fermeture (`R`).
//!
//! Image : comme le juge de *Polish Robo* au Garage (`garage_polish`, G5), mais l'établi seul, en
//! mode 0, sur le Robo tiré : on lui donne à chaque tour le stylet et les touches du film, et sa
//! ligne `U` doit rester celle du jeu. Le rayon du stylet (quelle tache est touchée) a besoin des
//! modèles : ici le chercheur rend la tache où le film est allé.
//!
//! Sans la ROM ou le relevé, le test l'annonce et s'arrête.

use hadron_difftest::read_brush_log;
use hadron_sim::Rand;
use hadron_sim::adventure::Pad;
use hadron_sim::garage::Touch;
use hadron_sim::garage::brush_scene::BrushScene;
use hadron_sim::garage::polish::{NONE, Picker, Polish};

use crate::files::{repo_root, rom, trace};

/// Le chercheur du film : la tache du gros plan du tour suivant, si le film y est allé.
struct FilmPicker(Option<u16>);

impl Picker for FilmPicker {
    fn pick(&mut self, _: &Polish, _: i32, _: i32) -> Option<u16> {
        self.0
    }
}

/// L'établi dans l'ordre de la ligne `U` (sans « actif »).
fn polish_line(p: &Polish) -> Vec<i64> {
    let mut v = vec![
        i64::from(p.view_mode),
        i64::from(p.spot),
        i64::from(p.flags),
        p.cloth as i64,
        i64::from(p.wear),
    ];
    v.extend(p.counts.iter().map(|&c| i64::from(c)));
    v.extend(p.segments.values.iter().map(|&c| i64::from(c)));
    v
}

/// Rejoue le concours du relevé `name` (`traces/brush/<name>/shots/` : le carnet, et la partie
/// au départ du carnet, `save_game.bin`, don de chiffons compris) (la ligne `shift` places plus
/// loin que celle tirée : 0 ; le témoin, 1) ; rend le nombre de tours identiques. `None` sans relevé.
fn replay(name: &str, shift: usize) -> Option<usize> {
    let rom = rom()?;
    let dir = format!("traces/brush/{name}/shots");
    let (Some(log), Ok(block)) = (
        trace(format!("{dir}/brush_film.log")),
        std::fs::read(repo_root().join(format!("{dir}/save_game.bin"))),
    ) else {
        eprintln!("{dir} : relevé absent, test ignoré.");
        return None;
    };
    let (tours, result) = read_brush_log(&log);
    let q = log.lines().find(|l| l.starts_with("Q;")).expect("ligne Q");
    let picked: usize = q.split(';').nth(3).expect("tiré").parse().expect("tiré");
    let lines = hadron_assets::load_brush_list(rom, "bsh010").expect("liste");
    let line = &lines[(picked + shift) % lines.len()];
    let (robo, _) = hadron_assets::load_commander_robo(rom, &line.commander).expect("Robo");
    let sheet = hadron_assets::polish_sheet(rom, &robo.body).expect("fiche du corps");
    let rules = hadron_assets::polish_rules(rom).expect("règles");
    // Les chiffons de la partie (objets ITM04 à ITM06 : `+0xA5 + 0x1E + ligne`) et l'usure du
    // *Super* (`+0x2E84`), comme le Garage.
    let cloths = hadron_assets::cloth_lines(rom).map(|l| i32::from(block[0xA5 + 0x1E + l] as i8));
    let wear = i32::from_le_bytes(block[0x2E84..0x2E88].try_into().expect("usure"));
    let mut rand = Rand::from_seed(tours[0].rand);
    let mut scene = BrushScene::open(Polish::open(
        rules,
        &sheet,
        &hadron_assets::brush_levels(line),
        (cloths, wear),
        None,
        false,
        &mut rand,
    ));
    let mut pad = Pad::default();
    let mut compared = 0;
    // Le tour où le Robo devient tout propre (l'horloge `+0x78` posée au relâcher qui le finit) et celui
    // où l'établi demande sa sortie, chez nous.
    let (mut clean_at, mut exit_at) = (None, None);
    for (k, tour) in tours.iter().enumerate() {
        let at = format!("{name}, tour {k}");
        let mut ours = polish_line(&scene.polish);
        let mut game = tour.polish.clone();
        ours[2] &= 0x3C;
        game[2] &= 0x3C;
        assert_eq!(ours, game, "{at} : établi (nous, le jeu)");
        assert_eq!(rand.state(), tour.rand, "{at} : générateur");
        assert_eq!(
            i64::from(scene.polish.busy),
            tour.busy,
            "{at} : occupation (nous, le jeu)"
        );
        assert!(!scene.exit, "{at} : la scène est déjà fermée chez nous");
        compared += 1;
        let before = if k == 0 {
            tour.frames
        } else {
            tours[k - 1].frames
        };
        pad.read(tour.pad[3], before as u16);
        let (was_down, down, x, y, delta) = tour.stylus();
        let touch = Touch {
            was_down,
            down,
            x,
            y,
        };
        let next = tours.get(k + 1).map(|t| &t.polish);
        let target = match next {
            Some(b) if tour.polish[0] == 1 && b[0] == 2 => Some(b[1] as u16),
            _ => Some(NONE),
        };
        let t = scene.update(&pad, touch, delta, tour.frames, &mut rand);
        if scene.exit {
            // `BrushSceneCheckExit` : la scène se ferme sans dessiner ; le jeu aussi, au dernier
            // tour du carnet.
            assert_eq!(
                k + 1,
                tours.len(),
                "{at} : la scène se ferme (nous) avant le jeu"
            );
            break;
        }
        scene.draw(touch, &mut rand, &mut FilmPicker(target));
        if clean_at.is_none() && scene.polish.clock_stopped {
            clean_at = Some(k);
        }
        if exit_at.is_none() && t.exit {
            exit_at = Some(k);
        }
    }
    // L'horloge du tout propre : posée par le tour où le Robo l'est devenu (le carnet la voit au
    // début du tour suivant).
    // Ce que `BrushResultApplyCloths` réécrit dans la partie : les chiffons Super, Normal, Dirty et
    // l'usure du résultat, ceux de l'établi à sa fermeture.
    if let Some(r) = result {
        let [normal, sup, dirty] = scene.polish.counts.map(i64::from);
        assert_eq!(
            r[1..5],
            [sup, normal, dirty, i64::from(scene.polish.wear)],
            "{name} : chiffons et usure du résultat (le jeu, nous)"
        );
    }
    assert!(scene.exit, "{name} : la scène ne se ferme pas chez nous");
    let game_clean = tours.iter().position(|t| t.clean).map(|k| k - 1);
    assert_eq!(
        clean_at, game_clean,
        "{name} : le tour du tout propre (nous, le jeu)"
    );
    // La durée et le résultat : nos images du premier tour au tout propre (le client ne compte
    // pas le chargement de l'écran par la console), contre ceux du jeu.
    if let (Some(clean), Some(r)) = (clean_at, result) {
        let frames: u64 = tours[..=clean].iter().map(|t| t.frames as u64).sum();
        let ours = hadron_assets::brush_seconds_from_frames(frames);
        let game = r[5] as i32;
        assert!(
            ours == game || ours + 1 == game,
            "{name} : durée {ours} s, jeu {game} s"
        );
        assert_eq!(
            hadron_assets::brush_result(line, true, ours),
            hadron_assets::brush_result(line, true, game),
            "{name} : rang et gain"
        );
        eprintln!("{name} : {ours} s chez nous, {game} s dans le jeu, même rang");
    }
    eprintln!(
        "{name} : tout propre au tour {clean_at:?}, sortie demandée au tour {exit_at:?} sur {}",
        tours.len()
    );
    eprintln!(
        "{name} : {compared} tours de l'établi identiques au jeu ; résultat du jeu {result:?}"
    );
    Some(compared)
}

#[test]
fn the_brush_contests_follow_the_game() {
    // `brush-rapide-brush-cloths` : le film rapide rejoué avec un Super usé à 340 et deux Dirty
    // donnés (`HADRON_CLOTHS=1`) : l'établi les offre, et la partie les garde.
    for name in [
        "brush-rapide-brush",
        "brush-lent-brush",
        "brush-abandon-brush",
        "brush-rapide-brush-cloths",
    ] {
        replay(name, 0);
    }
}

/// Témoin : le concours rapide joué sur le Robo suivant de la liste : ses taches ne partent pas
/// de la même saleté, l'établi s'écarte du jeu dès le premier tour.
#[test]
#[should_panic(expected = "établi")]
fn another_robo_breaks_the_contest() {
    if replay("brush-rapide-brush", 1).is_none() {
        panic!("établi (ROM ou relevé absents : témoin sans objet)");
    }
}
