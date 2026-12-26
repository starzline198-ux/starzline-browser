#!/usr/bin/env bash
# Runs the built browser against a throwaway profile with remote debugging on. usage: tools/dev.sh <profile dir> [args…]
dir="$1"; shift
WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS="--remote-debugging-port=${PORT:-9333}" "$(dirname "$0")/../src/Starzline/bin/Release/Starzline.exe" --data-dir="$dir" "$@" &
echo $!
