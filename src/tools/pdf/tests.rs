use std::path::{Path, PathBuf};

use lopdf::{Document, Object, Stream, dictionary};
use serde_json::{Map, Value, json};

use super::tools;
use crate::output::Output;
use crate::spec::validate;

fn run(name: &str, args: Value) -> Output {
    try_run(name, args).unwrap()
}

fn try_run(name: &str, args: Value) -> anyhow::Result<Output> {
    let tool = tools()
        .into_iter()
        .find(|tool| tool.name == name)
        .unwrap_or_else(|| panic!("no tool {name}"));
    let map: Map<String, Value> = args.as_object().cloned().unwrap();
    (tool.run)(&validate(tool.params, map)?)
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
        let content = format!("BT /F1 36 Tf 72 700 Td (Page {index}) Tj ET");
        let content_id = doc.add_object(Stream::new(dictionary! {}, content.into_bytes()));
        let page = doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "Contents" => content_id,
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
            "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
        }),
    );
    let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
    doc.trailer.set("Root", catalog);
    let info = doc.add_object(dictionary! {
        "Title" => Object::string_literal("Fixture"),
        "Author" => Object::string_literal("Tester"),
    });
    doc.trailer.set("Info", info);
    let path = dir.join(name);
    doc.save(&path).unwrap();
    path
}

fn page_texts(path: &Path) -> Vec<String> {
    let doc = Document::load(path).unwrap();
    doc.get_pages()
        .values()
        .map(|id| {
            let content = super::draw::page_content(&doc, *id);
            let text = String::from_utf8_lossy(&content).into_owned();
            text.split('(')
                .nth(1)
                .and_then(|rest| rest.split(')').next())
                .unwrap_or_default()
                .to_owned()
        })
        .collect()
}

fn s(path: &Path) -> String {
    path.display().to_string()
}

#[test]
fn merges_in_order() {
    let dir = tempfile::tempdir().unwrap();
    let a = fixture(dir.path(), "a.pdf", 2);
    let b = fixture(dir.path(), "b.pdf", 3);
    let out = dir.path().join("m.pdf");
    let result = run(
        "pdf-merge",
        json!({ "inputs": [s(&a), s(&b)], "output": s(&out) }),
    );
    assert_eq!(result.data["pages"], 5);
    assert_eq!(
        page_texts(&out),
        ["Page 1", "Page 2", "Page 1", "Page 2", "Page 3"]
    );
}

#[test]
fn splits_and_extracts() {
    let dir = tempfile::tempdir().unwrap();
    let a = fixture(dir.path(), "a.pdf", 5);
    let parts = dir.path().join("parts");
    let result = run(
        "pdf-split",
        json!({ "input": s(&a), "ranges": "1-2,3,4-", "output": s(&parts) }),
    );
    assert_eq!(result.files.len(), 3);
    assert_eq!(page_texts(&result.files[0]), ["Page 1", "Page 2"]);
    assert_eq!(page_texts(&result.files[2]), ["Page 4", "Page 5"]);
    let every = run(
        "pdf-split",
        json!({ "input": s(&a), "mode": "every", "size": 2, "output": s(&parts) }),
    );
    assert_eq!(every.files.len(), 3);
    assert_eq!(page_texts(&every.files[2]), ["Page 5"]);
    let out = dir.path().join("x.pdf");
    run(
        "pdf-extract",
        json!({ "input": s(&a), "pages": "even", "output": s(&out) }),
    );
    assert_eq!(page_texts(&out), ["Page 2", "Page 4"]);
    let out = dir.path().join("d.pdf");
    run(
        "pdf-delete-pages",
        json!({ "input": s(&a), "pages": "1,last", "output": s(&out) }),
    );
    assert_eq!(page_texts(&out), ["Page 2", "Page 3", "Page 4"]);
}

#[test]
fn rejects_bad_ranges() {
    let dir = tempfile::tempdir().unwrap();
    let a = fixture(dir.path(), "a.pdf", 3);
    for bad in ["0", "4", "1-x", "1,,2", "a"] {
        let error = try_run("pdf-extract", json!({ "input": s(&a), "pages": bad })).unwrap_err();
        assert!(
            error.downcast_ref::<crate::spec::Invalid>().is_some(),
            "{bad}"
        );
    }
    let error = try_run("pdf-reorder", json!({ "input": s(&a), "order": "1,2" })).unwrap_err();
    assert!(error.to_string().contains("missing: 3"));
}

#[test]
fn reorders_organizes_and_rotates() {
    let dir = tempfile::tempdir().unwrap();
    let a = fixture(dir.path(), "a.pdf", 3);
    let out = dir.path().join("r.pdf");
    run(
        "pdf-reorder",
        json!({ "input": s(&a), "order": "3,1,2", "output": s(&out) }),
    );
    assert_eq!(page_texts(&out), ["Page 3", "Page 1", "Page 2"]);
    let out = dir.path().join("o.pdf");
    run(
        "pdf-organize",
        json!({ "input": s(&a), "layout": "2r90,1,2", "output": s(&out) }),
    );
    assert_eq!(page_texts(&out), ["Page 2", "Page 1", "Page 2"]);
    let doc = Document::load(&out).unwrap();
    let ids: Vec<_> = doc.get_pages().into_values().collect();
    assert_eq!(super::draw::rotation(&doc, ids[0]), 90);
    assert_eq!(super::draw::rotation(&doc, ids[2]), 0);
    let out = dir.path().join("rot.pdf");
    run(
        "pdf-rotate",
        json!({ "input": s(&a), "angle": "-90", "pages": "2", "output": s(&out) }),
    );
    let doc = Document::load(&out).unwrap();
    let ids: Vec<_> = doc.get_pages().into_values().collect();
    assert_eq!(super::draw::rotation(&doc, ids[1]), 270);
    assert_eq!(super::draw::rotation(&doc, ids[0]), 0);
    let out = dir.path().join("rev.pdf");
    run("pdf-reverse", json!({ "input": s(&a), "output": s(&out) }));
    assert_eq!(page_texts(&out), ["Page 3", "Page 2", "Page 1"]);
    let out = dir.path().join("dup.pdf");
    run(
        "pdf-duplicate",
        json!({ "input": s(&a), "pages": "1-2", "order": "collated", "output": s(&out) }),
    );
    assert_eq!(page_texts(&out), ["Page 1", "Page 2", "Page 1", "Page 2"]);
}

#[test]
fn interleaves() {
    let dir = tempfile::tempdir().unwrap();
    let a = fixture(dir.path(), "a.pdf", 2);
    let b = fixture(dir.path(), "b.pdf", 3);
    let out = dir.path().join("i.pdf");
    run(
        "pdf-interleave",
        json!({ "input": s(&a), "second": s(&b), "reverse_second": true, "output": s(&out) }),
    );
    assert_eq!(
        page_texts(&out),
        ["Page 1", "Page 3", "Page 2", "Page 2", "Page 1"]
    );
}

fn text_of(path: &Path) -> String {
    run("pdf-to-text", json!({ "input": s(path) })).text
}

fn media_box(path: &Path, index: usize) -> [f64; 4] {
    let doc = Document::load(path).unwrap();
    let id = doc.get_pages().into_values().nth(index).unwrap();
    super::draw::media_box(&doc, id)
}

fn blank_page(dir: &Path) -> PathBuf {
    let path = fixture(dir, "blanky.pdf", 3);
    let mut doc = Document::load(&path).unwrap();
    let id = doc.get_pages().into_values().nth(1).unwrap();
    let content = doc.add_object(Stream::new(dictionary! {}, Vec::new()));
    doc.get_dictionary_mut(id).unwrap().set("Contents", content);
    doc.save(&path).unwrap();
    path
}

#[test]
fn text_survives_a_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("t.pdf");
    let source = "Invoice 42 is due on Friday.\nCafé, naïve and résumé.\n\nNew paragraph here.";
    let result = run("text-to-pdf", json!({ "text": source, "output": s(&out) }));
    assert_eq!(result.data["pages"], 1);
    assert_eq!(text_of(&out), source);
    let long = "word ".repeat(4000);
    let result = run(
        "text-to-pdf",
        json!({ "text": long, "output": s(&dir.path().join("long.pdf")) }),
    );
    assert!(result.data["pages"].as_u64().unwrap() >= 3);
    let words = run(
        "pdf-word-count",
        json!({ "input": s(&dir.path().join("long.pdf")) }),
    );
    assert_eq!(words.data["words"], 4000);
}

#[test]
fn renders_at_the_requested_dpi() {
    let dir = tempfile::tempdir().unwrap();
    let a = fixture(dir.path(), "a.pdf", 2);
    let out = dir.path().join("imgs");
    let result = run(
        "pdf-to-image",
        json!({ "input": s(&a), "dpi": 150, "output": s(&out) }),
    );
    assert_eq!(result.files.len(), 2);
    let image = image::open(&result.files[1]).unwrap();
    assert_eq!((image.width(), image.height()), (1275, 1650));
    let shot = dir.path().join("shot.jpg");
    run(
        "pdf-screenshot",
        json!({ "input": s(&a), "x": 72, "y": 50, "width": 144, "height": 72, "dpi": 144, "format": "jpg", "output": s(&shot) }),
    );
    let image = image::open(&shot).unwrap();
    assert_eq!((image.width(), image.height()), (288, 144));
    let dark = image.to_luma8().pixels().filter(|p| p.0[0] < 100).count();
    assert!(
        dark > 200,
        "the region should contain text, found {dark} dark pixels"
    );
}

#[test]
fn stamps_numbers_and_watermarks() {
    let dir = tempfile::tempdir().unwrap();
    let a = fixture(dir.path(), "a.pdf", 3);
    let numbered = dir.path().join("n.pdf");
    run(
        "pdf-page-numbers",
        json!({ "input": s(&a), "format": "Page {page} of {total}", "pages": "2-", "output": s(&numbered) }),
    );
    let pdf = super::render::open_pdf(&numbered, None).unwrap();
    let lines = super::extract::page_lines(&pdf.pages()[1]);
    let last = lines.last().unwrap();
    assert_eq!(last.text, "Page 1 of 2");
    assert!(
        last.y > 792.0 - 40.0,
        "footer should sit at the bottom, y = {}",
        last.y
    );
    assert_eq!(super::extract::page_lines(&pdf.pages()[0]).len(), 1);
    let marked = dir.path().join("w.pdf");
    run(
        "pdf-watermark",
        json!({ "input": s(&numbered), "text": "CONFIDENTIAL", "output": s(&marked) }),
    );
    assert!(text_of(&marked).contains("CONFIDENTIAL"));
    let bates = dir.path().join("b.pdf");
    let result = run(
        "pdf-bates",
        json!({ "input": s(&a), "prefix": "ACME-", "start": 7, "digits": 4, "output": s(&bates) }),
    );
    assert_eq!(result.data["last"], "ACME-0009");
    assert!(text_of(&bates).contains("ACME-0008"));
    let dated = dir.path().join("d.pdf");
    let tool = tools()
        .into_iter()
        .find(|t| t.name == "pdf-header-footer")
        .unwrap();
    let found = crate::registry::Found {
        tool: Box::leak(Box::new(tool)),
        alias: tool.aliases.iter().find(|a| a.name == "pdf-add-date"),
    };
    let mut map = json!({ "input": s(&a), "date": "2026-01-02", "output": s(&dated) })
        .as_object()
        .cloned()
        .unwrap();
    found.apply_preset(&mut map);
    (found.tool.run)(&validate(found.tool.params, map).unwrap()).unwrap();
    assert!(text_of(&dated).contains("2026-01-02"));
}

#[test]
fn edits_and_strips_metadata() {
    let dir = tempfile::tempdir().unwrap();
    let a = fixture(dir.path(), "a.pdf", 1);
    let info = run("pdf-info", json!({ "input": s(&a) }));
    assert_eq!(info.data["metadata"]["title"], "Fixture");
    let edited = dir.path().join("e.pdf");
    run(
        "pdf-metadata",
        json!({ "input": s(&a), "title": "Report", "author": "", "keywords": "a, b", "output": s(&edited) }),
    );
    let info = run("pdf-info", json!({ "input": s(&edited) }));
    assert_eq!(info.data["metadata"]["title"], "Report");
    assert_eq!(info.data["metadata"]["keywords"], "a, b");
    assert!(info.data["metadata"].get("author").is_none());
    let clean = dir.path().join("c.pdf");
    run(
        "pdf-remove-metadata",
        json!({ "input": s(&edited), "output": s(&clean) }),
    );
    let doc = Document::load(&clean).unwrap();
    assert!(doc.trailer.get(b"Info").is_err());
    assert!(!doc.catalog().unwrap().has(b"Metadata"));
    assert!(try_run("pdf-metadata", json!({ "input": s(&a) })).is_err());
}

#[test]
fn encrypts_and_decrypts() {
    let dir = tempfile::tempdir().unwrap();
    let a = fixture(dir.path(), "a.pdf", 2);
    let locked = dir.path().join("l.pdf");
    run(
        "pdf-protect",
        json!({ "input": s(&a), "user_password": "open sesame", "no_print": true, "output": s(&locked) }),
    );
    let error = try_run("pdf-reverse", json!({ "input": s(&locked) })).unwrap_err();
    assert!(error.to_string().contains("password"));
    assert!(
        Document::load_mem_with_options(
            &std::fs::read(&locked).unwrap(),
            lopdf::LoadOptions::with_password("nope")
        )
        .is_err()
    );
    let info = run(
        "pdf-info",
        json!({ "input": s(&locked), "password": "open sesame" }),
    );
    assert_eq!(info.data["permissions"]["print"], false);
    assert_eq!(info.data["metadata"]["title"], "Fixture");
    let changed = dir.path().join("c.pdf");
    run(
        "pdf-change-password",
        json!({ "input": s(&locked), "password": "open sesame", "new_password": "second", "output": s(&changed) }),
    );
    let info = run(
        "pdf-info",
        json!({ "input": s(&changed), "password": "second" }),
    );
    assert_eq!(info.data["permissions"]["print"], false);
    let open = dir.path().join("o.pdf");
    run(
        "pdf-unlock",
        json!({ "input": s(&changed), "password": "second", "output": s(&open) }),
    );
    assert!(!Document::load(&open).unwrap().trailer.has(b"Encrypt"));
    assert_eq!(page_texts(&open), ["Page 1", "Page 2"]);
    let restricted = dir.path().join("r.pdf");
    let result = run(
        "pdf-protect",
        json!({ "input": s(&a), "no_copy": true, "output": s(&restricted) }),
    );
    assert!(result.data["generated_owner_password"].is_string());
    assert_eq!(text_of(&restricted), "Page 1\n\n\u{c}Page 2");
}

#[test]
fn creates_business_documents() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("inv.pdf");
    let result = run(
        "business-document",
        json!({
            "kind": "invoice",
            "seller": { "name": "Northwind Studio", "address": "12 Harbor Road\nPortland, OR", "email": "hi@northwind.test", "tax_id": "US-99" },
            "client": { "name": "Contoso", "address": ["1 Main St", "Springfield"] },
            "items": [
                { "description": "Discovery workshop", "quantity": 1, "unit_price": 1800 },
                { "description": "Prototype", "hours": 12.5, "rate": 120, "tax_rate": 0 },
            ],
            "currency": "EUR",
            "tax_rate": 20,
            "discount": 10,
            "number": "2026-007",
            "date": "2026-02-10",
            "due_days": 14,
            "notes": "Thanks for working with us.",
            "output": s(&out),
        }),
    );
    assert_eq!(result.data["subtotal"], 3300.0);
    assert_eq!(result.data["discount"], 330.0);
    assert_eq!(result.data["tax"], 324.0);
    assert_eq!(result.data["total"], 3294.0);
    let text = text_of(&out);
    for needle in [
        "INVOICE",
        "2026-007",
        "Contoso",
        "Discovery workshop",
        "24 Feb 2026",
        "\u{20ac}3,294.00",
    ] {
        assert!(text.contains(needle), "missing {needle} in {text}");
    }
    for kind in super::business::KINDS {
        let path = dir.path().join(format!("{kind}.pdf"));
        run(
            "business-document",
            json!({
                "kind": kind,
                "seller": { "name": "Seller" },
                "client": { "name": "Client" },
                "items": [{ "description": "Thing", "quantity": 2, "unit_price": 5, "date": "2026-01-05", "category": "Travel", "sku": "SKU-1" }],
                "output": s(&path),
            }),
        );
        assert_eq!(page_count(&path), 1, "{kind}");
    }
    let many: Vec<Value> = (0..120)
        .map(|i| json!({ "description": format!("Line item number {i}"), "unit_price": 1 }))
        .collect();
    let path = dir.path().join("many.pdf");
    let result = run(
        "business-document",
        json!({ "seller": { "name": "S" }, "client": { "name": "C" }, "items": many, "output": s(&path) }),
    );
    assert!(result.data["pages"].as_i64().unwrap() >= 3);
    for bad in [
        json!([]),
        json!([{ "description": "x" }]),
        json!([{ "description": "x", "unit_price": -1 }]),
        json!([{ "description": "x", "unit_price": 1, "colour": "red" }]),
        json!({ "description": "x" }),
    ] {
        let error = try_run(
            "business-document",
            json!({ "seller": { "name": "S" }, "client": { "name": "C" }, "items": bad }),
        )
        .unwrap_err();
        assert!(
            error.downcast_ref::<crate::spec::Invalid>().is_some(),
            "{error}"
        );
    }
    let error = try_run(
        "business-document",
        json!({ "seller": { "name": "S" }, "client": { "name": "C" }, "items": [{ "description": "x", "unit_price": 1 }], "date": "2026-02-30" }),
    )
    .unwrap_err();
    assert!(error.to_string().contains("date"));
}

fn page_count(path: &Path) -> usize {
    Document::load(path).unwrap().get_pages().len()
}

#[test]
fn converts_markdown_and_docx() {
    let dir = tempfile::tempdir().unwrap();
    let md = "# Release notes\n\nSome **bold** and *italic* text with `code`.\n\n- first item\n- second item\n  1. nested one\n\n| Name | Value |\n| --- | --- |\n| alpha | 1 |\n\n```\nfn main() {}\n```\n\n> quoted words\n";
    let out = dir.path().join("md.pdf");
    run("markdown-to-pdf", json!({ "text": md, "output": s(&out) }));
    let text = text_of(&out);
    for needle in [
        "Release notes",
        "Some bold and italic text with code.",
        "\u{2022} first item",
        "1. nested one",
        "alpha 1",
        "fn main() {}",
        "quoted words",
    ] {
        assert!(text.contains(needle), "missing {needle} in {text}");
    }
    let docx = dir.path().join("d.docx");
    {
        use std::io::Write as _;
        let file = std::fs::File::create(&docx).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        zip.start_file("word/document.xml", options).unwrap();
        zip.write_all(br#"<?xml version="1.0" encoding="UTF-8"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>
<w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:r><w:t>Project plan</w:t></w:r></w:p>
<w:p><w:r><w:t xml:space="preserve">Plain and </w:t></w:r><w:r><w:rPr><w:b/></w:rPr><w:t>bold</w:t></w:r></w:p>
<w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr></w:pPr><w:r><w:t>Step one</w:t></w:r></w:p>
<w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr></w:pPr><w:r><w:t>Step two</w:t></w:r></w:p>
<w:tbl><w:tr><w:tc><w:p><w:r><w:t>Cell A</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>Cell B</w:t></w:r></w:p></w:tc></w:tr></w:tbl>
</w:body></w:document>"#).unwrap();
        zip.start_file("word/numbering.xml", options).unwrap();
        zip.write_all(br#"<w:numbering xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:abstractNum w:abstractNumId="0"><w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="decimal"/><w:lvlText w:val="%1."/></w:lvl></w:abstractNum><w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num></w:numbering>"#).unwrap();
        zip.finish().unwrap();
    }
    let out = dir.path().join("d.pdf");
    run(
        "docx-to-pdf",
        json!({ "input": s(&docx), "output": s(&out) }),
    );
    let text = text_of(&out);
    for needle in [
        "Project plan",
        "Plain and bold",
        "1. Step one",
        "2. Step two",
        "Cell A Cell B",
    ] {
        assert!(text.contains(needle), "missing {needle} in {text}");
    }
    let error = try_run("docx-to-pdf", json!({ "input": s(&out) })).unwrap_err();
    assert!(error.downcast_ref::<crate::spec::Invalid>().is_some());
}

#[test]
fn imposes_crops_and_resizes() {
    let dir = tempfile::tempdir().unwrap();
    let a = fixture(dir.path(), "a.pdf", 5);
    let nup = dir.path().join("n.pdf");
    let result = run(
        "pdf-n-up",
        json!({ "input": s(&a), "per_sheet": "4", "output": s(&nup) }),
    );
    assert_eq!(result.data["sheets"], 2);
    let text = text_of(&nup);
    assert!(text.contains("Page 1") && text.contains("Page 4") && text.contains("Page 5"));
    let booklet = dir.path().join("b.pdf");
    let result = run(
        "pdf-booklet",
        json!({ "input": s(&a), "output": s(&booklet) }),
    );
    assert_eq!(result.data["sheet_sides"], 4);
    assert_eq!(result.data["blank_pages_added"], 3);
    let mb = media_box(&booklet, 0);
    assert!((mb[2] - 1224.0).abs() < 0.5 && (mb[3] - 792.0).abs() < 0.5);
    let cropped = dir.path().join("c.pdf");
    run(
        "pdf-crop",
        json!({ "input": s(&a), "top": 1, "left": 1, "unit": "in", "output": s(&cropped) }),
    );
    let mb = media_box(&cropped, 0);
    assert!(
        (mb[2] - mb[0] - 540.0).abs() < 0.5 && (mb[3] - mb[1] - 720.0).abs() < 0.5,
        "{mb:?}"
    );
    let auto = dir.path().join("auto.pdf");
    run(
        "pdf-crop",
        json!({ "input": s(&a), "auto": true, "output": s(&auto) }),
    );
    let mb = media_box(&auto, 0);
    assert!(mb[2] - mb[0] < 200.0 && mb[3] - mb[1] < 40.0, "{mb:?}");
    assert!(text_of(&auto).contains("Page 1"));
    let resized = dir.path().join("r.pdf");
    run(
        "pdf-resize",
        json!({ "input": s(&a), "size": "a4", "output": s(&resized) }),
    );
    let mb = media_box(&resized, 2);
    assert!(
        (mb[2] - 595.28).abs() < 0.1 && (mb[3] - 841.89).abs() < 0.1,
        "{mb:?}"
    );
    assert!(text_of(&resized).contains("Page 3"));
    let margins = dir.path().join("m.pdf");
    run(
        "pdf-margins",
        json!({ "input": s(&a), "left": 72, "unit": "pt", "output": s(&margins) }),
    );
    let mb = media_box(&margins, 0);
    assert!((mb[2] - mb[0] - 684.0).abs() < 0.5);
}

#[test]
fn removes_blank_pages() {
    let dir = tempfile::tempdir().unwrap();
    let path = blank_page(dir.path());
    let out = dir.path().join("nb.pdf");
    let result = run(
        "pdf-delete-blank",
        json!({ "input": s(&path), "output": s(&out) }),
    );
    assert_eq!(result.data["blank_pages_removed"], json!([2]));
    assert_eq!(page_texts(&out), ["Page 1", "Page 3"]);
}

#[test]
fn handles_images() {
    let dir = tempfile::tempdir().unwrap();
    let png = dir.path().join("p.png");
    let mut img = image::RgbaImage::new(40, 30);
    for (x, _, p) in img.enumerate_pixels_mut() {
        *p = image::Rgba([(x * 6) as u8, 80, 200, if x < 20 { 255 } else { 128 }]);
    }
    img.save(&png).unwrap();
    let jpg = dir.path().join("j.jpg");
    image::RgbImage::from_pixel(64, 48, image::Rgb([200, 30, 30]))
        .save(&jpg)
        .unwrap();
    let out = dir.path().join("i.pdf");
    let result = run(
        "images-to-pdf",
        json!({ "inputs": [s(&png), s(&jpg)], "page_size": "a4", "margin": 36, "output": s(&out) }),
    );
    assert_eq!(result.data["pages"], 2);
    let mb = media_box(&out, 1);
    assert!(
        (mb[2] - 841.89).abs() < 0.1,
        "landscape image gives a landscape page: {mb:?}"
    );
    let folder = dir.path().join("x");
    let result = run(
        "pdf-images",
        json!({ "input": s(&out), "output": s(&folder) }),
    );
    assert_eq!(result.data["count"], 2);
    let files = &result.files;
    let restored = image::open(
        files
            .iter()
            .find(|f| f.extension().unwrap() == "png")
            .unwrap(),
    )
    .unwrap();
    assert_eq!((restored.width(), restored.height()), (40, 30));
    assert_eq!(restored.to_rgba8().get_pixel(30, 5).0[3], 128);
    let copy = files
        .iter()
        .find(|f| f.extension().unwrap() == "jpg")
        .unwrap();
    assert_eq!(std::fs::read(copy).unwrap(), std::fs::read(&jpg).unwrap());
    let compressed = dir.path().join("small.pdf");
    let result = run(
        "pdf-compress",
        json!({ "input": s(&out), "output": s(&compressed) }),
    );
    assert!(
        result.data["compressed_bytes"].as_u64().unwrap()
            <= result.data["original_bytes"].as_u64().unwrap()
    );
    assert_eq!(page_count(&compressed), 2);
}

#[test]
fn compares_and_inspects() {
    let dir = tempfile::tempdir().unwrap();
    let a = fixture(dir.path(), "a.pdf", 2);
    let b = fixture(dir.path(), "b.pdf", 3);
    let same = run(
        "pdf-compare",
        json!({ "input": s(&a), "second": s(&a), "visual": true }),
    );
    assert_eq!(same.data["changed_pages"], 0);
    assert_eq!(same.data["visual"][0]["changed_percent"], 0.0);
    let diff = run("pdf-compare", json!({ "input": s(&a), "second": s(&b) }));
    assert_eq!(diff.data["changed_pages"], 1);
    let fonts = run("pdf-fonts", json!({ "input": s(&a) }));
    assert_eq!(fonts.data["fonts"][0]["name"], "Helvetica");
    assert_eq!(fonts.data["fonts"][0]["embedded"], false);
    let dims = run(
        "pdf-page-dimensions",
        json!({ "input": s(&a), "unit": "in" }),
    );
    assert_eq!(dims.data["pages"][0]["width"], 8.5);
    let structure = run("pdf-structure", json!({ "input": s(&a) }));
    assert_eq!(structure.data["pages"], 2);
    let sizes = run("pdf-size-analyzer", json!({ "input": s(&a) }));
    assert!(sizes.data["breakdown"].as_array().unwrap().len() >= 2);
    let colors = run("pdf-color-space", json!({ "input": s(&a) }));
    assert_eq!(colors.data["uses_cmyk"], false);
    let html = dir.path().join("a.html");
    run("pdf-to-html", json!({ "input": s(&a), "output": s(&html) }));
    assert!(std::fs::read_to_string(&html).unwrap().contains("Page 2"));
}

#[test]
fn signs_and_flattens() {
    let dir = tempfile::tempdir().unwrap();
    let a = fixture(dir.path(), "a.pdf", 2);
    let signed = dir.path().join("s.pdf");
    let result = run(
        "pdf-sign",
        json!({ "input": s(&a), "text": "Ada Lovelace", "date": true, "date_text": "2026-05-01", "line": true, "output": s(&signed) }),
    );
    assert_eq!(result.data["pages"], json!([2]));
    let pdf = super::render::open_pdf(&signed, None).unwrap();
    let lines = super::extract::page_lines(&pdf.pages()[1]);
    assert!(
        lines
            .iter()
            .any(|l| l.text == "Ada Lovelace" && l.y > 600.0)
    );
    assert!(lines.iter().any(|l| l.text == "Signed 2026-05-01"));
    let mut doc = Document::load(&a).unwrap();
    let page = doc.get_pages().into_values().next().unwrap();
    let ap = doc.add_object(Stream::new(
        dictionary! { "Type" => "XObject", "Subtype" => "Form", "BBox" => vec![0.into(), 0.into(), 100.into(), 20.into()], "Resources" => dictionary! { "Font" => dictionary! { "F1" => dictionary! { "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica" } } } },
        b"BT /F1 12 Tf 2 5 Td (Filled value) Tj ET".to_vec(),
    ));
    let annot = doc.add_object(dictionary! {
        "Type" => "Annot",
        "Subtype" => "Widget",
        "Rect" => vec![100.into(), 100.into(), 200.into(), 120.into()],
        "AP" => dictionary! { "N" => ap },
    });
    doc.get_dictionary_mut(page)
        .unwrap()
        .set("Annots", vec![Object::Reference(annot)]);
    let form = dir.path().join("form.pdf");
    doc.save(&form).unwrap();
    let flat = dir.path().join("flat.pdf");
    let result = run(
        "pdf-flatten",
        json!({ "input": s(&form), "output": s(&flat) }),
    );
    assert_eq!(result.data["annotations_flattened"], 1);
    let doc = Document::load(&flat).unwrap();
    let page = doc.get_pages().into_values().next().unwrap();
    assert!(!doc.get_dictionary(page).unwrap().has(b"Annots"));
    assert!(text_of(&flat).contains("Filled value"));
}

#[test]
fn converts_slides() {
    use std::io::Write as _;
    let dir = tempfile::tempdir().unwrap();
    let pptx = dir.path().join("deck.pptx");
    let file = std::fs::File::create(&pptx).unwrap();
    let mut zip = zip::ZipWriter::new(file);
    let options =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    let parts: [(&str, &str); 4] = [
        (
            "ppt/presentation.xml",
            r#"<p:presentation xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><p:sldIdLst><p:sldId id="256" r:id="rId2"/><p:sldId id="257" r:id="rId3"/></p:sldIdLst><p:sldSz cx="9144000" cy="5143500"/></p:presentation>"#,
        ),
        (
            "ppt/_rels/presentation.xml.rels",
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId2" Target="slides/slide1.xml"/><Relationship Id="rId3" Target="slides/slide2.xml"/></Relationships>"#,
        ),
        (
            "ppt/slides/slide1.xml",
            r#"<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><p:cSld><p:spTree><p:sp><p:nvSpPr><p:nvPr><p:ph type="title"/></p:nvPr></p:nvSpPr><p:txBody><a:p><a:r><a:t>Roadmap 2026</a:t></a:r></a:p></p:txBody></p:sp><p:sp><p:nvSpPr><p:nvPr><p:ph idx="1"/></p:nvPr></p:nvSpPr><p:txBody><a:p><a:r><a:t>Faster sync</a:t></a:r></a:p><a:p><a:pPr lvl="1"/><a:r><a:rPr b="1"/><a:t>Offline mode</a:t></a:r></a:p></p:txBody></p:sp></p:spTree></p:cSld></p:sld>"#,
        ),
        (
            "ppt/slides/slide2.xml",
            r#"<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><p:cSld><p:spTree><p:sp><p:nvSpPr><p:nvPr><p:ph type="title"/></p:nvPr></p:nvSpPr><p:txBody><a:p><a:r><a:t>Thanks</a:t></a:r></a:p></p:txBody></p:sp></p:spTree></p:cSld></p:sld>"#,
        ),
    ];
    for (name, body) in parts {
        zip.start_file(name, options).unwrap();
        zip.write_all(body.as_bytes()).unwrap();
    }
    zip.finish().unwrap();
    let out = dir.path().join("deck.pdf");
    let result = run(
        "pptx-to-pdf",
        json!({ "input": s(&pptx), "output": s(&out) }),
    );
    assert_eq!(result.data["slides"], 2);
    assert_eq!(page_count(&out), 2);
    let mb = media_box(&out, 0);
    assert!(
        (mb[2] - 720.0).abs() < 0.5 && (mb[3] - 405.0).abs() < 0.5,
        "{mb:?}"
    );
    let text = text_of(&out);
    for needle in [
        "Roadmap 2026",
        "\u{2022} Faster sync",
        "\u{2013} Offline mode",
        "Thanks",
    ] {
        assert!(text.contains(needle), "missing {needle} in {text}");
    }
}
