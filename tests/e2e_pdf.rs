use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use lopdf::{Document, Object, Stream, dictionary};
use serde_json::Value;

fn run(args: &[&str]) -> (i32, String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_kimoyo"))
        .args(args)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    (
        output.status.code().unwrap_or(-1),
        String::from_utf8(output.stdout).unwrap(),
        String::from_utf8(output.stderr).unwrap(),
    )
}

fn json(args: &[&str]) -> Value {
    let mut all = vec!["--json"];
    all.extend_from_slice(args);
    let (code, out, err) = run(&all);
    assert_eq!(code, 0, "{args:?}: {err}{out}");
    serde_json::from_str(&out).unwrap()
}

fn fixture(dir: &Path, name: &str, pages: usize) -> PathBuf {
    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let font = doc.add_object(dictionary! {
        "Type" => "Font",
        "Subtype" => "Type1",
        "BaseFont" => "Helvetica",
    });
    let mut kids = Vec::new();
    for index in 1..=pages {
        let content = format!("BT /F1 30 Tf 72 700 Td (Sample page {index}) Tj ET");
        let content = doc.add_object(Stream::new(dictionary! {}, content.into_bytes()));
        let page = doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "Contents" => content,
            "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
            "Resources" => dictionary! { "Font" => dictionary! { "F1" => font } },
        });
        kids.push(Object::Reference(page));
    }
    doc.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages",
            "Kids" => kids,
            "Count" => pages as i64,
        }),
    );
    let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
    doc.trailer.set("Root", catalog);
    let path = dir.join(name);
    doc.save(&path).unwrap();
    path
}

fn pages(path: &Path) -> usize {
    Document::load(path).unwrap().get_pages().len()
}

fn s(path: &Path) -> &str {
    path.to_str().unwrap()
}

#[test]
fn merges_splits_and_counts() {
    let dir = tempfile::tempdir().unwrap();
    let a = fixture(dir.path(), "a.pdf", 3);
    let b = fixture(dir.path(), "b.pdf", 2);
    let merged = dir.path().join("merged.pdf");
    let value = json(&["pdf-merge", s(&a), s(&b), "--output", s(&merged)]);
    assert_eq!(value["pages"], 5);
    assert_eq!(value["files"][0]["path"], s(&merged));
    assert_eq!(pages(&merged), 5);
    let counted = json(&["pdf-page-count", s(&a), s(&merged)]);
    assert_eq!(counted["total"], 8);
    let parts = dir.path().join("parts");
    let value = json(&[
        "pdf-split",
        s(&merged),
        "--mode",
        "each",
        "--output",
        s(&parts),
    ]);
    assert_eq!(value["files"].as_array().unwrap().len(), 5);
    let value = json(&[
        "pdf-extract-odd",
        s(&merged),
        "--output",
        s(&dir.path().join("odd.pdf")),
    ]);
    assert_eq!(value["pages"], 3);
}

#[test]
fn invalid_arguments_exit_with_two() {
    let dir = tempfile::tempdir().unwrap();
    let a = fixture(dir.path(), "a.pdf", 2);
    let (code, _, err) = run(&["pdf-extract", s(&a), "--pages", "5"]);
    assert_eq!(code, 2);
    assert!(err.contains("out of range"), "{err}");
    let (code, _, _) = run(&["pdf-rotate", s(&a), "--angle", "45"]);
    assert_eq!(code, 2);
    let (code, out, _) = run(&["--json", "pdf-reorder", s(&a), "--order", "2"]);
    assert_eq!(code, 2);
    let value: Value = serde_json::from_str(&out).unwrap();
    assert!(value["error"].as_str().unwrap().contains("missing: 1"));
    let (code, _, err) = run(&["pdf-to-image", s(&a), "--dpi", "5000"]);
    assert_eq!(code, 2, "{err}");
}

#[test]
fn unreadable_inputs_exit_with_three() {
    let dir = tempfile::tempdir().unwrap();
    let text = dir.path().join("note.txt");
    std::fs::write(&text, "not a pdf").unwrap();
    let (code, _, err) = run(&["pdf-info", s(&text)]);
    assert_eq!(code, 3, "{err}");
    assert!(err.contains("not a PDF"), "{err}");
    let broken = dir.path().join("broken.pdf");
    std::fs::write(&broken, "%PDF-1.7\nthis is not a real document").unwrap();
    let (code, _, err) = run(&["pdf-info", s(&broken)]);
    assert_eq!(code, 3, "{err}");
}

#[test]
fn info_has_a_stable_shape() {
    let dir = tempfile::tempdir().unwrap();
    let a = fixture(dir.path(), "a.pdf", 2);
    let titled = dir.path().join("titled.pdf");
    json(&[
        "pdf-metadata",
        s(&a),
        "--title",
        "Quarterly report",
        "--author",
        "Ada",
        "--output",
        s(&titled),
    ]);
    let info = json(&["pdf-info", s(&titled)]);
    assert_eq!(info["pages"], 2);
    assert_eq!(info["encrypted"], false);
    assert_eq!(info["metadata"]["title"], "Quarterly report");
    assert_eq!(info["page_size"]["paper"], "Letter");
    let clean = dir.path().join("clean.pdf");
    json(&["pdf-remove-metadata", s(&titled), "--output", s(&clean)]);
    let info = json(&["pdf-info", s(&clean)]);
    assert_eq!(info["metadata"], serde_json::json!({}));
}

#[test]
fn text_round_trips_and_renders() {
    let dir = tempfile::tempdir().unwrap();
    let pdf = dir.path().join("notes.pdf");
    json(&[
        "text-to-pdf",
        "Hello from Kimoyo\nSecond line, with café",
        "--output",
        s(&pdf),
    ]);
    let (code, out, err) = run(&["pdf-to-text", s(&pdf)]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(out.trim(), "Hello from Kimoyo\nSecond line, with café");
    let png = dir.path().join("page.png");
    let value = json(&["pdf-to-png", s(&pdf), "--dpi", "72", "--output", s(&png)]);
    assert_eq!(value["images"][0]["width"], 595);
    assert_eq!(value["images"][0]["height"], 842);
    let image = image::open(&png).unwrap();
    assert_eq!((image.width(), image.height()), (595, 842));
}

#[test]
fn invoices_validate_and_render() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("invoice.pdf");
    let value = json(&[
        "invoice-generator",
        "--seller",
        r#"{"name": "Northwind Studio", "address": "12 Harbor Road\nPortland", "email": "billing@northwind.test"}"#,
        "--client",
        r#"{"name": "Contoso Ltd", "address": ["400 Market St", "Springfield"]}"#,
        "--items",
        r#"[{"description": "Design sprint", "quantity": 2, "unit_price": 1250}, {"description": "Hosting", "unit_price": 49.5}]"#,
        "--tax-rate",
        "10",
        "--number",
        "INV-0042",
        "--date",
        "2026-03-01",
        "--due-days",
        "30",
        "--output",
        s(&out),
    ]);
    assert_eq!(value["total"], 2804.45);
    assert_eq!(value["total_formatted"], "$2,804.45");
    assert_eq!(pages(&out), 1);
    let (code, text, _) = run(&["pdf-to-text", s(&out)]);
    assert_eq!(code, 0);
    assert!(
        text.contains("INVOICE") && text.contains("INV-0042") && text.contains("31 Mar 2026"),
        "{text}"
    );
    let (code, _, err) = run(&[
        "invoice-generator",
        "--seller",
        r#"{"name": "A"}"#,
        "--client",
        r#"{"name": "B"}"#,
        "--items",
        r#"[{"description": "X", "price": 3}]"#,
    ]);
    assert_eq!(code, 2);
    assert!(err.contains("unknown field `price`"), "{err}");
}

#[test]
fn protects_and_unlocks() {
    let dir = tempfile::tempdir().unwrap();
    let a = fixture(dir.path(), "a.pdf", 2);
    let locked = dir.path().join("locked.pdf");
    let value = json(&[
        "pdf-protect",
        s(&a),
        "--user-password",
        "s3cret",
        "--no-copy",
        "--output",
        s(&locked),
    ]);
    assert_eq!(value["needs_password_to_open"], true);
    let (code, _, err) = run(&["pdf-to-text", s(&locked)]);
    assert_eq!(code, 2, "{err}");
    let info = json(&["pdf-info", s(&locked), "--password", "s3cret"]);
    assert_eq!(info["encrypted"], true);
    assert_eq!(info["permissions"]["copy"], false);
    let open = dir.path().join("open.pdf");
    json(&[
        "pdf-unlock",
        s(&locked),
        "--password",
        "s3cret",
        "--output",
        s(&open),
    ]);
    let info = json(&["pdf-info", s(&open)]);
    assert_eq!(info["encrypted"], false);
    assert_eq!(info["pages"], 2);
    let (code, _, err) = run(&["pdf-unlock", s(&locked), "--password", "wrong"]);
    assert_eq!(code, 2);
    assert!(err.contains("password is wrong"), "{err}");
}

#[test]
fn searches_and_converts_to_markdown() {
    let dir = tempfile::tempdir().unwrap();
    let a = fixture(dir.path(), "a.pdf", 4);
    let value = json(&["pdf-search", s(&a), "--query", "sample page 3"]);
    assert_eq!(value["matches"], 1);
    assert_eq!(value["pages"], serde_json::json!([3]));
    let value = json(&["pdf-search", s(&a), "--query", "page [13]$", "--regex"]);
    assert_eq!(value["pages"], serde_json::json!([1, 3]));
    let (code, _, err) = run(&["pdf-search", s(&a), "--query", "[", "--regex"]);
    assert_eq!(code, 2, "{err}");
    let markdown = dir.path().join("a.md");
    json(&[
        "pdf-to-markdown",
        s(&a),
        "--pages",
        "2-3",
        "-o",
        s(&markdown),
    ]);
    let text = std::fs::read_to_string(&markdown).unwrap();
    assert!(
        text.contains("Sample page 2")
            && text.contains("Sample page 3")
            && !text.contains("page 4"),
        "{text}"
    );
}

#[test]
fn html_to_pdf_keeps_links_and_bookmarks() {
    let dir = tempfile::tempdir().unwrap();
    let html = dir.path().join("page.html");
    std::fs::write(
        &html,
        "<html><head><title>Docs</title></head><body><h1>Intro</h1><p>Read <a href=\"https://example.com/docs\">the docs</a>.</p><h2>Install</h2><p>Run it.</p></body></html>",
    )
    .unwrap();
    let pdf = dir.path().join("page.pdf");
    let value = json(&["html-to-pdf", "--text-file", s(&html), "-o", s(&pdf)]);
    assert_eq!(value["pages"], 1);
    let links = json(&["pdf-links", s(&pdf)]);
    assert_eq!(
        links["urls"],
        serde_json::json!(["https://example.com/docs"])
    );
    let marks = json(&["pdf-bookmarks", s(&pdf)]);
    assert_eq!(marks["count"], 2);
    assert_eq!(marks["bookmarks"][1]["title"], "Install");
    assert_eq!(marks["bookmarks"][1]["level"], 2);
}

#[test]
fn fills_forms_from_the_command_line() {
    let dir = tempfile::tempdir().unwrap();
    let mut doc = Document::with_version("1.7");
    let pages_id = doc.new_object_id();
    let page_id = doc.new_object_id();
    let field = doc.add_object(dictionary! {
        "Type" => "Annot",
        "Subtype" => "Widget",
        "FT" => "Tx",
        "T" => Object::string_literal("city"),
        "Rect" => vec![72.into(), 700.into(), 300.into(), 720.into()],
        "P" => page_id,
    });
    doc.objects.insert(
        page_id,
        Object::Dictionary(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
            "Annots" => vec![Object::Reference(field)],
        }),
    );
    doc.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! { "Type" => "Pages", "Kids" => vec![Object::Reference(page_id)], "Count" => 1 }),
    );
    let catalog = doc.add_object(dictionary! {
        "Type" => "Catalog",
        "Pages" => pages_id,
        "AcroForm" => dictionary! { "Fields" => vec![Object::Reference(field)] },
    });
    doc.trailer.set("Root", catalog);
    let form = dir.path().join("form.pdf");
    doc.save(&form).unwrap();
    let listed = json(&["pdf-forms", s(&form)]);
    assert_eq!(listed["fields"][0]["name"], "city");
    let filled = dir.path().join("filled.pdf");
    let value = json(&[
        "pdf-forms",
        s(&form),
        "--values",
        r#"{"city":"Zürich"}"#,
        "-o",
        s(&filled),
    ]);
    assert_eq!(value["fields_filled"], 1);
    let again = json(&["pdf-forms", s(&filled)]);
    assert_eq!(again["fields"][0]["value"], "Zürich");
    let (code, _, err) = run(&[
        "pdf-forms",
        s(&form),
        "--values",
        r#"{"town":"x"}"#,
        "-o",
        s(&dir.path().join("town.pdf")),
    ]);
    assert_eq!(code, 2, "{err}");
    assert!(err.contains("city"), "{err}");
}

#[test]
fn truncated_pdfs_exit_cleanly() {
    let dir = tempfile::tempdir().unwrap();
    let a = fixture(dir.path(), "a.pdf", 3);
    let bytes = std::fs::read(&a).unwrap();
    let cut = dir.path().join("cut.pdf");
    std::fs::write(&cut, &bytes[..bytes.len() / 2]).unwrap();
    for tool in [
        "pdf-info",
        "pdf-to-text",
        "pdf-links",
        "pdf-bookmarks",
        "pdf-compress",
    ] {
        let (code, _, err) = run(&[tool, s(&cut)]);
        assert!(code == 0 || code == 3, "{tool} exited with {code}: {err}");
        assert!(!err.contains("panicked"), "{tool}: {err}");
    }
}

fn secret_fixture(dir: &Path) -> PathBuf {
    let mut doc = Document::with_version("1.7");
    let pages_id = doc.new_object_id();
    let font = doc.add_object(dictionary! {
        "Type" => "Font",
        "Subtype" => "Type1",
        "BaseFont" => "Helvetica",
    });
    let first = concat!(
        "BT /F1 14 Tf 72 700 Td (Account holder Jane Roe, write to jane@corp.example) Tj ET\n",
        "BT /F1 14 Tf 3 Tr 72 650 Td (Hidden copy: Jane Roe) Tj ET\n",
        "BT /F1 14 Tf 72 600 Td (Covered note about Jane Roe) Tj ET\n",
        "1 1 1 rg 60 590 400 30 re f\n",
        "BT /F1 14 Tf 0 0 0 rg 72 500 Td (Public paragraph stays readable) Tj ET",
    );
    let second = "BT /F1 14 Tf 72 700 Td (Nothing to see here) Tj ET";
    let mut kids = Vec::new();
    let mut page_refs = Vec::new();
    for content in [first, second] {
        let content = doc.add_object(Stream::new(dictionary! {}, content.as_bytes().to_vec()));
        let page = doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "Contents" => content,
            "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
            "Resources" => dictionary! { "Font" => dictionary! { "F1" => font } },
        });
        kids.push(Object::Reference(page));
        page_refs.push(page);
    }
    let note = doc.add_object(dictionary! {
        "Type" => "Annot",
        "Subtype" => "Text",
        "Rect" => vec![500.into(), 700.into(), 520.into(), 720.into()],
        "Contents" => Object::string_literal("Call Jane Roe tomorrow"),
    });
    let field = doc.add_object(dictionary! {
        "Type" => "Annot",
        "Subtype" => "Widget",
        "FT" => "Tx",
        "T" => Object::string_literal("holder"),
        "V" => Object::string_literal("Jane Roe"),
        "Rect" => vec![72.into(), 400.into(), 300.into(), 420.into()],
        "P" => page_refs[1],
    });
    let other_field = doc.add_object(dictionary! {
        "Type" => "Annot",
        "Subtype" => "Widget",
        "FT" => "Tx",
        "T" => Object::string_literal("city"),
        "V" => Object::string_literal("Springfield"),
        "Rect" => vec![72.into(), 300.into(), 300.into(), 320.into()],
        "P" => page_refs[1],
    });
    if let Ok(page) = doc.get_dictionary_mut(page_refs[1]) {
        page.set(
            "Annots",
            vec![note.into(), field.into(), other_field.into()],
        );
    }
    doc.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages",
            "Kids" => kids,
            "Count" => 2,
        }),
    );
    let attachment = doc.add_object(Stream::new(
        dictionary! { "Type" => "EmbeddedFile" },
        b"notes about Jane Roe".to_vec(),
    ));
    let spec = doc.add_object(dictionary! {
        "Type" => "Filespec",
        "F" => Object::string_literal("notes.txt"),
        "EF" => dictionary! { "F" => attachment },
    });
    let xmp = doc.add_object(Stream::new(
        dictionary! { "Type" => "Metadata", "Subtype" => "XML" },
        b"<x:xmpmeta><dc:creator>Jane Roe</dc:creator></x:xmpmeta>".to_vec(),
    ));
    let catalog = doc.add_object(dictionary! {
        "Type" => "Catalog",
        "Pages" => pages_id,
        "Metadata" => xmp,
        "AcroForm" => dictionary! { "Fields" => vec![field.into(), other_field.into()] },
        "Names" => dictionary! {
            "EmbeddedFiles" => dictionary! {
                "Names" => vec![Object::string_literal("notes.txt"), spec.into()],
            },
        },
    });
    doc.trailer.set("Root", catalog);
    let info = doc.add_object(dictionary! { "Title" => Object::string_literal("Jane Roe file") });
    doc.trailer.set("Info", info);
    let path = dir.join("secret.pdf");
    doc.save(&path).unwrap();
    path
}

fn every_byte(path: &Path) -> String {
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
    String::from_utf8_lossy(&all).to_ascii_lowercase()
}

#[test]
fn redaction_leaves_nothing_behind() {
    let dir = tempfile::tempdir().unwrap();
    let input = secret_fixture(dir.path());
    let before = json(&["pdf-to-text", s(&input)]);
    let before = before["text"].as_str().unwrap();
    assert!(before.contains("Hidden copy: Jane Roe"), "{before}");
    assert!(every_byte(&input).contains("jane roe"));
    let out = dir.path().join("redacted.pdf");
    let value = json(&[
        "pdf-redact",
        s(&input),
        "--terms",
        "Jane Roe",
        "--patterns",
        "emails",
        "--dpi",
        "96",
        "-o",
        s(&out),
    ]);
    assert_eq!(value["verified"], true, "{value}");
    assert_eq!(value["pages_redacted"], serde_json::json!([1]));
    assert_eq!(value["by_rule"]["Jane Roe"], 3);
    assert_eq!(value["by_rule"]["emails"], 1);
    assert_eq!(value["removed"]["form_fields"], 1);
    assert_eq!(value["removed"]["attachments"], 1);
    assert_eq!(value["removed"]["xmp"], true);
    assert_eq!(value["removed"]["info"], true);
    let after = json(&["pdf-to-text", s(&out)]);
    let after = after["text"].as_str().unwrap();
    assert!(!after.to_ascii_lowercase().contains("jane"), "{after}");
    assert!(after.contains("Nothing to see here"), "{after}");
    let bytes = every_byte(&out);
    for secret in ["jane", "roe file", "corp.example", "public paragraph"] {
        assert!(!bytes.contains(secret), "{secret} is still in the file");
    }
    let doc = Document::load(&out).unwrap();
    let pages = doc.get_pages();
    let second = String::from_utf8_lossy(&doc.get_page_content(pages[&2])).into_owned();
    assert!(second.contains("Tj"), "{second}");
    let catalog = doc.catalog().unwrap();
    assert!(!catalog.has(b"Names") && !catalog.has(b"Metadata"));
    assert!(doc.trailer.get(b"Info").is_err());
    let listed = json(&["pdf-annotations", s(&out)]);
    assert_eq!(listed["count"], 2, "{listed}");
    assert!(!listed.to_string().to_ascii_lowercase().contains("jane"));
    let preview = json(&[
        "pdf-redact",
        s(&input),
        "--terms",
        "Public paragraph",
        "--dry-run",
    ]);
    assert_eq!(preview["matches"], 1);
    let (code, _, err) = run(&["pdf-redact", s(&input)]);
    assert_eq!(code, 2, "{err}");
    let (code, _, err) = run(&[
        "pdf-redact",
        s(&input),
        "--areas",
        r#"[{"page":3,"x":1,"y":1,"width":5,"height":5}]"#,
    ]);
    assert_eq!(code, 2, "{err}");
    assert!(err.contains("out of range"), "{err}");
}

#[test]
fn annotations_survive_a_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let input = fixture(dir.path(), "a.pdf", 2);
    let out = dir.path().join("annotated.pdf");
    let value = json(&[
        "pdf-annotate",
        s(&input),
        "--author",
        "Reviewer",
        "--annotations",
        r##"[{"type":"highlight","text":"sample page"},{"type":"underline","page":2,"rects":[[72,80,200,30]]},{"type":"note","page":1,"x":500,"y":50,"text":"Looks good"},{"type":"freetext","page":2,"x":72,"y":300,"text":"Approved","border":"#000000"},{"type":"ink","page":1,"paths":[[[100,400],[200,450]]]},{"type":"ellipse","page":2,"x":300,"y":300,"width":100,"height":60,"fill":"#ffcc00"}]"##,
        "-o",
        s(&out),
    ]);
    assert_eq!(value["added"], 7, "{value}");
    let rotated = dir.path().join("rotated.pdf");
    json(&["pdf-rotate", s(&out), "--angle", "90", "-o", s(&rotated)]);
    let listed = json(&["pdf-annotations", s(&rotated)]);
    assert_eq!(listed["count"], 7, "{listed}");
    assert_eq!(listed["by_type"]["highlight"], 2);
    assert_eq!(listed["annotations"][0]["author"], "Reviewer");
    let doc = Document::load(&rotated).unwrap();
    let quads = doc
        .objects
        .values()
        .filter_map(|object| object.as_dict().ok())
        .filter(|dict| dict.get(b"QuadPoints").is_ok())
        .count();
    assert_eq!(quads, 3);
    let text = json(&["pdf-to-text", s(&rotated), "--pages", "2"]);
    assert!(
        text["text"].as_str().unwrap().contains("Approved"),
        "{text}"
    );
    let cleaned = dir.path().join("cleaned.pdf");
    let value = json(&[
        "pdf-remove-annotations",
        s(&rotated),
        "--kinds",
        "highlight",
        "ink",
        "-o",
        s(&cleaned),
    ]);
    assert_eq!(value["removed"], 3);
    assert_eq!(value["remaining"], 4);
    let (code, _, err) = run(&[
        "pdf-annotate",
        s(&input),
        "--annotations",
        r##"[{"type":"note","page":1,"x":5,"y":5,"text":"hi","colour":"#ff0000"}]"##,
    ]);
    assert_eq!(code, 2);
    assert!(err.contains("unknown key `colour`"), "{err}");
}

#[test]
fn edits_place_content_and_pages() {
    let dir = tempfile::tempdir().unwrap();
    let input = fixture(dir.path(), "a.pdf", 2);
    let out = dir.path().join("edited.pdf");
    let value = json(&[
        "pdf-edit",
        s(&input),
        "--operations",
        r##"[{"op":"whiteout","page":1,"x":60,"y":60,"width":400,"height":50},{"op":"text","page":"all","x":72,"y":200,"text":"Stamped by Kimoyo","font_size":18,"color":"#1f6feb"},{"op":"rect","page":2,"x":72,"y":300,"width":100,"height":40,"fill":"#eeeeee"},{"op":"blank","after":2,"size":"a4"}]"##,
        "-o",
        s(&out),
    ]);
    assert_eq!(value["operations"], 4);
    assert_eq!(pages(&out), 3);
    let text = json(&["pdf-to-text", s(&out), "--pages", "1-2"]);
    let text = text["text"].as_str().unwrap();
    assert_eq!(text.matches("Stamped by Kimoyo").count(), 2, "{text}");
    let (code, _, err) = run(&[
        "pdf-edit",
        s(&input),
        "--operations",
        r#"[{"op":"text","page":1,"x":72,"y":72,"text":"x","font_size":900}]"#,
    ]);
    assert_eq!(code, 2);
    assert!(err.contains("font_size"), "{err}");
}

#[test]
fn prints_spreadsheets() {
    let dir = tempfile::tempdir().unwrap();
    let csv = dir.path().join("fruit.csv");
    std::fs::write(&csv, "item,price\napple,1.5\n").unwrap();
    let out = dir.path().join("fruit.pdf");
    let value = json(&["spreadsheet-to-pdf", s(&csv)]);
    assert_eq!(value["pages"], 1);
    assert_eq!(value["files"][0]["path"], s(&out));
    assert_eq!(pages(&out), 1);
    let (code, text, err) = run(&["pdf-to-text", s(&out)]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(text.trim(), "item price\n\napple 1.5");
    let turned_off = dir.path().join("plain.pdf");
    json(&[
        "csv-to-pdf",
        s(&csv),
        "--header-row=false",
        "--output",
        s(&turned_off),
    ]);
    assert_eq!(pages(&turned_off), 1);
    let empty = dir.path().join("empty.csv");
    std::fs::write(&empty, ",\n").unwrap();
    let (code, _, err) = run(&["spreadsheet-to-pdf", s(&empty)]);
    assert_eq!(code, 2);
    assert!(
        err.contains("The spreadsheet has no cells to print."),
        "{err}"
    );
}
