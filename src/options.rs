//! Fenêtre Options, sur le modèle de GravéoCraft : taille fixe, menu à gauche par rubriques,
//! titre et description de la page, onglets, contenu qui défile, pied fixe.

use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, Frame, Id, Layout, Margin, RichText, ScrollArea, Sense, Stroke, StrokeKind, TextureHandle, Ui, UiBuilder, pos2,
    vec2,
};
use isel_jog::isel::Axis;
use isel_jog::profile::{PortValue, Profile, SPINDLE_CANDIDATES, StopMode, data_dir};

use crate::widgets::{BLUE, Icon, LINE, MUTED, NAV, OutlineButton, PANEL, PANEL2, TEXT, VIOLET, alpha, bold, mono, regular, toggle};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    General,
    Trames,
    Machine,
    About,
}

impl Page {
    const ALL: [Page; 4] = [Page::General, Page::Trames, Page::Machine, Page::About];

    fn group(self) -> &'static str {
        match self {
            Page::General | Page::Trames => "Application",
            Page::Machine => "Machines",
            Page::About => "Aide",
        }
    }

    fn icon(self) -> Icon {
        match self {
            Page::General => Icon::Gear,
            Page::Trames => Icon::Record,
            Page::Machine => Icon::Machine,
            Page::About => Icon::Help,
        }
    }

    fn tabs(self) -> &'static [&'static str] {
        match self {
            Page::General => &["Démarrage", "Pas"],
            Page::Trames => &["Enregistrement"],
            Page::Machine => &["Axes", "Mouvements", "Broche", "Liaison série"],
            Page::About => &["Auteur", "Machines supportées", "Remerciements", "Droits d'auteur", "Sources", "Mises à jour", "Confidentialité (RGPD)", "Contact"],
        }
    }
}

/// État de la fenêtre : un brouillon du profil, appliqué seulement par « Appliquer ».
pub struct Options {
    pub draft: Profile,
    pub page: Page,
    pub tab: usize,
    outputs_text: String,
    outputs_error: Option<String>,
    spindle_choice: usize,
}

pub enum Action {
    None,
    Apply(Box<Profile>),
    Close,
}

/// Images de l'« À propos ».
pub struct AboutImages<'a> {
    pub banner: Option<&'a TextureHandle>,
    pub icon: Option<&'a TextureHandle>,
    pub photo: Option<&'a TextureHandle>,
}

impl Options {
    pub fn new(profile: &Profile, page: Page) -> Self {
        let spindle_choice = SPINDLE_CANDIDATES.iter().position(|c| c.1 == profile.spindle).unwrap_or(SPINDLE_CANDIDATES.len());
        Self { draft: profile.clone(), page, tab: 0, outputs_text: outputs_to_text(&profile.init_outputs), outputs_error: None, spindle_choice }
    }

    /// Affiche la fenêtre ; taille fixe 960 x 620 (réduite si l'écran est plus petit).
    pub fn show(&mut self, ctx: &egui::Context, grad: egui::TextureId, imgs: &AboutImages<'_>) -> Action {
        let mut action = Action::None;
        let screen = ctx.content_rect();
        let size = vec2(960.0f32.min(screen.width() - 40.0), 620.0f32.min(screen.height() - 40.0));
        let modal = egui::Modal::new(Id::new("options"))
            .frame(Frame::new().fill(PANEL).stroke(Stroke::new(1.0, egui::Color32::from_rgb(0x34, 0x3a, 0x66))).corner_radius(CornerRadius::same(12)))
            .show(ctx, |ui| {
                ui.set_min_size(size);
                ui.set_max_size(size);
                let full = ui.max_rect();
                let p = ui.painter().clone();
                // barre de titre
                let title = egui::Rect::from_min_size(full.min, vec2(size.x, 38.0));
                p.rect_filled(title, CornerRadius { nw: 12, ne: 12, sw: 0, se: 0 }, NAV);
                p.line_segment([title.left_bottom(), title.right_bottom()], Stroke::new(1.0, LINE));
                if let Some(ic) = imgs.icon {
                    p.image(ic.id(), egui::Rect::from_center_size(pos2(title.left() + 22.0, title.center().y), vec2(20.0, 20.0)), uv1(), Color32::WHITE);
                }
                let t = p.text(pos2(title.left() + 40.0, title.center().y), Align2::LEFT_CENTER, "Options", bold(14.0), TEXT);
                p.text(pos2(t.right() + 10.0, title.center().y), Align2::LEFT_CENTER, "Isel Jog", regular(12.0), MUTED);
                let close = egui::Rect::from_center_size(pos2(title.right() - 22.0, title.center().y), vec2(32.0, 28.0));
                let cr = ui.interact(close, Id::new("opt-fermer"), Sense::click());
                if cr.hovered() {
                    p.rect_filled(close, CornerRadius::same(6), Color32::from_rgb(0xc4, 0x2b, 0x1c));
                }
                Icon::Close.paint(&p, egui::Rect::from_center_size(close.center(), vec2(14.0, 14.0)), if cr.hovered() { Color32::WHITE } else { MUTED });
                if cr.clicked() {
                    action = Action::Close;
                }
                // menu de gauche
                let nav = egui::Rect::from_min_max(pos2(full.min.x, title.bottom()), pos2(full.min.x + 230.0, full.min.y + size.y));
                p.rect_filled(nav, CornerRadius { nw: 0, ne: 0, sw: 12, se: 0 }, NAV);
                p.line_segment([nav.right_top(), nav.right_bottom()], Stroke::new(1.0, LINE));
                let mut y = nav.top() + 10.0;
                let mut group = "";
                for page in Page::ALL {
                    if page.group() != group {
                        group = page.group();
                        y += 8.0;
                        p.text(pos2(nav.left() + 18.0, y + 8.0), Align2::LEFT_CENTER, group.to_uppercase(), bold(10.5), alpha(MUTED, 0.75));
                        y += 20.0;
                    }
                    let r = egui::Rect::from_min_size(pos2(nav.left() + 8.0, y), vec2(nav.width() - 16.0, 34.0));
                    let resp = ui.interact(r, Id::new(("opt-page", page as u8)), Sense::click());
                    let on = self.page == page;
                    if on || resp.hovered() {
                        p.rect_filled(r, CornerRadius::same(8), if on { alpha(VIOLET, 0.18) } else { PANEL2 });
                        p.rect_stroke(r, CornerRadius::same(8), Stroke::new(1.0, BLUE), StrokeKind::Inside);
                    }
                    page.icon().paint(&p, egui::Rect::from_min_size(pos2(r.left() + 10.0, r.center().y - 8.5), vec2(17.0, 17.0)), VIOLET);
                    let name = if page == Page::Machine { self.draft.name.clone() } else { page_name(page).to_owned() };
                    p.text(
                        pos2(r.left() + 36.0, r.center().y),
                        Align2::LEFT_CENTER,
                        name,
                        if on { bold(14.0) } else { regular(14.0) },
                        if on { TEXT } else { MUTED },
                    );
                    if resp.clicked() && !on {
                        self.page = page;
                        self.tab = 0;
                    }
                    y += 38.0;
                }
                // contenu
                let content =
                    egui::Rect::from_min_max(pos2(nav.right() + 22.0, title.bottom() + 14.0), pos2(full.min.x + size.x - 22.0, full.min.y + size.y - 56.0));
                let foot = egui::Rect::from_min_max(pos2(nav.right(), full.min.y + size.y - 52.0), pos2(full.min.x + size.x, full.min.y + size.y));
                let mut cu = ui.new_child(UiBuilder::new().max_rect(content).layout(Layout::top_down(Align::Min)));
                self.content(&mut cu, imgs);
                // pied
                p.rect_filled(foot, CornerRadius { nw: 0, ne: 0, sw: 0, se: 12 }, NAV);
                p.line_segment([foot.left_top(), foot.right_top()], Stroke::new(1.0, LINE));
                let by = foot.center().y - 17.0;
                if (OutlineButton { radius: 8, font: bold(14.0), ..OutlineButton::new("Rétablir les valeurs par défaut") })
                    .show(ui, egui::Rect::from_min_size(pos2(foot.left() + 16.0, by), vec2(270.0, 34.0)), grad)
                    .clicked()
                {
                    let (name, port) = (self.draft.name.clone(), self.draft.port.clone());
                    self.draft = Profile { name, port, ..Profile::default() };
                    self.outputs_text = outputs_to_text(&self.draft.init_outputs);
                    self.spindle_choice = 0;
                }
                if (OutlineButton { radius: 8, ..OutlineButton::new("Annuler") })
                    .show(ui, egui::Rect::from_min_size(pos2(foot.right() - 236.0, by), vec2(100.0, 34.0)), grad)
                    .clicked()
                {
                    action = Action::Close;
                }
                if (OutlineButton { radius: 8, selected: true, ..OutlineButton::new("Appliquer") })
                    .show(ui, egui::Rect::from_min_size(pos2(foot.right() - 126.0, by), vec2(110.0, 34.0)), grad)
                    .clicked()
                {
                    match outputs_from_text(&self.outputs_text) {
                        Ok(o) => {
                            self.draft.init_outputs = o;
                            if self.draft.problems().is_empty() {
                                action = Action::Apply(Box::new(self.draft.clone()));
                            }
                        }
                        Err(e) => self.outputs_error = Some(e),
                    }
                }
            });
        if modal.should_close() && matches!(action, Action::None) {
            action = Action::Close;
        }
        action
    }

    fn content(&mut self, ui: &mut Ui, imgs: &AboutImages<'_>) {
        let title = if self.page == Page::Machine { self.draft.name.clone() } else { page_name(self.page).to_owned() };
        ui.label(RichText::new(title).font(bold(21.0)).color(TEXT));
        let desc = match self.page {
            Page::General => "Démarrage et pas de jog.",
            Page::Trames => "Enregistrement de toutes les trames émises et reçues, de l'ouverture à la fermeture de l'appli.",
            Page::Machine => "Contrôleur IMC4 intégré. Réglages propres à cette machine.",
            Page::About => "",
        };
        if !desc.is_empty() {
            ui.label(RichText::new(desc).color(MUTED));
        }
        if self.page == Page::Machine {
            Frame::new().fill(alpha(VIOLET, 0.16)).corner_radius(CornerRadius::same(8)).inner_margin(Margin::symmetric(12, 8)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new("Machine active : ses réglages servent dès la prochaine connexion.").size(12.5).color(MUTED));
            });
        }
        ui.add_space(8.0);
        // onglets
        let tabs = self.page.tabs();
        if tabs.len() > 1 {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                for (i, t) in tabs.iter().enumerate() {
                    let on = self.tab == i;
                    let galley_w = ui.painter().layout_no_wrap((*t).to_owned(), regular(14.0), TEXT).size().x;
                    let (r, resp) = ui.allocate_exact_size(vec2(galley_w + 24.0, 34.0), Sense::click());
                    let p = ui.painter();
                    p.text(r.center(), Align2::CENTER_CENTER, *t, if on { bold(14.0) } else { regular(14.0) }, if on || resp.hovered() { TEXT } else { MUTED });
                    if on {
                        p.line_segment([r.left_bottom(), r.right_bottom()], Stroke::new(2.0, VIOLET));
                    }
                    if resp.clicked() {
                        self.tab = i;
                    }
                }
            });
            let r = ui.available_rect_before_wrap();
            ui.painter().line_segment([pos2(r.left(), r.top()), pos2(r.right(), r.top())], Stroke::new(1.0, LINE));
        }
        ui.add_space(4.0);
        ScrollArea::vertical().id_salt(("opt-corps", self.page as u8, self.tab)).auto_shrink([false, false]).show(ui, |ui| {
            ui.set_width(ui.available_width() - 12.0);
            match (self.page, self.tab) {
                (Page::General, 0) => {
                    row(ui, "Se connecter au démarrage", "Seulement si le dernier port utilisé est présent.", |ui| {
                        toggle(ui, &mut self.draft.auto_connect, true);
                    });
                }
                (Page::General, _) => {
                    row(ui, "Pas proposés", "Aussi modifiables par un clic droit sur un pas de la fenêtre principale.", |ui| {
                        for i in (0..self.draft.steps.len()).rev() {
                            if let Some(v) = self.draft.steps.get_mut(i) {
                                ui.add(egui::DragValue::new(v).speed(0.05).range(0.001..=100.0).max_decimals(3).suffix(" mm"));
                            }
                        }
                    });
                    row(ui, "Répétition", "Délai avant les pas répétés quand un bouton reste enfoncé.", |ui| {
                        ui.add(egui::DragValue::new(&mut self.draft.repeat_ms).range(150..=2000).suffix(" ms"));
                    });
                }
                (Page::Trames, _) => {
                    let dir = data_dir().join("trames");
                    row(ui, "Dossier des trames", &dir.display().to_string(), |ui| {
                        if ui.button("Ouvrir le dossier").clicked() {
                            crate::open_folder(&dir);
                        }
                    });
                    row(ui, "Format", "Chaque ligne : heure à la milliseconde, sens, texte lisible et hexadécimal.", |ui| {
                        ui.label(RichText::new("texte et hexadécimal").color(MUTED));
                    });
                    row(ui, "Lignes de contrôle", "Noter les changements de CTS, DSR, DCD et RI.", |ui| {
                        toggle(ui, &mut self.draft.log_lines, true);
                    });
                    row(ui, "Pause", "Le bouton à gauche de la zone des trames suspend puis reprend l'enregistrement.", |_| {});
                }
                (Page::Machine, 0) => self.axes(ui),
                (Page::Machine, 1) => {
                    row(ui, "Arrêt", "Octet envoyé par l'arrêt d'urgence logiciel.", |ui| {
                        egui::ComboBox::from_id_salt("opt-arret").width(240.0).selected_text(stop_name(self.draft.stop)).show_ui(ui, |ui| {
                            ui.selectable_value(&mut self.draft.stop, StopMode::Stop253, stop_name(StopMode::Stop253));
                            ui.selectable_value(&mut self.draft.stop, StopMode::Break255, stop_name(StopMode::Break255));
                        });
                    });
                    row(ui, "Butées logicielles", "Refuser tout pas qui sortirait de la course.", |ui| {
                        toggle(ui, &mut self.draft.soft_limits, true);
                    });
                    row(ui, "Vitesse de jog", "", |ui| {
                        ui.add(egui::DragValue::new(&mut self.draft.jog_speed).speed(0.5).range(0.5..=50.0).suffix(" mm/s"));
                    });
                }
                (Page::Machine, 2) => self.spindle(ui),
                (Page::Machine, _) => self.serial(ui),
                (Page::About, t) => about(ui, t, imgs),
            }
            for pb in self.draft.problems() {
                ui.label(RichText::new(pb).color(crate::widgets::BAD));
            }
        });
    }

    fn axes(&mut self, ui: &mut Ui) {
        ui.add_space(6.0);
        egui::Grid::new("opt-axes").num_columns(6).spacing([18.0, 10.0]).striped(false).show(ui, |ui| {
            for h in ["Axe", "imp./mm", "butée basse", "butée haute", "sens inversé", "vitesse réf."] {
                ui.label(RichText::new(h).font(bold(12.0)).color(MUTED));
            }
            ui.end_row();
            for a in Axis::ALL {
                let c = match a {
                    Axis::X => crate::widgets::AX_X,
                    Axis::Y => crate::widgets::AX_Y,
                    Axis::Z => crate::widgets::AX_Z,
                };
                let ap = &mut self.draft.axes[a.index()];
                ui.label(RichText::new(a.name()).font(bold(16.0)).color(c));
                ui.add(egui::DragValue::new(&mut ap.pulses_per_mm).speed(0.1).range(1.0..=2000.0));
                ui.add(egui::DragValue::new(&mut ap.min_mm).speed(0.5).range(-1000.0..=1000.0).suffix(" mm"));
                ui.add(egui::DragValue::new(&mut ap.max_mm).speed(0.5).range(-1000.0..=1000.0).suffix(" mm"));
                toggle(ui, &mut ap.inverted, true);
                ui.add(egui::DragValue::new(&mut ap.ref_speed).speed(10.0).range(1..=20_000).suffix(" imp/s"));
                ui.end_row();
            }
        });
        ui.add_space(10.0);
        ui.label(
            RichText::new("40 imp./mm pour une vis de 10 mm, 100 pour une vis de 4 mm : à mesurer après le premier zéro machine (un pas de 10 mm doit déplacer de 10 mm).")
                .size(12.5)
                .color(MUTED),
        );
    }

    fn spindle(&mut self, ui: &mut Ui) {
        let names: Vec<String> = SPINDLE_CANDIDATES
            .iter()
            .map(|(n, s, why)| format!("{n} : @0B{},{} / @0B{},{} ({why})", s.port, s.on, s.port, s.off))
            .chain(std::iter::once("Libre".to_owned()))
            .collect();
        row(ui, "Sortie broche", "On ignore encore quel port commande la broche de la CPM : à confirmer avec Test E/S.", |ui| {
            egui::ComboBox::from_id_salt("opt-broche").width(340.0).selected_text(names.get(self.spindle_choice).cloned().unwrap_or_default()).show_ui(
                ui,
                |ui| {
                    for (i, n) in names.iter().enumerate() {
                        if ui.selectable_value(&mut self.spindle_choice, i, n).clicked()
                            && let Some(c) = SPINDLE_CANDIDATES.get(i)
                        {
                            self.draft.spindle = c.1;
                        }
                    }
                },
            );
        });
        if self.spindle_choice >= SPINDLE_CANDIDATES.len() {
            row(ui, "Port et valeurs", "Saisie libre.", |ui| {
                ui.add(egui::DragValue::new(&mut self.draft.spindle.off).prefix("arrêt "));
                ui.add(egui::DragValue::new(&mut self.draft.spindle.on).prefix("marche "));
                ui.add(egui::DragValue::new(&mut self.draft.spindle.port).prefix("port "));
            });
        }
    }

    fn serial(&mut self, ui: &mut Ui) {
        row(ui, "Vitesse", "19 200 par défaut, 9 600 avec le cavalier H1 1-2.", |ui| {
            egui::ComboBox::from_id_salt("opt-bauds").width(160.0).selected_text(format!("{} bauds", self.draft.baud)).show_ui(ui, |ui| {
                ui.selectable_value(&mut self.draft.baud, 19_200, "19 200 bauds");
                ui.selectable_value(&mut self.draft.baud, 9_600, "9 600 bauds");
            });
        });
        row(ui, "Format", "8 bits, sans parité, 1 bit de stop, sans contrôle de flux.", |ui| {
            ui.label(RichText::new("8N1").font(bold(15.0)));
        });
        row(ui, "RTS", "Ligne au repos chez Galaad.", |ui| {
            toggle(ui, &mut self.draft.rts, true);
        });
        row(ui, "DTR", "Ligne au repos chez Galaad.", |ui| {
            toggle(ui, &mut self.draft.dtr, true);
        });
        row(ui, "Délai de réponse", "Commande simple.", |ui| {
            ui.add(egui::DragValue::new(&mut self.draft.ack_timeout_ms).range(100..=10_000).suffix(" ms"));
        });
        row(ui, "Délai de position", "Réponse à @0P.", |ui| {
            ui.add(egui::DragValue::new(&mut self.draft.position_timeout_ms).range(100..=10_000).suffix(" ms"));
        });
        row(ui, "Silence de fin", "Clôt une réponse texte sans CR.", |ui| {
            ui.add(egui::DragValue::new(&mut self.draft.silence_ms).range(20..=2000).suffix(" ms"));
        });
        row(ui, "Sorties à l'initialisation", "port,valeur ; port,valeur (Galaad envoie 1,1).", |ui| {
            if ui.add(egui::TextEdit::singleline(&mut self.outputs_text).desired_width(180.0).hint_text("ex. 1,1")).changed() {
                self.outputs_error = None;
            }
        });
        if let Some(e) = &self.outputs_error {
            ui.label(RichText::new(e).color(crate::widgets::BAD));
        }
    }
}

/// Ligne « libellé et explication à gauche, réglage à droite ».
fn row(ui: &mut Ui, label: &str, desc: &str, add: impl FnOnce(&mut Ui)) {
    let w = ui.available_width();
    ui.allocate_ui_with_layout(vec2(w, 0.0), Layout::left_to_right(Align::Center), |ui| {
        ui.set_min_height(50.0);
        ui.allocate_ui_with_layout(vec2(w * 0.5, 0.0), Layout::top_down(Align::Min), |ui| {
            ui.label(RichText::new(label).font(bold(14.5)).color(TEXT));
            if !desc.is_empty() {
                ui.add(egui::Label::new(RichText::new(desc).size(12.5).color(MUTED)).wrap());
            }
        });
        ui.with_layout(Layout::right_to_left(Align::Center), add);
    });
    let r = ui.available_rect_before_wrap();
    ui.painter().line_segment([pos2(r.left(), r.top()), pos2(r.right(), r.top())], Stroke::new(1.0, LINE));
    ui.add_space(2.0);
}

fn page_name(p: Page) -> &'static str {
    match p {
        Page::General => "Général",
        Page::Trames => "Trames",
        Page::Machine => "Machine",
        Page::About => "À propos",
    }
}

fn stop_name(s: StopMode) -> &'static str {
    match s {
        StopMode::Stop253 => "253 (Stop), repli sur 255",
        StopMode::Break255 => "255 (Break), comme Galaad",
    }
}

fn uv1() -> egui::Rect {
    egui::Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0))
}

pub fn outputs_to_text(v: &[PortValue]) -> String {
    v.iter().map(|o| format!("{},{}", o.port, o.value)).collect::<Vec<_>>().join(" ; ")
}

pub fn outputs_from_text(s: &str) -> Result<Vec<PortValue>, String> {
    s.split(';')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(|p| {
            let mut it = p.split(',').map(|x| x.trim().parse::<u32>());
            match (it.next(), it.next(), it.next()) {
                (Some(Ok(port)), Some(Ok(value)), None) => Ok(PortValue { port, value }),
                _ => Err(format!("sortie illisible : « {p} » (attendu port,valeur)")),
            }
        })
        .collect()
}

// ------------------------------------------------------------------ À propos

const AUTHOR: &str = "Emmanuel Firre";
const COPYRIGHT: &str = "© 2026-11 Emmanuel Firre";
const SITE: &str = "https://iseljog.fe-be.fr/";
const MAIL: &str = "iseljog@fe-be.fr";
/// Bio de l'auteur commune à tous les logiciels FeBe (`H:\_src\_commun\auteur\bio.txt`,
/// reprise à la compilation par build.rs).
const BIO_COMMUNE: &str = include_str!(concat!(env!("OUT_DIR"), "/bio.txt"));
/// Phrase propre à Isel Jog, affichée après la bio commune.
const BIO_ISEL_JOG: &str = "Isel Jog est né d'un besoin concret : piloter sa fraiseuse Isel CPM 2018 sous Windows 11, quand la suite Galaad ne s'y installe plus, et comprendre ses réactions trame par trame.";
/// Liens communs FeBe (`H:\_src\_commun\liens\liens.txt`), affichés après le site du logiciel.
const LIENS_COMMUNS: &str = include_str!(concat!(env!("OUT_DIR"), "/liens.txt"));

/// Liens de l'À propos, dans l'ordre : site du logiciel, puis liens communs FeBe.
fn links() -> Vec<(&'static str, &'static str)> {
    let mut v = vec![("Site", SITE)];
    v.extend(
        LIENS_COMMUNS
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .filter_map(|l| l.split_once('|'))
            .map(|(k, url)| (k.trim(), url.trim())),
    );
    v
}

fn bio() -> String {
    format!("{}\n\n{BIO_ISEL_JOG}", BIO_COMMUNE.trim_end())
}

/// Déclaration RGPD commune à tous les logiciels FeBe (`H:\_src\_commun\rgpd\rgpd.txt`,
/// reprise à la compilation par build.rs).
const RGPD_COMMUN: &str = include_str!(concat!(env!("OUT_DIR"), "/rgpd.txt"));
/// Ce que fait Isel Jog en particulier, affiché après la déclaration commune.
const RGPD_ISEL_JOG: &str = "Isel Jog en particulier : il ne fait aucune connexion réseau. Il dialogue uniquement avec la fraiseuse par le port série (COM) de votre ordinateur. Le profil de la machine et les fichiers de trames sont enregistrés sur votre ordinateur, là où vous les placez, et ne quittent votre ordinateur que si vous les envoyez vous-même. Il n'y a pas de vérification automatique des mises à jour : elles se font à la main depuis iseljog.fe-be.fr.";

fn rgpd() -> String {
    format!("{}\n\n{RGPD_ISEL_JOG}", RGPD_COMMUN.trim_end())
}

/// Machines connues : (machine, contrôleur, état des essais).
const MACHINES: &[(&str, &str, &str)] = &[("Isel CPM 2018-TS", "IMC4", "En cours de test")];

const MACHINES_TEXTE: &str = "Isel Jog est prévu pour les fraiseuses Isel à contrôleur IMC4. Pour l'instant, seule la CPM 2018-TS est en cours de test. D'autres machines Isel à contrôleur IMC4 devraient fonctionner, sans garantie tant qu'elles n'ont pas été essayées.

Câble : utilisez un câble série à 3 fils seulement (TX, RX et masse ; broches 2, 3 et 5 côté prise DB9 de l'ordinateur). Sur certaines machines Isel, le connecteur série porte aussi des broches d'alimentation pour des accessoires : un câble complet pourrait envoyer cette tension dans l'adaptateur USB-série et jusqu'à l'ordinateur. L'adaptateur doit être un vrai RS-232, pas un modèle TTL.

Isel Jog écoute le port série et enregistre tout ce qui y passe : chaque trame émise et reçue, de l'ouverture à la fermeture du logiciel (Options, Trames). Ces fichiers sont très utiles pour faire progresser Isel Jog. Avec une autre machine, ou si quelque chose ne se passe pas comme prévu, envoyez le fichier de trames de la séance à iseljog@fe-be.fr, avec le modèle de la machine et ce qu'elle a fait. Rien n'est envoyé automatiquement : c'est vous qui choisissez d'envoyer le fichier.";

const THANKS: &str = "Merci à tous ceux dont le travail a rendu Isel Jog possible :

• isel Germany AG, pour la documentation publique de ses contrôleurs et de la CPM ;
• AxeMotion et la communauté LinuxCNC, qui documentent encore les cartes IMC4 ;
• les équipes de Rust, d'egui / eframe et de la bibliothèque serialport ;
• les utilisateurs de Galaad qui gardent ces machines en service dans les collèges et les ateliers.

Et merci à vous d'utiliser Isel Jog : vos fichiers de trames aident à comprendre d'autres machines Isel.";

const RIGHTS: &str = "Isel Jog
© 2026-11 Emmanuel Firre

Ce programme est un logiciel libre : vous pouvez le redistribuer et/ou le modifier selon les termes de la Licence publique générale GNU (GPL) publiée par la Free Software Foundation, version 3 de la licence ou (à votre choix) toute version ultérieure.

Ce programme est distribué dans l'espoir qu'il sera utile, mais SANS AUCUNE GARANTIE, sans même la garantie implicite de QUALITÉ MARCHANDE ou d'ADÉQUATION À UN USAGE PARTICULIER. Le texte complet de la licence est dans le fichier LICENSE fourni avec le programme.

En pratique, la GPL-3 impose à toute personne qui redistribue Isel Jog, modifié ou non :
• de conserver les mentions de droits d'auteur (donc le nom de l'auteur) et la licence ;
• de fournir le code source, y compris de ses modifications, sous la même licence ;
• d'indiquer clairement qu'une version a été modifiée.

Marques : Isel appartient à isel Germany AG, Galaad à son éditeur. Isel Jog n'est affilié à aucun des deux ni approuvé par eux ; le dialogue avec le contrôleur IMC4 s'appuie sur la documentation publique d'Isel et sur l'observation des échanges série, à des fins d'interopérabilité.

Composants tiers (licences compatibles avec la GPL-3) :
• egui, eframe - MIT / Apache-2.0
• serialport - MPL-2.0
• serde, toml, chrono, image, rfd - MIT / Apache-2.0";

const SOURCES: [(&str, &str, &str); 8] = [
    ("Guide de programmation iMC-M / iMC-S8", "Jeu d'instructions ASCII des contrôleurs Isel (PDF)", "https://isel.com/hu/mwdownloads/download/link/id/4248"),
    (
        "isel-CNC Operating System 5.x",
        "Manuel logiciel, codes d'erreur et caractères de contrôle (PDF)",
        "https://wikis.mit.edu/confluence/download/attachments/74208605/Operating%20system%205x%20English.pdf?api=v2",
    ),
    (
        "Notice de la CPM",
        "Utilisation et maintenance de la CPM (PDF)",
        "https://slms-discourse.s3.dualstack.eu-west-2.amazonaws.com/original/2X/d/dda4f22e3b2c2622744a60dacd31f18acc299e83.pdf",
    ),
    (
        "CPM Booster Card",
        "Carte de remplacement de l'IMC4 (AxeMotion)",
        "https://silo.tips/download/cpm-booster-card-retrofit-card-for-isel-imc4-controllers-user-s-guide",
    ),
    (
        "Forum LinuxCNC",
        "Carte IMC4 des CPM et liaison série",
        "https://forum.linuxcnc.org/27-driver-boards/53141-linuxcnc-communicate-via-serial-port-to-existing-hardware",
    ),
    ("egui", "Bibliothèque d'interface", "https://github.com/emilk/egui"),
    ("serialport-rs", "Accès au port COM", "https://github.com/serialport/serialport-rs"),
    ("Rust", "Langage de l'application", "https://www.rust-lang.org/"),
];

fn textbox(ui: &mut Ui, text: &str) {
    Frame::new().fill(crate::widgets::BG).stroke(Stroke::new(1.0, LINE)).corner_radius(CornerRadius::same(8)).inner_margin(Margin::symmetric(14, 12)).show(
        ui,
        |ui| {
            ui.set_width(ui.available_width());
            ui.add(egui::Label::new(RichText::new(text).size(13.5).color(MUTED).line_height(Some(21.0))).wrap());
        },
    );
}

/// Comme `textbox`, avec liens intégrés `[libellé](adresse)` (bio commune).
fn textbox_lie(ui: &mut Ui, text: &str) {
    Frame::new().fill(crate::widgets::BG).stroke(Stroke::new(1.0, LINE)).corner_radius(CornerRadius::same(8)).inner_margin(Margin::symmetric(14, 12)).show(
        ui,
        |ui| {
            ui.set_width(ui.available_width());
            let style = crate::texte_lie::Style { taille: Some(13.5), couleur: Some(MUTED), couleur_lien: Some(BLUE), interligne: Some(21.0) };
            crate::texte_lie::afficher(ui, text, style);
        },
    );
}

fn about(ui: &mut Ui, tab: usize, imgs: &AboutImages<'_>) {
    match tab {
        0 => {
            if let Some(b) = imgs.banner {
                let w = ui.available_width();
                let h = (w / 3.4).min(220.0);
                let (r, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
                // recadrage « cover » centré
                let [iw, ih] = b.size();
                let img_ratio = iw as f32 / ih.max(1) as f32;
                let box_ratio = w / h;
                let uv = if img_ratio > box_ratio {
                    let f = box_ratio / img_ratio;
                    egui::Rect::from_min_max(pos2((1.0 - f) / 2.0, 0.0), pos2((1.0 + f) / 2.0, 1.0))
                } else {
                    let f = img_ratio / box_ratio;
                    egui::Rect::from_min_max(pos2(0.0, (1.0 - f) / 2.0), pos2(1.0, (1.0 + f) / 2.0))
                };
                ui.painter().add(egui::epaint::RectShape::filled(r, CornerRadius::same(12), Color32::WHITE).with_texture(b.id(), uv));
                ui.add_space(10.0);
            }
            ui.horizontal_top(|ui| {
                if let Some(ic) = imgs.icon {
                    ui.add(egui::Image::new(ic).fit_to_exact_size(vec2(96.0, 96.0)).corner_radius(18));
                }
                ui.add_space(12.0);
                ui.vertical(|ui| {
                    ui.label(RichText::new("Isel Jog").font(bold(24.0)).color(TEXT));
                    ui.label(RichText::new(format!("Pilotage manuel des fraiseuses Isel à contrôleur IMC4 · version {VERSION}")).color(MUTED));
                    ui.add_space(6.0);
                    egui::Grid::new("ab-kv").num_columns(2).spacing([16.0, 5.0]).show(ui, |ui| {
                        for (k, v) in [("Auteur", AUTHOR), ("Droits", COPYRIGHT), ("Licence", "GPL-3.0 ou ultérieure"), ("Suite", "MakerCraft")] {
                            ui.label(RichText::new(k).color(MUTED));
                            ui.label(RichText::new(v).font(mono(13.0)).color(TEXT));
                            ui.end_row();
                        }
                        ui.label(RichText::new("Contact").color(MUTED));
                        ui.hyperlink_to(RichText::new(MAIL).font(mono(13.0)), format!("mailto:{MAIL}"));
                        ui.end_row();
                        for (k, url) in links() {
                            ui.label(RichText::new(k).color(MUTED));
                            ui.hyperlink_to(RichText::new(short_url(url)).font(mono(13.0)), url);
                            ui.end_row();
                        }
                    });
                });
            });
            ui.add_space(10.0);
            ui.horizontal_top(|ui| {
                if let Some(ph) = imgs.photo {
                    ui.add(egui::Image::new(ph).fit_to_exact_size(vec2(120.0, 126.0)).corner_radius(12));
                    ui.add_space(8.0);
                }
                ui.vertical(|ui| textbox_lie(ui, &bio()));
            });
        }
        1 => {
            egui::Grid::new("ab-machines").num_columns(3).spacing([24.0, 6.0]).show(ui, |ui| {
                for k in ["Machine", "Contrôleur", "État"] {
                    ui.label(RichText::new(k).color(MUTED));
                }
                ui.end_row();
                for (m, c, e) in MACHINES {
                    ui.label(RichText::new(*m).font(bold(14.0)).color(TEXT));
                    ui.label(RichText::new(*c).font(mono(13.0)).color(TEXT));
                    ui.label(RichText::new(*e).color(TEXT));
                    ui.end_row();
                }
            });
            ui.add_space(8.0);
            textbox(ui, MACHINES_TEXTE);
        }
        2 => textbox(ui, THANKS),
        3 => textbox(ui, RIGHTS),
        4 => {
            for (t, d, url) in SOURCES {
                Frame::new()
                    .fill(crate::widgets::BG)
                    .stroke(Stroke::new(1.0, LINE))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::symmetric(12, 8))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.label(RichText::new(t).font(bold(14.0)).color(TEXT));
                                ui.label(RichText::new(d).size(12.5).color(MUTED));
                            });
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let host = url.split('/').nth(2).unwrap_or(url);
                                ui.hyperlink_to(RichText::new(host).font(mono(12.5)), url);
                            });
                        });
                    });
                ui.add_space(6.0);
            }
        }
        5 => {
            egui::Grid::new("ab-maj").num_columns(2).spacing([16.0, 5.0]).show(ui, |ui| {
                ui.label(RichText::new("Isel Jog").color(MUTED));
                ui.label(RichText::new(VERSION).font(mono(13.0)));
                ui.end_row();
                ui.label(RichText::new("Source").color(MUTED));
                ui.hyperlink_to(RichText::new(short_url(SITE)).font(mono(13.0)), SITE);
                ui.end_row();
            });
            ui.add_space(8.0);
            textbox(
                ui,
                "Les nouvelles versions sont publiées sur iseljog.fe-be.fr. La mise à jour se fait à la main : fermer Isel Jog, puis remplacer isel-jog.exe par la nouvelle version. Le profil et les fichiers de trames sont conservés.",
            );
        }
        6 => textbox(ui, &rgpd()),
        _ => {
            egui::Grid::new("ab-contact").num_columns(2).spacing([16.0, 5.0]).show(ui, |ui| {
                ui.label(RichText::new("Courriel").color(MUTED));
                ui.hyperlink_to(RichText::new(MAIL).font(mono(13.0)), format!("mailto:{MAIL}"));
                ui.end_row();
                ui.label(RichText::new("Site").color(MUTED));
                ui.hyperlink_to(RichText::new(short_url(SITE)).font(mono(13.0)), SITE);
                ui.end_row();
            });
            ui.add_space(8.0);
            textbox(
                ui,
                "Une question, un problème avec une machine Isel, ou des fichiers de trames à partager : écrivez à iseljog@fe-be.fr. Pour un défaut de fonctionnement, joignez le fichier de trames de la séance (Options, Trames) et décrivez ce que la machine a fait.",
            );
        }
    }
}

/// Adresse affichée sans protocole, sans « www. » ni « / » final.
fn short_url(url: &str) -> &str {
    url.trim_start_matches("https://").trim_start_matches("http://").trim_start_matches("www.").trim_end_matches('/')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn liens_dans_l_ordre() {
        let l: Vec<&str> = links().iter().map(|(k, _)| *k).collect();
        assert_eq!(l, ["Site", "FeBe", "Patreon", "Facebook"]);
        assert!(links().iter().all(|(_, u)| u.starts_with("https://")));
    }
}
