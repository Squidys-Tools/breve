# Measurements

An always-on app should cost close to 0% CPU at idle and render nothing when nothing changes.
`scripts/measure-idle.ps1` measures the footprint, `scripts/count-renders.ps1` counts the island's re-renders, and
`scripts/measure-use.ps1` measures starting, opening the notch and the launcher, and typing, and names the threads that
wake at idle. Measure a release build.

Last measured on a release build, GNU toolchain, Windows 11, one 3440x1440 display, idle:

| | |
|---|---|
| Working set | ~70 MB (private ~56 MB) |
| Threads | 16 (15 without the mouse hook), Now Playing's and WinRT's included |
| Binary | 37.1 MB (unstripped; the earlier MSVC build was 10.6 MB) |
| Island re-renders at idle | 0 over 10 s |

At idle breve wakes about twice a second and uses no CPU that Windows counts, on CI's runner: GPUI's frame thread
checks that the graphics device is still there. It used to wake 150 to 260 times a second there and use 0.1 to 1.4% of a
core, and 1 to 2% on a busy desktop, since GPUI 0.3.0 redrew every window at every refresh on Windows. On X11 the same
took 2% of a core with three windows on a 60 Hz screen, and now takes 0.03%, with a patch in
[breve's GPUI](../internals/gpui-fork.md). Wayland never did it.

The windows also share their shaders. Before and after, on the same runner (medians of six runs):

| | Before | After |
|---|---|---|
| Launcher's first frame, once it has opened before | 20 ms | 18 ms |
| Private memory after the launcher closed four times | 55 MB | 50 MB |

On Linux, where building them costs more, under headless Sway with software Vulkan:

| | Before | After |
|---|---|---|
| Launcher's first frame | 80 to 141 ms | 25 to 34 ms |
| CPU to start | 370 to 510 ms | 220 to 360 ms |
| Memory (PSS) at launch | 150 MB | 130 MB |
| Memory (PSS) with the launcher used | 203 MB | 165 MB |

The open notch's lens keeps a Direct3D device from startup: about 24 MB more private memory and two more threads,
no idle CPU (`BREVE_LENS=off` leaves them out). A snapshot (the default) costs nothing while the notch is open.
With *Live glass* on and the notch open, breve takes about 0.6% of a core and 2.3% of an integrated GPU's 3D
engine, and DWM 3.4% of it over a still backdrop or 5.9% over one animating every frame.

The floating player's lens, open over a still desktop, measured against the player without it on a busy machine
where the open notch's live lens measured 5.5% of a core, 1.9% of the GPU and 10% for DWM: at rest about 2% of a core
(within the noise) and 0.6% of the GPU, with DWM unchanged; with the pointer over it about 6% and 2.8%. It adds
about 7 MB to the lens device's 24 MB.

Memory grows with use, since each window has texture atlases of its own. On CI's Windows runner, which draws in
software and so counts graphics memory as private, a release build measured (medians of three runs, which vary by
2 or 3 MB): 14 MB at launch, 28 MB with the notch opened and folded, 54 MB with the launcher open and 42 MB once it
had opened and closed four times. With 1024-pixel atlases and a lens that kept its reading, those were 14, 32, 65
and 50 MB.

Linux has the same atlases, and its lens asks wgpu for small blocks of graphics memory
rather than the default 128 MB ones. Under Sway with software Vulkan, a release build reserves 16 MB of graphics memory
from launch on and 24 MB with the launcher open, against 96 and 112 MB before. It fills 12 MB of that with the
launcher open, against 20 MB. Private memory there is mostly the software renderer's own.

While music plays and its level bars are on screen, the meter reads add about 2.5–3% of a core; see
[Now Playing](../internals/now-playing.md).

File search, over 3.1 million made-up files and folders in a home folder's shape on a 4-core Linux machine, against the
engine of [SearchForm](https://github.com/rockenrooster/SearchForm), the fastest tool found that could be timed on the
same files. Medians for one search; the machine is shared, so they vary by a third from run to run.

| Search | breve | SearchForm |
|---|---|---|
| `report` | 0.02–0.04 ms | 4.5 ms |
| `readme` | 0.01 ms | 2.2 ms |
| `a` | 0.10–0.11 ms | 15.5 ms |
| `ext:pdf` | 0.02 ms | 9.5 ms |
| `config.json` | 0.04–0.06 ms | 1.9 ms |
| `img_0042` | 0.04–0.05 ms | 1.6 ms |
| nothing by that name | 0.7–0.8 ms | 1.9 ms |
| `src main` | 0.6–0.8 ms | 2.7 ms |
| `invoice 2024` | 0.9–1.0 ms | 2.7 ms |
| `wedding photo` | 1.1–1.2 ms | 2.4 ms |
| `the quick brown` | 1.8–2.1 ms | 5.8 ms |
| `chrome browser main` | 1.4–1.7 ms | 2.7 ms |

With several words breve also looks for them in the folders above, which SearchForm doesn't. The index is 70 bytes a
file (218 MB there), opens in 0.13 ms and catches up with 370,000 unchanged folders in 0.4 s. The first reading takes 11
to 19 s and peaks at 367 MB of private memory. After reading 3.3 million files breve's private memory under Sway was 60
to 86 MB, and 47 MB at the next launch. Idle CPU with the index open: 10 ms in 20 s.

On Windows, over the 1.46 million files and folders of a GitHub runner's two NTFS drives (4 cores), against
[Everything](https://www.voidtools.com) asked through its SDK for the first 100 results. Medians of 25, with another
search before each so nothing is answered from the last one:

| Search | breve | Everything 1.5.0.1424b | Everything 1.4.1.1032 |
|---|---|---|---|
| `report` | 0.03 ms | 24.7 ms | 39.6 ms |
| `readme` | 0.02–0.03 ms | 24.8 ms | 39.0 ms |
| `a` | 0.15 ms | 19.2 ms | 23.6 ms |
| `ext:pdf` | 0.05 ms | 6.2 ms | 6.6 ms |
| `ext:dll` | 0.04 ms | 6.8 ms | 7.6 ms |
| `config.json` | 0.05 ms | 20.8 ms | 33.1 ms |
| nothing by that name | 0.2 ms | 22.9 ms | 36.0 ms |
| `src main` | 0.5 ms | 28.6 ms | 44.1 ms |
| `invoice 2024` | 0.5 ms | 24.7 ms | 38.5 ms |
| `python test` | 0.7 ms | 25.2 ms | 39.4 ms |
| `windows system32 driver` | 1.7 ms | 24.7 ms | 38.9 ms |
| `wedding photo` | 2.3 ms | 23.2 ms | 37.3 ms |
| `chrome browser main` | 4.8 ms | 25.5 ms | 40.2 ms |

Everything counts every match and passes its answer between processes, which breve has no need to; its empty search,
3 to 7 ms, is about what that costs.

The first index of those files takes breve 6 to 12 s when Windows has the folders in memory, against 6 s for
Everything 1.5, which reads the drive's file table as an administrator. Straight after the runner starts, nothing is in
memory and its disk is slow: 7 to 11 minutes, as long with 4 threads as with 32, against 1.5 to 1.7 minutes for
Everything 1.4. Catching up takes 25 to 100 ms. The index is 56 bytes a file (81 MB).

Those builds read with four threads. Reading now takes two at the lowest priority: 1.17 million files on the runner's
`C:`, already in memory, take 7.3 to 7.5 s and 13 to 14 s of CPU time, against 6.7 s and 15 to 21 s, and peak at 96 MB
of private memory in a process of its own, against 110 MB. Adding a folder of 500 files to that index takes 0.04 s,
under 0.1 s of CPU time and 6 MB, where reading everything again took 6.4 to 6.7 s, 15 to 21 s and 115 to 120 MB.
