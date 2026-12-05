//! Stubs for the `fat.bpb.*` rows of ROADMAP.md. Each is `#[ignore]`d with a reason that names its row id; fill
//! them in when the row is built, never delete them. The FAT specification is not in the corpus, so no layout is written here.

#[test]
#[ignore = "fat.bpb.common: open, not built"]
fn common_fields_are_read_from_their_offsets() {}

#[test]
#[ignore = "fat.bpb.common: open, not built"]
fn common_zero_bytes_per_sector_refused() {}

#[test]
#[ignore = "fat.bpb.common: open, not built"]
fn common_non_power_of_two_sectors_per_cluster_refused() {}

#[test]
#[ignore = "fat.bpb.common: open, not built"]
fn common_zero_fat_count_refused() {}

#[test]
#[ignore = "fat.bpb.common: open, not built"]
fn common_bad_signature_refused() {}

#[test]
#[ignore = "fat.bpb.fat32: open, not built"]
fn fat32_fields_are_read_from_their_offsets() {}

#[test]
#[ignore = "fat.bpb.fat32: open, not built"]
fn fat32_nonzero_version_handled() {}

#[test]
#[ignore = "fat.bpb.fat32: open, not built"]
fn fat32_type_string_does_not_decide() {}

#[test]
#[ignore = "fat.bpb.validate: open, not built"]
fn validate_fat_region_past_end_refused() {}

#[test]
#[ignore = "fat.bpb.validate: open, not built"]
fn validate_total_sectors_past_source_refused() {}

#[test]
#[ignore = "fat.bpb.validate: open, not built"]
fn validate_fat_too_small_for_cluster_count_refused() {}
