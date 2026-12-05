//! Stubs for the `fat.lfn.*` rows of ROADMAP.md. Each is `#[ignore]`d with a reason that names its row id; fill
//! them in when the row is built, never delete them. The FAT specification is not in the corpus, so no layout is written here.

#[test]
#[ignore = "fat.lfn.entry: open, not built"]
fn entry_slots_are_read_in_order() {}

#[test]
#[ignore = "fat.lfn.entry: open, not built"]
fn entry_terminator_and_padding() {}

#[test]
#[ignore = "fat.lfn.entry: open, not built"]
fn entry_bad_first_cluster_word_refused() {}

#[test]
#[ignore = "fat.lfn.checksum: open, not built"]
fn checksum_checksum_of_a_known_short_name() {}

#[test]
#[ignore = "fat.lfn.checksum: open, not built"]
fn checksum_mismatch_discards_long_name() {}

#[test]
#[ignore = "fat.lfn.assemble: open, not built"]
fn assemble_valid_sequence_assembles() {}

#[test]
#[ignore = "fat.lfn.assemble: open, not built"]
fn assemble_out_of_order_discarded() {}

#[test]
#[ignore = "fat.lfn.assemble: open, not built"]
fn assemble_orphan_entry_discarded() {}

#[test]
#[ignore = "fat.lfn.assemble: open, not built"]
fn assemble_overlong_sequence_refused() {}

#[test]
#[ignore = "fat.lfn.assemble: open, not built"]
fn assemble_unpaired_surrogate_lossy() {}
