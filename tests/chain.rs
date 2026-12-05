//! Stubs for the `fat.chain.*` rows of ROADMAP.md. Each is `#[ignore]`d with a reason that names its row id; fill
//! them in when the row is built, never delete them. The FAT specification is not in the corpus, so no layout is written here.

#[test]
#[ignore = "fat.chain.eoc: open, not built"]
fn eoc_classification_per_kind() {}

#[test]
#[ignore = "fat.chain.eoc: open, not built"]
fn eoc_free_in_chain_is_corruption() {}

#[test]
#[ignore = "fat.chain.eoc: open, not built"]
fn eoc_bad_cluster_in_chain_is_corruption() {}

#[test]
#[ignore = "fat.chain.walk: open, not built"]
fn walk_self_loop_is_a_cycle() {}

#[test]
#[ignore = "fat.chain.walk: open, not built"]
fn walk_loop_onto_earlier_cluster_is_a_cycle() {}

#[test]
#[ignore = "fat.chain.walk: open, not built"]
fn walk_cluster_below_two_or_past_end_refused() {}

#[test]
#[ignore = "fat.chain.walk: open, not built"]
fn walk_long_chain_does_not_allocate() {}
