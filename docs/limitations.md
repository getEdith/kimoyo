# Limitations

Kimoyo handles every format with Rust code compiled into one binary, and it never calls out to ffmpeg, ImageMagick, Ghostscript, qpdf or any other program. That keeps it small, offline and easy to install, but it also means a format is supported only when a mature pure-Rust implementation exists. This page lists what Kimoyo does not do, or does only partly, so you can tell before you reach for a tool. [Supported formats](formats.md) lists what is supported.

## Video

Kimoyo reads MP4, MOV, M4V, 3GP, fragmented MP4, MKV, WebM, AVI, MPEG transport streams, MPEG program streams, Ogg and raw DV, and decodes
H.264,
HEVC,
AV1,
VP8,
VP9,
MPEG-1,
MPEG-2,
MPEG-4 Part 2,
H.263,
Apple ProRes,
Motion JPEG,
DV,
uncompressed 4:2:2 (v210, 2vuy),
FFV1,
Theora,
Apple Animation,
PNG frames
and Ut Video with pure-Rust decoders. It writes H.264 and AV1 with pure-Rust encoders. HEVC (Main and Main 10, in MP4 or MOV) and Apple ProRes (422 Proxy, 422 LT, 422, 422 HQ and 4444, in MOV) are written only on macOS, by Apple's VideoToolbox framework that comes with the system. Kimoyo has no software encoder for either, so on Linux and Windows asking `video-converter`, `video-compress` or the re-encodes of `video-trim`, `video-rotate`, `video-speed` and `video-concat` for them fails with an error that names the codec and the system, and nothing falls back to H.264.

On macOS, 8-bit 4:2:0 H.264 and 8-bit or 10-bit 4:2:0 HEVC are decoded by VideoToolbox's hardware decoder, which gives the same pictures as the pure-Rust decoders, sample for sample. Kimoyo keeps at most a few hardware sessions open at once and decodes the rest in software; a stream the hardware refuses (4:2:2, 4:4:4, H.264 High 10) or that fails partway is decoded in software, resuming from the last keyframe. The `video_decoder` result field says which ran. Set `KIMOYO_HW_DECODE=0` to decode everything in software.

- MPEG-4 Part 2 is decoded in its Simple and Advanced Simple profiles (Xvid, DivX, H.263 short header); the Studio profiles and arbitrary-shaped objects are refused. H.263 is decoded in its baseline form, as phones recorded it; H.263+ (version 2, with an extended picture header) is refused. Motion JPEG is decoded when its frames are baseline or extended 8-bit JPEG; progressive, lossless and 12-bit frames, and interlaced files that store two fields per frame, are refused. DV is decoded at 25 Mb/s 4:1:1 (NTSC DV, DVCPRO), 25 Mb/s 4:2:0 (PAL DV from camcorders) and 50 Mb/s 4:2:2 (DVCPRO 50); DVCPRO HD is refused, and the sound inside DV frames is read only in its 48 kHz 16-bit mode, so other modes show as a track Kimoyo cannot decode. `video-inspector` still reports these tracks.
- Apple Animation is decoded in every depth QuickTime defines. A QuickTime index compressed with anything but zlib is refused. Ut Video is decoded in its classic 8-bit forms (ULY0, ULY2, ULY4, ULRG, ULRA); the BT.709 (ULH), 10-bit (UQ) and pro (UM) forms are refused. CorePNG (PNG1) streams, whose frames are deltas, are not decoded. Alpha channels in these and in FFV1 and PNG are dropped.
- H.264 with separate colour planes (4:4:4 coded as three monochrome pictures) is not decoded; regular High 4:4:4 Predictive, including lossless, is. Monochrome HEVC is not decoded either.
- H.264 and AV1 output is 8-bit 4:2:0, so a source with 10 or 12 bits, including HDR video (PQ or HLG), loses the extra precision there, and the result says so in `warnings`. On macOS, HEVC and ProRes output from such a source stays at 10 bits (`bit_depth` auto): HEVC is Main 10 and ProRes gets 10-bit 4:2:2 (4:4:4 for ProRes 4444) pictures, and the colour primaries, transfer, matrix and range are written to the stream and the `colr` box. The re-encodes of `video-trim` (`upright`), `video-rotate` (`mode` pixels), `video-speed` (`upright`, or past `max_fps`) and `video-concat` (`mode` reencode) pick HEVC Main 10 on their own (`codec` auto) for a 10-bit or HDR source, or for a join with such a clip; elsewhere they write 8-bit H.264 and say so in `warnings`. 12-bit sources are rounded to 10 bits. Static HDR metadata (mastering display colour volume and content light level) is read from the source's `mdcv`, `clli`, `SmDm` and `CoLL` boxes (MP4, MOV), its Matroska `MasteringMetadata`, `MaxCLL` and `MaxFALL` elements, or, when the container has none, the HEVC SEI messages or AV1 metadata OBUs in the parameter sets or first keyframe. It is written unchanged: it is handed to the VideoToolbox encoder for HEVC and ProRes, written to `mdcv` and `clli` boxes in the MP4 and MOV sample entry, and to the Matroska elements in MKV and WebM output. The lossless tools (`video-remux`, `video-trim`, `video-rotate`, `mute-video`, `video-concat`, `video-speed` and the other copy paths) keep it too: an MP4 or MOV sample entry is copied as it is, and an MKV or WebM source, or an MPEG-TS stream whose HEVC SEI carries it, gets `mdcv` and `clli` boxes with the same values. VideoToolbox does not repeat it in HEVC SEI messages, so a player that reads only the raw HEVC stream, without the container, does not see it. A source without it gets none, and only the values the source carries are written; values that were never set stay unset. Dynamic metadata such as HDR10+ or Dolby Vision is not read or written, and H.264 SEI messages are not read. 10-bit sources in v210, FFV1 or Ut Video decode at 8 bits, so their 10-bit output carries 8 bits of detail.
- A video that does not say which color matrix it uses is read as BT.601 below 720 lines and as BT.709 from 720 lines up, and a re-encoded copy is labelled with the matrix that was used. An untagged video below 720 lines that really holds BT.709 colors therefore comes out with slightly shifted colors; nothing in the file tells the two apart. When an MP4 or MOV file and its video stream name different colors, the file's `colr` box decides the primaries, transfer and matrix and the stream decides the range; in MKV and WebM the stream decides all of them.
- `timeline-render` converts BT.601 videos (PAL, SMPTE C and the matrix alone) to BT.709, as clips and in the camera layer. There a video without color information counts as BT.601 with SMPTE C primaries when it is at most 704 pixels wide and 576 high, and as BT.709 otherwise. Edith Studio's own export left PAL and SMPTE C clips and small unlabelled clips unconverted, so the same project looks slightly different there.
- On Intel Macs, Display P3 clips in a timeline go through Apple's conversion, which can differ by up to 30 levels from Apple silicon.
- Re-encoded video is always video (limited) range: a full-range source is converted on the way.
- Re-encoded video always has even dimensions, which 4:2:0 requires. A source with an odd width or height (possible with 4:4:4, 4:2:2 and ProRes) is resampled one pixel smaller in that direction. The lossless tools keep the original size.
- Decoding is software only and runs slower than ffmpeg, especially for HEVC and AV1. A 6-second 720p clip re-encodes in tens of seconds on a busy laptop.
- `video-trim` with the default `--start-mode exact` uses an edit list, so frames back to the previous keyframe are stored in the file but hidden. The result reports them as `hidden_frames` with a warning; `--start-mode keyframe` moves the start back to the keyframe instead.
- `video-rotate` sets the display matrix. Players that ignore the matrix show the original orientation.
- `video-speed` with the default `--audio keep` decodes, time-stretches and writes the soundtrack as 16-bit PCM in a `.mov` file, so the file grows. `--audio drop` removes the soundtrack instead.
- The lossless tools (`video-trim`, `mute-video`, `video-rotate`, `video-speed`, `video-concat`) always write MP4 or MOV. MKV and WebM tracks that MP4 cannot hold (VP8, Vorbis, AC-3) and every AVI track are refused; re-encode with `video-converter` when the video codec is decodable.
- MKV tracks that use header compression or encryption (`ContentEncodings`) cannot be copied.
- In AVI files, `extract-audio` reads MP3, PCM, ADPCM, ADTS AAC, AC-3 and DTS soundtracks only.
- A video that changes size mid-stream, such as a browser screen recording of a resized window, is re-encoded at the size most of its frames use. Frames of another size are scaled to fit and centred on black bars, keeping their aspect ratio.
- MP4 files that store sample sizes in compact `stz2` tables, and files with no `moov` index, such as a recording that was cut off, are refused.
- There are no subtitle tools, and frame rate changes or burned-in text need re-encoding through tools that do not exist yet.

## Audio

Decoding uses Symphonia with pure-Rust decoders for Opus, AC-3 and E-AC-3, DTS, WavPack, Monkey's Audio, TTA and AMR-NB, and a small AVI reader. It covers WAV, MP3 (and MP1/MP2), AAC and M4A, ALAC, FLAC, Ogg Vorbis, Opus, AC-3, E-AC-3, DTS, lossless WavPack, Monkey's Audio, TTA, AMR-NB (`.amr` and 3GP), AIFF, CAF and ADPCM, in WAV, AIFF, CAF, Ogg, MP4, MKV/WebM and AVI containers and as raw `.ac3`, `.eac3` and `.dts` streams.

- WMA, Musepack, hybrid (lossy) WavPack and WavPack with more than two channels are not decoded. The error names the format, for example "WMA (ASF) files are not supported". There is no public WMA specification to build a clean decoder from.
- E-AC-3 decodes its 5.1 program: the extra channels of a 7.1 stream (a dependent substream) are dropped, and streams that use the adaptive hybrid transform or enhanced coupling are refused. Dolby Atmos (E-AC-3 JOC, TrueHD) plays as its 5.1 base.
- DTS decodes the core stream up to 5.1: DTS-HD and DTS:X extensions (extra channels, 96 kHz, Master Audio lossless) are ignored, so a DTS-HD Master Audio track plays as its lossy core. DTS is not read from MP4.
- AC-3 and DTS decoders use their own dither and rounding, so the output differs from other decoders by a small amount (typically 60 to 95 dB below the signal), as it does between any two AC-3 decoders.
- WavPack and TTA files are decoded in memory, up to 1 GB.
- AMR-WB (wideband AMR, in `.awb` files and 3GP) is refused while patents on it are still in force, and QCELP sound in 3GPP2 (`.3g2`) files is not decoded. Both errors name the format.
- Opus inside MKV or WebM can end with up to 20 ms of encoder padding, because the end trim is stored in a block element the demuxer does not read.
- Lossy encoders are pure Rust ports or reimplementations: MP3 is constant bitrate only, AAC is AAC-LC only (no HE-AAC), and Vorbis uses a nominal bitrate rather than a quality level. Lossy output is re-encoded from the decoded audio, so converting between lossy formats adds a second generation of loss; use `extract-audio` to copy a matching stream instead.
- AAC copied from MKV, WebM or AVI into M4A keeps the encoder priming (about 23 ms of silence at the start) when the source does not state it, and raw ADTS `.aac` output has no length information, so players may show a slightly longer duration.
- Lossy sources are decoded to 16-bit by default (`--bits auto`) when written as WAV, FLAC or AIFF. Converting them to a lossless format preserves the decoded sound but cannot restore what the lossy codec removed.
- `audio-tags` writes the common fields (title, artist, album, album artist, genre, comment, year, track, track total, cover art). Other frames already in the file are kept but cannot be edited, and WavPack (APE) tags take no cover art.
- `audio-converter` and the editing tools read the audio track of MP4, MOV, MKV, WebM, AVI, MPEG-TS and MPEG-PS videos, but write audio files, never video.

## Images

- JPEG XL and OpenEXR are read but not written. PSD (as one flattened image) and JPEG 2000 are written with Apple's ImageIO framework, so on macOS only; on Linux and Windows asking for them fails with an unsupported error. For a picture with transparency, ImageIO also adds one layer whose first rows can hold wrong colors; the flattened image in the same file is correct.
- Camera RAW formats (DNG, CR2, CR3, NEF, ARW, RAF, ORF, RW2 and others) are read with Apple's ImageIO framework, so on macOS only and as far as the installed macOS supports the camera. The pure-Rust RAW decoders are LGPL-licensed, which Kimoyo's license policy does not allow, so on Linux and Windows export to JPEG or PNG first. On macOS, images that Kimoyo has no decoder for, such as AVCI, DICOM, PICT, SGI, KTX and ASTC, are also read through ImageIO. All of these are read as 8-bit sRGB, and their results report the format as `system`.
- HEIC and AVIF are written lossy only. Encoding is slower than JPEG: about 1 second for a 12-megapixel photo as HEIC, and 8 seconds (HEIC) or 6 seconds (AVIF) for 36 megapixels on a recent laptop. HEIC image sequences (`.heics`) are read as their first image, HEIC holding H.264 (`avci`) is not read, and HDR photos are read as their standard-range image, without the gain map.
- PSD files are read through their flattened composite image. Layers, adjustment layers and smart objects are not rendered, so a file saved without "Maximize compatibility" reads as blank. Photoshop blends see-through pixels with white in that image and Kimoyo undoes it; for a file that does not say who wrote it and has no matching layer, Kimoyo decides from the pixels, so very light see-through colors can shift slightly. ZIP-compressed composites and Lab colour are not supported.
- Color profiles are converted to sRGB while reading, so colors outside sRGB are clipped to the nearest one it holds. CMYK pictures are converted without their profile and can look different from Photoshop or Preview. A broken profile counts as sRGB.
- HDR pictures (HLG or PQ) other than HEIC are not tone mapped: their brightness and colors stay as stored, and the result says so in `notes`.
- WebP output is always lossless. That suits graphics and screenshots, but a photo converted to WebP is usually larger than the JPEG it came from. Use JPEG output (with `--quality`) when size matters.
- DDS files can be read but not written.
- Output formats are PNG, JPEG, WebP (lossless), HEIC, AVIF, GIF, BMP, TIFF, ICO, ICNS, QOI, TGA, PPM, HDR and farbfeld, plus JPEG 2000 and PSD on macOS. There is no JPEG XL output.
- `remove-background` (in its `connected` and `global` modes) and `green-screen-remover` key out a flat or chroma color, so a busy background stays. `remove-background --mode subject` finds the main subject with Apple's on-device Vision framework instead, and needs macOS 14 or later; when Vision finds no clear subject the tool says so and writes nothing.
- `image-to-text` (OCR), `detect-faces` and `blur-faces` run on Apple's on-device Vision framework, so they work on macOS only; on Linux and Windows they, and `remove-background --mode subject`, fail with an unsupported error. Nothing is uploaded. Images larger than 6000 pixels on a side are scaled down for the analysis (results are still given for the full image), and images 2 pixels or smaller on a side give no results. Animated WebP input to `blur-faces` is written as an animated PNG unless you name another output, because Kimoyo has no animated WebP encoder.
- `--keep-metadata` does not carry the ICC profile over, because the pixels are converted to sRGB.
- `image-upscale` enlarges with Lanczos resampling plus optional denoise and sharpening. It does not invent missing detail, and it refuses results over 200 megapixels.
- JPEG and PNG files that end early (a JPEG without its end marker after the image data, a PNG without its `IEND` chunk) are refused as incomplete instead of being read with missing rows.
- SVG renders and generated graphics use the bundled Geist fonts, and SVG text that asks for other fonts falls back to them. `image-edit`, `add-text`, `image-watermark` and `meme-generator` also take installed fonts and font files. Color emoji come from the system's emoji font when it uses bitmap (`sbix` or `CBDT`) or outline glyphs; emoji fonts that draw with `COLR` layers or SVG glyphs are drawn as one-color outlines.
- `image-edit` reproduces Edith Studio's Core Image photo editor. The film looks, vibrance, highlights and shadows, the highlight tone curve and white balance are tables measured from Core Image by `scripts/photo-effect-luts.swift`, so they match it to within a few levels on every platform. Film grain is random noise with the same strength and spread as Core Image's, not the same pattern. Text is shaped with HarfRust and drawn with tiny-skia, so its glyph edges, kerning and line breaks can differ by a pixel or a word from Core Text. Colors pushed above white by one adjustment and pulled back by a later one are approximated.

## PDF

- `pdf-sign` places a signature image or typed signature on the page. It is a visual signature, not a cryptographic digital signature: it carries no certificate, does not prove who signed and does not detect later edits.
- `docx-to-pdf` keeps headings, paragraphs, lists, tables, bold, italic and strikethrough. It does not reproduce Word's exact layout: images, headers and footers, columns, text boxes, comments and the document's own fonts are not carried over.
- `pptx-to-pdf` makes one page per slide with the slide's text and tables. Pictures, charts, backgrounds, themes and animations are not drawn, and the slide's visual design is not reproduced. Text inside text boxes and shapes is kept.
- `spreadsheet-to-pdf` prints the cell values of each sheet in ruled tables. Colors, fonts, number formats, merged cells, column widths, print areas and charts are not carried over. Wide sheets turn to landscape, shrink a little and then split their columns over several pages. When a table is shrunk, a long number or word can break across two lines, and a cell taller than a page is cut with an ellipsis.
- `markdown-to-pdf` typesets headings, lists, tables, code, quotes and links. Images in the Markdown are not embedded; they appear as `[image: ...]` text.
- PDFs that Kimoyo creates (from text, Markdown, DOCX, PPTX, spreadsheets, invoices and the like) use the bundled Geist fonts, which cover Latin and Cyrillic. Characters the fonts lack, such as Chinese, Japanese, Korean, Arabic, Devanagari and emoji, print as `?`.
- `pdf-to-text`, `pdf-to-html` and `pdf-word-count` extract the text that is stored in the PDF. There is no OCR, so a scanned PDF made of page images yields no text.
- `pdf-to-html` converts text into headings and paragraphs. It does not keep the page layout, images or styling.
- Password-protected PDFs need their password: pass `--password` where the tool has it, or run `pdf-unlock` first. `pdf-unlock` removes protection only from a PDF you can open; it does not crack passwords.
- `pdf-redact` reads the finished file again with separate code before writing it. If it still finds a term, or meets data it cannot read or undecodable letters that could spell a term, it writes nothing and says why. It also looks for each term with all gaps, quotes and dashes between letters ignored. That can stop on letters that only meet across words, such as `drawn` in `hand raw nerves`; the error then names the page to look at. Patterns and `--regex` have no fixed spelling, so there any unreadable letter that could belong to a match stops it. Pages with a match become pictures. On those, it also compares the original letters with the finished picture: every matched letter must be fully under its box, and any letter that still shows is searched like normal text. `--allow-unverified` writes the file anyway and reports `verified: false`. If nothing matches, it stops with an error and writes no file. `verified: true` means that every term was found, no copy of one is left in any text the tool can read, all text where a term could be was readable, every page was searched, and no page needs a look. Pages that hold pictures or letters possibly drawn as shapes, which can't be searched, are listed in `review_pages`: look at those yourself, because they can still show a term. Such a file is written with `verified: false` and exit code 0, so scripts must check `verified`, not the exit code. With only `--areas`, nothing is searched and `verified` is `false`. The check cannot see:
  - words inside pictures and scans, or letters drawn as shapes. Cover those with `--areas`. A page that held a picture before it was redacted stays in `review_pages`.
  - matched letters that draw nothing, such as the hidden text layer of a scan. Their box uses the full line height, because there is nothing to measure. The text output names these pages, and they are in `review_pages`: check that the box covers the word in the picture.
  - a word drawn as one connected outline, such as a signature or joined-up script. Its page may not be in `review_pages`, and the file can still say `verified: true`, so look for these yourself.
  - text whose font names the wrong letters, for example a font that says `X` where the page shows `A`. The stored letters look valid, so the word you see is neither found nor reported, and the file can still say `verified: true`. The check stops if the same font also has letters it cannot read. Letters mapped to nothing, to spaces or to control characters are treated as unreadable, except in Type 3 fonts that map them to spaces. If copying the word from the PDF gives other letters, cover it with `--areas`.
  - other spellings, misspellings, initials or nicknames. Only the terms you give are looked for. Capitals (unless `--case-sensitive`), accents, joined letters such as `fi`, full-width letters, curly or straight quotes and the kind of dash make no difference: `Jose` also finds `José`.
  - patterns such as `emails` that are split over two lines. Terms are found when they continue on the next line, column or page.
  - with `--areas`, copies of the covered words elsewhere, such as in bookmarks, comments or on other pages. Give the words as `--terms` too.
  - pages left out with `--pages`. They keep their text and are not in `review_pages`; the text output names them as not searched, and `verified` is `false`.
- `pdf-redact` prefers an extra match to a missed one: `Al Len` also matches `Allen`. Preview with `--dry-run`.
- `pdf-compress` with `--level lossless` leaves images untouched, so a PDF made of photos may barely shrink. `balanced` and `strong` downsample and recompress photos, which loses detail.
- Rendering (`pdf-to-image`, `pdf-screenshot`, the pixel mode of `pdf-compare`) uses a pure-Rust renderer. Most documents render faithfully, but complex PDFs can differ from Acrobat or a browser.

## Input limits

Kimoyo checks every argument before a tool runs, on the CLI and over MCP alike. The defaults are:

| Input | Limit |
| --- | --- |
| Size of one input file read as a stream (video, audio, archives, hashing, encryption, compare, inspect) | No limit |
| Size of one input file read whole into memory (images, PDFs, documents, data, fonts, subtitles, certificates, `--<name>-file` text) | Half of the computer's RAM |
| Input files per call | 1,000 |
| Long text arguments (and files read with `--<name>-file`) | 16,777,216 characters |
| Short text arguments, such as names, colors and passwords | 2,000 characters |
| Paths | 4,096 bytes |
| List arguments | 10,000 items, each at most 2,000 characters |

Many tools set tighter bounds where they make sense, for example 1 to 2,900 characters for `qr-generator` text or 1 to 20,000 pixels for `image-resize`. `kimoyo <tool> --help` and `kimoyo describe <tool>` show each argument's range, and the [tool reference](tools/README.md) lists them all.

Video and audio tools read their input as a stream, so a recording of any size works with bounded memory; their output goes through temporary files on disk, so a large input needs about as much free disk space as its output. Tools that read the whole input into memory, such as image, PDF and data tools, refuse a file larger than half of the computer's RAM before reading it, with an error that names the tool, instead of running out of memory. A file that fits still needs that much free RAM, and more for formats that are decoded (an image is held as raw pixels). Text read from a file must be UTF-8.

A few formats have limits of their own: WAV and AIFF hold at most 4 GiB of audio (write FLAC or ALAC for longer recordings), the uncompressed (PCM) audio track of an AVI is read up to 4 GiB, and WavPack, Monkey's Audio, TTA and AMR-NB files are decoded whole, up to 1 GiB.

## CLI and MCP

- Browser-only tools from the website, such as the screen and webcam recorders, playgrounds and live timers, have no CLI or MCP equivalent, because they need a screen, a camera or a running page.
- Tools that write files never replace an existing file unless you name it with `-o`. That is deliberate, but it means repeated runs leave `-2`, `-3` copies behind.
- The MCP server speaks the stdio transport only. The agent has to run on the same machine and start `kimoyo mcp` itself; there is no HTTP or remote mode.
- Over MCP, relative paths resolve against the folder the agent started the server in, not the folder the agent is currently thinking about. Use absolute paths when in doubt.
- `kimoyo mcp install` knows six agents: Claude Code, Codex, Cursor, VS Code, Windsurf and Gemini CLI. Other clients need the entry added by hand from `kimoyo mcp install --print`. It also cannot edit a config file that contains comments or trailing commas.

## Platforms

Prebuilt binaries cover macOS (Apple silicon and Intel), Linux (x86_64 and arm64) and Windows (x86_64). Windows on arm64, 32-bit systems and the BSDs have no prebuilt binary and need `cargo install kimoyo` with Rust 1.100.1 or later. The shell installer supports macOS and Linux only. See [Installation](installation.md).
