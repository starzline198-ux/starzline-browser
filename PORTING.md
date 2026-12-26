# From C# to Rust

The first version of Starzline was C# and WPF. This one is Rust. The aim was the same browser, so nothing was meant to change for the person using it.

## Rules followed
- The app tests are the judge. The same files drove the C# program and drive this one.
- Profiles carry over: settings, bookmarks, history, downloads, icons and open tabs keep their names and formats.
- Security limits were ported before features: which pages may talk to the program, what private windows may reach, and what Orb must ask about.
- No new features and no redesign until the tests passed.

## What is different inside
- WPF is gone. The window is drawn by `ui/surface.rs`, and `ui/uia.rs` does the screen reader work WPF did.
- JSON, SQLite, network and image work use small libraries or Windows itself. .NET isn't used at all.
- If one action breaks, it is logged and the rest carries on, as before. This is why the release build keeps unwinding on.

## Going back
Tag `csharp-1.0.0` is the last C# version, and `dist/csharp/` has its installer. Both versions read the same profile.

Method: the porting guides in [BeautifulRust](https://github.com/morganlinton/BeautifulRust) and [rewrite-rs](https://github.com/rewrite-rs/skills).
