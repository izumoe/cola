# sheet & mobile UI design guide

conventions established across the ios (swiftui) and android (compose) bottom sheet rewrites.

## principles

- no button soup. replace vertical stacks of full-width bordered buttons and inline per-row pill buttons with equal-weight icon tiles, grouped rows, or drill-in pages.
- one primary pattern per sheet.
  - info / hub sheets: header identity -> 2-3 equal `SheetActionTile`s for frequent actions -> grouped `SheetNavRow` sections -> quiet `SheetDestructiveRow` at the bottom below a hairline.
  - management / multi-step flows: push pages inside the sheet (`NavigationStack` on ios, back-stack state + `AnimatedContent` on android) instead of segmented tabs and stacked modal sheets.
  - list rows: tap runs the primary action (open page, copy link); trailing `⋯` menu (`Menu` / `DropdownMenu`) holds secondary and destructive actions. no inline edit/delete pills on rows.
  - destructive actions: always require confirmation before executing.
  - friction where intentional: keep infrequent/high-impact creation (e.g. new channel) one tap inside a page rather than on the hub quick tiles.
  - reordering: keep reorder controls out of main lists; use a dedicated reorder mode with drag handles and explicit Save/draft semantics.
  - triage: inline Approve / Dismiss capsules are fine when deciding on pending items one by one (e.g. join requests).
- visible states
  - spinners live inside the triggering tile or trailing header slot.
  - errors sit inline under the header or action row.
  - Save actions in editors/settings stay disabled or hidden until the draft is dirty and valid.
  - never fake unsupported backend features in the UI.
- edge-to-edge where visual. drop outer sheet padding only for payloads that need full-bleed headers or in-sheet navigation bars (`SpaceInfo`, `SpaceAdmin`), and restore `20` horizontal padding inside content.

## palette & geometry

colors are resolved at runtime, not hardcoded in sheets:
- android: `MaterialTheme.colorScheme` (monet / dynamic colors on api 31+, falling back to `ColaDarkColorScheme` / `ColaLightColorScheme` in `ColaTheme.kt`).
- ios: `ColaTheme` tokens (`ColaTheme.accent`, `ColaTheme.surface(isDark:)`, semantic foregrounds).
- static defaults (only when dynamic color isn't active): accent `#D97736` (dark) / `#C46121` (light), surface `#1C1C1F` (dark) / `#F1EFEA` (light).

geometry & opacity tokens:
- grouped fill / tile fill: `primary` / `onSurface` at `6%` opacity
- active tile fill: accent (`primary`) at `18%` opacity, foreground tinted accent
- hairline divider: `1px` / `1dp` at `8%` opacity
- disabled opacity: `45%`
- corner radii: `28` sheet (ios), `22` overlapping icon cutout, `18` space icon, `16` tiles / groups / cards, `14` inline link card, `12` text fields
- spacing: `20` horizontal content padding, `8` between tiles, `14 x 12` row padding (`14` horizontal, `12` vertical)
- icons: phosphor bold weight, template-rendered on ios (`Assets.xcassets`) and vector drawables on android (`res/drawable`).
- TODO: encode them all properly per-language

## shared components

please keep APIs mirrored between [SheetComponents.swift](file:///Users/natalie/code/cola/platforms/ios/SheetComponents.swift) and [SheetComponents.kt](file:///Users/natalie/code/cola/platforms/android/app/src/main/java/dev/cola/mobile/SheetComponents.kt):

- `SheetActionTile`: icon over label, optional active/loading/enabled states, equal width in an `HStack`/`Row` (`spacing: 8`).
- `SheetDestructiveRow`: top hairline, red semibold label, trailing caret or spinner.
- `SheetSectionHeader`: uppercase caption semibold, secondary color.
- `SheetGroup` + `SheetRowDivider`: rounded `16` container with `1px`/`1dp` hairlines between rows.
- `SheetNavRow`: `18` accent icon, title, optional trailing value, optional chevron.
- `SheetToggleRow`: title, optional subtitle, accent-tinted toggle/switch.
- `SheetItemRow`: optional leading slot, title + optional capsule tag + optional subtitle, optional trailing slot, optional tap action.
- `SheetMoreMenuLabel` (ios) / `SheetMoreButton` (android): `ic_phosphor_dots_three` at `18` in a `32` hit target.
- `ReorderableColumn` (android): drag-handle reordering for small non-lazy lists (no auto-scroll).
