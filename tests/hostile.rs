//! Stubs for the `fat.hostile.*` rows of ROADMAP.md. Each is `#[ignore]`d with a reason that names its row id; fill
//! them in when the row is built, never delete them. The FAT specification is not in the corpus, so no layout is written here.

/// Every `.rs` file under `src/`, as (name, text).
fn sources() -> Vec<(String, String)> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut out = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "rs") {
            out.push((
                path.file_name().unwrap().to_string_lossy().into_owned(),
                std::fs::read_to_string(&path).unwrap(),
            ));
        }
    }
    assert!(out.len() == 1, "expected one source file, found {}", out.len());
    out
}

#[test]
#[ignore = "fat.hostile.alloc: open, not built"]
fn alloc_crafted_fields_error_without_allocating() {}

#[test]
#[ignore = "fat.hostile.truncate: open, not built"]
fn truncate_truncation_and_bitflip_sweep_never_panics() {}

#[test]
fn noio_core_has_no_io_and_no_unsafe() {
    // Needles are assembled so that this file does not contain them either.
    let needles: Vec<String> = vec![
        ["std", "::", "fs"].concat(),
        ["std", "::", "net"].concat(),
        ["std", "::", "io"].concat(),
        ["std", "::", "time"].concat(),
        ["std", "::", "env"].concat(),
        ["std", "::", "process"].concat(),
        ["System", "Time"].concat(),
        ["Inst", "ant"].concat(),
        ["get", "random"].concat(),
        ["rand", "::"].concat(),
        ["unsa", "fe"].concat(),
    ];
    for (file, text) in sources() {
        for needle in &needles {
            assert!(
                !text.contains(needle.as_str()),
                "{file} contains `{needle}`: the core does no I/O, clock or randomness and has no unsafe code (fat.hostile.noio)"
            );
        }
    }
}
