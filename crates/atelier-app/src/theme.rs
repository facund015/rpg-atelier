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
pub const ACCENT_BRASS_HOVER: Color32 = Color32::from_rgb(230, 184, 102);
pub const ACCENT_BRASS_ACTIVE: Color32 = Color32::from_rgb(186, 139, 58);
pub const ACCENT_BRASS_BORDER_HOVER: Color32 = Color32::from_rgb(245, 206, 130);
pub const ACCENT_BRASS_BG: Color32 = Color32::from_rgb(64, 49, 25);
pub const ACCENT_SAPPHIRE: Color32 = Color32::from_rgb(79, 140, 245); // #4F8CF5
pub const ACCENT_SAPPHIRE_BG: Color32 = Color32::from_rgb(26, 44, 78);
pub const ACCENT_SAPPHIRE_HOVER_BG: Color32 = Color32::from_rgb(40, 72, 128);
pub const ACCENT_SAPPHIRE_ACTIVE_BG: Color32 = Color32::from_rgb(20, 38, 70);
pub const ACCENT_SAPPHIRE_BORDER_HOVER: Color32 = Color32::from_rgb(122, 174, 255);

pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(236, 239, 244);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(152, 160, 178);
pub const TEXT_ON_ACCENT: Color32 = Color32::from_rgb(17, 19, 24);

pub const STATUS_OK: Color32 = Color32::from_rgb(72, 184, 132); // #48B884
pub const STATUS_DANGER: Color32 = Color32::from_rgb(229, 107, 111); // #E56B6F
pub const STATUS_DANGER_BG: Color32 = Color32::from_rgb(68, 30, 34);
pub const STATUS_DANGER_HOVER_BG: Color32 = Color32::from_rgb(104, 42, 48);
pub const STATUS_DANGER_ACTIVE_BG: Color32 = Color32::from_rgb(54, 22, 26);
pub const STATUS_DANGER_BORDER_HOVER: Color32 = Color32::from_rgb(246, 136, 140);

pub const GRID_LINE: Color32 = Color32::from_rgba_premultiplied(35, 36, 36, 38);
pub const RULER_GOLD: Color32 = Color32::from_rgb(245, 194, 73);
pub const RULER_LABEL_BG: Color32 = Color32::from_rgba_premultiplied(14, 16, 21, 224);

// Shared layout & geometry tokens
pub const RADIUS_CARD: u8 = 10;
pub const RADIUS_SUBCARD: u8 = 8;
pub const RADIUS_CONTROL: u8 = 6;
pub const MARGIN_CARD: i8 = 16;
pub const MARGIN_SUBCARD: i8 = 10;
pub const MARGIN_PANEL: i8 = 14;
pub const ROLE_CARD_MIN_HEIGHT: f32 = 200.0;
pub const SWATCH_SIZE: f32 = 20.0;

const INTER_REGULAR_TTF: &[u8] = include_bytes!("../assets/fonts/Inter-Regular.ttf");
const INTER_SEMIBOLD_TTF: &[u8] = include_bytes!("../assets/fonts/Inter-SemiBold.ttf");
const JETBRAINS_MONO_TTF: &[u8] = include_bytes!("../assets/fonts/JetBrainsMono-Regular.ttf");

fn phosphor_family() -> FontFamily {
    FontFamily::Name(Arc::from("phosphor"))
}

pub fn semibold_family() -> FontFamily {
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
    style.text_styles.insert(
        egui::TextStyle::Small,
        FontId::new(11.5, FontFamily::Proportional),
    );
    style.text_styles.insert(
        egui::TextStyle::Body,
        FontId::new(13.5, FontFamily::Proportional),
    );
    style.text_styles.insert(
        egui::TextStyle::Button,
        FontId::new(13.5, FontFamily::Proportional),
    );
    style.text_styles.insert(
        egui::TextStyle::Monospace,
        FontId::new(12.5, FontFamily::Monospace),
    );
    style
        .text_styles
        .insert(egui::TextStyle::Heading, FontId::new(20.0, semibold_family()));

    style.spacing.item_spacing = egui::vec2(9.0, 7.0);
    style.spacing.button_padding = egui::vec2(12.0, 7.0);
    style.spacing.menu_margin = Margin::same(10);
    style.spacing.window_margin = Margin::same(14);
    style.spacing.interact_size.y = 28.0;
    style.spacing.scroll = egui::style::ScrollStyle::floating();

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
    visuals.selection.stroke = Stroke::new(1.0_f32, ACCENT_BRASS);

    let r = CornerRadius::same(RADIUS_CONTROL);
    visuals.widgets.noninteractive.bg_fill = BG_CARD;
    visuals.widgets.noninteractive.weak_bg_fill = BG_CARD;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER_SUBTLE);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.noninteractive.corner_radius = r;
    visuals.widgets.noninteractive.expansion = 0.0;

    visuals.widgets.inactive.bg_fill = BG_ELEVATED;
    visuals.widgets.inactive.weak_bg_fill = BG_ELEVATED;
    visuals.widgets.inactive.bg_stroke = Stroke::NONE;
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.inactive.corner_radius = r;
    visuals.widgets.inactive.expansion = 0.0;

    visuals.widgets.hovered.bg_fill = Color32::from_rgb(56, 63, 82);
    visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(56, 63, 82);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, ACCENT_BRASS);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.hovered.corner_radius = r;
    visuals.widgets.hovered.expansion = 0.0;

    visuals.widgets.active.bg_fill = ACCENT_BRASS_BG;
    visuals.widgets.active.weak_bg_fill = ACCENT_BRASS_BG;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, ACCENT_BRASS);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, ACCENT_BRASS);
    visuals.widgets.active.corner_radius = r;
    visuals.widgets.active.expansion = 0.0;

    visuals.widgets.open.bg_fill = BG_ELEVATED;
    visuals.widgets.open.weak_bg_fill = BG_ELEVATED;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0_f32, BORDER_STRONG);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.open.corner_radius = r;
    visuals.widgets.open.expansion = 0.0;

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

pub fn field_group_frame() -> Frame {
    Frame::NONE
        .fill(BG_CARD)
        .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
        .corner_radius(CornerRadius::same(RADIUS_CONTROL))
        .inner_margin(Margin::symmetric(5, 5))
}

pub fn show_field_group_block<R>(
    ui: &mut egui::Ui,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::InnerResponse<R> {
    show_full_width_frame(ui, field_group_frame(), add_contents)
}

fn show_full_width_frame<R>(
    ui: &mut egui::Ui,
    frame: Frame,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::InnerResponse<R> {
    let inner_width = (ui.available_width() - frame.total_margin().sum().x)
        .floor()
        .max(40.0);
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

pub fn color_swatch_button(swatch: Color32, selected: bool) -> ThemedButton {
    let border = if selected { TEXT_PRIMARY } else { BORDER_SUBTLE };
    ThemedButton {
        text: WidgetText::from(""),
        inactive_fill: swatch,
        inactive_stroke: border,
        hover_fill: swatch,
        hover_stroke: TEXT_PRIMARY,
        active_fill: swatch,
        active_stroke: TEXT_PRIMARY,
        text_color: TEXT_PRIMARY,
        stroke_width: 2.0_f32,
        min_size: Some(egui::vec2(SWATCH_SIZE, SWATCH_SIZE)),
        corner_radius: None,
        wrap_mode: None,
    }
}

pub fn small_button(label: impl Into<WidgetText>) -> egui::Button<'static> {
    egui::Button::new(label.into())
        .small()
        .min_size(egui::vec2(0.0, 22.0))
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
        .size(15.0)
        .color(TEXT_PRIMARY)
}

pub fn section_icon_title(icon: &str, text: &str) -> WidgetText {
    build_icon_job(icon, text, 15.0, semibold_family(), TEXT_PRIMARY)
}

pub fn icon_text(icon: &str, text: &str) -> WidgetText {
    build_icon_job(icon, text, 13.5, FontFamily::Proportional, Color32::PLACEHOLDER)
}

pub fn muted_icon(icon: &str, text: &str) -> WidgetText {
    build_icon_job(icon, text, 13.0, FontFamily::Proportional, TEXT_MUTED)
}

pub fn muted(text: impl Into<String>) -> RichText {
    RichText::new(text.into()).size(12.5).color(TEXT_MUTED)
}

pub fn mono(text: impl Into<String>) -> RichText {
    RichText::new(text.into())
        .family(FontFamily::Monospace)
        .size(12.5)
        .color(TEXT_PRIMARY)
}

pub struct ThemedButton {
    text: WidgetText,
    inactive_fill: Color32,
    inactive_stroke: Color32,
    hover_fill: Color32,
    hover_stroke: Color32,
    active_fill: Color32,
    active_stroke: Color32,
    text_color: Color32,
    stroke_width: f32,
    min_size: Option<egui::Vec2>,
    corner_radius: Option<CornerRadius>,
    wrap_mode: Option<egui::TextWrapMode>,
}

impl ThemedButton {
    pub fn min_size(mut self, min_size: egui::Vec2) -> Self {
        self.min_size = Some(min_size);
        self
    }

    pub fn corner_radius(mut self, corner_radius: CornerRadius) -> Self {
        self.corner_radius = Some(corner_radius);
        self
    }

    pub fn wrap_mode(mut self, wrap_mode: egui::TextWrapMode) -> Self {
        self.wrap_mode = Some(wrap_mode);
        self
    }
}

impl egui::Widget for ThemedButton {
    fn ui(self, ui: &mut egui::Ui) -> egui::Response {
        let prev_widgets = ui.style().visuals.widgets.clone();
        {
            let widgets = &mut ui.style_mut().visuals.widgets;
            widgets.inactive.bg_fill = self.inactive_fill;
            widgets.inactive.weak_bg_fill = self.inactive_fill;
            widgets.inactive.bg_stroke = Stroke::new(self.stroke_width, self.inactive_stroke);
            widgets.inactive.fg_stroke = Stroke::new(1.0_f32, self.text_color);
            widgets.inactive.expansion = 0.0;

            widgets.hovered.bg_fill = self.hover_fill;
            widgets.hovered.weak_bg_fill = self.hover_fill;
            widgets.hovered.bg_stroke = Stroke::new(self.stroke_width, self.hover_stroke);
            widgets.hovered.fg_stroke = Stroke::new(1.0_f32, self.text_color);
            widgets.hovered.expansion = 0.0;

            widgets.active.bg_fill = self.active_fill;
            widgets.active.weak_bg_fill = self.active_fill;
            widgets.active.bg_stroke = Stroke::new(self.stroke_width, self.active_stroke);
            widgets.active.fg_stroke = Stroke::new(1.0_f32, self.text_color);
            widgets.active.expansion = 0.0;
        }

        let mut btn = egui::Button::new(self.text);
        if let Some(min) = self.min_size {
            btn = btn.min_size(min);
        }
        if let Some(radius) = self.corner_radius {
            btn = btn.corner_radius(radius);
        }
        if let Some(mode) = self.wrap_mode {
            btn = btn.wrap_mode(mode);
        }
        let resp = ui.add(btn);
        ui.style_mut().visuals.widgets = prev_widgets;
        resp
    }
}

pub fn chip_button(label: impl Into<String>) -> ThemedButton {
    let text = WidgetText::from(RichText::new(label.into()).size(11.5).color(TEXT_PRIMARY));
    ThemedButton {
        text,
        inactive_fill: BG_ELEVATED,
        inactive_stroke: BORDER_STRONG,
        hover_fill: Color32::from_rgb(56, 63, 82),
        hover_stroke: ACCENT_BRASS,
        active_fill: ACCENT_BRASS_BG,
        active_stroke: ACCENT_BRASS,
        text_color: TEXT_PRIMARY,
        stroke_width: 1.0_f32,
        min_size: None,
        corner_radius: None,
        wrap_mode: None,
    }
}

pub fn primary_button(icon: &str, label: &str) -> ThemedButton {
    let text = build_icon_job(icon, label, 13.5, semibold_family(), TEXT_ON_ACCENT);
    ThemedButton {
        text,
        inactive_fill: ACCENT_BRASS,
        inactive_stroke: ACCENT_BRASS,
        hover_fill: ACCENT_BRASS_HOVER,
        hover_stroke: ACCENT_BRASS_BORDER_HOVER,
        active_fill: ACCENT_BRASS_ACTIVE,
        active_stroke: ACCENT_BRASS_BORDER_HOVER,
        text_color: TEXT_ON_ACCENT,
        stroke_width: 1.0_f32,
        min_size: None,
        corner_radius: None,
        wrap_mode: None,
    }
}

pub fn secondary_accent_button(icon: &str, label: &str) -> ThemedButton {
    let text = build_icon_job(icon, label, 13.5, semibold_family(), TEXT_PRIMARY);
    ThemedButton {
        text,
        inactive_fill: ACCENT_SAPPHIRE_BG,
        inactive_stroke: ACCENT_SAPPHIRE,
        hover_fill: ACCENT_SAPPHIRE_HOVER_BG,
        hover_stroke: ACCENT_SAPPHIRE_BORDER_HOVER,
        active_fill: ACCENT_SAPPHIRE_ACTIVE_BG,
        active_stroke: ACCENT_SAPPHIRE_BORDER_HOVER,
        text_color: TEXT_PRIMARY,
        stroke_width: 1.0_f32,
        min_size: None,
        corner_radius: None,
        wrap_mode: None,
    }
}

pub fn danger_button(icon: &str, label: &str) -> ThemedButton {
    let text = build_icon_job(icon, label, 13.5, semibold_family(), STATUS_DANGER);
    ThemedButton {
        text,
        inactive_fill: STATUS_DANGER_BG,
        inactive_stroke: STATUS_DANGER,
        hover_fill: STATUS_DANGER_HOVER_BG,
        hover_stroke: STATUS_DANGER_BORDER_HOVER,
        active_fill: STATUS_DANGER_ACTIVE_BG,
        active_stroke: STATUS_DANGER_BORDER_HOVER,
        text_color: STATUS_DANGER,
        stroke_width: 1.0_f32,
        min_size: None,
        corner_radius: None,
        wrap_mode: None,
    }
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

    #[test]
    fn themed_buttons_change_fill_on_hover_without_expanding_rect() {
        let ctx = egui::Context::default();
        install(&ctx);
        let style = ctx.global_style();
        for w in [
            style.visuals.widgets.noninteractive,
            style.visuals.widgets.inactive,
            style.visuals.widgets.hovered,
            style.visuals.widgets.active,
            style.visuals.widgets.open,
        ] {
            assert_eq!(w.expansion, 0.0, "widget visuals must not expand on hover/press");
        }

        let mut btn_rects = [egui::Rect::NOTHING; 3];
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(500.0, 200.0));
        let draw_buttons = |ctx: &egui::Context, input: egui::RawInput, rects: &mut [egui::Rect; 3]| {
            use egui_phosphor::regular as icons;
            ctx.run_ui(input, |ui| {
                egui::CentralPanel::default().show_inside(ui, |ui| {
                    ui.horizontal(|ui| {
                        rects[0] = ui.add(primary_button(icons::PLAY, "Primary")).rect;
                        rects[1] = ui.add(secondary_accent_button(icons::BROADCAST, "Host Lobby")).rect;
                        rects[2] = ui.add(danger_button(icons::TRASH, "Delete")).rect;
                    });
                });
            })
        };

        let find_fill = |shapes: &[egui::epaint::ClippedShape], rect: egui::Rect| -> Option<Color32> {
            shapes.iter().find_map(|cs| {
                if let egui::epaint::Shape::Rect(r) = &cs.shape {
                    if (r.rect.center() - rect.center()).length() < 1.0
                        && (r.rect.width() - rect.width()).abs() < 2.0
                    {
                        return Some(r.fill);
                    }
                }
                None
            })
        };

        let idle_out = draw_buttons(
            &ctx,
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            &mut btn_rects,
        );
        let idle_rects = btn_rects;
        let idle_sapphire = find_fill(&idle_out.shapes, idle_rects[1]);
        assert_eq!(idle_sapphire, Some(ACCENT_SAPPHIRE_BG));

        let mut hover_rects = [egui::Rect::NOTHING; 3];
        let hover_out = draw_buttons(
            &ctx,
            egui::RawInput {
                screen_rect: Some(screen),
                events: vec![egui::Event::PointerMoved(idle_rects[1].center())],
                ..Default::default()
            },
            &mut hover_rects,
        );
        let hover_sapphire = find_fill(&hover_out.shapes, hover_rects[1]);
        assert_eq!(hover_sapphire, Some(ACCENT_SAPPHIRE_HOVER_BG));
        assert_ne!(idle_sapphire, hover_sapphire);
        assert!((idle_rects[1].width() - hover_rects[1].width()).abs() < 0.01);
        assert!((idle_rects[1].height() - hover_rects[1].height()).abs() < 0.01);
        assert!((idle_rects[2].min.x - hover_rects[2].min.x).abs() < 0.01);
    }

    #[test]
    fn all_button_variants_keep_exact_size_on_hover_press_and_select() {
        let ctx = egui::Context::default();
        install(&ctx);
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(700.0, 240.0));

        #[derive(Clone, Copy, PartialEq, Eq)]
        enum GridKindMock {
            Square,
            Hex,
        }

        let mut grid_val = GridKindMock::Square;
        let mut sel_flag = false;
        let mut color_sel = false;

        let run = |ctx: &egui::Context,
                   input: egui::RawInput,
                   grid_val: &mut GridKindMock,
                   sel_flag: &mut bool,
                   color_sel: &mut bool|
         -> Vec<egui::Rect> {
            let mut rects = Vec::new();
            let _ = ctx.run_ui(input, |ui| {
                egui::CentralPanel::default().show_inside(ui, |ui| {
                    ui.horizontal(|ui| {
                        rects.push(ui.selectable_value(grid_val, GridKindMock::Square, "Square").rect);
                        rects.push(ui.selectable_value(grid_val, GridKindMock::Hex, "Hex").rect);
                        rects.push(ui.selectable_label(*sel_flag, "Tab").rect);
                        rects.push(ui.button("Regular").rect);
                        rects.push(ui.add(small_button("Small")).rect);
                        rects.push(ui.add(chip_button("Physical (d8) ×")).rect);
                        rects.push(ui.add(color_swatch_button(ACCENT_BRASS, *color_sel)).rect);
                    });
                });
            });
            rects
        };

        let idle_rects = run(
            &ctx,
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            &mut grid_val,
            &mut sel_flag,
            &mut color_sel,
        );

        // Hover and press over every interactive control (Hex, Tab, Regular, Small, Chip, Swatch)
        for idx in 1..idle_rects.len() {
            let pos = idle_rects[idx].center();
            let hover_rects = run(
                &ctx,
                egui::RawInput {
                    screen_rect: Some(screen),
                    events: vec![egui::Event::PointerMoved(pos)],
                    ..Default::default()
                },
                &mut grid_val,
                &mut sel_flag,
                &mut color_sel,
            );
            for (i, (a, b)) in idle_rects.iter().zip(hover_rects.iter()).enumerate() {
                assert!(
                    (a.width() - b.width()).abs() < 0.01 && (a.height() - b.height()).abs() < 0.01,
                    "widget {i} changed size when hovering widget {idx}: {a:?} vs {b:?}"
                );
                assert!(
                    (a.min.x - b.min.x).abs() < 0.01,
                    "widget {i} shifted X when hovering widget {idx}: {a:?} vs {b:?}"
                );
            }

            let press_rects = run(
                &ctx,
                egui::RawInput {
                    screen_rect: Some(screen),
                    events: vec![
                        egui::Event::PointerMoved(pos),
                        egui::Event::PointerButton {
                            pos,
                            button: egui::PointerButton::Primary,
                            pressed: true,
                            modifiers: egui::Modifiers::NONE,
                        },
                    ],
                    ..Default::default()
                },
                &mut grid_val,
                &mut sel_flag,
                &mut color_sel,
            );
            for (i, (a, b)) in idle_rects.iter().zip(press_rects.iter()).enumerate() {
                assert!(
                    (a.width() - b.width()).abs() < 0.01 && (a.height() - b.height()).abs() < 0.01,
                    "widget {i} changed size when pressing widget {idx}: {a:?} vs {b:?}"
                );
                assert!(
                    (a.min.x - b.min.x).abs() < 0.01,
                    "widget {i} shifted X when pressing widget {idx}: {a:?} vs {b:?}"
                );
            }
        }

        // Select Hex, Tab, and Color Swatch and confirm geometry stays exact.
        grid_val = GridKindMock::Hex;
        sel_flag = true;
        color_sel = true;
        let sel_rects = run(
            &ctx,
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            &mut grid_val,
            &mut sel_flag,
            &mut color_sel,
        );
        for (i, (a, b)) in idle_rects.iter().zip(sel_rects.iter()).enumerate() {
            assert!(
                (a.width() - b.width()).abs() < 0.01 && (a.height() - b.height()).abs() < 0.01,
                "widget {i} changed size when selected: {a:?} vs {b:?}"
            );
            assert!(
                (a.min.x - b.min.x).abs() < 0.01,
                "widget {i} shifted X when selected: {a:?} vs {b:?}"
            );
        }
    }
}
