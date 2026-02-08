#![deny(rustdoc::broken_intra_doc_links)]

//! Shared TUI primitives for yolo applications.
//!
//! This crate centralizes layout helpers, border rendering, scroll state tracking, and status-line
//! utilities so each UI uses the same look-and-feel without duplicating code.

pub mod layout;
pub mod log_pane;
pub mod pane;
pub mod scroll;
pub mod status;
pub mod table;
pub mod tabs;
pub mod theme;
pub mod utils;
