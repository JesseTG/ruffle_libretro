//! Makes the UI look like Windows XP, in its default blue.
//!
//! The named colors are XP's [system colors]. The other values are from [WPF's copy of the theme].
//!
//! [system colors]: https://www.brethorsting.com/blog/2007/12/windows-system-colors/
//! [WPF's copy of the theme]: https://github.com/dotnet/wpf/blob/main/src/Microsoft.DotNet.Wpf/src/Themes/PresentationFramework.Luna/Themes/Luna.NormalColor.xaml

use egui::{Color32, Context, CornerRadius, Frame, Margin, Shadow, Stroke, Style, vec2};
use egui_elements::gradient::DEFAULT_GRADIENT_STRENGTH;
use egui_elements::theme::{ThemeColors, ThemeSpacing, ThemeVisuals, Typography};
use egui_elements::visuals::{ButtonVisuals, ComboBoxVisuals, FrameVisuals, TextEditVisuals};
use egui_elements::{Fill, GradientDir, Theme, ThemeKind, ThemeVariant};

/// Text on [`HIGHLIGHT`]. egui-elements has no slot for it.
pub const HIGHLIGHT_TEXT: Color32 = Color32::WHITE;

const ACTIVE_CAPTION: Color32 = Color32::from_rgb(0, 84, 227);
const BUTTON_FACE: Color32 = Color32::from_rgb(236, 233, 216);
const BUTTON_LIGHT: Color32 = Color32::from_rgb(241, 239, 226);
/// Also the color of disabled text.
const BUTTON_SHADOW: Color32 = Color32::from_rgb(172, 168, 153);
const HIGHLIGHT: Color32 = Color32::from_rgb(49, 106, 197);
/// Also the color of menus.
const WINDOW: Color32 = Color32::WHITE;
const WINDOW_TEXT: Color32 = Color32::BLACK;

const BUTTON_BORDER: Color32 = Color32::from_rgb(0, 60, 116);
const BUTTON_BORDER_HOVERED: Color32 = Color32::from_rgb(248, 183, 59);
const FIELD_BORDER: Color32 = Color32::from_rgb(127, 157, 185);
const GROUP_BORDER: Color32 = Color32::from_rgb(208, 208, 191);

const DROP_SHADOW: Shadow = Shadow {
    offset: [3, 3],
    blur: 4,
    spread: 0,
    color: Color32::from_black_alpha(0x71),
};

/// Has every widget in `ctx` use the theme.
pub fn install(ctx: &Context) {
    luna().install(ctx);
    ctx.global_style_mut(|style| {
        // egui-elements makes this so long that menus feel slow.
        style.animation_time = Style::default().animation_time;
        // By default, widgets also react to the mouse if it's only near them.
        style.interaction.interact_radius = 0.0;
        // By default, a drag can scroll past the end, as on a Mac.
        style.spacing.scroll.kinetic.rubber_band = false;
    });
}

// Only menus use this so far, so the slots that they don't need are untested.
fn luna() -> Theme {
    let button = ButtonVisuals {
        text: WINDOW_TEXT,
        bg: Fill::vertical(Color32::WHITE, Color32::from_rgb(240, 240, 234)),
        bg_hover: Fill::vertical(Color32::WHITE, Color32::from_rgb(240, 240, 234)),
        bg_click: Fill::vertical(Color32::from_rgb(230, 230, 224), Color32::from_rgb(226, 226, 218)),
        bg_selected: Fill::solid(HIGHLIGHT),
        border: line(BUTTON_BORDER),
        border_hover: line(BUTTON_BORDER_HOVERED),
        border_click: line(BUTTON_BORDER),
        corner_radius: CornerRadius::same(3),
        shadow: Shadow::NONE,
    };
    let group = FrameVisuals {
        bg: Fill::solid(BUTTON_FACE),
        bg_hover: Fill::solid(BUTTON_LIGHT),
        bg_click: Fill::solid(BUTTON_FACE),
        bg_selected: Fill::solid(HIGHLIGHT),
        border: line(GROUP_BORDER),
        border_hover: line(GROUP_BORDER),
        border_click: line(GROUP_BORDER),
        corner_radius: CornerRadius::same(4),
        shadow: Shadow::NONE,
    };
    let list = FrameVisuals {
        bg: Fill::solid(WINDOW),
        bg_click: Fill::solid(WINDOW),
        border: line(FIELD_BORDER),
        border_hover: line(FIELD_BORDER),
        border_click: line(FIELD_BORDER),
        corner_radius: CornerRadius::ZERO,
        ..group
    };
    let spacing = ThemeSpacing {
        xs: 2.0,
        sm: 4.0,
        md: 7.0,
        lg: 11.0,
        xl: 18.0,
    };

    Theme {
        dark: false,
        image_tint_recommended: false,
        kind: ThemeKind::Custom("Luna".to_string()),
        variant: ThemeVariant::Solid,
        gradient_strength: DEFAULT_GRADIENT_STRENGTH,
        gradient_dir: GradientDir::TopDown,
        colors: ThemeColors {
            title_bar: ACTIVE_CAPTION,
            bg: BUTTON_FACE,
            widget_bg: WINDOW,
            hover: BUTTON_LIGHT,
            text: WINDOW_TEXT,
            text_muted: BUTTON_SHADOW,
            highlight: HIGHLIGHT,
            border: BUTTON_SHADOW,
            accent: HIGHLIGHT,
            // XP has no system colors for these, so they're from its palette of 16 colors.
            error: Color32::from_rgb(255, 0, 0),
            warning: Color32::from_rgb(128, 128, 0),
            success: Color32::from_rgb(0, 128, 0),
            info: Color32::from_rgb(0, 0, 255),
        },
        visuals: ThemeVisuals {
            button_visuals: button,
            label_visuals: ButtonVisuals {
                bg: Fill::solid(Color32::TRANSPARENT),
                bg_hover: Fill::solid(Color32::TRANSPARENT),
                bg_click: Fill::solid(Color32::TRANSPARENT),
                border: Stroke::NONE,
                border_hover: Stroke::NONE,
                border_click: Stroke::NONE,
                corner_radius: CornerRadius::ZERO,
                ..button
            },
            combo_box_visuals: ComboBoxVisuals {
                bg: Fill::solid(WINDOW),
                icon: WINDOW_TEXT,
                bg_hover: Fill::solid(WINDOW),
                bg_open: Fill::solid(WINDOW),
                popup_bg: WINDOW,
                popup_border: line(WINDOW_TEXT),
                border: line(FIELD_BORDER),
                border_hover: line(FIELD_BORDER),
                border_open: line(FIELD_BORDER),
                corner_radius: CornerRadius::ZERO,
                shadow: Shadow::NONE,
            },
            text_edit_visuals: TextEditVisuals {
                text: WINDOW_TEXT,
                bg: Fill::solid(WINDOW),
                border: line(FIELD_BORDER),
                border_hover: line(FIELD_BORDER),
                border_open: line(FIELD_BORDER),
                corner_radius: CornerRadius::ZERO,
                shadow: Shadow::NONE,
            },
            frame1_visuals: group,
            frame2_visuals: list,
        },
        // XP's font is Tahoma, which we can't ship, so egui's own font stands in.
        // TODO: Use a free look-alike. It'll likely be one of these:
        // https://freebies.fluxes.com/blog/best-free-fonts-alternatives-to-tahoma/
        typography: Typography {
            very_small: 10.0,
            small: 11.0,
            normal: 12.0,
            large: 13.0,
            very_large: 14.0,
            heading: 16.0,
        },
        spacing,
        window_frame: Frame {
            inner_margin: spacing.margin(spacing.lg),
            outer_margin: Margin::ZERO,
            fill: WINDOW,
            stroke: line(BUTTON_SHADOW),
            corner_radius: CornerRadius::ZERO,
            shadow: DROP_SHADOW,
        },
        frame1: frame(group, spacing.margin(spacing.lg)),
        frame2: frame(list, spacing.margin(spacing.xs)),
        corner_radius: 0,
        inner_margin: 11,
        outer_margin: 0,
        button_padding: vec2(10.0, 4.0),
    }
}

fn line(color: Color32) -> Stroke {
    Stroke::new(1.0, color)
}

/// What `visuals` look like while nothing happens to them.
fn frame(visuals: FrameVisuals, inner_margin: Margin) -> Frame {
    Frame {
        inner_margin,
        outer_margin: Margin::ZERO,
        fill: visuals.bg.to_solid(),
        stroke: visuals.border,
        corner_radius: visuals.corner_radius,
        shadow: visuals.shadow,
    }
}
