# Lapis HUD design tokens

Extracted from `lapis-launcher` (`src/lib/styles/{tokens,presets,base}.css`, `src/lib/theme/`,
`src/lib/components/`, `DESIGN.md`). For milestone 2, `crates/lapis-hud-app`. If the launcher
and this file disagree, the launcher wins.

Sections 1–5 are **extracted**. Section 6 is **proposed**: the launcher has no toast,
notification or overlay component.

## 1. Color: "Lapis Default" (dark), resolved to sRGB

The launcher computes `oklch()` at run time; these are the results for seed hue 264 / chroma
0.08 and accent hue 267 / chroma 0.16.

| Token | sRGB | Use |
| :--- | :--- | :--- |
| `bg-canvas` | `#060D1D` | deepest |
| `bg-rail` | `#0B1324` | sidebar |
| `bg-surface` | `#11192A` | cards |
| `bg-elevated` | `#192133` | modals, popovers |
| `bg-hover` | `#212A3C` | hover |
| `bg-active` | `#293345` | selected, progress track, icon placeholder |
| `border-subtle` | `#273043` | 1 px hairline |
| `border-strong` | `#6E86B7` | focused, selected |
| `text-primary` | `#EFF2F7` | |
| `text-secondary` | `#C3C7D1` | |
| `text-muted` | `#A5ABB7` | |
| `accent` | `#749BFF` | gamut-clipped |
| `accent-fg` | `#090D16` | text on accent |
| `accent-soft` | `accent` at 18% alpha | badge fills, focus glow |
| `scrim` | `bg-canvas` at 70% alpha | behind modals |
| `shadow` | `bg-canvas` at 40% alpha | drop shadows |

Status colors are fixed, never tinted by theme: installed `#22C55E`, running `#4F7CFF`,
warn `#F59E0B`, error `#EF4444`.

## 2. Pills and rarity

Pill: radius 999, padding 1 × 8, 12 px weight 500, 1 px border of the tone at 40% alpha.
Fill is `mix(tone 14%, bg-surface)`, text `mix(tone 55%, text-primary)`, both in oklab.

| Wire rarity | Label | Tone | Border base | Fill | Text |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `Common` | Common | neutral | `#C3C7D1` | `#262E3F` | `#D6DAE2` |
| `Uncommon` | Uncommon | installed | `#22C55E` | `#162F34` | `#93DBA5` |
| `Rare` | Rare | accent | `#749BFF` | `#1D2944` | `#AAC4FF` |
| `UltraRare` | Ultra rare | warn | `#F59E0B` | `#2C2B31` | `#F5C691` |

Unknown rarity: draw no pill.

## 3. Typography and icons

Fonts are bundled, never fetched. M2 adds them to `assets/` with their OFL licence files.

| Role | Family |
| :--- | :--- |
| UI and body | Inter (variable) |
| Headings | IBM Plex Sans (400, 500, 600) |
| Numbers that tick, percentages, paths | JetBrains Mono, tabular figures |

Base 14 px, line height 1.45. `h1` 24, `h2` 18, `h3` 15 (line height 1.2). Pill 12, sidebar
count 11. Names are weight 600, buttons 500, descriptions `text-muted`.

Icons: Lucide, 1.5 px stroke, 16 px in buttons and rails, 18 px in section headers.

## 4. Geometry

All values are logical pixels at UI scale 100% (the launcher allows 80–130%).

- Radius: `base` 8 (user range 0–16): cards, panels. `base × 0.75` = 6: buttons, inputs,
  sidebar items, achievement icons. 999: pills, progress bars, toggles.
- Card: `bg-surface`, 1 px `border-subtle`, radius 8, padding 14.
- Modal: `bg-elevated`, 1 px `border-subtle`, radius 8, shadow `0 24 64`, scrim behind.
- Achievement row: icon 48 × 48, gap 12, text grows, then pill, then percentage.
- Sidebar item: padding 7 × 10, gap 10; active is `bg-active` with 1 px `border-strong`.
- Buttons: height 32 (small 28), side padding 14 (small 10). Primary is `accent` with
  `accent-fg`; secondary is `bg-surface` with `border-subtle`.
- Focus: 2 px `accent` outline, offset 2, plus a 5 px `accent-soft` glow.
- Progress bar: height 6, `bg-active` track, `accent` fill.
- Toggle (`src/lib/components/ui/Toggle.svelte`): 40 × 22, padding 2, 1 px `border-strong`
  border, radius 999, `bg-active` track, 16 px `text-primary` thumb (so 3 px in). On: `accent`
  track and border, `accent-fg` thumb moved 18 px right, with a `motion-base` spring.
  Disabled: opacity 0.5.

The launcher has no backdrop blur or translucent "glass" surfaces. Cards and modals are opaque.

## 5. Motion

Buttons and toggles 150 ms `ease`; theme changes 300 ms `ease`; indeterminate progress 1.4 s
linear. With reduced motion on, every transition and animation is off.

## 6. Toasts and quick menu (proposed)

- Stack: bottom-right, 16 from the edges, gap 8, at most 3, newest nearest the corner.
- Toast: width 340, `bg-elevated`, 1 px `border-subtle`, radius 8, padding 14, shadow `0 8 24`.
- Content: 48 px icon (radius 6, `bg-active` placeholder), gap 12, title 14/600 on one line with
  ellipsis, description 12 `text-muted` on at most two lines, rarity pill below.
- Without presentation details: title is the `apiName`, no description, no pill.
- Enter 300 ms `ease` (fade and 16 px slide), exit 150 ms fade, on screen 6 s. Timers hold
  while the game is suspended.
- Quick menu: `scrim` over the game, one modal-style panel, sidebar-item navigation.
- Sync toasts: the same card, with a status glyph in the icon's place: the 48 px `bg-active`
  placeholder (radius 6) with a centred 16 px disc in the status tone: synced `installed`
  `#22C55E`, error `#EF4444`, offline and conflict `warn` `#F59E0B`. Title 14/600
  `text-primary`, description 12 `text-muted`, no pill.
- Quick menu `Saves` row: label 14 `text-primary`, value 14 `text-secondary` (the error state
  in the error colour), ellipsized to fit beside the label.
- Quick menu private switch row, above the snapshot button after a section gap: label 14
  `text-primary` on the left, ellipsized to the room the switch leaves; the launcher's toggle
  (§4) at the right, centred in a 22 px line; a 12 `text-muted` hint line under it; then, when
  there is one, a 12 caption (`text-muted`, or the error colour for a refusal or no answer).
  Disabled is drawn as every colour mixed 50% over `bg-elevated` (the panel is opaque, so it
  looks as the launcher's opacity 0.5). The focused item (the switch or the snapshot button,
  moved with Up/Down) gets the §4 focus outline, without the glow; on a disabled switch the
  outline is dimmed like the rest. No thumb animation in v1:
  the menu redraws at its 100 ms idle pace, so the thumb jumps, as with reduced motion.

## 7. Not covered in v1

The launcher keeps theme preset, accent, roundness, scale and fonts in its web view's
`localStorage`, which the HUD cannot read, and tints its surfaces from game artwork. v1 uses
the defaults above. Following the user's theme needs the launcher to publish it.
