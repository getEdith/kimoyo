# Files and archives

21 tools.

- [`batch-rename`](#batch-rename): Rename many files with a pattern, find and replace, numbering and case changes; previews unless apply is set
- [`compress-file`](#compress-file): Compress single files with gzip, xz, bzip2 or zstd, streaming with bounded memory
- [`contact-sheet`](#contact-sheet): Make a contact sheet: a grid of labeled thumbnails of many images in one picture
- [`decompress-file`](#decompress-file): Decompress gzip, xz, bzip2 or zstd files, detecting the format from the content; a corrupt or truncated stream is reported and nothing is written
- [`decrypt-file`](#decrypt-file): Decrypt a file made by encrypt-file; a wrong password is reported and nothing is written
- [`duplicate-files`](#duplicate-files): Find identical files in a folder by size, then by BLAKE3 hash
- [`encrypt-file`](#encrypt-file): Encrypt a file with a password using AES-256-GCM and Argon2id, streaming in chunks
- [`file-compare`](#file-compare): Compare two files byte for byte and report the first difference
- [`file-hash`](#file-hash): Compute MD5, SHA-1, SHA-2, SHA-3, BLAKE3, CRC32 or xxHash checksums of files in parallel, and verify them against an expected digest
- [`file-inspector`](#file-inspector): Show a file's size, real type from its content, MIME, timestamps, permissions and hashes
- [`file-thumbnail`](#file-thumbnail): Make a thumbnail that fits a box from any image, SVG, PDF, video, audio, Word (.docx) or PowerPoint (.pptx) file: a picture's first frame, a document page, a video's poster frame or an audio waveform
- [`file-type-detector`](#file-type-detector): Detect file types from magic bytes rather than the extension, and flag mismatched extensions
- [`folder-compare`](#folder-compare): Compare two folders byte by byte and list what is only in one, changed or identical
- [`folder-inspector`](#folder-inspector): Walk a folder and report totals by type and extension, the largest files and the deepest paths
- [`hex-viewer`](#hex-viewer): Hex dump part of a file with offsets and an ASCII column, and search for text or bytes
- [`tar-create`](#tar-create): Create a .tar, .tar.gz, .tar.xz, .tar.bz2 or .tar.zst archive from files and folders
- [`tar-extract`](#tar-extract): Extract a tar archive (plain, .tar.gz, .tar.xz, .tar.bz2 or .tar.zst) safely: entries that escape the folder are refused and existing files are kept unless overwrite is set
- [`tar-list`](#tar-list): List the entries of a tar archive, plain or compressed with gzip, xz, bzip2 or zstd, and check that it reads cleanly
- [`zip-create`](#zip-create): Create a ZIP archive from files and folders, keeping folder structure, permissions and dates
- [`zip-extract`](#zip-extract): Extract a ZIP archive safely: entries that escape the folder are refused and existing files are kept unless overwrite is set
- [`zip-list`](#zip-list): List the entries of a ZIP archive with sizes and compression ratios, and test their integrity

## batch-rename

Rename many files with a pattern, find and replace, numbering and case changes; previews unless apply is set

Lowercase every extension:

```bash
kimoyo batch-rename photo.jpg photo.png --ext-case lower
```

Number files in name order:

```bash
kimoyo batch-rename photo.jpg photo.png animation.gif --pattern 'holiday-{n:03}{ext}'
```

Regex replace and change case:

```bash
kimoyo batch-rename data.csv data.json --find '^data$' --replace export --regex --case upper
```

Over MCP (`run_tool`):

```json
{
  "name": "batch-rename",
  "arguments": {
    "input": [
      "photo.jpg",
      "photo.png"
    ],
    "ext_case": "lower"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | 1 to 1000 paths to existing files | yes |  | Files to rename |
| `pattern` | text, 1 to 255 characters | no | `{name}{ext}` | New name. Tokens: {name} name without extension, {ext} extension with its dot, {n} counter, {n:03} zero-padded counter, {date} modified date, {parent} folder name |
| `find` | text, 1 to 255 characters | no |  | Text to replace inside {name} |
| `replace` | text, 0 to 255 characters | no | `` | Replacement for `find`; with regex, $1 refers to a group |
| `regex` | boolean | no | `false` | Treat `find` as a regular expression |
| `ignore_case` | boolean | no | `false` | Match `find` regardless of case |
| `case` | one of: keep, lower, upper, title, kebab, snake | no | `keep` | Change the case of {name} |
| `ext_case` | one of: keep, lower, upper | no | `keep` | Change the case of {ext} |
| `start` | integer, 0 to 1000000000 | no | `1` | First counter value |
| `step` | integer, 1 to 1000000 | no | `1` | Counter increment |
| `sort` | one of: name, given, modified, size | no | `name` | Order in which the counter is assigned |
| `apply` | boolean | no | `false` | Actually rename the files; without it only a preview is shown |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `bulk-rename`, `file-renamer`.

## compress-file

Compress single files with gzip, xz, bzip2 or zstd, streaming with bounded memory

Gzip a file:

```bash
kimoyo compress-file notes.txt -o out/notes.txt.gz
```

Smallest xz of several files:

```bash
kimoyo compress-file data.csv data.json --format xz --level 9 -o out
```

bzip2 a file:

```bash
kimoyo compress-file notes.txt --format bzip2 -o out/notes.txt.bz2
```

Over MCP (`run_tool`):

```json
{
  "name": "compress-file",
  "arguments": {
    "input": [
      "notes.txt"
    ],
    "output": "out/notes.txt.gz"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | 1 to 1000 paths to existing files | yes |  | Files to compress; each becomes its own compressed file |
| `format` | one of: gzip, xz, bzip2, zstd | no | `gzip` | Compression format |
| `level` | integer, 1 to 9 | no | `6` | Level from 1 (fastest) to 9 (smallest); xz stops at preset 6 to stay under 100 MB of memory and zstd always uses its fast level |
| `output` | output path | no |  | Compressed file to write, or a folder when several inputs are given (default: the input name plus .gz, .xz, .bz2 or .zst) |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `gzip`, `xz-compress`, `bzip2-compress`, `zstd-compress`, `file-compressor`.

## contact-sheet

Make a contact sheet: a grid of labeled thumbnails of many images in one picture

Labeled sheet with a title:

```bash
kimoyo contact-sheet photo.png photo.jpg logo.png animation.gif --columns 2 --thumb 160 --title 'Shoot 2026-12-06' -o out/sheet.png
```

Thumbnails only:

```bash
kimoyo contact-sheet photo.png photo.jpg logo.png --columns 3 --thumb 120 --gap 8 --no-labels -o out/strip.jpg
```

Over MCP (`run_tool`):

```json
{
  "name": "contact-sheet",
  "arguments": {
    "input": [
      "photo.png",
      "photo.jpg",
      "logo.png",
      "animation.gif"
    ],
    "columns": 2,
    "thumb": 160,
    "title": "Shoot 2026-12-06",
    "output": "out/sheet.png"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | 1 to 500 paths to existing files | yes |  | Images to include |
| `columns` | integer, 1 to 20 | no | `4` | Thumbnails per row |
| `thumb` | integer, 32 to 1024 | no | `240` | Thumbnail box size in pixels |
| `gap` | integer, 0 to 200 | no | `16` | Space between thumbnails in pixels |
| `no_labels` | boolean | no | `false` | Leave out the file names |
| `title` | text, 1 to 200 characters | no |  | Heading at the top of the sheet |
| `background` | text, 1 to 32 characters | no | `white` | Sheet color |
| `output` | output path | no |  | Output image (default: PNG beside the first input) |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

## decompress-file

Decompress gzip, xz, bzip2 or zstd files, detecting the format from the content; a corrupt or truncated stream is reported and nothing is written

Gunzip a file:

```bash
kimoyo decompress-file notes.txt.gz -o out/notes.txt
```

Decompress into a folder:

```bash
kimoyo decompress-file notes.txt.gz -o out/
```

Over MCP (`run_tool`):

```json
{
  "name": "decompress-file",
  "arguments": {
    "input": [
      "notes.txt.gz"
    ],
    "output": "out/notes.txt"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | 1 to 1000 paths to existing files | yes |  | Compressed files (.gz, .tgz, .xz, .bz2, .zst and so on) |
| `output` | output path | no |  | File to write, or a folder when several inputs are given (default: the input name without its compression extension) |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `gunzip`, `unxz`, `bunzip2`, `zstd-decompress`, `file-decompressor`.

## decrypt-file

Decrypt a file made by encrypt-file; a wrong password is reported and nothing is written

Decrypt a file:

```bash
kimoyo decrypt-file secret.enc --password correct-horse -o out/notes.txt
```

Over MCP (`run_tool`):

```json
{
  "name": "decrypt-file",
  "arguments": {
    "input": "secret.enc",
    "password": "correct-horse",
    "output": "out/notes.txt"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Encrypted file |
| `password` or `password_file` | text, 1 to 1024 characters | yes |  | Password the data was encrypted with; a trailing newline is ignored |
| `output` | output path | no |  | Decrypted file to write (default: the input name without .enc) |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `file-decryption`, `aes-file-decrypt`.

## duplicate-files

Find identical files in a folder by size, then by BLAKE3 hash

Find identical files:

```bash
kimoyo duplicate-files project
```

Ignore small files:

```bash
kimoyo duplicate-files project --min-size 100
```

Over MCP (`run_tool`):

```json
{
  "name": "duplicate-files",
  "arguments": {
    "input": "project"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing folder | yes |  | Folder to scan |
| `min_size` | integer, 0 to 1099511627776 | no | `1` | Ignore files smaller than this many bytes |
| `skip_hidden` | boolean | no | `false` | Ignore files and folders whose names start with a dot |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `duplicate-file-finder`, `find-duplicates`.

## encrypt-file

Encrypt a file with a password using AES-256-GCM and Argon2id, streaming in chunks

Encrypt a file:

```bash
kimoyo encrypt-file notes.txt --password correct-horse -o out/notes.txt.enc
```

Over MCP (`run_tool`):

```json
{
  "name": "encrypt-file",
  "arguments": {
    "input": "notes.txt",
    "password": "correct-horse",
    "output": "out/notes.txt.enc"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | File to encrypt |
| `password` or `password_file` | text, 8 to 1024 characters | yes |  | Password to encrypt with, 8 to 1024 characters; a trailing newline is ignored |
| `output` | output path | no |  | Encrypted file to write (default: the input name plus .enc) |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `file-encryption`, `aes-file-encrypt`.

## file-compare

Compare two files byte for byte and report the first difference

Two different files:

```bash
kimoyo file-compare notes.txt notes.md
```

A file against itself:

```bash
kimoyo file-compare notes.txt notes.txt
```

Over MCP (`run_tool`):

```json
{
  "name": "file-compare",
  "arguments": {
    "input": [
      "notes.txt",
      "notes.md"
    ]
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | 2 to 2 paths to existing files | yes |  | The two files to compare |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `binary-diff`, `file-diff`.

## file-hash

Compute MD5, SHA-1, SHA-2, SHA-3, BLAKE3, CRC32 or xxHash checksums of files in parallel, and verify them against an expected digest

SHA-256 of a file:

```bash
kimoyo file-hash notes.txt
```

Every checksum of several files:

```bash
kimoyo file-hash notes.txt data.csv --algorithm all
```

Verify a download against its published digest:

```bash
kimoyo file-hash notes.txt --expected sha256:EE5F45811DFB6E6BE2B2C6E9E808CF026AF41849A8081DE6337E66A956A2FCF9
```

Over MCP (`run_tool`):

```json
{
  "name": "file-hash",
  "arguments": {
    "input": [
      "notes.txt"
    ]
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | 1 to 1000 paths to existing files | yes |  | Files to hash |
| `algorithm` | one of: md5, sha1, sha224, sha256, sha384, sha512, sha512-256, sha3-256, sha3-384, sha3-512, blake3, crc32, xxh64, xxh3-64, xxh3-128, all | no |  | Hash algorithm, or all (default: sha256, or every algorithm matching the expected digest's length) |
| `expected` | text, 8 to 200 characters | no |  | Expected digest in hex to verify against |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `checksum-calculator`, `checksum-verifier`, `md5-checksum`, `sha256-checksum`.

## file-inspector

Show a file's size, real type from its content, MIME, timestamps, permissions and hashes

Inspect a text file:

```bash
kimoyo file-inspector notes.txt
```

Inspect a large file without hashing:

```bash
kimoyo file-inspector photo.png --skip-hashes
```

Over MCP (`run_tool`):

```json
{
  "name": "file-inspector",
  "arguments": {
    "input": "notes.txt"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | File to inspect |
| `skip_hashes` | boolean | no | `false` | Do not hash the file (faster for very large files) |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `file-info`, `file-metadata-viewer`.

## file-thumbnail

Make a thumbnail that fits a box from any image, SVG, PDF, video, audio, Word (.docx) or PowerPoint (.pptx) file: a picture's first frame, a document page, a video's poster frame or an audio waveform

One size for a mixed set of files:

```bash
kimoyo file-thumbnail photo.jpg icon.svg report.pdf clip.mp4 voice.wav letter.docx --max-width 256 --max-height 256 -o out/thumbs
```

Second page of a PDF as JPEG:

```bash
kimoyo file-thumbnail report.pdf --max-width 400 --max-height 400 --page 2 -o out/page.jpg
```

Raw pixels of a video frame at 1 second:

```bash
kimoyo file-thumbnail clip.mp4 --max-width 96 --max-height 96 --time 1 -o out/poster.qoi
```

Enlarge an icon to fill the box:

```bash
kimoyo file-thumbnail icon.svg --max-width 600 --max-height 600 --upscale -o out/icon.png
```

Over MCP (`run_tool`):

```json
{
  "name": "file-thumbnail",
  "arguments": {
    "input": [
      "photo.jpg",
      "icon.svg",
      "report.pdf",
      "clip.mp4",
      "voice.wav",
      "letter.docx"
    ],
    "max_width": 256,
    "max_height": 256,
    "output": "out/thumbs"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | 1 to 1000 paths to existing files | yes |  | Files to make thumbnails of; one that cannot be read is reported in the result and does not stop the others |
| `max_width` | integer, 16 to 8192 | no | `512` | Largest thumbnail width in pixels |
| `max_height` | integer, 16 to 8192 | no | `512` | Largest thumbnail height in pixels |
| `upscale` | boolean | no | `false` | Enlarge a source that is smaller than the box; without it an SVG is drawn at most at its own size and a page at most at 72 dpi |
| `page` | integer, 1 to 100000 | no | `1` | Page of a PDF, .docx or .pptx file to draw |
| `password` | text, 1 to 256 characters | no |  | Password of an encrypted PDF |
| `time` | number, 0 to 86400 | no |  | Time of a video's poster frame in seconds, or as m:ss; past the end is the last frame (default: 10 percent into the video) |
| `format` | one of: png, jpeg, webp, qoi, pnm, farbfeld | no |  | Image format (default: from the output name, else png); WebP is lossless; qoi, pnm (binary P6) and farbfeld are simple pixel formats that need no image decoder; jpeg and pnm fill transparent areas with white |
| `quality` | integer, 1 to 100 | no | `90` | JPEG quality |
| `output` | output path | no |  | Output image, or a folder when several inputs are given |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `thumbnail-generator`, `quick-look`.

## file-type-detector

Detect file types from magic bytes rather than the extension, and flag mismatched extensions

Detect several files by content:

```bash
kimoyo file-type-detector photo.png photo.jpg report.pdf archive.zip
```

Over MCP (`run_tool`):

```json
{
  "name": "file-type-detector",
  "arguments": {
    "input": [
      "photo.png",
      "photo.jpg",
      "report.pdf",
      "archive.zip"
    ]
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | 1 to 1000 paths to existing files | yes |  | Files to check |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `mime-type-detector`, `file-signature-checker`.

## folder-compare

Compare two folders byte by byte and list what is only in one, changed or identical

Compare two folders:

```bash
kimoyo folder-compare project --right project
```

Leave out pictures and one subfolder:

```bash
kimoyo folder-compare project --right project --exclude '*.png' src/nested
```

Over MCP (`run_tool`):

```json
{
  "name": "folder-compare",
  "arguments": {
    "left": "project",
    "right": "project"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `left` | path to an existing folder | yes |  | First folder |
| `right` | path to an existing folder | yes |  | Second folder, compared with the first |
| `exclude` | list of 0 to 100 strings | no | `[".git",".DS_Store","node_modules",".build"]` | Glob patterns to skip on both sides, each up to 1024 bytes; a pattern with a slash matches the path inside the folder, any other matches the name at every level; an empty string skips nothing |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `folder-diff`, `compare-folders`.

## folder-inspector

Walk a folder and report totals by type and extension, the largest files and the deepest paths

Summarize a project folder:

```bash
kimoyo folder-inspector project
```

Only the top level, three largest:

```bash
kimoyo folder-inspector project --top 3 --max-depth 1
```

Over MCP (`run_tool`):

```json
{
  "name": "folder-inspector",
  "arguments": {
    "input": "project"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing folder | yes |  | Folder to analyze |
| `top` | integer, 1 to 1000 | no | `10` | How many largest files and deepest paths to list |
| `max_depth` | integer, 1 to 1000 | no |  | Only descend this many folder levels |
| `skip_hidden` | boolean | no | `false` | Ignore files and folders whose names start with a dot |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `file-size-analyzer`, `disk-usage-analyzer`.

## hex-viewer

Hex dump part of a file with offsets and an ASCII column, and search for text or bytes

First 32 bytes of a PNG:

```bash
kimoyo hex-viewer photo.png --length 32
```

Jump to the first match of a word:

```bash
kimoyo hex-viewer notes.txt --length 16 --find offline
```

Search for bytes:

```bash
kimoyo hex-viewer photo.png --width 8 --find hex:49454e44
```

Over MCP (`run_tool`):

```json
{
  "name": "hex-viewer",
  "arguments": {
    "input": "photo.png",
    "length": 32
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | File to dump |
| `offset` | integer, 0 to 1099511627776 | no |  | Byte offset to start at (default: 0, or the first match when searching) |
| `length` | integer, 1 to 1048576 | no | `256` | Bytes to show |
| `width` | integer, 4 to 64 | no | `16` | Bytes per row |
| `find` | text, 1 to 512 characters | no |  | Text to search for; prefix with hex: to search bytes, e.g. hex:89504e47 |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `hex-dump`.

## tar-create

Create a .tar, .tar.gz, .tar.xz, .tar.bz2 or .tar.zst archive from files and folders

Pack a folder as .tar.gz:

```bash
kimoyo tar-create project -o out/project.tar.gz
```

Plain .tar of loose files:

```bash
kimoyo tar-create notes.txt data.csv --compression none -o out/docs.tar
```

Over MCP (`run_tool`):

```json
{
  "name": "tar-create",
  "arguments": {
    "input": [
      "project"
    ],
    "output": "out/project.tar.gz"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | list of 1 to 1000 strings | yes |  | Files and folders to add |
| `compression` | one of: gzip, xz, bzip2, zstd, none | no | `gzip` | gzip for .tar.gz, xz for .tar.xz, bzip2 for .tar.bz2, zstd for .tar.zst, none for a plain .tar |
| `level` | integer, 1 to 9 | no | `6` | Compression level from 1 (fastest) to 9 (smallest) |
| `output` | output path | no |  | Archive to write (default: next to the first input, named after it) |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `tar-gz-create`, `tar-xz-create`, `tar-zst-create`, `tarball`.

## tar-extract

Extract a tar archive (plain, .tar.gz, .tar.xz, .tar.bz2 or .tar.zst) safely: entries that escape the folder are refused and existing files are kept unless overwrite is set

Extract into a folder:

```bash
kimoyo tar-extract archive.tar.gz -o out/unpacked
```

Over MCP (`run_tool`):

```json
{
  "name": "tar-extract",
  "arguments": {
    "input": "archive.tar.gz",
    "output": "out/unpacked"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Tar archive, plain or compressed with gzip, xz, bzip2 or zstd |
| `overwrite` | boolean | no | `false` | Replace files that already exist in the destination |
| `output` | output path | no |  | Destination folder (default: next to the archive, named after it) |

Writes files.

Aliases: `untar`.

## tar-list

List the entries of a tar archive, plain or compressed with gzip, xz, bzip2 or zstd, and check that it reads cleanly

List a tarball:

```bash
kimoyo tar-list archive.tar.gz
```

Over MCP (`run_tool`):

```json
{
  "name": "tar-list",
  "arguments": {
    "input": "archive.tar.gz"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Tar archive, plain or compressed with gzip, xz, bzip2 or zstd |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `tar-browser`.

## zip-create

Create a ZIP archive from files and folders, keeping folder structure, permissions and dates

Zip a folder:

```bash
kimoyo zip-create project -o out/project.zip
```

Smallest archive of two files:

```bash
kimoyo zip-create notes.txt data.csv --level 9 -o out/docs.zip
```

Store without compression:

```bash
kimoyo zip-create photo.png --level 0 -o out/photo.zip
```

Over MCP (`run_tool`):

```json
{
  "name": "zip-create",
  "arguments": {
    "input": [
      "project"
    ],
    "output": "out/project.zip"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | list of 1 to 1000 strings | yes |  | Files and folders to add |
| `level` | integer, 0 to 9 | no | `6` | Deflate level from 1 (fastest) to 9 (smallest); 0 stores without compression |
| `output` | output path | no |  | Archive to write (default: next to the first input, named after it) |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `zip-files`, `zip-folder`.

## zip-extract

Extract a ZIP archive safely: entries that escape the folder are refused and existing files are kept unless overwrite is set

Extract into a folder:

```bash
kimoyo zip-extract archive.zip -o out/unpacked
```

Over MCP (`run_tool`):

```json
{
  "name": "zip-extract",
  "arguments": {
    "input": "archive.zip",
    "output": "out/unpacked"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | ZIP archive |
| `overwrite` | boolean | no | `false` | Replace files that already exist in the destination |
| `output` | output path | no |  | Destination folder (default: next to the archive, named after it) |

Writes files.

Aliases: `unzip`, `zip-extractor`.

## zip-list

List the entries of a ZIP archive with sizes and compression ratios, and test their integrity

List a ZIP:

```bash
kimoyo zip-list archive.zip
```

Test every entry's CRC:

```bash
kimoyo zip-list archive.zip --test
```

Over MCP (`run_tool`):

```json
{
  "name": "zip-list",
  "arguments": {
    "input": "archive.zip"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | ZIP archive |
| `test` | boolean | no | `false` | Decompress every entry and check its CRC-32 |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `zip-tool`, `zip-browser`, `zip-test`.
