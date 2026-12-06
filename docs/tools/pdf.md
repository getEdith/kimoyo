# PDF

48 tools.

- [`docx-to-pdf`](#docx-to-pdf): Convert a Word .docx to PDF, keeping headings, paragraphs, lists, tables, bold and italic
- [`images-to-pdf`](#images-to-pdf): Combine images into a PDF, one per page; JPEGs are embedded without re-encoding
- [`markdown-to-pdf`](#markdown-to-pdf): Typeset Markdown as a PDF: headings, lists, tables, code, quotes and links
- [`pdf-attachments`](#pdf-attachments): List files embedded in a PDF and optionally save them
- [`pdf-bates`](#pdf-bates): Add Bates numbers (prefix, zero-padded counter, suffix) to pages
- [`pdf-booklet`](#pdf-booklet): Impose pages for saddle-stitch booklet printing (two pages per side, in fold order)
- [`pdf-change-password`](#pdf-change-password): Replace a PDF's password, keeping its permissions
- [`pdf-color-space`](#pdf-color-space): Report the color spaces each page uses (RGB, CMYK, gray, spot colors, ICC)
- [`pdf-compare`](#pdf-compare): Compare two PDFs: text differences per page and, optionally, a pixel diff
- [`pdf-compress`](#pdf-compress): Shrink a PDF: compress streams, merge duplicates, drop unused objects and optionally downsample images
- [`pdf-crop`](#pdf-crop): Crop page edges by fixed margins, or trim surrounding white space automatically
- [`pdf-delete-blank`](#pdf-delete-blank): Find and remove blank pages
- [`pdf-delete-pages`](#pdf-delete-pages): Remove the chosen pages
- [`pdf-duplicate`](#pdf-duplicate): Repeat pages a number of times
- [`pdf-extract`](#pdf-extract): Keep only the chosen pages, in the order given
- [`pdf-flatten`](#pdf-flatten): Burn form fields and annotations into the page content so they can no longer be edited
- [`pdf-fonts`](#pdf-fonts): List the fonts in a PDF with type, embedding, subsetting, encoding and pages
- [`pdf-header-footer`](#pdf-header-footer): Add a header and/or footer; {page}, {total}, {date} and {file} are replaced
- [`pdf-images`](#pdf-images): Extract embedded images; JPEGs are saved byte for byte, others as PNG
- [`pdf-info`](#pdf-info): Inspect a PDF: version, pages, page size, encryption, permissions and document properties
- [`pdf-interleave`](#pdf-interleave): Alternate the pages of two PDFs, for example scanned fronts and backs
- [`pdf-margins`](#pdf-margins): Add white margins, either growing the page or shrinking the content
- [`pdf-merge`](#pdf-merge): Combine several PDFs into one, in the order given
- [`pdf-metadata`](#pdf-metadata): Set or clear the title, author, subject, keywords, creator and producer; an empty value clears a field
- [`pdf-n-up`](#pdf-n-up): Put 2, 4, 6, 8, 9 or 16 pages on each sheet
- [`pdf-organize`](#pdf-organize): Rebuild a PDF from a page layout: keep, drop, repeat and rotate pages in one pass
- [`pdf-page-count`](#pdf-page-count): Count the pages of one or many PDFs
- [`pdf-page-dimensions`](#pdf-page-dimensions): List every page's size and orientation and match standard paper sizes
- [`pdf-page-numbers`](#pdf-page-numbers): Number pages, with formats like {page} or Page {page} of {total}
- [`pdf-protect`](#pdf-protect): Encrypt a PDF with AES-256: a password to open it and/or restrictions on printing, copying and editing
- [`pdf-remove-metadata`](#pdf-remove-metadata): Strip the document information dictionary and every XMP metadata stream
- [`pdf-reorder`](#pdf-reorder): Put every page in a new order; each page must appear exactly once
- [`pdf-resize`](#pdf-resize): Change the paper size (A3, A4, A5, Letter, Legal, Tabloid), scaling content to fit
- [`pdf-reverse`](#pdf-reverse): Reverse the page order
- [`pdf-rotate`](#pdf-rotate): Rotate pages by 90, 180 or 270 degrees
- [`pdf-screenshot`](#pdf-screenshot): Render a region of a page to an image; coordinates start at the top-left corner
- [`pdf-sign`](#pdf-sign): Place a signature image and/or typed signature on pages (a visual signature, not a digital certificate)
- [`pdf-size-analyzer`](#pdf-size-analyzer): Break down what takes up space in a PDF: images, fonts, page content, metadata
- [`pdf-split`](#pdf-split): Split a PDF into several files by page ranges, every page or every N pages
- [`pdf-structure`](#pdf-structure): Show the internal structure: object types, streams and filters, page tree, xref and revisions
- [`pdf-to-html`](#pdf-to-html): Convert a PDF's text to a clean HTML page with headings and paragraphs
- [`pdf-to-image`](#pdf-to-image): Render pages to PNG, JPG or WebP images at a chosen DPI
- [`pdf-to-text`](#pdf-to-text): Extract the text of a PDF, page by page
- [`pdf-unlock`](#pdf-unlock): Remove the password and restrictions from a PDF you can open
- [`pdf-watermark`](#pdf-watermark): Stamp a text or image watermark on pages, centered, tiled, top or bottom
- [`pdf-word-count`](#pdf-word-count): Count words and characters in a PDF, per page and in total
- [`pptx-to-pdf`](#pptx-to-pdf): Convert a PowerPoint .pptx to PDF, one page per slide with its text and tables
- [`text-to-pdf`](#text-to-pdf): Typeset plain text as a PDF with wrapping and pagination

## docx-to-pdf

Convert a Word .docx to PDF, keeping headings, paragraphs, lists, tables, bold and italic

```bash
kimoyo docx-to-pdf <file>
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

Writes files.

Aliases: `word-to-pdf`.

## images-to-pdf

Combine images into a PDF, one per page; JPEGs are embedded without re-encoding

```bash
kimoyo images-to-pdf <file>
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `inputs` | 1 to 1000 paths to existing files | yes |  | Images (JPG, PNG, WebP, GIF, BMP, TIFF) |
| `page_size` | one of: fit, a3, a4, a5, letter, legal, tabloid | no | `fit` | Page size; fit makes each page the size of its image |
| `orientation` | one of: auto, portrait, landscape | no | `auto` | Orientation for paper sizes; auto follows each image |
| `margin` | number, 0 to 144 | no | `0` | Margin in points |
| `dpi` | integer, 36 to 600 | no | `96` | Resolution used to size `fit` pages |
| `output` | output path | no |  | Output PDF file |

Writes files.

Aliases: `jpg-to-pdf`, `png-to-pdf`, `image-to-pdf`, `webp-to-pdf`.

## markdown-to-pdf

Typeset Markdown as a PDF: headings, lists, tables, code, quotes and links

```bash
kimoyo markdown-to-pdf "..."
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

Writes files.

Aliases: `md-to-pdf`.

## pdf-attachments

List files embedded in a PDF and optionally save them

```bash
kimoyo pdf-attachments <file>
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | PDF file |
| `extract` | boolean | no | `false` | Save the attachments to a folder |
| `output` | output path | no |  | Folder for extracted attachments (default: beside the input) |

Writes files.

Aliases: `pdf-extract-attachments`.

## pdf-bates

Add Bates numbers (prefix, zero-padded counter, suffix) to pages

```bash
kimoyo pdf-bates <file>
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
| `output` | output path | no |  | Output PDF file, or a folder |

Writes files.

Aliases: `bates-numbering`.

## pdf-booklet

Impose pages for saddle-stitch booklet printing (two pages per side, in fold order)

```bash
kimoyo pdf-booklet <file>
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | PDF file |
| `paper` | one of: auto, a3, a4, a5, letter, legal, tabloid | no | `auto` | Sheet size; auto keeps the source page size |
| `output` | output path | no |  | Output PDF file, or a folder |

Writes files.

## pdf-change-password

Replace a PDF's password, keeping its permissions

```bash
kimoyo pdf-change-password <file> --password "..." --new-password "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | PDF file |
| `password` | text, 1 to 128 characters | yes |  | Current password |
| `new_password` | text, 1 to 128 characters | yes |  | New password to open the PDF |
| `new_owner_password` | text, 1 to 128 characters | no |  | New owner password |
| `output` | output path | no |  | Output PDF file, or a folder |

Writes files.

## pdf-color-space

Report the color spaces each page uses (RGB, CMYK, gray, spot colors, ICC)

```bash
kimoyo pdf-color-space <file>
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | PDF file |

Aliases: `pdf-color-check`.

## pdf-compare

Compare two PDFs: text differences per page and, optionally, a pixel diff

```bash
kimoyo pdf-compare <file> --second <file>
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | PDF file |
| `second` | path to an existing file | yes |  | The PDF to compare against |
| `visual` | boolean | no | `false` | Also render both and measure changed pixels per page |
| `dpi` | integer, 36 to 300 | no | `72` | Resolution for the visual comparison |
| `output` | output path | no |  | Folder for highlighted diff images (with --visual) |

Writes files.

Aliases: `compare-pdf`, `pdf-diff`.

## pdf-compress

Shrink a PDF: compress streams, merge duplicates, drop unused objects and optionally downsample images

```bash
kimoyo pdf-compress <file>
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | PDF file |
| `level` | one of: lossless, balanced, strong | no | `balanced` | `lossless` keeps images untouched; `balanced` and `strong` downsample and recompress photos |
| `strip_metadata` | boolean | no | `false` | Also remove document metadata |
| `output` | output path | no |  | Output PDF file, or a folder |

Writes files.

Aliases: `compress-pdf`, `pdf-optimize`.

## pdf-crop

Crop page edges by fixed margins, or trim surrounding white space automatically

```bash
kimoyo pdf-crop <file>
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
| `padding` | number, 0 to 500 | no | `0` | Space to keep around the content with --auto |
| `pages` | text, 1 to 2000 characters | no | `all` | Pages, like 1-3,5,8- or odd, even, last; ranges may run backwards (5-1) |
| `output` | output path | no |  | Output PDF file, or a folder |

Writes files.

Aliases: `crop-pdf`, `pdf-trim-whitespace`.

## pdf-delete-blank

Find and remove blank pages

```bash
kimoyo pdf-delete-blank <file>
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | PDF file |
| `threshold` | number, 0 to 5 | no | `0.1` | Largest share of inked pixels, in percent, that still counts as blank |
| `output` | output path | no |  | Output PDF file, or a folder |

Writes files.

Aliases: `pdf-remove-blank-pages`.

## pdf-delete-pages

Remove the chosen pages

```bash
kimoyo pdf-delete-pages <file> --pages "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | PDF file |
| `pages` | text, 1 to 2000 characters | yes |  | Pages, like 1-3,5,8- or odd, even, last; ranges may run backwards (5-1) |
| `output` | output path | no |  | Output PDF file, or a folder |

Writes files.

Aliases: `pdf-remove-pages`.

## pdf-duplicate

Repeat pages a number of times

```bash
kimoyo pdf-duplicate <file>
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | PDF file |
| `pages` | text, 1 to 2000 characters | no | `all` | Pages, like 1-3,5,8- or odd, even, last; ranges may run backwards (5-1) |
| `copies` | integer, 2 to 100 | no | `2` | How many times each page appears |
| `order` | one of: grouped, collated | no | `grouped` | `grouped` gives 1,1,2,2; `collated` gives 1,2,1,2 |
| `output` | output path | no |  | Output PDF file, or a folder |

Writes files.

Aliases: `pdf-duplicate-pages`.

## pdf-extract

Keep only the chosen pages, in the order given

```bash
kimoyo pdf-extract <file> --pages "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | PDF file |
| `pages` | text, 1 to 2000 characters | yes |  | Pages, like 1-3,5,8- or odd, even, last; ranges may run backwards (5-1) |
| `output` | output path | no |  | Output PDF file, or a folder |

Writes files.

Aliases: `pdf-extract-pages`, `pdf-extract-odd-even`, `pdf-extract-odd`, `pdf-extract-even`.

## pdf-flatten

Burn form fields and annotations into the page content so they can no longer be edited

```bash
kimoyo pdf-flatten <file>
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | PDF file |
| `output` | output path | no |  | Output PDF file, or a folder |

Writes files.

Aliases: `flatten-pdf`.

## pdf-fonts

List the fonts in a PDF with type, embedding, subsetting, encoding and pages

```bash
kimoyo pdf-fonts <file>
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | PDF file |

Aliases: `pdf-font-list`.

## pdf-header-footer

Add a header and/or footer; {page}, {total}, {date} and {file} are replaced

```bash
kimoyo pdf-header-footer <file>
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
| `output` | output path | no |  | Output PDF file, or a folder |

Writes files.

Aliases: `pdf-add-date`, `pdf-header`, `pdf-footer`.

## pdf-images

Extract embedded images; JPEGs are saved byte for byte, others as PNG

```bash
kimoyo pdf-images <file>
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | PDF file |
| `format` | one of: original, png | no | `original` | `original` keeps JPEG and JPEG 2000 data as is; `png` converts everything |
| `min_size` | integer, 1 to 10000 | no | `1` | Skip images narrower or shorter than this many pixels |
| `output` | output path | no |  | Folder for the images (default: beside the input) |

Writes files.

Aliases: `pdf-extract-images`.

## pdf-info

Inspect a PDF: version, pages, page size, encryption, permissions and document properties

```bash
kimoyo pdf-info <file>
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | PDF file |
| `password` | text, 1 to 128 characters | no |  | Password, if the PDF is protected |

Aliases: `pdf-inspector`, `pdf-version`, `pdf-properties`.

## pdf-interleave

Alternate the pages of two PDFs, for example scanned fronts and backs

```bash
kimoyo pdf-interleave <file> --second <file>
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | PDF file |
| `second` | path to an existing file | yes |  | PDF whose pages go in between |
| `reverse_second` | boolean | no | `false` | Take the second PDF back to front (for duplex scans) |
| `output` | output path | no |  | Output PDF file, or a folder |

Writes files.

Aliases: `pdf-collate`.

## pdf-margins

Add white margins, either growing the page or shrinking the content

```bash
kimoyo pdf-margins <file>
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
| `output` | output path | no |  | Output PDF file, or a folder |

Writes files.

Aliases: `pdf-add-margins`.

## pdf-merge

Combine several PDFs into one, in the order given

```bash
kimoyo pdf-merge <file>
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `inputs` | 2 to 500 paths to existing files | yes |  | PDF files to merge, in order |
| `output` | output path | no |  | Output PDF file |

Writes files.

Aliases: `merge-pdf`, `combine-pdf`.

## pdf-metadata

Set or clear the title, author, subject, keywords, creator and producer; an empty value clears a field

```bash
kimoyo pdf-metadata <file>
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
| `output` | output path | no |  | Output PDF file, or a folder |

Writes files.

Aliases: `pdf-metadata-editor`, `pdf-edit-metadata`.

## pdf-n-up

Put 2, 4, 6, 8, 9 or 16 pages on each sheet

```bash
kimoyo pdf-n-up <file>
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | PDF file |
| `per_sheet` | one of: 2, 4, 6, 8, 9, 16 | no | `4` | Pages per sheet |
| `paper` | one of: auto, a3, a4, a5, letter, legal, tabloid | no | `auto` | Sheet size; auto keeps the source page size |
| `margin` | number, 0 to 144 | no | `18` | Sheet margin in points |
| `gap` | number, 0 to 72 | no | `8` | Space between pages in points |
| `border` | boolean | no | `false` | Draw a thin frame around each page |
| `output` | output path | no |  | Output PDF file, or a folder |

Writes files.

Aliases: `pdf-nup`, `pdf-pages-per-sheet`.

## pdf-organize

Rebuild a PDF from a page layout: keep, drop, repeat and rotate pages in one pass

```bash
kimoyo pdf-organize <file> --layout "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | PDF file |
| `layout` | text, 1 to 20000 characters | yes |  | Pages in the new order; add r90, r180 or r270 to rotate, like 1,3r90,5-7,1 |
| `output` | output path | no |  | Output PDF file, or a folder |

Writes files.

Aliases: `pdf-organizer`.

## pdf-page-count

Count the pages of one or many PDFs

```bash
kimoyo pdf-page-count <file>
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `inputs` | 1 to 1000 paths to existing files | yes |  | PDF files |

Aliases: `pdf-page-counter`.

## pdf-page-dimensions

List every page's size and orientation and match standard paper sizes

```bash
kimoyo pdf-page-dimensions <file>
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | PDF file |
| `unit` | one of: pt, mm, cm, in, px | no | `pt` | Unit for the sizes |

Aliases: `pdf-page-size`.

## pdf-page-numbers

Number pages, with formats like {page} or Page {page} of {total}

```bash
kimoyo pdf-page-numbers <file>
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
| `output` | output path | no |  | Output PDF file, or a folder |

Writes files.

Aliases: `add-page-numbers`.

## pdf-protect

Encrypt a PDF with AES-256: a password to open it and/or restrictions on printing, copying and editing

```bash
kimoyo pdf-protect <file>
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

Writes files.

Aliases: `pdf-password`, `pdf-encrypt`, `pdf-restrict`.

## pdf-remove-metadata

Strip the document information dictionary and every XMP metadata stream

```bash
kimoyo pdf-remove-metadata <file>
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | PDF file |
| `output` | output path | no |  | Output PDF file, or a folder |

Writes files.

Aliases: `pdf-strip-metadata`.

## pdf-reorder

Put every page in a new order; each page must appear exactly once

```bash
kimoyo pdf-reorder <file> --order "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | PDF file |
| `order` | text, 1 to 20000 characters | yes |  | The new order, like 3,1,2 or 10-1 |
| `output` | output path | no |  | Output PDF file, or a folder |

Writes files.

## pdf-resize

Change the paper size (A3, A4, A5, Letter, Legal, Tabloid), scaling content to fit

```bash
kimoyo pdf-resize <file>
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | PDF file |
| `size` | one of: a3, a4, a5, letter, legal, tabloid | no | `a4` | Target paper size |
| `orientation` | one of: auto, portrait, landscape | no | `auto` | Page orientation; auto follows each page |
| `margin` | number, 0 to 144 | no | `0` | White margin around the content in points |
| `pages` | text, 1 to 2000 characters | no | `all` | Pages, like 1-3,5,8- or odd, even, last; ranges may run backwards (5-1) |
| `output` | output path | no |  | Output PDF file, or a folder |

Writes files.

Aliases: `resize-pdf`, `pdf-to-a4`, `pdf-to-letter`.

## pdf-reverse

Reverse the page order

```bash
kimoyo pdf-reverse <file>
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | PDF file |
| `output` | output path | no |  | Output PDF file, or a folder |

Writes files.

## pdf-rotate

Rotate pages by 90, 180 or 270 degrees

```bash
kimoyo pdf-rotate <file>
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | PDF file |
| `angle` | one of: 90, 180, 270, -90 | no | `90` | Clockwise rotation in degrees |
| `pages` | text, 1 to 2000 characters | no | `all` | Pages, like 1-3,5,8- or odd, even, last; ranges may run backwards (5-1) |
| `output` | output path | no |  | Output PDF file, or a folder |

Writes files.

Aliases: `rotate-pdf`.

## pdf-screenshot

Render a region of a page to an image; coordinates start at the top-left corner

```bash
kimoyo pdf-screenshot <file>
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
| `format` | one of: png, jpg, webp | no | `png` | Image format |
| `quality` | integer, 1 to 100 | no | `90` | JPG quality |
| `password` | text, 1 to 128 characters | no |  | Password, if the PDF is protected |
| `output` | output path | no |  | Output image |

Writes files.

## pdf-sign

Place a signature image and/or typed signature on pages (a visual signature, not a digital certificate)

```bash
kimoyo pdf-sign <file>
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
| `output` | output path | no |  | Output PDF file, or a folder |

Writes files.

Aliases: `sign-pdf`, `pdf-signature`.

## pdf-size-analyzer

Break down what takes up space in a PDF: images, fonts, page content, metadata

```bash
kimoyo pdf-size-analyzer <file>
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | PDF file |

## pdf-split

Split a PDF into several files by page ranges, every page or every N pages

```bash
kimoyo pdf-split <file>
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | PDF file |
| `mode` | one of: ranges, each, every | no | `ranges` | How to split |
| `ranges` | text, 1 to 2000 characters | no |  | Comma-separated ranges, one file each, like 1-3,4-6,7- |
| `size` | integer, 1 to 10000 | no | `2` | Pages per file when mode is `every` |
| `output` | output path | no |  | Folder for the parts (default: beside the input) |

Writes files.

Aliases: `split-pdf`, `pdf-burst`, `pdf-split-every-page`, `pdf-split-every-n`.

## pdf-structure

Show the internal structure: object types, streams and filters, page tree, xref and revisions

```bash
kimoyo pdf-structure <file>
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | PDF file |
| `password` | text, 1 to 128 characters | no |  | Password, if the PDF is protected |

## pdf-to-html

Convert a PDF's text to a clean HTML page with headings and paragraphs

```bash
kimoyo pdf-to-html <file>
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | PDF file |
| `pages` | text, 1 to 2000 characters | no | `all` | Pages, like 1-3,5,8- or odd, even, last; ranges may run backwards (5-1) |
| `password` | text, 1 to 128 characters | no |  | Password, if the PDF is protected |
| `output` | output path | no |  | Output HTML file |

Writes files.

## pdf-to-image

Render pages to PNG, JPG or WebP images at a chosen DPI

```bash
kimoyo pdf-to-image <file>
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | PDF file |
| `format` | one of: png, jpg, webp | no | `png` | Image format |
| `dpi` | integer, 36 to 600 | no | `150` | Resolution in dots per inch |
| `pages` | text, 1 to 2000 characters | no | `all` | Pages, like 1-3,5,8- or odd, even, last; ranges may run backwards (5-1) |
| `quality` | integer, 1 to 100 | no | `90` | JPG quality |
| `password` | text, 1 to 128 characters | no |  | Password, if the PDF is protected |
| `output` | output path | no |  | Output image (one page) or folder |

Writes files.

Aliases: `pdf-to-images`, `pdf-to-png`, `pdf-to-jpg`, `pdf-to-jpeg`, `pdf-to-webp`.

## pdf-to-text

Extract the text of a PDF, page by page

```bash
kimoyo pdf-to-text <file>
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | PDF file |
| `pages` | text, 1 to 2000 characters | no | `all` | Pages, like 1-3,5,8- or odd, even, last; ranges may run backwards (5-1) |
| `password` | text, 1 to 128 characters | no |  | Password, if the PDF is protected |
| `page_markers` | boolean | no | `false` | Label each page with a --- Page N --- line |
| `output` | output path | no |  | Write the text to this .txt file instead of printing it |

Writes files.

Aliases: `pdf-extract-text`, `pdf-text`.

## pdf-unlock

Remove the password and restrictions from a PDF you can open

```bash
kimoyo pdf-unlock <file> --password "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | PDF file |
| `password` | text, 1 to 128 characters | yes |  | The PDF's password |
| `output` | output path | no |  | Output PDF file, or a folder |

Writes files.

Aliases: `pdf-remove-password`, `pdf-decrypt`.

## pdf-watermark

Stamp a text or image watermark on pages, centered, tiled, top or bottom

```bash
kimoyo pdf-watermark <file>
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | PDF file |
| `text` | text, 1 to 200 characters | no |  | Watermark text |
| `image` | path to an existing file | no |  | Watermark image (PNG with transparency works best) |
| `opacity` | number, 0.02 to 1 | no | `0.2` | Opacity from 0.02 to 1 |
| `angle` | number, -90 to 90 | no | `45` | Text rotation in degrees |
| `color` | text, 3 to 7 characters | no | `#888888` | Text color as hex, like #333333 |
| `font_size` | integer, 6 to 300 | no |  | Font size; fits the page when omitted |
| `scale` | number, 5 to 100 | no | `50` | Image width as a percent of the page width |
| `layout` | one of: center, tiled, top, bottom | no | `center` | Placement |
| `behind` | boolean | no | `false` | Put the watermark under the page content |
| `pages` | text, 1 to 2000 characters | no | `all` | Pages, like 1-3,5,8- or odd, even, last; ranges may run backwards (5-1) |
| `output` | output path | no |  | Output PDF file, or a folder |

Writes files.

Aliases: `watermark-pdf`.

## pdf-word-count

Count words and characters in a PDF, per page and in total

```bash
kimoyo pdf-word-count <file>
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | PDF file |
| `pages` | text, 1 to 2000 characters | no | `all` | Pages, like 1-3,5,8- or odd, even, last; ranges may run backwards (5-1) |
| `password` | text, 1 to 128 characters | no |  | Password, if the PDF is protected |

Aliases: `pdf-word-counter`.

## pptx-to-pdf

Convert a PowerPoint .pptx to PDF, one page per slide with its text and tables

```bash
kimoyo pptx-to-pdf <file>
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | PowerPoint .pptx file |
| `font_size` | integer, 8 to 48 | no | `18` | Body font size in points |
| `output` | output path | no |  | Output PDF file |

Writes files.

Aliases: `powerpoint-to-pdf`.

## text-to-pdf

Typeset plain text as a PDF with wrapping and pagination

```bash
kimoyo text-to-pdf "..."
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

Writes files.

Aliases: `txt-to-pdf`.
