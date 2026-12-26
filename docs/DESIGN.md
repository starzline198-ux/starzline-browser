# Design

**Idea:** a night sky with a horizon. The name gives one line, and it does the work: it's the horizon on the new tab page, the progress line in setup, and the loading line under the address bar, each with a four-point star at its head.

## Colour
Dark is true black with neutral greys on it. Dark blue is the original twilight look, and private windows are always purple. `src/rust/src/ui/theme.rs` is the source; web pages receive the same values.
- Frame (darkest), Surface (toolbar and pages), Field (inputs, tiles), Raised (menus, search).
- One accent at a time, used for the thing to press and for where you are. Accents are named after real stars; Capella gold is the default.
- The frame leans about a quarter of the way towards the colour of the site you're on. It can be turned off.

## Type
Segoe UI Variable, which is in Windows. Light and large for the clock and the memory figure, semibold for titles, 13 to 15 px for everything else. Sentence case everywhere.

## Shape and depth
Corners: 9 for tabs and buttons, 12 to 13 for cards, 18 for the search box. Only things that float have a shadow: the front tab, menus and the search box. Rows are separated by space or a hairline, not boxes.

## Motion
90 to 320 ms, ease out. Tabs grow and shrink into place, the frame changes colour smoothly, menus fade. Nothing loops except loading and Orb thinking. Everything respects Windows' "Animation effects" setting.

## Orb
A lit ball with two eyes in the accent colour. He looks around and blinks while thinking and is still otherwise. On a page he is an arrow with the ball attached, plus a thin glow at the edges, so it is always clear who is moving the pointer.

## Words
Plain, short, honest. Say what happens: "Suspend background tabs". Errors say what to do next.

## Checking a screen
Look at it dark and light, at 1240 and 620 px wide, at 100% and 200% scaling, with the keyboard only, and with long titles.

## Type
Figtree, in two weights, packed into the program (`src/web/static/fonts`). `gfx.rs` gives it to DirectWrite for what we draw and to GDI for the text boxes; the pages load the same files.

## Movement
Things react to the person, then go completely still. Nothing loops while idle. Frames follow the screen (`ui/clock.rs`), and values settle on a spring that keeps its speed when it changes direction (`Anim` in `ui/surface.rs`). Menus and panels fade and slide in and close at once. Windows' own "Animation effects" setting turns it all off.
