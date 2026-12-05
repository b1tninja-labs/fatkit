//! Stubs for the `fat.root.*` rows of ROADMAP.md. Each is `#[ignore]`d with a reason that names its row id; fill
//! them in when the row is built, never delete them. The FAT specification is not in the corpus, so no layout is written here.

#[test]
#[ignore = "fat.root: open, not built"]
fn fixed_root_region_fat16() {}

#[test]
#[ignore = "fat.root: open, not built"]
fn chain_root_fat32() {}

#[test]
#[ignore = "fat.root: open, not built"]
fn root_cluster_out_of_range_refused() {}
