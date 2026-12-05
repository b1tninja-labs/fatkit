//! Stubs for the `fat.hostile.*` rows of ROADMAP.md. Each is `#[ignore]`d with a reason that names its row id; fill
//! them in when the row is built, never delete them. The FAT specification is not in the corpus, so no layout is written here.
#![allow(clippy::cast_possible_truncation)]

/// Every `.rs` file under `src/`, as (name, text).
fn sources() -> Vec<(String, String)> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut out = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "rs") {
            out.push((
                path.file_name().unwrap().to_string_lossy().into_owned(),
                std::fs::read_to_string(&path).unwrap(),
            ));
        }
    }
    assert_ne!(out.len(), 0, "no source files found");
    out
}

mod common;
use common::img::{Img, lfn_entries};
use common::{K, Sparse};
use fatkit::volume::Volume;

/// A volume with a long-named file, a subdirectory holding a file, and a two-cluster file.
fn tree(k: K) -> Img {
    let count = match k {
        K::F12 => 200,
        K::F16 => 5000,
        K::F32 => 65525,
    };
    let mut img = Img::new(k, count, 1);
    let short = b"LONGNA~1TXT";
    let mut root = lfn_entries("a rather long file name.txt", short);
    root.push(img.short(short, 0x20, 5, 600));
    root.push(img.short(b"SUB        ", 0x10, 4, 0));
    img.put_root(&root);
    img.chain(&[4]);
    img.chain(&[5, 6]);
    img.put_cluster(5, &[0xAB; 512]);
    img.put_cluster(6, &[0xCD; 88]);
    let mut sub = img.dot_entries(4, 0).to_vec();
    sub.push(img.short(b"INNER   TXT", 0x20, 7, 3));
    img.put_dir(4, &sub);
    img.chain(&[7]);
    img.put_cluster(7, b"abc");
    img
}

/// Open, walk, resolve and read: whatever the image holds. Returns whether the volume opened.
fn exercise(src: &Sparse) -> bool {
    let Ok(vol) = Volume::open(src) else {
        return false;
    };
    let _ = vol.fsinfo();
    let _ = vol.walk_with_budget(20_000, &mut |w| {
        if !w.entry.is_directory() {
            let mut b = [0u8; 700];
            let _ = vol.read_file(w.entry, 0, &mut b);
            let _ = vol.file_report(w.entry);
        }
        let _ = w.entry.modified();
        Ok(())
    });
    let _ = vol.resolve("sub/inner.txt");
    let _ = vol.resolve("a rather long file name.txt");
    true
}

#[test]
fn alloc_crafted_fields_error_without_allocating() {
    // Every size, count and offset field of the boot sector at 0, 1, a power of two, the maximum
    // of its width and just under it, on a FAT16 and a FAT32 volume with a small tree. Nothing may
    // panic or hang; the volume opens or is refused. (Allocation is bounded structurally: no
    // buffer is sized from the image, see `core_has_no_io_and_no_unsafe` and the caps in ROADMAP.)
    let fields: [(u64, usize); 14] = [
        (11, 2),
        (13, 1),
        (14, 2),
        (16, 1),
        (17, 2),
        (19, 2),
        (22, 2),
        (32, 4),
        (36, 4),
        (40, 2),
        (42, 2),
        (44, 4),
        (48, 2),
        (50, 2),
    ];
    let mut opened = 0;
    for k in [K::F16, K::F32] {
        for (off, width) in fields {
            let max = if width == 4 {
                u64::from(u32::MAX)
            } else {
                (1u64 << (8 * width)) - 1
            };
            for v in [0, 1, 2, 0x7F, 0x80, 0x1000, max / 2, max - 1, max] {
                let mut img = tree(k);
                img.src.patch(off, &v.to_le_bytes()[..width]);
                opened += usize::from(exercise(&img.src));
            }
        }
    }
    assert!(
        opened > 0,
        "some crafted volumes must still open, or the sweep proves nothing"
    );
    // directory entries with the largest cluster and size values
    for (cluster, size) in [
        (0xFFFF_FFFFu32, 0xFFFF_FFFFu32),
        (0x0FFF_FFFF, 1),
        (2, 0xFFFF_FFFF),
        (1, 1),
        (0, 5),
    ] {
        let mut img = tree(K::F32);
        let e = img.short(b"EVIL    BIN", 0x20, cluster, size);
        let d = img.short(b"EVILDIR    ", 0x10, cluster, 0);
        img.put_root(&[e, d]);
        assert!(exercise(&img.src));
    }
}

#[test]
fn truncate_truncation_and_bitflip_sweep_never_panics() {
    for k in [K::F12, K::F16, K::F32] {
        let base = tree(k);
        let len = base.src.len;
        // truncation at, one before and one after each structure boundary
        let bounds = [
            0,
            1,
            11,
            36,
            90,
            510,
            511,
            512,
            513,
            base.fat_off,
            base.root_off,
            base.data_off,
            base.cluster_off(3),
            len - 1,
        ];
        for b in bounds {
            for cut in [b.saturating_sub(1), b, b + 1] {
                let mut img = tree(k);
                img.src.len = cut.min(len);
                exercise(&img.src);
            }
        }
        // every byte of the boot sector, the start of the FAT, the root and the subdirectory,
        // set to 0x00, 0x80 and 0xFF
        let regions = [
            (0u64, 512u64),
            (base.fat_off, 64),
            (base.root_off, 160),
            (base.cluster_off(3), 160),
        ];
        for (start, n) in regions {
            for i in 0..n {
                for v in [0x00u8, 0x80, 0xFF] {
                    let mut img = tree(k);
                    img.src.patch(start + i, &[v]);
                    exercise(&img.src);
                }
            }
        }
    }
}

#[test]
fn noio_core_has_no_io_and_no_unsafe() {
    // Needles are assembled so that this file does not contain them either.
    let needles: Vec<String> = vec![
        ["std", "::", "fs"].concat(),
        ["std", "::", "net"].concat(),
        ["std", "::", "io"].concat(),
        ["std", "::", "time"].concat(),
        ["std", "::", "env"].concat(),
        ["std", "::", "process"].concat(),
        ["System", "Time"].concat(),
        ["Inst", "ant"].concat(),
        ["get", "random"].concat(),
        ["rand", "::"].concat(),
        ["unsa", "fe"].concat(),
    ];
    for (file, text) in sources() {
        for needle in &needles {
            assert!(
                !text.contains(needle.as_str()),
                "{file} contains `{needle}`: the core does no I/O, clock or randomness and has no unsafe code (fat.hostile.noio)"
            );
        }
    }
}
