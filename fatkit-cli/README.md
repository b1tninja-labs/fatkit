# fatkit-cli

A small command-line front end for [`fatkit`](..): look inside a raw FAT12, FAT16 or FAT32 volume image without
mounting it. The image is opened read-only through positioned reads and is never loaded whole or written.

```text
fatkit-cli [--offset N] [--length N] info <image>
fatkit-cli [--offset N] [--length N] ls   <image> [path]
fatkit-cli [--offset N] [--length N] cat  <image> <path>
```

- `info` prints the volume's type, geometry, serial number and label.
- `ls` lists a directory (the root by default): kind, size, last-write time and name.
- `cat` writes a file's bytes to standard output.
- `--offset` and `--length` (bytes) select a volume inside a larger raw disk image. The tool does not read partition
  tables or container formats such as VHDX.

Paths use `/` or `\` and are case-insensitive. Exit status is 0 on success, 1 on a usage error or a volume it refuses.
