# Limitations

Kimoyo handles every format with Rust code compiled into one binary, and it never calls out to ffmpeg, ImageMagick, Ghostscript, qpdf or any other program. That keeps it small, offline and easy to install, but it also means a format is supported only when a mature pure-Rust implementation exists. This page lists what Kimoyo does not do, or does only partly, so you can tell before you reach for a tool. [Supported formats](formats.md) lists what is supported.

## Video

Video is handled at the container level only. Kimoyo parses and rewrites MP4, MOV, M4V and 3GP files without decoding a single frame.

What works, without re-encoding the video stream:

- `video-inspector`: duration, tracks, codecs, resolution, frame rate, bitrate, rotation and creation time.
- `video-trim`: cut a clip. The default `--start-mode exact` uses an edit list, so frames back to the previous keyframe are stored in the file but hidden. Players that ignore edit lists show those frames; `--start-mode keyframe` moves the start back to the keyframe instead.
- `mute-video`: drop the audio track.
- `video-rotate`: rotate or mirror by setting the display matrix. Players that ignore the matrix show the original orientation.
- `video-speed`: rescale timestamps. The video stream is untouched, but with the default `--audio keep` the soundtrack is decoded, time-stretched and written as 16-bit PCM in a `.mov` file, so the audio is re-encoded and the file grows. `--audio drop` removes the soundtrack instead.
- `extract-audio`: decode the soundtrack to WAV, FLAC or AIFF, or copy it unchanged to M4A.

What does not work:

- Re-encoding, transcoding or compressing video, changing resolution or frame rate, cropping, scaling, burning in subtitles, extracting frames or making thumbnails, and converting to GIF. All of these need a video decoder, and no pure-Rust H.264 or HEVC decoder is mature enough yet.
- Other containers: WebM, MKV, AVI, FLV, MPEG-TS and the rest are rejected with `is not an MP4, MOV, M4V or 3GP file`. (The audio tools can still decode the audio inside MKV and WebM when it is a supported codec.)
- Fragmented MP4 (fMP4, DASH, CMAF), as produced by some streaming tools and screen recorders.
- MP4 files that store sample sizes in compact `stz2` tables.
- Files with no `moov` index, such as a recording that was cut off before it finished.

## Audio

Decoding uses Symphonia and covers WAV, MP3 (and MP1/MP2), AAC and M4A, ALAC, FLAC, Ogg Vorbis, AIFF, CAF and ADPCM, in WAV, AIFF, CAF, Ogg, MP4 and MKV/WebM containers.

- Opus is not decoded, so most `.opus` files and the audio of most WebM videos cannot be read. WMA, AC-3 and other codecs outside that list are not supported either.
- Audio is written only as uncompressed WAV or AIFF or as lossless FLAC, at 16-bit, 24-bit or 32-bit float. There is no MP3, AAC, Ogg or Opus encoder, so a conversion from MP3 produces a much larger file. The one exception is `extract-audio --format m4a`, which copies a video's existing audio track byte for byte.
- Lossy sources are decoded to 16-bit by default (`--bits auto`). Converting them to FLAC or WAV preserves the decoded sound but cannot restore what the lossy codec removed.
- `audio-converter` and the editing tools read the audio track of MP4 and MOV videos, but write audio files, never video.

## Images

- AVIF input is not supported. HEIC/HEIF (the iPhone default), JPEG XL, camera RAW formats (CR2, NEF, ARW, DNG) and PSD are not read either. Export to JPEG or PNG first.
- WebP output is always lossless. That suits graphics and screenshots, but a photo converted to WebP is usually larger than the JPEG it came from. Use JPEG output (with `--quality`) when size matters.
- DDS files can be read but not written.
- Output formats are PNG, JPEG, WebP (lossless), GIF, BMP, TIFF, ICO, QOI, TGA, PPM, HDR and farbfeld. There is no AVIF, HEIC or JPEG XL output.
- `remove-background` and `green-screen-remover` key out a flat or chroma color. They are not AI subject segmentation, so a busy background stays.
- Text drawn into images, SVG renders and generated graphics uses the bundled Geist fonts. SVG text that asks for other fonts falls back to them.

## PDF

- `pdf-sign` places a signature image or typed signature on the page. It is a visual signature, not a cryptographic digital signature: it carries no certificate, does not prove who signed and does not detect later edits.
- `docx-to-pdf` keeps headings, paragraphs, lists, tables, bold, italic and strikethrough. It does not reproduce Word's exact layout: images, headers and footers, columns, text boxes, comments and the document's own fonts are not carried over.
- `pptx-to-pdf` makes one page per slide with the slide's text and tables. Pictures, charts, backgrounds, themes and animations are not drawn, and the slide's visual design is not reproduced. Text inside text boxes and shapes is kept.
- `markdown-to-pdf` typesets headings, lists, tables, code, quotes and links. Images in the Markdown are not embedded; they appear as `[image: ...]` text.
- PDFs that Kimoyo creates (from text, Markdown, DOCX, PPTX, invoices and the like) use the bundled Geist fonts, which cover Latin and Cyrillic. Characters the fonts lack, such as Chinese, Japanese, Korean, Arabic, Devanagari and emoji, print as `?`.
- `pdf-to-text`, `pdf-to-html` and `pdf-word-count` extract the text that is stored in the PDF. There is no OCR, so a scanned PDF made of page images yields no text.
- `pdf-to-html` converts text into headings and paragraphs. It does not keep the page layout, images or styling.
- Password-protected PDFs need their password: pass `--password` where the tool has it, or run `pdf-unlock` first. `pdf-unlock` removes protection only from a PDF you can open; it does not crack passwords.
- `pdf-compress` with `--level lossless` leaves images untouched, so a PDF made of photos may barely shrink. `balanced` and `strong` downsample and recompress photos, which loses detail.
- Rendering (`pdf-to-image`, `pdf-screenshot`, the pixel mode of `pdf-compare`) uses a pure-Rust renderer. Most documents render faithfully, but complex PDFs can differ from Acrobat or a browser.

## Input limits

Kimoyo checks every argument before a tool runs, on the CLI and over MCP alike. The defaults are:

| Input | Limit |
| --- | --- |
| Size of one input file | 2 GiB |
| Input files per call | 1,000 |
| Long text arguments (and files read with `--<name>-file`) | 16,777,216 characters |
| Short text arguments, such as names, colors and passwords | 2,000 characters |
| Paths | 4,096 bytes |
| List arguments | 10,000 items, each at most 2,000 characters |

Many tools set tighter bounds where they make sense, for example 1 to 2,900 characters for `qr-generator` text or 1 to 20,000 pixels for `image-resize`. `kimoyo <tool> --help` and `kimoyo describe <tool>` show each argument's range, and the [tool reference](tools/README.md) lists them all.

Text read from a file must be UTF-8. Most tools read the whole input into memory, so a large file needs that much free RAM, and more for formats that are decoded (an image is held as raw pixels, audio as samples).

## CLI and MCP

- Browser-only tools from the website, such as the screen and webcam recorders, playgrounds and live timers, have no CLI or MCP equivalent, because they need a screen, a camera or a running page.
- Tools that write files never replace an existing file unless you name it with `-o`. That is deliberate, but it means repeated runs leave `-2`, `-3` copies behind.
- The MCP server speaks the stdio transport only. The agent has to run on the same machine and start `kimoyo mcp` itself; there is no HTTP or remote mode.
- Over MCP, relative paths resolve against the folder the agent started the server in, not the folder the agent is currently thinking about. Use absolute paths when in doubt.
- `kimoyo mcp install` knows six agents: Claude Code, Codex, Cursor, VS Code, Windsurf and Gemini CLI. Other clients need the entry added by hand from `kimoyo mcp install --print`. It also cannot edit a config file that contains comments or trailing commas.

## Platforms

Prebuilt binaries cover macOS (Apple silicon and Intel), Linux (x86_64 and arm64) and Windows (x86_64). Windows on arm64, 32-bit systems and the BSDs have no prebuilt binary and need `cargo install kimoyo` with Rust 1.100.1 or later. The shell installer supports macOS and Linux only. See [Installation](installation.md).
