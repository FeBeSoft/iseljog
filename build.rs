//! Intègre l'icône et les informations de version dans l'exécutable Windows.
//! Sans outil de ressources (rc.exe absent), le build continue avec un simple avertissement.

/// Copie un fichier de `H:\_src\_commun` dans `OUT_DIR`, ou sa copie de secours `assets/`
/// quand le dossier commun est absent (dépôt cloné seul).
fn commun(rel: &str, nom: &str) {
    let manifest = std::path::PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap_or_default());
    let commun = manifest.join("..").join("_commun").join(rel);
    let secours = manifest.join("assets").join(nom);
    let src = if commun.exists() { commun } else { secours };
    println!("cargo:rerun-if-changed={}", src.display());
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap_or_default()).join(nom);
    if let Err(e) = std::fs::copy(&src, &out) {
        panic!("{} introuvable : {e}", src.display());
    }
}

fn main() {
    commun("auteur/bio.txt", "bio.txt");
    commun("liens/liens.txt", "liens.txt");
    commun("rgpd/rgpd.txt", "rgpd.txt");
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
