# fatkit plan

Written 2026-12-04 at the owner's request. Nothing beyond the scaffold exists. The stack layout, the layering rule and
the owner decisions are in `../diskkit/PLAN.md`; this file adds only what is specific to FAT.

## Scope

A read-only, sans-I/O reader for one FAT volume (FAT12, FAT16, FAT32; exFAT is a different file system and a different
crate, `exfatkit`, free on the registries when checked on 2026-12-04). It reads a volume through `ByteSource`, never a
disk: the partition is `diskkit`'s.

## The EFI system partition is not a separate crate

A UEFI system partition is a FAT volume with conventions on top: the GPT partition type GUID that marks it (that
belongs to `diskkit`), and well-known paths such as the removable-media boot file and the Windows BCD store (the BCD is
a registry hive, read by `winhive`). Those conventions live here as a small `efi` module of paths and a lookup, not as
an `efikit` crate. Split them out only when a consumer needs more than that. Every path and GUID is read from the UEFI
specification before it is written (`docs/sources.md`), never from memory.

## Name (checked 2026-12-04)

`fatkit` is free on crates.io, under the b1tninja-labs org and in `D:\code`; it exists on npm, which this project does
not publish to. `publish = false` stays until the owner decides.

## Ladder

M0 read the sources: the FAT specification Microsoft published (find whether it is in the corpus: the openspecs
catalogue, `D:\reference`) and the UEFI file-system chapter; write `docs/sources.md` and `ROADMAP.md`. M1 BPB and the
FAT12/16/32 decision. M2 cluster chains and directories, short names. M3 long names. M4 read a file, then the `efi`
module. The second file-system reader after `ntfskit`, so it tests the shared file-system trait design.
