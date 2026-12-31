#!/usr/bin/env bash
# Runs the built browser against a throwaway profile with remote debugging on. usage: tools/dev.sh <profile dir> [args…]
case "$1" in ""|-*) echo "usage: tools/dev.sh <profile dir> [args...]"; exit 1;; esac
dir="$1"; shift
WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS="--remote-debugging-port=${PORT:-9333}" "$(dirname "$0")/../src/rust/target/release/Starzline.exe" --data-dir="$dir" "$@" &
echo $!
