---
name: starzline-dev
description: Build, run, test and photograph Starzline Browser. Use when changing anything in this repository or checking that a change works in the real program.
---
1. Close any test copy you started (by PID; never one the person opened), then build: `npx tsc -p src/web/tsconfig.json && bash tools/rust.sh build --release` (use `bash tools/rust.sh check` while writing).
2. Run the test files that cover the change (table in `docs/TESTING.md`), two or three at once. A log line in the throwaway profile's `starzline.log` counts as a failure.
3. To poke at something by hand, write a short script against `tests/e2e/harness.mjs`: `new Browser().start([url])`, `b.ui(...)` for native controls, `b.page(url)` for web content, `b.call(page, command)` for internal pages.
4. For anything visible, run `node tools/tour.mjs <folder> dark` and `light`, and look at the pictures.
5. For anything about memory, run `node bench/bench.mjs` alone on the PC and update `docs/PERFORMANCE.md` with what it says, better or worse.
