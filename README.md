<p align="center"><img src="site/img/logo.png" width="88" alt=""></p>
<h1 align="center">Starzline Browser</h1>
<p align="center">A free browser for Windows that feels like Chrome and puts tabs you aren't using to sleep.</p>
<p align="center"><b><a href="https://github.com/starzline198-ux/starzline-browser/releases/latest">Download for Windows</a></b> · <a href="https://starzline.pages.dev/">Website</a> · <a href="PRIVACY.md">Privacy</a> · <a href="CHANGELOG.md">What's new</a></p>

![Starzline's new tab page](site/img/newtab-dark.webp)

Starzline is written in Rust. It draws its own window and shows web pages with Microsoft WebView2, the same Chromium engine as Edge, so sites work the way they do in Chrome.

## Install

1. Download the setup file (`Starzline-Setup-...exe`) from the [latest release](https://github.com/starzline198-ux/starzline-browser/releases/latest).
2. Run it. It installs just for you and doesn't need an administrator.

**You need** Windows 11, or Windows 10 version 1809 or later, 64-bit. If Microsoft WebView2 is missing, setup downloads it. Windows 11 already has it.

### "Windows protected your PC"

Windows shows this for programs that aren't signed and that few people have downloaded yet. Starzline is new and isn't signed, so you'll see it.

To check that your download is the real one, compare its SHA-256 with the one on the release page. In PowerShell:

```powershell
Get-FileHash .\Starzline-Setup-*.exe
```

If they match, choose **More info**, then **Run anyway**. If they don't, delete the file. You can also [build it yourself](#build-it-yourself).

## What it does

- **Puts tabs to sleep.** Tabs you leave are frozen after a minute and suspended after five (two, for the oldest when many are open), and come back where you left them. Tabs with sound, a download or unsent typing are left alone. The Memory manager shows measured figures for every tab.
- **Blocks ads and trackers** before they load. This is called Shield, and you can turn it off for any site.
- **Moves you in** from Chrome, Edge, Brave, Opera, Vivaldi, Chromium, Firefox or Zen: bookmarks, history, download list and favourite sites.
- **Runs extensions.** Add popular ones like Dark Reader and SponsorBlock with one click, straight from their makers. Bring others over from Chrome, Edge or Brave, or add them from a file.
- **Tab groups.** Put tabs together under a name and a colour, and fold them away with a click.
- **Split view.** Two pages side by side in one window: Alt+Shift+N, or right-click a tab or a link.
- **Tabs down the side**, with their names or as icons only, if you'd rather have them there.
- **Sends a page to your phone** with a QR code, made on your PC.
- **Lets you copy and right-click** on sites that block it, for the sites you choose.
- **Tabs move between windows.** Drag one out and it gets its own window. Drop it on another window to put it there. The page carries on without loading again.
- **Updates in one click.** A bar tells you when there's a new version. Press Update, and Starzline installs it, opens again and brings your tabs back. Every update is signed, and one that isn't is refused.
- **Looks how you like.** Light, true black, wallpapers, or your own photo.

### What it looks like

| Sleeping tabs | Wallpapers and colours |
|---|---|
| ![The Memory manager with six tabs suspended](site/img/memory.webp) | ![The Customise panel](site/img/looks.webp) |

![The update bar](site/img/update.webp)

## What it doesn't do

- **Install from the Chrome Web Store.** Its button doesn't work here. Extensions don't update by themselves either: ones from the popular list have an Update button when there's a newer version.
- **Bring over your sign-ins.** Browsers lock those to themselves. Passwords can come over as the file Google or Chrome lets you save.
- **Make you anonymous.** Private windows save nothing on this PC, but websites, your employer and your internet provider can still see what you do.
- **Run on Mac, Linux or phones.** It's built on Microsoft's WebView2, which is only for Windows.

## Next to Chrome and Brave

The same four pages, in the same size of window, each with a brand-new profile.

| Starzline | Chrome | Brave |
|---|---|---|
| ![Starzline](site/img/side-starzline.webp) | ![Chrome](site/img/side-chrome.webp) | ![Brave](site/img/side-brave.webp) |

| | Starzline | Chrome | Brave |
|---|---|---|---|
| Blocks ads and trackers from the start | **Yes** | No | Yes |
| Can put idle tabs to sleep | **Yes** | Yes | Yes |
| Open source | **Yes** | Partly | Yes |
| Installs from the Chrome Web Store | **No** | Yes | Yes |
| Syncs between your devices | **No** | Yes | Yes |
| Mac, Linux and phones | **No** | Yes | Yes |

## Memory and speed

| | Starzline 1.0.0 | Chrome 159 | Brave 159 |
|---|---|---|---|
| Ten tabs, 75 seconds after the last one opened | 1,425 MB | 980 MB | 1,659 MB |
| After 2 minutes | 827 MB | 2,019 MB | 2,087 MB |
| After 8 minutes | 823 MB | 1,779 MB | 2,244 MB |

The saving comes from tabs going to sleep, so it isn't there straight away. At the first reading, 75 seconds after the last tab opened, Starzline used 1,425 MB, Brave 1,659 MB and Chrome 980 MB. About a minute later it was 827, 2,087 and 2,019 MB.

Measured on 27 December 2026 on a laptop with 16 GB of memory and Windows 11, with the same 10 sites, a new profile and default settings in each browser. It's the memory Task Manager shows, added up over all of a browser's processes. One run each, so expect your numbers to differ. Speed results and the method are in [docs/PERFORMANCE.md](docs/PERFORMANCE.md).

## Privacy

Starzline itself sends no usage data. Your search engine gets what you type in the address bar, unless you turn that off. Microsoft's engine may send some data to Microsoft. [PRIVACY.md](PRIVACY.md) lists everything.

## Starzline Files

The code for Starzline Files, a small file explorer with the same look, is here too. It isn't in the browser's setup file. See [docs/FILES.md](docs/FILES.md).

Some pictures here show Wikipedia's [Lighthouse](https://en.wikipedia.org/wiki/Lighthouse) article; see [THIRD-PARTY.md](THIRD-PARTY.md) for credits.

## Build it yourself

You need Windows, [Git for Windows](https://git-scm.com/download/win) and [Node.js](https://nodejs.org) 22 or later. Everything else is downloaded into the project's own `.tools` folder.

```powershell
git clone https://github.com/starzline198-ux/starzline-browser
cd starzline-browser
npm ci
powershell -ExecutionPolicy Bypass -File tools/setup.ps1
powershell -ExecutionPolicy Bypass -File tools/release.ps1
```

The setup file appears in `dist`. [CLAUDE.md](CLAUDE.md) is a short map of the code, and [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) goes further.

## Help out

Bugs and ideas: [open an issue](https://github.com/starzline198-ux/starzline-browser/issues/new/choose). Code: [CONTRIBUTING.md](CONTRIBUTING.md). Security problems: [SECURITY.md](SECURITY.md), not a public issue.

## Licence

[GPL-3.0](LICENSE). You can use, change and share Starzline, and copies you share must stay open source. Other people's work inside it is credited in [THIRD-PARTY.md](THIRD-PARTY.md).

Starzline isn't connected to Google, Microsoft or Brave.
