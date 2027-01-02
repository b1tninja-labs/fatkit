//! The caller-supplied byte source: the only way bytes enter the crate.
//!
//! One source is one FAT volume (a partition, never a whole disk): offset 0 is the first byte of
//! its boot sector. Reads are exact: the whole buffer is filled or an error is returned. The trait
//! has the same shape as `vhdkit`'s; whether the trait lives in `diskkit` instead is an open owner
//! decision (`diskkit/PLAN.md`, decision 1).
//!
//! The trait is implemented here for `[u8]` and for `&T` where `T` is a source, so a `&[u8]` is a
//! source (a `Vec<u8>` is not: pass `vec.as_slice()`). For a file, implement it with positioned
//! reads; there is a worked implementation in the crate-level guide and in `examples/`.

use crate::Error;

/// Random-access, read-only bytes of one volume.
///
/// The crate trusts `len` only as far as the volume must fit in it: it refuses a boot sector that
/// claims more sectors than `len` holds, then reads below that bound. A source that lies, or that
/// changes while it is being read, gets [`Error::Truncated`] or [`Error::Source`] back, never a
/// panic. Reads are scattered and mostly small (up to 256 bytes of directory entries, up to 132 bytes
/// of the FAT, and file data: the clusters that follow each other on the volume in one request, as far
/// as the caller's buffer needs), so a source over a slow medium should cache. A source need not serve
/// a long request: when one fails, the reader asks again in pieces no longer than a cluster.
///
/// The reader reads FAT and directory data in small blocks and works from a block after reading it,
/// so a source whose bytes change during a walk may be seen slightly stale.
pub trait ByteSource {
    /// The length of the volume in bytes. The reader never reads at or past it.
    fn len(&self) -> u64;

    /// Whether the volume is empty.
    fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Fill `buf` with the bytes starting at `offset`.
    ///
    /// Implementations take `&self` (a shared handle can serve nested reads, as a directory
    /// iterator and a file reader do) and must fill the whole buffer or fail: a short read is not
    /// an option. `offset` and `buf.len()` come from checked arithmetic over a validated volume,
    /// but the values derive from an untrusted image, so do not size an allocation from them.
    ///
    /// # Errors
    ///
    /// [`Error::Truncated`] when `offset + buf.len()` is past [`len`](Self::len) or overflows;
    /// [`Error::Source`] when the source holds the bytes but cannot deliver them.
    fn read_at(&self, offset: u64, buf: &mut [u8]) -> Result<(), Error>;
}

impl ByteSource for [u8] {
    fn len(&self) -> u64 {
        self.len() as u64
    }

    fn read_at(&self, offset: u64, buf: &mut [u8]) -> Result<(), Error> {
        let end = offset
            .checked_add(buf.len() as u64)
            .ok_or(Error::Truncated)?;
        if end > ByteSource::len(self) {
            return Err(Error::Truncated);
        }
        let start = usize::try_from(offset).map_err(|_| Error::Truncated)?;
        let end = usize::try_from(end).map_err(|_| Error::Truncated)?;
        buf.copy_from_slice(&self[start..end]);
        Ok(())
    }
}

impl<T: ByteSource + ?Sized> ByteSource for &T {
    fn len(&self) -> u64 {
        (**self).len()
    }

    fn read_at(&self, offset: u64, buf: &mut [u8]) -> Result<(), Error> {
        (**self).read_at(offset, buf)
    }
}
