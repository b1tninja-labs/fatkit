//! `fatkit-cli`: `info`, `ls` and `cat` on a raw FAT volume image, opened read-only.

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::process::ExitCode;

use fatkit::volume::Volume;
use fatkit::{ByteSource, Error};

/// A window of a file as a byte source, read with positioned reads.
struct Window {
    file: File,
    offset: u64,
    len: u64,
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
            let at = self.offset + offset + done as u64;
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

const USAGE: &str = "usage: fatkit-cli [--offset N] [--length N] info <image>\n       fatkit-cli [--offset N] [--length N] ls <image> [path]\n       fatkit-cli [--offset N] [--length N] cat <image> <path>";

fn main() -> ExitCode {
    match run(std::env::args().skip(1).collect()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("fatkit-cli: {message}");
            ExitCode::FAILURE
        }
    }
}

fn number(args: &mut Vec<String>, flag: &str) -> Result<Option<u64>, String> {
    let Some(i) = args.iter().position(|a| a == flag) else {
        return Ok(None);
    };
    let value = args
        .get(i + 1)
        .ok_or_else(|| format!("{flag} needs a value\n{USAGE}"))?
        .parse::<u64>()
        .map_err(|_| format!("{flag} needs a whole number of bytes"))?;
    args.drain(i..=i + 1);
    Ok(Some(value))
}

fn run(mut args: Vec<String>) -> Result<(), String> {
    let offset = number(&mut args, "--offset")?.unwrap_or(0);
    let length = number(&mut args, "--length")?;
    let (Some(cmd), Some(image)) = (args.first().cloned(), args.get(1).cloned()) else {
        return Err(USAGE.to_string());
    };
    let file = OpenOptions::new()
        .read(true)
        .open(&image)
        .map_err(|e| format!("{image}: {e}"))?;
    let file_len = file.metadata().map_err(|e| format!("{image}: {e}"))?.len();
    let available = file_len
        .checked_sub(offset)
        .ok_or("--offset is past the end of the image")?;
    let len = length.unwrap_or(available);
    if len > available {
        return Err("--length is past the end of the image".to_string());
    }
    let vol =
        Volume::open(Window { file, offset, len }).map_err(|e| format!("not a FAT volume: {e}"))?;
    match (cmd.as_str(), args.get(2), args.len()) {
        ("info", None, 2) => {
            info(&vol);
            Ok(())
        }
        ("ls", path, 2 | 3) => list(&vol, path.map_or("/", String::as_str)),
        ("cat", Some(path), 3) => cat(&vol, path),
        _ => Err(USAGE.to_string()),
    }
}

fn info(vol: &Volume<Window>) {
    let g = vol.geometry();
    let p = vol.info();
    println!("type            {:?}", g.kind);
    println!("bytes/sector    {}", g.bytes_per_sector);
    println!("sectors/cluster {}", g.sectors_per_cluster);
    println!("data clusters   {}", g.cluster_count);
    println!("fats            {}", g.num_fats);
    if let Some(id) = p.volume_id {
        println!("serial          {id:08X}");
    }
    println!(
        "label           {}",
        String::from_utf8_lossy(&p.volume_label).trim_end()
    );
}

fn list(vol: &Volume<Window>, path: &str) -> Result<(), String> {
    let dir = if path.trim_matches(['/', '\\']).is_empty() {
        vol.root()
    } else {
        vol.resolve(path)
            .map_err(|e| format!("{path}: {e}"))?
            .ok_or_else(|| format!("{path}: not found"))?
            .dir_ref()
            .map_err(|e| format!("{path}: {e}"))?
    };
    for item in vol.read_dir(dir).map_err(|e| format!("{path}: {e}"))? {
        let e = item.map_err(|e| format!("{path}: {e}"))?;
        let kind = '-';
        let when = match e.modified() {
            Ok(Some(m)) => format!(
                "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
                m.date.year, m.date.month, m.date.day, m.time.hour, m.time.minute, m.time.second
            ),
            Ok(None) => "-".to_string(),
            Err(_) => "invalid".to_string(),
        };
        println!("{kind} {:>10} {when:<19} {}", e.size(), e.name());
    }
    Ok(())
}

fn cat(vol: &Volume<Window>, path: &str) -> Result<(), String> {
    let entry = vol
        .resolve(path)
        .map_err(|e| format!("{path}: {e}"))?
        .ok_or_else(|| format!("{path}: not found"))?;
    let report = vol
        .file_report(&entry)
        .map_err(|e| format!("{path}: {e}"))?;
    if report.size_exceeds_chain {
        eprintln!(
            "fatkit-cli: {path}: the size field claims more than the cluster chain holds; output is cut short"
        );
    }
    let mut out = std::io::stdout().lock();
    let mut buf = vec![0u8; 64 * 1024];
    let mut offset = 0u64;
    loop {
        let n = vol
            .read_file(&entry, offset, &mut buf)
            .map_err(|e| format!("{path}: {e}"))?;
        if n == 0 {
            break;
        }
        out.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        offset += n as u64;
    }
    out.flush().map_err(|e| e.to_string())
}
