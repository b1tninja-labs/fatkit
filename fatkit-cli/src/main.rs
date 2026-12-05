//! `fatkit-cli`: look inside a raw FAT12, FAT16 or FAT32 volume image without mounting it. Read-only: the image is
//! opened for reading and nothing in it is ever changed. See `README.md` for the plan and what exists.

mod args;
mod extract;
mod render;
mod window;

use std::fs::OpenOptions;
use std::io::Write;
use std::path::Path;
use std::process::ExitCode;

use args::{Args, DEFAULT_MAX_BYTES, USAGE};
use fatkit::chain::chain_len;
use fatkit::dir::Entry;
use fatkit::volume::{DirRef, Volume};
use window::Window;

/// The most entries `ls` lists, so its output and memory stay bounded (policy).
const LS_MAX_ENTRIES: u64 = 100_000;

fn main() -> ExitCode {
    let result = args::parse(std::env::args().skip(1).collect()).and_then(|a| run(&a));
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("fatkit-cli: {message}");
            ExitCode::FAILURE
        }
    }
}

fn open(a: &Args, image: &str) -> Result<Volume<Window>, String> {
    let file = OpenOptions::new()
        .read(true)
        .open(image)
        .map_err(|e| format!("{image}: {e}"))?;
    let file_len = file.metadata().map_err(|e| format!("{image}: {e}"))?.len();
    let available = file_len
        .checked_sub(a.offset)
        .ok_or("--offset is past the end of the image")?;
    let len = a.length.unwrap_or(available);
    if len > available {
        return Err("--length is past the end of the image".to_string());
    }
    Volume::open(Window {
        file,
        offset: a.offset,
        len,
    })
    .map_err(|e| format!("not a FAT volume: {e}"))
}

fn run(a: &Args) -> Result<(), String> {
    let p = &a.positional;
    let (Some(cmd), Some(image)) = (p.first(), p.get(1)) else {
        return Err(USAGE.to_string());
    };
    let rest = &p[2..];
    let vol = open(a, image)?;
    match (cmd.as_str(), rest) {
        ("info", []) => {
            info(&vol, a.json);
            Ok(())
        }
        ("ls", []) => list(&vol, a, "/"),
        ("ls", [path]) => list(&vol, a, path),
        ("stat", [path]) => stat(&vol, a.json, path),
        ("cat", [path]) => cat(&vol, a, path),
        ("extract", [path, dest]) => extract_cmd(&vol, a, path, dest),
        _ => Err(USAGE.to_string()),
    }
}

fn is_root(path: &str) -> bool {
    path.trim_matches(['/', '\\']).is_empty()
}

fn find(vol: &Volume<Window>, path: &str) -> Result<Entry, String> {
    vol.resolve(path)
        .map_err(|e| format!("{path}: {e}"))?
        .ok_or_else(|| format!("{path}: not found"))
}

fn dir_of(vol: &Volume<Window>, path: &str) -> Result<DirRef, String> {
    if is_root(path) {
        Ok(vol.root())
    } else {
        find(vol, path)?
            .dir_ref()
            .map_err(|e| format!("{path}: {e}"))
    }
}

fn info(vol: &Volume<Window>, json: bool) {
    let g = vol.geometry();
    let i = vol.info();
    let label = String::from_utf8_lossy(&i.volume_label)
        .trim_end()
        .to_string();
    let serial = i.volume_id.map(|v| format!("{v:08X}"));
    if json {
        println!(
            "{{\"type\": {}, \"bytes_per_sector\": {}, \"sectors_per_cluster\": {}, \"data_clusters\": {}, \"fats\": {}, \"serial\": {}, \"label\": {}}}",
            render::json_string(&format!("{:?}", g.kind)),
            g.bytes_per_sector,
            g.sectors_per_cluster,
            g.cluster_count,
            g.num_fats,
            serial
                .as_ref()
                .map_or_else(|| "null".to_string(), |s| render::json_string(s)),
            render::json_string(&label),
        );
    } else {
        println!("type            {:?}", g.kind);
        println!("bytes/sector    {}", g.bytes_per_sector);
        println!("sectors/cluster {}", g.sectors_per_cluster);
        println!("data clusters   {}", g.cluster_count);
        println!("fats            {}", g.num_fats);
        if let Some(s) = serial {
            println!("serial          {s}");
        }
        println!("label           {}", render::printable(&label));
    }
}

fn list(vol: &Volume<Window>, a: &Args, path: &str) -> Result<(), String> {
    let dir = dir_of(vol, path)?;
    let mut lines: Vec<String> = Vec::new();
    let mut push = |rel: Option<&str>, e: &Entry| {
        let v = render::view(e);
        lines.push(if a.json {
            render::json_entry(rel, &v)
        } else {
            render::human_line(rel, &v)
        });
    };
    if a.recursive {
        let mut stack: Vec<String> = Vec::new();
        vol.walk_dir_with_budget(dir, LS_MAX_ENTRIES, &mut |w| {
            stack.truncate(w.depth);
            stack.push(w.entry.name());
            let rel = stack.join("/");
            push(Some(&rel), w.entry);
            Ok(())
        })
        .map_err(|e| format!("{path}: {e}"))?;
    } else {
        for (n, item) in vol
            .read_dir(dir)
            .map_err(|e| format!("{path}: {e}"))?
            .enumerate()
        {
            if n as u64 >= LS_MAX_ENTRIES {
                return Err(format!("{path}: more than {LS_MAX_ENTRIES} entries"));
            }
            let e = item.map_err(|e| format!("{path}: {e}"))?;
            // volume labels and invalid entries are not files or directories
            if matches!(
                e.class(),
                fatkit::dirent::ShortClass::File | fatkit::dirent::ShortClass::Directory
            ) {
                push(None, &e);
            }
        }
    }
    let mut out = std::io::stdout().lock();
    let text = if a.json {
        format!("[{}]", lines.join(",\n "))
    } else {
        lines.join("\n")
    };
    if !text.is_empty() {
        writeln!(out, "{text}").map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn stat(vol: &Volume<Window>, json: bool, path: &str) -> Result<(), String> {
    if is_root(path) {
        if json {
            println!("{{\"path\": \"/\", \"type\": \"directory\", \"root\": true}}");
        } else {
            println!(
                "path            /\ntype            directory (the root, which has no entry of its own)"
            );
        }
        return Ok(());
    }
    let e = find(vol, path)?;
    let v = render::view(&e);
    let geo = vol.geometry();
    let (clusters, mismatch): (Option<u32>, Option<(bool, bool)>) = if e.is_directory() {
        (chain_len(vol.source(), geo, e.first_cluster).ok(), None)
    } else {
        match vol.file_report(&e) {
            Ok(r) => (
                Some(r.chain_clusters),
                Some((r.size_exceeds_chain, r.chain_longer_than_size)),
            ),
            Err(_) => (None, None),
        }
    };
    if json {
        let base = render::json_entry(Some(path), &v);
        let extra = format!(
            ", \"chain_clusters\": {}, \"size_exceeds_chain\": {}, \"chain_longer_than_size\": {}",
            clusters.map_or_else(|| "null".to_string(), |c| c.to_string()),
            mismatch.map_or_else(|| "null".to_string(), |m| m.0.to_string()),
            mismatch.map_or_else(|| "null".to_string(), |m| m.1.to_string()),
        );
        println!("{}{extra}}}", &base[..base.len() - 1]);
    } else {
        println!("path            {}", render::printable(path));
        println!("name            {}", render::printable(&v.name));
        println!("short name      {}", render::printable(&v.short_name));
        println!(
            "long name       {}",
            if v.has_long_name { "yes" } else { "no" }
        );
        println!("type            {}", v.kind);
        println!("size            {}", v.size);
        println!(
            "attributes      {}",
            if v.attributes.is_empty() {
                "none".to_string()
            } else {
                v.attributes.join(", ")
            }
        );
        println!("first cluster   {}", v.first_cluster);
        println!("modified        {}", v.modified.as_deref().unwrap_or("-"));
        println!("created         {}", v.created.as_deref().unwrap_or("-"));
        println!("accessed        {}", v.accessed.as_deref().unwrap_or("-"));
        println!(
            "chain clusters  {}",
            clusters.map_or_else(|| "unreadable".to_string(), |c| c.to_string())
        );
        if let Some((exceeds, longer)) = mismatch {
            if exceeds {
                println!("warning         the size field claims more than the cluster chain holds");
            }
            if longer {
                println!("warning         the chain is longer than the size field needs");
            }
        }
    }
    Ok(())
}

fn cap(a: &Args) -> u64 {
    a.max_bytes.unwrap_or(DEFAULT_MAX_BYTES)
}

fn cat(vol: &Volume<Window>, a: &Args, path: &str) -> Result<(), String> {
    let entry = find(vol, path)?;
    if entry.is_directory() {
        return Err(format!("{path}: is a directory"));
    }
    let report = vol
        .file_report(&entry)
        .map_err(|e| format!("{path}: {e}"))?;
    let cap = cap(a);
    if u64::from(entry.size()) > cap {
        return Err(format!(
            "{path}: {} bytes is over the cap of {cap} bytes; raise it explicitly with --max-bytes",
            entry.size()
        ));
    }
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

fn extract_cmd(vol: &Volume<Window>, a: &Args, path: &str, dest: &str) -> Result<(), String> {
    let entry = if is_root(path) {
        None
    } else {
        Some(find(vol, path)?)
    };
    let s = extract::extract(vol, entry.as_ref(), Path::new(dest), cap(a))?;
    eprintln!(
        "extracted {} files and {} directories ({} bytes) to {dest}",
        s.files, s.directories, s.bytes
    );
    Ok(())
}
