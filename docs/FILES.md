# Starzline Files

A file explorer in Rust with Starzline Browser's look. It's a separate program: `src/files`, built into `StarzlineFiles.exe`. The browser doesn't need it and its installer doesn't include it.

| | |
|---|---|
| Build | `bash tools/files.sh build --release` |
| Unit tests | `bash tools/files.sh test` |
| App tests | `node --test tests/e2e/files.test.mjs tests/e2e/files-changes.test.mjs` |
| Icon | `powershell tools/gen-files-logo.ps1` |
| Install it for yourself | `powershell tools/install-files.ps1`, or with `-Remove` to take it off |
| Open folders with it | `StarzlineFiles.exe --make-default` |
| Give folders back to File Explorer | `StarzlineFiles.exe --undo-default` |

## How it's put together
It uses the browser's drawing, menu, text box and screen reader files as they are, by path. Its own parts are `list.rs` (reading and ordering a folder), `ops.rs` (changing files), `clip.rs` and `drop.rs` (copying and dragging to and from other programs), `icons.rs`, `search.rs`, `watch.rs`, `places.rs`, `shell.rs` (opening things), `default.rs` and `ui/`.

## Rules
- Only `ops.rs` changes anybody's files, and only by asking Windows to do it. Windows shows its own progress, asks its own questions and uses the Recycle Bin.
- Undo never touches anything that was there before the copy or move.
- Files kept online by OneDrive are never opened for a preview, because that would download them.
- Another program can ask the running copy to show a folder or point out a file, and nothing else.
- `--only-in=<folder>` makes it refuse to change anything outside that folder, and uses a pretend clipboard. Tests always pass it.
- Making it the default writes only to this person's own settings, only from a copy installed in a lasting place, and never over another program's entry.
- File Explorer is reached through its own "open in new window" action. Starting explorer.exe would come straight back here once folders open here.

## If folders ever stop opening
This needs nothing but Windows itself, and gives folders back to File Explorer:

```
reg delete "HKCU\Software\Classes\Folder\shell" /f
reg delete "HKCU\Software\Classes\CLSID\{52205fd8-5dfb-447d-801a-d0b52f2e83e1}" /f
```

The first line also removes anything another program put there. Making this the default is refused when that's the case, so normally there's nothing else.

## Not there yet
Programs that start `explorer.exe` with a folder still get File Explorer, and so does Win+E on Windows 11 24H2, which ignores the setting. Starzline Browser's "Show in folder" starts Starzline Files itself when it's the one opening folders. The Recycle Bin, Control Panel, phones and libraries open in File Explorer. There's no preview pane, no looking inside zip files, and no split view.
