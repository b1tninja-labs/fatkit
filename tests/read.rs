//! Stubs for the `fat.read.*` rows of ROADMAP.md. Each is `#[ignore]`d with a reason that names its row id; fill
//! them in when the row is built, never delete them. The FAT specification is not in the corpus, so no layout is written here.

#[test]
#[ignore = "fat.read.file: open, not built"]
fn file_read_whole_file() {}

#[test]
#[ignore = "fat.read.file: open, not built"]
fn file_read_range_across_clusters() {}

#[test]
#[ignore = "fat.read.file: open, not built"]
fn file_size_past_chain_reported() {}

#[test]
#[ignore = "fat.read.file: open, not built"]
fn file_zero_size_with_cluster() {}

#[test]
#[ignore = "fat.read.file: open, not built"]
fn file_extents_tile_the_range() {}

#[test]
#[ignore = "fat.read.volume: open, not built"]
fn volume_open_list_stat_read() {}
