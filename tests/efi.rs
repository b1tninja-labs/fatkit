//! Stubs for the `fat.efi.*` rows of ROADMAP.md. Each is `#[ignore]`d with a reason that names its row id; fill
//! them in when the row is built, never delete them. The FAT specification is not in the corpus, so no layout is written here.

#[test]
#[ignore = "fat.efi.boundary: open, not built"]
fn boundary_no_efi_constants_in_src() {}
