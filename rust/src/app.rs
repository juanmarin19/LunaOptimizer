use crate::core::settings::{self, Settings};
use crate::theme::{self, Pal};
use crate::tray;
use crate::ui::{self, Icon};
use crate::views;
use egui::{Align, Align2, Id, Layout, Pos2, Rect, Sense, Stroke, UiBuilder, Vec2};
use std::sync::atomic::Ordering;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Nav {
    Home,
    Procs,
    Clean,
    Storage,
    Apps,
    Settings,
}

pub struct App {
    pub settings: Settings,
    pub nav: Nav,
    pub status: String,
    pub home: views::home::HomeState,
    pub clean: views::clean::CleanState,
    pub procs: views::processes::ProcState,
    pub storage: views::storage::StorageState,
    pub apps: views::apps::AppsState,
    pub started: f64,
    pub closing: bool,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, settings: Settings, tab: Option<String>) -> Self {
        let initial = match tab.as_deref() {
            Some("procs") => Nav::Procs,
            Some("clean") => Nav::Clean,
            Some("storage") => Nav::Storage,
            Some("apps") => Nav::Apps,
            Some("settings") => Nav::Settings,
            _ => Nav::Home,
        };
        theme::install(&cc.egui_ctx);
        theme::apply_visuals(&cc.egui_ctx, if settings.light { &theme::LIGHT } else { &theme::DARK });
        tray::spawn(cc.egui_ctx.clone());
        tray::window_cosmetics();
        let mut app = App {
            nav: initial,
            status: "Listo.".into(),
            home: views::home::HomeState::new(),
            clean: views::clean::CleanState::new(),
            procs: views::processes::ProcState::new(settings.show_all_procs),
            storage: views::storage::StorageState::new(),
            apps: views::apps::AppsState::new(),
            settings,
            started: 0.0,
            closing: false,
        };
        match app.nav {
            Nav::Clean => app.clean.on_show(),
            Nav::Procs => app.procs.on_show(),
            Nav::Apps => app.apps.on_show(),
            Nav::Storage => app.storage.refresh(),
            _ => {}
        }
        app
    }

    fn pal(&self) -> Pal {
        if self.settings.light {
            theme::LIGHT
        } else {
            theme::DARK
        }
    }

    fn set_status(&mut self, s: impl Into<String>) {
        self.status = s.into();
    }

    fn handle_viewport(&mut self, ctx: &egui::Context) {
        if tray::SHOW.swap(false, Ordering::Relaxed) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        }
        if tray::BOOST.swap(false, Ordering::Relaxed) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
            self.nav = Nav::Home;
            self.home.start_boost();
            self.set_status("Optimizando la memoria…");
        }
        if tray::QUIT.swap(false, Ordering::Relaxed) {
            self.closing = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        if ctx.input(|i| i.viewport().close_requested()) {
            if self.closing || !self.settings.close_to_tray {
                tray::remove_icon();
            } else {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
            }
        }
    }

    fn titlebar(&mut self, ui: &mut egui::Ui, p: &Pal, full: Rect, ctx: &egui::Context) {
        let tb = Rect::from_min_size(full.min, Vec2::new(full.width(), 38.0));
        let drag = Rect::from_min_max(tb.min, Pos2::new(tb.right() - 124.0, tb.bottom()));
        let resp = ui.interact(drag, Id::new("tb_drag"), Sense::click_and_drag());
        if resp.drag_started() {
            ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }

        let ico = Rect::from_min_size(Pos2::new(11.0, 11.0), Vec2::splat(16.0));
        ui.painter().rect_filled(ico, 3.0, p.accent);
        crate::ui::icon(ui.painter(), ico.shrink(2.5), Icon::Sparkle, egui::Color32::WHITE, 1.7);
        ui.painter().text(
            Pos2::new(33.0, 19.5),
            Align2::LEFT_CENTER,
            "LunaOptimizer",
            theme::semi(11.5),
            p.text,
        );

        // Botones de ventana
        let mut x = tb.right();
        let size = Vec2::new(40.0, 38.0);
        for (id, icon_kind, action) in [
            (Id::new("tb_close"), Icon::Close, 2u8),
            (Id::new("tb_min"), Icon::Minus, 1),
            (
                Id::new("tb_theme"),
                if self.settings.light { Icon::Sun } else { Icon::Moon },
                0,
            ),
        ] {
            x -= size.x;
            let r = Rect::from_min_size(Pos2::new(x, tb.top()), size);
            let b = ui.interact(r, id, Sense::click());
            if b.hovered() {
                let hover_color = if action == 2 {
                    egui::Color32::from_rgb(0xC4, 0x2B, 0x1C)
                } else {
                    p.hover
                };
                ui.painter().rect_filled(r, 0.0, hover_color);
            }
            let col = if b.hovered() && action == 2 {
                egui::Color32::WHITE
            } else if b.hovered() {
                p.text
            } else {
                p.sub
            };
            let ir = Rect::from_center_size(r.center(), Vec2::splat(12.0));
            ui::icon(ui.painter(), ir, icon_kind, col, 1.5);
            if b.clicked() {
                match action {
                    0 => {
                        self.settings.light = !self.settings.light;
                        settings::save(&self.settings);
                        theme::apply_visuals(ctx, &self.pal());
                    }
                    1 => ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true)),
                    _ => {
                        if self.settings.close_to_tray {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
                        } else {
                            self.closing = true;
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                    }
                }
            }
        }
    }

    fn rail(&mut self, ui: &mut egui::Ui, p: &Pal, full: Rect) {
        let rail = Rect::from_min_max(Pos2::new(0.0, 38.0), Pos2::new(76.0, full.bottom()));
        ui.painter().rect_filled(rail, 0.0, p.rail);
        ui.painter().line_segment(
            [Pos2::new(76.0, 38.0), Pos2::new(76.0, full.bottom())],
            Stroke::new(1.0, p.rail_border),
        );

        let items = [
            (Nav::Home, Icon::Home, "Inicio"),
            (Nav::Procs, Icon::List, "Procesos"),
            (Nav::Clean, Icon::Sparkle, "Limpieza"),
            (Nav::Storage, Icon::Pie, "Almacén"),
            (Nav::Apps, Icon::Grid, "Aplicaciones"),
        ];

        let mut y = 38.0 + 6.0;
        for (nav, ico, label) in items {
            self.rail_item(ui, p, nav, ico, label, y);
            y += 56.0;
        }
        // Ajustes abajo
        let bottom_y = full.bottom() - 58.0;
        self.rail_item(ui, p, Nav::Settings, Icon::Gear, "Ajustes", bottom_y);
    }

    fn rail_item(&mut self, ui: &mut egui::Ui, p: &Pal, nav: Nav, ico: Icon, label: &str, y: f32) {
        let r = Rect::from_min_size(Pos2::new(0.0, y), Vec2::new(76.0, 52.0));
        let resp = ui.interact(r, Id::new(("rail", label)), Sense::click());
        let active = self.nav == nav;
        let pill = Rect::from_min_max(Pos2::new(7.0, y + 3.0), Pos2::new(69.0, y + 49.0));
        if active {
            ui.painter().rect_filled(pill, 8.0, p.hover2);
            ui.painter().rect_filled(
                Rect::from_min_max(Pos2::new(0.0, y + 14.0), Pos2::new(3.0, y + 38.0)),
                2.0,
                p.accent,
            );
        } else if resp.hovered() {
            ui.painter().rect_filled(pill, 8.0, p.hover);
        }
        let col = if active {
            p.link
        } else if resp.hovered() {
            p.text
        } else {
            p.sub
        };
        let ir = Rect::from_center_size(Pos2::new(38.0, y + 19.0), Vec2::splat(19.0));
        ui::icon(ui.painter(), ir, ico, col, 1.6);
        ui.painter().text(
            Pos2::new(38.0, y + 38.0),
            Align2::CENTER_CENTER,
            label,
            theme::font(9.5),
            col,
        );
        if resp.clicked() {
            self.nav = nav;
            if nav == Nav::Clean {
                self.clean.on_show();
            }
            if nav == Nav::Procs {
                self.procs.on_show();
            }
            if nav == Nav::Storage {
                self.storage.refresh();
            }
            if nav == Nav::Apps {
                self.apps.on_show();
            }
        }
        resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    }

    fn status_bar(&self, ui: &mut egui::Ui, p: &Pal, full: Rect) {
        let r = Rect::from_min_max(
            Pos2::new(76.0, full.bottom() - 24.0),
            Pos2::new(full.right(), full.bottom()),
        );
        ui.painter().rect_filled(r, 0.0, p.window_bot);
        ui.painter().text(
            Pos2::new(88.0, r.center().y),
            Align2::LEFT_CENTER,
            &self.status,
            theme::font(10.0),
            p.muted,
        );
        ui.painter().text(
            Pos2::new(full.right() - 12.0, r.center().y),
            Align2::RIGHT_CENTER,
            format!("v{} · Rust", env!("CARGO_PKG_VERSION")),
            theme::font(9.5),
            p.muted,
        );
    }
}

impl eframe::App for App {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0, 0.0, 0.0, 0.0]
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.handle_viewport(ctx);
        let p = self.pal();
        let t = ctx.input(|i| i.time);
        self.started = if self.started == 0.0 { t } else { self.started };

        // Poll de trabajo en segundo plano.
        self.home.poll();
        self.clean.poll();
        self.procs.poll();
        self.apps.poll();

        if self.home.boosting || self.clean.phase_busy() || self.procs.closing.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(60));
        }

        egui::CentralPanel::default()
            .frame(egui::Frame::none())
            .show(ctx, |ui| {
                let full = ui.max_rect();
                ui::gradient(ui.painter(), full, p.window_top, p.window_bot);
                self.titlebar(ui, &p, full, ctx);
                self.rail(ui, &p, full);

                let content = Rect::from_min_max(
                    Pos2::new(76.0, 38.0),
                    Pos2::new(full.right(), full.bottom() - 24.0),
                );
                let inner = content.shrink2(Vec2::new(12.0, 10.0));
                let width = inner.width() - 8.0;
                let mut cui = ui.new_child(
                    UiBuilder::new()
                        .max_rect(inner)
                        .layout(Layout::top_down(Align::Min)),
                );
                egui::ScrollArea::vertical()
                    .id_salt("main_scroll")
                    .auto_shrink([false, false])
                    .show(&mut cui, |ui| {
                        ui.set_width(width);
                        match self.nav {
                            Nav::Home => {
                                views::home::show(ui, &p, &mut self.home, &mut self.nav, &mut self.status)
                            }
                            Nav::Procs => views::processes::show(ui, &p, &mut self.procs, &mut self.status),
                            Nav::Clean => {
                                views::clean::show(ui, &p, &mut self.clean, &mut self.status, ctx)
                            }
                            Nav::Storage => views::storage::show(ui, &p, &mut self.storage),
                            Nav::Apps => views::apps::show(ui, &p, &mut self.apps, &mut self.status),
                            Nav::Settings => {
                                views::settings::show(ui, &p, &mut self.settings, ctx)
                            }
                        }
                    });

                self.status_bar(ui, &p, full);
            });
    }
}
