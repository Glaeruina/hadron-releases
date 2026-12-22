//! Les dessins du launcher : l'orange et le bleu nuit, les cadres aux coins coupés, l'anneau. Tout
//! est à nous, rien ne vient du jeu. La police est Barlow (licence libre OFL, `assets/OFL.txt`).

use std::f32::consts::TAU;
use std::path::Path;
use std::sync::Arc;

use egui::epaint::PathShape;
use egui::{
    Align2, Color32, FontData, FontDefinitions, FontFamily, FontId, Painter, Pos2, Rect, Response,
    Role, Sense, Shape, Stroke, Ui, WidgetInfo, pos2, vec2,
};

pub const ORANGE: Color32 = Color32::from_rgb(0xe2, 0x56, 0x0e);
pub const NIGHT: Color32 = Color32::from_rgb(0x0d, 0x1d, 0x29);
pub const CARD: Color32 = Color32::from_rgb(0x17, 0x31, 0x42);
pub const CARD_OVER: Color32 = Color32::from_rgb(0x1f, 0x40, 0x56);
pub const GOOD_CARD: Color32 = Color32::from_rgb(0x0c, 0x4f, 0x4b);
pub const BAD_CARD: Color32 = Color32::from_rgb(0x5c, 0x23, 0x20);
pub const BUTTON: Color32 = Color32::from_rgb(0x28, 0x50, 0x6a);
pub const BUTTON_OVER: Color32 = Color32::from_rgb(0x34, 0x67, 0x86);
pub const GO: Color32 = Color32::from_rgb(0xff, 0x8a, 0x1e);
pub const GO_OVER: Color32 = Color32::from_rgb(0xff, 0xa3, 0x49);
pub const DARK: Color32 = Color32::from_rgb(0x1b, 0x0d, 0x02);
pub const WHITE: Color32 = Color32::from_rgb(0xf4, 0xf8, 0xfa);
pub const SOFT: Color32 = Color32::from_rgb(0xb9, 0xca, 0xd4);
pub const LINK: Color32 = Color32::from_rgb(0xff, 0xb0, 0x66);
pub const GOOD: Color32 = Color32::from_rgb(0x5f, 0xf0, 0xc0);
pub const BAD: Color32 = Color32::from_rgb(0xff, 0x9c, 0x8f);
const LINE: Color32 = Color32::from_rgb(0x28, 0x42, 0x4f);

/// Les trois graisses de la police.
#[derive(Clone, Copy)]
pub enum Weight {
    Medium,
    Semi,
    Bold,
}

pub fn font(weight: Weight, size: f32) -> FontId {
    let family = match weight {
        Weight::Medium => FontFamily::Proportional,
        Weight::Semi => FontFamily::Name("semi".into()),
        Weight::Bold => FontFamily::Name("bold".into()),
    };
    FontId::new(size, family)
}

pub fn fonts() -> FontDefinitions {
    let mut fonts = FontDefinitions::empty();
    for (name, family, bytes) in [
        (
            "medium",
            FontFamily::Proportional,
            &include_bytes!("../assets/Barlow-Medium.ttf")[..],
        ),
        (
            "semi",
            FontFamily::Name("semi".into()),
            &include_bytes!("../assets/Barlow-SemiBold.ttf")[..],
        ),
        (
            "bold",
            FontFamily::Name("bold".into()),
            &include_bytes!("../assets/Barlow-Bold.ttf")[..],
        ),
    ] {
        let data = Arc::new(FontData::from_static(bytes));
        fonts.font_data.insert(name.to_owned(), data);
        fonts.families.insert(family, vec![name.to_owned()]);
    }
    let medium = vec!["medium".to_owned()];
    fonts.families.insert(FontFamily::Monospace, medium);
    fonts
}

/// Écrit `text` dans `width` points au plus, à la ligne au besoin ; rend la place prise.
pub fn text(
    ui: &Ui,
    at: Pos2,
    width: f32,
    font: FontId,
    color: Color32,
    text: impl Into<String>,
) -> Rect {
    let galley = ui.painter().layout(text.into(), font, color, width);
    let rect = Align2::LEFT_TOP.anchor_size(at, galley.size());
    ui.painter().galley(at, galley, color);
    rect
}

/// Une seule ligne, coupée par « … » si elle dépasse `width`.
fn line(ui: &Ui, at: Pos2, width: f32, font: FontId, color: Color32, text: &str) -> Rect {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(width);
    let galley = ui.painter().layout_job(job);
    let rect = Align2::LEFT_TOP.anchor_size(at, galley.size());
    ui.painter().galley(at, galley, color);
    rect
}

/// Un chemin sur une ligne : trop long, ses premiers dossiers deviennent « … », la fin reste.
pub fn path(ui: &Ui, at: Pos2, width: f32, font: FontId, color: Color32, path: &Path) -> Rect {
    let wide = |s: &str| {
        let galley = ui
            .painter()
            .layout_no_wrap(s.to_owned(), font.clone(), color);
        galley.size().x
    };
    let mut shown = path.display().to_string();
    let mut rest = path.components();
    while wide(&shown) > width && rest.next().is_some() && rest.clone().count() > 1 {
        let tail = Path::new("…").join(rest.as_path());
        shown = tail.display().to_string();
    }
    line(ui, at, width, font, color, &shown)
}

/// Un cadre plein aux coins haut-droit et bas-gauche coupés.
pub fn cut_card(painter: &Painter, r: Rect, cut: f32, fill: Color32) {
    painter.add(cut_shape(r, cut, fill));
}

/// Sa forme, à glisser sous un texte déjà écrit.
pub fn cut_shape(r: Rect, cut: f32, fill: Color32) -> Shape {
    let points = vec![
        r.left_top(),
        pos2(r.right() - cut, r.top()),
        pos2(r.right(), r.top() + cut),
        r.right_bottom(),
        pos2(r.left() + cut, r.bottom()),
        pos2(r.left(), r.bottom() - cut),
    ];
    PathShape::convex_polygon(points, fill, Stroke::NONE).into()
}

pub fn rule(ui: &Ui, x: std::ops::RangeInclusive<f32>, y: f32) {
    ui.painter().hline(x, y, Stroke::new(1.0, LINE));
}

/// Une zone qui se clique, à la souris ou au clavier (Tab, puis Entrée ou Espace), nommée pour les
/// lecteurs d'écran.
pub fn click(ui: &Ui, rect: Rect, label: &str, enabled: bool) -> Response {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let response = ui.interact(
        rect,
        ui.scope_id()
            .with((label, rect.min.x as i32, rect.min.y as i32)),
        sense,
    );
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, label));
    if response.has_focus() {
        let around = rect.expand(3.0);
        let stroke = Stroke::new(2.0, Color32::from_rgb(0xff, 0xe2, 0x7a));
        ui.painter()
            .rect_stroke(around, 0.0, stroke, egui::StrokeKind::Outside);
    }
    if enabled && response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response
}

/// Le bouton orange, calé par son coin bas-droit ; `name` : ce que dit un lecteur d'écran.
pub fn go(ui: &Ui, corner: Pos2, size: f32, label: &str, name: &str, enabled: bool) -> Response {
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font(Weight::Bold, size), DARK);
    let rect = Rect::from_min_max(
        corner - galley.size() - vec2(size * 3.4, size * 1.45),
        corner,
    );
    let response = click(ui, rect, name, enabled);
    let mut fill = if response.hovered() && enabled {
        GO_OVER
    } else {
        GO
    };
    if !enabled {
        fill = Color32::from_rgb(0x69, 0x47, 0x25);
    }
    cut_card(ui.painter(), rect, 12.0, fill);
    ui.painter()
        .galley(rect.center() - galley.size() / 2.0, galley, DARK);
    response
}

/// Le bouton sombre d'un bandeau orange, calé par son coin bas-droit.
pub fn plain(ui: &Ui, corner: Pos2, label: &str, enabled: bool) -> Response {
    let ink = if enabled { WHITE } else { SOFT };
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font(Weight::Bold, 19.0), ink);
    let rect = Rect::from_min_max(corner - vec2(galley.size().x + 44.0, 46.0), corner);
    let response = click(ui, rect, label, enabled);
    let over = response.hovered() && enabled;
    cut_card(
        ui.painter(),
        rect,
        10.0,
        if over { CARD_OVER } else { NIGHT },
    );
    ui.painter()
        .galley(rect.center() - galley.size() / 2.0, galley, ink);
    response
}

/// Un petit texte blanc sur `most` lignes au plus, la dernière coupée par « … ».
pub fn lines(ui: &Ui, at: Pos2, width: f32, most: usize, text: &str) {
    let small = font(Weight::Medium, 15.5);
    let mut job = egui::text::LayoutJob::simple(text.to_owned(), small, Color32::WHITE, width);
    job.wrap.max_rows = most;
    let galley = ui.painter().layout_job(job);
    ui.painter().galley(at, galley, Color32::WHITE);
}

/// Un bouton bleu, calé à droite sur `right`, centré en hauteur sur `right.y`.
pub fn button(ui: &Ui, right: Pos2, label: &str) -> Response {
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font(Weight::Semi, 16.0), WHITE);
    let size = galley.size() + vec2(32.0, 20.0);
    let rect = Rect::from_min_size(right - vec2(size.x, size.y / 2.0), size);
    let response = click(ui, rect, label, true);
    let fill = if response.hovered() {
        BUTTON_OVER
    } else {
        BUTTON
    };
    ui.painter().rect_filled(rect, 0.0, fill);
    ui.painter()
        .galley(rect.center() - galley.size() / 2.0, galley, WHITE);
    response
}

/// Un mot souligné qui se clique.
pub fn link(ui: &Ui, at: Pos2, label: &str) -> Response {
    let r = text(ui, at, f32::INFINITY, font(Weight::Semi, 17.0), LINK, label);
    let response = click(ui, r.expand2(vec2(2.0, 4.0)), label, true);
    let alpha = if response.hovered() { 1.0 } else { 0.55 };
    let stroke = Stroke::new(2.0, LINK.gamma_multiply(alpha));
    ui.painter().hline(r.x_range(), r.bottom() + 1.0, stroke);
    response
}

/// La coche, dessinée (la police ne l'a pas).
pub fn check(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let p = |x: f32, y: f32| center + vec2(x, y) * size;
    let points = vec![p(-0.32, 0.0), p(-0.08, 0.25), p(0.34, -0.25)];
    painter.add(Shape::line(points, Stroke::new(size * 0.16, color)));
}

/// La puce d'une cartouche : vide, bonne (cochée) ou refusée.
pub fn cartridge(painter: &Painter, at: Pos2, color: Color32, good: bool) {
    let p = |x: f32, y: f32| at + vec2(x, y);
    let body = vec![
        p(3.0, 3.0),
        p(46.0, 3.0),
        p(54.0, 11.0),
        p(54.0, 62.0),
        p(3.0, 62.0),
    ];
    let dark = Color32::from_rgb(0x0a, 0x1a, 0x25);
    painter.add(PathShape::convex_polygon(
        body,
        dark,
        Stroke::new(3.0, color),
    ));
    let label = Rect::from_min_size(p(12.0, 12.0), vec2(33.0, 26.0));
    let fill = if good {
        color
    } else {
        color.gamma_multiply(0.25)
    };
    painter.rect_filled(label, 0.0, fill);
    for k in 0..5 {
        let x = at.x + 12.5 + 8.0 * k as f32;
        painter.vline(x, at.y + 48.0..=at.y + 58.0, Stroke::new(3.0, color));
    }
    if good {
        check(painter, label.center(), 26.0, dark);
    }
}

/// Un arc de cercle, de `from` à `from + turn` (en tours, 0 en haut, dans le sens des aiguilles).
fn arc(painter: &Painter, center: Pos2, radius: f32, from: f32, turn: f32, stroke: Stroke) {
    let steps = (turn.abs() * 180.0).ceil().max(2.0) as usize;
    let points = (0..=steps).map(|k| {
        let a = (from + turn * k as f32 / steps as f32 - 0.25) * TAU;
        center + vec2(a.cos(), a.sin()) * radius
    });
    painter.add(Shape::line(points.collect(), stroke));
}

/// Un cercle, son trait centré sur `radius` (celui d'egui le pose en dehors).
fn circle(painter: &Painter, center: Pos2, radius: f32, stroke: Stroke) {
    let points = (0..180).map(|k| {
        let a = k as f32 / 180.0 * TAU;
        center + vec2(a.cos(), a.sin()) * radius
    });
    painter.add(Shape::closed_line(points.collect(), stroke));
}

/// L'anneau : au repos, grand, coupé par le bas du panneau, une particule qui tourne ; au travail
/// (`busy` de 0 à 1), il vient se poser entier au milieu et se remplit de `progress`.
pub fn ring(ui: &Ui, time: f64, busy: f32, progress: f32) {
    let painter = ui.painter();
    let mix = |rest: f32, work: f32| rest + (work - rest) * busy;
    let center = pos2(mix(127.0, 148.0), mix(485.0, 330.0));
    let radius = mix(206.0, 98.0);
    let white = |alpha: f32| Color32::WHITE.gamma_multiply(alpha);
    circle(
        painter,
        center,
        radius,
        Stroke::new(mix(22.0, 16.0), white(0.22)),
    );
    circle(painter, center, radius, Stroke::new(3.0, white(0.6)));
    circle(
        painter,
        center,
        radius * 0.728,
        Stroke::new(2.0, white(0.35)),
    );
    if busy > 0.0 {
        let stroke = Stroke::new(16.0, white(busy));
        if progress > 0.0 {
            arc(painter, center, radius, 0.0, progress.min(1.0), stroke);
        }
        let percent = format!("{:.0} %", progress * 100.0);
        let at = Align2::CENTER_CENTER;
        painter.text(center, at, percent, font(Weight::Bold, 34.0), white(busy));
    }
    if busy < 1.0 {
        let turn = (time / 16.0).fract() as f32;
        let white = white(1.0 - busy);
        arc(
            painter,
            center,
            radius,
            turn - 0.09,
            0.09,
            Stroke::new(7.0, white),
        );
        let a = (turn - 0.25) * TAU;
        let at = center + vec2(a.cos(), a.sin()) * radius;
        let night = NIGHT.gamma_multiply(1.0 - busy);
        painter.circle(at, 13.0, night, Stroke::new(5.0, white));
    }
}
