//! Status-line helpers that keep the footer consistent across screens.
//!
//! This module wraps the `Paragraph` rendering so every app draws connection info, mode hints,
//! and shortcuts the same way.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Color;
use ratatui::style::Modifier;
use ratatui::style::Style;
use ratatui::text::Line;
use ratatui::text::Span;
use ratatui::text::Text;
use ratatui::widgets::Paragraph;
use ratatui::widgets::Widget;
use ratatui::widgets::Wrap;

/// Render a single status line into the provided buffer.
///
/// # Intent
/// Reuse the DAG overlay footer rendering without duplicating the `Paragraph` logic.
/// # Usage
/// ```
/// use ratatui::{buffer::Buffer, layout::Rect, text::Line};
/// use yolo_tui_components::status::render_status_line;
/// let mut buf = Buffer::empty(Rect::new(0, 0, 10, 1));
/// render_status_line(Rect::new(0, 0, 10, 1), Line::from("hello"), &mut buf);
/// ```
/// # Errors
/// None.
/// # Invariants
/// Does nothing if the area has zero width or height.
/// # Design Decisions
/// Keeps the buffer-based rendering (instead of a `Frame`) so it can be used inside custom
/// drawing flows like the DAG overlay.
pub fn render_status_line(area: Rect, line: Line<'_>, buf: &mut Buffer) {
    if area.width == 0 || area.height == 0 {
        return;
    }

    Paragraph::new(Text::from(line))
        .wrap(Wrap { trim: false })
        .render(area, buf);
}

/// Segment rendered inside the stylish status bar.
///
/// # Intent
/// Provide a compact representation of status labels/values that can be styled consistently.
/// # Usage
/// ```
/// use yolo_tui_components::status::{render_status_bar, StatusBarSegment};
/// use yolo_tui_components::theme::Theme;
/// use ratatui::{buffer::Buffer, layout::Rect, style::Color};
/// let mut buf = Buffer::empty(Rect::new(0, 0, 10, 2));
/// let segments = [StatusBarSegment::new("mode", "ready", None)];
/// render_status_bar(Rect::new(0, 0, 10, 2), &segments, &Theme::default(), &mut buf);
/// ```
/// # Errors
/// None.
/// # Invariants
/// `label` and `value` are borrowed for the lifetime of the render call.
#[derive(Debug, Clone, Copy)]
pub struct StatusBarSegment<'a> {
    /// Label describing the segment.
    pub label: &'a str,
    /// Value displayed after the label.
    pub value: &'a str,
    /// Accent color used for the value text. Falls back to the theme’s status foreground color.
    pub accent: Option<Color>,
}

impl<'a> StatusBarSegment<'a> {
    /// Helper constructor.
    ///
    /// # Intent
    /// Keep inline creation simple for most status bar calls.
    /// # Usage
    /// `StatusBarSegment::new("mode", "ready", Some(Color::Green))`
    /// # Errors
    /// None.
    pub fn new(label: &'a str, value: &'a str, accent: Option<Color>) -> Self {
        Self {
            label,
            value,
            accent,
        }
    }
}

/// Render a stylish status bar inside the provided rectangle.
///
/// # Intent
/// Surface a slick footer with separators, background fill, and accent colors so every screen can
/// reuse the same bottom-line presentation.
/// # Usage
/// ```
/// use yolo_tui_components::status::{render_status_bar, StatusBarSegment};
/// use yolo_tui_components::theme::Theme;
/// use ratatui::{buffer::Buffer, layout::Rect, style::Color};
/// let segments = [
///     StatusBarSegment::new("conn", "ready", Some(Color::Green)),
///     StatusBarSegment::new("pane", "events", None),
/// ];
/// let mut buf = Buffer::empty(Rect::new(0, 0, 20, 2));
/// render_status_bar(Rect::new(0, 0, 20, 2), &segments, &Theme::default(), &mut buf);
/// ```
/// # Errors
/// Does nothing when the provided `area` has zero width or height.
/// # Invariants
/// Always fills `area` with the theme’s status bar background before rendering the segments.
/// # Design Decisions
/// Uses `Paragraph` rendering (with an explicit background fill) so overlays can draw the bar
/// inside the existing buffer-based flow without extra widgets.
pub fn render_status_bar(
    area: Rect,
    segments: &[StatusBarSegment<'_>],
    theme: &crate::theme::Theme,
    buf: &mut Buffer,
) {
    if area.width == 0 || area.height == 0 {
        return;
    }

    let background = theme.status_bar_style();
    let blank_row = " ".repeat(area.width as usize);
    for row in area.y..area.y.saturating_add(area.height) {
        buf.set_stringn(area.x, row, &blank_row, area.width as usize, background);
    }

    let mut spans = Vec::new();
    for (idx, segment) in segments.iter().enumerate() {
        if idx > 0 {
            spans.push(Span::styled(" | ", background.add_modifier(Modifier::DIM)));
        }

        if !segment.label.is_empty() {
            spans.push(Span::styled(
                format!("{}:", segment.label),
                background.add_modifier(Modifier::BOLD),
            ));
            spans.push(Span::raw(" "));
        }

        let accent = segment.accent.unwrap_or(theme.status_bar_foreground);
        spans.push(Span::styled(
            segment.value,
            Style::default()
                .fg(accent)
                .bg(theme.status_bar_background)
                .add_modifier(Modifier::BOLD),
        ));
        spans.push(Span::raw(" "));
    }

    Paragraph::new(Text::from(Line::from(spans)))
        .wrap(Wrap { trim: false })
        .render(area, buf);
}
