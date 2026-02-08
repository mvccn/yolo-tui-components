//! Layout helpers that keep panes in a predictable 50/50 split with a dedicated status area.
//!
//! This module enforces the sizing rules outlined in `TUI_DESIGN.md` so every screen has a
//! consistent top/bottom layout plus status bar, even when the terminal is short.

use ratatui::layout::Direction;
use ratatui::layout::Rect;

/// Size specification for a pane within a multi-pane layout.
///
/// # Intent
/// Describe how a pane should be sized when splitting an area into many panes.
/// # Usage
/// ```
/// use yolo_tui_components::layout::{PaneSize, PaneSpec};
/// let _fixed = PaneSpec::new(PaneSize::Fixed(2));
/// let _weighted = PaneSpec::weighted(6, 2);
/// ```
/// # Errors
/// None.
/// # Invariants
/// `Fixed` panes request an exact size, while `Weighted` panes honor their minimums
/// before distributing remaining space by weight.
/// # Design Decisions
/// The `Weighted` variant keeps min + weight together so callers can express layouts
/// that scale with the terminal while still guarding against overly small panes.
#[derive(Debug, Clone, Copy)]
pub enum PaneSize {
    /// A fixed-size pane that does not participate in weighted distribution.
    Fixed(u16),
    /// A pane that requests a minimum size plus a weight for extra space.
    Weighted {
        /// Minimum size for the pane before weight-based expansion.
        min: u16,
        /// Weight used to distribute remaining space after minimums are met.
        weight: u16,
    },
}

/// Specification for a single pane in a split layout.
///
/// # Intent
/// Provide a builder-friendly wrapper around [PaneSize].
/// # Usage
/// ```
/// use yolo_tui_components::layout::PaneSpec;
/// let _pane = PaneSpec::weighted(4, 1);
/// ```
/// # Errors
/// None.
/// # Invariants
/// `min` values are always honored before distributing remaining space.
/// # Design Decisions
/// Keeping the spec small makes it easy to build static arrays for fixed layouts.
#[derive(Debug, Clone, Copy)]
pub struct PaneSpec {
    /// The sizing rule for the pane.
    pub size: PaneSize,
}

impl PaneSpec {
    /// Build a pane spec from a size rule.
    ///
    /// # Intent
    /// Offer a constructor for direct sizing rules.
    pub const fn new(size: PaneSize) -> Self {
        Self { size }
    }

    /// Build a fixed-size pane spec.
    ///
    /// # Intent
    /// Provide a quick constructor for fixed panes.
    pub const fn fixed(size: u16) -> Self {
        Self {
            size: PaneSize::Fixed(size),
        }
    }

    /// Build a weighted pane spec with a minimum size.
    ///
    /// # Intent
    /// Make it easy to request a minimum height and a weight for extra space.
    pub const fn weighted(min: u16, weight: u16) -> Self {
        Self {
            size: PaneSize::Weighted { min, weight },
        }
    }
}

/// Split an area into multiple panes using fixed sizes and weighted distribution.
///
/// # Intent
/// Provide a flexible layout helper that can express stacked dashboards, sidebars,
/// or mixed layouts without hardcoding ratios.
/// # Usage
/// ```
/// use ratatui::layout::{Direction, Rect};
/// use yolo_tui_components::layout::{split_panes, PaneSpec};
/// let area = Rect::new(0, 0, 80, 24);
/// let panes = [
///     PaneSpec::fixed(1),
///     PaneSpec::weighted(6, 1),
///     PaneSpec::weighted(6, 2),
/// ];
/// let rects = split_panes(area, Direction::Vertical, &panes, 0);
/// assert_eq!(rects.len(), 3);
/// ```
/// # Errors
/// None.
/// # Invariants
/// The returned rects do not exceed the provided `area`.
/// # Design Decisions
/// We allocate fixed + minimum sizes first, then distribute remaining space by weight.
pub fn split_panes(area: Rect, direction: Direction, panes: &[PaneSpec], gap: u16) -> Vec<Rect> {
    if panes.is_empty() {
        return Vec::new();
    }

    let total_len = match direction {
        Direction::Vertical => area.height,
        Direction::Horizontal => area.width,
    };
    let total_gap = gap.saturating_mul((panes.len().saturating_sub(1)) as u16);
    let available = total_len.saturating_sub(total_gap);

    let mut sizes: Vec<u16> = panes
        .iter()
        .map(|pane| match pane.size {
            PaneSize::Fixed(size) => size,
            PaneSize::Weighted { min, .. } => min,
        })
        .collect();

    let mut total = sizes.iter().copied().sum::<u16>();
    if total < available {
        let extra = available - total;
        let mut weighted_indices = Vec::new();
        let mut total_weight = 0u16;
        for (idx, pane) in panes.iter().enumerate() {
            if let PaneSize::Weighted { weight, .. } = pane.size {
                weighted_indices.push(idx);
                total_weight = total_weight.saturating_add(weight.max(1));
            }
        }

        if !weighted_indices.is_empty() {
            let mut remaining = extra;
            for &idx in &weighted_indices {
                let weight = match panes[idx].size {
                    PaneSize::Weighted { weight, .. } => weight.max(1),
                    _ => 0,
                };
                let share = (extra as u32 * weight as u32 / total_weight as u32) as u16;
                sizes[idx] = sizes[idx].saturating_add(share);
                remaining = remaining.saturating_sub(share);
            }
            let mut round_robin = weighted_indices.iter().cycle();
            while remaining > 0 {
                if let Some(&idx) = round_robin.next() {
                    sizes[idx] = sizes[idx].saturating_add(1);
                    remaining = remaining.saturating_sub(1);
                } else {
                    break;
                }
            }
            total = sizes.iter().copied().sum::<u16>();
        }
    }

    if total > available {
        let mut overflow = total - available;
        let weighted_indices: Vec<usize> = panes
            .iter()
            .enumerate()
            .filter_map(|(idx, pane)| matches!(pane.size, PaneSize::Weighted { .. }).then_some(idx))
            .collect();

        if !weighted_indices.is_empty() {
            while overflow > 0 {
                let mut reduced_any = false;
                for &idx in &weighted_indices {
                    if sizes[idx] > 0 {
                        sizes[idx] -= 1;
                        overflow -= 1;
                        reduced_any = true;
                        if overflow == 0 {
                            break;
                        }
                    }
                }
                if !reduced_any {
                    break;
                }
            }
        } else {
            for idx in (0..sizes.len()).rev() {
                if overflow == 0 {
                    break;
                }
                let take = overflow.min(sizes[idx]);
                sizes[idx] = sizes[idx].saturating_sub(take);
                overflow = overflow.saturating_sub(take);
            }
        }
    }

    let mut rects = Vec::with_capacity(panes.len());
    let mut cursor = match direction {
        Direction::Vertical => area.y,
        Direction::Horizontal => area.x,
    };
    for size in sizes {
        let rect = match direction {
            Direction::Vertical => Rect::new(area.x, cursor, area.width, size),
            Direction::Horizontal => Rect::new(cursor, area.y, size, area.height),
        };
        rects.push(rect);
        cursor = cursor.saturating_add(size).saturating_add(gap);
    }

    rects
}

/// The canonical top/bottom/status split used across Codex TUIs.
///
/// # Intent
/// Capture the rectangles that represent the top pane, the bottom pane, and the status bar.
/// # Usage
/// ```
/// use ratatui::layout::Rect;
/// use yolo_tui_components::layout::{split_top_bottom, TopBottomLayout};
/// let area = Rect::new(0, 0, 80, 24);
/// let layout = split_top_bottom(area, 1, 4, 4);
/// assert_eq!(
///     layout.top.height + layout.bottom.height + layout.status.height,
///     area.height
/// );
/// ```
/// # Errors
/// None.
/// # Invariants
/// `top.height + bottom.height + status.height <= area.height`.
/// # Design Decisions
/// Uses manual clamping instead of constraints to keep the helper lightweight and deterministic.
#[derive(Debug, Clone, Copy)]
pub struct TopBottomLayout {
    /// The rect reserved for the top pane.
    pub top: Rect,
    /// The rect reserved for the bottom pane.
    pub bottom: Rect,
    /// The rect reserved for the status bar(s).
    pub status: Rect,
}

impl TopBottomLayout {
    /// Build the layout from the parent `area`.
    ///
    /// # Intent
    /// Provide a constructor for the layout that enforces minimum pane heights.
    #[allow(dead_code)]
    pub fn new(area: Rect, top_height: u16, bottom_height: u16, status_height: u16) -> Self {
        let top = Rect::new(area.x, area.y, area.width, top_height.min(area.height));
        let bottom_y = area.y + top.height;
        let bottom = Rect::new(
            area.x,
            bottom_y,
            area.width,
            bottom_height.min(area.height.saturating_sub(top.height)),
        );
        let status_y = area.y + top.height + bottom.height;
        let status = Rect::new(
            area.x,
            status_y,
            area.width,
            status_height.min(area.height.saturating_sub(top.height + bottom.height)),
        );
        TopBottomLayout {
            top,
            bottom,
            status,
        }
    }
}

/// Split `area` into top/bottom panes plus a status bar, respecting the minimum heights.
///
/// # Intent
/// Offer the standard 50/50 split with guards so the UI never renders zero-height panes.
/// # Usage
/// ```
/// use ratatui::layout::Rect;
/// use yolo_tui_components::layout::split_top_bottom;
/// let area = Rect::new(0, 0, 80, 24);
/// let layout = split_top_bottom(area, 1, 3, 3);
/// assert!(layout.top.height >= 1);
/// assert!(layout.bottom.height >= 3);
/// ```
/// # Errors
/// None.
/// # Invariants
/// The sum of the returned rect heights will not exceed `area.height`.
/// # Design Decisions
/// We clamp each pane to its minimum height before falling back to a true 50/50 split when
/// there is enough space.
pub fn split_top_bottom(
    area: Rect,
    status_height: u16,
    min_top_height: u16,
    min_bottom_height: u16,
) -> TopBottomLayout {
    let status_height = status_height.min(area.height);
    let body_height = area.height.saturating_sub(status_height);
    let mut top_height = body_height / 2;
    let mut bottom_height = body_height.saturating_sub(top_height);

    if top_height < min_top_height {
        top_height = min_top_height.min(body_height);
        bottom_height = body_height.saturating_sub(top_height);
    }

    if bottom_height < min_bottom_height {
        bottom_height = min_bottom_height.min(body_height.saturating_sub(top_height));
        top_height = body_height.saturating_sub(bottom_height);
    }

    let overflow = top_height + bottom_height;
    if overflow > body_height && body_height > 0 {
        let too_much = overflow.saturating_sub(body_height);
        if bottom_height > min_bottom_height {
            let take = (bottom_height - min_bottom_height).min(too_much);
            bottom_height -= take;
        } else if top_height > min_top_height {
            let take = (top_height - min_top_height).min(too_much);
            top_height -= take;
        }
    }

    let top = Rect::new(area.x, area.y, area.width, top_height);
    let bottom = Rect::new(area.x, area.y + top_height, area.width, bottom_height);
    let status = Rect::new(
        area.x,
        area.y + top_height + bottom_height,
        area.width,
        status_height,
    );

    TopBottomLayout {
        top,
        bottom,
        status,
    }
}

/// Split the status portion into two one-line rects.
///
/// # Intent
/// Provide the same two-line footer as the DAG overlay while keeping all rectangles aligned.
/// # Usage
/// ```
/// use ratatui::layout::Rect;
/// use yolo_tui_components::layout::split_status_lines;
/// let area = Rect::new(0, 20, 80, 2);
/// let (line1, line2) = split_status_lines(area, 2);
/// assert_eq!(line1.height + line2.height, area.height);
/// ```
/// # Errors
/// None.
/// # Invariants
/// `line1.height <= 1`, `line2.height <= 1`, and both stay within `status_height`.
/// # Design Decisions
/// Mirrors the existing `DagOverlay` logic so migrating other screens is trivial.
pub fn split_status_lines(area: Rect, status_height: u16) -> (Rect, Rect) {
    let height = status_height.min(area.height);
    let status_top = area.y + area.height.saturating_sub(height);
    let line1_height = if height > 0 { 1 } else { 0 };
    let line2_height = if height > 1 { 1 } else { 0 };
    let line1 = Rect::new(area.x, status_top, area.width, line1_height);
    let line2 = Rect::new(area.x, status_top + line1_height, area.width, line2_height);
    (line1, line2)
}

/// Layout that carves a header, a flexible body, and the two-line status footer.
///
/// # Intent
/// Enforce the “header + main body + footer” rule so every screen reserves the top/bottom
/// lines before splitting the remaining viewport. Pass `None` to omit either header/footer.
///
/// # Usage
/// ```
/// use ratatui::layout::Rect;
/// use yolo_tui_components::layout::split_header_body_status;
/// let area = Rect::new(0, 0, 80, 24);
/// let layout = split_header_body_status(area, Some(1), Some(2));
/// assert_eq!(layout.header.height, 1);
/// assert_eq!(layout.status_line1.height + layout.status_line2.height, 2);
/// assert_eq!(
///     layout.header.height + layout.body.height + layout.status.height,
///     area.height
/// );
/// ```
///
/// # Errors
/// None.
///
/// # Invariants
/// The header and status areas never exceed the provided viewport, and the returned
/// rectangles honor the requested sizes subject to the available space.
///
/// # Design Decisions
/// Keeping the header/status sizing centralized lets downstream renderers focus on the body
/// split (tables, panes, etc.) without duplicating the same guardrails per screen.
#[derive(Debug, Clone, Copy)]
pub struct HeaderBodyStatusLayout {
    /// Rectangle reserved for the header rows.
    pub header: Rect,
    /// Rectangle reserved for the main body between the header and footer.
    pub body: Rect,
    /// Rectangle reserved for the full status footer.
    pub status: Rect,
    /// First footer line (typically the connection/status line).
    pub status_line1: Rect,
    /// Second footer line (typically the mode/hint line).
    pub status_line2: Rect,
}

/// Split the area into a header, a body, and a two-line footer.
///
/// # Intent
/// Offer a lightweight helper that guarantees the header/footer are sized and aligned
/// consistently before the remaining area is used for the mutable body panes.
///
/// # Usage
/// ```
/// use ratatui::layout::Rect;
/// use yolo_tui_components::layout::split_header_body_status;
/// let area = Rect::new(0, 0, 80, 24);
/// let layout = split_header_body_status(area, Some(2), Some(2));
/// assert!(layout.body.height >= 0);
/// ```
///
/// # Errors
/// None.
///
/// # Invariants
/// `header.height + body.height + status.height == area.height`,
/// and each footer line is at most one row tall.
///
/// # Design Decisions
/// The helper clamps to the available height so renderers can still draw a header/footer even
/// on cramped terminals while keeping the body centered inside the remaining space.
pub fn split_header_body_status(
    area: Rect,
    header_height: Option<u16>,
    status_height: Option<u16>,
) -> HeaderBodyStatusLayout {
    let status_height = status_height.unwrap_or(0).min(area.height);
    let content_height = area.height.saturating_sub(status_height);
    let header_height = header_height.unwrap_or(0).min(content_height);
    let body_height = content_height.saturating_sub(header_height);

    let header = Rect::new(area.x, area.y, area.width, header_height);
    let body = Rect::new(area.x, area.y + header_height, area.width, body_height);
    let status_y = area.y + header_height + body_height;
    let status = Rect::new(area.x, status_y, area.width, status_height);
    let (status_line1, status_line2) = split_status_lines(status, status_height);

    HeaderBodyStatusLayout {
        header,
        body,
        status,
        status_line1,
        status_line2,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_respects_minimums() {
        let area = Rect::new(0, 0, 80, 12);
        let layout = split_top_bottom(area, 2, 4, 4);
        assert_eq!(layout.status.height, 2);
        assert!(layout.top.height >= 4);
        assert!(layout.bottom.height >= 4);
        assert!(layout.top.height + layout.bottom.height + layout.status.height <= area.height);
    }

    #[test]
    fn header_body_status_clamps_when_short() {
        let area = Rect::new(0, 0, 80, 2);
        let layout = split_header_body_status(area, Some(2), Some(2));
        assert_eq!(
            layout.header.height + layout.body.height + layout.status.height,
            area.height
        );
        assert!(layout.header.height <= 2);
        assert!(layout.status.height <= 2);
        assert_eq!(
            layout.status_line1.height + layout.status_line2.height,
            layout.status.height
        );
    }

    #[test]
    fn status_lines_handle_small_area() {
        let area = Rect::new(0, 0, 20, 1);
        let (line1, line2) = split_status_lines(area, 2);
        assert_eq!(line1.height, 1);
        assert_eq!(line2.height, 0);
    }

    #[test]
    fn header_body_status_allows_optional_header_footer() {
        let area = Rect::new(0, 0, 80, 4);
        let layout = split_header_body_status(area, None, None);
        assert_eq!(layout.header.height, 0);
        assert_eq!(layout.status.height, 0);
        assert_eq!(layout.body.height, area.height);
    }

    #[test]
    fn split_panes_allocates_weighted_space() {
        let area = Rect::new(0, 0, 80, 20);
        let panes = [
            PaneSpec::fixed(1),
            PaneSpec::weighted(4, 1),
            PaneSpec::weighted(4, 2),
        ];
        let rects = split_panes(area, Direction::Vertical, &panes, 0);
        assert_eq!(rects.len(), 3);
        assert_eq!(rects[0].height, 1);
        assert!(rects[2].height >= rects[1].height);
        assert_eq!(
            rects.iter().map(|rect| rect.height).sum::<u16>(),
            area.height
        );
    }
}
