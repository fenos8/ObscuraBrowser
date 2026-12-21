# Obscura interface redesign

## Direction

The redesign uses Zen Browser as the primary reference for calm, compact browser chrome and Floorp as a reference for the browser library/sidebar. The goal is to borrow interaction patterns and layout principles, not to transplant Firefox-specific code.

## Design principles

- Content-first: the active page gets the largest uninterrupted area.
- Compact chrome: tabs occupy one restrained row; navigation and address controls occupy a second row.
- Quiet surfaces: graphite/slate backgrounds, low-contrast borders, restrained lavender accent, and clear text hierarchy.
- Useful sidebar: bookmarks, history, downloads, notes, and engine state live in one predictable place.
- Consistency: one spacing scale, one corner-radius family, and consistent control heights.
- Responsive layout: no fixed-width content should push controls outside a normal desktop window.

## Reference projects and licensing

- Zen Browser: https://github.com/zen-browser/desktop — MPL-2.0.
- Floorp: https://github.com/Floorp-Projects/Floorp — MPL-2.0.
- Nebula Browser: https://github.com/memirusta/Nebula-Browser — GPL-3.0; reference only, not a source-code dependency.

ObscuraBrowser remains its own Rust/egui application. This document records visual and interaction references; it does not imply that source code from these projects has been copied.

## Redesign passes

1. Replace the previous warm-brown palette with a restrained slate palette and lavender accent; compact the top-left brand block to give tabs more room.
2. Refine the tab strip, address/navigation row, and library sidebar spacing and active states.
3. Rebuild the start page hierarchy and quick-access cards.
4. Align settings, dialogs, status indicators, and empty states with the same design system.
5. Run Windows CI and inspect screenshots at common desktop sizes before considering the redesign complete.

## Validation

- `cargo fmt --all -- --check`
- `cargo check --all-targets --target x86_64-pc-windows-msvc`
- `cargo test --all-targets --target x86_64-pc-windows-msvc`
- `cargo clippy --all-targets --target x86_64-pc-windows-msvc -- -D warnings`
- Manual Windows review at 1280×800 and 1600×900, plus a smaller window to catch clipping.
