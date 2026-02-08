# TUI Design Notes

This document captures the layout and rendering conventions that the `yolo-tui-components` crate
codifies. The goal is consistency: if two screens use these helpers, they should feel like the same
app.

## Canonical Screen Layout

Most screens follow one of these shapes:

- **Top/Bottom split + status footer**
  - Body is split into a top pane and a bottom pane (roughly 50/50).
  - A dedicated status footer sits at the bottom of the terminal.
- **Header + Body + status footer**
  - An optional header row at the top.
  - A flexible body area for tables/panes.
  - A dedicated (usually two-line) status footer.

The layout helpers in `src/layout.rs` exist to enforce these rules even on small terminals.

## Layout Helpers

### `layout::split_top_bottom`

**Intent:** Split a terminal area into:

1. Top pane
2. Bottom pane
3. Status footer

**Rules:**

- The status footer consumes `status_height` rows at the bottom (clamped to the viewport height).
- The remaining body height is split 50/50 (integer division).
- Minimum heights are enforced for both panes (`min_top_height`, `min_bottom_height`) by borrowing
  space from the opposite pane when possible.
- The returned rectangles never exceed the provided viewport.

### `layout::split_status_lines`

**Intent:** Split the status footer into up to two single-line rectangles.

**Rules:**

- The split is bottom-aligned within the provided area.
- If the status area is 1 row tall, only the first line is non-zero.
- If the status area is 0 rows tall, both lines are zero-height.

This mirrors the "two-line footer" pattern used across existing screens.

### `layout::split_header_body_status`

**Intent:** Reserve an optional header and optional footer before rendering the body.

**Rules:**

- Header and footer heights are clamped to the available space.
- Body always fills the remaining space between header and footer.
- The status footer is further split via `split_status_lines` for callers that want two dedicated
  lines.

### `layout::split_panes`

**Intent:** Split an area into many panes with a mix of fixed sizing and weighted sizing.

**Rules:**

- Fixed panes (`PaneSize::Fixed`) request exact size.
- Weighted panes (`PaneSize::Weighted { min, weight }`) always receive at least `min`, then share
  remaining space proportionally by `weight`.
- A configurable `gap` is inserted between panes.

Use this for multi-column or multi-row dashboards without hardcoding Ratatui `Constraint` lists in
each screen.

## Borders and Scrollbars

- `pane::draw_window_border` draws the canonical bordered pane, with switchable corner glyphs:
  - Straight: `┌ ┐ └ ┘`
  - Curved: `╭ ╮ ╰ ╯`
- Scrollbars are rendered via Ratatui’s `Scrollbar` widget so thumb sizing stays consistent across
  Ratatui releases.
- When rendering a scrollbar "on" a pane border, use
  `scroll::draw_pane_right_border_scroll_bar(..)` so corner glyphs are preserved.
