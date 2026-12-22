//! L'icône et le nom que Windows montre pour `Hadron.exe`.

fn main() {
    println!("cargo:rerun-if-changed=assets/icone.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut resource = winresource::WindowsResource::new();
        resource.set_icon("assets/icone.ico");
        resource.set("ProductName", "Hadron");
        resource.set("FileDescription", "Hadron");
        resource.compile().expect("icône du launcher");
    }
}
