# Obscura interface redesign

## Visual direction

The user-authored Figma concept **Obscura Browser — Deep Graphite UI Concept** is the visual source of truth. The interface uses a quiet, high-contrast graphite system with a restrained teal accent.

| Token | Value |
|---|---|
| Base | `#171A20` |
| Panel | `#20252D` |
| Elevated | `#272E38` |
| Border | `#343D49` |
| Text | `#F1F4F8` |
| Muted | `#A1ACBA` |
| Accent | `#55C5B0` |

Typography uses bundled Inter for interface hierarchy and JetBrains Mono for address and technical labels. The type scale is display 36/44, heading 24/32, body 14/22 and label 12/16. Spacing follows an 8 px base unit and an 8/16/24/32 px rhythm.

## Browser chrome and start page

The target desktop composition specifies a 40 px titlebar, 44 px tab strip, 64 px toolbar and 72 px navigation rail. Interactive icon targets are 40 × 40 px, with 10–14 px control radii and a 2 px accent focus ring.

The start page hierarchy is:

1. Eyebrow: **A CALMER PLACE TO START**
2. Heading: **A quieter way to browse.**
3. Supporting copy: **A focused space for the things you do online.**
4. Search field: **Search the web or enter an address**, with the Ctrl+K hint.
5. Four editable quick-access cards: GitHub / Code & projects; Figma / Design workspace; Documentation / Reference library; Reading list / Saved for later.
6. Recently visited section, history action and privacy status.

Quick-access destinations are user-editable and persisted in local browser settings. Existing navigation, session, bookmarks, history, downloads, workspaces and CDP rendering behavior must remain intact during visual changes.

## Interaction states

Native controls use distinct default, hover, pressed and disabled states. Keyboard focus is visibly indicated with the teal accent. Hover and pressed styling must remain legible against the graphite surfaces.

## Scope boundary

This redesign transfers the supplied Figma visual system and browser start-page composition. It does not claim full Zen Browser feature parity; unrelated browser features should not be added merely because they appear in separate exploratory notes.

## Validation

The Windows CI workflow checks formatting, compilation, tests, Clippy, runtime smoke behavior and release packaging. A successful CI run does not replace manual GUI validation at 1440 × 900, 1280 × 800 and a narrower window. Pixel-level completion must not be claimed until screenshots are compared against the Figma frames.
