//! Stubs for the `fat.fat.*` rows of ROADMAP.md. Each is `#[ignore]`d with a reason that names its row id; fill
//! them in when the row is built, never delete them. The FAT specification is not in the corpus, so no layout is written here.

#[test]
#[ignore = "fat.fat.entry: open, not built"]
fn entry_fat12_even_and_odd_entries() {}

#[test]
#[ignore = "fat.fat.entry: open, not built"]
fn entry_fat16_entry() {}

#[test]
#[ignore = "fat.fat.entry: open, not built"]
fn entry_fat32_entry_top_bits_masked() {}

#[test]
#[ignore = "fat.fat.entry: open, not built"]
fn entry_entry_offset_overflow_refused() {}
