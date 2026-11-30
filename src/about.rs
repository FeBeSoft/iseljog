//! Ce qui est propre à Isel Jog dans la fenêtre « À propos ». L'affichage est commun aux
//! logiciels FeBe (a_propos.rs, copie de H:\_src\_commun\rust\a_propos.rs).

use eframe::egui::{self, RichText, TextureHandle, Ui};

use crate::a_propos::{self, Logiciel, Theme};
use crate::widgets::{BG, BLUE, LINE, MUTED, PANEL2, TEXT, bold, mono};

/// Étape de développement affichée avec le numéro de version.
pub const STAGE: &str = "bêta 20261129";
pub const NOM: &str = "Isel Jog";
pub const COPYRIGHT: &str = "© 2026 Emmanuel Firre";
pub const SITE: &str = "https://iseljog.fe-be.fr/";
pub const CONTACT: &str = "iseljog@fe-be.fr";
pub const GITHUB: &str = "https://github.com/FeBeSoft/iseljog";

/// « v0.1.0 bêta 20261129 ».
pub fn version_label() -> String {
    format!("v{} {STAGE}", env!("CARGO_PKG_VERSION"))
}

pub const TAGLINE: &str = "Pilotage manuel des fraiseuses Isel à contrôleur IMC4, avec l'enregistrement de toutes les trames";

pub const PRESENTATION: &str = "Isel Jog pilote à la main une fraiseuse Isel à contrôleur IMC4 reliée par un cordon USB-série : prise d'origine, déplacements X, Y, Z à pas réglables, origine pièce, broche et arrêt d'urgence logiciel. Il écoute le port série et enregistre chaque trame émise et reçue, de l'ouverture à la fermeture, pour comprendre les réactions de la machine. Outil de la suite MakerCraft.";

/// Machines connues : (machine, contrôleur, état des essais).
pub const MACHINES: &[(&str, &str, &str)] = &[("Isel CPM 2018-TS", "IMC4", "En cours de test")];

pub const MACHINES_TEXTE: &str = "D'autres machines Isel à contrôleur IMC4 devraient fonctionner, sans garantie tant qu'elles n'ont pas été essayées.

Câble : jamais de câble série standard. Le câble Isel n'a que 3 fils, avec un brochage propre à Isel : machine 1 (masse) vers ordinateur 5, machine 2 vers ordinateur 3, machine 3 vers ordinateur 2, rien sur la broche 5 de la machine, ponts 4-6 et 7-8 côté ordinateur. Un câble 3 fils ordinaire ne relie pas la masse. L'adaptateur doit être un vrai RS-232, pas un modèle TTL. Schéma sur iseljog.fe-be.fr.

Isel Jog écoute le port série et enregistre tout ce qui y passe (Options, Trames). Avec une autre machine, ou si quelque chose ne se passe pas comme prévu, envoyez le fichier de trames de la séance à iseljog@fe-be.fr, avec le modèle de la machine et ce qu'elle a fait. Rien n'est envoyé automatiquement.";

pub const ORIGIN: &str = "Isel Jog est né d'un besoin concret : piloter sa fraiseuse Isel CPM 2018 sous Windows 11, quand la suite Galaad ne s'y installe plus, et comprendre ses réactions trame par trame.";

pub const RGPD_ISEL_JOG: &str = "Isel Jog en particulier : il ne fait aucune connexion réseau. Il dialogue uniquement avec la fraiseuse par le port série (COM) de votre ordinateur. Le profil de la machine et les fichiers de trames sont enregistrés sur votre ordinateur et n'en sortent que si vous les envoyez vous-même. Il n'y a pas de vérification automatique des mises à jour : elles se font à la main depuis iseljog.fe-be.fr.";

pub const THANKS: &str = "Merci à tous ceux dont le travail a rendu Isel Jog possible :

- isel Germany AG, pour la documentation publique de ses contrôleurs et de la CPM ;
- AxeMotion et la communauté LinuxCNC, qui documentent encore les cartes IMC4 ;
- les équipes de Rust, d'egui / eframe et de la bibliothèque serialport ;
- les utilisateurs de Galaad qui gardent ces machines en service dans les collèges et les ateliers.

Et merci à vous d'utiliser Isel Jog : vos fichiers de trames aident à comprendre d'autres machines Isel.";

/// Texte des droits, sans le nom ni la ligne © (affichés à part).
pub const RIGHTS: &str = "Ce programme est un logiciel libre : vous pouvez le redistribuer et/ou le modifier selon les termes de la Licence publique générale GNU (GPL) publiée par la Free Software Foundation, version 3 de la licence ou (à votre choix) toute version ultérieure.

Ce programme est distribué dans l'espoir qu'il sera utile, mais SANS AUCUNE GARANTIE, sans même la garantie implicite de QUALITÉ MARCHANDE ou d'ADÉQUATION À UN USAGE PARTICULIER. Le texte complet de la licence est dans le fichier LICENSE fourni avec le programme.

En pratique, la GPL-3 impose à toute personne qui redistribue Isel Jog, modifié ou non :
- de conserver les mentions de droits d'auteur (donc le nom de l'auteur) et la licence ;
- de fournir le code source, y compris de ses modifications, sous la même licence ;
- d'indiquer clairement qu'une version a été modifiée.

Marques : Isel appartient à isel Germany AG, Galaad à son éditeur. Isel Jog n'est affilié à aucun des deux ni approuvé par eux ; le dialogue avec le contrôleur IMC4 s'appuie sur la documentation publique d'Isel et sur l'observation des échanges série, à des fins d'interopérabilité.

Composants tiers (licences compatibles avec la GPL-3) :
- egui, eframe : MIT / Apache-2.0
- serialport : MPL-2.0
- serde, toml, chrono, image, rfd : MIT / Apache-2.0";

/// (titre, crate de Cargo.lock pour la version ou "", rôle, adresse)
pub const SOURCES: &[(&str, &str, &str, &str)] = &[
    ("Guide de programmation iMC-M / iMC-S8", "", "Jeu d'instructions ASCII des contrôleurs Isel (PDF)", "https://isel.com/hu/mwdownloads/download/link/id/4248"),
    (
        "isel-CNC Operating System 5.x",
        "",
        "Manuel logiciel, codes d'erreur et caractères de contrôle (PDF)",
        "https://wikis.mit.edu/confluence/download/attachments/74208605/Operating%20system%205x%20English.pdf?api=v2",
    ),
    (
        "Notice de la CPM",
        "",
        "Utilisation et maintenance de la CPM (PDF)",
        "https://slms-discourse.s3.dualstack.eu-west-2.amazonaws.com/original/2X/d/dda4f22e3b2c2622744a60dacd31f18acc299e83.pdf",
    ),
    ("CPM Booster Card", "", "Carte de remplacement de l'IMC4 (AxeMotion)", "https://silo.tips/download/cpm-booster-card-retrofit-card-for-isel-imc4-controllers-user-s-guide"),
    (
        "Forum LinuxCNC",
        "",
        "Carte IMC4 des CPM et liaison série",
        "https://forum.linuxcnc.org/27-driver-boards/53141-linuxcnc-communicate-via-serial-port-to-existing-hardware",
    ),
    ("egui / eframe", "eframe", "Bibliothèque d'interface", "https://github.com/emilk/egui"),
    ("serialport-rs", "serialport", "Accès au port COM", "https://github.com/serialport/serialport-rs"),
    ("Rust", "", "Langage de l'application", "https://www.rust-lang.org/"),
];

const MISES_A_JOUR: &str = "Les nouvelles versions sont publiées sur iseljog.fe-be.fr et sur GitHub. Isel Jog ne fait aucune connexion réseau, donc ne vérifie rien de lui-même : fermer Isel Jog, puis remplacer isel-jog.exe par la nouvelle version. Le profil et les fichiers de trames sont conservés.";

const CONTACT_TEXTE: &str = "Une question, un problème avec une machine Isel, ou des fichiers de trames à partager : écrivez à l'adresse d'Isel Jog. Pour un défaut de fonctionnement, joignez le fichier de trames de la séance (Options, Trames) et les informations de version, et décrivez ce que la machine a fait. Pour tout le reste : l'adresse principale FeBe.";

/// Informations à copier pour un signalement.
pub fn version_info() -> String {
    format!(
        "Isel Jog {} {STAGE}\neframe/egui {}, serialport {}\nSystème : {} {}\nDossier : {}",
        env!("CARGO_PKG_VERSION"),
        a_propos::version_de("eframe"),
        a_propos::version_de("serialport"),
        std::env::consts::OS,
        std::env::consts::ARCH,
        isel_jog::profile::data_dir().display()
    )
}

/// Couleurs d'Isel Jog pour le module commun.
const THEME: Theme = Theme { texte: TEXT, gris: MUTED, lien: BLUE, cadre: BG, trait_: LINE, survol: PANEL2 };

/// Affiche l'onglet `onglet` de l'À propos.
pub fn afficher(ui: &mut Ui, onglet: usize, logo: Option<&TextureHandle>, photo: Option<&TextureHandle>) {
    let version = version_label();
    let infos = version_info();
    let l = Logiciel {
        nom: NOM,
        version: &version,
        droits: COPYRIGHT,
        site: SITE,
        contact: CONTACT,
        depot: GITHUB,
        biblio: "eframe",
        accroche: TAGLINE,
        presentation: PRESENTATION,
        origine: ORIGIN,
        texte_droits: RIGHTS,
        rgpd: RGPD_ISEL_JOG,
        sources: SOURCES,
        remerciements: THANKS,
        mises_a_jour: MISES_A_JOUR,
        verification: false,
        texte_contact: CONTACT_TEXTE,
        infos_version: &infos,
    };
    let images = a_propos::Images { logo, photo };
    a_propos::afficher(ui, onglet, &l, &THEME, &images, &mut machines_supportees);
}

/// Complément de l'onglet « Le logiciel » : machines supportées, câble, fichiers de trames.
fn machines_supportees(ui: &mut Ui) {
    ui.add_space(10.0);
    ui.label(RichText::new("Machines supportées").font(bold(15.0)).color(TEXT));
    ui.add_space(4.0);
    egui::Grid::new("ab-machines").num_columns(3).spacing([24.0, 6.0]).show(ui, |ui| {
        for k in ["Machine", "Contrôleur", "État"] {
            ui.label(RichText::new(k).size(13.0).color(MUTED));
        }
        ui.end_row();
        for (m, c, e) in MACHINES {
            ui.label(RichText::new(*m).font(bold(14.0)).color(TEXT));
            ui.label(RichText::new(*c).font(mono(13.0)).color(TEXT));
            ui.label(RichText::new(*e).color(TEXT));
            ui.end_row();
        }
    });
    ui.add_space(6.0);
    a_propos::cadre(ui, &THEME, MACHINES_TEXTE);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn textes_sans_tiret_cadratin() {
        for t in [ORIGIN, THANKS, RIGHTS, TAGLINE, PRESENTATION, MACHINES_TEXTE, RGPD_ISEL_JOG, MISES_A_JOUR, CONTACT_TEXTE] {
            assert!(!t.contains('\u{2014}'), "pas de tiret cadratin");
        }
        assert!(version_label().contains("bêta"));
    }
}
