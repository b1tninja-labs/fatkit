//! Write one file of a raw volume file to standard output.
//!
//! `cargo run --example cat -- volume.img /path/to/file > copy`
//!
//! The file is read in 8 KiB pieces through a `FileReader`, which follows the cluster chain once. The size field is
//! the volume's claim (up to 4 GiB) and is never used to size a buffer; the output is as long as the smaller of the
//! size field and the chain, and a mismatch is reported on standard error.

mod common;

use std::io::Write;
use std::process::ExitCode;

use fatkit::volume::Volume;

use common::{FileSource, printable};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [image, path] = args.as_slice() else {
        eprintln!("usage: cat <volume.img> /path/to/file");
        return ExitCode::from(2);
    };
    match run(image, path) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("cat: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run(image: &str, path: &str) -> Result<(), Box<dyn std::error::Error>> {
    let source = FileSource::open(image)?;
    let vol = Volume::open(&source)?;
    let Some(entry) = vol.resolve(path)? else {
        return Err(format!("no such file: {}", printable(path)).into());
    };

    // `file_reader` refuses a directory (`Invalid`). It reads nothing yet.
    let mut reader = vol.file_reader(&entry)?;
    let mut out = std::io::stdout().lock();
    let mut piece = [0u8; 8192];
    let mut total = 0u64;
    loop {
        let n = reader.read(&mut piece)?; // zero: the end of the file, or of its chain
        if n == 0 {
            break;
        }
        out.write_all(&piece[..n])?;
        total += n as u64;
    }
    out.flush()?;

    if total != u64::from(entry.size()) {
        eprintln!(
            "cat: wrote {total} bytes but the size field says {}: the chain is shorter than the size",
            entry.size()
        );
    }
    Ok(())
}
