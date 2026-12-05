//! A window of a file as a byte source, read with positioned reads: the image is never loaded whole and is
//! opened read-only.

use std::fs::File;

use fatkit::{ByteSource, Error};

/// `len` bytes of `file` starting at `offset`.
pub struct Window {
    pub file: File,
    pub offset: u64,
    pub len: u64,
}

impl ByteSource for Window {
    fn len(&self) -> u64 {
        self.len
    }

    fn read_at(&self, offset: u64, buf: &mut [u8]) -> Result<(), Error> {
        let end = offset
            .checked_add(buf.len() as u64)
            .ok_or(Error::Truncated)?;
        if end > self.len {
            return Err(Error::Truncated);
        }
        let mut done = 0usize;
        while done < buf.len() {
            let at = self
                .offset
                .checked_add(offset)
                .and_then(|o| o.checked_add(done as u64))
                .ok_or(Error::Truncated)?;
            let n = read_some(&self.file, &mut buf[done..], at)?;
            if n == 0 {
                return Err(Error::Truncated);
            }
            done += n;
        }
        Ok(())
    }
}

#[cfg(windows)]
fn read_some(file: &File, buf: &mut [u8], at: u64) -> Result<usize, Error> {
    use std::os::windows::fs::FileExt;
    file.seek_read(buf, at).map_err(|_| Error::Source)
}

#[cfg(unix)]
fn read_some(file: &File, buf: &mut [u8], at: u64) -> Result<usize, Error> {
    use std::os::unix::fs::FileExt;
    file.read_at(buf, at).map_err(|_| Error::Source)
}
