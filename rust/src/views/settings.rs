use crate::core::settings::{self, Settings};
use crate::theme::{self, Pal};
use crate::ui::{self, Icon};
use egui::{Align2, Pos2, Rect, Rounding, Sense, Stroke, Vec2};
use crate::ui::RectStrokeExt;

fn row(ui: &mut egui::Ui, p: &Pal, title: &str, sub: &str, on: bool) -> (bool, bool) {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 54.0), Sense::hover());
    ui.painter().rect_filled(rect, Rounding::same(8), p.card);
    ui.painter().rstroke(rect, Rounding::same(8), Stroke::new(1.0, p.card_border));
    ui.painter().text(
        Pos2::new(rect.left() + 12.0, rect.top() + 20.0),
        Align2::LEFT_CENTER,
        title,
        theme::font(11.5),
        p.text,
    );
    if !sub.is_empty() {
        ui.painter().text(
            Pos2::new(rect.left() + 12.0, rect.top() + 37.0),
            Align2::LEFT_CENTER,
            sub,
            theme::font(9.5),
            p.muted,
        );
    }
    let sr = Rect::from_center_size(Pos2::new(rect.right() - 30.0, rect.center().y), Vec2::new(38.0, 21.0));
    let resp = ui.interact(sr, egui::Id::new(("switch", title)), Sense::click());
    // Pinta el interruptor
    let track = Rect::from_center_size(sr.center(), Vec2::new(36.0, 20.0));
    ui.painter()
        .rect_filled(track, Rounding::same(10), if on { p.accent } else { p.track });
    let cx = if on { track.right() - 11.0 } else { track.left() + 11.0 };
    ui.painter().circle_filled(
        Pos2::new(cx, track.center().y),
        7.6,
        if on { egui::Color32::WHITE } else { p.muted },
    );
    (resp.clicked(), true)
}

pub fn show(ui: &mut egui::Ui, p: &Pal, s: &mut Settings, ctx: &egui::Context) {
    let mut dirty = false;
    ui::strong(ui, "Ajustes", 15.5, p.text);
    ui.add_space(3.0);
    ui::text(ui, "Preferencias de LunaOptimizer. Se guardan al toque.", 10.5, p.sub);
    ui.add_space(10.0);

    if row(ui, p, "Tema claro", "La ventana sigue el tema que elijas.", s.light).0 {
        s.light = !s.light;
        dirty = true;
        let pal = if s.light { theme::LIGHT } else { theme::DARK };
        theme::apply_visuals(ctx, &pal);
    }
    ui.add_space(7.0);

    if row(
        ui,
        p,
        "Cerrar a la bandeja del sistema",
        "Al cerrar, la app sigue en segundo plano para abrirse al instante.",
        s.close_to_tray,
    )
    .0
    {
        s.close_to_tray = !s.close_to_tray;
        dirty = true;
    }
    ui.add_space(7.0);

    if row(
        ui,
        p,
        "Iniciar con Windows",
        "Arranca minimizada en la bandeja al encender la PC.",
        s.start_with_windows,
    )
    .0
    {
        s.start_with_windows = !s.start_with_windows;
        settings::set_autostart(s.start_with_windows);
        dirty = true;
    }
    ui.add_space(7.0);

    if row(
        ui,
        p,
        "Abrir minimizado",
        "Solo con el arranque automático: no muestra la ventana al iniciar.",
        s.start_minimized,
    )
    .0
    {
        s.start_minimized = !s.start_minimized;
        dirty = true;
    }

    ui.add_space(14.0);
    ui.horizontal(|ui| {
        let (ir, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
        ui::icon(ui.painter(), ir, Icon::Shield, p.muted, 1.4);
        ui.add_space(7.0);
        ui::text(
            ui,
            "Todo se ejecuta en tu PC. Sin telemetría, sin cuentas, sin anuncios.",
            9.5,
            p.muted,
        );
    });

    ui.add_space(12.0);
    let (card, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 64.0), Sense::hover());
    ui.painter().rect_filled(card, Rounding::same(8), p.card);
    ui.painter().rstroke(card, Rounding::same(8), Stroke::new(1.0, p.card_border));
    ui.painter().text(
        Pos2::new(card.left() + 12.0, card.top() + 22.0),
        Align2::LEFT_CENTER,
        "LunaOptimizer 3.0 · Rust",
        theme::semi(11.0),
        p.text,
    );
    ui.painter().text(
        Pos2::new(card.left() + 12.0, card.top() + 42.0),
        Align2::LEFT_CENTER,
        "Motor de limpieza: Winapp2.ini (CC-BY-SA-4.0) · Interfaz inspirada en PC Manager · MIT",
        theme::font(9.0),
        p.muted,
    );

    if dirty {
        settings::save(s);
    }
}
