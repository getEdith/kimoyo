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
    let out = path.with_file_name(format!("page-{page}.png"));
    let output = Command::new(env!("CARGO_BIN_EXE_kimoyo"))
        .args(["pdf-to-image", path.to_str().unwrap()])
        .args(["--pages", &page.to_string(), "--dpi", "72", "--overwrite"])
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

fn removes(contents: &[String], pages: &Value) -> PathBuf {
    let dir = tempfile::tempdir().unwrap().keep();
    let input = Source::new(contents).save(&dir);
    let (value, text, out) = redact(&input, &["--terms", NAME]);
    let value = value.unwrap_or_else(|| panic!("{text}"));
    assert_eq!(value["verified"], true, "{value}");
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
        assert_eq!(value["verified"], true, "{place}: {value}");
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
fn nothing_found_is_an_error_and_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let input = Source::new(&[SEEN.to_owned()]).save(dir.path());
    let (value, text, _) = redact(&input, &["--terms", "Moneypenny"]);
    assert!(value.is_none(), "{text}");
    assert!(text.contains("nothing was redacted"), "{text}");
    let (value, text, _) = redact(&input, &["--terms", NAME, "--terms", "Moneypenny"]);
    let value = value.unwrap_or_else(|| panic!("{text}"));
    assert_eq!(value["not_found"], json!(["Moneypenny"]));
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
        let map = format!(
            "/CIDInit /ProcSet findresource begin 12 dict begin begincmap /CMapName /X def /CMapType 2 def 1 begincodespacerange <0000> <FFFF> endcodespacerange 1 beginbfrange <0000> <00FF> [{}] endbfrange endcmap end end",
            format!("<{target}> ").repeat(256)
        );
        font.set(
            "ToUnicode",
            doc.add_object(Stream::new(Dictionary::new(), map.into_bytes())),
        );
    }
    doc.add_object(font)
}

fn codes(count: usize) -> String {
    (0..count)
        .map(|index| format!("{:04X}", 36 + index))
        .collect::<String>()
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
    for target in ["0000", "0020", "200B", "FFFD", "E123"] {
        undecodable(
            &hidden_word(100.0, 600.0, 0.0, 0, 11),
            true,
            Some(target),
            &["--terms", NAME],
        );
    }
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
                assert_eq!(value["verified"], true, "{place}: {value}");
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
