//! Stubs for the `fat.root.*` rows of ROADMAP.md. Each is `#[ignore]`d with a reason that names its row id; fill
//! them in when the row is built, never delete them. The FAT specification is not in the corpus, so no layout is written here.
#![allow(clippy::cast_possible_truncation)]

mod common;
use common::K;
use common::img::Img;
use fatkit::Error;
use fatkit::volume::Volume;

#[test]
fn fixed_root_region_fat16() {
    let mut img = Img::new(K::F16, 5000, 1);
    // exactly BPB_RootEntCnt (512) entries, all non-empty: none may be read past the region (S19)
    let entries: Vec<[u8; 32]> = (0..512)
        .map(|i| {
            let name = format!("F{i:07}TXT");
            img.short(name.as_bytes().try_into().unwrap(), 0x20, 0, 0)
        })
        .collect();
    img.put_root(&entries);
    // an entry just after the region must not appear
    let past = img.short(b"PAST       ", 0x20, 0, 0);
    let off = img.root_off + 512 * 32;
    img.src.patch(off, &past);
    let vol = Volume::open(img.src).unwrap();
    let g = vol.geometry();
    assert_eq!(g.root_dir_offset, img.root_off);
    let names: Vec<String> = vol
        .read_dir(vol.root())
        .unwrap()
        .map(|e| e.unwrap().name())
        .collect();
    assert_eq!(names.len(), 512);
    assert_eq!(names[0], "F0000000.TXT");
    assert_eq!(names[511], "F0000511.TXT");
    // the root has no `.` and `..`: an entry named `.` at slot 0 of the root is an ordinary entry (S19)
    let mut img = Img::new(K::F16, 5000, 1);
    let dot = img.short(b".          ", 0x10, 5, 0);
    img.put_root(&[dot]);
    let vol = Volume::open(img.src).unwrap();
    assert_eq!(vol.read_dir(vol.root()).unwrap().count(), 1);
}

#[test]
fn chain_root_fat32() {
    let mut img = Img::new(K::F32, 65525, 1);
    img.chain(&[2, 9]); // the root directory spans two clusters, 16 entries each
    let first: Vec<[u8; 32]> = (0..16)
        .map(|i| {
            img.short(
                format!("A{i:010}").as_bytes().try_into().unwrap(),
                0x20,
                0,
                0,
            )
        })
        .collect();
    let second: Vec<[u8; 32]> = (0..4)
        .map(|i| {
            img.short(
                format!("B{i:010}").as_bytes().try_into().unwrap(),
                0x20,
                0,
                0,
            )
        })
        .collect();
    img.put_root(&first);
    img.put_dir(9, &second);
    let vol = Volume::open(img.src).unwrap();
    assert_eq!(vol.geometry().root_cluster, 2);
    let n: Vec<String> = vol
        .read_dir(vol.root())
        .unwrap()
        .map(|e| e.unwrap().name())
        .collect();
    assert_eq!(n.len(), 20);
    assert_eq!(n[16], "B0000000.000");
}

#[test]
fn root_cluster_out_of_range_refused() {
    let mut img = Img::new(K::F32, 65525, 1);
    img.f.root_clus = 65527; // count + 2: not a data cluster
    let src = img.f.source();
    assert!(matches!(Volume::open(src), Err(Error::Invalid(_))));
    // a root cluster whose chain is broken (free FAT entry mid-chain) is corrupt when read
    let mut img = Img::new(K::F32, 65525, 1);
    img.set_fat(2, 7);
    img.set_fat(7, 0); // free in the middle of the root chain
    let first: Vec<[u8; 32]> = (0..16)
        .map(|i| {
            img.short(
                format!("A{i:010}").as_bytes().try_into().unwrap(),
                0x20,
                0,
                0,
            )
        })
        .collect();
    img.put_root(&first);
    img.put_dir(7, &first);
    let vol = Volume::open(img.src).unwrap();
    let items: Vec<_> = vol.read_dir(vol.root()).unwrap().collect();
    assert_eq!(items.len(), 33);
    assert!(items[..32].iter().all(Result::is_ok));
    assert!(matches!(items[32], Err(Error::Corrupt(_))));
}
