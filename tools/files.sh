#!/usr/bin/env bash
# Builds Starzline Files with the same copy of Rust. usage: bash tools/files.sh build --release
cd "$(dirname "$0")/.." || exit 1; R="$(cygpath -m "$PWD")"
export RUSTUP_HOME="$R/.tools/rustup" CARGO_HOME="$R/.tools/cargo" CARGO_TARGET_DIR="$R/src/rust/target" PATH="$PWD/.tools/binutils:$PATH"
# keeps the folder this was built in out of the finished program
S=$'\x1f'; export CARGO_ENCODED_RUSTFLAGS="--remap-path-prefix=$(cygpath -w "$PWD")=.${S}--remap-path-prefix=$R=."
c="$1"; shift; exec nice -n 10 .tools/cargo/bin/cargo.exe "$c" --manifest-path src/files/Cargo.toml "$@"
