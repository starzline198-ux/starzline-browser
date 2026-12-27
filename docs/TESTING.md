# Testing

Tests run the real, built program with a throwaway profile. Web pages are driven through the engine's debugging port and the native window through Windows UI Automation, on a separate invisible desktop so they never touch your screen or keyboard (`VISIBLE=1` shows them).

| File | Covers |
|---|---|
| Unit tests, beside the code (`bash tools/rust.sh test`) | Addresses and searches, settings limits, damaged files, bookmarks, history, safe file names, Orb's files, import from a real Chrome profile and a Firefox database |
| `browsing` | Navigation, tabs, shortcuts, pop-ups, website isolation, bookmarks, downloads, tab strip |
| `downloads` | Files finish by themselves, programs the engine has doubts about included, ask before opening those, and keep their "from the internet" mark |
| `versions` | Opening one version while another is open on the same profile |
| `session` | Restore, page crash, killed program, crash offer, private windows leaving nothing on disk |
| `memory`, `memory-auto` | Figures against Windows' own, suspend and return, unsent typing, automatic sleep |
| `orb` | Collecting, files, forms, approvals and refusals, speed between steps. The AI is a stand-in |
| `orb-trust` | Card details and codes kept from the AI; asking before anything goes from one site to another, or another tab is read |
| `files`, `files-changes` | Starzline Files: looking around, and copying, moving and undoing |
| `feel` | Saved zoom, the Customise panel, keyboard focus after closing a tab, settings kept from websites |
| `accounts` | The list of Google accounts, from a stand-in for Google's pages |
| `passwords` | Bringing passwords over, offering them only on their own site, filling only when picked |
| `extensions` | Installing, pinning and removing |
| `shield` | Ads and trackers blocked, own files allowed, Google sign-in opens |
| `hostile` | An extension with every permission still can't reach Starzline's own pages |
| `update` | Only newer, signed versions are offered; changed or cut-off setup files are refused; one click updates and the tabs come back |

Import fixtures: `node tests/unit/fixtures.mjs <empty folder>`.

## Not automated
Looks (use `tools/tour.mjs`), dragging tabs with a real mouse, camera and microphone, printing, several screens with different scaling, and Orb with a real AI model.
