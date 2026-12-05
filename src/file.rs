//! Reading file data: a file is the first `DIR_FileSize` bytes of its cluster chain
//! (`fat.read.file`, `docs/sources.md` S14, S20, S31).
//!
//! The size field and the chain can disagree (the text does not say what a reader does, S34).
//! Policy (D-F4): reads are clamped to what both allow, and [`Volume::file_report`] says how
//! they differ.

use crate::chain::{Chain, chain_len};
use crate::dir::Entry;
use crate::dirent::ShortClass;
use crate::volume::Volume;
use crate::{ByteSource, Error};

/// How a file's size field compares with its cluster chain.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SizeReport {
    /// `DIR_FileSize`.
    pub size: u32,
    /// Clusters in the chain (zero when the first cluster is 0).
    pub chain_clusters: u32,
    /// Bytes the chain can hold.
    pub chain_bytes: u64,
    /// The size field claims more bytes than the chain holds: reads are clamped to the chain.
    pub size_exceeds_chain: bool,
    /// The chain has clusters the size does not need (including a zero-size file that has a cluster).
    pub chain_longer_than_size: bool,
}

impl<S: ByteSource> Volume<S> {
    /// Compare a file's size with its chain (`D-F4`).
    ///
    /// # Errors
    ///
    /// [`Error::Invalid`] for a directory; the chain errors of [`chain_len`].
    pub fn file_report(&self, e: &Entry) -> Result<SizeReport, Error> {
        if e.class() != ShortClass::File {
            return Err(Error::Invalid("not a file"));
        }
        let geo = self.geometry();
        let clusters = chain_len(&self.src, geo, e.first_cluster)?;
        let chain_bytes = u64::from(clusters) * geo.cluster_bytes();
        let size = e.size();
        let needed = u64::from(size).div_ceil(geo.cluster_bytes());
        Ok(SizeReport {
            size,
            chain_clusters: clusters,
            chain_bytes,
            size_exceeds_chain: u64::from(size) > chain_bytes,
            chain_longer_than_size: u64::from(clusters) > needed,
        })
    }

    /// Read up to `buf.len()` bytes of the file starting at `offset`; returns how many bytes were read.
    /// Zero means the end of the file (or of the chain, if the size field claims more than the chain holds).
    ///
    /// The work is bounded by the chain length (at most the cluster count) and by `buf.len()`; nothing is
    /// allocated.
    ///
    /// # Errors
    ///
    /// [`Error::Invalid`] for a directory or other non-file; chain errors ([`Error::Corrupt`]) and source errors.
    pub fn read_file(&self, e: &Entry, offset: u64, buf: &mut [u8]) -> Result<usize, Error> {
        if e.class() != ShortClass::File {
            return Err(Error::Invalid("not a file"));
        }
        let size = u64::from(e.size());
        if offset >= size || buf.is_empty() || e.first_cluster == 0 {
            return Ok(0);
        }
        let want = usize::try_from((size - offset).min(buf.len() as u64)).unwrap_or(buf.len());
        let geo = self.geometry();
        let cb = geo.cluster_bytes();
        let mut within = offset % cb;
        let mut chain = Chain::new(&self.src, geo, e.first_cluster);
        for _ in 0..offset / cb {
            match chain.next() {
                None => return Ok(0),
                Some(Err(err)) => return Err(err),
                Some(Ok(_)) => {}
            }
        }
        let mut done = 0usize;
        while done < want {
            let cluster = match chain.next() {
                None => break,
                Some(Err(err)) => return Err(err),
                Some(Ok(c)) => c,
            };
            let room = usize::try_from(cb - within).unwrap_or(usize::MAX);
            let n = room.min(want - done);
            let at = geo
                .cluster_offset(cluster)?
                .checked_add(within)
                .ok_or(Error::Invalid("cluster offset"))?;
            self.src.read_at(at, &mut buf[done..done + n])?;
            done += n;
            within = 0;
        }
        Ok(done)
    }
}
