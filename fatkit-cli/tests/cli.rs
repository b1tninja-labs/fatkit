//! Runs the built `fatkit-cli` binary on a tiny hand-built FAT12 volume (written here from the field table of
//! `docs/sources.md` S2, S5, S13, S20) and on bad input. The binary is exercised as a user would run it.

use std::path::PathBuf;
use std::process::{Command, Output};

/// 100 sectors of 512 bytes: boot, FAT, FAT, root (16 entries), then data from cluster 2. One file, `HELLO.TXT`,
/// holding `hello`, in cluster 2.
fn tiny_volume() -> Vec<u8> {
    let mut v = vec![0u8; 100 * 512];
    v[0] = 0xEB;
    v[2] = 0x90;
    v[11..13].copy_from_slice(&512u16.to_le_bytes());
    v[13] = 1; // sectors per cluster
    v[14..16].copy_from_slice(&1u16.to_le_bytes()); // reserved sectors
    v[16] = 2; // FATs
    v[17..19].copy_from_slice(&16u16.to_le_bytes()); // root entries
    v[19..21].copy_from_slice(&100u16.to_le_bytes()); // total sectors
    v[21] = 0xF8; // media
    v[22..24].copy_from_slice(&1u16.to_le_bytes()); // sectors per FAT
    v[38] = 0x29;
    v[39..43].copy_from_slice(&0x1234_5678u32.to_le_bytes());
    v[43..54].copy_from_slice(b"TINY       ");
    v[54..62].copy_from_slice(b"FAT12   ");
    v[510] = 0x55;
    v[511] = 0xAA;
    for fat in [512, 1024] {
        v[fat..fat + 3].copy_from_slice(&[0xF8, 0xFF, 0xFF]); // entries 0 and 1
        v[fat + 3] = 0xFF; // entry 2 (even): low 12 bits are the end of chain
        v[fat + 4] = 0x0F;
    }
    let root = 3 * 512;
    v[root..root + 11].copy_from_slice(b"HELLO   TXT");
    v[root + 11] = 0x20;
    v[root + 26..root + 28].copy_from_slice(&2u16.to_le_bytes());
    v[root + 28..root + 32].copy_from_slice(&5u32.to_le_bytes());
    v[4 * 512..4 * 512 + 5].copy_from_slice(b"hello");
    v
}

fn image() -> PathBuf {
    let path = std::env::temp_dir().join(format!("fatkit-cli-test-{}.img", std::process::id()));
    std::fs::write(&path, tiny_volume()).unwrap();
    path
}

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_fatkit-cli"))
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn info_ls_and_cat_work_on_a_small_volume() {
    let img = image();
    let path = img.to_str().unwrap();

    let out = run(&["info", path]);
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{text}");
    assert!(
        text.contains("Fat12") && text.contains("12345678") && text.contains("TINY"),
        "{text}"
    );

    let out = run(&["ls", path]);
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{text}");
    assert!(text.contains("HELLO.TXT") && text.contains(" 5 "), "{text}");
    assert!(
        text.starts_with("- "),
        "a file line starts with a dash: {text}"
    );

    let out = run(&["cat", path, "hello.txt"]);
    assert!(out.status.success());
    assert_eq!(out.stdout, b"hello");

    // a window that starts inside a larger file: the volume placed after 1,000 bytes of other data
    let mut padded = vec![0xEEu8; 1000];
    padded.extend(tiny_volume());
    std::fs::write(&img, padded).unwrap();
    let out = run(&["--offset", "1000", "cat", path, "/HELLO.TXT"]);
    assert_eq!(out.stdout, b"hello");
    std::fs::remove_file(&img).unwrap();
}

#[test]
fn bad_input_fails_with_a_message_and_status_1() {
    let img = image();
    let path = img.to_str().unwrap();
    for args in [
        vec![],
        vec!["ls"],
        vec!["frobnicate", path],
        vec!["cat", path],
        vec!["cat", path, "missing.txt"],
        vec!["ls", path, "missing"],
        vec!["info", "no-such-file.img"],
        vec!["--offset", "x", "info", path],
        vec!["--offset", "999999999", "info", path],
        vec!["--length", "999999999", "info", path],
    ] {
        let out = run(&args);
        assert_eq!(out.status.code(), Some(1), "{args:?}");
        assert!(!out.stderr.is_empty(), "{args:?}");
        assert!(out.stdout.is_empty(), "{args:?}");
    }
    // the window must lie inside the image, and says so
    for (flag, value) in [("--offset", "999999999"), ("--length", "999999999")] {
        let out = run(&[flag, value, "info", path]);
        assert_eq!(out.status.code(), Some(1), "{flag}");
        assert!(
            String::from_utf8_lossy(&out.stderr).contains("past the end"),
            "{flag}"
        );
    }
    // a file that is not a FAT volume
    std::fs::write(&img, vec![0u8; 4096]).unwrap();
    let out = run(&["info", path]);
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr).contains("not a FAT volume"));
    std::fs::remove_file(&img).unwrap();
}
