//! Stubs for the `fat.hostile.*` rows of ROADMAP.md. Each is `#[ignore]`d with a reason that names its row id; fill
//! them in when the row is built, never delete them. The FAT specification is not in the corpus, so no layout is written here.

#[test]
#[ignore = "fat.hostile.alloc: open, not built"]
fn alloc_crafted_fields_error_without_allocating() {}

#[test]
#[ignore = "fat.hostile.truncate: open, not built"]
fn truncate_truncation_and_bitflip_sweep_never_panics() {}

#[test]
#[ignore = "fat.hostile.noio: open, not built"]
fn noio_core_has_no_io_and_no_unsafe() {}
