# Changelog

What changed in each version, newest first. Version numbers follow [semantic versioning](https://semver.org).

## 1.3.2

- Fixed: after a video or F11 had filled the screen, a maximized window kept that size, and a taskbar that hides itself away no longer came up over it.

## 1.3.1

- Fixed: a photo, link, text or file dragged from a page can be taken to another tab. Hold it over the tab for a moment, and drop it on the page that opens. It works for tabs down the side, folded groups and other windows too.

## 1.3.0

- Tab groups: put tabs together under a name and a colour, and fold them away with a click. A group can be moved to its own window, closed, and brought back with Ctrl+Shift+T.
- Tabs can go down the side instead of across the top, with their names or as icons only. It's in Settings, Appearance, and in a tab's menu.
- Split view: two pages side by side. Each half says which site it is, and the address bar is about the one you're using. Alt+Shift+N, a tab's menu, or a link's menu.
- Send a page to your phone: a QR code to point your phone's camera at. It's made on this PC, and nothing is sent anywhere.
- Always allow copying and right-clicking on sites that block them, for the sites you choose.
- With many tabs open, the ones you left longest ago are suspended after two minutes instead of five. The five you left last keep the full time.
- Tabs in a folded group are paused and suspended sooner.

## 1.2.0

- Drag a tab out of the row to give it a window of its own, and drop it on another window to put it there. The page carries on as it was, without loading again. A tab's menu can do it too.
- The downloads panel scrolls, so older downloads are there without opening the full history.
- Ctrl+Shift+T steps back through everything you closed: tabs return to their place, and a closed window returns with all its tabs. It still works after a restart. Private windows are never remembered, and clearing history clears this too.
- Popular extensions can be added with one click from the Extensions page. They come from their makers' own pages on GitHub, each file is checked against the fingerprint GitHub lists, and you see what it can do before it's added. The page also says when there's a newer version.
- Fixed: closing a tab while its page was still starting could show "The page couldn't be opened" on another tab.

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
