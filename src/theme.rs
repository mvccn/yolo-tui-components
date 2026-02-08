//! Visual tokens for Codex TUI panes, borders, and scrollbars.
//!
//! Centralizing colors here keeps the look consistent between the main UI and the DAG overlay.

use ratatui::style::Color;
use ratatui::style::Modifier;
use ratatui::style::Style;

/// Theme tokens for focused and unfocused panes.
///
/// # Intent
/// Capture the colors and modifiers that define the Codex pane aesthetic.
/// # Usage
/// ```
/// use yolo_tui_components::theme::Theme;
/// let theme = Theme::default();
/// let focused = theme.border_style(true);
/// let unfocused = theme.border_style(false);
/// assert_ne!(focused, unfocused);
/// ```
/// # Errors
/// None.
/// # Invariants
/// `active_border`, `inactive_border`, `error_text`, `active_text`, `status_bar_background`, and
/// `status_bar_foreground` are always valid `Color` values.
#[derive(Debug, Clone, Copy)]
pub struct Theme {
    /// Color used for focused borders.
    pub active_border: Color,
    /// Color used for unfocused borders.
    pub inactive_border: Color,
    /// Modifier applied when a pane is focused.
    pub active_modifier: Modifier,
    /// Color used for active scrollbar thumbs.
    pub scroll_thumb_active: Color,
    /// Color used for inactive scrollbar thumbs.
    pub scroll_thumb_inactive: Color,
    /// Track color for active scrollbars.
    pub scroll_track_active: Color,
    /// Track color for inactive scrollbars.
    pub scroll_track_inactive: Color,
    /// Foreground color for error-status cells.
    pub error_text: Color,
    /// Foreground color for active/activated-status cells.
    pub active_text: Color,
    /// Background color for the stylish bottom status bar.
    pub status_bar_background: Color,
    /// Foreground color for the stylish status bar labels and values.
    pub status_bar_foreground: Color,
}

impl Theme {
    /// Return the border style for the focus state.
    ///
    /// # Intent
    /// Make it easy to reuse the same colors without copying `Style` construction.
    /// # Usage
    /// `let style = theme.border_style(true);`
    /// # Errors
    /// None.
    /// # Invariants
    /// Always returns a `Style` with a foreground color set.
    pub fn border_style(&self, focused: bool) -> Style {
        if focused {
            Style::default()
                .fg(self.active_border)
                .add_modifier(self.active_modifier)
        } else {
            Style::default().fg(self.inactive_border)
        }
    }

    /// Choose the color for an active/inactive scroll thumb.
    ///
    /// # Intent
    /// Keep the scrollbar palette aligned with the border colors.
    /// # Usage
    /// `let style = theme.scroll_thumb_style(true);`
    /// # Errors
    /// None.
    /// # Invariants
    /// The returned style uses `fg` but no modifiers.
    pub fn scroll_thumb_style(&self, active: bool) -> Style {
        Style::default().fg(if active {
            self.scroll_thumb_active
        } else {
            self.scroll_thumb_inactive
        })
    }

    /// Choose the color for the scrollbar track (`│` glyphs).
    ///
    /// # Intent
    /// Ensure track colors are consistent with the thumb colors.
    /// # Usage
    /// `let style = theme.scroll_track_style(false);`
    /// # Errors
    /// None.
    pub fn scroll_track_style(&self, active: bool) -> Style {
        Style::default().fg(if active {
            self.scroll_track_active
        } else {
            self.scroll_track_inactive
        })
    }

    /// Style used to draw the stylish status bar background and labels.
    ///
    /// # Intent
    /// Keep the new status bar consistent with the rest of the shared colors.
    /// # Usage
    /// `let status_style = theme.status_bar_style();`
    /// # Errors
    /// None.
    pub fn status_bar_style(&self) -> Style {
        Style::default()
            .fg(self.status_bar_foreground)
            .bg(self.status_bar_background)
    }
}

impl Default for Theme {
    fn default() -> Self {
        Self {
            // Default palette updated to the newer blue-focused yolo TUI look.
            active_border: Color::LightBlue,
            inactive_border: Color::DarkGray,
            active_modifier: Modifier::BOLD,
            scroll_thumb_active: Color::LightBlue,
            scroll_thumb_inactive: Color::DarkGray,
            scroll_track_active: Color::LightBlue,
            scroll_track_inactive: Color::DarkGray,
            error_text: Color::Red,
            active_text: Color::Green,
            status_bar_background: Color::DarkGray,
            status_bar_foreground: Color::White,
        }
    }
}
