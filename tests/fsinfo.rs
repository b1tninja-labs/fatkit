//! Stubs for the `fat.fsinfo.*` rows of ROADMAP.md. Each is `#[ignore]`d with a reason that names its row id; fill
//! them in when the row is built, never delete them. The FAT specification is not in the corpus, so no layout is written here.

#[test]
#[ignore = "fat.fsinfo: open, not built"]
fn bad_signature_means_no_hints() {}

#[test]
#[ignore = "fat.fsinfo: open, not built"]
fn hints_never_bound_a_read() {}

#[test]
#[ignore = "fat.fsinfo: open, not built"]
fn sector_outside_reserved_area_refused() {}
