# Zen Browser interface port

Obscura remains a Rust/egui application with its existing Obscura rendering engine. Zen's Firefox/XUL/JavaScript UI cannot be dropped into egui as a working module, so this port translates the browser interaction model and visual hierarchy into native egui widgets rather than pretending that Firefox-specific files are directly executable here.

## Upstream reference

- Project: https://github.com/zen-browser/desktop
- License: Mozilla Public License 2.0 (MPL-2.0)
- Reference areas reviewed:
  - `src/zen/tabs/zen-tabs/vertical-tabs.css` — vertical tab layout, selected-tab treatment, spacing and sidebar geometry.
  - `src/zen/tabs/zen-tabs.css` — tab-area composition and single-toolbar layout.
  - `src/zen/common/styles/zen-sidebar.css` — sidebar surfaces and separation.
  - `src/zen/common/styles/zen-tokens.css` and `src/zen/tokens/` — spacing, sizing, radii, typography and color tokens.
  - `src/zen/compact-mode/ZenCompactMode.mjs` — compact sidebar and hover interaction model.
  - `src/zen/browser-toolbar/` — browser toolbar and URL bar organization.

## Native implementation mapping

| Zen interface concept | Obscura implementation |
| --- | --- |
| Vertical tab strip | Native egui left sidebar with selectable tab rows |
| Pinned / essential sites | Bookmark shortcuts near the top of the sidebar |
| Single-toolbar browser chrome | One compact top navigation and URL row |
| Rounded floating URL field | egui frame and single-line text edit |
| Sidebar library | Collapsible bookmarks, history, downloads and notes sections |
| Quiet new-tab page | Centered search field and compact quick-access cards |
| Compact sidebar | Existing collapse/expand control; hover-to-reveal remains future work |

## Licensing note

This first native port uses Zen as a design and behavior reference. No Firefox-specific CSS, JavaScript, XUL markup, or token source files are copied into the Obscura executable. If any MPL-covered source is copied or adapted in a later change, preserve its applicable MPL-2.0 notices, identify modified files, and distribute the corresponding source as required by the license. The complete upstream license is available at https://github.com/zen-browser/desktop/blob/dev/LICENSE.

## Scope and compatibility

Zen's workspaces, folders, split views, compact-mode mouse tracking, and Firefox toolbar integration depend on Zen/Firefox-specific services. They are not represented as working features in this egui port unless implemented natively and tested in Obscura. The current Obscura engine and storage behavior remain separate from this interface work.
