//! Reading one entry of the FAT (`fat.fat.entry`; `docs/sources.md` S12, S13, S15, S16).
//!
//! The entry for cluster `N` is read straight from the [`ByteSource`]: a source has no sector
//! boundaries, so a FAT12 entry that straddles a sector (S13) is just two adjacent bytes. One FAT is
//! read, the one at [`Geometry::fat_offset`]; the copies are not compared.

use crate::geometry::{Geometry, Kind};
use crate::{ByteSource, Error};

/// The bits of a FAT32 entry that carry the value; the top four are reserved and ignored on read (S12).
pub const FAT32_ENTRY_MASK: u32 = 0x0FFF_FFFF;

/// The two dirty-volume flags kept in `FAT[1]` of a FAT16 or FAT32 volume (S15).
///
/// They are diagnostics only: nothing in the crate changes behaviour because of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VolumeFlags {
    /// The clean-shutdown bit: set means the volume was dismounted properly.
    pub clean_shutdown: bool,
    /// The hard-error bit: set means no disk I/O error was seen at the last mount.
    pub no_hard_error: bool,
}

/// The width in bytes of the read that fetches the entry for `kind`: the 16-bit word for FAT12 and
/// FAT16, the 32-bit word for FAT32 (S12, S13).
const fn read_width(kind: Kind) -> u64 {
    match kind {
        Kind::Fat12 | Kind::Fat16 => 2,
        Kind::Fat32 => 4,
    }
}

/// The byte offset, from the start of a FAT, of the word that holds the entry for cluster
/// `n` (S12: `N * 2` and `N * 4`; S13: `N + N / 2`).
///
/// `n` may be 0 or 1 (the two reserved entries, S15) up to [`Geometry::max_cluster`]; the entry for
/// `max_cluster` is where the FAT stops (S16).
///
/// # Errors
///
/// [`Error::Invalid`] when `n` is past `max_cluster`; [`Error::Corrupt`] when the word does not lie
/// inside the FAT as the BPB sizes it (`fat_bytes`).
pub fn entry_offset(geometry: &Geometry, n: u32) -> Result<u64, Error> {
    if n > geometry.max_cluster() {
        return Err(Error::Invalid("cluster number"));
    }
    let n = u64::from(n);
    let offset = match geometry.kind {
        Kind::Fat12 => n.checked_add(n / 2),
        Kind::Fat16 => n.checked_mul(2),
        Kind::Fat32 => n.checked_mul(4),
    }
    .ok_or(Error::Invalid("fat entry offset"))?;
    let end = offset
        .checked_add(read_width(geometry.kind))
        .ok_or(Error::Invalid("fat entry offset"))?;
    if end > geometry.fat_bytes {
        return Err(Error::Corrupt("fat entry outside the fat"));
    }
    Ok(offset)
}

/// Read the entry for cluster `n` from the FAT at [`Geometry::fat_offset`]. The value comes from the image and is
/// untrusted: it can be any 12, 16 or 28 bit pattern, so classify it with [`crate::chain::Link`] before
/// using it as a cluster number.
///
/// FAT12 takes the 16-bit word at `N + N / 2`, the low 12 bits for even `N` and the high 12 for odd
/// `N`; FAT16 the 16-bit word at `2N`; FAT32 the 32-bit word at `4N` with the top four bits masked
/// off (S12, S13). The returned value is not classified: see [`crate::chain::Link`].
///
/// Entries 0 and 1 can be read for diagnostics but are never data clusters (S15).
///
/// # Errors
///
/// [`Error::Invalid`] when `n` is past [`Geometry::max_cluster`]; [`Error::Corrupt`] when the entry
/// lies outside the FAT region; [`Error::Truncated`] when the source ends before the entry.
pub fn entry<S: ByteSource + ?Sized>(
    source: &S,
    geometry: &Geometry,
    n: u32,
) -> Result<u32, Error> {
    let within = entry_offset(geometry, n)?;
    let at = geometry
        .fat_offset
        .checked_add(within)
        .ok_or(Error::Invalid("fat entry offset"))?;
    // The width is 2 or 4.
    #[allow(clippy::cast_possible_truncation)]
    let width = read_width(geometry.kind) as usize;
    let mut word = [0_u8; 4];
    source.read_at(at, &mut word[..width])?;
    Ok(decode(geometry.kind, n, word))
}

/// The value of the entry for cluster `n` from the bytes read at its offset (S12, S13).
const fn decode(kind: Kind, n: u32, word: [u8; 4]) -> u32 {
    match kind {
        Kind::Fat12 => {
            let word = u16::from_le_bytes([word[0], word[1]]) as u32;
            if n & 1 == 1 { word >> 4 } else { word & 0x0FFF }
        }
        Kind::Fat16 => u16::from_le_bytes([word[0], word[1]]) as u32,
        Kind::Fat32 => u32::from_le_bytes(word) & FAT32_ENTRY_MASK,
    }
}

/// The aligned span of FAT bytes one [`FatWindow`] read starts at a multiple of.
const WINDOW_SPAN: u64 = 128;
/// What a window holds: the span plus the bytes of an entry that starts in its last bytes, so that a FAT12
/// entry straddling the edge of a span lies wholly inside the window of the span it starts in.
const WINDOW_BYTES: usize = 132;

/// A fixed-size cache of the FAT bytes around the last entry read, so that a walk down a chain costs one
/// source read per [`WINDOW_SPAN`] bytes of FAT and not one per entry.
///
/// It is a pure cache: [`FatWindow::entry`] returns what [`entry`] returns for the same arguments, and when
/// the window cannot be read (the source fails or ends inside it) the entry is read exactly as [`entry`]
/// reads it, so an error is the error of that entry's own bytes.
#[derive(Clone)]
pub(crate) struct FatWindow {
    /// Offset in the FAT of the first byte held, and how many bytes are held (0: none).
    start: u64,
    len: usize,
    bytes: [u8; WINDOW_BYTES],
}

impl core::fmt::Debug for FatWindow {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("FatWindow")
            .field("start", &self.start)
            .field("len", &self.len)
            .finish_non_exhaustive()
    }
}

impl FatWindow {
    pub(crate) const fn new() -> Self {
        Self {
            start: 0,
            len: 0,
            bytes: [0; WINDOW_BYTES],
        }
    }

    const fn holds(&self, within: u64, width: u64) -> bool {
        self.len > 0 && within >= self.start && within + width <= self.start + self.len as u64
    }

    /// Fetch the span holding the entry at `within`; leaves the window empty when it cannot.
    fn fill<S: ByteSource + ?Sized>(&mut self, source: &S, geometry: &Geometry, within: u64) {
        self.len = 0;
        let start = within & !(WINDOW_SPAN - 1);
        let Some(at) = geometry.fat_offset.checked_add(start) else {
            return;
        };
        // The entry lies inside the FAT (`entry_offset`), so the window reaches at least to its end.
        debug_assert!(within + read_width(geometry.kind) <= geometry.fat_bytes);
        let want = (WINDOW_BYTES as u64).min(geometry.fat_bytes - start);
        #[allow(clippy::cast_possible_truncation)]
        let want = want as usize;
        if source.read_at(at, &mut self.bytes[..want]).is_ok() {
            self.start = start;
            self.len = want;
        }
    }

    /// The same as [`entry`], through the window. The casts below are of values under `WINDOW_BYTES`.
    ///
    /// # Errors
    ///
    /// Those of [`entry`].
    #[allow(clippy::cast_possible_truncation)]
    pub(crate) fn entry<S: ByteSource + ?Sized>(
        &mut self,
        source: &S,
        geometry: &Geometry,
        n: u32,
    ) -> Result<u32, Error> {
        let within = entry_offset(geometry, n)?;
        let at = geometry
            .fat_offset
            .checked_add(within)
            .ok_or(Error::Invalid("fat entry offset"))?;
        let width = read_width(geometry.kind);
        if !self.holds(within, width) {
            self.fill(source, geometry, within);
        }
        let w = width as usize;
        let mut word = [0_u8; 4];
        if self.holds(within, width) {
            let i = (within - self.start) as usize;
            word[..w].copy_from_slice(&self.bytes[i..i + w]);
        } else {
            source.read_at(at, &mut word[..w])?;
        }
        Ok(decode(geometry.kind, n, word))
    }
}

/// The dirty-volume flags in `FAT[1]` (S15), or `None` on FAT12, which has none.
///
/// A diagnostic only. The comparison of `FAT[0]` with the media byte (S15) is
/// [`Volume::fat_media_matches`](crate::volume::Volume::fat_media_matches), since [`Geometry`] does not
/// carry the media byte.
///
/// # Errors
///
/// The errors of [`entry`] for cluster 1.
pub fn volume_flags<S: ByteSource + ?Sized>(
    source: &S,
    geometry: &Geometry,
) -> Result<Option<VolumeFlags>, Error> {
    let (clean, hard) = match geometry.kind {
        Kind::Fat12 => return Ok(None),
        Kind::Fat16 => (0x8000, 0x4000),
        Kind::Fat32 => (0x0800_0000, 0x0400_0000),
    };
    let value = entry(source, geometry, 1)?;
    Ok(Some(VolumeFlags {
        clean_shutdown: value & clean != 0,
        no_hard_error: value & hard != 0,
    }))
}
