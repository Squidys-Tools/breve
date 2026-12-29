# The ledge

The ledge holds files on the notch until you need them. Drop files on the notch and they wait in the open notch as
**chips**: the file's thumbnail or icon, as Explorer shows it, its name and its size. Chips are references, not copies;
the file itself is never touched.

## Using it

- **Add files** by dragging them to the top edge of the screen and dropping them on the notch, from a
  [stash](stash.md) stack, or with Explorer's *Send to* → *Breve* (turn on *Show in Send to* first, see
  [Tray icon and settings](settings.md)). On Linux, turn on *Send to Breve* and use the file manager's right-click
  menu.
- **Past four files**, the ledge goes on to further pages of four, with a dot between the buttons at the top for
  each page. Swipe sideways over the files, scroll the wheel or click a dot to turn to another; a swipe past the
  first or last turns the notch's page. When a file lands on a page you aren't looking at, that page's dot swells
  for a moment.
- **Take a file out** by dragging its chip onto any window, as you would from Explorer. The window you drop on
  decides whether the file is copied or moved, as in Explorer, so a drag to a folder on the same drive moves
  it. A chip leaves the ledge once a drop is accepted.
- **Click a chip** to open the file. The cross on a chip removes it from the ledge.
- **Pick several chips** with the tick button at the top left: each chip then shows a circle, and a click
  picks it or puts it back. Ctrl-click and Shift-click pick as in Explorer without it. Click the tick button
  again, or an empty part of the ledge, to let them go; folding the notch lets them go too. Dragging a picked
  chip takes all of them out at once, and the right-click menu acts on them all. With chips picked, the
  buttons beside the tick compress them to a zip and show the first in its folder.
- **The buttons at the top right** act on the picked chips, or on the whole ledge when none are picked:
  [Transform](transform.md), send them to the [stash](stash.md) (they leave the ledge and the stash comes up
  under the notch), and the bin, which takes them off the ledge. The files themselves are never touched.
- **Right-click a chip** for *Transform…*, *Share…* (Windows' share sheet),
  *Send with LocalSend…* ([to a device nearby](localsend.md)), *Send with Blip…* ([to anyone](blip.md), with Blip
  installed), *Show in folder*, *Copy as path*
  (quoted, as Explorer copies it, one per line for several), *Compress to ZIP file* and *Remove from ledge*. A
  zip also has *Extract here*, and several chips from the same folder have *New folder with selection*.

*Compress to ZIP file* writes the zip beside the original, named as Explorer would (`report.zip` for
`report.pdf`; a folder keeps its name and is zipped whole; `report (2).zip` if the name is taken), and parks it
on the ledge when it is done. Several chips go into one zip named after the first. It never overwrites a file.
Links and junctions inside a folder are left out. If it fails (a locked file, no room), the half-written zip is
deleted and no chip appears.

*Extract here* unpacks a zip into a new folder beside it, named after the zip (`photos (2)` if `photos` is taken),
and parks the folder. A zip with an entry that would land outside that folder is not extracted at all, and a
failed extraction leaves no folder behind.

*New folder with selection* moves the picked files into a new folder beside them (`New folder`, or
`New folder (2)` if that is taken), and their chips become one chip for the folder. If any file can't be moved,
the ones already moved go back and the folder is removed.

## Good to know

- The ledge is saved to `%LOCALAPPDATA%\breve\shelf.txt` on every change and comes back on the next start.
  Files moved or deleted since they were parked drop off the ledge.
- There is no rename on the ledge: the notch never takes the keyboard. Rename a file from the
  [stash](stash.md).
- Dropping a chip back on the ledge cancels the drag. Press and hold **Escape** for a moment to cancel a drag
  out.
- The ledge takes files only. Dragged text or a link isn't parked.
- A chip's picture is taken when the file is parked; a file edited while on the ledge keeps its old picture.
  A PDF shows its first page once the PDF viewer Transform uses has been downloaded.
- A zip or an extraction that takes more than a moment shows its progress in the notch as a
  [glance](glance.md); click it to cancel, which leaves nothing behind. It tucks away after 10 s like
  any glance that runs on, and can't be clicked then. A failed one says so in
  the notch, even with Glance off. Quitting Breve cancels one that is running.
