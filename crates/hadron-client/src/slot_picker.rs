//! Les emplacements de sauvegarde (Phase 13, étape 13.2 ; amélioration PC, `--slots`) : trois
//! fichiers `.sav` à part (`partie1.sav`, `partie2.sav`, `partie3.sav`), chacun une vraie
//! sauvegarde de console, relisible par un émulateur. On choisit le sien au lancement, avant
//! les logos : comme on choisit sa cartouche avant d'allumer la console (le jeu lit sa
//! sauvegarde à l'allumage, `SaveLoadAllOnBoot`, et l'écran-titre en dépend déjà : *Battle
//! Data*, *Options*, *Story*).
//!
//! Image : la fiche de commandeur de la partie visée et une barre par emplacement, lues dans les
//! fichiers ([`crate::slot_cards`]) : sur les deux écrans de la DS en mode DS
//! ([`crate::slot_ds`], maquette D1), au large en 16:9 (maquette S2) ; la souris y marche aussi.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use hadron_sim::Buttons;

use crate::enhancements::Language;
use crate::menu_text::{tr, tr_with};
use crate::slot_cards::{SlotArt, SlotCard};
use crate::slot_ds::DsSlots;

use crate::settings_menu::{OPENING, Repeat, SOUND_MOVE, SOUND_OK, move_cursor};

/// Le nombre d'emplacements (choix du développeur, 2026-12-12).
pub const SLOTS: usize = 3;

/// Le fichier de l'emplacement `k` (1 à [`SLOTS`]) : `base` suivi du numéro (`out/jeu/partie`
/// → `out/jeu/partie2.sav`).
pub fn slot_path(base: &Path, k: usize) -> PathBuf {
    let mut name = base.as_os_str().to_owned();
    name.push(format!("{k}.sav"));
    PathBuf::from(name)
}

/// L'emplacement de `base` (0 à [`SLOTS`] − 1) enregistré le dernier, parmi ceux qui ont une partie
/// commencée et lisible.
pub fn latest_slot(base: &Path) -> Option<usize> {
    let saved_at = |k: usize| {
        let path = slot_path(base, k + 1);
        let save = hadron_formats::read_save(&std::fs::read(&path).ok()?).ok()?;
        let started = save.game.is_some_and(|game| game.state > 0);
        (started && !save.broken).then(|| std::fs::metadata(&path).ok()?.modified().ok())?
    };
    (0..SLOTS)
        .filter_map(|k| Some((saved_at(k)?, k)))
        .max()
        .map(|(_, k)| k)
}

/// Ce qu'une ligne montre d'un emplacement `k` dont le fichier a les octets `bytes` (`None` :
/// pas de fichier) : (nom du joueur, jour de l'histoire).
/// Dans la langue `lang` (13.4).
pub fn summary(k: usize, bytes: Option<&[u8]>, lang: Language) -> (String, String) {
    let empty = (format!("{k}  ---"), tr(lang, "New game").to_owned());
    let Some(bytes) = bytes else {
        return empty;
    };
    let Ok(save) = hadron_formats::read_save(bytes) else {
        return (format!("{k}  ---"), tr(lang, "Unreadable").to_owned());
    };
    if save.broken {
        return (format!("{k}  ---"), tr(lang, "Damaged").to_owned());
    }
    let name = save.system.as_ref().map(|s| s.player_name());
    match (name, &save.game) {
        (Some(name), Some(game)) => {
            let day = hadron_assets::game_day(&game.to_bytes());
            (
                format!("{k}  {name}"),
                tr_with(lang, "Day {}", &day.to_string()),
            )
        }
        (Some(name), None) => (format!("{k}  {name}"), tr(lang, "New game").to_owned()),
        _ => empty,
    }
}

/// L'écran des emplacements.
#[derive(Clone, Debug)]
pub struct SlotPicker {
    /// Une ligne par emplacement (texte, valeur).
    pub rows: Vec<(String, String)>,
    /// La loupe : 0 fermé, [`OPENING`] grand ouvert.
    counter: i32,
    cursor: usize,
    last: Buttons,
    /// L'emplacement choisi (0 à [`SLOTS`] − 1) ; la loupe se referme, puis le jeu démarre.
    pub chosen: Option<usize>,
    /// La croix tenue (comme dans les listes du jeu).
    repeat: Repeat,
    /// Les sons demandés depuis le dernier [`Self::take_sounds`] : ceux du menu de l'écran-titre
    /// (déplacement, validation ; `SoundRequest::Screen`).
    sounds: Vec<u8>,
    /// Les fiches des emplacements et leurs images, au large.
    wide: Option<(Arc<[SlotCard; SLOTS]>, Arc<SlotArt>)>,
    /// Les deux écrans du mode DS.
    ds: Option<Arc<DsSlots>>,
}

impl SlotPicker {
    /// Les emplacements de `base`, lus sur le disque, écrits dans la langue `lang`.
    pub fn new(base: &Path, lang: Language) -> Self {
        let rows = (1..=SLOTS)
            .map(|k| summary(k, std::fs::read(slot_path(base, k)).ok().as_deref(), lang))
            .collect();
        Self::with_rows(rows)
    }

    fn with_rows(rows: Vec<(String, String)>) -> Self {
        SlotPicker {
            rows,
            counter: 0,
            cursor: 0,
            last: Buttons::NONE,
            chosen: None,
            repeat: Repeat::default(),
            sounds: Vec::new(),
            wide: None,
            ds: None,
        }
    }

    /// Le même écran au large, avec les fiches `cards`.
    pub fn with_cards(mut self, cards: [SlotCard; SLOTS], art: SlotArt) -> Self {
        self.wide = Some((Arc::new(cards), Arc::new(art)));
        self
    }

    /// Le même écran en mode DS.
    pub fn with_ds(mut self, ds: DsSlots) -> Self {
        self.ds = Some(Arc::new(ds));
        self
    }

    /// Les deux écrans du mode DS (RGBA, 256 × 192 chacun), en fondu à l'ouverture et à la
    /// fermeture, et la recette haute définition de celui du haut, s'ils sont là.
    pub fn ds_screens(&self) -> Option<(Vec<u8>, Vec<u8>, crate::hd::Recipe)> {
        let light = self.counter as f32 / OPENING as f32;
        Some(self.ds.as_ref()?.screens(self.cursor, light))
    }

    /// L'image au large (342 × 192) et ce que son HUD montre, si les fiches sont là.
    pub fn wide(&self) -> Option<(&[u8], crate::garage_hud::GarageHudValues)> {
        let (cards, art) = self.wide.as_ref()?;
        let values = crate::garage_hud::GarageHudValues {
            slots: Some(crate::garage_hud::SlotsValues {
                cards: cards.clone(),
                art: art.clone(),
                cursor: self.cursor,
            }),
            light: self.counter as f32 / OPENING as f32,
            ..Default::default()
        };
        Some((&art.back, values))
    }

    /// Un clic sur l'emplacement `k` : il est visé ; déjà visé, il est choisi.
    pub fn click(&mut self, k: usize) {
        if self.chosen.is_some() || self.counter < OPENING || k >= self.rows.len() {
            return;
        }
        if k == self.cursor {
            self.confirm();
        } else {
            self.cursor = k;
            self.sounds.push(SOUND_MOVE);
        }
    }

    /// L'emplacement visé.
    pub fn cursor(&self) -> usize {
        self.cursor
    }

    /// L'écran refait (une autre langue) : grand ouvert, l'emplacement `k` visé comme avant.
    pub fn resume(&mut self, k: usize) {
        (self.counter, self.cursor) = (OPENING, k);
        // (Les touches tenues ne comptent pas comme des appuis.)
        self.last = Buttons::from_bits(Buttons::MASK);
    }

    fn confirm(&mut self) {
        self.chosen = Some(self.cursor);
        self.sounds.push(SOUND_OK);
    }

    /// Les sons demandés depuis l'appel d'avant, à jouer.
    pub fn take_sounds(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.sounds)
    }

    /// Un tour (à la cadence du jeu) avec les touches DS `held` : la loupe s'ouvre, la croix
    /// choisit, A valide et la loupe se referme. Vrai : c'est fini, [`Self::chosen`] est posé.
    pub fn tour(&mut self, held: Buttons) -> bool {
        let pressed = held & !self.last;
        self.last = held;
        if self.chosen.is_some() {
            self.counter -= 1;
            return self.counter <= 0;
        }
        if self.counter < OPENING {
            self.counter += 1;
            return false;
        }
        if move_cursor(&mut self.cursor, self.rows.len(), held, &mut self.repeat) {
            self.sounds.push(SOUND_MOVE);
        }
        if pressed.contains(Buttons::A) {
            self.confirm();
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slots_are_numbered_files_beside_the_base() {
        let path = slot_path(Path::new("out/jeu/partie"), 2);
        assert_eq!(path, PathBuf::from("out/jeu/partie2.sav"));
    }

    /// `quick_start` : la partie enregistrée la dernière, parmi celles qu'on peut reprendre ; une puce
    /// vierge ou illisible, même plus récente, ne compte pas ; sans partie, rien.
    #[test]
    fn the_latest_slot_is_the_last_one_saved() {
        use hadron_formats::{BlockKind, SAVE_SIZE, write_block};
        use std::time::{Duration, SystemTime};
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp/dernier");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("dossier");
        let base = dir.join("partie");
        let put = |k: usize, chip: &[u8], age: u64| {
            std::fs::write(slot_path(&base, k), chip).expect("puce");
            let file = std::fs::File::options()
                .write(true)
                .open(slot_path(&base, k));
            let at = SystemTime::now() - Duration::from_secs(age);
            file.and_then(|f| f.set_modified(at)).expect("date");
        };
        assert_eq!(latest_slot(&base), None);
        let chip = |state: i32| {
            let mut chip = vec![0xFF; SAVE_SIZE];
            let mut block = vec![0; BlockKind::Game.size()];
            block[0x14..0x18].copy_from_slice(&state.to_le_bytes());
            write_block(&mut chip, BlockKind::Game, &block).expect("bloc");
            // (Sans les deux autres, la puce serait abîmée.)
            for kind in [BlockKind::System, BlockKind::E600] {
                write_block(&mut chip, kind, &vec![0; kind.size()]).expect("bloc");
            }
            chip
        };
        put(1, &chip(1), 300);
        put(3, &chip(0), 10);
        assert_eq!(latest_slot(&base), Some(0), "pas la partie à commencer");
        put(2, &chip(2), 100);
        assert_eq!(latest_slot(&base), Some(1));
        put(3, &[1, 2, 3], 10);
        assert_eq!(latest_slot(&base), Some(1), "pas la puce illisible");
        put(1, &chip(1), 5);
        assert_eq!(latest_slot(&base), Some(0));
    }

    #[test]
    fn an_empty_or_unreadable_slot_says_so() {
        assert_eq!(summary(1, None, Language::English).1, "New game");
        assert_eq!(
            summary(2, Some(&[1, 2, 3]), Language::English).1,
            "Unreadable"
        );
        assert_eq!(summary(1, None, Language::French).1, "Nouvelle partie");
        // Une puce effacée (que des 0xFF) : aucun bloc, une partie neuve.
        let blank = vec![0xFF; hadron_formats::SAVE_SIZE];
        assert_eq!(summary(3, Some(&blank), Language::English).1, "New game");
    }

    #[test]
    fn the_cross_chooses_and_a_confirms_after_the_opening() {
        let rows = (1..=SLOTS)
            .map(|k| summary(k, None, Language::English))
            .collect();
        let mut p = SlotPicker::with_rows(rows);
        // A pendant la loupe : rien.
        for _ in 0..OPENING {
            assert!(!p.tour(Buttons::A));
        }
        p.tour(Buttons::NONE);
        p.tour(Buttons::DOWN);
        p.tour(Buttons::NONE);
        p.tour(Buttons::A);
        assert_eq!(p.chosen, Some(1));
        // La loupe se referme, puis c'est fini.
        let tours = (0..2 * OPENING)
            .take_while(|_| !p.tour(Buttons::NONE))
            .count();
        assert_eq!(tours, OPENING as usize - 1);
    }
}
