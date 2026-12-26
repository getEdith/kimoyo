use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use image::DynamicImage;
use serde_json::{Map, Value, json};

use super::image::{self as pictures, Encoding, Format};
use super::media;
use super::pdf::render::{open_pdf, open_pdf_bytes};
use super::preview::{self, Fit};
use crate::host::{AUDIO, VIDEO};
use crate::output::{self, Output};
use crate::progress::{self, Tracker};
use crate::registry::{self, Category, Tool, alias, example};
use crate::spec::{self, Args, ErrorKind, choice, files, flag, float, int, invalid, out, short};
use crate::{aliases, examples, params};

const NAME: &str = "file-thumbnail";
const FORMATS: &[&str] = &["png", "jpeg", "webp", "qoi", "pnm", "farbfeld"];

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            NAME,
            Category::Files,
            "Make a thumbnail that fits a box from any image, SVG, PDF, video, audio, Word (.docx) or PowerPoint (.pptx) file: a picture's first frame, a document page, a video's poster frame or an audio waveform",
            params![
                files("input", "Files to make thumbnails of; one that cannot be read is reported in the result and does not stop the others").pos().streamed(),
                int("max_width", "Largest thumbnail width in pixels", 16, 8_192).default("512"),
                int("max_height", "Largest thumbnail height in pixels", 16, 8_192).default("512"),
                flag("upscale", "Enlarge a source that is smaller than the box; without it an SVG is drawn at most at its own size and a page at most at 72 dpi"),
                int("page", "Page of a PDF, .docx or .pptx file to draw", 1, 100_000).default("1"),
                short("password", "Password of an encrypted PDF").len(1, 256).optional(),
                float("time", "Time of a video's poster frame in seconds, or as m:ss; past the end is the last frame (default: 10 percent into the video)", 0.0, 86_400.0).optional(),
                choice("format", "Image format (default: from the output name, else png); WebP is lossless; qoi, pnm (binary P6) and farbfeld are simple pixel formats that need no image decoder; jpeg and pnm fill transparent areas with white", FORMATS).optional(),
                int("quality", "JPEG quality", 1, 100).default("90"),
                out("Output image, or a folder when several inputs are given"),
            ],
            file_thumbnail,
        )
        .examples(examples![
            example("One size for a mixed set of files", r##"{"input":["{photo}","{svg}","{pdf}","{h264}","{wav}","{docx}"],"max_width":256,"max_height":256,"output":"{out}/thumbs"}"##).expect("256x192"),
            example("Second page of a PDF as JPEG", r##"{"input":["{pdf}"],"page":2,"max_width":400,"max_height":400,"output":"{out}/page.jpg"}"##).expect("pdf"),
            example("Raw pixels of a video frame at 1 second", r##"{"input":["{h264}"],"time":1,"max_width":96,"max_height":96,"output":"{out}/poster.qoi"}"##).expect("video"),
            example("Enlarge an icon to fill the box", r##"{"input":["{svg}"],"max_width":600,"max_height":600,"upscale":true,"output":"{out}/icon.png"}"##).expect("svg"),
        ])
        .writes()
        .aliases(aliases![
            alias("thumbnail-generator", "Make thumbnails of images, PDFs, videos, audio and documents"),
            alias("quick-look", "A picture of what any file looks like"),
        ]),
    ]
}

#[derive(Debug, Clone, Copy)]
enum Kind {
    Image,
    Svg,
    Pdf,
    Video,
    Audio,
    Document(&'static str),
}

impl Kind {
    const fn name(self) -> &'static str {
        match self {
            Self::Image => "image",
            Self::Svg => "svg",
            Self::Pdf => "pdf",
            Self::Video => "video",
            Self::Audio => "audio",
            Self::Document(_) => "document",
        }
    }

    fn of(path: &Path) -> Result<Self> {
        let head = super::files::read_head(path, 4_096)?;
        let extension = preview::extension(path);
        if pictures::identify(&head, path).is_some() {
            return Ok(Self::Image);
        }
        match extension.as_str() {
            "svg" => return Ok(Self::Svg),
            "docx" => return Ok(Self::Document("docx-to-pdf")),
            "pptx" => return Ok(Self::Document("pptx-to-pdf")),
            "pdf" => return Ok(Self::Pdf),
            _ if head.starts_with(b"%PDF-") => return Ok(Self::Pdf),
            _ => {}
        }
        match media::has_video(path) {
            Ok(true) => return Ok(Self::Video),
            Err(_) if VIDEO.contains(&extension.as_str()) => return Ok(Self::Video),
            _ => {}
        }
        if AUDIO.contains(&extension.as_str()) || media::has_audio(path) {
            Ok(Self::Audio)
        } else if pictures::detect(path).is_ok() {
            Ok(Self::Image)
        } else {
            Err(spec::unsupported(format!(
                "{} is not an image, SVG, PDF, video, audio, .docx or .pptx file that Kimoyo can read",
                path.display()
            )))
        }
    }
}

struct Options {
    fit: Fit,
    page: usize,
    password: Option<String>,
    time: Option<f64>,
}

fn document_pdf(path: &Path, converter: &str) -> Result<Vec<u8>> {
    let tool = registry::find(converter)
        .with_context(|| format!("{converter} is missing"))?
        .tool;
    let folder = tempfile::tempdir().context("failed to create a temporary folder")?;
    let target = folder.path().join("document.pdf");
    let mut given = Map::new();
    drop(given.insert("input".to_owned(), json!(path.display().to_string())));
    let args = spec::validate_tool(NAME, tool.params, given)?
        .with("output", json!(target.display().to_string()));
    (tool.run)(&args)?;
    fs::read(&target).context("failed to read the converted document")
}

fn render(path: &Path, kind: Kind, options: &Options) -> Result<DynamicImage> {
    if !matches!(kind, Kind::Video | Kind::Audio) {
        spec::check_file("input", &path.display().to_string(), true, Some(NAME))?;
    }
    let fit = options.fit;
    match kind {
        Kind::Image => Ok(preview::raster(&pictures::load(path)?, fit)),
        Kind::Svg => preview::svg(path, fit),
        Kind::Pdf => {
            let document = open_pdf(path, options.password.as_deref())?;
            preview::pdf(&document, options.page, fit)
        }
        Kind::Document(converter) => {
            let bytes = document_pdf(path, converter)?;
            let document = open_pdf_bytes(bytes, None, &path.display().to_string())?;
            preview::pdf(&document, options.page, fit)
        }
        Kind::Video => media::poster(path, options.time, fit).map(DynamicImage::ImageRgb8),
        Kind::Audio => {
            media::waveform_image(path, fit.width, fit.height).map(DynamicImage::ImageRgba8)
        }
    }
}

fn output_format(args: &Args) -> Result<Format> {
    if let Some(name) = args.opt_str("format") {
        return Format::from_name(name).context("unknown format");
    }
    match pictures::requested_format(args)? {
        None => Ok(Format::Png),
        Some(format) if FORMATS.contains(&format.name()) => Ok(format),
        Some(format) => Err(invalid(format!(
            "cannot write a .{} thumbnail; `output` must end in .png, .jpg, .webp, .qoi, .ppm or .ff",
            format.ext()
        ))),
    }
}

struct Made {
    entry: Value,
    failure: Option<String>,
}

fn make(
    input: &Path,
    target: &Path,
    options: &Options,
    format: Format,
    quality: u8,
) -> Result<Made> {
    let kind = Kind::of(input);
    let name = kind.as_ref().ok().map(|kind| kind.name());
    let source = input.display().to_string();
    match kind.and_then(|kind| render(input, kind, options)) {
        Ok(image) => {
            let encoding = Encoding {
                quality: Some(quality),
                ..Encoding::default()
            };
            output::write(target, &pictures::encode(&image, format, encoding)?)?;
            Ok(Made {
                entry: json!({
                    "source": source,
                    "output": target.display().to_string(),
                    "width": image.width(),
                    "height": image.height(),
                    "kind": name,
                }),
                failure: None,
            })
        }
        Err(error) if ErrorKind::of(&error) == ErrorKind::Cancelled => Err(error),
        Err(error) => {
            let message = format!("{error:#}");
            Ok(Made {
                entry: json!({
                    "source": source,
                    "output": null,
                    "width": null,
                    "height": null,
                    "kind": name,
                    "error": message,
                }),
                failure: Some(format!("{source}: {message}")),
            })
        }
    }
}

fn file_thumbnail(args: &Args) -> Result<Output> {
    let inputs = args.paths("input");
    let format = output_format(args)?;
    let quality = args.int("quality")? as u8;
    let options = Options {
        fit: Fit {
            width: args.uint("max_width")?,
            height: args.uint("max_height")?,
            upscale: args.bool("upscale"),
        },
        page: args.usize("page")?,
        password: args.opt_str("password").map(str::to_owned),
        time: args.opt_f64("time"),
    };
    let targets = output::targets(args, &inputs, "thumbnail", &|_| format.ext().to_owned())?;
    if inputs
        .iter()
        .zip(&targets)
        .any(|(input, target)| media::same_file(input, target))
    {
        return Err(invalid("`output` must not be the input file"));
    }
    let jobs: Vec<(&PathBuf, &PathBuf)> = inputs.iter().zip(&targets).collect();
    let tracker = Tracker::new(jobs.len() as u64, "files");
    let quiet = progress::muted();
    let made = pictures::parallel(&jobs, |(input, target)| {
        tracker.advance(0)?;
        let made = progress::scope(quiet.clone(), || {
            make(input, target, &options, format, quality)
        })?;
        tracker.advance(1)?;
        Ok(made)
    })?;
    let written: Vec<PathBuf> = targets
        .iter()
        .zip(&made)
        .filter(|(_, made)| made.failure.is_none())
        .map(|(target, _)| target.clone())
        .collect();
    let mut output = Output::written(&written, Value::Null);
    for made in &made {
        let line = made.failure.as_ref().map_or_else(
            || {
                format!(
                    "{}: {} {}x{}",
                    made.entry["source"].as_str().unwrap_or_default(),
                    made.entry["kind"].as_str().unwrap_or_default(),
                    made.entry["width"],
                    made.entry["height"]
                )
            },
            |failure| format!("Failed: {failure}"),
        );
        output.text.push('\n');
        output.text.push_str(&line);
    }
    if let Some(data) = output.data.as_object_mut() {
        drop(data.insert("format".to_owned(), json!(format.name())));
        drop(data.insert("failed".to_owned(), json!(made.len() - written.len())));
        drop(data.insert(
            "results".to_owned(),
            made.into_iter().map(|made| made.entry).collect(),
        ));
    }
    Ok(output)
}
