# Shared semantic palette

HyprCube owns `$XDG_CONFIG_HOME/hypr/hyprcube-palette.toml`. The config root defaults to `~/.config`. Consumers read this file on startup or when they reload their configuration. Writing a copy to each consumer would lose override provenance.

Version 1 sets the root integer `version = 1`. The `[colors]` table contains six required strings.

| Role | Meaning |
| --- | --- |
| background | Main canvas |
| foreground | Primary text |
| accent | Selected or active elements |
| urgent | Attention or error |
| surface | Raised controls and panels |
| overlay | Separators and secondary elements |

Colors accept six RGB or eight RGBA hex digits with an optional leading hash. HyprCube retains its existing `[fonts]` and `[style]` sections. New consumers should ignore additional fields, read an unversioned file as legacy v1, reject unsupported explicit versions and malformed role sets, and use their own defaults when the file is unavailable. Reading a palette never writes one. Explicit saves replace the file atomically and retain additive TOML keys.

HyprDeck layers shared colors onto shipped base themes before applying local overrides. HyprSaver builds a gradient named `hyprcube` and selects it when no palette or palette rotation was specified. Saver's explicit palette, playlists, monitor and CLI choices retain their normal precedence.

HyprCube ships the canonical Vexa preset in `crates/hyprcube-core/themes/vexa.toml`. Its installer publishes the same file under `share/hyprcube/palettes/vexa.toml`. Consumers search the XDG data directories for this fallback. An explicit shared palette takes precedence. The standalone apps retain their built-in fallback if HyprCube is absent.

Vexa's main six roles describe its midnight drawers, light text and cyan highlights. Optional v1 roles `emphasis`, `muted` and `selection` describe bright cues, secondary text and selected-row fills. Older palettes derive these from accent, overlay and surface. The separate bar roles are `panel_background`, `panel_foreground`, `panel_accent`, `panel_separator`, `panel_active`, `panel_inactive` and `panel_active_text`. Their respective fallbacks are background, foreground, accent, overlay, accent, surface and foreground. Appearance displays and edits every role. Selecting an older preset restores its inherited values.

Vexa's window-list and workspace buttons use the bar roles before explicit user theme and module overrides. Weather and astronomy chart series, severity indicators and agent notifications keep their identifying colors. HyprSaver uses emphasis as its fourth gradient stop when available. Six-role palettes keep their original urgent-color stop.

The legacy compatibility fixture lives in
[hyprcube-core tests](../../crates/hyprcube-core/tests/fixtures/palette-v1-legacy.toml).
HyprDeck and HyprSaver pin the legacy fixture in their tests. HyprDeck also
pins Vexa and HyprSaver uses a synthetic set of current roles. Refresh Deck's
pinned Vexa fixture when this preset changes. Consumers assert
their resolved drawer colors or shader stops independently.

## Midnight Instrument controls

| Optional v1 role | Vexa preset | Legacy fallback |
| --- | --- | --- |
| `card_background` | `#152238` | `background` |
| `control_border` | `#6A809E` | `overlay` |
| `control_primary_ink` | `#0B152B` | `background` |

Only a primary action uses solid `accent` with `control_primary_ink`. Secondary controls use `surface` and may use the functional border. Selected states use `selection` with a thin accent underline or check; keyboard focus uses its own offset outline. Hover and press are local adjustments to the control's base tone. These roles do not replace semantic severity colors or alter shader gradients. Existing v1 files remain valid and are never migrated on reads.
