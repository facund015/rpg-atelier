use eframe::egui::{
    self, text::LayoutJob, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId,
    Frame, Margin, RichText, Shadow, Stroke, Style, TextFormat, Visuals, WidgetText,
};
use std::sync::Arc;

// Modern Dark Atelier palette tokens (DEC-012)
pub const BG_CANVAS: Color32 = Color32::from_rgb(19, 21, 27); // #13151B
pub const BG_PANEL: Color32 = Color32::from_rgb(26, 29, 38); // #1A1D26
pub const BG_PANEL_TRANSLUCENT: Color32 = Color32::from_rgba_premultiplied(24, 27, 36, 236);
pub const BG_CARD: Color32 = Color32::from_rgb(36, 40, 52); // #242834
pub const BG_ELEVATED: Color32 = Color32::from_rgb(45, 50, 65); // #2D3241
pub const BG_INPUT: Color32 = Color32::from_rgb(16, 18, 24); // #101218
pub const BORDER_SUBTLE: Color32 = Color32::from_rgb(50, 56, 70); // #323846
pub const BORDER_STRONG: Color32 = Color32::from_rgb(72, 80, 99);

pub const ACCENT_BRASS: Color32 = Color32::from_rgb(212, 163, 79); // #D4A34F
pub const ACCENT_BRASS_BG: Color32 = Color32::from_rgb(64, 49, 25);
pub const ACCENT_SAPPHIRE: Color32 = Color32::from_rgb(79, 140, 245); // #4F8CF5
pub const ACCENT_SAPPHIRE_BG: Color32 = Color32::from_rgb(26, 44, 78);

pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(236, 239, 244);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(152, 160, 178);
pub const TEXT_ON_ACCENT: Color32 = Color32::from_rgb(17, 19, 24);

pub const STATUS_OK: Color32 = Color32::from_rgb(72, 184, 132); // #48B884
pub const STATUS_DANGER: Color32 = Color32::from_rgb(229, 107, 111); // #E56B6F
pub const STATUS_DANGER_BG: Color32 = Color32::from_rgb(68, 30, 34);

pub const GRID_LINE: Color32 = Color32::from_rgba_premultiplied(35, 36, 36, 38);
pub const RULER_GOLD: Color32 = Color32::from_rgb(245, 194, 73);
pub const RULER_LABEL_BG: Color32 = Color32::from_rgba_premultiplied(14, 16, 21, 224);

// Shared layout & geometry tokens
pub const RADIUS_CARD: u8 = 10;
pub const RADIUS_SUBCARD: u8 = 8;
pub const RADIUS_CONTROL: u8 = 6;
pub const MARGIN_CARD: i8 = 16;
pub const MARGIN_SUBCARD: i8 = 10;
pub const MARGIN_PANEL: i8 = 12;
pub const ROLE_CARD_MIN_HEIGHT: f32 = 185.0;
pub const SWATCH_SIZE: f32 = 20.0;

const INTER_REGULAR_TTF: &[u8] = include_bytes!("../assets/fonts/Inter-Regular.ttf");
const INTER_SEMIBOLD_TTF: &[u8] = include_bytes!("../assets/fonts/Inter-SemiBold.ttf");
const JETBRAINS_MONO_TTF: &[u8] = include_bytes!("../assets/fonts/JetBrainsMono-Regular.ttf");

fn phosphor_family() -> FontFamily {
    FontFamily::Name(Arc::from("phosphor"))
}

fn semibold_family() -> FontFamily {
    FontFamily::Name(Arc::from("semibold"))
}

/// Installs Modern Dark Atelier fonts, icons, and styling onto an egui context.
pub fn install(ctx: &egui::Context) {
    ctx.set_fonts(build_font_definitions());
    install_style(ctx);
}

pub fn build_font_definitions() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();

    fonts.font_data.insert(
        String::from("inter-regular"),
        Arc::new(FontData::from_static(INTER_REGULAR_TTF)),
    );
    fonts.font_data.insert(
        String::from("inter-semibold"),
        Arc::new(FontData::from_static(INTER_SEMIBOLD_TTF)),
    );
    fonts.font_data.insert(
        String::from("jetbrains-mono"),
        Arc::new(FontData::from_static(JETBRAINS_MONO_TTF)),
    );
    // Keep Phosphor in its own font family so Inter's PUA glyphs never shadow icon codepoints.
    fonts.font_data.insert(
        String::from("phosphor"),
        Arc::new(egui_phosphor::Variant::Regular.font_data()),
    );

    if let Some(family) = fonts.families.get_mut(&FontFamily::Proportional) {
        family.insert(0, String::from("inter-regular"));
    }
    if let Some(family) = fonts.families.get_mut(&FontFamily::Monospace) {
        family.insert(0, String::from("jetbrains-mono"));
    }
    fonts.families.insert(
        semibold_family(),
        vec![String::from("inter-semibold"), String::from("inter-regular")],
    );
    fonts
        .families
        .insert(phosphor_family(), vec![String::from("phosphor")]);

    fonts
}

fn install_style(ctx: &egui::Context) {
    let mut style = Style::default();
    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style.spacing.button_padding = egui::vec2(10.0, 6.0);
    style.spacing.menu_margin = Margin::same(8);
    style.spacing.interact_size.y = 26.0;
    style.spacing.scroll = egui::style::ScrollStyle::solid();

    let mut visuals = Visuals::dark();
    visuals.panel_fill = BG_PANEL;
    visuals.window_fill = BG_CARD;
    visuals.extreme_bg_color = BG_INPUT;
    visuals.faint_bg_color = BG_ELEVATED;
    visuals.code_bg_color = BG_INPUT;
    visuals.window_corner_radius = CornerRadius::same(RADIUS_SUBCARD);
    visuals.window_stroke = Stroke::new(1.0_f32, BORDER_SUBTLE);
    visuals.menu_corner_radius = CornerRadius::same(RADIUS_SUBCARD);
    visuals.override_text_color = None;
    visuals.weak_text_alpha = 0.4;
    visuals.hyperlink_color = ACCENT_SAPPHIRE;
    visuals.warn_fg_color = ACCENT_BRASS;
    visuals.error_fg_color = STATUS_DANGER;

    visuals.selection.bg_fill = ACCENT_BRASS_BG;
    visuals.selection.stroke = Stroke::new(1.2_f32, ACCENT_BRASS);

    let r = CornerRadius::same(RADIUS_CONTROL);
    visuals.widgets.noninteractive.bg_fill = BG_CARD;
    visuals.widgets.noninteractive.weak_bg_fill = BG_CARD;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER_SUBTLE);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.noninteractive.corner_radius = r;

    visuals.widgets.inactive.bg_fill = BG_ELEVATED;
    visuals.widgets.inactive.weak_bg_fill = BG_ELEVATED;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER_SUBTLE);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.inactive.corner_radius = r;

    visuals.widgets.hovered.bg_fill = Color32::from_rgb(56, 63, 82);
    visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(56, 63, 82);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, ACCENT_BRASS);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.5_f32, TEXT_PRIMARY);
    visuals.widgets.hovered.corner_radius = r;

    visuals.widgets.active.bg_fill = ACCENT_BRASS_BG;
    visuals.widgets.active.weak_bg_fill = ACCENT_BRASS_BG;
    visuals.widgets.active.bg_stroke = Stroke::new(1.5_f32, ACCENT_BRASS);
    visuals.widgets.active.fg_stroke = Stroke::new(1.5_f32, ACCENT_BRASS);
    visuals.widgets.active.corner_radius = r;

    style.visuals = visuals;
    ctx.set_global_style(style);
}

pub fn card_frame() -> Frame {
    Frame::NONE
        .fill(BG_CARD)
        .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
        .corner_radius(CornerRadius::same(RADIUS_CARD))
        .inner_margin(Margin::same(MARGIN_CARD))
}

pub fn hud_pill_frame() -> Frame {
    Frame::NONE
        .fill(BG_PANEL_TRANSLUCENT)
        .stroke(Stroke::new(1.0_f32, BORDER_STRONG))
        .corner_radius(CornerRadius::same(RADIUS_CARD))
        .shadow(Shadow {
            offset: [0, 4],
            blur: 14,
            spread: 0,
            color: Color32::from_rgba_premultiplied(0, 0, 0, 110),
        })
        .inner_margin(Margin::symmetric(10, 6))
}

pub fn subcard_frame() -> Frame {
    Frame::NONE
        .fill(BG_PANEL)
        .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
        .corner_radius(CornerRadius::same(RADIUS_SUBCARD))
        .inner_margin(Margin::same(MARGIN_SUBCARD))
}

pub fn show_full_width_card<R>(
    ui: &mut egui::Ui,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::InnerResponse<R> {
    show_full_width_frame(ui, card_frame(), add_contents)
}

pub fn show_full_width_subcard<R>(
    ui: &mut egui::Ui,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::InnerResponse<R> {
    show_full_width_frame(ui, subcard_frame(), add_contents)
}

fn show_full_width_frame<R>(
    ui: &mut egui::Ui,
    frame: Frame,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::InnerResponse<R> {
    let inner_width = (ui.available_width() - frame.total_margin().sum().x).max(40.0);
    frame.show(ui, |ui| {
        ui.set_width(inner_width);
        add_contents(ui)
    })
}

pub fn action_row<R>(ui: &mut egui::Ui, add_contents: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let row_w = ui.available_width();
    let row_h = ui.spacing().interact_size.y;
    ui.allocate_ui_with_layout(
        egui::vec2(row_w, row_h),
        egui::Layout::right_to_left(egui::Align::Center),
        add_contents,
    )
    .inner
}

pub fn color_swatch_button(swatch: Color32, selected: bool) -> egui::Button<'static> {
    egui::Button::new("")
        .fill(swatch)
        .stroke(Stroke::new(
            if selected { 2.0_f32 } else { 1.0_f32 },
            if selected { TEXT_PRIMARY } else { BORDER_SUBTLE },
        ))
        .min_size(egui::vec2(SWATCH_SIZE, SWATCH_SIZE))
}

fn build_icon_job(
    icon: &str,
    text: &str,
    size: f32,
    text_family: FontFamily,
    color: Color32,
) -> WidgetText {
    let mut job = LayoutJob::default();
    job.append(
        icon,
        0.0,
        TextFormat {
            font_id: FontId::new(size, phosphor_family()),
            color,
            ..Default::default()
        },
    );
    if !text.is_empty() {
        job.append(
            " ",
            0.0,
            TextFormat {
                font_id: FontId::new(size, text_family.clone()),
                color,
                ..Default::default()
            },
        );
        job.append(
            text,
            0.0,
            TextFormat {
                font_id: FontId::new(size, text_family),
                color,
                ..Default::default()
            },
        );
    }
    WidgetText::LayoutJob(Arc::new(job))
}

pub fn hero_title(icon: &str, text: &str) -> WidgetText {
    build_icon_job(icon, text, 28.0, semibold_family(), ACCENT_BRASS)
}

pub fn section_title(text: &str) -> RichText {
    RichText::new(text)
        .family(semibold_family())
        .size(14.5)
        .color(TEXT_PRIMARY)
}

pub fn section_icon_title(icon: &str, text: &str) -> WidgetText {
    build_icon_job(icon, text, 14.5, semibold_family(), TEXT_PRIMARY)
}

pub fn icon_text(icon: &str, text: &str) -> WidgetText {
    build_icon_job(icon, text, 13.5, FontFamily::Proportional, Color32::PLACEHOLDER)
}

pub fn muted_icon(icon: &str, text: &str) -> WidgetText {
    build_icon_job(icon, text, 12.5, FontFamily::Proportional, TEXT_MUTED)
}

pub fn muted(text: impl Into<String>) -> RichText {
    RichText::new(text.into()).size(12.0).color(TEXT_MUTED)
}

pub fn mono(text: impl Into<String>) -> RichText {
    RichText::new(text.into())
        .family(FontFamily::Monospace)
        .size(12.0)
        .color(TEXT_PRIMARY)
}

pub fn primary_button(icon: &str, label: &str) -> egui::Button<'static> {
    let text = build_icon_job(icon, label, 13.5, semibold_family(), TEXT_ON_ACCENT);
    egui::Button::new(text)
        .fill(ACCENT_BRASS)
        .stroke(Stroke::new(1.0_f32, ACCENT_BRASS))
}

pub fn secondary_accent_button(icon: &str, label: &str) -> egui::Button<'static> {
    let text = build_icon_job(icon, label, 13.5, semibold_family(), TEXT_PRIMARY);
    egui::Button::new(text)
        .fill(ACCENT_SAPPHIRE_BG)
        .stroke(Stroke::new(1.0_f32, ACCENT_SAPPHIRE))
}

pub fn danger_button(icon: &str, label: &str) -> egui::Button<'static> {
    let text = build_icon_job(icon, label, 13.5, semibold_family(), STATUS_DANGER);
    egui::Button::new(text)
        .fill(STATUS_DANGER_BG)
        .stroke(Stroke::new(1.0_f32, STATUS_DANGER))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installs_atelier_fonts_and_visuals() {
        let defs = build_font_definitions();
        assert!(defs.font_data.contains_key("inter-regular"));
        assert!(defs.font_data.contains_key("inter-semibold"));
        assert!(defs.font_data.contains_key("jetbrains-mono"));
        assert!(defs.font_data.contains_key("phosphor"));
        assert_eq!(defs.families.get(&phosphor_family()), Some(&vec![String::from("phosphor")]));

        let ctx = egui::Context::default();
        install(&ctx);
        let visuals = &ctx.global_style().visuals;
        assert_eq!(visuals.panel_fill, BG_PANEL);
        assert_eq!(visuals.window_fill, BG_CARD);
        assert_eq!(visuals.text_color(), TEXT_PRIMARY);
        assert!(
            visuals.weak_text_color().a() < 140,
            "placeholder/weak text alpha should be dimmed, got {:?}",
            visuals.weak_text_color()
        );

        let mut empty = String::new();
        let mut filled = String::from("Entered");
        let mut hint_alpha = None;
        let mut text_alpha = None;
        let _ = ctx.run_ui(egui::RawInput::default(), |ui| {
            egui::CentralPanel::default().show_inside(ui, |ui| {
                ui.add(egui::TextEdit::singleline(&mut empty).hint_text("Placeholder"));
                ui.add(egui::TextEdit::singleline(&mut filled).hint_text("Placeholder"));
            });
            ui.ctx().fonts_mut(|f| {
                for icon in [
                    egui_phosphor::regular::MAP_TRIFOLD,
                    egui_phosphor::regular::BROADCAST,
                    egui_phosphor::regular::FOLDER_OPEN,
                    egui_phosphor::regular::DICE_FIVE,
                ] {
                    let job = match icon_text(icon, "") {
                        WidgetText::LayoutJob(j) => (*j).clone(),
                        _ => unreachable!(),
                    };
                    let galley = f.layout_job(job);
                    assert!(
                        galley.size().x > 0.0,
                        "expected Phosphor icon {icon:?} to lay out with positive width"
                    );
                }
            });
        });
        let full_out = ctx.run_ui(egui::RawInput::default(), |ui| {
            egui::CentralPanel::default().show_inside(ui, |ui| {
                ui.add(egui::TextEdit::singleline(&mut empty).hint_text("Placeholder"));
                ui.add(egui::TextEdit::singleline(&mut filled).hint_text("Placeholder"));
            });
        });
        for clipped in &full_out.shapes {
            if let egui::epaint::Shape::Text(t) = &clipped.shape {
                if t.galley.text() == "Placeholder" {
                    hint_alpha = t.galley.rows.first().and_then(|r| {
                        r.glyphs
                            .first()
                            .and(Some(t.galley.job.sections.first()?.format.color.a()))
                    });
                } else if t.galley.text() == "Entered" {
                    text_alpha = t
                        .galley
                        .job
                        .sections
                        .first()
                        .map(|s| s.format.color.a());
                }
            }
        }
        assert_eq!(text_alpha, Some(255));
        assert!(
            hint_alpha.is_some_and(|a| a < 140),
            "expected dimmed hint_text alpha, got {hint_alpha:?}"
        );
    }
}
