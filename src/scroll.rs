//! Scroll helpers that provide deterministic scrollbar rendering and offset tracking.
//!
//! These utilities abstract the mechanics of paginated views so the DAG overlay and future panes
//! all move their viewports the same way.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::widgets::Scrollbar;
use ratatui::widgets::ScrollbarOrientation;
use ratatui::widgets::ScrollbarState;
use ratatui::widgets::StatefulWidget;

/// Supported scrollbar render styles.
///
/// # Intent
/// Keep scrollbar visuals consistent across panes while still allowing a legacy look for older
/// screens.
///
/// # Usage
/// ```
/// use ratatui::{buffer::Buffer, layout::Rect};
/// use yolo_tui_components::scroll::{draw_scroll_bar_with_style, ScrollBarStyle};
/// use yolo_tui_components::theme::Theme;
///
/// let mut buf = Buffer::empty(Rect::new(0, 0, 1, 10));
/// draw_scroll_bar_with_style(
///     Rect::new(0, 0, 1, 10),
///     100,
///     10,
///     0,
///     true,
///     &mut buf,
///     &Theme::default(),
///     ScrollBarStyle::ClassicArrows,
/// );
/// ```
///
/// # Errors
/// None.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ScrollBarStyle {
    /// Matches the older ysql-style scrollbar with arrow anchors and a slim thumb (`▏`).
    ClassicArrows,
    /// The current default: a border-matched track with a small “handle” thumb (no arrow glyphs).
    #[default]
    NotchedHandle,
}

/// Draw a scrollbar directly on the pane's right border (without overwriting corners).
///
/// # Intent
/// Match the newer yolo pane look where the scrollbar lives "on" the border instead of consuming an
/// extra inner column.
///
/// # Usage
/// ```
/// use ratatui::{buffer::Buffer, layout::Rect};
/// use yolo_tui_components::scroll::draw_pane_right_border_scroll_bar;
/// use yolo_tui_components::theme::Theme;
///
/// let pane = Rect::new(0, 0, 10, 6);
/// let mut buf = Buffer::empty(pane);
/// draw_pane_right_border_scroll_bar(pane, 100, 4, 0, true, &mut buf, &Theme::default());
/// ```
///
/// # Errors
/// None.
///
/// # Invariants
/// Does nothing when the pane is too small to host a border (height < 3 or width == 0).
///
/// # Design Decisions
/// The render area excludes the top/bottom rows so curved corners (`╮`, `╯`) remain intact.
pub fn draw_pane_right_border_scroll_bar(
    pane_area: Rect,
    total_lines: i64,
    view_height: i64,
    scroll_offset: i64,
    active: bool,
    buf: &mut Buffer,
    theme: &crate::theme::Theme,
) {
    draw_pane_right_border_scroll_bar_with_style(
        pane_area,
        total_lines,
        view_height,
        scroll_offset,
        active,
        buf,
        theme,
        ScrollBarStyle::default(),
    );
}

/// Draw a styled scrollbar directly on the pane's right border (without overwriting corners).
///
/// # Intent
/// Offer a legacy arrow-based scrollbar on the pane border while keeping the new default look
/// available everywhere.
///
/// # Usage
/// ```
/// use ratatui::{buffer::Buffer, layout::Rect};
/// use yolo_tui_components::scroll::{draw_pane_right_border_scroll_bar_with_style, ScrollBarStyle};
/// use yolo_tui_components::theme::Theme;
///
/// let pane = Rect::new(0, 0, 10, 6);
/// let mut buf = Buffer::empty(pane);
/// draw_pane_right_border_scroll_bar_with_style(
///     pane,
///     100,
///     4,
///     0,
///     true,
///     &mut buf,
///     &Theme::default(),
///     ScrollBarStyle::ClassicArrows,
/// );
/// ```
///
/// # Errors
/// None.
#[allow(clippy::too_many_arguments)]
pub fn draw_pane_right_border_scroll_bar_with_style(
    pane_area: Rect,
    total_lines: i64,
    view_height: i64,
    scroll_offset: i64,
    active: bool,
    buf: &mut Buffer,
    theme: &crate::theme::Theme,
    style: ScrollBarStyle,
) {
    if pane_area.width == 0 || pane_area.height < 3 {
        return;
    }

    // Draw over the border column, excluding corners so we don't overwrite `╮`/`╯` or `┐`/`┘`.
    let x = pane_area.x + pane_area.width.saturating_sub(1);
    let inner_height = pane_area.height.saturating_sub(2);
    if inner_height == 0 {
        return;
    }
    let scroll_area = Rect::new(x, pane_area.y + 1, 1, inner_height);
    draw_scroll_bar_with_style(
        scroll_area,
        total_lines,
        view_height,
        scroll_offset,
        active,
        buf,
        theme,
        style,
    );
}

/// Tracks a vertical scroll position for content with a known height.
///
/// # Intent
/// Give every pane a shared API for clamping offsets, paging, and jumping to the end.
/// # Usage
/// ```
/// use yolo_tui_components::scroll::ScrollState;
/// let mut state = ScrollState::new();
/// state.scroll_down(1);
/// state.clamp(100, 20);
/// ```
/// # Errors
/// None.
/// # Invariants
/// Maintains a non-negative offset.
/// # Design Decisions
/// Uses `i64` to match the existing DAG overlay semantics, keeping unsigned wrapping bugs at bay.
#[derive(Debug, Clone, Copy)]
pub struct ScrollState {
    /// Current scroll offset (measured in rows).
    pub offset: i64,
}

impl Default for ScrollState {
    fn default() -> Self {
        Self::new()
    }
}

impl ScrollState {
    /// Create a new scroll state starting at zero.
    ///
    /// # Intent
    /// Open new scroll controls at the top of the content.
    /// # Usage
    /// `let mut state = ScrollState::new();`
    /// # Errors
    /// None.
    /// # Invariants
    /// `offset` starts at zero.
    pub fn new() -> Self {
        Self { offset: 0 }
    }

    /// Scroll upward by `amount` rows.
    ///
    /// # Intent
    /// Provide a stable API for the up-key handler.
    /// # Usage
    /// `state.scroll_up(1);`
    /// # Errors
    /// None.
    /// # Invariants
    /// Does not wrap below zero.
    pub fn scroll_up(&mut self, amount: i64) {
        self.offset = (self.offset - amount).max(0);
    }

    /// Scroll downward by `amount` rows.
    ///
    /// # Intent
    /// Move the viewport down while respecting the maximum offset.
    /// # Usage
    /// `state.scroll_down(1);`
    /// # Errors
    /// None.
    /// # Invariants
    /// Does not exceed `total_lines - view_height`.
    pub fn scroll_down(&mut self, amount: i64) {
        self.offset += amount;
    }

    /// Clamp the offset to stay within the available content.
    ///
    /// # Intent
    /// Keep scrolling within bounds after resizing or filtering.
    /// # Usage
    /// `state.clamp(total_lines, view_height);`
    /// # Errors
    /// None.
    /// # Invariants
    /// Ensures `offset` is between `0` and `max(total_lines - view_height, 0)`.
    pub fn clamp(&mut self, total_lines: i64, view_height: i64) {
        let visible = view_height.max(0);
        let max_offset = (total_lines - visible).max(0);
        self.offset = self.offset.clamp(0, max_offset);
    }

    /// Jump to the bottom of the content.
    ///
    /// # Intent
    /// Keep follow-bottom behavior simple for logs or event tables.
    /// # Usage
    /// `state.jump_to_end(total_lines, view_height);`
    /// # Errors
    /// None.
    /// # Invariants
    /// Sets `offset` to `max(total_lines - view_height, 0)`.
    pub fn jump_to_end(&mut self, total_lines: i64, view_height: i64) {
        let visible = view_height.max(0);
        self.offset = (total_lines - visible).max(0);
    }
}

/// Draw a vertical scrollbar that mirrors `tui`’s fancy bars.
///
/// # Intent
/// Share the same scrollbar glyphs and colors so every pane’s scrollbar matches the DAG overlay.
/// # Usage
/// ```
/// use ratatui::{buffer::Buffer, layout::Rect};
/// use yolo_tui_components::scroll::draw_scroll_bar;
/// use yolo_tui_components::theme::Theme;
/// let mut buf = Buffer::empty(Rect::new(0, 0, 1, 10));
/// draw_scroll_bar(
///     Rect::new(0, 0, 1, 10),
///     100,
///     10,
///     0,
///     true,
///     &mut buf,
///     &Theme::default(),
/// );
/// ```
/// # Errors
/// None.
/// # Invariants
/// Does nothing when there are zero visible rows.
/// # Design Decisions
/// Renders `ratatui::widgets::Scrollbar` so the thumb remains slim and the track/arrow glyphs stay consistent with the ysql UI.
pub fn draw_scroll_bar(
    area: Rect,
    total_lines: i64,
    view_height: i64,
    scroll_offset: i64,
    active: bool,
    buf: &mut Buffer,
    theme: &crate::theme::Theme,
) {
    draw_scroll_bar_with_style(
        area,
        total_lines,
        view_height,
        scroll_offset,
        active,
        buf,
        theme,
        ScrollBarStyle::default(),
    );
}

/// Draw a vertical scrollbar with a configurable glyph style.
///
/// # Intent
/// Allow apps to opt into the legacy arrow scrollbar while keeping a single default look for new
/// panes.
///
/// # Usage
/// ```
/// use ratatui::{buffer::Buffer, layout::Rect};
/// use yolo_tui_components::scroll::{draw_scroll_bar_with_style, ScrollBarStyle};
/// use yolo_tui_components::theme::Theme;
///
/// let mut buf = Buffer::empty(Rect::new(0, 0, 1, 10));
/// draw_scroll_bar_with_style(
///     Rect::new(0, 0, 1, 10),
///     100,
///     10,
///     0,
///     true,
///     &mut buf,
///     &Theme::default(),
///     ScrollBarStyle::NotchedHandle,
/// );
/// ```
///
/// # Errors
/// None.
///
/// # Invariants
/// Does nothing when there are zero visible rows.
///
/// # Design Decisions
/// Still uses `ratatui::widgets::Scrollbar` so thumb sizing tracks Ratatui fixes across versions.
#[allow(clippy::too_many_arguments)]
pub fn draw_scroll_bar_with_style(
    area: Rect,
    total_lines: i64,
    view_height: i64,
    scroll_offset: i64,
    active: bool,
    buf: &mut Buffer,
    theme: &crate::theme::Theme,
    style: ScrollBarStyle,
) {
    if area.width == 0 || area.height == 0 || view_height <= 0 || total_lines <= 0 {
        return;
    }

    let total = total_lines.max(0) as usize;
    let view = view_height.max(0) as usize;
    if total == 0 || view == 0 || total <= view {
        return;
    }

    let max_position = total.saturating_sub(view);
    let max_position = max_position.min(i64::MAX as usize) as i64;
    let offset = scroll_offset.max(0).min(max_position) as usize;

    let (scrollbar, mut state) = match style {
        ScrollBarStyle::ClassicArrows => (
            Scrollbar::new(ScrollbarOrientation::VerticalRight)
                .begin_symbol(Some("↑"))
                .end_symbol(Some("↓"))
                .track_symbol(Some("│"))
                .thumb_symbol("▏")
                .track_style(theme.scroll_track_style(active))
                .thumb_style(theme.scroll_thumb_style(active))
                .begin_style(theme.scroll_track_style(active))
                .end_style(theme.scroll_track_style(active)),
            ScrollbarState::new(total)
                .position(offset)
                .viewport_content_length(view),
        ),
        ScrollBarStyle::NotchedHandle => (
            Scrollbar::new(ScrollbarOrientation::VerticalRight)
                .begin_symbol(None)
                .end_symbol(None)
                .track_symbol(Some("│"))
                // Use a right-half block so the thumb reads as a small “handle” on the border.
                .thumb_symbol("▐")
                .track_style(theme.border_style(active))
                .thumb_style(theme.border_style(active)),
            ScrollbarState::new(total)
                .position(offset)
                .viewport_content_length(view),
        ),
    };

    scrollbar.render(area, buf, &mut state);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::Theme;
    use ratatui::buffer::Buffer;
    use ratatui::layout::Rect;
    use ratatui::style::Style;

    #[test]
    fn clamp_respects_bounds() {
        let mut state = ScrollState::new();
        state.scroll_down(20);
        state.clamp(20, 5);
        assert_eq!(state.offset, 15);
    }

    #[test]
    fn scroll_up_never_negative() {
        let mut state = ScrollState::new();
        state.scroll_up(1);
        assert_eq!(state.offset, 0);
    }

    #[test]
    fn jump_to_end_uses_height() {
        let mut state = ScrollState::new();
        state.jump_to_end(100, 10);
        assert_eq!(state.offset, 90);
    }

    #[test]
    fn draw_scroll_bar_handles_empty() {
        let mut buf = Buffer::empty(Rect::new(0, 0, 0, 0));
        draw_scroll_bar(
            Rect::new(0, 0, 0, 0),
            0,
            0,
            0,
            false,
            &mut buf,
            &Theme::default(),
        );
    }

    #[test]
    fn classic_scroll_bar_renders_arrows() {
        let theme = Theme::default();
        let mut buf = Buffer::empty(Rect::new(0, 0, 1, 5));
        draw_scroll_bar_with_style(
            Rect::new(0, 0, 1, 5),
            100,
            5,
            0,
            true,
            &mut buf,
            &theme,
            ScrollBarStyle::ClassicArrows,
        );
        assert_eq!(buf[(0, 0)].symbol(), "↑");
        assert_eq!(buf[(0, 4)].symbol(), "↓");
    }

    #[test]
    fn notched_scroll_bar_has_no_arrows() {
        let theme = Theme::default();
        let mut buf = Buffer::empty(Rect::new(0, 0, 1, 5));
        draw_scroll_bar_with_style(
            Rect::new(0, 0, 1, 5),
            100,
            5,
            0,
            true,
            &mut buf,
            &theme,
            ScrollBarStyle::NotchedHandle,
        );
        assert_ne!(buf[(0, 0)].symbol(), "↑");
        assert_ne!(buf[(0, 4)].symbol(), "↓");
    }

    #[test]
    fn pane_border_scroll_bar_keeps_corners() {
        let theme = Theme::default();
        let pane = Rect::new(0, 0, 6, 6);
        let mut buf = Buffer::empty(pane);

        // Seed the top-right/bottom-right cells with corner glyphs; the border-aware scrollbar must
        // not overwrite them.
        buf.set_string(5, 0, "╮", Style::default());
        buf.set_string(5, 5, "╯", Style::default());

        draw_pane_right_border_scroll_bar(pane, 100, 4, 0, true, &mut buf, &theme);
        assert_eq!(buf[(5, 0)].symbol(), "╮");
        assert_eq!(buf[(5, 5)].symbol(), "╯");
    }
}
