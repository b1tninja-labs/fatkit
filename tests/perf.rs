//! Source reads (`fat.perf`): a real `ByteSource` is a file, where every read is a system call, so the
//! number of reads a listing, a chain walk or a file read makes is a cost. Directory entries are read in
//! chunks and FAT entries through a small window; this file counts the reads, proves the answers did not
//! change against a one-entry-at-a-time reference kept here, and proves a source that fails part-way gives
//! the same results and the same error at the same place.
//!
//! `perf_report` (ignored) prints the read counts: `cargo test --test perf -- --ignored --nocapture`.
//! `FATKIT_FIXTURE_DIR` adds the whole-tree walk of the dosfstools volumes.

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_lossless,
    clippy::too_many_lines,
    clippy::similar_names
)]

mod common;

use std::cell::Cell;
use std::path::PathBuf;

use common::K;
use common::img::Img;
use fatkit::chain::{self, Link};
use fatkit::dir::Entry;
use fatkit::dirent::{DirEntry, ENTRY_SIZE};
use fatkit::lfn::Assembler;
use fatkit::volume::{DirRef, Volume};
use fatkit::{ByteSource, Error, Geometry, Kind};

// ------------------------------------------------------------------------------------ sources

/// A volume held in memory.
struct Dense(Vec<u8>);

impl ByteSource for Dense {
    fn len(&self) -> u64 {
        self.0.len() as u64
    }

    fn read_at(&self, offset: u64, buf: &mut [u8]) -> Result<(), Error> {
        let end = offset
            .checked_add(buf.len() as u64)
            .ok_or(Error::Truncated)?;
        if end > self.len() {
            return Err(Error::Truncated);
        }
        buf.copy_from_slice(&self.0[offset as usize..end as usize]);
        Ok(())
    }
}

/// Counts the reads and the bytes asked for.
struct Counting<S> {
    inner: S,
    reads: Cell<u64>,
    bytes: Cell<u64>,
}

impl<S> Counting<S> {
    const fn new(inner: S) -> Self {
        Self {
            inner,
            reads: Cell::new(0),
            bytes: Cell::new(0),
        }
    }
}

impl<S: ByteSource> ByteSource for Counting<S> {
    fn len(&self) -> u64 {
        self.inner.len()
    }

    fn read_at(&self, offset: u64, buf: &mut [u8]) -> Result<(), Error> {
        self.reads.set(self.reads.get() + 1);
        self.bytes.set(self.bytes.get() + buf.len() as u64);
        self.inner.read_at(offset, buf)
    }
}

/// A source that is damaged (and leaves 0xAB in the buffer of a read that fails): a read that touches `[fail_at, fail_at + fail_len)` is a `Source` error, and a
/// read that ends past `cut` is `Truncated`. `len` stays the full length, so the volume still opens.
struct Damaged<'a> {
    inner: &'a Dense,
    fail_at: u64,
    fail_len: u64,
    cut: u64,
}

impl ByteSource for Damaged<'_> {
    fn len(&self) -> u64 {
        self.inner.len()
    }

    fn read_at(&self, offset: u64, buf: &mut [u8]) -> Result<(), Error> {
        let end = offset
            .checked_add(buf.len() as u64)
            .ok_or(Error::Truncated)?;
        // A failed read may leave anything in the buffer: the crate must not keep it.
        if end > self.cut {
            buf.fill(0xAB);
            return Err(Error::Truncated);
        }
        if offset < self.fail_at.saturating_add(self.fail_len) && end > self.fail_at {
            buf.fill(0xAB);
            return Err(Error::Source);
        }
        self.inner.read_at(offset, buf)
    }
}

/// A source whose reads of more than `max` bytes fail (leaving garbage in the buffer) when they touch
/// `[lo, hi)`: the entries can be read one at a time but not in bulk.
struct NoBig<'a> {
    inner: &'a Dense,
    lo: u64,
    hi: u64,
    max: usize,
}

impl ByteSource for NoBig<'_> {
    fn len(&self) -> u64 {
        self.inner.len()
    }

    fn read_at(&self, offset: u64, buf: &mut [u8]) -> Result<(), Error> {
        if buf.len() > self.max && offset < self.hi && offset + buf.len() as u64 > self.lo {
            buf.fill(0xAB);
            return Err(Error::Source);
        }
        self.inner.read_at(offset, buf)
    }
}

fn dense(img: &Img) -> Dense {
    let mut v = vec![0u8; img.src.len as usize];
    img.src.read_at(0, &mut v).unwrap();
    Dense(v)
}

// ------------------------------------------------------------------------------------ the reference

/// One-entry-at-a-time reference: what `Chain` and `DirIter` did before reads were batched. It reads
/// every FAT entry and every directory slot with its own `read_at`, through the unbatched
/// `chain::link` and `ByteSource::read_at`, and keeps the same Brent mark and pigeonhole count.
struct RefChain<'a, S: ?Sized> {
    source: &'a S,
    g: Geometry,
    // 0 = start, 1 = after, 2 = done
    mode: u8,
    cur: u32,
    visited: u32,
    mark: u32,
    since: u32,
    window: u32,
}

impl<'a, S: ByteSource + ?Sized> RefChain<'a, S> {
    fn new(source: &'a S, g: &Geometry, first: u32) -> Self {
        Self {
            source,
            g: *g,
            mode: 0,
            cur: first,
            visited: 0,
            mark: 0,
            since: 0,
            window: 1,
        }
    }

    fn visit(&mut self, c: u32) -> Result<u32, Error> {
        if self.visited >= self.g.cluster_count || c == self.mark {
            return Err(Error::Corrupt("cycle"));
        }
        self.visited += 1;
        self.since += 1;
        if self.since >= self.window {
            self.mark = c;
            self.since = 0;
            self.window = self.window.saturating_mul(2);
        }
        self.mode = 1;
        self.cur = c;
        Ok(c)
    }

    fn step(&mut self) -> Result<Option<u32>, Error> {
        match self.mode {
            2 => Ok(None),
            0 if self.cur == 0 => Ok(None),
            0 => {
                if !self.g.is_data_cluster(self.cur) {
                    return Err(Error::Corrupt("first cluster outside the data area"));
                }
                self.visit(self.cur).map(Some)
            }
            _ => match chain::link(self.source, &self.g, self.cur)? {
                Link::Eoc => Ok(None),
                Link::Next(n) => self.visit(n).map(Some),
                Link::Free => Err(Error::Corrupt("free cluster in a chain")),
                Link::Bad => Err(Error::Corrupt("bad cluster in a chain")),
                Link::Invalid(_) => Err(Error::Corrupt("invalid entry in a chain")),
            },
        }
    }
}

impl<S: ByteSource + ?Sized> Iterator for RefChain<'_, S> {
    type Item = Result<u32, Error>;

    fn next(&mut self) -> Option<Self::Item> {
        match self.step() {
            Ok(Some(c)) => Some(Ok(c)),
            Ok(None) => {
                self.mode = 2;
                None
            }
            Err(e) => {
                self.mode = 2;
                Some(Err(e))
            }
        }
    }
}

/// The listing of `dir` as the one-slot-at-a-time iterator made it: the entries, then the error that
/// ended it if one did.
fn ref_list<S: ByteSource>(vol: &Volume<S>, dir: DirRef) -> Vec<Result<Entry, Error>> {
    let g = vol.geometry();
    let src = vol.source();
    let mut out = Vec::new();
    let fixed = dir.is_root && g.kind != Kind::Fat32;
    if !fixed && !g.is_data_cluster(dir.cluster) {
        return vec![Err(Error::Corrupt("directory first cluster"))];
    }
    let mut asm = Assembler::new();
    let mut chain = RefChain::new(src, g, if fixed { 0 } else { dir.cluster });
    let mut slot = 0u64;
    let mut base = 0u64;
    let mut within = 0u64;
    let mut have = false;
    loop {
        let over = slot * 32 >= fatkit::dir::MAX_DIR_BYTES;
        let off = if fixed {
            let rel = slot * 32;
            if rel + 32 > g.root_dir_bytes {
                return out;
            }
            if over {
                out.push(Err(Error::Limit("directory size")));
                return out;
            }
            g.root_dir_offset + rel
        } else {
            if !have || within >= g.cluster_bytes() {
                match chain.next() {
                    None => return out,
                    Some(Err(e)) => {
                        out.push(Err(e));
                        return out;
                    }
                    Some(Ok(c)) => {
                        base = match g.cluster_offset(c) {
                            Ok(b) => b,
                            Err(e) => {
                                out.push(Err(e));
                                return out;
                            }
                        };
                        within = 0;
                        have = true;
                    }
                }
            }
            if over {
                out.push(Err(Error::Limit("directory size")));
                return out;
            }
            let o = base + within;
            within += 32;
            o
        };
        let mut raw = [0u8; ENTRY_SIZE];
        if let Err(e) = src.read_at(off, &mut raw) {
            out.push(Err(e));
            return out;
        }
        let index = slot;
        slot += 1;
        let parsed = match DirEntry::parse(&raw) {
            Ok(p) => p,
            Err(e) => {
                out.push(Err(e));
                return out;
            }
        };
        match parsed {
            DirEntry::End => return out,
            DirEntry::Short(short) => {
                let dot = !dir.is_root
                    && ((index == 0 && short.is_dot()) || (index == 1 && short.is_dotdot()));
                let long = asm.feed(&parsed);
                if dot {
                    continue;
                }
                let first_cluster = short.first_cluster(g.kind);
                out.push(Ok(Entry {
                    short,
                    long,
                    first_cluster,
                }));
            }
            DirEntry::Long(_) | DirEntry::Free => {
                asm.feed(&parsed);
            }
        }
    }
}

/// `Volume::read_file` as it was: the reference chain, one `read_at` per cluster.
fn ref_read<S: ByteSource>(
    vol: &Volume<S>,
    e: &Entry,
    offset: u64,
    buf: &mut [u8],
) -> Result<usize, Error> {
    let size = u64::from(e.size());
    if offset >= size || buf.is_empty() || e.first_cluster == 0 {
        return Ok(0);
    }
    let want = usize::try_from((size - offset).min(buf.len() as u64)).unwrap();
    let g = vol.geometry();
    let cb = g.cluster_bytes();
    let mut done = 0usize;
    while done < want {
        let off = offset + done as u64;
        let index = off / cb;
        let mut walk = RefChain::new(vol.source(), g, e.first_cluster);
        let mut found = None;
        for i in 0..=index {
            match walk.next() {
                None => break,
                Some(Err(err)) => return Err(err),
                Some(Ok(c)) => {
                    if i == index {
                        found = Some(c);
                    }
                }
            }
        }
        let Some(cluster) = found else { break };
        let within = off % cb;
        let n = usize::try_from(cb - within).unwrap().min(want - done);
        let at = g.cluster_offset(cluster)? + within;
        vol.source().read_at(at, &mut buf[done..done + n])?;
        done += n;
    }
    Ok(done)
}

// ------------------------------------------------------------------------------------ images

/// FAT32, 512-byte clusters, `count` data clusters.
fn fat32_img(count: u32) -> Img {
    Img::new(K::F32, count, 1)
}

fn name_of(i: u32) -> [u8; 11] {
    let mut n = *b"F0000000TXT";
    for (k, slot) in n[1..8].iter_mut().enumerate() {
        *slot = b'0' + ((i / 10u32.pow(6 - k as u32)) % 10) as u8;
    }
    n
}

/// A root directory of 65,535 files and an end marker in slot 65,535: the longest listing there is.
fn big_dir() -> Dense {
    let mut img = fat32_img(65_600);
    let mut bytes = Vec::with_capacity(65_536 * 32);
    for i in 0..65_535u32 {
        bytes.extend_from_slice(&img.short(&name_of(i), 0x20, 0, 0));
    }
    bytes.extend_from_slice(&[0u8; 32]);
    let clusters: Vec<u32> = (2..2 + 4096).collect();
    img.chain(&clusters);
    img.put_cluster(2, &bytes);
    dense(&img)
}

/// A FAT16 volume of 60,000 clusters and one file whose chain is every one of them, in order.
fn long_chain() -> (Dense, Entry) {
    let mut img = Img::new(K::F16, 60_000, 1);
    let clusters: Vec<u32> = (2..2 + 60_000).collect();
    img.chain(&clusters);
    let short = img.short(b"LONG    BIN", 0x20, 2, 60_000 * 512);
    img.put_root(&[short]);
    let d = dense(&img);
    let e = Volume::open(&d)
        .unwrap()
        .resolve("long.bin")
        .unwrap()
        .unwrap();
    (d, e)
}

/// A FAT16 volume holding a 4 MiB file in extents of 1 to 16 clusters in a shuffled order.
fn fragmented_file() -> (Dense, Entry) {
    let mut img = Img::new(K::F16, 20_000, 1);
    let total = 8192u32;
    let mut rng = 0x1234_5678_9ABC_DEF1u64;
    let mut next = move || {
        rng ^= rng << 13;
        rng ^= rng >> 7;
        rng ^= rng << 17;
        rng
    };
    let mut extents = Vec::new();
    let mut at = 2u32;
    let mut left = total;
    while left > 0 {
        let n = (next() % 16 + 1).min(u64::from(left)) as u32;
        extents.push((at, n));
        // leave a gap so that neighbours are not adjacent
        at += n + 1;
        left -= n;
    }
    for i in (1..extents.len()).rev() {
        extents.swap(i, (next() % (i as u64 + 1)) as usize);
    }
    let clusters: Vec<u32> = extents.iter().flat_map(|&(s, n)| s..s + n).collect();
    img.chain(&clusters);
    for (i, &c) in clusters.iter().enumerate() {
        let chunk: Vec<u8> = (0..512).map(|k| (i * 7 + k) as u8).collect();
        img.put_cluster(c, &chunk);
    }
    let short = img.short(b"FRAG    BIN", 0x20, clusters[0], total * 512);
    img.put_root(&[short]);
    let d = dense(&img);
    let e = Volume::open(&d)
        .unwrap()
        .resolve("frag.bin")
        .unwrap()
        .unwrap();
    (d, e)
}

// ------------------------------------------------------------------------------------ measurement

struct Counts {
    list: u64,
    chain: u64,
    file_one_call: u64,
    file_reader: u64,
}

fn measure() -> Counts {
    let mem = big_dir();
    let cnt = Counting::new(&mem);
    let vol = Volume::open(&cnt).unwrap();
    let opened = cnt.reads.get();
    let n = vol
        .read_dir(vol.root())
        .unwrap()
        .map(Result::unwrap)
        .count();
    assert_eq!(n, 65_535);
    let list = cnt.reads.get() - opened;

    let (mem, e) = long_chain();
    let cnt = Counting::new(&mem);
    let vol = Volume::open(&cnt).unwrap();
    let opened = cnt.reads.get();
    let g = *vol.geometry();
    assert_eq!(
        chain::chain_len(vol.source(), &g, e.first_cluster),
        Ok(60_000)
    );
    let chain = cnt.reads.get() - opened;

    let (mem, e) = fragmented_file();
    let cnt = Counting::new(&mem);
    let vol = Volume::open(&cnt).unwrap();
    let opened = cnt.reads.get();
    let mut buf = vec![0u8; 4 << 20];
    assert_eq!(vol.read_file(&e, 0, &mut buf), Ok(4 << 20));
    let file_one_call = cnt.reads.get() - opened;
    let before = cnt.reads.get();
    let mut r = vol.file_reader(&e).unwrap();
    let mut total = 0;
    let mut step = vec![0u8; 64 << 10];
    loop {
        let n = r.read(&mut step).unwrap();
        if n == 0 {
            break;
        }
        assert_eq!(&step[..n], &buf[total..total + n]);
        total += n;
    }
    assert_eq!(total, 4 << 20);
    let file_reader = cnt.reads.get() - before;
    Counts {
        list,
        chain,
        file_one_call,
        file_reader,
    }
}

#[test]
#[ignore = "prints read counts: cargo test --test perf -- --ignored --nocapture"]
fn perf_report() {
    let m = measure();
    println!("list 65,535 entries of one directory : {:>8} reads", m.list);
    println!(
        "walk a 60,000-cluster chain          : {:>8} reads",
        m.chain
    );
    println!(
        "read 4 MiB fragmented file, one call : {:>8} reads",
        m.file_one_call
    );
    println!(
        "read 4 MiB fragmented file, 64 KiB   : {:>8} reads",
        m.file_reader
    );
    if let Some(dir) = std::env::var_os("FATKIT_FIXTURE_DIR") {
        let dir = PathBuf::from(dir);
        for name in ["fat12", "fat16", "fat32"] {
            let src = common::filesrc::FileSource::open(&dir.join(format!("{name}.img")));
            let cnt = Counting::new(src);
            let vol = Volume::open(&cnt).unwrap();
            let opened = cnt.reads.get();
            let mut n = 0u64;
            vol.walk(&mut |_| {
                n += 1;
                Ok(())
            })
            .unwrap();
            println!(
                "walk of {name}.img ({n} objects)        : {:>8} reads, {} bytes",
                cnt.reads.get() - opened,
                cnt.bytes.get()
            );
        }
    }
}

// ------------------------------------------------------------------------------------ read counts

/// The bytes of directory entries one read fetches at most (`dir::DIR_CHUNK_BYTES`), the aligned span of
/// FAT a window starts at and what a window holds (`fat::WINDOW_SPAN`, `fat::WINDOW_BYTES`): typed out here
/// so that the tests check the code against numbers and not against its own constants.
const CHUNK: u64 = 256;
const SPAN: u64 = 128;
const WINDOW: usize = 132;

#[test]
fn perf_read_counts_are_bounded() {
    let m = measure();
    // Before batching these were 69,631, 60,000, 16,383 and 16,383.
    assert!(m.list <= 8_400, "listing: {} reads", m.list);
    assert!(m.chain <= 950, "chain walk: {} reads", m.chain);
    assert!(
        m.file_one_call <= 2_050,
        "4 MiB file: {} reads",
        m.file_one_call
    );
    assert!(
        m.file_reader <= 2_100,
        "4 MiB file in steps: {} reads",
        m.file_reader
    );
}

/// Every read the source saw, as `(offset, length)`.
struct Spy<S> {
    inner: S,
    log: std::cell::RefCell<Vec<(u64, usize)>>,
}

impl<S> Spy<S> {
    const fn new(inner: S) -> Self {
        Self {
            inner,
            log: std::cell::RefCell::new(Vec::new()),
        }
    }

    fn take(&self) -> Vec<(u64, usize)> {
        std::mem::take(&mut self.log.borrow_mut())
    }
}

impl<S: ByteSource> ByteSource for Spy<S> {
    fn len(&self) -> u64 {
        self.inner.len()
    }

    fn read_at(&self, offset: u64, buf: &mut [u8]) -> Result<(), Error> {
        self.log.borrow_mut().push((offset, buf.len()));
        self.inner.read_at(offset, buf)
    }
}

fn files(img: &Img, n: u32) -> Vec<[u8; 32]> {
    (0..n).map(|i| img.short(&name_of(i), 0x20, 0, 0)).collect()
}

#[test]
fn chunks_never_read_past_the_end_of_the_root_region_or_of_a_cluster() {
    // FAT16 fixed root: 100 entries and an end marker in slot 100: thirteen chunks of 8 slots, the last of
    // which holds the marker. Nothing past slot 103 is read.
    let mut img = Img::new(K::F16, 4_100, 1);
    let mut root = files(&img, 100);
    root.push([0; 32]);
    img.put_root(&root);
    let spy = Spy::new(&img.src);
    let vol = Volume::open(&spy).unwrap();
    spy.take();
    assert_eq!(vol.read_dir(vol.root()).unwrap().count(), 100);
    let want: Vec<(u64, usize)> = (0..13)
        .map(|i| (img.root_off + i * CHUNK, CHUNK as usize))
        .collect();
    assert_eq!(spy.take(), want);

    // A root of 512 entries and no end marker: sixty-four chunks, the last ending exactly at the region's end.
    let mut img = Img::new(K::F16, 4_100, 1);
    let root = files(&img, 512);
    img.put_root(&root);
    let spy = Spy::new(&img.src);
    let vol = Volume::open(&spy).unwrap();
    spy.take();
    assert_eq!(vol.read_dir(vol.root()).unwrap().count(), 512);
    let log = spy.take();
    assert_eq!(log.len(), 64, "{log:?}");
    assert!(log.iter().all(|&(_, n)| n == CHUNK as usize));
    assert_eq!(log[63].0 + CHUNK, img.root_off + 512 * 32);

    // A root of 500 entries (32 sectors, of which the last is partly beyond the region): sixty-two whole
    // chunks and one of 4 slots, which ends at the region's end.
    let mut f = common::Fields::with_clusters(K::F16, 4_100, 1);
    f.root_ent = 500;
    let root_off = (u64::from(f.rsvd) + 2 * u64::from(f.fatsz16)) * 512;
    let mut src = f.source();
    let tmp = Img::new(K::F16, 4_100, 1);
    let bytes: Vec<u8> = files(&tmp, 500).iter().flatten().copied().collect();
    src.patch(root_off, &bytes);
    let spy = Spy::new(&src);
    let vol = Volume::open(&spy).unwrap();
    assert_eq!(vol.geometry().root_dir_bytes, 500 * 32);
    spy.take();
    assert_eq!(vol.read_dir(vol.root()).unwrap().count(), 500);
    let log = spy.take();
    assert_eq!(log.len(), 63, "{log:?}");
    assert_eq!(log[62], (root_off + 62 * CHUNK, 128));

    // A FAT32 directory in clusters 5, 9, 6, 7 (512 bytes each: two chunks): a chunk stops at the end of
    // its cluster, and the next cluster is read only when the walk gets there.
    let mut img = Img::new(K::F32, 65_600, 1);
    img.chain(&[5, 9, 6, 7]);
    let mut all = Vec::from(img.dot_entries(5, 2));
    all.extend(files(&img, 48 - 2 + 3));
    all.push([0; 32]);
    for (i, c) in [5u32, 9, 6, 7].iter().enumerate() {
        let lo = i * 16;
        let hi = (lo + 16).min(all.len());
        img.put_dir(*c, &all[lo..hi]);
    }
    let spy = Spy::new(&img.src);
    let vol = Volume::open(&spy).unwrap();
    spy.take();
    let dir = DirRef {
        cluster: 5,
        is_root: false,
    };
    assert_eq!(vol.read_dir(dir).unwrap().count(), 49);
    let log = spy.take();
    let data: Vec<(u64, usize)> = log
        .iter()
        .copied()
        .filter(|&(o, _)| o >= img.data_off)
        .collect();
    // (cluster 7 holds three entries and the end marker: its first chunk is the only one read)
    let mut want: Vec<(u64, usize)> = [5u32, 9, 6]
        .iter()
        .flat_map(|&c| [0, CHUNK].map(|k| (img.cluster_off(c) + k, CHUNK as usize)))
        .collect();
    want.push((img.cluster_off(7), CHUNK as usize));
    assert_eq!(data, want);
    // One window of the FAT served the three links.
    assert_eq!(log.len() - data.len(), 1, "{log:?}");
}

#[test]
fn the_fat_window_stops_at_the_end_of_the_fat() {
    // FAT16 with 4,606 clusters: 4,608 entries of 2 bytes fill 18 sectors exactly, so the last span ends where
    // the FAT does and the window's 4 extra bytes would belong to the next region.
    let mut img = Img::new(K::F16, 4_606, 1);
    let clusters: Vec<u32> = (4_500..=4_607).collect();
    img.chain(&clusters);
    let spy = Spy::new(&img.src);
    let vol = Volume::open(&spy).unwrap();
    spy.take();
    let g = *vol.geometry();
    assert_eq!(g.fat_bytes, 4_608 * 2, "the FAT has no slack");
    let walked: Vec<u32> = chain::Chain::new(vol.source(), &g, 4_500)
        .map(Result::unwrap)
        .collect();
    assert_eq!(walked, clusters);
    // Entries 4,500 to 4,607 lie at FAT offsets 9,000 to 9,215: the spans at 8,960 and 9,088.
    let want = vec![
        (img.fat_off + 8_960, WINDOW),
        (img.fat_off + 9_088, SPAN as usize),
    ];
    assert_eq!(spy.take(), want);
}

#[test]
fn a_fat12_chain_across_window_edges_costs_one_read_per_window() {
    // FAT12 entry n sits at n + n / 2: entry 85 is at 127 and 128, straddling the edge of the first span.
    let mut img = Img::new(K::F12, 1_500, 1);
    let clusters: Vec<u32> = (2..=900).collect();
    img.chain(&clusters);
    let spy = Spy::new(&img.src);
    let vol = Volume::open(&spy).unwrap();
    spy.take();
    let g = *vol.geometry();
    let walked: Vec<u32> = chain::Chain::new(vol.source(), &g, 2)
        .map(Result::unwrap)
        .collect();
    assert_eq!(walked, clusters);
    let log = spy.take();
    // Entries 2 to 899 lie at FAT offsets 3 to 1348: eleven spans.
    let want: Vec<(u64, usize)> = (0..11).map(|i| (img.fat_off + i * SPAN, WINDOW)).collect();
    assert_eq!(log, want);
    // The same walk, entry by entry: every straddling entry decodes the same.
    let one: Vec<u32> = RefChain::new(vol.source(), &g, 2)
        .map(Result::unwrap)
        .collect();
    assert_eq!(walked, one);
}

#[test]
fn a_failing_source_gives_the_same_entries_and_the_same_error_as_one_read_per_slot() {
    let mut img = Img::new(K::F16, 4_100, 1);
    let mut root = files(&img, 200);
    root.push([0; 32]);
    img.put_root(&root);
    let mem = dense(&img);
    // Fail at slots inside, at the first and at the last of a chunk (8 slots), in the first and in a later
    // one; and cut the source short at slot 70.
    for fail_slot in [0u64, 7, 8, 31, 32, 37, 63, 64, 199] {
        for delta in [0u64, 31] {
            let src = Damaged {
                inner: &mem,
                fail_at: img.root_off + fail_slot * 32 + delta,
                fail_len: 1,
                cut: u64::MAX,
            };
            let vol = Volume::open(&src).unwrap();
            let got: Vec<_> = vol.read_dir(vol.root()).unwrap().collect();
            assert_eq!(
                got,
                ref_list(&vol, vol.root()),
                "fail at slot {fail_slot}+{delta}"
            );
            assert_eq!(got.len() as u64, fail_slot + 1);
            assert!(got[..got.len() - 1].iter().all(Result::is_ok));
            assert_eq!(got.last().unwrap().as_ref().err(), Some(&Error::Source));
        }
    }
    // The cost of a failing chunk is bounded: four chunk reads (slots 0 to 31), the failed chunk read (slots
    // 32 to 39), then one read for each of the slots 32 to 37.
    let damaged = Damaged {
        inner: &mem,
        fail_at: img.root_off + 37 * 32,
        fail_len: 1,
        cut: u64::MAX,
    };
    let spy = Spy::new(&damaged);
    let vol = Volume::open(&spy).unwrap();
    spy.take();
    assert_eq!(vol.read_dir(vol.root()).unwrap().count(), 38);
    assert_eq!(spy.take().len(), 4 + 1 + 6);
    // and at the last slot of the failed chunk's range: slots 56 to 63 are read one by one
    let damaged = Damaged {
        inner: &mem,
        fail_at: img.root_off + 63 * 32,
        fail_len: 1,
        cut: u64::MAX,
    };
    let spy = Spy::new(&damaged);
    let vol = Volume::open(&spy).unwrap();
    spy.take();
    assert_eq!(vol.read_dir(vol.root()).unwrap().count(), 64);
    assert_eq!(spy.take().len(), 7 + 1 + 8);
    let src = Damaged {
        inner: &mem,
        fail_at: 0,
        fail_len: 0,
        cut: img.root_off + 70 * 32,
    };
    let vol = Volume::open(&src).unwrap();
    let got: Vec<_> = vol.read_dir(vol.root()).unwrap().collect();
    assert_eq!(got, ref_list(&vol, vol.root()));
    assert_eq!(got.len(), 71);
    assert_eq!(got[70], Err(Error::Truncated));

    // A chain whose FAT entry 100 cannot be read: clusters 2 to 100 are yielded, then the source error.
    let mut img = Img::new(K::F16, 4_100, 1);
    let clusters: Vec<u32> = (2..=300).collect();
    img.chain(&clusters);
    let mem = dense(&img);
    let src = Damaged {
        inner: &mem,
        fail_at: img.fat_off + 200,
        fail_len: 2,
        cut: u64::MAX,
    };
    let vol = Volume::open(&src).unwrap();
    let g = *vol.geometry();
    let got: Vec<_> = chain::Chain::new(vol.source(), &g, 2).collect();
    assert_eq!(got.len(), 100);
    assert!(got[..99].iter().all(Result::is_ok));
    assert_eq!(got[99], Err(Error::Source));
    assert_eq!(got, RefChain::new(vol.source(), &g, 2).collect::<Vec<_>>());
}

#[test]
fn a_failed_bulk_read_leaves_no_stale_window_or_chunk_behind() {
    // FAT: the chain 2, 400, 5, 6. The span holding entry 400 cannot be read in bulk (the entries can be read
    // one by one), and the failed read leaves garbage in the buffer. Entry 5 is in the span read before it.
    let mut img = Img::new(K::F16, 4_100, 1);
    img.chain(&[2, 400, 5, 6]);
    let mem = dense(&img);
    let src = NoBig {
        inner: &mem,
        lo: img.fat_off + 600,
        hi: img.fat_off + 1028,
        max: 2,
    };
    let vol = Volume::open(&src).unwrap();
    let g = *vol.geometry();
    let got: Vec<_> = chain::Chain::new(vol.source(), &g, 2).collect();
    assert_eq!(got, [Ok(2), Ok(400), Ok(5), Ok(6)]);

    // A directory in clusters 5, 9, 10, 9, ...: the second chunk of cluster 9 and the whole of cluster 10 cannot
    // be read in bulk. The chain comes back to cluster 9, whose first chunk was the last one held before the
    // failed reads.
    let mut img = Img::new(K::F16, 4_100, 1);
    img.chain(&[5, 9, 10]);
    img.set_fat(10, 9);
    for (i, c) in [5u32, 9, 10].iter().enumerate() {
        let f: Vec<[u8; 32]> = (0..16)
            .map(|k| img.short(&name_of(i as u32 * 16 + k), 0x20, 0, k))
            .collect();
        img.put_dir(*c, &f);
    }
    let mem = dense(&img);
    let src = NoBig {
        inner: &mem,
        lo: img.cluster_off(9) + CHUNK,
        hi: img.cluster_off(10) + 512,
        max: 32,
    };
    let vol = Volume::open(&src).unwrap();
    let dir = DirRef {
        cluster: 5,
        is_root: false,
    };
    let got = list_new(&vol, dir);
    assert_eq!(got, ref_list(&vol, dir));
    assert!(got.len() >= 64, "{}", got.len());
}

#[test]
fn a_fat12_entry_whose_second_byte_fails_fails_alone() {
    // Byte 512 of the FAT is the second byte of entry 341 (at 511) and the first of entry 342's word.
    let mut img = Img::new(K::F12, 1_500, 1);
    let clusters: Vec<u32> = (330..=360).collect();
    img.chain(&clusters);
    let mem = dense(&img);
    let src = Damaged {
        inner: &mem,
        fail_at: img.fat_off + 512,
        fail_len: 1,
        cut: u64::MAX,
    };
    let vol = Volume::open(&src).unwrap();
    let g = *vol.geometry();
    let got: Vec<_> = chain::Chain::new(vol.source(), &g, 330).collect();
    let want: Vec<_> = RefChain::new(vol.source(), &g, 330).collect();
    assert_eq!(got, want);
    // entries 330 to 340 are readable, the one for 341 is not: 330 to 341 are yielded, then the error
    assert_eq!(got.len(), 13);
    assert_eq!(got[12], Err(Error::Source));
}

#[test]
fn a_file_read_over_contiguous_clusters_is_one_request_and_keeps_the_order_of_errors() {
    let mut img = Img::new(K::F16, 4_100, 1);
    let clusters: Vec<u32> = (10..50).collect();
    img.chain(&clusters);
    for &c in &clusters {
        img.put_cluster(c, &vec![c as u8; 512]);
    }
    let short = img.short(b"RUN     BIN", 0x20, 10, 40 * 512);
    img.put_root(&[short]);
    let spy = Spy::new(&img.src);
    let vol = Volume::open(&spy).unwrap();
    let e = vol.resolve("run.bin").unwrap().unwrap();
    spy.take();
    let mut buf = vec![0u8; 40 * 512];
    assert_eq!(vol.read_file(&e, 100, &mut buf), Ok(40 * 512 - 100));
    let log = spy.take();
    let data: Vec<_> = log.iter().filter(|&&(o, _)| o >= img.data_off).collect();
    assert_eq!(data, [&(img.cluster_off(10) + 100, 40 * 512 - 100)]);
    assert_eq!(buf[0], 10);
    assert_eq!(buf[40 * 512 - 101], 49);

    // Chain 10, 11, 12 and then a free entry. A buffer for four clusters: with cluster 11 unreadable the
    // error is the source's (its data comes first); with every cluster readable it is the chain's.
    let mut img = Img::new(K::F16, 4_100, 1);
    img.chain(&[10, 11, 12]);
    img.set_fat(12, 0);
    let short = img.short(b"BROKEN  BIN", 0x20, 10, 4 * 512);
    img.put_root(&[short]);
    let mem = dense(&img);
    for fail_at in [
        None,
        Some(img.cluster_off(11) + 7),
        Some(img.cluster_off(12)),
    ] {
        let src = Damaged {
            inner: &mem,
            fail_at: fail_at.unwrap_or(0),
            fail_len: u64::from(fail_at.is_some()),
            cut: u64::MAX,
        };
        let vol = Volume::open(&src).unwrap();
        let e = vol.resolve("broken.bin").unwrap().unwrap();
        let (mut one, mut two) = (vec![0u8; 4 * 512], vec![0u8; 4 * 512]);
        let got = vol.read_file(&e, 0, &mut one);
        assert_eq!(got, ref_read(&vol, &e, 0, &mut two), "{fail_at:?}");
        assert!(got.is_err());
        let mut r = vol.file_reader(&e).unwrap();
        assert_eq!(r.read(&mut one), got);
        assert_eq!(r.position(), 0);
    }
    // 1.5 clusters: the chain's own error is out of reach of the read
    let src = Damaged {
        inner: &mem,
        fail_at: 0,
        fail_len: 0,
        cut: u64::MAX,
    };
    let vol = Volume::open(&src).unwrap();
    let e = vol.resolve("broken.bin").unwrap().unwrap();
    let mut b = vec![0u8; 1024 + 100];
    assert_eq!(vol.read_file(&e, 0, &mut b), Ok(1024 + 100));
    // Exactly the three clusters the chain has: the broken link after them is not asked for
    let mut b = vec![0u8; 3 * 512];
    assert_eq!(vol.read_file(&e, 0, &mut b), Ok(3 * 512));
}

#[test]
fn a_file_run_that_cannot_be_read_in_one_request_is_read_cluster_by_cluster() {
    let mut img = Img::new(K::F16, 4_100, 1);
    let clusters: Vec<u32> = (10..20).collect();
    img.chain(&clusters);
    for &c in &clusters {
        img.put_cluster(c, &vec![c as u8; 512]);
    }
    let short = img.short(b"RUN     BIN", 0x20, 10, 10 * 512);
    img.put_root(&[short]);
    let mem = dense(&img);
    // A source that serves no request longer than one cluster, which is all the reader used to ask for.
    let src = NoBig {
        inner: &mem,
        lo: 0,
        hi: u64::MAX,
        max: 512,
    };
    let vol = Volume::open(&src).unwrap();
    let e = vol.resolve("run.bin").unwrap().unwrap();
    for offset in [0u64, 100] {
        let (mut one, mut two) = (vec![0u8; 10 * 512], vec![0u8; 10 * 512]);
        let got = vol.read_file(&e, offset, &mut one);
        assert_eq!(got, Ok(10 * 512 - offset as usize));
        assert_eq!(got, ref_read(&vol, &e, offset, &mut two));
        assert_eq!(one, two);
    }
    // Cluster 11 is bad and the source ends inside cluster 13: the error is that of the first of the two, not
    // of the whole run.
    let src = Damaged {
        inner: &mem,
        fail_at: img.cluster_off(11) + 7,
        fail_len: 1,
        cut: img.cluster_off(13),
    };
    let vol = Volume::open(&src).unwrap();
    let e = vol.resolve("run.bin").unwrap().unwrap();
    let (mut one, mut two) = (vec![0u8; 10 * 512], vec![0u8; 10 * 512]);
    let got = vol.read_file(&e, 0, &mut one);
    assert_eq!(got, Err(Error::Source));
    assert_eq!(got, ref_read(&vol, &e, 0, &mut two));
}

// ------------------------------------------------------------------------------------ differential

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }

    fn chance(&mut self, n: u64, of: u64) -> bool {
        self.below(of) < n
    }
}

/// A volume with directories of several fragmented clusters, long names and fragmented files, and where
/// everything was written.
struct Base {
    k: K,
    mem: Vec<u8>,
    fat_off: u64,
    data_off: u64,
    root_off: u64,
    count: u32,
    used: Vec<u32>,
    slots: Vec<u64>,
}

struct Builder {
    spc: usize,
    img: Img,
    rng: Rng,
    cursor: u32,
    used: Vec<u32>,
    slots: Vec<u64>,
    names: u32,
}

impl Builder {
    fn alloc(&mut self, n: usize) -> Vec<u32> {
        let mut out = Vec::new();
        while out.len() < n {
            self.cursor += self.rng.below(3) as u32;
            let run = (self.rng.below(7) as usize + 1).min(n - out.len());
            for _ in 0..run {
                out.push(self.cursor);
                self.cursor += 1;
            }
        }
        self.used.extend(&out);
        out
    }

    fn file(&mut self) -> Vec<[u8; 32]> {
        let n = self.names;
        self.names += 1;
        let short_name = name_of(n);
        let clusters = (self.rng.below(14) as usize).div_ceil(self.spc);
        let (first, size) = if clusters == 0 {
            (0, 0)
        } else {
            let cl = self.alloc(clusters);
            self.img.chain(&cl);
            for &c in &cl {
                let bytes: Vec<u8> = (0..512 * self.spc).map(|_| self.rng.next() as u8).collect();
                self.img.put_cluster(c, &bytes);
            }
            let size = (clusters as u64 - 1) * 512 * self.spc as u64
                + 1
                + self.rng.below(512 * self.spc as u64);
            (cl[0], size as u32)
        };
        let mut out = Vec::new();
        if n % 2 == 0 {
            out.extend(common::img::lfn_entries(
                &format!("a long file name, number {n}.txt"),
                &short_name,
            ));
        }
        out.push(self.img.short(&short_name, 0x20, first, size));
        out
    }

    /// Write a directory (its clusters are `own`, or the fixed root) and return its first cluster.
    fn dir(&mut self, parent: u32, files: usize, subs: usize, depth: usize) -> u32 {
        let mut entries: Vec<[u8; 32]> = Vec::new();
        for _ in 0..files {
            let f = self.file();
            entries.extend(f);
        }
        let slots_needed = 2 + entries.len() + subs + 1;
        let own = self.alloc(slots_needed.div_ceil(16 * self.spc));
        self.img.chain(&own);
        let me = own[0];
        let mut all: Vec<[u8; 32]> = Vec::from(self.img.dot_entries(me, parent));
        all.extend(entries);
        for _ in 0..subs {
            let child = if depth < 2 {
                let files = 3 + self.rng.below(30) as usize;
                self.dir(me, files, 0, depth + 1)
            } else {
                0
            };
            let n = self.names;
            self.names += 1;
            let mut nm = name_of(n);
            nm[8..].copy_from_slice(b"   ");
            all.push(self.img.short(&nm, 0x10, child, 0));
        }
        self.write(&own, &all);
        me
    }

    fn write(&mut self, own: &[u32], all: &[[u8; 32]]) {
        for (i, &c) in own.iter().enumerate() {
            let per = 16 * self.spc;
            let chunk = &all[(i * per).min(all.len())..((i + 1) * per).min(all.len())];
            self.img.put_dir(c, chunk);
            for s in 0..per as u64 {
                self.slots.push(self.img.cluster_off(c) + s * 32);
            }
        }
    }
}

fn base(k: K, spc: u8, seed: u64) -> Base {
    let count = match (k, spc) {
        (K::F12, 1) => 4_000,
        (K::F12, _) => 3_000,
        (K::F16, 1) => 8_000,
        (K::F16, _) => 4_100,
        (K::F32, _) => 65_600,
    };
    let mut b = Builder {
        spc: usize::from(spc),
        img: Img::new(k, count, spc),
        rng: Rng(seed),
        cursor: if k == K::F32 { 3 } else { 2 },
        used: Vec::new(),
        slots: Vec::new(),
        names: 0,
    };
    let mut root: Vec<[u8; 32]> = Vec::new();
    for _ in 0..24 {
        let f = b.file();
        root.extend(f);
    }
    for i in 0..4 {
        let child = b.dir(0, 20 + 15 * i, 2, 0);
        let mut nm = *b"DIR00      ";
        nm[4] = b'0' + i as u8;
        root.push(b.img.short(&nm, 0x10, child, 0));
    }
    if k == K::F32 {
        let extra = root.len().div_ceil(16 * b.spc);
        let own: Vec<u32> = std::iter::once(2).chain(b.alloc(extra - 1)).collect();
        b.img.chain(&own);
        b.write(&own, &root);
    } else {
        b.img.put_root(&root);
        for s in 0..512 {
            b.slots.push(b.img.root_off + s * 32);
        }
    }
    let d = dense(&b.img);
    Base {
        k,
        mem: d.0,
        fat_off: b.img.fat_off,
        data_off: b.img.data_off,
        root_off: b.img.root_off,
        count,
        used: b.used,
        slots: b.slots,
    }
}

fn put_fat(v: &mut [u8], k: K, fat_off: u64, n: u32, val: u32) {
    let n = u64::from(n);
    match k {
        K::F16 => {
            let o = (fat_off + n * 2) as usize;
            v[o..o + 2].copy_from_slice(&(val as u16).to_le_bytes());
        }
        K::F32 => {
            let o = (fat_off + n * 4) as usize;
            v[o..o + 4].copy_from_slice(&val.to_le_bytes());
        }
        K::F12 => {
            let o = (fat_off + n + n / 2) as usize;
            let old = u16::from_le_bytes([v[o], v[o + 1]]);
            let new = if n & 1 == 1 {
                (old & 0x000F) | ((val as u16) << 4)
            } else {
                (old & 0xF000) | (val as u16 & 0x0FFF)
            };
            v[o..o + 2].copy_from_slice(&new.to_le_bytes());
        }
    }
}

/// Damage a copy of the base volume, at random.
fn damage(base: &Base, rng: &mut Rng, mem: &mut [u8]) {
    for _ in 0..rng.below(7) {
        match rng.below(4) {
            0 | 1 => {
                let c = base.used[rng.below(base.used.len() as u64) as usize];
                let (bad, eoc) = match base.k {
                    K::F12 => (0x0FF7, 0x0FFF),
                    K::F16 => (0xFFF7, 0xFFFF),
                    K::F32 => (0x0FFF_FFF7, 0x0FFF_FFFF),
                };
                let val = match rng.below(7) {
                    0 => 0,
                    1 => 1,
                    2 => bad,
                    3 => eoc,
                    4 => base.used[rng.below(base.used.len() as u64) as usize],
                    5 => 2 + rng.below(u64::from(base.count) + 4) as u32,
                    _ => rng.next() as u32 & eoc,
                };
                put_fat(mem, base.k, base.fat_off, c, val);
            }
            2 => {
                let off = base.slots[rng.below(base.slots.len() as u64) as usize] as usize;
                match rng.below(6) {
                    0 => mem[off..off + 32].fill(0),
                    1 => mem[off] = 0xE5,
                    2 => {
                        for b in &mut mem[off..off + 32] {
                            *b = rng.next() as u8;
                        }
                    }
                    3 => {
                        let from = base.slots[rng.below(base.slots.len() as u64) as usize] as usize;
                        mem.copy_within(from..from + 32, off);
                    }
                    4 => {
                        mem[off + 11] = 0x0F;
                        mem[off] = rng.below(0x50) as u8;
                    }
                    _ => {
                        // point the entry at a random cluster, as a directory
                        let c = base.used[rng.below(base.used.len() as u64) as usize] as u16;
                        mem[off + 11] = 0x10;
                        mem[off + 26..off + 28].copy_from_slice(&c.to_le_bytes());
                    }
                }
            }
            _ => {
                let off =
                    base.data_off as usize + rng.below(mem.len() as u64 - base.data_off) as usize;
                mem[off] ^= 1 << rng.below(8);
            }
        }
    }
}

fn list_new<S: ByteSource>(vol: &Volume<S>, dir: DirRef) -> Vec<Result<Entry, Error>> {
    match vol.read_dir(dir) {
        Err(e) => vec![Err(e)],
        Ok(it) => it.collect(),
    }
}

/// New code and reference over the same source, over every directory reachable, every file's chain and
/// random reads of every file.
fn compare<S: ByteSource>(vol: &Volume<S>, rng: &mut Rng, label: &str) {
    let g = *vol.geometry();
    let mut dirs = vec![vol.root()];
    let mut seen = std::collections::BTreeSet::new();
    let mut files = Vec::new();
    let mut listed = 0;
    while let Some(d) = dirs.pop() {
        listed += 1;
        if listed > 40 {
            break;
        }
        let got = list_new(vol, d);
        assert_eq!(got, ref_list(vol, d), "{label}: directory {d:?}");
        for e in got.iter().flatten() {
            if e.is_directory() {
                if let Ok(r) = e.dir_ref() {
                    if seen.insert(r.cluster) {
                        dirs.push(r);
                    }
                }
            } else if e.class() == fatkit::dirent::ShortClass::File {
                files.push(e.clone());
            }
        }
    }
    let limit = g.cluster_count as usize + 3;
    for e in files.iter().take(25) {
        let new: Vec<_> = chain::Chain::new(vol.source(), &g, e.first_cluster)
            .take(limit)
            .collect();
        let old: Vec<_> = RefChain::new(vol.source(), &g, e.first_cluster)
            .take(limit)
            .collect();
        assert_eq!(new, old, "{label}: chain of {e:?}");
        let size = u64::from(e.size());
        for _ in 0..4 {
            let off = rng.below(size + 20);
            let len = 1 + rng.below(3000) as usize;
            let (mut one, mut two) = (vec![0u8; len], vec![0u8; len]);
            let a = vol.read_file(e, off, &mut one);
            let b = ref_read(vol, e, off, &mut two);
            assert_eq!(a, b, "{label}: read {len} at {off} of {e:?}");
            if let Ok(n) = a {
                assert_eq!(one[..n], two[..n], "{label}: bytes {len} at {off}");
            }
        }
        let mut r = vol.file_reader(e).unwrap();
        let mut pos = 0u64;
        for _ in 0..10 {
            if rng.chance(1, 4) {
                pos = rng.below(size + 20);
                r.seek(pos);
            }
            let len = 1 + rng.below(1700) as usize;
            let (mut one, mut two) = (vec![0u8; len], vec![0u8; len]);
            let a = r.read(&mut one);
            let b = ref_read(vol, e, pos, &mut two);
            assert_eq!(a, b, "{label}: reader {len} at {pos} of {e:?}");
            if let Ok(n) = a {
                assert_eq!(one[..n], two[..n]);
                pos += n as u64;
            }
            assert_eq!(r.position(), pos, "{label}");
        }
    }
}

#[test]
fn random_damaged_volumes_read_exactly_as_one_read_per_entry_does() {
    let iters: u64 = std::env::var("FATKIT_DIFF_ITERS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(120);
    for (k, spc, share, seed) in [
        (K::F12, 1, 1, 11),
        (K::F12, 4, 1, 12),
        (K::F16, 1, 1, 22),
        (K::F16, 4, 1, 23),
        (K::F32, 1, 4, 33),
    ] {
        let b = base(k, spc, seed);
        let mut rng = Rng(0x9E37_79B9_7F4A_7C15 ^ seed);
        let n = iters / share;
        let mut opened = 0;
        for i in 0..n {
            let mut mem = Dense(b.mem.clone());
            damage(&b, &mut rng, &mut mem.0);
            let failing = rng.chance(2, 5);
            let cut = if rng.chance(1, 6) {
                b.data_off + rng.below(mem.0.len() as u64 - b.data_off)
            } else {
                u64::MAX
            };
            let pick = |rng: &mut Rng| match rng.below(3) {
                0 => b.slots[rng.below(b.slots.len() as u64) as usize] + rng.below(32),
                1 => b.fat_off + rng.below(u64::from(b.count) * 2),
                _ => b.root_off + rng.below(2048),
            };
            let src = Damaged {
                inner: &mem,
                fail_at: if failing { pick(&mut rng) } else { 0 },
                fail_len: if failing { 1 + rng.below(40) } else { 0 },
                cut,
            };
            let Ok(vol) = Volume::open(&src) else {
                continue;
            };
            opened += 1;
            compare(&vol, &mut rng, &format!("{k:?} x{spc} iteration {i}"));
        }
        assert!(
            opened * 2 > n,
            "{k:?} x{spc}: only {opened} of {n} volumes opened"
        );
    }
}

#[test]
fn undamaged_volumes_read_the_same_with_fewer_reads() {
    for (k, spc, seed) in [
        (K::F12, 1, 11),
        (K::F12, 4, 12),
        (K::F16, 1, 22),
        (K::F16, 4, 23),
        (K::F32, 1, 33),
    ] {
        let b = base(k, spc, seed);
        let mem = Dense(b.mem.clone());
        let list = |reference: bool| {
            let cnt = Counting::new(&mem);
            let vol = Volume::open(&cnt).unwrap();
            let opened = cnt.reads.get();
            let mut out = Vec::new();
            let mut dirs = vec![vol.root()];
            while let Some(d) = dirs.pop() {
                let got = if reference {
                    ref_list(&vol, d)
                } else {
                    list_new(&vol, d)
                };
                for e in got.iter().flatten() {
                    if e.is_directory() {
                        dirs.push(e.dir_ref().unwrap());
                    }
                }
                out.push(got);
            }
            (out, cnt.reads.get() - opened)
        };
        let (new, new_reads) = list(false);
        let (old, old_reads) = list(true);
        assert_eq!(new, old, "{k:?} x{spc}");
        let bad: Vec<_> = new.iter().flatten().filter(|r| r.is_err()).collect();
        assert!(bad.is_empty(), "{k:?} x{spc}: {bad:?}");
        assert!(
            new_reads * 4 < old_reads,
            "{k:?} x{spc}: {new_reads} reads against {old_reads}"
        );
        println!("{k:?} x{spc}: listing the whole tree took {old_reads} reads, now {new_reads}");
    }
}

#[test]
fn a_walk_of_the_deepest_tree_fits_in_a_small_stack() {
    // The walk recurses once per level (at most MAX_DEPTH), and each level holds an iterator with its chunk and
    // FAT window. A thread of 1 MiB, what a Windows main thread has, must be enough in a debug build (the
    // walk needed between 512 and 640 KiB before the buffers, and needs between 640 and 768 now).
    let kib: usize = std::env::var("FATKIT_STACK_KIB")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(1024);
    let depth = 120u32;
    let mut img = Img::new(K::F16, 4_100, 1);
    for level in 0..depth {
        let me = 3 + level;
        let parent = if level == 0 { 0 } else { me - 1 };
        let mut entries = Vec::from(img.dot_entries(me, parent));
        if level + 1 < depth {
            entries.push(img.short(b"DOWN       ", 0x10, me + 1, 0));
        }
        img.chain(&[me]);
        img.put_dir(me, &entries);
    }
    let first = img.short(b"DOWN       ", 0x10, 3, 0);
    img.put_root(&[first]);
    let mem = dense(&img);
    let seen = std::thread::Builder::new()
        .stack_size(kib << 10)
        .spawn(move || {
            let vol = Volume::open(&mem).unwrap();
            let mut seen = 0u32;
            vol.walk(&mut |_| {
                seen += 1;
                Ok(())
            })
            .unwrap();
            seen
        })
        .unwrap()
        .join()
        .unwrap();
    assert_eq!(seen, depth);
}
