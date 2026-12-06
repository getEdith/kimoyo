use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use anyhow::{Context, Result};
use regex::Regex;
use resvg::usvg;
use roxmltree::{Document, Node, NodeType, ParsingOptions};
use serde_json::json;

use super::render::{self, RASTER, Rgba, unsupported};
use crate::output::{self, Output};
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, choice, file, files, float, int, out, short};
use crate::{aliases, examples, params};

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "svg-optimizer",
            Category::Design,
            "Shrink SVG files: drop comments, metadata and editor junk, round numbers and collapse whitespace",
            params![
                file("input", "SVG file to optimize").pos(),
                choice("mode", "minify keeps the structure; normalize rewrites shapes as plain paths with usvg", &["minify", "normalize"]).default("minify"),
                int("precision", "Decimal places kept in numbers", 0, 8).default("3"),
                out("Output SVG file"),
            ],
            svg_optimizer,
        )
        .examples(examples![
            example("Minify an SVG", r##"{"input":"{svg}","output":"{out}/icon.min.svg"}"##).expect("mode: minify"),
            example("Normalize shapes to paths", r##"{"input":"{svg}","mode":"normalize","precision":2,"output":"{out}/icon.paths.svg"}"##).expect("mode: normalize"),
        ])
        .writes()
        .aliases(aliases![
            alias("svg-tools", "Clean up, minify and normalize SVG files"),
            alias("svg-minifier", "Minify SVG files"),
        ]),
        Tool::new(
            "svg-to-png",
            Category::Design,
            "Render SVG files to PNG, JPG or WebP at any size, with the bundled fonts",
            params![
                files("input", "SVG files to render").len(1, 200).pos(),
                int("width", "Output width in pixels (height follows the aspect ratio unless given)", 1, 16_384).optional(),
                int("height", "Output height in pixels", 1, 16_384).optional(),
                float("scale", "Scale factor when no width or height is given", 0.05, 32.0).default("1"),
                short("background", "Fill behind the drawing, for example white").len(1, 40).optional(),
                choice("format", "Image format (defaults to the output extension, else png)", RASTER).optional(),
                out("Output file, or a folder when several inputs are given"),
            ],
            svg_to_png,
        )
        .examples(examples![
            example("Render at 512 pixels wide", r##"{"input":["{svg}"],"width":512,"output":"{out}/icon.png"}"##).expect("\"width\":512"),
            example("Double size JPG on white", r##"{"input":["{svg}"],"scale":2,"background":"white","format":"jpg","output":"{out}/icon.jpg"}"##).expect("\"height\":240"),
        ])
        .writes()
        .aliases(aliases![alias("svg-rasterizer", "Turn SVG into a bitmap image")]),
        Tool::new(
            "svg-inspector",
            Category::Design,
            "Report an SVG's size, viewBox, element counts, colors, fonts, embedded images and risky content",
            params![file("input", "SVG file to inspect").pos()],
            svg_inspector,
        )
        .examples(examples![
            example("Inspect an icon", r##"{"input":"{svg}"}"##).expect("viewBox: 0 0 120 120"),
        ]),
    ]
}

const EDITOR_NAMESPACES: &[&str] = &[
    "http://www.inkscape.org/namespaces/inkscape",
    "http://sodipodi.sourceforge.net/DTD/sodipodi-0.dtd",
    "http://www.bohemiancoding.com/sketch/ns",
    "http://ns.adobe.com/AdobeIllustrator/10.0/",
    "http://ns.adobe.com/Graphs/1.0/",
    "http://ns.adobe.com/AdobeSVGViewerExtensions/3.0/",
    "http://ns.adobe.com/Variables/1.0/",
    "http://ns.adobe.com/SaveForWeb/1.0/",
    "http://ns.adobe.com/Extensibility/1.0/",
    "http://ns.adobe.com/Flows/1.0/",
    "http://ns.adobe.com/ImageReplacement/1.0/",
    "http://ns.adobe.com/GenericCustomNamespace/1.0/",
    "http://ns.adobe.com/XPath/1.0/",
    "http://www.serif.com/",
    "http://purl.org/dc/elements/1.1/",
    "http://creativecommons.org/ns#",
    "http://www.w3.org/1999/02/22-rdf-syntax-ns#",
];

const SVG_NS: &str = "http://www.w3.org/2000/svg";
const XLINK_NS: &str = "http://www.w3.org/1999/xlink";
const XML_NS: &str = "http://www.w3.org/XML/1998/namespace";

const NUMERIC_ATTRS: &[&str] = &[
    "d",
    "points",
    "transform",
    "gradientTransform",
    "patternTransform",
    "viewBox",
    "x",
    "y",
    "x1",
    "y1",
    "x2",
    "y2",
    "cx",
    "cy",
    "r",
    "rx",
    "ry",
    "fx",
    "fy",
    "width",
    "height",
    "stroke-width",
    "offset",
    "opacity",
    "fill-opacity",
    "stroke-opacity",
    "stop-opacity",
    "font-size",
    "dx",
    "dy",
    "stroke-dasharray",
    "stroke-dashoffset",
    "stroke-miterlimit",
    "stdDeviation",
];

fn number_re() -> Option<&'static Regex> {
    static RE: OnceLock<Option<Regex>> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"-?(?:\d+\.\d*|\.\d+|\d+)(?:[eE][-+]?\d+)?").ok())
        .as_ref()
}

fn round_number(raw: &str, precision: usize) -> String {
    let Ok(value) = raw.parse::<f64>() else {
        return raw.to_owned();
    };
    if !raw.contains(['.', 'e', 'E']) {
        return raw.to_owned();
    }
    let mut text = format!("{value:.precision$}");
    if text.contains('.') {
        text = text.trim_end_matches('0').trim_end_matches('.').to_string();
    }
    if text == "-0" {
        text = String::from("0");
    }
    if let Some(rest) = text.strip_prefix("0.") {
        text = format!(".{rest}");
    } else if let Some(rest) = text.strip_prefix("-0.") {
        text = format!("-.{rest}");
    }
    text
}

fn round_numbers(value: &str, precision: usize) -> String {
    let Some(re) = number_re() else {
        return collapse_space(value);
    };
    let rounded = re.replace_all(value, |captures: &regex::Captures<'_>| {
        round_number(captures.get(0).map_or("", |m| m.as_str()), precision)
    });
    collapse_space(&rounded)
}

fn collapse_space(value: &str) -> String {
    value.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn esc_attr(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('"', "&quot;")
}

fn esc_text(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

struct Minifier {
    precision: usize,
    removed: usize,
    prefixes: BTreeMap<String, String>,
}

fn qualified(
    node: Node<'_, '_>,
    namespace: Option<&str>,
    local: &str,
    prefixes: &mut BTreeMap<String, String>,
) -> String {
    match namespace {
        None | Some(SVG_NS) => local.to_owned(),
        Some(XLINK_NS) => {
            drop(prefixes.insert("xlink".to_owned(), XLINK_NS.to_owned()));
            format!("xlink:{local}")
        }
        Some(XML_NS) => format!("xml:{local}"),
        Some(uri) => match node.lookup_prefix(uri) {
            Some(prefix) if !prefix.is_empty() => {
                drop(prefixes.insert(prefix.to_owned(), uri.to_owned()));
                format!("{prefix}:{local}")
            }
            _ => local.to_owned(),
        },
    }
}

fn is_editor(namespace: Option<&str>) -> bool {
    namespace.is_some_and(|uri| EDITOR_NAMESPACES.contains(&uri))
}

fn preserves_space(node: Node<'_, '_>) -> bool {
    node.ancestors().any(|ancestor| {
        ancestor.is_element()
            && (matches!(
                ancestor.tag_name().name(),
                "text" | "tspan" | "textPath" | "style" | "script" | "title" | "desc"
            ) || ancestor.attribute((XML_NS, "space")) == Some("preserve"))
    })
}

impl Minifier {
    fn element(&mut self, node: Node<'_, '_>, out: &mut String) {
        let tag = node.tag_name();
        if is_editor(tag.namespace())
            || (tag.namespace() == Some(SVG_NS) && tag.name() == "metadata")
        {
            self.removed += 1;
            return;
        }
        let mut body = String::new();
        for child in node.children() {
            match child.node_type() {
                NodeType::Element => self.element(child, &mut body),
                NodeType::Text => {
                    let text = child.text().unwrap_or_default();
                    if preserves_space(child) {
                        if matches!(node.tag_name().name(), "style" | "script") {
                            let trimmed = text.trim();
                            if !trimmed.is_empty() {
                                if text.contains('<') || text.contains('&') {
                                    let _ = write!(
                                        body,
                                        "<![CDATA[{}]]>",
                                        trimmed.replace("]]>", "]]]]><![CDATA[>")
                                    );
                                } else {
                                    body.push_str(trimmed);
                                }
                            }
                        } else {
                            body.push_str(&esc_text(text));
                        }
                    } else if !text.trim().is_empty() {
                        body.push_str(&esc_text(&collapse_space(text)));
                    }
                }
                NodeType::Comment => self.removed += 1,
                _ => {}
            }
        }
        let name = tag.name();
        let empty_container = matches!(name, "g" | "defs") && body.is_empty();
        if empty_container && node.attribute("id").is_none() && node.parent_element().is_some() {
            self.removed += 1;
            return;
        }
        let qualified_name = qualified(node, tag.namespace(), name, &mut self.prefixes);
        let _ = write!(out, "<{qualified_name}");
        let parent_ns = node
            .parent_element()
            .and_then(|parent| parent.tag_name().namespace());
        if let Some(namespace) = tag.namespace() {
            if node.parent_element().is_none() || parent_ns != Some(namespace) {
                if !qualified_name.contains(':') {
                    let _ = write!(out, " xmlns=\"{}\"", esc_attr(namespace));
                }
            }
        }
        let root = node.parent_element().is_none();
        let mut attrs = String::new();
        for attribute in node.attributes() {
            if is_editor(attribute.namespace()) {
                self.removed += 1;
                continue;
            }
            let local = attribute.name();
            if attribute.namespace().is_none() && local == "version" && root {
                continue;
            }
            if attribute.namespace().is_none() && matches!(local, "data-name") {
                continue;
            }
            let attr_name = qualified(node, attribute.namespace(), local, &mut self.prefixes);
            let value = if attribute.namespace().is_none() && NUMERIC_ATTRS.contains(&local) {
                round_numbers(attribute.value(), self.precision)
            } else if local == "style" {
                collapse_space(attribute.value())
                    .trim_end_matches(';')
                    .to_owned()
            } else {
                attribute.value().to_owned()
            };
            if local == "style" && value.is_empty() {
                continue;
            }
            let _ = write!(attrs, " {attr_name}=\"{}\"", esc_attr(&value));
        }
        if root {
            out.push_str("\u{0}NS\u{0}");
        }
        out.push_str(&attrs);
        if body.is_empty() {
            out.push_str("/>");
        } else {
            let _ = write!(out, ">{body}</{qualified_name}>");
        }
    }
}

pub fn minify(text: &str, precision: usize) -> Result<(String, usize)> {
    let document = Document::parse_with_options(
        text,
        ParsingOptions {
            allow_dtd: true,
            ..ParsingOptions::default()
        },
    )
    .map_err(|error| unsupported(format!("not valid SVG XML: {error}")))?;
    let root = document.root_element();
    if root.tag_name().name() != "svg" {
        return Err(unsupported("the root element is not <svg>"));
    }
    let mut minifier = Minifier {
        precision,
        removed: document.root().children().filter(Node::is_comment).count(),
        prefixes: BTreeMap::new(),
    };
    let mut out = String::new();
    minifier.element(root, &mut out);
    let mut declarations = String::new();
    for (prefix, uri) in &minifier.prefixes {
        let _ = write!(declarations, " xmlns:{prefix}=\"{}\"", esc_attr(uri));
    }
    Ok((
        out.replacen("\u{0}NS\u{0}", &declarations, 1),
        minifier.removed,
    ))
}

fn read_svg(path: &Path) -> Result<String> {
    let bytes = fs::read(path).with_context(|| format!("failed to read {}", path.display()))?;
    String::from_utf8(bytes)
        .map_err(|_| unsupported(format!("{} is not UTF-8 SVG text", path.display())))
}

fn svg_optimizer(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let text = read_svg(&input)?;
    let precision = args.usize("precision")?;
    let mode = args.str("mode")?;
    let (result, removed) = if mode == "normalize" {
        let tree = render::tree(&text, render::font_db(&text, None))?;
        let options = usvg::WriteOptions {
            coordinates_precision: precision as u8,
            transforms_precision: precision as u8,
            indent: usvg::Indent::None,
            attributes_indent: usvg::Indent::None,
            ..usvg::WriteOptions::default()
        };
        (tree.to_string(&options), 0)
    } else {
        minify(&text, precision)?
    };
    let path = output::target(args, Some(&input), "image", "min", "svg");
    output::write(&path, result.as_bytes())?;
    let before = text.len();
    let after = result.len();
    let saved = if before == 0 {
        0.0
    } else {
        (1.0 - after as f64 / before as f64) * 100.0
    };
    Ok(Output::written(
        &[path],
        json!({
            "mode": mode,
            "before_bytes": before,
            "after_bytes": after,
            "saved_percent": (saved * 10.0).round() / 10.0,
            "removed_nodes": removed,
        }),
    ))
}

fn svg_to_png(args: &Args) -> Result<Output> {
    let inputs = args.paths("input");
    let format = render::format(args, RASTER, "png");
    let background = render::opt_color(args, "background")?;
    let targets = output::targets(args, &inputs, "", &|_: &Path| format.clone())?;
    let jobs: Vec<(&PathBuf, &PathBuf)> = inputs.iter().zip(&targets).collect();
    let sizes = crate::tools::image::parallel(&jobs, |(input, path)| {
        let text = read_svg(input)?;
        let tree = render::tree(&text, render::font_db(&text, None))?;
        let size = tree.size();
        let (natural_width, natural_height) = (f64::from(size.width()), f64::from(size.height()));
        let (width, height) = match (args.opt_int("width"), args.opt_int("height")) {
            (Some(width), Some(height)) => (width as f64, height as f64),
            (Some(width), None) => (width as f64, width as f64 * natural_height / natural_width),
            (None, Some(height)) => (
                height as f64 * natural_width / natural_height,
                height as f64,
            ),
            (None, None) => {
                let scale = args.f64("scale")?;
                (natural_width * scale, natural_height * scale)
            }
        };
        let (width, height) = (
            width.round().max(1.0) as u32,
            height.round().max(1.0) as u32,
        );
        let image = render::render_tree(&tree, width, height, background)?;
        output::write(path, &render::encode(&image, &format, 92)?)?;
        Ok(json!({ "input": input.display().to_string(), "width": width, "height": height }))
    })?;
    let written = targets;
    Ok(Output::written(
        &written,
        json!({ "format": format, "images": sizes }),
    ))
}

fn color_values(value: &str, found: &mut BTreeSet<String>) {
    for part in value.split(';') {
        let (key, raw) = match part.split_once(':') {
            Some((key, raw)) => (key.trim(), raw.trim()),
            None => ("", part.trim()),
        };
        if !key.is_empty()
            && !matches!(
                key,
                "fill" | "stroke" | "stop-color" | "color" | "flood-color" | "lighting-color"
            )
        {
            continue;
        }
        if raw.is_empty()
            || raw.starts_with("url(")
            || matches!(raw, "none" | "currentColor" | "inherit" | "transparent")
        {
            continue;
        }
        if let Some(color) = Rgba::parse(raw) {
            found.insert(if color.a == 255 {
                color.hex()
            } else {
                color.css()
            });
        }
    }
}

fn svg_inspector(args: &Args) -> Result<Output> {
    let input = args.path("input")?;
    let text = read_svg(&input)?;
    let document = Document::parse_with_options(
        &text,
        ParsingOptions {
            allow_dtd: true,
            ..ParsingOptions::default()
        },
    )
    .map_err(|error| unsupported(format!("not valid SVG XML: {error}")))?;
    let root = document.root_element();
    if root.tag_name().name() != "svg" {
        return Err(unsupported("the root element is not <svg>"));
    }
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut colors = BTreeSet::new();
    let mut fonts = BTreeSet::new();
    let mut embedded = 0;
    let mut external = BTreeSet::new();
    let mut ids = 0;
    let mut handlers = 0;
    for node in document.descendants().filter(Node::is_element) {
        *counts.entry(node.tag_name().name().to_owned()).or_default() += 1;
        for attribute in node.attributes() {
            let name = attribute.name();
            let value = attribute.value();
            match name {
                "fill" | "stroke" | "stop-color" | "flood-color" | "lighting-color" | "color" => {
                    color_values(value, &mut colors);
                }
                "style" => {
                    color_values(value, &mut colors);
                    for part in value.split(';') {
                        if let Some(("font-family", family)) =
                            part.split_once(':').map(|(k, v)| (k.trim(), v.trim()))
                        {
                            fonts.insert(family.trim_matches(['\'', '"']).to_owned());
                        }
                    }
                }
                "font-family" => {
                    fonts.insert(value.trim_matches(['\'', '"']).to_owned());
                }
                "id" => ids += 1,
                "href" => {
                    if value.starts_with("data:") {
                        embedded += 1;
                    } else if !value.starts_with('#') {
                        external.insert(value.chars().take(200).collect::<String>());
                    }
                }
                _ if name.starts_with("on") => handlers += 1,
                _ => {}
            }
        }
    }
    let tree = render::tree(&text, render::font_db(&text, None))?;
    let size = tree.size();
    let bbox = tree.root().abs_bounding_box();
    let elements: usize = counts.values().sum();
    let scripts = counts.get("script").copied().unwrap_or_default();
    let data = json!({
        "file": input.display().to_string(),
        "bytes": text.len(),
        "width_attr": root.attribute("width"),
        "height_attr": root.attribute("height"),
        "view_box": root.attribute("viewBox"),
        "rendered_width": f64::from(size.width()),
        "rendered_height": f64::from(size.height()),
        "content_box": bbox.map(|rect| [rect.x(), rect.y(), rect.width(), rect.height()]),
        "elements": elements,
        "element_counts": counts,
        "ids": ids,
        "colors": colors,
        "fonts": fonts,
        "embedded_images": embedded,
        "external_references": external,
        "scripts": scripts,
        "event_handlers": handlers,
        "has_style_element": counts.contains_key("style"),
        "safe": scripts == 0 && handlers == 0 && external.is_empty(),
    });
    let mut lines = vec![
        format!("Size: {} x {}", size.width(), size.height()),
        format!("viewBox: {}", root.attribute("viewBox").unwrap_or("none")),
        format!("Bytes: {}", text.len()),
        format!("Elements: {elements}"),
    ];
    let top: Vec<String> = {
        let mut sorted: Vec<(&String, &usize)> = counts.iter().collect();
        sorted.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
        sorted
            .iter()
            .take(8)
            .map(|(name, count)| format!("{name} {count}"))
            .collect()
    };
    lines.push(format!("Most used: {}", top.join(", ")));
    lines.push(format!(
        "Colors ({}): {}",
        colors.len(),
        colors
            .iter()
            .take(24)
            .cloned()
            .collect::<Vec<_>>()
            .join(" ")
    ));
    if !fonts.is_empty() {
        lines.push(format!(
            "Fonts: {}",
            fonts.iter().cloned().collect::<Vec<_>>().join(", ")
        ));
    }
    lines.push(format!("Embedded images: {embedded}"));
    if !external.is_empty() {
        lines.push(format!("External references: {}", external.len()));
    }
    if scripts > 0 || handlers > 0 {
        lines.push(format!(
            "Warning: {scripts} script elements and {handlers} event handlers"
        ));
    }
    Ok(Output::with(lines.join("\n"), data))
}

#[cfg(test)]
mod tests {
    use serde_json::{Map, Value};

    use super::*;
    use crate::spec::validate;

    fn run(name: &str, args: Value) -> Result<Output> {
        let tool = tools().into_iter().find(|tool| tool.name == name).unwrap();
        let map: Map<String, Value> = args.as_object().cloned().unwrap();
        (tool.run)(&validate(tool.params, map)?)
    }

    const SAMPLE: &str = r##"<?xml version="1.0" encoding="UTF-8"?>
<!-- Generator: Some Editor -->
<svg xmlns="http://www.w3.org/2000/svg" xmlns:inkscape="http://www.inkscape.org/namespaces/inkscape" xmlns:xlink="http://www.w3.org/1999/xlink" width="120" height="60" viewBox="0 0 120 60" version="1.1">
  <metadata><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"/></metadata>
  <g inkscape:label="Layer 1">
    <rect x="10.123456" y="10.000001" width="40" height="40" fill="#ff0000"/>
    <circle cx="90.55555" cy="30" r="20" style="fill: rgb(0, 0, 255); "/>
    <g></g>
    <text x="10" y="58" font-family="Geist">Hi &amp; bye</text>
  </g>
</svg>"##;

    #[test]
    fn minifies_svg() {
        let (out, removed) = minify(SAMPLE, 2).unwrap();
        assert!(removed >= 3);
        assert!(!out.contains("inkscape") && !out.contains("metadata") && !out.contains("<!--"));
        assert!(
            out.contains("x=\"10.12\"") && out.contains("y=\"10\"") && out.contains("cx=\"90.56\"")
        );
        assert!(out.contains("Hi &amp; bye"));
        assert!(!out.contains("<g></g>") && !out.contains("<g/>"));
        assert!(out.starts_with("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"120\""));
        let image = render::render(&out, 120, 60).unwrap();
        assert_eq!(image.get_pixel(30, 30).0, [255, 0, 0, 255]);
        assert_eq!(image.get_pixel(90, 30).0, [0, 0, 255, 255]);
    }

    #[test]
    fn converts_and_inspects() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("logo.svg");
        fs::write(&input, SAMPLE).unwrap();
        let output = run(
            "svg-to-png",
            json!({ "input": [input.to_string_lossy()], "width": 240 }),
        )
        .unwrap();
        let path = &output.files[0];
        assert_eq!(path, &dir.path().join("logo.png"));
        let image = image::open(path).unwrap();
        assert_eq!((image.width(), image.height()), (240, 120));
        let output = run("svg-inspector", json!({ "input": input.to_string_lossy() })).unwrap();
        assert_eq!(output.data["elements"], 8);
        assert_eq!(output.data["colors"], json!(["#0000ff", "#ff0000"]));
        assert_eq!(output.data["rendered_width"], 120.0);
        let optimized = run("svg-optimizer", json!({ "input": input.to_string_lossy() })).unwrap();
        assert!(
            optimized.data["after_bytes"].as_u64().unwrap()
                < optimized.data["before_bytes"].as_u64().unwrap()
        );
        assert!(optimized.files[0].ends_with("logo-min.svg"));
        let normalized = run(
            "svg-optimizer",
            json!({ "input": input.to_string_lossy(), "mode": "normalize" }),
        )
        .unwrap();
        assert!(
            fs::read_to_string(&normalized.files[0])
                .unwrap()
                .contains("<path")
        );
    }
}
