//! Standard log pane rendering and navigation helpers.
//!
//! The shared log pane mirrors the vim-style affordances used by the table component:
//!
//! - `/` enters filter mode (case-insensitive substring match).
//! - `d`/`i`/`e` switch between debug/info/error views.
//! - `j`/`k` or arrow keys move the selection.
//! - `PageUp`/`PageDown` page through history.
//! - `y` yanks the selected log line (caller decides how to copy).
//!
//! The renderer highlights timestamps with a dim style and colors log levels so the most
//! important events stand out when the pane is dense.

use crate::pane::{CornerStyle, draw_window_border};
use crate::scroll::draw_pane_right_border_scroll_bar;
use crate::theme::Theme;
use crossterm::event::KeyCode;
use ratatui::Frame;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{Paragraph, Widget};

/// Log levels understood by the shared log pane.
///
/// # Intent
/// Keep level parsing + styling consistent without depending on `tracing`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogLevel {
    /// Error events.
    Error,
    /// Warning events.
    Warn,
    /// Informational events.
    Info,
    /// Debug diagnostics.
    Debug,
    /// Very verbose trace diagnostics.
    Trace,
    /// Unrecognized or missing levels.
    Unknown,
}

impl LogLevel {
    /// Parse a log level from a token.
    pub fn parse(token: &str) -> Self {
        match token.trim().to_ascii_lowercase().as_str() {
            "error" => Self::Error,
            "warn" | "warning" => Self::Warn,
            "info" => Self::Info,
            "debug" => Self::Debug,
            "trace" => Self::Trace,
            _ => Self::Unknown,
        }
    }

    fn verbosity_rank(self) -> u8 {
        match self {
            Self::Error => 1,
            Self::Warn => 2,
            Self::Info => 3,
            Self::Debug => 4,
            Self::Trace => 5,
            Self::Unknown => 3,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Error => "error",
            Self::Warn => "warn",
            Self::Info => "info",
            Self::Debug => "debug",
            Self::Trace => "trace",
            Self::Unknown => "unknown",
        }
    }

    fn allows(self, line_level: LogLevel) -> bool {
        line_level.verbosity_rank() <= self.verbosity_rank()
    }
}

/// Dataset wrapper for the shared log pane.
///
/// # Intent
/// Keep `LogPaneState` storage-agnostic while still enabling selection and yank.
#[derive(Debug)]
pub struct LogPaneDataset<'a> {
    /// Log lines in chronological order.
    pub lines: &'a [String],
}

impl<'a> LogPaneDataset<'a> {
    fn line(&self, idx: usize) -> Option<&str> {
        self.lines.get(idx).map(String::as_str)
    }
}

/// Actions emitted by `LogPaneState`.
///
/// # Intent
/// Surface copy and filter hints without hard-wiring clipboard/status bar logic into
/// the component.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LogPaneAction {
    /// Suggest a status message for filter changes or yank confirmations.
    StatusMessage(String),
    /// Yank the selected log line.
    YankedLine {
        /// Index into the original dataset slice.
        row: usize,
        /// Full text of the selected log line.
        text: String,
    },
}

/// Outcome of processing a key press inside the log pane.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LogPaneKeyOutcome {
    /// The key was not handled by the pane.
    Ignored,
    /// The pane handled the key and optionally emitted an action.
    Handled(Option<LogPaneAction>),
}

/// Interactive state for the shared log pane.
///
/// The log pane stores its own selection, scroll offset, and filter controls so
/// applications can adopt it with a single struct.
#[derive(Clone, Debug)]
pub struct LogPaneState {
    /// Index of the selected row within the filtered view.
    pub selected_row: usize,
    /// Row offset into the filtered view.
    pub row_offset: usize,
    /// Cached viewport height used for paging.
    pub visible_rows: usize,
    /// True when the pane should follow the newest log line.
    pub follow_end: bool,
    /// Most verbose level to show (default: `INFO`).
    pub level: LogLevel,
    /// Current filter query applied to log lines.
    pub filter_query: String,
    /// True while the user is typing a filter query.
    pub filter_mode: bool,
    /// Query being edited while `filter_mode` is active.
    pub filter_edit: String,
    saved_filter: Option<String>,
    filter_query_lower: String,
    filtered_rows: Vec<usize>,
}

impl Default for LogPaneState {
    fn default() -> Self {
        Self {
            selected_row: 0,
            row_offset: 0,
            visible_rows: 0,
            follow_end: true,
            level: LogLevel::Info,
            filter_query: String::new(),
            filter_mode: false,
            filter_edit: String::new(),
            saved_filter: None,
            filter_query_lower: String::new(),
            filtered_rows: Vec::new(),
        }
    }
}

impl LogPaneState {
    fn status_message(message: &str) -> LogPaneAction {
        LogPaneAction::StatusMessage(message.to_string())
    }

    /// Build the pane header, including filter/view metadata.
    pub fn header(&self, title: &str) -> String {
        let mut header = format!("{title} [{}]", self.level.label());
        let query = if self.filter_mode {
            self.filter_edit.as_str()
        } else {
            self.filter_query.as_str()
        };
        if !query.is_empty() {
            header.push(' ');
            header.push('/');
            header.push_str(query);
        }
        header
    }

    /// Refresh the filtered row index list.
    fn refresh_filtered_rows(&mut self, dataset: &LogPaneDataset<'_>) {
        self.filtered_rows.clear();
        self.filter_query_lower = self.filter_query.to_ascii_lowercase();
        let query = self.filter_query_lower.as_str();
        for (idx, line) in dataset.lines.iter().enumerate() {
            let level = parse_line_level(line);
            if !self.level.allows(level) {
                continue;
            }
            if !query.is_empty() && !contains_case_insensitive_ascii(line, query) {
                continue;
            }
            self.filtered_rows.push(idx);
        }
    }

    fn filtered_len(&self) -> usize {
        self.filtered_rows.len()
    }

    fn page_size(&self) -> usize {
        self.visible_rows.max(1)
    }

    fn constrain_to_viewport(&mut self, total_rows: usize, visible_height: usize) {
        self.visible_rows = visible_height;
        if total_rows == 0 {
            self.selected_row = 0;
            self.row_offset = 0;
            self.follow_end = true;
            return;
        }

        if self.follow_end {
            self.selected_row = total_rows - 1;
            self.row_offset = total_rows.saturating_sub(visible_height.max(1));
            return;
        }

        self.selected_row = self.selected_row.min(total_rows - 1);
        self.ensure_row_visible(total_rows);
        self.update_follow_end(total_rows);
    }

    fn ensure_row_visible(&mut self, total_rows: usize) {
        let visible = self.visible_rows.max(1);
        if self.selected_row < self.row_offset {
            self.row_offset = self.selected_row;
            return;
        }
        let bottom = self.row_offset.saturating_add(visible.saturating_sub(1));
        if self.selected_row > bottom {
            self.row_offset = self.selected_row.saturating_sub(visible.saturating_sub(1));
        }
        let max_offset = total_rows.saturating_sub(visible);
        self.row_offset = self.row_offset.min(max_offset);
    }

    fn update_follow_end(&mut self, total_rows: usize) {
        if total_rows == 0 {
            self.follow_end = true;
            return;
        }
        let visible = self.visible_rows.max(1);
        let max_offset = total_rows.saturating_sub(visible);
        self.follow_end = self.selected_row + 1 >= total_rows && self.row_offset >= max_offset;
    }

    fn selected_dataset_index(&self) -> Option<usize> {
        self.filtered_rows.get(self.selected_row).copied()
    }

    fn handle_filter_key(
        &mut self,
        key: KeyCode,
        dataset: &LogPaneDataset<'_>,
    ) -> LogPaneKeyOutcome {
        match key {
            KeyCode::Esc => {
                self.filter_mode = false;
                if let Some(saved) = self.saved_filter.take() {
                    self.filter_query = saved;
                }
                self.filter_edit.clear();
                self.refresh_filtered_rows(dataset);
                LogPaneKeyOutcome::Handled(Some(Self::status_message("Filter canceled")))
            }
            KeyCode::Enter => {
                self.filter_mode = false;
                self.saved_filter = None;
                self.filter_edit.clear();
                self.refresh_filtered_rows(dataset);
                LogPaneKeyOutcome::Handled(Some(Self::status_message("Filter applied")))
            }
            KeyCode::Backspace => {
                self.filter_edit.pop();
                self.filter_query.clone_from(&self.filter_edit);
                self.refresh_filtered_rows(dataset);
                LogPaneKeyOutcome::Handled(Some(LogPaneAction::StatusMessage(format!(
                    "Filter: {}",
                    self.filter_edit
                ))))
            }
            KeyCode::Char(c) => {
                self.filter_edit.push(c);
                self.filter_query.clone_from(&self.filter_edit);
                self.refresh_filtered_rows(dataset);
                LogPaneKeyOutcome::Handled(Some(LogPaneAction::StatusMessage(format!(
                    "Filter: {}",
                    self.filter_edit
                ))))
            }
            _ => LogPaneKeyOutcome::Handled(None),
        }
    }

    /// Process a keyboard event inside the log pane.
    ///
    /// # Intent
    /// Provide every log view with the same navigation, filtering, and yank affordances.
    ///
    /// # Errors
    /// None.
    pub fn handle_key(
        &mut self,
        key: KeyCode,
        dataset: &LogPaneDataset<'_>,
        visible_height: usize,
    ) -> LogPaneKeyOutcome {
        self.refresh_filtered_rows(dataset);
        let filtered_len = self.filtered_len();
        self.constrain_to_viewport(filtered_len, visible_height);

        if self.filter_mode {
            let outcome = self.handle_filter_key(key, dataset);
            self.constrain_to_viewport(self.filtered_len(), visible_height);
            return outcome;
        }

        if filtered_len == 0 {
            return match key {
                KeyCode::Char('/') => {
                    self.filter_mode = true;
                    self.saved_filter = Some(self.filter_query.clone());
                    self.filter_edit.clone_from(&self.filter_query);
                    LogPaneKeyOutcome::Handled(Some(Self::status_message("Filter: ")))
                }
                KeyCode::Char('d') => {
                    self.level = LogLevel::Debug;
                    self.follow_end = true;
                    LogPaneKeyOutcome::Handled(Some(Self::status_message("Log level: debug")))
                }
                KeyCode::Char('i') => {
                    self.level = LogLevel::Info;
                    self.follow_end = true;
                    LogPaneKeyOutcome::Handled(Some(Self::status_message("Log level: info")))
                }
                KeyCode::Char('e') => {
                    self.level = LogLevel::Error;
                    self.follow_end = true;
                    LogPaneKeyOutcome::Handled(Some(Self::status_message("Log level: error")))
                }
                _ => LogPaneKeyOutcome::Ignored,
            };
        }

        match key {
            KeyCode::Char('/') => {
                self.filter_mode = true;
                self.saved_filter = Some(self.filter_query.clone());
                self.filter_edit.clone_from(&self.filter_query);
                LogPaneKeyOutcome::Handled(Some(Self::status_message("Filter: ")))
            }
            KeyCode::Char('d') => {
                self.level = LogLevel::Debug;
                self.follow_end = true;
                LogPaneKeyOutcome::Handled(Some(Self::status_message("Log level: debug")))
            }
            KeyCode::Char('i') => {
                self.level = LogLevel::Info;
                self.follow_end = true;
                LogPaneKeyOutcome::Handled(Some(Self::status_message("Log level: info")))
            }
            KeyCode::Char('e') => {
                self.level = LogLevel::Error;
                self.follow_end = true;
                LogPaneKeyOutcome::Handled(Some(Self::status_message("Log level: error")))
            }
            KeyCode::Up | KeyCode::Char('k') => {
                self.follow_end = false;
                self.selected_row = self.selected_row.saturating_sub(1);
                self.ensure_row_visible(filtered_len);
                self.update_follow_end(filtered_len);
                LogPaneKeyOutcome::Handled(None)
            }
            KeyCode::Down | KeyCode::Char('j') => {
                self.follow_end = false;
                if self.selected_row + 1 < filtered_len {
                    self.selected_row += 1;
                }
                self.ensure_row_visible(filtered_len);
                self.update_follow_end(filtered_len);
                LogPaneKeyOutcome::Handled(None)
            }
            KeyCode::PageUp => {
                self.follow_end = false;
                let page = self.page_size();
                self.selected_row = self.selected_row.saturating_sub(page);
                self.ensure_row_visible(filtered_len);
                self.update_follow_end(filtered_len);
                LogPaneKeyOutcome::Handled(None)
            }
            KeyCode::PageDown => {
                self.follow_end = false;
                let page = self.page_size();
                self.selected_row = (self.selected_row + page).min(filtered_len - 1);
                self.ensure_row_visible(filtered_len);
                self.update_follow_end(filtered_len);
                LogPaneKeyOutcome::Handled(None)
            }
            KeyCode::Home | KeyCode::Char('g') => {
                self.follow_end = false;
                self.selected_row = 0;
                self.row_offset = 0;
                LogPaneKeyOutcome::Handled(None)
            }
            KeyCode::End | KeyCode::Char('G') => {
                self.follow_end = true;
                self.selected_row = filtered_len - 1;
                self.row_offset = filtered_len.saturating_sub(self.visible_rows.max(1));
                LogPaneKeyOutcome::Handled(None)
            }
            KeyCode::Esc => {
                if self.filter_query.is_empty() {
                    LogPaneKeyOutcome::Ignored
                } else {
                    self.filter_query.clear();
                    self.refresh_filtered_rows(dataset);
                    self.follow_end = true;
                    LogPaneKeyOutcome::Handled(Some(Self::status_message("Filter cleared")))
                }
            }
            KeyCode::Char('y') => {
                if let Some(row) = self.selected_dataset_index()
                    && let Some(text) = dataset.line(row)
                {
                    LogPaneKeyOutcome::Handled(Some(LogPaneAction::YankedLine {
                        row,
                        text: text.to_string(),
                    }))
                } else {
                    LogPaneKeyOutcome::Handled(None)
                }
            }
            _ => LogPaneKeyOutcome::Ignored,
        }
    }
}

fn inner_area(area: Rect) -> Rect {
    Rect::new(
        area.x.saturating_add(1),
        area.y.saturating_add(1),
        area.width.saturating_sub(2),
        area.height.saturating_sub(2),
    )
}

fn timestamp_style(theme: &Theme) -> Style {
    Style::default()
        .fg(theme.inactive_border)
        .add_modifier(Modifier::DIM)
}

fn level_style(level: LogLevel) -> Style {
    let color = match level {
        LogLevel::Error => Color::Red,
        LogLevel::Warn => Color::Yellow,
        LogLevel::Info => Color::Green,
        LogLevel::Debug => Color::Cyan,
        LogLevel::Trace => Color::DarkGray,
        LogLevel::Unknown => Color::White,
    };
    Style::default().fg(color).add_modifier(Modifier::BOLD)
}

fn selected_row_style(theme: &Theme) -> Style {
    Style::default()
        .bg(theme.active_border)
        .fg(Color::Black)
        .add_modifier(Modifier::BOLD)
}

fn looks_like_timestamp(token: &str) -> bool {
    let bytes = token.as_bytes();
    if bytes.len() != 12 {
        return false;
    }
    if bytes[2] != b':' || bytes[5] != b':' || bytes[8] != b'.' {
        return false;
    }
    bytes
        .iter()
        .enumerate()
        .all(|(idx, b)| matches!(idx, 2 | 5 | 8) || b.is_ascii_digit())
}

fn parse_line_level(line: &str) -> LogLevel {
    let trimmed = line.trim();
    let mut parts = trimmed.splitn(3, ' ');
    let first = parts.next().unwrap_or("");
    let second = parts.next().unwrap_or("");
    if looks_like_timestamp(first) {
        return LogLevel::parse(second);
    }
    LogLevel::Unknown
}

fn contains_case_insensitive_ascii(haystack: &str, needle_lower: &str) -> bool {
    if needle_lower.is_empty() {
        return true;
    }
    let haystack_bytes = haystack.as_bytes();
    let needle_bytes = needle_lower.as_bytes();
    if needle_bytes.len() > haystack_bytes.len() {
        return false;
    }
    for start in 0..=haystack_bytes.len().saturating_sub(needle_bytes.len()) {
        let mut matched = true;
        for (offset, needle) in needle_bytes.iter().enumerate() {
            if haystack_bytes[start + offset].to_ascii_lowercase() != *needle {
                matched = false;
                break;
            }
        }
        if matched {
            return true;
        }
    }
    false
}

fn format_log_line<'a>(line: &'a str, theme: &Theme, selected: bool) -> Line<'a> {
    if selected {
        return Line::from(Span::styled(line, selected_row_style(theme)));
    }

    let trimmed = line.trim_end();
    let mut parts = trimmed.splitn(3, ' ');
    let first = parts.next().unwrap_or("");
    let second = parts.next().unwrap_or("");
    let rest = parts.next().unwrap_or("").trim_start();

    if !looks_like_timestamp(first) {
        return Line::from(Span::raw(trimmed));
    }

    let level = LogLevel::parse(second);
    if level == LogLevel::Unknown {
        return Line::from(vec![
            Span::styled(first, timestamp_style(theme)),
            Span::raw(" "),
            Span::raw(rest),
        ]);
    }

    let mut spans = vec![
        Span::styled(first, timestamp_style(theme)),
        Span::raw(" "),
        Span::styled(second.trim(), level_style(level)),
    ];
    if !rest.is_empty() {
        spans.push(Span::raw(" "));
        spans.push(Span::raw(rest));
    }
    Line::from(spans)
}

fn build_text<'a>(
    dataset: &'a LogPaneDataset<'a>,
    state: &LogPaneState,
    theme: &Theme,
    area: Rect,
) -> Text<'a> {
    if area.height == 0 || area.width == 0 {
        return Text::default();
    }

    if state.filtered_rows.is_empty() {
        let placeholder = Line::from(Span::styled(
            "No logs captured yet.",
            Style::default()
                .fg(theme.inactive_border)
                .add_modifier(Modifier::DIM),
        ));
        return Text::from(vec![placeholder]);
    }

    let visible = area.height as usize;
    let start = state.row_offset.min(state.filtered_rows.len());
    let end = (start + visible).min(state.filtered_rows.len());
    let mut lines = Vec::with_capacity(end.saturating_sub(start));
    for (filtered_idx, dataset_idx) in state.filtered_rows[start..end].iter().enumerate() {
        let selected = start + filtered_idx == state.selected_row;
        if let Some(raw) = dataset.line(*dataset_idx) {
            lines.push(format_log_line(raw, theme, selected));
        }
    }
    Text::from(lines)
}

/// Render a log pane using the shared theme.
///
/// # Intent
/// Provide a consistent log UI with selection, filtering, and level styling.
pub fn render_log_pane(
    frame: &mut Frame<'_>,
    area: Rect,
    title: &str,
    dataset: &LogPaneDataset<'_>,
    state: &mut LogPaneState,
    theme: &Theme,
    active: bool,
) {
    draw_window_border(
        area,
        Some(Line::from(state.header(title))),
        active,
        frame.buffer_mut(),
        theme,
        CornerStyle::Curved,
    );

    let inner = inner_area(area);
    if inner.width == 0 || inner.height == 0 {
        return;
    }

    state.refresh_filtered_rows(dataset);
    let filtered_len = state.filtered_len();
    state.constrain_to_viewport(filtered_len, inner.height as usize);
    let text = build_text(dataset, state, theme, inner);
    Paragraph::new(text).render(inner, frame.buffer_mut());
    draw_pane_right_border_scroll_bar(
        area,
        filtered_len as i64,
        inner.height as i64,
        state.row_offset as i64,
        active,
        frame.buffer_mut(),
        theme,
    );
}

/// Render a log pane directly into a `Buffer`.
pub fn render_log_pane_to_buffer(
    area: Rect,
    title: &str,
    dataset: &LogPaneDataset<'_>,
    state: &mut LogPaneState,
    theme: &Theme,
    active: bool,
    buf: &mut Buffer,
) {
    draw_window_border(
        area,
        Some(Line::from(state.header(title))),
        active,
        buf,
        theme,
        CornerStyle::Curved,
    );

    let inner = inner_area(area);
    if inner.width == 0 || inner.height == 0 {
        return;
    }

    state.refresh_filtered_rows(dataset);
    let filtered_len = state.filtered_len();
    state.constrain_to_viewport(filtered_len, inner.height as usize);
    let text = build_text(dataset, state, theme, inner);
    Paragraph::new(text).render(inner, buf);
    draw_pane_right_border_scroll_bar(
        area,
        filtered_len as i64,
        inner.height as i64,
        state.row_offset as i64,
        active,
        buf,
        theme,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    fn sample_dataset() -> Vec<String> {
        vec![
            "12:00:00.000 INFO app started".to_string(),
            "12:00:01.000 DEBUG noisy".to_string(),
            "12:00:02.000 ERROR boom".to_string(),
        ]
    }

    #[test]
    fn defaults_to_info_view() {
        let lines = sample_dataset();
        let dataset = LogPaneDataset { lines: &lines };
        let mut state = LogPaneState::default();
        state.refresh_filtered_rows(&dataset);
        assert_eq!(state.filtered_rows, vec![0, 2]);
    }

    #[test]
    fn toggles_debug_level() {
        let lines = sample_dataset();
        let dataset = LogPaneDataset { lines: &lines };
        let mut state = LogPaneState::default();
        let outcome = state.handle_key(KeyCode::Char('d'), &dataset, 10);
        assert_eq!(state.level, LogLevel::Debug);
        assert!(matches!(outcome, LogPaneKeyOutcome::Handled(_)));
        state.refresh_filtered_rows(&dataset);
        assert_eq!(state.filtered_rows, vec![0, 1, 2]);
    }

    #[test]
    fn filter_mode_updates_query_live() {
        let lines = sample_dataset();
        let dataset = LogPaneDataset { lines: &lines };
        let mut state = LogPaneState::default();
        let _ = state.handle_key(KeyCode::Char('/'), &dataset, 10);
        for c in ['b', 'o', 'o', 'm'] {
            let _ = state.handle_key(KeyCode::Char(c), &dataset, 10);
        }
        assert_eq!(state.filter_query, "boom");
        assert_eq!(state.filtered_rows, vec![2]);
        let _ = state.handle_key(KeyCode::Esc, &dataset, 10);
        assert_eq!(state.filter_query, "");
    }

    #[test]
    fn yanks_selected_line() {
        let lines = sample_dataset();
        let dataset = LogPaneDataset { lines: &lines };
        let mut state = LogPaneState {
            follow_end: false,
            selected_row: 1,
            ..Default::default()
        };
        state.refresh_filtered_rows(&dataset);
        let outcome = state.handle_key(KeyCode::Char('y'), &dataset, 10);
        assert_eq!(
            outcome,
            LogPaneKeyOutcome::Handled(Some(LogPaneAction::YankedLine {
                row: 2,
                text: "12:00:02.000 ERROR boom".to_string(),
            }))
        );
    }
}
