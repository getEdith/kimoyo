use crate::registry::{Category, Tool, alias, example};
use crate::spec::{
    Param, choice, file, files, flag, float, int, json_value, list, out, short, text,
};
use crate::{aliases, examples, params};

mod annotate;
mod archive;
mod artwork;
mod assemble;
mod business;
mod common;
mod convert;
mod draw;
mod edit;
mod extract;
mod flow;
mod font;
mod forms;
mod gray;
mod images;
mod ink;
mod inspect;
mod layout;
mod locate;
mod navigate;
mod ops;
#[cfg(target_os = "macos")]
mod quartz;
mod raster;
mod readings;
mod redact;
mod redact_check;
pub mod render;
mod secure;
mod shared;
mod sheet;
mod stamp;

pub use common::{PAGES_HELP, parse_pages};

const INPUT: Param = file("input", "PDF file").pos();
const OUT_PDF: Param = out("Output PDF file, or a folder");
const PAGES: Param = short("pages", common::PAGES_HELP).len(1, 2000);
const PAGES_ALL: Param = PAGES.default("all");
const IMAGE_FORMATS: [&str; 6] = ["png", "jpg", "webp", "qoi", "pnm", "farbfeld"];
const IMAGE_FORMAT_HELP: &str = "Image format (default: from the output name, else png); qoi, pnm (binary P6) and farbfeld are simple pixel formats that need no image decoder";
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
                files("input", "PDF files to merge, in order").len(2, 500).pos(),
                flag("bookmarks", "Add a bookmark at the start of each file, with that file's own bookmarks under it"),
                PASSWORD,
                out("Output PDF file"),
            ],
            assemble::merge,
        )
        .examples(examples![
            example("Merge two PDFs", r##"{"input":["{pdf}","{pdf2}"],"output":"{out}/merged.pdf"}"##).expect("pages: 5"),
            example("One bookmark per file", r##"{"input":["{pdf}","{pdf2}"],"bookmarks":true,"output":"{out}/bookmarked.pdf"}"##).expect("bookmarks: 2"),
            example("Sandwich a report between cover pages", r##"{"input":["{pdf2}","{pdf}","{pdf2}"],"output":"{out}/bundle.pdf"}"##).expect("files_merged: 3"),
        ])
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
                PASSWORD,
                out("Folder for the parts (default: beside the input)"),
            ],
            assemble::split,
        )
        .examples(examples![
            example("Split by ranges", r##"{"input":"{pdf}","ranges":"1-2,3-","output":"{out}/parts"}"##).expect("files_created: 2"),
            example("One file per page", r##"{"input":"{pdf}","mode":"each","output":"{out}/pages"}"##).expect("files_created: 4"),
            example("Every three pages", r##"{"input":"{pdf}","mode":"every","size":3,"output":"{out}/chunks"}"##).expect("report-page-4.pdf"),
        ])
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
            params![INPUT, PAGES, PASSWORD, OUT_PDF],
            assemble::extract,
        )
        .examples(examples![
            example("Keep pages 1 and 3", r##"{"input":"{pdf}","pages":"1,3","output":"{out}/picked.pdf"}"##).expect("pages: 2"),
            example("Keep the even pages", r##"{"input":"{pdf}","pages":"even","output":"{out}/even.pdf"}"##).expect("pages: 2"),
            example("Last page first", r##"{"input":"{pdf}","pages":"last,1-3","output":"{out}/last-first.pdf"}"##).expect("pages: 4"),
        ])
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
            params![INPUT, PAGES, PASSWORD, OUT_PDF],
            assemble::delete,
        )
        .examples(examples![
            example("Delete pages 2 to 3", r##"{"input":"{pdf}","pages":"2-3","output":"{out}/trimmed.pdf"}"##).expect("deleted: 2"),
            example("Drop the last page", r##"{"input":"{pdf}","pages":"last","output":"{out}/no-last.pdf"}"##).expect("pages: 3"),
        ])
        .writes()
        .aliases(aliases![alias("pdf-remove-pages", "Remove pages from a PDF")]),
        Tool::new(
            "pdf-reorder",
            Category::Pdf,
            "Put every page in a new order; each page must appear exactly once",
            params![
                INPUT,
                short("order", "The new order, like 3,1,2 or 10-1").len(1, 20_000),
                PASSWORD,
                OUT_PDF,
            ],
            assemble::reorder,
        )
        .examples(examples![
            example("Move the last page to the front", r##"{"input":"{pdf}","order":"4,1-3","output":"{out}/reordered.pdf"}"##).expect("order: [4,1,2,3]"),
            example("Reverse with a backwards range", r##"{"input":"{pdf}","order":"4-1","output":"{out}/backwards.pdf"}"##).expect("order: [4,3,2,1]"),
        ])
        .writes(),
        Tool::new(
            "pdf-organize",
            Category::Pdf,
            "Rebuild a PDF from a page layout: keep, drop, repeat and rotate pages in one pass",
            params![
                INPUT,
                short("layout", "Pages in the new order; add r90, r180 or r270 to rotate, like 1,3r90,5-7,1").len(1, 20_000),
                PASSWORD,
                OUT_PDF,
            ],
            assemble::organize,
        )
        .examples(examples![
            example("Rotate, drop and repeat in one pass", r##"{"input":"{pdf}","layout":"1,3r90,4,1","output":"{out}/organized.pdf"}"##).expect("pages: 4"),
            example("Keep pages 2 to 4 upside down", r##"{"input":"{pdf}","layout":"2-4r180","output":"{out}/flipped.pdf"}"##).expect("pages: 3"),
        ])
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
                PASSWORD,
                OUT_PDF,
            ],
            assemble::duplicate,
        )
        .examples(examples![
            example("Three copies of a one-page form", r##"{"input":"{pdf2}","copies":3,"output":"{out}/copies.pdf"}"##).expect("pages: 3"),
            example("Collate two copies of the first pages", r##"{"input":"{pdf}","pages":"1-2","order":"collated","output":"{out}/collated.pdf"}"##).expect("pages: 4"),
        ])
        .writes()
        .aliases(aliases![alias("pdf-duplicate-pages", "Repeat pages in a PDF")]),
        Tool::new(
            "pdf-reverse",
            Category::Pdf,
            "Reverse the page order",
            params![INPUT, PASSWORD, OUT_PDF],
            assemble::reverse,
        )
        .examples(examples![
            example("Reverse the page order", r##"{"input":"{pdf}","output":"{out}/reversed.pdf"}"##).expect("pages: 4"),
        ])
        .writes(),
        Tool::new(
            "pdf-interleave",
            Category::Pdf,
            "Alternate the pages of two PDFs, for example scanned fronts and backs",
            params![
                INPUT,
                file("second", "PDF whose pages go in between"),
                flag("reverse_second", "Take the second PDF back to front (for duplex scans)"),
                PASSWORD,
                OUT_PDF,
            ],
            assemble::interleave,
        )
        .examples(examples![
            example("Alternate two documents", r##"{"input":"{pdf}","second":"{pdf2}","output":"{out}/interleaved.pdf"}"##).expect("pages: 5"),
            example("Merge duplex scans with backs in reverse", r##"{"input":"{pdf}","second":"{pdf}","reverse_second":true,"output":"{out}/duplex.pdf"}"##).expect("pages: 8"),
        ])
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
                PASSWORD,
                OUT_PDF,
            ],
            assemble::rotate,
        )
        .examples(examples![
            example("Rotate every page clockwise", r##"{"input":"{pdf}","output":"{out}/rotated.pdf"}"##).expect("pages_rotated: 4"),
            example("Turn page 2 upside down", r##"{"input":"{pdf}","angle":"180","pages":"2","output":"{out}/upside.pdf"}"##).expect("pages_rotated: 1"),
            example("Rotate odd pages counterclockwise", r##"{"input":"{pdf}","angle":"-90","pages":"odd","output":"{out}/odd.pdf"}"##).expect("pages_rotated: 2"),
        ])
        .writes()
        .aliases(aliases![alias("rotate-pdf", "Rotate PDF pages")]),
        Tool::new(
            "pdf-info",
            Category::Pdf,
            "Inspect a PDF: version, pages, page size, encryption, permissions and document properties",
            params![INPUT, PASSWORD],
            inspect::info,
        )
        .examples(examples![
            example("Inspect a PDF", r##"{"input":"{pdf}"}"##).expect("Pages: 4"),
            example("Inspect a password-protected PDF", r##"{"input":"{locked_pdf}","password":"correct-horse"}"##).expect("Encrypted: yes"),
        ])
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
                PASSWORD,
                OUT_PDF,
            ],
            inspect::edit_metadata,
        )
        .examples(examples![
            example("Set the title and author", r##"{"input":"{pdf}","title":"Quarterly report","author":"Ada Lovelace","output":"{out}/titled.pdf"}"##).expect("Quarterly report"),
            example("Clear the producer", r##"{"input":"{pdf}","producer":"","output":"{out}/cleared.pdf"}"##).expect("\"producer\":null"),
        ])
        .writes()
        .aliases(aliases![
            alias("pdf-metadata-editor", "Edit PDF document properties"),
            alias("pdf-edit-metadata", "Edit PDF title, author, subject and keywords"),
        ]),
        Tool::new(
            "pdf-remove-metadata",
            Category::Pdf,
            "Strip the document information dictionary and every XMP metadata stream",
            params![INPUT, PASSWORD, OUT_PDF],
            inspect::remove_metadata,
        )
        .examples(examples![
            example("Strip all metadata", r##"{"input":"{pdf}","output":"{out}/clean.pdf"}"##).expect("info_removed: true"),
        ])
        .writes()
        .aliases(aliases![alias("pdf-strip-metadata", "Remove all metadata from a PDF")]),
        Tool::new(
            "pdf-structure",
            Category::Pdf,
            "Show the internal structure: object types, streams and filters, page tree, xref and revisions",
            params![INPUT, PASSWORD],
            inspect::structure,
        )
        .examples(examples![
            example("Show the object structure", r##"{"input":"{pdf}"}"##).expect("4 pages"),
            example("Inspect an encrypted file", r##"{"input":"{locked_pdf}","password":"correct-horse"}"##).expect("1 pages"),
        ]),
        Tool::new(
            "pdf-page-count",
            Category::Pdf,
            "Count the pages of one or many PDFs",
            params![files("input", "PDF files").len(1, 1000).pos(), PASSWORD],
            inspect::page_count,
        )
        .examples(examples![
            example("Count pages in several PDFs", r##"{"input":["{pdf}","{pdf2}"]}"##).expect("Total: 5"),
        ])
        .aliases(aliases![alias("pdf-page-counter", "Count pages in PDFs")]),
        Tool::new(
            "pdf-page-dimensions",
            Category::Pdf,
            "List every page's size and orientation and match standard paper sizes",
            params![INPUT, choice("unit", "Unit for the sizes", &["pt", "mm", "cm", "in", "px"]).default("pt"), PASSWORD],
            inspect::dimensions,
        )
        .examples(examples![
            example("Page sizes in points", r##"{"input":"{pdf}"}"##).expect("(A4): 4 pages"),
            example("Page sizes in millimeters", r##"{"input":"{pdf}","unit":"mm"}"##).expect("210 x 297 mm"),
        ])
        .aliases(aliases![alias("pdf-page-size", "Show the size of each PDF page")]),
        Tool::new(
            "pdf-fonts",
            Category::Pdf,
            "List the fonts in a PDF with type, embedding, subsetting, encoding and pages",
            params![INPUT, PASSWORD],
            inspect::fonts,
        )
        .examples(examples![
            example("List embedded fonts", r##"{"input":"{pdf}"}"##).expect("1 font, 0 not embedded"),
        ])
        .aliases(aliases![alias("pdf-font-list", "List fonts used in a PDF")]),
        Tool::new(
            "pdf-attachments",
            Category::Pdf,
            "List files embedded in a PDF and optionally save them",
            params![
                INPUT,
                flag("extract", "Save the attachments to a folder"),
                PASSWORD,
                out("Folder for extracted attachments (default: beside the input)"),
            ],
            inspect::attachments,
        )
        .examples(examples![
            example("List attached files", r##"{"input":"{form_pdf}"}"##).expect("1 attachment"),
            example("Save the attachments", r##"{"input":"{form_pdf}","extract":true,"output":"{out}/attachments"}"##).expect("terms.txt"),
        ])
        .writes()
        .aliases(aliases![
            alias("pdf-extract-attachments", "Save the files embedded in a PDF").preset(&[("extract", "true")]),
        ]),
        Tool::new(
            "pdf-color-space",
            Category::Pdf,
            "Report the color spaces each page uses (RGB, CMYK, gray, spot colors, ICC)",
            params![INPUT, PASSWORD],
            inspect::color_spaces,
        )
        .examples(examples![
            example("Check color spaces", r##"{"input":"{pdf}"}"##).expect("DeviceRGB"),
            example("Check a scanned document", r##"{"input":"{scan_pdf}"}"##).expect("pages 1-2"),
        ])
        .aliases(aliases![alias("pdf-color-check", "Check whether a PDF uses RGB, CMYK or spot colors")]),
        Tool::new(
            "pdf-size-analyzer",
            Category::Pdf,
            "Break down what takes up space in a PDF: images, fonts, page content, metadata",
            params![INPUT, PASSWORD],
            inspect::size_analyzer,
        )
        .examples(examples![
            example("See what takes up space", r##"{"input":"{pdf}"}"##).expect("page content"),
            example("Analyze an image-heavy PDF", r##"{"input":"{scan_pdf}"}"##).expect("images"),
        ]),
        Tool::new(
            "pdf-watermark",
            Category::Pdf,
            "Stamp a text or image watermark on pages, tiled or at one of nine spots",
            params![
                INPUT,
                short("text", "Watermark text").len(1, 200).optional(),
                file("image", "Watermark image (PNG with transparency works best)").optional(),
                float("opacity", "Opacity from 0.02 to 1", 0.02, 1.0).default("0.2"),
                float("angle", "Text rotation in degrees", -90.0, 90.0).default("45"),
                COLOR.default("#888888"),
                int("font_size", "Font size in points; fits the page when neither this nor `size` is given", 6, 300).optional(),
                float("size", "Font size as a percent of the page width, so every page size gets the same look", 1.0, 50.0).optional(),
                choice("weight", "Text weight", &["bold", "regular"]).default("bold"),
                float("scale", "Image width as a percent of the page width", 5.0, 100.0).default("50"),
                choice("layout", "Placement: tiled, or one of nine spots with a margin of 4% of the page", &["center", "tiled", "top", "bottom", "left", "right", "top-left", "top-right", "bottom-left", "bottom-right"]).default("center"),
                flag("behind", "Put the watermark under the page content"),
                PAGES_ALL,
                PASSWORD,
                OUT_PDF,
            ],
            stamp::watermark,
        )
        .examples(examples![
            example("Stamp DRAFT across every page", r##"{"input":"{pdf}","text":"DRAFT","output":"{out}/draft.pdf"}"##).expect("pages_stamped: 4"),
            example("Tile a faint text watermark", r##"{"input":"{pdf}","text":"CONFIDENTIAL","layout":"tiled","opacity":0.1,"output":"{out}/tiled.pdf"}"##).expect("pages_stamped: 4"),
            example("Put a logo at the bottom of page 1", r##"{"input":"{pdf}","image":"{image}","scale":30,"layout":"bottom","pages":"1","output":"{out}/logo.pdf"}"##).expect("pages_stamped: 1"),
            example("Small regular corner mark sized to the page", r##"{"input":"{pdf}","text":"Internal","layout":"bottom-right","angle":0,"size":4,"weight":"regular","output":"{out}/corner.pdf"}"##).expect("pages_stamped: 4"),
        ])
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
                PASSWORD,
                OUT_PDF,
            ],
            stamp::page_numbers,
        )
        .examples(examples![
            example("Number every page", r##"{"input":"{pdf}","output":"{out}/numbered.pdf"}"##).expect("last_number: 4"),
            example("Page X of Y at the top right", r##"{"input":"{pdf}","format":"Page {page} of {total}","position":"top-right","output":"{out}/page-of.pdf"}"##).expect("pages_numbered: 4"),
            example("Start at 10 from page 2", r##"{"input":"{pdf}","start":10,"pages":"2-","output":"{out}/from-ten.pdf"}"##).expect("last_number: 12"),
        ])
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
                PASSWORD,
                OUT_PDF,
            ],
            stamp::header_footer,
        )
        .examples(examples![
            example("Header and footer with page numbers", r##"{"input":"{pdf}","header":"Quarterly report","footer":"{file} - page {page} of {total}","output":"{out}/headed.pdf"}"##).expect("pages_stamped: 4"),
            example("Dated footer on later pages", r##"{"input":"{pdf}","footer":"Printed {date}","date":"2026-12-06","align":"right","pages":"2-","output":"{out}/dated.pdf"}"##).expect("pages_stamped: 3"),
        ])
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
                PASSWORD,
                OUT_PDF,
            ],
            stamp::bates,
        )
        .examples(examples![
            example("Bates-number a production", r##"{"input":"{pdf}","prefix":"ACME-","output":"{out}/bates.pdf"}"##).expect("first: ACME-000001"),
            example("Continue a numbering run", r##"{"input":"{pdf}","prefix":"CASE-","start":250,"digits":4,"output":"{out}/case.pdf"}"##).expect("last: CASE-0253"),
        ])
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
                PASSWORD,
                OUT_PDF,
            ],
            stamp::sign,
        )
        .examples(examples![
            example("Typed signature on the last page", r##"{"input":"{pdf}","text":"Ada Lovelace","date":true,"date_text":"2026-12-06","line":true,"output":"{out}/signed.pdf"}"##).expect("pages: [4]"),
            example("Signature image at a fixed spot", r##"{"input":"{pdf}","image":"{image}","pages":"1","x":72,"y":72,"width":120,"output":"{out}/signed-image.pdf"}"##).expect("pages: [1]"),
        ])
        .writes()
        .aliases(aliases![
            alias("sign-pdf", "Add a signature to a PDF"),
            alias("pdf-signature", "Stamp a signature on a PDF"),
        ]),
        Tool::new(
            "pdf-annotate",
            Category::Pdf,
            "Add real, editable PDF annotations (highlight, underline, strikeout, squiggly, sticky notes, text boxes, ink, rectangles, ellipses, lines, arrows), or list them with their geometry and remove them",
            params![
                INPUT,
                choice("action", "add annotations, list them, or remove them", &["add", "list", "remove"]).default("add"),
                json_value("annotations", "For add: JSON array of objects with `type` (highlight, underline, strikeout, squiggly, note, freetext, ink, rectangle, ellipse, line, arrow) and `page`. Markup types take `text` to search for (with regex, match_case, whole_word, first_only) or `rects` of [x, y, width, height]; note takes x, y, text, icon, open; freetext takes x, y, text, width, height, font_size, color, background, border, border_width, align; ink takes `paths` of [x, y] point lists and width; rectangle and ellipse take x, y, width, height, fill, border_width; line and arrow take `from` and `to` [x, y] points and width. All take color (hex) and opacity; markup, ink and shapes take a `comment`. Coordinates are points from the top-left corner of the page as displayed").optional(),
                short("author", "Author name stored on added annotations").len(1, 200).optional(),
                short("pages", "For list or remove: pages to look at, like 1-3,5 or odd").len(1, 2000).optional(),
                list("kinds", "For list or remove: annotation types to match, like highlight, note, ink, link (remove skips links unless named)").len(1, 20).item_len(40).optional(),
                int("index", "For remove: the annotation number on the single page named by `pages`, as shown by list", 1, 100_000).optional(),
                PASSWORD,
                OUT_PDF,
            ],
            annotate::annotate,
        )
        .examples(examples![
            example("Highlight a phrase and add a sticky note", r##"{"input":"{pdf}","author":"Ada","annotations":[{"type":"highlight","text":"lazy dog","page":1,"first_only":true,"comment":"Check this"},{"type":"note","page":1,"x":520,"y":40,"text":"Reviewed","icon":"comment"}],"output":"{out}/annotated.pdf"}"##).expect("added: 2"),
            example("Box, circle, ink and a text box", r##"{"input":"{pdf2}","annotations":[{"type":"rectangle","page":1,"x":60,"y":80,"width":200,"height":40,"color":"#d00000"},{"type":"ellipse","page":1,"x":300,"y":80,"width":120,"height":50,"fill":"#ffe066","opacity":0.6},{"type":"ink","page":1,"paths":[[[80,300],[140,330],[200,300]]],"width":3},{"type":"freetext","page":1,"x":72,"y":400,"text":"Approved for release","font_size":14,"border":"#333333","background":"#fffbe6"},{"type":"strikeout","page":1,"rects":[[72,200,180,12]]}],"output":"{out}/marked.pdf"}"##).expect("added: 5"),
            example("List the annotations in a PDF", r##"{"input":"{form_pdf}","action":"list"}"##).expect("annotation"),
        ])
        .writes()
        .aliases(aliases![
            alias("annotate-pdf", "Annotate a PDF"),
            alias("pdf-annotator", "Highlight, comment on and mark up a PDF"),
            alias("pdf-highlight", "Highlight text in a PDF"),
            alias("pdf-markup", "Mark up a PDF with highlights, notes and shapes"),
            alias("pdf-comment", "Add comments and sticky notes to a PDF"),
            alias("pdf-annotations", "List the annotations in a PDF").preset(&[("action", "list")]),
            alias("pdf-remove-annotations", "Remove annotations from a PDF").preset(&[("action", "remove")]),
        ]),
        Tool::new(
            "pdf-edit",
            Category::Pdf,
            "Edit PDF pages from a JSON list of operations: place text, images and shapes, white out areas, and rotate, delete or insert pages",
            params![
                INPUT,
                json_value("operations", "JSON array of operations applied in order, each with an `op`: text (page, x, y, text, font_size, font regular|bold|mono, color, align, rotate, opacity, line_height, width), image (page, path, x, y, width, height, opacity, rotate), rect and ellipse (page, x, y, width, height, fill, stroke, stroke_width, opacity), whiteout (page, x, y, width, height, color), line (page, x1, y1, x2, y2, color, width, opacity), rotate (page, angle), delete (page), blank (after, size, landscape, count). `page` is a number or a list like 1-3 or all; coordinates are points from the top-left corner of the page as displayed"),
                PASSWORD,
                OUT_PDF,
            ],
            edit::edit,
        )
        .examples(examples![
            example("Stamp text and a logo on the first page", r##"{"input":"{pdf}","operations":[{"op":"whiteout","page":1,"x":40,"y":40,"width":300,"height":40},{"op":"text","page":1,"x":48,"y":48,"text":"APPROVED","font":"bold","font_size":24,"color":"#0a7d32"},{"op":"image","page":1,"path":"{alpha}","x":480,"y":40,"width":64}],"output":"{out}/edited.pdf"}"##).expect("operations: 3"),
            example("Rotated note, shapes and page changes", r##"{"input":"{pdf}","operations":[{"op":"text","page":"all","x":300,"y":420,"text":"DRAFT","font_size":60,"align":"center","rotate":30,"opacity":0.25,"color":"#888888"},{"op":"rect","page":2,"x":60,"y":100,"width":200,"height":80,"stroke":"#d00000","stroke_width":2},{"op":"line","page":2,"x1":60,"y1":200,"x2":400,"y2":200,"width":1.5},{"op":"rotate","page":3,"angle":90},{"op":"blank","after":4},{"op":"delete","page":1}],"output":"{out}/reworked.pdf"}"##).expect("pages: 4"),
        ])
        .writes()
        .aliases(aliases![
            alias("pdf-editor", "Edit a PDF: add text, images and shapes"),
            alias("pdf-studio", "Edit PDF pages with text, images, shapes and page operations"),
            alias("edit-pdf", "Edit a PDF"),
            alias("pdf-add-text", "Place text on PDF pages"),
            alias("pdf-add-image", "Place an image on PDF pages"),
            alias("pdf-whiteout", "Cover parts of PDF pages with white boxes"),
        ]),
        Tool::new(
            "pdf-redact",
            Category::Pdf,
            "Truly redact a PDF: find words, patterns or areas, burn black boxes into a raster of each affected page so nothing underneath survives, strip metadata, attachments and matching form fields, and check all text in the finished file separately before writing it; pages with pictures or drawn shapes, which can't be searched, are listed in review_pages; the file is only done when `verified` is true, so scripts must check that and not the exit code",
            params![
                files("input", "One or more PDF files; each is reported on its own, and one that fails does not undo the others").pos(),
                list("terms", "Words or phrases to redact").len(1, 1000).item_len(500).optional(),
                list("patterns", "Built-in patterns to redact: emails, phones, cards, ssn, ips, urls, dates (a three-part version number like 1.12.26 also counts as a date)").len(1, 7).item_len(20).optional(),
                json_value("areas", "JSON array of rectangles to black out: {page, x, y, width, height} in points from the top-left corner; page may be a list like 1-3 or all").optional(),
                flag("regex", "Treat each term as a regular expression"),
                flag("case_sensitive", "Match terms with exact case"),
                flag("whole_word", "Match terms only as whole words"),
                PAGES_ALL,
                int("dpi", "Resolution for the rasterized redacted pages", 72, 600).default("200"),
                short("color", "Box color as hex, like #000000").len(3, 7).default("#000000"),
                float("padding", "Extra margin around each match in points", 0.0, 20.0).default("1"),
                flag("searchable", "Keep the words outside the black boxes searchable and selectable by laying an invisible copy of them over each redacted page"),
                flag("dry_run", "Only report what would be redacted; write nothing"),
                flag("allow_unverified", "Write the file even if the final check finds a leftover or cannot read part of it; it is reported with verified: false"),
                PASSWORD,
                OUT_PDF,
            ],
            redact::redact,
        )
        .examples(examples![
            example("Redact a phrase everywhere", r##"{"input":"{pdf2}","terms":["lazy dog"],"output":"{out}/redacted.pdf"}"##).expect("verified: true"),
            example("Redact links and black out a box", r##"{"input":"{guide_pdf}","patterns":["urls","emails"],"areas":[{"page":1,"x":40,"y":40,"width":200,"height":30}],"dpi":150,"output":"{out}/clean.pdf"}"##).expect("pages_redacted: [1]"),
            example("Preview matches without writing", r##"{"input":"{pdf}","terms":["fox jumps"],"pages":"1","dry_run":true}"##).expect("Would redact"),
        ])
        .writes()
        .aliases(aliases![
            alias("redact-pdf", "Permanently remove text and areas from a PDF"),
            alias("pdf-redaction", "Securely redact a PDF"),
            alias("pdf-redactor", "Black out private text in a PDF"),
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
                PASSWORD,
                OUT_PDF,
            ],
            layout::n_up,
        )
        .examples(examples![
            example("Four pages per sheet", r##"{"input":"{pdf}","output":"{out}/4up.pdf"}"##).expect("grid: 2x2"),
            example("Two pages per A4 sheet with borders", r##"{"input":"{pdf}","per_sheet":"2","paper":"a4","border":true,"output":"{out}/2up.pdf"}"##).expect("sheets: 2"),
        ])
        .writes()
        .aliases(aliases![
            alias("pdf-nup", "Several pages per sheet"),
            alias("pdf-pages-per-sheet", "Print several pages per sheet"),
        ]),
        Tool::new(
            "pdf-booklet",
            Category::Pdf,
            "Impose pages for saddle-stitch booklet printing (two pages per side, in fold order)",
            params![INPUT, PAPER_AUTO, PASSWORD, OUT_PDF],
            layout::booklet,
        )
        .examples(examples![
            example("Impose a booklet", r##"{"input":"{pdf}","output":"{out}/booklet.pdf"}"##).expect("sheet_sides: 2"),
            example("Booklet on letter paper", r##"{"input":"{pdf}","paper":"letter","output":"{out}/booklet-letter.pdf"}"##).expect("paper_sheets: 1"),
        ])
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
                float("padding", "Space to keep around the content with `auto`", 0.0, 500.0).default("0"),
                PAGES_ALL,
                PASSWORD,
                OUT_PDF,
            ],
            layout::crop,
        )
        .examples(examples![
            example("Crop fixed margins", r##"{"input":"{pdf}","top":20,"bottom":20,"left":15,"right":15,"output":"{out}/cropped.pdf"}"##).expect("510.24"),
            example("Trim white space automatically", r##"{"input":"{pdf}","auto":true,"padding":10,"output":"{out}/trimmed.pdf"}"##).expect("pages_cropped: 4"),
        ])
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
                choice("fit", "fit scales each page to fit inside the paper; fill covers the paper and crops what spills over", &["fit", "fill"]).default("fit"),
                PAGES_ALL,
                PASSWORD,
                OUT_PDF,
            ],
            layout::resize,
        )
        .examples(examples![
            example("Convert A4 to US Letter", r##"{"input":"{pdf}","size":"letter","output":"{out}/letter.pdf"}"##).expect("size: letter"),
            example("Fill A5 sheets edge to edge", r##"{"input":"{pdf}","size":"a5","fit":"fill","output":"{out}/a5.pdf"}"##).expect("size: a5"),
            example("A5 landscape with a margin", r##"{"input":"{pdf}","size":"a5","orientation":"landscape","margin":18,"output":"{out}/a5.pdf"}"##).expect("size: a5"),
        ])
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
                PASSWORD,
                OUT_PDF,
            ],
            layout::margins,
        )
        .examples(examples![
            example("Widen the side margins", r##"{"input":"{pdf}","left":25,"right":25,"output":"{out}/margins.pdf"}"##).expect("pages_changed: 4"),
            example("Shrink content inside one-inch margins", r##"{"input":"{pdf}","top":1,"bottom":1,"unit":"in","mode":"shrink","output":"{out}/shrunk.pdf"}"##).expect("pages_changed: 4"),
        ])
        .writes()
        .aliases(aliases![alias("pdf-add-margins", "Add margins to PDF pages")]),
        Tool::new(
            "pdf-flatten",
            Category::Pdf,
            "Burn form fields and annotations into the page content so they can no longer be edited",
            params![INPUT, PASSWORD, OUT_PDF],
            layout::flatten,
        )
        .examples(examples![
            example("Flatten a filled form", r##"{"input":"{form_pdf}","output":"{out}/flat.pdf"}"##).expect("form_removed: true"),
        ])
        .writes()
        .aliases(aliases![alias("flatten-pdf", "Flatten a PDF form")]),
        Tool::new(
            "pdf-delete-blank",
            Category::Pdf,
            "Find and remove blank pages",
            params![
                INPUT,
                float("threshold", "Largest share of inked pixels, in percent, that still counts as blank", 0.0, 5.0).default("0.1"),
                PASSWORD,
                OUT_PDF,
            ],
            layout::delete_blank,
        )
        .examples(examples![
            example("Remove blank pages", r##"{"input":"{pdf}","output":"{out}/no-blank.pdf"}"##).expect("pages: 4"),
            example("Stricter blank threshold", r##"{"input":"{pdf}","threshold":0.01,"output":"{out}/strict.pdf"}"##).expect("blank_pages_removed: []"),
        ])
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
        .examples(examples![
            example("Text of the first page", r##"{"input":"{pdf}","pages":"1"}"##).expect("Line 1: the quick brown fox"),
            example("Save the text with page markers", r##"{"input":"{pdf}","page_markers":true,"output":"{out}/report.txt"}"##).expect("pages: 4"),
            example("Text of a protected PDF", r##"{"input":"{locked_pdf}","password":"correct-horse"}"##).expect("Line 40:"),
        ])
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
        .examples(examples![
            example("Count words", r##"{"input":"{pdf}"}"##).expect("Pages: 4"),
            example("Count words on pages 1 and 2", r##"{"input":"{pdf}","pages":"1-2"}"##).expect("Pages: 2"),
        ])
        .aliases(aliases![alias("pdf-word-counter", "Count words in a PDF")]),
        Tool::new(
            "pdf-to-html",
            Category::Pdf,
            "Convert a PDF's text to a clean HTML page with headings and paragraphs",
            params![INPUT, PAGES_ALL, PASSWORD, out("Output HTML file")],
            extract::to_html,
        )
        .examples(examples![
            example("Convert to HTML", r##"{"input":"{pdf}","output":"{out}/report.html"}"##).expect("pages: 4"),
            example("Keep the headings of a guide", r##"{"input":"{guide_pdf}","output":"{out}/guide.html"}"##).expect("headings: 3"),
        ])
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
                choice("format", "Format of the diff images: png, or raw qoi, pnm (binary P6) or farbfeld", &["png", "qoi", "pnm", "farbfeld"]).default("png"),
                PASSWORD,
                out("Folder for highlighted diff images (with `visual`)"),
            ],
            extract::compare,
        )
        .examples(examples![
            example("Compare the text of two PDFs", r##"{"input":"{pdf}","second":"{pdf2}"}"##).expect("text differs on 4 page(s)"),
            example("Compare a file with itself", r##"{"input":"{pdf}","second":"{pdf}"}"##).expect("identical"),
            example("Also diff the pixels", r##"{"input":"{pdf}","second":"{pdf2}","visual":true,"dpi":36,"output":"{out}/diff"}"##).expect("pixels differ on 4 page(s)"),
        ])
        .writes()
        .aliases(aliases![
            alias("compare-pdf", "Find differences between two PDFs"),
            alias("pdf-diff", "Diff two PDFs"),
        ]),
        Tool::new(
            "pdf-to-image",
            Category::Pdf,
            "Render pages to PNG, JPG, WebP, QOI, PNM or farbfeld images at a chosen DPI",
            params![
                INPUT,
                choice("format", IMAGE_FORMAT_HELP, &IMAGE_FORMATS).optional(),
                int("dpi", "Resolution in dots per inch", 36, 600).default("150"),
                PAGES_ALL,
                int("quality", "JPG quality", 1, 100).default("90"),
                PASSWORD,
                out("Output image (one page) or folder"),
            ],
            render::to_images,
        )
        .examples(examples![
            example("First page as PNG", r##"{"input":"{pdf}","pages":"1","output":"{out}/page1.png"}"##).expect("\"width\":1240"),
            example("Every page as JPG at 72 DPI", r##"{"input":"{pdf}","format":"jpg","dpi":72,"quality":80,"output":"{out}/pages"}"##).expect("\"height\":842"),
            example("Pages 2 and 3 as WebP", r##"{"input":"{pdf}","format":"webp","dpi":50,"pages":"2-3","output":"{out}/webp"}"##).expect("pages: 2"),
            example("First page as raw PNM pixels", r##"{"input":"{pdf}","pages":"1","dpi":36,"output":"{out}/page1.ppm"}"##).expect("format: pnm"),
        ])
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
            "Render a region of a page to a PNG, JPG, WebP, QOI, PNM or farbfeld image; coordinates start at the top-left corner",
            params![
                INPUT,
                int("page", "Page number", 1, 1_000_000).default("1"),
                float("x", "Left edge of the region", 0.0, 100_000.0).default("0"),
                float("y", "Top edge of the region", 0.0, 100_000.0).default("0"),
                float("width", "Region width (default: to the right edge)", 0.01, 100_000.0).optional(),
                float("height", "Region height (default: to the bottom edge)", 0.01, 100_000.0).optional(),
                choice("unit", "Unit for x, y, width and height", &["pt", "mm", "in", "percent"]).default("pt"),
                int("dpi", "Resolution in dots per inch", 36, 600).default("200"),
                choice("format", IMAGE_FORMAT_HELP, &IMAGE_FORMATS).optional(),
                int("quality", "JPG quality", 1, 100).default("90"),
                PASSWORD,
                out("Output image"),
            ],
            render::screenshot,
        )
        .examples(examples![
            example("Capture the top-left corner", r##"{"input":"{pdf}","width":300,"height":120,"output":"{out}/region.png"}"##).expect("width: 833"),
            example("Capture a region in percent", r##"{"input":"{pdf}","page":2,"x":10,"y":10,"width":50,"height":20,"unit":"percent","format":"jpg","output":"{out}/region.jpg"}"##).expect("page: 2"),
        ])
        .writes(),
        Tool::new(
            "pdf-images",
            Category::Pdf,
            "Extract embedded images; JPEGs are saved byte for byte, others as PNG",
            params![
                INPUT,
                choice("format", "`original` keeps JPEG and JPEG 2000 data as is; `png` converts everything", &["original", "png"]).default("original"),
                int("min_size", "Skip images narrower or shorter than this many pixels", 1, 10_000).default("1"),
                PASSWORD,
                out("Folder for the images (default: beside the input)"),
            ],
            images::extract_images,
        )
        .examples(examples![
            example("Extract embedded images", r##"{"input":"{scan_pdf}","output":"{out}/images"}"##).expect("count: 2"),
            example("Extract everything as PNG", r##"{"input":"{scan_pdf}","format":"png","output":"{out}/png"}"##).expect("\"format\":\"png\""),
        ])
        .writes()
        .aliases(aliases![alias("pdf-extract-images", "Save the images inside a PDF")]),
        Tool::new(
            "pdf-to-pdfa",
            Category::Pdf,
            "Write an archival copy to PDF/A-2b rules, with its fonts, an sRGB profile and archive metadata embedded, keeping text and drawings or turning pages into pictures",
            params![
                INPUT,
                choice("mode", "`vector` keeps text and drawings, and turns a page into a picture with searchable text only when its fonts cannot be embedded without losing text; `flatten` turns every page into such a picture", &["vector", "flatten"]).default("vector"),
                short("title", "Document title for the archive metadata (default: the PDF's title, else the file name)").len(1, 300).optional(),
                PASSWORD,
                OUT_PDF,
            ],
            archive::to_pdfa,
        )
        .examples(examples![
            example("Archive a PDF", r##"{"input":"{pdf}","output":"{out}/archive.pdf"}"##).expect("written_to: PDF/A-2b rules"),
            example("Turn every page into a searchable picture", r##"{"input":"{pdf}","mode":"flatten","output":"{out}/flat-archive.pdf"}"##).expect("pages_flattened: 4"),
        ])
        .writes()
        .aliases(aliases![
            alias("pdfa", "Convert a PDF to PDF/A"),
            alias("pdf-archive", "Make an archival PDF/A copy"),
        ]),
        Tool::new(
            "pdf-repair",
            Category::Pdf,
            "Rebuild a damaged PDF; when its structure is beyond rebuilding, keep every page that still draws as a picture with searchable text",
            params![INPUT, PASSWORD, OUT_PDF],
            raster::repair,
        )
        .examples(examples![
            example("Rebuild a PDF", r##"{"input":"{pdf}","output":"{out}/repaired.pdf"}"##).expect("method: rebuilt"),
        ])
        .writes()
        .aliases(aliases![
            alias("repair-pdf", "Fix a damaged PDF"),
            alias("pdf-fix", "Recover a broken PDF"),
        ]),
        Tool::new(
            "pdf-grayscale",
            Category::Pdf,
            "Turn every color in a PDF into shades of gray for cheaper printing; text and drawings stay sharp. Gradients and spot colors keep their colors",
            params![INPUT, PASSWORD, OUT_PDF],
            gray::tool,
        )
        .examples(examples![
            example("Gray copy for printing", r##"{"input":"{pdf}","output":"{out}/gray.pdf"}"##).expect("streams_converted"),
        ])
        .writes()
        .aliases(aliases![
            alias("pdf-to-grayscale", "Convert a PDF to grayscale"),
            alias("pdf-black-and-white", "Convert a PDF to shades of gray"),
        ]),
        Tool::new(
            "pdf-compress",
            Category::Pdf,
            "Shrink a PDF: compress streams, merge duplicates, drop unused objects and optionally downsample images",
            params![
                INPUT,
                choice("level", "`lossless` keeps images untouched; `balanced` and `strong` downsample and recompress photos; `extreme` turns every page into a compressed picture with an invisible copy of its text, so it stays searchable", &["lossless", "balanced", "strong", "extreme"]).default("balanced"),
                flag("grayscale", "Also turn colors and images into shades of gray"),
                flag("strip_metadata", "Also remove document metadata"),
                PASSWORD,
                OUT_PDF,
            ],
            images::compress,
        )
        .examples(examples![
            example("Compress a scanned PDF", r##"{"input":"{scan_pdf}","output":"{out}/small.pdf"}"##).expect("level: balanced"),
            example("Smallest file, pages as gray pictures", r##"{"input":"{pdf}","level":"extreme","grayscale":true,"output":"{out}/tiny.pdf"}"##).expect("pages_rasterized: 4"),
            example("Strong compression for email", r##"{"input":"{scan_pdf}","level":"strong","output":"{out}/smallest.pdf"}"##).expect("level: strong"),
            example("Lossless with metadata removed", r##"{"input":"{pdf}","level":"lossless","strip_metadata":true,"output":"{out}/lossless.pdf"}"##).expect("images_recompressed: 0"),
        ])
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
        .examples(examples![
            example("Require a password to open", r##"{"input":"{pdf}","user_password":"open-sesame","output":"{out}/protected.pdf"}"##).expect("needs_password_to_open: true"),
            example("Block printing and copying", r##"{"input":"{pdf}","owner_password":"admin-pass","no_print":true,"no_copy":true,"output":"{out}/restricted.pdf"}"##).expect("print: false"),
        ])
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
        .examples(examples![
            example("Remove the password", r##"{"input":"{locked_pdf}","password":"correct-horse","output":"{out}/unlocked.pdf"}"##).expect("encrypted: false"),
        ])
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
        .examples(examples![
            example("Change the password", r##"{"input":"{locked_pdf}","password":"correct-horse","new_password":"battery-staple","output":"{out}/rekeyed.pdf"}"##).expect("encryption: AES-256"),
        ])
        .writes(),
        Tool::new(
            "images-to-pdf",
            Category::Pdf,
            "Combine images into a PDF, one per page; JPEGs are embedded without re-encoding",
            params![
                files("input", "Images (JPG, PNG, WebP, GIF, BMP, TIFF, TGA, PNM, HDR, DDS, ICO, QOI, farbfeld)").len(1, 1000).pos(),
                choice("page_size", "Page size; fit makes each page the size of its image", &["fit", "a3", "a4", "a5", "letter", "legal", "tabloid"]).default("fit"),
                choice("orientation", "Orientation for paper sizes; auto follows each image", &["auto", "portrait", "landscape"]).default("auto"),
                float("margin", "Margin in points", 0.0, 144.0).default("0"),
                int("dpi", "Resolution used to size `fit` pages", 36, 600).default("96"),
                out("Output PDF file"),
            ],
            images::images_to_pdf,
        )
        .examples(examples![
            example("Combine images into a PDF", r##"{"input":["{image}","{photo}"],"output":"{out}/album.pdf"}"##).expect("pages: 2"),
            example("A photo on an A4 page with margins", r##"{"input":["{photo}"],"page_size":"a4","margin":36,"output":"{out}/a4-photo.pdf"}"##).expect("pages: 1"),
        ])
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
        .examples(examples![
            example("Typeset a text file", r##"{"text_file":"{txt}","output":"{out}/notes.pdf"}"##).expect("pages: 1"),
            example("Monospace landscape with page numbers", r##"{"text":"Hello from Kimoyo","font":"mono","page_size":"letter","landscape":true,"page_numbers":true,"title":"Hello","output":"{out}/hello.pdf"}"##).expect("pages: 1"),
        ])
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
        .examples(examples![
            example("Typeset a Markdown file", r##"{"text_file":"{md}","output":"{out}/notes.pdf"}"##).expect("pages: 1"),
            example("Letter paper with page numbers", r##"{"text":"# Title\n\nSome *emphasis* and `code`.\n\n## Next\n\n- one\n- two","page_size":"letter","font_size":12,"page_numbers":true,"output":"{out}/title.pdf"}"##).expect("pages: 1"),
        ])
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
        .examples(examples![
            example("Convert a Word document", r##"{"input":"{docx}","output":"{out}/letter.pdf"}"##).expect("pages: 1"),
            example("Landscape with page numbers", r##"{"input":"{docx}","landscape":true,"page_numbers":true,"output":"{out}/letter-wide.pdf"}"##).expect("pages: 1"),
        ])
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
        .examples(examples![
            example("Convert slides", r##"{"input":"{pptx}","output":"{out}/slides.pdf"}"##).expect("slides: 1"),
            example("Larger body text", r##"{"input":"{pptx}","font_size":24,"output":"{out}/slides-large.pdf"}"##).expect("pages: 1"),
        ])
        .writes()
        .aliases(aliases![alias("powerpoint-to-pdf", "Convert slides to PDF")]),
        Tool::new(
            "spreadsheet-to-pdf",
            Category::Pdf,
            "Print a spreadsheet (.xlsx, .xlsm, .xlsb, .xls, .ods, .csv, .tsv) to PDF as ruled tables, turning wide sheets to landscape and splitting their columns over pages",
            params![
                file("input", "Spreadsheet or CSV file").pos(),
                flag("header_row", "Treat the first row as a header: bold, shaded and repeated on every page").default("true"),
                PAPER,
                float("margin", "Margin on every side in points (72 per inch); when omitted, 42 at the top and bottom and 36 at the sides", 18.0, 144.0).optional(),
                out("Output PDF file"),
            ],
            sheet::spreadsheet_to_pdf,
        )
        .examples(examples![
            example("Print an Excel workbook", r##"{"input":"{xlsx}","output":"{out}/book.pdf"}"##).expect("pages: 1"),
            example("Print a CSV on Letter paper without a header row", r##"{"input":"{csv}","header_row":false,"page_size":"letter","margin":54,"output":"{out}/data.pdf"}"##).expect("pages: 1"),
        ])
        .writes()
        .aliases(aliases![
            alias("xlsx-to-pdf", "Print an Excel workbook to PDF"),
            alias("excel-to-pdf", "Print an Excel workbook to PDF"),
            alias("ods-to-pdf", "Print an OpenDocument spreadsheet to PDF"),
            alias("csv-to-pdf", "Print a CSV file to PDF as a table"),
        ]),
        Tool::new(
            "pdf-search",
            Category::Pdf,
            "Find text in a PDF and list every match with its page and line",
            params![
                INPUT,
                short("query", "Text to look for").len(1, 500),
                flag("case_sensitive", "Match upper and lower case exactly"),
                flag("whole_word", "Only match whole words"),
                flag("regex", "Treat the query as a regular expression"),
                int("limit", "Stop after this many matches", 1, 100_000).default("1000"),
                PAGES_ALL,
                PASSWORD,
            ],
            navigate::search,
        )
        .examples(examples![
            example("Find a phrase", r##"{"input":"{pdf}","query":"Line 100:"}"##).expect("1 match for \"Line 100:\" on 1 page (3)"),
            example("Whole words with a regular expression", r##"{"input":"{pdf}","query":"Line 1[0-2]","regex":true,"whole_word":true}"##).expect("3 matches"),
            example("Search a protected PDF", r##"{"input":"{locked_pdf}","query":"lazy dog","password":"correct-horse","limit":5}"##).expect("Stopped after 5 matches"),
        ])
        .aliases(aliases![
            alias("pdf-find", "Find text in a PDF"),
            alias("search-pdf", "Search a PDF for words"),
        ]),
        Tool::new(
            "pdf-text-layout",
            Category::Pdf,
            "Every line, word and character on each page with its box, font size, font name, bold and italic, in points from the top-left corner of the page as displayed",
            params![
                INPUT,
                PAGES_ALL,
                flag("chars", "Also give a box for every character of each word"),
                flag("annotations", "Include text drawn by annotations and form fields"),
                PASSWORD,
                out("Save the layout to this .json file"),
            ],
            navigate::text_layout,
        )
        .examples(examples![
            example("Words and their boxes", r##"{"input":"{pdf}","pages":"1"}"##).expect("words on 1 page"),
            example("Character boxes for selection", r##"{"input":"{pdf2}","pages":"1","chars":true}"##).expect("\"chars\""),
        ])
        .aliases(aliases![
            alias("pdf-word-boxes", "Words on each page with their boxes"),
            alias("pdf-char-boxes", "Characters on each page with their boxes").preset(&[("chars", "true")]),
        ]),
        Tool::new(
            "pdf-links",
            Category::Pdf,
            "List the links in a PDF: web addresses, jumps to other pages and file links",
            params![
                INPUT,
                flag("text_urls", "Also find web addresses written in the text without a link"),
                PASSWORD,
            ],
            navigate::links,
        )
        .examples(examples![
            example("List the links", r##"{"input":"{guide_pdf}"}"##).expect("https://example.com"),
            example("Include addresses in the text", r##"{"input":"{guide_pdf}","text_urls":true}"##).expect("in text only"),
        ])
        .aliases(aliases![
            alias("pdf-extract-links", "Pull every link out of a PDF"),
            alias("pdf-urls", "List the web addresses in a PDF"),
        ]),
        Tool::new(
            "pdf-bookmarks",
            Category::Pdf,
            "List a PDF's bookmarks (outline) with their levels and target pages",
            params![
                INPUT,
                int("max_level", "Deepest level to list", 1, 64).default("64"),
                PASSWORD,
            ],
            navigate::bookmarks,
        )
        .examples(examples![
            example("List bookmarks", r##"{"input":"{guide_pdf}"}"##).expect("Release notes (p1)"),
            example("Top level only", r##"{"input":"{guide_pdf}","max_level":1}"##).expect("1 bookmark"),
        ])
        .aliases(aliases![
            alias("pdf-outline", "Show the outline of a PDF"),
            alias("pdf-toc", "Show a PDF's table of contents"),
        ]),
        Tool::new(
            "pdf-forms",
            Category::Pdf,
            "List the fields of a PDF form with where they sit, fill text fields, checkboxes, radio buttons and dropdowns, or add new fields by hand or by finding blanks",
            params![
                INPUT,
                json_value("values", "Values to fill, like {\"name\": \"Ada\", \"agree\": true}; omit to list the fields. Checkboxes take true or false, or any string, where off, false, no and an empty string uncheck and anything else checks; radio buttons take one of their listed states").optional(),
                json_value("fields", "Fields to add: a list of objects with `type` (text, multiline, checkbox, dropdown), `page`, x, y, width, height in points from the top-left corner of the page as displayed, and optional `name` and `options` (needed for dropdown: a list, or text separated by commas)").optional(),
                flag("detect", "Add a text field over every run of 4 or more underscores and a checkbox over every [ ], [] or box character"),
                PASSWORD,
                OUT_PDF,
            ],
            forms::forms,
        )
        .writes()
        .examples(examples![
            example("List the form fields", r##"{"input":"{form_pdf}"}"##).expect("4 fields"),
            example("Fill in the form", r##"{"input":"{form_pdf}","values":{"name":"Ada Lovelace","email":"ada@example.com","agree":true,"plan":"Pro"},"output":"{out}/filled.pdf"}"##).expect("fields_filled: 4"),
            example("Add a text field and a dropdown", r##"{"input":"{pdf}","fields":[{"type":"text","page":1,"x":72,"y":600,"width":200,"height":20,"name":"signer"},{"type":"dropdown","page":1,"x":300,"y":600,"width":120,"height":20,"options":["Yes","No"]}],"output":"{out}/new-form.pdf"}"##).expect("created: 2"),
        ])
        .aliases(aliases![
            alias("pdf-form-fill", "Fill in a PDF form"),
            alias("pdf-form-fields", "List the fields of a PDF form"),
            alias("fill-pdf", "Fill in a PDF form"),
        ]),
        Tool::new(
            "pdf-to-markdown",
            Category::Pdf,
            "Convert a PDF's text to Markdown, turning large lines into headings and bullets into lists",
            params![INPUT, PAGES_ALL, PASSWORD, out("Write the Markdown to this .md file instead of printing it")],
            extract::to_markdown,
        )
        .writes()
        .examples(examples![
            example("Print a guide as Markdown", r##"{"input":"{guide_pdf}"}"##).expect("# Release notes"),
            example("Save the first page as a .md file", r##"{"input":"{pdf}","pages":"1","output":"{out}/report.md"}"##).expect("pages: 1"),
        ])
        .aliases(aliases![
            alias("pdf-to-md", "Convert a PDF to Markdown"),
        ]),
        Tool::new(
            "html-to-pdf",
            Category::Pdf,
            "Typeset an HTML page as a PDF: headings, paragraphs, lists, tables, code and links (no CSS or scripts)",
            params![
                text("text", "HTML markup").pos(),
                PAPER,
                LANDSCAPE,
                MARGIN_PT,
                FONT_SIZE,
                PAGE_NUMBERS,
                TITLE,
                out("Output PDF file"),
            ],
            convert::html_to_pdf,
        )
        .writes()
        .examples(examples![
            example("Convert an HTML file", r##"{"text_file":"{html}","output":"{out}/page.pdf"}"##).expect("pages: 1"),
            example("Inline HTML on letter paper", r##"{"text":"<h1>Menu</h1><ul><li>Soup</li><li>Bread</li></ul><p>Open <b>daily</b>.</p>","page_size":"letter","page_numbers":true,"output":"{out}/menu.pdf"}"##).expect("pages: 1"),
        ])
        .aliases(aliases![
            alias("htm-to-pdf", "Convert an .htm page to PDF"),
            alias("webpage-to-pdf", "Turn a saved web page into a PDF"),
        ]),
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
        .examples(examples![
            example("Invoice with tax and due date", r##"{"seller":{"name":"Acme Studio","address":"1 Main St\nSpringfield","email":"billing@acme.test"},"client":{"name":"Globex Corp"},"items":[{"description":"Design work","quantity":10,"unit_price":120},{"description":"Hosting","quantity":1,"unit_price":30}],"number":"INV-1001","date":"2026-12-01","due_days":30,"tax_rate":10,"output":"{out}/invoice.pdf"}"##).expect("total_formatted: $1,353.00"),
            example("Paid receipt in euros", r##"{"kind":"receipt","seller":{"name":"Corner Cafe"},"logo":"{alpha}","client":{"name":"Walk-in customer"},"items":[{"description":"Coffee","quantity":2,"unit_price":3.5}],"number":"R-42","date":"2026-12-06","currency":"EUR","paid":7,"output":"{out}/receipt.pdf"}"##).expect("balance_due: 0.0"),
            example("Hourly invoice from a timesheet", r##"{"kind":"timesheet","seller":{"name":"Jo Freelancer"},"client":{"name":"Initech"},"items":[{"description":"Backend work","hours":12.5,"rate":95,"date":"2026-11-03"}],"number":"TS-7","date":"2026-12-01","output":"{out}/hours.pdf"}"##).expect("total: 1187.5"),
        ])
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
pub(crate) mod tests;
#[cfg(test)]
mod turned_tests;
