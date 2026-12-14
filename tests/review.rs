//! Regression tests for defects found in review. Facts are `docs/sources.md`.
#![allow(clippy::cast_possible_truncation)]

mod common;
use common::img::Img;
use common::{K, Sparse};
use fatkit::volume::Volume;
use fatkit::{ByteSource, Error};
use std::cell::Cell;

/// A flat copy of a built image, counting the reads made of it.
struct Counting {
    bytes: Vec<u8>,
    reads: Cell<u64>,
}

impl Counting {
    fn new(image: &Sparse) -> Self {
        let mut bytes = vec![0; usize::try_from(image.len).unwrap()];
        image.read_at(0, &mut bytes).unwrap();
        Self {
            bytes,
            reads: Cell::new(0),
        }
    }
}

impl ByteSource for Counting {
    fn len(&self) -> u64 {
        self.bytes.len() as u64
    }

    fn read_at(&self, offset: u64, buf: &mut [u8]) -> Result<(), Error> {
        self.reads.set(self.reads.get() + 1);
        self.bytes.as_slice().read_at(offset, buf)
    }
}

/// S34: the text gives no rule for cross-linked directories. A root whose 512 entries all name one
/// big directory of deleted entries yields nothing to the entry budget, yet cost 8 million reads of a
/// 2 MiB volume. The directory slots a walk reads are bounded by what the volume can hold.
#[test]
fn walk_of_cross_linked_directories_reads_no_more_than_the_volume_holds() {
    let mut img = Img::new(K::F16, 4100, 1);
    let clusters: Vec<u32> = (2..1002).collect();
    img.chain(&clusters);
    for &c in &clusters {
        img.put_cluster(c, &[0xE5; 512]);
    }
    let root: Vec<[u8; 32]> = (0..512)
        .map(|i| {
            let name: [u8; 11] = format!("D{i:07}   ").as_bytes().try_into().unwrap();
            img.short(&name, 0x10, 2, 0)
        })
        .collect();
    img.put_root(&root);
    let vol = Volume::open(Counting::new(&img.src)).unwrap();
    let got = vol.walk(&mut |_| Ok(()));
    assert!(matches!(got, Err(Error::Corrupt(_))), "{got:?}");
    // 4100 clusters of 16 slots and 512 root slots, plus the FAT reads of the chain.
    let reads = vol.source().reads.get();
    assert!(reads < 200_000, "{reads} reads");
}
