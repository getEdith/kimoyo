use std::path::{Path, PathBuf};

use lopdf::{Document, Object, Stream, dictionary};
use serde_json::{Map, Value, json};

use super::tools;
use crate::output::Output;
use crate::spec::validate;

pub(super) fn run(name: &str, args: Value) -> Output {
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

pub(super) fn s(path: &Path) -> String {
    path.display().to_string()
}

pub fn form_fixture(path: &Path) {
    let mut doc = Document::with_version("1.7");
    let pages_id = doc.new_object_id();
    let helv = doc.add_object(dictionary! {
        "Type" => "Font",
        "Subtype" => "Type1",
        "BaseFont" => "Helvetica",
        "Encoding" => "WinAnsiEncoding",
    });
    let label = "BT /Helv 18 Tf 72 740 Td (Application form) Tj ET BT /Helv 11 Tf 72 690 Td (Name) Tj 0 -40 Td (Email) Tj 0 -40 Td (I agree) Tj 0 -40 Td (Plan) Tj ET";
    let content = doc.add_object(Stream::new(dictionary! {}, label.as_bytes().to_vec()));
    let page_id = doc.new_object_id();
    let empty_text = |doc: &mut Document, width: i64| {
        doc.add_object(Stream::new(
            dictionary! {
                "Type" => "XObject",
                "Subtype" => "Form",
                "BBox" => vec![0.into(), 0.into(), width.into(), 20.into()],
            },
            b"/Tx BMC EMC".to_vec(),
        ))
    };
    let mut fields = Vec::new();
    for (name, y) in [("name", 684), ("email", 644)] {
        let ap = empty_text(&mut doc, 240);
        fields.push(doc.add_object(dictionary! {
            "Type" => "Annot",
            "Subtype" => "Widget",
            "FT" => "Tx",
            "T" => Object::string_literal(name),
            "Rect" => vec![160.into(), (y - 4).into(), 400.into(), (y + 16).into()],
            "P" => page_id,
            "F" => 4,
            "AP" => dictionary! { "N" => ap },
        }));
    }
    let on = doc.add_object(Stream::new(
        dictionary! { "Type" => "XObject", "Subtype" => "Form", "BBox" => vec![0.into(), 0.into(), 14.into(), 14.into()] },
        b"0 g 3 3 8 8 re f".to_vec(),
    ));
    let off = doc.add_object(Stream::new(
        dictionary! { "Type" => "XObject", "Subtype" => "Form", "BBox" => vec![0.into(), 0.into(), 14.into(), 14.into()] },
        b"0 G 0.5 0.5 13 13 re S".to_vec(),
    ));
    fields.push(doc.add_object(dictionary! {
        "Type" => "Annot",
        "Subtype" => "Widget",
        "FT" => "Btn",
        "T" => Object::string_literal("agree"),
        "V" => "Off",
        "AS" => "Off",
        "Rect" => vec![160.into(), 602.into(), 174.into(), 616.into()],
        "P" => page_id,
        "F" => 4,
        "AP" => dictionary! { "N" => dictionary! { "Yes" => on, "Off" => off } },
    }));
    let plan_ap = empty_text(&mut doc, 120);
    fields.push(doc.add_object(dictionary! {
        "Type" => "Annot",
        "Subtype" => "Widget",
        "FT" => "Ch",
        "Ff" => 1 << 17,
        "T" => Object::string_literal("plan"),
        "V" => Object::string_literal("Basic"),
        "Opt" => vec![Object::string_literal("Basic"), Object::string_literal("Pro")],
        "Rect" => vec![160.into(), 560.into(), 280.into(), 580.into()],
        "P" => page_id,
        "F" => 4,
        "AP" => dictionary! { "N" => plan_ap },
    }));
    let annots: Vec<Object> = fields.iter().map(|id| Object::Reference(*id)).collect();
    doc.objects.insert(
        page_id,
        Object::Dictionary(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "Contents" => content,
            "Annots" => annots.clone(),
            "Resources" => dictionary! { "Font" => dictionary! { "Helv" => helv } },
        }),
    );
    doc.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages",
            "Kids" => vec![Object::Reference(page_id)],
            "Count" => 1,
            "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
        }),
    );
    let terms = doc.add_object(Stream::new(
        dictionary! { "Type" => "EmbeddedFile" },
        b"Terms: be kind.".to_vec(),
    ));
    let spec = doc.add_object(dictionary! {
        "Type" => "Filespec",
        "F" => Object::string_literal("terms.txt"),
        "UF" => Object::string_literal("terms.txt"),
        "EF" => dictionary! { "F" => terms },
    });
    let catalog = doc.add_object(dictionary! {
        "Type" => "Catalog",
        "Pages" => pages_id,
        "AcroForm" => dictionary! {
            "Fields" => annots,
            "DA" => Object::string_literal("/Helv 10 Tf 0 g"),
            "DR" => dictionary! { "Font" => dictionary! { "Helv" => helv } },
        },
        "Names" => dictionary! {
            "EmbeddedFiles" => dictionary! {
                "Names" => vec![Object::string_literal("terms.txt"), Object::Reference(spec)],
            },
        },
    });
    doc.trailer.set("Root", catalog);
    doc.save(path).unwrap();
}

#[test]
fn merges_in_order() {
    let dir = tempfile::tempdir().unwrap();
    let a = fixture(dir.path(), "a.pdf", 2);
    let b = fixture(dir.path(), "b.pdf", 3);
    let out = dir.path().join("m.pdf");
    let result = run(
        "pdf-merge",
        json!({ "input": [s(&a), s(&b)], "output": s(&out) }),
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
fn renders_raw_pixel_formats() {
    let dir = tempfile::tempdir().unwrap();
    let a = fixture(dir.path(), "a.pdf", 2);
    let png = run(
        "pdf-to-image",
        json!({ "input": s(&a), "pages": "1", "dpi": 36, "output": s(&dir.path().join("page.png")) }),
    );
    assert_eq!(png.data["format"], "png");
    let reference = image::open(&png.files[0]).unwrap().to_rgb8();
    for (name, format, magic) in [
        ("page.qoi", "qoi", b"qoif".as_slice()),
        ("page.ppm", "pnm", b"P6".as_slice()),
        ("page.ff", "farbfeld", b"farbfeld".as_slice()),
    ] {
        let target = dir.path().join(name);
        let result = run(
            "pdf-to-image",
            json!({ "input": s(&a), "pages": "1", "dpi": 36, "output": s(&target) }),
        );
        assert_eq!(result.data["format"], format, "{name}");
        assert_eq!(result.files, vec![target.clone()]);
        let bytes = std::fs::read(&target).unwrap();
        assert!(bytes.starts_with(magic), "{name}");
        let decoded = image::load_from_memory(&bytes).unwrap().to_rgb8();
        assert_eq!(decoded.dimensions(), (306, 396));
        assert!(decoded == reference, "{name} pixels differ from the PNG");
    }
    let folder = run(
        "pdf-to-image",
        json!({ "input": s(&a), "format": "qoi", "dpi": 36, "output": s(&dir.path().join("pages")) }),
    );
    assert_eq!(folder.files.len(), 2);
    assert!(
        folder
            .files
            .iter()
            .all(|path| path.extension().unwrap() == "qoi")
    );
    let shot = run(
        "pdf-screenshot",
        json!({ "input": s(&a), "width": 144, "height": 72, "dpi": 72, "output": s(&dir.path().join("shot.pam")) }),
    );
    assert_eq!(shot.data["format"], "pnm");
    let shot = image::open(&shot.files[0]).unwrap();
    assert_eq!((shot.width(), shot.height()), (144, 72));
    let reversed = dir.path().join("reversed.pdf");
    run(
        "pdf-reverse",
        json!({ "input": s(&a), "output": s(&reversed) }),
    );
    let diff = run(
        "pdf-compare",
        json!({ "input": s(&a), "second": s(&reversed), "visual": true, "dpi": 36, "format": "qoi", "output": s(&dir.path().join("diff")) }),
    );
    assert_eq!(diff.files.len(), 2);
    for path in &diff.files {
        assert_eq!(path.extension().unwrap(), "qoi");
        let image = image::open(path).unwrap();
        assert_eq!((image.width(), image.height()), (306, 396));
    }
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
    assert!(error.downcast_ref::<crate::spec::Unsupported>().is_some());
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
        json!({ "input": [s(&png), s(&jpg)], "page_size": "a4", "margin": 36, "output": s(&out) }),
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
    let bare = doc.add_object(dictionary! {
        "Type" => "Annot",
        "Subtype" => "Widget",
        "T" => Object::string_literal("email"),
        "Rect" => vec![100.into(), 200.into(), 200.into(), 220.into()],
    });
    doc.get_dictionary_mut(page).unwrap().set(
        "Annots",
        vec![Object::Reference(annot), Object::Reference(bare)],
    );
    let form = dir.path().join("form.pdf");
    doc.save(&form).unwrap();
    let flat = dir.path().join("flat.pdf");
    let result = run(
        "pdf-flatten",
        json!({ "input": s(&form), "output": s(&flat) }),
    );
    assert_eq!(result.data["annotations_flattened"], 1);
    assert_eq!(
        result.data["dropped_without_appearance"],
        json!([{ "page": 1, "subtype": "Widget", "field": "email" }])
    );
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

fn rotations(path: &Path) -> Vec<i64> {
    let doc = Document::load(path).unwrap();
    doc.get_pages()
        .into_values()
        .map(|id| super::draw::rotation(&doc, id))
        .collect()
}

fn invalid_message(result: anyhow::Result<Output>) -> String {
    let error = result.expect_err("expected an error");
    assert!(
        error.downcast_ref::<crate::spec::Invalid>().is_some(),
        "not a user error: {error:#}"
    );
    format!("{error:#}")
}

fn unsupported_message(result: anyhow::Result<Output>) -> String {
    let error = result.expect_err("expected an error");
    assert!(
        error.downcast_ref::<crate::spec::Unsupported>().is_some(),
        "not an unsupported input: {error:#}"
    );
    format!("{error:#}")
}

#[test]
fn page_ranges_at_the_edges() {
    let dir = tempfile::tempdir().unwrap();
    let one = fixture(dir.path(), "one.pdf", 1);
    for (pages, expected) in [
        ("1", 1),
        ("last", 1),
        ("1-", 1),
        ("-1", 1),
        ("odd", 1),
        ("all", 1),
    ] {
        let out = dir.path().join(format!("one-{pages}.pdf"));
        run(
            "pdf-extract",
            json!({ "input": s(&one), "pages": pages, "output": s(&out) }),
        );
        assert_eq!(page_count(&out), expected, "{pages}");
    }
    let message = invalid_message(try_run(
        "pdf-extract",
        json!({ "input": s(&one), "pages": "even", "output": s(&dir.path().join("e.pdf")) }),
    ));
    assert!(message.contains("selects no pages"), "{message}");
    let message = invalid_message(try_run(
        "pdf-extract",
        json!({ "input": s(&one), "pages": "2", "output": s(&dir.path().join("x.pdf")) }),
    ));
    assert!(message.contains("the document has 1 page"), "{message}");
    let message = invalid_message(try_run(
        "pdf-extract",
        json!({ "input": s(&one), "pages": "0", "output": s(&dir.path().join("z.pdf")) }),
    ));
    assert!(message.contains("start at 1"), "{message}");
    let message = invalid_message(try_run(
        "pdf-delete-pages",
        json!({ "input": s(&one), "pages": "1", "output": s(&dir.path().join("d.pdf")) }),
    ));
    assert_ne!(message, "");
    let five = fixture(dir.path(), "five.pdf", 5);
    let out = dir.path().join("back.pdf");
    run(
        "pdf-extract",
        json!({ "input": s(&five), "pages": "5-1", "output": s(&out) }),
    );
    assert_eq!(
        page_texts(&out),
        ["Page 5", "Page 4", "Page 3", "Page 2", "Page 1"]
    );
    let out = dir.path().join("mixed.pdf");
    run(
        "pdf-extract",
        json!({ "input": s(&five), "pages": "last,1,3-4", "output": s(&out) }),
    );
    assert_eq!(page_texts(&out), ["Page 5", "Page 1", "Page 3", "Page 4"]);
    let message = invalid_message(try_run(
        "pdf-reorder",
        json!({ "input": s(&five), "order": "1,2,3,4", "output": s(&dir.path().join("r.pdf")) }),
    ));
    assert_ne!(message, "");
}

#[test]
fn many_page_documents() {
    let dir = tempfile::tempdir().unwrap();
    let big = fixture(dir.path(), "big.pdf", 120);
    let parts = dir.path().join("parts");
    let result = run(
        "pdf-split",
        json!({ "input": s(&big), "mode": "every", "size": 50, "output": s(&parts) }),
    );
    let counts: Vec<usize> = result.files.iter().map(|f| page_count(f)).collect();
    assert_eq!(counts, [50, 50, 20]);
    assert_eq!(page_texts(&result.files[2])[0], "Page 101");
    let out = dir.path().join("rev.pdf");
    run(
        "pdf-reorder",
        json!({ "input": s(&big), "order": "120-1", "output": s(&out) }),
    );
    let texts = page_texts(&out);
    assert_eq!(
        (texts[0].as_str(), texts[119].as_str()),
        ("Page 120", "Page 1")
    );
    let out = dir.path().join("ends.pdf");
    run(
        "pdf-delete-pages",
        json!({ "input": s(&big), "pages": "2-119", "output": s(&out) }),
    );
    assert_eq!(page_texts(&out), ["Page 1", "Page 120"]);
    let result = run(
        "pdf-search",
        json!({ "input": s(&big), "query": "Page 7", "whole_word": true }),
    );
    assert_eq!(result.data["pages"], json!([7]));
}

#[test]
fn rotation_values_are_exact() {
    let dir = tempfile::tempdir().unwrap();
    let three = fixture(dir.path(), "three.pdf", 3);
    let quarter = dir.path().join("q.pdf");
    run(
        "pdf-rotate",
        json!({ "input": s(&three), "output": s(&quarter) }),
    );
    assert_eq!(rotations(&quarter), [90, 90, 90]);
    let back = dir.path().join("b.pdf");
    run(
        "pdf-rotate",
        json!({ "input": s(&quarter), "angle": "270", "output": s(&back) }),
    );
    assert_eq!(rotations(&back), [0, 0, 0]);
    let ccw = dir.path().join("c.pdf");
    run(
        "pdf-rotate",
        json!({ "input": s(&three), "angle": "-90", "pages": "2", "output": s(&ccw) }),
    );
    assert_eq!(rotations(&ccw), [0, 270, 0]);
    let organized = dir.path().join("o.pdf");
    run(
        "pdf-organize",
        json!({ "input": s(&three), "layout": "3r180,1r90,1", "output": s(&organized) }),
    );
    assert_eq!(rotations(&organized), [180, 90, 0]);
    assert_eq!(page_texts(&organized), ["Page 3", "Page 1", "Page 1"]);
}

#[test]
fn encrypted_inputs_need_the_right_password() {
    let dir = tempfile::tempdir().unwrap();
    let plain = fixture(dir.path(), "plain.pdf", 2);
    let locked = dir.path().join("locked.pdf");
    run(
        "pdf-protect",
        json!({ "input": s(&plain), "user_password": "s3cret", "output": s(&locked) }),
    );
    let message = invalid_message(try_run(
        "pdf-merge",
        json!({ "input": [s(&locked), s(&plain)], "output": s(&dir.path().join("m.pdf")) }),
    ));
    assert!(message.contains("password"), "{message}");
    let message = invalid_message(try_run(
        "pdf-to-text",
        json!({ "input": s(&locked), "password": "wrong" }),
    ));
    assert!(message.contains("password is wrong"), "{message}");
    let message = invalid_message(try_run(
        "pdf-unlock",
        json!({ "input": s(&locked), "password": "wrong", "output": s(&dir.path().join("u.pdf")) }),
    ));
    assert!(message.contains("password is wrong"), "{message}");
    let text = run(
        "pdf-to-text",
        json!({ "input": s(&locked), "password": "s3cret" }),
    )
    .text;
    assert!(text.contains("Page 2"), "{text}");
    let found = run(
        "pdf-search",
        json!({ "input": s(&locked), "password": "s3cret", "query": "page 2" }),
    );
    assert_eq!(found.data["pages"], json!([2]));
    let links = run(
        "pdf-links",
        json!({ "input": s(&locked), "password": "s3cret" }),
    );
    assert_eq!(links.data["count"], 0);
    invalid_message(try_run("pdf-bookmarks", json!({ "input": s(&locked) })));
    let unlocked = dir.path().join("open.pdf");
    run(
        "pdf-unlock",
        json!({ "input": s(&locked), "password": "s3cret", "output": s(&unlocked) }),
    );
    assert_eq!(page_texts(&unlocked), ["Page 1", "Page 2"]);
}

#[test]
fn every_pdf_tool_takes_a_password() {
    let converters = [
        "images-to-pdf",
        "text-to-pdf",
        "markdown-to-pdf",
        "docx-to-pdf",
        "pptx-to-pdf",
        "spreadsheet-to-pdf",
        "html-to-pdf",
        "business-document",
    ];
    let missing: Vec<&str> = tools()
        .iter()
        .filter(|tool| !converters.contains(&tool.name))
        .filter(|tool| !tool.params.iter().any(|param| param.name == "password"))
        .map(|tool| tool.name)
        .collect();
    assert!(missing.is_empty(), "{missing:?}");
}

#[test]
fn protected_inputs_open_with_the_password_in_every_kind_of_tool() {
    let dir = tempfile::tempdir().unwrap();
    let plain = fixture(dir.path(), "plain.pdf", 3);
    let locked = dir.path().join("locked.pdf");
    run(
        "pdf-protect",
        json!({ "input": s(&plain), "user_password": "s3cret", "output": s(&locked) }),
    );
    let out = |name: &str| s(&dir.path().join(name));
    let rotated = out("rotated.pdf");
    run(
        "pdf-rotate",
        json!({ "input": s(&locked), "password": "s3cret", "angle": "90", "output": rotated }),
    );
    assert_eq!(rotations(Path::new(&rotated)), [90, 90, 90]);
    let merged = out("merged.pdf");
    run(
        "pdf-merge",
        json!({ "input": [s(&locked), s(&plain)], "password": "s3cret", "output": merged }),
    );
    assert_eq!(page_count(Path::new(&merged)), 6);
    let compared = run(
        "pdf-compare",
        json!({ "input": s(&locked), "second": s(&plain), "password": "s3cret", "visual": true, "dpi": 36, "output": out("diff") }),
    );
    assert_eq!(compared.data["identical_text"], json!(true));
    let cropped = out("cropped.pdf");
    run(
        "pdf-crop",
        json!({ "input": s(&locked), "password": "s3cret", "auto": true, "output": cropped }),
    );
    assert_eq!(page_count(Path::new(&cropped)), 3);
    let redacted = out("redacted.pdf");
    run(
        "pdf-redact",
        json!({ "input": s(&locked), "password": "s3cret", "terms": ["Page 2"], "output": redacted }),
    );
    assert!(!text_of(Path::new(&redacted)).contains("Page 2"));
    let annotated = out("annotated.pdf");
    run(
        "pdf-annotate",
        json!({ "input": s(&locked), "password": "s3cret", "annotations": [{ "type": "highlight", "page": 1, "text": "Page 1" }], "output": annotated }),
    );
    assert_eq!(page_count(Path::new(&annotated)), 3);
    let message = invalid_message(try_run(
        "pdf-delete-blank",
        json!({ "input": s(&locked), "password": "wrong", "output": out("blank.pdf") }),
    ));
    assert!(message.contains("password is wrong"), "{message}");
    let message = invalid_message(try_run(
        "pdf-n-up",
        json!({ "input": s(&locked), "output": out("n-up.pdf") }),
    ));
    assert!(message.contains("password protected"), "{message}");
}

#[test]
fn merges_with_a_bookmark_per_file_over_each_files_own_bookmarks() {
    let dir = tempfile::tempdir().unwrap();
    let first = fixture(dir.path(), "first.pdf", 2);
    let second = fixture(dir.path(), "second.pdf", 3);
    let marked = dir.path().join("marked.pdf");
    run(
        "pdf-merge",
        json!({ "input": [s(&first), s(&second)], "bookmarks": true, "output": s(&marked) }),
    );
    let again = dir.path().join("again.pdf");
    run(
        "pdf-merge",
        json!({ "input": [s(&marked), s(&first)], "bookmarks": true, "output": s(&again) }),
    );
    let listed = run("pdf-bookmarks", json!({ "input": s(&again) }));
    let marks: Vec<(u64, String, u64)> = listed.data["bookmarks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|mark| {
            (
                mark["level"].as_u64().unwrap(),
                mark["title"].as_str().unwrap().to_owned(),
                mark["page"].as_u64().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        marks,
        [
            (1, "marked".to_owned(), 1),
            (2, "first".to_owned(), 1),
            (2, "second".to_owned(), 3),
            (1, "first".to_owned(), 6),
        ]
    );
    let plain = dir.path().join("plain.pdf");
    run(
        "pdf-merge",
        json!({ "input": [s(&marked), s(&first)], "output": s(&plain) }),
    );
    let listed = run("pdf-bookmarks", json!({ "input": s(&plain) }));
    assert_eq!(listed.data["count"], 2);
}

#[test]
fn resizing_can_fill_the_paper_and_crop_the_rest() {
    let dir = tempfile::tempdir().unwrap();
    let plain = fixture(dir.path(), "plain.pdf", 1);
    let filled = dir.path().join("filled.pdf");
    run(
        "pdf-resize",
        json!({ "input": s(&plain), "size": "a5", "fit": "fill", "margin": 10, "output": s(&filled) }),
    );
    let doc = Document::load(&filled).unwrap();
    let id = doc.get_pages()[&1];
    let content = String::from_utf8(doc.get_page_content(id)).unwrap();
    assert!(content.contains("10 10 399.53 575.28 re W n"), "{content}");
    assert!(text_of(&filled).contains("Page 1"));
}

#[test]
fn turns_colors_gray_and_pages_into_searchable_pictures() {
    let dir = tempfile::tempdir().unwrap();
    let plain = fixture(dir.path(), "plain.pdf", 2);
    let colored = dir.path().join("colored.pdf");
    run(
        "pdf-watermark",
        json!({ "input": s(&plain), "text": "RED", "color": "#ff0000", "output": s(&colored) }),
    );
    let gray = dir.path().join("gray.pdf");
    let result = run(
        "pdf-grayscale",
        json!({ "input": s(&colored), "output": s(&gray) }),
    );
    assert!(result.data["streams_converted"].as_u64().unwrap() > 0);
    let doc = Document::load(&gray).unwrap();
    let id = doc.get_pages()[&1];
    let content = String::from_utf8(doc.get_page_content(id)).unwrap();
    assert!(!content.contains(" rg"), "{content}");
    let tiny = dir.path().join("tiny.pdf");
    let squeezed = run(
        "pdf-compress",
        json!({ "input": s(&colored), "level": "extreme", "grayscale": true, "output": s(&tiny) }),
    );
    assert_eq!(squeezed.data["pages_rasterized"], 2);
    assert!(text_of(&tiny).contains("Page 2"), "{}", text_of(&tiny));
    let doc = Document::load(&tiny).unwrap();
    let id = doc.get_pages()[&1];
    let content = String::from_utf8(doc.get_page_content(id)).unwrap();
    assert!(
        content.starts_with("q 612 0 0 792 0 0 cm /KimoyoPage Do Q"),
        "{content}"
    );
    assert!(content.contains("3 Tr"));
}

#[test]
fn repairs_a_file_with_a_broken_cross_reference_table() {
    let dir = tempfile::tempdir().unwrap();
    let plain = fixture(dir.path(), "plain.pdf", 2);
    let mut bytes = std::fs::read(&plain).unwrap();
    let at = bytes.windows(4).rposition(|w| w == b"xref").unwrap();
    bytes.truncate(at);
    let broken = dir.path().join("broken.pdf");
    std::fs::write(&broken, &bytes).unwrap();
    let fixed = dir.path().join("fixed.pdf");
    let result = run(
        "pdf-repair",
        json!({ "input": s(&broken), "output": s(&fixed) }),
    );
    assert_eq!(result.data["pages"], 2);
    assert!(text_of(&fixed).contains("Page 2"));
}

fn font_fixture(path: &Path) {
    let mut doc = Document::with_version("1.7");
    let pages_id = doc.new_object_id();
    let mut kids = Vec::new();
    for (subtype, name, text) in [
        ("Type1", "Helvetica", "Plain sans words"),
        ("Type1", "Times-Bold", "Heavy serif words"),
        ("TrueType", "NoSuchFontAnywhere", "Orphaned font words"),
    ] {
        let font = doc.add_object(dictionary! {
            "Type" => "Font",
            "Subtype" => subtype,
            "BaseFont" => name,
            "Encoding" => "WinAnsiEncoding",
        });
        let content = format!("BT /F1 24 Tf 72 700 Td ({text}) Tj ET");
        let content = doc.add_object(Stream::new(dictionary! {}, content.into_bytes()));
        kids.push(Object::Reference(doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "Contents" => content,
            "Resources" => dictionary! { "Font" => dictionary! { "F1" => font } },
        })));
    }
    doc.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages",
            "Kids" => kids,
            "Count" => 3,
            "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
        }),
    );
    let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
    doc.trailer.set("Root", catalog);
    doc.save(path).unwrap();
}

fn assert_follows_pdfa_rules(archived: &Path, source_text: &str) {
    let bytes = std::fs::read(archived).unwrap();
    assert!(!bytes.windows(8).any(|window| window == b"/Encrypt"));
    let doc = Document::load(archived).unwrap();
    assert!(!doc.trailer.has(b"Encrypt"));
    assert!(doc.trailer.has(b"ID"));
    let catalog = doc.catalog().unwrap();
    let metadata = catalog.get(b"Metadata").unwrap().as_reference().unwrap();
    let packet = &doc
        .get_object(metadata)
        .unwrap()
        .as_stream()
        .unwrap()
        .content;
    let packet = std::str::from_utf8(packet).unwrap();
    assert!(
        packet.contains("<pdfaid:part>2</pdfaid:part><pdfaid:conformance>B</pdfaid:conformance>")
    );
    let intents = catalog.get(b"OutputIntents").unwrap().as_array().unwrap();
    let intent = intents[0].as_dict().unwrap();
    assert_eq!(intent.get(b"S").unwrap().as_name().unwrap(), b"GTS_PDFA1");
    let profile = intent
        .get(b"DestOutputProfile")
        .unwrap()
        .as_reference()
        .unwrap();
    let profile = doc.get_object(profile).unwrap().as_stream().unwrap();
    let profile = profile
        .decompressed_content()
        .unwrap_or_else(|_| profile.content.clone());
    assert_eq!(&profile[36..40], b"acsp");
    let mut fonts = 0;
    for dict in doc
        .objects
        .values()
        .filter_map(|object| object.as_dict().ok())
    {
        if !dict.has_type(b"Font") || dict.has(b"DescendantFonts") {
            continue;
        }
        let descriptor = dict
            .get(b"FontDescriptor")
            .ok()
            .and_then(|descriptor| super::common::get_dict(&doc, descriptor));
        assert!(
            descriptor.is_some_and(|descriptor| {
                descriptor.has(b"FontFile")
                    || descriptor.has(b"FontFile2")
                    || descriptor.has(b"FontFile3")
            }),
            "{dict:?}"
        );
        fonts += 1;
    }
    assert!(fonts > 0);
    let kept = text_of(archived);
    for word in source_text.split_whitespace() {
        assert!(kept.contains(word), "{word} was lost: {kept}");
    }
}

#[test]
fn archives_to_pdfa_rules_without_losing_fonts_or_text() {
    let dir = tempfile::tempdir().unwrap();
    let fonts = dir.path().join("fonts.pdf");
    font_fixture(&fonts);
    let plain = fixture(dir.path(), "plain.pdf", 2);
    let locked = dir.path().join("locked.pdf");
    run(
        "pdf-protect",
        json!({ "input": s(&plain), "user_password": "open sesame", "output": s(&locked) }),
    );
    let mac = cfg!(target_os = "macos");
    for (input, source, password, pages, vector_pictures) in [
        (&fonts, &fonts, None, 3, if mac { 1 } else { 3 }),
        (
            &locked,
            &plain,
            Some("open sesame"),
            2,
            if mac { 0 } else { 2 },
        ),
    ] {
        let source_text = text_of(source);
        assert!(source_text.contains("words") || source_text.contains("Page 2"));
        for (mode, pictures) in [("vector", vector_pictures), ("flatten", pages)] {
            let archived = dir.path().join(format!("{pages}-{mode}.pdf"));
            let mut args = json!({ "input": s(input), "mode": mode, "output": s(&archived) });
            if let Some(password) = password {
                args["password"] = json!(password);
            }
            let result = run("pdf-to-pdfa", args);
            assert_eq!(result.data["written_to"], "PDF/A-2b rules");
            assert_eq!(result.data["pages"], pages);
            assert_eq!(result.data["pages_flattened"], pictures, "{}", result.text);
            assert_eq!(result.data["fonts_not_embedded"], json!([]));
            for claim in ["valid", "certif", "complian"] {
                assert!(
                    !result.text.to_lowercase().contains(claim),
                    "{}",
                    result.text
                );
            }
            assert_follows_pdfa_rules(&archived, &source_text);
        }
    }
}

#[test]
fn pictures_of_turned_pages_stay_searchable() {
    let dir = tempfile::tempdir().unwrap();
    let plain = fixture(dir.path(), "plain.pdf", 1);
    for degrees in [90, 180, 270] {
        let turned = dir.path().join(format!("turned-{degrees}.pdf"));
        let mut doc = Document::load(&plain).unwrap();
        let page = doc.get_pages()[&1];
        doc.get_dictionary_mut(page).unwrap().set("Rotate", degrees);
        doc.save(&turned).unwrap();
        let source = text_of(&turned);
        assert!(source.contains("Page 1"), "{source}");
        let archived = dir.path().join(format!("archived-{degrees}.pdf"));
        run(
            "pdf-to-pdfa",
            json!({ "input": s(&turned), "mode": "flatten", "output": s(&archived) }),
        );
        assert_follows_pdfa_rules(&archived, &source);
        let redacted = dir.path().join(format!("redacted-{degrees}.pdf"));
        run(
            "pdf-redact",
            json!({ "input": s(&turned), "terms": ["Page"], "searchable": true, "output": s(&redacted) }),
        );
        let left = text_of(&redacted);
        assert!(!left.contains("Page"), "{degrees}: {left}");
        assert!(left.contains('1'), "{degrees}: {left}");
    }
}

#[test]
fn detects_the_same_fields_however_the_page_is_turned() {
    let dir = tempfile::tempdir().unwrap();
    let plain = fixture(dir.path(), "plain.pdf", 1);
    let mut upright: Option<Vec<Vec<i64>>> = None;
    for degrees in [0, 90, 180, 270] {
        let turned = dir.path().join(format!("blank-{degrees}.pdf"));
        let mut doc = Document::load(&plain).unwrap();
        let page = doc.get_pages()[&1];
        let content =
            b"BT /F1 12 Tf 72 600 Td (Name: __________) Tj 0 -40 Td (Agree: [ ] yes) Tj ET";
        let contents = doc.add_object(Stream::new(dictionary! {}, content.to_vec()));
        let dict = doc.get_dictionary_mut(page).unwrap();
        dict.set("Contents", contents);
        dict.set("Rotate", degrees);
        doc.save(&turned).unwrap();
        let found = dir.path().join(format!("found-{degrees}.pdf"));
        let result = run(
            "pdf-forms",
            json!({ "input": s(&turned), "detect": true, "output": s(&found) }),
        );
        assert_eq!(result.data["created"], 2, "{degrees}");
        let doc = Document::load(&found).unwrap();
        let mut rects: Vec<Vec<i64>> = doc
            .objects
            .values()
            .filter_map(|object| object.as_dict().ok())
            .filter(|dict| dict.has(b"FT") && dict.has(b"Rect"))
            .map(|dict| {
                dict.get(b"Rect")
                    .unwrap()
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|edge| edge.as_float_f64().unwrap().round() as i64)
                    .collect()
            })
            .collect();
        rects.sort();
        assert_eq!(rects.len(), 2, "{degrees}");
        assert_eq!(
            &rects,
            upright.get_or_insert_with(|| rects.clone()),
            "{degrees}"
        );
    }
}

#[test]
fn draws_lines_and_arrows_and_lists_annotation_geometry() {
    let dir = tempfile::tempdir().unwrap();
    let plain = fixture(dir.path(), "plain.pdf", 1);
    let marked = dir.path().join("marked.pdf");
    run(
        "pdf-annotate",
        json!({
            "input": s(&plain),
            "annotations": [
                { "type": "arrow", "page": 1, "from": [100, 100], "to": [300, 200], "width": 3, "color": "#0055ff" },
                { "type": "line", "page": 1, "from": [50, 500], "to": [250, 500] },
                { "type": "ink", "page": 1, "paths": [[[80, 300], [140, 330]]] },
                { "type": "highlight", "page": 1, "rects": [[72, 200, 180, 12]] },
                { "type": "rectangle", "page": 1, "x": 60, "y": 80, "width": 200, "height": 40, "fill": "#ffe066" }
            ],
            "output": s(&marked),
        }),
    );
    let listed = run(
        "pdf-annotate",
        json!({ "input": s(&marked), "action": "list" }),
    );
    let items = listed.data["annotations"].as_array().unwrap();
    let arrow = &items[0];
    assert_eq!(arrow["type"], "line");
    assert_eq!(arrow["from"], json!([100.0, 100.0]));
    assert_eq!(arrow["to"], json!([300.0, 200.0]));
    assert_eq!(arrow["ends"], json!(["None", "ClosedArrow"]));
    assert_eq!(arrow["border_width"], 3.0);
    assert!(items[1].get("ends").is_none());
    assert_eq!(items[2]["paths"], json!([[[80.0, 300.0], [140.0, 330.0]]]));
    assert_eq!(items[3]["rects"], json!([[72.0, 200.0, 180.0, 12.0]]));
    assert_eq!(items[4]["fill"], "#ffe066");
}

#[test]
fn adds_form_fields_by_hand_and_by_finding_blanks() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("blank.pdf");
    run(
        "text-to-pdf",
        json!({ "text": "Name: ____________\n[ ] I agree", "output": s(&source) }),
    );
    let found = dir.path().join("found.pdf");
    let result = run(
        "pdf-forms",
        json!({ "input": s(&source), "detect": true, "output": s(&found) }),
    );
    assert_eq!(result.data["created"], 2, "{}", result.text);
    let listed = run("pdf-forms", json!({ "input": s(&found) }));
    let kinds: Vec<&str> = listed.data["fields"]
        .as_array()
        .unwrap()
        .iter()
        .map(|field| field["type"].as_str().unwrap())
        .collect();
    assert_eq!(kinds, ["text", "checkbox"]);
    let again = dir.path().join("again.pdf");
    let twice = run(
        "pdf-forms",
        json!({ "input": s(&found), "detect": true, "output": s(&again) }),
    );
    assert_eq!(twice.data["created"], 0);
    let added = dir.path().join("added.pdf");
    run(
        "pdf-forms",
        json!({
            "input": s(&found),
            "fields": [{ "type": "dropdown", "page": 1, "x": 300, "y": 600, "width": 120, "height": 20, "name": "plan", "options": "Basic, Pro" }],
            "output": s(&added),
        }),
    );
    let filled = dir.path().join("filled.pdf");
    let done = run(
        "pdf-forms",
        json!({ "input": s(&added), "values": { "plan": "Pro", "Field 1": "Ada", "Check 1": true }, "output": s(&filled) }),
    );
    assert_eq!(done.data["fields_filled"], 3);
    let listed = run("pdf-forms", json!({ "input": s(&filled) }));
    assert_eq!(
        listed.data["fields"][2]["widgets"][0]["box"],
        json!([300.0, 600.0, 120.0, 20.0])
    );
}

#[test]
fn lays_out_words_and_characters_as_displayed() {
    let dir = tempfile::tempdir().unwrap();
    let plain = fixture(dir.path(), "plain.pdf", 2);
    let layout = run(
        "pdf-text-layout",
        json!({ "input": s(&plain), "chars": true }),
    );
    assert_eq!(layout.data["words"], 4);
    let page = &layout.data["pages"][1];
    assert_eq!(page["page"], 2);
    assert_eq!(
        (page["width"].clone(), page["height"].clone()),
        (json!(612.0), json!(792.0))
    );
    let line = &page["lines"][0];
    assert_eq!(line["text"], "Page 2");
    let word = &line["words"][0];
    assert_eq!(word["text"], "Page");
    assert_eq!(word["size"], 36.0);
    assert_eq!(word["bold"], false);
    let [x, y, width, height] = [0, 1, 2, 3].map(|i| word["box"][i].as_f64().unwrap());
    assert!((x - 72.0).abs() < 0.01, "{x}");
    assert!((y - (92.0 - 0.9 * 36.0)).abs() < 0.01, "{y}");
    assert!(width > 60.0 && width < 100.0 && height > 40.0, "{word}");
    let chars = word["chars"].as_array().unwrap();
    assert_eq!(chars.len(), 4);
    assert!(chars[1][0].as_f64().unwrap() > chars[0][0].as_f64().unwrap());
    let rotated = dir.path().join("rotated.pdf");
    run(
        "pdf-rotate",
        json!({ "input": s(&plain), "angle": "90", "output": s(&rotated) }),
    );
    let turned = run(
        "pdf-text-layout",
        json!({ "input": s(&rotated), "pages": "1" }),
    );
    let page = &turned.data["pages"][0];
    assert_eq!(page["rotation"], 90);
    assert_eq!(
        (page["width"].clone(), page["height"].clone()),
        (json!(792.0), json!(612.0))
    );
    let word = &page["lines"][0]["words"][0];
    assert!(word.get("chars").is_none());
    assert_eq!(page["lines"][0]["angle"], 90);
    let [x, y, width, height] = [0, 1, 2, 3].map(|i| word["box"][i].as_f64().unwrap());
    assert!(height > width, "{word}");
    assert!(x > 600.0 && y > 60.0 && y < 80.0, "{word}");
}

#[test]
fn corrupt_and_truncated_files_fail_cleanly() {
    let dir = tempfile::tempdir().unwrap();
    let good = fixture(dir.path(), "good.pdf", 3);
    let bytes = std::fs::read(&good).unwrap();
    let truncated = dir.path().join("truncated.pdf");
    std::fs::write(&truncated, &bytes[..bytes.len() / 3]).unwrap();
    let garbage = dir.path().join("garbage.pdf");
    std::fs::write(&garbage, b"%PDF-1.7\nthis is not really a pdf\n").unwrap();
    let text = dir.path().join("notes.pdf");
    std::fs::write(&text, b"just some text").unwrap();
    let empty = dir.path().join("empty.pdf");
    std::fs::write(&empty, b"").unwrap();
    let out = dir.path().join("out.pdf");
    for bad in [&truncated, &garbage, &text, &empty] {
        for (tool, extra) in [
            ("pdf-info", json!({})),
            ("pdf-to-text", json!({})),
            ("pdf-to-markdown", json!({})),
            ("pdf-search", json!({ "query": "page" })),
            ("pdf-links", json!({})),
            ("pdf-bookmarks", json!({})),
            ("pdf-forms", json!({})),
            ("pdf-rotate", json!({ "output": s(&out) })),
            ("pdf-compress", json!({ "output": s(&out) })),
            (
                "pdf-to-image",
                json!({ "output": s(&dir.path().join("img")) }),
            ),
            (
                "pdf-split",
                json!({ "mode": "each", "output": s(&dir.path().join("parts")) }),
            ),
        ] {
            let mut args = extra.as_object().cloned().unwrap();
            args.insert("input".to_owned(), json!(s(bad)));
            let result = std::panic::catch_unwind(|| try_run(tool, Value::Object(args)));
            let result = result.unwrap_or_else(|_| panic!("{tool} panicked on {}", bad.display()));
            if bad != &truncated {
                let message = unsupported_message(result);
                assert!(!message.is_empty(), "{tool}");
            }
        }
    }
    let message = unsupported_message(try_run(
        "pdf-merge",
        json!({ "input": [s(&good), s(&text)], "output": s(&out) }),
    ));
    assert!(message.contains("not a PDF"), "{message}");
}

#[test]
fn unicode_paths_work() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("résumé 文件");
    std::fs::create_dir_all(&folder).unwrap();
    let input = fixture(&folder, "报告 ü.pdf", 3);
    let parts = folder.join("分割");
    let result = run(
        "pdf-split",
        json!({ "input": s(&input), "mode": "each", "output": s(&parts) }),
    );
    assert_eq!(result.files.len(), 3);
    assert!(
        result.files[0]
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("报告 ü-page-1")
    );
    let merged = folder.join("合并 ✓.pdf");
    run(
        "pdf-merge",
        json!({ "input": [s(&result.files[2]), s(&input)], "output": s(&merged) }),
    );
    assert_eq!(
        page_texts(&merged),
        ["Page 3", "Page 1", "Page 2", "Page 3"]
    );
    let markdown = folder.join("笔记.md");
    run(
        "pdf-to-markdown",
        json!({ "input": s(&merged), "output": s(&markdown) }),
    );
    assert!(
        std::fs::read_to_string(&markdown)
            .unwrap()
            .contains("Page 3")
    );
}

#[test]
fn search_reports_pages_and_lines() {
    let dir = tempfile::tempdir().unwrap();
    let five = fixture(dir.path(), "five.pdf", 5);
    let result = run(
        "pdf-search",
        json!({ "input": s(&five), "query": "Page 3" }),
    );
    assert_eq!(result.data["matches"], 1);
    assert_eq!(result.data["pages"], json!([3]));
    assert_eq!(result.data["results"][0]["line"], 1);
    assert_eq!(result.data["results"][0]["column"], 1);
    let result = run("pdf-search", json!({ "input": s(&five), "query": "page" }));
    assert_eq!(result.data["matches"], 5);
    let result = run(
        "pdf-search",
        json!({ "input": s(&five), "query": "page", "case_sensitive": true }),
    );
    assert_eq!(result.data["matches"], 0);
    assert!(result.text.starts_with("0 matches"));
    let result = run(
        "pdf-search",
        json!({ "input": s(&five), "query": "Pag", "whole_word": true }),
    );
    assert_eq!(result.data["matches"], 0);
    let result = run(
        "pdf-search",
        json!({ "input": s(&five), "query": "Page [24]", "regex": true }),
    );
    assert_eq!(result.data["pages"], json!([2, 4]));
    let result = run(
        "pdf-search",
        json!({ "input": s(&five), "query": "a", "limit": 2 }),
    );
    assert_eq!(result.data["matches"], 2);
    assert_eq!(result.data["truncated"], true);
    let result = run(
        "pdf-search",
        json!({ "input": s(&five), "query": "page", "pages": "4-5" }),
    );
    assert_eq!(result.data["pages"], json!([4, 5]));
    let message = invalid_message(try_run(
        "pdf-search",
        json!({ "input": s(&five), "query": "(", "regex": true }),
    ));
    assert!(message.contains("regular expression"), "{message}");
    let result = run("pdf-search", json!({ "input": s(&five), "query": "(" }));
    assert_eq!(result.data["matches"], 0);
}

fn guide(dir: &Path, markdown: &str) -> PathBuf {
    let out = dir.join("guide.pdf");
    run(
        "markdown-to-pdf",
        json!({ "text": markdown, "output": s(&out) }),
    );
    out
}

#[test]
fn links_and_bookmarks_come_from_markdown() {
    let dir = tempfile::tempdir().unwrap();
    let path = guide(
        dir.path(),
        "# Guide\n\nSee [the site](https://example.com/a) and www.kimoyo.test.\n\n## Setup\n\n### Linux\n\nText.\n\n## Usage\n\nMore.\n",
    );
    let links = run("pdf-links", json!({ "input": s(&path) }));
    assert_eq!(links.data["web"], 1);
    assert_eq!(links.data["urls"], json!(["https://example.com/a"]));
    let links = run("pdf-links", json!({ "input": s(&path), "text_urls": true }));
    assert_eq!(
        links.data["urls"],
        json!(["https://example.com/a", "www.kimoyo.test"])
    );
    let marks = run("pdf-bookmarks", json!({ "input": s(&path) }));
    let levels: Vec<(i64, String)> = marks.data["bookmarks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| {
            (
                m["level"].as_i64().unwrap(),
                m["title"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    assert_eq!(
        levels,
        [
            (1, "Guide".to_owned()),
            (2, "Setup".to_owned()),
            (3, "Linux".to_owned()),
            (2, "Usage".to_owned()),
        ]
    );
    let top = run(
        "pdf-bookmarks",
        json!({ "input": s(&path), "max_level": 2 }),
    );
    assert_eq!(top.data["count"], 3);
    let mut long = String::new();
    for index in 1..=40 {
        long.push_str(&format!(
            "## Section {index}\n\n{}\n\n",
            "Words to fill the page. ".repeat(40)
        ));
    }
    let path = guide(dir.path(), &long);
    let marks = run("pdf-bookmarks", json!({ "input": s(&path) }));
    let items = marks.data["bookmarks"].as_array().unwrap();
    assert_eq!(items.len(), 40);
    let pages: Vec<i64> = items.iter().map(|m| m["page"].as_i64().unwrap()).collect();
    assert_eq!(pages[0], 1);
    assert!(pages.windows(2).all(|w| w[0] <= w[1]), "{pages:?}");
    assert_eq!(*pages.last().unwrap() as usize, page_count(&path));
    let plain = fixture(dir.path(), "plain.pdf", 2);
    assert_eq!(
        run("pdf-bookmarks", json!({ "input": s(&plain) })).text,
        "No bookmarks"
    );
}

#[test]
fn internal_links_resolve_to_pages() {
    let dir = tempfile::tempdir().unwrap();
    let path = fixture(dir.path(), "nav.pdf", 3);
    let mut doc = Document::load(&path).unwrap();
    let pages: Vec<_> = doc.get_pages().into_values().collect();
    let direct = doc.add_object(dictionary! {
        "Type" => "Annot",
        "Subtype" => "Link",
        "Rect" => vec![0.into(), 0.into(), 10.into(), 10.into()],
        "Dest" => vec![Object::Reference(pages[2]), "Fit".into()],
    });
    let named = doc.add_object(dictionary! {
        "Type" => "Annot",
        "Subtype" => "Link",
        "Rect" => vec![0.into(), 20.into(), 10.into(), 30.into()],
        "A" => dictionary! { "S" => "GoTo", "D" => Object::string_literal("intro") },
    });
    doc.get_dictionary_mut(pages[0]).unwrap().set(
        "Annots",
        vec![Object::Reference(direct), Object::Reference(named)],
    );
    let catalog_id = doc.trailer.get(b"Root").unwrap().as_reference().unwrap();
    doc.get_dictionary_mut(catalog_id).unwrap().set(
        "Names",
        dictionary! { "Dests" => dictionary! { "Names" => vec![Object::string_literal("intro"), Object::Array(vec![Object::Reference(pages[1]), "Fit".into()])] } },
    );
    doc.save(&path).unwrap();
    let links = run("pdf-links", json!({ "input": s(&path) }));
    assert_eq!(links.data["internal"], 2);
    let targets: Vec<i64> = links.data["links"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l["target_page"].as_i64().unwrap())
        .collect();
    assert_eq!(targets, [3, 2]);
}

#[test]
fn forms_list_fill_and_flatten() {
    let dir = tempfile::tempdir().unwrap();
    let form = dir.path().join("form.pdf");
    form_fixture(&form);
    let listed = run("pdf-forms", json!({ "input": s(&form) }));
    let kinds: Vec<(String, String)> = listed.data["fields"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| {
            (
                f["name"].as_str().unwrap().to_owned(),
                f["type"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    assert_eq!(
        kinds,
        [
            ("name".to_owned(), "text".to_owned()),
            ("email".to_owned(), "text".to_owned()),
            ("agree".to_owned(), "checkbox".to_owned()),
            ("plan".to_owned(), "dropdown".to_owned()),
        ]
    );
    assert_eq!(listed.data["fields"][3]["options"], json!(["Basic", "Pro"]));
    assert_eq!(
        listed.data["fields"][0]["widgets"],
        json!([{ "page": 1, "box": [160.0, 92.0, 240.0, 20.0] }])
    );
    let filled = dir.path().join("filled.pdf");
    let result = run(
        "pdf-forms",
        json!({ "input": s(&form), "values": { "name": "Ada (Countess) Lovelace", "agree": true, "plan": "Pro" }, "output": s(&filled) }),
    );
    assert_eq!(result.data["fields_filled"], 3);
    let again = run("pdf-forms", json!({ "input": s(&filled) }));
    assert_eq!(again.data["fields"][0]["value"], "Ada (Countess) Lovelace");
    assert_eq!(again.data["fields"][1]["value"], Value::Null);
    assert_eq!(again.data["fields"][2]["value"], "Yes");
    assert_eq!(again.data["fields"][3]["value"], "Pro");
    let doc = Document::load(&filled).unwrap();
    let catalog = doc.catalog().unwrap();
    let acro = super::common::get_dict(&doc, catalog.get(b"AcroForm").unwrap()).unwrap();
    assert!(acro.get(b"NeedAppearances").unwrap().as_bool().unwrap());
    let flat = dir.path().join("flat.pdf");
    let result = run(
        "pdf-flatten",
        json!({ "input": s(&filled), "output": s(&flat) }),
    );
    assert_eq!(result.data["form_removed"], true);
    let text = text_of(&flat);
    assert!(text.contains("Ada (Countess) Lovelace"), "{text}");
    assert!(text.contains("Pro"), "{text}");
    let unchecked = dir.path().join("off.pdf");
    run(
        "pdf-forms",
        json!({ "input": s(&filled), "values": { "agree": false }, "output": s(&unchecked) }),
    );
    assert_eq!(
        run("pdf-forms", json!({ "input": s(&unchecked) })).data["fields"][2]["value"],
        "Off"
    );
    for (values, needle) in [
        (json!({ "nope": "x" }), "no field named"),
        (json!({ "plan": "Gold" }), "not an option"),
        (json!({ "agree": 3 }), "true or false"),
        (json!({ "name": ["a"] }), "text value"),
        (json!(["name"]), "must be an object"),
    ] {
        let message = invalid_message(try_run(
            "pdf-forms",
            json!({ "input": s(&form), "values": values, "output": s(&dir.path().join("bad.pdf")) }),
        ));
        assert!(message.contains(needle), "{message}");
    }
    let plain = fixture(dir.path(), "plain.pdf", 1);
    assert_eq!(
        run("pdf-forms", json!({ "input": s(&plain) })).text,
        "No form fields"
    );
    let message = unsupported_message(try_run(
        "pdf-forms",
        json!({ "input": s(&plain), "values": { "a": "b" }, "output": s(&dir.path().join("p.pdf")) }),
    ));
    assert!(message.contains("no form fields"), "{message}");
}

#[test]
fn markdown_round_trips_through_pdf() {
    let dir = tempfile::tempdir().unwrap();
    let path = guide(
        dir.path(),
        "# Release notes\n\nThe first paragraph of the release.\n\n## Added\n\n- Faster sync\n- Offline mode\n\n## Fixed\n\nA crash.\n",
    );
    let result = run("pdf-to-markdown", json!({ "input": s(&path) }));
    let markdown = result.text;
    assert!(markdown.starts_with("# Release notes\n\n"), "{markdown}");
    assert!(markdown.contains("\n## Added\n"), "{markdown}");
    assert!(
        markdown.contains("- Faster sync\n- Offline mode"),
        "{markdown}"
    );
    assert!(markdown.contains("\n## Fixed\n\nA crash."), "{markdown}");
    assert_eq!(result.data["headings"], 3);
}

#[test]
fn html_becomes_a_pdf() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("page.pdf");
    let html = "<!doctype html><html><head><title>Fish &amp; Chips</title><style>p{color:red}</style><script>alert(1)</script></head><body><h1>Menu</h1><ul><li>Cod</li><li>Haddock</li></ul><table><tr><th>Item</th><th>Price</th></tr><tr><td>Peas</td><td>2</td></tr></table><p>Visit <a href=\"https://example.com/menu\">us</a>.</p></body></html>";
    let result = run("html-to-pdf", json!({ "text": html, "output": s(&out) }));
    assert_eq!(result.data["pages"], 1);
    let text = text_of(&out);
    for needle in ["Menu", "Cod", "Haddock", "Peas"] {
        assert!(text.contains(needle), "{needle} missing: {text}");
    }
    assert!(!text.contains("alert"), "{text}");
    let info = run("pdf-info", json!({ "input": s(&out) }));
    assert!(info.text.contains("Fish & Chips"), "{}", info.text);
    let links = run("pdf-links", json!({ "input": s(&out) }));
    assert_eq!(links.data["urls"], json!(["https://example.com/menu"]));
    invalid_message(try_run(
        "html-to-pdf",
        json!({ "text": "<p></p>", "output": s(&out) }),
    ));
}

fn noise(width: u32, height: u32, seed: u32) -> Vec<u8> {
    let mut state = seed;
    (0..width * height * 3)
        .map(|index| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let smooth = (index / 3 % width + index / 3 / width) as u8;
            smooth.wrapping_add((state >> 28) as u8)
        })
        .collect()
}

fn image_pdf(path: &Path) {
    let mut doc = Document::with_version("1.7");
    let pages_id = doc.new_object_id();
    let (w, h) = (2400u32, 1800u32);
    let alpha: Vec<u8> = (0..w * h)
        .map(|i| if i % w < w / 2 { 255 } else { 128 })
        .collect();
    let mut mask = Stream::new(
        dictionary! { "Type" => "XObject", "Subtype" => "Image", "Width" => w, "Height" => h, "ColorSpace" => "DeviceGray", "BitsPerComponent" => 8 },
        alpha,
    );
    mask.compress().unwrap();
    let mask = doc.add_object(mask);
    let mut ids = Vec::new();
    for with_mask in [true, false, false] {
        let mut dict = dictionary! { "Type" => "XObject", "Subtype" => "Image", "Width" => w, "Height" => h, "ColorSpace" => "DeviceRGB", "BitsPerComponent" => 8 };
        if with_mask {
            dict.set("SMask", mask);
        }
        let mut stream = Stream::new(dict, noise(w, h, 7));
        stream.compress().unwrap();
        ids.push(doc.add_object(stream));
    }
    let mut kids = Vec::new();
    for id in &ids {
        let content = doc.add_object(Stream::new(
            dictionary! {},
            b"q 144 0 0 108 72 600 cm /Im1 Do Q".to_vec(),
        ));
        kids.push(Object::Reference(doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "Contents" => content,
            "Resources" => dictionary! { "XObject" => dictionary! { "Im1" => *id } },
        })));
    }
    doc.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages",
            "Kids" => kids,
            "Count" => 3,
            "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
        }),
    );
    let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
    doc.trailer.set("Root", catalog);
    doc.save(path).unwrap();
}

fn image_sizes(path: &Path) -> Vec<(i64, i64, bool)> {
    let doc = Document::load(path).unwrap();
    let mut sizes: Vec<(i64, i64, bool)> = doc
        .objects
        .values()
        .filter_map(|o| o.as_stream().ok())
        .filter(|st| st.dict.get(b"Subtype").and_then(Object::as_name).ok() == Some(&b"Image"[..]))
        .map(|st| {
            (
                st.dict.get(b"Width").unwrap().as_i64().unwrap(),
                st.dict.get(b"Height").unwrap().as_i64().unwrap(),
                st.dict.has(b"SMask"),
            )
        })
        .collect();
    sizes.sort_unstable();
    sizes
}

#[test]
fn compress_downsamples_images_by_dpi() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("photos.pdf");
    image_pdf(&source);
    let original = std::fs::metadata(&source).unwrap().len();
    let lossless = dir.path().join("lossless.pdf");
    let result = run(
        "pdf-compress",
        json!({ "input": s(&source), "level": "lossless", "output": s(&lossless) }),
    );
    assert_eq!(result.data["duplicate_streams_merged"], 3);
    assert_eq!(
        image_sizes(&lossless),
        [(2400, 1800, false), (2400, 1800, false), (2400, 1800, true)]
    );
    let balanced = dir.path().join("balanced.pdf");
    let result = run(
        "pdf-compress",
        json!({ "input": s(&source), "output": s(&balanced) }),
    );
    let sizes = image_sizes(&balanced);
    assert_eq!(sizes.len(), 3, "{sizes:?}");
    for (w, h, _) in &sizes {
        assert_eq!((*w, *h), (300, 225), "{sizes:?}");
    }
    let after = result.data["compressed_bytes"].as_u64().unwrap();
    assert!(after * 20 < original, "{after} vs {original}");
    let strong = dir.path().join("strong.pdf");
    let result = run(
        "pdf-compress",
        json!({ "input": s(&source), "level": "strong", "output": s(&strong) }),
    );
    for (w, h, _) in image_sizes(&strong) {
        assert_eq!((w, h), (220, 165));
    }
    assert!(result.data["compressed_bytes"].as_u64().unwrap() < after);
    let rendered = run(
        "pdf-to-image",
        json!({ "input": s(&strong), "pages": "1", "dpi": 36, "output": s(&dir.path().join("p.png")) }),
    );
    assert_eq!(rendered.files.len(), 1);
    assert_eq!(page_count(&strong), 3);
}

#[test]
fn compress_keeps_text_documents_intact() {
    let dir = tempfile::tempdir().unwrap();
    let source = fixture(dir.path(), "text.pdf", 4);
    for level in ["lossless", "balanced", "strong"] {
        let out = dir.path().join(format!("{level}.pdf"));
        let result = run(
            "pdf-compress",
            json!({ "input": s(&source), "level": level, "output": s(&out) }),
        );
        assert_eq!(result.data["images_recompressed"], 0);
        assert_eq!(page_texts(&out), ["Page 1", "Page 2", "Page 3", "Page 4"]);
    }
}

#[test]
fn images_to_pdf_reads_formats_without_magic_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let picture =
        image::RgbImage::from_fn(30, 20, |x, y| image::Rgb([x as u8 * 8, y as u8 * 12, 90]));
    let mut inputs = Vec::new();
    for ext in ["tga", "pnm", "ff", "hdr", "dds", "qoi", "bmp"] {
        let path = dir.path().join(format!("p.{ext}"));
        let saved = match ext {
            "hdr" => image::DynamicImage::ImageRgb32F(
                image::DynamicImage::ImageRgb8(picture.clone()).to_rgb32f(),
            )
            .save(&path),
            "dds" => continue,
            "ff" => image::DynamicImage::ImageRgb8(picture.clone())
                .to_rgba16()
                .save(&path),
            _ => picture.save(&path),
        };
        saved.unwrap();
        inputs.push(s(&path));
    }
    let out = dir.path().join("all.pdf");
    let result = run(
        "images-to-pdf",
        json!({ "input": inputs, "output": s(&out) }),
    );
    assert_eq!(result.data["pages"], 6);
    let doc = Document::load(&out).unwrap();
    let id = doc.get_pages().into_values().next().unwrap();
    let mb = super::draw::media_box(&doc, id);
    assert!(
        (mb[2] - 22.5).abs() < 0.01 && (mb[3] - 15.0).abs() < 0.01,
        "{mb:?}"
    );
    let renamed = dir.path().join("p.dds");
    std::fs::write(&renamed, b"not an image at all").unwrap();
    let message = unsupported_message(try_run(
        "images-to-pdf",
        json!({ "input": [s(&renamed)], "output": s(&out) }),
    ));
    assert!(message.contains("not a supported image"), "{message}");
}

fn write_zip(path: &Path, parts: &[(&str, String)]) {
    use std::io::Write as _;
    let mut zip = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
    let options =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for (name, body) in parts {
        zip.start_file(*name, options).unwrap();
        zip.write_all(body.as_bytes()).unwrap();
    }
    zip.finish().unwrap();
}

fn workbook(path: &Path, sheets: &[(&str, &[&[&str]])]) {
    let main = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
    let office = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    let package = "http://schemas.openxmlformats.org/package/2006/relationships";
    let mut names = String::new();
    let mut links = String::new();
    let mut parts = Vec::new();
    for (index, (name, rows)) in sheets.iter().enumerate() {
        let id = index + 1;
        names.push_str(&format!(
            r#"<sheet name="{name}" sheetId="{id}" r:id="rId{id}"/>"#
        ));
        links.push_str(&format!(
            r#"<Relationship Id="rId{id}" Type="{office}/worksheet" Target="worksheets/sheet{id}.xml"/>"#
        ));
        let rows: Vec<String> = rows
            .iter()
            .enumerate()
            .map(|(row, cells)| {
                let cells: String = cells
                    .iter()
                    .enumerate()
                    .map(|(column, value)| {
                        let place = format!("{}{}", char::from(b'A' + column as u8), row + 1);
                        if value.parse::<f64>().is_ok() {
                            format!(r#"<c r="{place}"><v>{value}</v></c>"#)
                        } else {
                            format!(r#"<c r="{place}" t="inlineStr"><is><t>{value}</t></is></c>"#)
                        }
                    })
                    .collect();
                format!(r#"<row r="{}">{cells}</row>"#, row + 1)
            })
            .collect();
        parts.push((
            format!("xl/worksheets/sheet{id}.xml"),
            format!(
                r#"<worksheet xmlns="{main}"><sheetData>{}</sheetData></worksheet>"#,
                rows.concat()
            ),
        ));
    }
    let mut files = vec![
        (
            "_rels/.rels",
            format!(
                r#"<Relationships xmlns="{package}"><Relationship Id="rId1" Type="{office}/officeDocument" Target="xl/workbook.xml"/></Relationships>"#
            ),
        ),
        (
            "xl/workbook.xml",
            format!(
                r#"<workbook xmlns="{main}" xmlns:r="{office}"><sheets>{names}</sheets></workbook>"#
            ),
        ),
        (
            "xl/_rels/workbook.xml.rels",
            format!(r#"<Relationships xmlns="{package}">{links}</Relationships>"#),
        ),
    ];
    files.extend(
        parts
            .iter()
            .map(|(name, body)| (name.as_str(), body.clone())),
    );
    write_zip(path, &files);
}

fn print_sheet(input: &Path, extra: Value) -> (PathBuf, Output) {
    let out = input.with_extension("pdf");
    let mut args = json!({ "input": s(input), "output": s(&out) });
    args.as_object_mut()
        .unwrap()
        .extend(extra.as_object().cloned().unwrap());
    let output = run("spreadsheet-to-pdf", args);
    assert_eq!(output.files, [out.as_path()]);
    assert_eq!(output.data["pages"], page_count(&out));
    (out, output)
}

fn sheet_pages(path: &Path) -> Vec<String> {
    (1..=page_count(path))
        .map(|page| {
            run(
                "pdf-to-text",
                json!({ "input": s(path), "pages": page.to_string() }),
            )
            .text
            .replace("\n\n", "\n")
        })
        .collect()
}

fn found_at(path: &Path, page: usize, text: &str) -> [f64; 4] {
    let pdf = super::render::open_pdf(path, None).unwrap();
    let matcher = super::locate::matcher(&super::locate::Query {
        text,
        regex: false,
        case_sensitive: true,
        whole_word: false,
    })
    .unwrap();
    let hits = super::locate::page_text(&pdf.pages()[page], false).find(&matcher);
    assert_eq!(hits.len(), 1, "{text} on page {page}");
    super::locate::bounds(&hits[0].quads)
}

#[test]
fn prints_a_csv_as_a_table() {
    let dir = tempfile::tempdir().unwrap();
    let csv = dir.path().join("Prix d\u{e9}t\u{e9}.csv");
    std::fs::write(
        &csv,
        "item,price\napple,\"$1,234.50\"\n\"Zo\u{eb}, \"\"Z\"\"\",12%\n,,\n",
    )
    .unwrap();
    let (out, _) = print_sheet(&csv, json!({}));
    assert_eq!(
        sheet_pages(&out),
        ["item price\napple $1,234.50\nZo\u{eb}, \"Z\" 12%"]
    );
    assert_eq!(media_box(&out, 0), [0.0, 0.0, 595.28, 841.89]);
    let info = run("pdf-info", json!({ "input": s(&out) }));
    assert_eq!(info.data["metadata"]["title"], "Prix d\u{e9}t\u{e9}");
    let header = found_at(&out, 0, "item");
    let word = found_at(&out, 0, "apple");
    let long = found_at(&out, 0, "$1,234.50");
    let short = found_at(&out, 0, "12%");
    assert!((header[0] - 40.0).abs() < 1.5, "{header:?}");
    assert!((word[0] - 40.0).abs() < 1.5, "{word:?}");
    assert!(header[3] <= 841.89 - 42.0, "{header:?}");
    assert!(header[1] > word[1], "{header:?} {word:?}");
    assert!((long[2] - short[2]).abs() < 1.5, "{long:?} {short:?}");
    assert!(short[0] > long[0] + 20.0, "{long:?} {short:?}");
    let (out, _) = print_sheet(&csv, json!({ "page_size": "letter", "margin": 100 }));
    assert_eq!(media_box(&out, 0), [0.0, 0.0, 612.0, 792.0]);
    let header = found_at(&out, 0, "item");
    assert!((header[0] - 104.0).abs() < 1.5, "{header:?}");
    assert!(
        header[3] <= 692.0 && header[3] > 680.0,
        "{header:?} is not below the margin"
    );
}

#[test]
fn wide_sheets_turn_and_split_into_column_groups() {
    let dir = tempfile::tempdir().unwrap();
    let csv = dir.path().join("wide.csv");
    let table = |columns: usize| {
        (0..3)
            .map(|row| {
                (0..columns)
                    .map(|column| match row {
                        0 => format!("Heading for column {column:02}"),
                        _ => format!("r{row}c{column:02}"),
                    })
                    .collect::<Vec<_>>()
                    .join(",")
                    + "\n"
            })
            .collect::<String>()
    };
    std::fs::write(&csv, table(8)).unwrap();
    let (out, _) = print_sheet(&csv, json!({}));
    assert_eq!(page_count(&out), 1);
    assert_eq!(media_box(&out, 0), [0.0, 0.0, 841.89, 595.28]);
    std::fs::write(&csv, table(30)).unwrap();
    let (out, _) = print_sheet(&csv, json!({}));
    let pages = sheet_pages(&out);
    assert!(pages.len() > 2, "{}", pages.len());
    let mut next = 0;
    for (index, page) in pages.iter().enumerate() {
        assert_eq!(media_box(&out, index), [0.0, 0.0, 841.89, 595.28]);
        let columns: Vec<usize> = (0..30)
            .filter(|column| {
                let first = page.contains(&format!("r1c{column:02}"));
                let second = page.contains(&format!("r2c{column:02}"));
                assert_eq!(first, second, "{column} in {page}");
                first
            })
            .collect();
        assert_eq!(
            columns,
            (next..next + columns.len()).collect::<Vec<_>>(),
            "{page}"
        );
        assert_ne!(columns.len(), 0);
        next += columns.len();
        let first = found_at(&out, index, &format!("r1c{:02}", columns[0]));
        let last = found_at(&out, index, &format!("r1c{:02}", next - 1));
        assert!((first[0] - 40.0).abs() < 1.5, "{first:?}");
        assert!(last[2] <= 841.89 - 36.0, "{last:?}");
    }
    assert_eq!(next, 30);
}

#[test]
fn prints_every_sheet_with_cells_in_order() {
    let dir = tempfile::tempdir().unwrap();
    let book = dir.path().join("book.xlsx");
    workbook(
        &book,
        &[
            ("Stock", &[&["item", "count"], &["apple", "3.5"]]),
            ("Blank", &[]),
            ("Notes", &[&["note"], &["ripe"]]),
        ],
    );
    let (out, _) = print_sheet(&book, json!({}));
    assert_eq!(
        sheet_pages(&out),
        [
            "Stock\nitem count\napple 3.5".to_owned(),
            "Notes\nnote\nripe".to_owned()
        ]
    );
    workbook(&book, &[("Blank", &[]), ("Only", &[&["note"], &["ripe"]])]);
    let (out, _) = print_sheet(&book, json!({}));
    assert_eq!(sheet_pages(&out), ["note\nripe"]);
    let wide = ["a much longer heading than usual"; 5];
    workbook(&book, &[("Narrow", &[&["a"]]), ("Wide", &[&wide])]);
    let (out, _) = print_sheet(&book, json!({}));
    assert_eq!(media_box(&out, 0), [0.0, 0.0, 595.28, 841.89]);
    assert_eq!(media_box(&out, 1), [0.0, 0.0, 841.89, 595.28]);
}

#[test]
fn prints_an_opendocument_sheet() {
    let dir = tempfile::tempdir().unwrap();
    let ods = dir.path().join("book.ods");
    write_zip(
        &ods,
        &[
            (
                "mimetype",
                "application/vnd.oasis.opendocument.spreadsheet".to_owned(),
            ),
            (
                "META-INF/manifest.xml",
                r#"<manifest:manifest xmlns:manifest="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0"/>"#.to_owned(),
            ),
            (
                "content.xml",
                r#"<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0"><office:body><office:spreadsheet><table:table table:name="Fruit"><table:table-row><table:table-cell office:value-type="string"><text:p>pear</text:p></table:table-cell><table:table-cell office:value-type="float" office:value="7"><text:p>7</text:p></table:table-cell></table:table-row></table:table></office:spreadsheet></office:body></office:document-content>"#.to_owned(),
            ),
        ],
    );
    let (out, _) = print_sheet(&ods, json!({}));
    assert_eq!(sheet_pages(&out), ["pear 7"]);
}

#[test]
fn repeats_the_header_row_only_when_asked() {
    let dir = tempfile::tempdir().unwrap();
    let csv = dir.path().join("long.csv");
    let body: Vec<String> = (1..=150)
        .map(|row| format!("row {row:03},{row}\n"))
        .collect();
    std::fs::write(&csv, format!("name,total\n{}", body.concat())).unwrap();
    for (header_row, headed) in [(true, 5), (false, 1)] {
        let (out, _) = print_sheet(&csv, json!({ "header_row": header_row }));
        let pages = sheet_pages(&out);
        assert_eq!(pages.len(), 5);
        assert_eq!(
            pages
                .iter()
                .filter(|page| page.starts_with("name total\n"))
                .count(),
            headed
        );
        let rows: Vec<&str> = pages
            .iter()
            .flat_map(|page| page.lines())
            .filter(|line| line.starts_with("row "))
            .collect();
        let expected: Vec<String> = (1..=150).map(|row| format!("row {row:03} {row}")).collect();
        assert_eq!(rows, expected);
    }
    std::fs::write(&csv, "name,total\n").unwrap();
    let (out, _) = print_sheet(&csv, json!({}));
    assert_eq!(sheet_pages(&out), ["name total"]);
}

#[test]
fn wraps_long_cells_and_cuts_those_taller_than_a_page() {
    let dir = tempfile::tempdir().unwrap();
    let csv = dir.path().join("tall.csv");
    let words = "many words that wrap inside the column ".repeat(6);
    std::fs::write(&csv, format!("head,note\nfirst,{words}\nsecond,short\n")).unwrap();
    let (out, _) = print_sheet(&csv, json!({}));
    let text = text_of(&out);
    assert_eq!(text.matches("wrap").count(), 6, "{text}");
    assert!(!text.contains('\u{2026}'));
    assert!(found_at(&out, 0, "first")[1] > found_at(&out, 0, "second")[3] + 40.0);
    let huge = "word ".repeat(8000);
    std::fs::write(&csv, format!("{huge},note\n{huge},body\nlast,row\n")).unwrap();
    let (out, _) = print_sheet(&csv, json!({ "page_size": "a5", "margin": 144 }));
    let pages = sheet_pages(&out);
    assert_eq!(pages.len(), 2, "{pages:?}");
    assert_eq!(pages[0].matches('\u{2026}').count(), 2, "{}", pages[0]);
    assert!(pages[1].contains("last row"), "{}", pages[1]);
    for index in 0..2 {
        let bottom = found_at(&out, index, if index == 0 { "body" } else { "last" });
        assert!(bottom[1] >= 144.0, "{bottom:?}");
    }
}

#[test]
fn refuses_spreadsheets_without_cells() {
    let dir = tempfile::tempdir().unwrap();
    let csv = dir.path().join("empty.csv");
    let book = dir.path().join("empty.xlsx");
    std::fs::write(&csv, ",,\n,,\n").unwrap();
    workbook(&book, &[("One", &[]), ("Two", &[&["", ""]])]);
    for input in [&csv, &book] {
        assert_eq!(
            invalid_message(try_run("spreadsheet-to-pdf", json!({ "input": s(input) }))),
            "The spreadsheet has no cells to print."
        );
        assert!(!input.with_extension("pdf").exists());
    }
    std::fs::write(&book, "not a workbook").unwrap();
    let message = unsupported_message(try_run("spreadsheet-to-pdf", json!({ "input": s(&book) })));
    assert!(message.contains("could not be read as a spreadsheet"));
}
