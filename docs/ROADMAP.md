# Roadmap

## Next
- **Automatic updates.** Publish `latest.json` (version, address, SHA-256) with each release. Check once a day, download, verify hash and signature, install when the browser closes. This needs a code-signing certificate first, or updates can't be trusted.
- **Code signing**, which also removes the SmartScreen warning.
- Drag a tab out into its own window; tab groups.
- Real-model tests for Orb.

## Later
- Extensions from the Chrome Web Store. WebView2 only loads unpacked ones today.
- Reading mode, split view, vertical tabs.

## Other systems
The interface and web engine are Windows-only. `Core/`, `Ai/` and the pages in `src/web` could be reused; the window and engine layers would be rewritten: WKWebView on macOS, WebKitGTK on Linux. Neither is Chromium, so both would need their own compatibility testing.

## Versions
`<Version>` in `src/Starzline/Starzline.csproj` is the only place to change. Major: something people rely on changes. Minor: new features. Patch: fixes.

## Making a release
1. Update the version. 2. Run every test. 3. Run the benchmark if anything about memory changed. 4. `powershell tools/release.ps1`. 5. Install over the previous version and check that tabs and settings survive. 6. Tag it.

Refresh Shield's lists (`node tools/gen-shield.mjs`) with each release: they go stale.
