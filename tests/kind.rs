//! Stubs for the `fat.kind.*` rows of ROADMAP.md. Each is `#[ignore]`d with a reason that names its row id; fill
//! them in when the row is built, never delete them. The FAT specification is not in the corpus, so no layout is written here.

mod common;
use common::{Fields, K};
use fatkit::{Error, Kind, bpb};

#[test]
fn boundary_cluster_counts_pick_each_kind() {
    // S11: < 4085 is FAT12, < 65525 is FAT16, otherwise FAT32. Volumes are built per the
    // BPB shape of their kind (FAT32 has a 32-bit FAT size and no root directory).
    let cases = [
        (K::F12, 1, Kind::Fat12),
        (K::F12, 4084, Kind::Fat12),
        (K::F16, 4085, Kind::Fat16),
        (K::F16, 65524, Kind::Fat16),
        (K::F32, 65525, Kind::Fat32),
        (K::F32, 1_000_000, Kind::Fat32),
    ];
    for (k, count, want) in cases {
        let f = Fields::with_clusters(k, count, 1);
        let g = bpb::parse(&f.source()).unwrap().geometry;
        assert_eq!(g.kind, want, "{count}");
        assert_eq!(g.cluster_count, count);
    }
}

#[test]
fn type_string_lying_does_not_change_kind() {
    for (label, k, count, want) in [
        (*b"FAT12   ", K::F16, 5000, Kind::Fat16),
        (*b"FAT16   ", K::F12, 4084, Kind::Fat12),
        (*b"FAT32   ", K::F12, 100, Kind::Fat12),
    ] {
        let mut f = Fields::with_clusters(k, count, 1);
        f.fs_type = label;
        assert_eq!(bpb::parse(&f.source()).unwrap().geometry.kind, want);
    }
    // a FAT16-shaped BPB whose cluster count says FAT32 contradicts itself (S4) and is refused
    let mut f = Fields::with_clusters(K::F16, 65524, 1);
    f.tot32 = 70000 * 2; // more clusters than FAT16 can have
    f.tot16 = 0;
    f.fatsz16 = 600;
    assert!(matches!(bpb::parse(&f.source()), Err(Error::Invalid(_))));
}

#[test]
fn overflowing_geometry_refused() {
    let mut f = Fields::with_clusters(K::F32, 70000, 1);
    f.fatsz32 = u32::MAX;
    assert!(matches!(bpb::parse(&f.source()), Err(Error::Invalid(_))));
    let mut f = Fields::with_clusters(K::F16, 5000, 1);
    f.rsvd = u16::MAX;
    f.nfats = u8::MAX;
    f.fatsz16 = u16::MAX;
    f.root_ent = u16::MAX;
    assert!(matches!(bpb::parse(&f.source()), Err(Error::Invalid(_))));
    // a total-sector count of u32::MAX with 128 sectors per cluster is a valid count; the
    // source is far too short, so the volume is refused rather than allocated
    let mut f = Fields::with_clusters(K::F32, 70000, 128);
    f.tot32 = u32::MAX;
    f.fatsz32 = 1;
    assert!(bpb::parse(&f.source()).is_err());
}
