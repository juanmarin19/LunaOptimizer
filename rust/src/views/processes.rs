use crate::core::fmt_bytes_sp;
use crate::core::procs::{self, Proc, Sampler};
use crate::theme::{self, Pal};
use crate::ui::{self, Icon};
use egui::{Align2, Id, Pos2, Rect, Rounding, Sense, Stroke, Vec2};
use std::sync::mpsc::Receiver;
use crate::ui::RectStrokeExt;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Sort {
    Ram,
    Cpu,
    Name,
}

pub struct ProcState {
    pub list: Vec<Proc>,
    pub show_all: bool,
    pub sampler: Sampler,
    pub loading: bool,
    pub rx: Option<Receiver<(Vec<Proc>, Sampler)>>,
    pub sort: Sort,
    pub confirm: Option<(u32, String)>,
    pub closing: Option<u32>,
    pub rx_close: Option<Receiver<bool>>,
    pub last_refresh: f64,
    pub msg: Option<String>,
}

impl ProcState {
    pub fn new(show_all: bool) -> Self {
        ProcState {
            list: Vec::new(),
            show_all,
            sampler: Sampler::new(),
            loading: false,
            rx: None,
            sort: Sort::Ram,
            confirm: None,
            closing: None,
            rx_close: None,
            last_refresh: 0.0,
            msg: None,
        }
    }

    pub fn on_show(&mut self) {
        if self.list.is_empty() {
            self.refresh();
        }
    }

    pub fn refresh(&mut self) {
        if self.loading {
            return;
        }
        self.loading = true;
        let sampler = std::mem::replace(&mut self.sampler, Sampler::new());
        let (tx, rx) = std::sync::mpsc::channel();
        self.rx = Some(rx);
        let show_all = self.show_all;
        std::thread::spawn(move || {
            let mut s = sampler;
            let list = s.sample(show_all);
            let _ = tx.send((list, s));
        });
    }

    pub fn poll(&mut self) {
        let mut got = None;
        if let Some(rx) = &self.rx {
            if let Ok(v) = rx.try_recv() {
                got = Some(v);
            }
        }
        if let Some((list, sampler)) = got {
            self.list = list;
            self.sampler = sampler;
            self.loading = false;
            self.rx = None;
            self.sort_list();
        }
        let mut closed = None;
        if let Some(rx) = &self.rx_close {
            if let Ok(ok) = rx.try_recv() {
                closed = Some(ok);
            }
        }
        if let Some(ok) = closed {
            self.closing = None;
            self.rx_close = None;
            self.msg = Some(if ok {
                "Aplicación cerrada.".into()
            } else {
                "No se pudo cerrar: puede ser un proceso protegido.".into()
            });
            self.refresh();
        }
    }

    fn sort_list(&mut self) {
        match self.sort {
            Sort::Ram => self.list.sort_by(|a, b| b.ram_mb.cmp(&a.ram_mb)),
            Sort::Cpu => self.list.sort_by(|a, b| b.cpu.partial_cmp(&a.cpu).unwrap_or(std::cmp::Ordering::Equal)),
            Sort::Name => self.list.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase())),
        }
    }

    fn close(&mut self, pid: u32) {
        if self.closing.is_some() {
            return;
        }
        self.closing = Some(pid);
        let (tx, rx) = std::sync::mpsc::channel();
        self.rx_close = Some(rx);
        std::thread::spawn(move || {
            let ok = procs::close_app(pid);
            let _ = tx.send(ok);
        });
    }
}

pub fn show(ui: &mut egui::Ui, p: &Pal, st: &mut ProcState, status: &mut String) {
    let now = ui.input(|i| i.time);
    if !st.loading && now - st.last_refresh > 2.0 {
        st.last_refresh = now;
        st.refresh();
    }
    if st.loading || st.closing.is_some() {
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(120));
    }

    let w = ui.available_width();
    ui::strong(ui, "Procesos", 15.5, p.text);
    ui.add_space(3.0);
    ui::text(
        ui,
        "Solo se muestran aplicaciones con ventana: cerrar procesos del sistema puede colgar Windows.",
        10.0,
        p.sub,
    );
    ui.add_space(8.0);

    // Filtro y orden
    ui.horizontal(|ui| {
        let mut show_all = st.show_all;
        let resp = ui::checkbox(ui, show_all, true, p);
        if resp.clicked() {
            show_all = !show_all;
            st.show_all = show_all;
            st.list.clear();
            st.refresh();
        }
        ui.add_space(6.0);
        ui::text(ui, "Ver todos los procesos", 10.5, p.sub);
    });
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        for (s, label) in [(Sort::Ram, "RAM"), (Sort::Cpu, "CPU"), (Sort::Name, "Nombre")] {
            let active = st.sort == s;
            let galley = ui.painter().layout_no_wrap(label.to_string(), theme::font(10.0), p.sub);
            let size = galley.size() + Vec2::new(16.0, 6.0);
            let (r, resp) = ui.allocate_exact_size(size, Sense::click());
            ui.painter().rect_filled(
                r,
                Rounding::same(4),
                if active { p.accent_soft } else if resp.hovered() { p.hover } else { egui::Color32::TRANSPARENT },
            );
            ui.painter().galley(r.min + Vec2::new(8.0, 3.0), galley, if active { p.link } else { p.sub });
            if resp.clicked() {
                st.sort = s;
                st.sort_list();
            }
            ui.add_space(4.0);
        }
        let count = st.list.len();
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui::text(ui, format!("{} apps", count), 10.0, p.muted);
        });
    });
    ui.add_space(6.0);

    // Lista
    let rows_h = (st.list.len() as f32 * 34.0).max(60.0) + 10.0;
    let (list_rect, _) = ui.allocate_exact_size(Vec2::new(w, rows_h), Sense::hover());
    ui.painter().rect_filled(list_rect, Rounding::same(9), p.card);
    ui.painter().rstroke(list_rect, Rounding::same(9), Stroke::new(1.0, p.card_border));

    if st.list.is_empty() {
        ui.painter().text(
            list_rect.center(),
            Align2::CENTER_CENTER,
            if st.loading { "Leyendo procesos…" } else { "Sin procesos para mostrar" },
            theme::font(11.0),
            p.muted,
        );
        return;
    }

    let inner = Rect::from_min_max(list_rect.min + Vec2::new(8.0, 5.0), list_rect.max - Vec2::new(8.0, 5.0));
    let mut close_pid: Option<u32> = None;
    {
        let mut cui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(inner)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        for (i, pr) in st.list.iter().enumerate() {
            let (rect, resp) = cui.allocate_exact_size(Vec2::new(inner.width(), 34.0), Sense::click());
            if resp.hovered() {
                cui.painter().rect_filled(rect, Rounding::same(5), p.hover);
            }
            // Icono generico de app
            let ir = Rect::from_center_size(Pos2::new(rect.left() + 12.0, rect.center().y), Vec2::splat(14.0));
            ui::icon(cui.painter(), ir, Icon::Grid, p.sub, 1.4);

            let name_w = rect.width() - 34.0 - 150.0;
            let name = if pr.title.is_empty() {
                pr.name.clone()
            } else {
                format!("{} · {}", pr.name, truncate(&pr.title, (name_w / 5.6) as usize))
            };
            cui.painter().text(
                Pos2::new(rect.left() + 24.0, rect.top() + 12.0),
                Align2::LEFT_CENTER,
                truncate(&name, (name_w / 5.6) as usize),
                theme::font(11.0),
                p.text,
            );
            cui.painter().text(
                Pos2::new(rect.left() + 24.0, rect.top() + 24.0),
                Align2::LEFT_CENTER,
                format!("PID {}", pr.pid),
                theme::font(9.0),
                p.muted,
            );
            cui.painter().text(
                Pos2::new(rect.right() - 118.0, rect.center().y),
                Align2::RIGHT_CENTER,
                fmt_bytes_sp(pr.ram_mb * 1024 * 1024),
                theme::font(10.5),
                p.sub,
            );
            cui.painter().text(
                Pos2::new(rect.right() - 66.0, rect.center().y),
                Align2::RIGHT_CENTER,
                if st.loading && st.last_refresh == 0.0 {
                    "—".to_string()
                } else {
                    format!("{:.0}%", pr.cpu)
                },
                theme::font(10.5),
                if pr.cpu > 15.0 { p.yellow } else { p.sub },
            );

            let btn = Rect::from_min_size(Pos2::new(rect.right() - 56.0, rect.center().y - 11.0), Vec2::new(56.0, 22.0));
            let bresp = cui.interact(btn, Id::new(("close", i, pr.pid)), Sense::click());
            if bresp.hovered() {
                cui.painter().rect_filled(btn, Rounding::same(5), p.hover2);
            }
            cui.painter().text(
                btn.center(),
                Align2::CENTER_CENTER,
                if st.closing == Some(pr.pid) { "Cerrando…" } else { "Cerrar" },
                theme::font(10.0),
                if bresp.hovered() { p.red } else { p.muted },
            );
            if bresp.clicked() {
                close_pid = Some(pr.pid);
            }
        }
    }

    if let Some(pid) = close_pid {
        if let Some(pr) = st.list.iter().find(|x| x.pid == pid) {
            st.confirm = Some((pid, pr.name.clone()));
        }
    }

    if let Some((pid, name)) = st.confirm.clone() {
        if let Some(ok) = confirm(ui.ctx(), p, &name) {
            if ok {
                st.close(pid);
                *status = format!("Cerrando {}…", name);
            }
            st.confirm = None;
        }
    }

    if let Some(m) = st.msg.take() {
        *status = m;
    }
}

fn truncate(s: &str, max: usize) -> String {
    if max < 6 {
        return s.to_string();
    }
    if s.chars().count() <= max {
        return s.to_string();
    }
    let mut out: String = s.chars().take(max.saturating_sub(1)).collect();
    out.push('…');
    out
}

fn confirm(ctx: &egui::Context, p: &Pal, name: &str) -> Option<bool> {
    let screen = ctx.screen_rect();
    ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, Id::new("dim_proc")))
        .rect_filled(screen, Rounding::same(0), egui::Color32::from_black_alpha(150));
    let mut res = None;
    egui::Area::new(Id::new("confirm_proc"))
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
                    ui::strong(ui, "Cerrar aplicación", 13.5, p.text);
                    ui.add_space(7.0);
                    ui::text(
                        ui,
                        format!("Se pedirá a {} que guarde y se cierre. Si no responde, se cerrará a la fuerza.", name),
                        11.0,
                        p.sub,
                    );
                    ui.add_space(16.0);
                    ui.horizontal(|ui| {
                        if ui::button(ui, "Cerrar app", 145.0, p, true, true).clicked() {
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
