# Architecture

## Why this stack
- **WebView2 (Chromium).** Sites work as they do in Chrome, and Microsoft keeps the engine patched on every PC. Nothing to bundle, so the installer stays small and security fixes don't wait for us.
- **C# and WPF on .NET Framework 4.8.** Already in Windows 10 and 11, so there is no runtime to install. The web views are attached straight to the window (`CoreWebView2Controller`), which avoids the heavier WPF control.
- **Not Rust, not Electron.** Measured with five real sites open, our own code was 54 MB of 1,270 MB; the rest is the engine and the pages, which a Rust shell would need too. Electron would bundle a second Chromium and add a Node process.

## Processes
One `Starzline.exe` per person, with a named pipe that receives links from later launches. WebView2 runs the browser, GPU, network and page processes. Pages from different sites are isolated from each other by Chromium as usual.

## The parts
| Part | Job |
|---|---|
| `App` | Start, single copy, session restore, crash offer |
| `Core/Omnibox` | Is it an address or a search? |
| `Core/JsonFile` | Settings, bookmarks, downloads and session: written to a temporary file, swapped in, previous version kept as `.bak` |
| `Core/History` | SQLite, through the copy that ships with Windows |
| `Engine/BrowserTab` | One tab and its life: live, frozen, suspended, crashed |
| `Engine/InternalPages` | Serves `starzline://` pages from inside the program with a strict content policy |
| `Engine/Bridge` | The only door from those pages to the program: a fixed list of commands, a shorter one in private windows |
| `Engine/BrowserEngine` | Starts the engine and loads Shield |
| `Memory/*` | Measuring, and putting tabs to sleep |
| `Ai/*` | Orb: the conversation loop, its hands on the page, and its files |

## How a tab sleeps
1. **Freeze** after 60 seconds in the background: scripts stop and Windows may take the page's memory. Coming back is instant.
2. **Suspend** after 5 minutes (you can change it; 1 minute when the PC is nearly out of memory): the page's process ends. The address, back and forward list and scroll position are kept, and the page reloads when you return.

Never: the tab you're looking at, tabs playing sound, downloading, using the camera or microphone, loading, waiting for an answer, pinned (unless you allow it), on your keep-awake list, or holding text you haven't sent. Typing is watched from an isolated world that the page can't see, and embedded frames are asked too.

## Security
- Web content has no access to the program. Host objects are off, messages are off except on our own pages, and every message's source is checked.
- Websites can't open, frame or load `starzline://` addresses.
- SmartScreen, certificate warnings, the sandbox and site isolation are left on. No security feature is switched off.
- One engine feature is off: the spare page process Chromium keeps warm. That is a memory choice, not a security one.
- Orb's keys are encrypted for your Windows account (DPAPI). Orb works in an isolated world, so pages can't imitate or read it.
- Shield is a set of rules the engine applies. It contains no code and can't read pages.

## Orb
A loop: the conversation goes to an OpenAI-compatible provider, which replies with text or a tool call. Each action returns the page as it is afterwards, which saves a round trip per step. Lists and tables are collected by code on the PC and saved from there, so the model never retypes rows. The approval step sits in `Agent.MayAsync`, where a page or a model can't talk its way round it.
