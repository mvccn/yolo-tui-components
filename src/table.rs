//! Standard table rendering and navigation helpers inspired by `ysql`’s enhanced query results UI.
//!
//! All public table pieces expose vim-style navigation, search (`/` + `n`), zoom (`z`), and yank
//! logic so every Codex table screen can reuse the same keyboard affordances without copying the
//! large `ysql` implementation.
//!
//! # Intent
//! Provide a single place to plug in the row/column navigation, search, copy, and rendering logic
//! that `ysql` uses for query results so future dashboards stay consistent.
//!
//! # Usage
//! ```rust
//! use yolo_tui_components::table::{render_standard_table, TableDataset, TableState};
//! use yolo_tui_components::theme::Theme;
//! use ratatui::Frame;
//! # use ratatui::layout::Rect;
//! # struct Dummy;
//! # impl Dummy {
//! #     fn draw(&mut self, f: &mut Frame<'_>) {}
//! # }
//! let headers = vec!["id".into()];
//! let rows = vec![vec!["42".into()]];
//! let dataset = TableDataset {
//!     headers: &headers,
//!     rows: &rows,
//! };
//! let mut state = TableState::default();
//! // render_standard_table would be called from a frame rendering function.
//! ```
//!
//! # Design Decisions
//! Reuses `ratatui::widgets::Table` while keeping the scrolling/state logic inside `TableState` so
//! combing through layout/keyboard handling is easy when new screens adopt the component.

use crate::theme::Theme;
use crossterm::event::KeyCode;
use ratatui::Frame;
use ratatui::buffer::Buffer;
use ratatui::layout::Constraint;
use ratatui::layout::Rect;
use ratatui::style::Color;
use ratatui::style::Modifier;
use ratatui::style::Style;
use ratatui::widgets::Block;
use ratatui::widgets::Cell;
use ratatui::widgets::Row;
use ratatui::widgets::Table;
use ratatui::widgets::Widget;
use unicode_width::UnicodeWidthChar;
use unicode_width::UnicodeWidthStr;

/// Lightweight dataset for the shared table component.
///
/// # Intent
/// Keep the table component data-agnostic while still providing row/column access for copying and
/// search.
///
/// # Usage
/// ```rust
/// use yolo_tui_components::table::TableDataset;
/// let headers = vec!["row".into()];
/// let rows = vec![vec!["value".into()]];
/// let dataset = TableDataset {
///     headers: &headers,
///     rows: &rows,
/// };
/// assert_eq!(dataset.column_count(), 1);
/// ```
///
/// # Errors
/// None.
///
/// # Invariants
/// Headers determine the column count when provided; otherwise the widest row is used.
#[derive(Debug)]
pub struct TableDataset<'a> {
    /// Column headers. The table always renders in the order provided here.
    pub headers: &'a [String],
    /// Row data (each row may be shorter or longer than `headers`; missing cells render as empty).
    pub rows: &'a [Vec<String>],
}

impl<'a> TableDataset<'a> {
    /// Number of columns the table will render.
    pub fn column_count(&self) -> usize {
        if !self.headers.is_empty() {
            self.headers.len()
        } else {
            self.rows.iter().map(Vec::len).max().unwrap_or(0)
        }
    }

    fn cell_value(&self, row: usize, column: usize) -> Option<&str> {
        self.rows
            .get(row)
            .and_then(|r| r.get(column))
            .map(String::as_str)
    }
}

/// Keyboard/navigation state for the shared table component.
///
/// # Intent
/// Track selections, offsets, search queries, and yank state so every table adheres to the same
/// vim-inspired controls.
///
/// # Usage
/// ```rust
/// use crossterm::event::KeyCode;
/// use yolo_tui_components::table::{TableDataset, TableState};
/// let headers = vec!["col".into()];
/// let rows = vec![vec!["val".into()]];
/// let dataset = TableDataset {
///     headers: &headers,
///     rows: &rows,
/// };
/// let mut state = TableState::default();
/// state.handle_key(KeyCode::Char('j'), &dataset, 5);
/// ```
///
/// # Errors
/// None.
///
/// # Invariants
/// `selected_row`/`selected_col`/`row_offset`/`col_offset` never exceed the provided dataset bounds
/// once `handle_key` runs.
///
/// # Design Decisions
/// Keeps the scroll offset and search metadata close together to simplify the DAG overlay’s
/// keystroke handling without duplicating logic.
#[derive(Clone, Debug, Default)]
pub struct TableState {
    /// Currently highlighted row.
    pub selected_row: usize,
    /// Currently highlighted column.
    pub selected_col: usize,
    /// The first column shown in the viewport.
    pub col_offset: usize,
    /// The first row shown in the viewport.
    pub row_offset: usize,
    /// Last-known viewport height (rows of data, excluding the header).
    pub visible_rows: usize,
    /// Toggle for using natural column widths (`z` in the local `ysql` table).
    pub zoom_mode: bool,
    /// True while the user is typing a search query after pressing `/`.
    pub search_mode: bool,
    /// Current search query (lowercasing happens when copying results).
    pub search_query: String,
    /// Cached search matches as `(row, column)` pairs.
    pub search_results: Vec<(usize, usize)>,
    /// Index into `search_results`.
    pub current_match: usize,
    /// Tracks whether the previous key was `y` so `yy` copies rows.
    pub pending_yank: bool,
}

/// Actions emitted by `TableState` keystroke handling.
///
/// # Intent
/// Surface table-specific outcomes (copying, search hints) without hardwiring clipboard logic into
/// the component itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TableAction {
    /// Suggest a status-line message, e.g. search prompts, match counts, or zoom toggles.
    SearchMessage(String),
    /// Copy the current cell; the caller decides whether to actually touch the clipboard.
    CopiedCell {
        /// Row index for the copied cell.
        row: usize,
        /// Column index for the copied cell.
        column: usize,
        /// Text that was copied.
        text: String,
    },
    /// Copy the current row as a vector of strings.
    CopiedRow {
        /// Row index for the copied row.
        row: usize,
        /// Row content in display order.
        cells: Vec<String>,
    },
}

/// Rendering options for the standard table component.
///
/// # Intent
/// Let callers toggle header, selection, and sizing without re-implementing the table widget.
/// # Usage
/// ```
/// use yolo_tui_components::table::{TableRenderOptions, TableWidthMode};
/// let options = TableRenderOptions {
///     show_header: false,
///     highlight_selected: true,
///     width_mode: TableWidthMode::Auto,
/// };
/// ```
/// # Errors
/// None.
/// # Invariants
/// `show_header`, `highlight_selected`, and `width_mode` act as pure rendering toggles.
/// # Design Decisions
/// Keeps options minimal so new table screens can adopt consistent styling quickly.
#[derive(Clone, Copy, Debug)]
pub struct TableRenderOptions {
    /// Render the header row when true.
    pub show_header: bool,
    /// Highlight the selected row + cell when true.
    pub highlight_selected: bool,
    /// Column width strategy for automatic sizing.
    pub width_mode: TableWidthMode,
}

impl Default for TableRenderOptions {
    fn default() -> Self {
        Self {
            show_header: true,
            highlight_selected: true,
            width_mode: TableWidthMode::Auto,
        }
    }
}

/// Width sizing modes for standard tables.
///
/// # Intent
/// Keep column sizing consistent across tables while allowing a compact variant.
/// # Usage
/// ```
/// use yolo_tui_components::table::TableWidthMode;
/// let width_mode = TableWidthMode::Compact;
/// ```
/// # Errors
/// None.
/// # Invariants
/// Width sizing always respects the table viewport.
/// # Design Decisions
/// Uses compact sizing as a simple cap to keep dense tables readable.
#[derive(Clone, Copy, Debug, Default)]
pub enum TableWidthMode {
    /// Size columns based on the widest header or cell.
    #[default]
    Auto,
    /// Cap columns to a smaller max width before fitting to the viewport.
    Compact,
}

impl TableState {
    /// Update viewport constraints and clamp the selection.
    pub fn constrain_to_viewport(
        &mut self,
        total_rows: usize,
        column_count: usize,
        visible_height: usize,
    ) {
        self.visible_rows = visible_height;
        self.selected_row = self.selected_row.min(total_rows.saturating_sub(1));
        let columns = column_count.max(1);
        self.selected_col = self.selected_col.min(columns.saturating_sub(1));
        self.col_offset = self.col_offset.min(self.selected_col);
        self.ensure_row_visible(total_rows);
    }

    fn ensure_row_visible(&mut self, total_rows: usize) {
        if total_rows == 0 || self.visible_rows == 0 {
            self.row_offset = 0;
            return;
        }

        let max_offset = total_rows.saturating_sub(self.visible_rows);
        if self.row_offset > max_offset {
            self.row_offset = max_offset;
        }

        if self.selected_row < self.row_offset {
            self.row_offset = self.selected_row;
        } else if self.selected_row >= self.row_offset + self.visible_rows {
            let target = self.selected_row + 1 - self.visible_rows;
            self.row_offset = target.min(max_offset);
        }
    }

    fn page_size(&self) -> usize {
        self.visible_rows.saturating_sub(1).max(1)
    }

    fn ensure_col_visible(&mut self, column_widths: &[u16], viewport_width: u16) {
        if column_widths.is_empty() {
            self.col_offset = 0;
            return;
        }

        self.col_offset = self.col_offset.min(column_widths.len().saturating_sub(1));
        self.col_offset = self.col_offset.min(self.selected_col);

        let (visible_end, visible_len) =
            visible_column_window(column_widths, self.col_offset, viewport_width);
        if self.selected_col < self.col_offset {
            self.col_offset = self.selected_col;
        } else if self.selected_col > visible_end {
            self.col_offset = self
                .selected_col
                .saturating_sub(visible_len.saturating_sub(1));
        }
    }

    fn dataset_is_empty(&self, dataset: &TableDataset<'_>) -> bool {
        dataset.rows.is_empty()
    }

    fn copy_cell(&self, dataset: &TableDataset<'_>) -> Option<TableAction> {
        dataset
            .cell_value(self.selected_row, self.selected_col)
            .map(|text| TableAction::CopiedCell {
                row: self.selected_row,
                column: self.selected_col,
                text: text.to_string(),
            })
    }

    fn copy_row(&self, dataset: &TableDataset<'_>) -> Option<TableAction> {
        dataset
            .rows
            .get(self.selected_row)
            .map(|row| TableAction::CopiedRow {
                row: self.selected_row,
                cells: row.clone(),
            })
    }

    fn perform_search(&mut self, dataset: &TableDataset<'_>) {
        let query = self.search_query.to_lowercase();
        self.search_results.clear();
        self.current_match = 0;

        if query.is_empty() {
            return;
        }

        for (row_idx, row) in dataset.rows.iter().enumerate() {
            for (col_idx, cell) in row.iter().enumerate() {
                if cell.to_lowercase().contains(&query) {
                    self.search_results.push((row_idx, col_idx));
                }
            }
        }

        if let Some(&(row, col)) = self.search_results.first() {
            self.selected_row = row;
            self.selected_col = col;
        }

        self.ensure_row_visible(dataset.rows.len());
    }

    fn search_hint(&self, message: &str) -> TableAction {
        TableAction::SearchMessage(message.to_string())
    }

    fn handle_search_key(
        &mut self,
        key: KeyCode,
        dataset: &TableDataset<'_>,
    ) -> Option<TableAction> {
        match key {
            KeyCode::Esc => {
                self.search_mode = false;
                self.search_query.clear();
                self.search_results.clear();
                Some(TableAction::SearchMessage("Search canceled".into()))
            }
            KeyCode::Enter => {
                self.search_mode = false;
                self.perform_search(dataset);
                if self.search_results.is_empty() {
                    Some(TableAction::SearchMessage("No matches found".into()))
                } else {
                    Some(TableAction::SearchMessage(format!(
                        "Found {} matches",
                        self.search_results.len()
                    )))
                }
            }
            KeyCode::Backspace => {
                self.search_query.pop();
                Some(self.search_hint(&format!("Search: {}", self.search_query)))
            }
            KeyCode::Char(c) => {
                self.search_query.push(c);
                Some(self.search_hint(&format!("Search: {}", self.search_query)))
            }
            _ => None,
        }
    }

    fn go_to_next_match(&mut self, total_rows: usize) -> Option<TableAction> {
        if self.search_results.is_empty() {
            return None;
        }
        self.current_match = (self.current_match + 1) % self.search_results.len();
        let (row, col) = self.search_results[self.current_match];
        self.selected_row = row;
        self.selected_col = col;
        self.ensure_row_visible(total_rows);
        Some(TableAction::SearchMessage(format!(
            "Match {}/{}",
            self.current_match + 1,
            self.search_results.len()
        )))
    }

    fn handle_yank(&mut self, dataset: &TableDataset<'_>) -> Option<TableAction> {
        if self.pending_yank {
            self.pending_yank = false;
            self.copy_row(dataset)
        } else {
            self.pending_yank = true;
            self.copy_cell(dataset)
        }
    }

    /// Process a keyboard event inside the table (vim bindings, search, yank).
    ///
    /// # Intent
    /// Provide every table instance with the same navigation/search/copy/zoom controls used by `ysql`.
    ///
    /// # Usage
    /// ```rust
    /// use crossterm::event::KeyCode;
    /// use yolo_tui_components::table::{TableDataset, TableState};
    /// let mut state = TableState::default();
    /// let headers = vec!["row".into()];
    /// let rows = vec![vec!["value".into()]];
    /// let dataset = TableDataset {
    ///     headers: &headers,
    ///     rows: &rows,
    /// };
    /// state.handle_key(KeyCode::Char('j'), &dataset, 4);
    /// ```
    ///
    /// # Errors
    /// None.
    ///
    /// # Invariants
    /// Selection and offsets stay within `dataset.rows.len()` and `dataset.column_count()`.
    pub fn handle_key(
        &mut self,
        key: KeyCode,
        dataset: &TableDataset<'_>,
        visible_height: usize,
    ) -> Option<TableAction> {
        let total_rows = dataset.rows.len();
        let column_count = dataset.column_count();
        self.constrain_to_viewport(total_rows, column_count, visible_height);

        if self.dataset_is_empty(dataset) {
            return None;
        }

        if self.search_mode {
            return self.handle_search_key(key, dataset);
        }

        if !matches!(key, KeyCode::Char('y')) {
            self.pending_yank = false;
        }

        match key {
            KeyCode::Char('h') | KeyCode::Left => {
                if self.selected_col > 0 {
                    self.selected_col -= 1;
                    self.col_offset = self.col_offset.min(self.selected_col);
                }
            }
            KeyCode::Char('l') | KeyCode::Right => {
                if self.selected_col + 1 < column_count {
                    self.selected_col += 1;
                }
            }
            KeyCode::Char('j') | KeyCode::Down => {
                if self.selected_row + 1 < total_rows {
                    self.selected_row += 1;
                }
            }
            KeyCode::Char('k') | KeyCode::Up => {
                self.selected_row = self.selected_row.saturating_sub(1);
            }
            KeyCode::Char('0') => {
                self.selected_col = 0;
                self.col_offset = 0;
            }
            KeyCode::Char('$') => {
                if column_count > 0 {
                    self.selected_col = column_count - 1;
                }
            }
            KeyCode::Char('g') => {
                self.selected_row = 0;
            }
            KeyCode::Char('G') => {
                if total_rows > 0 {
                    self.selected_row = total_rows - 1;
                }
            }
            KeyCode::Char('d') | KeyCode::PageDown => {
                let page = self.page_size();
                self.selected_row = (self.selected_row + page).min(total_rows.saturating_sub(1));
            }
            KeyCode::Char('u') | KeyCode::PageUp => {
                let page = self.page_size();
                self.selected_row = self.selected_row.saturating_sub(page);
            }
            KeyCode::Char('/') => {
                self.search_mode = true;
                self.search_query.clear();
                return Some(TableAction::SearchMessage("Search: ".into()));
            }
            KeyCode::Char('n') => return self.go_to_next_match(total_rows),
            KeyCode::Char('y') => return self.handle_yank(dataset),
            KeyCode::Char('z') => {
                self.zoom_mode = !self.zoom_mode;
                return Some(TableAction::SearchMessage(if self.zoom_mode {
                    "Zoom mode: ON (natural column widths)".to_string()
                } else {
                    "Zoom mode: OFF (fit to viewport)".to_string()
                }));
            }
            _ => {}
        }

        self.ensure_row_visible(total_rows);
        None
    }
}

/// Render a datapane-style table using the shared state and theme.
///
/// # Intent
/// Reuse the same header styling, row highlighting, and scroll framing that `ysql`’s query view
/// already depends on.
///
/// # Usage
/// ```rust
/// use yolo_tui_components::table::{render_standard_table, TableDataset, TableState};
/// use yolo_tui_components::theme::Theme;
/// use ratatui::Frame;
/// # use ratatui::layout::Rect;
/// # fn draw<'a>(frame: &mut Frame<'a>, area: Rect, headers: &'a [String], rows: &'a [Vec<String>]) {
/// let dataset = TableDataset { headers, rows };
/// let mut state = TableState::default();
/// render_standard_table(
///     frame,
///     area,
///     &dataset,
///     &mut state,
///     None,
///     &Theme::default(),
/// );
/// # }
/// ```
///
/// # Errors
/// Does nothing when the area has zero width/height.
///
/// # Invariants
/// The selection is highlighted relative to `state.selected_row` even when a subset of rows is
/// rendered.
pub fn render_standard_table<'b>(
    frame: &mut Frame<'b>,
    area: Rect,
    dataset: &TableDataset<'b>,
    state: &mut TableState,
    block: Option<Block<'b>>,
    theme: &Theme,
) {
    render_standard_table_with_options(
        frame,
        area,
        dataset,
        state,
        block,
        theme,
        None,
        TableRenderOptions::default(),
    );
}

/// Render a datapane-style table with explicit styling options.
///
/// # Intent
/// Support layouts like detail panes that want table scrolling without a header row.
/// # Usage
/// ```rust
/// use yolo_tui_components::table::{
///     render_standard_table_with_options, TableDataset, TableRenderOptions, TableState,
///     TableWidthMode,
/// };
/// use yolo_tui_components::theme::Theme;
/// # use ratatui::{Frame, layout::Rect};
/// # fn draw<'a>(frame: &mut Frame<'a>, area: Rect, headers: &'a [String], rows: &'a [Vec<String>]) {
/// let dataset = TableDataset { headers, rows };
/// let mut state = TableState::default();
/// render_standard_table_with_options(
///     frame,
///     area,
///     &dataset,
///     &mut state,
///     None,
///     &Theme::default(),
///     None,
///     TableRenderOptions {
///         show_header: false,
///         highlight_selected: false,
///         width_mode: TableWidthMode::Auto,
///     },
/// );
/// # }
/// ```
///
/// # Errors
/// Does nothing when the area has zero width/height.
///
/// # Invariants
/// Honors `show_header` and `highlight_selected` for the rendered table.
#[allow(clippy::too_many_arguments)]
pub fn render_standard_table_with_options<'b>(
    frame: &mut Frame<'b>,
    area: Rect,
    dataset: &TableDataset<'b>,
    state: &mut TableState,
    block: Option<Block<'b>>,
    theme: &Theme,
    widths: Option<&[Constraint]>,
    options: TableRenderOptions,
) {
    if let Some(table) = build_table(area, dataset, state, theme, block, widths, options) {
        frame.render_widget(table, area);
    }
}

/// Render a standard table into a buffer-backed surface.
///
/// # Intent
/// Support overlays like the DAG event pane that render directly into a `Buffer`.
/// # Usage
/// ```rust
/// use ratatui::{buffer::Buffer, layout::Rect};
/// use yolo_tui_components::table::{render_standard_table_to_buffer, TableDataset, TableState};
/// use yolo_tui_components::theme::Theme;
/// let headers = vec!["col".into()];
/// let rows = vec![vec!["val".into()]];
/// let dataset = TableDataset {
///     headers: &headers,
///     rows: &rows,
/// };
/// let mut state = TableState::default();
/// let mut buf = Buffer::empty(Rect::new(0, 0, 10, 3));
/// render_standard_table_to_buffer(
///     Rect::new(0, 0, 10, 3),
///     &dataset,
///     &mut state,
///     None,
///     &Theme::default(),
///     &mut buf,
///     None,
/// );
/// ```
/// # Errors
/// None.
/// # Invariants
/// Uses the same row highlighting rules as `render_standard_table`.
/// # Design Decisions
/// Mirrors the frame-based renderer so overlays can share the same component API.
pub fn render_standard_table_to_buffer<'b>(
    area: Rect,
    dataset: &TableDataset<'b>,
    state: &mut TableState,
    block: Option<Block<'b>>,
    theme: &Theme,
    buf: &mut Buffer,
    widths: Option<&[Constraint]>,
) {
    render_standard_table_to_buffer_with_options(
        area,
        dataset,
        state,
        block,
        theme,
        buf,
        widths,
        TableRenderOptions::default(),
    );
}

/// Render a standard table into a buffer-backed surface with explicit styling options.
///
/// # Intent
/// Allow overlays to reuse the shared table layout without always showing headers.
/// # Usage
/// ```rust
/// use ratatui::{buffer::Buffer, layout::Rect};
/// use yolo_tui_components::table::{
///     render_standard_table_to_buffer_with_options, TableDataset, TableRenderOptions, TableState,
///     TableWidthMode,
/// };
/// use yolo_tui_components::theme::Theme;
/// let headers = vec!["field".into(), "value".into()];
/// let rows = vec![vec!["status".into(), "ready".into()]];
/// let dataset = TableDataset {
///     headers: &headers,
///     rows: &rows,
/// };
/// let mut state = TableState::default();
/// let mut buf = Buffer::empty(Rect::new(0, 0, 10, 3));
/// render_standard_table_to_buffer_with_options(
///     Rect::new(0, 0, 10, 3),
///     &dataset,
///     &mut state,
///     None,
///     &Theme::default(),
///     &mut buf,
///     None,
///     TableRenderOptions {
///         show_header: false,
///         highlight_selected: false,
///         width_mode: TableWidthMode::Auto,
///     },
/// );
/// ```
/// # Errors
/// None.
/// # Invariants
/// Honors `show_header` and `highlight_selected` for the rendered table.
#[allow(clippy::too_many_arguments)]
pub fn render_standard_table_to_buffer_with_options<'b>(
    area: Rect,
    dataset: &TableDataset<'b>,
    state: &mut TableState,
    block: Option<Block<'b>>,
    theme: &Theme,
    buf: &mut Buffer,
    widths: Option<&[Constraint]>,
    options: TableRenderOptions,
) {
    if let Some(table) = build_table(area, dataset, state, theme, block, widths, options) {
        table.render(area, buf);
    }
}

const DEFAULT_MIN_COLUMN_WIDTH: usize = 6;
const DEFAULT_MAX_COLUMN_WIDTH: usize = 100;
const COMPACT_MIN_COLUMN_WIDTH: usize = 4;
const COMPACT_MAX_COLUMN_WIDTH: usize = 24;

fn build_table<'b>(
    area: Rect,
    dataset: &TableDataset<'b>,
    state: &mut TableState,
    theme: &Theme,
    block: Option<Block<'b>>,
    widths: Option<&[Constraint]>,
    options: TableRenderOptions,
) -> Option<Table<'b>> {
    if area.height == 0 || area.width == 0 {
        return None;
    }

    let column_count = dataset.column_count();
    if column_count == 0 {
        return None;
    }

    let block = block.unwrap_or_default();
    let inner_area = block.inner(area);

    let data_height = if options.show_header {
        inner_area.height.saturating_sub(1)
    } else {
        inner_area.height
    } as usize;
    state.constrain_to_viewport(dataset.rows.len(), column_count, data_height);

    let width_constraints = resolve_widths(
        column_count,
        widths,
        dataset,
        inner_area,
        options.width_mode,
        state.zoom_mode,
    );
    let column_widths = constraint_width_hints(&width_constraints, inner_area.width);
    state.ensure_col_visible(&column_widths, inner_area.width);
    let visible_columns = visible_columns(&column_widths, state.col_offset, inner_area.width);

    let start = state.row_offset.min(dataset.rows.len());
    let rows_iter = dataset
        .rows
        .iter()
        .enumerate()
        .skip(start)
        .take(data_height);

    let rows = rows_iter
        .map(|(idx, row)| {
            let row_selected = options.highlight_selected && idx == state.selected_row;
            let cells = visible_columns
                .iter()
                .map(|&col_idx| {
                    let value = row.get(col_idx).map(String::as_str).unwrap_or("");
                    let width = column_widths
                        .get(col_idx)
                        .copied()
                        .unwrap_or(DEFAULT_MIN_COLUMN_WIDTH as u16);
                    let cell_selected = row_selected && col_idx == state.selected_col;
                    build_cell(value, theme, row_selected, cell_selected, width)
                })
                .collect::<Vec<_>>();

            Row::new(cells)
        })
        .collect::<Vec<_>>();

    let visible_constraints = visible_columns
        .iter()
        .map(|&col_idx| width_constraints[col_idx])
        .collect::<Vec<_>>();

    let mut table = Table::new(rows, visible_constraints)
        .block(block)
        .column_spacing(1);

    if options.show_header {
        let header_cells = visible_columns
            .iter()
            .map(|&col_idx| {
                let header = dataset
                    .headers
                    .get(col_idx)
                    .map(String::as_str)
                    .unwrap_or("");
                let width = column_widths
                    .get(col_idx)
                    .copied()
                    .unwrap_or(DEFAULT_MIN_COLUMN_WIDTH as u16);
                Cell::from(truncate_with_ellipsis(header, width))
            })
            .collect::<Vec<_>>();
        let header = Row::new(header_cells).style(Style::default().add_modifier(Modifier::BOLD));
        table = table.header(header);
    }

    Some(table)
}

fn resolve_widths(
    column_count: usize,
    widths: Option<&[Constraint]>,
    dataset: &TableDataset<'_>,
    area: Rect,
    width_mode: TableWidthMode,
    zoom_mode: bool,
) -> Vec<Constraint> {
    if let Some(widths) = widths
        && widths.len() == column_count
    {
        return widths.to_vec();
    }

    let mut computed_widths = compute_content_widths(dataset, column_count, width_mode);
    if !zoom_mode {
        shrink_widths_to_fit(&mut computed_widths, area, width_mode);
    }
    computed_widths
        .into_iter()
        .map(|width| Constraint::Length(width.min(u16::MAX as usize) as u16))
        .collect::<Vec<_>>()
}

fn compute_content_widths(
    dataset: &TableDataset<'_>,
    column_count: usize,
    width_mode: TableWidthMode,
) -> Vec<usize> {
    let max_width = match width_mode {
        TableWidthMode::Auto => DEFAULT_MAX_COLUMN_WIDTH,
        TableWidthMode::Compact => COMPACT_MAX_COLUMN_WIDTH,
    };
    let min_width = match width_mode {
        TableWidthMode::Auto => DEFAULT_MIN_COLUMN_WIDTH,
        TableWidthMode::Compact => COMPACT_MIN_COLUMN_WIDTH,
    };

    (0..column_count)
        .map(|col_idx| {
            let header_width = dataset
                .headers
                .get(col_idx)
                .map(String::as_str)
                .map(UnicodeWidthStr::width)
                .unwrap_or(0);

            let cell_width = dataset
                .rows
                .iter()
                .filter_map(|row| row.get(col_idx).map(String::as_str))
                .map(UnicodeWidthStr::width)
                .max()
                .unwrap_or(0);

            let natural = header_width.max(cell_width);
            natural.clamp(min_width, max_width)
        })
        .collect::<Vec<_>>()
}

fn shrink_widths_to_fit(widths: &mut [usize], area: Rect, width_mode: TableWidthMode) {
    if widths.is_empty() {
        return;
    }

    let min_width = match width_mode {
        TableWidthMode::Auto => DEFAULT_MIN_COLUMN_WIDTH,
        TableWidthMode::Compact => COMPACT_MIN_COLUMN_WIDTH,
    };
    let spacing = widths.len().saturating_sub(1);
    let available = area
        .width
        .saturating_sub(spacing.min(u16::MAX as usize) as u16) as usize;

    if available == 0 {
        for width in widths.iter_mut() {
            *width = min_width;
        }
        return;
    }

    let total: usize = widths.iter().sum();
    if total <= available {
        return;
    }

    let scale = available as f32 / total as f32;
    for width in widths.iter_mut() {
        let scaled = ((*width as f32) * scale).floor() as usize;
        *width = scaled.max(min_width);
    }

    let mut current_total: usize = widths.iter().sum();
    while current_total > available {
        if let Some((idx, _)) = widths
            .iter()
            .enumerate()
            .filter(|(_, width)| **width > min_width)
            .max_by_key(|(_, width)| **width)
        {
            widths[idx] = widths[idx].saturating_sub(1);
            current_total = current_total.saturating_sub(1);
        } else {
            break;
        }
    }
}

fn constraint_width_hints(constraints: &[Constraint], viewport_width: u16) -> Vec<u16> {
    let mut widths = Vec::with_capacity(constraints.len());
    let mut fill_weights = Vec::with_capacity(constraints.len());

    let mut fixed_total: u32 = 0;
    let mut fill_total_weight: u32 = 0;

    for constraint in constraints {
        match constraint {
            Constraint::Length(len) => {
                widths.push(*len);
                fill_weights.push(None);
                fixed_total = fixed_total.saturating_add(u32::from(*len));
            }
            Constraint::Min(min) => {
                widths.push(*min);
                fill_weights.push(None);
                fixed_total = fixed_total.saturating_add(u32::from(*min));
            }
            Constraint::Max(max) => {
                widths.push(*max);
                fill_weights.push(None);
                fixed_total = fixed_total.saturating_add(u32::from(*max));
            }
            Constraint::Percentage(pct) => {
                let pct = u32::from(*pct);
                let hint =
                    ((u32::from(viewport_width) * pct) / 100).min(u32::from(u16::MAX)) as u16;
                widths.push(hint);
                fill_weights.push(None);
                fixed_total = fixed_total.saturating_add(u32::from(hint));
            }
            Constraint::Ratio(num, denom) => {
                let hint = if *denom == 0 {
                    0
                } else {
                    let total = u32::from(viewport_width);
                    let num = (*num).min(u32::from(u16::MAX));
                    ((total.saturating_mul(num)) / *denom).min(u32::from(u16::MAX)) as u16
                };
                widths.push(hint);
                fill_weights.push(None);
                fixed_total = fixed_total.saturating_add(u32::from(hint));
            }
            Constraint::Fill(weight) => {
                widths.push(0);
                fill_weights.push(Some(*weight));
                fill_total_weight = fill_total_weight.saturating_add(u32::from(*weight));
            }
        }
    }

    if fill_total_weight == 0 {
        return widths;
    }

    let remaining = u32::from(viewport_width).saturating_sub(fixed_total);
    if remaining == 0 {
        return widths;
    }

    for (idx, weight) in fill_weights.iter().enumerate() {
        let Some(weight) = weight else {
            continue;
        };
        let share = remaining
            .saturating_mul(u32::from(*weight))
            .checked_div(fill_total_weight)
            .unwrap_or(0);
        widths[idx] = share.min(u32::from(u16::MAX)) as u16;
    }

    widths
}

fn visible_column_window(
    column_widths: &[u16],
    col_offset: usize,
    viewport_width: u16,
) -> (usize, usize) {
    if column_widths.is_empty() {
        return (0, 0);
    }

    let mut used_width = 0u16;
    let mut visible_len = 0usize;
    let start = col_offset.min(column_widths.len().saturating_sub(1));
    let mut visible_end = start;

    for (col_idx, &width) in column_widths.iter().enumerate().skip(start) {
        if visible_len > 0 {
            used_width = used_width.saturating_add(1);
        }

        if visible_len > 0 && used_width.saturating_add(width) > viewport_width {
            break;
        }

        used_width = used_width.saturating_add(width);
        visible_end = col_idx;
        visible_len += 1;

        if used_width >= viewport_width {
            break;
        }
    }

    (visible_end, visible_len.max(1))
}

fn visible_columns(column_widths: &[u16], col_offset: usize, viewport_width: u16) -> Vec<usize> {
    if column_widths.is_empty() {
        return Vec::new();
    }

    let col_offset = col_offset.min(column_widths.len().saturating_sub(1));
    let (visible_end, _) = visible_column_window(column_widths, col_offset, viewport_width);
    (col_offset..=visible_end).collect::<Vec<_>>()
}

fn truncate_with_ellipsis(value: &str, max_width: u16) -> String {
    let max_width = usize::from(max_width);
    if max_width == 0 {
        return String::new();
    }

    if UnicodeWidthStr::width(value) <= max_width {
        return value.to_string();
    }

    if max_width == 1 {
        return "…".to_string();
    }

    let target_width = max_width.saturating_sub(1);
    let mut truncated = String::new();
    let mut used_width = 0usize;

    for ch in value.chars() {
        let ch_width = UnicodeWidthChar::width(ch).unwrap_or(0);
        if used_width.saturating_add(ch_width) > target_width {
            break;
        }
        truncated.push(ch);
        used_width = used_width.saturating_add(ch_width);
    }

    truncated.push('…');
    truncated
}

fn build_cell<'a>(
    value: &'a str,
    theme: &Theme,
    row_selected: bool,
    cell_selected: bool,
    column_width: u16,
) -> Cell<'a> {
    let display_value = truncate_with_ellipsis(value, column_width);

    if cell_selected {
        return Cell::from(display_value).style(
            Style::default()
                .bg(Color::Yellow)
                .fg(Color::Black)
                .add_modifier(Modifier::BOLD),
        );
    }

    if row_selected {
        return Cell::from(display_value).style(
            Style::default()
                .bg(theme.active_border)
                .fg(Color::Black)
                .add_modifier(Modifier::BOLD),
        );
    }

    if let Some(style) = cell_style_for(value, theme) {
        return Cell::from(display_value).style(style);
    }

    Cell::from(display_value)
}

fn cell_style_for(value: &str, theme: &Theme) -> Option<Style> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return None;
    }

    let lowered = trimmed.to_lowercase();
    if lowered == "active" || lowered == "activated" || lowered == "activited" {
        return Some(
            Style::default()
                .fg(theme.active_text)
                .add_modifier(Modifier::BOLD),
        );
    }

    if lowered == "error" || lowered.starts_with("error ") || lowered.starts_with("error:") {
        return Some(
            Style::default()
                .fg(theme.error_text)
                .add_modifier(Modifier::BOLD),
        );
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::KeyCode;
    use pretty_assertions::assert_eq;

    struct SampleData {
        headers: Vec<String>,
        rows: Vec<Vec<String>>,
    }

    fn sample_data() -> SampleData {
        SampleData {
            headers: vec!["a".into()],
            rows: vec![
                vec!["first".into(), "row".into()],
                vec!["second".into(), "row".into()],
                vec!["third".into(), "row".into()],
            ],
        }
    }

    fn constraint_len(constraint: &Constraint) -> Option<u16> {
        if let Constraint::Length(len) = constraint {
            Some(*len)
        } else {
            None
        }
    }

    #[test]
    fn copy_cell_then_row() {
        let data = sample_data();
        let dataset = TableDataset {
            headers: &data.headers,
            rows: &data.rows,
        };
        let mut state = TableState {
            selected_row: 1,
            selected_col: 0,
            ..Default::default()
        };
        let msg = state.handle_key(KeyCode::Char('y'), &dataset, 2);
        assert_eq!(
            msg,
            Some(TableAction::CopiedCell {
                row: 1,
                column: 0,
                text: "second".into()
            })
        );

        let follow = state.handle_key(KeyCode::Char('y'), &dataset, 2);
        assert!(matches!(
            follow,
            Some(TableAction::CopiedRow { row: 1, .. })
        ));
    }

    #[test]
    fn search_and_navigate_matches() {
        let data = sample_data();
        let dataset = TableDataset {
            headers: &data.headers,
            rows: &data.rows,
        };
        let mut state = TableState::default();
        state.handle_key(KeyCode::Char('/'), &dataset, 2);
        state.handle_key(KeyCode::Char('s'), &dataset, 2);
        state.handle_key(KeyCode::Char('e'), &dataset, 2);
        let found = state.handle_key(KeyCode::Enter, &dataset, 2);
        assert_eq!(
            found,
            Some(TableAction::SearchMessage("Found 1 matches".into()))
        );
        assert_eq!(state.selected_row, 1);
        assert_eq!(state.selected_col, 0);
        let next = state.handle_key(KeyCode::Char('n'), &dataset, 2);
        assert!(matches!(next, Some(TableAction::SearchMessage(msg)) if msg.starts_with("Match")));
    }

    #[test]
    fn paging_respects_bounds() {
        let data = sample_data();
        let dataset = TableDataset {
            headers: &data.headers,
            rows: &data.rows,
        };
        let mut state = TableState::default();
        state.handle_key(KeyCode::Char('G'), &dataset, 1);
        assert_eq!(state.selected_row, dataset.rows.len() - 1);
        state.handle_key(KeyCode::Char('d'), &dataset, 1);
        assert_eq!(state.selected_row, dataset.rows.len() - 1);
        state.handle_key(KeyCode::Char('u'), &dataset, 1);
        assert_eq!(state.selected_row, dataset.rows.len().saturating_sub(2));
    }

    #[test]
    fn render_skips_empty_dataset() {
        let headers: Vec<String> = Vec::new();
        let rows: Vec<Vec<String>> = Vec::new();
        let dataset = TableDataset {
            headers: &headers,
            rows: &rows,
        };
        let mut state = TableState::default();
        let mut buf = Buffer::empty(Rect::new(0, 0, 10, 3));

        render_standard_table_to_buffer(
            Rect::new(0, 0, 10, 3),
            &dataset,
            &mut state,
            None,
            &Theme::default(),
            &mut buf,
            None,
        );
    }

    #[test]
    fn header_toggle_updates_visible_rows() {
        let data = sample_data();
        let dataset = TableDataset {
            headers: &data.headers,
            rows: &data.rows,
        };
        let mut state = TableState::default();
        let mut buf = Buffer::empty(Rect::new(0, 0, 10, 3));

        render_standard_table_to_buffer_with_options(
            Rect::new(0, 0, 10, 3),
            &dataset,
            &mut state,
            None,
            &Theme::default(),
            &mut buf,
            None,
            TableRenderOptions {
                show_header: false,
                highlight_selected: true,
                ..TableRenderOptions::default()
            },
        );
        assert_eq!(state.visible_rows, 3);

        let mut state = TableState::default();
        render_standard_table_to_buffer_with_options(
            Rect::new(0, 0, 10, 3),
            &dataset,
            &mut state,
            None,
            &Theme::default(),
            &mut buf,
            None,
            TableRenderOptions::default(),
        );
        assert_eq!(state.visible_rows, 2);
    }

    #[test]
    fn compact_mode_caps_width() {
        let headers = vec!["col".into()];
        let rows = vec![vec!["x".repeat(COMPACT_MAX_COLUMN_WIDTH + 10)]];
        let dataset = TableDataset {
            headers: &headers,
            rows: &rows,
        };
        let area = Rect::new(0, 0, 200, 3);

        let auto = resolve_widths(1, None, &dataset, area, TableWidthMode::Auto, false);
        let compact = resolve_widths(1, None, &dataset, area, TableWidthMode::Compact, false);

        let auto_len = constraint_len(&auto[0]).unwrap_or_default();
        let compact_len = constraint_len(&compact[0]).unwrap_or_default();

        assert!(auto_len > compact_len);
        assert_eq!(compact_len as usize, COMPACT_MAX_COLUMN_WIDTH);
    }

    #[test]
    fn zoom_toggle_updates_state() {
        let data = sample_data();
        let dataset = TableDataset {
            headers: &data.headers,
            rows: &data.rows,
        };
        let mut state = TableState::default();
        let msg = state.handle_key(KeyCode::Char('z'), &dataset, 2);
        assert!(state.zoom_mode);
        assert_eq!(
            msg,
            Some(TableAction::SearchMessage(
                "Zoom mode: ON (natural column widths)".into()
            ))
        );

        let msg = state.handle_key(KeyCode::Char('z'), &dataset, 2);
        assert!(!state.zoom_mode);
        assert_eq!(
            msg,
            Some(TableAction::SearchMessage(
                "Zoom mode: OFF (fit to viewport)".into()
            ))
        );
    }

    #[test]
    fn render_scrolls_horizontally_to_selected_column() {
        let headers = vec!["col1".into(), "col2".into(), "col3".into(), "col4".into()];
        let rows = vec![vec![
            "a".repeat(10),
            "b".repeat(10),
            "c".repeat(10),
            "d".repeat(10),
        ]];
        let dataset = TableDataset {
            headers: &headers,
            rows: &rows,
        };

        let mut state = TableState {
            selected_row: 0,
            selected_col: 3,
            ..Default::default()
        };
        let mut buf = Buffer::empty(Rect::new(0, 0, 18, 3));

        render_standard_table_to_buffer(
            Rect::new(0, 0, 18, 3),
            &dataset,
            &mut state,
            None,
            &Theme::default(),
            &mut buf,
            None,
        );

        assert!(state.col_offset > 0);

        let all_constraints = resolve_widths(
            4,
            None,
            &dataset,
            Rect::new(0, 0, 18, 3),
            TableWidthMode::Auto,
            false,
        );
        let column_widths = constraint_width_hints(&all_constraints, 18);
        let visible = visible_columns(&column_widths, state.col_offset, 18);
        assert!(visible.contains(&state.selected_col));
    }
}
