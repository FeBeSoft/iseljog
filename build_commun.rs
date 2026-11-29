// Partie commune des build.rs des logiciels FeBe en Rust (À propos commun, a_propos.rs).
// Original : H:\_src\_commun\rust\build_commun.rs. Chaque logiciel en garde une copie à côté de
// son build.rs et l'inclut par `include!("build_commun.rs");`, puis appelle :
//     a_propos_commun("../_commun", "assets", "Cargo.lock", &["eframe", "egui", ...]);
// (chemins relatifs au dossier du Cargo.toml du logiciel).

/// Copie les fichiers communs FeBe dans OUT_DIR (ou leur copie de secours `secours/`, pour un
/// dépôt cloné seul) et relève dans Cargo.lock la version des bibliothèques `biblios`.
#[allow(dead_code)]
fn a_propos_commun(commun: &str, secours: &str, cargo_lock: &str, biblios: &[&str]) {
    let manifest = std::path::PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap_or_default());
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap_or_default());
    // (fichier commun, copie de secours, nom dans OUT_DIR)
    for (rel, sec, nom) in [
        ("auteur/bio.txt", "bio.txt", "bio.txt"),
        ("auteur/auteur.jpg", "auteur.jpg", "auteur.jpg"),
        ("liens/liens.txt", "liens.txt", "liens.txt"),
        ("rgpd/rgpd.txt", "rgpd.txt", "rgpd.txt"),
        ("rgpd/reference.txt", "rgpd-reference.txt", "rgpd-reference.txt"),
        ("rgpd/version.txt", "rgpd-version.txt", "rgpd-version.txt"),
    ] {
        let c = manifest.join(commun).join(rel);
        let s = manifest.join(secours).join(sec);
        // surveiller les deux : le fichier commun peut apparaître ou changer à tout moment
        println!("cargo:rerun-if-changed={}", c.display());
        println!("cargo:rerun-if-changed={}", s.display());
        let src = if c.exists() { c } else { s };
        if let Err(e) = std::fs::copy(&src, out.join(nom)) {
            println!("cargo:warning=fichier commun introuvable ({}) : {e}", src.display());
            let _ = std::fs::write(out.join(nom), "");
        }
    }
    // versions des bibliothèques : une ligne « nom|version », dans l'ordre de `biblios`
    let lock = manifest.join(cargo_lock);
    println!("cargo:rerun-if-changed={}", lock.display());
    let texte = std::fs::read_to_string(&lock).unwrap_or_default();
    let mut trouve: Vec<(String, String)> = Vec::new();
    let mut nom = String::new();
    for l in texte.lines() {
        if let Some(n) = l.strip_prefix("name = \"") {
            n.trim_end_matches('"').clone_into(&mut nom);
        } else if let Some(v) = l.strip_prefix("version = \"")
            && biblios.contains(&nom.as_str())
            && !trouve.iter().any(|(n, _)| *n == nom)
        {
            trouve.push((nom.clone(), v.trim_end_matches('"').to_owned()));
        }
    }
    trouve.sort_by_key(|(n, _)| biblios.iter().position(|b| b == n));
    let corps: Vec<String> = trouve.iter().map(|(n, v)| format!("{n}|{v}")).collect();
    let _ = std::fs::write(out.join("versions.txt"), corps.join("\n"));
}
