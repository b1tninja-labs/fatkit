//! One opened FAT volume: the geometry, the byte source, and the entry points the other
//! modules extend (`fat.read.volume`).
//!
//! A [`Volume`] reads one volume (a partition, never a disk) through a [`ByteSource`]. It never
//! writes, owns no I/O, and treats every number in the image as untrusted. Directory traversal
//! is in [`crate::dir`], file reads in [`crate::file`].

use crate::bpb::{self, Parsed};
use crate::fsinfo::{self, FsInfo};
use crate::{ByteSource, Error, Geometry, fat};

/// A directory, named by where its entries live.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DirRef {
    /// First cluster of the directory's chain; zero for the fixed root of FAT12 and FAT16 (S19).
    pub cluster: u32,
    /// Whether this is the root directory (which has no `.` and `..` entries, S19).
    pub is_root: bool,
}

/// An opened volume.
#[derive(Debug)]
pub struct Volume<S> {
    pub(crate) src: S,
    pub(crate) parsed: Parsed,
}

impl<S: ByteSource> Volume<S> {
    /// Open the volume held by `src`: decode and validate the boot sector (`fat.bpb.*`).
    ///
    /// # Errors
    ///
    /// Whatever [`bpb::parse`] returns.
    pub fn open(src: S) -> Result<Self, Error> {
        let parsed = bpb::parse(&src)?;
        Ok(Self { src, parsed })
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

    /// The `FSInfo` hints of a FAT32 volume, if any (`fat.fsinfo`). Hints only.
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
