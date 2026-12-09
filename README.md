# HyprCube

HyprCube is a graphical settings editor for Hyprland. Its Appearance panel controls the shared colors used by HyprCube, HyprDeck, and HyprSaver.

[![CI](https://github.com/maravexa/hyprcube/actions/workflows/ci.yml/badge.svg)](https://github.com/maravexa/hyprcube/actions/workflows/ci.yml)
[![Crates.io](https://img.shields.io/crates/v/hyprcube)](https://crates.io/crates/hyprcube)
[![AUR](https://img.shields.io/aur/version/hyprcube)](https://aur.archlinux.org/packages/hyprcube)

## Requirements and quick start

The desktop app requires a Linux Wayland session. Source builds need Rust
1.88 or newer, pkg-config, and Wayland and xkbcommon development headers.
Install Git to use configuration history. Live settings preview and monitor
control require Hyprland IPC.

```sh
cargo build --release --locked
./target/release/hyprcube --help
./target/release/hyprcube
```

`install.sh` installs the binary to `/usr/local/bin` and the Vexa preset to
`/usr/local/share/hyprcube/palettes/vexa.toml` using `sudo`. Native packages
place the preset under `/usr/share`. The portable archive includes a `share/`
tree that can be copied into an XDG data directory. Cargo installs the binary,
which includes the preset for use within HyprCube.

## Configuration

Appearance starts with Vexa and saves edits to
`$XDG_CONFIG_HOME/hypr/hyprcube-palette.toml`, normally under `~/.config`.
F6 switches panels. Tab and Shift+Tab move focus, and Space or Enter operates
a focused toggle. In Appearance, use arrows to preview presets, Enter to
edit a color by hex, Escape to close the picker, and Ctrl+S to save.

## Integrations

HyprCube can manage Hyprland input and display settings, Hyprpaper wallpapers,
HyprDeck modules, and HyprSaver playlists. Git-backed history supports revisions
and named snapshots. Display and wallpaper Apply operations can change the live
desktop. See the [runtime safety guide](docs/runtime-safety.md).

## Documentation and license

- [Documentation index](docs/README.md) and [architecture](docs/architecture.md)
- [Shared palette contract](docs/decisions/0004-shared-palette.md) and [visual conventions](docs/visual-conventions.md)
- [Changelog](CHANGELOG.md), [development](docs/development.md), and [release guide](docs/release.md)
- [MIT License](LICENSE)
