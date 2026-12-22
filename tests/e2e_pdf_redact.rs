use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use lopdf::{Dictionary, Document, Object, ObjectId, Stream, dictionary};
use serde_json::{Value, json};

const NAME: &str = "Agent Smith";
const PLAIN: &str = "BT /F1 12 Tf 100 700 Td (Nothing private here) Tj ET ";
const SEEN: &str = "BT /F1 12 Tf 100 600 Td (Agent Smith met Jones) Tj ET ";

fn line(x: f64, y: f64, text: &str) -> String {
    format!("BT /F1 12 Tf {x} {y} Td ({text}) Tj ET ")
}

struct Source {
    doc: Document,
    pages: Vec<ObjectId>,
}

impl Source {
    fn new(contents: &[String]) -> Self {
        let mut doc = Document::with_version("1.6");
        let tree = doc.new_object_id();
        let font = doc.add_object(dictionary! {
            "Type" => "Font",
            "Subtype" => "Type1",
            "BaseFont" => "Courier",
            "Encoding" => "WinAnsiEncoding",
        });
        let pages: Vec<ObjectId> = contents
            .iter()
            .map(|content| {
                let content =
                    doc.add_object(Stream::new(Dictionary::new(), content.clone().into_bytes()));
                doc.add_object(dictionary! {
                    "Type" => "Page",
                    "Parent" => tree,
                    "Contents" => content,
                    "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
                    "Resources" => dictionary! { "Font" => dictionary! { "F1" => font } },
                })
            })
            .collect();
        let kids: Vec<Object> = pages.iter().map(|id| Object::Reference(*id)).collect();
        let count = kids.len() as i64;
        doc.objects.insert(
            tree,
            Object::Dictionary(dictionary! { "Type" => "Pages", "Kids" => kids, "Count" => count }),
        );
        let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => tree });
        doc.trailer.set("Root", catalog);
        Self { doc, pages }
    }

    fn page(&mut self) -> &mut Dictionary {
        self.doc.get_dictionary_mut(self.pages[0]).unwrap()
    }

    fn resource(&mut self, key: &str, value: Dictionary) {
        let Ok(Object::Dictionary(resources)) = self.page().get_mut(b"Resources") else {
            panic!("no resources");
        };
        resources.set(key, value);
    }

    fn catalog(&mut self, key: &str, value: impl Into<Object>) {
        self.doc.catalog_mut().unwrap().set(key, value);
    }

    fn stream(&mut self, data: &str) -> ObjectId {
        let mut stream = Stream::new(Dictionary::new(), data.repeat(4).into_bytes());
        stream.compress().unwrap();
        self.doc.add_object(stream)
    }

    fn drawing(&mut self, text: &str) -> ObjectId {
        let font = self
            .doc
            .objects
            .iter()
            .find(|(_, object)| object.as_dict().is_ok_and(|dict| dict.has(b"BaseFont")))
            .map(|(id, _)| *id)
            .unwrap();
        self.doc.add_object(Stream::new(
            dictionary! {
                "Type" => "XObject",
                "Subtype" => "Form",
                "BBox" => vec![0.into(), 0.into(), 200.into(), 20.into()],
                "Resources" => dictionary! { "Font" => dictionary! { "F1" => font } },
            },
            format!("BT /F1 10 Tf 2 4 Td ({text}) Tj ET").into_bytes(),
        ))
    }

    fn annotation(&mut self, mut dict: Dictionary) -> ObjectId {
        dict.set("Type", "Annot");
        dict.set("Rect", vec![100.into(), 400.into(), 300.into(), 420.into()]);
        let id = self.doc.add_object(dict);
        self.page().set("Annots", vec![Object::Reference(id)]);
        id
    }

    fn save(mut self, dir: &Path) -> PathBuf {
        let path = dir.join("source.pdf");
        self.doc.save(&path).unwrap();
        path
    }
}

fn redact(input: &Path, extra: &[&str]) -> (Option<Value>, String, PathBuf) {
    let out = input.with_file_name("redacted.pdf");
    let output = Command::new(env!("CARGO_BIN_EXE_kimoyo"))
        .args(["--json", "pdf-redact", input.to_str().unwrap()])
        .args(extra)
        .args(["--dpi", "100", "--output", out.to_str().unwrap()])
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let value = output
        .status
        .success()
        .then(|| serde_json::from_slice(&output.stdout).unwrap());
    assert_eq!(value.is_some(), out.exists(), "{text}");
    if value.is_none() {
        for secret in ["agent", "smith", "moneypenny"] {
            assert!(!text.to_ascii_lowercase().contains(secret), "{text}");
        }
    }
    (value, text, out)
}

fn stored(path: &Path) -> String {
    let doc = Document::load(path).unwrap();
    let mut all = std::fs::read(path).unwrap();
    for object in doc.objects.values() {
        if let Object::Stream(stream) = object {
            all.extend(
                stream
                    .decompressed_content()
                    .unwrap_or_else(|_| stream.content.clone()),
            );
        }
    }
    String::from_utf8_lossy(&all)
        .to_ascii_lowercase()
        .replace("#20", " ")
}

fn picture(path: &Path, page: u32) -> image::GrayImage {
    picture_at(path, page, 72)
}

fn picture_at(path: &Path, page: u32, dpi: u32) -> image::GrayImage {
    let out = path.with_extension(format!("{page}.png"));
    let output = Command::new(env!("CARGO_BIN_EXE_kimoyo"))
        .args(["pdf-to-image", path.to_str().unwrap()])
        .args([
            "--pages",
            &page.to_string(),
            "--dpi",
            &dpi.to_string(),
            "--overwrite",
        ])
        .args(["--output", out.to_str().unwrap()])
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    image::open(out).unwrap().to_luma8()
}

fn covered(image: &image::GrayImage, x: f64, y: f64) -> bool {
    (-2..=2).all(|dx| {
        (-2..=2).all(|dy| {
            let (column, row) = (x.round() as i64 + dx, y.round() as i64 + dy);
            image.get_pixel(column as u32, row as u32).0[0] < 40
        })
    })
}

fn passes(place: &str, value: &Value) {
    let none = json!([]);
    assert_eq!(value["problems"], none, "{place}: {value}");
    let finished = value["not_found"] == none && value["review_pages"] == none;
    assert_eq!(value["verified"], finished, "{place}: {value}");
}

fn removes(contents: &[String], pages: &Value) -> PathBuf {
    let dir = tempfile::tempdir().unwrap().keep();
    let input = Source::new(contents).save(&dir);
    let (value, text, out) = redact(&input, &["--terms", NAME]);
    let value = value.unwrap_or_else(|| panic!("{text}"));
    passes("text", &value);
    assert_eq!(&value["pages_redacted"], pages, "{value}");
    let left = stored(&out);
    assert!(!left.contains("agent") && !left.contains("smi"), "{left}");
    out
}

#[test]
fn finds_doubled_text() {
    for offset in [0.0, 0.3, 0.6, 1.0, 2.0] {
        let text = "Agent Smith met Jones";
        let content = line(100.0, 600.0, text) + &line(100.0 + offset, 600.0 - offset, text);
        removes(&[content], &json!([1]));
    }
}

#[test]
fn finds_letters_drawn_twice_one_by_one() {
    let mut content = String::new();
    for (index, c) in NAME.chars().enumerate().filter(|(_, c)| *c != ' ') {
        let x = 100.0 + 7.2 * index as f64;
        content += &line(x, 600.0, &c.to_string());
        content += &line(x + 0.4, 600.0, &c.to_string());
    }
    let dir = tempfile::tempdir().unwrap();
    let input = Source::new(&[content]).save(dir.path());
    let (value, text, out) = redact(&input, &["--terms", NAME]);
    let value = value.unwrap_or_else(|| panic!("{text}"));
    assert_eq!(value["pages_redacted"], json!([1]), "{value}");
    let doc = Document::load(out).unwrap();
    let page = doc.get_pages()[&1];
    let left = doc.get_page_content(page);
    assert!(!String::from_utf8_lossy(&left).contains("Tj"));
}

#[test]
fn finds_text_under_other_text() {
    let content = line(100.0, 600.0, NAME) + &line(100.0, 600.0, "DRAFT COPY");
    removes(&[content], &json!([1]));
}

#[test]
fn finds_letter_spaced_text() {
    for spacing in [3, 6] {
        let content = format!("BT /F1 12 Tf {spacing} Tc 100 600 Td (Agent Smith met) Tj ET");
        removes(&[content], &json!([1]));
    }
}

#[test]
fn finds_a_word_hyphenated_over_two_lines() {
    let content = line(100.0, 600.0, "met Agent Smi-") + &line(100.0, 586.0, "th today");
    removes(&[content], &json!([1]));
}

#[test]
fn finds_a_phrase_over_two_lines_and_keeps_the_text_between() {
    let content = line(100.0, 600.0, "we met Agent") + &line(100.0, 586.0, "Smith today");
    let out = removes(&[content], &json!([1]));
    let image = picture(&out, 1);
    for index in 0..5 {
        let along = 7.2 * (f64::from(index) + 0.5);
        assert!(covered(&image, 150.4 + along, 189.0), "Agent {index}");
        assert!(covered(&image, 100.0 + along, 203.0), "Smith {index}");
        assert!(!covered(&image, 100.0 + along, 189.0), "we met {index}");
        assert!(!covered(&image, 143.2 + along, 203.0), "today {index}");
    }
}

#[test]
fn finds_a_phrase_over_two_columns() {
    let by_column = line(100.0, 128.0, "line above here")
        + &line(100.0, 114.0, "we met Agent")
        + &line(330.0, 700.0, "Smith today")
        + &line(330.0, 686.0, "more words here");
    let by_row = line(100.0, 600.0, "we met Agent")
        + &line(330.0, 600.0, "right side text")
        + &line(100.0, 586.0, "Smith today")
        + &line(330.0, 586.0, "right side more");
    for content in [by_column, by_row] {
        removes(&[content], &json!([1]));
    }
}

#[test]
fn finds_a_phrase_over_two_pages() {
    let first = line(100.0, 80.0, "we met Agent") + &line(300.0, 40.0, "Page 1");
    let second = line(300.0, 760.0, "Report") + &line(100.0, 700.0, "Smith today");
    removes(&[first, second], &json!([1, 2]));
}

fn hides(place: &str, build: impl Fn(&mut Source)) {
    for content in [PLAIN.to_owned(), format!("{SEEN}{PLAIN}")] {
        let dir = tempfile::tempdir().unwrap();
        let mut source = Source::new(&[content]);
        build(&mut source);
        let input = source.save(dir.path());
        assert!(stored(&input).contains("agent smith"), "{place}");
        let (value, text, out) = redact(&input, &["--terms", NAME]);
        let value = value.unwrap_or_else(|| panic!("{place}: {text}"));
        passes(place, &value);
        assert!(!stored(&out).contains("smith"), "{place}: {value}");
    }
}

#[test]
fn clears_annotations_that_are_not_drawn() {
    for flags in [2, 32] {
        hides("hidden annotation", |source| {
            let look = source.drawing(NAME);
            source.annotation(dictionary! {
                "Subtype" => "FreeText",
                "F" => flags,
                "Contents" => Object::string_literal("x"),
                "AP" => dictionary! { "N" => look },
            });
        });
    }
    hides("rollover appearance", |source| {
        let (blank, look) = (source.drawing(""), source.drawing(NAME));
        source.annotation(dictionary! {
            "Subtype" => "Link",
            "AP" => dictionary! { "N" => blank, "R" => look, "D" => look },
        });
    });
}

#[test]
fn clears_unused_drawings() {
    hides("unused drawing", |source| {
        let look = source.drawing(NAME);
        source.resource("XObject", dictionary! { "Unused" => look });
    });
}

#[test]
fn clears_replacement_text() {
    for content in [
        format!("/Span <</ActualText (Agent Smith)>> BDC {PLAIN} EMC"),
        format!("{SEEN} /Span <</ActualText (Agent Smith)>> BDC {PLAIN} EMC"),
    ] {
        removes(&[content], &json!([1]));
    }
}

#[test]
fn clears_scripts_and_rich_text() {
    hides("link script", |source| {
        let script = source.stream("app.alert('Agent Smith');");
        source.annotation(dictionary! {
            "Subtype" => "Link",
            "A" => dictionary! { "S" => "JavaScript", "JS" => script },
        });
    });
    hides("rich text", |source| {
        let text = source.stream("<p>Agent Smith</p>");
        source.annotation(dictionary! {
            "Subtype" => "Text",
            "Contents" => Object::string_literal("x"),
            "RC" => text,
        });
    });
    hides("bookmark script", |source| {
        let script = source.stream("var who = 'Agent Smith';");
        let outlines = source.doc.new_object_id();
        let item = source.doc.add_object(dictionary! {
            "Title" => Object::string_literal("x"),
            "Parent" => outlines,
            "A" => dictionary! { "S" => "JavaScript", "JS" => script },
        });
        source.doc.objects.insert(
            outlines,
            Object::Dictionary(dictionary! {
                "Type" => "Outlines", "First" => item, "Last" => item, "Count" => 1,
            }),
        );
        source.catalog("Outlines", outlines);
    });
}

#[test]
fn clears_names_used_as_values() {
    hides("radio value", |source| {
        let look = source.drawing("");
        let field = source.annotation(dictionary! {
            "Subtype" => "Widget",
            "FT" => "Btn",
            "T" => Object::string_literal("who"),
            "V" => NAME,
            "AS" => NAME,
            "AP" => dictionary! { "N" => dictionary! { NAME => look, "Off" => look } },
        });
        source.catalog(
            "AcroForm",
            dictionary! { "Fields" => vec![Object::Reference(field)] },
        );
    });
    hides("named destination", |source| {
        let page = source.pages[0];
        source.catalog(
            "Dests",
            dictionary! { NAME => vec![Object::Reference(page), "Fit".into()] },
        );
    });
}

#[test]
fn words_only_in_metadata_or_attachments_are_removed() {
    let build: [&dyn Fn(&mut Source); 2] = [
        &|source| {
            let info = source
                .doc
                .add_object(dictionary! { "Title" => Object::string_literal(NAME) });
            source.doc.trailer.set("Info", info);
        },
        &|source| {
            let data = source.stream("Agent Smith file");
            let file = source.doc.add_object(dictionary! {
                "Type" => "Filespec",
                "F" => Object::string_literal("a.txt"),
                "EF" => dictionary! { "F" => data },
            });
            source.catalog(
                "Names",
                dictionary! { "EmbeddedFiles" => dictionary! {
                    "Names" => vec![Object::string_literal("a.txt"), Object::Reference(file)],
                } },
            );
        },
    ];
    for build in build {
        hides("stored outside the pages", build);
    }
}

#[test]
fn pages_with_letters_drawn_as_shapes_are_listed() {
    let shapes =
        (0..6)
            .map(|index| f64::from(index) * 12.0 + 100.0)
            .fold(String::new(), |all, x| {
                let (a, b, c) = (x + 3.0, x + 7.0, x + 10.0);
                format!("{all}{x} 500 m {a} 512 {b} 512 {c} 500 c {b} 488 {a} 488 {x} 500 c f ")
            });
    let dir = tempfile::tempdir().unwrap();
    let input = Source::new(&[
        SEEN.to_owned() + &shapes,
        PLAIN.to_owned() + &shapes,
        PLAIN.to_owned(),
    ])
    .save(dir.path());
    let (value, text, _) = redact(&input, &["--terms", NAME]);
    let value = value.unwrap_or_else(|| panic!("{text}"));
    assert_eq!(value["review_pages"], json!([1, 2]), "{value}");
}

fn with_picture(dir: &Path, contents: &[String], image: &image::GrayImage) -> PathBuf {
    let mut source = Source::new(contents);
    let picture = source.doc.add_object(Stream::new(
        dictionary! {
            "Type" => "XObject", "Subtype" => "Image",
            "Width" => i64::from(image.width()), "Height" => i64::from(image.height()),
            "ColorSpace" => "DeviceGray", "BitsPerComponent" => 8,
        },
        image.as_raw().clone(),
    ));
    for page in source.pages.clone() {
        let page = source.doc.get_dictionary_mut(page).unwrap();
        let Ok(Object::Dictionary(resources)) = page.get_mut(b"Resources") else {
            panic!("no resources");
        };
        resources.set("XObject", dictionary! { "Im" => picture });
    }
    source.save(dir)
}

fn said(input: &Path, extra: &[&str]) -> String {
    let out = input.with_file_name("said.pdf");
    let output = Command::new(env!("CARGO_BIN_EXE_kimoyo"))
        .args(["pdf-redact", input.to_str().unwrap()])
        .args(extra)
        .args(["--overwrite", "--output", out.to_str().unwrap()])
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0));
    String::from_utf8(output.stdout).unwrap()
}

const DRAW_PICTURE: &str = "q 612 0 0 792 0 0 cm /Im Do Q ";

#[test]
fn a_word_left_in_a_picture_is_never_verified() {
    let dir = tempfile::tempdir().unwrap();
    let scan = picture(&Source::new(&[SEEN.to_owned()]).save(dir.path()), 1);
    let contents = [SEEN.to_owned(), DRAW_PICTURE.to_owned()];
    let input = with_picture(dir.path(), &contents, &scan);
    let (value, text, out) = redact(&input, &["--terms", NAME]);
    let value = value.unwrap_or_else(|| panic!("{text}"));
    assert_eq!(value["pages_redacted"], json!([1]), "{value}");
    assert_eq!(value["not_found"], json!([]), "{value}");
    assert_eq!(value["problems"], json!([]), "{value}");
    assert_eq!(value["review_pages"], json!([2]), "{value}");
    assert_eq!(value["verified"], false, "{value}");
    assert!(value.get("text_verified").is_none(), "{value}");
    let left = picture(&out, 2);
    assert!(left.pixels().any(|pixel| pixel.0[0] < 100));
    assert!(!stored(&out).contains("smith"));
    let said = said(&input, &["--terms", NAME]);
    let start = "Not finished: look at page 2 yourself. It contains pictures or drawn shapes, which can't be searched and may still show what you searched for.\nWrote ";
    assert!(said.starts_with(start), "{said}");
    assert!(!said.to_lowercase().contains("passed"), "{said}");
}

#[test]
fn pages_with_pictures_are_listed_even_when_redacted() {
    let dir = tempfile::tempdir().unwrap();
    let dots = image::GrayImage::from_raw(2, 2, vec![0, 255, 255, 0]).unwrap();
    let contents = [SEEN.to_owned() + DRAW_PICTURE, PLAIN.to_owned()];
    let input = with_picture(dir.path(), &contents, &dots);
    let (value, text, _) = redact(&input, &["--terms", NAME]);
    let value = value.unwrap_or_else(|| panic!("{text}"));
    assert_eq!(value["review_pages"], json!([1]), "{value}");
    assert_eq!(value["verified"], false, "{value}");
}

#[test]
fn the_text_names_everything_that_is_not_finished() {
    let dir = tempfile::tempdir().unwrap();
    let input = Source::new(&[SEEN.to_owned(), PLAIN.to_owned()]).save(dir.path());
    let text = said(&input, &["--terms", NAME]);
    assert!(text.starts_with("Text check passed.\nWrote "), "{text}");
    for (extra, start) in [
        (
            ["--terms", "Moneypenny"],
            "Not found on any page: `Moneypenny`\nWrote ",
        ),
        (["--pages", "1"], "Page 2 was not searched.\nWrote "),
    ] {
        let choice = ["--terms", NAME, extra[0], extra[1]];
        let text = said(&input, &choice);
        assert!(text.starts_with(start), "{text}");
        assert!(!text.contains("passed"), "{text}");
        std::fs::remove_file(input.with_file_name("said.pdf")).unwrap();
        let (value, text, out) = redact(&input, &choice);
        let value = value.unwrap_or_else(|| panic!("{text}"));
        assert_eq!(value["verified"], false, "{value}");
        std::fs::remove_file(out).unwrap();
    }
    let dots = image::GrayImage::from_raw(2, 2, vec![0, 255, 255, 0]).unwrap();
    let contents = [
        SEEN.to_owned(),
        DRAW_PICTURE.to_owned(),
        DRAW_PICTURE.to_owned(),
    ];
    let path = with_picture(dir.path(), &contents, &dots);
    let mut doc = lopdf::Document::load(&path).unwrap();
    let data = doc.add_object(Stream::new(
        dictionary! { "Filter" => "UnknownDecode" },
        b"\x01\x02 not readable".to_vec(),
    ));
    doc.catalog_mut().unwrap().set("Extra", data);
    doc.save(&path).unwrap();
    let text = said(&path, &["--terms", NAME, "--allow-unverified"]);
    assert!(
        text.starts_with("Not finished: look at pages 2 and 3 yourself. They contain "),
        "{text}"
    );
    assert!(
        text.contains("\nThis file may still hold what you meant to remove: "),
        "{text}"
    );
    assert!(!text.contains("passed"), "{text}");
    for (areas, start) in [
        (1, "Covered 1 area. No words were searched for.\nWrote "),
        (3, "Covered 3 areas. No words were searched for.\nWrote "),
    ] {
        let boxes: Vec<Value> = (0..areas)
            .map(|at| json!({ "page": 1, "x": 90, "y": 100 + at * 50, "width": 95, "height": 30 }))
            .collect();
        let text = said(
            &path,
            &["--areas", &json!(boxes).to_string(), "--allow-unverified"],
        );
        assert!(text.starts_with(start), "{text}");
        assert!(!text.contains("Not finished"), "{text}");
        assert!(text.contains("verified: false"), "{text}");
    }
}

const WILL: &str = "100 500 m 103 512 l 105 512 l 107 504 l 109 512 l 111 512 l 114 500 l 112 500 l 110 508 l 108 500 l 106 500 l 104 508 l 102 500 l h f 116 500 2 12 re f 121 500 m 121 512 l 123 512 l 123 502 l 128 502 l 128 500 l h f 131 500 m 131 512 l 133 512 l 133 502 l 138 502 l 138 500 l h f ";

fn review(content: &str, build: impl Fn(&mut Source)) -> Value {
    let dir = tempfile::tempdir().unwrap();
    let mut source = Source::new(&[content.to_owned() + PLAIN, SEEN.to_owned()]);
    build(&mut source);
    let input = source.save(dir.path());
    let (value, text, _) = redact(&input, &["--terms", NAME]);
    let mut value = value.unwrap_or_else(|| panic!("{text}"));
    passes("review", &value);
    value["review_pages"].take()
}

fn bitmap(mask: bool, across: usize) -> Stream {
    let mut dict = dictionary! {
        "Type" => "XObject",
        "Subtype" => "Image",
        "Width" => across as i64 * 8,
        "Height" => 1,
        "BitsPerComponent" => 1,
    };
    if mask {
        dict.set("ImageMask", true);
    } else {
        dict.set("ColorSpace", "DeviceGray");
    }
    Stream::new(dict, vec![0b1010_0110; across])
}

fn pieces(draw: &str) -> String {
    (0..5)
        .map(|index| f64::from(index) * 3.0 + 300.0)
        .fold(String::new(), |all, y| {
            format!("{all}q 60 0 0 3 100 {y} cm {draw} Q ")
        })
}

#[test]
fn straight_letters_drawn_as_shapes_are_listed() {
    assert_eq!(review(WILL, |_| ()), json!([1]));
    assert_eq!(
        review(&format!("q 0.8 0.6 -0.6 0.8 300 -100 cm {WILL} Q "), |_| ()),
        json!([1])
    );
    assert_eq!(review("100 500 200 40 re S ", |_| ()), json!([]));
}

#[test]
fn pictures_cut_into_strips_are_listed() {
    for mask in [false, true] {
        let image = |source: &mut Source| {
            let image = source.doc.add_object(bitmap(mask, 4));
            source.resource("XObject", dictionary! { "Im" => image });
        };
        assert_eq!(review(&pieces("/Im Do"), image), json!([1]), "{mask}");
        assert_eq!(
            review("q 60 0 0 3 100 300 cm /Im Do Q ", image),
            json!([]),
            "{mask}"
        );
    }
    let inline = pieces("BI /W 8 /H 1 /BPC 1 /CS /G /F /AHx ID A6> EI");
    assert_eq!(review(&inline, |_| ()), json!([1]));
    let form = |source: &mut Source| {
        let image = source.doc.add_object(bitmap(false, 4));
        let form = source.doc.add_object(Stream::new(
            dictionary! {
                "Type" => "XObject",
                "Subtype" => "Form",
                "BBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
                "Resources" => dictionary! { "XObject" => dictionary! { "Im" => image } },
            },
            pieces("/Im Do").into_bytes(),
        ));
        source.resource("XObject", dictionary! { "Fm" => form });
    };
    assert_eq!(review("/Fm Do ", form), json!([1]));
    let tiles = |source: &mut Source| {
        let image = source.doc.add_object(bitmap(false, 4));
        let pattern = source.doc.add_object(Stream::new(
            dictionary! {
                "Type" => "Pattern",
                "PatternType" => 1,
                "PaintType" => 1,
                "TilingType" => 1,
                "BBox" => vec![0.into(), 0.into(), 60.into(), 3.into()],
                "XStep" => 60,
                "YStep" => 3,
                "Resources" => dictionary! { "XObject" => dictionary! { "Im" => image } },
            },
            b"q 60 0 0 3 0 0 cm /Im Do Q".to_vec(),
        ));
        source.resource("Pattern", dictionary! { "Pt" => pattern });
    };
    let filled = (0..5).fold("/Pattern cs /Pt scn ".to_owned(), |all, index| {
        format!("{all}100 {} 60 3 re f ", 300 + index * 3)
    });
    assert_eq!(review(&filled, tiles), json!([1]));
}

#[test]
fn words_that_show_only_through_a_mask_are_listed() {
    let masked = |content: &'static str| {
        move |source: &mut Source| {
            let image = source.doc.add_object(bitmap(false, 4));
            let font = source.doc.add_object(dictionary! {
                "Type" => "Font",
                "Subtype" => "Type1",
                "BaseFont" => "Courier",
            });
            let form = source.doc.add_object(Stream::new(
                dictionary! {
                    "Type" => "XObject",
                    "Subtype" => "Form",
                    "BBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
                    "Group" => dictionary! { "S" => "Transparency", "CS" => "DeviceGray" },
                    "Resources" => dictionary! {
                        "XObject" => dictionary! { "Im" => image },
                        "Font" => dictionary! { "F1" => font },
                    },
                },
                content.as_bytes().to_vec(),
            ));
            let state = dictionary! {
                "Type" => "ExtGState",
                "SMask" => dictionary! { "Type" => "Mask", "S" => "Luminosity", "G" => form },
            };
            source.resource("ExtGState", dictionary! { "GS1" => state });
        }
    };
    let page = "q /GS1 gs 100 300 200 60 re f Q ";
    for (content, pages) in [
        ("q 200 0 0 60 100 300 cm /Im Do Q", json!([1])),
        ("1 g BT /F1 24 Tf 110 320 Td (Jones) Tj ET", json!([1])),
        ("1 g 100 300 100 60 re f", json!([])),
    ] {
        assert_eq!(review(page, masked(content)), pages, "{content}");
    }
}

#[test]
fn nothing_found_is_an_error_and_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let input = Source::new(&[SEEN.to_owned()]).save(dir.path());
    let (value, text, _) = redact(&input, &["--terms", "Moneypenny"]);
    assert!(value.is_none(), "{text}");
    assert!(text.contains("nothing was redacted"), "{text}");
    let (value, text, _) = redact(&input, &["--terms", NAME, "--terms", "Moneypenny"]);
    let value = value.unwrap_or_else(|| panic!("{text}"));
    assert_eq!(value["not_found"], json!(["Moneypenny"]));
    assert_eq!(value["verified"], false, "{value}");
}

fn unreadable(build: impl Fn(&mut Source), reason: &str) {
    let dir = tempfile::tempdir().unwrap();
    let mut source = Source::new(&[SEEN.to_owned(), PLAIN.to_owned()]);
    build(&mut source);
    let input = source.save(dir.path());
    let (value, text, _) = redact(&input, &["--terms", NAME]);
    assert!(value.is_none(), "{text}");
    assert!(text.contains(reason), "{text}");
    let (value, text, _) = redact(&input, &["--terms", NAME, "--allow-unverified"]);
    let value = value.unwrap_or_else(|| panic!("{text}"));
    assert_eq!(value["verified"], false, "{value}");
    assert!(value["problems"].to_string().contains(reason), "{value}");
}

fn mystery(source: &mut Source, embedded: bool, map: Option<&str>) -> ObjectId {
    let doc = &mut source.doc;
    let mut descriptor = dictionary! {
        "Type" => "FontDescriptor",
        "FontName" => "Mystery",
        "Flags" => 4,
        "FontBBox" => vec![0.into(), (-300).into(), 1000.into(), 1000.into()],
        "ItalicAngle" => 0,
        "Ascent" => 1000,
        "Descent" => -300,
        "CapHeight" => 700,
        "StemV" => 80,
    };
    if embedded {
        let data = include_bytes!("../assets/fonts/Geist-Regular.ttf").to_vec();
        descriptor.set(
            "FontFile2",
            doc.add_object(Stream::new(Dictionary::new(), data)),
        );
    }
    let descriptor = doc.add_object(descriptor);
    let descendant = doc.add_object(dictionary! {
        "Type" => "Font",
        "Subtype" => "CIDFontType2",
        "BaseFont" => "Mystery",
        "FontDescriptor" => descriptor,
        "CIDToGIDMap" => "Identity",
        "CIDSystemInfo" => dictionary! {
            "Registry" => Object::string_literal("Adobe"),
            "Ordering" => Object::string_literal("Identity"),
            "Supplement" => 0,
        },
        "DW" => 600,
    });
    let mut font = dictionary! {
        "Type" => "Font",
        "Subtype" => "Type0",
        "BaseFont" => "Mystery",
        "Encoding" => "Identity-H",
        "DescendantFonts" => vec![Object::Reference(descendant)],
    };
    if let Some(target) = map {
        let mapped = if target == "0058" { 48 } else { 256 };
        let map = format!(
            "/CIDInit /ProcSet findresource begin 12 dict begin begincmap /CMapName /X def /CMapType 2 def 1 begincodespacerange <0000> <FFFF> endcodespacerange 1 beginbfrange <0000> <{:04X}> [{}] endbfrange endcmap end end",
            mapped - 1,
            format!("<{target}> ").repeat(mapped)
        );
        font.set(
            "ToUnicode",
            doc.add_object(Stream::new(Dictionary::new(), map.into_bytes())),
        );
    }
    doc.add_object(font)
}

fn codes(count: usize) -> String {
    (0..count).fold(String::new(), |all, index| {
        format!("{all}{:04X}", 36 + index)
    })
}

fn undecodable(content: &str, embedded: bool, map: Option<&str>, choice: &[&str]) {
    let dir = tempfile::tempdir().unwrap();
    let mut source = Source::new(&[
        SEEN.to_owned() + &line(100.0, 560.0, "a@corp.test"),
        content.to_owned(),
    ]);
    let font = mystery(&mut source, embedded, map);
    let page = source.pages[1];
    let Ok(Object::Dictionary(resources)) = source
        .doc
        .get_dictionary_mut(page)
        .unwrap()
        .get_mut(b"Resources")
    else {
        panic!("no resources");
    };
    let Ok(Object::Dictionary(fonts)) = resources.get_mut(b"Font") else {
        panic!("no fonts");
    };
    fonts.set("F9", font);
    let input = source.save(dir.path());
    let (value, text, _) = redact(&input, choice);
    let place = format!("{content} {embedded} {map:?} {choice:?}");
    assert!(value.is_none(), "{place}: {text}");
    assert!(
        text.contains("page 2 has text that cannot be decoded"),
        "{place}: {text}"
    );
    let mut all = choice.to_vec();
    all.push("--allow-unverified");
    let (value, text, _) = redact(&input, &all);
    let value = value.unwrap_or_else(|| panic!("{place}: {text}"));
    assert_eq!(value["verified"], false, "{place}: {value}");
}

fn hidden_word(x: f64, y: f64, spacing: f64, from: usize, count: usize) -> String {
    let codes = &codes(from + count)[from * 4..];
    format!("BT /F9 12 Tf {spacing} Tc {x} {y} Td <{codes}> Tj ET ")
}

#[test]
fn a_term_in_undecodable_letters_is_never_verified() {
    let half = |x: f64, y: f64| line(x, y, "met Agent") + &hidden_word(x + 72.0, y, 0.0, 6, 5);
    let cases = [
        hidden_word(100.0, 600.0, 0.0, 0, 11),
        half(100.0, 600.0),
        half(100.0, 600.0) + &half(101.0, 599.0),
        hidden_word(100.0, 600.0, 6.0, 0, 11),
        line(100.0, 600.0, "met Agent") + &hidden_word(100.0, 586.0, 0.0, 6, 5),
        hidden_word(100.0, 600.0, 0.0, 0, 5) + &line(100.0, 586.0, "Smith met"),
    ];
    for content in &cases {
        for embedded in [true, false] {
            undecodable(content, embedded, None, &["--terms", NAME]);
        }
    }
}

#[test]
fn letters_mapped_to_nothing_are_never_verified() {
    for target in ["0000", "0020", "200B", "FFFD", "E123", "DBC0DC19"] {
        undecodable(
            &hidden_word(100.0, 600.0, 0.0, 0, 11),
            true,
            Some(target),
            &["--terms", NAME],
        );
    }
}

#[test]
fn a_font_that_names_only_some_letters_is_not_trusted() {
    let content = hidden_word(100.0, 600.0, 0.0, 0, 11) + &hidden_word(100.0, 500.0, 0.0, 14, 1);
    undecodable(&content, true, Some("0058"), &["--terms", NAME]);
}

#[test]
fn patterns_are_never_verified_beside_undecodable_letters() {
    let content = line(100.0, 600.0, "write to ann@") + &hidden_word(193.6, 600.0, 0.0, 0, 4);
    for choice in [
        &["--patterns", "emails"][..],
        &["--terms", "a@corp\\.test", "--regex"][..],
    ] {
        undecodable(&content, true, None, choice);
        undecodable(&hidden_word(100.0, 600.0, 0.0, 0, 8), false, None, choice);
    }
    let lone = hidden_word(100.0, 600.0, 0.0, 0, 1) + &line(130.0, 600.0, "First point");
    undecodable(&lone, true, None, &["--terms", "a@corp\\.test", "--regex"]);
}

#[test]
fn data_that_cannot_be_unpacked_is_never_verified() {
    unreadable(
        |source| {
            let broken = source.doc.add_object(Stream::new(
                dictionary! { "Filter" => "UnknownDecode" },
                b"\x01\x02\x03 not readable".to_vec(),
            ));
            source.catalog("Extra", broken);
        },
        "the document itself (object",
    );
}

#[test]
fn several_files_are_reported_one_by_one() {
    let dir = tempfile::tempdir().unwrap();
    let file = |name: &str, build: &dyn Fn(&mut Source), content: &str| {
        let mut source = Source::new(&[content.to_owned()]);
        build(&mut source);
        let path = dir.path().join(name);
        std::fs::rename(source.save(dir.path()), &path).unwrap();
        path
    };
    let good = file("good.pdf", &|_| (), SEEN);
    let plain = file("plain.pdf", &|_| (), PLAIN);
    let broken = file(
        "broken.pdf",
        &|source| {
            let data = Stream::new(
                dictionary! { "Filter" => "UnknownDecode" },
                b"\x01\x02 not readable".to_vec(),
            );
            let data = source.doc.add_object(data);
            source.catalog("Extra", data);
        },
        SEEN,
    );
    let last = file("last.pdf", &|_| (), SEEN);
    let out = dir.path().join("out");
    let run = |inputs: &[&PathBuf]| {
        let output = Command::new(env!("CARGO_BIN_EXE_kimoyo"))
            .args(["--json", "pdf-redact"])
            .args(inputs)
            .args(["--terms", NAME, "--dpi", "72", "--output"])
            .arg(format!("{}/", out.display()))
            .stdin(Stdio::null())
            .output()
            .unwrap();
        let value: Value = serde_json::from_slice(&output.stdout).unwrap();
        (output.status.code(), value)
    };
    let (code, value) = run(&[&good, &plain, &broken, &last]);
    assert_eq!(code, Some(1), "{value}");
    let states: Vec<&str> = value["results"]
        .as_array()
        .unwrap()
        .iter()
        .map(|result| result["status"].as_str().unwrap())
        .collect();
    assert_eq!(
        states,
        ["redacted", "nothing_matched", "left_behind", "redacted"]
    );
    let error = value["error"].as_str().unwrap();
    assert!(error.contains("2 of 4 files were not redacted"), "{error}");
    assert!(error.contains("nothing matched") && error.contains("left behind"));
    for (name, written) in [
        ("good", true),
        ("plain", false),
        ("broken", false),
        ("last", true),
    ] {
        let path = out.join(format!("{name}-redacted.pdf"));
        assert_eq!(path.exists(), written, "{name}");
    }
    let (code, value) = run(&[&good, &last]);
    assert_eq!(code, Some(0), "{value}");
    assert_eq!(value["count"], 2);
    assert_eq!(value["verified"], true, "{value}");
    let dots = image::GrayImage::from_raw(2, 2, vec![0, 255, 255, 0]).unwrap();
    let drawn = dir.path().join("drawn.pdf");
    let contents = [SEEN.to_owned() + DRAW_PICTURE];
    std::fs::rename(with_picture(dir.path(), &contents, &dots), &drawn).unwrap();
    std::fs::remove_dir_all(&out).unwrap();
    let (code, value) = run(&[&good, &drawn]);
    assert_eq!(code, Some(0), "{value}");
    assert_eq!(value["verified"], false, "{value}");
    assert_eq!(value["results"][0]["status"], "redacted", "{value}");
    assert_eq!(value["results"][1]["status"], "unverified", "{value}");
}

fn on_screen(rotation: i64, crop: [f64; 4], x: f64, y: f64) -> (f64, f64) {
    let [left, bottom, right, top] = crop;
    match rotation {
        90 => (y - bottom, x - left),
        180 => (right - x, y - bottom),
        270 => (top - y, right - x),
        _ => (x - left, top - y),
    }
}

#[test]
fn covers_the_right_words_on_turned_and_cropped_pages() {
    let area = |rotation: i64, crop: [f64; 4]| {
        let (a, b) = (
            on_screen(rotation, crop, 99.0, 596.0),
            on_screen(rotation, crop, 180.0, 611.0),
        );
        json!([{
            "page": 1,
            "x": a.0.min(b.0),
            "y": a.1.min(b.1),
            "width": (a.0 - b.0).abs(),
            "height": (a.1 - b.1).abs(),
        }])
        .to_string()
    };
    for rotation in [0, 90, 180, 270] {
        for crop in [[0.0, 0.0, 612.0, 792.0], [40.0, 60.0, 560.0, 700.0]] {
            for mode in ["terms", "patterns", "areas"] {
                let secret = if mode == "patterns" {
                    "a@corp.test"
                } else {
                    NAME
                };
                let dir = tempfile::tempdir().unwrap();
                let content = line(100.0, 600.0, &format!("{secret} met Jones"));
                let mut source = Source::new(&[content]);
                source.page().set("Rotate", rotation);
                source.page().set(
                    "CropBox",
                    crop.iter()
                        .map(|side| Object::Real(*side))
                        .collect::<Vec<_>>(),
                );
                let input = source.save(dir.path());
                let area = area(rotation, crop);
                let choice = match mode {
                    "terms" => ["--terms", NAME],
                    "patterns" => ["--patterns", "emails"],
                    _ => ["--areas", area.as_str()],
                };
                let (value, text, out) = redact(&input, &choice);
                let place = format!("{mode} {rotation} {crop:?}");
                let value = value.unwrap_or_else(|| panic!("{place}: {text}"));
                assert_eq!(value["verified"], mode != "areas", "{place}: {value}");
                let left = stored(&out);
                assert!(!left.contains(&secret.to_ascii_lowercase()), "{place}");
                let image = picture(&out, 1);
                for index in 0..20 {
                    let x = 100.0 + 7.2 * (f64::from(index) + 0.5);
                    let (column, row) = on_screen(rotation, crop, x, 603.0);
                    assert_eq!(
                        covered(&image, column, row),
                        index < 11,
                        "{place}: letter {index}"
                    );
                }
            }
        }
    }
}

fn letters_of(name: &str) -> Vec<char> {
    let mut letters: Vec<char> = name.chars().filter(|c| *c != ' ').collect();
    letters.sort_unstable();
    letters.dedup();
    letters
}

fn font(source: &mut Source, key: &str, font: Dictionary) {
    let font = source.doc.add_object(font);
    let Ok(Object::Dictionary(resources)) = source.page().get_mut(b"Resources") else {
        panic!("no resources");
    };
    let Ok(Object::Dictionary(fonts)) = resources.get_mut(b"Font") else {
        panic!("no fonts");
    };
    fonts.set(key, font);
}

fn bitmap_letters(source: &mut Source, matrix: f32, scale: f64, inked: bool) {
    let mut drawings = Dictionary::new();
    let mut names: Vec<Object> = Vec::new();
    for c in letters_of(NAME) {
        let tall = scale * (20.0 + f64::from(u32::from(c) % 17));
        let wide = scale * 20.0;
        let drawn = if inked {
            format!("0 0 {wide} {tall} re f")
        } else {
            String::new()
        };
        let advance = scale * 26.0;
        let program = format!("{advance} 0 0 0 {wide} {tall} d1 {drawn}");
        let program = source
            .doc
            .add_object(Stream::new(Dictionary::new(), program.into_bytes()));
        drawings.set(c.to_string(), program);
        names.push(Object::Integer(i64::from(u32::from(c))));
        names.push(Object::Name(c.to_string().into_bytes()));
    }
    let widths: Vec<Object> = (32..127).map(|_| Object::Real(scale * 26.0)).collect();
    font(
        source,
        "F3",
        dictionary! {
            "Type" => "Font",
            "Subtype" => "Type3",
            "FontBBox" => vec![0.into(), 0.into(), 0.into(), 0.into()],
            "FontMatrix" => vec![matrix.into(), 0.into(), 0.into(), matrix.into(), 0.into(), 0.into()],
            "FirstChar" => 32,
            "LastChar" => 126,
            "Widths" => widths,
            "CharProcs" => drawings,
            "Encoding" => dictionary! { "Type" => "Encoding", "Differences" => names },
        },
    );
}

fn number(value: i32) -> Vec<u8> {
    let mut bytes = vec![29];
    bytes.extend(value.to_be_bytes());
    bytes
}

fn index(items: &[Vec<u8>]) -> Vec<u8> {
    let mut bytes = (items.len() as u16).to_be_bytes().to_vec();
    if items.is_empty() {
        return bytes;
    }
    bytes.push(2);
    let mut offset = 1u16;
    bytes.extend(offset.to_be_bytes());
    for item in items {
        offset += item.len() as u16;
        bytes.extend(offset.to_be_bytes());
    }
    bytes.extend(items.concat());
    bytes
}

fn block_font() -> Vec<u8> {
    let short = |value: i16| {
        let [high, low] = value.to_be_bytes();
        [28, high, low]
    };
    let letters = letters_of(NAME);
    let mut shapes = vec![vec![14]];
    let mut names = vec![0];
    for c in &letters {
        let tall = 500 + (u32::from(*c) % 7) as i16 * 40;
        let mut shape = Vec::new();
        shape.extend(short(50));
        shape.extend(short(0));
        shape.push(21);
        shape.extend(short(450));
        shape.push(6);
        shape.extend(short(tall));
        shape.push(7);
        shape.extend(short(-450));
        shape.extend([6, 14]);
        shapes.push(shape);
        let position = if c.is_ascii_uppercase() {
            u32::from(*c) - u32::from('A') + 34
        } else {
            u32::from(*c) - u32::from('a') + 66
        };
        names.extend((position as u16).to_be_bytes());
    }
    let shapes = index(&shapes);
    let top = |charset: usize, drawings: usize, private: usize| {
        let scale = [30, 0x0a, 0x00, 0x4f];
        let mut dict = Vec::new();
        dict.extend(scale);
        dict.extend([139, 139]);
        dict.extend(scale);
        dict.extend([139, 139, 12, 7]);
        dict.extend(number(charset as i32));
        dict.push(15);
        dict.extend(number(drawings as i32));
        dict.push(17);
        dict.extend(number(0));
        dict.extend(number(private as i32));
        dict.push(18);
        index(&[dict])
    };
    let mut bytes = vec![1, 0, 4, 1];
    bytes.extend(index(&[b"Blocks".to_vec()]));
    let start = bytes.len() + top(0, 0, 0).len() + 4;
    let drawings = start + names.len();
    bytes.extend(top(start, drawings, drawings + shapes.len()));
    bytes.extend([0, 0, 0, 0]);
    bytes.extend(names);
    bytes.extend(shapes);
    bytes
}

fn scaled_letters(source: &mut Source) {
    let data = source.doc.add_object(Stream::new(
        dictionary! { "Subtype" => "Type1C" },
        block_font(),
    ));
    let descriptor = source.doc.add_object(dictionary! {
        "Type" => "FontDescriptor",
        "FontName" => "Blocks",
        "Flags" => 32,
        "FontBBox" => vec![0.into(), 0.into(), 1000.into(), 1000.into()],
        "ItalicAngle" => 0,
        "Ascent" => 700,
        "Descent" => 0,
        "CapHeight" => 700,
        "StemV" => 80,
        "FontFile3" => data,
    });
    let widths: Vec<Object> = (32..127).map(|_| 2400.into()).collect();
    font(
        source,
        "F4",
        dictionary! {
            "Type" => "Font",
            "Subtype" => "Type1",
            "BaseFont" => "Blocks",
            "FirstChar" => 32,
            "LastChar" => 126,
            "Widths" => widths,
            "FontDescriptor" => descriptor,
            "Encoding" => "WinAnsiEncoding",
        },
    );
}

fn table(font: &[u8], tag: &[u8]) -> usize {
    let count = usize::from(u16::from_be_bytes([font[4], font[5]]));
    let record = (0..count)
        .map(|at| 12 + at * 16)
        .find(|at| &font[*at..at + 4] == tag)
        .unwrap();
    u32::from_be_bytes(font[record + 8..record + 12].try_into().unwrap()) as usize
}

fn named_letters(source: &mut Source, encoding: &str, width: i64, taller: u16, heights: [i16; 2]) {
    let mut data = include_bytes!("../assets/fonts/Geist-Regular.ttf").to_vec();
    let unit = table(&data, b"head") + 18;
    let size = u16::from_be_bytes([data[unit], data[unit + 1]]) / taller;
    data[unit..unit + 2].copy_from_slice(&size.to_be_bytes());
    let line = table(&data, b"hhea") + 4;
    data[line..line + 2].copy_from_slice(&heights[0].to_be_bytes());
    data[line + 2..line + 4].copy_from_slice(&heights[1].to_be_bytes());
    let doc = &mut source.doc;
    let data = doc.add_object(Stream::new(Dictionary::new(), data));
    let descriptor = doc.add_object(dictionary! {
        "Type" => "FontDescriptor",
        "FontName" => "Named",
        "Flags" => 4,
        "FontBBox" => vec![0.into(), 0.into(), 0.into(), 0.into()],
        "ItalicAngle" => 0,
        "Ascent" => i64::from(heights[0]),
        "Descent" => i64::from(heights[1]),
        "CapHeight" => 0,
        "StemV" => 80,
        "FontFile2" => data,
    });
    let descendant = doc.add_object(dictionary! {
        "Type" => "Font",
        "Subtype" => "CIDFontType2",
        "BaseFont" => "Named",
        "FontDescriptor" => descriptor,
        "CIDToGIDMap" => "Identity",
        "CIDSystemInfo" => dictionary! {
            "Registry" => Object::string_literal("Adobe"),
            "Ordering" => Object::string_literal("Identity"),
            "Supplement" => 0,
        },
        "DW" => width,
    });
    let map = NAME
        .chars()
        .enumerate()
        .fold(String::new(), |all, (at, c)| {
            format!("{all}<{:04X}> <{:04X}> ", 36 + at, u32::from(c))
        });
    let map = format!(
        "/CIDInit /ProcSet findresource begin 12 dict begin begincmap /CMapName /X def /CMapType 2 def 1 begincodespacerange <0000> <FFFF> endcodespacerange {} beginbfchar {map}endbfchar endcmap end end",
        NAME.len()
    );
    let map = doc.add_object(Stream::new(Dictionary::new(), map.into_bytes()));
    font(
        source,
        "F9",
        dictionary! {
            "Type" => "Font",
            "Subtype" => "Type0",
            "BaseFont" => "Named",
            "Encoding" => encoding,
            "DescendantFonts" => vec![Object::Reference(descendant)],
            "ToUnicode" => map,
        },
    );
}

fn stays_hidden(place: &str, secret: &str, build: impl Fn(&mut Source)) {
    term_stays_hidden(place, NAME, secret, build);
}

fn term_stays_hidden(
    place: &str,
    term: &str,
    secret: &str,
    build: impl Fn(&mut Source),
) -> (Value, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let pictures: Vec<(image::GrayImage, PathBuf)> = [secret, ""]
        .into_iter()
        .enumerate()
        .map(|(at, word)| {
            let mut source = Source::new(&[format!("q {word} Q {PLAIN}")]);
            build(&mut source);
            let path = source.save(dir.path());
            let kept = dir.path().join(format!("kept-{at}.pdf"));
            std::fs::rename(path, &kept).unwrap();
            (picture_at(&kept, 1, 100), kept)
        })
        .collect();
    let [(with, input), (without, _)] = &pictures[..] else {
        panic!("{place}");
    };
    let (value, text, out) = redact(input, &["--terms", term]);
    let value = value.unwrap_or_else(|| panic!("{place}: {text}"));
    passes(place, &value);
    let after = picture_at(&out, 1, 100);
    assert_eq!(with.dimensions(), after.dimensions(), "{place}");
    let differs = |a: &image::GrayImage, b: &image::GrayImage, x, y| {
        a.get_pixel(x, y).0[0].abs_diff(b.get_pixel(x, y).0[0]) > 40
    };
    let (width, height) = with.dimensions();
    let (mut drawn, mut bare, mut lost, mut plain) = (0, 0, 0, 0);
    for y in 1..height - 1 {
        for x in 1..width - 1 {
            if differs(with, without, x, y) {
                drawn += 1;
                bare += usize::from(
                    (x - 1..=x + 1)
                        .any(|x| (y - 1..=y + 1).any(|y| after.get_pixel(x, y).0[0] > 40)),
                );
            } else if without.get_pixel(x, y).0[0] < 100 {
                plain += 1;
                lost += usize::from(differs(without, &after, x, y));
            }
        }
    }
    assert!(drawn > 100, "{place}: only {drawn} pixels were drawn");
    assert_eq!(bare, 0, "{place}: {bare} of {drawn} pixels still show");
    assert!(
        plain > 50 && lost * 10 < plain,
        "{place}: {lost} of {plain} lost"
    );
    (value, dir)
}

#[test]
fn boxes_cover_the_drawn_letters_of_any_font() {
    let named = |size: f64| {
        let codes = codes(NAME.len());
        format!("BT /F9 {size} Tf 100 500 Td <{codes}> Tj ET")
    };
    stays_hidden(
        "bitmap letters in their own scale",
        "BT /F3 0.24 Tf 100 600 Td (Agent) Tj 40 0 Td (Smith) Tj ET",
        |source| bitmap_letters(source, 1.0, 1.0, true),
    );
    stays_hidden(
        "bitmap letters at an ordinary size",
        "BT /F3 12 Tf 100 600 Td (Agent) Tj 40 0 Td (Smith) Tj ET",
        |source| bitmap_letters(source, 0.02, 1.0, true),
    );
    stays_hidden(
        "a font with its own matrix",
        "BT /F4 12 Tf 60 500 Td (Agent) Tj 160 0 Td (Smith) Tj ET",
        scaled_letters,
    );
    let heights = [900, -200];
    stays_hidden("letters taller than their line", &named(12.0), |source| {
        named_letters(source, "Identity-H", 2400, 4, heights);
    });
    stays_hidden("tall letters with short widths", &named(12.0), |source| {
        named_letters(source, "Identity-H", 700, 4, heights);
    });
    for heights in [[0, 0], [-300, 300], [100, -10]] {
        stays_hidden(
            &format!("line height {heights:?}"),
            &named(24.0),
            |source| {
                named_letters(source, "Identity-H", 700, 1, heights);
            },
        );
    }
    for width in [200, 300, 1000] {
        stays_hidden(&format!("letter width {width}"), &named(24.0), |source| {
            named_letters(source, "Identity-H", width, 1, heights);
        });
    }
    stays_hidden("vertical writing", &named(18.0), |source| {
        named_letters(source, "Identity-V", 700, 1, heights);
    });
}

#[test]
fn boxes_cover_the_drawn_letters_however_they_are_placed() {
    let cases = [
        (
            "raised",
            "BT /F1 12 Tf 30 Ts 100 500 Td (Agent Smith) Tj ET",
        ),
        (
            "lowered",
            "BT /F1 12 Tf -30 Ts 100 500 Td (Agent Smith) Tj ET",
        ),
        ("wide", "BT /F1 12 Tf 300 Tz 100 500 Td (Agent Smith) Tj ET"),
        (
            "narrow",
            "BT /F1 24 Tf 30 Tz 100 500 Td (Agent Smith) Tj ET",
        ),
        (
            "tiny size",
            "BT /F1 0.01 Tf 1200 0 0 1200 100 500 Tm (Agent Smith) Tj ET",
        ),
        (
            "huge size",
            "BT /F1 1200 Tf 0.01 0 0 0.01 100 500 Tm (Agent Smith) Tj ET",
        ),
        (
            "mirrored",
            "BT /F1 12 Tf -1 0 0 1 300 500 Tm (Agent Smith) Tj ET",
        ),
        (
            "upside down",
            "BT /F1 12 Tf 1 0 0 -1 100 500 Tm (Agent Smith) Tj ET",
        ),
        (
            "negative size",
            "BT /F1 -12 Tf 300 500 Td (Agent Smith) Tj ET",
        ),
        (
            "negative scaling",
            "BT /F1 12 Tf -100 Tz 300 500 Td (Agent Smith) Tj ET",
        ),
        (
            "turned",
            "BT /F1 18 Tf 0.954 0.299 -0.299 0.954 100 400 Tm (Agent Smith) Tj ET",
        ),
        (
            "skewed",
            "BT /F1 18 Tf 1 0 1.2 1 100 500 Tm (Agent Smith) Tj ET",
        ),
        (
            "skewed upwards",
            "BT /F1 18 Tf 1 0.7 0 1 100 400 Tm (Agent Smith) Tj ET",
        ),
        (
            "stretched up",
            "BT /F1 12 Tf 1 0 0 5 100 500 Tm (Agent Smith) Tj ET",
        ),
        (
            "outlined",
            "BT /F1 24 Tf 1 Tr 6 w 100 500 Td (Agent Smith) Tj ET",
        ),
        ("in a scaled drawing", "q 3 0 0 2 100 500 cm /X1 Do Q"),
    ];
    for (place, secret) in cases {
        stays_hidden(place, secret, |source| {
            let drawing = source.drawing(NAME);
            let Ok(Object::Stream(stream)) = source.doc.get_object_mut(drawing) else {
                panic!("no drawing");
            };
            stream.dict.set(
                "Matrix",
                vec![
                    0.5.into(),
                    0.into(),
                    0.into(),
                    1.5.into(),
                    10.into(),
                    5.into(),
                ],
            );
            if secret.contains("/X1") {
                source.resource("XObject", dictionary! { "X1" => drawing });
            } else {
                source.doc.objects.remove(&drawing);
            }
        });
    }
    for unit in [1.0, 2.5] {
        for rotation in [0, 90] {
            stays_hidden(
                &format!("unit {unit}, turned {rotation}"),
                "BT /F1 12 Tf 100 600 Td (Agent Smith) Tj ET",
                |source| {
                    let page = source.page();
                    page.set("UserUnit", Object::Real(unit));
                    page.set("Rotate", rotation);
                    page.set(
                        "CropBox",
                        vec![40.into(), 60.into(), 560.into(), 740.into()],
                    );
                },
            );
        }
    }
}

#[test]
fn finds_words_in_fonts_that_are_not_embedded() {
    let words = |scaling: u32| format!("BT /F5 18 Tf {scaling} Tz 60 500 Td (Agent Smith) Tj ET");
    for name in ["SimSun", "Unknown", "Arial"] {
        for width in [300, 458, 800, 1000] {
            for scaling in [70, 100, 121] {
                stays_hidden(
                    &format!("{name} {width} {scaling}"),
                    &words(scaling),
                    |source| {
                        let descriptor = source.doc.add_object(dictionary! {
                            "Type" => "FontDescriptor",
                            "FontName" => name,
                            "Flags" => 32,
                            "FontBBox" => vec![0.into(), (-200).into(), 1000.into(), 900.into()],
                            "ItalicAngle" => 0,
                            "Ascent" => 800,
                            "Descent" => -200,
                            "CapHeight" => 700,
                            "StemV" => 80,
                        });
                        let widths: Vec<Object> = (32..127).map(|_| width.into()).collect();
                        font(
                            source,
                            "F5",
                            dictionary! {
                                "Type" => "Font",
                                "Subtype" => "TrueType",
                                "BaseFont" => name,
                                "Encoding" => "WinAnsiEncoding",
                                "FirstChar" => 32,
                                "LastChar" => 126,
                                "Widths" => widths,
                                "FontDescriptor" => descriptor,
                            },
                        );
                    },
                );
            }
        }
    }
}

fn glyph(text: &str) -> (String, i64) {
    let (name, width) = match text {
        "\u{fb00}" | "ff" => ("ff", 600),
        "\u{fb01}" | "fi" => ("fi", 556),
        "\u{fb02}" | "fl" => ("fl", 556),
        "\u{fb03}" | "ffi" => ("ffi", 800),
        "\u{fb04}" | "ffl" => ("ffl", 800),
        "\u{e9}" | "e\u{301}" => ("eacute", 444),
        "\u{fc}" | "u\u{308}" => ("udieresis", 500),
        "\u{301}" | "\u{b4}" => ("acute", 0),
        "\u{308}" | "\u{a8}" => ("dieresis", 0),
        "\u{2c7}" => ("caron", 0),
        "\u{131}" => ("dotlessi", 278),
        " " | "\u{a0}" | "\u{202f}" | "\u{3000}" => ("space", 250),
        "'" => ("quotesingle", 180),
        "`" => ("grave", 333),
        "\u{2018}" => ("quoteleft", 333),
        "\u{2019}" | "\u{2bc}" | "\u{2032}" => ("quoteright", 333),
        "\u{2013}" => ("endash", 500),
        "\u{2014}" => ("emdash", 1000),
        "\u{2212}" => ("minus", 564),
        "-" | "\u{ad}" | "\u{2010}" | "\u{2011}" | "\u{2012}" => ("hyphen", 333),
        _ => {
            let c = text.chars().next().unwrap();
            let c = char::from_u32(u32::from(c).wrapping_sub(0xfee0))
                .filter(char::is_ascii_graphic)
                .unwrap_or(c);
            let digits = [
                "zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine",
            ];
            return match c {
                '-' => ("hyphen".to_owned(), 333),
                c if c.is_ascii_digit() => {
                    (digits[c.to_digit(10).unwrap() as usize].to_owned(), 500)
                }
                c => (c.to_string(), 600),
            };
        }
    };
    (name.to_owned(), width)
}

fn letters(text: &str) -> Vec<String> {
    text.chars().map(String::from).collect()
}

fn spelled_differently(term: &str, usual: &str, page: &[String]) {
    let usual = letters(usual);
    let mut units: Vec<&String> = page.iter().chain(&usual).collect();
    units.sort();
    units.dedup();
    let show = |y: u32, line: &[String]| {
        let codes = line.iter().fold(String::new(), |all, unit| {
            format!("{all}{:02X}", units.binary_search(&unit).unwrap() + 1)
        });
        format!("BT /F5 14 Tf 60 {y} Td <{codes}> Tj ET ")
    };
    let secret = show(500, page) + &show(400, &usual);
    let map = units
        .iter()
        .enumerate()
        .fold(String::new(), |all, (at, unit)| {
            let text = unit
                .encode_utf16()
                .fold(String::new(), |all, code| format!("{all}{code:04X}"));
            format!("{all}<{:02X}> <{text}> ", at + 1)
        });
    let map = format!(
        "/CIDInit /ProcSet findresource begin 12 dict begin begincmap /CMapName /X def /CMapType 2 def 1 begincodespacerange <00> <FF> endcodespacerange {} beginbfchar {map}endbfchar endcmap end end",
        units.len()
    );
    let mut differences: Vec<Object> = vec![1.into()];
    differences.extend(
        units
            .iter()
            .map(|unit| Object::from(glyph(unit).0.as_str())),
    );
    let widths: Vec<Object> = units.iter().map(|unit| glyph(unit).1.into()).collect();
    let place = page
        .concat()
        .escape_unicode()
        .to_string()
        .replace(['\\', '{', '}'], "");
    let (value, out) = term_stays_hidden(&place, term, &secret, |source| {
        let map = source
            .doc
            .add_object(Stream::new(Dictionary::new(), map.clone().into_bytes()));
        font(
            source,
            "F5",
            dictionary! {
                "Type" => "Font",
                "Subtype" => "Type1",
                "BaseFont" => "Times-Roman",
                "FirstChar" => 1,
                "LastChar" => units.len() as i64,
                "Widths" => widths.clone(),
                "Encoding" => dictionary! {
                    "Type" => "Encoding",
                    "Differences" => differences.clone(),
                },
                "ToUnicode" => map,
            },
        );
    });
    assert_eq!(value["matches"], 2, "{term}: {page:?}: {value}");
    let left = Command::new(env!("CARGO_BIN_EXE_kimoyo"))
        .args([
            "--json",
            "pdf-to-text",
            out.path().join("redacted.pdf").to_str().unwrap(),
        ])
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let left: Value = serde_json::from_slice(&left.stdout).unwrap();
    assert_eq!(left["text"].as_str().unwrap().trim(), "", "{term}: {left}");
}

#[test]
fn finds_words_with_joined_letters() {
    for (usual, parts) in [
        ("Fiona", ["", "\u{fb01}", "ona"]),
        ("Fletcher", ["", "\u{fb02}", "etcher"]),
        ("Griffin", ["Gri", "\u{fb00}", "in"]),
        ("Griffin", ["Gri", "\u{fb03}", "n"]),
        ("Raffles", ["Ra", "\u{fb04}", "es"]),
        ("Wolff", ["Wol", "\u{fb00}", ""]),
        ("Sacrafi", ["Sacra", "\u{fb01}", ""]),
    ] {
        let [before, joined, after] = parts;
        let plain = match joined {
            "\u{fb00}" => "ff",
            "\u{fb01}" => "fi",
            "\u{fb02}" => "fl",
            "\u{fb03}" => "ffi",
            _ => "ffl",
        };
        let page = |middle: &str| {
            let mut page = letters(before);
            page.push(middle.to_owned());
            page.extend(letters(after));
            page
        };
        for term in [usual, &parts.concat()] {
            for middle in [joined, plain] {
                spelled_differently(term, usual, &page(middle));
            }
        }
    }
}

#[test]
fn finds_words_with_other_accents_marks_and_dashes() {
    let split = |parts: &[&str]| {
        parts
            .iter()
            .map(|part| (*part).to_owned())
            .collect::<Vec<_>>()
    };
    let mut failed = Vec::new();
    let mut check = |term: &str, usual: &str, page: &[String]| {
        if std::panic::catch_unwind(|| spelled_differently(term, usual, page)).is_err() {
            failed.push(format!("{term} in {}", page.concat()));
        }
    };
    for (usual, page) in [
        ("Jos\u{e9}", split(&["J", "o", "s", "e\u{301}"])),
        ("Jos\u{e9}", split(&["J", "o", "s", "e", "\u{301}"])),
        ("Jos\u{e9}", split(&["J", "o", "s", "\u{b4}", "e"])),
        ("M\u{fc}ller", split(&["M", "u\u{308}", "l", "l", "e", "r"])),
        (
            "M\u{fc}ller",
            split(&["M", "\u{a8}", "u", "l", "l", "e", "r"]),
        ),
        (
            "Garcia",
            split(&["G", "a", "r", "c", "\u{b4}", "\u{131}", "a"]),
        ),
        ("Capek", split(&["\u{2c7}", "C", "a", "p", "e", "k"])),
        ("Agent Smith", letters("Agent\u{a0}Smith")),
        ("Agent Smith", letters("Agent\u{202f}Smith")),
        (
            "Smith 42",
            letters("\u{ff33}\u{ff4d}\u{ff49}\u{ff54}\u{ff48}\u{3000}\u{ff14}\u{ff12}"),
        ),
        ("Smithson", letters("Smith\u{ad}son")),
        ("O'Brien", letters("O\u{2019}Brien")),
        ("O'Brien", letters("O\u{2018}Brien")),
        ("O'Brien", letters("O\u{2bc}Brien")),
        ("O'Brien", letters("O\u{2032}Brien")),
        ("O'Brien", letters("O`Brien")),
        ("555-123-4567", letters("555\u{ad}123\u{ad}4567")),
        ("555-123-4567", letters("555\u{2010}123\u{2010}4567")),
        ("555-123-4567", letters("555\u{2011}123\u{2011}4567")),
        ("555-123-4567", letters("555\u{2012}123\u{2012}4567")),
        ("555-123-4567", letters("555\u{2013}123\u{2013}4567")),
        ("555-123-4567", letters("555\u{2014}123\u{2014}4567")),
        ("555-123-4567", letters("555\u{2212}123\u{2212}4567")),
        ("555-123-4567", letters("555\u{ff0d}123\u{ff0d}4567")),
    ] {
        check(usual, usual, &page);
        let other = page.concat();
        if !other.contains(['\u{ad}', '\u{b4}', '\u{a8}']) {
            check(&other, usual, &page);
        }
    }
    assert!(failed.is_empty(), "{failed:?}");
}

#[test]
fn marks_that_may_be_an_apostrophe_are_never_verified() {
    let dir = tempfile::tempdir().unwrap();
    let content = line(100.0, 600.0, "O'Brien") + &line(100.0, 500.0, "O\\264Brien");
    let input = Source::new(&[content]).save(dir.path());
    let (value, text, _) = redact(&input, &["--terms", "O'Brien"]);
    assert!(value.is_none(), "{text}");
    assert!(
        text.contains("look at page 1: it has the letters of term 1"),
        "{text}"
    );
}

#[test]
fn expressions_match_accents_quotes_and_dashes() {
    let dir = tempfile::tempdir().unwrap();
    for (expression, shown) in [
        ("Jos\u{e9}", "Jos\\351"),
        ("[A-Z\u{c0}-\u{dd}][a-z\u{e0}-\u{ff}]+ller", "M\\374ller"),
        ("O\u{2019}Brien", "O'Brien"),
        ("O'Brien", "O\\222Brien"),
        ("\\d{3}-\\d{4}", "555\\2264567"),
    ] {
        let input = Source::new(&[line(100.0, 600.0, shown)]).save(dir.path());
        let (value, text, out) = redact(&input, &["--regex", "--terms", expression]);
        let value = value.unwrap_or_else(|| panic!("{expression}: {text}"));
        assert_eq!(value["matches"], 1, "{expression}: {value}");
        assert_eq!(value["verified"], true, "{expression}: {value}");
        std::fs::remove_file(out).unwrap();
    }
}

#[test]
fn finds_words_in_the_standard_fonts() {
    let ordinary = "BT /F5 14 Tf 60 500 Td (Agent Smith) Tj ET";
    for name in [
        "Helvetica",
        "Helvetica-Bold",
        "Helvetica-Oblique",
        "Helvetica-BoldOblique",
        "Times-Roman",
        "Times-Bold",
        "Times-Italic",
        "Times-BoldItalic",
        "Courier",
        "Courier-Bold",
        "Courier-Oblique",
        "Courier-BoldOblique",
        "Symbol",
        "ZapfDingbats",
    ] {
        let (term, secret) = match name {
            "Symbol" => (
                "\u{391}\u{3b3}\u{3b5}\u{3bd}\u{3c4}",
                "BT /F5 14 Tf 60 500 Td (Agent) Tj ET",
            ),
            "ZapfDingbats" => (
                "\u{2741}\u{2742}\u{2743}\u{2744}\u{2745}",
                "BT /F5 14 Tf 60 500 Td (abcde) Tj ET",
            ),
            _ => (NAME, ordinary),
        };
        term_stays_hidden(name, term, secret, |source| {
            font(
                source,
                "F5",
                dictionary! { "Type" => "Font", "Subtype" => "Type1", "BaseFont" => name },
            );
        });
    }
}

#[test]
fn letters_with_uneven_gaps_are_never_verified() {
    let uneven = "BT /F1 12 Tf 100 400 Td [(A) -900 (gen) -700 (t) -1200 (Smi) -350 (th)] TJ ET ";
    let raised = [("Age", 0.0), ("nt", 48.0), ("Sm", 70.0), ("ith", 95.0)]
        .iter()
        .fold(String::new(), |all, (part, x)| {
            all + &line(100.0 + x, 400.0, part)
        });
    for content in [uneven, &raised] {
        for (page, contents) in [
            (1, vec![SEEN.to_owned() + content]),
            (2, vec![SEEN.to_owned(), content.to_owned()]),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let input = Source::new(&contents).save(dir.path());
            let (value, text, _) = redact(&input, &["--terms", NAME]);
            assert!(value.is_none(), "{content}: {text}");
            assert!(
                text.contains(&format!("look at page {page}: it has the letters of")),
                "{content}: {text}"
            );
        }
    }
}

#[test]
fn areas_may_end_at_the_edge_of_a_letter() {
    let dir = tempfile::tempdir().unwrap();
    let input = Source::new(&[SEEN.to_owned()]).save(dir.path());
    for step in 0..12 {
        let height = 6.0 + f64::from(step) * 0.5;
        let area = json!([{ "page": 1, "x": 90, "y": 180, "width": 95, "height": height }]);
        let (value, text, out) = redact(&input, &["--areas", &area.to_string()]);
        let value = value.unwrap_or_else(|| panic!("{height}: {text}"));
        assert_eq!(value["pages_redacted"], json!([1]), "{value}");
        std::fs::remove_file(out).unwrap();
    }
}

#[test]
fn letters_that_draw_nothing_get_a_full_line_and_are_listed() {
    let dir = tempfile::tempdir().unwrap();
    let content = "BT /F3 12 Tf 100 600 Td (Agent) Tj 40 0 Td (Smith) Tj ET ".to_owned() + PLAIN;
    let mut source = Source::new(&[content]);
    bitmap_letters(&mut source, 0.02, 1.0, false);
    let input = source.save(dir.path());
    let (value, text, out) = redact(&input, &["--terms", NAME]);
    let value = value.unwrap_or_else(|| panic!("{text}"));
    assert_eq!(value["review_pages"], json!([1]), "{value}");
    let image = picture(&out, 1);
    for y in [598.0, 606.0, 611.0] {
        assert!(covered(&image, 120.0, 792.0 - y), "{y}");
    }
}

#[test]
fn unreadable_letters_beside_a_match_are_never_verified() {
    let dir = tempfile::tempdir().unwrap();
    let mut source = Source::new(&[SEEN.to_owned() + &hidden_word(100.0, 500.0, 0.0, 0, 11)]);
    let secret = mystery(&mut source, true, None);
    let Ok(Object::Dictionary(resources)) = source.page().get_mut(b"Resources") else {
        panic!("no resources");
    };
    let Ok(Object::Dictionary(fonts)) = resources.get_mut(b"Font") else {
        panic!("no fonts");
    };
    fonts.set("F9", secret);
    let input = source.save(dir.path());
    let (value, text, _) = redact(&input, &["--terms", NAME]);
    assert!(value.is_none(), "{text}");
    assert!(
        text.contains("page 1 has text that cannot be decoded"),
        "{text}"
    );
}
