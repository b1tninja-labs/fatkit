//! List one directory of a raw volume file.
//!
//! `cargo run --example ls -- volume.img [/path/to/directory]`
//!
//! The volume is opened through positioned reads (see `common/mod.rs`) and is never loaded whole. The listing is
//! lazy: a directory with an error part way prints what came before it, then the error.

mod common;

use std::process::ExitCode;

use fatkit::dir::Entry;
use fatkit::dirent::ShortClass;
use fatkit::volume::Volume;

use common::{FileSource, printable};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (Some(image), path) = (args.first(), args.get(1)) else {
        eprintln!("usage: ls <volume.img> [/directory]");
        return ExitCode::from(2);
    };
    match run(image, path.map_or("/", String::as_str)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("ls: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run(image: &str, path: &str) -> Result<(), Box<dyn std::error::Error>> {
    let source = FileSource::open(image)?;
    let vol = Volume::open(&source)?;

    // `resolve` has no entry for the root (an empty path gives `None`), so the root is `vol.root()`.
    let dir = match vol.resolve(path)? {
        Some(entry) => entry.dir_ref()?, // `Invalid` when it is a file
        None if path.trim_matches(['/', '\\']).is_empty() => vol.root(),
        None => return Err(format!("no such directory: {}", printable(path)).into()),
    };

    for entry in vol.read_dir(dir)? {
        // A damaged directory yields one error and ends: `?` reports it after the lines already printed.
        let entry: Entry = entry?;
        // `read_dir` also yields the volume label and invalid entries, which are not files or directories.
        if !matches!(entry.class(), ShortClass::File | ShortClass::Directory) {
            continue;
        }
        let kind = if entry.is_directory() { 'd' } else { '-' };
        let modified = match entry.modified() {
            Ok(Some(t)) => format!(
                "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
                t.date.year, t.date.month, t.date.day, t.time.hour, t.time.minute, t.time.second
            ),
            Ok(None) => "-".to_string(),
            Err(_) => "(invalid date)".to_string(), // a hostile image can hold any word
        };
        println!(
            "{kind} {:>10}  {modified:<19}  {}",
            entry.size(),
            printable(&entry.name())
        );
    }
    Ok(())
}
