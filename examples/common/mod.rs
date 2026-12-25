//! A `ByteSource` over a file, shared by the examples. Positioned reads take `&self` and never move a shared cursor,
//! so one handle serves a directory iterator and a file reader at once, and the volume is never loaded whole.

use std::cell::Cell;
use std::fs::File;
use std::io;

use fatkit::{ByteSource, Error};

/// One volume held in a file: a partition image, not a whole disk (offset 0 is the boot sector).
pub struct FileSource {
    file: File,
    len: u64,
    reads: Cell<u64>,
}

impl FileSource {
    /// Open `path` for reading.
    pub fn open(path: &str) -> io::Result<Self> {
        let file = File::open(path)?;
        let len = file.metadata()?.len();
        Ok(Self {
            file,
            len,
            reads: Cell::new(0),
        })
    }

    /// How many reads the reader has asked of the file so far.
    #[allow(dead_code)] // only `walk` prints it
    pub fn reads(&self) -> u64 {
        self.reads.get()
    }
}

impl ByteSource for FileSource {
    fn len(&self) -> u64 {
        self.len
    }

    fn read_at(&self, offset: u64, buf: &mut [u8]) -> Result<(), Error> {
        // Past the end is the caller's contract (`Truncated`); anything the file system says is `Source`.
        let end = offset
            .checked_add(buf.len() as u64)
            .ok_or(Error::Truncated)?;
        if end > self.len {
            return Err(Error::Truncated);
        }
        self.reads.set(self.reads.get() + 1);
        read_exact_at(&self.file, buf, offset).map_err(|_| Error::Source)
    }
}

#[cfg(unix)]
fn read_exact_at(file: &File, buf: &mut [u8], offset: u64) -> io::Result<()> {
    std::os::unix::fs::FileExt::read_exact_at(file, buf, offset)
}

#[cfg(windows)]
fn read_exact_at(file: &File, mut buf: &mut [u8], mut offset: u64) -> io::Result<()> {
    use std::os::windows::fs::FileExt;
    // `seek_read` may return fewer bytes than asked: loop until the buffer is full.
    while !buf.is_empty() {
        match file.seek_read(buf, offset)? {
            0 => return Err(io::ErrorKind::UnexpectedEof.into()),
            n => {
                buf = &mut buf[n..];
                offset += n as u64;
            }
        }
    }
    Ok(())
}

/// A name from the volume made safe to print: control characters (newlines, escape sequences) are escaped, so a
/// hostile volume cannot drive the terminal.
#[allow(dead_code)] // `walk` prints no names
pub fn printable(name: &str) -> String {
    name.escape_debug().to_string()
}
