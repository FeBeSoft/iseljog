//! Vue de la machine : l'image de la CPM 2018 et les flèches du mouvement en cours.
//!
//! Cinématique de la CPM : la broche va de gauche (X-) à droite (X+) et de haut (Z+) en bas (Z-) ;
//! pour Y, c'est la table qui bouge : quand Y (affiché) augmente, la table vient vers l'avant,
//! donc l'outil s'éloigne de l'opérateur sur la pièce. Le trièdre est direct : X à droite,
//! Y vers le fond, Z en haut. La flèche se pose sur la pièce qui bouge : la broche pour X et Z,
//! la table pour Y.

use eframe::egui::{Align2, Color32, CornerRadius, Painter, Rect, Stroke, StrokeKind, TextureHandle, Vec2, pos2, vec2};
use isel_jog::isel::Axis;

use crate::widgets::{AX_X, AX_Y, AX_Z, CYAN, alpha, arrow, bold};

/// Points d'ancrage dans l'image (fractions de largeur et de hauteur).
const TOOL: (f32, f32) = (0.496, 0.637);
const TABLE: (f32, f32) = (0.462, 0.776);
/// Directions à l'écran, pour le sens + de chaque axe.
const DIR_X: (f32, f32) = (1.0, 0.12);
const DIR_Z: (f32, f32) = (0.0, -1.0);
/// Y+ : la table vient vers l'avant (en bas à gauche de l'image).
const DIR_Y_TABLE: (f32, f32) = (-1.0, 0.63);
/// Trièdre direct de la pièce : X à droite, Y vers le fond (en haut à droite), Z en haut.
const TRI_X: (f32, f32) = (1.0, 0.2);
const TRI_Y: (f32, f32) = (1.0, -0.57);
const TRI_Z: (f32, f32) = (0.0, -1.0);

/// Mouvement à montrer : axe, sens, intensité (0 à 1).
#[derive(Clone, Copy, Debug)]
pub struct Motion {
    pub axis: Axis,
    pub dir: f32,
    pub strength: f32,
}

fn dir(d: (f32, f32)) -> Vec2 {
    vec2(d.0, d.1).normalized()
}

/// Dessine la vue dans `area` (image ajustée et centrée sur fond clair).
pub fn paint(p: &Painter, area: Rect, image: Option<&TextureHandle>, motion: Option<Motion>, spindle_on: bool) {
    p.rect_filled(area, CornerRadius::same(12), Color32::from_rgb(0xf4, 0xf5, 0xfa));
    let Some(tex) = image else {
        p.text(area.center(), Align2::CENTER_CENTER, "image de la machine absente", bold(14.0), Color32::GRAY);
        return;
    };
    let [w, h] = tex.size();
    let ratio = w as f32 / h.max(1) as f32;
    let inner = area.shrink(8.0);
    let size = if inner.width() / inner.height() > ratio { vec2(inner.height() * ratio, inner.height()) } else { vec2(inner.width(), inner.width() / ratio) };
    let img = Rect::from_center_size(inner.center(), size);
    p.image(tex.id(), img, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
    let at = |f: (f32, f32)| pos2(img.left() + img.width() * f.0, img.top() + img.height() * f.1);
    let k = img.height();

    // broche en marche : halo cyan autour de l'outil
    let tool = at(TOOL);
    if spindle_on {
        p.circle_filled(tool + vec2(0.0, k * 0.03), k * 0.035, alpha(CYAN, 0.35));
    }

    // trièdre de la pièce, en bas à gauche de la vue
    let o = pos2(area.left() + 44.0, area.bottom() - 30.0);
    let l = (k * 0.075).clamp(26.0, 48.0);
    for (axis, d, c, name) in [(Axis::X, TRI_X, AX_X, "X"), (Axis::Y, TRI_Y, AX_Y, "Y"), (Axis::Z, TRI_Z, AX_Z, "Z")] {
        let on = motion.is_some_and(|m| m.axis == axis);
        let tip = o + dir(d) * l;
        arrow(p, o, tip, c, if on { 3.4 } else { 2.0 });
        p.text(o + dir(d) * (l + 12.0), Align2::CENTER_CENTER, name, bold(15.0), c);
    }

    // flèche du mouvement en cours, sur la pièce qui bouge
    if let Some(m) = motion {
        let (from, d) = match m.axis {
            Axis::X => (tool + vec2(0.0, -k * 0.02), dir(DIR_X) * m.dir),
            Axis::Z => (tool + vec2(k * 0.06, 0.0), dir(DIR_Z) * m.dir),
            Axis::Y => (at(TABLE), dir(DIR_Y_TABLE) * m.dir),
        };
        let len = k * 0.13;
        let c = alpha(CYAN, m.strength);
        let w = 5.0;
        // ombre sombre pour la lisibilité sur l'image claire
        arrow(p, from + vec2(1.5, 2.0), from + d * len + vec2(1.5, 2.0), alpha(Color32::from_rgb(0x0b, 0x0d, 0x1a), 0.45 * m.strength), w);
        arrow(p, from, from + d * len, c, w);
        p.circle_filled(from, 4.0, c);
    }
    p.rect_stroke(area, CornerRadius::same(12), Stroke::new(1.0, Color32::from_rgb(0x27, 0x2c, 0x4c)), StrokeKind::Inside);
}
