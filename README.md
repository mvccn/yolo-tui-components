# yolo-tui-components

`yolo-tui-components` bundles the shared TUI primitives that power the DAG overlay and the
ysql interface so every screen can reuse the same layout, borders, scrollbars, tables, and status
footer without re-implementing the look-and-feel.

The crate mirrors the 50/50 pane split plus status bar that [`TUI_DESIGN.md`](TUI_DESIGN.md)
documents and exposes
the same vim-style table controls, scrollbar behavior, and theme tokens. Any app can adopt the
components here by depending on this crate and reusing the helpers in its render loop.

## Getting started

Add this crate as a dependency in your app to reuse the components.

Local path dependency (useful when developing the crate alongside your app):

```toml
[dependencies]
yolo-tui-components = { path = "../yolo-tui-components" }
```

Git dependency (recommended when you want to pin an exact revision):

```toml
[dependencies]
yolo-tui-components = { git = "https://github.com/mvccn/yolo-tui-components.git", tag = "v0.1.0" }
```

Bring the helpers you need into scope and pass your terminal area, state, and theme into each
renderer. For example, call `layout::split_top_bottom` once per frame, feed your dataset and
`TableState` to `table::render_standard_table`, and reuse `pane::draw_window_border` when you need
matched corners.

## Component catalog

### Layout helpers

`layout::split_top_bottom` consistently splits the terminal into a top pane, a bottom pane, and a
status bar with configurable minimum heights. `TopBottomLayout` exposes the resulting
`Rect`s so you can render the two halves independently, and `layout::split_status_lines` mirrors
the two-line footer that existing screens use.

Use `layout::split_header_body_status` when you need to reserve the top header (usually one row),
the two-line status footer, and give the binder body a chance to host other pane splits. Pass
`None` for either height to omit the header or footer; the helper keeps the remaining body flexible
and ready for `split_top_bottom` or `split_panes`.

When you split the body, prefer `split_panes` with `PaneSpec { min, size: PaneSize::Weighted(..) }`
so layout stays stable and fast to recompute during window resizes.

For more complex dashboards, `layout::split_panes` accepts a list of `PaneSpec` entries with
fixed sizes or weighted minimums and returns a vector of `Rect`s. This supports multi-row or
multi-column layouts without hand-tuning `Layout` constraints.

### Pane borders

`pane::draw_window_border` renders the same bordered window that the DAG overlay draws, complete
with optional header text. The `pane::CornerStyle` enum lets callers switch between straight (`┌`)
corners and the slightly curved glyphs (`╭`) used by the overlay.

### Tabs component

`tabs::render_tab_bar` draws a single-line tab strip and returns the remaining body `Rect` plus a
hitbox per tab so mouse clicks can switch the active view. This makes it easy to swap entire
main-body layouts (logs vs. stats, tree vs. detail) without re-implementing label sizing or
resize-safe bounds logic.

### Scroll helpers

`scroll::ScrollState` tracks offsets, clamps them during resize, and provides helpers for paging or
jumping to the bottom of a stream. `scroll::draw_scroll_bar` paints the slim `▏` thumb with `↑`/`↓`
anchors and a matching track so the scrollbar looks identical across panes.

By default, `scroll::draw_scroll_bar` now renders the newer notched/handle style (no arrow glyphs)
so scrollbars blend into the pane border aesthetic. If you need the older arrow-based look for a
legacy screen, call `scroll::draw_scroll_bar_with_style(.., ScrollBarStyle::ClassicArrows)`.

If you want the scrollbar to live directly on a pane's right border (instead of consuming an inner
column), call `scroll::draw_pane_right_border_scroll_bar(..)` after drawing the pane border. This
helper renders only within the border column's inner height so corner glyphs remain intact.

### Table component

The `table` module exposes:

- `TableDataset`, which keeps headers and rows so copy/search logic stays data-agnostic.
- `TableState`, which handles `h/j/k/l`, `0`/`$`, `g/G`, `Page`/`d/u`, `/` search with `n`, `z` zoom, and
  `y`/`yy` yank semantics in lock-step with the ysql query view.
- `TableAction`, which surfaces search hints and copied data so the caller can update the status line
  or clipboard.
- `render_standard_table` / `render_standard_table_with_options` plus the buffer-based variants for
  overlay rendering, which reuse the same header bolding, selection styling, and scroll layout.

`TableRenderOptions` lets you hide the header, disable selection highlighting, and pick a width mode.
`TableWidthMode::Auto` is the default: it measures the widest header or cell, clamps columns to a
minimum of six characters (and a max of 100), and scales them down if the viewport is too narrow.
`TableWidthMode::Compact` adds a stricter cap (24 characters) and tighter minimum (4) so dense tables
stay readable. When a table cannot fit all columns, the renderer scrolls horizontally to keep the
selected cell visible and truncates cells with `…` to match the local `ysql` behavior.

The table also applies `Theme` colors to cells that contain `active`, `activated`, or `error` strings
so rows with special states stand out without extra styling code.

### Log pane

The `log_pane` module provides a standard, reusable log viewer with:

- `d`/`i`/`e` quick level filters (debug/info/error).
- `/` interactive substring filtering (type to filter, `Enter` to accept, `Esc` to cancel).
- `j`/`k` or arrow keys to move the selected row.
- `PageUp`/`PageDown`, `g`/`G` to navigate.
- `y` yank the selected log line (the caller decides how to update the clipboard).

The renderer styles timestamps with a dim palette and colors log levels so errors/warnings remain
high-signal even when the pane is noisy.

### Status line

Use `status::render_status_line` to render the connection/mode footer that most Codex screens share.
It wraps the paragraph rendering logic so you can draw the line inside a custom buffer flow without
rebuilding the `Paragraph`.

### Stylish status bar

`status::render_status_bar` fills an area with the theme’s status colors and renders a series of
`status::StatusBarSegment` entries separated by dimmed `|` glyphs. Each segment has a label, a value,
and an optional accent color, so you can highlight the connection state, the active pane, mode hints,
or anything else the footer should show without custom widget code. Callers can keep the same accent
palette across screens by reusing `Theme::status_bar_style` and the `status_bar_{foreground,background}`
tokens.

### Theme tokens

`theme::Theme` centralizes focused/unfocused border colors, scrollbar thumb/track palettes, and the
status colors that the table uses for `error` (`error_text`) and `active`/`activated` (`active_text`)
cells. Swap colors or modifiers before passing the `Theme` to each renderer to keep the entire UI
coordinated.

### Utilities

`utils::centered_rect` mirrors the dialog popup layout in ysql so overlays stay centered without
copying constraint math.

## Configuration highlights

- **Corner style**: Pass `pane::CornerStyle::Curved` or `Straight` into `draw_window_border` to match
  the DAG overlay corners or keep a classic boxed look.
- **Table rendering**: Tweak `TableRenderOptions` to show/hide headers, highlight the selected row,
  and pick the width mode you need before calling `render_standard_table_with_options`.
- **Theme customization**: Update the `Theme` fields before rendering to adapt border, scrollbar, or
  cell highlight colors.
- **Table width modes**: `Auto` computes per-column widths from the content and viewport, while
  `Compact` caps columns and tightens the minimum width to support denser grids.
- **Status bar segments**: Build `StatusBarSegment` entries with optional `accent` colors and call
  `status::render_status_bar` when you need a full-width, bordered footer instead of line-based text.

## Using the catalog

Combine these helpers in your frame builder:

1. Layout the screen with `layout::split_top_bottom`.
2. Draw panes with `pane::draw_window_border`, supplying `CornerStyle` and the shared `Theme`.
3. Use `scroll::ScrollState`/`draw_scroll_bar` for scrollable lists or tables.
4. Render data with `table::render_standard_table(.., TableRenderOptions::default())` or the buffer
   variant for overlays.
5. Finish with `status::render_status_line` in the two bottom cells from `layout::split_status_lines`
   or render a single multi-segment footer with `status::render_status_bar`.
6. Use `tabs::render_tab_bar` when you need the body to switch wholesale based on the active tab.

The DAG overlay already follows this recipe, and `TUI_DESIGN.md` describes how the crate’s helpers
map to the overlay’s panes. When you update the catalog (layout, table, scroll, etc.), keep both the
README and `TUI_DESIGN.md` in sync so new apps discover the shared behavior quickly.
