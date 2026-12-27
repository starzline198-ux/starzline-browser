#!/usr/bin/env bash
# Runs cargo with the project's own copy of Rust, at low priority so the PC stays usable. usage: bash tools/rust.sh build --release
cd "$(dirname "$0")/.." || exit 1; R="$(cygpath -m "$PWD")"
export RUSTUP_HOME="$R/.tools/rustup" CARGO_HOME="$R/.tools/cargo" PATH="$PWD/.tools/binutils:$PATH"
# keeps the folder this was built in out of the finished program
S=$'\x1f'; export CARGO_ENCODED_RUSTFLAGS="--remap-path-prefix=$(cygpath -w "$PWD")=.${S}--remap-path-prefix=$R=."
c="$1"; shift; exec nice -n 10 .tools/cargo/bin/cargo.exe "$c" --manifest-path src/rust/Cargo.toml "$@"
