//! Le menu du banc : un formulaire (arène, corps, quatre pièces, IA adverse, handicap) et le bouton
//! « Lancer ».
//!
//! Image : un bon de commande qu'on remplit au comptoir. Changer une case ne change rien au
//! combat en cours ; « Lancer » pose le bon sur le comptoir ([`Menu::take_request`]), et le
//! programme (`main.rs`) va chercher le nouveau combat dans la ROM.

use hadron_sim::handicap::Handicap;

use super::catalog::{Catalog, Entry};
use crate::setup::Setup;

/// Les quatre choix du handicap, avec leur texte (ceux du jeu : « HP down 25% »…).
const HANDICAPS: [(Handicap, &str); 4] = [
    (Handicap::Off, "aucun"),
    (Handicap::Down25, "PV −25 %"),
    (Handicap::Down50, "PV −50 %"),
    (Handicap::Down75, "PV −75 %"),
];

/// La largeur de la colonne du formulaire, en points : les listes (280) et leurs noms.
const FORM_WIDTH: f32 = 390.0;

/// Le formulaire du banc.
pub struct Menu {
    /// Les listes lues dans la ROM.
    catalog: Catalog,
    /// Le réglage en cours d'édition (au départ : celui de la ligne de commande).
    pub choice: Setup,
    /// La dernière erreur de chargement, montrée sous le formulaire.
    pub error: Option<String>,
    /// Le bon posé par « Lancer », en attendant que le programme le prenne.
    request: Option<Setup>,
    /// Le combat demandé par « Lancer » est en route (le bouton attend).
    pub loading_fight: bool,
    /// Le texte de recherche de chaque liste (arène, corps, pistolet, bombe, pod, jambes, IA).
    filters: [String; 7],
}

impl Menu {
    /// Le formulaire rempli avec `setup`, ses listes tirées de `catalog`.
    pub fn new(catalog: Catalog, setup: Setup) -> Self {
        Self {
            catalog,
            choice: setup,
            error: None,
            request: None,
            loading_fight: false,
            // `Default` d'un tableau : sept `String` vides.
            filters: Default::default(),
        }
    }

    /// Prend le bon posé par « Lancer » (et le retire du comptoir), s'il y en a un.
    pub fn take_request(&mut self) -> Option<Setup> {
        self.request.take()
    }

    /// Décrit le menu pour cette image, avec les images `previews` des aperçus (le Robo,
    /// l'arène) l'une sous l'autre, à droite du formulaire (`None` : pas d'aperçu). Rend
    /// `true` si le menu demande à se fermer (« Lancer » ou « Fermer »).
    pub fn ui(
        &mut self,
        ui: &mut egui::Ui,
        previews: Option<[(egui::TextureId, bool); 2]>,
    ) -> bool {
        let mut close = false;
        // À gauche, une colonne : le formulaire, puis les boutons ; à droite, les deux aperçus
        // l'un sous l'autre (le Robo, puis l'arène), aussi grands que la place le permet.
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                // Largeur bornée : sinon le séparateur s'étire sur toute la fenêtre et ne
                // laisse plus de place aux aperçus.
                ui.set_max_width(FORM_WIDTH);
                self.form(ui);
                ui.separator();
                close = self.buttons(ui);
            });
            if let Some(previews) = previews {
                // Deux carrés empilés : la moitié de la hauteur restante, sans dépasser la
                // largeur restante (64 points au moins).
                let room = ui.available_size();
                let gap = ui.spacing().item_spacing.y;
                let side = ((room.y - gap) / 2.0).min(room.x).max(64.0);
                ui.vertical(|ui| show_previews(ui, previews, side));
            }
        });
        close
    }

    /// L'erreur éventuelle, les boutons, le rappel de la pause. Rend `true` si un bouton
    /// demande à fermer le menu.
    fn buttons(&mut self, ui: &mut egui::Ui) -> bool {
        if let Some(error) = &self.error {
            ui.colored_label(ui.visuals().error_fg_color, error);
        }
        let mut close = false;
        ui.horizontal(|ui| {
            // Pendant le chargement du combat, le bouton est grisé ; le menu se fermera tout
            // seul quand le combat sera prêt.
            let launch = ui.add_enabled(!self.loading_fight, egui::Button::new("Lancer"));
            if launch.clicked() {
                self.request = Some(self.choice.clone());
                self.error = None;
            }
            if self.loading_fight {
                ui.spinner();
                ui.label("chargement du combat…");
            }
            if ui.button("Réglage des relevés").clicked() {
                self.choice = Setup::default();
            }
            if ui.button("Fermer (F2)").clicked() {
                close = true;
            }
        });
        ui.label("Le combat est en pause tant que ce menu est ouvert.");
        ui.label("Agrandir la fenêtre agrandit les aperçus.");
        close
    }

    /// Les cases du formulaire.
    fn form(&mut self, ui: &mut egui::Ui) {
        // Deux colonnes : le nom de la case, la liste.
        egui::Grid::new("banc-formulaire")
            .num_columns(2)
            .spacing([12.0, 6.0])
            .show(ui, |ui| {
                let catalog = &self.catalog;
                let choice = &mut self.choice;
                // Sept emprunts mutables à la fois, un par case du tableau : `each_mut` les
                // donne sans conflit (le compilateur sait qu'ils ne se recouvrent pas).
                let [arena, body, gun, bomb, pod, legs, ai] = self.filters.each_mut();
                pick(ui, "Arène", &catalog.arenas, &mut choice.arena, arena);
                pick(ui, "Corps", &catalog.bodies, &mut choice.loadout.body, body);
                pick(ui, "Pistolet", &catalog.guns, &mut choice.loadout.gun, gun);
                pick(ui, "Bombe", &catalog.bombs, &mut choice.loadout.bomb, bomb);
                pick(ui, "Pod", &catalog.pods, &mut choice.loadout.pod, pod);
                pick(ui, "Jambes", &catalog.legs, &mut choice.loadout.legs, legs);
                // L'IA de l'adversaire : la liste rend une fiche, la ligne vide (« celle de
                // l'arène ») devient `None`.
                let mut sheet = choice.foe_ai.clone().unwrap_or_default();
                pick(ui, "IA adverse", &catalog.ais, &mut sheet, ai);
                let foe_ai = (!sheet.is_empty()).then_some(sheet);
                // Une autre fiche : les retouches de l'ancienne ne valent plus.
                if foe_ai != choice.foe_ai {
                    choice.foe_tuning = None;
                }
                choice.foe_ai = foe_ai;
                ui.label("Adversaire");
                ui.add_enabled(
                    choice.foe_ai.is_some(),
                    egui::Checkbox::new(&mut choice.foe_whole, "son Robo et son arène aussi"),
                );
                ui.end_row();
                // Case cochée : l'arène suit la fiche d'IA (l'aperçu la montre ; une autre
                // arène choisie dans la liste est aussitôt remplacée).
                if let Some(stage) = choice
                    .foe_ai
                    .as_ref()
                    .filter(|_| choice.foe_whole)
                    .and_then(|sheet| catalog.ai_arenas.get(sheet))
                {
                    choice.arena.clone_from(stage);
                }
                ui.label("Handicap");
                ui.horizontal(|ui| {
                    for (handicap, text) in HANDICAPS {
                        ui.radio_value(&mut choice.handicap, handicap, text);
                    }
                });
                ui.end_row();
                // Option d'essai, absente du jeu : partir avec 1 PV, pour voir vite la fin.
                ui.label("Essai");
                ui.horizontal(|ui| {
                    ui.checkbox(&mut choice.one_hp.ours, "nous à 1 PV");
                    ui.checkbox(&mut choice.one_hp.foe, "adversaire à 1 PV");
                });
                ui.end_row();
                // Deux réglages de la préparation du combat dans le jeu (demande du
                // développeur) : la Fusion pure permise, sa jauge pleine au départ.
                ui.label("Fusion pure");
                ui.horizontal(|ui| {
                    ui.checkbox(&mut choice.fusion.allowed, "permise");
                    let fusion = &mut choice.fusion;
                    ui.add_enabled(
                        fusion.allowed,
                        egui::Checkbox::new(&mut fusion.full, "jauge pleine au départ"),
                    );
                });
                ui.end_row();
            });
        self.tuning(ui);
    }

    /// Le panneau « Réglages de l'IA » (`bench/tuning.rs`), sur une copie de la fiche
    /// choisie dans « IA adverse » ; sans fiche choisie, une ligne qui le dit.
    fn tuning(&mut self, ui: &mut egui::Ui) {
        let choice = &mut self.choice;
        let Some(original) = choice
            .foe_ai
            .as_ref()
            .and_then(|sheet| self.catalog.ai_profiles.get(sheet))
        else {
            ui.label("Réglages de l'IA : choisis d'abord une fiche dans « IA adverse ».");
            return;
        };
        let title = match choice.foe_tuning {
            Some(_) => "Réglages de l'IA (modifiés)",
            None => "Réglages de l'IA (ceux de la fiche)",
        };
        egui::CollapsingHeader::new(title)
            // Un identifiant fixe : sinon le panneau se refermerait quand le titre change.
            .id_salt("banc-ia")
            .default_open(true)
            .show(ui, |ui| {
                // Assez court pour laisser les boutons à l'écran ; la molette fait défiler.
                egui::ScrollArea::vertical()
                    .max_height(300.0)
                    .show(ui, |ui| {
                        // `Profile` est `Copy` : on retouche une copie, la fiche reste intacte.
                        let mut profile = choice.foe_tuning.unwrap_or(*original);
                        if super::tuning::edit(ui, &mut profile) {
                            // Revenu aux valeurs de la fiche : plus rien de modifié.
                            choice.foe_tuning = (profile != *original).then_some(profile);
                        }
                    });
                let reset = ui.add_enabled(
                    choice.foe_tuning.is_some(),
                    egui::Button::new("Revenir à la fiche"),
                );
                if reset.clicked() {
                    choice.foe_tuning = None;
                }
            });
    }
}

/// Les deux aperçus (le Robo, l'arène), carrés de `side` points, l'un après l'autre ; une
/// roue tourne au milieu de celui dont le montage est en route.
fn show_previews(ui: &mut egui::Ui, previews: [(egui::TextureId, bool); 2], side: f32) {
    for (id, loading) in previews {
        let image = ui.add(egui::Image::new(egui::load::SizedTexture::new(
            id,
            [side, side],
        )));
        if loading {
            let wheel = egui::Rect::from_center_size(image.rect.center(), egui::vec2(32.0, 32.0));
            egui::Spinner::new().paint_at(ui, wheel);
        }
    }
}

/// Une ligne du formulaire : le nom de la case, puis une liste déroulante des fiches de
/// `entries` ; `value` (la fiche choisie) change quand on clique une ligne. En haut de la
/// liste, un champ de recherche (`filter`) ne garde que les lignes qui contiennent son texte.
fn pick(ui: &mut egui::Ui, name: &str, entries: &[Entry], value: &mut String, filter: &mut String) {
    ui.label(name);
    // Le texte de la fiche choisie, tel que la liste le montre.
    let shown = entries
        .iter()
        .find(|entry| entry.sheet == *value)
        .map_or_else(|| value.clone(), Entry::text);
    // `from_id_salt` : egui reconnaît chaque liste d'une image à l'autre par cet identifiant
    // (ici le nom de la case, unique dans le formulaire).
    egui::ComboBox::from_id_salt(name)
        .selected_text(shown)
        .width(280.0)
        .height(400.0)
        .show_ui(ui, |ui| {
            // Le curseur est mis dans le champ à chaque image où la liste est ouverte : on
            // tape tout de suite (un clic dans la liste la refermerait).
            ui.add(egui::TextEdit::singleline(filter).hint_text("rechercher…"))
                .request_focus();
            let needle = filter.to_lowercase();
            for entry in entries.iter().filter(|entry| entry.matches(&needle)) {
                // Mode immédiat : chaque ligne est redécrite ; un clic écrit sa fiche dans
                // `value`.
                ui.selectable_value(value, entry.sheet.clone(), entry.text());
            }
        });
    ui.end_row();
}
