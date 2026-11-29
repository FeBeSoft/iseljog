//! Intègre l'icône et les informations de version dans l'exécutable Windows, et prépare l'À propos
//! commun aux logiciels FeBe (fichiers communs et versions des bibliothèques, build_commun.rs).
//! Sans outil de ressources (rc.exe absent), le build continue avec un simple avertissement.

include!("build_commun.rs");

fn main() {
    a_propos_commun("../_commun", "assets", "Cargo.lock", &["eframe", "egui", "serialport", "serde", "toml", "chrono", "rfd", "image"]);
    let icon = "icons/isel_jog.ico";
    println!("cargo:rerun-if-changed={icon}");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let mut res = winresource::WindowsResource::new();
    res.set_icon(icon)
        .set("ProductName", "Isel Jog")
        .set("FileDescription", "Isel Jog - pilotage manuel des fraiseuses Isel IMC4")
        .set("LegalCopyright", "(c) 2026 Emmanuel Firre - GPL-3.0-or-later");
    if let Err(e) = res.compile() {
        println!("cargo:warning=icône non intégrée : {e}");
    }
}
