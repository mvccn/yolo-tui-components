//! Utility helpers such as centered popups for shared dialogs.
//!
//! Provides the `centered_rect` helper that existing dialogs rely on.

use ratatui::layout::Constraint;
use ratatui::layout::Direction;
use ratatui::layout::Layout;
use ratatui::layout::Rect;

/// Center a rectangle inside `area` using percentage-based constraints.
///
/// # Intent
/// Put dialogs or overlays in the middle of the terminal without duplicating layout logic.
/// # Usage
/// ```
/// use ratatui::layout::Rect;
/// use yolo_tui_components::utils::centered_rect;
/// let area = Rect::new(0, 0, 80, 24);
/// let popup = centered_rect(50, 50, area);
/// assert_eq!(popup.width, area.width / 2);
/// ```
/// # Errors
/// None.
/// # Invariants
/// Returns a rect whose width/height equal the percentage of `area`.
/// # Design Decisions
/// Mirrors the helper from the ysql dialog so migration remains straightforward.
pub fn centered_rect(percent_x: u16, percent_y: u16, area: Rect) -> Rect {
    let popup_layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Percentage((100 - percent_y) / 2),
            Constraint::Percentage(percent_y),
            Constraint::Percentage((100 - percent_y) / 2),
        ])
        .split(area);

    Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage((100 - percent_x) / 2),
            Constraint::Percentage(percent_x),
            Constraint::Percentage((100 - percent_x) / 2),
        ])
        .split(popup_layout[1])[1]
}
