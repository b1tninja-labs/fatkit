//! One opened FAT volume: the geometry, the byte source, and the entry points the other
//! modules extend (`fat.read.volume`).
//!
//! A [`Volume`] reads one volume (a partition, never a disk) through a [`ByteSource`]. It never
//! writes, owns no I/O, and treats every number in the image as untrusted. Directory traversal
//! is in [`crate::dir`], file reads in [`crate::file`].

use crate::bpb::{self, BootSource, Parsed};
use crate::fsinfo::{self, FsInfo};
use crate::{ByteSource, Error, Geometry, OpenOptions, fat};

/// A directory, named by where its entries live. Get one from [`Volume::root`] or
/// [`Entry::dir_ref`](crate::dir::Entry::dir_ref); the fields are public so a caller can build one,
/// and [`Volume::read_dir`] checks the cluster before using it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DirRef {
    /// First cluster of the directory's chain; zero for the fixed root of FAT12 and FAT16 (S19).
    pub cluster: u32,
    /// Whether this is the root directory (which has no `.` and `..` entries, S19).
    pub is_root: bool,
}

/// An opened volume: the validated [`Geometry`] and the source it was read from.
///
/// A `Volume` holds no buffer and no cache and allocates nothing of its own; each call reads what it
/// needs from the source. It is `Send` or `Sync` exactly when the source is. Many iterators and file
/// readers may borrow one volume at once.
#[derive(Debug)]
pub struct Volume<S> {
    pub(crate) src: S,
    pub(crate) parsed: Parsed,
    boot_source: BootSource,
}

impl<S: ByteSource> Volume<S> {
    /// Open the volume held by `src`: decode and validate the boot sector (`fat.bpb.*`).
    ///
    /// This is the lenient mode that 0.1.0 shipped: every field is range-checked and the regions
    /// must fit in the source, but a cluster over 32 KiB, a single FAT and a boot jump that is
    /// neither allowed form are accepted (see [`OpenOptions::strict`]). Only sector 0 is tried.
    /// Nothing is read beyond the boot sector until a directory or file is.
    ///
    /// # Errors
    ///
    /// Whatever [`bpb::parse`] returns: [`Error::Truncated`] for a source shorter than a sector,
    /// [`Error::Invalid`] for a field the layout does not permit or a volume larger than `src`,
    /// [`Error::Unsupported`] for a FAT32 version other than 0.0.
    pub fn open(src: S) -> Result<Self, Error> {
        let parsed = bpb::parse(&src)?;
        Ok(Self {
            src,
            parsed,
            boot_source: BootSource::Primary,
        })
    }

    /// Open the volume held by `src` with the opt-in behaviour of `options` (`fat.open.strict`,
    /// `fat.open.backup`). With [`OpenOptions::new`] this is [`Volume::open`].
    ///
    /// # Errors
    ///
    /// Whatever [`bpb::parse_with`] returns.
    pub fn open_with(src: S, options: &OpenOptions) -> Result<Self, Error> {
        let (parsed, boot_source) = bpb::parse_with(&src, options)?;
        Ok(Self {
            src,
            parsed,
            boot_source,
        })
    }

    /// Where the boot sector this volume was opened from came from: sector 0, or the backup boot
    /// sector (only possible after [`OpenOptions::recover_from_backup`]).
    #[must_use]
    pub const fn boot_source(&self) -> BootSource {
        self.boot_source
    }

    /// The validated geometry.
    #[must_use]
    pub const fn geometry(&self) -> &Geometry {
        &self.parsed.geometry
    }

    /// Everything else the boot sector said (label, serial, display-only type string).
    #[must_use]
    pub const fn info(&self) -> &Parsed {
        &self.parsed
    }

    /// The byte source.
    #[must_use]
    pub const fn source(&self) -> &S {
        &self.src
    }

    /// The `FSInfo` hints of a FAT32 volume, if any (`fat.fsinfo`). Hints only: a hostile image can
    /// put any value there (values out of range are dropped and flagged), and the reader never
    /// uses them to bound a read, an index or a loop.
    ///
    /// # Errors
    ///
    /// [`Error::Source`] when the source fails to deliver the sector.
    pub fn fsinfo(&self) -> Result<Option<FsInfo>, Error> {
        fsinfo::read(&self.src, &self.parsed.geometry)
    }

    /// Whether the low byte of `FAT[0]` equals `BPB_Media`, as it should (S15). A diagnostic only: the
    /// reader never acts on it.
    ///
    /// # Errors
    ///
    /// The errors of [`fat::entry`] for cluster 0.
    pub fn fat_media_matches(&self) -> Result<bool, Error> {
        let entry = fat::entry(&self.src, &self.parsed.geometry, 0)?;
        Ok(entry & 0xFF == u32::from(self.parsed.media))
    }

    /// The root directory: a fixed region on FAT12 and FAT16, a chain from `BPB_RootClus` on FAT32 (S19).
    #[must_use]
    pub const fn root(&self) -> DirRef {
        DirRef {
            cluster: self.parsed.geometry.root_cluster,
            is_root: true,
        }
    }
}
