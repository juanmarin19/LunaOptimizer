use egui::{Color32, Context, FontData, FontDefinitions, FontFamily, FontId};

#[derive(Clone, Copy)]
pub struct Pal {
    pub window_top: Color32,
    pub window_bot: Color32,
    pub rail: Color32,
    pub rail_border: Color32,
    pub card: Color32,
    pub card_border: Color32,
    pub border: Color32,
    pub border_soft: Color32,
    pub text: Color32,
    pub sub: Color32,
    pub muted: Color32,
    pub accent: Color32,
    pub accent_hover: Color32,
    pub link: Color32,
    pub cta: Color32,
    pub cta_hover: Color32,
    pub on_cta: Color32,
    pub hover: Color32,
    pub hover2: Color32,
    pub track: Color32,
    pub green: Color32,
    pub red: Color32,
    pub yellow: Color32,
    pub accent_soft: Color32,
    pub input: Color32,
    pub disabled: Color32,
    pub hero_a: Color32,
    pub hero_b: Color32,
}

pub const DARK: Pal = Pal {
    window_top: Color32::from_rgb(0x22, 0x29, 0x32),
    window_bot: Color32::from_rgb(0x16, 0x1B, 0x21),
    rail: Color32::from_rgb(0x18, 0x1D, 0x24),
    rail_border: Color32::from_rgb(0x2A, 0x32, 0x3C),
    card: Color32::from_rgb(0x25, 0x2C, 0x35),
    card_border: Color32::from_rgb(0x33, 0x3C, 0x47),
    border: Color32::from_rgb(0x39, 0x43, 0x4F),
    border_soft: Color32::from_rgb(0x2E, 0x37, 0x42),
    text: Color32::from_rgb(0xF3, 0xF6, 0xF9),
    sub: Color32::from_rgb(0xA9, 0xB5, 0xC3),
    muted: Color32::from_rgb(0x7E, 0x8B, 0x9A),
    accent: Color32::from_rgb(0x2B, 0x7B, 0xD0),
    accent_hover: Color32::from_rgb(0x3A, 0x8B, 0xE0),
    link: Color32::from_rgb(0x6F, 0xB8, 0xFF),
    cta: Color32::from_rgb(0x7C, 0xC4, 0xF8),
    cta_hover: Color32::from_rgb(0x94, 0xD0, 0xFA),
    on_cta: Color32::from_rgb(0x0A, 0x1A, 0x24),
    hover: Color32::from_rgb(0x22, 0x2A, 0x33),
    hover2: Color32::from_rgb(0x2B, 0x35, 0x40),
    track: Color32::from_rgb(0x39, 0x43, 0x4F),
    green: Color32::from_rgb(0x5F, 0xD0, 0x8A),
    red: Color32::from_rgb(0xFF, 0x8A, 0x80),
    yellow: Color32::from_rgb(0xF2, 0xC4, 0x6B),
    accent_soft: Color32::from_rgb(0x22, 0x36, 0x4A),
    input: Color32::from_rgb(0x1E, 0x25, 0x2D),
    disabled: Color32::from_rgb(0x78, 0x85, 0x94),
    hero_a: Color32::from_rgb(0x20, 0x30, 0x2A),
    hero_b: Color32::from_rgb(0x2A, 0x23, 0x33),
};

pub const LIGHT: Pal = Pal {
    window_top: Color32::from_rgb(0xFD, 0xFE, 0xFF),
    window_bot: Color32::from_rgb(0xE8, 0xF1, 0xFA),
    rail: Color32::from_rgb(0xEB, 0xF2, 0xF9),
    rail_border: Color32::from_rgb(0xDC, 0xE6, 0xF1),
    card: Color32::from_rgb(0xFF, 0xFF, 0xFF),
    card_border: Color32::from_rgb(0xE3, 0xEB, 0xF4),
    border: Color32::from_rgb(0xD9, 0xE3, 0xEF),
    border_soft: Color32::from_rgb(0xE7, 0xEE, 0xF7),
    text: Color32::from_rgb(0x1C, 0x25, 0x30),
    sub: Color32::from_rgb(0x5B, 0x68, 0x78),
    muted: Color32::from_rgb(0x8A, 0x97, 0xA7),
    accent: Color32::from_rgb(0x0F, 0x62, 0xB3),
    accent_hover: Color32::from_rgb(0x1A, 0x72, 0xC7),
    link: Color32::from_rgb(0x17, 0x69, 0xC4),
    cta: Color32::from_rgb(0x0F, 0x62, 0xB3),
    cta_hover: Color32::from_rgb(0x1A, 0x72, 0xC7),
    on_cta: Color32::from_rgb(0xFF, 0xFF, 0xFF),
    hover: Color32::from_rgb(0xEF, 0xF5, 0xFC),
    hover2: Color32::from_rgb(0xE3, 0xEE, 0xFA),
    track: Color32::from_rgb(0xE4, 0xEB, 0xF4),
    green: Color32::from_rgb(0x0F, 0x7B, 0x3F),
    red: Color32::from_rgb(0xC4, 0x2B, 0x1C),
    yellow: Color32::from_rgb(0x8A, 0x5A, 0x00),
    accent_soft: Color32::from_rgb(0xE8, 0xF2, 0xFC),
    input: Color32::from_rgb(0xFF, 0xFF, 0xFF),
    disabled: Color32::from_rgb(0x9A, 0xA7, 0xB6),
    hero_a: Color32::from_rgb(0xEA, 0xF7, 0xEF),
    hero_b: Color32::from_rgb(0xF5, 0xEA, 0xFA),
};

pub const FONT_BOLD: &str = "sb";

pub fn bold_family() -> FontFamily {
    FontFamily::Name(FONT_BOLD.into())
}

pub fn font(size: f32) -> FontId {
    FontId::proportional(size)
}

pub fn semi(size: f32) -> FontId {
    FontId::new(size, bold_family())
}

fn load(fonts: &mut FontDefinitions, key: &str, file: &str) -> bool {
    let path = format!("C:\\Windows\\Fonts\\{}", file);
    match std::fs::read(&path) {
        Ok(bytes) => {
            fonts
                .font_data
                .insert(key.to_string(), std::sync::Arc::new(FontData::from_owned(bytes)));
            true
        }
        Err(_) => false,
    }
}

pub fn install(ctx: &Context) {
    let mut fonts = FontDefinitions::default();
    let reg = load(&mut fonts, "segoe", "segoeui.ttf");
    let bold = load(&mut fonts, "segoe-sb", "segoeuib.ttf");
    if reg {
        fonts
            .families
            .entry(FontFamily::Proportional)
            .or_default()
            .insert(0, "segoe".into());
    }
    let mut sb: Vec<String> = Vec::new();
    if bold {
        sb.push("segoe-sb".into());
    }
    if reg {
        sb.push("segoe".into());
    }
    sb.push("Ubuntu-Light".into());
    fonts.families.insert(bold_family(), sb);
    ctx.set_fonts(fonts);

    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = egui::vec2(0.0, 0.0);
    style.spacing.button_padding = egui::vec2(10.0, 5.0);
    style.spacing.scroll = egui::style::ScrollStyle::thin();
    style.spacing.scroll.bar_width = 7.0;
    style.spacing.scroll.floating = false;
    style.visuals.window_fill = DARK.card;
    style.visuals.panel_fill = DARK.window_bot;
    style.visuals.selection.bg_fill = DARK.accent.linear_multiply(0.55);
    style.visuals.hyperlink_color = DARK.link;
    style.visuals.override_text_color = Some(DARK.text);
    ctx.set_style(style);
}

pub fn apply_visuals(ctx: &Context, p: &Pal) {
    let mut style = (*ctx.style()).clone();
    let mut v = if p.text.r() > 128 {
        egui::Visuals::light()
    } else {
        egui::Visuals::dark()
    };
    v.override_text_color = Some(p.text);
    v.panel_fill = p.window_bot;
    v.window_fill = p.card;
    v.extreme_bg_color = p.input;
    v.faint_bg_color = p.hover;
    v.selection.bg_fill = p.accent.linear_multiply(0.5);
    v.hyperlink_color = p.link;
    v.window_stroke = egui::Stroke::new(1.0, p.card_border);
    v.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0, p.border_soft);
    v.widgets.inactive.bg_fill = p.hover;
    v.widgets.inactive.weak_bg_fill = p.hover;
    v.widgets.inactive.bg_stroke = egui::Stroke::new(1.0, p.border);
    v.widgets.inactive.fg_stroke = egui::Stroke::new(1.0, p.sub);
    v.widgets.hovered.bg_fill = p.hover2;
    v.widgets.hovered.weak_bg_fill = p.hover2;
    v.widgets.hovered.bg_stroke = egui::Stroke::new(1.0, p.border);
    v.widgets.hovered.fg_stroke = egui::Stroke::new(1.0, p.text);
    v.widgets.active.bg_fill = p.accent_soft;
    v.widgets.active.weak_bg_fill = p.accent_soft;
    v.widgets.active.bg_stroke = egui::Stroke::new(1.0, p.accent);
    v.widgets.active.fg_stroke = egui::Stroke::new(1.0, p.text);
    v.widgets.open.bg_fill = p.hover;
    v.widgets.open.fg_stroke = egui::Stroke::new(1.0, p.text);
    // Scrollbar al tono del tema.
    v.widgets.inactive.corner_radius = egui::CornerRadius::same(5);
    style.visuals = v;
    ctx.set_style(style);
}
