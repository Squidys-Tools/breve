# File search

Decisions behind the launcher's [file search](../user/launcher.md#files). The engine is `crates/files`, which knows
nothing of breve; `src/file_search.rs` keeps one index for the app, and `model::launcher::files` holds the choice of
places.

- **An index of our own.** The launcher needs the few best names at each keystroke, not every match. Existing engines
  scan all names and then sort what fits, or keep a general database. This one stores names already in the order they
  are likeliest to be wanted (`rank.rs`: lately changed, near the top, a short name), so a search reads from the front
  and stops as soon as nothing further on could beat what it has. A common word takes microseconds for that reason, and
  only a search that finds little goes through everything.
- **Blocks of names, and which bytes are in them.** Every run of one to three bytes leads to the blocks of names
  that contain it (`grams.rs`). A folder matching a word marks a run of bits (`cover.rs`), since folders are numbered so
  that everything under one follows it: words in the path cost no walk up the tree.
- **The ways several words can fit are searched at the same time**, one to a core: all in the name, or some in the path. Done one
  after the other, each woke the other cores anew, which took as long as the search. They share the cost that must be
  beaten, and keep what merely equals it, so the same search always gives the same results (`best.rs`).
- **A number is never a typo.** Three digits or more must be in the name as typed: 2023 is no misspelling of 2024, and it
  rules out nearly everything before any name is read.
- **The file is the index.** It is mapped, never parsed, so opening it takes no time and no memory of the process's own:
  the pages are the system's cache, and are given back when something else needs them. A damaged file must give wrong
  names, not a crash, so every read of it is bounds checked and its note says which scope it was built for.
- **Changes sit beside it.** Folders read again go in a small overlay searched with the rest, and the file is written
  anew once that has grown (`Index::is_worn`).
- **Nothing watches the disk.** inotify needs a watch per folder and Windows drops notifications under load, and both
  wake breve while nobody searches. Instead the index catches up when breve starts and each time the launcher opens,
  while the old one answers. On NTFS the change journal says which folders changed. It is read with
  `FSCTL_READ_UNPRIVILEGED_USN_JOURNAL`, which any user may, so breve never asks for administrator rights as tools that
  read the MFT do; the price is a first reading folder by folder. Elsewhere each folder's stamp is compared with the one
  it was read with. FAT and exFAT on Windows have neither a journal nor stamps that move when a file is added, so there
  every folder is read again. A stamp younger than the clock's grain can't be trusted and is looked at again
  (`settled`).
- **A file written in place keeps its old date in the index** until its folder is read again, since neither a folder's
  stamp nor the journal reasons asked for tell of it. The date only orders results; the preview reads the real one.
- **Other drives are never walked into.** A mount under a chosen folder is skipped unless chosen itself, so searching
  `/` doesn't read a network share or `/proc`. Finding which drives there are asks a server nothing: one that is
  away would hang the settings page.
- **The computer's own drives are switched on once each** (`Places::meet`), and then are places like any other, so one
  switched off stays off and one away for a while isn't forgotten. A disk on a USB port calls itself fixed on Windows, so
  what tells them apart is the bus it is on; on Linux `/sys` does, through encryption and joined drives. A drive mounted
  more than once counts once, or each snapshot of a btrfs system would be read as a drive.
- **A change of places reads only what is new.** The index keeps the places it was built for. One of other places is
  brought to them: roots no longer chosen are taken out, new ones read, and where a folder is now left out or no longer
  is, the folder it is in is read again. A few new files go in the overlay, more are built in. Only a change of what is
  left out everywhere, such as hidden files, reads everything again, since the index doesn't know where those were.
- **Reading takes two cores at the lowest priority**, however many there are, and so does building (`crawl::gently`).
  Whole drives take minutes when Windows and its virus scanner look at every folder, and a slow disk is no quicker with
  more threads. Only looking for changes, which someone may be waiting for, uses more.
- **Home is read first.** With no index yet, one of home alone answers until the drives are read.
- **A link is a file**, and isn't followed: no loops, and nothing listed twice.
- **A build lets go of what it has used.** The list of files becomes the list of entries in the same memory, names are
  folded and written a batch at a time, and the columns go straight to the file (`builder::write`). Keeping a
  second copy of anything there costs a hundred megabytes at a few million files.
- **An index holds 4 GB of names**, some 200 million files, since places in the text are 32-bit. Past that breve stops
  reading and says so (`Status::TooMany`), and searches the index it had, if any.
- **Building frees its memory by hand on Linux** (`free_unused`). glibc keeps what a finished thread allocated, which
  after reading three million files is about 250 MB.
- **Speed is measured with `cargo run --release -p breve-files --example bench`**; the numbers are in
  [Measurements](../operations/measurements.md).
