use std::collections::HashMap;
use std::fs;
use std::io::{Read as _, Write as _};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::string::FromUtf8Error;
use std::sync::{Arc, Mutex, OnceLock};

use serde_json::{Map, Value, json};

use crate::cli::run_tool;
use crate::examples::{PLACEHOLDERS, parse, sample_name, substitute};
use crate::output::Output;
use crate::registry::{self, Found, Tool};
use crate::spec::{self, Invalid, Kind, Param};

pub struct Fixtures {
    root: tempfile::TempDir,
    made: Mutex<HashMap<String, Arc<OnceLock<PathBuf>>>>,
}

pub fn fixtures() -> &'static Fixtures {
    static FIXTURES: OnceLock<Fixtures> = OnceLock::new();
    FIXTURES.get_or_init(|| Fixtures {
        root: tempfile::tempdir().unwrap(),
        made: Mutex::new(HashMap::new()),
    })
}

fn run_named(name: &str, args: Value) -> Output {
    let found = registry::find(name).unwrap();
    run_tool(&found, args.as_object().cloned().unwrap()).unwrap()
}

fn text_of(path: &Path) -> String {
    path.display().to_string()
}

fn zip_parts(path: &Path, parts: &[(&str, &str)]) {
    let file = fs::File::create(path).unwrap();
    let mut zip = zip::ZipWriter::new(file);
    let options =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for (name, body) in parts {
        zip.start_file(*name, options).unwrap();
        zip.write_all(body.as_bytes()).unwrap();
    }
    zip.finish().unwrap();
}

fn exif_bytes() -> Vec<u8> {
    let mut tiff = vec![0x49, 0x49, 0x2A, 0x00, 0x08, 0x00, 0x00, 0x00, 0x02, 0x00];
    tiff.extend_from_slice(&[
        0x0F, 0x01, 0x02, 0x00, 0x07, 0x00, 0x00, 0x00, 38, 0x00, 0x00, 0x00,
    ]);
    tiff.extend_from_slice(&[
        0x12, 0x01, 0x03, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00,
    ]);
    tiff.extend_from_slice(&[0x00, 0x00, 0x00, 0x00]);
    tiff.extend_from_slice(b"Kimoyo\0");
    tiff
}

fn tone(path: &Path, channels: u16, pieces: &[(f32, f32)]) {
    let spec = hound::WavSpec {
        channels,
        sample_rate: 44_100,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut writer = hound::WavWriter::create(path, spec).unwrap();
    for (frequency, seconds) in pieces {
        let frames = (44_100.0 * seconds) as usize;
        for index in 0..frames {
            let value = if *frequency > 0.0 {
                (index as f32 * frequency * std::f32::consts::TAU / 44_100.0).sin() * 0.5
            } else {
                0.0
            };
            for _ in 0..channels {
                writer
                    .write_sample((value * f32::from(i16::MAX)) as i16)
                    .unwrap();
            }
        }
    }
    writer.finalize().unwrap();
}

impl Fixtures {
    pub fn root(&self) -> &Path {
        self.root.path()
    }

    pub fn path(&self, name: &str) -> PathBuf {
        let slot = Arc::clone(
            self.made
                .lock()
                .unwrap()
                .entry(name.to_owned())
                .or_default(),
        );
        slot.get_or_init(|| self.make(name)).clone()
    }

    fn make(&self, name: &str) -> PathBuf {
        let dir = self.root.path().join("fixtures");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join(sample_name(name));
        match name {
            "image" => {
                let image = image::RgbImage::from_fn(640, 400, |x, y| {
                    if (200..440).contains(&x) && (120..280).contains(&y) {
                        image::Rgb([240, 240, 240])
                    } else {
                        image::Rgb([(x / 3) as u8, (y / 2) as u8, 160])
                    }
                });
                image.save(&path).unwrap();
            }
            "photo" => {
                let image = image::RgbImage::from_fn(800, 600, |x, y| {
                    image::Rgb([(x % 256) as u8, (y % 256) as u8, ((x + y) % 256) as u8])
                });
                let mut bytes = Vec::new();
                image::DynamicImage::ImageRgb8(image)
                    .write_to(&mut std::io::Cursor::new(&mut bytes), image::ImageFormat::Jpeg)
                    .unwrap();
                let mut jpeg = img_parts::jpeg::Jpeg::from_bytes(bytes.into()).unwrap();
                img_parts::ImageEXIF::set_exif(&mut jpeg, Some(exif_bytes().into()));
                let mut file = fs::File::create(&path).unwrap();
                jpeg.encoder().write_to(&mut file).unwrap();
            }
            "alpha" => {
                let image = image::RgbaImage::from_fn(256, 256, |x, y| {
                    let dx = x as i32 - 128;
                    let dy = y as i32 - 128;
                    if dx * dx + dy * dy < 90 * 90 {
                        image::Rgba([30, 120, 230, 255])
                    } else {
                        image::Rgba([255, 255, 255, 0])
                    }
                });
                image.save(&path).unwrap();
            }
            "gif" => {
                let file = fs::File::create(&path).unwrap();
                let mut encoder = image::codecs::gif::GifEncoder::new(file);
                encoder.set_repeat(image::codecs::gif::Repeat::Infinite).unwrap();
                for shade in [40u8, 120, 200] {
                    let frame = image::RgbaImage::from_pixel(64, 64, image::Rgba([shade, 80, 255 - shade, 255]));
                    encoder
                        .encode_frame(image::Frame::from_parts(frame, 0, 0, image::Delay::from_numer_denom_ms(100, 1)))
                        .unwrap();
                }
            }
            "svg" => fs::write(
                &path,
                r##"<svg xmlns="http://www.w3.org/2000/svg" width="120" height="120" viewBox="0 0 120 120"><title>Icon</title><rect x="10" y="10" width="100" height="100" rx="16" fill="#0070f3"/><circle cx="60" cy="60" r="28" fill="#ffffff"/></svg>"##,
            )
            .unwrap(),
            "avif" => {
                fs::copy(
                    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/quad.avif"),
                    &path,
                )
                .unwrap();
            }
            "pdf" | "pdf2" => {
                let lines = if name == "pdf" { 160 } else { 40 };
                let mut text = String::new();
                for line in 1..=lines {
                    text.push_str("Line ");
                    text.push_str(&line.to_string());
                    text.push_str(": the quick brown fox jumps over the lazy dog.\n");
                }
                run_named("text-to-pdf", json!({ "text": text, "output": text_of(&path) }));
            }
            "locked_pdf" => {
                let source = self.path("pdf2");
                run_named(
                    "pdf-protect",
                    json!({ "input": text_of(&source), "user_password": "correct-horse", "output": text_of(&path) }),
                );
            }
            "wav" => tone(&path, 2, &[(440.0, 1.0), (0.0, 0.6), (440.0, 1.0)]),
            "wav2" => tone(&path, 1, &[(660.0, 1.0)]),
            "h264" => crate::tools::media::h264_fixture(&path),
            "hevc" => drop(
                fs::copy(
                    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tiny-hevc.mp4"),
                    &path,
                )
                .unwrap(),
            ),
            "srt" => fs::write(
                &path,
                "1\n00:00:00,200 --> 00:00:01,000\nHello there\n\n2\n00:00:01,400 --> 00:00:02,200\nSecond line\n",
            )
            .unwrap(),
            "video" => {
                let made = crate::tools::media::video::tests::fixture(&dir);
                if made != path {
                    fs::rename(&made, &path).unwrap();
                }
            }
            "broken_video" => {
                let source = Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("tests/fixtures/tiny-repair-front.mp4.gz");
                let mut whole = Vec::new();
                flate2::read::GzDecoder::new(fs::File::open(source).unwrap())
                    .read_to_end(&mut whole)
                    .unwrap();
                fs::write(&path, &whole[..whole.len() * 7 / 10]).unwrap();
            }
            "csv" => fs::write(
                &path,
                "name,age,city,score\nAda,36,London,91.5\nLinus,28,Helsinki,88\n\"Doe, Jane\",41,\"New York\",77.25\nZoë,23,Zürich,\nAda,36,London,91.5\nGrace,85,Arlington,99\n",
            )
            .unwrap(),
            "json" => fs::write(
                &path,
                r#"{"users":[{"id":1,"name":"Ada","tags":["math","code"],"active":true},{"id":2,"name":"Linus","tags":[],"active":false,"manager":{"id":1}}],"meta":{"count":2,"generated":"2026-12-06T10:00:00Z"}}"#,
            )
            .unwrap(),
            "yaml" => fs::write(&path, "name: kimoyo\nversion: 1\nfeatures:\n  - images\n  - pdf\nserver:\n  port: 8080\n  tls: false\n").unwrap(),
            "xml" => fs::write(
                &path,
                r#"<?xml version="1.0" encoding="UTF-8"?><feed><title>News</title><entry id="1"><title>Hello</title><tags><tag>a</tag><tag>b</tag></tags></entry><entry id="2"><title>World</title></entry></feed>"#,
            )
            .unwrap(),
            "toml" => fs::write(&path, "[package]\nname = \"demo\"\nversion = \"0.1.0\"\n\n[dependencies]\nserde = \"1\"\n").unwrap(),
            "md" => fs::write(
                &path,
                "# Release notes\n\nSome **bold** text and a [link](https://example.com).\n\n## Added\n\n- Faster sync\n- Offline mode\n\n## Fixed\n\n| Bug | Status |\n| --- | --- |\n| Crash | done |\n",
            )
            .unwrap(),
            "html" => fs::write(
                &path,
                "<!doctype html><html><head><title>Page</title><style>body{color:red}</style></head><body><h1>Hello &amp; welcome</h1><p>Visit <a href=\"https://example.com\">example</a>.</p><ul><li>One</li><li>Two</li></ul></body></html>",
            )
            .unwrap(),
            "rtf" => fs::write(
                &path,
                "{\\rtf1\\ansi\\ansicpg1252\\cocoartf2908\n{\\fonttbl\\f0\\fswiss\\fcharset0 Helvetica;}\n\\pard\\f0\\fs24 Trip to Z\\'fcrich: {\\b book} the {\\i train}\\par\n\\uc0\\u8212  done\\par\n}",
            )
            .unwrap(),
            "txt" => fs::write(
                &path,
                "Kimoyo keeps every tool in one binary.\n\nIt runs offline. Contact a@b.co or call 555-123-4567.\nVisit https://kimoyo.pulkit.page for docs.\n",
            )
            .unwrap(),
            "dir" => {
                fs::create_dir_all(path.join("src/nested")).unwrap();
                fs::write(path.join("README.md"), "# Project\n").unwrap();
                fs::write(path.join("src/main.rs"), "fn main() {}\n").unwrap();
                fs::write(path.join("src/copy.rs"), "fn main() {}\n").unwrap();
                fs::write(path.join("src/nested/data.bin"), vec![7u8; 4096]).unwrap();
                fs::write(path.join("photo.png"), fs::read(self.path("image")).unwrap()).unwrap();
            }
            "zip" => {
                let source = self.path("dir");
                run_named("zip-create", json!({ "input": [text_of(&source)], "output": text_of(&path) }));
            }
            "tar" => {
                let source = self.path("dir");
                run_named("tar-create", json!({ "input": [text_of(&source)], "output": text_of(&path) }));
            }
            "font" => {
                fs::copy(
                    Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/fonts/Geist-Regular.ttf"),
                    &path,
                )
                .unwrap();
            }
            "docx" => zip_parts(
                &path,
                &[(
                    "word/document.xml",
                    r#"<?xml version="1.0" encoding="UTF-8"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:r><w:t>Project plan</w:t></w:r></w:p><w:p><w:r><w:t xml:space="preserve">Plain and </w:t></w:r><w:r><w:rPr><w:b/></w:rPr><w:t>bold</w:t></w:r></w:p></w:body></w:document>"#,
                )],
            ),
            "pptx" => zip_parts(
                &path,
                &[
                    (
                        "ppt/presentation.xml",
                        r#"<p:presentation xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><p:sldIdLst><p:sldId id="256" r:id="rId2"/></p:sldIdLst><p:sldSz cx="9144000" cy="5143500"/></p:presentation>"#,
                    ),
                    (
                        "ppt/_rels/presentation.xml.rels",
                        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId2" Target="slides/slide1.xml"/></Relationships>"#,
                    ),
                    (
                        "ppt/slides/slide1.xml",
                        r#"<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><p:cSld><p:spTree><p:sp><p:nvSpPr><p:nvPr><p:ph type="title"/></p:nvPr></p:nvSpPr><p:txBody><a:p><a:r><a:t>Roadmap</a:t></a:r></a:p></p:txBody></p:sp></p:spTree></p:cSld></p:sld>"#,
                    ),
                ],
            ),
            "xlsx" => zip_parts(
                &path,
                &[
                    (
                        "[Content_Types].xml",
                        r#"<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/></Types>"#,
                    ),
                    (
                        "_rels/.rels",
                        r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#,
                    ),
                    (
                        "xl/workbook.xml",
                        r#"<?xml version="1.0" encoding="UTF-8"?><workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Prices" sheetId="1" r:id="rId1"/></sheets></workbook>"#,
                    ),
                    (
                        "xl/_rels/workbook.xml.rels",
                        r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/></Relationships>"#,
                    ),
                    (
                        "xl/worksheets/sheet1.xml",
                        r#"<?xml version="1.0" encoding="UTF-8"?><worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData><row r="1"><c r="A1" t="inlineStr"><is><t>item</t></is></c><c r="B1" t="inlineStr"><is><t>price</t></is></c></row><row r="2"><c r="A2" t="inlineStr"><is><t>apple</t></is></c><c r="B2"><v>1.5</v></c></row></sheetData></worksheet>"#,
                    ),
                ],
            ),
            "enc" => {
                let source = self.path("txt");
                run_named(
                    "encrypt-file",
                    json!({ "input": text_of(&source), "password": "correct-horse", "output": text_of(&path) }),
                );
            }
            "scan" => {
                let image = image::RgbImage::from_fn(400, 160, |x, y| {
                    let curve = 80.0 + 34.0 * (x as f32 / 23.0).sin() * (x as f32 / 180.0).cos();
                    let near = (y as f32 - curve).abs() < 2.5 && (40..360).contains(&x);
                    if near {
                        image::Rgb([24, 34, 96])
                    } else {
                        image::Rgb([246, 244, 238])
                    }
                });
                image.save(&path).unwrap();
            }
            "greenscreen" => {
                let image = image::RgbImage::from_fn(320, 240, |x, y| {
                    let head = (x as i32 - 160).pow(2) + (y as i32 - 80).pow(2) < 40 * 40;
                    let body = (100..220).contains(&x) && y >= 125;
                    if head || body {
                        image::Rgb([196, 148, 120])
                    } else {
                        image::Rgb([0, 177, 64])
                    }
                });
                image.save(&path).unwrap();
            }
            "qr" => {
                run_named(
                    "qr-generator",
                    json!({ "text": "https://kimoyo.pulkit.page", "size": 256, "output": text_of(&path) }),
                );
            }
            "scan_pdf" => {
                let images = [text_of(&self.path("photo")), text_of(&self.path("image"))];
                run_named(
                    "images-to-pdf",
                    json!({ "input": images, "page_size": "a4", "margin": 36, "output": text_of(&path) }),
                );
            }
            "guide_pdf" => {
                run_named(
                    "markdown-to-pdf",
                    json!({
                        "text": "# Release notes\n\nRead the [changelog](https://example.com/changes) or visit https://kimoyo.pulkit.page for docs.\n\n## Added\n\n- Faster sync\n- Offline mode\n\n### Details\n\nSync now resumes after a dropped connection.\n\n## Fixed\n\nA crash when opening empty files.\n",
                        "output": text_of(&path),
                    }),
                );
            }
            "form_pdf" => crate::tools::pdf::tests::form_fixture(&path),
            "beat" => {
                run_named("metronome", json!({ "bpm": 120, "bars": 4, "output": text_of(&path) }));
            }
            "gz" => {
                let source = self.path("txt");
                run_named(
                    "compress-file",
                    json!({ "input": [text_of(&source)], "output": text_of(&path) }),
                );
            }
            "cert" => fs::write(&path, crate::tools::security::certs::tests::SERVER_PEM).unwrap(),
            "msgpack" => {
                run_named(
                    "json-to-msgpack",
                    json!({ "text": "{\"compact\":true,\"schema\":0}", "output": text_of(&path) }),
                );
            }
            "plist" => {
                run_named(
                    "json-to-plist",
                    json!({ "text": "{\"name\":\"Kimoyo\",\"count\":3,\"enabled\":true}", "format": "binary", "output": text_of(&path) }),
                );
            }
            "cbor" => {
                run_named(
                    "json-to-cbor",
                    json!({ "text": "{\"a\":[1,2,3]}", "output": text_of(&path) }),
                );
            }
            "har" => fs::write(
                &path,
                r#"{"log":{"version":"1.2","creator":{"name":"WebInspector","version":"537.36"},"pages":[{"id":"page_1","title":"https://example.com/","pageTimings":{"onLoad":910.2}}],"entries":[{"startedDateTime":"2026-12-06T10:00:00.000Z","time":180.5,"request":{"method":"GET","url":"https://example.com/"},"response":{"status":200,"content":{"size":15360,"mimeType":"text/html; charset=utf-8"},"bodySize":5400},"timings":{"wait":100}},{"startedDateTime":"2026-12-06T10:00:00.200Z","time":240,"request":{"method":"GET","url":"https://cdn.example.com/app.js"},"response":{"status":200,"content":{"size":120000,"mimeType":"application/javascript"},"bodySize":40000},"timings":{"wait":150}},{"startedDateTime":"2026-12-06T10:00:00.210Z","time":95.25,"request":{"method":"GET","url":"https://cdn.example.com/logo.png"},"response":{"status":200,"content":{"size":8000,"mimeType":"image/png"},"bodySize":8200},"timings":{"wait":60}},{"startedDateTime":"2026-12-06T10:00:00.220Z","time":45,"request":{"method":"GET","url":"https://example.com/missing.css"},"response":{"status":404,"content":{"size":512,"mimeType":"text/html"},"bodySize":700},"timings":{"wait":40}},{"startedDateTime":"2026-12-06T10:00:00.450Z","time":310,"request":{"method":"POST","url":"https://api.example.com/v1/login"},"response":{"status":401,"content":{"size":60,"mimeType":"application/json"},"bodySize":400},"timings":{"wait":160}},{"startedDateTime":"2026-12-06T10:00:00.500Z","time":0,"request":{"method":"GET","url":"https://tracker.example.net/pixel"},"response":{"status":0,"content":{"size":0,"mimeType":""},"bodySize":-1},"timings":{"wait":-1}}]}}"#,
            )
            .unwrap(),
            other => panic!("no fixture for {{{other}}}"),
        }
        path
    }
}

pub fn resolve_example(tool: &Tool, index: usize) -> Map<String, Value> {
    let example = &tool.examples[index];
    let raw = parse(example).unwrap_or_else(|error| panic!("{}: {error:#}", tool.name));
    let out = fixtures()
        .root()
        .join("out")
        .join(format!("{}-{index}", tool.name));
    fs::create_dir_all(&out).unwrap();
    let resolved = substitute(&Value::Object(raw), &|name| {
        if name == "out" {
            out.display().to_string()
        } else {
            fixtures().path(name).display().to_string()
        }
    });
    resolved.as_object().cloned().unwrap()
}

fn selected(tool: &Tool) -> bool {
    std::env::var("KIMOYO_ONLY").map_or(true, |only| {
        only.split(',')
            .map(str::trim)
            .any(|item| item == tool.name || item == tool.category.slug())
    })
}

const fn runnable(tool: &Tool) -> bool {
    !tool.terminal && !tool.device && !tool.network && (!tool.macos || cfg!(target_os = "macos"))
}

fn chosen() -> impl Iterator<Item = &'static Tool> {
    registry::tools().iter().filter(|tool| selected(tool))
}

fn workers() -> usize {
    std::thread::available_parallelism().map_or(2, |count| count.get().min(4))
}

fn parallel<T: Sync>(items: &[T], check: &(dyn Fn(&T) -> Vec<String> + Sync)) -> Vec<String> {
    let failures = Mutex::new(Vec::new());
    let next = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..workers() {
            scope.spawn(|| {
                loop {
                    let index = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some(item) = items.get(index) else {
                        break;
                    };
                    let found = check(item);
                    if !found.is_empty() {
                        failures.lock().unwrap().extend(found);
                    }
                }
            });
        }
    });
    let mut failures = failures.into_inner().unwrap();
    failures.sort();
    failures
}

fn quiet<T>(work: impl FnOnce() -> T) -> std::thread::Result<T> {
    catch_unwind(AssertUnwindSafe(work))
}

#[test]
fn fixtures_build_once_under_contention() {
    let paths: Vec<PathBuf> = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..8)
            .map(|_| scope.spawn(|| fixtures().path("locked_pdf")))
            .collect();
        handles
            .into_iter()
            .map(|handle| handle.join().unwrap())
            .collect()
    });
    assert!(paths.windows(2).all(|pair| pair[0] == pair[1]));
    assert!(fs::metadata(&paths[0]).unwrap().len() > 0);
}

#[test]
#[ignore = "exports fixtures for scripts/bench-tools.py; run with KIMOYO_FIXTURES set"]
fn export_fixtures() {
    let target = PathBuf::from(std::env::var("KIMOYO_FIXTURES").unwrap());
    fs::create_dir_all(&target).unwrap();
    for (name, file) in PLACEHOLDERS {
        if *name == "out" {
            continue;
        }
        let source = fixtures().path(name);
        let destination = target.join(file);
        if source.is_dir() {
            copy_tree(&source, &destination);
        } else {
            fs::copy(&source, &destination).unwrap();
        }
    }
}

fn copy_tree(source: &Path, destination: &Path) {
    fs::create_dir_all(destination).unwrap();
    for entry in fs::read_dir(source).unwrap() {
        let entry = entry.unwrap();
        let path = entry.path();
        if path.is_dir() {
            copy_tree(&path, &destination.join(entry.file_name()));
        } else {
            fs::copy(&path, destination.join(entry.file_name())).unwrap();
        }
    }
}

#[test]
fn placeholders_all_build() {
    for (name, _) in PLACEHOLDERS {
        if *name == "out" {
            continue;
        }
        let path = fixtures().path(name);
        assert!(path.exists(), "fixture {name} was not created");
    }
}

#[test]
fn every_tool_has_an_example() {
    let missing: Vec<&str> = registry::tools()
        .iter()
        .filter(|tool| tool.examples.is_empty())
        .map(|tool| tool.name)
        .collect();
    assert!(
        missing.is_empty(),
        "tools without examples: {}",
        missing.join(", ")
    );
}

#[test]
fn examples_are_well_formed() {
    let mut problems = Vec::new();
    for tool in chosen() {
        for (index, example) in tool.examples.iter().enumerate() {
            if let Err(error) = parse(example) {
                problems.push(format!("{}: {error:#}", tool.name));
                continue;
            }
            if let Err(error) = spec::validate(tool.params, resolve_example(tool, index)) {
                problems.push(format!("{} \"{}\": {error:#}", tool.name, example.title));
            }
        }
    }
    assert!(
        problems.is_empty(),
        "malformed examples:\n{}",
        problems.join("\n")
    );
}

fn json_type(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

fn check_result_fields(seen: &Mutex<HashMap<&'static str, Map<String, Value>>>) -> Vec<String> {
    let seen = seen.lock().unwrap();
    let mut merged: Map<String, Value> = serde_json::from_str(registry::RESULT_FIELDS).unwrap();
    let mut problems = Vec::new();
    for (tool, fields) in seen.iter() {
        let entry = merged
            .entry((*tool).to_owned())
            .or_insert_with(|| Value::Object(Map::new()));
        let Some(recorded) = entry.as_object_mut() else {
            continue;
        };
        for (field, kinds) in fields {
            for kind in kinds.as_array().unwrap() {
                let slot = recorded
                    .entry(field.clone())
                    .or_insert_with(|| Value::Array(Vec::new()));
                let list = slot.as_array_mut().unwrap();
                if !list.contains(kind) {
                    problems.push(format!("{tool}: result field `{field}` can be {kind}"));
                    list.push(kind.clone());
                    list.sort_by(|a, b| a.as_str().cmp(&b.as_str()));
                }
            }
        }
    }
    if std::env::var_os("KIMOYO_WRITE_RESULTS").is_some() {
        let mut sorted: Vec<(String, Value)> = merged.into_iter().collect();
        sorted.sort_by(|a, b| a.0.cmp(&b.0));
        let object: Map<String, Value> = sorted
            .into_iter()
            .map(|(tool, fields)| {
                let mut fields: Vec<(String, Value)> = fields
                    .as_object()
                    .cloned()
                    .unwrap_or_default()
                    .into_iter()
                    .collect();
                fields.sort_by(|a, b| a.0.cmp(&b.0));
                (tool, Value::Object(fields.into_iter().collect()))
            })
            .collect();
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/tools/results.json");
        let mut text = serde_json::to_string_pretty(&object).unwrap();
        text.push('\n');
        fs::write(path, text).unwrap();
        return Vec::new();
    }
    problems
}

#[test]
fn every_example_runs() {
    let cases: Vec<(&'static Tool, usize)> = chosen()
        .filter(|tool| runnable(tool))
        .flat_map(|tool| (0..tool.examples.len()).map(move |index| (tool, index)))
        .collect();
    let seen: Mutex<HashMap<&'static str, Map<String, Value>>> = Mutex::new(HashMap::new());
    let mut failures = parallel(&cases, &|(tool, index)| {
        let example = &tool.examples[*index];
        let label = format!("{} \"{}\"", tool.name, example.title);
        let args = resolve_example(tool, *index);
        let found = Found { tool, alias: None };
        match quiet(|| run_tool(&found, args)) {
            Err(_) => vec![format!("{label}: panicked")],
            Ok(Err(error)) => vec![format!("{label}: {error:#}")],
            Ok(Ok(output)) => {
                let mut problems = Vec::new();
                if !example.expect.is_empty()
                    && !output.text.contains(example.expect)
                    && !output.data.to_string().contains(example.expect)
                {
                    problems.push(format!(
                        "{label}: output does not contain {:?}: {}",
                        example.expect, output.text
                    ));
                }
                for file in &output.files {
                    let size = fs::metadata(file).map_or(0, |meta| meta.len());
                    if size == 0 && !file.is_dir() {
                        problems.push(format!(
                            "{label}: wrote an empty or missing file {}",
                            file.display()
                        ));
                    }
                }
                if let Some(object) = output.data.as_object() {
                    let mut seen = seen.lock().unwrap();
                    let fields = seen.entry(tool.name).or_default();
                    for (key, value) in object {
                        let slot = fields
                            .entry(key.clone())
                            .or_insert_with(|| Value::Array(Vec::new()));
                        let kind = Value::String(json_type(value).to_owned());
                        let list = slot.as_array_mut().unwrap();
                        if !list.contains(&kind) {
                            list.push(kind);
                        }
                    }
                } else {
                    problems.push(format!("{label}: structured output is not a JSON object"));
                }
                if let Some(object) = output.data.as_object() {
                    for key in object.keys() {
                        if key.chars().any(|c| c.is_ascii_uppercase()) {
                            problems.push(format!("{label}: result key `{key}` is not snake_case"));
                        }
                    }
                    if object.get("files").is_some_and(|files| !files.is_array()) {
                        problems.push(format!(
                            "{label}: `files` is not the array of written files"
                        ));
                    }
                }
                problems
            }
        }
    });
    if std::env::var_os("KIMOYO_ONLY").is_none() {
        failures.extend(check_result_fields(&seen));
    }
    assert!(
        failures.is_empty(),
        "{} example(s) failed (run with KIMOYO_WRITE_RESULTS=1 to record new result fields):\n{}",
        failures.len(),
        failures.join("\n")
    );
}

fn wrong_type(param: &Param) -> Value {
    match param.kind {
        Kind::Text { .. } | Kind::Choice(_) | Kind::File | Kind::Dir | Kind::Out => json!(12345),
        Kind::Int { .. } | Kind::Float { .. } => json!("not a number"),
        Kind::Bool => json!("yes"),
        Kind::Files { .. } | Kind::List { .. } => json!("not a list"),
        Kind::Json => json!("not json"),
    }
}

fn invalid_values(param: &Param) -> Vec<(String, Value)> {
    let mut values = vec![("wrong type".to_owned(), wrong_type(param))];
    match param.kind {
        Kind::Int { min, max } => {
            if let Some(below) = min.checked_sub(1) {
                values.push(("below minimum".to_owned(), json!(below)));
            }
            if let Some(above) = max.checked_add(1) {
                values.push(("above maximum".to_owned(), json!(above)));
            }
            values.push((
                "fraction".to_owned(),
                json!(f64::from(i32::try_from(min.clamp(0, 1000)).unwrap_or(0)) + 0.5),
            ));
        }
        Kind::Float { min, max } => {
            values.push((
                "below minimum".to_owned(),
                json!(min - min.abs().mul_add(0.01, 1.0)),
            ));
            values.push((
                "above maximum".to_owned(),
                json!(max + max.abs().mul_add(0.01, 1.0)),
            ));
        }
        Kind::Text { min, max, .. } => {
            if max < 200_000 {
                values.push(("too long".to_owned(), json!("a".repeat(max + 1))));
            }
            if min > 0 {
                values.push(("empty".to_owned(), json!("")));
            }
        }
        Kind::Choice(_) => values.push((
            "unknown option".to_owned(),
            json!("definitely-not-an-option"),
        )),
        Kind::File => values.push((
            "missing file".to_owned(),
            json!("/definitely/missing/file.bin"),
        )),
        Kind::Files { max, .. } => {
            values.push((
                "missing file".to_owned(),
                json!(["/definitely/missing/file.bin"]),
            ));
            if max < 100 {
                values.push(("too many".to_owned(), json!(vec!["/x"; max + 1])));
            }
        }
        Kind::Dir => values.push((
            "missing folder".to_owned(),
            json!("/definitely/missing/folder"),
        )),
        Kind::List { max, item_max, .. } => {
            values.push(("non-string item".to_owned(), json!([1])));
            if item_max < 100_000 {
                values.push((
                    "item too long".to_owned(),
                    json!(["a".repeat(item_max + 1)]),
                ));
            }
            if max < 100 {
                values.push(("too many".to_owned(), json!(vec!["a"; max + 1])));
            }
        }
        Kind::Bool | Kind::Out | Kind::Json => {}
    }
    values
}

#[test]
fn invalid_arguments_are_rejected() {
    let tools: Vec<&'static Tool> = chosen().filter(|tool| !tool.examples.is_empty()).collect();
    let failures = parallel(&tools, &|tool| {
        let base = resolve_example(tool, 0);
        let mut problems = Vec::new();
        let mut unknown = base.clone();
        unknown.insert("unknown_argument_xyz".to_owned(), json!(1));
        if !is_invalid(spec::validate(tool.params, unknown)) {
            problems.push(format!("{}: accepted an unknown argument", tool.name));
        }
        for param in tool.params {
            for (case, value) in invalid_values(param) {
                let mut args = base.clone();
                args.remove(&param.file_key());
                args.insert(param.name.to_owned(), value);
                if !is_invalid(spec::validate(tool.params, args)) {
                    problems.push(format!(
                        "{}: `{}` accepted a {case} value",
                        tool.name, param.name
                    ));
                }
            }
        }
        problems
    });
    assert!(
        failures.is_empty(),
        "{} validation gap(s):\n{}",
        failures.len(),
        failures.join("\n")
    );
}

fn is_invalid(result: anyhow::Result<spec::Args>) -> bool {
    result.is_err_and(|error| error.downcast_ref::<Invalid>().is_some())
}

fn boundary_values(param: &Param) -> Vec<Value> {
    match param.kind {
        Kind::Int { min, .. } => vec![json!(min)],
        Kind::Float { min, .. } => vec![json!(min)],
        Kind::Choice(options) => options.iter().map(|option| json!(option)).collect(),
        Kind::Bool => vec![json!(true), json!(false)],
        _ => Vec::new(),
    }
}

#[test]
fn boundary_values_never_panic() {
    let tools: Vec<&'static Tool> = chosen()
        .filter(|tool| !tool.examples.is_empty() && runnable(tool))
        .collect();
    let failures = parallel(&tools, &|tool| {
        let mut problems = Vec::new();
        for param in tool.params {
            for value in boundary_values(param) {
                let mut args = resolve_example(tool, 0);
                args.insert(param.name.to_owned(), value.clone());
                if let Some(output) = args
                    .get("output")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
                {
                    let path = PathBuf::from(&output);
                    let unique = path.with_file_name(format!(
                        "{}-{}-{}{}",
                        param.name,
                        value.to_string().replace(['"', '/', '.', ' '], ""),
                        path.file_stem()
                            .map(|stem| stem.to_string_lossy().into_owned())
                            .unwrap_or_default(),
                        path.extension()
                            .map(|ext| format!(".{}", ext.to_string_lossy()))
                            .unwrap_or_default()
                    ));
                    args.insert("output".to_owned(), json!(unique.display().to_string()));
                }
                let found = Found { tool, alias: None };
                if quiet(|| run_tool(&found, args)).is_err() {
                    problems.push(format!(
                        "{}: panicked with {} = {value}",
                        tool.name, param.name
                    ));
                }
            }
        }
        problems
    });
    assert!(
        failures.is_empty(),
        "{} panic(s):\n{}",
        failures.len(),
        failures.join("\n")
    );
}

const COLORLESS: &[(&str, &str)] = &[
    ("qr-scanner", "reads the code, not its colors"),
    ("detect-faces", "finds faces, not colors"),
    ("image-to-text", "reads the text, not its colors"),
    ("image-metadata", "reports the file and changes nothing"),
    ("exif-viewer", "reports the file and changes nothing"),
    (
        "audio-tags",
        "copies the cover byte for byte, with its profile",
    ),
];

fn picture_params(tool: &Tool) -> Vec<&'static str> {
    tool.params
        .iter()
        .filter(|param| matches!(param.kind, Kind::File | Kind::Files { .. }))
        .filter(|param| {
            let help = param.help.to_lowercase();
            let first = help.split_whitespace().next().unwrap_or_default();
            !matches!(first, "video" | "audio")
                && ["image", "photo", "logo", "screenshot"]
                    .iter()
                    .any(|word| help.contains(word))
        })
        .map(|param| param.name)
        .collect()
}

fn with_picture(value: &Value, tag: bool) -> Option<Value> {
    use crate::tools::image::profile_tests::patches;
    match value {
        Value::String(text) => {
            let known = [
                ("image", "png"),
                ("alpha", "png"),
                ("avif", "png"),
                ("greenscreen", "png"),
                ("photo", "jpg"),
                ("scan", "inked"),
                ("gif", "moving"),
            ]
            .into_iter()
            .find(|(name, _)| text_of(&fixtures().path(name)) == *text);
            known.map(|(_, kind)| {
                let folder = if tag { "p3-tagged" } else { "p3-untagged" };
                let path = fixtures()
                    .root()
                    .join(folder)
                    .join(kind)
                    .join(if kind == "jpg" {
                        "patches.jpg"
                    } else {
                        "patches.png"
                    });
                if !path.exists() {
                    fs::create_dir_all(path.parent().unwrap()).unwrap();
                    let part = path.with_extension(format!("{:?}", std::thread::current().id()));
                    fs::write(&part, patches(kind, tag)).unwrap();
                    fs::rename(&part, &path).unwrap();
                }
                Value::String(text_of(&path))
            })
        }
        Value::Array(items) => {
            let swapped: Vec<Option<Value>> =
                items.iter().map(|item| with_picture(item, tag)).collect();
            swapped.iter().any(Option::is_some).then(|| {
                items
                    .iter()
                    .zip(swapped)
                    .map(|(item, new)| new.unwrap_or_else(|| item.clone()))
                    .collect()
            })
        }
        _ => None,
    }
}

fn seen_in(path: &Path, scratch: &Path) -> Vec<Vec<u8>> {
    let kind = path
        .extension()
        .map(|kind| kind.to_string_lossy().into_owned());
    let shown = |tool: &str| {
        let shown = scratch.join(format!("seen-{tool}"));
        fs::create_dir_all(&shown).unwrap();
        run_named(
            tool,
            json!({ "input": text_of(path), "output": text_of(&shown) }),
        )
        .files
        .iter()
        .filter(|file| file.is_file())
        .map(|file| fs::read(file).unwrap())
        .collect()
    };
    match kind.as_deref() {
        Some("pdf") => shown("pdf-to-image"),
        Some("mp4" | "mov") => shown("video-thumbnails"),
        _ if path.is_dir() => {
            let mut inside: Vec<PathBuf> = fs::read_dir(path)
                .unwrap()
                .map(|entry| entry.unwrap().path())
                .collect();
            inside.sort();
            inside
                .iter()
                .flat_map(|file| seen_in(file, scratch))
                .collect()
        }
        _ => vec![fs::read(path).unwrap()],
    }
}

type Seen = std::result::Result<Vec<Vec<u8>>, String>;

fn result_of(tool: &'static Tool, index: usize, param: &str, tag: bool) -> Option<Seen> {
    let out = fixtures()
        .root()
        .join(format!("profile-{}-{param}-{index}-{tag}", tool.name));
    fs::create_dir_all(&out).unwrap();
    let raw = Value::Object(parse(&tool.examples[index]).unwrap());
    let resolved = substitute(&raw, &|name| {
        if name == "out" {
            text_of(&out)
        } else {
            text_of(&fixtures().path(name))
        }
    });
    let mut args = resolved.as_object().cloned().unwrap();
    let picture = with_picture(args.get(param)?, tag)?;
    args.insert(param.to_owned(), picture);
    let output = match run_tool(&Found { tool, alias: None }, args) {
        Ok(output) => output,
        Err(error) => return Some(Err(format!("{error:#}"))),
    };
    let mut data = output.data.clone();
    if let Some(object) = data.as_object_mut() {
        for key in ["elapsed_ms", "files", "path", "output", "folder", "bytes"] {
            drop(object.remove(key));
        }
    }
    let hidden = |text: String| {
        text.replace(&text_of(&out), "")
            .replace("p3-untagged", "")
            .replace("p3-tagged", "")
            .into_bytes()
    };
    let mut seen = vec![hidden(data.to_string())];
    for (at, file) in output.files.iter().enumerate() {
        seen.extend(
            seen_in(file, &out.join(format!("look-{at}")))
                .into_iter()
                .map(|bytes| {
                    String::from_utf8(bytes).map_or_else(FromUtf8Error::into_bytes, &hidden)
                }),
        );
    }
    Some(Ok(seen))
}

#[test]
fn every_picture_tool_respects_color_profiles() {
    let cases: Vec<(&'static Tool, &'static str)> = chosen()
        .filter(|tool| runnable(tool))
        .filter(|tool| COLORLESS.iter().all(|(name, _)| *name != tool.name))
        .flat_map(|tool| {
            picture_params(tool)
                .into_iter()
                .map(move |param| (tool, param))
        })
        .collect();
    let failures = parallel(&cases, &|(tool, param)| {
        let label = format!("{} `{param}`", tool.name);
        let checked = quiet(|| {
            let mut problem = "no example passes a picture here, add one".to_owned();
            for index in 0..tool.examples.len() {
                let (Some(tagged), Some(plain)) = (
                    result_of(tool, index, param, true),
                    result_of(tool, index, param, false),
                ) else {
                    continue;
                };
                match (tagged, plain) {
                    (Ok(tagged), Ok(plain)) if tagged != plain => return None,
                    (Ok(_), Ok(_)) => {
                        problem = "a Display P3 picture gives the same result as one without a profile, so its colors are wrong; read it with `image::load`".to_owned();
                    }
                    (Err(error), _) | (_, Err(error)) => problem = error,
                }
            }
            Some(problem)
        });
        match checked {
            Err(_) => vec![format!("{label}: panicked on the test picture")],
            Ok(problem) => problem
                .map(|problem| format!("{label}: {problem}"))
                .into_iter()
                .collect(),
        }
    });
    assert!(
        failures.is_empty(),
        "color profiles are dropped:\n{}",
        failures.join("\n")
    );
    if std::env::var_os("KIMOYO_ONLY").is_none() {
        assert!(
            cases.len() > 40,
            "only {} picture inputs found",
            cases.len()
        );
    }
}
