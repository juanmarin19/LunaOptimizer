use crate::app::Nav;
use crate::core::{fmt_bytes, fmt_bytes_sp, mem, procs, sysinfo};
use crate::theme::{self, Pal};
use crate::ui::{self, Icon};
use egui::{Align2, Pos2, Rect, Rounding, Sense, Stroke, Vec2};
use std::sync::mpsc::Receiver;
use crate::ui::RectStrokeExt;

pub struct HomeState {
    pub mem: mem::MemStat,
    pub procs: usize,
    pub disk_letter: String,
    pub disk_total: u64,
    pub disk_free: u64,
    pub boosting: bool,
    pub boost_start: f64,
    pub last: Option<mem::Boost>,
    pub rx: Option<Receiver<mem::Boost>>,
    pub last_clean: Option<u64>,
    pub tick: f64,
}

impl HomeState {
    pub fn new() -> Self {
        let mut s = HomeState {
            mem: mem::stat(),
            procs: 0,
            disk_letter: "C".to_string(),
            disk_total: 0,
            disk_free: 0,
            boosting: false,
            boost_start: 0.0,
            last: None,
            rx: None,
            last_clean: None,
            tick: 0.0,
        };
        s.refresh();
        s
    }

    pub fn refresh(&mut self) {
        self.mem = mem::stat();
        self.procs = procs::windows_map().len();
        let drives = sysinfo::drives();
        if let Some(d) = drives.iter().find(|d| d.letter == "C").or_else(|| drives.first()) {
            self.disk_letter = d.letter.clone();
            self.disk_total = d.total;
            self.disk_free = d.free;
        }
    }

    pub fn start_boost(&mut self) {
        if self.boosting {
            return;
        }
        self.boosting = true;
        self.last = None;
        let (tx, rx) = std::sync::mpsc::channel();
        self.rx = Some(rx);
        std::thread::spawn(move || {
            let r = mem::boost();
            let _ = tx.send(r);
        });
    }

    pub fn poll(&mut self) {
        if let Some(rx) = &self.rx {
            if let Ok(r) = rx.try_recv() {
                self.boosting = false;
                self.rx = None;
                self.last = Some(r);
                self.refresh();
            }
        }
    }
}

fn tile(ui: &mut egui::Ui, p: &Pal, w: f32, title: &str, caption: &str, value: &str, frac: Option<f32>, icon: Icon, accent: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 86.0), Sense::click());
    let painter = ui.painter();
    painter.rect_filled(rect, Rounding::same(8), p.card);
    painter.rstroke(rect, Rounding::same(8), Stroke::new(1.0, p.card_border));
    if resp.hovered() {
        painter.rstroke(rect, Rounding::same(8), Stroke::new(1.0, p.border));
    }
    let pad = 11.0;
    painter.text(
        Pos2::new(rect.left() + pad, rect.top() + 14.0),
        Align2::LEFT_CENTER,
        title,
        theme::semi(11.5),
        p.text,
    );
    let ir = Rect::from_center_size(Pos2::new(rect.right() - 18.0, rect.top() + 15.0), Vec2::splat(13.0));
    ui::icon(painter, ir, icon, p.muted, 1.5);
    painter.text(
        Pos2::new(rect.left() + pad, rect.top() + 40.0),
        Align2::LEFT_CENTER,
        caption,
        theme::font(10.0),
        p.sub,
    );
    painter.text(
        Pos2::new(rect.left() + pad, rect.top() + 60.0),
        Align2::LEFT_CENTER,
        value,
        theme::semi(16.0),
        if accent { p.link } else { p.text },
    );
    if let Some(f) = frac {
        let bar = Rect::from_min_size(
            Pos2::new(rect.left() + pad, rect.bottom() - 13.0),
            Vec2::new(rect.width() - pad * 2.0, 3.0),
        );
        painter.rect_filled(bar, Rounding::same(2), p.track);
        let filled = Rect::from_min_size(bar.min, Vec2::new(bar.width() * f.clamp(0.0, 1.0), 3.0));
        painter.rect_filled(filled, Rounding::same(2), p.accent);
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub fn show(ui: &mut egui::Ui, p: &Pal, st: &mut HomeState, nav: &mut Nav, status: &mut String) {
    st.tick = ui.input(|i| i.time);

    // ---- Banner de estado ----
    let w = ui.available_width();
    let (hero, _) = ui.allocate_exact_size(Vec2::new(w, 62.0), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(hero, Rounding::same(8), p.hero_a);
    painter.rstroke(hero, Rounding::same(8), Stroke::new(1.0, p.hero_b));
    // Circulo decorativo (recortado a la tarjeta)
    let clipped = painter.with_clip_rect(hero);
    clipped.circle_filled(
        Pos2::new(hero.right() - 20.0, hero.bottom() + 10.0),
        58.0,
        p.hero_b.linear_multiply(0.8),
    );
    let shield_bg = Rect::from_min_size(Pos2::new(hero.left() + 13.0, hero.top() + 13.0), Vec2::splat(36.0));
    painter.circle_filled(shield_bg.center(), 18.0, p.card);
    ui::icon(painter, Rect::from_center_size(shield_bg.center(), Vec2::splat(18.0)), Icon::Shield, p.link, 1.6);
    painter.text(
        Pos2::new(hero.left() + 60.0, hero.top() + 22.0),
        Align2::LEFT_CENTER,
        "Revisa el estado de tu PC",
        theme::semi(13.0),
        p.text,
    );
    painter.text(
        Pos2::new(hero.left() + 60.0, hero.top() + 40.0),
        Align2::LEFT_CENTER,
        "Memoria, disco y procesos en una sola pantalla.",
        theme::font(10.5),
        p.sub,
    );

    ui.add_space(8.0);

    // ---- Tarjeta de mejora ----
    ui::card(p).show(ui, |ui| {
        ui.horizontal(|ui| {
            let (ir, _) = ui.allocate_exact_size(Vec2::splat(15.0), Sense::hover());
            ui::icon(ui.painter(), ir, Icon::Sparkle, p.accent, 1.7);
            ui.add_space(6.0);
            ui::strong(ui, "Mejora de rendimiento", 13.5, p.text);
        });

        ui.add_space(3.0);
        ui::text(ui, "Libera memoria RAM al instante. No toca tus archivos.", 11.0, p.sub);
        ui.add_space(12.0);

        // Indicador de memoria: barra vertical + porcentaje grande
        ui.horizontal(|ui| {
            let (bar_rect, _) = ui.allocate_exact_size(Vec2::new(4.0, 34.0), Sense::hover());
            ui::vbar(ui.painter(), bar_rect, st.mem.pct / 100.0, p.accent, p.track);
            ui.add_space(10.0);
            ui.vertical(|ui| {
                ui.add_space(1.0);
                ui::strong(ui, format!("{:.0}%", st.mem.pct), 20.0, p.text);
                ui::text(
                    ui,
                    format!(
                        "Uso de memoria · {} de {}",
                        fmt_bytes_sp(st.mem.used_mb * 1024 * 1024),
                        fmt_bytes_sp(st.mem.total_mb * 1024 * 1024)
                    ),
                    10.5,
                    p.sub,
                );
            });
        });

        ui.add_space(12.0);
        let label = if st.boosting { "Optimizando…" } else { "Mejorar" };
        if ui::button(ui, label, 0.0, p, true, !st.boosting).clicked() {
            st.start_boost();
            *status = "Optimizando la memoria…".into();
        }

        if st.boosting {
            ui.add_space(8.0);
            let t = (st.tick * 1.6) % 1.0;
            ui::progress(ui, (0.25 + t * 0.6) as f32, p);
            ui.add_space(6.0);
            ui::text(ui, "Recortando working sets y purgando la lista standby…", 10.5, p.sub);
        }

        if let Some(r) = &st.last {
            ui.add_space(9.0);
            let txt = if r.gained_mb > 0 {
                format!("Se liberaron {}", fmt_bytes_sp(r.gained_mb as u64 * 1024 * 1024))
            } else {
                "La memoria ya estaba optimizada".to_string()
            };
            ui::strong(
                ui,
                txt,
                12.5,
                if r.gained_mb > 0 { p.green } else { p.yellow },
            );
            ui.add_space(2.0);
            ui::text(
                ui,
                format!(
                    "{} procesos recortados · {} ms · RAM en uso {} → {}",
                    r.trimmed,
                    r.ms,
                    fmt_bytes_sp(r.used_before * 1024 * 1024),
                    fmt_bytes_sp(r.used_after * 1024 * 1024)
                ),
                10.0,
                p.muted,
            );
            if !r.priv_ok {
                ui.add_space(2.0);
                ui::text(ui, "Sin privilegios de administrador: solo se libero la RAM de las apps.", 9.5, p.yellow);
            }
            *status = format!("RAM liberada: {}", fmt_bytes_sp(r.gained_mb.max(0) as u64 * 1024 * 1024));
        }
    });

    ui.add_space(8.0);

    // ---- Cuatro tarjetas ----
    let gap = 8.0;
    let tw = (w - gap) / 2.0;
    let disk_pct = if st.disk_total > 0 {
        (st.disk_total - st.disk_free) as f32 / st.disk_total as f32
    } else {
        0.0
    };

    ui.horizontal(|ui| {
        let _ = tile(
            ui,
            p,
            tw,
            "Memoria libre",
            "Disponible ahora",
            &fmt_bytes_sp(st.mem.free_mb * 1024 * 1024),
            Some(st.mem.free_mb as f32 / st.mem.total_mb.max(1) as f32),
            Icon::Monitor,
            true,
        );
        ui.add_space(gap);
        if tile(
            ui,
            p,
            tw,
            "Procesos",
            "Apps abiertas",
            &st.procs.to_string(),
            None,
            Icon::List,
            false,
        )
        .clicked()
        {
            *nav = Nav::Procs;
        }
    });
    ui.add_space(gap);
    ui.horizontal(|ui| {
        let clean_val = st
            .last_clean
            .map(fmt_bytes)
            .unwrap_or_else(|| "—".to_string());
        if tile(
            ui,
            p,
            tw,
            "Limpieza",
            "Ultimo analisis",
            &clean_val,
            None,
            Icon::Sparkle,
            false,
        )
        .clicked()
        {
            *nav = Nav::Clean;
        }
        ui.add_space(gap);
        if tile(
            ui,
            p,
            tw,
            &format!("Disco {}:", st.disk_letter),
            &format!("Libres de {}", fmt_bytes(st.disk_total)),
            &fmt_bytes(st.disk_free),
            Some(disk_pct),
            Icon::Pie,
            false,
        )
        .clicked()
        {
            *nav = Nav::Storage;
        }
    });

    ui.add_space(10.0);
    ui.horizontal(|ui| {
        let (ir, _) = ui.allocate_exact_size(Vec2::splat(13.0), Sense::hover());
        ui::icon(ui.painter(), ir, Icon::Moon, p.muted, 1.4);
        ui.add_space(7.0);
        ui::text(
            ui,
            "Queda en la bandeja del sistema al cerrar. Un clic en el icono lo vuelve a abrir.",
            9.5,
            p.muted,
        );
    });
    ui.add_space(6.0);
}
