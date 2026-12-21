# Obscura interface redesign

## Visual direction

- Deep graphite background with warm, restrained amber accents.
- Compact browser chrome that preserves vertical space for web content.
- Centered new-tab composition with a clear hierarchy: brand, search, library shortcuts, and saved pages.
- Consistent card surfaces, subtle borders, and restrained hover states.
- Avoid oversized decorative shapes, conflicting accent colors, and icon-only controls that depend on unsupported glyphs.

## Implementation scope

The first redesign pass updates the native egui new-tab page and tightens tab, toolbar, and navigation-rail spacing. Browser navigation, storage, bookmarks, history, downloads, and CDP rendering behavior remain unchanged.

## Validation

The Windows CI workflow checks formatting, compilation, tests, Clippy, runtime smoke behavior, and release packaging. A successful CI run does not replace manual GUI validation at common Windows display sizes.
