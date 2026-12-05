//! Runs the built `fatkit-cli` binary as a user would, on a small FAT12 volume written here from the field tables
//! of `docs/sources.md` (S2, S5, S13, S20, S24, S26) and on bad input. Nothing from a real image is used.

#![allow(clippy::cast_possible_truncation)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const BPS: usize = 512;

fn set_fat12(v: &mut [u8], n: usize, val: u16) {
    for fat in [BPS, 2 * BPS] {
        let off = fat + n + n / 2;
        let old = u16::from_le_bytes([v[off], v[off + 1]]);
        let new = if n % 2 == 1 {
            (old & 0x000F) | (val << 4)
        } else {
            (old & 0xF000) | (val & 0x0FFF)
        };
        v[off..off + 2].copy_from_slice(&new.to_le_bytes());
    }
}

fn short(name: &[u8; 11], attr: u8, cluster: u16, size: u32) -> [u8; 32] {
    let mut e = [0u8; 32];
    e[..11].copy_from_slice(name);
    e[11] = attr;
    e[22..24].copy_from_slice(&0x6000u16.to_le_bytes()); // 12:00:00
    e[24..26].copy_from_slice(&0x5A21u16.to_le_bytes()); // 2025-01-01
    e[26..28].copy_from_slice(&cluster.to_le_bytes());
    e[28..32].copy_from_slice(&size.to_le_bytes());
    e
}

/// Long-name entries for a name of at most 13 units, S24 and S26.
fn long_entry(name: &str, short: &[u8; 11]) -> [u8; 32] {
    let mut units: Vec<u16> = name.encode_utf16().collect();
    assert!(units.len() <= 13);
    if units.len() < 13 {
        units.push(0);
    }
    units.resize(13, 0xFFFF);
    let mut sum = 0u8;
    for b in short {
        sum = (if sum & 1 == 1 { 0x80u8 } else { 0u8 })
            .wrapping_add(sum >> 1)
            .wrapping_add(*b);
    }
    let mut e = [0u8; 32];
    e[0] = 0x41;
    e[11] = 0x0F;
    e[13] = sum;
    for (i, u) in units.iter().enumerate() {
        let off = match i {
            0..=4 => 1 + 2 * i,
            5..=10 => 14 + 2 * (i - 5),
            _ => 28 + 2 * (i - 11),
        };
        e[off..off + 2].copy_from_slice(&u.to_le_bytes());
    }
    e
}

/// 100 sectors: boot, FAT, FAT, root (16 entries), data from cluster 2.
/// Root: `HELLO.TXT` (cluster 2, `hello`), `CON.TXT` (cluster 5, `device`), directory `SUB` (cluster 3).
/// `SUB`: `.`, `..`, `long name.txt` (cluster 4, `inner file!`), long name over a short alias `ALONGN~1.TXT`.
fn tiny_volume() -> Vec<u8> {
    let mut v = vec![0u8; 100 * BPS];
    v[0] = 0xEB;
    v[2] = 0x90;
    v[11..13].copy_from_slice(&512u16.to_le_bytes());
    v[13] = 1;
    v[14..16].copy_from_slice(&1u16.to_le_bytes());
    v[16] = 2;
    v[17..19].copy_from_slice(&16u16.to_le_bytes());
    v[19..21].copy_from_slice(&100u16.to_le_bytes());
    v[21] = 0xF8;
    v[22..24].copy_from_slice(&1u16.to_le_bytes());
    v[38] = 0x29;
    v[39..43].copy_from_slice(&0x1234_5678u32.to_le_bytes());
    v[43..54].copy_from_slice(b"TINY       ");
    v[54..62].copy_from_slice(b"FAT12   ");
    v[510] = 0x55;
    v[511] = 0xAA;
    for fat in [BPS, 2 * BPS] {
        v[fat..fat + 3].copy_from_slice(&[0xF8, 0xFF, 0xFF]);
    }
    for n in 2..=5 {
        set_fat12(&mut v, n, 0xFFF);
    }
    let root = 3 * BPS;
    let entries = [
        short(b"HELLO   TXT", 0x20, 2, 5),
        short(b"CON     TXT", 0x20, 5, 6),
        short(b"SUB        ", 0x10, 3, 0),
        short(b"TINY       ", 0x08, 0, 0), // the volume label entry
    ];
    for (i, e) in entries.iter().enumerate() {
        v[root + 32 * i..root + 32 * (i + 1)].copy_from_slice(e);
    }
    let sub = 5 * BPS; // cluster 3
    let alias = b"ALONGN~1TXT";
    let ents: Vec<[u8; 32]> = vec![
        short(b".          ", 0x10, 3, 0),
        short(b"..         ", 0x10, 0, 0),
        long_entry("long name.txt", alias), // exactly 13 units: no terminator, no padding (S27)
        short(alias, 0x20, 4, 11),
    ];
    for (i, e) in ents.iter().enumerate() {
        v[sub + 32 * i..sub + 32 * (i + 1)].copy_from_slice(e);
    }
    v[4 * BPS..4 * BPS + 5].copy_from_slice(b"hello");
    v[6 * BPS..6 * BPS + 11].copy_from_slice(b"inner file!");
    v[7 * BPS..7 * BPS + 6].copy_from_slice(b"device");
    v
}

struct Img(PathBuf);

impl Img {
    fn new(tag: &str) -> Self {
        let path =
            std::env::temp_dir().join(format!("fatkit-cli-{}-{tag}.img", std::process::id()));
        std::fs::write(&path, tiny_volume()).unwrap();
        Self(path)
    }

    fn path(&self) -> &str {
        self.0.to_str().unwrap()
    }
}

impl Drop for Img {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_fatkit-cli"))
        .args(args)
        .output()
        .unwrap()
}

fn text(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn scratch(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("fatkit-cli-out-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

#[test]
fn info_and_ls_show_the_volume_and_long_names() {
    let img = Img::new("ls");
    let out = run(&["info", img.path()]);
    assert!(out.status.success());
    let t = text(&out);
    assert!(
        t.contains("Fat12") && t.contains("12345678") && t.contains("TINY"),
        "{t}"
    );
    let j = text(&run(&["info", "--json", img.path()]));
    assert!(
        j.contains("\"type\": \"Fat12\"") && j.contains("\"serial\": \"12345678\""),
        "{j}"
    );

    let t = text(&run(&["ls", img.path()]));
    assert!(
        t.contains("HELLO.TXT") && t.contains("CON.TXT") && t.contains("SUB"),
        "{t}"
    );
    assert!(
        !t.contains("TINY") && t.lines().count() == 3,
        "the label is not a file: {t}"
    );
    assert!(
        t.lines().any(|l| l.starts_with("d ") && l.contains("SUB")),
        "{t}"
    );
    assert!(
        t.lines().any(|l| l.starts_with("- ")
            && l.contains("HELLO.TXT")
            && l.contains("2025-01-01 12:00:00")),
        "{t}"
    );

    // the long name is shown, with its short alias beside it
    let t = text(&run(&["ls", img.path(), "/sub"]));
    assert!(
        t.contains("long name.txt") && t.contains("[ALONGN~1.TXT]"),
        "{t}"
    );
    assert!(
        !t.contains(". ") || !t.lines().any(|l| l.ends_with(" .")),
        "`.` and `..` are not listed: {t}"
    );

    let j = text(&run(&["ls", "--json", img.path(), "sub"]));
    assert!(j.starts_with('[') && j.trim_end().ends_with(']'), "{j}");
    assert!(
        j.contains("\"name\": \"long name.txt\"") && j.contains("\"short_name\": \"ALONGN~1.TXT\""),
        "{j}"
    );
    assert!(
        j.contains("\"has_long_name\": true")
            && j.contains("\"type\": \"file\"")
            && j.contains("\"size\": 11"),
        "{j}"
    );

    let t = text(&run(&["ls", "-r", img.path()]));
    assert!(t.contains("SUB/long name.txt"), "{t}");
    let j = text(&run(&["ls", "-r", "--json", img.path()]));
    assert!(j.contains("\"path\": \"SUB/long name.txt\""), "{j}");
}

#[test]
fn stat_reports_everything_the_volume_records() {
    let img = Img::new("stat");
    let t = text(&run(&["stat", img.path(), "sub/LONG name.TXT"]));
    for want in [
        "long name.txt",
        "ALONGN~1.TXT",
        "long name       yes",
        "size            11",
        "first cluster   4",
        "2025-01-01T12:00:00",
        "chain clusters  1",
    ] {
        assert!(t.contains(want), "missing {want:?} in {t}");
    }
    let j = text(&run(&["stat", "--json", img.path(), "hello.txt"]));
    assert!(
        j.contains("\"size\": 5")
            && j.contains("\"chain_clusters\": 1")
            && j.contains("\"size_exceeds_chain\": false"),
        "{j}"
    );
    assert!(
        j.trim_end().ends_with('}') && j.matches('{').count() == 1,
        "{j}"
    );
    let t = text(&run(&["stat", img.path(), "sub"]));
    assert!(t.contains("directory"), "{t}");
    assert!(text(&run(&["stat", img.path(), "/"])).contains("root"));
}

#[test]
fn cat_writes_the_file_and_respects_the_cap() {
    let img = Img::new("cat");
    let out = run(&["cat", img.path(), "hello.txt"]);
    assert!(out.status.success());
    assert_eq!(out.stdout, b"hello");
    assert_eq!(
        run(&["cat", img.path(), "sub/LONG NAME.TXT"]).stdout,
        b"inner file!"
    );
    // the cap is checked before a byte is written, and can be raised explicitly
    let out = run(&["cat", "--max-bytes", "4", img.path(), "hello.txt"]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(out.stdout.len(), 0);
    assert!(String::from_utf8_lossy(&out.stderr).contains("--max-bytes"));
    assert_eq!(
        run(&["cat", "--max-bytes", "5", img.path(), "hello.txt"]).stdout,
        b"hello"
    );
    assert_eq!(
        run(&["cat", "--max-bytes", "1K", img.path(), "hello.txt"]).stdout,
        b"hello"
    );
    // a directory is not a file
    assert_eq!(run(&["cat", img.path(), "sub"]).status.code(), Some(1));
}

#[test]
fn extract_copies_files_and_trees_without_overwriting() {
    let img = Img::new("extract");
    let dir = scratch("tree");
    let out = run(&["extract", img.path(), "/", dir.to_str().unwrap()]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(std::fs::read(dir.join("HELLO.TXT")).unwrap(), b"hello");
    assert_eq!(
        std::fs::read(dir.join("SUB").join("long name.txt")).unwrap(),
        b"inner file!"
    );
    // a device name on the volume becomes an ordinary file here
    assert_eq!(std::fs::read(dir.join("_CON.TXT")).unwrap(), b"device");
    // extracting again onto the same place is refused, and nothing is touched
    let again = run(&["extract", img.path(), "/", dir.to_str().unwrap()]);
    assert_eq!(again.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&again.stderr).contains("never overwrites"));
    std::fs::remove_dir_all(&dir).unwrap();

    // one file, and a subdirectory
    let file = scratch("file");
    assert!(
        run(&["extract", img.path(), "hello.txt", file.to_str().unwrap()])
            .status
            .success()
    );
    assert_eq!(std::fs::read(&file).unwrap(), b"hello");
    std::fs::remove_file(&file).unwrap();
    let sub = scratch("sub");
    assert!(
        run(&["extract", img.path(), "sub", sub.to_str().unwrap()])
            .status
            .success()
    );
    assert_eq!(
        std::fs::read(sub.join("long name.txt")).unwrap(),
        b"inner file!"
    );
    std::fs::remove_dir_all(&sub).unwrap();
}

#[test]
fn extract_checks_the_cap_before_writing_anything() {
    let img = Img::new("cap");
    let dir = scratch("capped");
    // the whole volume holds 5 + 6 + 11 = 22 bytes of files
    let out = run(&[
        "extract",
        "--max-bytes",
        "21",
        img.path(),
        "/",
        dir.to_str().unwrap(),
    ]);
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr).contains("--max-bytes"));
    assert!(
        !Path::new(&dir).exists(),
        "nothing may be created when the cap refuses"
    );
    let out = run(&[
        "extract",
        "--max-bytes",
        "22",
        img.path(),
        "/",
        dir.to_str().unwrap(),
    ]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    std::fs::remove_dir_all(&dir).unwrap();
    let file = scratch("capfile");
    let out = run(&[
        "extract",
        "--max-bytes",
        "4",
        img.path(),
        "hello.txt",
        file.to_str().unwrap(),
    ]);
    assert_eq!(out.status.code(), Some(1));
    assert!(!file.exists());
}

#[test]
fn a_window_inside_a_larger_file_works() {
    let img = Img::new("window");
    let mut padded = vec![0xEEu8; 1000];
    padded.extend(tiny_volume());
    std::fs::write(&img.0, padded).unwrap();
    let out = run(&["--offset", "1000", "cat", img.path(), "/HELLO.TXT"]);
    assert_eq!(out.stdout, b"hello");
    let out = run(&["--offset", "1K", "--length", "20K", "info", img.path()]);
    assert_eq!(out.status.code(), Some(1)); // 1000 is not 1024: the window starts in the wrong place
}

#[test]
fn bad_input_fails_with_a_message_and_status_1() {
    let img = Img::new("bad");
    let path = img.path();
    for args in [
        vec![],
        vec!["ls"],
        vec!["frobnicate", path],
        vec!["cat", path],
        vec!["stat", path],
        vec!["extract", path, "hello.txt"],
        vec!["cat", path, "missing.txt"],
        vec!["ls", path, "missing"],
        vec!["ls", path, "hello.txt"],
        vec!["stat", path, "missing"],
        vec!["info", "no-such-file.img"],
        vec!["--offset", "x", "info", path],
        vec!["--bogus", "info", path],
        vec![
            "--max-bytes",
            "99999999999999999999",
            "cat",
            path,
            "hello.txt",
        ],
        vec!["cat", path, "sub/../hello.txt"],
    ] {
        let out = run(&args);
        assert_eq!(out.status.code(), Some(1), "{args:?}");
        assert!(!out.stderr.is_empty(), "{args:?}");
        assert!(out.stdout.is_empty(), "{args:?}");
    }
    for (flag, value) in [("--offset", "999999999"), ("--length", "999999999")] {
        let out = run(&[flag, value, "info", path]);
        assert_eq!(out.status.code(), Some(1), "{flag}");
        assert!(
            String::from_utf8_lossy(&out.stderr).contains("past the end"),
            "{flag}"
        );
    }
    std::fs::write(&img.0, vec![0u8; 4096]).unwrap();
    let out = run(&["info", path]);
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr).contains("not a FAT volume"));
}

/// Env-gated: extracts the dosfstools-made volumes of `tools/make_fixtures.ps1` (`FATKIT_FIXTURE_DIR`) and compares
/// every file with the generator's content and the manifest.
#[test]
fn extract_reproduces_volumes_made_by_dosfstools() {
    let Some(dir) = std::env::var_os("FATKIT_FIXTURE_DIR") else {
        return;
    };
    let dir = PathBuf::from(dir);
    for name in ["fat12", "fat16", "fat32"] {
        let manifest = std::fs::read_to_string(dir.join(format!("{name}.manifest"))).unwrap();
        let out = scratch(&format!("fx-{name}"));
        let image = dir.join(format!("{name}.img"));
        let r = run(&[
            "extract",
            "--max-bytes",
            "100M",
            image.to_str().unwrap(),
            "/",
            out.to_str().unwrap(),
        ]);
        assert!(
            r.status.success(),
            "{name}: {}",
            String::from_utf8_lossy(&r.stderr)
        );
        let mut files = 0;
        for line in manifest.lines() {
            let f: Vec<&str> = line.split('\t').collect();
            let path = out.join(f[1]);
            if f[0] == "D" {
                assert!(path.is_dir(), "{name}: {}", f[1]);
            } else {
                let (size, seed): (usize, usize) = (f[2].parse().unwrap(), f[3].parse().unwrap());
                let got = std::fs::read(&path).unwrap_or_else(|e| panic!("{name}: {}: {e}", f[1]));
                let want: Vec<u8> = (0..size).map(|i| (i * 7 + seed + i / 251) as u8).collect();
                assert!(got == want, "{name}: {} content", f[1]);
                files += 1;
            }
        }
        eprintln!("{name}: {files} files extracted and compared");
        std::fs::remove_dir_all(&out).unwrap();
    }
}

/// Two names that become the same name after cleaning must not overwrite one another.
#[test]
fn extract_refuses_names_that_collide_after_cleaning() {
    let mut v = tiny_volume();
    let root = 3 * BPS;
    // replace the three root entries with long names `a:b.txt` and `a_b.txt` (two short aliases, one file each)
    for b in &mut v[root..root + 6 * 32] {
        *b = 0;
    }
    let entries = [
        long_entry("a:b.txt", b"A_B~1   TXT"),
        short(b"A_B~1   TXT", 0x20, 2, 5),
        long_entry("a_b.txt", b"A_B~2   TXT"),
        short(b"A_B~2   TXT", 0x20, 5, 6),
    ];
    for (i, e) in entries.iter().enumerate() {
        v[root + 32 * i..root + 32 * (i + 1)].copy_from_slice(e);
    }
    let img = std::env::temp_dir().join(format!("fatkit-cli-{}-collide.img", std::process::id()));
    std::fs::write(&img, v).unwrap();
    let dir = scratch("collide");
    let out = run(&["extract", img.to_str().unwrap(), "/", dir.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr).contains("already exists"));
    // the first file is what was written, whole, and not replaced by the second
    assert_eq!(std::fs::read(dir.join("a_b.txt")).unwrap(), b"hello");
    std::fs::remove_dir_all(&dir).unwrap();
    std::fs::remove_file(&img).unwrap();
}

/// Whatever the volume holds, the tool exits 0 or 1: never a panic (101) and never a signal.
#[test]
fn hostile_volumes_never_make_the_tool_panic() {
    let base = tiny_volume();
    let regions: [(usize, usize); 3] = [(0, 64), (BPS, BPS + 16), (3 * BPS, 3 * BPS + 224)];
    let mut n = 0u32;
    for (lo, hi) in regions {
        for at in lo..hi {
            for v in [0x00u8, 0xFF] {
                let mut bytes = base.clone();
                bytes[at] = v;
                let img = std::env::temp_dir()
                    .join(format!("fatkit-cli-{}-hostile.img", std::process::id()));
                std::fs::write(&img, &bytes).unwrap();
                let p = img.to_str().unwrap();
                let out = run(&["ls", "-r", "--json", p]);
                assert!(
                    matches!(out.status.code(), Some(0 | 1)),
                    "byte {at} = {v:#x}: {:?}",
                    out.status
                );
                n += 1;
                if n % 5 == 0 {
                    let dest = scratch("hostile");
                    let out = run(&["extract", p, "/", dest.to_str().unwrap()]);
                    assert!(
                        matches!(out.status.code(), Some(0 | 1)),
                        "extract byte {at} = {v:#x}"
                    );
                    let _ = std::fs::remove_dir_all(&dest);
                }
                std::fs::remove_file(&img).unwrap();
            }
        }
    }
}

#[test]
#[ignore = "fat.cli.image: open, blocked: reading a partition out of a VHDX needs vhdkit and diskkit, which are separate repositories (path dependencies would break a clone of this one)"]
fn image_open_a_partition_of_a_vhdx() {}
