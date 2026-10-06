//! High-contrast visuals and scalable text (WCAG-oriented).

use egui::{Color32, Context, FontId, Stroke, TextStyle, Visuals};
use std::path::PathBuf;

pub const TEXT_ZOOM_DEFAULT: f32 = 1.0;
pub const TEXT_ZOOM_MIN: f32 = 0.85;
pub const TEXT_ZOOM_MAX: f32 = 2.5;
pub const TEXT_ZOOM_STEP: f32 = 0.1;

const BASE_BODY: f32 = 16.0;
const BASE_MONO: f32 = 15.0;
const BASE_SMALL: f32 = 14.0;
const BASE_HEADING: f32 = 22.0;

/// Dark palette tuned for ≥4.5:1 body text and ≥3:1 UI chrome on dark panels.
pub fn high_contrast_dark() -> Visuals {
    let mut v = Visuals::dark();

    v.override_text_color = Some(Color32::from_rgb(245, 245, 245));
    v.extreme_bg_color = Color32::from_rgb(6, 6, 8);
    v.faint_bg_color = Color32::from_rgb(30, 30, 34);
    v.window_fill = Color32::from_rgb(16, 16, 20);
    v.panel_fill = Color32::from_rgb(20, 20, 24);

    v.hyperlink_color = Color32::from_rgb(130, 210, 255);
    v.warn_fg_color = Color32::from_rgb(255, 220, 120);
    v.error_fg_color = Color32::from_rgb(255, 150, 150);

    let border = Color32::from_rgb(150, 154, 162);
    let border_strong = Color32::from_rgb(200, 204, 212);

    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, Color32::from_rgb(230, 230, 235));
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, border);
    v.widgets.noninteractive.weak_bg_fill = v.panel_fill;

    // Disabled controls stay readable (not mud-gray on mud-gray).
    v.widgets.inactive.fg_stroke = Stroke::new(1.0, Color32::from_rgb(175, 178, 185));
    v.widgets.inactive.bg_fill = Color32::from_rgb(42, 44, 50);
    v.widgets.inactive.bg_stroke = Stroke::new(1.5, border);

    v.widgets.hovered.fg_stroke = Stroke::new(1.25, Color32::WHITE);
    v.widgets.hovered.bg_fill = Color32::from_rgb(58, 62, 72);
    v.widgets.hovered.bg_stroke = Stroke::new(1.5, border_strong);

    v.widgets.active.fg_stroke = Stroke::new(1.5, Color32::WHITE);
    v.widgets.active.bg_fill = Color32::from_rgb(0, 95, 184);
    v.widgets.active.bg_stroke = Stroke::new(2.0, Color32::from_rgb(120, 190, 255));

    v.widgets.open.fg_stroke = v.widgets.active.fg_stroke;
    v.widgets.open.bg_fill = Color32::from_rgb(0, 78, 150);
    v.widgets.open.bg_stroke = v.widgets.active.bg_stroke;

    v.selection.bg_fill = Color32::from_rgb(0, 72, 140);
    v.selection.stroke = Stroke::new(1.5, Color32::from_rgb(140, 200, 255));

    v
}

pub fn ready_green() -> Color32 {
    Color32::from_rgb(80, 200, 120)
}

pub fn error_red() -> Color32 {
    Color32::from_rgb(255, 160, 160)
}

pub fn apply(ctx: &Context, text_zoom: f32) {
    let zoom = text_zoom.clamp(TEXT_ZOOM_MIN, TEXT_ZOOM_MAX);
    let mut style = (*ctx.style()).clone();
    style.visuals = high_contrast_dark();

    let body = BASE_BODY * zoom;
    let heading = BASE_HEADING * zoom;
    style.text_styles.insert(TextStyle::Body, FontId::proportional(body));
    style.text_styles.insert(TextStyle::Button, FontId::proportional(body));
    style.text_styles.insert(TextStyle::Monospace, FontId::monospace(BASE_MONO * zoom));
    style.text_styles.insert(TextStyle::Small, FontId::proportional(BASE_SMALL * zoom));
    style.text_styles.insert(TextStyle::Heading, FontId::proportional(heading));

    let pad = 10.0 * zoom;
    style.spacing.button_padding = egui::vec2(pad, pad * 0.7);
    style.spacing.interact_size = egui::vec2(44.0 * zoom, 28.0 * zoom);
    style.spacing.item_spacing = egui::vec2(10.0 * zoom, 8.0 * zoom);
    style.spacing.indent = 20.0 * zoom;
    style.spacing.slider_width = 200.0 * zoom;

    ctx.set_style(style);
}

pub fn panel_width(text_zoom: f32) -> f32 {
    (340.0 * text_zoom).clamp(300.0, 560.0)
}

fn ui_config_path() -> Option<PathBuf> {
    dirs::cache_dir().map(|d| d.join("relay-video/ui.json"))
}

pub fn load_text_zoom() -> f32 {
    let Some(path) = ui_config_path() else {
        return TEXT_ZOOM_DEFAULT;
    };
    let Ok(raw) = std::fs::read_to_string(path) else {
        return TEXT_ZOOM_DEFAULT;
    };
    parse_text_zoom(&raw).unwrap_or(TEXT_ZOOM_DEFAULT)
}

pub fn save_text_zoom(zoom: f32) {
    let Some(path) = ui_config_path() else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let zoom = zoom.clamp(TEXT_ZOOM_MIN, TEXT_ZOOM_MAX);
    let _ = std::fs::write(path, format!("{{\"text_zoom\":{zoom:.2}}}"));
}

fn parse_text_zoom(raw: &str) -> Option<f32> {
    let key = "\"text_zoom\"";
    let i = raw.find(key)? + key.len();
    let rest = raw[i..].trim_start_matches([':', ' ', '\t']);
    let end = rest.find([',', '}', '\n']).unwrap_or(rest.len());
    rest[..end].trim().parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_zoom_json() {
        assert!((parse_text_zoom(r#"{"text_zoom":1.25}"#).unwrap() - 1.25).abs() < 0.001);
    }
}
