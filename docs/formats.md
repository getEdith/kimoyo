# Supported formats

This page lists the file formats Kimoyo reads and writes, area by area. Everything is handled by Rust code compiled into the one binary, so a format is listed only when a tool in that binary decodes or encodes it; nothing is passed to ffmpeg, ImageMagick, Ghostscript or another program. The tables were checked against the tools' own choice lists (`kimoyo describe <tool> --json`) and by running the tools on sample files. Each area ends with what is not supported; [Limitations](limitations.md) goes into more detail, and [Recipes](recipes.md) shows the formats in use.

## Images

Image tools detect the format from the file content. Most of them keep the input format, or take the output format from the `-o` extension, and fall back to PNG when the result needs transparency that the input format cannot hold. [`image-convert`](tools/image.md#image-convert) converts explicitly with `--format`.

| Format | Extensions | Read | Write | Notes |
| --- | --- | --- | --- | --- |
| PNG | `.png` | yes | yes | Lossless; [`image-compress --colors`](tools/image.md#image-compress) reduces to a palette |
| JPEG | `.jpg`, `.jpeg` | yes | yes | `--quality` 1 to 100; transparent areas are filled with `--background` |
| WebP | `.webp` | yes | lossless only | No lossy WebP encoder, so photos are usually larger as WebP than as JPEG |
| GIF | `.gif` | yes | yes | Animated GIFs: [`gif-maker`](tools/image.md#gif-maker) writes them, [`gif-frames`](tools/image.md#gif-frames) splits them |
| BMP | `.bmp` | yes | yes | |
| TIFF | `.tif`, `.tiff` | yes | yes | Written with lossless LZW compression; `remove-metadata` writes it uncompressed |
| ICO | `.ico` | yes | yes | At most 256x256 per image; [`image-to-ico`](tools/image.md#image-to-ico) writes multi-size icons. The largest icon is read, including PNG icons in RGB, gray or palette form as macOS writes them |
| QOI | `.qoi` | yes | yes | |
| TGA | `.tga` | yes | yes | Detected by extension; see the note below |
| PNM | `.ppm`, `.pgm`, `.pbm`, `.pam`, `.pnm` | yes | yes (`.ppm`) | Written as RGB PPM |
| Radiance HDR | `.hdr` | yes | yes | 32-bit float |
| farbfeld | `.ff` | yes | 16-bit sources only | Writing an 8-bit image to farbfeld currently fails |
| DDS | `.dds` | yes | no | Read only |
| AVIF | `.avif` | yes | yes | 8, 10 and 12-bit, grids, alpha and rotation. Written lossy with `--quality` (default 80), alpha kept |
| HEIC / HEIF | `.heic`, `.heif`, `.hif` | yes | yes | iPhone and Mac photos, including grid-tiled images, overlays, 8 to 12-bit, 4:0:0 to 4:4:4, alpha, `irot`/`imir`/`clap` transforms, `.heics` sequences (the first image) and HDR photos (the standard-range image); ICC profiles such as Display P3 are converted to sRGB. Written lossy with `--quality` (default 80), alpha kept, 10-bit for 16-bit sources |
| JPEG XL | `.jxl` | yes | no | Read only, with alpha |
| PSD | `.psd`, `.psb` | yes | macOS only | Written flattened, as one image, by Apple's ImageIO. Reads the flattened composite image (raw or RLE, 8, 16 or 32-bit, gray, indexed, RGB or CMYK). Layers are not read, and a file saved without "Maximize compatibility" has no composite |
| JPEG 2000 | `.jp2`, `.j2k`, `.j2c` | yes | macOS only | Written lossy with `--quality` (default 90) by Apple's ImageIO |
| Camera RAW | `.dng`, `.cr2`, `.cr3`, `.nef`, `.arw`, `.raf`, `.orf`, `.rw2`, `.pef`, `.srw` and others | macOS only | no | Developed by Apple's ImageIO, as 8-bit sRGB |
| Other system formats | `.avci`, `.dcm`, `.pict`, `.sgi`, `.ktx`, `.astc` and others | macOS only | no | Read by Apple's ImageIO |
| OpenEXR | `.exr` | yes | no | Read only; linear light is converted to 16-bit sRGB |
| ICNS | `.icns` | yes | yes | Reads the largest icon (PNG, JPEG 2000 or classic RLE). Writes the macOS icon sizes from 16 to 1024 pixels that fit the source (all ten with `--every-size`), centered on a transparent square; [`image-to-icns`](tools/image.md#image-convert) is the shortcut |
| SVG | `.svg` | some tools | some tools | See [SVG](#svg) |

TGA files have no signature, so tools that sniff the content can miss them: [`image-convert`](tools/image.md#image-convert) and [`image-resize`](tools/image.md#image-resize) read a `.tga`, while [`image-metadata`](tools/image.md#image-metadata) reports that the format could not be determined. Convert TGA to PNG first when a tool refuses it.

[`images-to-pdf`](tools/pdf.md#images-to-pdf) accepts every readable format above, and embeds JPEGs without re-encoding them.

Metadata:

| Tool | Formats | What it does |
| --- | --- | --- |
| [`remove-metadata`](tools/image.md#remove-metadata) | JPEG, PNG, WebP, GIF, HEIC, AVIF | Removes EXIF, XMP, IPTC, comments and text chunks without re-encoding the pixels. `--location-only` removes only the GPS location (EXIF GPS and XMP location fields) from JPEG, PNG, WebP, HEIC, AVIF and TIFF and keeps everything else |
| [`image-convert`](tools/image.md#image-convert) | JPEG, PNG, WebP, HEIC, AVIF, TIFF | `--keep-metadata` carries EXIF (with the orientation reset to upright) and XMP into the converted file. JPEG 2000 and PSD on macOS keep the camera data ImageIO can store |
| [`exif-remover`](tools/security.md#exif-remover) | photos | Strips GPS, serial numbers and all other EXIF/XMP losslessly |
| [`exif-viewer`](tools/security.md#exif-viewer), [`image-metadata`](tools/image.md#image-metadata) | readable formats | Show EXIF fields and other embedded metadata |

Tools that re-encode pixels carry EXIF over to the output only with `--keep-metadata`, which convert, compress, resize, crop, rotate, border, adjust, watermark and the other editing tools take. They convert pictures with a color profile, such as Display P3 or Adobe RGB, to sRGB, so the colors look the same without the profile. `remove-metadata` keeps the profile, TIFF included, and `images-to-pdf` writes the profile of a JPEG into the PDF next to the untouched JPEG.

On macOS, [`image-to-text`](tools/image.md#image-to-text), [`detect-faces`](tools/image.md#detect-faces), [`blur-faces`](tools/image.md#blur-faces) and [`remove-background --mode subject`](tools/image.md#remove-background) read every format above and analyze it with Apple's on-device Vision framework. They are unavailable on Linux and Windows. `blur-faces` keeps animated GIF and PNG animated, and writes animated WebP as animated PNG.

Not supported: JPEG XL and OpenEXR output, and on Linux and Windows JPEG 2000 and PSD output and camera RAW. [`remove-metadata`](tools/image.md#remove-metadata) refuses JPEG XL, PSD, JPEG 2000, OpenEXR and ICNS; convert them first. Lossy WebP output does not exist. Image tools such as `image-resize` do not read SVG; render it with [`svg-to-png`](tools/design.md#svg-to-png) first.

## SVG

| Direction | Tools |
| --- | --- |
| SVG to PNG, JPG or WebP | [`svg-to-png`](tools/design.md#svg-to-png), at any width, height or scale, with the bundled fonts |
| Read SVG | [`svg-optimizer`](tools/design.md#svg-optimizer), [`svg-inspector`](tools/design.md#svg-inspector), and as the source logo for [`favicon-generator`](tools/design.md#favicon-generator), [`app-icon-generator`](tools/design.md#app-icon-generator) and [`social-image-maker --logo`](tools/social.md#social-image-maker) |
| Write SVG | [`csv-chart`](tools/data.md#csv-chart), [`audio-waveform`](tools/media.md#audio-waveform), [`favicon-generator`](tools/design.md#favicon-generator) (`favicon.svg`, when the source is an SVG), [`svg-optimizer`](tools/design.md#svg-optimizer), and the generators listed under [Generated graphics](#generated-graphics) |

SVG text is drawn with the bundled Geist fonts; text that asks for other fonts falls back to them.

## Generated graphics

Generators take the format from `--format` or the `-o` extension.

| Tool | PNG | JPG | WebP | SVG | Other |
| --- | --- | --- | --- | --- | --- |
| [`qr-generator`](tools/utilities.md#qr-generator) | yes | yes | yes | yes | |
| [`barcode-generator`](tools/business.md#barcode-generator) | yes | yes | yes | yes | Code 128, EAN-13, UPC-A, EAN-8, Code 39 |
| [`placeholder-image`](tools/design.md#placeholder-image), [`gradient-image`](tools/design.md#gradient-image), [`pattern-generator`](tools/design.md#pattern-generator), [`noise-texture`](tools/design.md#noise-texture), [`mesh-gradient-generator`](tools/design.md#mesh-gradient-generator), [`background-generator`](tools/design.md#background-generator) | yes | yes | yes | yes | |
| [`social-image-maker`](tools/social.md#social-image-maker), [`code-to-image`](tools/design.md#code-to-image), [`screenshot-mockup`](tools/design.md#screenshot-mockup) | yes | yes | yes | yes | |
| [`social-image-resizer`](tools/social.md#social-image-resizer), [`profile-picture-maker`](tools/social.md#profile-picture-maker), [`color-blindness-simulator`](tools/design.md#color-blindness-simulator) | yes | yes | yes | no | |
| [`audio-waveform`](tools/media.md#audio-waveform) | yes | no | no | yes | QOI, PNM (binary P6) and farbfeld |
| [`audio-spectrogram`](tools/media.md#audio-spectrogram) | yes | no | no | no | |
| [`csv-chart`](tools/data.md#csv-chart) | no | no | no | yes | Bar, line or pie |
| [`favicon-generator`](tools/design.md#favicon-generator), [`text-favicon`](tools/design.md#text-favicon) | yes | no | no | yes | `favicon.ico`, Apple touch icon, `site.webmanifest`; `favicon-generator` writes `favicon.svg` only from an SVG source |
| [`app-icon-generator`](tools/design.md#app-icon-generator) | yes | no | no | no | iOS `AppIcon.appiconset` with `Contents.json`, macOS `AppIcon.icns`, Android `mipmap-*` folders |
| [`sprite-sheet-generator`](tools/design.md#sprite-sheet-generator) | yes | no | no | no | CSS classes and a JSON frame map |
| [`image-to-ascii`](tools/image.md#image-to-ascii) | no | no | no | no | Plain text, Unicode blocks or colored HTML |

[`qr-scanner`](tools/utilities.md#qr-scanner) reads QR codes from any readable image format.

## PDF and documents

Every PDF tool reads ordinary PDF files. Encrypted PDFs need their password, passed with `--password` where the tool has it, or removed once with [`pdf-unlock`](tools/pdf.md#pdf-unlock).

Into PDF:

| Source | Tool | What is kept |
| --- | --- | --- |
| Word `.docx` | [`docx-to-pdf`](tools/pdf.md#docx-to-pdf) | Headings, paragraphs, lists, tables, bold and italic; not Word's exact layout |
| PowerPoint `.pptx` | [`pptx-to-pdf`](tools/pdf.md#pptx-to-pdf) | One page per slide with its text and tables; no pictures, charts or slide design |
| Spreadsheet `.xlsx`, `.xlsm`, `.xlsb`, `.xls`, `.ods`, `.csv`, `.tsv` | [`spreadsheet-to-pdf`](tools/pdf.md#spreadsheet-to-pdf) | Every sheet with cells as a ruled table; no cell styles, number formats, merged cells or charts |
| Markdown | [`markdown-to-pdf`](tools/pdf.md#markdown-to-pdf) | Headings, lists, tables, code, quotes and links |
| HTML | [`html-to-pdf`](tools/pdf.md#html-to-pdf) | Headings, paragraphs, lists, tables, code and links; no CSS or scripts |
| Plain text | [`text-to-pdf`](tools/pdf.md#text-to-pdf) | Wrapped and paginated, sans or mono |
| Images | [`images-to-pdf`](tools/pdf.md#images-to-pdf) | One image per page; JPEGs embedded as they are |
| JSON fields | [`business-document`](tools/business.md#business-document) | Invoices, receipts, quotes, bills, expense reports, packing slips, timesheets, purchase orders, proformas, credit notes |

Out of PDF:

| Target | Tool | Notes |
| --- | --- | --- |
| PNG, JPG, WebP, QOI, PNM, farbfeld | [`pdf-to-image`](tools/pdf.md#pdf-to-image), [`pdf-screenshot`](tools/pdf.md#pdf-screenshot) | Whole pages at a chosen DPI, or a region of a page; PNM is binary P6 |
| Plain text | [`pdf-to-text`](tools/pdf.md#pdf-to-text) | Page by page |
| HTML | [`pdf-to-html`](tools/pdf.md#pdf-to-html) | Headings and paragraphs, not the page layout |
| Markdown | [`pdf-to-markdown`](tools/pdf.md#pdf-to-markdown) | Large lines become headings, bullets become lists |
| Embedded images | [`pdf-images`](tools/pdf.md#pdf-images) | JPEGs saved byte for byte, others as PNG |
| Attachments | [`pdf-attachments`](tools/pdf.md#pdf-attachments) | Lists embedded files and optionally saves them |

Other document conversions are text to text: [`markdown-to-html`](tools/text.md#markdown-to-html), [`html-to-markdown`](tools/text.md#html-to-markdown), [`strip-html`](tools/text.md#strip-html) and [`rtf-to-markdown`](tools/text.md#rtf-to-markdown), which reads TextEdit and Word `.rtf` files (for a TextEdit `.rtfd` bundle, pass the `TXT.rtf` inside it) and keeps bold, italic, lists, tables and links.

Not supported: legacy `.doc` and `.ppt`, OpenDocument text (`.odt` is refused by `docx-to-pdf`), Apple Pages, Numbers and Keynote files, RTF to PDF, EPUB, and any conversion from PDF back to Word or PowerPoint. There is no OCR, so a scanned PDF made of page images yields no text. PDFs that Kimoyo creates use the bundled Geist fonts, which cover Latin and Cyrillic but not CJK, Arabic, Devanagari or emoji.

## Audio

Decoding covers these codecs and containers. Every audio tool reads them, and each tool's `--help` repeats the list.

| Codec | Containers and extensions | Read |
| --- | --- | --- |
| PCM (8-bit, 16-bit, 24-bit, 32-bit, 32 and 64-bit float) | `.wav`, `.aiff`, `.aif`, `.caf`, the audio track of `.avi`, `.mov` (including the 8-bit sound of 1990s QuickTime movies) | yes |
| ADPCM, including Apple IMA4 | `.wav`, `.avi`, `.caf`, `.aifc`, the audio track of `.mov` | yes |
| A-law and mu-law (G.711) | the audio track of `.mov` | yes |
| MP3 (and MP1, MP2) | `.mp3`, `.mp2`, the audio track of `.mkv`, `.mp4` and `.avi` | yes |
| AAC | `.m4a`, `.aac`, `.caf`, the audio track of `.mp4`, `.mov`, `.3gp` and `.mkv` | yes |
| ALAC (Apple Lossless) | `.m4a`, `.caf` | yes |
| FLAC | `.flac`, `.mka`, `.mkv` | yes |
| Vorbis | `.ogg`, `.webm`, `.mkv` | yes |
| Opus | `.opus`, `.ogg`, `.webm`, `.mkv`, `.mp4`, `.caf` (iMessage audio messages) | yes |
| WavPack (lossless, mono or stereo) | `.wv` | yes |
| AC-3 (Dolby Digital) and E-AC-3 (Dolby Digital Plus, up to 5.1) | `.ac3`, `.eac3`, `.ec3`, the audio track of `.mkv`, `.mp4`, `.mov` and `.avi` | yes |
| DTS (Coherent Acoustics core, up to 5.1) | `.dts`, the audio track of `.mkv` and `.avi` | yes |
| Monkey's Audio | `.ape` | yes |
| TTA (True Audio) | `.tta` | yes |
| AMR-NB (narrowband AMR, all eight bit rates) | `.amr`, the audio track of `.3gp`, `.3g2` and `.mp4` | yes |
| Hybrid (lossy) or multichannel WavPack, WMA, Musepack, AMR-WB, QCELP, MACE | `.wv`, `.wma`, `.mpc`, `.awb`, the audio track of `.3gp`, `.3g2` and `.mov` | no, refused with an error that names the format |

Audio is trimmed to its exact length when the file records the encoder delay and padding in a CAF packet table or an M4A `iTunSMPB` tag, as files from Apple's encoders (for example `afconvert` and iTunes) do.

Encoding:

| Format | Codec | Quality setting | Tools |
| --- | --- | --- | --- |
| WAV | PCM 16-bit, 24-bit, 32-bit float | `--bits` | Every tool that writes audio |
| FLAC | FLAC 16-bit, 24-bit | `--bits` | Every tool that writes audio |
| AIFF | PCM 16-bit, 24-bit | `--bits` | Every tool that writes audio |
| ALAC | Apple Lossless 16-bit in M4A (`--format alac`) | none, lossless | Every tool that writes audio |
| MP3 | MPEG-1/2 Layer III, CBR, with a LAME gapless tag | `--bitrate`, default 192 kbps stereo, 96 mono | Every tool that writes audio |
| M4A | AAC-LC in MP4, with an edit list for exact length | `--bitrate`, default 160 kbps stereo, 80 mono | Every tool that writes audio |
| AAC | AAC-LC in raw ADTS (`.aac`) | `--bitrate`, as M4A | Every tool that writes audio |
| Opus | Opus in Ogg (`.opus`, or `.ogg` with `--format opus`), exact length | `--bitrate`, default 128 kbps stereo, 64 mono | Every tool that writes audio |
| Ogg Vorbis | Vorbis in Ogg (`.ogg`) | `--bitrate` (nominal), default 160 kbps stereo, 80 mono | Every tool that writes audio |

The output format comes from `--format` (`wav`, `flac`, `aiff`, `alac`, `mp3`, `aac`, `m4a`, `opus`, `ogg`) or the `-o` extension (`.wav`, `.flac`, `.aiff`, `.aif`, `.mp3`, `.m4a`, `.aac`, `.opus`, `.ogg`); without either it is WAV. `--format aac` writes M4A unless the output ends in `.aac`, and a `.m4a` output holds AAC unless `--format alac` is given. `--bits auto` keeps the source depth where it can and uses 16-bit for lossy sources; `--bits` only applies to WAV, FLAC and AIFF and `--bitrate` only to the lossy formats. `--rate` on [`audio-converter`](tools/media.md#audio-converter) resamples, and a rate a codec cannot store (for example 96 kHz to MP3, or 44.1 kHz to Opus) is resampled to the nearest one it can (48 kHz for both).

[`extract-audio`](tools/media.md#extract-audio) copies the original stream without re-encoding when the requested format matches it: `m4a`/`aac` for AAC (and ALAC, AC-3 or Opus inside MP4), `mp3` for MP3 and `opus` for Opus, from MP4, MOV, MKV, WebM or AVI. Fades or a `--bitrate` force re-encoding.

[`audio-tags`](tools/media.md#audio-tags) reads and writes title, artist, album, album artist, genre, comment, year, track and cover art as ID3v2 (MP3, WAV, AIFF), MP4 ilst (M4A), Vorbis comments (FLAC, Ogg, Opus) and APE (WavPack).

[`audio-peaks`](tools/media.md#audio-peaks) reads any of these and gives the waveform as numbers instead of an image: the min, max and optional RMS of each bin, as JSON or a little-endian `f32` or `i16` file.

Not supported: decoding WMA, Musepack, hybrid WavPack and the other formats in the last row of the decoding table. MP3 holds at most 2 channels, AAC at most 8 (7 channels are written as 6.1 with a program config element, 8 as 7.1), and Opus and ALAC at most 8. Surround audio keeps the standard WAVE channel order (front left, front right, centre, LFE, back left, back right, side left, side right) and each format's own speaker order on disk; ALAC stores 7.1 as its 8-channel layout, which other tools label 7.1(wide). Turning surround audio into stereo or mono (`--channels`, and the joiner) uses the ITU-R BS.775 downmix FFmpeg uses by default: centre and surrounds at -3 dB, a back centre at -6 dB on each side, the LFE dropped, and the result scaled so it cannot clip. FLAC and AIFF cannot hold 32-bit float samples, and ALAC output is 16-bit only. Writing CAF is not supported.

## Video

Video tools read MP4, MOV (including 1990s QuickTime movies whose index is zlib-compressed), M4V, 3GP, fragmented MP4 (fMP4, DASH, CMAF), MKV, WebM, AVI, MPEG transport streams (`.ts`, `.m2ts`, `.mts`, 188- and 192-byte packets), MPEG program streams (`.mpg`, `.vob`), Ogg (`.ogv`, `.ogg` with Theora video, with its Vorbis or Opus sound) and raw DV (`.dv`). A transport stream with several programs is read from its first program that has video, together with that program's audio; timestamp jumps and 33-bit wraps are joined into one timeline. [`video-remux`](tools/media.md#video-remux) copies H.264 or HEVC from a transport stream into MP4 or MOV without re-encoding, together with its audio. Tools that decode frames handle
H.264 (Baseline, Main, High, High 10, High 4:2:2 and High 4:4:4, including lossless),
HEVC (Main, Main 10 and Range Extensions: 4:2:0, 4:2:2 and 4:4:4 at 8, 10 and 12 bits),
AV1,
VP8,
VP9 (profiles 0 to 3),
MPEG-1 and MPEG-2 (Simple, Main and 4:2:2 profiles, progressive and interlaced, including XDCAM, IMX and HDV in MOV),
MPEG-4 Part 2 (Simple and Advanced Simple profiles: Xvid, DivX and H.263 short header, including DivX packed B-frames in AVI),
H.263 (baseline, as phones recorded it in 3GP, and in MP4, MOV, AVI and MKV),
Apple ProRes (422 Proxy to 4444 XQ),
Motion JPEG (baseline and extended 8-bit JPEG frames, any chroma subsampling, restart intervals, and frames that leave out their Huffman tables),
DV (NTSC DV and DVCPRO at 25 Mb/s 4:1:1, PAL DV at 4:2:0 as camcorders record it, DVCPRO 50 at 4:2:2, in MOV, AVI type 1 and type 2, MKV and raw `.dv`, together with the 48 kHz 16-bit sound stored inside the DV frames),
DVCPRO HD (SMPTE ST 370 at 100 Mb/s 4:2:2: 1080/60i at 1280x1080, 1080/50i at 1440x1080 and 720/60p and 720/50p at 960x720, decoded at the coded size, in MOV, AVI, MKV and raw `.dv`, together with the 1080-line sound stored inside the DIF frames),
uncompressed 4:2:2 video (10-bit v210 and 8-bit 2vuy, in MOV, AVI and MKV),
FFV1 (versions 0, 1 and 3, any slice count, 4:2:0 to 4:4:4, grayscale and RGB from 8 to 16 bits, in MKV, AVI and MOV)
Theora (4:2:0, 4:2:2 and 4:4:4, in Ogg and MKV),
Apple Animation (QuickTime RLE in every depth: 1-bit black and white, 2, 4 and 8-bit paletted with the Macintosh default colours or the file's own colour table, 2, 4 and 8-bit grayscale, and 16, 24 and 32 bits, the last with an alpha channel that is dropped),
PNG frames (8 and 16 bits, RGB, RGBA, gray and paletted, in MOV, MP4 and AVI),
the 1990s CD-ROM and Windows codecs Cinepak (colour, grayscale and paletted, in AVI and MOV), Microsoft Video 1 (8-bit paletted and 16-bit) and Microsoft RLE (4 and 8-bit, in AVI)
and Ut Video (the classic 8-bit ULY0, ULY2, ULY4, ULRG and ULRA forms, in AVI and MKV). Output video is H.264 in MP4 or MOV; [`video-converter`](tools/media.md#video-converter) also writes AV1 in WebM (with Opus sound) and H.264 or AV1 in MKV (with AAC sound). On macOS, `video-converter` also writes HEVC (Main, or Main 10) in MP4 or MOV and Apple ProRes (422 Proxy, 422 LT, 422, 422 HQ and 4444) in MOV, and [`video-compress`](tools/media.md#video-compress) writes HEVC, all through Apple's VideoToolbox. A source with 10 or more bits, or tagged HDR (PQ, HLG) or BT.2020, is written at 10 bits with its colour primaries, transfer, matrix and range kept, and its static HDR metadata (mastering display and content light level) is carried into the output's `mdcv` and `clli` boxes; `--bit-depth 8` forces 8 bits and `--bit-depth 10` forces 10. Other systems refuse HEVC and ProRes output with an error.

| Tool | Input | Output |
| --- | --- | --- |
| [`video-inspector`](tools/media.md#video-inspector) | every container above, any codec, and audio-only files in the formats of the audio table (read from their headers, not decoded) | Report with pixel format, bit depth, chroma subsampling, colour primaries, transfer, matrix, range, HDR (PQ or HLG), static HDR metadata (`mastering_display` with primaries, white point and luminance range, `max_cll`, `max_fall`) and the frame rate as a fraction |
| [`video-frames`](tools/media.md#video-frames), [`video-thumbnails`](tools/media.md#video-thumbnails), [`video-to-gif`](tools/media.md#video-to-gif) | the decodable codecs, in every container | PNG, JPEG, WebP, QOI, PNM (binary P6), farbfeld; GIF from `video-to-gif` |
| [`video-resize`](tools/media.md#video-resize), [`video-crop`](tools/media.md#video-crop), [`video-compress`](tools/media.md#video-compress), [`video-converter`](tools/media.md#video-converter) | the decodable codecs, in every container | H.264 MP4 or MOV (audio copied), GIF, WebP; `video-converter` also AV1 WebM and H.264 or AV1 MKV; on macOS, HEVC MP4 or MOV from `video-converter` and `video-compress`, and ProRes MOV from `video-converter` |
| [`video-trim`](tools/media.md#video-trim), [`video-rotate`](tools/media.md#video-rotate), [`mute-video`](tools/media.md#mute-video) | every container, when MP4 can hold the codecs | MP4 or MOV, no re-encoding |
| [`video-concat`](tools/media.md#video-concat) | files with identical codec settings | MP4 or MOV, no re-encoding |
| [`video-speed`](tools/media.md#video-speed) | every container, when MP4 can hold the codecs | Video untouched; the kept soundtrack is time-stretched to 16-bit PCM in a `.mov` |
| [`extract-audio`](tools/media.md#extract-audio) | MP4, MOV, M4V, 3GP, fragmented MP4, MKV, WebM, AVI and raw DV, when the audio codec is in the audio table | Any audio format above; AAC, MP3 and Opus are copied without re-encoding when the format matches |

The lossless tools copy MKV and WebM tracks into MP4 when MP4 can hold them: H.264, HEVC, AV1, VP9, MPEG-4 Part 2, AAC, Opus, FLAC, MP3 and 16-bit PCM. VP8, Vorbis, AC-3 and every AVI track are refused with a message that says to re-encode instead. Static HDR metadata (Matroska `MasteringMetadata`, `MaxCLL` and `MaxFALL`) is copied into `mdcv` and `clli` boxes. `video-rotate` rotates MKV, WebM and other files without an MP4 index by copying them into a new MP4 (or MOV) that carries the rotation.

Not supported: copying MPEG-1 or MPEG-2 video into MP4 or MOV without re-encoding, progressive, lossless or 12-bit Motion JPEG, interlaced Motion JPEG that stores two fields per frame, DVCPRO HD in MXF, the sound inside 720-line DVCPRO HD DIF frames, DV sound other than 48 kHz 16-bit, writing HEVC or ProRes anywhere but macOS, writing 10-bit H.264 or AV1, reading or writing dynamic HDR metadata (HDR10+, Dolby Vision), writing VVC, VP8, VP9 or MPEG video, and writing AVI. In WebM and MKV output, Opus (WebM) or AAC, Opus and MP3 (MKV) sound is copied as it is; any other sound is re-encoded to Opus or AAC. Files with no `moov` index (a recording that was cut off) are refused as unsupported input.

## Thumbnails

[`file-thumbnail`](tools/files.md#file-thumbnail) turns any mix of the files below into pictures that fit a `--max-width` by `--max-height` box, in one run. It writes PNG, JPEG, lossless WebP, QOI, PNM (binary P6) or farbfeld, keeps the aspect ratio and enlarges a small source only with `--upscale`.

| Source | What is drawn |
| --- | --- |
| Every readable image format above | The first frame, turned upright by its EXIF orientation |
| SVG | The drawing, at most at its own size |
| PDF | Page 1, or `--page`, at most at 72 dpi; `--password` opens an encrypted file |
| `.docx`, `.pptx` | A page of what `docx-to-pdf` or `pptx-to-pdf` makes, so not the exact Office layout |
| Video in every decodable codec and container | The frame at `--time`, or 10 percent into the video |
| Audio in every decodable codec and container | A waveform that fills the box |

A file that cannot be read gets an `error` in its own entry of `results`, `failed` counts them, and the other files are still written. The run still exits with code 0 then, so check `failed`.

## Data

| From | To | Tool |
| --- | --- | --- |
| CSV | JSON objects, arrays or JSON Lines | [`csv-to-json`](tools/data.md#csv-to-json) |
| JSON array, object or JSON Lines | CSV, TSV, semicolon or pipe separated | [`json-to-csv`](tools/data.md#json-to-csv) |
| CSV | CSV with a comma, tab, semicolon or pipe separator | [`csv-delimiter`](tools/data.md#csv-delimiter) |
| CSV | Aligned text table or Markdown table | [`csv-format`](tools/data.md#csv-format) |
| CSV or JSON | SQL `INSERT` (and `CREATE TABLE`) for PostgreSQL, MySQL, SQLite, SQL Server | [`sql-insert`](tools/data.md#sql-insert) |
| JSON Lines | JSON array, and back | [`ndjson-json`](tools/data.md#ndjson-json) |
| YAML | JSON, and back; multi-document YAML and merge keys | [`yaml-json`](tools/data.md#yaml-json) |
| TOML | JSON, and back | [`toml-json`](tools/data.md#toml-json) |
| XML | JSON | [`xml-to-json`](tools/data.md#xml-to-json) |
| `.env` | JSON, and back | [`env-json`](tools/data.md#env-json) |
| INI | JSON, and back | [`ini-json`](tools/data.md#ini-json) |
| Java `.properties` | JSON, and back | [`properties-json`](tools/data.md#properties-json) |
| Apple property list (binary, XML or old-style text: `.plist`, `.webloc`, `.strings`) | JSON | [`plist-to-json`](tools/data.md#plist-to-json) |
| JSON | Apple property list, XML or binary | [`json-to-plist`](tools/data.md#json-to-plist) |
| Nested JSON | Flat path keys, and back | [`json-flatten`](tools/data.md#json-flatten), [`json-unflatten`](tools/data.md#json-unflatten) |
| JSON samples | JSON Schema (draft 2020-12) | [`json-schema`](tools/data.md#json-schema) |
| JSON samples | TypeScript interfaces or types | [`json-to-typescript`](tools/developer.md#json-to-typescript) |
| Field schema | JSON, JSON Lines, CSV, SQL or TypeScript | [`mock-data`](tools/data.md#mock-data) |

CSV readers detect a comma, tab, semicolon or pipe separator, or take `--delimiter`. Formatters exist for JSON, XML, YAML, SQL, CSS, HTML and Markdown, and validators for JSON, XML, YAML and CSV; see [tools/data.md](tools/data.md), [tools/developer.md](tools/developer.md) and [tools/text.md](tools/text.md).

Spreadsheets are read only:

| Input | Output | Tool |
| --- | --- | --- |
| `.xlsx`, `.xlsm`, `.xlsb`, `.xls`, `.ods` | CSV, TSV or JSON, one file per sheet | [`xlsx-to-csv`](tools/data.md#xlsx-to-csv) |
| `.xlsx`, `.xlsm`, `.xlsb`, `.xls`, `.ods`, `.csv`, `.tsv` | PDF | [`spreadsheet-to-pdf`](tools/pdf.md#spreadsheet-to-pdf) |

Not supported: writing XLSX or ODS, JSON to XML, and Parquet, Avro or other binary data formats.

## Archives and compression

| Format | Create | List | Extract | Tools |
| --- | --- | --- | --- | --- |
| ZIP (deflate or stored) | yes | yes, with a CRC test | yes | [`zip-create`](tools/files.md#zip-create), [`zip-list`](tools/files.md#zip-list), [`zip-extract`](tools/files.md#zip-extract) |
| TAR | yes | yes | yes | [`tar-create`](tools/files.md#tar-create), [`tar-list`](tools/files.md#tar-list), [`tar-extract`](tools/files.md#tar-extract) |
| TAR + gzip (`.tar.gz`) | yes | yes | yes | Same tools, `--compression gzip` |
| gzip, xz, bzip2, zstd (single files) | yes | no | yes | [`compress-file`](tools/files.md#compress-file), [`decompress-file`](tools/files.md#decompress-file) |

Extraction refuses entries that would escape the destination folder and keeps existing files unless `--overwrite` is set. [`decompress-file`](tools/files.md#decompress-file) detects the format from the content.

Not supported: 7z, RAR, and creating `.tar.xz`, `.tar.bz2` or `.tar.zst` in one step (create a `.tar`, then compress it with `compress-file`). Password-protected ZIP files are not created; use [`encrypt-file`](tools/files.md#encrypt-file), which writes its own AES-256-GCM format (`.enc`) that [`decrypt-file`](tools/files.md#decrypt-file) reverses.

## Fonts

| Format | Read | Tool |
| --- | --- | --- |
| TrueType `.ttf`, OpenType `.otf` | yes | [`font-inspector`](tools/design.md#font-inspector) |
| Collections `.ttc`, `.otc` | yes, pick a face with `--index` | [`font-inspector`](tools/design.md#font-inspector) |
| WOFF, WOFF2 | no | Refused with "convert them to TTF or OTF first" |

`font-inspector --preview` renders a sample image. Kimoyo does not convert or subset fonts as a tool.

## Keys and secrets

| Output | Formats | Tool |
| --- | --- | --- |
| Key pairs (Ed25519, ECDSA P-256, RSA 2048 to 4096) | OpenSSH, PEM (PKCS#8 and SPKI), JWK | [`key-pair-generator`](tools/security.md#key-pair-generator) |
| JWT signing keys | HMAC secrets; PKCS#8 or PKCS#1 PEM private keys | [`jwt-sign`](tools/developer.md#jwt-sign) |
| JWT verification keys | HMAC secrets; PEM, JWK or JWKS public keys | [`jwt-decode`](tools/developer.md#jwt-decode) |
| Random secrets | hex, Base64, Base64URL | [`secret-generator`](tools/security.md#secret-generator) |
| Encrypted text | Base64 | [`encrypt-text`](tools/security.md#encrypt-text), [`decrypt-text`](tools/security.md#decrypt-text) |

[`file-hash`](tools/files.md#file-hash) checksums files and [`hash-generator`](tools/security.md#hash-generator) hashes text, with MD5, SHA-1, SHA-2, SHA-3, BLAKE3, CRC32 or xxHash; `hash-generator` also computes HMACs and prints hex or Base64. [`file-type-detector`](tools/files.md#file-type-detector) identifies a file's real type from its magic bytes, whatever its extension.
