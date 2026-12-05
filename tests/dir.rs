//! Tests of the `fat.dir.entry` and `fat.dir.name` rows of ROADMAP.md (S20, S21, S22, S30), plus the
//! still-ignored stubs of `fat.dir.walk`, which another change fills in.

use fatkit::dirent::{
    ATTR_ARCHIVE, ATTR_DIRECTORY, ATTR_HIDDEN, ATTR_LONG_NAME, ATTR_READ_ONLY, ATTR_SYSTEM,
    ATTR_VOLUME_ID, DirEntry, ShortClass, ShortEntry,
};
use fatkit::name::ShortName;
use fatkit::{Error, Kind};

fn raw_entry(name: &[u8; 11], attr: u8) -> [u8; 32] {
    let mut e = [0u8; 32];
    e[..11].copy_from_slice(name);
    e[11] = attr;
    e
}

fn short(buf: &[u8]) -> ShortEntry {
    match DirEntry::parse(buf).unwrap() {
        DirEntry::Short(s) => s,
        other => panic!("expected a short entry, got {other:?}"),
    }
}

#[test]
fn entry_end_marker_stops_the_walk() {
    let mut e = raw_entry(b"FOO     BAR", ATTR_ARCHIVE);
    e[0] = 0x00;
    assert_eq!(DirEntry::parse(&e), Ok(DirEntry::End));
    // End wins over any attribute, even a long-name one.
    let mut l = [0u8; 32];
    l[11] = ATTR_LONG_NAME;
    assert_eq!(DirEntry::parse(&l), Ok(DirEntry::End));
    // A buffer shorter than an entry is an error, not a panic.
    assert_eq!(DirEntry::parse(&e[..31]), Err(Error::Truncated));
    assert_eq!(DirEntry::parse(&[]), Err(Error::Truncated));
}

#[test]
fn entry_deleted_entry_skipped() {
    let mut e = raw_entry(b"FOO     BAR", ATTR_ARCHIVE);
    e[0] = 0xE5;
    assert_eq!(DirEntry::parse(&e), Ok(DirEntry::Free));
    // A deleted long part is Free, not a long part (S30: first byte not 0xE5).
    let mut l = raw_entry(&[0; 11], ATTR_LONG_NAME);
    l[0] = 0xE5;
    assert_eq!(DirEntry::parse(&l), Ok(DirEntry::Free));
}

#[test]
fn entry_escaped_first_byte() {
    let e = raw_entry(b"\x05AB     TXT", 0);
    let s = short(&e);
    assert_eq!(s.name[0], 0xE5);
    assert_eq!(s.raw_name[0], 0x05);
    assert_eq!(&s.name[1..], &s.raw_name[1..]);
    // An ordinary first byte is untouched.
    assert_eq!(short(&raw_entry(b"ABC     TXT", 0)).name[0], b'A');
    // The joined name carries the mapped byte.
    assert_eq!(ShortName::from_raw(&s.raw_name).as_bytes()[0], 0xE5);
}

#[test]
fn entry_attribute_bits() {
    let pairs = [
        (ATTR_READ_ONLY, 0),
        (ATTR_HIDDEN, 1),
        (ATTR_SYSTEM, 2),
        (ATTR_VOLUME_ID, 3),
        (ATTR_DIRECTORY, 4),
        (ATTR_ARCHIVE, 5),
    ];
    for (bit, idx) in pairs {
        let s = short(&raw_entry(b"X          ", bit));
        let flags = [
            s.is_read_only(),
            s.is_hidden(),
            s.is_system(),
            s.has_volume_id_bit(),
            s.has_directory_bit(),
            s.is_archive(),
        ];
        for (i, f) in flags.iter().enumerate() {
            assert_eq!(*f, i == idx, "attr {bit:#04x} flag {i}");
        }
    }
    assert_eq!(ATTR_LONG_NAME, 0x0F);
    // Classification per S30.
    let class = |a| short(&raw_entry(b"X          ", a)).class();
    assert_eq!(class(0), ShortClass::File);
    assert_eq!(class(ATTR_ARCHIVE), ShortClass::File);
    assert_eq!(class(ATTR_DIRECTORY), ShortClass::Directory);
    assert_eq!(class(ATTR_VOLUME_ID), ShortClass::VolumeLabel);
    assert_eq!(class(ATTR_DIRECTORY | ATTR_VOLUME_ID), ShortClass::Invalid);
    assert!(short(&raw_entry(b"X          ", ATTR_VOLUME_ID)).is_volume_label());
    assert!(short(&raw_entry(b"X          ", 0x18)).is_invalid());
    // Reserved top bits and NTRes are never an error and do not make a long part.
    let mut e = raw_entry(b"X          ", 0xC0 | ATTR_ARCHIVE);
    e[12] = 0xFF;
    assert_eq!(short(&e).class(), ShortClass::File);
    // Exactly the long-name combination, under the mask, is a long part; one bit short is a short entry.
    assert!(matches!(
        DirEntry::parse(&raw_entry(b"\x01          ", 0x0F)),
        Ok(DirEntry::Long(_))
    ));
    assert!(matches!(
        DirEntry::parse(&raw_entry(b"\x01          ", 0xCF)),
        Ok(DirEntry::Long(_))
    ));
    assert!(matches!(
        DirEntry::parse(&raw_entry(b"\x01          ", 0x07)),
        Ok(DirEntry::Short(_))
    ));
    assert!(matches!(
        DirEntry::parse(&raw_entry(b"\x01          ", 0x2F)),
        Ok(DirEntry::Short(_))
    ));
    // A directory entry's size is not used (S22).
    let mut d = raw_entry(b"SUB        ", ATTR_DIRECTORY);
    d[28..32].copy_from_slice(&1234u32.to_le_bytes());
    assert_eq!(short(&d).size_bytes(), 0);
    assert_eq!(short(&d).size, 1234);
}

#[test]
fn entry_first_cluster_halves() {
    let mut e = raw_entry(b"FILE       ", ATTR_ARCHIVE);
    e[20..22].copy_from_slice(&0x0001u16.to_le_bytes());
    e[26..28].copy_from_slice(&0x0002u16.to_le_bytes());
    e[28..32].copy_from_slice(&0xDEAD_BEEFu32.to_le_bytes());
    let s = short(&e);
    assert_eq!(s.first_cluster(Kind::Fat32), 0x0001_0002);
    assert_eq!(s.first_cluster(Kind::Fat16), 2);
    assert_eq!(s.first_cluster(Kind::Fat12), 2);
    assert!(s.high_word_set_on_fat12_16(Kind::Fat16));
    assert!(s.high_word_set_on_fat12_16(Kind::Fat12));
    assert!(!s.high_word_set_on_fat12_16(Kind::Fat32));
    assert_eq!(s.size, 0xDEAD_BEEF);
    // Field offsets: each of the remaining words lands where S20 puts it.
    let mut f = raw_entry(b"FILE       ", 0);
    f[13] = 7;
    f[14..16].copy_from_slice(&0x1111u16.to_le_bytes());
    f[16..18].copy_from_slice(&0x2222u16.to_le_bytes());
    f[18..20].copy_from_slice(&0x3333u16.to_le_bytes());
    f[22..24].copy_from_slice(&0x4444u16.to_le_bytes());
    f[24..26].copy_from_slice(&0x5555u16.to_le_bytes());
    let s = short(&f);
    assert_eq!(
        (
            s.crt_time_tenth,
            s.crt_time,
            s.crt_date,
            s.acc_date,
            s.wrt_time,
            s.wrt_date
        ),
        (7, 0x1111, 0x2222, 0x3333, 0x4444, 0x5555)
    );
    assert!(!short(&raw_entry(b"FILE       ", 0)).high_word_set_on_fat12_16(Kind::Fat16));
}

#[test]
fn name_join_with_and_without_extension() {
    let n = |raw: &[u8; 11]| ShortName::from_raw(raw);
    assert_eq!(n(b"FOO     BAR").as_bytes(), b"FOO.BAR");
    assert_eq!(n(b"FOO        ").as_bytes(), b"FOO");
    assert_eq!(n(b"PICKLE  A  ").as_bytes(), b"PICKLE.A");
    assert_eq!(n(b"PRETTYBGBIG").as_bytes(), b"PRETTYBG.BIG");
    assert_eq!(n(b"A B     C D").as_bytes(), b"A B.C D");
    assert_eq!(n(b"FOO     BAR").to_vec(), b"FOO.BAR".to_vec());
    assert_eq!(n(b"PRETTYBGBIG").as_bytes().len(), 12);
    assert!(!n(b"FOO     BAR").has_illegal_bytes());
    // Non-ASCII OEM bytes are kept as bytes and become '_' in the ASCII view.
    let o = n(b"CAF\x82    TXT");
    assert_eq!(o.as_bytes(), b"CAF\x82.TXT");
    assert_eq!(o.to_ascii_lossy(), "CAF_.TXT");
    assert!(!o.has_illegal_bytes());
}

#[test]
fn name_dot_entries_only_first_two() {
    // The predicates recognise exactly the two names of S22; which entries of a directory may be them is the
    // walk's policy (fat.dir.walk).
    let dot = raw_entry(b".          ", ATTR_DIRECTORY);
    let dotdot = raw_entry(b"..         ", ATTR_DIRECTORY);
    assert!(short(&dot).is_dot() && !short(&dot).is_dotdot());
    assert!(short(&dotdot).is_dotdot() && !short(&dotdot).is_dot());
    assert!(!short(&raw_entry(b"...        ", ATTR_DIRECTORY)).is_dot());
    assert!(!short(&raw_entry(b"...        ", ATTR_DIRECTORY)).is_dotdot());
    assert!(!short(&raw_entry(b".A         ", ATTR_DIRECTORY)).is_dot());
    assert!(!short(&raw_entry(b".         X", ATTR_DIRECTORY)).is_dot());
    assert!(!short(&raw_entry(b"..        X", ATTR_DIRECTORY)).is_dotdot());
    assert!(!short(&raw_entry(b"FOO        ", 0)).is_dot());
    // The dot names join to themselves and are not reported as illegal; three dots are.
    let d = ShortName::from_raw(b".          ");
    assert_eq!(d.as_bytes(), b".");
    assert!(!d.has_illegal_bytes());
    let dd = ShortName::from_raw(b"..         ");
    assert_eq!(dd.as_bytes(), b"..");
    assert!(!dd.has_illegal_bytes());
    assert!(ShortName::from_raw(b"...        ").has_illegal_bytes());
}

#[test]
fn name_invalid_bytes_do_not_panic() {
    // Every byte value at every position: never a panic, and the result is at most 12 bytes.
    for pos in 0..11 {
        for b in 0..=u8::MAX {
            let mut raw = *b"ABCDEFGHIJK";
            raw[pos] = b;
            let n = ShortName::from_raw(&raw);
            assert!(n.as_bytes().len() <= 12);
            let _ = n.to_ascii_lossy();
        }
    }
    // The illegal set of S21, one byte at a time in the middle of a name.
    let illegal = [
        0x01, 0x1F, 0x22, 0x2A, 0x2B, 0x2C, 0x2E, 0x2F, 0x3A, 0x3B, 0x3C, 0x3D, 0x3E, 0x3F, 0x5B,
        0x5C, 0x5D, 0x7C,
    ];
    for b in 0..=u8::MAX {
        let mut raw = *b"ABCDEFGHIJK";
        raw[3] = b;
        let expect = b < 0x20 || illegal.contains(&b);
        let n = ShortName::from_raw(&raw);
        assert_eq!(n.has_illegal_bytes(), expect, "byte {b:#04x}");
        assert!(!n.as_bytes().is_empty(), "illegal names are still returned");
    }
    // 0x05 is legal only as the first byte; a leading space is reported.
    assert!(!ShortName::from_raw(b"\x05BC     TXT").has_illegal_bytes());
    assert!(ShortName::from_raw(b"AB\x05     TXT").has_illegal_bytes());
    assert!(ShortName::from_raw(b" BC     TXT").has_illegal_bytes());
    // An all-space name is empty, not a panic.
    let blank = ShortName::from_raw(b"           ");
    assert_eq!(blank.as_bytes().len(), 0);
}

#[test]
#[ignore = "fat.dir.walk: open, not built"]
fn walk_subdirectory_lookup() {}

#[test]
#[ignore = "fat.dir.walk: open, not built"]
fn walk_directory_cycle_refused() {}

#[test]
#[ignore = "fat.dir.walk: open, not built"]
fn walk_depth_cap_enforced() {}

#[test]
#[ignore = "fat.dir.walk: open, not built"]
fn walk_entry_count_cap_enforced() {}
