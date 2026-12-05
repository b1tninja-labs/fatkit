//! Read-only, sans-I/O FAT12/FAT16/FAT32 volume reader; the UEFI system partition is a FAT volume, so EFI paths are conventions over this crate

#![no_std]

extern crate alloc;

pub mod bpb;
pub mod chain;
pub mod dir;
pub mod dirent;
pub mod fat;
pub mod file;
pub mod fsinfo;
pub mod geometry;
pub mod le;
pub mod lfn;
pub mod name;
pub mod source;
pub mod time;
pub mod volume;

mod error;

pub use error::Error;
pub use geometry::{Geometry, Kind};
pub use source::ByteSource;

/// The name of this crate, as Cargo knows it.
#[must_use]
pub const fn name() -> &'static str {
    env!("CARGO_PKG_NAME")
}

#[cfg(test)]
mod tests {
    #[test]
    fn name_is_the_package_name() {
        assert_eq!(super::name(), "fatkit");
    }
}
