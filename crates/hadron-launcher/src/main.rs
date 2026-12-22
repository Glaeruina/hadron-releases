//! La fenêtre du launcher : ce que la machine a de particulier (ses dossiers), puis
//! [`hadron_launcher::app::App`].

// Pas de console derrière la fenêtre, dans la version finale.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use anyhow::Context;
use hadron_launcher::app::{App, Env, SIZE};
use hadron_launcher::package::public_key;
use hadron_launcher::texts::Lang;

fn main() -> anyhow::Result<()> {
    let exe = std::env::current_exe().context("chemin du launcher")?;
    // Téléchargements, Bureau, Documents, et le dossier du launcher lui-même.
    let known = [
        dirs::download_dir(),
        dirs::desktop_dir(),
        dirs::document_dir(),
    ];
    let beside = exe.parent().map(|p| p.to_owned());
    // Le dossier des programmes d'un seul utilisateur : aucun droit d'administrateur à demander.
    let programs = dirs::data_local_dir().context("dossier de l'utilisateur")?;
    let env = Env {
        dirs: beside
            .into_iter()
            .chain(known.into_iter().flatten())
            .collect(),
        install_dir: programs.join("Programs").join("Hadron"),
        // L'anglais au départ, quelle que soit la langue de Windows (choix du développeur) ; celle
        // que le joueur choisit est retenue.
        language: Lang::En,
        key: public_key()?,
        releases: hadron_launcher::online::releases(),
        relaunch: true,
        exe,
    };
    let window = egui::ViewportBuilder::default()
        .with_inner_size(SIZE)
        .with_resizable(false)
        .with_maximize_button(false)
        .with_icon(eframe::icon_data::from_png_bytes(include_bytes!(
            "../assets/icone.png"
        ))?);
    let options = eframe::NativeOptions {
        viewport: window,
        centered: true,
        ..Default::default()
    };
    eframe::run_native(
        "Hadron",
        options,
        Box::new(|cc| Ok(Box::new(App::new(&cc.egui_ctx, env)))),
    )
    .map_err(|error| anyhow::anyhow!("fenêtre : {error}"))
}
