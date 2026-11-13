//! Éléments graphiques d'Isel Jog : couleurs MakerCraft, cartes, boutons à contour bleu,
//! touches de jog en dégradé violet vers bleu, petites icônes vectorielles.

use eframe::egui::{
    self, Align2, Color32, ColorImage, CornerRadius, FontFamily, FontId, Painter, Pos2, Rect, Response, Sense, Shape, Stroke, StrokeKind, TextureHandle,
    TextureId, TextureOptions, Ui, Vec2, epaint::RectShape, pos2, vec2,
};

const fn rgb(c: u32) -> Color32 {
    Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)
}

// palette MakerCraft
pub const BG: Color32 = rgb(0x0b0d1a);
pub const BAR: Color32 = rgb(0x080a15);
pub const PANEL: Color32 = rgb(0x12152a);
pub const PANEL2: Color32 = rgb(0x1c2141);
pub const NAV: Color32 = rgb(0x0e1124);
pub const LINE: Color32 = rgb(0x272c4c);
pub const TEXT: Color32 = rgb(0xeef0ff);
pub const MUTED: Color32 = rgb(0xa8aed3);
pub const VIOLET: Color32 = rgb(0x7c6cff);
pub const BLUE: Color32 = rgb(0x4f9bff);
pub const CYAN: Color32 = rgb(0x46d9ff);
pub const OK: Color32 = rgb(0x4ade80);
pub const WARN: Color32 = rgb(0xf2b33d);
pub const BAD: Color32 = rgb(0xe5484d);
pub const AX_X: Color32 = rgb(0xff5d57);
pub const AX_Y: Color32 = rgb(0x3ccf7a);
pub const AX_Z: Color32 = rgb(0x4ea8ff);
pub const ON_LIGHT: Color32 = rgb(0x0b0d1a);

pub fn alpha(c: Color32, a: f32) -> Color32 {
    c.gamma_multiply(a.clamp(0.0, 1.0))
}

pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let l = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * t).round().clamp(0.0, 255.0) as u8;
    Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}

pub fn regular(size: f32) -> FontId {
    FontId::proportional(size)
}

pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}

pub fn mono(size: f32) -> FontId {
    FontId::monospace(size)
}

/// Dégradé diagonal violet vers bleu, en texture : sert aux touches et au bouton choisi.
pub fn gradient_texture(ctx: &egui::Context) -> TextureHandle {
    let n = 64usize;
    let a = rgb(0x9a8cff);
    let mut px = Vec::with_capacity(n * n * 4);
    for y in 0..n {
        for x in 0..n {
            let t = (x + y) as f32 / (2 * n - 2) as f32;
            let c = if t < 0.45 { mix(a, VIOLET, t / 0.45) } else { mix(VIOLET, BLUE, (t - 0.45) / 0.55) };
            px.extend_from_slice(&[c.r(), c.g(), c.b(), 255]);
        }
    }
    ctx.load_texture("degrade", ColorImage::from_rgba_unmultiplied([n, n], &px), TextureOptions::LINEAR)
}

/// Fond de carte arrondi.
pub fn card(p: &Painter, r: Rect) {
    p.rect_filled(r, CornerRadius::same(14), PANEL);
    p.rect_stroke(r, CornerRadius::same(14), Stroke::new(1.0, LINE), StrokeKind::Inside);
}

/// Titre de carte en petites capitales espacées.
pub fn card_title(p: &Painter, pos: Pos2, text: &str) {
    let spaced: String = text.to_uppercase().chars().flat_map(|c| [c, '\u{2009}']).collect();
    p.text(pos, Align2::LEFT_CENTER, spaced, bold(12.5), MUTED);
}

/// Bouton à contour bleu ; au survol les couleurs s'inversent (fond bleu, texte foncé).
/// `selected` : fond en dégradé violet vers bleu.
pub struct OutlineButton<'a> {
    pub text: &'a str,
    /// nom pour l'accessibilité (boutons à icône seule)
    pub name: &'a str,
    pub sub: Option<&'a str>,
    pub font: FontId,
    pub enabled: bool,
    pub selected: bool,
    pub radius: u8,
    pub icon: Option<Icon>,
}

impl<'a> OutlineButton<'a> {
    pub fn new(text: &'a str) -> Self {
        Self { text, name: text, sub: None, font: bold(15.0), enabled: true, selected: false, radius: 10, icon: None }
    }

    pub fn show(self, ui: &mut Ui, rect: Rect, grad: TextureId) -> Response {
        let sense = if self.enabled { Sense::click() } else { Sense::hover() };
        let resp = ui.interact(rect, ui.next_auto_id(), sense);
        ui.skip_ahead_auto_ids(1);
        let name = self.name;
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, self.enabled, name));
        let p = ui.painter();
        let hovered = self.enabled && resp.hovered();
        let cr = CornerRadius::same(self.radius);
        let (fg, sub_fg) = if self.selected {
            p.add(RectShape::filled(rect, cr, Color32::WHITE).with_texture(grad, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0))));
            (Color32::WHITE, rgb(0xe2e6ff))
        } else if hovered {
            p.rect_filled(rect, cr, BLUE);
            (ON_LIGHT, ON_LIGHT)
        } else {
            p.rect_filled(rect, cr, PANEL2);
            (if self.enabled { TEXT } else { alpha(TEXT, 0.35) }, if self.enabled { MUTED } else { alpha(MUTED, 0.35) })
        };
        if !self.selected {
            let stroke = if self.enabled { BLUE } else { alpha(BLUE, 0.35) };
            p.rect_stroke(rect, cr, Stroke::new(1.0, stroke), StrokeKind::Inside);
        }
        let icon_fg = if hovered || self.selected {
            fg
        } else if self.enabled {
            VIOLET
        } else {
            alpha(VIOLET, 0.35)
        };
        match (self.icon, self.sub) {
            (Some(icon), _) if self.text.is_empty() => {
                let s = (rect.height() * 0.55).clamp(14.0, 26.0);
                icon.paint(p, Rect::from_center_size(rect.center(), Vec2::splat(s)), icon_fg);
            }
            (Some(icon), sub) => {
                let s = (rect.height() * 0.30).clamp(18.0, 30.0);
                let has_sub = sub.is_some();
                let total = s + 6.0 + self.font.size + if has_sub { 4.0 + 11.0 } else { 0.0 };
                let top = rect.center().y - total / 2.0;
                icon.paint(p, Rect::from_center_size(pos2(rect.center().x, top + s / 2.0), Vec2::splat(s)), icon_fg);
                p.text(pos2(rect.center().x, top + s + 6.0), Align2::CENTER_TOP, self.text, self.font.clone(), fg);
                if let Some(sub) = sub {
                    p.text(pos2(rect.center().x, top + s + 10.0 + self.font.size), Align2::CENTER_TOP, sub, mono(11.0), sub_fg);
                }
            }
            (None, Some(sub)) => {
                p.text(rect.center() - vec2(0.0, 7.0), Align2::CENTER_CENTER, self.text, self.font.clone(), fg);
                p.text(rect.center() + vec2(0.0, 11.0), Align2::CENTER_CENTER, sub, regular(11.5), sub_fg);
            }
            (None, None) => {
                p.text(rect.center(), Align2::CENTER_CENTER, self.text, self.font.clone(), fg);
            }
        }
        if self.enabled { resp.on_hover_cursor(egui::CursorIcon::PointingHand) } else { resp }
    }
}

/// Touche de jog : relief, dégradé violet vers bleu, flèche et libellé.
pub struct JogKey<'a> {
    pub label: &'a str,
    /// direction de la flèche à l'écran (x, y), y vers le bas
    pub arrow: Option<(f32, f32)>,
    /// flèche sous le libellé (sinon au-dessus)
    pub arrow_below: bool,
    pub sub: Option<&'a str>,
    pub enabled: bool,
}

impl JogKey<'_> {
    /// Renvoie la réponse ; `is_pointer_button_down_on()` donne l'appui maintenu.
    pub fn show(self, ui: &mut Ui, rect: Rect, grad: TextureId) -> Response {
        let sense = if self.enabled { Sense::click_and_drag() } else { Sense::hover() };
        let resp = ui.interact(rect, ui.next_auto_id(), sense);
        ui.skip_ahead_auto_ids(1);
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, self.enabled, self.label));
        let down = self.enabled && resp.is_pointer_button_down_on();
        let p = ui.painter();
        let k = rect.width().min(rect.height());
        let cr = CornerRadius::same((k * 0.2).min(24.0) as u8);
        let press = if down { 5.0 } else { 0.0 };
        let face = rect.translate(vec2(0.0, press));
        if self.enabled {
            p.add(RectShape::filled(rect.translate(vec2(0.0, 8.0)), cr, alpha(VIOLET, 0.35)).with_blur_width(16.0));
            p.rect_filled(rect.translate(vec2(0.0, 6.0)), cr, rgb(0x3a2f9e));
            p.add(RectShape::filled(face, cr, Color32::WHITE).with_texture(grad, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0))));
            if resp.hovered() && !down {
                p.rect_filled(face, cr, alpha(Color32::WHITE, 0.07));
            }
        } else {
            p.rect_filled(rect.translate(vec2(0.0, 6.0)), cr, rgb(0x1d1d2a));
            p.rect_filled(face, cr, rgb(0x34374f));
        }
        let fg = if self.enabled { Color32::WHITE } else { rgb(0x6d7090) };
        let shadow = if self.enabled { rgb(0x1e146e) } else { Color32::TRANSPARENT };
        let fs = (k * 0.27).clamp(16.0, 36.0);
        let a = fs * 0.85;
        let c = face.center();
        let gap = fs * 0.55;
        let (arrow_c, text_c) = match (self.arrow, self.arrow_below) {
            (Some(_), false) => (pos2(c.x, c.y - gap), pos2(c.x, c.y + gap * 0.55)),
            (Some(_), true) => (pos2(c.x, c.y + gap), pos2(c.x, c.y - gap * 0.55)),
            (None, _) => (c, c),
        };
        if let Some((dx, dy)) = self.arrow {
            let d = vec2(dx, dy).normalized();
            let n = vec2(-d.y, d.x);
            let pts = |o: Vec2| vec![arrow_c + o + d * a * 0.42, arrow_c + o - d * a * 0.3 + n * a * 0.42, arrow_c + o - d * a * 0.3 - n * a * 0.42];
            p.add(Shape::convex_polygon(pts(vec2(0.0, 2.0)), shadow, Stroke::NONE));
            p.add(Shape::convex_polygon(pts(Vec2::ZERO), fg, Stroke::NONE));
        }
        p.text(text_c + vec2(0.0, 2.0), Align2::CENTER_CENTER, self.label, bold(fs), shadow);
        p.text(text_c, Align2::CENTER_CENTER, self.label, bold(fs), fg);
        if let Some(sub) = self.sub {
            let y = if self.arrow_below { face.top() + k * 0.14 } else { face.bottom() - k * 0.14 };
            p.text(pos2(c.x, y), Align2::CENTER_CENTER, sub, bold(11.0), alpha(fg, 0.85));
        }
        resp
    }
}

/// Petites icônes vectorielles (traits), dessinées dans un carré.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Power,
    Home,
    Refresh,
    Unlock,
    Plug,
    Gear,
    Target,
    Pause,
    Play,
    Close,
    Machine,
    Record,
    Help,
    Spindle,
    Stop,
}

impl Icon {
    pub fn paint(self, p: &Painter, r: Rect, c: Color32) {
        let s = r.width() / 24.0;
        let o = r.min;
        let pt = |x: f32, y: f32| o + vec2(x * s, y * s);
        let st = Stroke::new((2.0 * s).max(1.4), c);
        let line = |pts: &[(f32, f32)]| {
            let v: Vec<Pos2> = pts.iter().map(|(x, y)| pt(*x, *y)).collect();
            p.add(Shape::line(v, st));
        };
        let arc = |cx: f32, cy: f32, rad: f32, a0: f32, a1: f32| {
            let n = 24;
            let v: Vec<Pos2> = (0..=n)
                .map(|i| {
                    let a = (a0 + (a1 - a0) * i as f32 / n as f32).to_radians();
                    pt(cx + rad * a.cos(), cy + rad * a.sin())
                })
                .collect();
            p.add(Shape::line(v, st));
        };
        match self {
            Icon::Power => {
                line(&[(12.0, 2.5), (12.0, 11.0)]);
                arc(12.0, 13.0, 8.5, -50.0, 230.0);
            }
            Icon::Home => {
                line(&[(3.0, 11.0), (12.0, 4.0), (21.0, 11.0), (21.0, 20.0), (15.0, 20.0), (15.0, 14.0), (9.0, 14.0), (9.0, 20.0), (3.0, 20.0), (3.0, 11.0)])
            }
            Icon::Refresh => {
                arc(12.0, 12.0, 8.5, 200.0, 520.0);
                line(&[(3.0, 4.0), (3.5, 9.0), (8.5, 8.5)]);
            }
            Icon::Unlock => {
                p.rect_stroke(Rect::from_min_max(pt(4.0, 11.0), pt(20.0, 21.0)), CornerRadius::same((2.0 * s) as u8), st, StrokeKind::Middle);
                arc(12.0, 7.5, 4.0, 180.0, 330.0);
                line(&[(8.0, 7.5), (8.0, 11.0)]);
            }
            Icon::Plug => {
                line(&[(9.0, 2.0), (9.0, 8.0)]);
                line(&[(15.0, 2.0), (15.0, 8.0)]);
                line(&[(6.0, 8.0), (18.0, 8.0), (18.0, 12.0)]);
                arc(12.0, 12.0, 6.0, 0.0, 180.0);
                line(&[(6.0, 12.0), (6.0, 8.0)]);
                line(&[(12.0, 18.0), (12.0, 22.0)]);
            }
            Icon::Gear => {
                arc(12.0, 12.0, 3.2, 0.0, 360.0);
                arc(12.0, 12.0, 7.5, 0.0, 360.0);
                for i in 0..8 {
                    let a = (i as f32 * 45.0).to_radians();
                    line(&[(12.0 + 7.5 * a.cos(), 12.0 + 7.5 * a.sin()), (12.0 + 10.5 * a.cos(), 12.0 + 10.5 * a.sin())]);
                }
            }
            Icon::Target => {
                arc(12.0, 12.0, 7.0, 0.0, 360.0);
                p.circle_filled(pt(12.0, 12.0), 2.0 * s, c);
                line(&[(12.0, 1.0), (12.0, 5.0)]);
                line(&[(12.0, 19.0), (12.0, 23.0)]);
                line(&[(1.0, 12.0), (5.0, 12.0)]);
                line(&[(19.0, 12.0), (23.0, 12.0)]);
            }
            Icon::Pause => {
                p.rect_filled(Rect::from_min_max(pt(6.0, 4.0), pt(10.0, 20.0)), CornerRadius::same(1), c);
                p.rect_filled(Rect::from_min_max(pt(14.0, 4.0), pt(18.0, 20.0)), CornerRadius::same(1), c);
            }
            Icon::Play => {
                p.add(Shape::convex_polygon(vec![pt(7.0, 4.0), pt(20.0, 12.0), pt(7.0, 20.0)], c, Stroke::NONE));
            }
            Icon::Stop => {
                p.rect_filled(Rect::from_min_max(pt(5.0, 5.0), pt(19.0, 19.0)), CornerRadius::same((2.0 * s) as u8), c);
            }
            Icon::Close => {
                line(&[(5.0, 5.0), (19.0, 19.0)]);
                line(&[(19.0, 5.0), (5.0, 19.0)]);
            }
            Icon::Machine => {
                p.rect_stroke(Rect::from_min_max(pt(3.0, 4.0), pt(21.0, 16.0)), CornerRadius::same((2.0 * s) as u8), st, StrokeKind::Middle);
                line(&[(8.0, 20.0), (16.0, 20.0)]);
                line(&[(12.0, 16.0), (12.0, 20.0)]);
            }
            Icon::Record => {
                arc(12.0, 12.0, 8.0, 0.0, 360.0);
                p.circle_filled(pt(12.0, 12.0), 3.0 * s, c);
            }
            Icon::Help => {
                arc(12.0, 12.0, 9.0, 0.0, 360.0);
                line(&[(12.0, 11.0), (12.0, 17.0)]);
                p.circle_filled(pt(12.0, 7.5), 1.2 * s, c);
            }
            Icon::Spindle => {
                // fraise vue de dessus : 4 lèvres en spirale autour de l'axe
                for i in 0..4 {
                    let a = (i as f32 * 90.0).to_radians();
                    let b = a + 0.9;
                    line(&[
                        (12.0 + 2.0 * a.cos(), 12.0 + 2.0 * a.sin()),
                        (12.0 + 6.5 * (a + 0.35).cos(), 12.0 + 6.5 * (a + 0.35).sin()),
                        (12.0 + 10.0 * b.cos(), 12.0 + 10.0 * b.sin()),
                    ]);
                }
                p.circle_filled(pt(12.0, 12.0), 1.8 * s, c);
            }
        }
    }
}

/// Pastille d'état (texte sur fond coloré discret).
pub fn chip(p: &Painter, right_center: Pos2, text: &str, fg: Color32, bg: Color32) -> Rect {
    let galley = p.layout_no_wrap(text.to_owned(), bold(12.0), fg);
    let w = galley.size().x + 18.0;
    let r = Rect::from_min_size(pos2(right_center.x - w, right_center.y - 11.0), vec2(w, 22.0));
    p.rect_filled(r, CornerRadius::same(11), bg);
    p.galley(pos2(r.left() + 9.0, r.center().y - galley.size().y / 2.0), galley, fg);
    r
}

/// Interrupteur coulissant ; renvoie vrai s'il a été basculé.
pub fn toggle(ui: &mut Ui, on: &mut bool, enabled: bool) -> Response {
    let (rect, mut resp) = ui.allocate_exact_size(vec2(42.0, 24.0), if enabled { Sense::click() } else { Sense::hover() });
    if enabled && resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let p = ui.painter();
    let bg = if *on { VIOLET } else { rgb(0x343a66) };
    p.rect_filled(rect, CornerRadius::same(12), if enabled { bg } else { alpha(bg, 0.4) });
    let x = if *on { rect.right() - 12.0 } else { rect.left() + 12.0 };
    p.circle_filled(pos2(x, rect.center().y), 9.0, rgb(0xe3e6f7));
    resp
}

/// Flèche pleine (trait + pointe triangulaire).
pub fn arrow(p: &Painter, from: Pos2, to: Pos2, c: Color32, w: f32) {
    let d = to - from;
    let len = d.length();
    if len < 1.0 {
        return;
    }
    let u = d / len;
    let n = vec2(-u.y, u.x);
    let h = 6.0 + w * 2.2;
    p.line_segment([from, to - u * h * 0.6], Stroke::new(w, c));
    p.add(Shape::convex_polygon(vec![to, to - u * h + n * h * 0.55, to - u * h - n * h * 0.55], c, Stroke::NONE));
}
