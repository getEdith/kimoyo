# Recipes

These are real multi-step workflows built from Kimoyo tools: each one was run end to end, and the output shown is what the tools printed. Every tool that writes a file prints `Wrote <file> (<size>) in <time>`; the timings are left out below because they depend on the machine and the build. The per-tool flags are in the [tool reference](tools/README.md), the command line in [CLI reference](cli.md), and agent setup in [MCP server](mcp.md). For which file types each area reads and writes, see [Supported formats](formats.md).

## Conventions used below

A few behaviors hold for every tool and make these chains work:

- **Derived names never overwrite.** Without `-o`, a tool writes next to its input with a suffix, and a second run picks the next free name: `photo-resized.jpg`, then `photo-resized-2.jpg`. An explicit `-o file` is used exactly as given and replaces an existing file.
- **`-o` can be a folder.** With several inputs, `-o out/` puts every result in `out/` (created if needed) under its derived name. With one input, end the path with `/` to mean a folder.
- **Text tools read standard input.** When a text tool's positional argument is omitted, it reads the text from stdin, and `--text-file <path>` reads it from a file. Tools that produce text print it to stdout when there is no `-o`, so they chain with pipes.
- **`--json` is for scripts.** It prints the result as JSON, including a `files` list with paths and byte sizes and `elapsed_ms`.

```bash
kimoyo image-resize photo.jpg --width 800
kimoyo image-resize photo.jpg --width 800
```

```text
Wrote photo-resized.jpg (28.8 KB)
width: 800
height: 600
format: jpeg
Wrote photo-resized-2.jpg (28.8 KB)
width: 800
height: 600
format: jpeg
```

## Shrink photos for the web

Camera photos are large and carry EXIF metadata, often including GPS coordinates. This recipe fits a folder of photos inside 1600x1600, re-encodes them as JPEG at quality 80, and checks that no metadata is left.

Start by looking at what a photo gives away:

```bash
kimoyo exif-viewer photos/beach.jpg
```

```text
7 EXIF field(s)
Location: 37.775, -122.419444 (https://www.openstreetmap.org/?mlat=37.775000&mlon=-122.419444)
Privacy-sensitive: GPS location, Make, Model, Software
Make: Canon
Model: Canon EOS R6
Software: Photos 1.0
GPSLatitudeRef: N
GPSLatitude: 37 deg 46 min 30 sec N
GPSLongitudeRef: W
GPSLongitude: 122 deg 25 min 10 sec W
```

Resize everything into `out/`, then compress the results into `out/web/`:

```bash
kimoyo image-resize photos/* --width 1600 --height 1600 --fit contain --no-enlarge -o out/
kimoyo image-compress out/*-resized.* --format jpeg --quality 80 -o out/web/
```

```text
Wrote 3 files:
out/beach-resized.jpg (90.1 KB)
out/portrait-resized.jpg (88.8 KB)
out/team-resized.png (48.9 KB)
count: 3
sizes: ["1600x1200","1200x1600","1600x1200"]
Wrote 3 files:
out/web/beach-resized-compressed.jpg (60.7 KB)
out/web/portrait-resized-compressed.jpg (60.5 KB)
out/web/team-resized-compressed.jpg (71.9 KB)
bytes_before: 233255
bytes_after: 197759
bytes_saved: 35496
percent_saved: 15.2
```

`--fit contain` keeps each photo inside the box in either orientation, and `--no-enlarge` leaves smaller images alone. Resizing and compressing re-encode the pixels and do not carry metadata over:

```bash
kimoyo exif-viewer out/web/beach-resized-compressed.jpg
```

```text
No EXIF data and no other metadata found.
```

If you only need JPEGs, [`image-compress`](tools/image.md#image-compress) can downscale on its own, in one step: `kimoyo image-compress photos/*.jpg --quality 80 --max-width 1600 --max-height 1600 -o web/` turned the two camera-sized JPEGs (866 KB together) into 121 KB, with the metadata gone.

To share originals at full resolution without the metadata, strip it losslessly instead. The pixels are not re-encoded:

```bash
kimoyo remove-metadata photos/*.jpg -o out/originals/
```

```text
Wrote 2 files:
out/originals/beach-clean.jpg (428.7 KB)
out/originals/portrait-clean.jpg (417.1 KB)
removed: ["EXIF"]
lossless: true
bytes_before: 866542
bytes_after: 866134
```

WebP output is lossless, so it suits graphics and screenshots better than photos. The flat PNG above shrinks from 48.9 KB to 33.2 KB:

```bash
kimoyo image-convert out/team-resized.png --format webp
```

What comes out: `out/web/` holds web-sized JPEGs with no EXIF, and `out/originals/` holds full-size copies with the metadata removed. A PNG converted to JPEG can grow, as `team-resized` did here; keep flat graphics as PNG or WebP.

## Make an invoice PDF

[`business-document`](tools/business.md#business-document) builds invoices, receipts, quotes, credit notes and other documents straight to PDF. The parties and line items are JSON values; keep the items in a file and pass them with `"$(cat items.json)"`.

```json
[
  {"description": "Website redesign", "hours": 32, "rate": 95},
  {"description": "Hosting (12 months)", "quantity": 1, "unit_price": 240},
  {"description": "Logo files", "quantity": 1, "unit_price": 150, "tax_rate": 0}
]
```

```bash
kimoyo business-document --kind invoice \
  --seller '{"name": "Acme Studio", "address": ["12 Market Street", "Springfield"], "email": "billing@acme.example"}' \
  --client '{"name": "Globex Ltd", "address": "400 Elm Road\nShelbyville"}' \
  --items "$(cat items.json)" \
  --number INV-0042 --date 2026-12-01 --due-days 14 \
  --currency EUR --tax-rate 20 --tax-label VAT \
  --payment "IBAN DE00 0000 0000 0000 0000 00" \
  -o invoice.pdf
```

```text
Wrote invoice.pdf (11.4 KB)
kind: invoice
number: INV-0042
pages: 1
currency: EUR
items: 3
subtotal: 3430.0
discount: 0.0
tax: 656.0
shipping: 0.0
total: 4086.0
paid: 0.0
balance_due: 4086.0
total_formatted: €4,086.00
```

The 20% VAT applies to every item without its own `tax_rate`, so the logo line is untaxed. The invoice already carries its number and "Page 1 of 1" in the footer. To send it with a password and block editing:

```bash
kimoyo pdf-protect invoice.pdf --user-password 'globex-0042' --no-modify
kimoyo pdf-info invoice-protected.pdf
```

```text
Wrote invoice-protected.pdf (12.3 KB)
encryption: AES-256
needs_password_to_open: true
print: true
copy: true
modify: false
annotate: true
generated_owner_password: 609507921145acb4384e4894
File: invoice-protected.pdf (12.3 KB)
PDF version: 1.7
Pages: unknown until opened with --password
Encrypted: yes, password needed
```

When restrictions are set without `--owner-password`, one is generated and printed; keep it if you will need to change the permissions later. Other tools open the file with `--password globex-0042`, and [`pdf-to-text`](tools/pdf.md#pdf-to-text) is a quick way to check the content of the unprotected copy.

## Clean a CSV and chart it

Exported spreadsheets come with padded cells, blank rows, empty columns, duplicate rows and headers like ` Region `. Here is `sales-raw.csv`:

```text
Order ID, Region ,Product,Amount,Notes
1, South ,Basic,160.47,
2,North,Basic, 275.83,
,,,,
3,East,Pro,476.05,
3,East,Pro,476.05,
4, East,Team,135.82,
5,South,Pro,364.49,
6,West,Team,220.10,
7,North,Pro,193.21,
8,West,Basic,442.08,
```

With no step flags, [`csv-clean`](tools/data.md#csv-clean) runs every step: trim, drop empty rows and columns, dedupe and normalize headers to snake_case.

```bash
kimoyo csv-clean --text-file sales-raw.csv -o sales-clean.csv
```

```text
Wrote sales-clean.csv (187 B)
rows: 8
columns: 4
trimmed_cells: 4
empty_rows_removed: 1
empty_columns_removed: 1
duplicates_removed: 1
```

Profile the columns, then sort and filter:

```bash
kimoyo csv-analyze --text-file sales-clean.csv
kimoyo csv-sort-filter --text-file sales-clean.csv --sort amount:desc --where 'amount >= 150' -o sales-sorted.csv
```

```text
8 rows, 4 columns, comma separated

column    type     filled  empty  unique  min     max     mean       median
--------  -------  ------  -----  ------  ------  ------  ---------  -------
order_id  integer       8      0       8       1       8        4.5      4.5
region    text          8      0       4   len 4   len 5
product   text          8      0       3   len 3   len 5
amount    number        8      0       8  135.82  476.05  283.50625  247.965
Wrote sales-sorted.csv (168 B)
rows: 7
columns: 4
matched: 7
of: 8
```

Text tools chain through pipes because they read stdin and print their result when there is no `-o`:

```bash
cat sales-raw.csv | kimoyo csv-clean | kimoyo csv-sort-filter --sort amount:desc --limit 3
cut -d, -f4 sales-clean.csv | tail -n +2 | kimoyo statistics
```

```text
order_id,region,product,amount
3,East,Pro,476.05
8,West,Basic,442.08
5,South,Pro,364.49
Count                     8
Sum                       2268.05
Mean                      283.50625
Median                    247.965
Mode                      none
Min                       135.82
Max                       476.05
...
Q1                        185.025
Q3                        383.8875
IQR                       198.8625
Fences                    -113.26875 to 682.18125
Outliers                  none
```

Chart revenue per region, render the SVG to a PNG at twice the size, and keep a typed JSON copy:

```bash
kimoyo csv-chart --text-file sales-clean.csv --chart bar --x region --y amount --aggregate sum --title "Revenue by region" -o revenue.svg
kimoyo svg-to-png revenue.svg --scale 2 --background white
kimoyo csv-to-json --text-file sales-clean.csv --typed -o sales.json
```

```text
Wrote revenue.svg (1.8 KB)
chart: bar
points: 4
series: ["amount"]
Wrote revenue.png (20.0 KB)
format: png
images: [{"input":"revenue.svg","width":1600,"height":1000}]
Wrote sales.json (758 B)
rows: 8
columns: 4
```

What comes out: `sales-clean.csv`, a bar chart as `revenue.svg` and a 1600x1000 `revenue.png`, and `sales.json` with numbers typed as numbers (`"amount": 160.47`, not `"160.47"`).

## Prepare social images

One headline image for link previews, one photo fitted to several platforms, and a check that the post text fits.

```bash
kimoyo social-image-maker "Kimoyo 1.0 is out" --subtitle "Images, PDFs and audio, offline" \
  --label Release --footer example.com/blog --theme ocean -o og.png
```

```text
Wrote og.png (96.7 KB)
platform: og
width: 1200
height: 630
title_lines: ["Kimoyo 1.0 is out"]
title_size: 111.5
format: png
```

[`social-image-resizer`](tools/social.md#social-image-resizer) fits a photo to a platform size. `--mode crop` fills the frame by cropping; the default `blur` keeps the whole photo on a blurred copy of itself.

```bash
kimoyo social-image-resizer beach.jpg --platform instagram-post --mode crop
kimoyo social-image-resizer beach.jpg --platform instagram-story
kimoyo social-image-resizer beach.jpg --platform linkedin-post -o linkedin.jpg
```

```text
Wrote beach-instagram-post.jpg (57.5 KB)
platform: instagram-post
width: 1080
height: 1080
mode: crop
format: jpg
Wrote beach-instagram-story.jpg (96.4 KB)
platform: instagram-story
width: 1080
height: 1920
mode: blur
format: jpg
Wrote linkedin.jpg (44.9 KB)
platform: linkedin-post
width: 1200
height: 627
mode: blur
format: jpg
```

Add `--guides` to draw the platform's safe area while you check the framing. Then count the post the way each platform does:

```bash
kimoyo social-count --text-file post.txt
kimoyo hashtags "local first, rust cli, open source"
```

```text
X post                    147 / 280    fits (133 left)
Threads post              159 / 500    fits (341 left)
Bluesky post              159 / 300    fits (141 left)
Mastodon post             159 / 500    fits (341 left)
Instagram caption         159 / 2200   fits (2041 left)
LinkedIn post             159 / 3000   fits (2841 left)
TikTok caption            159 / 4000   fits (3841 left)
Facebook post             159 / 63206  fits (63047 left)
YouTube title             159 / 100    too long (-59 left)
YouTube description       159 / 5000   fits (4841 left)
Pinterest description     159 / 500    fits (341 left)
SEO meta description      159 / 160    fits (1 left)
#LocalFirst #RustCli #OpenSource
```

X counts the link in the post as 23 characters, which is why its total is lower. A trailing newline in the file counts as a character too, so pipe the text with `printf '%s' "..." | kimoyo social-count` when you are close to a limit. If the post is too long, [`thread-splitter`](tools/social.md#thread-splitter) breaks it into numbered posts.

## Clean up a podcast recording

A raw recording with dead air at both ends, a long pause in the middle and a quiet level. The goal is a mono FLAC at -16 LUFS, the usual target for spoken-word podcasts. Inspect it first:

```bash
kimoyo audio-inspector episode-raw.mp3
```

```text
file: episode-raw.mp3
size_bytes: 721023
container: MPEG Audio Layer 3 Native
codec: MPEG Audio Layer 3
duration: 45.0
frames: 1984500
sample_rate: 44100
channels: 2
bits_per_sample: unknown
bitrate_kbps: 128.2
peak_dbfs: -29.48
rms_dbfs: -37.14
loudness_lufs: -33.99
channel_peaks_dbfs: [-29.48,-29.48]
clipped_samples: 0
```

Trim the ends, cut pauses longer than 1.5 seconds, mix to mono, fade, and normalize last so the loudness measurement covers the finished audio:

```bash
kimoyo audio-trimmer episode-raw.mp3 --start 2.5 --end 43 -o episode-trimmed.wav
kimoyo remove-silence episode-trimmed.wav --min-silence 1.5 --padding 0.3 -o episode-tight.wav
kimoyo audio-converter episode-tight.wav --channels mono -o episode-mono.wav
kimoyo audio-fade episode-mono.wav --fade-in 0.5 --fade-out 2 --curve equal-power -o episode-faded.wav
kimoyo normalize-audio episode-faded.wav --mode loudness --target-lufs -16 --ceiling-db -1 -o episode.flac
```

The silence step reports what it cut, and the last step reports the gain it applied:

```text
Wrote episode-tight.wav (6.2 MB)
duration: 37.1
...
original_duration: 40.5
removed_seconds: 3.4
pauses_removed: 1
...
Wrote episode.flac (902.7 KB)
duration: 37.1
sample_rate: 44100
channels: 1
frames: 1636110
format: FLAC 16-bit
peak_dbfs: -8.45
mode: loudness
measured_peak_dbfs: -29.47
gain_db: 21.02
measured_lufs: -37.02
result_lufs: -16.0
limited_by_ceiling: false
```

Check the result:

```bash
kimoyo audio-inspector episode.flac
```

```text
codec: Free Lossless Audio Codec
duration: 37.1
sample_rate: 44100
channels: 1
bits_per_sample: 16
peak_dbfs: -8.45
rms_dbfs: -15.3
loudness_lufs: -16.0
clipped_samples: 0
```

Normalize after mixing to mono. Integrated loudness sums the channels, so the same audio measures about 3 LU lower as mono than as identical stereo channels; normalizing stereo first and downmixing afterwards gave -19 LUFS in testing. `--ceiling-db -1` lowers the gain if the peaks would pass -1 dBFS, and `limited_by_ceiling` says when that happened.

What comes out: `episode.flac`, mono, 37.1 seconds, -16.0 LUFS. Kimoyo writes WAV, FLAC or AIFF only; encode to MP3 or AAC for publishing with another tool. The editing tools also read the audio track of an MP4 or MOV recording directly.

## Sign and verify a JWT

Generate a 256-bit secret, sign a token with it, and verify the token.

```bash
SECRET=$(kimoyo secret-generator --bytes 32 --encoding base64url)
TOKEN=$(kimoyo jwt-sign --claims '{"role": "admin"}' --secret "$SECRET" \
  --subject user-42 --issuer https://auth.example.com --expires-in 1h)
kimoyo jwt-decode "$TOKEN" --secret "$SECRET"
```

```text
Header:
{
  "typ": "JWT",
  "alg": "HS256"
}

Payload:
{
  "role": "admin",
  "iat": 1796556652,
  "exp": 1796560252,
  "iss": "https://auth.example.com",
  "sub": "user-42"
}

Algorithm: HS256
Status: active
Signature: valid
iat: 2026-12-06T11:30:52Z (now)
exp: 2026-12-06T12:30:52Z (in 1 hour)
```

`jwt-sign` prints only the token, so it drops straight into a variable, and `jwt-decode` also reads the token from stdin (`echo "$TOKEN" | kimoyo jwt-decode --secret "$SECRET"`). Without a secret or key it decodes the token and reports `Signature: not verified`.

A bad signature is reported as `Signature: INVALID`, but the command still exits with status 0. In scripts, check the `verified` field of the JSON output instead:

```bash
kimoyo jwt-decode "$TOKEN" --secret wrong --json | jq .verified
```

```text
false
```

For asymmetric signing, make a key pair, sign with the private key and verify with the public one:

```bash
kimoyo key-pair-generator --type ed25519 --format pem -o keys/
TOKEN=$(kimoyo jwt-sign --algorithm EdDSA --key keys/id_ed25519.pem --claims '{"scope": "read"}' --key-id k1 --expires-in 15m)
kimoyo jwt-decode "$TOKEN" --key keys/id_ed25519.pub.pem
```

```text
Wrote 2 files:
keys/id_ed25519.pem (168 B)
keys/id_ed25519.pub.pem (113 B)
type: ed25519
format: pem
...
Algorithm: EdDSA
Status: active
Signature: valid
```

The private key file is written with owner-only permissions. `jwt-decode --key` also accepts a JWK or a JWKS, matched by `kid`.

## Bundle PDFs for sharing

Turn a Markdown report, two photos and the invoice from above into one numbered, watermarked, compressed and password-protected PDF.

```bash
kimoyo markdown-to-pdf --text-file report.md --title "Q4 project report" -o report.pdf
kimoyo images-to-pdf photos/beach.jpg photos/portrait.jpg -o photos.pdf
kimoyo pdf-merge report.pdf photos.pdf invoice.pdf -o bundle.pdf
kimoyo pdf-page-numbers bundle.pdf --format "Page {page} of {total}"
kimoyo pdf-watermark bundle-numbered.pdf --text CONFIDENTIAL --opacity 0.15 --layout tiled -o bundle-marked.pdf
kimoyo pdf-compress bundle-marked.pdf --level balanced --strip-metadata -o bundle-small.pdf
kimoyo pdf-protect bundle-small.pdf --user-password 'open-sesame' --no-copy -o bundle-final.pdf
```

```text
Wrote report.pdf (6.7 KB)
pages: 1
Wrote photos.pdf (847.2 KB)
pages: 2
Wrote bundle.pdf (864.8 KB)
pages: 4
files_merged: 3
Wrote bundle-numbered.pdf (868.1 KB)
pages_numbered: 4
first_number: 1
last_number: 4
Wrote bundle-marked.pdf (871.6 KB)
pages_stamped: 4
Wrote bundle-small.pdf (269.9 KB)
original_bytes: 892495
compressed_bytes: 276379
saved_bytes: 616116
saved_percent: 69.03
images_recompressed: 2
duplicate_streams_merged: 8
streams_recompressed: 0
level: balanced
871.6 KB -> 269.9 KB
Wrote bundle-final.pdf (274.8 KB)
encryption: AES-256
needs_password_to_open: true
print: true
copy: false
modify: true
annotate: true
generated_owner_password: 8cded6a2c939f2a11e6761b2
```

[`images-to-pdf`](tools/pdf.md#images-to-pdf) embeds JPEGs without re-encoding them, so the full-size photos dominate the file; `--level balanced` downsamples and recompresses them, which is where the 69% saving comes from. `--level lossless` leaves images untouched. Page numbers go bottom-center by default; pick another `--position` if the source pages already have a footer there.

Check the result:

```bash
kimoyo pdf-info bundle-final.pdf --password open-sesame
```

```text
File: bundle-final.pdf (274.8 KB)
PDF version: 1.7
Pages: 4
Page size: 595.28 x 841.89 pt (A4), sizes vary
Encrypted: yes
```

## Make a favicon set from a logo

Clean up an SVG logo exported from a design tool, then generate every favicon file a site needs.

```bash
kimoyo svg-optimizer logo.svg
kimoyo favicon-generator logo-min.svg --name Acme --theme-color "#4f46e5" -o public/
```

```text
Wrote logo-min.svg (264 B)
mode: minify
before_bytes: 419
after_bytes: 264
saved_percent: 37.0
removed_nodes: 2
Wrote 8 files to public/

Add to <head>:
<link rel="icon" href="/favicon.ico" sizes="48x48">
<link rel="icon" href="/favicon.svg" type="image/svg+xml">
<link rel="icon" type="image/png" sizes="32x32" href="/favicon-32x32.png">
<link rel="icon" type="image/png" sizes="16x16" href="/favicon-16x16.png">
<link rel="apple-touch-icon" sizes="180x180" href="/apple-touch-icon.png">
<link rel="manifest" href="/site.webmanifest">
<meta name="theme-color" content="#4f46e5">
```

`public/` now holds `favicon.ico`, `favicon.svg`, `favicon-16x16.png`, `favicon-32x32.png`, `apple-touch-icon.png`, `android-chrome-192x192.png`, `android-chrome-512x512.png` and `site.webmanifest`. For a native app, [`app-icon-generator`](tools/design.md#app-icon-generator) makes the iOS `AppIcon.appiconset` (with `Contents.json`) and the Android `mipmap-*` folders from the same file:

```bash
kimoyo app-icon-generator logo-min.svg -o icons/
```

```text
Wrote 27 files to icons/
```

With no logo at all, [`text-favicon`](tools/design.md#text-favicon) builds the same favicon set from a letter, initials or an emoji.

## Let an AI agent do it over MCP

The CSV recipe above, done by an agent. With `kimoyo mcp` registered in the agent (see [MCP server](mcp.md)), the server offers four tools by default, `search_tools`, `describe_tool`, `run_tool` and `run_pipeline`, so the agent's context does not fill up with hundreds of schemas.

The agent finds a tool by keywords:

```json
{"name": "search_tools", "arguments": {"query": "chart csv"}}
```

```json
{
  "tools": [
    {
      "name": "csv-chart",
      "category": "data",
      "summary": "Draw a bar, line or pie chart from CSV columns as an SVG image",
      "writes_files": true
    }
  ],
  "total": 1,
  "nearest": false
}
```

It reads the exact arguments. The schema is the same one `kimoyo describe csv-chart --json` prints, and the argument keys are the snake_case parameter names from it, not the CLI flags: `text_file` rather than `--text-file`, `no_enlarge` rather than `--no-enlarge`. The result, shortened:

```json
{"name": "describe_tool", "arguments": {"name": "csv-chart"}}
```

```json
{
  "name": "csv-chart",
  "category": "data",
  "summary": "Draw a bar, line or pie chart from CSV columns as an SVG image",
  "writes_files": true,
  "input_schema": {
    "type": "object",
    "properties": {
      "text": {"type": "string", "description": "CSV data. Required unless `text_file` is given."},
      "text_file": {"type": "string", "description": "Read `text` from this file instead of passing it inline."},
      "chart": {"type": "string", "enum": ["bar", "line", "pie"], "default": "bar"},
      "x": {"type": "string", "description": "Label column (name or #1, #2...); defaults to the first column"},
      "y": {"type": "array", "items": {"type": "string"}},
      "aggregate": {"type": "string", "enum": ["none", "sum", "mean", "count"], "default": "none"},
      "title": {"type": "string", "description": "Chart title"},
      "output": {"type": "string", "description": "Write the result to this file instead of printing it"}
    },
    "additionalProperties": false
  }
}
```

Then it runs the steps one after another, waiting for each result:

```json
{"name": "run_tool", "arguments": {"name": "csv-clean", "arguments": {"text_file": "sales-raw.csv", "output": "sales-clean.csv"}}}
{"name": "run_tool", "arguments": {"name": "csv-chart", "arguments": {"text_file": "sales-clean.csv", "chart": "bar", "x": "region", "y": ["amount"], "aggregate": "sum", "title": "Revenue by region", "output": "revenue.svg"}}}
{"name": "run_tool", "arguments": {"name": "svg-to-png", "arguments": {"input": ["revenue.svg"], "scale": 2, "background": "white"}}}
```

Each result carries the same text the CLI prints, a `resource_link` to every written file, and `structuredContent` with the JSON that `--json` prints. For the last call:

```json
{
  "files": [{"path": "revenue.png", "bytes": 20453}],
  "format": "png",
  "images": [{"input": "revenue.svg", "width": 1600, "height": 1000}],
  "elapsed_ms": 73.58
}
```

Calls run concurrently, so an agent must wait for a file to be written before passing it to the next tool, or use `run_pipeline`, which runs steps in order and passes each step's files on as `"$previous"`. The PNG also comes back as an image preview, so the agent can check the chart. Relative paths resolve against the client's project root, or the folder the agent started the server in. Mistakes come back as a tool result with `isError: true` and a message that says how to fix them, for example after passing a CLI-style name:

```json
{"name": "run_tool", "arguments": {"name": "csv-chart", "arguments": {"text_file": "sales-clean.csv", "x_column": "region"}}}
```

```text
Invalid arguments: unknown argument `x_column`; this tool takes: text, text_file, chart, x, y, aggregate, title, width, height, delimiter, output
```
