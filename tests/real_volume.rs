//! Runs the real-volume checks on a raw FAT volume file named by `FATKIT_REAL_VOLUME` (for example an EFI
//! system partition extracted from a disk image). Skipped when the variable is unset: no volume is kept in the
//! repository, and the file is only ever opened read-only through positioned reads.

mod common;

use std::path::Path;

use fatkit::{ByteSource, Error};

struct FileSource {
    file: std::fs::File,
    len: u64,
}

impl ByteSource for FileSource {
    fn len(&self) -> u64 {
        self.len
    }

    #[cfg(windows)]
    fn read_at(&self, offset: u64, buf: &mut [u8]) -> Result<(), Error> {
        use std::os::windows::fs::FileExt;
        let end = offset
            .checked_add(buf.len() as u64)
            .ok_or(Error::Truncated)?;
        if end > self.len {
            return Err(Error::Truncated);
        }
        let mut done = 0;
        while done < buf.len() {
            let n = self
                .file
                .seek_read(&mut buf[done..], offset + done as u64)
                .map_err(|_| Error::Source)?;
            if n == 0 {
                return Err(Error::Truncated);
            }
            done += n;
        }
        Ok(())
    }

    #[cfg(unix)]
    fn read_at(&self, offset: u64, buf: &mut [u8]) -> Result<(), Error> {
        use std::os::unix::fs::FileExt;
        let end = offset
            .checked_add(buf.len() as u64)
            .ok_or(Error::Truncated)?;
        if end > self.len {
            return Err(Error::Truncated);
        }
        self.file
            .read_exact_at(buf, offset)
            .map_err(|_| Error::Source)
    }
}

#[test]
fn real_volume_reads_and_agrees_with_itself() {
    let Some(path) = std::env::var_os("FATKIT_REAL_VOLUME") else {
        return;
    };
    let file = std::fs::OpenOptions::new()
        .read(true)
        .open(Path::new(&path))
        .unwrap();
    let len = file.metadata().unwrap().len();
    let findings = common::real::run(FileSource { file, len });
    eprintln!("{findings:#?}");
    if std::env::var_os("FATKIT_REAL_EXPECT_ESP").is_some() {
        common::real::assert_esp(&findings);
    }
}
