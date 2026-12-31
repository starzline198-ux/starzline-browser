# Roadmap

## Next
- **Code signing** with a Windows certificate, so the SmartScreen warning eventually goes away.

## Later
- More extensions on the popular list (`engine/shelf.rs`). The Chrome Web Store's terms only allow its own button, and that button only works in Chrome.
- Reading mode.

## Other systems
The interface and web engine are Windows-only. Most of `core/` and the pages in `src/web` could be reused; the window and engine layers would be rewritten: WKWebView on macOS, WebKitGTK on Linux. Neither is Chromium, so both would need their own compatibility testing.

## Versions
`version` in `src/rust/Cargo.toml` is the only place to change. Major: something people rely on changes. Minor: new features. Patch: fixes.

## Making a release
1. Run every test, and the benchmark if anything about memory changed. 2. Write what changed in `CHANGELOG.md` under `## <version>`, and commit. 3. `powershell tools/publish.ps1 -Version <version>`. It builds, signs, asks once, then tags and publishes.

`tools/release.ps1` on its own only builds: the setup file, `SHA256.txt` and the signed `latest.json` go to `dist/`. The update key is made once with `node tools/update.mjs make` and lives outside the project. Without it no copy accepts an update, so keep a backup. The updater is `src/rust/src/update.rs`.

Refresh Shield's lists (`node tools/gen-shield.mjs`) with each release: they go stale.
