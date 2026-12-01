#!/bin/sh
# Latest stable into the cached RUSTUP_HOME/CARGO_HOME; $1 is an optional comma list of components.
set -eu
mkdir -p "$RUSTUP_HOME" "$CARGO_HOME" "$CARGO_TARGET_DIR"
if [ ! -x "$CARGO_HOME/bin/rustup" ]; then
  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs \
    | sh -s -- -y --no-modify-path --default-toolchain none
fi
echo "$CARGO_HOME/bin" >> "$GITHUB_PATH"
"$CARGO_HOME/bin/rustup" toolchain install stable --profile minimal ${1:+--component "$1"}
"$CARGO_HOME/bin/rustup" default stable
"$CARGO_HOME/bin/rustc" --version
