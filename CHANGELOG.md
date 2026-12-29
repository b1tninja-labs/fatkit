# Changelog

## Unreleased

Documentation:

- a guide on the docs.rs front page (after the README): the sans-I/O model, a worked `ByteSource` for a file with
  positioned reads, open (lenient, strict, backup boot sector), list, resolve, read, walk with a budget, what each
  `Error` variant means, and what hostile input is and is not bounded (no total byte budget; clusters above 32 KiB
  are accepted unless `OpenOptions::strict`); its examples run as doctests on a small hand-built FAT12 volume;
- `examples/ls.rs`, `cat.rs` and `walk.rs` (standard library only), shipped in the package;
- the README example no longer allocates `entry.size()` bytes (the size is the image's claim, up to 4 GiB) and reads
  through a `FileReader`;
- corrected stale text: `ByteSource` and `Error` described an NTFS volume (fix-ups, collations, reparse points);
  `Volume::lookup` and `Volume::resolve` now say what they return in the corner cases (an error after a weaker
  match, the empty path); hostile-input notes on the public items.

Fixed:

- a file read over contiguous clusters that fails as one request is made again one cluster at a time, so a source
  that serves no request longer than a cluster still reads, and the error is that of the first failing cluster (the
  multi-cluster request below was new in this unreleased version);

Changed (no public signature or default behaviour changes):

- far fewer source reads (`fat.perf`): a directory listing reads its entries in chunks of up to 8 slots (256 bytes in
  a fixed buffer in the iterator, never past a cluster or the end of the root region), a chain walk reads the FAT
  through a 132-byte window, and a file read takes contiguous clusters in one request. A 65,535-entry directory on
  512-byte clusters went from 69,631 reads to 8,320, a 60,000-cluster chain walk from 60,000 to 938, and the whole-tree
  walk of the dosfstools FAT12, FAT16 and FAT32 volumes from 700, 691 and 726 reads to 90, 90 and 98. A source that
  fails the same bytes every time gives the same entries and the same error at the same place as before; a failed
  bulk read is asked again in smaller pieces, so a transient failure can now succeed. The buffers are small on
  purpose: a tree walk holds one iterator per level, and a debug build of a 120-deep walk needs 640 to 768 KiB of
  stack (512 to 640 KiB before).


## 0.1.1 (on crates.io, built from f302aaf, seen 2026-12-25)

Fixed:

- a looping cluster chain was detected only after `cluster_count` visits, so a file reader repeated the same
  data until then; the walk now finds a loop early (Brent's method, constant memory), after at most
  `2 * max(tail, cycle) + cycle` clusters, and returns the same `Corrupt("cycle")`;
- the active FAT of a FAT32 volume with mirroring off was ignored, so such a volume could return the wrong data;
  `Geometry::fat_offset` now points at the active FAT;
- a tree walk over directories that share clusters could do unbounded work; directory slots are now limited to what
  the volume can hold;
- name lookup: outer spaces and trailing periods are ignored (an exact match wins), Greek final sigma matches, and an
  exact name wins over a `_` stand-in;
- a long-name entry with a non-zero type byte was read as name text;
- the volume label and type string were returned without the 0x29 signature;
- lower-case bytes in a short name were not flagged;
- `fatkit-cli extract` wrote a short file without saying so when the size field exceeds the chain.
- `fatkit-cli`: `ls -r` and `extract` no longer use memory in proportion to every path; `extract` removes a partly
  written file; closed output and arguments that are not Unicode no longer panic; names are escaped in extract errors
  and C1 controls in JSON; a VHDX holding a bare volume opens; more Windows device names are prefixed; a dangling link
  counts as an existing destination.

Added:

- `tests/fuzz.rs`: a deterministic seeded fuzz of open, walk, read and resolve (`FATKIT_FUZZ_ITERS` scales it);
- tests from an audit of the obligation matrix (no change to the library's behaviour);
- `FileReader` and `Volume::file_reader` (reading a file in order walks its chain once), `Volume::fat_media_matches`;
- `OpenOptions` and `Volume::open_with`: opt-in `strict(true)` (refuses a boot jump that is neither allowed form, a
  cluster above 32 KiB and a media byte that differs from `FAT[0]`) and `recover_from_backup(true)` (when sector 0 is
  bad, the FAT32 backup boot sector at sector 6; `Volume::boot_source` says which was used). `Volume::open` is unchanged;
- `fatkit-cli`: `partitions <image>` and `--partition N` open a partition of a raw GPT or MBR disk image or of a
  VHDX. New dependencies of the tool only: `diskkit` 0.1 and `vhdkit` 0.1 (Apache-2.0).

## 0.1.0

First usable version. Read-only FAT12, FAT16 and FAT32 volume reader:

- boot sector, BPB and the FAT type decision from the cluster count; `FSInfo` hints;
- FAT entries, end-of-chain classification, cycle-safe cluster chains;
- directory entries, short names, long names with checksum validation, dates and times;
- `Volume`: open, list a directory, look up and resolve paths, walk a tree, read a file at any offset;
- hostile-input caps and a counting-allocator probe (`fatkit-allocprobe`);
- checked against dosfstools-made FAT12/16/32 volumes and a real Windows EFI system partition;
- `fatkit-cli`, a separate crate with `info`, `ls`, `stat`, `cat` and `extract` on a raw volume image, human and JSON output, capped output.

Not done: exFAT, writing, partition tables, a volume written by Windows for FAT12 or FAT16. See `ROADMAP.md`.
