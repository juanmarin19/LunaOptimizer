use crate::theme::{self, Pal};
use egui::{
    Align2, Color32, Pos2, Rect, Response, Rounding, Sense, Stroke, Ui, Vec2,
};

// ----------------------------- pintura base -----------------------------

pub trait RectStrokeExt {
    fn rstroke(&self, rect: Rect, cr: Rounding, stroke: Stroke);
}

impl RectStrokeExt for egui::Painter {
    fn rstroke(&self, rect: Rect, cr: Rounding, stroke: Stroke) {
        self.rect_stroke(rect, cr, stroke, egui::StrokeKind::Inside);
    }
}


pub fn gradient(painter: &egui::Painter, rect: Rect, top: Color32, bottom: Color32) {
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(rect.left_top(), top);
    mesh.colored_vertex(rect.right_top(), top);
    mesh.colored_vertex(rect.right_bottom(), bottom);
    mesh.colored_vertex(rect.left_bottom(), bottom);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(egui::Shape::mesh(mesh));
}

pub fn card(p: &Pal) -> egui::Frame {
    egui::Frame::none()
        .fill(p.card)
        .stroke(Stroke::new(1.0, p.card_border))
        .rounding(Rounding::same(8))
        .inner_margin(egui::Margin::same(12))
}

pub fn pad(ui: &mut Ui, x: f32, y: f32) {
    ui.add_space(y);
    let _ = x;
}

pub fn text(ui: &mut Ui, s: impl Into<String>, size: f32, color: Color32) -> Response {
    ui.add(
        egui::Label::new(egui::RichText::new(s.into()).size(size).color(color))
            .selectable(false)
            .wrap(),
    )
}

pub fn strong(ui: &mut Ui, s: impl Into<String>, size: f32, color: Color32) -> Response {
    ui.add(
        egui::Label::new(
            egui::RichText::new(s.into())
                .font(theme::semi(size))
                .color(color),
        )
        .selectable(false)
        .wrap(),
    )
}

// ----------------------------- iconos -----------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Home,
    Shield,
    Pie,
    List,
    Sparkle,
    Grid,
    Toolbox,
    Gear,
    Moon,
    Sun,
    Minus,
    Close,
    Trash,
    ChevronRight,
    ChevronDown,
    Clock,
    Download,
    Alert,
    Flame,
    Monitor,
    File,
    Search,
    Scan,
    Power,
}

pub fn icon(painter: &egui::Painter, rect: Rect, kind: Icon, color: Color32, w: f32) {
    let s = rect.width().min(rect.height()) / 24.0;
    let o = rect.min.to_vec2();
    let pt = |x: f32, y: f32| Pos2::new(o.x + x * s, o.y + y * s);
    let stroke = Stroke::new(w * s.max(0.6), color);
    let line = |pts: Vec<Pos2>| {
        painter.add(egui::Shape::line(pts, stroke));
    };
    let circle = |c: Pos2, r: f32| painter.circle_stroke(c, r * s, stroke);
    let cref = |c: Pos2, r: f32| painter.circle_filled(c, r * s, color);

    match kind {
        Icon::Home => {
            line(vec![pt(3.0, 11.0), pt(12.0, 3.2), pt(21.0, 11.0)]);
            line(vec![pt(5.6, 10.2), pt(5.6, 20.4), pt(18.4, 20.4), pt(18.4, 10.2)]);
        }
        Icon::Shield => {
            line(vec![
                pt(12.0, 2.8),
                pt(19.6, 6.0),
                pt(19.6, 11.2),
                pt(12.0, 21.2),
                pt(4.4, 11.2),
                pt(4.4, 6.0),
                pt(12.0, 2.8),
            ]);
        }
        Icon::Pie => {
            circle(pt(12.0, 12.0), 8.6);
            line(vec![pt(12.0, 12.0), pt(12.0, 3.4)]);
            line(vec![pt(12.0, 12.0), pt(19.2, 16.0)]);
        }
        Icon::List => {
            for y in [6.5, 12.0, 17.5] {
                cref(pt(4.4, y), 1.25);
                line(vec![pt(8.0, y), pt(20.0, y)]);
            }
        }
        Icon::Sparkle => {
            line(vec![
                pt(12.0, 2.6),
                pt(13.9, 10.1),
                pt(21.4, 12.0),
                pt(13.9, 13.9),
                pt(12.0, 21.4),
                pt(10.1, 13.9),
                pt(2.6, 12.0),
                pt(10.1, 10.1),
                pt(12.0, 2.6),
            ]);
        }
        Icon::Grid => {
            for (x, y) in [(3.4, 3.4), (13.4, 3.4), (3.4, 13.4), (13.4, 13.4)] {
                painter.rstroke(
                    Rect::from_min_max(pt(x, y), pt(x + 7.2, y + 7.2)),
                    Rounding::same((1.6 * s) as u8),
                    stroke,
                );
            }
        }
        Icon::Toolbox => {
            painter.rstroke(
                Rect::from_min_max(pt(2.8, 8.2), pt(21.2, 20.4)),
                Rounding::same((2.0 * s) as u8),
                stroke,
            );
            line(vec![pt(9.0, 8.2), pt(9.0, 4.6), pt(15.0, 4.6), pt(15.0, 8.2)]);
            line(vec![pt(2.8, 13.4), pt(21.2, 13.4)]);
        }
        Icon::Gear => {
            circle(pt(12.0, 12.0), 3.6);
            circle(pt(12.0, 12.0), 7.0);
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::PI / 4.0;
                line(vec![
                    pt(12.0 + a.cos() * 7.2, 12.0 + a.sin() * 7.2),
                    pt(12.0 + a.cos() * 9.6, 12.0 + a.sin() * 9.6),
                ]);
            }
        }
        Icon::Moon => {
            // Creciente por diferencia de dos arcos.
            let mut pts = Vec::new();
            for i in 0..=24 {
                let a = 0.9 + (i as f32 / 24.0) * (2.0 * std::f32::consts::PI - 1.8);
                pts.push(pt(11.0 + a.cos() * 8.4, 12.0 + a.sin() * 8.4));
            }
            for i in 0..=24 {
                let a = (2.0 * std::f32::consts::PI - 0.9) - (i as f32 / 24.0) * (2.0 * std::f32::consts::PI - 1.8);
                pts.push(pt(15.0 + a.cos() * 7.6, 12.0 + a.sin() * 7.6));
            }
            line(pts);
        }
        Icon::Sun => {
            circle(pt(12.0, 12.0), 4.0);
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::PI / 4.0;
                line(vec![
                    pt(12.0 + a.cos() * 6.4, 12.0 + a.sin() * 6.4),
                    pt(12.0 + a.cos() * 9.2, 12.0 + a.sin() * 9.2),
                ]);
            }
        }
        Icon::Minus => line(vec![pt(5.0, 12.0), pt(19.0, 12.0)]),
        Icon::Close => {
            line(vec![pt(5.0, 5.0), pt(19.0, 19.0)]);
            line(vec![pt(19.0, 5.0), pt(5.0, 19.0)]);
        }
        Icon::Trash => {
            line(vec![pt(3.6, 6.8), pt(20.4, 6.8)]);
            line(vec![pt(9.2, 6.8), pt(9.2, 3.6), pt(14.8, 3.6), pt(14.8, 6.8)]);
            line(vec![
                pt(5.8, 6.8),
                pt(6.9, 20.6),
                pt(17.1, 20.6),
                pt(18.2, 6.8),
            ]);
            line(vec![pt(10.0, 10.2), pt(10.4, 17.2)]);
            line(vec![pt(14.0, 10.2), pt(13.6, 17.2)]);
        }
        Icon::ChevronRight => line(vec![pt(9.0, 4.6), pt(16.4, 12.0), pt(9.0, 19.4)]),
        Icon::ChevronDown => line(vec![pt(4.6, 9.0), pt(12.0, 16.4), pt(19.4, 9.0)]),
        Icon::Clock => {
            circle(pt(12.0, 12.0), 8.6);
            line(vec![pt(12.0, 12.0), pt(12.0, 6.8)]);
            line(vec![pt(12.0, 12.0), pt(16.0, 14.4)]);
        }
        Icon::Download => {
            line(vec![pt(12.0, 3.4), pt(12.0, 14.6)]);
            line(vec![pt(7.2, 10.4), pt(12.0, 15.4), pt(16.8, 10.4)]);
            line(vec![pt(4.2, 19.6), pt(19.8, 19.6)]);
        }
        Icon::Alert => {
            line(vec![pt(12.0, 3.2), pt(21.6, 20.2), pt(2.4, 20.2), pt(12.0, 3.2)]);
            line(vec![pt(12.0, 9.0), pt(12.0, 14.4)]);
            cref(pt(12.0, 17.2), 1.1);
        }
        Icon::Flame => {
            line(vec![
                pt(12.4, 2.6),
                pt(16.8, 8.2),
                pt(18.4, 13.4),
                pt(15.6, 20.8),
                pt(8.4, 20.8),
                pt(5.6, 15.4),
                pt(7.2, 10.4),
                pt(10.2, 13.0),
                pt(9.6, 6.8),
                pt(12.4, 2.6),
            ]);
        }
        Icon::Monitor => {
            painter.rstroke(
                Rect::from_min_max(pt(2.6, 4.2), pt(21.4, 16.6)),
                Rounding::same((1.6 * s) as u8),
                stroke,
            );
            line(vec![pt(9.0, 20.6), pt(15.0, 20.6)]);
            line(vec![pt(12.0, 16.6), pt(12.0, 20.6)]);
        }
        Icon::File => {
            line(vec![
                pt(5.4, 20.6),
                pt(5.4, 3.4),
                pt(14.0, 3.4),
                pt(18.6, 8.0),
                pt(18.6, 20.6),
                pt(5.4, 20.6),
            ]);
            line(vec![pt(14.0, 3.4), pt(14.0, 8.0), pt(18.6, 8.0)]);
        }
        Icon::Search => {
            circle(pt(10.6, 10.6), 6.6);
            line(vec![pt(15.4, 15.4), pt(20.4, 20.4)]);
        }
        Icon::Scan => {
            circle(pt(12.0, 12.0), 7.4);
            line(vec![pt(12.0, 4.6), pt(12.0, 19.4)]);
            line(vec![pt(4.6, 12.0), pt(19.4, 12.0)]);
        }
        Icon::Power => {
            let mut pts = Vec::new();
            for i in 0..=30 {
                let a = -1.2 + (i as f32 / 30.0) * (2.0 * std::f32::consts::PI + 1.4);
                pts.push(pt(12.0 + a.cos() * 7.6, 12.4 + a.sin() * 7.6));
            }
            line(pts);
            line(vec![pt(12.0, 2.6), pt(12.0, 11.0)]);
        }
    }
}

pub fn icon_btn(ui: &mut Ui, kind: Icon, pal: &Pal, size: Vec2, tip: &str) -> Response {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(rect, Rounding::same(0), pal.hover);
    }
    let ico = Rect::from_center_size(rect.center(), Vec2::splat(12.0));
    icon(ui.painter(), ico, kind, if resp.hovered() { pal.text } else { pal.sub }, 1.6);
    resp.on_hover_text(tip)
}

// ----------------------------- controles -----------------------------

pub fn button(ui: &mut Ui, label: &str, width: f32, pal: &Pal, primary: bool, enabled: bool) -> Response {
    let h = 32.0;
    let w = if width > 0.0 { width } else { ui.available_width() };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click());
    let hovered = resp.hovered() && enabled;
    let (fill, fg) = if !enabled {
        (pal.track, pal.disabled)
    } else if primary {
        (if hovered { pal.cta_hover } else { pal.cta }, pal.on_cta)
    } else {
        (if hovered { pal.hover2 } else { pal.hover }, pal.text)
    };
    ui.painter().rect_filled(rect, Rounding::same(6), fill);
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        theme::semi(12.5),
        fg,
    );
    if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    }
}

pub fn link(ui: &mut Ui, label: &str, pal: &Pal) -> Response {
    let galley = ui.painter().layout_no_wrap(
        label.to_string(),
        theme::font(11.5),
        pal.link,
    );
    let (rect, resp) = ui.allocate_exact_size(galley.size() + Vec2::new(0.0, 4.0), Sense::click());
    ui.painter().galley(
        rect.left_top() + Vec2::new(0.0, 2.0),
        galley,
        pal.link,
    );
    if resp.hovered() {
        ui.painter().line_segment(
            [
                Pos2::new(rect.left(), rect.bottom() - 2.0),
                Pos2::new(rect.right(), rect.bottom() - 2.0),
            ],
            Stroke::new(1.0, pal.link),
        );
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub fn paint_check(painter: &egui::Painter, box_rect: Rect, checked: bool, enabled: bool, pal: &Pal) {
    let r = Rounding::same(4);
    if checked {
        let fill = if enabled { pal.accent } else { pal.track };
        painter.rect_filled(box_rect, r, fill);
        let s = box_rect.width() / 16.0;
        let o = box_rect.min.to_vec2();
        let stroke = Stroke::new(1.9 * s.max(0.7), if enabled { Color32::WHITE } else { pal.disabled });
        painter.add(egui::Shape::line(
            vec![
                Pos2::new(o.x + 4.0 * s, o.y + 8.2 * s),
                Pos2::new(o.x + 6.8 * s, o.y + 11.2 * s),
                Pos2::new(o.x + 12.0 * s, o.y + 5.0 * s),
            ],
            stroke,
        ));
    } else {
        painter.rstroke(box_rect, r, Stroke::new(1.2, if enabled { pal.muted } else { pal.disabled }));
    }
}

pub fn checkbox(ui: &mut Ui, checked: bool, enabled: bool, pal: &Pal) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::click());
    paint_check(ui.painter(), Rect::from_center_size(rect.center(), Vec2::splat(15.0)), checked, enabled, pal);
    resp
}

pub fn switch(ui: &mut Ui, on: bool, pal: &Pal) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(38.0, 21.0), Sense::click());
    let track = Rect::from_center_size(rect.center(), Vec2::new(36.0, 20.0));
    ui.painter()
        .rect_filled(track, Rounding::same(10), if on { pal.accent } else { pal.track });
    let cx = if on { track.right() - 11.0 } else { track.left() + 11.0 };
    ui.painter().circle_filled(
        Pos2::new(cx, track.center().y),
        7.6,
        if on { Color32::WHITE } else { pal.muted },
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub fn pill(ui: &mut Ui, label: &str, pal: &Pal) {
    let galley = ui.painter().layout_no_wrap(label.to_string(), theme::font(9.5), pal.link);
    let size = galley.size() + Vec2::new(12.0, 5.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter().rect_filled(rect, Rounding::same(4), pal.accent_soft);
    ui.painter().galley(rect.min + Vec2::new(6.0, 2.5), galley, pal.link);
}

pub fn progress(ui: &mut Ui, frac: f32, pal: &Pal) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 3.0), Sense::hover());
    ui.painter().rect_filled(rect, Rounding::same(2), pal.track);
    let w = (rect.width() * frac.clamp(0.0, 1.0)).max(0.0);
    if w > 1.0 {
        ui.painter().rect_filled(
            Rect::from_min_size(rect.min, Vec2::new(w, rect.height())),
            Rounding::same(2),
            pal.accent,
        );
    }
}

pub fn vbar(painter: &egui::Painter, rect: Rect, frac: f32, color: Color32, track: Color32) {
    painter.rect_filled(rect, Rounding::same(2), track);
    let h = rect.height() * frac.clamp(0.02, 1.0);
    let r = Rect::from_min_max(
        Pos2::new(rect.left(), rect.bottom() - h),
        rect.right_bottom(),
    );
    painter.rect_filled(r, Rounding::same(2), color);
}

pub fn tile(p: &Pal) -> egui::Frame {
    egui::Frame::none()
        .fill(p.card)
        .stroke(Stroke::new(1.0, p.card_border))
        .rounding(Rounding::same(8))
        .inner_margin(egui::Margin::same(11))
}
