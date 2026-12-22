//! L'écran *Mission Battle* de Notes (M6-c0, lot d, EXP-074) : sa logique tour par tour, et ses
//! deux écrans image par image, contre le relevé `notes_missions` (`teleport_fight.sh` : le
//! carnet `MK` de `npc_film.lua`, une capture par image, les touches du pilote).
//!
//! Image : on rejoue les mêmes touches dans notre écran, et à chaque tour on compare son carnet et
//! sa photo à ceux du jeu ; trois séances : l'ouverture depuis Notes, puis le retour d'une
//! mission jouée.
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use hadron_client::mission_check_scene::{MissionCheckArtSet, MissionCheckScene};
use hadron_sim::adventure::Pad;
use hadron_sim::mission_check::{Kept, MissionCheck};

use crate::assets_common::director::dumped_film_save;
use crate::assets_common::items_view::{keys_at, read_keys};
use crate::files::{repo_root, rom, trace};

const DIR: &str = "traces/teleport/notes_missions";
/// Le dessin d'un tour se voit depuis le départ du tour suivant + 2, jusqu'à celui d'après (un
/// tour qui réécrit les textes dure deux images sur la console : non imité).
const OFFSET: i64 = 2;

/// Une ligne `MK` : l'image, puis état, tours, groupe, rang, ligne, haut, colonne, rangée, et les
/// luminosités (la fiche, la liste).
type Line = (i64, [i32; 10]);

fn lines(text: &str) -> Vec<Vec<Line>> {
    let mut out: Vec<Vec<Line>> = Vec::new();
    for l in text.lines().filter_map(|l| l.strip_prefix("MK;")) {
        let f: Vec<i64> = l.split(';').map(|v| v.parse().expect("nombre")).collect();
        // (Les deux drapeaux de texte, f[9] et f[10], ne sont pas comparés.)
        let kept = [1, 2, 3, 4, 5, 6, 7, 8, 11, 12].map(|k| f[k] as i32);
        if f[2] == 0 {
            out.push(Vec::new());
        }
        out.last_mut().expect("séance").push((f[0], kept));
    }
    out
}

fn ours(s: &MissionCheck) -> [i32; 10] {
    [
        s.state.into(),
        s.tours as i32,
        s.group.into(),
        s.rank.into(),
        s.at.row.into(),
        s.at.top.into(),
        s.at.column.into(),
        s.at.line.into(),
        s.bright[1].into(),
        s.bright[0].into(),
    ]
}

/// Les différences entre nos écrans et la capture de l'image `n` : (haut, bas), en pixels ; `None`
/// sans capture.
fn differences(dir: &str, n: i64, (top, bottom): &(Vec<u8>, Vec<u8>)) -> Option<(usize, usize)> {
    let path = repo_root().join(format!("{dir}/fight/{n:05}.png"));
    let shot = image::open(path).ok()?.to_rgba8().into_raw();
    let count = |a: &[u8], b: &[u8]| a.chunks(4).zip(b.chunks(4)).filter(|(a, b)| a != b).count();
    let half = 256 * 192 * 4;
    Some((count(top, &shot[..half]), count(bottom, &shot[half..])))
}

#[test]
fn the_mission_check_screen_follows_the_game() {
    // La première écriture de la fiche : la description pas encore peinte dans la mémoire vidéo
    // quand ses sprites paraissent (le temps de calcul de la console, non imité).
    judge(DIR, 2, &[(535, 0, 690)]);
}

/// Les fiches dont une pièce ou l'arène porte une icône (M6-c0, lot g).
#[test]
fn the_cards_with_icons_follow_the_game() {
    judge("traces/teleport/icons_missions", 1, &[]);
}

/// Le film du dossier `dir` : `count` séances, les images différentes `known`.
fn judge(dir: &str, count: usize, known: &[(i64, usize, usize)]) {
    let Some(rom) = rom() else { return };
    let (Some(log), Some(keys), Some(save)) = (
        trace(format!("{dir}/fight/npc_film.log")),
        trace(format!("{dir}/play/play.keys")),
        dumped_film_save(&format!("{dir}/fight")),
    ) else {
        return;
    };
    let keys = read_keys(&keys);
    let set = MissionCheckArtSet::load(rom).expect("images");
    let block = save.game.as_ref().expect("partie").to_bytes();
    let cards = hadron_assets::mission_check::mission_cards(rom, &block, &set.system);
    let sessions = lines(&log);
    assert_eq!(sessions.len(), count, "séances relevées");
    let (mut tours, mut same, mut differ) = (0, 0, Vec::new());
    for session in &sessions {
        let first = session[0].1;
        // Rouvert après une mission : le curseur gardé.
        let kept = (first[0] == 4).then(|| Kept {
            row: first[4] as u8,
            top: first[5] as u8,
            column: first[6] as u8,
            line: first[7] as u8,
        });
        let mut scene = MissionCheckScene::new(&set, cards.clone(), kept);
        let mut pad = Pad::default();
        // (La touche tenue à l'image N + 1 du film est lue par le tour parti à l'image N.)
        pad.read(keys_at(&keys, session[0].0).0, 1);
        for (k, &(image, line)) in session.iter().enumerate() {
            assert_eq!(ours(&scene.screen), line, "image {image} : état de l'écran");
            let frames = k
                .checked_sub(1)
                .map_or(1, |p| (image - session[p].0) as u16);
            pad.read(keys_at(&keys, image + 1).0, frames);
            if scene.tour(&set, &mut pad, i32::from(frames)) {
                assert_eq!(k + 1, session.len(), "image {image} : fini trop tôt");
                break;
            }
            tours += 1;
            let shown = scene.images();
            let start = |n: usize| session.get(n).map(|l| l.0 + OFFSET);
            let (Some(from), Some(to)) = (start(k + 1), start(k + 2)) else {
                continue;
            };
            for n in from..to {
                match differences(dir, n, &shown) {
                    Some((0, 0)) => same += 1,
                    Some((top, bottom)) => {
                        differ.push((n, top, bottom));
                        dump(n, &shown);
                    }
                    None => {}
                }
            }
        }
    }
    eprintln!(
        "Mission Battle : {tours} tours identiques ; {same} images identiques, {} différentes {:?}",
        differ.len(),
        &differ[..differ.len().min(40)]
    );
    assert_eq!(differ, known, "images différentes");
}

/// `HADRON_DUMP=<image>,…` : nos deux écrans de ces images, dans `CARGO_TARGET_TMPDIR`.
fn dump(n: i64, (top, bottom): &(Vec<u8>, Vec<u8>)) {
    let wanted = std::env::var("HADRON_DUMP").unwrap_or_default();
    if !wanted.split(',').any(|w| w == n.to_string()) {
        return;
    }
    let pixels = [top.as_slice(), bottom.as_slice()].concat();
    image::RgbaImage::from_raw(256, 384, pixels)
        .expect("image")
        .save(format!("{}/mc_{n:05}.png", env!("CARGO_TARGET_TMPDIR")))
        .expect("écriture");
}

/// La mission jouée depuis cet écran (`sub_time60`, adversaire à 1 PV) : la même séance que
/// depuis un guide, de l'écran d'avant-combat à la sortie de la scène de fin.
#[test]
#[ignore = "lent : --include-ignored à la clôture d'une étape"]
fn the_mission_played_from_notes_looks_like_the_game() {
    use crate::day1_fight_frames::{Help, StoryFight, replay};
    let fight = StoryFight {
        dir: "traces/teleport/notes_missions/fight/",
        commander: "",
        rules: "",
        help: Help::FoeOneHp,
        mission: Some((3, 0)),
    };
    let Some(t) = replay(&fight, 0, None) else {
        return;
    };
    // L'écran des missions revient à l'image 3 804.
    let differ: Vec<i64> = t.differ.into_iter().filter(|&n| n < 3804).collect();
    eprintln!("la mission depuis Notes : {} images identiques", t.same);
    assert!(t.logic > 100 && t.same > 1300);
    assert_eq!(differ, [] as [i64; 0], "images différentes");
}
