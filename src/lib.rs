#![doc = include_str!("../README.md")]
#![no_std]
//!
//! # Guide
//!
//! The sections below are the docs.rs guide: they follow the front page above and are not part of the repository's
//! README. Every example here compiles; the ones with a hand-built volume run as doctests, so they cannot drift from the
//! code. (The volume builder is hidden in the rendered page: it is a 100-sector FAT12 volume with `HELLO.TXT`, a `SUB`
//! directory holding `long name.txt`, and a 600-byte `BIG.BIN` in two clusters. Read the source of this page to see it.)
//!
//! ## The sans-I/O model
//!
//! `fatkit` never opens a file, reads a clock or allocates from a length it has not checked. All it knows of the outside
//! world is the [`ByteSource`] trait: a length and a `read_at(offset, buf)` that fills the whole buffer or fails. A
//! [`Volume`](crate::volume::Volume) is a validated [`Geometry`] plus a source, and every call reads only what it needs
//! through the source. So:
//!
//! - the crate is `no_std` (with `alloc`) and has no dependencies;
//! - whether the bytes come from a slice, a memory map, a file, a block device, a partition inside a disk image or a
//!   network block store is the caller's choice;
//! - there is no cache beyond a few hundred bytes held by a directory iterator and a chain walk: a source over a
//!   slow medium should cache the scattered reads (up to 256 bytes of directory entries, up to 132 bytes of the FAT,
//!   and the file data of clusters that follow each other, which a large buffer asks for in one request);
//! - one source is **one volume**, a partition and not a whole disk, with offset 0 at the boot sector. To read a volume
//!   inside a larger image, offset the source (see [`fatkit-cli`'s `--offset`/`--partition`](https://crates.io/crates/fatkit-cli),
//!   which does this with `diskkit` and `vhdkit`).
//!
//! A `&[u8]` is already a source (a `Vec<u8>` is not: pass `vec.as_slice()`). The rest of this guide uses one.
//!
//! ## Implementing `ByteSource` for a file
//!
//! Use positioned reads (`pread` on Unix, `seek_read` on Windows), which take `&self`, so that one handle serves the
//! nested reads that a directory iterator and a file reader make. A short read must not be returned: fill the buffer or
//! fail. Map "past the end" to [`Error::Truncated`] and anything the medium reports to [`Error::Source`].
//!
//! ```rust,no_run
//! use std::{fs::File, io};
//!
//! use fatkit::volume::Volume;
//! use fatkit::{ByteSource, Error};
//!
//! struct FileSource {
//!     file: File,
//!     len: u64,
//! }
//!
//! impl ByteSource for FileSource {
//!     fn len(&self) -> u64 {
//!         self.len
//!     }
//!
//!     fn read_at(&self, offset: u64, buf: &mut [u8]) -> Result<(), Error> {
//!         let end = offset.checked_add(buf.len() as u64).ok_or(Error::Truncated)?;
//!         if end > self.len {
//!             return Err(Error::Truncated);
//!         }
//!         read_exact_at(&self.file, buf, offset).map_err(|_| Error::Source)
//!     }
//! }
//!
//! #[cfg(unix)]
//! fn read_exact_at(file: &File, buf: &mut [u8], offset: u64) -> io::Result<()> {
//!     std::os::unix::fs::FileExt::read_exact_at(file, buf, offset)
//! }
//!
//! #[cfg(windows)]
//! fn read_exact_at(file: &File, mut buf: &mut [u8], mut offset: u64) -> io::Result<()> {
//!     use std::os::windows::fs::FileExt;
//!     while !buf.is_empty() {
//!         match file.seek_read(buf, offset)? {
//!             0 => return Err(io::ErrorKind::UnexpectedEof.into()),
//!             n => {
//!                 buf = &mut buf[n..];
//!                 offset += n as u64;
//!             }
//!         }
//!     }
//!     Ok(())
//! }
//!
//! let file = File::open("volume.img")?;
//! let len = file.metadata()?.len();
//! let vol = Volume::open(FileSource { file, len })?;
//! println!("{:?}, {} data clusters", vol.geometry().kind, vol.geometry().cluster_count);
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```
//!
//! [`Error::Source`] carries nothing, so a source that wants to report the underlying I/O error keeps it itself (in a
//! `Cell` or a `Mutex`) and looks there when it sees `Source`. The same code, as a program, is
//! `examples/common/mod.rs` in the repository; `examples/ls.rs`, `cat.rs` and `walk.rs` build on it.
//!
//! ## Opening a volume
//!
//! [`Volume::open`](crate::volume::Volume::open) validates the boot sector and nothing else. It decides FAT12, FAT16 or
//! FAT32 from the cluster count alone, never from the type string (`geometry().kind`), checks that every region fits in
//! the source, and refuses anything the layout does not allow. Nothing in the FAT or a directory is read until you ask.
//!
//! ```rust
//! use fatkit::{Kind, volume::Volume};
//! # fn tiny_volume() -> Vec<u8> {
//! #     // A 100-sector FAT12 volume: boot sector, two FATs of one sector, a root of 16 entries, data from
//! #     // cluster 2. Root: HELLO.TXT (cluster 2), SUB (cluster 3, holding "long name.txt" in cluster 4)
//! #     // and BIG.BIN (clusters 5 and 6, 600 bytes). Layout from docs/sources.md S2, S5, S13, S20, S24, S26.
//! #     let mut v = vec![0u8; 100 * 512];
//! #     let mut put = |at: usize, bytes: &[u8]| v[at..at + bytes.len()].copy_from_slice(bytes);
//! #     put(0, &[0xEB, 0x3C, 0x90]);
//! #     put(11, &512u16.to_le_bytes());
//! #     put(13, &[1]);
//! #     put(14, &1u16.to_le_bytes());
//! #     put(16, &[2]);
//! #     put(17, &16u16.to_le_bytes());
//! #     put(19, &100u16.to_le_bytes());
//! #     put(21, &[0xF8]);
//! #     put(22, &1u16.to_le_bytes());
//! #     put(510, &[0x55, 0xAA]);
//! #     for fat in [512, 1024] {
//! #         put(fat, &[0xF8, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x6F, 0x00, 0xFF, 0x0F, 0x00]);
//! #     }
//! #     let entry = |name: &[u8; 11], attr: u8, cluster: u16, size: u32| {
//! #         let mut e = [0u8; 32];
//! #         e[..11].copy_from_slice(name);
//! #         e[11] = attr;
//! #         e[22..24].copy_from_slice(&0x6000u16.to_le_bytes()); // 12:00:00
//! #         e[24..26].copy_from_slice(&0x5A21u16.to_le_bytes()); // 2025-01-01
//! #         e[26..28].copy_from_slice(&cluster.to_le_bytes());
//! #         e[28..32].copy_from_slice(&size.to_le_bytes());
//! #         e
//! #     };
//! #     let alias = *b"ALONGN~1TXT";
//! #     let sum = alias.iter().fold(0u8, |s, &b| (s >> 1).wrapping_add(if s & 1 == 1 { 0x80 } else { 0 }).wrapping_add(b));
//! #     let mut long = [0u8; 32];
//! #     long[0] = 0x41;
//! #     long[11] = 0x0F;
//! #     long[13] = sum;
//! #     for (i, unit) in "long name.txt".encode_utf16().enumerate() {
//! #         let at = [1, 3, 5, 7, 9, 14, 16, 18, 20, 22, 24, 28, 30][i];
//! #         long[at..at + 2].copy_from_slice(&unit.to_le_bytes());
//! #     }
//! #     let root = [entry(b"HELLO   TXT", 0x20, 2, 5), entry(b"SUB        ", 0x10, 3, 0), entry(b"BIG     BIN", 0x20, 5, 600)];
//! #     for (i, e) in root.iter().enumerate() {
//! #         put(1536 + 32 * i, e);
//! #     }
//! #     let sub = [entry(b".          ", 0x10, 3, 0), entry(b"..         ", 0x10, 0, 0), long, entry(&alias, 0x20, 4, 11)];
//! #     for (i, e) in sub.iter().enumerate() {
//! #         put(2560 + 32 * i, e);
//! #     }
//! #     put(2048, b"hello");
//! #     put(3072, b"inner file!");
//! #     let big: Vec<u8> = (0..600).map(|i| (i % 251) as u8).collect();
//! #     put(3584, &big[..512]);
//! #     put(4096, &big[512..]);
//! #     v
//! # }
//!
//! let image = tiny_volume();
//! let vol = Volume::open(image.as_slice())?;
//! assert_eq!(vol.geometry().kind, Kind::Fat12);
//! assert_eq!(vol.geometry().cluster_bytes(), 512);
//! # Ok::<(), fatkit::Error>(())
//! ```
//!
//! ### Lenient, strict and backup boot sector
//!
//! [`Volume::open`](crate::volume::Volume::open) is lenient: it accepts what other drivers accept and the specification
//! says never to use, among it **clusters above 32 KiB** (up to 512 KiB: 4096-byte sectors, 128 per cluster), a single FAT,
//! and any boot-jump bytes. A caller that sizes a buffer by [`Geometry::cluster_bytes`] must therefore not assume 32 KiB.
//! [`OpenOptions`] with [`Volume::open_with`](crate::volume::Volume::open_with) asks for more:
//!
//! - `strict(true)` also refuses a cluster above 32 KiB, a boot jump that is neither allowed form and a media byte that
//!   differs from the low byte of `FAT[0]`. Fields the specification only recommends are never refused.
//! - `recover_from_backup(true)` tries the FAT32 backup boot sector (sector 6, at each of the four sector sizes) when
//!   sector 0 fails with [`Error::Invalid`] or [`Error::Source`], under the same validation. The result of
//!   [`Volume::boot_source`](crate::volume::Volume::boot_source) says which sector was used; the other options apply to
//!   the copy as well. When no candidate qualifies, the error of sector 0 is returned. It needs a FAT32 volume with at
//!   least seven reserved sectors, so a FAT12 or FAT16 volume with a damaged sector 0 stays an error.
//!
//! ```rust
//! use fatkit::{Error, OpenOptions, volume::Volume};
//! use fatkit::bpb::BootSource;
//! # fn tiny_volume() -> Vec<u8> {
//! #     // A 100-sector FAT12 volume: boot sector, two FATs of one sector, a root of 16 entries, data from
//! #     // cluster 2. Root: HELLO.TXT (cluster 2), SUB (cluster 3, holding "long name.txt" in cluster 4)
//! #     // and BIG.BIN (clusters 5 and 6, 600 bytes). Layout from docs/sources.md S2, S5, S13, S20, S24, S26.
//! #     let mut v = vec![0u8; 100 * 512];
//! #     let mut put = |at: usize, bytes: &[u8]| v[at..at + bytes.len()].copy_from_slice(bytes);
//! #     put(0, &[0xEB, 0x3C, 0x90]);
//! #     put(11, &512u16.to_le_bytes());
//! #     put(13, &[1]);
//! #     put(14, &1u16.to_le_bytes());
//! #     put(16, &[2]);
//! #     put(17, &16u16.to_le_bytes());
//! #     put(19, &100u16.to_le_bytes());
//! #     put(21, &[0xF8]);
//! #     put(22, &1u16.to_le_bytes());
//! #     put(510, &[0x55, 0xAA]);
//! #     for fat in [512, 1024] {
//! #         put(fat, &[0xF8, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x6F, 0x00, 0xFF, 0x0F, 0x00]);
//! #     }
//! #     let entry = |name: &[u8; 11], attr: u8, cluster: u16, size: u32| {
//! #         let mut e = [0u8; 32];
//! #         e[..11].copy_from_slice(name);
//! #         e[11] = attr;
//! #         e[22..24].copy_from_slice(&0x6000u16.to_le_bytes()); // 12:00:00
//! #         e[24..26].copy_from_slice(&0x5A21u16.to_le_bytes()); // 2025-01-01
//! #         e[26..28].copy_from_slice(&cluster.to_le_bytes());
//! #         e[28..32].copy_from_slice(&size.to_le_bytes());
//! #         e
//! #     };
//! #     let alias = *b"ALONGN~1TXT";
//! #     let sum = alias.iter().fold(0u8, |s, &b| (s >> 1).wrapping_add(if s & 1 == 1 { 0x80 } else { 0 }).wrapping_add(b));
//! #     let mut long = [0u8; 32];
//! #     long[0] = 0x41;
//! #     long[11] = 0x0F;
//! #     long[13] = sum;
//! #     for (i, unit) in "long name.txt".encode_utf16().enumerate() {
//! #         let at = [1, 3, 5, 7, 9, 14, 16, 18, 20, 22, 24, 28, 30][i];
//! #         long[at..at + 2].copy_from_slice(&unit.to_le_bytes());
//! #     }
//! #     let root = [entry(b"HELLO   TXT", 0x20, 2, 5), entry(b"SUB        ", 0x10, 3, 0), entry(b"BIG     BIN", 0x20, 5, 600)];
//! #     for (i, e) in root.iter().enumerate() {
//! #         put(1536 + 32 * i, e);
//! #     }
//! #     let sub = [entry(b".          ", 0x10, 3, 0), entry(b"..         ", 0x10, 0, 0), long, entry(&alias, 0x20, 4, 11)];
//! #     for (i, e) in sub.iter().enumerate() {
//! #         put(2560 + 32 * i, e);
//! #     }
//! #     put(2048, b"hello");
//! #     put(3072, b"inner file!");
//! #     let big: Vec<u8> = (0..600).map(|i| (i % 251) as u8).collect();
//! #     put(3584, &big[..512]);
//! #     put(4096, &big[512..]);
//! #     v
//! # }
//!
//! let mut image = tiny_volume();
//! let strict = OpenOptions::new().strict(true).recover_from_backup(true);
//!
//! // A well-formed volume opens under every option, from sector 0.
//! let vol = Volume::open_with(image.as_slice(), &strict)?;
//! assert_eq!(vol.boot_source(), BootSource::Primary);
//!
//! // The media byte of the boot sector no longer matches FAT[0] (here byte 0 of both FATs).
//! image[512] = 0xF0;
//! image[1024] = 0xF0;
//! assert!(Volume::open(image.as_slice()).is_ok()); // lenient: accepted
//! assert_eq!(
//!     Volume::open_with(image.as_slice(), &strict).unwrap_err(),
//!     Error::Invalid("media byte differs from FAT[0]")
//! );
//!
//! // A damaged signature is refused; there is no FAT32 backup to fall back on here.
//! image[510] = 0;
//! assert!(matches!(Volume::open_with(image.as_slice(), &strict), Err(Error::Invalid(_))));
//! # Ok::<(), Error>(())
//! ```
//!
//! ## Listing, resolving and reading
//!
//! [`read_dir`](crate::volume::Volume::read_dir) is a lazy iterator of [`Entry`](crate::dir::Entry), in directory order,
//! one 32-byte slot read at a time. It yields volume labels and invalid entries too (see
//! [`Entry::class`](crate::dir::Entry::class)) but not `.` and `..`. An `Entry` is the short entry plus the long name, when
//! a whole valid long-name set with a matching checksum preceded it; [`Entry::name`](crate::dir::Entry::name) is the
//! long name or else the short name with bytes of the OEM code page shown as `_` (the raw bytes are in
//! [`Entry::short_name_bytes`](crate::dir::Entry::short_name_bytes)).
//!
//! [`resolve`](crate::volume::Volume::resolve) takes a path from the root, `/` or `\` separated, case-insensitive over the
//! long and the short name, and returns `Ok(None)` when a component is missing. It refuses `..`. The empty path has no
//! entry (the root is [`Volume::root`](crate::volume::Volume::root)).
//!
//! [`read_file`](crate::volume::Volume::read_file) reads at an offset into your buffer and allocates nothing. Each call
//! walks the chain from its start, so to read a file in order use a
//! [`FileReader`](crate::file::FileReader) (made by [`file_reader`](crate::volume::Volume::file_reader)), which keeps its
//! place and follows each link once. Reads are clamped to the smaller of the size field and the cluster chain, and
//! [`file_report`](crate::volume::Volume::file_report) says how the two differ.
//!
//! ```rust
//! use fatkit::volume::Volume;
//! # fn tiny_volume() -> Vec<u8> {
//! #     // A 100-sector FAT12 volume: boot sector, two FATs of one sector, a root of 16 entries, data from
//! #     // cluster 2. Root: HELLO.TXT (cluster 2), SUB (cluster 3, holding "long name.txt" in cluster 4)
//! #     // and BIG.BIN (clusters 5 and 6, 600 bytes). Layout from docs/sources.md S2, S5, S13, S20, S24, S26.
//! #     let mut v = vec![0u8; 100 * 512];
//! #     let mut put = |at: usize, bytes: &[u8]| v[at..at + bytes.len()].copy_from_slice(bytes);
//! #     put(0, &[0xEB, 0x3C, 0x90]);
//! #     put(11, &512u16.to_le_bytes());
//! #     put(13, &[1]);
//! #     put(14, &1u16.to_le_bytes());
//! #     put(16, &[2]);
//! #     put(17, &16u16.to_le_bytes());
//! #     put(19, &100u16.to_le_bytes());
//! #     put(21, &[0xF8]);
//! #     put(22, &1u16.to_le_bytes());
//! #     put(510, &[0x55, 0xAA]);
//! #     for fat in [512, 1024] {
//! #         put(fat, &[0xF8, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x6F, 0x00, 0xFF, 0x0F, 0x00]);
//! #     }
//! #     let entry = |name: &[u8; 11], attr: u8, cluster: u16, size: u32| {
//! #         let mut e = [0u8; 32];
//! #         e[..11].copy_from_slice(name);
//! #         e[11] = attr;
//! #         e[22..24].copy_from_slice(&0x6000u16.to_le_bytes()); // 12:00:00
//! #         e[24..26].copy_from_slice(&0x5A21u16.to_le_bytes()); // 2025-01-01
//! #         e[26..28].copy_from_slice(&cluster.to_le_bytes());
//! #         e[28..32].copy_from_slice(&size.to_le_bytes());
//! #         e
//! #     };
//! #     let alias = *b"ALONGN~1TXT";
//! #     let sum = alias.iter().fold(0u8, |s, &b| (s >> 1).wrapping_add(if s & 1 == 1 { 0x80 } else { 0 }).wrapping_add(b));
//! #     let mut long = [0u8; 32];
//! #     long[0] = 0x41;
//! #     long[11] = 0x0F;
//! #     long[13] = sum;
//! #     for (i, unit) in "long name.txt".encode_utf16().enumerate() {
//! #         let at = [1, 3, 5, 7, 9, 14, 16, 18, 20, 22, 24, 28, 30][i];
//! #         long[at..at + 2].copy_from_slice(&unit.to_le_bytes());
//! #     }
//! #     let root = [entry(b"HELLO   TXT", 0x20, 2, 5), entry(b"SUB        ", 0x10, 3, 0), entry(b"BIG     BIN", 0x20, 5, 600)];
//! #     for (i, e) in root.iter().enumerate() {
//! #         put(1536 + 32 * i, e);
//! #     }
//! #     let sub = [entry(b".          ", 0x10, 3, 0), entry(b"..         ", 0x10, 0, 0), long, entry(&alias, 0x20, 4, 11)];
//! #     for (i, e) in sub.iter().enumerate() {
//! #         put(2560 + 32 * i, e);
//! #     }
//! #     put(2048, b"hello");
//! #     put(3072, b"inner file!");
//! #     let big: Vec<u8> = (0..600).map(|i| (i % 251) as u8).collect();
//! #     put(3584, &big[..512]);
//! #     put(4096, &big[512..]);
//! #     v
//! # }
//!
//! let image = tiny_volume();
//! let vol = Volume::open(image.as_slice())?;
//!
//! // List.
//! let mut names = Vec::new();
//! for entry in vol.read_dir(vol.root())? {
//!     let entry = entry?; // a damaged directory yields one Err, then ends
//!     names.push(entry.name());
//! }
//! assert_eq!(names, ["HELLO.TXT", "SUB", "BIG.BIN"]);
//!
//! // Resolve: long or short name, any case, either separator.
//! let inner = vol.resolve("sub/LONG NAME.txt")?.expect("present");
//! assert_eq!(inner.name(), "long name.txt");
//! assert_eq!(vol.resolve("SUB\\ALONGN~1.TXT")?.map(|e| e.size()), Some(11));
//! assert!(vol.resolve("missing")?.is_none());
//!
//! // Read at an offset. The count is less than the buffer only at the end of the file.
//! let mut buf = [0u8; 32];
//! let n = vol.read_file(&inner, 6, &mut buf)?;
//! assert_eq!(&buf[..n], b"file!");
//!
//! // Read a file in order, in pieces of a size you choose: never allocate `entry.size()` bytes,
//! // because the size is what the image says and can be four gigabytes.
//! let big = vol.resolve("BIG.BIN")?.expect("present");
//! let mut reader = vol.file_reader(&big)?;
//! let (mut piece, mut total) = ([0u8; 200], 0);
//! loop {
//!     let n = reader.read(&mut piece)?;
//!     if n == 0 {
//!         break; // the end of the file, or of its chain
//!     }
//!     assert_eq!(piece[0], (total % 251) as u8);
//!     total += n;
//! }
//! assert_eq!(total, 600);
//!
//! // Does the size field agree with the chain?
//! let report = vol.file_report(&big)?;
//! assert_eq!((report.chain_clusters, report.size_exceeds_chain), (2, false));
//! # Ok::<(), fatkit::Error>(())
//! ```
//!
//! Dates are plain fields, not instants (the crate has no clock and FAT stores no time zone):
//! [`Entry::modified`](crate::dir::Entry::modified) gives a [`Timestamp`](crate::time::Timestamp), `None` when the date
//! word is zero, and an error for an impossible date. The raw words are on [`ShortEntry`](crate::dirent::ShortEntry).
//!
//! ## Walking a tree with a budget
//!
//! [`walk`](crate::volume::Volume::walk) visits every file and directory below the root depth first, a directory before
//! its contents, calling your closure for each (labels and invalid entries are skipped). It detects directory cycles,
//! caps nesting at [`MAX_DEPTH`](crate::dir::MAX_DEPTH), and stops with [`Error::Limit`] after
//! [`MAX_WALK_ENTRIES`](crate::dir::MAX_WALK_ENTRIES) entries. [`walk_with_budget`](crate::volume::Volume::walk_with_budget)
//! takes your own entry budget and [`walk_dir_with_budget`](crate::volume::Volume::walk_dir_with_budget) starts below a
//! directory. The closure may return an error to stop early, and what it returns is what the walk returns.
//!
//! The entry budget counts the entries you are shown. Slots that are skipped (free ones, long-name parts, labels) are
//! bounded separately, by what the volume has room for: a walk reads no more directory slots than the volume could hold,
//! and fails with [`Error::Corrupt`] past that, which only happens when directories share clusters.
//!
//! ```rust
//! use fatkit::{Error, volume::Volume};
//! # fn tiny_volume() -> Vec<u8> {
//! #     // A 100-sector FAT12 volume: boot sector, two FATs of one sector, a root of 16 entries, data from
//! #     // cluster 2. Root: HELLO.TXT (cluster 2), SUB (cluster 3, holding "long name.txt" in cluster 4)
//! #     // and BIG.BIN (clusters 5 and 6, 600 bytes). Layout from docs/sources.md S2, S5, S13, S20, S24, S26.
//! #     let mut v = vec![0u8; 100 * 512];
//! #     let mut put = |at: usize, bytes: &[u8]| v[at..at + bytes.len()].copy_from_slice(bytes);
//! #     put(0, &[0xEB, 0x3C, 0x90]);
//! #     put(11, &512u16.to_le_bytes());
//! #     put(13, &[1]);
//! #     put(14, &1u16.to_le_bytes());
//! #     put(16, &[2]);
//! #     put(17, &16u16.to_le_bytes());
//! #     put(19, &100u16.to_le_bytes());
//! #     put(21, &[0xF8]);
//! #     put(22, &1u16.to_le_bytes());
//! #     put(510, &[0x55, 0xAA]);
//! #     for fat in [512, 1024] {
//! #         put(fat, &[0xF8, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x6F, 0x00, 0xFF, 0x0F, 0x00]);
//! #     }
//! #     let entry = |name: &[u8; 11], attr: u8, cluster: u16, size: u32| {
//! #         let mut e = [0u8; 32];
//! #         e[..11].copy_from_slice(name);
//! #         e[11] = attr;
//! #         e[22..24].copy_from_slice(&0x6000u16.to_le_bytes()); // 12:00:00
//! #         e[24..26].copy_from_slice(&0x5A21u16.to_le_bytes()); // 2025-01-01
//! #         e[26..28].copy_from_slice(&cluster.to_le_bytes());
//! #         e[28..32].copy_from_slice(&size.to_le_bytes());
//! #         e
//! #     };
//! #     let alias = *b"ALONGN~1TXT";
//! #     let sum = alias.iter().fold(0u8, |s, &b| (s >> 1).wrapping_add(if s & 1 == 1 { 0x80 } else { 0 }).wrapping_add(b));
//! #     let mut long = [0u8; 32];
//! #     long[0] = 0x41;
//! #     long[11] = 0x0F;
//! #     long[13] = sum;
//! #     for (i, unit) in "long name.txt".encode_utf16().enumerate() {
//! #         let at = [1, 3, 5, 7, 9, 14, 16, 18, 20, 22, 24, 28, 30][i];
//! #         long[at..at + 2].copy_from_slice(&unit.to_le_bytes());
//! #     }
//! #     let root = [entry(b"HELLO   TXT", 0x20, 2, 5), entry(b"SUB        ", 0x10, 3, 0), entry(b"BIG     BIN", 0x20, 5, 600)];
//! #     for (i, e) in root.iter().enumerate() {
//! #         put(1536 + 32 * i, e);
//! #     }
//! #     let sub = [entry(b".          ", 0x10, 3, 0), entry(b"..         ", 0x10, 0, 0), long, entry(&alias, 0x20, 4, 11)];
//! #     for (i, e) in sub.iter().enumerate() {
//! #         put(2560 + 32 * i, e);
//! #     }
//! #     put(2048, b"hello");
//! #     put(3072, b"inner file!");
//! #     let big: Vec<u8> = (0..600).map(|i| (i % 251) as u8).collect();
//! #     put(3584, &big[..512]);
//! #     put(4096, &big[512..]);
//! #     v
//! # }
//!
//! let image = tiny_volume();
//! let vol = Volume::open(image.as_slice())?;
//!
//! let mut seen = Vec::new();
//! vol.walk_with_budget(1_000, &mut |item| {
//!     seen.push((item.depth, item.entry.name()));
//!     Ok(())
//! })?;
//! assert_eq!(
//!     seen,
//!     [(0, "HELLO.TXT".to_string()), (0, "SUB".to_string()), (1, "long name.txt".to_string()), (0, "BIG.BIN".to_string())]
//! );
//!
//! // A budget of two entries is spent before the tree ends: a hostile image meets the same wall.
//! let err = vol.walk_with_budget(2, &mut |_| Ok(())).unwrap_err();
//! assert_eq!(err, Error::Limit("entries walked"));
//! # Ok::<(), Error>(())
//! ```
//!
//! ## Interpreting errors
//!
//! Every fallible function returns [`Error`]; none panics, whatever the bytes. The variants fall in two groups.
//!
//! **Results about the image** (a hostile or damaged volume, or a caller's bad argument): a program reading untrusted
//! volumes should report "this volume is bad here" and carry on, not retry.
//!
//! - [`Error::Truncated`]: the source is shorter than a structure needs, for instance fewer than 512 bytes at open. Past
//!   open it means the source shrank or its `len` lied. (A boot sector that claims more sectors than the source holds is
//!   [`Error::Invalid`], not this.)
//! - [`Error::Invalid`]: a field the layout does not permit (the string names it), a cluster number outside the volume, an
//!   impossible date or time, a directory operation on a file or the reverse, a `..` in a path.
//! - [`Error::Unsupported`]: well formed but refused. Today only a FAT32 version field other than 0.0.
//! - [`Error::Corrupt`]: the volume contradicts itself: a cluster chain that loops or runs through a free, bad or
//!   out-of-range entry, a directory that is its own ancestor, a directory without a first cluster, directories sharing
//!   clusters.
//! - [`Error::Limit`]: valid for the format but over a cap of this crate (below) or over the budget you passed.
//!
//! **A result about the source:** [`Error::Source`] is only ever what your `read_at` returned; this crate never makes it.
//! The volume could not be read, which says nothing about its contents, and a retry may help.
//!
//! An iterator ([`read_dir`](crate::volume::Volume::read_dir), [`Chain`](crate::chain::Chain)) yields its error once and
//! then ends. Match on the variant, not on the message string.
//!
//! ```rust
//! use fatkit::{Error, volume::Volume};
//! # fn tiny_volume() -> Vec<u8> {
//! #     // A 100-sector FAT12 volume: boot sector, two FATs of one sector, a root of 16 entries, data from
//! #     // cluster 2. Root: HELLO.TXT (cluster 2), SUB (cluster 3, holding "long name.txt" in cluster 4)
//! #     // and BIG.BIN (clusters 5 and 6, 600 bytes). Layout from docs/sources.md S2, S5, S13, S20, S24, S26.
//! #     let mut v = vec![0u8; 100 * 512];
//! #     let mut put = |at: usize, bytes: &[u8]| v[at..at + bytes.len()].copy_from_slice(bytes);
//! #     put(0, &[0xEB, 0x3C, 0x90]);
//! #     put(11, &512u16.to_le_bytes());
//! #     put(13, &[1]);
//! #     put(14, &1u16.to_le_bytes());
//! #     put(16, &[2]);
//! #     put(17, &16u16.to_le_bytes());
//! #     put(19, &100u16.to_le_bytes());
//! #     put(21, &[0xF8]);
//! #     put(22, &1u16.to_le_bytes());
//! #     put(510, &[0x55, 0xAA]);
//! #     for fat in [512, 1024] {
//! #         put(fat, &[0xF8, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x6F, 0x00, 0xFF, 0x0F, 0x00]);
//! #     }
//! #     let entry = |name: &[u8; 11], attr: u8, cluster: u16, size: u32| {
//! #         let mut e = [0u8; 32];
//! #         e[..11].copy_from_slice(name);
//! #         e[11] = attr;
//! #         e[22..24].copy_from_slice(&0x6000u16.to_le_bytes()); // 12:00:00
//! #         e[24..26].copy_from_slice(&0x5A21u16.to_le_bytes()); // 2025-01-01
//! #         e[26..28].copy_from_slice(&cluster.to_le_bytes());
//! #         e[28..32].copy_from_slice(&size.to_le_bytes());
//! #         e
//! #     };
//! #     let alias = *b"ALONGN~1TXT";
//! #     let sum = alias.iter().fold(0u8, |s, &b| (s >> 1).wrapping_add(if s & 1 == 1 { 0x80 } else { 0 }).wrapping_add(b));
//! #     let mut long = [0u8; 32];
//! #     long[0] = 0x41;
//! #     long[11] = 0x0F;
//! #     long[13] = sum;
//! #     for (i, unit) in "long name.txt".encode_utf16().enumerate() {
//! #         let at = [1, 3, 5, 7, 9, 14, 16, 18, 20, 22, 24, 28, 30][i];
//! #         long[at..at + 2].copy_from_slice(&unit.to_le_bytes());
//! #     }
//! #     let root = [entry(b"HELLO   TXT", 0x20, 2, 5), entry(b"SUB        ", 0x10, 3, 0), entry(b"BIG     BIN", 0x20, 5, 600)];
//! #     for (i, e) in root.iter().enumerate() {
//! #         put(1536 + 32 * i, e);
//! #     }
//! #     let sub = [entry(b".          ", 0x10, 3, 0), entry(b"..         ", 0x10, 0, 0), long, entry(&alias, 0x20, 4, 11)];
//! #     for (i, e) in sub.iter().enumerate() {
//! #         put(2560 + 32 * i, e);
//! #     }
//! #     put(2048, b"hello");
//! #     put(3072, b"inner file!");
//! #     let big: Vec<u8> = (0..600).map(|i| (i % 251) as u8).collect();
//! #     put(3584, &big[..512]);
//! #     put(4096, &big[512..]);
//! #     v
//! # }
//!
//! let mut image = tiny_volume();
//! // Make BIG.BIN's chain loop: FAT entry 6 now points back at cluster 5.
//! image[512 + 9] = 0x05;
//! image[512 + 10] = 0x00;
//!
//! let vol = Volume::open(image.as_slice())?;
//! let big = vol.resolve("BIG.BIN")?.expect("present");
//! // The chain is walked lazily: the 600 bytes need only clusters 5 and 6, and read fine.
//! let mut buf = [0u8; 600];
//! assert_eq!(vol.read_file(&big, 0, &mut buf)?, 600);
//! // Anything that walks the whole chain meets the loop and says so, after at most a few steps.
//! assert!(matches!(vol.file_report(&big), Err(Error::Corrupt(_))));
//! # Ok::<(), Error>(())
//! ```
//!
//! ## Hostile input: what is bounded and what is not
//!
//! What is guaranteed, and tested (a deterministic fuzz, a truncation and bit-flip sweep, and a counting-allocator probe in
//! `fatkit-allocprobe`):
//!
//! - no panic and no hang, on any bytes; every number from the image is checked against the volume and a cap
//!   before it indexes, loops or allocates;
//! - **no allocation is sized by a field of the image.** Reading a file allocates nothing; a long name is at most 255
//!   UTF-16 units; a walk keeps a stack of at most [`MAX_DEPTH`](crate::dir::MAX_DEPTH) + 1 cluster numbers;
//! - a cluster chain is followed at most `cluster_count` steps, in constant memory, and a loop is found early;
//! - a directory is at most [`MAX_DIR_BYTES`](crate::dir::MAX_DIR_BYTES) (2 MiB, 65,536 slots), a path at most
//!   [`MAX_PATH_BYTES`](crate::dir::MAX_PATH_BYTES) (1,024) bytes and [`MAX_DEPTH`](crate::dir::MAX_DEPTH) (128)
//!   components, a walk at most [`MAX_WALK_ENTRIES`](crate::dir::MAX_WALK_ENTRIES) (4,194,304) entries or your budget;
//! - the volume is never written, and the `FSInfo` hints are never used to bound anything.
//!
//! What is **not** guaranteed:
//!
//! - **There is no total byte budget and no limit on the number of source reads.** One [`lookup`](crate::volume::Volume::lookup)
//!   scans up to 2 MiB; one [`resolve`](crate::volume::Volume::resolve) up to 128 of those; a walk reads every directory
//!   slot the volume has room for, which on a large volume of mostly free slots is a lot of reads even when the entry
//!   budget is small. Bound wall-clock time or bytes in your own `ByteSource` (count and fail with [`Error::Source`]) if
//!   you read volumes you do not trust.
//! - **Clusters above 32 KiB are accepted by [`Volume::open`](crate::volume::Volume::open)**, up to 512 KiB, as are a
//!   single FAT, an odd reserved-sector count and the like. Use [`OpenOptions::strict`] to refuse the ones the
//!   specification forbids. Sizes of files and clusters are the image's claims: never `vec![0; entry.size() as usize]`.
//! - **Only one FAT is read** (the first, or the active one when a FAT32 volume has mirroring off); the copies are not
//!   compared, so a volume whose two FATs disagree reads as the one that is read.
//! - **Cross-linked files are not detected**: two files may share clusters and both read fine. Only directories are
//!   checked, and only to stop a walk.
//! - **Names are what the image says**: a long name may hold control characters, newlines, `/` and `\`, and short names
//!   are bytes of an unknown OEM code page. Escape before printing and clean before using a name as a path.
//! - Case-insensitive matching is Unicode lower-casing of the lossy decoding (a policy, not the volume's own case table).
//!
//! For the full obligation list and the numbers behind each cap, see `ROADMAP.md` ("Hostile-input caps") in the repository.

extern crate alloc;

pub mod bpb;
pub mod chain;
pub mod dir;
pub mod dirent;
pub mod fat;
pub mod file;
pub mod fsinfo;
pub mod geometry;
pub mod le;
pub mod lfn;
pub mod name;
pub mod options;
pub mod source;
pub mod time;
pub mod volume;

mod error;

pub use error::Error;
pub use geometry::{Geometry, Kind};
pub use options::OpenOptions;
pub use source::ByteSource;

/// The name of this crate, as Cargo knows it.
#[must_use]
pub const fn name() -> &'static str {
    env!("CARGO_PKG_NAME")
}

#[cfg(test)]
mod tests {
    #[test]
    fn name_is_the_package_name() {
        assert_eq!(super::name(), "fatkit");
    }
}
