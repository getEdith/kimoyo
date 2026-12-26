# PDF

64 tools.

- [`docx-to-pdf`](#docx-to-pdf): Convert a Word .docx to PDF, keeping headings, paragraphs, lists, tables, bold and italic
- [`html-to-pdf`](#html-to-pdf): Typeset an HTML page as a PDF: headings, paragraphs, lists, tables, code and links (no CSS or scripts)
- [`images-to-pdf`](#images-to-pdf): Combine images into a PDF, one per page; JPEGs are embedded without re-encoding
- [`markdown-to-pdf`](#markdown-to-pdf): Typeset Markdown as a PDF: headings, lists, tables, code, quotes and links
- [`pdf-annotate`](#pdf-annotate): Add real, editable PDF annotations (highlight, underline, strikeout, squiggly, sticky notes, text boxes, ink, rectangles, ellipses, lines, arrows), or list them with their geometry and remove them
- [`pdf-attachments`](#pdf-attachments): List files embedded in a PDF and optionally save them
- [`pdf-bates`](#pdf-bates): Add Bates numbers (prefix, zero-padded counter, suffix) to pages
- [`pdf-booklet`](#pdf-booklet): Impose pages for saddle-stitch booklet printing (two pages per side, in fold order)
- [`pdf-bookmarks`](#pdf-bookmarks): List a PDF's bookmarks (outline) with their levels and target pages
- [`pdf-change-password`](#pdf-change-password): Replace a PDF's password, keeping its permissions
- [`pdf-color-space`](#pdf-color-space): Report the color spaces each page uses (RGB, CMYK, gray, spot colors, ICC)
- [`pdf-compare`](#pdf-compare): Compare two PDFs: text differences per page and, optionally, a pixel diff
- [`pdf-compress`](#pdf-compress): Shrink a PDF: compress streams, merge duplicates, drop unused objects and optionally downsample images
- [`pdf-crop`](#pdf-crop): Crop page edges by fixed margins, or trim surrounding white space automatically
- [`pdf-delete-blank`](#pdf-delete-blank): Find and remove blank pages
- [`pdf-delete-pages`](#pdf-delete-pages): Remove the chosen pages
- [`pdf-duplicate`](#pdf-duplicate): Repeat pages a number of times
- [`pdf-edit`](#pdf-edit): Edit PDF pages from a JSON list of operations: place text, images and shapes, white out areas, and rotate, delete or insert pages
- [`pdf-extract`](#pdf-extract): Keep only the chosen pages, in the order given
- [`pdf-flatten`](#pdf-flatten): Burn form fields and annotations into the page content so they can no longer be edited
- [`pdf-fonts`](#pdf-fonts): List the fonts in a PDF with type, embedding, subsetting, encoding and pages
- [`pdf-forms`](#pdf-forms): List the fields of a PDF form with where they sit, fill text fields, checkboxes, radio buttons and dropdowns, or add new fields by hand or by finding blanks
- [`pdf-grayscale`](#pdf-grayscale): Turn every color in a PDF into shades of gray for cheaper printing; text and drawings stay sharp. Gradients and spot colors keep their colors
- [`pdf-header-footer`](#pdf-header-footer): Add a header and/or footer; {page}, {total}, {date} and {file} are replaced
- [`pdf-images`](#pdf-images): Extract embedded images; JPEGs are saved byte for byte, others as PNG
- [`pdf-info`](#pdf-info): Inspect a PDF: version, pages, page size, encryption, permissions and document properties
- [`pdf-interleave`](#pdf-interleave): Alternate the pages of two PDFs, for example scanned fronts and backs
- [`pdf-links`](#pdf-links): List the links in a PDF: web addresses, jumps to other pages and file links
- [`pdf-margins`](#pdf-margins): Add white margins, either growing the page or shrinking the content
- [`pdf-merge`](#pdf-merge): Combine several PDFs into one, in the order given
- [`pdf-metadata`](#pdf-metadata): Set or clear the title, author, subject, keywords, creator and producer; an empty value clears a field
- [`pdf-n-up`](#pdf-n-up): Put 2, 4, 6, 8, 9 or 16 pages on each sheet
- [`pdf-organize`](#pdf-organize): Rebuild a PDF from a page layout: keep, drop, repeat and rotate pages in one pass
- [`pdf-page-count`](#pdf-page-count): Count the pages of one or many PDFs
- [`pdf-page-dimensions`](#pdf-page-dimensions): List every page's size and orientation and match standard paper sizes
- [`pdf-page-numbers`](#pdf-page-numbers): Number pages, with formats like {page} or Page {page} of {total}
- [`pdf-present`](#pdf-present): Present a PDF full screen in the terminal: arrows, space and page keys move, a number then Enter jumps, q quits
- [`pdf-protect`](#pdf-protect): Encrypt a PDF with AES-256: a password to open it and/or restrictions on printing, copying and editing
- [`pdf-redact`](#pdf-redact): Truly redact a PDF: find words, patterns or areas, burn black boxes into a raster of each affected page so nothing underneath survives, strip metadata, attachments and matching form fields, and check all text in the finished file separately before writing it; pages with pictures or drawn shapes, which can't be searched, are listed in review\_pages; the file is only done when `verified` is true, so scripts must check that and not the exit code
- [`pdf-remove-metadata`](#pdf-remove-metadata): Strip the document information dictionary and every XMP metadata stream
- [`pdf-reorder`](#pdf-reorder): Put every page in a new order; each page must appear exactly once
- [`pdf-repair`](#pdf-repair): Rebuild a damaged PDF; when its structure is beyond rebuilding, keep every page that still draws as a picture with searchable text
- [`pdf-resize`](#pdf-resize): Change the paper size (A3, A4, A5, Letter, Legal, Tabloid), scaling content to fit
- [`pdf-reverse`](#pdf-reverse): Reverse the page order
- [`pdf-rotate`](#pdf-rotate): Rotate pages by 90, 180 or 270 degrees
- [`pdf-screenshot`](#pdf-screenshot): Render a region of a page to a PNG, JPG, WebP, QOI, PNM or farbfeld image; coordinates start at the top-left corner
- [`pdf-search`](#pdf-search): Find text in a PDF and list every match with its page and line
- [`pdf-sign`](#pdf-sign): Place a signature image and/or typed signature on pages (a visual signature, not a digital certificate)
- [`pdf-size-analyzer`](#pdf-size-analyzer): Break down what takes up space in a PDF: images, fonts, page content, metadata
- [`pdf-split`](#pdf-split): Split a PDF into several files by page ranges, every page or every N pages
- [`pdf-structure`](#pdf-structure): Show the internal structure: object types, streams and filters, page tree, xref and revisions
- [`pdf-text-layout`](#pdf-text-layout): Every line, word and character on each page with its box, font size, font name, bold and italic, in points from the top-left corner of the page as displayed
- [`pdf-to-html`](#pdf-to-html): Convert a PDF's text to a clean HTML page with headings and paragraphs
- [`pdf-to-image`](#pdf-to-image): Render pages to PNG, JPG, WebP, QOI, PNM or farbfeld images at a chosen DPI
- [`pdf-to-markdown`](#pdf-to-markdown): Convert a PDF's text to Markdown, turning large lines into headings and bullets into lists
- [`pdf-to-pdfa`](#pdf-to-pdfa): Write an archival copy to PDF/A-2b rules, with its fonts, an sRGB profile and archive metadata embedded, keeping text and drawings or turning pages into pictures
- [`pdf-to-text`](#pdf-to-text): Extract the text of a PDF, page by page
- [`pdf-unlock`](#pdf-unlock): Remove the password and restrictions from a PDF you can open
- [`pdf-view`](#pdf-view): Show PDF pages in the terminal at the full window width
- [`pdf-watermark`](#pdf-watermark): Stamp a text or image watermark on pages, tiled or at one of nine spots
- [`pdf-word-count`](#pdf-word-count): Count words and characters in a PDF, per page and in total
- [`pptx-to-pdf`](#pptx-to-pdf): Convert a PowerPoint .pptx to PDF, one page per slide with its text and tables
- [`spreadsheet-to-pdf`](#spreadsheet-to-pdf): Print a spreadsheet (.xlsx, .xlsm, .xlsb, .xls, .ods, .csv, .tsv) to PDF as ruled tables, turning wide sheets to landscape and splitting their columns over pages
- [`text-to-pdf`](#text-to-pdf): Typeset plain text as a PDF with wrapping and pagination

## docx-to-pdf

Convert a Word .docx to PDF, keeping headings, paragraphs, lists, tables, bold and italic

Convert a Word document:

```bash
kimoyo docx-to-pdf letter.docx -o out/letter.pdf
```

Landscape with page numbers:

```bash
kimoyo docx-to-pdf letter.docx --landscape --page-numbers -o out/letter-wide.pdf
```

Over MCP (`run_tool`):

```json
{
  "name": "docx-to-pdf",
  "arguments": {
    "input": "letter.docx",
    "output": "out/letter.pdf"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Word .docx file |
| `page_size` | one of: a3, a4, a5, letter, legal, tabloid | no | `a4` | Paper size |
| `landscape` | boolean | no | `false` | Use landscape pages |
| `margin` | number, 18 to 144 | no | `64` | Page margin in points (72 per inch) |
| `font_size` | integer, 6 to 36 | no | `11` | Body font size in points |
| `page_numbers` | boolean | no | `false` | Print page numbers in the footer |
| `output` | output path | no |  | Output PDF file |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `word-to-pdf`.

## html-to-pdf

Typeset an HTML page as a PDF: headings, paragraphs, lists, tables, code and links (no CSS or scripts)

Convert an HTML file:

```bash
kimoyo html-to-pdf -o out/page.pdf --text-file page.html
```

Inline HTML on letter paper:

```bash
kimoyo html-to-pdf '<h1>Menu</h1><ul><li>Soup</li><li>Bread</li></ul><p>Open <b>daily</b>.</p>' --page-size letter --page-numbers -o out/menu.pdf
```

Over MCP (`run_tool`):

```json
{
  "name": "html-to-pdf",
  "arguments": {
    "text_file": "page.html",
    "output": "out/page.pdf"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 16777216 characters | yes |  | HTML markup |
| `page_size` | one of: a3, a4, a5, letter, legal, tabloid | no | `a4` | Paper size |
| `landscape` | boolean | no | `false` | Use landscape pages |
| `margin` | number, 18 to 144 | no | `56` | Page margin in points (72 per inch) |
| `font_size` | integer, 6 to 36 | no | `11` | Body font size in points |
| `page_numbers` | boolean | no | `false` | Print page numbers in the footer |
| `title` | text, 1 to 300 characters | no |  | Document title stored in the PDF |
| `output` | output path | no |  | Output PDF file |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `htm-to-pdf`, `webpage-to-pdf`.

## images-to-pdf

Combine images into a PDF, one per page; JPEGs are embedded without re-encoding

Combine images into a PDF:

```bash
kimoyo images-to-pdf photo.png photo.jpg -o out/album.pdf
```

A photo on an A4 page with margins:

```bash
kimoyo images-to-pdf photo.jpg --page-size a4 --margin 36 -o out/a4-photo.pdf
```

Over MCP (`run_tool`):

```json
{
  "name": "images-to-pdf",
  "arguments": {
    "input": [
      "photo.png",
      "photo.jpg"
    ],
    "output": "out/album.pdf"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | 1 to 1000 paths to existing files | yes |  | Images (JPG, PNG, WebP, GIF, BMP, TIFF, TGA, PNM, HDR, DDS, ICO, QOI, farbfeld) |
| `page_size` | one of: fit, a3, a4, a5, letter, legal, tabloid | no | `fit` | Page size; fit makes each page the size of its image |
| `orientation` | one of: auto, portrait, landscape | no | `auto` | Orientation for paper sizes; auto follows each image |
| `margin` | number, 0 to 144 | no | `0` | Margin in points |
| `dpi` | integer, 36 to 600 | no | `96` | Resolution used to size `fit` pages |
| `output` | output path | no |  | Output PDF file |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `jpg-to-pdf`, `png-to-pdf`, `image-to-pdf`, `webp-to-pdf`.

## markdown-to-pdf

Typeset Markdown as a PDF: headings, lists, tables, code, quotes and links

Typeset a Markdown file:

```bash
kimoyo markdown-to-pdf -o out/notes.pdf --text-file notes.md
```

Letter paper with page numbers:

```bash
kimoyo markdown-to-pdf $'# Title\n\nSome *emphasis* and `code`.\n\n## Next\n\n- one\n- two' --page-size letter --font-size 12 --page-numbers -o out/title.pdf
```

Over MCP (`run_tool`):

```json
{
  "name": "markdown-to-pdf",
  "arguments": {
    "text_file": "notes.md",
    "output": "out/notes.pdf"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 16777216 characters | yes |  | Markdown text |
| `page_size` | one of: a3, a4, a5, letter, legal, tabloid | no | `a4` | Paper size |
| `landscape` | boolean | no | `false` | Use landscape pages |
| `margin` | number, 18 to 144 | no | `56` | Page margin in points (72 per inch) |
| `font_size` | integer, 6 to 36 | no | `11` | Body font size in points |
| `page_numbers` | boolean | no | `false` | Print page numbers in the footer |
| `title` | text, 1 to 300 characters | no |  | Document title stored in the PDF |
| `output` | output path | no |  | Output PDF file |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `md-to-pdf`.

## pdf-annotate

Add real, editable PDF annotations (highlight, underline, strikeout, squiggly, sticky notes, text boxes, ink, rectangles, ellipses, lines, arrows), or list them with their geometry and remove them

Highlight a phrase and add a sticky note:

```bash
kimoyo pdf-annotate report.pdf --annotations '[{"type":"highlight","text":"lazy dog","page":1,"first_only":true,"comment":"Check this"},{"type":"note","page":1,"x":520,"y":40,"text":"Reviewed","icon":"comment"}]' --author Ada -o out/annotated.pdf
```

Box, circle, ink and a text box:

```bash
kimoyo pdf-annotate appendix.pdf --annotations '[{"type":"rectangle","page":1,"x":60,"y":80,"width":200,"height":40,"color":"#d00000"},{"type":"ellipse","page":1,"x":300,"y":80,"width":120,"height":50,"fill":"#ffe066","opacity":0.6},{"type":"ink","page":1,"paths":[[[80,300],[140,330],[200,300]]],"width":3},{"type":"freetext","page":1,"x":72,"y":400,"text":"Approved for release","font_size":14,"border":"#333333","background":"#fffbe6"},{"type":"strikeout","page":1,"rects":[[72,200,180,12]]}]' -o out/marked.pdf
```

List the annotations in a PDF:

```bash
kimoyo pdf-annotate form.pdf --action list
```

Over MCP (`run_tool`):

```json
{
  "name": "pdf-annotate",
  "arguments": {
    "input": "report.pdf",
    "author": "Ada",
    "annotations": [
      {
        "type": "highlight",
        "text": "lazy dog",
        "page": 1,
        "first_only": true,
        "comment": "Check this"
      },
      {
        "type": "note",
        "page": 1,
        "x": 520,
        "y": 40,
        "text": "Reviewed",
        "icon": "comment"
      }
    ],
    "output": "out/annotated.pdf"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | PDF file |
| `action` | one of: add, list, remove | no | `add` | add annotations, list them, or remove them |
| `annotations` | JSON value | no |  | For add: JSON array of objects with `type` (highlight, underline, strikeout, squiggly, note, freetext, ink, rectangle, ellipse, line, arrow) and `page`. Markup types take `text` to search for (with regex, match\_case, whole\_word, first\_only) or `rects` of \[x, y, width, height\]; note takes x, y, text, icon, open; freetext takes x, y, text, width, height, font\_size, color, background, border, border\_width, align; ink takes `paths` of \[x, y\] point lists and width; rectangle and ellipse take x, y, width, height, fill, border\_width; line and arrow take `from` and `to` \[x, y\] points and width. All take color (hex) and opacity; markup, ink and shapes take a `comment`. Coordinates are points from the top-left corner of the page as displayed |
| `author` | text, 1 to 200 characters | no |  | Author name stored on added annotations |
| `pages` | text, 1 to 2000 characters | no |  | For list or remove: pages to look at, like 1-3,5 or odd |
| `kinds` | list of 1 to 20 strings | no |  | For list or remove: annotation types to match, like highlight, note, ink, link (remove skips links unless named) |
| `index` | integer, 1 to 100000 | no |  | For remove: the annotation number on the single page named by `pages`, as shown by list |
| `password` | text, 1 to 128 characters | no |  | Password, if the PDF is protected |
| `output` | output path | no |  | Output PDF file, or a folder |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `annotate-pdf`, `pdf-annotator`, `pdf-highlight`, `pdf-markup`, `pdf-comment`, `pdf-annotations`, `pdf-remove-annotations`.

## pdf-attachments

List files embedded in a PDF and optionally save them

List attached files:

```bash
kimoyo pdf-attachments form.pdf
```

Save the attachments:

```bash
kimoyo pdf-attachments form.pdf --extract -o out/attachments
```

Over MCP (`run_tool`):

```json
{
  "name": "pdf-attachments",
  "arguments": {
    "input": "form.pdf"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | PDF file |
| `extract` | boolean | no | `false` | Save the attachments to a folder |
| `password` | text, 1 to 128 characters | no |  | Password, if the PDF is protected |
| `output` | output path | no |  | Folder for extracted attachments (default: beside the input) |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `pdf-extract-attachments`.

## pdf-bates

Add Bates numbers (prefix, zero-padded counter, suffix) to pages

Bates-number a production:

```bash
kimoyo pdf-bates report.pdf --prefix ACME- -o out/bates.pdf
```

Continue a numbering run:

```bash
kimoyo pdf-bates report.pdf --prefix CASE- --start 250 --digits 4 -o out/case.pdf
```

Over MCP (`run_tool`):

```json
{
  "name": "pdf-bates",
  "arguments": {
    "input": "report.pdf",
    "prefix": "ACME-",
    "output": "out/bates.pdf"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | PDF file |
| `prefix` | text, 0 to 40 characters | no | `` | Text before the number, like ACME- |
| `suffix` | text, 0 to 40 characters | no | `` | Text after the number |
| `start` | integer, 0 to 1000000000000 | no | `1` | First number |
| `digits` | integer, 1 to 12 | no | `6` | Zero-pad the number to this many digits |
| `position` | one of: bottom-center, bottom-right, bottom-left, top-center, top-right, top-left | no | `bottom-right` | Where to place it |
| `font_size` | integer, 4 to 96 | no | `10` | Font size in points |
| `margin` | number, 6 to 300 | no | `24` | Distance from the page edge in points |
| `color` | text, 3 to 7 characters | no | `#000000` | Text color as hex, like #333333 |
| `pages` | text, 1 to 2000 characters | no | `all` | Pages, like 1-3,5,8- or odd, even, last; ranges may run backwards (5-1) |
| `password` | text, 1 to 128 characters | no |  | Password, if the PDF is protected |
| `output` | output path | no |  | Output PDF file, or a folder |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `bates-numbering`.

## pdf-booklet

Impose pages for saddle-stitch booklet printing (two pages per side, in fold order)

Impose a booklet:

```bash
kimoyo pdf-booklet report.pdf -o out/booklet.pdf
```

Booklet on letter paper:

```bash
kimoyo pdf-booklet report.pdf --paper letter -o out/booklet-letter.pdf
```

Over MCP (`run_tool`):

```json
{
  "name": "pdf-booklet",
  "arguments": {
    "input": "report.pdf",
    "output": "out/booklet.pdf"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | PDF file |
| `paper` | one of: auto, a3, a4, a5, letter, legal, tabloid | no | `auto` | Sheet size; auto keeps the source page size |
| `password` | text, 1 to 128 characters | no |  | Password, if the PDF is protected |
| `output` | output path | no |  | Output PDF file, or a folder |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

## pdf-bookmarks

List a PDF's bookmarks (outline) with their levels and target pages

List bookmarks:

```bash
kimoyo pdf-bookmarks guide.pdf
```

Top level only:

```bash
kimoyo pdf-bookmarks guide.pdf --max-level 1
```

Over MCP (`run_tool`):

```json
{
  "name": "pdf-bookmarks",
  "arguments": {
    "input": "guide.pdf"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | PDF file |
| `max_level` | integer, 1 to 64 | no | `64` | Deepest level to list |
| `password` | text, 1 to 128 characters | no |  | Password, if the PDF is protected |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `pdf-outline`, `pdf-toc`.

## pdf-change-password

Replace a PDF's password, keeping its permissions

Change the password:

```bash
kimoyo pdf-change-password locked.pdf --password correct-horse --new-password battery-staple -o out/rekeyed.pdf
```

Over MCP (`run_tool`):

```json
{
  "name": "pdf-change-password",
  "arguments": {
    "input": "locked.pdf",
    "password": "correct-horse",
    "new_password": "battery-staple",
    "output": "out/rekeyed.pdf"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | PDF file |
| `password` | text, 1 to 128 characters | yes |  | Current password |
| `new_password` | text, 1 to 128 characters | yes |  | New password to open the PDF |
| `new_owner_password` | text, 1 to 128 characters | no |  | New owner password |
| `output` | output path | no |  | Output PDF file, or a folder |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

## pdf-color-space

Report the color spaces each page uses (RGB, CMYK, gray, spot colors, ICC)

Check color spaces:

```bash
kimoyo pdf-color-space report.pdf
```

Check a scanned document:

```bash
kimoyo pdf-color-space scan.pdf
```

Over MCP (`run_tool`):

```json
{
  "name": "pdf-color-space",
  "arguments": {
    "input": "report.pdf"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | PDF file |
| `password` | text, 1 to 128 characters | no |  | Password, if the PDF is protected |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `pdf-color-check`.

## pdf-compare

Compare two PDFs: text differences per page and, optionally, a pixel diff

Compare the text of two PDFs:

```bash
kimoyo pdf-compare report.pdf --second appendix.pdf
```

Compare a file with itself:

```bash
kimoyo pdf-compare report.pdf --second report.pdf
```

Also diff the pixels:

```bash
kimoyo pdf-compare report.pdf --second appendix.pdf --visual --dpi 36 -o out/diff
```

Over MCP (`run_tool`):

```json
{
  "name": "pdf-compare",
  "arguments": {
    "input": "report.pdf",
    "second": "appendix.pdf"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | PDF file |
| `second` | path to an existing file | yes |  | The PDF to compare against |
| `visual` | boolean | no | `false` | Also render both and measure changed pixels per page |
| `dpi` | integer, 36 to 300 | no | `72` | Resolution for the visual comparison |
| `format` | one of: png, qoi, pnm, farbfeld | no | `png` | Format of the diff images: png, or raw qoi, pnm (binary P6) or farbfeld |
| `password` | text, 1 to 128 characters | no |  | Password, if the PDF is protected |
| `output` | output path | no |  | Folder for highlighted diff images (with `visual`) |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `compare-pdf`, `pdf-diff`.

## pdf-compress

Shrink a PDF: compress streams, merge duplicates, drop unused objects and optionally downsample images

Compress a scanned PDF:

```bash
kimoyo pdf-compress scan.pdf -o out/small.pdf
```

Smallest file, pages as gray pictures:

```bash
kimoyo pdf-compress report.pdf --level extreme --grayscale -o out/tiny.pdf
```

Strong compression for email:

```bash
kimoyo pdf-compress scan.pdf --level strong -o out/smallest.pdf
```

Lossless with metadata removed:

```bash
kimoyo pdf-compress report.pdf --level lossless --strip-metadata -o out/lossless.pdf
```

Over MCP (`run_tool`):

```json
{
  "name": "pdf-compress",
  "arguments": {
    "input": "scan.pdf",
    "output": "out/small.pdf"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | PDF file |
| `level` | one of: lossless, balanced, strong, extreme | no | `balanced` | `lossless` keeps images untouched; `balanced` and `strong` downsample and recompress photos; `extreme` turns every page into a compressed picture with an invisible copy of its text, so it stays searchable |
| `grayscale` | boolean | no | `false` | Also turn colors and images into shades of gray |
| `strip_metadata` | boolean | no | `false` | Also remove document metadata |
| `password` | text, 1 to 128 characters | no |  | Password, if the PDF is protected |
| `output` | output path | no |  | Output PDF file, or a folder |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `compress-pdf`, `pdf-optimize`.

## pdf-crop

Crop page edges by fixed margins, or trim surrounding white space automatically

Crop fixed margins:

```bash
kimoyo pdf-crop report.pdf --top 20 --right 15 --bottom 20 --left 15 -o out/cropped.pdf
```

Trim white space automatically:

```bash
kimoyo pdf-crop report.pdf --auto --padding 10 -o out/trimmed.pdf
```

Over MCP (`run_tool`):

```json
{
  "name": "pdf-crop",
  "arguments": {
    "input": "report.pdf",
    "top": 20,
    "bottom": 20,
    "left": 15,
    "right": 15,
    "output": "out/cropped.pdf"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | PDF file |
| `top` | number, 0 to 5000 | no | `0` | Top margin |
| `right` | number, 0 to 5000 | no | `0` | Right margin |
| `bottom` | number, 0 to 5000 | no | `0` | Bottom margin |
| `left` | number, 0 to 5000 | no | `0` | Left margin |
| `unit` | one of: mm, cm, in, pt | no | `mm` | Unit for the margins |
| `auto` | boolean | no | `false` | Detect the content and trim the white space around it |
| `padding` | number, 0 to 500 | no | `0` | Space to keep around the content with `auto` |
| `pages` | text, 1 to 2000 characters | no | `all` | Pages, like 1-3,5,8- or odd, even, last; ranges may run backwards (5-1) |
| `password` | text, 1 to 128 characters | no |  | Password, if the PDF is protected |
| `output` | output path | no |  | Output PDF file, or a folder |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `crop-pdf`, `pdf-trim-whitespace`.

## pdf-delete-blank

Find and remove blank pages

Remove blank pages:

```bash
kimoyo pdf-delete-blank report.pdf -o out/no-blank.pdf
```

Stricter blank threshold:

```bash
kimoyo pdf-delete-blank report.pdf --threshold 0.01 -o out/strict.pdf
```

Over MCP (`run_tool`):

```json
{
  "name": "pdf-delete-blank",
  "arguments": {
    "input": "report.pdf",
    "output": "out/no-blank.pdf"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | PDF file |
| `threshold` | number, 0 to 5 | no | `0.1` | Largest share of inked pixels, in percent, that still counts as blank |
| `password` | text, 1 to 128 characters | no |  | Password, if the PDF is protected |
| `output` | output path | no |  | Output PDF file, or a folder |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `pdf-remove-blank-pages`.

## pdf-delete-pages

Remove the chosen pages

Delete pages 2 to 3:

```bash
kimoyo pdf-delete-pages report.pdf --pages 2-3 -o out/trimmed.pdf
```

Drop the last page:

```bash
kimoyo pdf-delete-pages report.pdf --pages last -o out/no-last.pdf
```

Over MCP (`run_tool`):

```json
{
  "name": "pdf-delete-pages",
  "arguments": {
    "input": "report.pdf",
    "pages": "2-3",
    "output": "out/trimmed.pdf"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | PDF file |
| `pages` | text, 1 to 2000 characters | yes |  | Pages, like 1-3,5,8- or odd, even, last; ranges may run backwards (5-1) |
| `password` | text, 1 to 128 characters | no |  | Password, if the PDF is protected |
| `output` | output path | no |  | Output PDF file, or a folder |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `pdf-remove-pages`.

## pdf-duplicate

Repeat pages a number of times

Three copies of a one-page form:

```bash
kimoyo pdf-duplicate appendix.pdf --copies 3 -o out/copies.pdf
```

Collate two copies of the first pages:

```bash
kimoyo pdf-duplicate report.pdf --pages 1-2 --order collated -o out/collated.pdf
```

Over MCP (`run_tool`):

```json
{
  "name": "pdf-duplicate",
  "arguments": {
    "input": "appendix.pdf",
    "copies": 3,
    "output": "out/copies.pdf"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | PDF file |
| `pages` | text, 1 to 2000 characters | no | `all` | Pages, like 1-3,5,8- or odd, even, last; ranges may run backwards (5-1) |
| `copies` | integer, 2 to 100 | no | `2` | How many times each page appears |
| `order` | one of: grouped, collated | no | `grouped` | `grouped` gives 1,1,2,2; `collated` gives 1,2,1,2 |
| `password` | text, 1 to 128 characters | no |  | Password, if the PDF is protected |
| `output` | output path | no |  | Output PDF file, or a folder |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `pdf-duplicate-pages`.

## pdf-edit

Edit PDF pages from a JSON list of operations: place text, images and shapes, white out areas, and rotate, delete or insert pages

Stamp text and a logo on the first page:

```bash
kimoyo pdf-edit report.pdf --operations '[{"op":"whiteout","page":1,"x":40,"y":40,"width":300,"height":40},{"op":"text","page":1,"x":48,"y":48,"text":"APPROVED","font":"bold","font_size":24,"color":"#0a7d32"},{"op":"image","page":1,"path":"logo.png","x":480,"y":40,"width":64}]' -o out/edited.pdf
```

Rotated note, shapes and page changes:

```bash
kimoyo pdf-edit report.pdf --operations '[{"op":"text","page":"all","x":300,"y":420,"text":"DRAFT","font_size":60,"align":"center","rotate":30,"opacity":0.25,"color":"#888888"},{"op":"rect","page":2,"x":60,"y":100,"width":200,"height":80,"stroke":"#d00000","stroke_width":2},{"op":"line","page":2,"x1":60,"y1":200,"x2":400,"y2":200,"width":1.5},{"op":"rotate","page":3,"angle":90},{"op":"blank","after":4},{"op":"delete","page":1}]' -o out/reworked.pdf
```

Over MCP (`run_tool`):

```json
{
  "name": "pdf-edit",
  "arguments": {
    "input": "report.pdf",
    "operations": [
      {
        "op": "whiteout",
        "page": 1,
        "x": 40,
        "y": 40,
        "width": 300,
        "height": 40
      },
      {
        "op": "text",
        "page": 1,
        "x": 48,
        "y": 48,
        "text": "APPROVED",
        "font": "bold",
        "font_size": 24,
        "color": "#0a7d32"
      },
      {
        "op": "image",
        "page": 1,
        "path": "logo.png",
        "x": 480,
        "y": 40,
        "width": 64
      }
    ],
    "output": "out/edited.pdf"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | PDF file |
| `operations` | JSON value | yes |  | JSON array of operations applied in order, each with an `op`: text (page, x, y, text, font\_size, font regular\|bold\|mono, color, align, rotate, opacity, line\_height, width), image (page, path, x, y, width, height, opacity, rotate), rect and ellipse (page, x, y, width, height, fill, stroke, stroke\_width, opacity), whiteout (page, x, y, width, height, color), line (page, x1, y1, x2, y2, color, width, opacity), rotate (page, angle), delete (page), blank (after, size, landscape, count). `page` is a number or a list like 1-3 or all; coordinates are points from the top-left corner of the page as displayed |
| `password` | text, 1 to 128 characters | no |  | Password, if the PDF is protected |
| `output` | output path | no |  | Output PDF file, or a folder |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `pdf-editor`, `pdf-studio`, `edit-pdf`, `pdf-add-text`, `pdf-add-image`, `pdf-whiteout`.

## pdf-extract

Keep only the chosen pages, in the order given

Keep pages 1 and 3:

```bash
kimoyo pdf-extract report.pdf --pages 1,3 -o out/picked.pdf
```

Keep the even pages:

```bash
kimoyo pdf-extract report.pdf --pages even -o out/even.pdf
```

Last page first:

```bash
kimoyo pdf-extract report.pdf --pages last,1-3 -o out/last-first.pdf
```

Over MCP (`run_tool`):

```json
{
  "name": "pdf-extract",
  "arguments": {
    "input": "report.pdf",
    "pages": "1,3",
    "output": "out/picked.pdf"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | PDF file |
| `pages` | text, 1 to 2000 characters | yes |  | Pages, like 1-3,5,8- or odd, even, last; ranges may run backwards (5-1) |
| `password` | text, 1 to 128 characters | no |  | Password, if the PDF is protected |
| `output` | output path | no |  | Output PDF file, or a folder |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `pdf-extract-pages`, `pdf-extract-odd-even`, `pdf-extract-odd`, `pdf-extract-even`.

## pdf-flatten

Burn form fields and annotations into the page content so they can no longer be edited

Flatten a filled form:

```bash
kimoyo pdf-flatten form.pdf -o out/flat.pdf
```

Over MCP (`run_tool`):

```json
{
  "name": "pdf-flatten",
  "arguments": {
    "input": "form.pdf",
    "output": "out/flat.pdf"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | PDF file |
| `password` | text, 1 to 128 characters | no |  | Password, if the PDF is protected |
| `output` | output path | no |  | Output PDF file, or a folder |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `flatten-pdf`.

## pdf-fonts

List the fonts in a PDF with type, embedding, subsetting, encoding and pages

List embedded fonts:

```bash
kimoyo pdf-fonts report.pdf
```

Over MCP (`run_tool`):

```json
{
  "name": "pdf-fonts",
  "arguments": {
    "input": "report.pdf"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | PDF file |
| `password` | text, 1 to 128 characters | no |  | Password, if the PDF is protected |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `pdf-font-list`.

## pdf-forms

List the fields of a PDF form with where they sit, fill text fields, checkboxes, radio buttons and dropdowns, or add new fields by hand or by finding blanks

List the form fields:

```bash
kimoyo pdf-forms form.pdf
```

Fill in the form:

```bash
kimoyo pdf-forms form.pdf --values '{"name":"Ada Lovelace","email":"ada@example.com","agree":true,"plan":"Pro"}' -o out/filled.pdf
```

Add a text field and a dropdown:

```bash
kimoyo pdf-forms report.pdf --fields '[{"type":"text","page":1,"x":72,"y":600,"width":200,"height":20,"name":"signer"},{"type":"dropdown","page":1,"x":300,"y":600,"width":120,"height":20,"options":["Yes","No"]}]' -o out/new-form.pdf
```

Over MCP (`run_tool`):

```json
{
  "name": "pdf-forms",
  "arguments": {
    "input": "form.pdf"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | PDF file |
| `values` | JSON value | no |  | Values to fill, like {"name": "Ada", "agree": true}; omit to list the fields. Checkboxes take true or false, or any string, where off, false, no and an empty string uncheck and anything else checks; radio buttons take one of their listed states |
| `fields` | JSON value | no |  | Fields to add: a list of objects with `type` (text, multiline, checkbox, dropdown), `page`, x, y, width, height in points from the top-left corner of the page as displayed, and optional `name` and `options` (needed for dropdown: a list, or text separated by commas) |
| `detect` | boolean | no | `false` | Add a text field over every run of 4 or more underscores and a checkbox over every \[ \], \[\] or box character |
| `password` | text, 1 to 128 characters | no |  | Password, if the PDF is protected |
| `output` | output path | no |  | Output PDF file, or a folder |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `pdf-form-fill`, `pdf-form-fields`, `fill-pdf`.

## pdf-grayscale

Turn every color in a PDF into shades of gray for cheaper printing; text and drawings stay sharp. Gradients and spot colors keep their colors

Gray copy for printing:

```bash
kimoyo pdf-grayscale report.pdf -o out/gray.pdf
```

Over MCP (`run_tool`):

```json
{
  "name": "pdf-grayscale",
  "arguments": {
    "input": "report.pdf",
    "output": "out/gray.pdf"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | PDF file |
| `password` | text, 1 to 128 characters | no |  | Password, if the PDF is protected |
| `output` | output path | no |  | Output PDF file, or a folder |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `pdf-to-grayscale`, `pdf-black-and-white`.

## pdf-header-footer

Add a header and/or footer; {page}, {total}, {date} and {file} are replaced

Header and footer with page numbers:

```bash
kimoyo pdf-header-footer report.pdf --header 'Quarterly report' --footer '{file} - page {page} of {total}' -o out/headed.pdf
```

Dated footer on later pages:

```bash
kimoyo pdf-header-footer report.pdf --footer 'Printed {date}' --align right --date 2026-12-06 --pages 2- -o out/dated.pdf
```

Over MCP (`run_tool`):

```json
{
  "name": "pdf-header-footer",
  "arguments": {
    "input": "report.pdf",
    "header": "Quarterly report",
    "footer": "{file} - page {page} of {total}",
    "output": "out/headed.pdf"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | PDF file |
| `header` | text, 1 to 300 characters | no |  | Header text |
| `footer` | text, 1 to 300 characters | no |  | Footer text |
| `align` | one of: left, center, right | no | `center` | Alignment |
| `font_size` | integer, 4 to 96 | no | `9` | Font size in points |
| `margin` | number, 6 to 300 | no | `24` | Distance from the page edge in points |
| `color` | text, 3 to 7 characters | no | `#444444` | Text color as hex, like #333333 |
| `start` | integer, 0 to 1000000 | no | `1` | Number used for {page} on the first selected page |
| `date` | text, 1 to 60 characters | no |  | Text for {date} (default: today as YYYY-MM-DD) |
| `pages` | text, 1 to 2000 characters | no | `all` | Pages, like 1-3,5,8- or odd, even, last; ranges may run backwards (5-1) |
| `password` | text, 1 to 128 characters | no |  | Password, if the PDF is protected |
| `output` | output path | no |  | Output PDF file, or a folder |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `pdf-add-date`, `pdf-header`, `pdf-footer`.

## pdf-images

Extract embedded images; JPEGs are saved byte for byte, others as PNG

Extract embedded images:

```bash
kimoyo pdf-images scan.pdf -o out/images
```

Extract everything as PNG:

```bash
kimoyo pdf-images scan.pdf --format png -o out/png
```

Over MCP (`run_tool`):

```json
{
  "name": "pdf-images",
  "arguments": {
    "input": "scan.pdf",
    "output": "out/images"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | PDF file |
| `format` | one of: original, png | no | `original` | `original` keeps JPEG and JPEG 2000 data as is; `png` converts everything |
| `min_size` | integer, 1 to 10000 | no | `1` | Skip images narrower or shorter than this many pixels |
| `password` | text, 1 to 128 characters | no |  | Password, if the PDF is protected |
| `output` | output path | no |  | Folder for the images (default: beside the input) |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `pdf-extract-images`.

## pdf-info

Inspect a PDF: version, pages, page size, encryption, permissions and document properties

Inspect a PDF:

```bash
kimoyo pdf-info report.pdf
```

Inspect a password-protected PDF:

```bash
kimoyo pdf-info locked.pdf --password correct-horse
```

Over MCP (`run_tool`):

```json
{
  "name": "pdf-info",
  "arguments": {
    "input": "report.pdf"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | PDF file |
| `password` | text, 1 to 128 characters | no |  | Password, if the PDF is protected |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `pdf-inspector`, `pdf-version`, `pdf-properties`.

## pdf-interleave

Alternate the pages of two PDFs, for example scanned fronts and backs

Alternate two documents:

```bash
kimoyo pdf-interleave report.pdf --second appendix.pdf -o out/interleaved.pdf
```

Merge duplex scans with backs in reverse:

```bash
kimoyo pdf-interleave report.pdf --second report.pdf --reverse-second -o out/duplex.pdf
```

Over MCP (`run_tool`):

```json
{
  "name": "pdf-interleave",
  "arguments": {
    "input": "report.pdf",
    "second": "appendix.pdf",
    "output": "out/interleaved.pdf"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | PDF file |
| `second` | path to an existing file | yes |  | PDF whose pages go in between |
| `reverse_second` | boolean | no | `false` | Take the second PDF back to front (for duplex scans) |
| `password` | text, 1 to 128 characters | no |  | Password, if the PDF is protected |
| `output` | output path | no |  | Output PDF file, or a folder |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `pdf-collate`.

## pdf-links

List the links in a PDF: web addresses, jumps to other pages and file links

List the links:

```bash
kimoyo pdf-links guide.pdf
```

Include addresses in the text:

```bash
kimoyo pdf-links guide.pdf --text-urls
```

Over MCP (`run_tool`):

```json
{
  "name": "pdf-links",
  "arguments": {
    "input": "guide.pdf"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | PDF file |
| `text_urls` | boolean | no | `false` | Also find web addresses written in the text without a link |
| `password` | text, 1 to 128 characters | no |  | Password, if the PDF is protected |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `pdf-extract-links`, `pdf-urls`.

## pdf-margins

Add white margins, either growing the page or shrinking the content

Widen the side margins:

```bash
kimoyo pdf-margins report.pdf --right 25 --left 25 -o out/margins.pdf
```

Shrink content inside one-inch margins:

```bash
kimoyo pdf-margins report.pdf --top 1 --bottom 1 --unit in --mode shrink -o out/shrunk.pdf
```

Over MCP (`run_tool`):

```json
{
  "name": "pdf-margins",
  "arguments": {
    "input": "report.pdf",
    "left": 25,
    "right": 25,
    "output": "out/margins.pdf"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | PDF file |
| `top` | number, 0 to 5000 | no | `0` | Top margin |
| `right` | number, 0 to 5000 | no | `0` | Right margin |
| `bottom` | number, 0 to 5000 | no | `0` | Bottom margin |
| `left` | number, 0 to 5000 | no | `0` | Left margin |
| `unit` | one of: mm, cm, in, pt | no | `mm` | Unit for the margins |
| `mode` | one of: expand, shrink | no | `expand` | `expand` grows the page; `shrink` keeps the size and scales content down |
| `pages` | text, 1 to 2000 characters | no | `all` | Pages, like 1-3,5,8- or odd, even, last; ranges may run backwards (5-1) |
| `password` | text, 1 to 128 characters | no |  | Password, if the PDF is protected |
| `output` | output path | no |  | Output PDF file, or a folder |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `pdf-add-margins`.

## pdf-merge

Combine several PDFs into one, in the order given

Merge two PDFs:

```bash
kimoyo pdf-merge report.pdf appendix.pdf -o out/merged.pdf
```

One bookmark per file:

```bash
kimoyo pdf-merge report.pdf appendix.pdf --bookmarks -o out/bookmarked.pdf
```

Sandwich a report between cover pages:

```bash
kimoyo pdf-merge appendix.pdf report.pdf appendix.pdf -o out/bundle.pdf
```

Over MCP (`run_tool`):

```json
{
  "name": "pdf-merge",
  "arguments": {
    "input": [
      "report.pdf",
      "appendix.pdf"
    ],
    "output": "out/merged.pdf"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | 2 to 500 paths to existing files | yes |  | PDF files to merge, in order |
| `bookmarks` | boolean | no | `false` | Add a bookmark at the start of each file, with that file's own bookmarks under it |
| `password` | text, 1 to 128 characters | no |  | Password, if the PDF is protected |
| `output` | output path | no |  | Output PDF file |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `merge-pdf`, `combine-pdf`.

## pdf-metadata

Set or clear the title, author, subject, keywords, creator and producer; an empty value clears a field

Set the title and author:

```bash
kimoyo pdf-metadata report.pdf --title 'Quarterly report' --author 'Ada Lovelace' -o out/titled.pdf
```

Clear the producer:

```bash
kimoyo pdf-metadata report.pdf --producer '' -o out/cleared.pdf
```

Over MCP (`run_tool`):

```json
{
  "name": "pdf-metadata",
  "arguments": {
    "input": "report.pdf",
    "title": "Quarterly report",
    "author": "Ada Lovelace",
    "output": "out/titled.pdf"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | PDF file |
| `title` | text, 0 to 1000 characters | no |  | Document title |
| `author` | text, 0 to 1000 characters | no |  | Author |
| `subject` | text, 0 to 1000 characters | no |  | Subject |
| `keywords` | text, 0 to 1000 characters | no |  | Keywords, comma separated |
| `creator` | text, 0 to 1000 characters | no |  | Application that created the original |
| `producer` | text, 0 to 1000 characters | no |  | Application that produced the PDF |
| `password` | text, 1 to 128 characters | no |  | Password, if the PDF is protected |
| `output` | output path | no |  | Output PDF file, or a folder |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `pdf-metadata-editor`, `pdf-edit-metadata`.

## pdf-n-up

Put 2, 4, 6, 8, 9 or 16 pages on each sheet

Four pages per sheet:

```bash
kimoyo pdf-n-up report.pdf -o out/4up.pdf
```

Two pages per A4 sheet with borders:

```bash
kimoyo pdf-n-up report.pdf --per-sheet 2 --paper a4 --border -o out/2up.pdf
```

Over MCP (`run_tool`):

```json
{
  "name": "pdf-n-up",
  "arguments": {
    "input": "report.pdf",
    "output": "out/4up.pdf"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | PDF file |
| `per_sheet` | one of: 2, 4, 6, 8, 9, 16 | no | `4` | Pages per sheet |
| `paper` | one of: auto, a3, a4, a5, letter, legal, tabloid | no | `auto` | Sheet size; auto keeps the source page size |
| `margin` | number, 0 to 144 | no | `18` | Sheet margin in points |
| `gap` | number, 0 to 72 | no | `8` | Space between pages in points |
| `border` | boolean | no | `false` | Draw a thin frame around each page |
| `password` | text, 1 to 128 characters | no |  | Password, if the PDF is protected |
| `output` | output path | no |  | Output PDF file, or a folder |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `pdf-nup`, `pdf-pages-per-sheet`.

## pdf-organize

Rebuild a PDF from a page layout: keep, drop, repeat and rotate pages in one pass

Rotate, drop and repeat in one pass:

```bash
kimoyo pdf-organize report.pdf --layout 1,3r90,4,1 -o out/organized.pdf
```

Keep pages 2 to 4 upside down:

```bash
kimoyo pdf-organize report.pdf --layout 2-4r180 -o out/flipped.pdf
```

Over MCP (`run_tool`):

```json
{
  "name": "pdf-organize",
  "arguments": {
    "input": "report.pdf",
    "layout": "1,3r90,4,1",
    "output": "out/organized.pdf"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | PDF file |
| `layout` | text, 1 to 20000 characters | yes |  | Pages in the new order; add r90, r180 or r270 to rotate, like 1,3r90,5-7,1 |
| `password` | text, 1 to 128 characters | no |  | Password, if the PDF is protected |
| `output` | output path | no |  | Output PDF file, or a folder |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `pdf-organizer`.

## pdf-page-count

Count the pages of one or many PDFs

Count pages in several PDFs:

```bash
kimoyo pdf-page-count report.pdf appendix.pdf
```

Over MCP (`run_tool`):

```json
{
  "name": "pdf-page-count",
  "arguments": {
    "input": [
      "report.pdf",
      "appendix.pdf"
    ]
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | 1 to 1000 paths to existing files | yes |  | PDF files |
| `password` | text, 1 to 128 characters | no |  | Password, if the PDF is protected |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `pdf-page-counter`.

## pdf-page-dimensions

List every page's size and orientation and match standard paper sizes

Page sizes in points:

```bash
kimoyo pdf-page-dimensions report.pdf
```

Page sizes in millimeters:

```bash
kimoyo pdf-page-dimensions report.pdf --unit mm
```

Over MCP (`run_tool`):

```json
{
  "name": "pdf-page-dimensions",
  "arguments": {
    "input": "report.pdf"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | PDF file |
| `unit` | one of: pt, mm, cm, in, px | no | `pt` | Unit for the sizes |
| `password` | text, 1 to 128 characters | no |  | Password, if the PDF is protected |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `pdf-page-size`.

## pdf-page-numbers

Number pages, with formats like {page} or Page {page} of {total}

Number every page:

```bash
kimoyo pdf-page-numbers report.pdf -o out/numbered.pdf
```

Page X of Y at the top right:

```bash
kimoyo pdf-page-numbers report.pdf --format 'Page {page} of {total}' --position top-right -o out/page-of.pdf
```

Start at 10 from page 2:

```bash
kimoyo pdf-page-numbers report.pdf --start 10 --pages 2- -o out/from-ten.pdf
```

Over MCP (`run_tool`):

```json
{
  "name": "pdf-page-numbers",
  "arguments": {
    "input": "report.pdf",
    "output": "out/numbered.pdf"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | PDF file |
| `format` | text, 1 to 100 characters | no | `{page}` | Label format; {page} and {total} are replaced |
| `position` | one of: bottom-center, bottom-right, bottom-left, top-center, top-right, top-left | no | `bottom-center` | Where to place it |
| `start` | integer, 0 to 1000000 | no | `1` | Number for the first selected page |
| `font_size` | integer, 4 to 96 | no | `10` | Font size in points |
| `margin` | number, 6 to 300 | no | `28` | Distance from the page edge in points |
| `color` | text, 3 to 7 characters | no | `#333333` | Text color as hex, like #333333 |
| `pages` | text, 1 to 2000 characters | no | `all` | Pages, like 1-3,5,8- or odd, even, last; ranges may run backwards (5-1) |
| `password` | text, 1 to 128 characters | no |  | Password, if the PDF is protected |
| `output` | output path | no |  | Output PDF file, or a folder |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `add-page-numbers`.

## pdf-present

Present a PDF full screen in the terminal: arrows, space and page keys move, a number then Enter jumps, q quits

Present from the first page:

```bash
kimoyo pdf-present report.pdf
```

Start on page 2:

```bash
kimoyo pdf-present report.pdf --start 2
```

Over MCP (`run_tool`):

```json
{
  "name": "pdf-present",
  "arguments": {
    "input": "report.pdf"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | PDF file |
| `start` | integer, 1 to 1000000 | no | `1` | Page to begin on |
| `password` | text, 1 to 128 characters | no |  | Password, if the PDF is protected |
| `protocol` | one of: auto, kitty, iterm, sixel, blocks | no | `auto` | How to draw; auto picks the best one the terminal supports |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Interactive: runs in a terminal and is not offered over MCP.

Aliases: `pdf-presentation`, `pdf-slideshow`.

## pdf-protect

Encrypt a PDF with AES-256: a password to open it and/or restrictions on printing, copying and editing

Require a password to open:

```bash
kimoyo pdf-protect report.pdf --user-password open-sesame -o out/protected.pdf
```

Block printing and copying:

```bash
kimoyo pdf-protect report.pdf --owner-password admin-pass --no-print --no-copy -o out/restricted.pdf
```

Over MCP (`run_tool`):

```json
{
  "name": "pdf-protect",
  "arguments": {
    "input": "report.pdf",
    "user_password": "open-sesame",
    "output": "out/protected.pdf"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | PDF file |
| `user_password` | text, 1 to 128 characters | no |  | Password needed to open the PDF |
| `owner_password` | text, 1 to 128 characters | no |  | Password needed to change permissions (generated when restrictions are set without one) |
| `no_print` | boolean | no | `false` | Disallow printing |
| `no_copy` | boolean | no | `false` | Disallow copying text and images |
| `no_modify` | boolean | no | `false` | Disallow editing and page assembly |
| `no_annotate` | boolean | no | `false` | Disallow comments and form filling |
| `password` | text, 1 to 128 characters | no |  | Password, if the PDF is protected |
| `output` | output path | no |  | Output PDF file, or a folder |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `pdf-password`, `pdf-encrypt`, `pdf-restrict`.

## pdf-redact

Truly redact a PDF: find words, patterns or areas, burn black boxes into a raster of each affected page so nothing underneath survives, strip metadata, attachments and matching form fields, and check all text in the finished file separately before writing it; pages with pictures or drawn shapes, which can't be searched, are listed in review\_pages; the file is only done when `verified` is true, so scripts must check that and not the exit code

Redact a phrase everywhere:

```bash
kimoyo pdf-redact appendix.pdf --terms 'lazy dog' -o out/redacted.pdf
```

Redact links and black out a box:

```bash
kimoyo pdf-redact guide.pdf --patterns urls emails --areas '[{"page":1,"x":40,"y":40,"width":200,"height":30}]' --dpi 150 -o out/clean.pdf
```

Preview matches without writing:

```bash
kimoyo pdf-redact report.pdf --terms 'fox jumps' --pages 1 --dry-run
```

Over MCP (`run_tool`):

```json
{
  "name": "pdf-redact",
  "arguments": {
    "input": "appendix.pdf",
    "terms": [
      "lazy dog"
    ],
    "output": "out/redacted.pdf"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | 1 to 1000 paths to existing files | yes |  | One or more PDF files; each is reported on its own, and one that fails does not undo the others |
| `terms` | list of 1 to 1000 strings | no |  | Words or phrases to redact |
| `patterns` | list of 1 to 7 strings | no |  | Built-in patterns to redact: emails, phones, cards, ssn, ips, urls, dates (a three-part version number like 1.12.26 also counts as a date) |
| `areas` | JSON value | no |  | JSON array of rectangles to black out: {page, x, y, width, height} in points from the top-left corner; page may be a list like 1-3 or all |
| `regex` | boolean | no | `false` | Treat each term as a regular expression |
| `case_sensitive` | boolean | no | `false` | Match terms with exact case |
| `whole_word` | boolean | no | `false` | Match terms only as whole words |
| `pages` | text, 1 to 2000 characters | no | `all` | Pages, like 1-3,5,8- or odd, even, last; ranges may run backwards (5-1) |
| `dpi` | integer, 72 to 600 | no | `200` | Resolution for the rasterized redacted pages |
| `color` | text, 3 to 7 characters | no | `#000000` | Box color as hex, like #000000 |
| `padding` | number, 0 to 20 | no | `1` | Extra margin around each match in points |
| `searchable` | boolean | no | `false` | Keep the words outside the black boxes searchable and selectable by laying an invisible copy of them over each redacted page |
| `dry_run` | boolean | no | `false` | Only report what would be redacted; write nothing |
| `allow_unverified` | boolean | no | `false` | Write the file even if the final check finds a leftover or cannot read part of it; it is reported with verified: false |
| `password` | text, 1 to 128 characters | no |  | Password, if the PDF is protected |
| `output` | output path | no |  | Output PDF file, or a folder |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `redact-pdf`, `pdf-redaction`, `pdf-redactor`.

## pdf-remove-metadata

Strip the document information dictionary and every XMP metadata stream

Strip all metadata:

```bash
kimoyo pdf-remove-metadata report.pdf -o out/clean.pdf
```

Over MCP (`run_tool`):

```json
{
  "name": "pdf-remove-metadata",
  "arguments": {
    "input": "report.pdf",
    "output": "out/clean.pdf"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | PDF file |
| `password` | text, 1 to 128 characters | no |  | Password, if the PDF is protected |
| `output` | output path | no |  | Output PDF file, or a folder |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `pdf-strip-metadata`.

## pdf-reorder

Put every page in a new order; each page must appear exactly once

Move the last page to the front:

```bash
kimoyo pdf-reorder report.pdf --order 4,1-3 -o out/reordered.pdf
```

Reverse with a backwards range:

```bash
kimoyo pdf-reorder report.pdf --order 4-1 -o out/backwards.pdf
```

Over MCP (`run_tool`):

```json
{
  "name": "pdf-reorder",
  "arguments": {
    "input": "report.pdf",
    "order": "4,1-3",
    "output": "out/reordered.pdf"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | PDF file |
| `order` | text, 1 to 20000 characters | yes |  | The new order, like 3,1,2 or 10-1 |
| `password` | text, 1 to 128 characters | no |  | Password, if the PDF is protected |
| `output` | output path | no |  | Output PDF file, or a folder |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

## pdf-repair

Rebuild a damaged PDF; when its structure is beyond rebuilding, keep every page that still draws as a picture with searchable text

Rebuild a PDF:

```bash
kimoyo pdf-repair report.pdf -o out/repaired.pdf
```

Over MCP (`run_tool`):

```json
{
  "name": "pdf-repair",
  "arguments": {
    "input": "report.pdf",
    "output": "out/repaired.pdf"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | PDF file |
| `password` | text, 1 to 128 characters | no |  | Password, if the PDF is protected |
| `output` | output path | no |  | Output PDF file, or a folder |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `repair-pdf`, `pdf-fix`.

## pdf-resize

Change the paper size (A3, A4, A5, Letter, Legal, Tabloid), scaling content to fit

Convert A4 to US Letter:

```bash
kimoyo pdf-resize report.pdf --size letter -o out/letter.pdf
```

Fill A5 sheets edge to edge:

```bash
kimoyo pdf-resize report.pdf --size a5 --fit fill -o out/a5.pdf
```

A5 landscape with a margin:

```bash
kimoyo pdf-resize report.pdf --size a5 --orientation landscape --margin 18 -o out/a5.pdf
```

Over MCP (`run_tool`):

```json
{
  "name": "pdf-resize",
  "arguments": {
    "input": "report.pdf",
    "size": "letter",
    "output": "out/letter.pdf"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | PDF file |
| `size` | one of: a3, a4, a5, letter, legal, tabloid | no | `a4` | Target paper size |
| `orientation` | one of: auto, portrait, landscape | no | `auto` | Page orientation; auto follows each page |
| `margin` | number, 0 to 144 | no | `0` | White margin around the content in points |
| `fit` | one of: fit, fill | no | `fit` | fit scales each page to fit inside the paper; fill covers the paper and crops what spills over |
| `pages` | text, 1 to 2000 characters | no | `all` | Pages, like 1-3,5,8- or odd, even, last; ranges may run backwards (5-1) |
| `password` | text, 1 to 128 characters | no |  | Password, if the PDF is protected |
| `output` | output path | no |  | Output PDF file, or a folder |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `resize-pdf`, `pdf-to-a4`, `pdf-to-letter`.

## pdf-reverse

Reverse the page order

Reverse the page order:

```bash
kimoyo pdf-reverse report.pdf -o out/reversed.pdf
```

Over MCP (`run_tool`):

```json
{
  "name": "pdf-reverse",
  "arguments": {
    "input": "report.pdf",
    "output": "out/reversed.pdf"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | PDF file |
| `password` | text, 1 to 128 characters | no |  | Password, if the PDF is protected |
| `output` | output path | no |  | Output PDF file, or a folder |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

## pdf-rotate

Rotate pages by 90, 180 or 270 degrees

Rotate every page clockwise:

```bash
kimoyo pdf-rotate report.pdf -o out/rotated.pdf
```

Turn page 2 upside down:

```bash
kimoyo pdf-rotate report.pdf --angle 180 --pages 2 -o out/upside.pdf
```

Rotate odd pages counterclockwise:

```bash
kimoyo pdf-rotate report.pdf --angle -90 --pages odd -o out/odd.pdf
```

Over MCP (`run_tool`):

```json
{
  "name": "pdf-rotate",
  "arguments": {
    "input": "report.pdf",
    "output": "out/rotated.pdf"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | PDF file |
| `angle` | one of: 90, 180, 270, -90 | no | `90` | Clockwise rotation in degrees |
| `pages` | text, 1 to 2000 characters | no | `all` | Pages, like 1-3,5,8- or odd, even, last; ranges may run backwards (5-1) |
| `password` | text, 1 to 128 characters | no |  | Password, if the PDF is protected |
| `output` | output path | no |  | Output PDF file, or a folder |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `rotate-pdf`.

## pdf-screenshot

Render a region of a page to a PNG, JPG, WebP, QOI, PNM or farbfeld image; coordinates start at the top-left corner

Capture the top-left corner:

```bash
kimoyo pdf-screenshot report.pdf --width 300 --height 120 -o out/region.png
```

Capture a region in percent:

```bash
kimoyo pdf-screenshot report.pdf --page 2 --x 10 --y 10 --width 50 --height 20 --unit percent --format jpg -o out/region.jpg
```

Over MCP (`run_tool`):

```json
{
  "name": "pdf-screenshot",
  "arguments": {
    "input": "report.pdf",
    "width": 300,
    "height": 120,
    "output": "out/region.png"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | PDF file |
| `page` | integer, 1 to 1000000 | no | `1` | Page number |
| `x` | number, 0 to 100000 | no | `0` | Left edge of the region |
| `y` | number, 0 to 100000 | no | `0` | Top edge of the region |
| `width` | number, 0.01 to 100000 | no |  | Region width (default: to the right edge) |
| `height` | number, 0.01 to 100000 | no |  | Region height (default: to the bottom edge) |
| `unit` | one of: pt, mm, in, percent | no | `pt` | Unit for x, y, width and height |
| `dpi` | integer, 36 to 600 | no | `200` | Resolution in dots per inch |
| `format` | one of: png, jpg, webp, qoi, pnm, farbfeld | no |  | Image format (default: from the output name, else png); qoi, pnm (binary P6) and farbfeld are simple pixel formats that need no image decoder |
| `quality` | integer, 1 to 100 | no | `90` | JPG quality |
| `password` | text, 1 to 128 characters | no |  | Password, if the PDF is protected |
| `output` | output path | no |  | Output image |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

## pdf-search

Find text in a PDF and list every match with its page and line

Find a phrase:

```bash
kimoyo pdf-search report.pdf --query 'Line 100:'
```

Whole words with a regular expression:

```bash
kimoyo pdf-search report.pdf --query 'Line 1[0-2]' --whole-word --regex
```

Search a protected PDF:

```bash
kimoyo pdf-search locked.pdf --query 'lazy dog' --limit 5 --password correct-horse
```

Over MCP (`run_tool`):

```json
{
  "name": "pdf-search",
  "arguments": {
    "input": "report.pdf",
    "query": "Line 100:"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | PDF file |
| `query` | text, 1 to 500 characters | yes |  | Text to look for |
| `case_sensitive` | boolean | no | `false` | Match upper and lower case exactly |
| `whole_word` | boolean | no | `false` | Only match whole words |
| `regex` | boolean | no | `false` | Treat the query as a regular expression |
| `limit` | integer, 1 to 100000 | no | `1000` | Stop after this many matches |
| `pages` | text, 1 to 2000 characters | no | `all` | Pages, like 1-3,5,8- or odd, even, last; ranges may run backwards (5-1) |
| `password` | text, 1 to 128 characters | no |  | Password, if the PDF is protected |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `pdf-find`, `search-pdf`.

## pdf-sign

Place a signature image and/or typed signature on pages (a visual signature, not a digital certificate)

Typed signature on the last page:

```bash
kimoyo pdf-sign report.pdf --text 'Ada Lovelace' --date --date-text 2026-12-06 --line -o out/signed.pdf
```

Signature image at a fixed spot:

```bash
kimoyo pdf-sign report.pdf --image photo.png --pages 1 --x 72 --y 72 --width 120 -o out/signed-image.pdf
```

Over MCP (`run_tool`):

```json
{
  "name": "pdf-sign",
  "arguments": {
    "input": "report.pdf",
    "text": "Ada Lovelace",
    "date": true,
    "date_text": "2026-12-06",
    "line": true,
    "output": "out/signed.pdf"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | PDF file |
| `image` | path to an existing file | no |  | Signature image, ideally a PNG with a transparent background |
| `text` | text, 1 to 80 characters | no |  | Typed signature, like your name |
| `pages` | text, 1 to 2000 characters | no | `last` | Pages, like 1-3,5,8- or odd, even, last; ranges may run backwards (5-1) |
| `position` | one of: bottom-center, bottom-right, bottom-left, top-center, top-right, top-left | no | `bottom-right` | Where to place it |
| `x` | number, 0 to 20000 | no |  | Left edge in points from the left of the page (overrides position) |
| `y` | number, 0 to 20000 | no |  | Bottom edge in points from the bottom of the page (overrides position) |
| `width` | number, 20 to 600 | no | `160` | Signature width in points |
| `margin` | number, 6 to 300 | no | `54` | Distance from the page edge in points |
| `color` | text, 3 to 7 characters | no | `#1a2f6b` | Text color as hex, like #333333 |
| `date` | boolean | no | `false` | Add a 'Signed \<date>' line under the signature |
| `date_text` | text, 1 to 60 characters | no |  | Date to print (default: today) |
| `line` | boolean | no | `false` | Draw a signature line |
| `password` | text, 1 to 128 characters | no |  | Password, if the PDF is protected |
| `output` | output path | no |  | Output PDF file, or a folder |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `sign-pdf`, `pdf-signature`.

## pdf-size-analyzer

Break down what takes up space in a PDF: images, fonts, page content, metadata

See what takes up space:

```bash
kimoyo pdf-size-analyzer report.pdf
```

Analyze an image-heavy PDF:

```bash
kimoyo pdf-size-analyzer scan.pdf
```

Over MCP (`run_tool`):

```json
{
  "name": "pdf-size-analyzer",
  "arguments": {
    "input": "report.pdf"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | PDF file |
| `password` | text, 1 to 128 characters | no |  | Password, if the PDF is protected |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

## pdf-split

Split a PDF into several files by page ranges, every page or every N pages

Split by ranges:

```bash
kimoyo pdf-split report.pdf --ranges 1-2,3- -o out/parts
```

One file per page:

```bash
kimoyo pdf-split report.pdf --mode each -o out/pages
```

Every three pages:

```bash
kimoyo pdf-split report.pdf --mode every --size 3 -o out/chunks
```

Over MCP (`run_tool`):

```json
{
  "name": "pdf-split",
  "arguments": {
    "input": "report.pdf",
    "ranges": "1-2,3-",
    "output": "out/parts"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | PDF file |
| `mode` | one of: ranges, each, every | no | `ranges` | How to split |
| `ranges` | text, 1 to 2000 characters | no |  | Comma-separated ranges, one file each, like 1-3,4-6,7- |
| `size` | integer, 1 to 10000 | no | `2` | Pages per file when mode is `every` |
| `password` | text, 1 to 128 characters | no |  | Password, if the PDF is protected |
| `output` | output path | no |  | Folder for the parts (default: beside the input) |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `split-pdf`, `pdf-burst`, `pdf-split-every-page`, `pdf-split-every-n`.

## pdf-structure

Show the internal structure: object types, streams and filters, page tree, xref and revisions

Show the object structure:

```bash
kimoyo pdf-structure report.pdf
```

Inspect an encrypted file:

```bash
kimoyo pdf-structure locked.pdf --password correct-horse
```

Over MCP (`run_tool`):

```json
{
  "name": "pdf-structure",
  "arguments": {
    "input": "report.pdf"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | PDF file |
| `password` | text, 1 to 128 characters | no |  | Password, if the PDF is protected |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

## pdf-text-layout

Every line, word and character on each page with its box, font size, font name, bold and italic, in points from the top-left corner of the page as displayed

Words and their boxes:

```bash
kimoyo pdf-text-layout report.pdf --pages 1
```

Character boxes for selection:

```bash
kimoyo pdf-text-layout appendix.pdf --pages 1 --chars
```

Over MCP (`run_tool`):

```json
{
  "name": "pdf-text-layout",
  "arguments": {
    "input": "report.pdf",
    "pages": "1"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | PDF file |
| `pages` | text, 1 to 2000 characters | no | `all` | Pages, like 1-3,5,8- or odd, even, last; ranges may run backwards (5-1) |
| `chars` | boolean | no | `false` | Also give a box for every character of each word |
| `annotations` | boolean | no | `false` | Include text drawn by annotations and form fields |
| `password` | text, 1 to 128 characters | no |  | Password, if the PDF is protected |
| `output` | output path | no |  | Save the layout to this .json file |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `pdf-word-boxes`, `pdf-char-boxes`.

## pdf-to-html

Convert a PDF's text to a clean HTML page with headings and paragraphs

Convert to HTML:

```bash
kimoyo pdf-to-html report.pdf -o out/report.html
```

Keep the headings of a guide:

```bash
kimoyo pdf-to-html guide.pdf -o out/guide.html
```

Over MCP (`run_tool`):

```json
{
  "name": "pdf-to-html",
  "arguments": {
    "input": "report.pdf",
    "output": "out/report.html"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | PDF file |
| `pages` | text, 1 to 2000 characters | no | `all` | Pages, like 1-3,5,8- or odd, even, last; ranges may run backwards (5-1) |
| `password` | text, 1 to 128 characters | no |  | Password, if the PDF is protected |
| `output` | output path | no |  | Output HTML file |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

## pdf-to-image

Render pages to PNG, JPG, WebP, QOI, PNM or farbfeld images at a chosen DPI

First page as PNG:

```bash
kimoyo pdf-to-image report.pdf --pages 1 -o out/page1.png
```

Every page as JPG at 72 DPI:

```bash
kimoyo pdf-to-image report.pdf --format jpg --dpi 72 --quality 80 -o out/pages
```

Pages 2 and 3 as WebP:

```bash
kimoyo pdf-to-image report.pdf --format webp --dpi 50 --pages 2-3 -o out/webp
```

First page as raw PNM pixels:

```bash
kimoyo pdf-to-image report.pdf --dpi 36 --pages 1 -o out/page1.ppm
```

Over MCP (`run_tool`):

```json
{
  "name": "pdf-to-image",
  "arguments": {
    "input": "report.pdf",
    "pages": "1",
    "output": "out/page1.png"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | PDF file |
| `format` | one of: png, jpg, webp, qoi, pnm, farbfeld | no |  | Image format (default: from the output name, else png); qoi, pnm (binary P6) and farbfeld are simple pixel formats that need no image decoder |
| `dpi` | integer, 36 to 600 | no | `150` | Resolution in dots per inch |
| `pages` | text, 1 to 2000 characters | no | `all` | Pages, like 1-3,5,8- or odd, even, last; ranges may run backwards (5-1) |
| `quality` | integer, 1 to 100 | no | `90` | JPG quality |
| `password` | text, 1 to 128 characters | no |  | Password, if the PDF is protected |
| `output` | output path | no |  | Output image (one page) or folder |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `pdf-to-images`, `pdf-to-png`, `pdf-to-jpg`, `pdf-to-jpeg`, `pdf-to-webp`.

## pdf-to-markdown

Convert a PDF's text to Markdown, turning large lines into headings and bullets into lists

Print a guide as Markdown:

```bash
kimoyo pdf-to-markdown guide.pdf
```

Save the first page as a .md file:

```bash
kimoyo pdf-to-markdown report.pdf --pages 1 -o out/report.md
```

Over MCP (`run_tool`):

```json
{
  "name": "pdf-to-markdown",
  "arguments": {
    "input": "guide.pdf"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | PDF file |
| `pages` | text, 1 to 2000 characters | no | `all` | Pages, like 1-3,5,8- or odd, even, last; ranges may run backwards (5-1) |
| `password` | text, 1 to 128 characters | no |  | Password, if the PDF is protected |
| `output` | output path | no |  | Write the Markdown to this .md file instead of printing it |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `pdf-to-md`.

## pdf-to-pdfa

Write an archival copy to PDF/A-2b rules, with its fonts, an sRGB profile and archive metadata embedded, keeping text and drawings or turning pages into pictures

Archive a PDF:

```bash
kimoyo pdf-to-pdfa report.pdf -o out/archive.pdf
```

Turn every page into a searchable picture:

```bash
kimoyo pdf-to-pdfa report.pdf --mode flatten -o out/flat-archive.pdf
```

Over MCP (`run_tool`):

```json
{
  "name": "pdf-to-pdfa",
  "arguments": {
    "input": "report.pdf",
    "output": "out/archive.pdf"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | PDF file |
| `mode` | one of: vector, flatten | no | `vector` | `vector` keeps text and drawings, and turns a page into a picture with searchable text only when its fonts cannot be embedded without losing text; `flatten` turns every page into such a picture |
| `title` | text, 1 to 300 characters | no |  | Document title for the archive metadata (default: the PDF's title, else the file name) |
| `password` | text, 1 to 128 characters | no |  | Password, if the PDF is protected |
| `output` | output path | no |  | Output PDF file, or a folder |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `pdfa`, `pdf-archive`.

## pdf-to-text

Extract the text of a PDF, page by page

Text of the first page:

```bash
kimoyo pdf-to-text report.pdf --pages 1
```

Save the text with page markers:

```bash
kimoyo pdf-to-text report.pdf --page-markers -o out/report.txt
```

Text of a protected PDF:

```bash
kimoyo pdf-to-text locked.pdf --password correct-horse
```

Over MCP (`run_tool`):

```json
{
  "name": "pdf-to-text",
  "arguments": {
    "input": "report.pdf",
    "pages": "1"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | PDF file |
| `pages` | text, 1 to 2000 characters | no | `all` | Pages, like 1-3,5,8- or odd, even, last; ranges may run backwards (5-1) |
| `password` | text, 1 to 128 characters | no |  | Password, if the PDF is protected |
| `page_markers` | boolean | no | `false` | Label each page with a --- Page N --- line |
| `output` | output path | no |  | Write the text to this .txt file instead of printing it |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `pdf-extract-text`, `pdf-text`.

## pdf-unlock

Remove the password and restrictions from a PDF you can open

Remove the password:

```bash
kimoyo pdf-unlock locked.pdf --password correct-horse -o out/unlocked.pdf
```

Over MCP (`run_tool`):

```json
{
  "name": "pdf-unlock",
  "arguments": {
    "input": "locked.pdf",
    "password": "correct-horse",
    "output": "out/unlocked.pdf"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | PDF file |
| `password` | text, 1 to 128 characters | yes |  | The PDF's password |
| `output` | output path | no |  | Output PDF file, or a folder |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `pdf-remove-password`, `pdf-decrypt`.

## pdf-view

Show PDF pages in the terminal at the full window width

First page:

```bash
kimoyo pdf-view report.pdf
```

Pages 1 to 3 as half blocks:

```bash
kimoyo pdf-view report.pdf --pages 1-3 --protocol blocks
```

Over MCP (`run_tool`):

```json
{
  "name": "pdf-view",
  "arguments": {
    "input": "report.pdf"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | PDF file |
| `pages` | text, 1 to 2000 characters | no | `1` | Pages, like 1-3,5,8- or odd, even, last; ranges may run backwards (5-1) |
| `password` | text, 1 to 128 characters | no |  | Password, if the PDF is protected |
| `width` | integer, 4 to 1000 | no |  | Columns to fill; defaults to the window width |
| `protocol` | one of: auto, kitty, iterm, sixel, blocks | no | `auto` | How to draw; auto picks the best one the terminal supports |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Interactive: runs in a terminal and is not offered over MCP.

Aliases: `pdf-viewer`.

## pdf-watermark

Stamp a text or image watermark on pages, tiled or at one of nine spots

Stamp DRAFT across every page:

```bash
kimoyo pdf-watermark report.pdf --text DRAFT -o out/draft.pdf
```

Tile a faint text watermark:

```bash
kimoyo pdf-watermark report.pdf --text CONFIDENTIAL --opacity 0.1 --layout tiled -o out/tiled.pdf
```

Put a logo at the bottom of page 1:

```bash
kimoyo pdf-watermark report.pdf --image photo.png --scale 30 --layout bottom --pages 1 -o out/logo.pdf
```

Small regular corner mark sized to the page:

```bash
kimoyo pdf-watermark report.pdf --text Internal --angle 0 --size 4 --weight regular --layout bottom-right -o out/corner.pdf
```

Over MCP (`run_tool`):

```json
{
  "name": "pdf-watermark",
  "arguments": {
    "input": "report.pdf",
    "text": "DRAFT",
    "output": "out/draft.pdf"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | PDF file |
| `text` | text, 1 to 200 characters | no |  | Watermark text |
| `image` | path to an existing file | no |  | Watermark image (PNG with transparency works best) |
| `opacity` | number, 0.02 to 1 | no | `0.2` | Opacity from 0.02 to 1 |
| `angle` | number, -90 to 90 | no | `45` | Text rotation in degrees |
| `color` | text, 3 to 7 characters | no | `#888888` | Text color as hex, like #333333 |
| `font_size` | integer, 6 to 300 | no |  | Font size in points; fits the page when neither this nor `size` is given |
| `size` | number, 1 to 50 | no |  | Font size as a percent of the page width, so every page size gets the same look |
| `weight` | one of: bold, regular | no | `bold` | Text weight |
| `scale` | number, 5 to 100 | no | `50` | Image width as a percent of the page width |
| `layout` | one of: center, tiled, top, bottom, left, right, top-left, top-right, bottom-left, bottom-right | no | `center` | Placement: tiled, or one of nine spots with a margin of 4% of the page |
| `behind` | boolean | no | `false` | Put the watermark under the page content |
| `pages` | text, 1 to 2000 characters | no | `all` | Pages, like 1-3,5,8- or odd, even, last; ranges may run backwards (5-1) |
| `password` | text, 1 to 128 characters | no |  | Password, if the PDF is protected |
| `output` | output path | no |  | Output PDF file, or a folder |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `watermark-pdf`.

## pdf-word-count

Count words and characters in a PDF, per page and in total

Count words:

```bash
kimoyo pdf-word-count report.pdf
```

Count words on pages 1 and 2:

```bash
kimoyo pdf-word-count report.pdf --pages 1-2
```

Over MCP (`run_tool`):

```json
{
  "name": "pdf-word-count",
  "arguments": {
    "input": "report.pdf"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | PDF file |
| `pages` | text, 1 to 2000 characters | no | `all` | Pages, like 1-3,5,8- or odd, even, last; ranges may run backwards (5-1) |
| `password` | text, 1 to 128 characters | no |  | Password, if the PDF is protected |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `pdf-word-counter`.

## pptx-to-pdf

Convert a PowerPoint .pptx to PDF, one page per slide with its text and tables

Convert slides:

```bash
kimoyo pptx-to-pdf slides.pptx -o out/slides.pdf
```

Larger body text:

```bash
kimoyo pptx-to-pdf slides.pptx --font-size 24 -o out/slides-large.pdf
```

Over MCP (`run_tool`):

```json
{
  "name": "pptx-to-pdf",
  "arguments": {
    "input": "slides.pptx",
    "output": "out/slides.pdf"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | PowerPoint .pptx file |
| `font_size` | integer, 8 to 48 | no | `18` | Body font size in points |
| `output` | output path | no |  | Output PDF file |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `powerpoint-to-pdf`.

## spreadsheet-to-pdf

Print a spreadsheet (.xlsx, .xlsm, .xlsb, .xls, .ods, .csv, .tsv) to PDF as ruled tables, turning wide sheets to landscape and splitting their columns over pages

Print an Excel workbook:

```bash
kimoyo spreadsheet-to-pdf book.xlsx -o out/book.pdf
```

Print a CSV on Letter paper without a header row:

```bash
kimoyo spreadsheet-to-pdf data.csv --header-row=false --page-size letter --margin 54 -o out/data.pdf
```

Over MCP (`run_tool`):

```json
{
  "name": "spreadsheet-to-pdf",
  "arguments": {
    "input": "book.xlsx",
    "output": "out/book.pdf"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Spreadsheet or CSV file |
| `header_row` | boolean | no | `true` | Treat the first row as a header: bold, shaded and repeated on every page |
| `page_size` | one of: a3, a4, a5, letter, legal, tabloid | no | `a4` | Paper size |
| `margin` | number, 18 to 144 | no |  | Margin on every side in points (72 per inch); when omitted, 42 at the top and bottom and 36 at the sides |
| `output` | output path | no |  | Output PDF file |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `xlsx-to-pdf`, `excel-to-pdf`, `ods-to-pdf`, `csv-to-pdf`.

## text-to-pdf

Typeset plain text as a PDF with wrapping and pagination

Typeset a text file:

```bash
kimoyo text-to-pdf -o out/notes.pdf --text-file notes.txt
```

Monospace landscape with page numbers:

```bash
kimoyo text-to-pdf 'Hello from Kimoyo' --page-size letter --landscape --font mono --page-numbers --title Hello -o out/hello.pdf
```

Over MCP (`run_tool`):

```json
{
  "name": "text-to-pdf",
  "arguments": {
    "text_file": "notes.txt",
    "output": "out/notes.pdf"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 16777216 characters | yes |  | Plain text |
| `page_size` | one of: a3, a4, a5, letter, legal, tabloid | no | `a4` | Paper size |
| `landscape` | boolean | no | `false` | Use landscape pages |
| `margin` | number, 18 to 144 | no | `56` | Page margin in points (72 per inch) |
| `font_size` | integer, 6 to 36 | no | `11` | Body font size in points |
| `font` | one of: sans, mono | no | `sans` | Typeface |
| `page_numbers` | boolean | no | `false` | Print page numbers in the footer |
| `title` | text, 1 to 300 characters | no |  | Document title stored in the PDF |
| `output` | output path | no |  | Output PDF file |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `txt-to-pdf`.
