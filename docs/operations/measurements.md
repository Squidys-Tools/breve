# Measurements

An always-on app should cost close to 0% CPU at idle and render nothing when nothing changes.
`scripts/measure-idle.ps1` measures the footprint and `scripts/count-renders.ps1` counts the island's re-renders.
Measure a release build.

Last measured on a release build, GNU toolchain, Windows 11, one 3440x1440 display, idle:

| | |
|---|---|
| Working set | ~70 MB (private ~56 MB) |
| Threads | 16 (15 without the mouse hook), Now Playing's and WinRT's included |
| Binary | 37.1 MB (unstripped; the earlier MSVC build was 10.6 MB) |
| Idle CPU | ~1–2% of one core, with or without the hook or Now Playing (a busy machine; see below) |
| Island re-renders at idle | 0 over 10 s |

Idle CPU swings with machine load: the GNU build once measured ~0.5–0.7%, an earlier MSVC build ~1.5–2%, and
the build before Now Playing, the stash, chip actions and the settings window measured the same 0.7–2%
as the build after, back to back on a busy machine. The cause was never found (not our render loop, not the
hook, not the media thread). It is worth a profile.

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

Linux has the same atlases (`vendor/gpui_renderer_wgpu`), and its lens asks wgpu for small blocks of graphics memory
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
| `a` | 0.12–0.14 ms | 15.5 ms |
| `ext:pdf` | 0.02 ms | 9.5 ms |
| `config.json` | 0.04–0.06 ms | 1.9 ms |
| nothing by that name | 0.7–1.0 ms | 1.9 ms |
| `src main` | 0.9–1.3 ms | 2.7 ms |
| `invoice 2024` | 1.5–2.3 ms | 2.7 ms |
| `the quick brown` | 2.1–3.0 ms | 5.8 ms |
| `img_0042` | 1.4–1.8 ms | 1.6 ms |
| `wedding photo` | 1.8–2.2 ms | 2.4 ms |
| `chrome browser main` | 2.7–3.8 ms | 2.7 ms |

In the last three breve also looks for the words in the folders above and for near spellings, which SearchForm doesn't. The
index is 70 bytes a file (218 MB there), opens in 0.13 ms and catches up with 370,000 unchanged folders in 0.4 s. The first
reading takes 15 to 19 s. After reading 3.3 million files breve's private memory under Sway was 49 MB, and
47 MB at the next launch. Idle CPU with the index open: 10 ms in 20 s. Everything itself wasn't timed, nor breve's search on Windows.
