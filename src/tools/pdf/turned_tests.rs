use std::path::{Path, PathBuf};

use image::RgbImage;
use lopdf::{Document, Object, Stream, dictionary};
use serde_json::{Value, json};

use super::draw::{Geometry, fmt, rect_object};
use super::tests::{run, s};

const WIDTH: f64 = 420.0;
const HEIGHT: f64 = 300.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Source {
    Page,
    Tree,
    TreeCropped,
}

const CASES: &[(i64, Source)] = &[
    (90, Source::Page),
    (180, Source::Page),
    (270, Source::Page),
    (-90, Source::Page),
    (450, Source::Page),
    (90, Source::Tree),
    (180, Source::Tree),
    (270, Source::Tree),
    (0, Source::TreeCropped),
    (90, Source::TreeCropped),
    (180, Source::TreeCropped),
    (270, Source::TreeCropped),
];

const WORDS: &str = "1 0 0 rg 40 250 60 20 re f 0 g \
BT /F1 20 Tf 40 210 Td (Public words stay) Tj ET \
BT /F1 20 Tf 40 170 Td (Call Agent Smith today) Tj ET \
BT /F1 14 Tf 40 130 Td (Name ________) Tj ET \
BT /F1 14 Tf 40 100 Td ([ ] Agree) Tj ET ";

fn page(path: &Path, degrees: i64, source: Source, drawing: &str) {
    let turned = degrees.rem_euclid(180) == 90;
    let (w, h) = if turned {
        (HEIGHT, WIDTH)
    } else {
        (WIDTH, HEIGHT)
    };
    let shown = [30.0, 40.0, 30.0 + w, 40.0 + h];
    let [a, b, c, d, e, f] = Geometry::new(shown, degrees.rem_euclid(360)).to_user();
    let matrix = [a, b, c, d, e, f].map(fmt).join(" ");
    let mut doc = Document::with_version("1.7");
    let pages_id = doc.new_object_id();
    let font = doc.add_object(dictionary! {
        "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica",
    });
    let content = doc.add_object(Stream::new(
        dictionary! {},
        format!("q {matrix} cm {drawing} Q").into_bytes(),
    ));
    let mut page = dictionary! {
        "Type" => "Page",
        "Parent" => pages_id,
        "Contents" => content,
        "Resources" => dictionary! { "Font" => dictionary! { "F1" => font } },
    };
    let mut tree = dictionary! { "Type" => "Pages", "Count" => 1 };
    match source {
        Source::Page => {
            page.set("MediaBox", rect_object(shown));
            page.set("Rotate", degrees);
        }
        Source::Tree => {
            tree.set("MediaBox", rect_object(shown));
            tree.set("Rotate", degrees);
        }
        Source::TreeCropped => {
            tree.set("MediaBox", rect_object([0.0, 0.0, 700.0, 700.0]));
            tree.set("CropBox", rect_object(shown));
            tree.set("Rotate", degrees);
        }
    }
    let page = doc.add_object(page);
    tree.set("Kids", vec![Object::Reference(page)]);
    doc.objects.insert(pages_id, Object::Dictionary(tree));
    let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
    doc.trailer.set("Root", catalog);
    doc.save(path).unwrap();
}

fn picture(path: &Path) -> RgbImage {
    let out = path.with_extension("png");
    run(
        "pdf-to-image",
        json!({ "input": s(path), "pages": "1", "dpi": 72, "output": s(&out) }),
    );
    let image = image::open(&out).unwrap().to_rgb8();
    std::fs::remove_file(out).unwrap();
    image
}

fn layout(path: &Path) -> Value {
    run(
        "pdf-text-layout",
        json!({ "input": s(path), "chars": true }),
    )
    .data["pages"][0]
        .clone()
}

fn assert_same_picture(upright: &RgbImage, turned: &RgbImage, label: &str) {
    assert_eq!(upright.dimensions(), turned.dimensions(), "{label}");
    let different = upright
        .pixels()
        .zip(turned.pixels())
        .filter(|(a, b)| (0..3).any(|c| a.0[c].abs_diff(b.0[c]) > 96))
        .count();
    assert!(different < 60, "{label}: {different} pixels differ");
}

fn assert_close(a: &Value, b: &Value, slack: f64, label: &str) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap(), y.as_f64().unwrap());
            assert!((x - y).abs() <= slack, "{label}: {x} and {y}");
        }
        (Value::Array(x), Value::Array(y)) => {
            assert_eq!(x.len(), y.len(), "{label}: {a} and {b}");
            for (index, (x, y)) in x.iter().zip(y).enumerate() {
                assert_close(x, y, slack, &format!("{label}[{index}]"));
            }
        }
        (Value::Object(x), Value::Object(y)) => {
            assert_eq!(
                x.keys().collect::<Vec<_>>(),
                y.keys().collect::<Vec<_>>(),
                "{label}"
            );
            for (key, value) in x {
                if key != "rotation" {
                    assert_close(value, &y[key], slack, &format!("{label}.{key}"));
                }
            }
        }
        _ => assert_eq!(a, b, "{label}"),
    }
}

fn same_on_every_turn(drawing: &str, slack: f64, make: &dyn Fn(&Path, &Path) -> Value) {
    let dir = tempfile::tempdir().unwrap();
    let build = |name: &str, degrees: i64, source: Source| -> (PathBuf, Value) {
        let input = dir.path().join(format!("{name}.pdf"));
        page(&input, degrees, source, drawing);
        let output = dir.path().join(format!("{name}-out.pdf"));
        let data = make(&input, &output);
        (output, data)
    };
    let (upright, wanted) = build("upright", 0, Source::Page);
    let (look, words) = (picture(&upright), layout(&upright));
    for (index, (degrees, source)) in CASES.iter().enumerate() {
        let label = format!("{degrees} {source:?}");
        let (output, data) = build(&index.to_string(), *degrees, *source);
        assert_same_picture(&look, &picture(&output), &label);
        assert_close(&words, &layout(&output), slack, &label);
        assert_close(&wanted, &data, slack, &label);
    }
}

fn tool(name: &str, args: &Value, input: &Path, output: &Path) -> Value {
    let mut args = args.clone();
    args["input"] = json!(s(input));
    args["output"] = json!(s(output));
    run(name, args).data
}

#[test]
fn text_layout_matches_what_the_page_shows() {
    same_on_every_turn(WORDS, 0.05, &|input, output| {
        std::fs::copy(input, output).unwrap();
        let shown = picture(input);
        let page = layout(input);
        assert_eq!(
            (page["width"].clone(), page["height"].clone()),
            (json!(WIDTH), json!(HEIGHT))
        );
        let boxes: Vec<[f64; 4]> = page["lines"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|line| line["words"].as_array().unwrap())
            .map(|word| [0, 1, 2, 3].map(|i| word["box"][i].as_f64().unwrap()))
            .collect();
        let inside = |[x, y, w, h]: &[f64; 4], px: u32, py: u32| {
            let (px, py) = (f64::from(px) + 0.5, f64::from(py) + 0.5);
            px > x - 1.5 && px < x + w + 1.5 && py > y - 1.0 && py < y + h + 1.0
        };
        let ink: Vec<(u32, u32)> = shown
            .enumerate_pixels()
            .filter(|(_, _, pixel)| pixel.0[0] < 128)
            .map(|(x, y, _)| (x, y))
            .collect();
        assert!(ink.len() > 500);
        for (x, y) in &ink {
            assert!(boxes.iter().any(|area| inside(area, *x, *y)), "{x} {y}");
        }
        for area in &boxes {
            assert!(ink.iter().any(|(x, y)| inside(area, *x, *y)), "{area:?}");
        }
        json!(null)
    });
}

#[test]
fn text_layout_follows_words_that_run_sideways() {
    let dir = tempfile::tempdir().unwrap();
    for degrees in [0, 90, 180, 270] {
        for source in [Source::Page, Source::Tree, Source::TreeCropped] {
            let path = dir.path().join("sideways.pdf");
            page(&path, degrees, source, "");
            let mut doc = Document::load(&path).unwrap();
            let id = doc.get_pages()[&1];
            doc.change_page_content(id, b"BT /F1 20 Tf 110 120 Td (Sideways) Tj ET".to_vec())
                .unwrap();
            doc.save(&path).unwrap();
            let shown = layout(&path);
            let line = &shown["lines"][0];
            assert_eq!(shown["rotation"], degrees);
            assert_eq!(line["text"], "Sideways");
            assert_eq!(line["angle"], degrees, "{degrees} {source:?}");
            let [bx, by, bw, bh] = [0, 1, 2, 3].map(|i| line["box"][i].as_f64().unwrap());
            let image = picture(&path);
            let ink: Vec<(u32, u32)> = image
                .enumerate_pixels()
                .filter(|(_, _, pixel)| pixel.0[0] < 128)
                .map(|(x, y, _)| (x, y))
                .collect();
            assert!(ink.len() > 100, "{degrees} {source:?}");
            for (px, py) in ink {
                let (px, py) = (f64::from(px) + 0.5, f64::from(py) + 0.5);
                assert!(
                    px > bx - 1.5 && px < bx + bw + 1.5 && py > by - 1.5 && py < by + bh + 1.5,
                    "{degrees} {source:?}: {px} {py} outside {line}"
                );
            }
        }
    }
}

#[test]
fn lines_and_arrows_land_where_they_are_asked_for() {
    same_on_every_turn(WORDS, 0.05, &|input, output| {
        tool(
            "pdf-annotate",
            &json!({ "annotations": [
                { "type": "arrow", "page": 1, "from": [250, 40], "to": [380, 90], "width": 4 },
                { "type": "line", "page": 1, "from": [260, 200], "to": [400, 280], "width": 3, "color": "#0000ff" },
                { "type": "highlight", "page": 1, "text": "Public" },
                { "type": "ink", "page": 1, "paths": [[[300, 150], [340, 170], [380, 150]]] },
                { "type": "rectangle", "page": 1, "x": 200, "y": 20, "width": 30, "height": 20 },
                { "type": "freetext", "page": 1, "x": 200, "y": 250, "width": 60, "height": 20, "text": "Note" }
            ] }),
            input,
            output,
        );
        let mut listed = run(
            "pdf-annotate",
            json!({ "input": s(output), "action": "list" }),
        )
        .data;
        for item in listed["annotations"].as_array_mut().unwrap() {
            for key in ["created", "modified", "id", "name"] {
                item.as_object_mut().unwrap().remove(key);
            }
        }
        listed["annotations"].clone()
    });
}

#[test]
fn form_fields_are_upright_and_stay_upright_when_filled() {
    same_on_every_turn(WORDS, 0.05, &|input, output| {
        let made = output.with_extension("made.pdf");
        let filled = output.with_extension("filled.pdf");
        tool(
            "pdf-forms",
            &json!({ "fields": [
                { "type": "text", "page": 1, "x": 250, "y": 40, "width": 120, "height": 22, "name": "city" },
                { "type": "multiline", "page": 1, "x": 250, "y": 80, "width": 120, "height": 60, "name": "notes" },
                { "type": "checkbox", "page": 1, "x": 250, "y": 160, "width": 18, "height": 18, "name": "agree" },
                { "type": "dropdown", "page": 1, "x": 250, "y": 200, "width": 120, "height": 22, "name": "plan", "options": ["Basic", "Pro"] }
            ] }),
            input,
            &made,
        );
        tool(
            "pdf-forms",
            &json!({ "values": { "city": "Paris", "notes": "one\ntwo", "agree": true, "plan": "Pro" } }),
            &made,
            &filled,
        );
        tool("pdf-flatten", &json!({}), &filled, output);
        let words = layout(output)["lines"].to_string();
        for typed in ["Paris", "one", "two", "Pro"] {
            assert!(words.contains(&format!("\"{typed}\"")), "{typed}: {words}");
        }
        run("pdf-forms", json!({ "input": s(&made) })).data
    });
}

#[test]
fn found_blanks_become_fields_that_read_like_their_line() {
    same_on_every_turn(WORDS, 0.05, &|input, output| {
        let made = output.with_extension("made.pdf");
        let filled = output.with_extension("filled.pdf");
        let found = tool("pdf-forms", &json!({ "detect": true }), input, &made);
        assert_eq!(found["created"], 2, "{found}");
        let fields = found["fields"].clone();
        let name = |kind: &str| {
            let items = fields.as_array().unwrap();
            let item = items.iter().find(|item| item["type"] == kind).unwrap();
            item["name"].as_str().unwrap().to_owned()
        };
        let values = json!({ name("text"): "Ada", name("checkbox"): true });
        tool("pdf-forms", &json!({ "values": values }), &made, &filled);
        tool("pdf-flatten", &json!({}), &filled, output);
        fields
    });
}

#[test]
fn watermarks_sit_at_the_same_spot() {
    for layout in [
        "top-left",
        "top-right",
        "bottom-left",
        "bottom-right",
        "center",
        "tiled",
    ] {
        same_on_every_turn(WORDS, 0.05, &|input, output| {
            tool(
                "pdf-watermark",
                &json!({ "text": "DRAFT", "layout": layout, "size": 20.0, "angle": 30.0, "opacity": 0.9 }),
                input,
                output,
            );
            json!(null)
        });
    }
}

#[test]
fn resizing_keeps_the_page_and_its_annotations_together() {
    for fit in ["fit", "fill"] {
        same_on_every_turn(WORDS, 0.4, &|input, output| {
            let noted = output.with_extension("noted.pdf");
            tool(
                "pdf-annotate",
                &json!({ "annotations": [
                    { "type": "arrow", "page": 1, "from": [150, 40], "to": [250, 90], "width": 4 },
                    { "type": "highlight", "page": 1, "text": "words" },
                    { "type": "freetext", "page": 1, "x": 180, "y": 240, "width": 90, "height": 20, "text": "Note here" }
                ] }),
                input,
                &noted,
            );
            tool(
                "pdf-resize",
                &json!({ "size": "a5", "orientation": "landscape", "fit": fit }),
                &noted,
                output,
            );
            let mut listed = run(
                "pdf-annotate",
                json!({ "input": s(output), "action": "list" }),
            )
            .data;
            for item in listed["annotations"].as_array_mut().unwrap() {
                for key in ["created", "modified", "id", "name"] {
                    item.as_object_mut().unwrap().remove(key);
                }
            }
            listed["annotations"].clone()
        });
    }
}

#[test]
fn pages_turned_into_pictures_keep_their_size_and_words() {
    for (name, args) in [
        ("pdf-grayscale", json!({})),
        ("pdf-compress", json!({ "level": "extreme" })),
        (
            "pdf-compress",
            json!({ "level": "extreme", "grayscale": true }),
        ),
        ("pdf-to-pdfa", json!({ "mode": "flatten" })),
        ("pdf-to-pdfa", json!({ "mode": "vector" })),
        ("pdf-repair", json!({})),
        ("pdf-merge", json!({})),
    ] {
        same_on_every_turn(WORDS, 0.6, &|input, output| {
            if name == "pdf-merge" {
                run(
                    name,
                    json!({ "input": [s(input), s(input)], "output": s(output) }),
                );
            } else {
                tool(name, &args, input, output);
            }
            let words = layout(output).to_string();
            assert!(words.contains("\"Smith\""), "{name} {args}: {words}");
            json!(null)
        });
    }
}

#[test]
fn searchable_redaction_covers_and_keeps_the_same_words() {
    same_on_every_turn(WORDS, 0.6, &|input, output| {
        let done = tool(
            "pdf-redact",
            &json!({
                "terms": ["agent smith"],
                "areas": [{ "page": 1, "x": 40, "y": 75, "width": 65, "height": 20 }],
                "searchable": true,
                "dpi": 144,
            }),
            input,
            output,
        );
        assert_eq!(done["problems"], json!([]), "{done}");
        let words = layout(output).to_string();
        for gone in ["Agent", "Smith", "Public"] {
            assert!(!words.contains(gone), "{gone}: {words}");
        }
        for kept in ["words", "Call", "today", "Agree"] {
            assert!(words.contains(&format!("\"{kept}\"")), "{kept}: {words}");
        }
        json!({ "matches": done["matches"], "pages": done["pages_redacted"] })
    });
}

#[test]
fn searchable_redaction_follows_words_that_run_sideways() {
    let dir = tempfile::tempdir().unwrap();
    for degrees in [0, 90, 180, 270] {
        for source in [Source::Page, Source::Tree, Source::TreeCropped] {
            let path = dir.path().join("sideways.pdf");
            page(&path, degrees, source, "");
            let mut doc = Document::load(&path).unwrap();
            let id = doc.get_pages()[&1];
            let text = b"BT /F1 18 Tf 60 120 Td (Keep Secret word) Tj 0 -30 Td (Next line) Tj ET";
            doc.change_page_content(id, text.to_vec()).unwrap();
            doc.save(&path).unwrap();
            let out = dir.path().join(format!("{degrees}-{source:?}.pdf"));
            tool(
                "pdf-redact",
                &json!({ "terms": ["secret"], "searchable": true, "dpi": 144 }),
                &path,
                &out,
            );
            let (before, after) = (layout(&path), layout(&out));
            let words = |shown: &Value| -> Vec<(String, Value)> {
                shown["lines"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .flat_map(|line| line["words"].as_array().unwrap())
                    .filter(|word| word["text"] != "Secret")
                    .map(|word| (word["text"].to_string(), word["box"].clone()))
                    .collect()
            };
            let (before, after) = (words(&before), words(&after));
            assert_eq!(before.len(), 4);
            assert_eq!(before.len(), after.len(), "{degrees} {source:?}: {after:?}");
            for ((text, wanted), (kept, found)) in before.iter().zip(&after) {
                assert_eq!(text, kept, "{degrees} {source:?}");
                assert_close(wanted, found, 6.0, &format!("{degrees} {source:?} {text}"));
            }
        }
    }
}
