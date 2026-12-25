//! Walk the whole tree of a raw volume file under an entry budget, with timing and a count of source reads.
//!
//! `cargo run --release --example walk -- volume.img [budget]`
//!
//! The budget (default 1,000,000 entries) is what the walk may show the callback; past it the walk stops with
//! `Error::Limit`. It bounds the entries you see, not the bytes read: this program also counts the reads it asked
//! of the file, because the crate has no total byte budget (a source that wants one counts and fails itself).

mod common;

use std::process::ExitCode;
use std::time::Instant;

use fatkit::{Error, volume::Volume};

use common::FileSource;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(image) = args.first() else {
        eprintln!("usage: walk <volume.img> [budget]");
        return ExitCode::from(2);
    };
    let budget = match args.get(1).map(|b| b.parse::<u64>()) {
        None => 1_000_000,
        Some(Ok(b)) => b,
        Some(Err(_)) => {
            eprintln!("walk: the budget is a number of entries");
            return ExitCode::from(2);
        }
    };
    match run(image, budget) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("walk: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run(image: &str, budget: u64) -> Result<(), Box<dyn std::error::Error>> {
    let source = FileSource::open(image)?;
    let vol = Volume::open(&source)?;

    let (mut files, mut dirs, mut bytes, mut deepest) = (0u64, 0u64, 0u64, 0usize);
    let started = Instant::now();
    let result = vol.walk_with_budget(budget, &mut |item| {
        deepest = deepest.max(item.depth);
        if item.entry.is_directory() {
            dirs += 1;
        } else {
            files += 1;
            bytes += u64::from(item.entry.size());
        }
        Ok(())
    });
    let elapsed = started.elapsed();

    println!(
        "{dirs} directories, {files} files, {bytes} bytes claimed by size fields, depth {deepest}"
    );
    println!("{} source reads in {elapsed:.2?}", source.reads());
    match result {
        Ok(()) => Ok(()),
        // The numbers above are what was seen before the walk stopped.
        Err(e @ Error::Limit(_)) => {
            Err(format!("stopped early, over a cap or the budget: {e}").into())
        }
        Err(e @ Error::Corrupt(_)) => Err(format!("the volume is damaged: {e}").into()),
        Err(e) => Err(e.into()),
    }
}
