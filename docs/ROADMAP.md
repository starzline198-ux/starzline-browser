# Roadmap

## Next
- **Code signing** with a Windows certificate, so the SmartScreen warning eventually goes away.
- Drag a tab out into its own window; tab groups.
- Real-model tests for Orb.

## Later
- Extensions from the Chrome Web Store. WebView2 only loads unpacked ones today.
- Reading mode, split view, vertical tabs.

## Other systems
The interface and web engine are Windows-only. Most of `core/`, `ai/` and the pages in `src/web` could be reused; the window and engine layers would be rewritten: WKWebView on macOS, WebKitGTK on Linux. Neither is Chromium, so both would need their own compatibility testing.

## Versions
`version` in `src/rust/Cargo.toml` is the only place to change. Major: something people rely on changes. Minor: new features. Patch: fixes.

## Making a release
1. Run every test, and the benchmark if anything about memory changed. 2. Write what changed in `CHANGELOG.md` under `## <version>`, and commit. 3. `powershell tools/publish.ps1 -Version <version>`. It builds, signs, asks once, then tags and publishes.

`tools/release.ps1` on its own only builds: the setup file, `SHA256.txt` and the signed `latest.json` go to `dist/`. The update key is made once with `node tools/update.mjs make` and lives outside the project. Without it no copy accepts an update, so keep a backup. The updater is `src/rust/src/update.rs`.

Refresh Shield's lists (`node tools/gen-shield.mjs`) with each release: they go stale.
