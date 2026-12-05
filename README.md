# fatkit

Read-only, sans-I/O FAT12/FAT16/FAT32 volume reader; the UEFI system partition is a FAT volume, so EFI paths are conventions over this crate

Status: scaffold. Nothing here is implemented beyond `name()`.

## Use

    cargo add fatkit    # after the first publish; the name is not yet reserved
    cargo run

## Develop

    cargo fmt --check
    cargo clippy --all-targets -- -D warnings
    cargo test
    cargo doc --no-deps

Minimum supported Rust version: 1.85 (see `docs/msrv.md`). Contributing: `CONTRIBUTING.md`.
