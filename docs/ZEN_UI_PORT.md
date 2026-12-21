# Zen Browser interface port

Obscura remains a Rust/egui application with its existing Obscura rendering engine. Zen's Firefox/XUL/JavaScript UI cannot be dropped into egui as a working module. The port therefore recreates the interaction model and visual hierarchy natively, while preserving the existing browser engine and storage layer.

## Upstream reference

- Project: https://github.com/zen-browser/desktop
- License: Mozilla Public License 2.0 (MPL-2.0)
- Reference areas reviewed:
  - `src/zen/tabs/zen-tabs/vertical-tabs.css` — vertical tab layout, selected-tab treatment, pinned-tab separator and sidebar geometry.
  - `src/zen/tabs/zen-tabs.css` — tab-area composition and single-toolbar layout.
  - `src/zen/common/styles/zen-sidebar.css` — sidebar surfaces and separation.
  - `src/zen/common/styles/zen-tokens.css` and `src/zen/tokens/` — spacing, sizing, radii, typography and color tokens.
  - `src/zen/compact-mode/ZenCompactMode.mjs` and `src/zen/compact-mode/zen-compact-mode.css` — compact-mode state and hover interaction.
  - `src/zen/spaces/zen-workspaces.css` — workspace indicator, selection and layout.
  - `src/zen/browser-toolbar/` — browser toolbar and URL bar organization.

## Native implementation mapping

| Zen interface concept | Obscura implementation |
| --- | --- |
| Vertical tabs | Native egui sidebar with selectable, draggable tab rows and active-tab treatment |
| Pinned tabs | Dedicated icon-grid pinned section above regular tabs; toolbar and context-menu pin actions; pin state persists across restarts |
| Workspaces | Switchable workspace groups, isolated tab lists, create, rename, delete, move-tab actions and persisted selection |
| Compact mode | Animated collapsed navigation rail that reveals the sidebar on rail hover and remains open while the pointer is inside the expanded sidebar |
| Single-toolbar browser chrome | One top navigation and URL row |
| Rounded URL field | Framed address field with integrated search affordance |
| Sidebar library | Left/right placement preference, tab search, plus collapsible bookmarks, history, downloads and notes sections |
| New-tab page | Centered search field and quick-access cards |

## Current native behavior

- Up to 64 tabs can be represented in the native tab list.
- Tabs belong to a workspace; switching workspaces filters the visible tab list and activates a tab in that workspace. An empty workspace receives a new tab.
- Pinned state and workspace assignment are saved with the existing local session metadata.
- Compact mode is a persistent setting with an animated rail, delayed hover collapse, optional auto-hidden top toolbar and left/right sidebar placement.
- Tab context menus can pin/unpin tabs, close other tabs and move regular or pinned tabs between workspaces; tabs can be reordered by dragging; close controls appear on hover; closing other tabs is scoped to the current workspace.
- Tab search filters the current workspace by title or address. Ctrl+Tab and Ctrl+1–4 cycle/select tabs within the active workspace, and the active workspace is persisted with the session.
- Workspace context menus can rename or remove workspaces.
- The existing browser navigation, CDP session, bookmarks, history, downloads and recovery flows remain in place.

## Licensing note

The current native implementation uses Zen as a design and behavior reference. No Firefox-specific CSS, JavaScript, XUL markup, or token source files are copied into the Obscura executable. Zen's MPL-2.0 files are referenced as upstream implementation guides; the native egui code is independently authored. If any MPL-covered source is copied or adapted in a later change, preserve its applicable MPL-2.0 notices, identify modified files, and distribute the corresponding source as required by the license. The complete upstream license is available at https://github.com/zen-browser/desktop/blob/dev/LICENSE.

## Remaining compatibility boundary

This is not a binary or source-level replacement of the Firefox chrome. Features that require Firefox-only services or rendering primitives — including Firefox toolbar customization, Zen's complete animation and mouse-tracking service, split-view internals, tab drag-and-drop semantics, extension UI integration and every context-menu action — need separate native implementations and validation. They must not be described as transferred merely because a visual control exists.
