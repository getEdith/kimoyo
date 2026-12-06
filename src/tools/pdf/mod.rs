use crate::registry::{Category, Tool, alias};
use crate::spec::{Param, choice, file, files, flag, float, int, json_value, out, short, text};
use crate::{aliases, params};

mod assemble;
mod business;
mod common;
mod convert;
mod draw;
mod extract;
mod flow;
mod font;
mod images;
mod inspect;
mod layout;
mod render;
mod secure;
mod stamp;

const INPUT: Param = file("input", "PDF file").pos();
const OUT_PDF: Param = out("Output PDF file, or a folder");
const PAGES: Param = short("pages", common::PAGES_HELP).len(1, 2000);
const PAGES_ALL: Param = PAGES.default("all");
const PASSWORD: Param = short("password", "Password, if the PDF is protected")
    .len(1, 128)
    .optional();
const PAPER: Param = choice("page_size", "Paper size", common::PAPERS).default("a4");
const LANDSCAPE: Param = flag("landscape", "Use landscape pages");
const MARGIN_PT: Param =
    float("margin", "Page margin in points (72 per inch)", 18.0, 144.0).default("56");
const FONT_SIZE: Param = int("font_size", "Body font size in points", 6, 36).default("11");
const PAGE_NUMBERS: Param = flag("page_numbers", "Print page numbers in the footer");
const TITLE: Param = short("title", "Document title stored in the PDF")
    .len(1, 300)
    .optional();
const COLOR: Param = short("color", "Text color as hex, like #333333").len(3, 7);
const SIDE: Param = float("top", "Top margin", 0.0, 5000.0).default("0");
const UNIT: Param = choice("unit", "Unit for the margins", &["mm", "cm", "in", "pt"]).default("mm");
const PAPER_AUTO: Param = choice(
    "paper",
    "Sheet size; auto keeps the source page size",
    &["auto", "a3", "a4", "a5", "letter", "legal", "tabloid"],
)
.default("auto");
const POSITION: Param = choice("position", "Where to place it", stamp::POSITIONS);
const STAMP_MARGIN: Param = float(
    "margin",
    "Distance from the page edge in points",
    6.0,
    300.0,
);
const STAMP_SIZE: Param = int("font_size", "Font size in points", 4, 96);

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "pdf-merge",
            Category::Pdf,
            "Combine several PDFs into one, in the order given",
            params![
                files("inputs", "PDF files to merge, in order").len(2, 500).pos(),
                out("Output PDF file"),
            ],
            assemble::merge,
        )
        .writes()
        .aliases(aliases![
            alias("merge-pdf", "Merge PDF files into one"),
            alias("combine-pdf", "Combine PDF files into one"),
        ]),
        Tool::new(
            "pdf-split",
            Category::Pdf,
            "Split a PDF into several files by page ranges, every page or every N pages",
            params![
                INPUT,
                choice("mode", "How to split", &["ranges", "each", "every"]).default("ranges"),
                short("ranges", "Comma-separated ranges, one file each, like 1-3,4-6,7-").len(1, 2000).optional(),
                int("size", "Pages per file when mode is `every`", 1, 10_000).default("2"),
                out("Folder for the parts (default: beside the input)"),
            ],
            assemble::split,
        )
        .writes()
        .aliases(aliases![
            alias("split-pdf", "Split a PDF into parts"),
            alias("pdf-burst", "Split a PDF into one file per page").preset(&[("mode", "each")]),
            alias("pdf-split-every-page", "Split a PDF into one file per page").preset(&[("mode", "each")]),
            alias("pdf-split-every-n", "Split a PDF into files of N pages").preset(&[("mode", "every")]),
        ]),
        Tool::new(
            "pdf-extract",
            Category::Pdf,
            "Keep only the chosen pages, in the order given",
            params![INPUT, PAGES, OUT_PDF],
            assemble::extract,
        )
        .writes()
        .aliases(aliases![
            alias("pdf-extract-pages", "Pull selected pages into a new PDF"),
            alias("pdf-extract-odd-even", "Keep the odd or the even pages (pages: odd or even)"),
            alias("pdf-extract-odd", "Keep only the odd pages").preset(&[("pages", "odd")]),
            alias("pdf-extract-even", "Keep only the even pages").preset(&[("pages", "even")]),
        ]),
        Tool::new(
            "pdf-delete-pages",
            Category::Pdf,
            "Remove the chosen pages",
            params![INPUT, PAGES, OUT_PDF],
            assemble::delete,
        )
        .writes()
        .aliases(aliases![alias("pdf-remove-pages", "Remove pages from a PDF")]),
        Tool::new(
            "pdf-reorder",
            Category::Pdf,
            "Put every page in a new order; each page must appear exactly once",
            params![
                INPUT,
                short("order", "The new order, like 3,1,2 or 10-1").len(1, 20_000),
                OUT_PDF,
            ],
            assemble::reorder,
        )
        .writes(),
        Tool::new(
            "pdf-organize",
            Category::Pdf,
            "Rebuild a PDF from a page layout: keep, drop, repeat and rotate pages in one pass",
            params![
                INPUT,
                short("layout", "Pages in the new order; add r90, r180 or r270 to rotate, like 1,3r90,5-7,1").len(1, 20_000),
                OUT_PDF,
            ],
            assemble::organize,
        )
        .writes()
        .aliases(aliases![alias("pdf-organizer", "Reorder, drop, repeat and rotate pages")]),
        Tool::new(
            "pdf-duplicate",
            Category::Pdf,
            "Repeat pages a number of times",
            params![
                INPUT,
                PAGES_ALL,
                int("copies", "How many times each page appears", 2, 100).default("2"),
                choice("order", "`grouped` gives 1,1,2,2; `collated` gives 1,2,1,2", &["grouped", "collated"]).default("grouped"),
                OUT_PDF,
            ],
            assemble::duplicate,
        )
        .writes()
        .aliases(aliases![alias("pdf-duplicate-pages", "Repeat pages in a PDF")]),
        Tool::new(
            "pdf-reverse",
            Category::Pdf,
            "Reverse the page order",
            params![INPUT, OUT_PDF],
            assemble::reverse,
        )
        .writes(),
        Tool::new(
            "pdf-interleave",
            Category::Pdf,
            "Alternate the pages of two PDFs, for example scanned fronts and backs",
            params![
                INPUT,
                file("second", "PDF whose pages go in between"),
                flag("reverse_second", "Take the second PDF back to front (for duplex scans)"),
                OUT_PDF,
            ],
            assemble::interleave,
        )
        .writes()
        .aliases(aliases![alias("pdf-collate", "Interleave the pages of two PDFs")]),
        Tool::new(
            "pdf-rotate",
            Category::Pdf,
            "Rotate pages by 90, 180 or 270 degrees",
            params![
                INPUT,
                choice("angle", "Clockwise rotation in degrees", &["90", "180", "270", "-90"]).default("90"),
                PAGES_ALL,
                OUT_PDF,
            ],
            assemble::rotate,
        )
        .writes()
        .aliases(aliases![alias("rotate-pdf", "Rotate PDF pages")]),
        Tool::new(
            "pdf-info",
            Category::Pdf,
            "Inspect a PDF: version, pages, page size, encryption, permissions and document properties",
            params![INPUT, PASSWORD],
            inspect::info,
        )
        .aliases(aliases![
            alias("pdf-inspector", "Inspect a PDF's properties"),
            alias("pdf-version", "Show which PDF version a file uses"),
            alias("pdf-properties", "Show a PDF's document properties"),
        ]),
        Tool::new(
            "pdf-metadata",
            Category::Pdf,
            "Set or clear the title, author, subject, keywords, creator and producer; an empty value clears a field",
            params![
                INPUT,
                short("title", "Document title").len(0, 1000).optional(),
                short("author", "Author").len(0, 1000).optional(),
                short("subject", "Subject").len(0, 1000).optional(),
                short("keywords", "Keywords, comma separated").len(0, 1000).optional(),
                short("creator", "Application that created the original").len(0, 1000).optional(),
                short("producer", "Application that produced the PDF").len(0, 1000).optional(),
                OUT_PDF,
            ],
            inspect::edit_metadata,
        )
        .writes()
        .aliases(aliases![
            alias("pdf-metadata-editor", "Edit PDF document properties"),
            alias("pdf-edit-metadata", "Edit PDF title, author, subject and keywords"),
        ]),
        Tool::new(
            "pdf-remove-metadata",
            Category::Pdf,
            "Strip the document information dictionary and every XMP metadata stream",
            params![INPUT, OUT_PDF],
            inspect::remove_metadata,
        )
        .writes()
        .aliases(aliases![alias("pdf-strip-metadata", "Remove all metadata from a PDF")]),
        Tool::new(
            "pdf-structure",
            Category::Pdf,
            "Show the internal structure: object types, streams and filters, page tree, xref and revisions",
            params![INPUT, PASSWORD],
            inspect::structure,
        ),
        Tool::new(
            "pdf-page-count",
            Category::Pdf,
            "Count the pages of one or many PDFs",
            params![files("inputs", "PDF files").len(1, 1000).pos()],
            inspect::page_count,
        )
        .aliases(aliases![alias("pdf-page-counter", "Count pages in PDFs")]),
        Tool::new(
            "pdf-page-dimensions",
            Category::Pdf,
            "List every page's size and orientation and match standard paper sizes",
            params![INPUT, choice("unit", "Unit for the sizes", &["pt", "mm", "cm", "in", "px"]).default("pt")],
            inspect::dimensions,
        )
        .aliases(aliases![alias("pdf-page-size", "Show the size of each PDF page")]),
        Tool::new(
            "pdf-fonts",
            Category::Pdf,
            "List the fonts in a PDF with type, embedding, subsetting, encoding and pages",
            params![INPUT],
            inspect::fonts,
        )
        .aliases(aliases![alias("pdf-font-list", "List fonts used in a PDF")]),
        Tool::new(
            "pdf-attachments",
            Category::Pdf,
            "List files embedded in a PDF and optionally save them",
            params![
                INPUT,
                flag("extract", "Save the attachments to a folder"),
                out("Folder for extracted attachments (default: beside the input)"),
            ],
            inspect::attachments,
        )
        .writes()
        .aliases(aliases![
            alias("pdf-extract-attachments", "Save the files embedded in a PDF").preset(&[("extract", "true")]),
        ]),
        Tool::new(
            "pdf-color-space",
            Category::Pdf,
            "Report the color spaces each page uses (RGB, CMYK, gray, spot colors, ICC)",
            params![INPUT],
            inspect::color_spaces,
        )
        .aliases(aliases![alias("pdf-color-check", "Check whether a PDF uses RGB, CMYK or spot colors")]),
        Tool::new(
            "pdf-size-analyzer",
            Category::Pdf,
            "Break down what takes up space in a PDF: images, fonts, page content, metadata",
            params![INPUT],
            inspect::size_analyzer,
        ),
        Tool::new(
            "pdf-watermark",
            Category::Pdf,
            "Stamp a text or image watermark on pages, centered, tiled, top or bottom",
            params![
                INPUT,
                short("text", "Watermark text").len(1, 200).optional(),
                file("image", "Watermark image (PNG with transparency works best)").optional(),
                float("opacity", "Opacity from 0.02 to 1", 0.02, 1.0).default("0.2"),
                float("angle", "Text rotation in degrees", -90.0, 90.0).default("45"),
                COLOR.default("#888888"),
                int("font_size", "Font size; fits the page when omitted", 6, 300).optional(),
                float("scale", "Image width as a percent of the page width", 5.0, 100.0).default("50"),
                choice("layout", "Placement", &["center", "tiled", "top", "bottom"]).default("center"),
                flag("behind", "Put the watermark under the page content"),
                PAGES_ALL,
                OUT_PDF,
            ],
            stamp::watermark,
        )
        .writes()
        .aliases(aliases![alias("watermark-pdf", "Add a watermark to a PDF")]),
        Tool::new(
            "pdf-page-numbers",
            Category::Pdf,
            "Number pages, with formats like {page} or Page {page} of {total}",
            params![
                INPUT,
                short("format", "Label format; {page} and {total} are replaced").len(1, 100).default("{page}"),
                POSITION.default("bottom-center"),
                int("start", "Number for the first selected page", 0, 1_000_000).default("1"),
                STAMP_SIZE.default("10"),
                STAMP_MARGIN.default("28"),
                COLOR.default("#333333"),
                PAGES_ALL,
                OUT_PDF,
            ],
            stamp::page_numbers,
        )
        .writes()
        .aliases(aliases![alias("add-page-numbers", "Add page numbers to a PDF")]),
        Tool::new(
            "pdf-header-footer",
            Category::Pdf,
            "Add a header and/or footer; {page}, {total}, {date} and {file} are replaced",
            params![
                INPUT,
                short("header", "Header text").len(1, 300).optional(),
                short("footer", "Footer text").len(1, 300).optional(),
                choice("align", "Alignment", &["left", "center", "right"]).default("center"),
                STAMP_SIZE.default("9"),
                STAMP_MARGIN.default("24"),
                COLOR.default("#444444"),
                int("start", "Number used for {page} on the first selected page", 0, 1_000_000).default("1"),
                short("date", "Text for {date} (default: today as YYYY-MM-DD)").len(1, 60).optional(),
                PAGES_ALL,
                OUT_PDF,
            ],
            stamp::header_footer,
        )
        .writes()
        .aliases(aliases![
            alias("pdf-add-date", "Stamp today's date on every page").preset(&[("footer", "{date}"), ("align", "right")]),
            alias("pdf-header", "Add a header to every page"),
            alias("pdf-footer", "Add a footer to every page"),
        ]),
        Tool::new(
            "pdf-bates",
            Category::Pdf,
            "Add Bates numbers (prefix, zero-padded counter, suffix) to pages",
            params![
                INPUT,
                short("prefix", "Text before the number, like ACME-").len(0, 40).default(""),
                short("suffix", "Text after the number").len(0, 40).default(""),
                int("start", "First number", 0, 1_000_000_000_000).default("1"),
                int("digits", "Zero-pad the number to this many digits", 1, 12).default("6"),
                POSITION.default("bottom-right"),
                STAMP_SIZE.default("10"),
                STAMP_MARGIN.default("24"),
                COLOR.default("#000000"),
                PAGES_ALL,
                OUT_PDF,
            ],
            stamp::bates,
        )
        .writes()
        .aliases(aliases![alias("bates-numbering", "Bates-number a PDF")]),
        Tool::new(
            "pdf-sign",
            Category::Pdf,
            "Place a signature image and/or typed signature on pages (a visual signature, not a digital certificate)",
            params![
                INPUT,
                file("image", "Signature image, ideally a PNG with a transparent background").optional(),
                short("text", "Typed signature, like your name").len(1, 80).optional(),
                short("pages", common::PAGES_HELP).len(1, 2000).default("last"),
                POSITION.default("bottom-right"),
                float("x", "Left edge in points from the left of the page (overrides position)", 0.0, 20_000.0).optional(),
                float("y", "Bottom edge in points from the bottom of the page (overrides position)", 0.0, 20_000.0).optional(),
                float("width", "Signature width in points", 20.0, 600.0).default("160"),
                STAMP_MARGIN.default("54"),
                COLOR.default("#1a2f6b"),
                flag("date", "Add a 'Signed <date>' line under the signature"),
                short("date_text", "Date to print (default: today)").len(1, 60).optional(),
                flag("line", "Draw a signature line"),
                OUT_PDF,
            ],
            stamp::sign,
        )
        .writes()
        .aliases(aliases![
            alias("sign-pdf", "Add a signature to a PDF"),
            alias("pdf-signature", "Stamp a signature on a PDF"),
        ]),
        Tool::new(
            "pdf-n-up",
            Category::Pdf,
            "Put 2, 4, 6, 8, 9 or 16 pages on each sheet",
            params![
                INPUT,
                choice("per_sheet", "Pages per sheet", &["2", "4", "6", "8", "9", "16"]).default("4"),
                PAPER_AUTO,
                float("margin", "Sheet margin in points", 0.0, 144.0).default("18"),
                float("gap", "Space between pages in points", 0.0, 72.0).default("8"),
                flag("border", "Draw a thin frame around each page"),
                OUT_PDF,
            ],
            layout::n_up,
        )
        .writes()
        .aliases(aliases![
            alias("pdf-nup", "Several pages per sheet"),
            alias("pdf-pages-per-sheet", "Print several pages per sheet"),
        ]),
        Tool::new(
            "pdf-booklet",
            Category::Pdf,
            "Impose pages for saddle-stitch booklet printing (two pages per side, in fold order)",
            params![INPUT, PAPER_AUTO, OUT_PDF],
            layout::booklet,
        )
        .writes(),
        Tool::new(
            "pdf-crop",
            Category::Pdf,
            "Crop page edges by fixed margins, or trim surrounding white space automatically",
            params![
                INPUT,
                SIDE,
                float("right", "Right margin", 0.0, 5000.0).default("0"),
                float("bottom", "Bottom margin", 0.0, 5000.0).default("0"),
                float("left", "Left margin", 0.0, 5000.0).default("0"),
                UNIT,
                flag("auto", "Detect the content and trim the white space around it"),
                float("padding", "Space to keep around the content with --auto", 0.0, 500.0).default("0"),
                PAGES_ALL,
                OUT_PDF,
            ],
            layout::crop,
        )
        .writes()
        .aliases(aliases![
            alias("crop-pdf", "Crop PDF pages"),
            alias("pdf-trim-whitespace", "Trim white space around page content").preset(&[("auto", "true")]),
        ]),
        Tool::new(
            "pdf-resize",
            Category::Pdf,
            "Change the paper size (A3, A4, A5, Letter, Legal, Tabloid), scaling content to fit",
            params![
                INPUT,
                choice("size", "Target paper size", common::PAPERS).default("a4"),
                choice("orientation", "Page orientation; auto follows each page", &["auto", "portrait", "landscape"]).default("auto"),
                float("margin", "White margin around the content in points", 0.0, 144.0).default("0"),
                PAGES_ALL,
                OUT_PDF,
            ],
            layout::resize,
        )
        .writes()
        .aliases(aliases![
            alias("resize-pdf", "Change the page size of a PDF"),
            alias("pdf-to-a4", "Convert pages to A4").preset(&[("size", "a4")]),
            alias("pdf-to-letter", "Convert pages to US Letter").preset(&[("size", "letter")]),
        ]),
        Tool::new(
            "pdf-margins",
            Category::Pdf,
            "Add white margins, either growing the page or shrinking the content",
            params![
                INPUT,
                SIDE,
                float("right", "Right margin", 0.0, 5000.0).default("0"),
                float("bottom", "Bottom margin", 0.0, 5000.0).default("0"),
                float("left", "Left margin", 0.0, 5000.0).default("0"),
                UNIT,
                choice("mode", "`expand` grows the page; `shrink` keeps the size and scales content down", &["expand", "shrink"]).default("expand"),
                PAGES_ALL,
                OUT_PDF,
            ],
            layout::margins,
        )
        .writes()
        .aliases(aliases![alias("pdf-add-margins", "Add margins to PDF pages")]),
        Tool::new(
            "pdf-flatten",
            Category::Pdf,
            "Burn form fields and annotations into the page content so they can no longer be edited",
            params![INPUT, OUT_PDF],
            layout::flatten,
        )
        .writes()
        .aliases(aliases![alias("flatten-pdf", "Flatten a PDF form")]),
        Tool::new(
            "pdf-delete-blank",
            Category::Pdf,
            "Find and remove blank pages",
            params![
                INPUT,
                float("threshold", "Largest share of inked pixels, in percent, that still counts as blank", 0.0, 5.0).default("0.1"),
                OUT_PDF,
            ],
            layout::delete_blank,
        )
        .writes()
        .aliases(aliases![alias("pdf-remove-blank-pages", "Delete empty pages from a PDF")]),
        Tool::new(
            "pdf-to-text",
            Category::Pdf,
            "Extract the text of a PDF, page by page",
            params![
                INPUT,
                PAGES_ALL,
                PASSWORD,
                flag("page_markers", "Label each page with a --- Page N --- line"),
                out("Write the text to this .txt file instead of printing it"),
            ],
            extract::to_text,
        )
        .writes()
        .aliases(aliases![
            alias("pdf-extract-text", "Pull the text out of a PDF"),
            alias("pdf-text", "Get the text of a PDF"),
        ]),
        Tool::new(
            "pdf-word-count",
            Category::Pdf,
            "Count words and characters in a PDF, per page and in total",
            params![INPUT, PAGES_ALL, PASSWORD],
            extract::word_count,
        )
        .aliases(aliases![alias("pdf-word-counter", "Count words in a PDF")]),
        Tool::new(
            "pdf-to-html",
            Category::Pdf,
            "Convert a PDF's text to a clean HTML page with headings and paragraphs",
            params![INPUT, PAGES_ALL, PASSWORD, out("Output HTML file")],
            extract::to_html,
        )
        .writes(),
        Tool::new(
            "pdf-compare",
            Category::Pdf,
            "Compare two PDFs: text differences per page and, optionally, a pixel diff",
            params![
                INPUT,
                file("second", "The PDF to compare against"),
                flag("visual", "Also render both and measure changed pixels per page"),
                int("dpi", "Resolution for the visual comparison", 36, 300).default("72"),
                out("Folder for highlighted diff images (with --visual)"),
            ],
            extract::compare,
        )
        .writes()
        .aliases(aliases![
            alias("compare-pdf", "Find differences between two PDFs"),
            alias("pdf-diff", "Diff two PDFs"),
        ]),
        Tool::new(
            "pdf-to-image",
            Category::Pdf,
            "Render pages to PNG, JPG or WebP images at a chosen DPI",
            params![
                INPUT,
                choice("format", "Image format", &["png", "jpg", "webp"]).default("png"),
                int("dpi", "Resolution in dots per inch", 36, 600).default("150"),
                PAGES_ALL,
                int("quality", "JPG quality", 1, 100).default("90"),
                PASSWORD,
                out("Output image (one page) or folder"),
            ],
            render::to_images,
        )
        .writes()
        .aliases(aliases![
            alias("pdf-to-images", "Render PDF pages to images"),
            alias("pdf-to-png", "Render PDF pages to PNG").preset(&[("format", "png")]),
            alias("pdf-to-jpg", "Render PDF pages to JPG").preset(&[("format", "jpg")]),
            alias("pdf-to-jpeg", "Render PDF pages to JPEG").preset(&[("format", "jpg")]),
            alias("pdf-to-webp", "Render PDF pages to WebP").preset(&[("format", "webp")]),
        ]),
        Tool::new(
            "pdf-screenshot",
            Category::Pdf,
            "Render a region of a page to an image; coordinates start at the top-left corner",
            params![
                INPUT,
                int("page", "Page number", 1, 1_000_000).default("1"),
                float("x", "Left edge of the region", 0.0, 100_000.0).default("0"),
                float("y", "Top edge of the region", 0.0, 100_000.0).default("0"),
                float("width", "Region width (default: to the right edge)", 0.01, 100_000.0).optional(),
                float("height", "Region height (default: to the bottom edge)", 0.01, 100_000.0).optional(),
                choice("unit", "Unit for x, y, width and height", &["pt", "mm", "in", "percent"]).default("pt"),
                int("dpi", "Resolution in dots per inch", 36, 600).default("200"),
                choice("format", "Image format", &["png", "jpg", "webp"]).default("png"),
                int("quality", "JPG quality", 1, 100).default("90"),
                PASSWORD,
                out("Output image"),
            ],
            render::screenshot,
        )
        .writes(),
        Tool::new(
            "pdf-images",
            Category::Pdf,
            "Extract embedded images; JPEGs are saved byte for byte, others as PNG",
            params![
                INPUT,
                choice("format", "`original` keeps JPEG and JPEG 2000 data as is; `png` converts everything", &["original", "png"]).default("original"),
                int("min_size", "Skip images narrower or shorter than this many pixels", 1, 10_000).default("1"),
                out("Folder for the images (default: beside the input)"),
            ],
            images::extract_images,
        )
        .writes()
        .aliases(aliases![alias("pdf-extract-images", "Save the images inside a PDF")]),
        Tool::new(
            "pdf-compress",
            Category::Pdf,
            "Shrink a PDF: compress streams, merge duplicates, drop unused objects and optionally downsample images",
            params![
                INPUT,
                choice("level", "`lossless` keeps images untouched; `balanced` and `strong` downsample and recompress photos", &["lossless", "balanced", "strong"]).default("balanced"),
                flag("strip_metadata", "Also remove document metadata"),
                OUT_PDF,
            ],
            images::compress,
        )
        .writes()
        .aliases(aliases![
            alias("compress-pdf", "Make a PDF smaller"),
            alias("pdf-optimize", "Optimize a PDF for size"),
        ]),
        Tool::new(
            "pdf-protect",
            Category::Pdf,
            "Encrypt a PDF with AES-256: a password to open it and/or restrictions on printing, copying and editing",
            params![
                INPUT,
                short("user_password", "Password needed to open the PDF").len(1, 128).optional(),
                short("owner_password", "Password needed to change permissions (generated when restrictions are set without one)").len(1, 128).optional(),
                flag("no_print", "Disallow printing"),
                flag("no_copy", "Disallow copying text and images"),
                flag("no_modify", "Disallow editing and page assembly"),
                flag("no_annotate", "Disallow comments and form filling"),
                PASSWORD,
                OUT_PDF,
            ],
            secure::protect,
        )
        .writes()
        .aliases(aliases![
            alias("pdf-password", "Password-protect a PDF"),
            alias("pdf-encrypt", "Encrypt a PDF"),
            alias("pdf-restrict", "Restrict copying, editing and annotating (pass owner_password)").preset(&[("no_copy", "true"), ("no_modify", "true"), ("no_annotate", "true")]),
        ]),
        Tool::new(
            "pdf-unlock",
            Category::Pdf,
            "Remove the password and restrictions from a PDF you can open",
            params![INPUT, short("password", "The PDF's password").len(1, 128), OUT_PDF],
            secure::unlock,
        )
        .writes()
        .aliases(aliases![
            alias("pdf-remove-password", "Remove a PDF's password"),
            alias("pdf-decrypt", "Decrypt a PDF"),
        ]),
        Tool::new(
            "pdf-change-password",
            Category::Pdf,
            "Replace a PDF's password, keeping its permissions",
            params![
                INPUT,
                short("password", "Current password").len(1, 128),
                short("new_password", "New password to open the PDF").len(1, 128),
                short("new_owner_password", "New owner password").len(1, 128).optional(),
                OUT_PDF,
            ],
            secure::change_password,
        )
        .writes(),
        Tool::new(
            "images-to-pdf",
            Category::Pdf,
            "Combine images into a PDF, one per page; JPEGs are embedded without re-encoding",
            params![
                files("inputs", "Images (JPG, PNG, WebP, GIF, BMP, TIFF)").len(1, 1000).pos(),
                choice("page_size", "Page size; fit makes each page the size of its image", &["fit", "a3", "a4", "a5", "letter", "legal", "tabloid"]).default("fit"),
                choice("orientation", "Orientation for paper sizes; auto follows each image", &["auto", "portrait", "landscape"]).default("auto"),
                float("margin", "Margin in points", 0.0, 144.0).default("0"),
                int("dpi", "Resolution used to size `fit` pages", 36, 600).default("96"),
                out("Output PDF file"),
            ],
            images::images_to_pdf,
        )
        .writes()
        .aliases(aliases![
            alias("jpg-to-pdf", "Turn JPG photos into a PDF"),
            alias("png-to-pdf", "Turn PNG images into a PDF"),
            alias("image-to-pdf", "Turn images into a PDF"),
            alias("webp-to-pdf", "Turn WebP images into a PDF"),
        ]),
        Tool::new(
            "text-to-pdf",
            Category::Pdf,
            "Typeset plain text as a PDF with wrapping and pagination",
            params![
                text("text", "Plain text").pos(),
                PAPER,
                LANDSCAPE,
                MARGIN_PT,
                FONT_SIZE,
                choice("font", "Typeface", &["sans", "mono"]).default("sans"),
                PAGE_NUMBERS,
                TITLE,
                out("Output PDF file"),
            ],
            convert::text_to_pdf,
        )
        .writes()
        .aliases(aliases![alias("txt-to-pdf", "Convert a .txt file to PDF")]),
        Tool::new(
            "markdown-to-pdf",
            Category::Pdf,
            "Typeset Markdown as a PDF: headings, lists, tables, code, quotes and links",
            params![
                text("text", "Markdown text").pos(),
                PAPER,
                LANDSCAPE,
                MARGIN_PT,
                FONT_SIZE,
                PAGE_NUMBERS,
                TITLE,
                out("Output PDF file"),
            ],
            convert::markdown_to_pdf,
        )
        .writes()
        .aliases(aliases![alias("md-to-pdf", "Convert Markdown to PDF")]),
        Tool::new(
            "docx-to-pdf",
            Category::Pdf,
            "Convert a Word .docx to PDF, keeping headings, paragraphs, lists, tables, bold and italic",
            params![
                file("input", "Word .docx file").pos(),
                PAPER,
                LANDSCAPE,
                MARGIN_PT.default("64"),
                FONT_SIZE,
                PAGE_NUMBERS,
                out("Output PDF file"),
            ],
            convert::docx_to_pdf,
        )
        .writes()
        .aliases(aliases![alias("word-to-pdf", "Convert a Word document to PDF")]),
        Tool::new(
            "pptx-to-pdf",
            Category::Pdf,
            "Convert a PowerPoint .pptx to PDF, one page per slide with its text and tables",
            params![
                file("input", "PowerPoint .pptx file").pos(),
                int("font_size", "Body font size in points", 8, 48).default("18"),
                out("Output PDF file"),
            ],
            convert::pptx_to_pdf,
        )
        .writes()
        .aliases(aliases![alias("powerpoint-to-pdf", "Convert slides to PDF")]),
        Tool::new(
            "business-document",
            Category::Business,
            "Create a professional invoice, receipt, quote, bill, expense report, packing slip, purchase order, proforma or credit note as PDF",
            params![
                choice("kind", "Document type", business::KINDS).default("invoice"),
                json_value("seller", "Issuer: {\"name\", \"address\", \"email\", \"phone\", \"tax_id\", \"website\", \"contact\"}; address may be a string with newlines or a list of lines"),
                json_value("client", "Recipient, same fields as seller (optional for expense reports)").optional(),
                json_value("ship_to", "Shipping address, same fields as seller").optional(),
                json_value("items", "Line items: [{\"description\", \"quantity\" or \"hours\", \"unit_price\" or \"rate\", \"unit\", \"sku\", \"date\", \"category\", \"tax_rate\", \"note\"}]"),
                short("number", "Document number (default: prefix and date, like INV-20260131)").len(1, 60).optional(),
                short("date", "Issue date as YYYY-MM-DD (default: today)").len(10, 10).optional(),
                short("due_date", "Due or expiry date as YYYY-MM-DD").len(10, 10).optional(),
                int("due_days", "Due this many days after the date", 0, 3650).optional(),
                short("reference", "Purchase order or project reference").len(1, 100).optional(),
                short("currency", "ISO currency code, like USD, EUR, GBP or INR").len(3, 3).default("USD"),
                float("tax_rate", "Tax percent applied to items without their own tax_rate", 0.0, 100.0).default("0"),
                short("tax_label", "Name of the tax, like VAT or GST").len(1, 40).default("Tax"),
                float("discount", "Discount percent on the subtotal", 0.0, 100.0).default("0"),
                float("discount_amount", "Fixed discount amount instead of a percent", 0.0, 1e12).optional(),
                float("shipping", "Shipping charge", 0.0, 1e12).default("0"),
                float("paid", "Amount already paid", 0.0, 1e12).optional(),
                short("notes", "Notes shown under the items").len(1, 2000).optional(),
                short("terms", "Terms and conditions").len(1, 2000).optional(),
                short("payment", "Payment details such as bank account or payment link").len(1, 2000).optional(),
                short("title", "Override the document title").len(1, 60).optional(),
                short("footer", "Footer line").len(1, 200).optional(),
                short("accent", "Accent color as hex").len(3, 7).default("#1f3a5f"),
                file("logo", "Logo image").optional(),
                choice("paper", "Paper size", &["a4", "letter"]).default("a4"),
                out("Output PDF file"),
            ],
            business::business_document,
        )
        .writes()
        .aliases(aliases![
            alias("invoice-generator", "Create an invoice PDF").preset(&[("kind", "invoice")]),
            alias("receipt-generator", "Create a payment receipt PDF").preset(&[("kind", "receipt")]),
            alias("quote-generator", "Create a price quote PDF").preset(&[("kind", "quote")]),
            alias("bill-generator", "Create a bill PDF").preset(&[("kind", "bill")]),
            alias("expense-report", "Create an expense report PDF").preset(&[("kind", "expense-report")]),
            alias("packing-slip", "Create a packing slip PDF").preset(&[("kind", "packing-slip")]),
            alias("invoice-hours", "Turn a timesheet into an hourly invoice PDF").preset(&[("kind", "timesheet")]),
            alias("purchase-order", "Create a purchase order PDF").preset(&[("kind", "purchase-order")]),
            alias("proforma-invoice", "Create a proforma invoice PDF").preset(&[("kind", "proforma")]),
            alias("credit-note", "Create a credit note PDF").preset(&[("kind", "credit-note")]),
        ]),
    ]
}

#[cfg(test)]
mod tests;
