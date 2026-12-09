#!/bin/bash
set -e
cargo build --release
sudo install -Dm755 target/release/hyprcube /usr/local/bin/hyprcube
sudo install -Dm644 crates/hyprcube-core/themes/vexa.toml /usr/local/share/hyprcube/palettes/vexa.toml
