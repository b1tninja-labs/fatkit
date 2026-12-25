//! The one error type of the crate.
//!
//! Every function that reads a volume returns [`Error`]; none panics on any input. The variants
//! split into what a hostile or damaged image can cause and what only the caller's source can
//! cause: see the table on [`Error`].

use core::fmt;

/// Why a read or a parse failed.
///
/// | Variant | Whose fault | Typical cause |
/// |---|---|---|
/// | [`Truncated`](Self::Truncated) | the image, or a source that is shorter than it says | a source shorter than one boot sector, or a read past [`ByteSource::len`](crate::ByteSource::len) |
/// | [`Invalid`](Self::Invalid) | the image (or the caller's argument) | a boot-sector field the layout does not permit, a volume larger than its source, an impossible date, a cluster number outside the volume, a `..` in a path |
/// | [`Unsupported`](Self::Unsupported) | the image | a FAT32 version other than 0.0 (the only case today) |
/// | [`Corrupt`](Self::Corrupt) | the image | a loop, or a free, bad or out-of-range entry, in a cluster chain; a directory cycle; directories sharing clusters |
/// | [`Limit`](Self::Limit) | the image, or the caller's budget | a directory over 2 MiB, a path or a tree deeper than the cap, a walk over its entry budget |
/// | [`Source`](Self::Source) | the caller's [`ByteSource`](crate::ByteSource) | an I/O error: the crate never produces it itself |
///
/// The first five are results about the image, so a program reading untrusted volumes should treat
/// them as "this volume is bad" and carry on; [`Source`](Self::Source) says the volume could not
/// be read at all (and may be worth a retry). The strings carried by `Invalid`, `Unsupported`,
/// `Corrupt` and `Limit` name the field or rule for a message; match on the variant, not on the
/// text, which may change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// A read went past the end of the source, or the buffer ended before the structure did.
    Truncated,
    /// A field holds a value the layout in `docs/sources.md` does not permit, or an argument
    /// (a cluster number, a path component, an entry of the wrong kind) is not acceptable.
    Invalid(&'static str),
    /// Well formed as far as it goes, but uses something this crate refuses: today only a FAT32
    /// volume whose version field is not zero.
    Unsupported(&'static str),
    /// The volume contradicts itself: a cluster chain loops or reaches a free, bad or invalid
    /// entry, a directory is its own ancestor, or directories share clusters.
    Corrupt(&'static str),
    /// A count or length is valid for the format but exceeds a limit this crate enforces (the caps
    /// in [`crate::dir`], or the budget passed to
    /// [`Volume::walk_with_budget`](crate::volume::Volume::walk_with_budget)).
    Limit(&'static str),
    /// The caller's [`ByteSource`](crate::ByteSource) failed to deliver bytes it holds. This crate
    /// never returns it on its own: it only passes on what a `read_at` implementation returned.
    Source,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Truncated => f.write_str("truncated volume"),
            Self::Invalid(what) => write!(f, "invalid {what}"),
            Self::Unsupported(what) => write!(f, "unsupported {what}"),
            Self::Corrupt(what) => write!(f, "corrupt {what}"),
            Self::Limit(what) => write!(f, "{what} over the limit"),
            Self::Source => f.write_str("byte source failed"),
        }
    }
}

impl core::error::Error for Error {}
