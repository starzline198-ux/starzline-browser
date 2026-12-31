# Memory and speed

## Memory

| | Starzline 1.0.0 | Chrome 159 | Brave 159 |
|---|---|---|---|
| Ten tabs, 75 seconds after the last one opened | 1,425 MB | 980 MB | 1,659 MB |
| After 2 minutes | 827 MB | 2,019 MB | 2,087 MB |
| After 8 minutes | 823 MB | 1,779 MB | 2,244 MB |

After 8 minutes, Starzline used 54% less than Chrome and 63% less than Brave.

The saving comes from tabs going to sleep, so it isn't there straight away. At the first reading, 75 seconds after the last tab opened, Starzline used 1,425 MB, Brave 1,659 MB and Chrome 980 MB. About a minute later it was 827, 2,087 and 2,019 MB.

Measured on 27 December 2026 on a laptop with 16 GB of memory and Windows 11, with the same 10 sites, a new profile and default settings in each browser. It's the memory Task Manager shows, added up over all of a browser's processes. One run each, so expect your numbers to differ.

## Speed

These were taken over a slow home connection, one browser after another, so they say more about the connection than the browser. Page times are the middle of five loads with an empty cache, from the server's first answer to the page being ready to use.

| | Starzline | Chrome | Brave |
|---|---|---|---|
| First website ready after starting | 4.6 s | 5.2 s | 8.1 s |
| en.wikipedia.org | 0.62 s | 0.73 s | 0.71 s |
| bbc.com | 3.32 s | 6.70 s | 4.54 s |
| github.com | 2.94 s | 4.17 s | 3.02 s |
| theguardian.com | 1.25 s | 1.54 s | 1.41 s |
| developer.mozilla.org | 0.42 s | 0.79 s | 0.90 s |
| Drawing test (lower is quicker) | 619 ms | 648 ms | 669 ms |

## Sleeping the oldest tabs sooner (1.3)

With more than five tabs left open, 1.3 suspends the ones left longest ago after two minutes instead of five. Ten sites, three runs of each version taking turns, counting memory Windows has moved to disk as well (committed memory):

| | Given back about two minutes after loading |
|---|---|
| 1.2.0 | -33, -9 and 3 MB |
| 1.3.0 | 143, 340 and 261 MB |

What Task Manager shows hardly changes, because those tabs were already paused and mostly out of memory. After five minutes both versions suspend them anyway. The graphics process went up and down by 300 MB between runs of the same version, so the totals of the two versions shouldn't be compared directly. Results: `bench/results/sleep-oldest.json`.

Tried and left out, because they didn't help: having pages clean up their memory before being paused (4 MB of 1,826), and telling pages to use less the moment they're out of sight (about 200 MB more).

## How it was measured

`node bench/bench.mjs` opens each browser with a new profile, then these sites one after another, each in front until the next one covers it. It waits 75 seconds, measures, then measures again for 7 minutes with nothing touched. One browser runs at a time, on a desktop nobody can click.

- **What's counted:** the private working set of every process the browser started, which is what Task Manager calls Memory. For Starzline that includes Microsoft's WebView2 processes.
- **What isn't:** memory Windows has compressed or moved to disk. Starzline lets Windows do that with frozen tabs, so part of its lead is memory moved out of the way rather than gone. Suspended tabs do give it back.
- **Defaults:** Starzline suspends tabs after five minutes. Chrome and Brave have Memory Saver, left as it comes, and may suspend tabs later than this test runs. Chrome's figure drops part-way through, so it was saving some memory too.
- **Ads:** Starzline and Brave block ads from the start and Chrome doesn't, which changes how much each page loads.
- **One run each** on Intel(R) Core(TM) i7-8565U CPU @ 1.80GHz, 16 GB. Sites change by the minute, so treat small gaps as a tie.

Sites: en.wikipedia.org, bbc.com, github.com, theguardian.com, developer.mozilla.org, youtube.com, nasa.gov, imdb.com, python.org, edition.cnn.com.

The raw results are in `bench/results/`.
