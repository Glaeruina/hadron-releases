//! Intermède « le son des écrans » : les demandes de son de l'aiguilleur (`Adventure::sounds`)
//! contre celles du jeu (relevé `tools/bizhawk-lua/screens_sound.py`, lignes `s…` de l'outil
//! HadronSound dans `traces/sound_screens/<film>/sound.log`).
//!
//! Les deux côtés sont ramenés aux demandes de haut niveau, écrites en texte court : `C9` (son
//! commun 9), `U1/4/32` (son rythmé), `L2` (jeu de sons), `push`, `pop`, `B17` (musique),
//! `N0` (musique arrêtée, fondu 0), `M:STOP` (musique par son nom), `F0` (bruitages arrêtés),
//! `X` (tout s'arrête). Côté jeu, les appels faits de l'intérieur d'une autre demande sont
//! écartés d'après l'adresse de l'appelant (la musique que rejoue un dépilement, l'arrêt que
//! fait un changement de jeu de sons…). Les bruitages des combats, jugés ailleurs, sont écartés
//! des deux côtés, de même que les arrêts que nous ne rendons pas (`CommonSeStop`, les sons
//! d'ambiance des maquettes, l'arrêt d'un son de film, non relevé).
//!
//! Partie d : avec le son du jeu branché, nos appels de départ à NitroSystem aussi, au bit près :
//! `S<groupe>/<priorité>/<archive>/<rang>` (`NNS_SndArcPlayerStartSeqArcEx`, lignes `sS`) et
//! `Q<groupe>/<priorité>/<séquence>` (`NNS_SndArcPlayerStartSeqEx`, lignes `sQ`) : les groupes et
//! priorités de la table commune, des sons rythmés, des pupitres, de la musique.

use hadron_audio::game::NitroCall;
use hadron_client::adventure_flow::Adventure;
use hadron_sim::sound::{Music, SoundRequest};

use crate::files::repo_root;

/// Les appels internes, par l'adresse de l'appelant : `SoundBgmPlay` depuis `PlaySoundA`
/// (`0x02037148`) et `SoundBgmStatePop` (`0x02037560`) ; `SoundBgmStop` depuis `SoundBgmPlay`
/// (`0x02037180`) et `PlaySoundA` (`0x02037130`) ; `SoundStopAll` depuis `SoundSetLoad`
/// (`0x020376B4`) et `SoundArchiveOpen` (`0x020379A8`).
const INTERNAL: [&str; 6] = [
    "02037148", "02037560", "02037180", "02037130", "020376B4", "020379A8",
];

/// Notre demande, en texte court (`None` : écartée).
fn ours(r: &SoundRequest) -> Option<String> {
    Some(match *r {
        SoundRequest::Screen(n) => format!("C{n}"),
        SoundRequest::ScreenStop { n, fade } => format!("Y{n}/{fade}"),
        SoundRequest::Common(c) => format!("C{}", c as u8),
        SoundRequest::Cue { mode, arc, index } => format!("U{mode}/{arc}/{index}"),
        SoundRequest::SetLoad(n) => format!("L{n}"),
        SoundRequest::BgmPush => "push".to_owned(),
        SoundRequest::Music(Music::Resume | Music::ResumeAfterKo) => "pop".to_owned(),
        SoundRequest::Bgm(n) => format!("B{n}"),
        SoundRequest::Music(Music::Stop { fade }) => format!("N{fade}"),
        // Les musiques du combat sont nommées par leur rôle : n'importe quel nom.
        SoundRequest::Music(_) => "M:*".to_owned(),
        SoundRequest::Named(name) => format!("M:{}", name.as_str()),
        SoundRequest::EffectsStopFade(f) => format!("F{f}"),
        SoundRequest::StopEverything => "X".to_owned(),
        SoundRequest::Play { .. }
        | SoundRequest::Stop { .. }
        | SoundRequest::StopAll { .. }
        | SoundRequest::Stage(_)
        | SoundRequest::StageStop { .. }
        | SoundRequest::CueStop { .. }
        // La seconde voie d'ambiance ne part que si elle ne joue pas déjà (le jeu ne la note
        // qu'alors) : écartée des deux côtés (mode 10).
        | SoundRequest::CueIfIdle { .. } => return None,
    })
}

/// Les demandes du relevé `film`, avec leur image comptée depuis `start` (`None` sans relevé).
pub fn game(film: &str, start: i64) -> Option<(Vec<(i64, String)>, i64)> {
    let path = repo_root().join(format!("traces/sound_screens/{film}/sound.log"));
    let Ok(text) = std::fs::read_to_string(&path) else {
        eprintln!("{} absent : son non jugé.", path.display());
        return None;
    };
    let mut out = Vec::new();
    let mut end = 0;
    for line in text.lines() {
        let f: Vec<&str> = line.split(';').collect();
        if let Some(image) = f.get(2).and_then(|v| v.parse::<i64>().ok()) {
            end = end.max(image - start);
        }
        if !f[0].starts_with('s') || f.len() < 4 {
            continue;
        }
        let internal = INTERNAL.contains(f.last().expect("champs"));
        let short = match (f[0], f[3]) {
            ("sC", n) => format!("C{n}"),
            ("sY", n) => format!("Y{n}/{}", f[4]),
            // Le mode 10 : la seconde voie d'ambiance des maquettes, écartée ; sauf le son de
            // l'annonce d'un combat (`AdvDirectorBattleIntroState`).
            ("sU", "10") if f.last() != Some(&"02137174") => continue,
            ("sU", m) => format!("U{m}/{}/{}", f[4], f[5]),
            ("sL", n) => format!("L{n}"),
            ("sK", p) => p.to_owned(),
            ("sB", n) if !internal => format!("B{n}"),
            ("sN", n) if !internal => format!("N{n}"),
            ("sM", name) => format!("M:{name}"),
            ("sZ", "StopAll") if !internal => "X".to_owned(),
            ("sZ", "PlayersStopFade") => format!("F{}", f[4]),
            ("sS", _) => format!("S{}/{}/{}/{}", f[4], f[6], f[7], f[8]),
            ("sQ", _) => format!("Q{}/{}/{}", f[3], f[5], f[6]),
            _ => continue,
        };
        out.push((f[2].parse::<i64>().expect("image") - start, short));
    }
    Some((out, end))
}

/// Notre appel de départ, en texte court (`None` : pas un départ).
fn call(c: &NitroCall) -> Option<String> {
    Some(match *c {
        NitroCall::StartArchived {
            group,
            priority,
            arc,
            index,
            ..
        } => format!("S{group}/{priority}/{arc}/{index}"),
        NitroCall::StartSequence { group, seq, .. } => format!("Q{group}/-1/{seq}"),
        _ => return None,
    })
}

thread_local! {
    /// Le collecteur des demandes de tous les tours de la boucle (jour 1 : combats compris, joués
    /// par un autre juge), allumé par [`start_hearing`].
    static HEARD: std::cell::RefCell<Option<Vec<SoundRequest>>> = const { std::cell::RefCell::new(None) };
}

/// Le collecteur allumé, vide.
pub fn start_hearing() {
    HEARD.with_borrow_mut(|h| *h = Some(Vec::new()));
}

/// Les demandes d'un tour, gardées si le collecteur est allumé.
pub fn hear(sounds: &[SoundRequest]) {
    HEARD.with_borrow_mut(|h| {
        if let Some(v) = h {
            v.extend_from_slice(sounds);
        }
    });
}

/// Les demandes gardées ; le collecteur éteint.
pub fn heard() -> Vec<SoundRequest> {
    HEARD.with_borrow_mut(|h| h.take().unwrap_or_default())
}

/// Nos demandes, tour par tour, avec les images de leur tour.
#[derive(Default)]
pub struct SoundJudge {
    ours: Vec<((i64, i64), String)>,
    windows: Vec<(i64, i64)>,
}

impl SoundJudge {
    /// Le tour que `flow` vient de jouer, entre les images `from` et `to` du relevé : ses
    /// demandes, et ses appels de départ à NitroSystem (avec le son du jeu branché).
    pub fn add(&mut self, from: i64, to: i64, flow: &mut Adventure) {
        self.windows.push((from, to));
        let named = flow.sounds.iter().filter_map(ours).map(|s| ((from, to), s));
        self.ours.extend(named);
        let calls = flow.take_sound_calls();
        self.ours
            .extend(calls.iter().filter_map(call).map(|c| ((from, to), c)));
    }

    /// Le tour `k` d'un carnet aux images `images` : `after` si sa ligne est notée après la
    /// logique (le tour finit à son image), sinon avant (il commence à son image).
    pub fn add_at(&mut self, images: &[i64], k: usize, after: bool, flow: &mut Adventure) {
        let image = images[k];
        let (from, to) = if after {
            (k.checked_sub(1).map_or(image, |p| images[p]), image)
        } else {
            (image, images.get(k + 1).copied().unwrap_or(image + 2))
        };
        self.add(from, to, flow);
    }

    /// Le tour `k` qui ouvre un écran : sa mise en place se fait pendant le chargement, entre le
    /// tour d'avant et le premier tour noté du nouvel écran ; la fenêtre va du tour d'avant au
    /// tour d'après.
    pub fn add_around(&mut self, images: &[i64], k: usize, flow: &mut Adventure) {
        let before = k.checked_sub(1).map_or(images[k], |p| images[p]);
        let after = images.get(k + 1).copied().unwrap_or(images[k] + 2);
        self.add(before, after, flow);
    }

    /// Le premier dessin de la carte reprise, joué avant le tour `k` : entre le tour d'avant et
    /// celui-ci.
    pub fn add_before(&mut self, images: &[i64], k: usize, flow: &mut Adventure) {
        let before = k.checked_sub(1).map_or(images[k], |p| images[p]);
        self.add(before, images[k], flow);
    }

    /// Nos demandes d'un tour, sans images (un passage joué avec des touches fabriquées).
    pub fn add_unplaced(&mut self, sounds: &[SoundRequest]) {
        self.windows.push((i64::MIN, i64::MAX));
        let named = sounds
            .iter()
            .filter_map(ours)
            .map(|s| ((i64::MIN, i64::MAX), s));
        self.ours.extend(named);
    }

    /// Le juge des passages seuls, dans l'ordre, sans les images : les demandes autres que les
    /// sons communs (jeu de sons, pile, musiques, arrêts, sons rythmés), toutes celles du
    /// relevé `film` depuis l'allumage contre toutes les nôtres. Rend leur nombre.
    pub fn check_passages(&self, film: &str) -> Option<usize> {
        self.check_passages_from(film, false)
    }

    /// Comme [`Self::check_passages`] ; `prefix` : nos demandes contre le début du relevé
    /// seulement (le film relevé a continué au-delà de notre boucle).
    pub fn check_passages_from(&self, film: &str, prefix: bool) -> Option<usize> {
        self.check_passages_since(film, prefix, i64::MIN)
    }

    /// Comme [`Self::check_passages_from`], le relevé pris depuis son image `since`.
    pub fn check_passages_since(&self, film: &str, prefix: bool, since: i64) -> Option<usize> {
        let (game, _) = game(film, 0)?;
        let game: Vec<&str> = game
            .iter()
            .filter(|(image, _)| *image >= since)
            .map(|(_, g)| g.as_str())
            .filter(|g| !g.starts_with(['C', 'S', 'Q', 'Y']))
            .collect();
        let ours: Vec<&str> = self
            .ours
            .iter()
            .map(|(_, o)| o.as_str())
            .filter(|o| !o.starts_with(['C', 'S', 'Q', 'Y']))
            .collect();
        // `HADRON_SOUND_DUMP` : nos passages dans `target/tmp/<film>_ours.txt` (diagnostic).
        if std::env::var("HADRON_SOUND_DUMP").is_ok() {
            let path = repo_root().join(format!("target/tmp/{film}_ours.txt"));
            std::fs::create_dir_all(path.parent().expect("dossier")).expect("dossier");
            std::fs::write(
                &path,
                ours.join(
                    "
",
                ),
            )
            .expect("passages");
            let all: Vec<&str> = self.ours.iter().map(|(_, o)| o.as_str()).collect();
            std::fs::write(
                path.with_extension("all"),
                all.join(
                    "
",
                ),
            )
            .expect("demandes");
        }
        let game = if prefix {
            &game[..ours.len().min(game.len())]
        } else {
            &game[..]
        };
        // Les musiques d'un combat sont nommées par leur rôle : n'importe quel nom.
        let same = |o: &&str, g: &&str| o == g || (*o == "M:*" && g.starts_with("M:"));
        let first = ours.iter().zip(game).position(|(o, g)| !same(o, g));
        assert!(
            first.is_none() && ours.len() == game.len(),
            "{film} : les passages, dans l'ordre ; premier écart n° {first:?} ; nous {:?} ; jeu {:?}",
            &ours[first.unwrap_or(0).saturating_sub(3)..],
            &game[first.unwrap_or(0).saturating_sub(3)..]
        );
        Some(game.len())
    }

    /// Les sons communs seuls (`C…`), dans l'ordre, ceux du relevé `film` depuis son image
    /// `since` contre tous les nôtres. Rend leur nombre.
    pub fn check_common_since(&self, film: &str, since: i64) -> Option<usize> {
        let (game, _) = game(film, 0)?;
        let game: Vec<&str> = game
            .iter()
            .filter(|(image, g)| *image >= since && g.starts_with('C'))
            .map(|(_, g)| g.as_str())
            .collect();
        let ours: Vec<&str> = self
            .ours
            .iter()
            .map(|(_, o)| o.as_str())
            .filter(|o| o.starts_with('C'))
            .collect();
        let first = ours.iter().zip(&game).position(|(o, g)| o != g);
        assert!(
            first.is_none() && ours.len() == game.len(),
            "{film} : les sons communs, dans l'ordre ; premier écart n° {first:?} ; nous {:?} ;              jeu {:?}",
            &ours[first.unwrap_or(0).saturating_sub(3)..],
            &game[first.unwrap_or(0).saturating_sub(3)..]
        );
        Some(game.len())
    }

    /// Le juge contre le relevé `film` (images depuis `start`) : les demandes du jeu tombées
    /// pendant nos tours, mêmes demandes, même ordre, même tour (la fin du tour comprise : un
    /// tour qui charge des fichiers déborde sur l'image où le suivant commence). Rend le nombre
    /// de demandes, ou `None` sans relevé.
    pub fn check(&self, film: &str, start: i64) -> Option<usize> {
        let (game, end) = game(film, start)?;
        let game: Vec<(i64, String)> = game
            .into_iter()
            .filter(|(image, _)| self.windows.iter().any(|&(a, b)| (a..=b).contains(image)))
            .collect();
        // Nos tours qui commencent après la fin du relevé ne sont pas jugés.
        let ours: Vec<_> = self
            .ours
            .iter()
            .filter(|((from, _), _)| *from <= end)
            .collect();
        // `SOUND_DIAG` : le premier tour dont le nombre de demandes diffère (bornes strictes).
        if std::env::var("SOUND_DIAG").is_ok() {
            let mut windows: Vec<(i64, i64)> = ours.iter().map(|(w, _)| *w).collect();
            windows.dedup();
            for (from, to) in windows {
                let n_ours: Vec<&str> = ours
                    .iter()
                    .filter(|(w, _)| *w == (from, to))
                    .map(|(_, o)| o.as_str())
                    .collect();
                let n_game: Vec<&str> = game
                    .iter()
                    .filter(|(i, _)| (from..to).contains(i))
                    .map(|(_, g)| g.as_str())
                    .collect();
                if n_ours.len() != n_game.len() {
                    eprintln!("tour {from} à {to} : nous {n_ours:?}, jeu {n_game:?}");
                }
            }
        }
        // Tour par tour : les demandes d'un même tour, sans ordre entre elles (deux demandes du
        // même tour sur des lecteurs différents sonnent pareil dans un ordre ou l'autre ; notre
        // Garage rend ses sons communs et ses musiques dans deux listes).
        let mut k = 0;
        while k < ours.len().min(game.len()) {
            let window = ours[k].0;
            let n = ours[k..].iter().take_while(|(w, _)| *w == window).count();
            let end = (k + n).min(game.len());
            let mut o: Vec<&str> = ours[k..k + n].iter().map(|(_, o)| o.as_str()).collect();
            let mut g: Vec<&str> = game[k..end].iter().map(|(_, g)| g.as_str()).collect();
            // Les musiques d'un combat, nommées par leur rôle chez nous : le nom du jeu.
            for o in o.iter_mut().filter(|o| **o == "M:*") {
                if let Some(name) = g.iter().find(|g| g.starts_with("M:")) {
                    *o = name;
                }
            }
            o.sort_unstable();
            g.sort_unstable();
            let (from, to) = window;
            let inside = game[k..end]
                .iter()
                .all(|(image, _)| (from..=to).contains(image));
            assert!(
                o == g && inside,
                "{film} : demandes n° {k} à {} : nous {o:?} au tour des images {from} à {to}, \
                 jeu {:?} ; nous autour : {:?}",
                k + n - 1,
                &game[k.saturating_sub(8)..(end + 2).min(game.len())],
                &ours[k.saturating_sub(8)..(k + n + 2).min(ours.len())]
            );
            k += n;
        }
        assert_eq!(
            ours.len(),
            game.len(),
            "{film} : nombre de demandes ; nous {:?} ; jeu {:?}",
            &ours[ours.len().min(game.len())..],
            &game[ours.len().min(game.len())..]
        );
        Some(game.len())
    }
}
