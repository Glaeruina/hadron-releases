//! La pile du fil principal du client : 8 Mo au lieu de 1 Mo (le défaut de Windows).
//!
//! Pourquoi : en `opt-level = 1` (profil `dev`), `main`, `map_app::run` et `window_event`
//! réservent chacune jusqu'à 200 Ko de pile (toutes leurs grosses variables, toutes branches
//! confondues) ; empilées sous la boucle de winit, puis un tour de combat de la démo de
//! l'écran-titre, elles dépassaient 1 Mo (`STATUS_STACK_OVERFLOW`, EXP-068 partie f-e). Les
//! fils des tests ont déjà plus de pile, d'où un débordement que seul le client voyait.
//!
//! Et l'icône que Windows montre pour `hadron-client.exe` : celle du launcher (la tête de Hadron).

fn main() {
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rustc-link-arg-bins=/STACK:8388608");
    }
    println!("cargo:rerun-if-changed=../hadron-launcher/assets/icone.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut resource = winresource::WindowsResource::new();
        resource.set_icon("../hadron-launcher/assets/icone.ico");
        resource.set("ProductName", "Hadron");
        resource.set("FileDescription", "Hadron");
        resource.compile().expect("icône du jeu");
    }
}
