//! Fenêtre « À propos » commune aux logiciels FeBe en egui, sur le modèle de MakerCraft
//! (règle FeBe du 15/11/2026) : Le logiciel, L'Auteur, Droits d'auteur, RGPD, Sources,
//! Mises à jour, Contact.
//!
//! Original : `H:\_src\_commun\rust\a_propos.rs`. Chaque logiciel en garde une copie dans
//! `src\a_propos.rs` (avec `texte_lie.rs`) : modifier l'original, puis recopier.
//! Données communes lues dans OUT_DIR, copiées par `build_commun.rs` : bio.txt, auteur.jpg,
//! liens.txt, rgpd.txt, rgpd-reference.txt, rgpd-version.txt, versions.txt.
//!
//! Le logiciel fournit ses propres textes (`Logiciel`), ses couleurs (`Theme`), son icône et la
//! photo chargées en texture, et un complément facultatif pour l'onglet « Le logiciel ».

use eframe::egui::{self, Align, Color32, CornerRadius, Frame, Layout, Margin, Pos2, Rect, RichText, ScrollArea, Sense, Shape, Stroke, TextureHandle, Ui, pos2, vec2};

/// Onglets, dans l'ordre de la règle FeBe.
pub const ONGLETS: [&str; 7] = ["Le logiciel", "L'Auteur", "Droits d'auteur", "RGPD", "Sources", "Mises à jour", "Contact"];

pub const AUTEUR: &str = "Emmanuel Firre";
pub const LICENCE: &str = "GPL-3.0 ou ultérieure";
pub const CONTACT_FEBE: &str = "contact@fe-be.fr";
pub const COMPTE_GITHUB: &str = "https://github.com/FeBeSoft";

/// Bio commune (_commun\auteur\bio.txt), liens `[libellé](adresse)`.
pub const BIO: &str = include_str!(concat!(env!("OUT_DIR"), "/bio.txt"));
/// Photo de l'auteur (_commun\auteur\auteur.jpg), à charger en texture par le logiciel.
pub const AUTEUR_JPG: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/auteur.jpg"));
const LIENS: &str = include_str!(concat!(env!("OUT_DIR"), "/liens.txt"));
const RGPD_COMMUN: &str = include_str!(concat!(env!("OUT_DIR"), "/rgpd.txt"));
const RGPD_REFERENCE: &str = include_str!(concat!(env!("OUT_DIR"), "/rgpd-reference.txt"));
const RGPD_VERSION: &str = include_str!(concat!(env!("OUT_DIR"), "/rgpd-version.txt"));
const VERSIONS: &str = include_str!(concat!(env!("OUT_DIR"), "/versions.txt"));

/// Ce qui est propre à chaque logiciel.
pub struct Logiciel<'a> {
    /// « Isel Jog »
    pub nom: &'a str,
    /// « v0.1.0 bêta 20261129 »
    pub version: &'a str,
    /// « © 2026 Emmanuel Firre »
    pub droits: &'a str,
    /// « https://iseljog.fe-be.fr/ »
    pub site: &'a str,
    /// adresse du logiciel, « iseljog@fe-be.fr »
    pub contact: &'a str,
    /// dépôt GitHub du logiciel, ou "" (le compte FeBeSoft est alors proposé)
    pub depot: &'a str,
    /// crate affichée dans la fiche (« eframe » donne « egui / eframe 0.36.0 »)
    pub biblio: &'a str,
    /// phrase en gras au-dessus de la présentation
    pub accroche: &'a str,
    pub presentation: &'a str,
    /// phrase propre au logiciel, après la bio commune (« X est né de là... »)
    pub origine: &'a str,
    /// texte des droits, sans le nom ni la ligne ©
    pub texte_droits: &'a str,
    /// paragraphe RGPD propre au logiciel, après la déclaration commune
    pub rgpd: &'a str,
    /// (titre, crate de Cargo.lock pour la version ou "", rôle, adresse)
    pub sources: &'a [(&'a str, &'a str, &'a str, &'a str)],
    pub remerciements: &'a str,
    /// explication de l'onglet Mises à jour (vérification, ou mise à jour à la main)
    pub mises_a_jour: &'a str,
    /// afficher le bouton « Vérifier maintenant »
    pub verification: bool,
    /// texte de l'onglet Contact
    pub texte_contact: &'a str,
    /// texte copié par « Copier les informations de version »
    pub infos_version: &'a str,
}

/// Couleurs du logiciel.
#[derive(Clone, Copy)]
pub struct Theme {
    pub texte: Color32,
    pub gris: Color32,
    pub lien: Color32,
    /// fond des cadres de texte
    pub cadre: Color32,
    /// traits et bordures
    pub trait_: Color32,
    /// fond des icônes survolées
    pub survol: Color32,
}

/// Images chargées par le logiciel (icône, photo de l'auteur depuis `AUTEUR_JPG`).
pub struct Images<'a> {
    pub logo: Option<&'a TextureHandle>,
    pub photo: Option<&'a TextureHandle>,
}

/// Ce que l'utilisateur a demandé.
#[derive(Default)]
pub struct Reponse {
    pub verifier_maj: bool,
}

pub fn rgpd_reference() -> &'static str {
    RGPD_REFERENCE.trim()
}

pub fn rgpd_version() -> &'static str {
    RGPD_VERSION.trim()
}

fn paires(texte: &'static str) -> Vec<(&'static str, &'static str)> {
    texte
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter_map(|l| l.split_once('|'))
        .map(|(a, b)| (a.trim(), b.trim()))
        .collect()
}

/// Liens communs FeBe dans l'ordre du fichier (FeBe, Patreon, Facebook).
pub fn liens() -> Vec<(&'static str, &'static str)> {
    paires(LIENS)
}

/// Adresse d'un lien commun par son libellé (ex. « Facebook »).
pub fn lien(libelle: &str) -> Option<&'static str> {
    liens().into_iter().find(|(l, _)| l.eq_ignore_ascii_case(libelle)).map(|(_, u)| u)
}

/// Bibliothèques et leur version, lues dans Cargo.lock à la compilation.
pub fn versions() -> Vec<(&'static str, &'static str)> {
    paires(VERSIONS)
}

/// Version d'une bibliothèque (« ? » si absente de Cargo.lock).
pub fn version_de(nom: &str) -> &'static str {
    versions().into_iter().find(|(n, _)| *n == nom).map_or("?", |(_, v)| v)
}

/// Texte complet de l'onglet RGPD : déclaration commune puis paragraphe du logiciel.
pub fn rgpd(propre: &str) -> String {
    format!("{}\n\n{propre}", RGPD_COMMUN.trim_end())
}

/// Affiche l'onglet `onglet` (rang dans `ONGLETS`) dans toute la place disponible ; chaque
/// onglet gère son propre défilement. `complement` s'affiche dans « Le logiciel », après la
/// présentation (machines supportées, extensions chargées...).
pub fn afficher(ui: &mut Ui, onglet: usize, l: &Logiciel<'_>, t: &Theme, img: &Images<'_>, complement: &mut dyn FnMut(&mut Ui)) -> Reponse {
    let mut rep = Reponse::default();
    match onglet {
        1 => auteur(ui, l, t, img.photo),
        2 => droits(ui, l, t),
        3 => onglet_rgpd(ui, l, t),
        _ => {
            ScrollArea::vertical().id_salt(("a-propos", onglet)).auto_shrink([false, false]).show(ui, |ui| {
                ui.set_width(ui.available_width() - 6.0);
                match onglet {
                    0 => logiciel(ui, l, t, img.logo, complement),
                    4 => sources(ui, l, t),
                    5 => rep.verifier_maj = mises_a_jour(ui, l, t),
                    _ => contact(ui, l, t),
                }
            });
        }
    }
    rep
}

// ------------------------------------------------------------------ éléments

fn uv() -> Rect {
    Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0))
}

fn court(url: &str) -> &str {
    url.trim_start_matches("https://").trim_start_matches("http://").trim_start_matches("www.").trim_end_matches('/')
}

/// Cadre de texte.
pub fn cadre(ui: &mut Ui, t: &Theme, texte: &str) {
    Frame::new().fill(t.cadre).stroke(Stroke::new(1.0, t.trait_)).corner_radius(CornerRadius::same(8)).inner_margin(Margin::same(14)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.add(egui::Label::new(RichText::new(texte).size(13.5).color(t.texte)).wrap());
    });
}

/// Cadre de texte avec liens intégrés `[libellé](adresse)`.
fn cadre_lie(ui: &mut Ui, t: &Theme, texte: &str) {
    Frame::new().fill(t.cadre).stroke(Stroke::new(1.0, t.trait_)).corner_radius(CornerRadius::same(8)).inner_margin(Margin::same(14)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        let style = crate::texte_lie::Style { taille: Some(13.5), couleur: Some(t.texte), couleur_lien: Some(t.lien), interligne: None };
        crate::texte_lie::afficher(ui, texte, style);
    });
}

/// Ligne de réglage : titre et explication à gauche, contenu à droite, trait dessous.
fn ligne(ui: &mut Ui, t: &Theme, titre: &str, explication: &str, droite: impl FnOnce(&mut Ui)) {
    let w = ui.available_width();
    ui.allocate_ui_with_layout(vec2(w, 0.0), Layout::left_to_right(Align::Center), |ui| {
        ui.set_min_height(46.0);
        ui.allocate_ui_with_layout(vec2(w * 0.55, 0.0), Layout::top_down(Align::Min), |ui| {
            ui.label(RichText::new(titre).strong().size(14.0).color(t.texte));
            if !explication.is_empty() {
                ui.add(egui::Label::new(RichText::new(explication).size(12.5).color(t.gris)).wrap());
            }
        });
        ui.with_layout(Layout::right_to_left(Align::Center), droite);
    });
    let r = ui.available_rect_before_wrap();
    ui.painter().hline(r.x_range(), r.top(), Stroke::new(1.0, t.trait_));
    ui.add_space(2.0);
}

#[derive(Clone, Copy)]
enum Lien {
    Courriel,
    Site,
    Facebook,
    Patreon,
    GitHub,
}

/// Dessins des icônes de liens (repère 0..1 dans le carré), les mêmes partout.
fn dessiner(p: &egui::Painter, r: Rect, quoi: Lien, c: Color32) {
    let w = (r.width() / 12.0).clamp(1.2, 3.0);
    let s = Stroke::new(w, c);
    let at = |x: f32, y: f32| pos2(r.left() + x * r.width(), r.top() + y * r.height());
    let trait_ = |pts: &[(f32, f32)]| {
        let v: Vec<Pos2> = pts.iter().map(|(x, y)| at(*x, *y)).collect();
        p.add(Shape::line(v, s));
    };
    match quoi {
        Lien::Courriel => {
            p.rect_stroke(Rect::from_min_max(at(0.08, 0.22), at(0.92, 0.78)), CornerRadius::same((r.width() * 0.12) as u8), s, egui::StrokeKind::Middle);
            trait_(&[(0.1, 0.26), (0.5, 0.56), (0.9, 0.26)]);
        }
        Lien::Site => {
            p.circle_stroke(r.center(), r.width() * 0.42, s);
            trait_(&[(0.08, 0.5), (0.92, 0.5)]);
            trait_(&[(0.5, 0.08), (0.36, 0.3), (0.32, 0.5), (0.36, 0.7), (0.5, 0.92)]);
            trait_(&[(0.5, 0.08), (0.64, 0.3), (0.68, 0.5), (0.64, 0.7), (0.5, 0.92)]);
        }
        Lien::Facebook => {
            p.circle_stroke(at(0.36, 0.32), r.width() * 0.13, s);
            trait_(&[(0.12, 0.82), (0.16, 0.62), (0.36, 0.52), (0.56, 0.62), (0.6, 0.82)]);
            p.circle_stroke(at(0.7, 0.36), r.width() * 0.1, s);
            trait_(&[(0.66, 0.56), (0.82, 0.6), (0.9, 0.78)]);
        }
        Lien::Patreon => {
            trait_(&[(0.5, 0.86), (0.14, 0.5), (0.1, 0.32), (0.2, 0.18), (0.36, 0.16), (0.5, 0.3), (0.64, 0.16), (0.8, 0.18), (0.9, 0.32), (0.86, 0.5), (0.5, 0.86)]);
        }
        Lien::GitHub => {
            trait_(&[(0.3, 0.26), (0.08, 0.5), (0.3, 0.74)]);
            trait_(&[(0.7, 0.26), (0.92, 0.5), (0.7, 0.74)]);
            trait_(&[(0.58, 0.18), (0.42, 0.82)]);
        }
    }
}

/// Petit bouton à icône ouvrant une adresse (adresse en info-bulle).
fn bouton_lien(ui: &mut Ui, t: &Theme, quoi: Lien, nom: &str, url: &str) {
    let (r, resp) = ui.allocate_exact_size(vec2(30.0, 30.0), Sense::click());
    let c = if resp.hovered() { t.lien } else { t.gris };
    if resp.hovered() {
        ui.painter().rect_filled(r, CornerRadius::same(6), t.survol);
    }
    dessiner(ui.painter(), r.shrink(6.0), quoi, c);
    let montre = url.trim_start_matches("mailto:").split('?').next().unwrap_or(url).to_owned();
    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(format!("{nom} : {}", court(&montre))).clicked() {
        ui.ctx().open_url(egui::OpenUrl::new_tab(url));
    }
}

/// Pastille de version à côté du nom.
fn pastille(ui: &mut Ui, t: &Theme, texte: &str) {
    let g = ui.painter().layout_no_wrap(texte.to_owned(), egui::FontId::proportional(12.0), t.lien);
    let (r, _) = ui.allocate_exact_size(vec2(g.size().x + 16.0, 22.0), Sense::hover());
    ui.painter().rect_filled(r, CornerRadius::same(11), t.lien.gamma_multiply(0.18));
    ui.painter().galley(pos2(r.left() + 8.0, r.center().y - g.size().y / 2.0), g, t.lien);
}

/// Badge à deux tons, à la manière des badges des dépôts GitHub : nom | version.
fn badge(ui: &mut Ui, t: &Theme, nom: &str, version: &str) {
    let font = egui::FontId::proportional(11.5);
    let gn = ui.painter().layout_no_wrap(nom.to_owned(), font.clone(), Color32::WHITE);
    let gv = ui.painter().layout_no_wrap(version.to_owned(), font, Color32::WHITE);
    let (wn, wv) = (gn.size().x + 14.0, gv.size().x + 14.0);
    let h = 20.0;
    let (r, _) = ui.allocate_exact_size(vec2(wn + wv, h), Sense::hover());
    let gauche = Rect::from_min_size(r.min, vec2(wn, h));
    let droite = Rect::from_min_max(pos2(gauche.right(), r.top()), r.max);
    let p = ui.painter();
    p.rect_filled(gauche, CornerRadius { nw: 4, sw: 4, ne: 0, se: 0 }, Color32::from_gray(85));
    p.rect_filled(droite, CornerRadius { nw: 0, sw: 0, ne: 4, se: 4 }, t.lien);
    p.galley(pos2(gauche.left() + 7.0, r.center().y - gn.size().y / 2.0), gn, Color32::WHITE);
    p.galley(pos2(droite.left() + 7.0, r.center().y - gv.size().y / 2.0), gv, Color32::WHITE);
}

// ------------------------------------------------------------------ onglets

/// « Le logiciel » : icône | fiche (contacts et sites en petites icônes), puis la présentation.
fn logiciel(ui: &mut Ui, l: &Logiciel<'_>, t: &Theme, logo: Option<&TextureHandle>, complement: &mut dyn FnMut(&mut Ui)) {
    ui.add_space(4.0);
    ui.horizontal_top(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(96.0, 96.0), Sense::hover());
        if let Some(tex) = logo {
            ui.painter().image(tex.id(), r, uv(), Color32::WHITE);
        }
        ui.add_space(14.0);
        ui.vertical(|ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(l.nom).strong().size(20.0).color(t.texte));
                pastille(ui, t, l.version);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    // ordre inversé (de droite à gauche) : contact, site, Facebook, Patreon, GitHub
                    bouton_lien(ui, t, Lien::GitHub, "GitHub", if l.depot.is_empty() { COMPTE_GITHUB } else { l.depot });
                    if let Some(u) = lien("Patreon") {
                        bouton_lien(ui, t, Lien::Patreon, "Patreon", u);
                    }
                    if let Some(u) = lien("Facebook") {
                        bouton_lien(ui, t, Lien::Facebook, "Facebook", u);
                    }
                    bouton_lien(ui, t, Lien::Site, "Site", l.site);
                    bouton_lien(ui, t, Lien::Courriel, "Contact", &format!("mailto:{}?subject={}", l.contact, l.nom.replace(' ', "%20")));
                });
            });
            ui.add_space(4.0);
            let bulle = format!("Déclaration RGPD FeBe : version {}", rgpd_version());
            let biblio = format!("egui / eframe {}", version_de(l.biblio));
            egui::Grid::new("fiche-logiciel").num_columns(2).spacing(vec2(16.0, 6.0)).show(ui, |ui| {
                for (k, v, b) in [
                    ("Auteur", AUTEUR, None),
                    ("Droits", l.droits, None),
                    ("Licence", LICENCE, None),
                    ("RGPD", rgpd_reference(), Some(bulle.as_str())),
                    ("Bibliothèque", biblio.as_str(), None),
                ] {
                    ui.label(RichText::new(k).size(13.0).color(t.gris));
                    let r = ui.label(RichText::new(v).size(13.5).color(t.texte));
                    if let Some(b) = b {
                        r.on_hover_text(b);
                    }
                    ui.end_row();
                }
            });
        });
    });
    ui.add_space(10.0);
    ui.label(RichText::new(l.accroche).strong().size(14.0).color(t.texte));
    ui.add_space(4.0);
    cadre(ui, t, l.presentation);
    complement(ui);
    ui.add_space(8.0);
    if ui.button("Copier les informations de version").clicked() {
        ui.ctx().copy_text(l.infos_version.to_owned());
    }
}

/// « L'Auteur » : la photo reste en place, la bio défile à côté.
fn auteur(ui: &mut Ui, l: &Logiciel<'_>, t: &Theme, photo: Option<&TextureHandle>) {
    ui.horizontal_top(|ui| {
        if let Some(tex) = photo {
            let s = tex.size_vec2();
            let w = 150.0;
            let (r, _) = ui.allocate_exact_size(vec2(w, w * s.y / s.x.max(1.0)), Sense::hover());
            ui.painter().image(tex.id(), r, uv(), Color32::WHITE);
            ui.add_space(12.0);
        }
        ui.vertical(|ui| {
            ui.label(RichText::new(AUTEUR).strong().size(19.0).color(t.texte));
            ScrollArea::vertical().id_salt("a-propos-bio").auto_shrink([false, false]).show(ui, |ui| {
                ui.set_width(ui.available_width() - 6.0);
                cadre_lie(ui, t, &format!("{}\n\n{}", BIO.trim(), l.origine));
            });
        });
    });
}

/// « Droits d'auteur » : nom et droits fixes en haut, le texte défile.
fn droits(ui: &mut Ui, l: &Logiciel<'_>, t: &Theme) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(l.nom).strong().size(16.0).color(t.texte));
        ui.label(RichText::new(l.droits).size(14.0).color(t.texte));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.hyperlink_to(RichText::new("gnu.org/licenses/gpl-3.0").size(12.5).color(t.lien), "https://www.gnu.org/licenses/gpl-3.0.html");
            ui.label(RichText::new("Texte intégral : fichier LICENSE ·").size(12.5).color(t.gris));
        });
    });
    ui.add_space(6.0);
    ScrollArea::vertical().id_salt("a-propos-droits").auto_shrink([false, false]).show(ui, |ui| {
        ui.set_width(ui.available_width() - 6.0);
        cadre(ui, t, l.texte_droits);
    });
}

/// « RGPD » : règlement et version de la déclaration sur une ligne fixe, le texte défile.
fn onglet_rgpd(ui: &mut Ui, l: &Logiciel<'_>, t: &Theme) {
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("Règlement").size(13.0).color(t.gris));
        ui.label(RichText::new(rgpd_reference()).size(13.5).color(t.texte));
        ui.add_space(14.0);
        ui.label(RichText::new("Déclaration FeBe").size(13.0).color(t.gris));
        ui.label(RichText::new(rgpd_version()).size(13.5).color(t.texte));
    });
    ui.add_space(6.0);
    ScrollArea::vertical().id_salt("a-propos-rgpd").auto_shrink([false, false]).show(ui, |ui| {
        ui.set_width(ui.available_width() - 6.0);
        cadre(ui, t, &rgpd(l.rgpd));
    });
}

/// « Sources » : une ligne par source (version lue dans Cargo.lock), puis les remerciements.
fn sources(ui: &mut Ui, l: &Logiciel<'_>, t: &Theme) {
    for (nom, biblio, role, url) in l.sources {
        let titre = if biblio.is_empty() { (*nom).to_owned() } else { format!("{nom} {}", version_de(biblio)) };
        ligne(ui, t, &titre, role, |ui| {
            ui.hyperlink_to(RichText::new(url.split('/').nth(2).unwrap_or(url)).monospace().size(12.0).color(t.lien), *url);
        });
    }
    ui.add_space(8.0);
    ui.label(RichText::new("Remerciements").strong().size(15.0).color(t.texte));
    ui.add_space(4.0);
    cadre(ui, t, l.remerciements);
}

/// « Mises à jour » : version, explication, versions des sources ; vrai si « Vérifier maintenant ».
fn mises_a_jour(ui: &mut Ui, l: &Logiciel<'_>, t: &Theme) -> bool {
    let mut verifier = false;
    ligne(ui, t, l.nom, l.version, |_| {});
    ligne(ui, t, "Mises à jour", l.mises_a_jour, |ui| {
        if l.verification {
            if ui.button("Vérifier maintenant").clicked() {
                verifier = true;
            }
        } else {
            ui.hyperlink_to(RichText::new(court(l.site)).monospace().size(12.5).color(t.lien), l.site);
        }
    });
    ui.add_space(8.0);
    ui.label(RichText::new("Versions des sources utilisées").strong().size(14.0).color(t.texte));
    ui.label(RichText::new("Lues dans Cargo.lock à la compilation.").size(12.0).color(t.gris));
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
        for (nom, v) in versions() {
            badge(ui, t, nom, v);
        }
    });
    verifier
}

/// « Contact » : l'adresse du logiciel d'abord, puis l'adresse principale FeBe.
fn contact(ui: &mut Ui, l: &Logiciel<'_>, t: &Theme) {
    ui.add_space(4.0);
    cadre(ui, t, l.texte_contact);
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        if ui.button(RichText::new(l.contact).strong()).clicked() {
            ui.ctx().open_url(egui::OpenUrl::new_tab(format!("mailto:{}?subject={}", l.contact, l.nom.replace(' ', "%20"))));
        }
        if ui.button(CONTACT_FEBE).clicked() {
            ui.ctx().open_url(egui::OpenUrl::new_tab(format!("mailto:{CONTACT_FEBE}")));
        }
        if ui.button("Copier les informations de version").clicked() {
            ui.ctx().copy_text(l.infos_version.to_owned());
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn donnees_communes_reprises() {
        assert!(!BIO.trim().is_empty(), "bio commune reprise à la compilation");
        assert!(!AUTEUR_JPG.is_empty(), "photo de l'auteur");
        assert!(!rgpd_reference().is_empty() && !rgpd_version().is_empty());
        assert!(!BIO.contains('\u{2014}'), "pas de tiret cadratin");
        let l: Vec<&str> = liens().iter().map(|(k, _)| *k).collect();
        assert_eq!(l, ["FeBe", "Patreon", "Facebook"]);
        assert!(liens().iter().all(|(_, u)| u.starts_with("https://")), "liens FeBe en https");
        assert_ne!(version_de("eframe"), "?");
    }
}
