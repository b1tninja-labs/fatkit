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

/// How a file's size field compares with its cluster chain. Both come from the image, so a hostile volume can make
/// them disagree in either direction; this reports it and reads never go beyond the smaller of the two.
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
    /// Compare a file's size with its chain (`D-F4`). This walks the whole chain (at most the volume's cluster count
    /// steps) and so fails on a chain that [`Volume::read_file`] would only fail on when it reached the damage.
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
    /// Zero means the end of the file (or of the chain, if the size field claims more than the chain holds). An
    /// `offset` past the end is not an error: the answer is zero. The count may be less than `buf.len()` only at
    /// the end of the file or chain; an error discards the bytes of that call (the buffer may be partly written).
    ///
    /// The work is bounded by the chain length (at most the cluster count) and by `buf.len()`; nothing is
    /// allocated. Each call walks the chain from its start: to read a file in pieces use [`Volume::file_reader`].
    ///
    /// # Errors
    ///
    /// [`Error::Invalid`] for a directory or other non-file; chain errors ([`Error::Corrupt`]) and source errors.
    pub fn read_file(&self, e: &Entry, offset: u64, buf: &mut [u8]) -> Result<usize, Error> {
        let mut reader = self.file_reader(e)?;
        reader.seek(offset);
        reader.read(buf)
    }

    /// A reader of the file that keeps its place in the cluster chain, so that reading the file in order
    /// follows each link once.
    ///
    /// # Errors
    ///
    /// [`Error::Invalid`] for a directory or other non-file.
    pub fn file_reader(&self, e: &Entry) -> Result<FileReader<'_, S>, Error> {
        if e.class() != ShortClass::File {
            return Err(Error::Invalid("not a file"));
        }
        Ok(FileReader {
            vol: self,
            first_cluster: e.first_cluster,
            size: u64::from(e.size()),
            position: 0,
            chain: Chain::new(&self.src, self.geometry(), e.first_cluster),
            at: None,
        })
    }
}

/// A position in one file of a volume, made by [`Volume::file_reader`]. It allocates nothing.
///
/// It remembers the last cluster it reached, so reading a file front to back follows each link of the chain once
/// (the cost of [`Volume::read_file`] at an increasing offset is quadratic in the chain length). Going back to an
/// earlier cluster walks the chain again from its start. Whatever the size field claims, a read ends where the
/// chain does, and a looping or broken chain is an [`Error::Corrupt`] on the read that reaches it, repeated on
/// every later read at that place.
#[derive(Debug)]
pub struct FileReader<'a, S: ByteSource> {
    vol: &'a Volume<S>,
    first_cluster: u32,
    size: u64,
    position: u64,
    chain: Chain<'a, S>,
    /// The last cluster the chain yielded, and its index in the file.
    at: Option<(u64, u32)>,
}

impl<S: ByteSource> FileReader<'_, S> {
    /// The offset in the file of the next byte [`FileReader::read`] returns.
    #[must_use]
    pub const fn position(&self) -> u64 {
        self.position
    }

    /// Move to `offset`, which may be past the end. Nothing is read until the next [`FileReader::read`];
    /// moving back to an earlier cluster makes that read walk the chain from its start again.
    pub const fn seek(&mut self, offset: u64) {
        self.position = offset;
    }

    /// Read from the position and advance it by the count returned, as [`Volume::read_file`] does at an
    /// offset. Zero means the end of the file or of its chain. On an error the position does not move, and the
    /// buffer may have been partly written. A read can return fewer bytes than the buffer holds before the end of
    /// the file, so loop until zero.
    ///
    /// # Errors
    ///
    /// Chain errors ([`Error::Corrupt`]) and source errors.
    pub fn read(&mut self, buf: &mut [u8]) -> Result<usize, Error> {
        if self.position >= self.size || buf.is_empty() || self.first_cluster == 0 {
            return Ok(0);
        }
        let want =
            usize::try_from((self.size - self.position).min(buf.len() as u64)).unwrap_or(buf.len());
        let geo = self.vol.geometry();
        let cb = geo.cluster_bytes();
        let mut done = 0usize;
        while done < want {
            let offset = self.position + done as u64;
            let index = offset / cb;
            let Some(cluster) = self.cluster(index)? else {
                break;
            };
            let within = offset % cb;
            let at = geo
                .cluster_offset(cluster)?
                .checked_add(within)
                .ok_or(Error::Invalid("cluster offset"))?;
            let wanted = (want - done) as u64;
            // The clusters that follow in the chain and lie right after this one on the volume are read in
            // the same request, as far as the buffer needs them. The chain is asked for no cluster that the
            // buffer does not need. An error met on the way is raised after the bytes before it were read,
            // as it would be if the clusters were read one by one.
            let mut have = cb - within;
            let mut end = (at - within).saturating_add(cb);
            let mut next = index + 1;
            let mut deferred = None;
            while have < wanted {
                match self.cluster(next) {
                    Err(err) => {
                        deferred = Some(err);
                        break;
                    }
                    Ok(None) => break,
                    Ok(Some(c)) => {
                        if geo.cluster_offset(c) != Ok(end) {
                            break;
                        }
                        have += cb;
                        end = end.saturating_add(cb);
                        next += 1;
                    }
                }
            }
            let n = usize::try_from(have.min(wanted)).unwrap_or(usize::MAX);
            self.read_run(at, &mut buf[done..done + n], cb - within)?;
            done += n;
            if let Some(err) = deferred {
                return Err(err);
            }
        }
        self.position += done as u64;
        Ok(done)
    }

    /// Fill `run` from `at`, a stretch of clusters that lie one after another on the volume, of which the first
    /// has `first` bytes left. One request; when it fails over more than one cluster, one request per cluster, so
    /// that a source that cannot serve a long request is still read and an error is that of the first cluster
    /// that fails.
    fn read_run(&self, at: u64, run: &mut [u8], first: u64) -> Result<(), Error> {
        let Err(err) = self.vol.src.read_at(at, run) else {
            return Ok(());
        };
        // Both are at most one cluster (512 KiB).
        let first = usize::try_from(first).unwrap_or(usize::MAX);
        let cb = usize::try_from(self.vol.geometry().cluster_bytes()).unwrap_or(usize::MAX);
        if run.len() <= first {
            return Err(err);
        }
        let (head, tail) = run.split_at_mut(first);
        self.vol.src.read_at(at, head)?;
        let mut at = at;
        let mut step = head.len() as u64;
        for piece in tail.chunks_mut(cb) {
            at = at
                .checked_add(step)
                .ok_or(Error::Invalid("cluster offset"))?;
            self.vol.src.read_at(at, piece)?;
            step = piece.len() as u64;
        }
        Ok(())
    }

    fn restart(&mut self) {
        self.chain = Chain::new(&self.vol.src, self.vol.geometry(), self.first_cluster);
        self.at = None;
    }

    /// The cluster at `index` of the chain, `None` when the chain ends before it.
    fn cluster(&mut self, index: u64) -> Result<Option<u32>, Error> {
        if self.at.is_some_and(|(held, _)| held > index) {
            self.restart();
        }
        loop {
            if let Some((held, cluster)) = self.at {
                if held == index {
                    return Ok(Some(cluster));
                }
            }
            match self.chain.next() {
                None => return Ok(None),
                // A walk ends at its first error; start over so that asking again reports it again.
                Some(Err(err)) => {
                    self.restart();
                    return Err(err);
                }
                Some(Ok(cluster)) => {
                    self.at = Some((self.at.map_or(0, |(held, _)| held + 1), cluster));
                }
            }
        }
    }
}
