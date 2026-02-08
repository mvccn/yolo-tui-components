//! Tab bar helpers for switching entire body layouts in a shared TUI.
//!
//! This module keeps tab hitboxes and layout math centralized so panes can swap
//! the full body area without re-implementing label sizing or resize guards.

use crate::theme::Theme;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::text::Line;
use ratatui::text::Span;
use ratatui::widgets::Paragraph;
use ratatui::widgets::Widget;
use unicode_width::UnicodeWidthChar;
use unicode_width::UnicodeWidthStr;

/// Tab label metadata for a tab bar.
///
/// # Intent
/// Provide the tab label (and optional short label) used by shared tab bars.
/// # Usage
/// ```
/// use yolo_tui_components::tabs::TabSpec;
/// let _tab = TabSpec::new("Logs");
/// let _short = TabSpec::with_short("Observability", "Obs");
/// ```
/// # Errors
/// None.
/// # Invariants
/// Titles are rendered verbatim unless the tab bar must shorten them to fit.
#[derive(Debug, Clone, Copy)]
pub struct TabSpec<'a> {
    /// Primary label shown when space allows.
    pub title: &'a str,
    /// Optional shorter label for cramped terminals.
    pub short_title: Option<&'a str>,
}

impl<'a> TabSpec<'a> {
    /// Build a tab spec from a title.
    ///
    /// # Intent
    /// Provide a convenient constructor for default labels.
    /// # Usage
    /// ```
    /// use yolo_tui_components::tabs::TabSpec;
    /// let _tab = TabSpec::new("Logs");
    /// ```
    /// # Errors
    /// None.
    pub const fn new(title: &'a str) -> Self {
        Self {
            title,
            short_title: None,
        }
    }

    /// Build a tab spec with a short title for tight layouts.
    ///
    /// # Intent
    /// Allow tabs to specify a fallback label for small widths.
    /// # Usage
    /// ```
    /// use yolo_tui_components::tabs::TabSpec;
    /// let _tab = TabSpec::with_short("Observability", "Obs");
    /// ```
    /// # Errors
    /// None.
    pub const fn with_short(title: &'a str, short_title: &'a str) -> Self {
        Self {
            title,
            short_title: Some(short_title),
        }
    }
}

/// Stateful selection for a tab bar.
///
/// # Intent
/// Track which tab is active so callers can swap the main body view.
/// # Usage
/// ```
/// use yolo_tui_components::tabs::TabsState;
/// let mut state = TabsState::new(0);
/// state.next(3);
/// ```
/// # Errors
/// None.
/// # Invariants
/// The `active` index is always clamped to the available tab count.
#[derive(Debug, Clone, Copy, Default)]
pub struct TabsState {
    /// Zero-based active tab index.
    pub active: usize,
}

impl TabsState {
    /// Create a new tab state with a given active index.
    ///
    /// # Intent
    /// Initialize tab state alongside the view model.
    /// # Usage
    /// ```
    /// use yolo_tui_components::tabs::TabsState;
    /// let _state = TabsState::new(1);
    /// ```
    /// # Errors
    /// None.
    pub const fn new(active: usize) -> Self {
        Self { active }
    }

    /// Move to the next tab, wrapping to zero when needed.
    ///
    /// # Intent
    /// Provide consistent keyboard navigation across tab bars.
    /// # Usage
    /// ```
    /// use yolo_tui_components::tabs::TabsState;
    /// let mut state = TabsState::new(0);
    /// state.next(2);
    /// ```
    /// # Errors
    /// None.
    pub fn next(&mut self, tab_count: usize) {
        if tab_count == 0 {
            self.active = 0;
            return;
        }
        self.active = (self.active + 1) % tab_count;
    }

    /// Move to the previous tab, wrapping to the last entry when needed.
    ///
    /// # Intent
    /// Provide consistent keyboard navigation across tab bars.
    /// # Usage
    /// ```
    /// use yolo_tui_components::tabs::TabsState;
    /// let mut state = TabsState::new(0);
    /// state.prev(2);
    /// ```
    /// # Errors
    /// None.
    pub fn prev(&mut self, tab_count: usize) {
        if tab_count == 0 {
            self.active = 0;
            return;
        }
        self.active = (self.active + tab_count - 1) % tab_count;
    }

    /// Set the active tab, clamping to the available range.
    ///
    /// # Intent
    /// Safely update the active index when tabs change.
    /// # Usage
    /// ```
    /// use yolo_tui_components::tabs::TabsState;
    /// let mut state = TabsState::new(0);
    /// state.set_active(3, 2);
    /// assert_eq!(state.active, 1);
    /// ```
    /// # Errors
    /// None.
    pub fn set_active(&mut self, index: usize, tab_count: usize) {
        if tab_count == 0 {
            self.active = 0;
            return;
        }
        self.active = index.min(tab_count - 1);
    }
}

/// Hitbox for a tab label.
///
/// # Intent
/// Expose click targets for tab switching without recomputing layout.
/// # Usage
/// ```
/// use yolo_tui_components::tabs::TabHitbox;
/// # use ratatui::layout::Rect;
/// let _hitbox = TabHitbox {
///     index: 0,
///     area: Rect::new(0, 0, 10, 1),
/// };
/// ```
/// # Errors
/// None.
/// # Invariants
/// The hitbox area always resides within the tab bar rectangle.
#[derive(Debug, Clone, Copy)]
pub struct TabHitbox {
    /// Zero-based tab index.
    pub index: usize,
    /// Rectangle representing the clickable area.
    pub area: Rect,
}

/// Layout for a tab bar plus the body it controls.
///
/// # Intent
/// Return both the tab bar rectangle and the remaining body area.
/// # Usage
/// ```
/// use yolo_tui_components::tabs::{TabBarLayout, TabHitbox};
/// # use ratatui::layout::Rect;
/// let _layout = TabBarLayout {
///     tab_bar: Rect::new(0, 0, 80, 1),
///     body: Rect::new(0, 1, 80, 23),
///     tabs: vec![TabHitbox { index: 0, area: Rect::new(0, 0, 10, 1) }],
/// };
/// ```
/// # Errors
/// None.
/// # Invariants
/// `tab_bar.height + body.height == area.height` for the area supplied to the renderer.
#[derive(Debug, Clone)]
pub struct TabBarLayout {
    /// Rectangle reserved for the tab bar row.
    pub tab_bar: Rect,
    /// Rectangle reserved for the tab-controlled body area.
    pub body: Rect,
    /// Hitboxes for each tab label in render order.
    pub tabs: Vec<TabHitbox>,
}

/// Configuration for the tab bar layout.
///
/// # Intent
/// Centralize spacing choices so tabs render consistently across screens.
/// # Usage
/// ```
/// use yolo_tui_components::tabs::TabBarOptions;
/// let options = TabBarOptions::default();
/// assert_eq!(options.tab_height, 1);
/// ```
/// # Errors
/// None.
/// # Invariants
/// Padding and gaps are clamped to the available area.
#[derive(Debug, Clone, Copy)]
pub struct TabBarOptions {
    /// Height of the tab bar in rows.
    pub tab_height: u16,
    /// Horizontal padding on both sides of the label.
    pub padding: u16,
    /// Gap between adjacent tabs.
    pub gap: u16,
}

impl Default for TabBarOptions {
    fn default() -> Self {
        Self {
            tab_height: 1,
            padding: 1,
            gap: 1,
        }
    }
}

/// Render a tab bar with default spacing.
///
/// # Intent
/// Provide a shared one-line tab strip that switches the entire body region.
/// # Usage
/// ```
/// use ratatui::buffer::Buffer;
/// use ratatui::layout::Rect;
/// use yolo_tui_components::tabs::{render_tab_bar, TabSpec, TabsState};
/// use yolo_tui_components::theme::Theme;
/// let area = Rect::new(0, 0, 40, 4);
/// let mut buf = Buffer::empty(area);
/// let tabs = [TabSpec::new("Logs"), TabSpec::new("Stats")];
/// let state = TabsState::new(0);
/// let layout = render_tab_bar(area, &tabs, &state, &mut buf, &Theme::default());
/// assert_eq!(layout.body.y, 1);
/// ```
/// # Errors
/// None.
/// # Invariants
/// The returned layout always reserves a single row for the tab bar when space allows.
pub fn render_tab_bar<'a>(
    area: Rect,
    tabs: &[TabSpec<'a>],
    state: &TabsState,
    buf: &mut Buffer,
    theme: &Theme,
) -> TabBarLayout {
    render_tab_bar_with_options(area, tabs, state, buf, theme, TabBarOptions::default())
}

/// Render a tab bar with explicit spacing options.
///
/// # Intent
/// Let callers tune padding or gap sizing while keeping layout consistent.
/// # Usage
/// ```
/// use ratatui::buffer::Buffer;
/// use ratatui::layout::Rect;
/// use yolo_tui_components::tabs::{render_tab_bar_with_options, TabBarOptions, TabSpec, TabsState};
/// use yolo_tui_components::theme::Theme;
/// let area = Rect::new(0, 0, 40, 4);
/// let mut buf = Buffer::empty(area);
/// let tabs = [TabSpec::new("Logs")];
/// let state = TabsState::new(0);
/// let options = TabBarOptions { tab_height: 1, padding: 1, gap: 1 };
/// render_tab_bar_with_options(area, &tabs, &state, &mut buf, &Theme::default(), options);
/// ```
/// # Errors
/// None.
/// # Invariants
/// The returned layout always reserves the requested tab height, clamped to the available area.
pub fn render_tab_bar_with_options<'a>(
    area: Rect,
    tabs: &[TabSpec<'a>],
    state: &TabsState,
    buf: &mut Buffer,
    theme: &Theme,
    options: TabBarOptions,
) -> TabBarLayout {
    let tab_height = options.tab_height.min(area.height);
    let tab_bar = Rect::new(area.x, area.y, area.width, tab_height);
    let body = Rect::new(
        area.x,
        area.y + tab_height,
        area.width,
        area.height.saturating_sub(tab_height),
    );

    let labels = build_labels(tabs, tab_bar.width, options);
    let hitboxes = build_hitboxes(tab_bar, &labels, options);
    if tab_bar.height > 0 && tab_bar.width > 0 {
        render_labels(tab_bar, &labels, *state, buf, theme, options);
    }

    TabBarLayout {
        tab_bar,
        body,
        tabs: hitboxes,
    }
}

#[derive(Debug, Clone)]
struct TabLabel {
    text: String,
    width: u16,
}

fn build_labels(tabs: &[TabSpec<'_>], max_width: u16, options: TabBarOptions) -> Vec<TabLabel> {
    if tabs.is_empty() {
        return Vec::new();
    }

    let tab_count = tabs.len() as u16;
    let mut padding = options.padding;
    let mut gap = options.gap;
    if max_width == 0 {
        padding = 0;
        gap = 0;
    }

    let minimal_fixed = fixed_space(tab_count, padding, gap);
    if minimal_fixed > max_width {
        padding = 0;
        gap = 0;
    }

    let available_for_labels = max_width.saturating_sub(fixed_space(tab_count, padding, gap));
    let mut labels: Vec<String> = tabs.iter().map(|tab| tab.title.to_string()).collect();
    let total_label_width = total_width(&labels);

    if total_label_width > available_for_labels {
        labels = tabs
            .iter()
            .map(|tab| tab.short_title.unwrap_or(tab.title).to_string())
            .collect();
    }

    let total_label_width = total_width(&labels);
    if total_label_width > available_for_labels {
        labels = truncate_labels(labels, available_for_labels);
    }

    labels
        .into_iter()
        .map(|text| TabLabel {
            width: width_of(&text),
            text,
        })
        .collect()
}

fn build_hitboxes(tab_bar: Rect, labels: &[TabLabel], options: TabBarOptions) -> Vec<TabHitbox> {
    if labels.is_empty() || tab_bar.width == 0 || tab_bar.height == 0 {
        return Vec::new();
    }

    let tab_count = labels.len() as u16;
    let mut padding = options.padding;
    let mut gap = options.gap;
    if fixed_space(tab_count, padding, gap) > tab_bar.width {
        padding = 0;
        gap = 0;
    }

    let mut hitboxes = Vec::with_capacity(labels.len());
    let mut cursor = tab_bar.x;
    for (index, label) in labels.iter().enumerate() {
        let padded_width = label.width.saturating_add(padding.saturating_mul(2));
        let remaining = tab_bar
            .width
            .saturating_sub(cursor.saturating_sub(tab_bar.x));
        let width = padded_width.min(remaining);
        let area = Rect::new(cursor, tab_bar.y, width, tab_bar.height);
        hitboxes.push(TabHitbox { index, area });
        cursor = cursor.saturating_add(width).saturating_add(gap);
        if cursor.saturating_sub(tab_bar.x) >= tab_bar.width {
            break;
        }
    }

    hitboxes
}

fn render_labels(
    tab_bar: Rect,
    labels: &[TabLabel],
    state: TabsState,
    buf: &mut Buffer,
    theme: &Theme,
    options: TabBarOptions,
) {
    if labels.is_empty() || tab_bar.width == 0 || tab_bar.height == 0 {
        return;
    }

    let tab_count = labels.len() as u16;
    let mut padding = options.padding;
    let mut gap = options.gap;
    if fixed_space(tab_count, padding, gap) > tab_bar.width {
        padding = 0;
        gap = 0;
    }

    let mut spans = Vec::new();
    for (index, label) in labels.iter().enumerate() {
        let style = theme.border_style(index == state.active);
        let padded = pad_label(&label.text, padding);
        spans.push(Span::styled(padded, style));
        if index + 1 < labels.len() && gap > 0 {
            spans.push(Span::raw(" ".repeat(gap as usize)));
        }
    }

    Paragraph::new(Line::from(spans)).render(tab_bar, buf);
}

fn pad_label(label: &str, padding: u16) -> String {
    if padding == 0 {
        return label.to_string();
    }
    let pad = " ".repeat(padding as usize);
    format!("{pad}{label}{pad}")
}

fn total_width(labels: &[String]) -> u16 {
    labels.iter().map(|label| width_of(label)).sum()
}

fn width_of(text: &str) -> u16 {
    let width = UnicodeWidthStr::width(text);
    width.min(u16::MAX as usize) as u16
}

fn fixed_space(tab_count: u16, padding: u16, gap: u16) -> u16 {
    if tab_count == 0 {
        return 0;
    }
    padding
        .saturating_mul(2)
        .saturating_mul(tab_count)
        .saturating_add(gap.saturating_mul(tab_count.saturating_sub(1)))
}

fn truncate_labels(labels: Vec<String>, available: u16) -> Vec<String> {
    if labels.is_empty() || available == 0 {
        return vec![String::new(); labels.len()];
    }
    let tab_count = labels.len() as u16;
    let per_tab = available / tab_count;
    let remainder = available % tab_count;
    labels
        .into_iter()
        .enumerate()
        .map(|(idx, label)| {
            let extra = if (idx as u16) < remainder { 1 } else { 0 };
            truncate_label(&label, per_tab.saturating_add(extra))
        })
        .collect()
}

fn truncate_label(label: &str, max_width: u16) -> String {
    if max_width == 0 {
        return String::new();
    }
    let label_width = UnicodeWidthStr::width(label);
    let max_width_usize = max_width as usize;
    if label_width <= max_width_usize {
        return label.to_string();
    }
    if max_width_usize <= 3 {
        return label.chars().take(max_width_usize).collect();
    }

    let mut current = 0usize;
    let mut truncated = String::new();
    for ch in label.chars() {
        let ch_width = UnicodeWidthChar::width(ch).unwrap_or(0);
        if current + ch_width > max_width_usize - 3 {
            break;
        }
        truncated.push(ch);
        current += ch_width;
    }
    truncated.push_str("...");
    truncated
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    #[test]
    fn render_tab_bar_splits_body() {
        let area = Rect::new(0, 0, 20, 4);
        let tabs = [TabSpec::new("Logs"), TabSpec::new("Stats")];
        let state = TabsState::new(0);
        let mut buf = Buffer::empty(area);
        let layout = render_tab_bar(area, &tabs, &state, &mut buf, &Theme::default());
        assert_eq!(layout.tab_bar.height, 1);
        assert_eq!(layout.body.y, 1);
        assert_eq!(layout.tabs.len(), 2);
    }

    #[test]
    fn hitboxes_fit_within_tab_bar() {
        let area = Rect::new(0, 0, 12, 3);
        let tabs = [
            TabSpec::with_short("Observability", "Obs"),
            TabSpec::with_short("Configuration", "Cfg"),
        ];
        let state = TabsState::new(1);
        let mut buf = Buffer::empty(area);
        let layout = render_tab_bar(area, &tabs, &state, &mut buf, &Theme::default());
        for hitbox in &layout.tabs {
            assert_eq!(hitbox.area.y, layout.tab_bar.y);
            assert_eq!(hitbox.area.height, layout.tab_bar.height);
            assert!(hitbox.area.x + hitbox.area.width <= layout.tab_bar.x + layout.tab_bar.width);
        }
    }

    #[test]
    fn truncate_label_adds_dots() {
        assert_eq!(truncate_label("Observability", 6), "Obs...");
        assert_eq!(truncate_label("Observability", 2), "Ob");
    }
}
