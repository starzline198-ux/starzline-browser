# Changelog

What changed in each version, newest first. Version numbers follow [semantic versioning](https://semver.org).

## 1.1.0

- Orb, the assistant, is gone, to keep the browser simple. Its button, its settings and its keyboard shortcut went with it.
- Any AI keys you gave Orb are deleted from this PC the first time the new version opens. To cancel a key altogether, do that on the provider's own website.
- Everything else you have in Starzline stays as it was.

## 1.0.0

The first public release.

### The browser
- A window drawn by Starzline itself around Microsoft WebView2, the Chromium engine behind Edge.
- Tabs you leave are frozen after a minute and suspended after five, and come back where you left them. Tabs with sound, downloads or unsent typing are left alone.
- A Memory manager with measured figures for every tab.
- Shield blocks ads and trackers before they load.
- Bookmarks, history, downloads, private windows, saved zoom for each site, and Chrome's keyboard shortcuts.
- Saved passwords, encrypted by Windows, filled in only when you pick one.
- Light and true black themes, accent colours, wallpapers, or a photo of your own.
- Move in from Chrome, Edge, Brave, Opera, Vivaldi, Chromium, Firefox or Zen: bookmarks, history, download list and favourite sites. Passwords come over as the file Google or Chrome lets you save.
- Extensions can be brought over from Chrome, Edge and Brave, or added from a file.

### Updates
- Starzline tells you when there's a new version, and one click installs it and brings your tabs back. Updates are signed, and anything unsigned is refused.

### Orb
- An assistant that can read the page, click, type, and turn lists into Excel or CSV files. It uses your own account with an AI provider, or Ollama on your PC.
- It asks before it types, presses anything that matters, reads another tab, or takes anything from one site to another. It doesn't get passwords, or boxes it recognises as card details or one-time codes.

### Known limits
- The installer isn't signed yet, so Windows shows a warning.
- The Chrome Web Store's install button doesn't work.
