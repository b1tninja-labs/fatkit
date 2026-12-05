//! Stubs for the `fat.dir.*` rows of ROADMAP.md. Each is `#[ignore]`d with a reason that names its row id; fill
//! them in when the row is built, never delete them. The FAT specification is not in the corpus, so no layout is written here.

#[test]
#[ignore = "fat.dir.entry: open, not built"]
fn entry_end_marker_stops_the_walk() {}

#[test]
#[ignore = "fat.dir.entry: open, not built"]
fn entry_deleted_entry_skipped() {}

#[test]
#[ignore = "fat.dir.entry: open, not built"]
fn entry_escaped_first_byte() {}

#[test]
#[ignore = "fat.dir.entry: open, not built"]
fn entry_attribute_bits() {}

#[test]
#[ignore = "fat.dir.entry: open, not built"]
fn entry_first_cluster_halves() {}

#[test]
#[ignore = "fat.dir.name: open, not built"]
fn name_join_with_and_without_extension() {}

#[test]
#[ignore = "fat.dir.name: open, not built"]
fn name_dot_entries_only_first_two() {}

#[test]
#[ignore = "fat.dir.name: open, not built"]
fn name_invalid_bytes_do_not_panic() {}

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
