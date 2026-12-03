use crate::core::clean::{self, Cat, Sub};
use crate::core::fmt_bytes;
use crate::theme::{self, Pal};
use crate::ui::{self, Icon};
use egui::{Align, Align2, Id, Layout, Pos2, Rect, Rounding, Sense, Stroke, UiBuilder, Vec2};
use std::sync::atomic::Ordering;
use std::sync::mpsc::Receiver;
use std::sync::Arc;
use crate::ui::RectStrokeExt;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Idle,
    Scanning,
    Scanned,
    Cleaning,
    Done,
}

pub struct CleanState {
    pub cats: Vec<Cat>,
    pub phase: Phase,
    pub total: u64,
    pub files: usize,
    pub scan_ms: u128,
    pub result: Option<clean::CleanResult>,
    pub prog: Arc<clean::Progress>,
    pub rx: Option<Receiver<clean::Scan>>,
    pub rx_clean: Option<Receiver<clean::CleanResult>>,
    pub confirm: bool,
    pub flash: Option<u64>,
}

impl CleanState {
    pub fn new() -> Self {
        CleanState {
            cats: Vec::new(),
            phase: Phase::Idle,
            total: 0,
            files: 0,
            scan_ms: 0,
            result: None,
            prog: Arc::new(clean::Progress::default()),
            rx: None,
            rx_clean: None,
            confirm: false,
            flash: None,
        }
    }

    pub fn on_show(&mut self) {
        if matches!(self.phase, Phase::Idle | Phase::Done) {
            self.start_scan();
        }
    }

    pub fn phase_busy(&self) -> bool {
        matches!(self.phase, Phase::Scanning | Phase::Cleaning)
    }

    pub fn start_scan(&mut self) {
        if self.phase == Phase::Scanning {
            return;
        }
        self.phase = Phase::Scanning;
        self.cats.clear();
        self.total = 0;
        self.files = 0;
        self.result = None;
        self.flash = None;
        self.confirm = false;
        self.prog = Arc::new(clean::Progress::default());
        let prog = self.prog.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        self.rx = Some(rx);
        std::thread::spawn(move || {
            let scan = clean::scan(prog);
            let _ = tx.send(scan);
        });
    }

    fn start_clean(&mut self) {
        let (jobs, recycle, recycle_bytes) = clean::selected_jobs(&self.cats);
        self.phase = Phase::Cleaning;
        self.confirm = false;
        self.prog = Arc::new(clean::Progress::default());
        let prog = self.prog.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        self.rx_clean = Some(rx);
        std::thread::spawn(move || {
            let r = clean::clean_jobs(jobs, recycle, recycle_bytes, prog);
            let _ = tx.send(r);
        });
    }

    pub fn poll(&mut self) {
        if self.phase == Phase::Scanning {
            let mut got = None;
            if let Some(rx) = &self.rx {
                if let Ok(s) = rx.try_recv() {
                    got = Some(s);
                }
            }
            if let Some(s) = got {
                self.cats = s.cats;
                self.total = s.total;
                self.files = s.files;
                self.scan_ms = s.ms;
                self.phase = Phase::Scanned;
                self.rx = None;
            }
        }
        if self.phase == Phase::Cleaning {
            let mut got = None;
            if let Some(rx) = &self.rx_clean {
                if let Ok(r) = rx.try_recv() {
                    got = Some(r);
                }
            }
            if let Some(r) = got {
                self.phase = Phase::Done;
                self.flash = Some(r.bytes);
                self.result = Some(r);
                self.rx_clean = None;
                for c in &mut self.cats {
                    for i in &mut c.items {
                        i.bytes = 0;
                        i.files.clear();
                        i.enabled = false;
                    }
                    for s in &mut c.subs {
                        for i in &mut s.items {
                            i.bytes = 0;
                            i.files.clear();
                            i.enabled = false;
                        }
                    }
                }
                self.total = 0;
            }
        }
    }
}

fn cat_bytes(c: &Cat) -> (u64, u64) {
    let mut total = 0;
    let mut sel = 0;
    for i in &c.items {
        total += i.bytes;
        if c.enabled && i.enabled {
            sel += i.bytes;
        }
    }
    for s in &c.subs {
        for i in &s.items {
            total += i.bytes;
            if c.enabled && s.enabled && i.enabled {
                sel += i.bytes;
            }
        }
    }
    (total, sel)
}

fn sub_bytes(s: &Sub, cat_on: bool) -> (u64, u64) {
    let mut total = 0;
    let mut sel = 0;
    for i in &s.items {
        total += i.bytes;
        if cat_on && s.enabled && i.enabled {
            sel += i.bytes;
        }
    }
    (total, sel)
}

#[derive(Clone, Copy)]
enum Row {
    Cat(usize),
    Sub(usize, usize),
    Item(usize, Option<usize>, usize),
}

enum Act {
    CatOn(usize, bool),
    CatOpen(usize, bool),
    SubOn(usize, usize, bool),
    SubOpen(usize, usize, bool),
    ItemOn(usize, Option<usize>, usize, bool),
}

fn row_height(r: Row) -> f32 {
    match r {
        Row::Cat(_) => 34.0,
        Row::Sub(_, _) => 30.0,
        Row::Item(_, _, _) => 27.0,
    }
}

pub fn show(ui: &mut egui::Ui, p: &Pal, st: &mut CleanState, status: &mut String, ctx: &egui::Context) {
    let w = ui.available_width();
    ui::strong(ui, "Limpieza profunda", 15.5, p.text);
    ui.add_space(3.0);
    ui::text(ui, "Cachés de aplicaciones, temporales y restos del sistema.", 10.5, p.sub);
    ui.add_space(11.0);

    let (sel_bytes, sel_files) = clean::totals(&st.cats);
    let done = st.prog.done.load(Ordering::Relaxed) as f32;
    let total_jobs = st.prog.total.load(Ordering::Relaxed).max(1) as f32;
    let frac = (done / total_jobs).clamp(0.0, 1.0);

    // ---------------- tarjeta resumen ----------------
    let (card, _) = ui.allocate_exact_size(Vec2::new(w, 80.0), Sense::hover());
    ui.painter().rect_filled(card, Rounding::same(9), p.card);
    ui.painter().rstroke(card, Rounding::same(9), Stroke::new(1.0, p.card_border));

    let tile = Rect::from_min_size(Pos2::new(card.left() + 12.0, card.top() + 12.0), Vec2::splat(56.0));
    ui.painter().rect_filled(tile, Rounding::same(10), p.accent);
    ui.painter().rect_filled(
        Rect::from_min_size(tile.min + Vec2::new(0.0, 0.0), Vec2::new(56.0, 26.0)),
        Rounding { nw: 10, ne: 10, sw: 0, se: 0 },
        egui::Color32::from_rgba_unmultiplied(255, 255, 255, 18),
    );
    ui::icon(ui.painter(), Rect::from_center_size(tile.center(), Vec2::splat(26.0)), Icon::Trash, egui::Color32::WHITE, 1.7);

    let head = match st.phase {
        Phase::Scanning => "Analizando el equipo…".to_string(),
        Phase::Scanned => format!("{} detectados", fmt_bytes(st.total)),
        Phase::Cleaning => "Limpiando el equipo…".to_string(),
        Phase::Done => format!(
            "Se liberaron {}",
            fmt_bytes(st.result.as_ref().map(|r| r.bytes).unwrap_or(0))
        ),
        Phase::Idle => "Limpieza profunda".to_string(),
    };
    let max_head = ((card.width() - 80.0 - 116.0) / 7.0).max(12.0) as usize;
    ui.painter().text(
        Pos2::new(card.left() + 80.0, card.top() + 27.0),
        Align2::LEFT_CENTER,
        truncate(&head, max_head),
        theme::semi(13.5),
        p.text,
    );

    let sub = match st.phase {
        Phase::Scanning => {
            let mb = st.prog.bytes.load(Ordering::Relaxed);
            format!("Buscando… {} · {:.0}%", fmt_bytes(mb), frac * 100.0)
        }
        Phase::Scanned => format!("Seleccionado: {}", fmt_bytes(sel_bytes)),
        Phase::Cleaning => "Eliminando los elementos marcados…".to_string(),
        Phase::Done => format!(
            "{} archivos eliminados",
            st.result.as_ref().map(|r| r.files).unwrap_or(0)
        ),
        Phase::Idle => "Sin analizar".to_string(),
    };
    let max_sub = ((card.width() - 80.0 - 116.0) / 5.8).max(12.0) as usize;
    ui.painter().text(
        Pos2::new(card.left() + 80.0, card.top() + 47.0),
        Align2::LEFT_CENTER,
        truncate(&sub, max_sub),
        theme::font(11.0),
        p.link,
    );

    // Barra de progreso fina debajo del subtitulo
    if st.phase_busy() {
        let bar = Rect::from_min_size(
            Pos2::new(card.left() + 80.0, card.top() + 58.0),
            Vec2::new(card.width() - 80.0 - 118.0, 3.0),
        );
        ui.painter().rect_filled(bar, Rounding::same(2), p.track);
        let filled = Rect::from_min_size(bar.min, Vec2::new(bar.width() * frac.max(0.05), 3.0));
        ui.painter().rect_filled(filled, Rounding::same(2), p.accent);
    }

    // Boton de accion
    let bw = 96.0;
    let btn = Rect::from_min_size(
        Pos2::new(card.right() - 12.0 - bw, card.center().y - 16.0),
        Vec2::new(bw, 32.0),
    );
    let (label, enabled) = match st.phase {
        Phase::Scanning => ("Cancelar", true),
        Phase::Cleaning => ("Cancelando…", false),
        Phase::Scanned => {
            if sel_bytes > 0 {
                ("Continuar", true)
            } else {
                ("Nada marcado", false)
            }
        }
        Phase::Done => ("Analizar otra vez", true),
        Phase::Idle => ("Analizar", true),
    };
    let bresp = ui.interact(btn, Id::new("clean_action"), Sense::click());
    let hovered = bresp.hovered() && enabled;
    ui.painter().rect_filled(
        btn,
        Rounding::same(6),
        if !enabled {
            p.track
        } else if hovered {
            p.cta_hover
        } else {
            p.cta
        },
    );
    ui.painter().text(
        btn.center(),
        Align2::CENTER_CENTER,
        label,
        theme::semi(11.5),
        if enabled { p.on_cta } else { p.disabled },
    );
    if bresp.clicked() && enabled {
        match st.phase {
            Phase::Scanning => {
                st.prog.cancel.store(true, Ordering::Relaxed);
                st.phase = Phase::Idle;
                st.cats.clear();
                *status = "Analisis cancelado.".into();
            }
            Phase::Scanned => st.confirm = true,
            _ => {
                st.start_scan();
                *status = "Analizando el equipo…".into();
            }
        }
    }

    ui.add_space(9.0);

    // ---------------- arbol ----------------
    let mut rows: Vec<Row> = Vec::new();
    for (ci, c) in st.cats.iter().enumerate() {
        let (total, _) = cat_bytes(c);
        if total == 0 && c.items.is_empty() && c.subs.iter().all(|s| s.items.is_empty()) {
            continue;
        }
        rows.push(Row::Cat(ci));
        if !c.open {
            continue;
        }
        for (si, s) in c.subs.iter().enumerate() {
            if s.items.is_empty() {
                continue;
            }
            rows.push(Row::Sub(ci, si));
            if s.open {
                for ii in 0..s.items.len() {
                    rows.push(Row::Item(ci, Some(si), ii));
                }
            }
        }
        for ii in 0..c.items.len() {
            rows.push(Row::Item(ci, None, ii));
        }
    }

    let mut heights: Vec<f32> = rows.iter().map(|r| row_height(*r)).collect();
    let mut total_h: f32 = heights.iter().sum::<f32>() + 10.0;
    if total_h < 40.0 {
        total_h = 40.0;
    }
    heights.clear();

    let (tree, _) = ui.allocate_exact_size(Vec2::new(w, total_h), Sense::hover());
    ui.painter().rect_filled(tree, Rounding::same(9), p.card);
    ui.painter().rstroke(tree, Rounding::same(9), Stroke::new(1.0, p.card_border));

    if st.phase == Phase::Scanning && rows.is_empty() {
        ui.painter().text(
            tree.center(),
            Align2::CENTER_CENTER,
            "Buscando caches y temporales…",
            theme::font(11.0),
            p.muted,
        );
    }

    let inner = tree.shrink2(Vec2::new(8.0, 5.0));
    let mut acts: Vec<Act> = Vec::new();
    {
        let mut cui = ui.new_child(
            UiBuilder::new()
                .max_rect(inner)
                .layout(Layout::top_down(Align::Min)),
        );
        let cats = &st.cats;
        for (ri, row) in rows.iter().enumerate() {
            let h = row_height(*row);
            let (rect, resp) = cui.allocate_exact_size(Vec2::new(inner.width(), h), Sense::click());
            let hovered = resp.hovered();
            if hovered {
                cui.painter().rect_filled(rect, Rounding::same(5), p.hover);
            }
            match *row {
                Row::Cat(ci) => {
                    let c = &cats[ci];
                    let (total, sel) = cat_bytes(c);
                    let chk = Rect::from_center_size(Pos2::new(rect.left() + 8.0, rect.center().y), Vec2::splat(15.0));
                    let cresp = cui.interact(chk, Id::new(("chk_c", ci)), Sense::click());
                    ui::paint_check(cui.painter(), chk, c.enabled, true, p);
                    let name_x = rect.left() + 22.0;
                    cui.painter().text(
                        Pos2::new(name_x, rect.center().y),
                        Align2::LEFT_CENTER,
                        &c.name,
                        theme::semi(12.5),
                        if c.enabled { p.text } else { p.muted },
                    );
                    let label = if total == 0 {
                        String::new()
                    } else if c.enabled {
                        format!("{}/{}", fmt_bytes(sel), fmt_bytes(total))
                    } else {
                        fmt_bytes(total)
                    };
                    if !label.is_empty() {
                        cui.painter().text(
                            Pos2::new(rect.right() - 18.0, rect.center().y),
                            Align2::RIGHT_CENTER,
                            label,
                            theme::font(10.0),
                            if c.enabled { p.link } else { p.muted },
                        );
                    }
                    let ir = Rect::from_center_size(Pos2::new(rect.right() - 7.0, rect.center().y), Vec2::splat(9.0));
                    ui::icon(
                        cui.painter(),
                        ir,
                        if c.open { Icon::ChevronDown } else { Icon::ChevronRight },
                        p.sub,
                        1.6,
                    );
                    if cresp.clicked() {
                        acts.push(Act::CatOn(ci, !c.enabled));
                    } else if resp.clicked() {
                        acts.push(Act::CatOpen(ci, !c.open));
                    }
                }
                Row::Sub(ci, si) => {
                    let c = &cats[ci];
                    let s = &c.subs[si];
                    let (total, sel) = sub_bytes(s, c.enabled);
                    let chk = Rect::from_center_size(Pos2::new(rect.left() + 28.0, rect.center().y), Vec2::splat(15.0));
                    let cresp = cui.interact(chk, Id::new(("chk_s", ci, si)), Sense::click());
                    let on = c.enabled && s.enabled;
                    ui::paint_check(cui.painter(), chk, on, c.enabled, p);
                    cui.painter().text(
                        Pos2::new(rect.left() + 42.0, rect.center().y),
                        Align2::LEFT_CENTER,
                        &s.name,
                        theme::font(12.0),
                        if on { p.text } else { p.muted },
                    );
                    let label = if total == 0 {
                        String::new()
                    } else if sel != total {
                        format!("{}/{}", fmt_bytes(sel), fmt_bytes(total))
                    } else {
                        fmt_bytes(total)
                    };
                    cui.painter().text(
                        Pos2::new(rect.right() - 18.0, rect.center().y),
                        Align2::RIGHT_CENTER,
                        label,
                        theme::font(10.0),
                        if sel > 0 { p.sub } else { p.muted },
                    );
                    let ir = Rect::from_center_size(Pos2::new(rect.right() - 7.0, rect.center().y), Vec2::splat(9.0));
                    ui::icon(
                        cui.painter(),
                        ir,
                        if s.open { Icon::ChevronDown } else { Icon::ChevronRight },
                        p.sub,
                        1.6,
                    );
                    if cresp.clicked() {
                        acts.push(Act::SubOn(ci, si, !s.enabled));
                    } else if resp.clicked() {
                        acts.push(Act::SubOpen(ci, si, !s.open));
                    }
                }
                Row::Item(ci, si, ii) => {
                    let c = &cats[ci];
                    let (it, parent_on) = match si {
                        Some(si) => (&c.subs[si].items[ii], c.enabled && c.subs[si].enabled),
                        None => (&c.items[ii], c.enabled),
                    };
                    let chk = Rect::from_center_size(Pos2::new(rect.left() + 48.0, rect.center().y), Vec2::splat(15.0));
                    let cresp = cui.interact(chk, Id::new(("chk_i", ci, si, ii)), Sense::click());
                    let on = parent_on && it.enabled;
                    ui::paint_check(cui.painter(), chk, on, parent_on, p);
                    let ir = Rect::from_center_size(Pos2::new(rect.left() + 66.0, rect.center().y), Vec2::splat(13.0));
                    ui::icon(cui.painter(), ir, item_icon(it.ico), if on { p.sub } else { p.muted }, 1.5);
                    let max_chars = ((rect.width() - 78.0 - 74.0) / 5.7).max(8.0) as usize;
                    let name = truncate(&it.name, max_chars);
                    cui.painter().text(
                        Pos2::new(rect.left() + 78.0, rect.center().y),
                        Align2::LEFT_CENTER,
                        &name,
                        theme::font(11.5),
                        if on { p.text } else { p.muted },
                    );
                    cui.painter().text(
                        Pos2::new(rect.right() - 8.0, rect.center().y),
                        Align2::RIGHT_CENTER,
                        if it.recycle { String::new() } else { fmt_bytes(it.bytes) },
                        theme::font(10.0),
                        if on { p.sub } else { p.muted },
                    );
                    if cresp.clicked() {
                        acts.push(Act::ItemOn(ci, si, ii, !it.enabled));
                    }
                }
            }
            // Separador entre categorias
            if matches!(*row, Row::Cat(_)) && ri + 1 < rows.len() {
                let y = rect.bottom();
                cui.painter().line_segment(
                    [Pos2::new(rect.left() + 4.0, y), Pos2::new(rect.right() - 4.0, y)],
                    Stroke::new(1.0, p.border_soft),
                );
            }
        }
    }

    for a in acts {
        match a {
            Act::CatOn(ci, v) => {
                let c = &mut st.cats[ci];
                c.enabled = v;
                for s in &mut c.subs {
                    s.enabled = v;
                    for i in &mut s.items {
                        i.enabled = v;
                    }
                }
                for i in &mut c.items {
                    i.enabled = v;
                }
            }
            Act::CatOpen(ci, v) => st.cats[ci].open = v,
            Act::SubOn(ci, si, v) => {
                st.cats[ci].subs[si].enabled = v;
                for i in &mut st.cats[ci].subs[si].items {
                    i.enabled = v;
                }
            }
            Act::SubOpen(ci, si, v) => st.cats[ci].subs[si].open = v,
            Act::ItemOn(ci, si, ii, v) => match si {
                Some(si) => st.cats[ci].subs[si].items[ii].enabled = v,
                None => st.cats[ci].items[ii].enabled = v,
            },
        }
    }

    ui.add_space(8.0);
    let hint = match st.phase {
        Phase::Scanning => "Analizando caches, temporales y papelera…".to_string(),
        Phase::Scanned => {
            if st.total == 0 {
                "No se encontraron elementos para limpiar.".to_string()
            } else {
                format!(
                    "Destilda lo que quieras conservar y pulsa Continuar · {:.1} s",
                    st.scan_ms as f64 / 1000.0
                )
            }
        }
        Phase::Cleaning => "Eliminando archivos (lo que esté en uso se saltea)…".to_string(),
        Phase::Done => format!(
            "Limpieza completada · {} archivos en {} ms",
            st.result.as_ref().map(|r| r.files).unwrap_or(0),
            st.result.as_ref().map(|r| r.ms).unwrap_or(0)
        ),
        Phase::Idle => "".to_string(),
    };
    if !hint.is_empty() {
        ui::text(ui, hint, 10.0, p.muted);
    }

    if st.phase == Phase::Scanned {
        *status = format!("Limpieza: {} detectados.", fmt_bytes(st.total));
    }

    // ---------------- confirmacion ----------------
    if st.confirm {
        if let Some(ok) = confirm(ctx, p, sel_files, sel_bytes) {
            if ok {
                st.start_clean();
                *status = "Limpiando…".into();
            } else {
                st.confirm = false;
            }
        }
    }
}

fn item_icon(ico: clean::Ico) -> Icon {
    match ico {
        clean::Ico::File => Icon::File,
        clean::Ico::Clock => Icon::Clock,
        clean::Ico::Grid => Icon::Grid,
        clean::Ico::Trash => Icon::Trash,
        clean::Ico::Download => Icon::Download,
        clean::Ico::Alert => Icon::Alert,
        clean::Ico::Flame => Icon::Flame,
        clean::Ico::Monitor => Icon::Monitor,
        clean::Ico::Sparkle => Icon::Sparkle,
    }
}

fn confirm(ctx: &egui::Context, p: &Pal, files: usize, bytes: u64) -> Option<bool> {
    let screen = ctx.screen_rect();
    ctx.layer_painter(egui::LayerId::new(
        egui::Order::Foreground,
        Id::new("dim"),
    ))
    .rect_filled(screen, Rounding::same(0), egui::Color32::from_black_alpha(150));

    let mut res = None;
    egui::Area::new(Id::new("confirm_area"))
        .order(egui::Order::Foreground)
        .fixed_pos(screen.center() - Vec2::new(160.0, 80.0))
        .show(ctx, |ui| {
            egui::Frame::none()
                .fill(p.card)
                .stroke(Stroke::new(1.0, p.border))
                .rounding(Rounding::same(10))
                .inner_margin(egui::Margin::same(16))
                .show(ui, |ui| {
                    ui.set_width(320.0);
                    ui::strong(ui, "Confirmar limpieza", 13.5, p.text);
                    ui.add_space(7.0);
                    ui::text(
                        ui,
                        format!(
                            "Se van a eliminar {} archivos ({}). Lo que esté destildado se conserva.",
                            files,
                            fmt_bytes(bytes)
                        ),
                        11.0,
                        p.sub,
                    );
                    ui.add_space(16.0);
                    ui.horizontal(|ui| {
                        if ui::button(ui, "Sí, limpiar", 150.0, p, true, true).clicked() {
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

fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let mut out: String = s.chars().take(max.saturating_sub(1)).collect();
    out.push('…');
    out
}
