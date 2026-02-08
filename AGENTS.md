# yolo-tui-components Agent Notes

This repository is a standalone Rust library crate meant to be consumed from other projects via a
path dependency or a git dependency.

## Documentation (Doc-Ahead-Of-Interface)

- Treat docs as the blueprint: update `README.md`, `TUI_DESIGN.md`, and `CHANGELOG.md` before
  landing behavior changes or public API changes.
- Every public item (`pub ...`) must have a rustdoc block immediately above it. Prefer the repo
  standard sections: `# Intent`, `# Usage` (doctest), `# Errors` (when returning `Result`),
  `# Invariants` (when meaningful), and `# Design Decisions` (when non-obvious).
- Keep intra-doc links working; this crate enables `#![deny(rustdoc::broken_intra_doc_links)]`.

## Testing / Linting

Run the smallest meaningful suite before shipping:

- `cargo fmt --check`
- `cargo clippy --all-features --tests -- -D missing_docs -D clippy::missing_errors_doc`
- `cargo test --all-features`

## Repo Hygiene

- Do not commit build artifacts: `target/` is ignored.
- This is a library crate: `Cargo.lock` is ignored (the consuming binary/workspace owns the lock).
