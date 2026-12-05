# fatkit-cli

A command-line tool to look inside a raw FAT12, FAT16 or FAT32 volume image without mounting it, built on
[`fatkit`](..). The image is opened read-only through positioned reads and is never loaded whole. There is no command
that writes to, repairs or formats a volume. No dependencies at all (arguments are parsed by hand).

```text
fatkit-cli info    <image>                  type, geometry, serial number, label
fatkit-cli ls      <image> [path]           list a directory; -r lists the whole tree
fatkit-cli stat    <image> <path>           everything the volume records about one entry
fatkit-cli cat     <image> <path>           write a file to standard output
fatkit-cli extract <image> <path> <dest>    copy a file or a directory tree to a new place on this machine

options:  --offset N  --length N  (the volume inside a larger raw image)
          --json                  (info, ls, stat)
          -r, --recursive         (ls)
          --max-bytes N           (cat, extract: raise the output cap; K, M, G suffixes)
```

- **Long names** are shown; a short alias is shown beside it as `[ALONGN~1.TXT]` (and as `short_name` in JSON).
- **`--json`** prints one JSON value. Times are `YYYY-MM-DDThh:mm:ss` in the volume's local time (FAT stores no time
  zone); a missing time is `null`.
- **The cap.** `cat` and `extract` refuse, before writing anything, to produce more than 16 MiB. `--max-bytes` raises it
  explicitly.
- **`extract` never overwrites**: the destination must not exist, files are created new, names from the volume are
  cleaned (path separators, control characters, trailing dots and spaces and Windows device names are replaced), and
  two names that clean to the same name stop the extraction with an error.
- Names printed for people have control characters escaped, so a hostile volume cannot drive the terminal.
- Exit status is 0 on success and 1 on a usage error or a volume it refuses; it does not panic on hostile input.

## Plan and status

| Feature | State |
|---|---|
| `info`, `ls` (with `-r`), `stat`, `cat`, `extract`; human and JSON output; output cap with explicit raise; long names | **Done and tested** (`ROADMAP.md`, rows `fat.cli.*`; unit tests, tests that run the binary on a hand-built volume, and an env-gated test that extracts the dosfstools-made FAT12/16/32 volumes and compares every file) |
| Never panics on hostile input; bounded output and memory | **Done**: about 400 one-byte-damaged volumes through `ls -r --json` and `extract` exit 0 or 1 |
| Open a partition of a VHDX or a partitioned disk image by path | **Not done**: needs `vhdkit` and `diskkit`, separate repositories; a path dependency would break a clone of this repository, so it waits until they are published or vendored. Until then, `--offset` and `--length` with a raw volume |
| Search by name (`find`), tree view, extraction of timestamps and attributes onto the extracted files | Not planned for the first release |
| Writing, repair, format | Out of scope for this tool and for `fatkit` |

`publish = false`: nothing here has been published.
