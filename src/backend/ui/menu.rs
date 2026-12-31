//! The menu that a right click opens. Ruffle decides what's in it.

use egui::containers::scroll_area::ScrollSource;
use egui::text::{LayoutJob, TextWrapping};
use egui::{
    Align, Color32, Context, FontId, Id, LayerId, Layout, Painter, Popup, PopupCloseBehavior, PopupKind, Pos2, Rangef,
    Rect, ScrollArea, Sense, Ui, Vec2, pos2, vec2,
};
use egui_elements::Theme;
use ruffle_core::{ContextMenuItem, PlayerEvent};

use super::theme::HIGHLIGHT_TEXT;

// XP's sizes, in pixels.
const PADDING: f32 = 2.0;
/// Between an item's left edge and its text. The tick goes here.
const GUTTER: f32 = 17.0;
/// Between an item's text and its right edge.
const TEXT_RIGHT: f32 = 14.0;
/// Above and below an item's text.
const TEXT_PADDING: f32 = 2.0;
const SEPARATOR_HEIGHT: f32 = 9.0;
/// The top of each of the tick's columns.
const TICK: [f32; 7] = [2.0, 3.0, 4.0, 3.0, 2.0, 1.0, 0.0];
const TICK_LEFT: f32 = 4.0;
const TICK_COLUMN: Vec2 = vec2(1.0, 3.0);

/// What closed a menu.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Closed {
    /// The user picked the item with this index.
    Picked(usize),
    Dismissed,
}

pub struct ContextMenu {
    items: Vec<ContextMenuItem>,
    /// Where the mouse was when it opened the menu.
    cursor: Pos2,
    /// Every menu has its own, or else egui would give it the size of the last one.
    id: Id,
    /// Where the menu is, once egui has measured it.
    rect: Rect,
    /// Set if the user closed the menu in the last frame.
    pub closed: Option<Closed>,
    /// The release of the button that opened the menu. The movie gets it once the menu closes.
    pub release: Option<PlayerEvent>,
}

impl ContextMenu {
    pub fn new(ctx: &Context, items: Vec<ContextMenuItem>, cursor: Pos2) -> Self {
        Self {
            items,
            cursor,
            id: Id::unique(("context_menu", ctx.cumulative_pass_nr())),
            rect: Rect::from_pos(cursor),
            closed: None,
            release: None,
        }
    }

    pub fn contains(&self, x: f64, y: f64) -> bool {
        self.rect.contains(pos2(x as f32, y as f32))
    }

    pub fn show(&mut self, ctx: &Context) {
        let stage = ctx.content_rect();
        let theme = Theme::current(ctx);
        let frame = theme.window_frame.inner_margin(PADDING);

        if ctx.read_response(self.id).is_none() {
            // egui only measures a new menu. With this it runs the UI again, which draws the menu in the same frame.
            ctx.request_discard("measured the context menu");
        }

        let position = place(self.cursor, self.rect.size(), stage);
        let popup = Popup::new(self.id, ctx.clone(), position, LayerId::background())
            .kind(PopupKind::Menu)
            .align_alternatives(&[])
            .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
            .layout(Layout::top_down_justified(Align::Min))
            .frame(frame)
            .show(|ui| {
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                ui.set_max_height(stage.height() - frame.total_margin().sum().y);
                ScrollArea::vertical()
                    .scroll_source(ScrollSource::ALL)
                    .min_scrolled_height(0.0)
                    .show(ui, |ui| self.show_items(ui, &theme))
                    .inner
            });
        let Some(popup) = popup else {
            return;
        };

        self.rect = popup.response.rect;
        self.closed = match popup.inner {
            Some(index) => Some(Closed::Picked(index)),
            None => popup.response.should_close().then_some(Closed::Dismissed),
        };
        if self.closed.is_some() {
            // Likewise, this draws the frame without the menu.
            ctx.request_discard("closed the context menu");
        }
    }

    /// Returns the index of the item that the user picked, if they did.
    fn show_items(&self, ui: &mut Ui, theme: &Theme) -> Option<usize> {
        let mut picked = None;
        for (index, item) in self.items.iter().enumerate() {
            // Ruffle also puts one before the first item.
            if item.separator_before && index > 0 {
                show_separator(ui, theme);
            }
            if show_item(ui, theme, item) {
                picked = Some(index);
            }
        }
        picked
    }
}

/// Where the top left corner of a menu goes, so that the stage's edges don't cut it off.
fn place(cursor: Pos2, size: Vec2, stage: Rect) -> Pos2 {
    let place = |cursor: f32, size: f32, stage: Rangef| {
        if cursor + size <= stage.max {
            cursor
        } else if cursor - size >= stage.min {
            cursor - size
        } else {
            (stage.max - size).max(stage.min)
        }
    };

    pos2(
        place(cursor.x, size.x, stage.x_range()),
        place(cursor.y, size.y, stage.y_range()),
    )
}

/// Returns whether the user picked the item.
fn show_item(ui: &mut Ui, theme: &Theme, item: &ContextMenuItem) -> bool {
    // Ruffle disables a setting that's already on. Flash Player only ticks it.
    let enabled = item.enabled || item.checked;

    let font = FontId::proportional(theme.typography.normal);
    let mut text = LayoutJob::simple_singleline(item.caption.clone(), font, Color32::PLACEHOLDER);
    text.wrap = TextWrapping::truncate_at_width(ui.available_width() - GUTTER - TEXT_RIGHT);
    let text = ui.painter().layout_job(text);

    let size = text.size() + vec2(GUTTER + TEXT_RIGHT, 2.0 * TEXT_PADDING);
    let sense = if enabled { Sense::CLICK } else { Sense::hover() };
    let (rect, response) = ui.allocate_at_least(size.ceil(), sense);

    let highlighted = enabled && response.hovered();
    let color = match (enabled, highlighted) {
        (false, _) => theme.colors.text_muted,
        (true, false) => theme.colors.text,
        (true, true) => HIGHLIGHT_TEXT,
    };
    if highlighted {
        ui.painter().rect_filled(rect, 0, theme.colors.highlight);
    }
    if item.checked {
        paint_tick(ui.painter(), rect, color);
    }
    ui.painter().galley(rect.min + vec2(GUTTER, TEXT_PADDING), text, color);

    response.clicked()
}

fn show_separator(ui: &mut Ui, theme: &Theme) {
    let (rect, _) = ui.allocate_at_least(vec2(0.0, SEPARATOR_HEIGHT), Sense::hover());
    let line = Rect::from_center_size(rect.center(), vec2(rect.width() - 2.0, 1.0));
    ui.painter().rect_filled(line, 0, theme.colors.border);
}

/// The font may not have a tick, and XP's is a pixel font's anyway.
fn paint_tick(painter: &Painter, item: Rect, color: Color32) {
    let height = TICK[2] + TICK_COLUMN.y;
    let corner = pos2(item.left() + TICK_LEFT, (item.center().y - height / 2.0).round());

    for (column, top) in TICK.into_iter().enumerate() {
        let position = corner + vec2(column as f32, top);
        painter.rect_filled(Rect::from_min_size(position, TICK_COLUMN), 0, color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn place_keeps_menus_on_the_stage() {
        let stage = Rect::from_min_size(Pos2::ZERO, vec2(550.0, 400.0));
        let menu = vec2(100.0, 150.0);
        let cases = [
            ("in the middle", (200.0, 100.0), menu, (200.0, 100.0)),
            ("just fits", (450.0, 250.0), menu, (450.0, 250.0)),
            ("right edge", (451.0, 100.0), menu, (351.0, 100.0)),
            ("bottom edge", (200.0, 251.0), menu, (200.0, 101.0)),
            ("bottom right corner", (550.0, 400.0), menu, (450.0, 250.0)),
            ("no side has room", (200.0, 100.0), vec2(400.0, 350.0), (150.0, 50.0)),
            ("larger than the stage", (200.0, 100.0), vec2(600.0, 500.0), (0.0, 0.0)),
        ];

        for (case, cursor, size, expected) in cases {
            assert_eq!(place(cursor.into(), size, stage), expected.into(), "{case}");
        }
    }
}
