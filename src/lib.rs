//! Read-only, sans-I/O FAT12/FAT16/FAT32 volume reader; the UEFI system partition is a FAT volume, so EFI paths are conventions over this crate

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
