//! Pane-building helpers such as borders, tab rows, and header rendering.
//!
//! DAG overlays and other interfaces can use the same border styles without re-implementing
//! the drawing logic.

use crate::theme::Theme;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::text::Line;
use ratatui::text::Text;
use ratatui::widgets::Paragraph;
use ratatui::widgets::Widget;
use ratatui::widgets::Wrap;

/// Corner style for bordered panes.
///
/// # Intent
/// Offer a switchable glyph set so focused DAG windows can show rounded corners while simpler
/// dialogs keep straight lines when appropriate.
///
/// # Usage
/// ```
/// use yolo_tui_components::pane::{CornerStyle, draw_window_border};
/// // Pass `CornerStyle::Curved` when calling `draw_window_border` to render rounded corners.
/// ```
///
/// # Errors
/// None.
///
/// # Invariants
/// Always maps to the set of unicode box-drawing characters expected by `draw_window_border`.
///
/// # Design Decisions
/// Keeping the enum small and public makes the border API extensible without leaking the
/// glyph-selection logic.
#[derive(Clone, Copy, Debug)]
pub enum CornerStyle {
    /// Standard box-drawing corners (`┌`, `┐`, `└`, `┘`).
    Straight,
    /// Curved box endings (`╭`, `╮`, `╰`, `╯`).
    Curved,
}

fn draw_horizontal_border(
    area: Rect,
    buf: &mut Buffer,
    style: ratatui::style::Style,
    top: bool,
    corner_style: CornerStyle,
) {
    if area.height == 0 || area.width == 0 {
        return;
    }
    let (corner_left, corner_right) = match (top, corner_style) {
        (true, CornerStyle::Curved) => ('╭', '╮'),
        (false, CornerStyle::Curved) => ('╰', '╯'),
        (true, CornerStyle::Straight) => ('┌', '┐'),
        (false, CornerStyle::Straight) => ('└', '┘'),
    };
    buf.set_string(area.x, area.y, corner_left.to_string(), style);
    if area.width > 1 {
        buf.set_string(
            area.x + area.width.saturating_sub(1),
            area.y,
            corner_right.to_string(),
            style,
        );
        for x in area.x + 1..area.x + area.width.saturating_sub(1) {
            buf.set_string(x, area.y, "─", style);
        }
    }
}

fn draw_vertical_border(area: Rect, buf: &mut Buffer, style: ratatui::style::Style) {
    if area.height <= 2 || area.width == 0 {
        return;
    }
    for y in area.y + 1..area.y + area.height.saturating_sub(1) {
        buf.set_string(area.x, y, "│", style);
    }
}

/// Draw a bordered window with an optional header line.
///
/// # Intent
/// Reuse the DAG overlay border style across multiple panes without copying the buffer logic.
/// # Usage
/// ```
/// use ratatui::buffer::Buffer;
/// use ratatui::layout::Rect;
/// use ratatui::text::Line;
/// use yolo_tui_components::pane::{CornerStyle, draw_window_border};
/// use yolo_tui_components::theme::Theme;
/// let mut buf = Buffer::empty(Rect::new(0, 0, 10, 5));
/// draw_window_border(
///     Rect::new(0, 0, 10, 5),
///     Some(Line::from("header")),
///     true,
///     &mut buf,
///     &Theme::default(),
///     CornerStyle::Curved,
/// );
/// ```
/// # Errors
/// None.
/// # Invariants
/// Guarantees the border uses the style produced by the provided `Theme`.
/// # Design Decisions
/// Wraps the existing `draw_window_border` helper to keep the rendering consistent while
/// exposing a shared API.
pub fn draw_window_border<'a>(
    area: Rect,
    header_line: Option<Line<'a>>,
    focus: bool,
    buf: &mut Buffer,
    theme: &Theme,
    corner_style: CornerStyle,
) {
    if area.width < 2 || area.height < 2 {
        return;
    }

    let style = theme.border_style(focus);
    let top = Rect::new(area.x, area.y, area.width, 1);
    let bottom = Rect::new(
        area.x,
        area.y + area.height.saturating_sub(1),
        area.width,
        1,
    );
    draw_horizontal_border(top, buf, style, true, corner_style);
    draw_horizontal_border(bottom, buf, style, false, corner_style);
    draw_vertical_border(Rect::new(area.x, area.y, 1, area.height), buf, style);
    draw_vertical_border(
        Rect::new(
            area.x + area.width.saturating_sub(1),
            area.y,
            1,
            area.height,
        ),
        buf,
        style,
    );

    if let Some(line) = header_line
        && area.width > 2
    {
        let text_area = Rect::new(area.x + 1, area.y, area.width.saturating_sub(2), 1);
        Paragraph::new(Text::from(vec![line]))
            .wrap(Wrap { trim: false })
            .render(text_area, buf);
    }
}
