use eframe::egui::{self, epaint::Shadow, Color32, FontId, Pos2, Rect, Response, RichText, Rounding, Sense, Stroke, Ui, Vec2};
use crate::data::{CustomThemeColors, ThemeMode};

pub fn surface_panel_fill(mode: ThemeMode, colors: &CustomThemeColors, alpha_boost: u8) -> Color32 {
    let _ = alpha_boost;
    match mode {
        ThemeMode::Light => Color32::from_rgb(245, 247, 250),
        _ => Color32::from_rgb(
            colors.surface[0].saturating_add(6),
            colors.surface[1].saturating_add(8),
            colors.surface[2].saturating_add(14),
        ),
    }
}

pub fn crisp_stroke(width: f32, color: Color32) -> Stroke {
    Stroke::new(width.max(1.0_f32), color)
}

/// Snaps a `Rect` to physical screen pixels so rounded edges and 1px strokes never alias.
pub fn snap_rect_to_pixels(rect: Rect, pixels_per_point: f32) -> Rect {
    let ppp = pixels_per_point.max(1.0_f32);
    let snap = |v: f32| (v * ppp).round() / ppp;
    Rect::from_min_max(
        Pos2::new(snap(rect.min.x), snap(rect.min.y)),
        Pos2::new(snap(rect.max.x), snap(rect.max.y)),
    )
}

/// Soft balanced border palette (#3f3f46 / #27272a zinc on dark surfaces, soft slate on light).
pub fn balanced_border_color(mode: ThemeMode) -> Color32 {
    match mode {
        ThemeMode::Light => Color32::from_rgb(212, 212, 216),
        ThemeMode::HyperGlass => Color32::from_rgba_unmultiplied(161, 161, 170, 58),
        ThemeMode::Dark | ThemeMode::System => Color32::from_rgb(63, 63, 70),
    }
}

pub fn glass_stroke(mode: ThemeMode) -> Stroke {
    let _ = mode;
    Stroke::NONE
}

/// Smooth diffused card shadow used in place of hard outer borders so rounded corners never appear jagged.
pub fn soft_card_shadow(mode: ThemeMode) -> Shadow {
    match mode {
        ThemeMode::Light => Shadow {
            offset: Vec2::new(0.0, 3.0),
            blur: 14.0,
            spread: 0.0,
            color: Color32::from_rgba_unmultiplied(15, 23, 42, 24),
        },
        ThemeMode::HyperGlass => Shadow {
            offset: Vec2::new(0.0, 4.0),
            blur: 18.0,
            spread: 0.0,
            color: Color32::from_rgba_unmultiplied(0, 0, 0, 72),
        },
        ThemeMode::Dark | ThemeMode::System => Shadow {
            offset: Vec2::new(0.0, 4.0),
            blur: 16.0,
            spread: 0.5,
            color: Color32::from_rgba_unmultiplied(0, 0, 0, 92),
        },
    }
}

/// Subtle ambient shadow for pills, nested containers, and floating notices.
pub fn soft_subtle_shadow(tint: Color32) -> Shadow {
    Shadow {
        offset: Vec2::new(0.0, 2.0),
        blur: 10.0,
        spread: 0.0,
        color: tint,
    }
}

pub fn muted_text(mode: ThemeMode) -> Color32 {
    match mode {
        ThemeMode::Light => Color32::from_rgb(60, 70, 85),
        _ => Color32::from_rgb(148, 158, 178),
    }
}

pub fn prism_primary_button(ui: &mut Ui, label: &str, accent: Color32) -> Response {
    let btn = egui::Button::new(
        RichText::new(label)
            .font(FontId::proportional(12.5))
            .color(Color32::WHITE)
            .strong(),
    )
    .fill(accent)
    .stroke(Stroke::NONE)
    .rounding(Rounding::same(9.0))
    .min_size(Vec2::new(72.0, 30.0));
    ui.add(btn)
}

pub fn prism_filter_pill(
    ui: &mut Ui,
    label: &str,
    count: Option<usize>,
    active: bool,
    accent: Color32,
    mode: ThemeMode,
) -> Response {
    let text = match count {
        Some(c) => format!("{}  {}", label, c),
        None => label.to_string(),
    };
    let (fill, text_col) = if active {
        (
            Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 62),
            Color32::WHITE,
        )
    } else if mode == ThemeMode::Light {
        (
            Color32::from_rgb(232, 236, 242),
            Color32::from_rgb(45, 55, 70),
        )
    } else {
        (
            Color32::from_rgba_unmultiplied(255, 255, 255, 16),
            Color32::from_rgb(185, 196, 214),
        )
    };

    let btn = egui::Button::new(RichText::new(text).font(FontId::proportional(11.5)).color(text_col))
        .fill(fill)
        .stroke(Stroke::NONE)
        .rounding(Rounding::same(14.0))
        .min_size(Vec2::new(0.0, 26.0));
    ui.add(btn)
}

pub fn prism_progress_bar(ui: &mut Ui, fraction: f32, width: f32, height: f32, fill_color: Color32) {
    let ppp = ui.ctx().pixels_per_point();
    let (raw_rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    let rect = snap_rect_to_pixels(raw_rect, ppp);
    ui.painter().rect_filled(
        rect,
        Rounding::same(height / 2.0),
        Color32::from_rgba_unmultiplied(255, 255, 255, 18),
    );
    let clamped = fraction.clamp(0.0, 1.0);
    if clamped > 0.0 {
        let fill_rect = snap_rect_to_pixels(
            Rect::from_min_size(rect.min, Vec2::new(rect.width() * clamped, rect.height())),
            ppp,
        );
        ui.painter().rect_filled(fill_rect, Rounding::same(height / 2.0), fill_color);
    }
}

pub fn prism_brand_badge(ui: &mut Ui, accent: Color32) {
    let ppp = ui.ctx().pixels_per_point();
    let (raw_rect, _) = ui.allocate_exact_size(Vec2::splat(30.0), Sense::hover());
    let rect = snap_rect_to_pixels(raw_rect, ppp);
    ui.painter().rect_filled(rect, Rounding::same(12.0), accent);
    ui.painter().text(
        Pos2::new(rect.center().x, rect.center().y),
        egui::Align2::CENTER_CENTER,
        "⚡",
        FontId::proportional(16.0),
        Color32::WHITE,
    );
}
