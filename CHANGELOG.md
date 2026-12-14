# Changelog

## Unreleased

- `fatkit-cli`: `partitions <image>` and `--partition N` open a partition of a raw GPT or MBR disk image or of a
  VHDX. New dependencies of the tool only: `diskkit` 0.1 and `vhdkit` 0.1 (Apache-2.0).

## 0.1.0 (on crates.io, seen 2026-12-13)

First usable version. Read-only FAT12, FAT16 and FAT32 volume reader:

- boot sector, BPB and the FAT type decision from the cluster count; `FSInfo` hints;
- FAT entries, end-of-chain classification, cycle-safe cluster chains;
- directory entries, short names, long names with checksum validation, dates and times;
- `Volume`: open, list a directory, look up and resolve paths, walk a tree, read a file at any offset;
- hostile-input caps and a counting-allocator probe (`fatkit-allocprobe`);
- checked against dosfstools-made FAT12/16/32 volumes and a real Windows EFI system partition;
- `fatkit-cli`, a separate crate with `info`, `ls`, `stat`, `cat` and `extract` on a raw volume image, human and JSON output, capped output.

Not done: exFAT, writing, partition tables, a volume written by Windows for FAT12 or FAT16. See `ROADMAP.md`.
