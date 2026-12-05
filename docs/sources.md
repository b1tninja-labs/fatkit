# fatkit sources: the specification spine

Written 2026-12-04 (M0). **Read** means the text was read from the corpus for this project; **not found** means a name
and full-text search of the corpus found nothing; **unverified** means the fact is believed but no text in the corpus
supports it. Nothing here quotes a specification, and no layout, offset, constant or formula is stated from memory.

**The headline: the FAT specification text is not in the corpus.** Microsoft's FAT specification (the document the task and `PLAN.md` call the FAT specification; the title and the file name `fatgen103` are from recollection and are themselves unverified), ECMA-107 and ISO/IEC 9293, and the UEFI
specification chapter on the FAT file system are all **not found**. Every layout fact the roadmap needs (BPB and FAT32
field offsets, the cluster-count thresholds, the FSInfo signatures and offsets, end-of-chain values, directory-entry
layout, the long-name entry layout and checksum, the date and time bit packing) is therefore **unverified** and no
`fat.*` row below M0 may be built until the text is supplied and read. The one thing the corpus does give is a handful
of facts about how Windows treats FAT (below, F1 to F8).

## How the corpus was reached

- `openspecs` MCP (`openspecs_search`, `openspecs_read`) and a read-only query (`mode=ro`) of
  `D:\reference\openspecs\sections.sqlite`: full-text searches for `FAT32`, `FAT AND cluster`, `FAT AND timestamp`,
  `FAT AND "2 seconds"`, `"long name"`, `UEFI`, `BPB_`, `FSInfo`, `fatgen`. FAT file-system content occurs only in
  [MS-FSCC] and [MS-SMB2] §6 (product-behaviour notes), [MS-FSA] (the `FSCTL_QUERY_FAT_BPB` operation, existence only)
  and [MS-WINERRATA]. [MS-CFB] matches `FAT` constantly but its FAT is the compound-file sector allocation table, a
  different structure; none of it applies here.
- `D:\reference\msos\index.sqlite` (full-text): no section for `FSInfo`, `BS_VolID`, `fatgen` or a long-name checksum.
- `D:\reference\ecma`: holds ECMA-35, 48, 119 (ISO 9660), 167 (volume and file structure, UDF's base), 427 and a
  TR-112; **no ECMA-107**. `iso_docs` (primarysource MCP, the ISO import): **no ISO/IEC 9293** and no FAT standard.
- `D:\reference` file-name search for `fat`, `fatgen`, `ecma-107`, `9293`, `vfat`, `msdos`, `uefi`: no match (the
  `rfc9293` hits are TCP). The RFC corpus (`rfc_search`) has no FAT file-system document; RFC 4765 only lists `fat16`
  as a value in an attribute registry.
- Not tried (no network access was used): downloading `fatgen103` from Microsoft, or ECMA-107 from ecma-international.org.
  Both are the supplies the owner would need to make; see D-F1 in `ROADMAP.md`.

## Documents

| Document | Used for | State |
|---|---|---|
| Microsoft's FAT specification (title and file name unverified; commonly cited as `fatgen103`) | BPB, FAT32 extended fields, cluster-count decision, FSInfo, FAT entries and end-of-chain, directory entries, long names and checksum, date and time packing: every `fat.bpb.*`, `fat.kind`, `fat.fsinfo`, `fat.fat.*`, `fat.chain.*`, `fat.dir.*`, `fat.lfn.*`, `fat.time` row | **Not found** in the corpus. Unverified |
| ECMA-107 (named by the task as a possible FAT12 baseline; its title and scope are from the task, not read) | the older FAT12 baseline | **Not found** |
| ISO/IEC 9293 (named by the task, not read) | the same | **Not found** (`iso_docs` lists no 9293) |
| UEFI specification, file-system chapter | which FAT variants a firmware must read, the system-partition convention | **Not found**. Not this crate's in any case: EFI paths belong to `efikit` |
| [MS-FSCC] File System Control Codes | what Windows says about FAT, F1 to F8 below | **Read** (the sections listed under F) |
| [MS-FSA] File System Algorithms | existence of `FSCTL_QUERY_FAT_BPB` only | hit seen in a full-text search, section not read; the layout is [MS-FSCC] 2.3.53 |
| [MS-CFB] | none | a false hit; its FAT is not this one |

## Facts read (F)

| # | Fact | Source and section | State |
|---|---|---|---|
| F1 | The glossary calls the FAT a data structure the operating system creates when a volume is formatted with the FAT or FAT32 file systems, in which it stores information about each file so it can find the file later | [MS-FSCC] 1.1 Glossary, "FAT file system" and "file allocation table (FAT)" | **Read** |
| F2 | The first 0x24 bytes of sector 0 of a FAT volume are known as the FAT BIOS Parameter Block (BPB); the FSCTL is valid only on a FAT file system. This gives the length of the common BPB prefix (0x24 = 36 bytes) and nothing about the fields inside it | [MS-FSCC] 2.3.53 (request) and 2.3.54 (reply), `FSCTL_QUERY_FAT_BPB` | **Read** |
| F3 | An 8.3 filename is ASCII only (below 0x80), contains no space and at most one period; a base name of 1 to 8 characters with no period, an optional extension of 1 to 3 characters with no period. This is Windows's definition of the *form* of a short name, not the on-disk entry layout, and it says nothing about which other characters are forbidden | [MS-FSCC] 2.1.5.2.1 | **Read** |
| F4 | The maximum file name length for FAT (with ReFS, NTFS, exFAT) is 255 (UDFS 254; CDFS 110 for Joliet, 221 otherwise). The unit (characters or bytes) is not stated in the note read | [MS-FSCC] 6 Appendix B, note 168 on 2.5.1 | **Read** |
| F5 | The FAT file system supports volume labels of 0 to 11 characters (ReFS and NTFS 0 to 32) | [MS-FSCC] 6 Appendix B, note 174 on 2.5.5 | **Read** |
| F6 | FAT does not support object IDs: FSCTLs for them return STATUS_INVALID_DEVICE_REQUEST on a FAT volume (the same notes say FAT, exFAT, CDFS and UDFS do not support certain attributes; which attributes was not read) | [MS-FSCC] 6 Appendix B, notes 36 and 6 and the attribute note | **Read**, in part |
| F7 | Directory query operations on FAT return a FileId of 0 for the entry named `..` | [MS-FSCC] 6 Appendix B, note 118 on 2.4.18 | **Read** |
| F8 | Windows supports the valid-data-length information class on FAT and FAT32 (as on ReFS, NTFS, exFAT), added for FAT and exFAT in Windows 10 1607 and Server 2016. | [MS-FSCC] 6 Appendix B, note on 2.4.50 | **Read** |

None of F1 to F8 gives a byte offset, a bit position or a numeric threshold; they bound the work, they do not unblock it.

## What is unverified and who can unblock it

Every item is **unverified** (no text read). The row that needs it is named so the reader can see what the missing
document blocks.

| Needed fact | Row | State |
|---|---|---|
| Offsets, sizes and meaning of the common BPB fields (bytes per sector, sectors per cluster, reserved sectors, FAT count, root entry count, 16-bit and 32-bit sector counts, media byte, FAT size, signature word) | `fat.bpb.common` | unverified |
| FAT32 extended BPB (32-bit FAT size, flags, version, root cluster, FSInfo sector, backup boot sector, extended boot signature, serial, label, type string) | `fat.bpb.fat32` | unverified |
| The rule that decides FAT12, FAT16 or FAT32: which quantity, which thresholds, whether the type string is authoritative | `fat.kind` | unverified. The type string must **not** be trusted until the text says what it is |
| FSInfo sector: signatures, offsets of the free-cluster count and next-free hint, the "unknown" value | `fat.fsinfo` | unverified |
| FAT entry widths, FAT12 packing across a byte, which entry values mean free, reserved, bad, end of chain, and which bits of a 32-bit entry are significant | `fat.fat.entry`, `fat.chain.eoc` | unverified |
| Where the root directory is on each type (fixed region vs cluster chain) and how cluster numbering starts | `fat.root` | unverified |
| Directory entry layout (name, attributes, create/access/write times, cluster halves, size), the deleted and end markers, the escaped first byte, the volume-label and long-name attribute values, `.` and `..` | `fat.dir.*` | unverified |
| Long-name entry layout (ordinal and the last-entry flag, where the 13 UCS-2 units sit, checksum byte, first-cluster word), ordering, and the checksum algorithm over the 11-byte short name | `fat.lfn.*` | unverified |
| Date and time packing (day, month and the year base; 2-second time units; the optional tenths byte; whether access date carries no time) | `fat.time` | unverified |
| Whether a name or entry rule differs for the code-page (OEM) encoding of a short name | `fat.dir.name` | unverified; the code page is the caller's, not this crate's |

**Ask for the owner (D-F1 in `ROADMAP.md`):** supply `fatgen103` (the Microsoft FAT specification) into
`D:\reference` and, if the FAT12 floppy baseline matters, ECMA-107 or ISO/IEC 9293. Third-party implementations may be
read to find a bug in our reading of the specification (as in `vhdkit` invariant 6), never copied, and never as the
source of a layout in the first place.
