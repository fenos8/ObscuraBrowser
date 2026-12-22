# Obscura — Figma Deep Graphite implementation

## Source of truth

The implementation target is the user-authored Figma file:
`Obscura Browser — Deep Graphite UI Concept`, root frame `0:1`.

Primary desktop frame: `Obscura Browser — Start` (`4:297`, 1440 × 900).
Foundation frame: `Deep Graphite — Design foundations` (`4:411`, 960 × 920).

This document records the implemented visual direction and the remaining validation boundary. It does not claim pixel-perfect validation until a Windows screenshot has been compared with the source frame.

## Design tokens

| Token | Value |
|---|---|
| Base | `#171A20` |
| Panel | `#20252D` |
| Elevated | `#272E38` |
| Border | `#343D49` |
| Text | `#F1F4F8` |
| Muted | `#A1ACBA` |
| Accent | `#55C5B0` |

Typography: Inter Semi Bold for interface hierarchy; JetBrains Mono for address and technical labels. Both families are bundled with the application under SIL Open Font License 1.1; their license texts are in `assets/fonts`.

Type scale: display 36/44, heading 24/32, body 14/22, label 12/16.

Spacing: 8 px base unit; 8/16/24/32 px rhythm; 12 columns, 24 px gutters, 80 px outer margins.

Chrome: titlebar 40 px, tabs 44 px, toolbar 64 px, navigation rail 72 px. Icon targets 40 × 40 px. Control radii 10–14 px. Keyboard focus uses the accent color.

## Start frame structure

1. Custom 40 px titlebar with brand, protection status and native window controls.
2. 44 px horizontal tab strip, selected tab 218 × 34 px, new-tab action.
3. 64 px toolbar with navigation, flexible address field, bookmark, downloads and settings.
4. 72 px navigation rail for home, bookmarks, history, downloads and settings.
5. Centered start page with eyebrow, mark, headline, description, 712 px search field, four quick-access cards, recent pages and privacy footer.

Quick-access destinations are user-editable and persisted in local browser settings. The Reading list shortcut opens the browser's saved-pages/bookmarks library rather than navigating to an unrelated placeholder website. Ctrl+K focuses the start-page search/address field. Navigation, session, bookmarks, history, downloads, workspaces and CDP rendering remain part of the existing browser shell.

## Validation

Required automated checks are defined in `.github/workflows/ci.yml`: formatting, Windows target check, tests, Clippy, runtime verification, CDP/rendering smoke test, release build and package.

Visual QA is still required on Windows at 1440 × 900, 1280 × 800 and a narrower window. Compare spacing, text metrics, clipping, focus/hover/pressed/disabled states and real browser content before calling the transfer complete.
