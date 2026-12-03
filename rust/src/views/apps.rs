use crate::core::fmt_bytes_sp;
use crate::core::sysinfo::{self, App};
use crate::theme::{self, Pal};
use crate::ui::{self, Icon};
use egui::{Align2, Id, Pos2, Rect, Rounding, Sense, Stroke, Vec2};
use std::sync::mpsc::Receiver;
use crate::ui::RectStrokeExt;

pub struct AppsState {
    pub apps: Vec<App>,
    pub filter: String,
    pub loading: bool,
    pub loaded: bool,
    pub rx: Option<Receiver<Vec<App>>>,
    pub confirm: Option<usize>,
    pub msg: Option<String>,
}

impl AppsState {
    pub fn new() -> Self {
        AppsState {
            apps: Vec::new(),
            filter: String::new(),
            loading: false,
            loaded: false,
            rx: None,
            confirm: None,
            msg: None,
        }
    }

    pub fn on_show(&mut self) {
        if !self.loaded && !self.loading {
            self.load();
        }
    }

    pub fn load(&mut self) {
        self.loading = true;
        let (tx, rx) = std::sync::mpsc::channel();
        self.rx = Some(rx);
        std::thread::spawn(move || {
            let apps = sysinfo::installed_apps();
            let _ = tx.send(apps);
        });
    }

    pub fn poll(&mut self) {
        let mut got = None;
        if let Some(rx) = &self.rx {
            if let Ok(a) = rx.try_recv() {
                got = Some(a);
            }
        }
        if let Some(a) = got {
            self.apps = a;
            self.loading = false;
            self.loaded = true;
            self.rx = None;
        }
    }
}

pub fn show(ui: &mut egui::Ui, p: &Pal, st: &mut AppsState, status: &mut String) {
    let w = ui.available_width();
    ui::strong(ui, "Aplicaciones", 15.5, p.text);
    ui.add_space(3.0);
    ui::text(ui, "Programas instalados. Se desinstalan con su propio desinstalador.", 10.5, p.sub);
    ui.add_space(9.0);

    // Buscador
    let (search, _) = ui.allocate_exact_size(Vec2::new(w, 32.0), Sense::hover());
    ui.painter().rect_filled(search, Rounding::same(6), p.input);
    ui.painter().rstroke(search, Rounding::same(6), Stroke::new(1.0, p.border));
    let ir = Rect::from_center_size(Pos2::new(search.left() + 16.0, search.center().y), Vec2::splat(13.0));
    ui::icon(ui.painter(), ir, Icon::Search, p.muted, 1.5);
    let mut filter = st.filter.clone();
    let resp = ui.put(
        Rect::from_min_max(
            Pos2::new(search.left() + 28.0, search.top() + 6.0),
            Pos2::new(search.right() - 8.0, search.bottom() - 6.0),
        ),
        egui::TextEdit::singleline(&mut filter)
            .desired_width(search.width() - 44.0)
            .frame(false)
            .hint_text("Buscar aplicaciones…")
            .text_color(p.text)
            .font(theme::font(11.0)),
    );
    if resp.changed() {
        st.filter = filter;
    }

    ui.add_space(9.0);

    let f = st.filter.to_lowercase();
    let list: Vec<(usize, &App)> = st
        .apps
        .iter()
        .enumerate()
        .filter(|(_, a)| f.is_empty() || a.name.to_lowercase().contains(&f) || a.publisher.to_lowercase().contains(&f))
        .collect();

    if st.loading && st.apps.is_empty() {
        ui::text(ui, "Leyendo el registro…", 10.5, p.muted);
    }

    let h = (list.len() as f32 * 40.0).max(56.0) + 10.0;
    let (card, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
    ui.painter().rect_filled(card, Rounding::same(9), p.card);
    ui.painter().rstroke(card, Rounding::same(9), Stroke::new(1.0, p.card_border));

    if list.is_empty() {
        ui.painter().text(
            card.center(),
            Align2::CENTER_CENTER,
            if st.loading { "Cargando…" } else { "Sin resultados" },
            theme::font(11.0),
            p.muted,
        );
    }

    let inner = card.shrink2(Vec2::new(8.0, 5.0));
    let mut uninstall_idx: Option<usize> = None;
    {
        let mut cui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(inner)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        for (idx, app) in list.iter() {
            let (rect, resp) = cui.allocate_exact_size(Vec2::new(inner.width(), 40.0), Sense::click());
            if resp.hovered() {
                cui.painter().rect_filled(rect, Rounding::same(5), p.hover);
            }
            let ir = Rect::from_center_size(Pos2::new(rect.left() + 14.0, rect.center().y), Vec2::splat(16.0));
            ui::icon(cui.painter(), ir, Icon::Grid, p.sub, 1.4);
            cui.painter().text(
                Pos2::new(rect.left() + 30.0, rect.top() + 15.0),
                Align2::LEFT_CENTER,
                truncate(&app.name, 44),
                theme::font(11.0),
                p.text,
            );
            let sub = match (app.version.is_empty(), app.publisher.is_empty()) {
                (true, true) => String::new(),
                (false, true) => app.version.clone(),
                (true, false) => app.publisher.clone(),
                (false, false) => format!("{} · {}", app.publisher, app.version),
            };
            if !sub.is_empty() {
                cui.painter().text(
                    Pos2::new(rect.left() + 30.0, rect.top() + 28.0),
                    Align2::LEFT_CENTER,
                    truncate(&sub, 52),
                    theme::font(9.5),
                    p.muted,
                );
            }

            let btn = Rect::from_min_size(Pos2::new(rect.right() - 82.0, rect.center().y - 12.0), Vec2::new(80.0, 24.0));
            let bresp = cui.interact(btn, Id::new(("uninst", idx)), Sense::click());
            if bresp.hovered() {
                cui.painter().rect_filled(btn, Rounding::same(5), p.hover2);
            }
            cui.painter().text(
                btn.center(),
                Align2::CENTER_CENTER,
                "Desinstalar",
                theme::font(9.5),
                if bresp.hovered() { p.red } else { p.muted },
            );
            if bresp.clicked() && !app.uninstall.is_empty() {
                uninstall_idx = Some(*idx);
            }
        }
    }

    if let Some(i) = uninstall_idx {
        st.confirm = Some(i);
    }

    if st.msg.is_some() {
        if let Some(m) = st.msg.take() {
            ui.add_space(6.0);
            ui::text(ui, m, 10.0, p.muted);
        }
    }

    if let Some(i) = st.confirm {
        if let Some(app) = st.apps.get(i).cloned() {
            if let Some(ok) = confirm(ui.ctx(), p, &app.name) {
                if ok {
                    let ok = sysinfo::uninstall(&app);
                    *status = if ok {
                        format!("Abriendo el desinstalador de {}…", app.name)
                    } else {
                        format!("No se encontró el desinstalador de {}.", app.name)
                    };
                }
                st.confirm = None;
            }
        } else {
            st.confirm = None;
        }
    }

    ui.add_space(8.0);
    let count = st.apps.len();
    ui::text(
        ui,
        format!(
            "{} programas · {:.1} KB de registro leído",
            count,
            (count * 40) as f32 / 1024.0
        ),
        9.5,
        p.muted,
    );
    let _ = fmt_bytes_sp;
}

fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let mut out: String = s.chars().take(max.saturating_sub(1)).collect();
    out.push('…');
    out
}

fn confirm(ctx: &egui::Context, p: &Pal, name: &str) -> Option<bool> {
    let screen = ctx.screen_rect();
    ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, Id::new("dim_app")))
        .rect_filled(screen, Rounding::same(0), egui::Color32::from_black_alpha(150));
    let mut res = None;
    egui::Area::new(Id::new("confirm_app"))
        .order(egui::Order::Foreground)
        .fixed_pos(screen.center() - Vec2::new(155.0, 70.0))
        .show(ctx, |ui| {
            egui::Frame::none()
                .fill(p.card)
                .stroke(Stroke::new(1.0, p.border))
                .rounding(Rounding::same(10))
                .inner_margin(egui::Margin::same(16))
                .show(ui, |ui| {
                    ui.set_width(310.0);
                    ui::strong(ui, "Desinstalar aplicación", 13.5, p.text);
                    ui.add_space(7.0);
                    ui::text(
                        ui,
                        format!(
                            "Se abrirá el desinstalador de {}. Seguí sus pasos para completar la desinstalación.",
                            name
                        ),
                        11.0,
                        p.sub,
                    );
                    ui.add_space(16.0);
                    ui.horizontal(|ui| {
                        if ui::button(ui, "Desinstalar", 145.0, p, true, true).clicked() {
                            res = Some(true);
                        }
                        ui.add_space(8.0);
                        if ui::button(ui, "Cancelar", 146.0, p, false, true).clicked() {
                            res = Some(false);
                        }
                    });
                });
        });
    res
}
