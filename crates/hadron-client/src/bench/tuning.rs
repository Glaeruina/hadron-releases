//! Le panneau « Réglages de l'IA » du banc : les réglages de la fiche `commander` qu'on peut
//! retoucher un par un, sur une copie de la fiche choisie (le jeu ne change jamais).
//!
//! Image : la feuille de consignes du joueur invisible, photocopiée ; on raye et on récrit
//! quelques lignes de la copie au crayon. Seules les lignes faciles à lire sont proposées :
//! interrupteurs, réactions, délais, sauts au hasard, pourcentage des manœuvres. Les grandes
//! tables (courbes du tir par distance, chances par classe de mouvement, chemins) restent
//! celles de la fiche.
//!
//! Règle des curseurs : une valeur n'est **écrite que si on la touche**. Les curseurs ne
//! bornent jamais une valeur de la fiche hors de leur plage (`SliderClamping::Never`), et la
//! chance d'une ligne non touchée garde ses 1/4096 exacts.

use hadron_sim::ai::{Chance, Profile};

/// Une chance fx32 de la fiche vaut ce nombre par pourcent (`0x64000` = 100 %,
/// `AiRandPercentFx`).
const FX_PER_PERCENT: f64 = 4096.0;

/// Les six réactions (`+ 0x344`), dans l'ordre de la fiche (`docs/re/formats/perform.md`).
const REACTIONS: [&str; 6] = [
    "sauter devant des balles",
    "X devant des balles proches",
    "esquiver une bombe",
    "esquiver un pod",
    "sauter devant une attaque chargée",
    "X devant une attaque chargée",
];

/// Décrit le panneau pour `profile` ; rend `true` si une valeur a changé à cette image.
pub fn edit(ui: &mut egui::Ui, profile: &mut Profile) -> bool {
    let mut changed = false;
    egui::Grid::new("banc-ia-reglages")
        .num_columns(2)
        .spacing([12.0, 4.0])
        .show(ui, |ui| {
            // `|=` : « ou » qui garde un `true` déjà vu (une seule valeur touchée suffit).
            ui.label("Permis");
            ui.horizontal_wrapped(|ui| {
                changed |= switch(ui, &mut profile.can_move, "bouger, sauter");
                changed |= switch(ui, &mut profile.gun.allowed, "tir");
                changed |= switch(ui, &mut profile.bomb.allowed, "bombe");
                changed |= switch(ui, &mut profile.pod.allowed, "pod");
                changed |= switch(ui, &mut profile.can_charge, "attaque chargée");
            });
            ui.end_row();
            heading(ui, "Réactions (chance, %)");
            // `iter_mut().zip(…)` : chaque case du tableau avec son nom, sans indice.
            for (value, name) in profile.react_percent.iter_mut().zip(REACTIONS) {
                changed |= percent(ui, name, value);
            }
            heading(ui, "Délais avant le prochain examen (pas)");
            let [ground, air] = &mut profile.gun.retry;
            changed |= steps(ui, "tir au sol", ground);
            changed |= steps(ui, "tir en l'air", air);
            changed |= steps(ui, "bombe", &mut profile.bomb.retry);
            changed |= steps(ui, "pod", &mut profile.pod.retry);
            changed |= steps(ui, "attaque chargée", &mut profile.charge_delay);
            heading(ui, "Au hasard");
            changed |= chance(ui, "saut au sol", &mut profile.random_jump);
            changed |= chance(ui, "second appui en l'air", &mut profile.air_press);
            heading(ui, "Pendant une manœuvre (délais ÷, chances ×)");
            let [maneuver, transform] = &mut profile.scale_percent;
            changed |= scale(ui, "pourcentage", maneuver);
            changed |= scale(ui, "élan de transformation", transform);
        });
    changed
}

/// Un titre de groupe, sur toute la ligne.
fn heading(ui: &mut egui::Ui, text: &str) {
    ui.strong(text);
    ui.end_row();
}

/// Un interrupteur de la fiche (0 : jamais) en case à cocher ; cocher écrit 1.
fn switch(ui: &mut egui::Ui, value: &mut i32, text: &str) -> bool {
    let mut on = *value != 0;
    let changed = ui.checkbox(&mut on, text).changed();
    if changed {
        *value = i32::from(on);
    }
    changed
}

/// Un pourcentage entier (tiré de 1 à 100 par `AiRandPercent`).
fn percent(ui: &mut egui::Ui, name: &str, value: &mut i32) -> bool {
    ui.label(name);
    let changed = ui
        .add(
            egui::Slider::new(value, 0..=100)
                .suffix(" %")
                .clamping(egui::SliderClamping::Never),
        )
        .changed();
    ui.end_row();
    changed
}

/// Un nombre de pas (jamais négatif).
fn steps(ui: &mut egui::Ui, name: &str, value: &mut i32) -> bool {
    ui.label(name);
    let changed = ui.add(egui::DragValue::new(value).suffix(" pas")).changed();
    *value = (*value).max(0);
    ui.end_row();
    changed
}

/// Un essai au hasard : les pas entre deux essais, et sa chance fx32 montrée en %.
fn chance(ui: &mut egui::Ui, name: &str, value: &mut Chance) -> bool {
    ui.label(name);
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label("tous les");
        changed |= ui
            .add(egui::DragValue::new(&mut value.steps).suffix(" pas"))
            .changed();
        value.steps = value.steps.max(0);
        let mut shown = f64::from(value.chance) / FX_PER_PERCENT;
        let slider = egui::Slider::new(&mut shown, 0.0..=100.0)
            .suffix(" %")
            .max_decimals(1)
            .clamping(egui::SliderClamping::Never);
        // Réécrite seulement si on la touche : sinon elle garde ses 1/4096.
        if ui.add(slider).changed() {
            value.chance = (shown * FX_PER_PERCENT).round() as i32;
            changed = true;
        }
    });
    ui.end_row();
    changed
}

/// Le pourcentage des manœuvres (`AiScaleByProfilePercent` : 0 compte comme 1).
fn scale(ui: &mut egui::Ui, name: &str, value: &mut i16) -> bool {
    ui.label(name);
    let changed = ui
        .add(
            egui::Slider::new(value, 0..=200)
                .suffix(" %")
                .clamping(egui::SliderClamping::Never),
        )
        .changed();
    ui.end_row();
    changed
}
