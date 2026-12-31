# Architecture

## Why this stack
- **WebView2 (Chromium).** Sites work as they do in Chrome, and Microsoft keeps the engine patched on every PC. Nothing to bundle, so the installer stays small and security fixes don't wait for us.
- **Rust, with no interface framework.** The program is one exe with nothing to install. It draws its own window with Direct2D and DirectWrite, which are part of Windows, and uses native text boxes for typing.
- **Not Electron.** That would bundle a second Chromium and add a Node process.

The first version was C# and WPF (tag `csharp-1.0.0`). Its source is still in `src/Starzline`, and the build uses the logo and lists in its `Assets` folder. The web engine and the pages use most of the memory in either version.

## Processes
One `Starzline.exe` per person, with a named pipe that receives links from later launches. WebView2 runs the browser, GPU, network and page processes. Pages from different sites are isolated from each other by Chromium as usual.

## The parts
| Part | Job |
|---|---|
| `app.rs` | Start, single copy, session restore, crash offer, the list of windows |
| `exec.rs`, `events.rs` | Everything runs on one interface thread: small tasks, timers, news of changes |
| `core/omnibox.rs` | Is it an address or a search? |
| `core/jsonfile.rs` | Settings, bookmarks, downloads and session: written to a temporary file, swapped in, previous version kept as `.bak` |
| `core/history.rs` | SQLite, through the copy that ships with Windows |
| `engine/tab.rs` | One tab and its life: live, frozen, suspended, crashed |
| `engine/pages.rs` | Serves `starzline://` pages from inside the program with a strict content policy |
| `engine/bridge.rs` | The only door from those pages to the program: a fixed list of commands, a shorter one in private windows |
| `engine/env.rs`, `shield.rs` | Starts the engine and loads Shield |
| `engine/measure.rs`, `lifecycle.rs` | Measuring, and putting tabs to sleep |
| `ui/surface.rs` | One drawn window. A function draws it and lists its controls; that list answers the mouse, the keyboard and screen readers |
| `ui/window.rs` | The browser window and what each command does |
| `ui/uia.rs` | Tells screen readers (and the tests) what's on screen |

## How a tab sleeps
1. **Freeze** after 60 seconds in the background: scripts stop and Windows may take the page's memory. Coming back is instant.
2. **Suspend** after 5 minutes (you can change it; 2 minutes for all but the five tabs left last, and 1 minute when the PC is nearly out of memory): the page's process ends. The address, back and forward list and scroll position are kept, and the page reloads when you return.

Never: the tab you're looking at, tabs playing sound, downloading, using the camera or microphone, loading, waiting for an answer, pinned (unless you allow it), on your keep-awake list, or holding text you haven't sent. Typing is watched from an isolated world that the page can't see, and embedded frames are asked too.

## Security
- Web content has no access to the program. Host objects are off, messages are off except on our own pages, and every message's source is checked.
- Websites can't open, frame or load `starzline://` addresses.
- SmartScreen, certificate warnings, the sandbox and site isolation are left on. No security feature is switched off.
- One engine feature is off: the spare page process Chromium keeps warm. That is a memory choice, not a security one.
- Shield is a set of rules the engine applies. It contains no code and can't read pages.
- Icons from websites are turned into PNG inside the page's own locked-down process first. Starzline never opens any other picture format from a website.
- A long site name loses its start, never its end, wherever it's shown, so a site can't pass for another.
- Questions and download rows ignore clicks for a moment after they appear, so a page can't get you to press one by accident.
- A program Microsoft couldn't vouch for still downloads by itself, but opening it asks first.
