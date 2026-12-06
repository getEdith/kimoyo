use std::fs;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use image::{DynamicImage, ImageBuffer, ImageFormat, Luma, LumaA, Rgb, Rgba};
use serde_json::{Map, Value};

use crate::cli::run_tool;
use crate::examples::{parse, substitute};
use crate::registry::{self, Found, Tool};
use crate::spec::ErrorKind;
use crate::tools::example_tests::fixtures;

pub const MINE: &[&str] = &[
    "image-convert",
    "image-compress",
    "image-to-ico",
    "image-metadata",
    "exif-viewer",
    "remove-metadata",
    "image-resize",
    "image-crop",
    "image-rotate",
    "image-split",
    "image-border",
    "rounded-corners",
    "circle-crop",
    "image-filter",
    "image-adjust",
    "image-pixelate",
    "pixel-art",
    "halftone",
    "image-redact",
    "image-to-ascii",
    "meme-generator",
    "add-caption",
    "add-text",
    "image-watermark",
    "image-combine",
    "contact-sheet",
    "image-compare",
    "screenshot-studio",
    "gif-maker",
    "gif-frames",
    "remove-background",
    "green-screen-remover",
    "signature-extractor",
    "image-to-svg",
    "qr-generator",
    "qr-scanner",
    "barcode-generator",
    "svg-optimizer",
    "svg-to-png",
    "svg-inspector",
    "favicon-generator",
    "text-favicon",
    "app-icon-generator",
    "sprite-sheet-generator",
    "placeholder-image",
    "social-image-maker",
    "social-image-resizer",
    "profile-picture-maker",
    "code-to-image",
    "screenshot-mockup",
    "color-extractor",
    "color-blindness-simulator",
    "gradient-image",
    "mesh-gradient-generator",
    "background-generator",
    "pattern-generator",
    "noise-texture",
    "font-inspector",
];

const RUNTIME_OUTCOMES: &[&str] = &[
    "remove-background",
    "green-screen-remover",
    "signature-extractor",
    "image-to-svg",
    "qr-scanner",
    "color-extractor",
];

const RASTER_PLACEHOLDERS: &[&str] = &["image", "photo", "alpha", "scan", "greenscreen", "qr"];

fn mine() -> Vec<&'static Tool> {
    MINE.iter()
        .filter_map(|name| registry::find(name))
        .filter(|found| found.alias.is_none())
        .map(|found| found.tool)
        .collect()
}

#[test]
fn every_tool_in_the_area_has_examples() {
    let tools = mine();
    assert_eq!(tools.len(), MINE.len(), "a listed tool is missing");
    for tool in tools {
        assert!(!tool.examples.is_empty(), "{} has no examples", tool.name);
        for example in tool.examples {
            assert!(
                !example.expect.is_empty(),
                "{} \"{}\" has no expectation",
                tool.name,
                example.title
            );
        }
    }
}

struct Variant {
    name: &'static str,
    file: &'static str,
    broken: bool,
}

const VARIANTS: &[Variant] = &[
    Variant {
        name: "one-pixel",
        file: "tiny.png",
        broken: false,
    },
    Variant {
        name: "grayscale",
        file: "gray.png",
        broken: false,
    },
    Variant {
        name: "16-bit",
        file: "deep.png",
        broken: false,
    },
    Variant {
        name: "gray-alpha",
        file: "gray-alpha.png",
        broken: false,
    },
    Variant {
        name: "wide strip",
        file: "strip.png",
        broken: false,
    },
    Variant {
        name: "tall strip",
        file: "tall.bmp",
        broken: false,
    },
    Variant {
        name: "targa",
        file: "small.tga",
        broken: false,
    },
    Variant {
        name: "truncated",
        file: "truncated.png",
        broken: true,
    },
    Variant {
        name: "empty",
        file: "empty.png",
        broken: true,
    },
    Variant {
        name: "not an image",
        file: "notes.png",
        broken: true,
    },
];

fn build_variants(dir: &Path) {
    let save = |name: &str, image: DynamicImage| {
        let path = dir.join(name);
        let format = ImageFormat::from_path(&path).unwrap();
        image.save_with_format(&path, format).unwrap();
    };
    save(
        "tiny.png",
        DynamicImage::ImageRgb8(ImageBuffer::from_pixel(1, 1, Rgb([200, 30, 90]))),
    );
    save(
        "gray.png",
        DynamicImage::ImageLuma8(ImageBuffer::from_fn(37, 23, |x, y| {
            Luma([((x * 7 + y * 3) % 256) as u8])
        })),
    );
    save(
        "deep.png",
        DynamicImage::ImageRgba16(ImageBuffer::from_fn(40, 30, |x, y| {
            Rgba([
                (x * 1600) as u16,
                (y * 2100) as u16,
                40_000,
                if x < 4 { 0 } else { 65_535 },
            ])
        })),
    );
    save(
        "gray-alpha.png",
        DynamicImage::ImageLumaA8(ImageBuffer::from_fn(30, 30, |x, y| {
            LumaA([(x * 8) as u8, if (x + y) % 3 == 0 { 0 } else { 255 }])
        })),
    );
    save(
        "strip.png",
        DynamicImage::ImageRgb8(ImageBuffer::from_fn(300, 2, |x, _| {
            Rgb([(x % 256) as u8, 40, 200])
        })),
    );
    save(
        "tall.bmp",
        DynamicImage::ImageRgb8(ImageBuffer::from_fn(2, 300, |_, y| {
            Rgb([10, (y % 256) as u8, 90])
        })),
    );
    save(
        "small.tga",
        DynamicImage::ImageRgba8(ImageBuffer::from_fn(20, 10, |x, y| {
            Rgba([(x * 12) as u8, (y * 25) as u8, 128, 255])
        })),
    );
    let full = fs::read(dir.join("strip.png")).unwrap();
    fs::write(dir.join("truncated.png"), &full[..full.len().min(60)]).unwrap();
    fs::write(dir.join("empty.png"), b"").unwrap();
    fs::write(dir.join("notes.png"), b"these are notes, not pixels\n").unwrap();
}

fn uses_raster(raw: &Map<String, Value>) -> bool {
    let text = Value::Object(raw.clone()).to_string();
    RASTER_PLACEHOLDERS
        .iter()
        .any(|name| text.contains(&format!("{{{name}}}")))
}

fn resolve(raw: &Map<String, Value>, variant: &Path, out: &Path) -> Map<String, Value> {
    let resolved = substitute(&Value::Object(raw.clone()), &|name| {
        if name == "out" {
            out.display().to_string()
        } else if RASTER_PLACEHOLDERS.contains(&name) {
            variant.display().to_string()
        } else {
            fixtures().path(name).display().to_string()
        }
    });
    resolved.as_object().cloned().unwrap()
}

fn sweep(broken: bool) -> Vec<String> {
    let root = tempfile::tempdir().unwrap();
    build_variants(root.path());
    let mut cases = Vec::new();
    for tool in mine() {
        let Some(raw) = tool
            .examples
            .iter()
            .map(|example| parse(example).unwrap())
            .find(uses_raster)
        else {
            continue;
        };
        let header_only = matches!(tool.name, "image-metadata" | "exif-viewer");
        for variant in VARIANTS
            .iter()
            .filter(|variant| variant.broken == broken)
            .filter(|variant| !(header_only && variant.name == "truncated"))
        {
            cases.push((tool, raw.clone(), variant));
        }
    }
    let failures = Mutex::new(Vec::new());
    let next = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                loop {
                    let index = next.fetch_add(1, Ordering::Relaxed);
                    let Some((tool, raw, variant)) = cases.get(index) else {
                        break;
                    };
                    let out = root.path().join("out").join(index.to_string());
                    fs::create_dir_all(&out).unwrap();
                    let args = resolve(raw, &root.path().join(variant.file), &out);
                    let found = Found { tool, alias: None };
                    let label = format!("{} with a {} input", tool.name, variant.name);
                    let problem = match catch_unwind(AssertUnwindSafe(|| run_tool(&found, args))) {
                        Err(_) => Some(format!("{label}: panicked")),
                        Ok(Ok(output)) if broken => {
                            Some(format!("{label}: succeeded: {}", output.text))
                        }
                        Ok(Ok(output)) => output
                            .files
                            .iter()
                            .find(|file| {
                                !file.is_dir() && fs::metadata(file).map_or(0, |m| m.len()) == 0
                            })
                            .map(|file| format!("{label}: wrote empty {}", file.display())),
                        Ok(Err(error))
                            if !ErrorKind::of(&error).is_clean()
                                && (broken || !RUNTIME_OUTCOMES.contains(&tool.name)) =>
                        {
                            Some(format!("{label}: unclean error: {error:#}"))
                        }
                        Ok(Err(_)) => None,
                    };
                    if let Some(problem) = problem {
                        failures.lock().unwrap().push(problem);
                    }
                }
            });
        }
    });
    let mut failures = failures.into_inner().unwrap();
    failures.sort();
    failures
}

#[test]
fn odd_but_valid_inputs_never_crash() {
    let failures = sweep(false);
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn broken_inputs_give_clean_errors() {
    let failures = sweep(true);
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

pub fn run_ok(name: &str, args: Value) -> crate::output::Output {
    let found = registry::find(name).unwrap();
    run_tool(&found, args.as_object().cloned().unwrap())
        .unwrap_or_else(|error| panic!("{name} failed: {error:#}"))
}

pub fn run_invalid(name: &str, args: Value) -> String {
    run_failing(name, args, ErrorKind::Invalid)
}

pub fn run_unsupported(name: &str, args: Value) -> String {
    run_failing(name, args, ErrorKind::Unsupported)
}

pub fn run_failed(name: &str, args: Value) -> String {
    run_failing(name, args, ErrorKind::Failed)
}

fn run_failing(name: &str, args: Value, kind: ErrorKind) -> String {
    let found = registry::find(name).unwrap();
    let error = run_tool(&found, args.as_object().cloned().unwrap()).unwrap_err();
    assert_eq!(ErrorKind::of(&error), kind, "{name}: {error:#}");
    error.to_string()
}

pub fn text(path: &Path) -> String {
    path.display().to_string()
}
