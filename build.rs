//! Intègre l'icône et les informations de version dans l'exécutable Windows.
//! Sans outil de ressources (rc.exe absent), le build continue avec un simple avertissement.

fn main() {
    let icon = "icons/isel_jog.ico";
    println!("cargo:rerun-if-changed={icon}");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let mut res = winresource::WindowsResource::new();
    res.set_icon(icon)
        .set("ProductName", "Isel Jog")
        .set("FileDescription", "Isel Jog - pilotage manuel des fraiseuses Isel IMC4")
        .set("LegalCopyright", "(c) 2026-11 Emmanuel Firre - GPL-3.0-or-later");
    if let Err(e) = res.compile() {
        println!("cargo:warning=icône non intégrée : {e}");
    }
}
