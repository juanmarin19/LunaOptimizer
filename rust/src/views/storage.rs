use crate::core::sysinfo::{self, Drive};
use crate::core::{fmt_bytes, fmt_bytes_sp, mem};
use crate::theme::{self, Pal};
use crate::ui::{self, Icon};
use egui::{Align2, Id, Pos2, Rect, Rounding, Sense, Stroke, Vec2};
use crate::ui::RectStrokeExt;

pub struct StorageState {
    pub drives: Vec<Drive>,
    pub msg: Option<String>,
    pub confirm: bool,
}

impl StorageState {
    pub fn new() -> Self {
        StorageState {
            drives: sysinfo::drives(),
            msg: None,
            confirm: false,
        }
    }
    pub fn refresh(&mut self) {
        self.drives = sysinfo::drives();
    }
}

pub fn show(ui: &mut egui::Ui, p: &Pal, st: &mut StorageState) {
    let w = ui.available_width();
    ui::strong(ui, "Almacenamiento", 15.5, p.text);
    ui.add_space(3.0);
    ui::text(ui, "Espacio en disco y papelera de reciclaje.", 10.5, p.sub);
    ui.add_space(10.0);

    for d in st.drives.clone() {
        let (card, _) = ui.allocate_exact_size(Vec2::new(w, 92.0), Sense::hover());
        ui.painter().rect_filled(card, Rounding::same(9), p.card);
        ui.painter().rstroke(card, Rounding::same(9), Stroke::new(1.0, p.card_border));

        let badge = Rect::from_min_size(Pos2::new(card.left() + 12.0, card.top() + 16.0), Vec2::splat(44.0));
        ui.painter().rect_filled(badge, Rounding::same(9), p.accent_soft);
        ui.painter().text(
            badge.center(),
            Align2::CENTER_CENTER,
            format!("{}:", d.letter),
            theme::semi(13.0),
            p.link,
        );
        ui.painter().text(
            Pos2::new(card.left() + 68.0, card.top() + 24.0),
            Align2::LEFT_CENTER,
            format!("Disco local ({}:)", d.letter),
            theme::semi(12.5),
            p.text,
        );
        ui.painter().text(
            Pos2::new(card.left() + 68.0, card.top() + 41.0),
            Align2::LEFT_CENTER,
            format!("{} libres de {}", fmt_bytes(d.free), fmt_bytes(d.total)),
            theme::font(10.5),
            p.sub,
        );
        let bar = Rect::from_min_size(Pos2::new(card.left() + 68.0, card.top() + 56.0), Vec2::new(card.width() - 68.0 - 14.0, 5.0));
        ui.painter().rect_filled(bar, Rounding::same(3), p.track);
        let filled = Rect::from_min_size(bar.min, Vec2::new(bar.width() * d.pct() / 100.0, 5.0));
        ui.painter().rect_filled(filled, Rounding::same(3), if d.pct() > 90.0 { p.red } else { p.accent });
        ui.painter().text(
            Pos2::new(card.left() + 68.0, card.top() + 74.0),
            Align2::LEFT_CENTER,
            format!("{:.0}% usado · {} ocupados", d.pct(), fmt_bytes(d.used())),
            theme::font(9.5),
            p.muted,
        );

        // Abrir en Explorer
        let btn = Rect::from_min_size(Pos2::new(card.right() - 76.0, card.top() + 16.0), Vec2::new(62.0, 26.0));
        let resp = ui.interact(btn, Id::new(("open_drive", d.letter.clone())), Sense::click());
        ui.painter().rect_filled(btn, Rounding::same(5), if resp.hovered() { p.hover2 } else { p.hover });
        ui.painter().text(btn.center(), Align2::CENTER_CENTER, "Abrir", theme::font(10.0), p.text);
        if resp.clicked() {
            sysinfo::reveal(&format!("{}:\\", d.letter));
        }

        ui.add_space(8.0);
    }

    // Papelera
    let (card, _) = ui.allocate_exact_size(Vec2::new(w, 72.0), Sense::hover());
    ui.painter().rect_filled(card, Rounding::same(9), p.card);
    ui.painter().rstroke(card, Rounding::same(9), Stroke::new(1.0, p.card_border));
    let ir = Rect::from_center_size(Pos2::new(card.left() + 30.0, card.center().y), Vec2::splat(20.0));
    ui::icon(ui.painter(), ir, Icon::Trash, p.link, 1.6);
    ui.painter().text(
        Pos2::new(card.left() + 52.0, card.top() + 26.0),
        Align2::LEFT_CENTER,
        "Papelera de reciclaje",
        theme::semi(12.0),
        p.text,
    );
    ui.painter().text(
        Pos2::new(card.left() + 52.0, card.top() + 45.0),
        Align2::LEFT_CENTER,
        "Vaciar la papelera libera espacio al instante.",
        theme::font(10.0),
        p.sub,
    );
    let btn = Rect::from_min_size(Pos2::new(card.right() - 88.0, card.center().y - 14.0), Vec2::new(74.0, 28.0));
    let resp = ui.interact(btn, Id::new("empty_bin"), Sense::click());
    ui.painter().rect_filled(btn, Rounding::same(5), if resp.hovered() { p.hover2 } else { p.hover });
    ui.painter().text(btn.center(), Align2::CENTER_CENTER, "Vaciar", theme::font(10.5), p.text);
    if resp.clicked() {
        st.confirm = true;
    }

    ui.add_space(10.0);
    ui::text(
        ui,
        "Para liberar más espacio, usá Limpieza profunda: analiza caches de aplicaciones y temporales del sistema.",
        9.5,
        p.muted,
    );

    if st.confirm {
        let screen = ui.ctx().screen_rect();
        ui.ctx()
            .layer_painter(egui::LayerId::new(egui::Order::Foreground, Id::new("dim_bin")))
            .rect_filled(screen, Rounding::same(0), egui::Color32::from_black_alpha(150));
        let mut res = None;
        egui::Area::new(Id::new("confirm_bin"))
            .order(egui::Order::Foreground)
            .fixed_pos(screen.center() - Vec2::new(150.0, 60.0))
            .show(ui.ctx(), |ui| {
                egui::Frame::none()
                    .fill(p.card)
                    .stroke(Stroke::new(1.0, p.border))
                    .rounding(Rounding::same(10))
                    .inner_margin(egui::Margin::same(16))
                    .show(ui, |ui| {
                        ui.set_width(300.0);
                        ui::strong(ui, "¿Vaciar la papelera?", 13.5, p.text);
                        ui.add_space(7.0);
                        ui::text(ui, "Los archivos de la papelera se eliminan de forma definitiva.", 11.0, p.sub);
                        ui.add_space(16.0);
                        ui.horizontal(|ui| {
                            if ui::button(ui, "Sí, vaciar", 142.0, p, true, true).clicked() {
                                res = Some(true);
                            }
                            ui.add_space(8.0);
                            if ui::button(ui, "Cancelar", 142.0, p, false, true).clicked() {
                                res = Some(false);
                            }
                        });
                    });
            });
        if let Some(ok) = res {
            if ok {
                mem::empty_recycle_bin();
                st.msg = Some("Papelera vaciada.".into());
            }
            st.confirm = false;
        }
    }

    if let Some(m) = st.msg.take() {
        ui.add_space(6.0);
        ui::text(ui, m, 10.0, p.green);
    }
}
