use eframe::egui::{
    self, text::LayoutJob, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId,
    Frame, Margin, RichText, Shadow, Stroke, Style, TextFormat, Visuals, WidgetText,
};
use serde::{Deserialize, Serialize};
use std::cell::Cell;
use std::sync::Arc;

// Default Modern Dark Atelier palette tokens (DEC-012)
const BG_CANVAS: Color32 = Color32::from_rgb(19, 21, 27); // #13151B
const BG_PANEL: Color32 = Color32::from_rgb(26, 29, 38); // #1A1D26
const BG_PANEL_TRANSLUCENT: Color32 = Color32::from_rgba_premultiplied(24, 27, 36, 236);
const BG_CARD: Color32 = Color32::from_rgb(36, 40, 52); // #242834
const BG_ELEVATED: Color32 = Color32::from_rgb(45, 50, 65); // #2D3241
const WIDGET_HOVERED_BG: Color32 = Color32::from_rgb(56, 63, 82);
const BG_INPUT: Color32 = Color32::from_rgb(16, 18, 24); // #101218
const BORDER_SUBTLE: Color32 = Color32::from_rgb(50, 56, 70); // #323846
const BORDER_STRONG: Color32 = Color32::from_rgb(72, 80, 99);

const ACCENT_BRASS: Color32 = Color32::from_rgb(212, 163, 79); // #D4A34F
const ACCENT_BRASS_HOVER: Color32 = Color32::from_rgb(230, 184, 102);
const ACCENT_BRASS_ACTIVE: Color32 = Color32::from_rgb(186, 139, 58);
const ACCENT_BRASS_BORDER_HOVER: Color32 = Color32::from_rgb(245, 206, 130);
const ACCENT_BRASS_BG: Color32 = Color32::from_rgb(64, 49, 25);
const ACCENT_SAPPHIRE: Color32 = Color32::from_rgb(79, 140, 245); // #4F8CF5
const ACCENT_SAPPHIRE_BG: Color32 = Color32::from_rgb(26, 44, 78);
const ACCENT_SAPPHIRE_HOVER_BG: Color32 = Color32::from_rgb(40, 72, 128);
const ACCENT_SAPPHIRE_ACTIVE_BG: Color32 = Color32::from_rgb(20, 38, 70);
const ACCENT_SAPPHIRE_BORDER_HOVER: Color32 = Color32::from_rgb(122, 174, 255);

const TEXT_PRIMARY: Color32 = Color32::from_rgb(236, 239, 244);
const TEXT_MUTED: Color32 = Color32::from_rgb(152, 160, 178);
const TEXT_ON_ACCENT: Color32 = Color32::from_rgb(17, 19, 24);

const STATUS_OK: Color32 = Color32::from_rgb(72, 184, 132); // #48B884
const STATUS_DANGER: Color32 = Color32::from_rgb(229, 107, 111); // #E56B6F
const STATUS_DANGER_BG: Color32 = Color32::from_rgb(68, 30, 34);
const STATUS_DANGER_HOVER_BG: Color32 = Color32::from_rgb(104, 42, 48);
const STATUS_DANGER_ACTIVE_BG: Color32 = Color32::from_rgb(54, 22, 26);
const STATUS_DANGER_BORDER_HOVER: Color32 = Color32::from_rgb(246, 136, 140);

const GRID_LINE: Color32 = Color32::from_rgba_premultiplied(35, 36, 36, 38);
const RULER_GOLD: Color32 = Color32::from_rgb(245, 194, 73);
const RULER_LABEL_BG: Color32 = Color32::from_rgba_premultiplied(14, 16, 21, 224);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ThemePreset {
    #[default]
    DarkAtelier,
    Midnight,
    AtelierLight,
}

impl ThemePreset {
    pub const ALL: [Self; 3] = [Self::DarkAtelier, Self::Midnight, Self::AtelierLight];

    pub fn label(self) -> &'static str {
        match self {
            Self::DarkAtelier => "Dark Atelier",
            Self::Midnight => "Midnight",
            Self::AtelierLight => "Atelier Light",
        }
    }

    pub fn preview_surface(self) -> Color32 {
        match self {
            Self::DarkAtelier => BG_CANVAS,
            Self::Midnight => Color32::from_rgb(10, 12, 17),
            Self::AtelierLight => Color32::from_rgb(236, 238, 242),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum AccentPreset {
    #[default]
    Brass,
    Sapphire,
    Emerald,
    Crimson,
    Amethyst,
    Copper,
}

impl AccentPreset {
    pub const ALL: [Self; 6] = [
        Self::Brass,
        Self::Sapphire,
        Self::Emerald,
        Self::Crimson,
        Self::Amethyst,
        Self::Copper,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Brass => "Brass",
            Self::Sapphire => "Sapphire",
            Self::Emerald => "Emerald",
            Self::Crimson => "Crimson",
            Self::Amethyst => "Amethyst",
            Self::Copper => "Copper",
        }
    }

    pub fn swatch_color(self) -> Color32 {
        match self {
            Self::Brass => ACCENT_BRASS,
            Self::Sapphire => ACCENT_SAPPHIRE,
            Self::Emerald => Color32::from_rgb(63, 181, 132),
            Self::Crimson => Color32::from_rgb(222, 93, 104),
            Self::Amethyst => Color32::from_rgb(155, 123, 234),
            Self::Copper => Color32::from_rgb(217, 130, 76),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThemePalette {
    pub is_light: bool,
    pub bg_canvas: Color32,
    pub bg_panel: Color32,
    pub bg_panel_translucent: Color32,
    pub bg_card: Color32,
    pub bg_elevated: Color32,
    pub widget_hovered_bg: Color32,
    pub bg_input: Color32,
    pub border_subtle: Color32,
    pub border_strong: Color32,
    pub accent: Color32,
    pub accent_hover: Color32,
    pub accent_active: Color32,
    pub accent_border_hover: Color32,
    pub accent_bg: Color32,
    pub accent_secondary: Color32,
    pub accent_secondary_bg: Color32,
    pub accent_secondary_hover_bg: Color32,
    pub accent_secondary_active_bg: Color32,
    pub accent_secondary_border_hover: Color32,
    pub text_primary: Color32,
    pub text_muted: Color32,
    pub text_on_accent: Color32,
    pub status_ok: Color32,
    pub status_danger: Color32,
    pub status_danger_bg: Color32,
    pub status_danger_hover_bg: Color32,
    pub status_danger_active_bg: Color32,
    pub status_danger_border_hover: Color32,
    pub hp_bar_ok: Color32,
    pub hp_bar_mid: Color32,
    pub hp_bar_low: Color32,
    pub grid_line: Color32,
    pub ruler_gold: Color32,
    pub ruler_label_bg: Color32,
}

impl Default for ThemePalette {
    fn default() -> Self {
        Self::for_presets(ThemePreset::DarkAtelier, AccentPreset::Brass)
    }
}

impl ThemePalette {
    pub fn for_presets(theme: ThemePreset, accent: AccentPreset) -> Self {
        let mut p = match theme {
            ThemePreset::DarkAtelier => Self {
                is_light: false,
                bg_canvas: BG_CANVAS,
                bg_panel: BG_PANEL,
                bg_panel_translucent: BG_PANEL_TRANSLUCENT,
                bg_card: BG_CARD,
                bg_elevated: BG_ELEVATED,
                widget_hovered_bg: WIDGET_HOVERED_BG,
                bg_input: BG_INPUT,
                border_subtle: BORDER_SUBTLE,
                border_strong: BORDER_STRONG,
                accent: ACCENT_BRASS,
                accent_hover: ACCENT_BRASS_HOVER,
                accent_active: ACCENT_BRASS_ACTIVE,
                accent_border_hover: ACCENT_BRASS_BORDER_HOVER,
                accent_bg: ACCENT_BRASS_BG,
                accent_secondary: ACCENT_SAPPHIRE,
                accent_secondary_bg: ACCENT_SAPPHIRE_BG,
                accent_secondary_hover_bg: ACCENT_SAPPHIRE_HOVER_BG,
                accent_secondary_active_bg: ACCENT_SAPPHIRE_ACTIVE_BG,
                accent_secondary_border_hover: ACCENT_SAPPHIRE_BORDER_HOVER,
                text_primary: TEXT_PRIMARY,
                text_muted: TEXT_MUTED,
                text_on_accent: TEXT_ON_ACCENT,
                status_ok: STATUS_OK,
                status_danger: STATUS_DANGER,
                status_danger_bg: STATUS_DANGER_BG,
                status_danger_hover_bg: STATUS_DANGER_HOVER_BG,
                status_danger_active_bg: STATUS_DANGER_ACTIVE_BG,
                status_danger_border_hover: STATUS_DANGER_BORDER_HOVER,
                hp_bar_ok: STATUS_OK,
                hp_bar_mid: ACCENT_BRASS,
                hp_bar_low: STATUS_DANGER,
                grid_line: GRID_LINE,
                ruler_gold: RULER_GOLD,
                ruler_label_bg: RULER_LABEL_BG,
            },
            ThemePreset::Midnight => Self {
                is_light: false,
                bg_canvas: Color32::from_rgb(10, 12, 17),
                bg_panel: Color32::from_rgb(16, 19, 28),
                bg_panel_translucent: Color32::from_rgba_premultiplied(15, 18, 27, 238),
                bg_card: Color32::from_rgb(23, 28, 40),
                bg_elevated: Color32::from_rgb(32, 39, 56),
                widget_hovered_bg: Color32::from_rgb(42, 51, 71),
                bg_input: Color32::from_rgb(8, 10, 15),
                border_subtle: Color32::from_rgb(39, 47, 66),
                border_strong: Color32::from_rgb(59, 70, 97),
                accent: ACCENT_BRASS,
                accent_hover: ACCENT_BRASS_HOVER,
                accent_active: ACCENT_BRASS_ACTIVE,
                accent_border_hover: ACCENT_BRASS_BORDER_HOVER,
                accent_bg: ACCENT_BRASS_BG,
                accent_secondary: ACCENT_SAPPHIRE,
                accent_secondary_bg: ACCENT_SAPPHIRE_BG,
                accent_secondary_hover_bg: ACCENT_SAPPHIRE_HOVER_BG,
                accent_secondary_active_bg: ACCENT_SAPPHIRE_ACTIVE_BG,
                accent_secondary_border_hover: ACCENT_SAPPHIRE_BORDER_HOVER,
                text_primary: Color32::from_rgb(237, 241, 247),
                text_muted: Color32::from_rgb(142, 154, 178),
                text_on_accent: TEXT_ON_ACCENT,
                status_ok: STATUS_OK,
                status_danger: STATUS_DANGER,
                status_danger_bg: STATUS_DANGER_BG,
                status_danger_hover_bg: STATUS_DANGER_HOVER_BG,
                status_danger_active_bg: STATUS_DANGER_ACTIVE_BG,
                status_danger_border_hover: STATUS_DANGER_BORDER_HOVER,
                hp_bar_ok: STATUS_OK,
                hp_bar_mid: ACCENT_BRASS,
                hp_bar_low: STATUS_DANGER,
                grid_line: GRID_LINE,
                ruler_gold: RULER_GOLD,
                ruler_label_bg: Color32::from_rgba_premultiplied(8, 10, 15, 232),
            },
            ThemePreset::AtelierLight => Self {
                is_light: true,
                bg_canvas: Color32::from_rgb(236, 238, 242),
                bg_panel: Color32::from_rgb(247, 248, 250),
                bg_panel_translucent: Color32::from_rgba_premultiplied(234, 235, 237, 242),
                bg_card: Color32::from_rgb(255, 255, 255),
                bg_elevated: Color32::from_rgb(230, 233, 240),
                widget_hovered_bg: Color32::from_rgb(216, 221, 232),
                bg_input: Color32::from_rgb(255, 255, 255),
                border_subtle: Color32::from_rgb(207, 213, 224),
                border_strong: Color32::from_rgb(169, 179, 196),
                accent: Color32::from_rgb(184, 128, 36),
                accent_hover: Color32::from_rgb(201, 145, 52),
                accent_active: Color32::from_rgb(156, 106, 24),
                accent_border_hover: Color32::from_rgb(138, 92, 18),
                accent_bg: Color32::from_rgb(250, 240, 217),
                accent_secondary: Color32::from_rgb(46, 109, 224),
                accent_secondary_bg: Color32::from_rgb(228, 238, 253),
                accent_secondary_hover_bg: Color32::from_rgb(206, 224, 252),
                accent_secondary_active_bg: Color32::from_rgb(185, 211, 251),
                accent_secondary_border_hover: Color32::from_rgb(36, 89, 189),
                text_primary: Color32::from_rgb(27, 32, 43),
                text_muted: Color32::from_rgb(91, 100, 117),
                text_on_accent: Color32::from_rgb(255, 255, 255),
                status_ok: Color32::from_rgb(30, 138, 91),
                status_danger: Color32::from_rgb(198, 61, 69),
                status_danger_bg: Color32::from_rgb(253, 236, 238),
                status_danger_hover_bg: Color32::from_rgb(250, 214, 218),
                status_danger_active_bg: Color32::from_rgb(245, 191, 198),
                status_danger_border_hover: Color32::from_rgb(181, 47, 55),
                hp_bar_ok: Color32::from_rgb(104, 214, 160),
                hp_bar_mid: Color32::from_rgb(236, 188, 92),
                hp_bar_low: Color32::from_rgb(242, 136, 142),
                grid_line: Color32::from_rgba_premultiplied(25, 30, 40, 42),
                ruler_gold: Color32::from_rgb(168, 114, 18),
                ruler_label_bg: Color32::from_rgba_premultiplied(236, 236, 236, 236),
            },
        };

        let light = p.is_light;
        let (acc, hov, act, b_hov, bg, on_acc) = match accent {
            AccentPreset::Brass if !light => (
                ACCENT_BRASS,
                ACCENT_BRASS_HOVER,
                ACCENT_BRASS_ACTIVE,
                ACCENT_BRASS_BORDER_HOVER,
                ACCENT_BRASS_BG,
                TEXT_ON_ACCENT,
            ),
            AccentPreset::Brass => (
                Color32::from_rgb(184, 128, 36),
                Color32::from_rgb(201, 145, 52),
                Color32::from_rgb(156, 106, 24),
                Color32::from_rgb(138, 92, 18),
                Color32::from_rgb(250, 240, 217),
                Color32::WHITE,
            ),
            AccentPreset::Sapphire if !light => (
                ACCENT_SAPPHIRE,
                Color32::from_rgb(107, 160, 248),
                Color32::from_rgb(56, 114, 218),
                Color32::from_rgb(142, 184, 255),
                ACCENT_SAPPHIRE_BG,
                Color32::WHITE,
            ),
            AccentPreset::Sapphire => (
                Color32::from_rgb(46, 109, 224),
                Color32::from_rgb(66, 128, 240),
                Color32::from_rgb(36, 89, 189),
                Color32::from_rgb(29, 72, 156),
                Color32::from_rgb(228, 238, 253),
                Color32::WHITE,
            ),
            AccentPreset::Emerald if !light => (
                Color32::from_rgb(63, 181, 132),
                Color32::from_rgb(90, 201, 154),
                Color32::from_rgb(46, 150, 106),
                Color32::from_rgb(122, 224, 180),
                Color32::from_rgb(22, 54, 42),
                TEXT_ON_ACCENT,
            ),
            AccentPreset::Emerald => (
                Color32::from_rgb(30, 138, 91),
                Color32::from_rgb(42, 160, 108),
                Color32::from_rgb(22, 112, 74),
                Color32::from_rgb(16, 89, 58),
                Color32::from_rgb(224, 245, 236),
                Color32::WHITE,
            ),
            AccentPreset::Crimson if !light => (
                Color32::from_rgb(222, 93, 104),
                Color32::from_rgb(236, 120, 130),
                Color32::from_rgb(192, 68, 80),
                Color32::from_rgb(248, 152, 160),
                Color32::from_rgb(66, 26, 32),
                Color32::WHITE,
            ),
            AccentPreset::Crimson => (
                Color32::from_rgb(196, 56, 68),
                Color32::from_rgb(214, 72, 84),
                Color32::from_rgb(166, 42, 52),
                Color32::from_rgb(138, 32, 42),
                Color32::from_rgb(252, 231, 234),
                Color32::WHITE,
            ),
            AccentPreset::Amethyst if !light => (
                Color32::from_rgb(155, 123, 234),
                Color32::from_rgb(176, 148, 244),
                Color32::from_rgb(128, 96, 206),
                Color32::from_rgb(202, 180, 252),
                Color32::from_rgb(46, 34, 74),
                Color32::WHITE,
            ),
            AccentPreset::Amethyst => (
                Color32::from_rgb(118, 76, 206),
                Color32::from_rgb(136, 94, 222),
                Color32::from_rgb(96, 58, 176),
                Color32::from_rgb(78, 46, 148),
                Color32::from_rgb(238, 231, 252),
                Color32::WHITE,
            ),
            AccentPreset::Copper if !light => (
                Color32::from_rgb(217, 130, 76),
                Color32::from_rgb(232, 152, 100),
                Color32::from_rgb(188, 104, 54),
                Color32::from_rgb(245, 180, 136),
                Color32::from_rgb(64, 38, 24),
                TEXT_ON_ACCENT,
            ),
            AccentPreset::Copper => (
                Color32::from_rgb(186, 98, 44),
                Color32::from_rgb(204, 114, 58),
                Color32::from_rgb(156, 78, 32),
                Color32::from_rgb(130, 62, 24),
                Color32::from_rgb(251, 236, 226),
                Color32::WHITE,
            ),
        };
        p.accent = acc;
        p.accent_hover = hov;
        p.accent_active = act;
        p.accent_border_hover = b_hov;
        p.accent_bg = bg;
        p.text_on_accent = on_acc;

        let (sec, sec_bg, sec_hov, sec_act, sec_b_hov) = match accent {
            AccentPreset::Brass if !light => (
                ACCENT_SAPPHIRE,
                ACCENT_SAPPHIRE_BG,
                ACCENT_SAPPHIRE_HOVER_BG,
                ACCENT_SAPPHIRE_ACTIVE_BG,
                ACCENT_SAPPHIRE_BORDER_HOVER,
            ),
            AccentPreset::Brass => (
                Color32::from_rgb(46, 109, 224),
                Color32::from_rgb(228, 238, 253),
                Color32::from_rgb(206, 224, 252),
                Color32::from_rgb(185, 211, 251),
                Color32::from_rgb(36, 89, 189),
            ),
            AccentPreset::Sapphire if !light => (
                Color32::from_rgb(56, 178, 172),
                Color32::from_rgb(18, 52, 54),
                Color32::from_rgb(28, 78, 80),
                Color32::from_rgb(14, 40, 42),
                Color32::from_rgb(104, 214, 208),
            ),
            AccentPreset::Sapphire => (
                Color32::from_rgb(20, 138, 132),
                Color32::from_rgb(224, 246, 244),
                Color32::from_rgb(200, 237, 234),
                Color32::from_rgb(178, 228, 224),
                Color32::from_rgb(14, 108, 104),
            ),
            AccentPreset::Emerald if !light => (
                Color32::from_rgb(212, 163, 79),
                Color32::from_rgb(64, 49, 25),
                Color32::from_rgb(92, 70, 34),
                Color32::from_rgb(50, 38, 19),
                Color32::from_rgb(242, 204, 128),
            ),
            AccentPreset::Emerald => (
                Color32::from_rgb(176, 122, 32),
                Color32::from_rgb(250, 240, 217),
                Color32::from_rgb(244, 227, 188),
                Color32::from_rgb(237, 214, 162),
                Color32::from_rgb(138, 92, 18),
            ),
            AccentPreset::Crimson if !light => (
                Color32::from_rgb(217, 148, 94),
                Color32::from_rgb(66, 42, 26),
                Color32::from_rgb(96, 62, 38),
                Color32::from_rgb(52, 33, 20),
                Color32::from_rgb(245, 184, 138),
            ),
            AccentPreset::Crimson => (
                Color32::from_rgb(181, 104, 52),
                Color32::from_rgb(252, 238, 227),
                Color32::from_rgb(246, 222, 203),
                Color32::from_rgb(240, 207, 180),
                Color32::from_rgb(142, 78, 36),
            ),
            AccentPreset::Amethyst if !light => (
                Color32::from_rgb(212, 116, 180),
                Color32::from_rgb(62, 28, 52),
                Color32::from_rgb(90, 42, 76),
                Color32::from_rgb(48, 22, 40),
                Color32::from_rgb(242, 158, 214),
            ),
            AccentPreset::Amethyst => (
                Color32::from_rgb(168, 74, 137),
                Color32::from_rgb(249, 231, 243),
                Color32::from_rgb(242, 209, 231),
                Color32::from_rgb(234, 189, 219),
                Color32::from_rgb(132, 54, 106),
            ),
            AccentPreset::Copper if !light => (
                Color32::from_rgb(73, 168, 162),
                Color32::from_rgb(22, 50, 50),
                Color32::from_rgb(34, 76, 74),
                Color32::from_rgb(16, 38, 38),
                Color32::from_rgb(120, 208, 202),
            ),
            AccentPreset::Copper => (
                Color32::from_rgb(37, 127, 122),
                Color32::from_rgb(226, 245, 243),
                Color32::from_rgb(203, 236, 232),
                Color32::from_rgb(182, 226, 221),
                Color32::from_rgb(26, 98, 94),
            ),
        };
        p.accent_secondary = sec;
        p.accent_secondary_bg = sec_bg;
        p.accent_secondary_hover_bg = sec_hov;
        p.accent_secondary_active_bg = sec_act;
        p.accent_secondary_border_hover = sec_b_hov;

        p.hp_bar_mid = if light {
            Color32::from_rgb(
                ((u16::from(acc.r()) * 9 + 255 * 11) / 20) as u8,
                ((u16::from(acc.g()) * 9 + 255 * 11) / 20) as u8,
                ((u16::from(acc.b()) * 9 + 255 * 11) / 20) as u8,
            )
        } else {
            acc
        };
        p
    }
}

thread_local! {
    static ACTIVE_PALETTE: Cell<ThemePalette> =
        Cell::new(ThemePalette::for_presets(ThemePreset::DarkAtelier, AccentPreset::Brass));
}

pub fn palette() -> ThemePalette {
    ACTIVE_PALETTE.with(Cell::get)
}

pub fn set_active_palette(theme: ThemePreset, accent: AccentPreset) {
    ACTIVE_PALETTE.with(|cell| cell.set(ThemePalette::for_presets(theme, accent)));
}

pub fn bg_canvas() -> Color32 {
    palette().bg_canvas
}

pub fn bg_panel() -> Color32 {
    palette().bg_panel
}

pub fn bg_card() -> Color32 {
    palette().bg_card
}

pub fn bg_elevated() -> Color32 {
    palette().bg_elevated
}

pub fn bg_input() -> Color32 {
    palette().bg_input
}

pub fn border_subtle() -> Color32 {
    palette().border_subtle
}

pub fn border_strong() -> Color32 {
    palette().border_strong
}

pub fn accent() -> Color32 {
    palette().accent
}

pub fn accent_bg() -> Color32 {
    palette().accent_bg
}

pub fn accent_secondary() -> Color32 {
    palette().accent_secondary
}

pub fn accent_secondary_bg() -> Color32 {
    palette().accent_secondary_bg
}

pub fn text_primary() -> Color32 {
    palette().text_primary
}

pub fn text_muted() -> Color32 {
    palette().text_muted
}

pub fn text_on_accent() -> Color32 {
    palette().text_on_accent
}

pub fn status_ok() -> Color32 {
    palette().status_ok
}

pub fn status_danger() -> Color32 {
    palette().status_danger
}

pub fn status_danger_bg() -> Color32 {
    palette().status_danger_bg
}

pub fn grid_line() -> Color32 {
    palette().grid_line
}

pub fn ruler_gold() -> Color32 {
    palette().ruler_gold
}

pub fn ruler_label_bg() -> Color32 {
    palette().ruler_label_bg
}

pub fn hp_bar_fill(ratio: f32) -> Color32 {
    let p = palette();
    if ratio > 0.5 {
        p.hp_bar_ok
    } else if ratio > 0.25 {
        p.hp_bar_mid
    } else {
        p.hp_bar_low
    }
}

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
    set_active_palette(ThemePreset::DarkAtelier, AccentPreset::Brass);
    ctx.set_fonts(build_font_definitions());
    install_style(ctx);
}

/// Applies a curated theme and accent preset live onto an egui context.
pub fn apply_appearance(ctx: &egui::Context, theme: ThemePreset, accent: AccentPreset) {
    set_active_palette(theme, accent);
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

    let p = palette();
    let mut visuals = if p.is_light {
        Visuals::light()
    } else {
        Visuals::dark()
    };
    visuals.panel_fill = p.bg_panel;
    visuals.window_fill = p.bg_card;
    visuals.extreme_bg_color = p.bg_input;
    visuals.faint_bg_color = p.bg_elevated;
    visuals.code_bg_color = p.bg_input;
    visuals.window_corner_radius = CornerRadius::same(RADIUS_SUBCARD);
    visuals.window_stroke = Stroke::new(1.0_f32, p.border_subtle);
    visuals.menu_corner_radius = CornerRadius::same(RADIUS_SUBCARD);
    visuals.override_text_color = None;
    visuals.weak_text_alpha = 0.4;
    visuals.hyperlink_color = p.accent_secondary;
    visuals.warn_fg_color = p.accent;
    visuals.error_fg_color = p.status_danger;

    visuals.selection.bg_fill = p.accent_bg;
    visuals.selection.stroke = Stroke::new(1.0_f32, p.accent);

    let r = CornerRadius::same(RADIUS_CONTROL);
    visuals.widgets.noninteractive.bg_fill = p.bg_card;
    visuals.widgets.noninteractive.weak_bg_fill = p.bg_card;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, p.border_subtle);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, p.text_primary);
    visuals.widgets.noninteractive.corner_radius = r;
    visuals.widgets.noninteractive.expansion = 0.0;

    visuals.widgets.inactive.bg_fill = p.bg_elevated;
    visuals.widgets.inactive.weak_bg_fill = p.bg_elevated;
    visuals.widgets.inactive.bg_stroke = Stroke::NONE;
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, p.text_primary);
    visuals.widgets.inactive.corner_radius = r;
    visuals.widgets.inactive.expansion = 0.0;

    visuals.widgets.hovered.bg_fill = p.widget_hovered_bg;
    visuals.widgets.hovered.weak_bg_fill = p.widget_hovered_bg;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, p.accent);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, p.text_primary);
    visuals.widgets.hovered.corner_radius = r;
    visuals.widgets.hovered.expansion = 0.0;

    visuals.widgets.active.bg_fill = p.accent_bg;
    visuals.widgets.active.weak_bg_fill = p.accent_bg;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, p.accent);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, p.accent);
    visuals.widgets.active.corner_radius = r;
    visuals.widgets.active.expansion = 0.0;

    visuals.widgets.open.bg_fill = p.bg_elevated;
    visuals.widgets.open.weak_bg_fill = p.bg_elevated;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0_f32, p.border_strong);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0_f32, p.text_primary);
    visuals.widgets.open.corner_radius = r;
    visuals.widgets.open.expansion = 0.0;

    style.visuals = visuals;
    ctx.set_global_style(style);
}

pub fn card_frame() -> Frame {
    let p = palette();
    Frame::NONE
        .fill(p.bg_card)
        .stroke(Stroke::new(1.0_f32, p.border_subtle))
        .corner_radius(CornerRadius::same(RADIUS_CARD))
        .inner_margin(Margin::same(MARGIN_CARD))
}

pub fn hud_pill_frame() -> Frame {
    let p = palette();
    let shadow_alpha = if p.is_light { 42 } else { 110 };
    Frame::NONE
        .fill(p.bg_panel_translucent)
        .stroke(Stroke::new(1.0_f32, p.border_strong))
        .corner_radius(CornerRadius::same(RADIUS_CARD))
        .shadow(Shadow {
            offset: [0, 4],
            blur: 14,
            spread: 0,
            color: Color32::from_rgba_premultiplied(0, 0, 0, shadow_alpha),
        })
        .inner_margin(Margin::symmetric(10, 6))
}

pub fn subcard_frame() -> Frame {
    let p = palette();
    Frame::NONE
        .fill(p.bg_panel)
        .stroke(Stroke::new(1.0_f32, p.border_subtle))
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
    let p = palette();
    Frame::NONE
        .fill(p.bg_card)
        .stroke(Stroke::new(1.0_f32, p.border_subtle))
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
    let p = palette();
    let border = if selected {
        p.text_primary
    } else {
        p.border_subtle
    };
    ThemedButton {
        text: WidgetText::from(""),
        inactive_fill: swatch,
        inactive_stroke: border,
        hover_fill: swatch,
        hover_stroke: p.text_primary,
        active_fill: swatch,
        active_stroke: p.text_primary,
        text_color: p.text_primary,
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
    build_icon_job(icon, text, 28.0, semibold_family(), palette().accent)
}

pub fn section_title(text: &str) -> RichText {
    RichText::new(text)
        .family(semibold_family())
        .size(15.0)
        .color(palette().text_primary)
}

pub fn section_icon_title(icon: &str, text: &str) -> WidgetText {
    build_icon_job(icon, text, 15.0, semibold_family(), palette().text_primary)
}

pub fn icon_text(icon: &str, text: &str) -> WidgetText {
    build_icon_job(icon, text, 13.5, FontFamily::Proportional, Color32::PLACEHOLDER)
}

pub fn muted_icon(icon: &str, text: &str) -> WidgetText {
    build_icon_job(icon, text, 13.0, FontFamily::Proportional, palette().text_muted)
}

pub fn accent_icon(icon: &str) -> WidgetText {
    build_icon_job(icon, "", 14.5, FontFamily::Proportional, palette().accent)
}

pub fn muted(text: impl Into<String>) -> RichText {
    RichText::new(text.into()).size(12.5).color(palette().text_muted)
}

pub fn mono(text: impl Into<String>) -> RichText {
    RichText::new(text.into())
        .family(FontFamily::Monospace)
        .size(12.5)
        .color(palette().text_primary)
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
    let p = palette();
    let text = WidgetText::from(RichText::new(label.into()).size(11.5).color(p.text_primary));
    ThemedButton {
        text,
        inactive_fill: p.bg_elevated,
        inactive_stroke: p.border_strong,
        hover_fill: p.widget_hovered_bg,
        hover_stroke: p.accent,
        active_fill: p.accent_bg,
        active_stroke: p.accent,
        text_color: p.text_primary,
        stroke_width: 1.0_f32,
        min_size: None,
        corner_radius: None,
        wrap_mode: None,
    }
}

pub fn primary_button(icon: &str, label: &str) -> ThemedButton {
    let p = palette();
    let text = build_icon_job(icon, label, 13.5, semibold_family(), p.text_on_accent);
    ThemedButton {
        text,
        inactive_fill: p.accent,
        inactive_stroke: p.accent,
        hover_fill: p.accent_hover,
        hover_stroke: p.accent_border_hover,
        active_fill: p.accent_active,
        active_stroke: p.accent_border_hover,
        text_color: p.text_on_accent,
        stroke_width: 1.0_f32,
        min_size: None,
        corner_radius: None,
        wrap_mode: None,
    }
}

pub fn secondary_accent_button(icon: &str, label: &str) -> ThemedButton {
    let p = palette();
    let text = build_icon_job(icon, label, 13.5, semibold_family(), p.text_primary);
    ThemedButton {
        text,
        inactive_fill: p.accent_secondary_bg,
        inactive_stroke: p.accent_secondary,
        hover_fill: p.accent_secondary_hover_bg,
        hover_stroke: p.accent_secondary_border_hover,
        active_fill: p.accent_secondary_active_bg,
        active_stroke: p.accent_secondary_border_hover,
        text_color: p.text_primary,
        stroke_width: 1.0_f32,
        min_size: None,
        corner_radius: None,
        wrap_mode: None,
    }
}

pub fn danger_button(icon: &str, label: &str) -> ThemedButton {
    let p = palette();
    let text = build_icon_job(icon, label, 13.5, semibold_family(), p.status_danger);
    ThemedButton {
        text,
        inactive_fill: p.status_danger_bg,
        inactive_stroke: p.status_danger,
        hover_fill: p.status_danger_hover_bg,
        hover_stroke: p.status_danger_border_hover,
        active_fill: p.status_danger_active_bg,
        active_stroke: p.status_danger_border_hover,
        text_color: p.status_danger,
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

    #[test]
    fn presets_and_accents_apply_live_and_preserve_contrast() {
        let default_p = ThemePalette::default();
        assert_eq!(default_p.bg_canvas, BG_CANVAS);
        assert_eq!(default_p.bg_panel, BG_PANEL);
        assert_eq!(default_p.accent, ACCENT_BRASS);
        assert_eq!(default_p.text_primary, TEXT_PRIMARY);

        let lum = |c: Color32| {
            0.2126 * f32::from(c.r()) + 0.7152 * f32::from(c.g()) + 0.0722 * f32::from(c.b())
        };
        for theme in ThemePreset::ALL {
            let brass_sec = ThemePalette::for_presets(theme, AccentPreset::Brass).accent_secondary;
            for accent in AccentPreset::ALL {
                let p = ThemePalette::for_presets(theme, accent);
                assert_ne!(p.bg_canvas, p.text_primary);
                assert_ne!(p.accent_secondary, p.accent);
                if accent != AccentPreset::Brass {
                    assert_ne!(
                        p.accent_secondary, brass_sec,
                        "secondary accent should adapt for {theme:?}/{accent:?}"
                    );
                }
                assert!(
                    (lum(p.bg_canvas) - lum(p.text_primary)).abs() > 140.0,
                    "low canvas/text contrast for {theme:?}/{accent:?}"
                );
                assert!(
                    (lum(p.accent) - lum(p.text_on_accent)).abs() > 60.0,
                    "low accent/on-accent contrast for {theme:?}/{accent:?}"
                );
                assert!(
                    (lum(p.accent_secondary_bg) - lum(p.text_primary)).abs() > 100.0,
                    "low secondary button contrast for {theme:?}/{accent:?}"
                );
            }
        }

        let ctx = egui::Context::default();
        install(&ctx);
        assert!(ctx.global_style().visuals.dark_mode);
        assert_eq!(ctx.global_style().visuals.panel_fill, BG_PANEL);

        apply_appearance(&ctx, ThemePreset::AtelierLight, AccentPreset::Emerald);
        let light_p = palette();
        assert!(!ctx.global_style().visuals.dark_mode);
        assert_eq!(ctx.global_style().visuals.panel_fill, light_p.bg_panel);
        assert_eq!(ctx.global_style().visuals.selection.stroke.color, light_p.accent);
        assert_eq!(accent(), light_p.accent);
        assert_ne!(light_p.accent, ACCENT_BRASS);

        apply_appearance(&ctx, ThemePreset::Midnight, AccentPreset::Sapphire);
        assert!(ctx.global_style().visuals.dark_mode);
        assert_eq!(bg_panel(), ThemePalette::for_presets(ThemePreset::Midnight, AccentPreset::Sapphire).bg_panel);
        assert_eq!(accent(), ACCENT_SAPPHIRE);
    }
}
