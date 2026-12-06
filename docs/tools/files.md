# Files and archives

17 tools.

- [`batch-rename`](#batch-rename): Rename many files with a pattern, find and replace, numbering and case changes; previews unless apply is set
- [`contact-sheet`](#contact-sheet): Make a contact sheet: a grid of labeled thumbnails of many images in one picture
- [`decrypt-file`](#decrypt-file): Decrypt a file made by encrypt-file; a wrong password is reported and nothing is written
- [`duplicate-files`](#duplicate-files): Find identical files in a folder by size, then by BLAKE3 hash
- [`encrypt-file`](#encrypt-file): Encrypt a file with a password using AES-256-GCM and Argon2id, streaming in chunks
- [`file-compare`](#file-compare): Compare two files byte for byte and report the first difference
- [`file-hash`](#file-hash): Compute MD5, SHA-1, SHA-2, SHA-3, BLAKE3 or CRC32 checksums of files, and verify them against an expected digest
- [`file-inspector`](#file-inspector): Show a file's size, real type from its content, MIME, timestamps, permissions and hashes
- [`file-type-detector`](#file-type-detector): Detect file types from magic bytes rather than the extension, and flag mismatched extensions
- [`folder-inspector`](#folder-inspector): Walk a folder and report totals by type and extension, the largest files and the deepest paths
- [`hex-viewer`](#hex-viewer): Hex dump part of a file with offsets and an ASCII column, and search for text or bytes
- [`tar-create`](#tar-create): Create a .tar or .tar.gz archive from files and folders
- [`tar-extract`](#tar-extract): Extract a .tar or .tar.gz archive safely: entries that escape the folder are refused and existing files are kept unless overwrite is set
- [`tar-list`](#tar-list): List the entries of a .tar or .tar.gz archive and check that it reads cleanly
- [`zip-create`](#zip-create): Create a ZIP archive from files and folders, keeping folder structure, permissions and dates
- [`zip-extract`](#zip-extract): Extract a ZIP archive safely: entries that escape the folder are refused and existing files are kept unless overwrite is set
- [`zip-list`](#zip-list): List the entries of a ZIP archive with sizes and compression ratios, and test their integrity

## batch-rename

Rename many files with a pattern, find and replace, numbering and case changes; previews unless apply is set

```bash
kimoyo batch-rename <file>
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

Writes files.

Aliases: `bulk-rename`, `file-renamer`.

## contact-sheet

Make a contact sheet: a grid of labeled thumbnails of many images in one picture

```bash
kimoyo contact-sheet <file>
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

Writes files.

## decrypt-file

Decrypt a file made by encrypt-file; a wrong password is reported and nothing is written

```bash
kimoyo decrypt-file <file> --password "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Encrypted file |
| `password` or `password_file` | text, 1 to 1024 characters | yes |  | Password the data was encrypted with; a trailing newline is ignored |
| `output` | output path | no |  | Decrypted file to write (default: the input name without .enc) |

Writes files.

Aliases: `file-decryption`, `aes-file-decrypt`.

## duplicate-files

Find identical files in a folder by size, then by BLAKE3 hash

```bash
kimoyo duplicate-files <folder>
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing folder | yes |  | Folder to scan |
| `min_size` | integer, 0 to 1099511627776 | no | `1` | Ignore files smaller than this many bytes |
| `skip_hidden` | boolean | no | `false` | Ignore files and folders whose names start with a dot |

Aliases: `duplicate-file-finder`, `find-duplicates`.

## encrypt-file

Encrypt a file with a password using AES-256-GCM and Argon2id, streaming in chunks

```bash
kimoyo encrypt-file <file> --password "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | File to encrypt |
| `password` or `password_file` | text, 8 to 1024 characters | yes |  | Password to encrypt with, 8 to 1024 characters; a trailing newline is ignored |
| `output` | output path | no |  | Encrypted file to write (default: the input name plus .enc) |

Writes files.

Aliases: `file-encryption`, `aes-file-encrypt`.

## file-compare

Compare two files byte for byte and report the first difference

```bash
kimoyo file-compare <file>
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | 2 to 2 paths to existing files | yes |  | The two files to compare |

Aliases: `binary-diff`, `file-diff`.

## file-hash

Compute MD5, SHA-1, SHA-2, SHA-3, BLAKE3 or CRC32 checksums of files, and verify them against an expected digest

```bash
kimoyo file-hash <file>
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | 1 to 1000 paths to existing files | yes |  | Files to hash |
| `algorithm` | one of: md5, sha1, sha224, sha256, sha384, sha512, sha3-256, sha3-384, sha3-512, blake3, crc32, all | no |  | Hash algorithm, or all (default: sha256, or every algorithm matching the expected digest's length) |
| `expected` | text, 8 to 200 characters | no |  | Expected digest in hex to verify against |

Aliases: `checksum-calculator`, `checksum-verifier`, `md5-checksum`, `sha256-checksum`.

## file-inspector

Show a file's size, real type from its content, MIME, timestamps, permissions and hashes

```bash
kimoyo file-inspector <file>
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | File to inspect |
| `skip_hashes` | boolean | no | `false` | Do not hash the file (faster for very large files) |

Aliases: `file-info`, `file-metadata-viewer`.

## file-type-detector

Detect file types from magic bytes rather than the extension, and flag mismatched extensions

```bash
kimoyo file-type-detector <file>
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | 1 to 1000 paths to existing files | yes |  | Files to check |

Aliases: `mime-type-detector`, `file-signature-checker`.

## folder-inspector

Walk a folder and report totals by type and extension, the largest files and the deepest paths

```bash
kimoyo folder-inspector <folder>
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing folder | yes |  | Folder to analyze |
| `top` | integer, 1 to 1000 | no | `10` | How many largest files and deepest paths to list |
| `max_depth` | integer, 1 to 1000 | no |  | Only descend this many folder levels |
| `skip_hidden` | boolean | no | `false` | Ignore files and folders whose names start with a dot |

Aliases: `file-size-analyzer`, `disk-usage-analyzer`.

## hex-viewer

Hex dump part of a file with offsets and an ASCII column, and search for text or bytes

```bash
kimoyo hex-viewer <file>
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | File to dump |
| `offset` | integer, 0 to 1099511627776 | no |  | Byte offset to start at (default: 0, or the first match when searching) |
| `length` | integer, 1 to 1048576 | no | `256` | Bytes to show |
| `width` | integer, 4 to 64 | no | `16` | Bytes per row |
| `find` | text, 1 to 512 characters | no |  | Text to search for; prefix with hex: to search bytes, e.g. hex:89504e47 |

Aliases: `hex-dump`.

## tar-create

Create a .tar or .tar.gz archive from files and folders

```bash
kimoyo tar-create a b c
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | list of 1 to 1000 strings | yes |  | Files and folders to add |
| `compression` | one of: gzip, none | no | `gzip` | gzip for .tar.gz, none for a plain .tar |
| `level` | integer, 1 to 9 | no | `6` | Gzip level from 1 (fastest) to 9 (smallest) |
| `output` | output path | no |  | Archive to write (default: next to the first input, named after it) |

Writes files.

Aliases: `tar-gz-create`, `tarball`.

## tar-extract

Extract a .tar or .tar.gz archive safely: entries that escape the folder are refused and existing files are kept unless overwrite is set

```bash
kimoyo tar-extract <file>
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Tar archive, plain or gzip-compressed |
| `overwrite` | boolean | no | `false` | Replace files that already exist in the destination |
| `output` | output path | no |  | Destination folder (default: next to the archive, named after it) |

Writes files.

Aliases: `untar`.

## tar-list

List the entries of a .tar or .tar.gz archive and check that it reads cleanly

```bash
kimoyo tar-list <file>
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Tar archive, plain or gzip-compressed |

Aliases: `tar-browser`.

## zip-create

Create a ZIP archive from files and folders, keeping folder structure, permissions and dates

```bash
kimoyo zip-create a b c
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | list of 1 to 1000 strings | yes |  | Files and folders to add |
| `level` | integer, 0 to 9 | no | `6` | Deflate level from 1 (fastest) to 9 (smallest); 0 stores without compression |
| `output` | output path | no |  | Archive to write (default: next to the first input, named after it) |

Writes files.

Aliases: `zip-files`, `zip-folder`.

## zip-extract

Extract a ZIP archive safely: entries that escape the folder are refused and existing files are kept unless overwrite is set

```bash
kimoyo zip-extract <file>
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

```bash
kimoyo zip-list <file>
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | ZIP archive |
| `test` | boolean | no | `false` | Decompress every entry and check its CRC-32 |

Aliases: `zip-tool`, `zip-browser`, `zip-test`.
