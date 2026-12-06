use std::fmt::Write as _;
use std::sync::OnceLock;

use anyhow::{Context, Result, anyhow};
use image::codecs::png::PngEncoder;
use image::{ExtendedColorType, ImageEncoder as _};
use latex_rust::{Dim, MathFont, MathStyle, SvgOptions};
use lopdf::{Document, Object, Stream, dictionary};
use resvg::tiny_skia::{Pixmap, Transform};
use resvg::usvg::{self, FillRule, Node, Paint, tiny_skia_path::PathSegment};
use serde_json::json;

use super::invalid;
use crate::output::{self, Output};
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, choice, float, int, out, short, text};
use crate::{aliases, examples, params};

const MAX_PIXELS: u64 = 100_000_000;

pub fn tool() -> Tool {
    Tool::new(
        "latex-math",
        Category::Text,
        "Render LaTeX math (inline or display: fractions, roots, matrices, Greek, operators, aligned and cases environments) to SVG, PNG or PDF. It typesets math formulas only, not full LaTeX documents",
        params![
            text("latex", "LaTeX math, optionally wrapped in $...$, $$...$$, \\(...\\) or \\[...\\]").pos().len(1, 100_000),
            choice("format", "Output format", &["svg", "png", "pdf"]).default("svg"),
            choice("mode", "Display style (big operators, stacked limits) or inline text style; auto picks display unless the math is wrapped in $...$ or \\(...\\)", &["auto", "display", "inline"]).default("auto"),
            int("size", "Font size in points", 4, 400).default("24"),
            int("dpi", "Pixels per inch for PNG output", 36, 1_200).default("300"),
            short("color", "Ink color, such as black, #1e3a8a or rgb(0,0,0)").len(1, 64).default("black"),
            short("background", "Background color; transparent when omitted").len(1, 64).optional(),
            float("padding", "Space around the formula, in points", 0.0, 500.0).default("4"),
            out("Output file; the extension follows `format`"),
        ],
        run,
    )
    .writes()
    .examples(examples![
        example("Quadratic formula as SVG", r##"{"latex":"x = \\frac{-b \\pm \\sqrt{b^2 - 4ac}}{2a}","output":"{out}/quadratic.svg"}"##).expect("format: svg"),
        example("Matrix as a white PNG", r##"{"latex":"A = \\begin{pmatrix} \\alpha & \\beta \\\\ \\gamma & \\delta \\end{pmatrix}","format":"png","background":"white","output":"{out}/matrix.png"}"##).expect("format: png"),
        example("Aligned equations as PDF", r##"{"latex":"\\begin{aligned} \\sum_{k=1}^{n} k &= \\frac{n(n+1)}{2} \\\\ \\int_0^\\infty e^{-x^2}\\,dx &= \\frac{\\sqrt{\\pi}}{2} \\end{aligned}","format":"pdf","output":"{out}/sums.pdf"}"##).expect("format: pdf"),
    ])
    .aliases(aliases![
        alias("latex-editor", "Write LaTeX math and render it to an image"),
        alias("latex-to-svg", "Render LaTeX math to SVG").preset(&[("format", "svg")]),
        alias("latex-to-png", "Render LaTeX math to PNG").preset(&[("format", "png")]),
        alias("latex-to-pdf", "Render LaTeX math to PDF").preset(&[("format", "pdf")]),
        alias("equation-editor", "Typeset a math equation"),
        alias("math-to-image", "Turn a LaTeX formula into an image"),
    ])
}

fn font() -> Result<&'static MathFont> {
    static FONT: OnceLock<Option<MathFont>> = OnceLock::new();
    FONT.get_or_init(|| MathFont::stix_two_math().ok())
        .as_ref()
        .ok_or_else(|| anyhow!("cannot load the bundled STIX Two Math font"))
}

fn unwrap_delimiters(source: &str) -> (&str, Option<bool>) {
    let trimmed = source.trim();
    let pairs = [
        ("$$", "$$", true),
        ("\\[", "\\]", true),
        ("\\(", "\\)", false),
        ("$", "$", false),
    ];
    for (open, close, display) in pairs {
        if trimmed.len() >= open.len() + close.len() {
            if let Some(inner) = trimmed
                .strip_prefix(open)
                .and_then(|rest| rest.strip_suffix(close))
            {
                return (inner.trim(), Some(display));
            }
        }
    }
    (trimmed, None)
}

fn color(raw: &str, key: &str) -> Result<[u8; 4]> {
    csscolorparser::parse(raw)
        .map(|parsed| parsed.to_rgba8())
        .map_err(|error| invalid(format!("`{key}` {raw:?} is not a color: {error}")))
}

fn view_box(svg: &str) -> Result<[f64; 4]> {
    let start = svg
        .find("viewBox=\"")
        .map(|index| index + "viewBox=\"".len())
        .context("the renderer returned an SVG without a viewBox")?;
    let end = svg[start..]
        .find('"')
        .context("the renderer returned a broken viewBox")?;
    let numbers: Vec<f64> = svg[start..start + end]
        .split_whitespace()
        .filter_map(|part| part.parse().ok())
        .collect();
    match numbers.as_slice() {
        [x, y, w, h] => Ok([*x, *y, *w, *h]),
        _ => Err(anyhow!("the renderer returned a broken viewBox")),
    }
}

fn inner(svg: &str) -> Result<&str> {
    let open = svg
        .find("<svg")
        .context("the renderer returned no <svg> element")?;
    let body_start = svg[open..]
        .find('>')
        .map(|index| open + index + 1)
        .context("the renderer returned a broken <svg> element")?;
    let body_end = svg
        .rfind("</svg>")
        .context("the renderer returned an unterminated SVG")?;
    Ok(&svg[body_start..body_end])
}

struct Rendered {
    svg: String,
    width_pt: f64,
    height_pt: f64,
    display: bool,
}

fn render_svg(args: &Args) -> Result<Rendered> {
    let (source, hint) = unwrap_delimiters(args.str("latex")?);
    if source.is_empty() {
        return Err(invalid("`latex` holds no math"));
    }
    let display = match args.str("mode")? {
        "display" => true,
        "inline" => false,
        _ => hint.unwrap_or(true),
    };
    let [r, g, b, _] = color(args.str("color")?, "color")?;
    let background = args
        .opt_str("background")
        .map(|raw| color(raw, "background"))
        .transpose()?;
    let font = font()?;
    let ast = latex_rust::parse(source).map_err(|error| invalid(format!("LaTeX: {error}")))?;
    let style = if display {
        MathStyle::Display
    } else {
        MathStyle::Text
    };
    let size = Dim::from_i64(args.int("size")?);
    let tree = latex_rust::layout_with_em_size_pt(&ast, font, style, &size)
        .map_err(|error| invalid(format!("LaTeX: {error}")))?;
    let options = SvgOptions {
        font_size_pt: size,
        color: latex_rust::Color::rgb(r, g, b),
        display,
    };
    let image = latex_rust::render_svg_with_metrics(&tree, font, &options)
        .map_err(|error| invalid(format!("LaTeX: {error}")))?;
    let [x, y, w, h] = view_box(&image.svg)?;
    let pad = args.f64("padding")?;
    let (x, y, w, h) = (x - pad, y - pad, w + 2.0 * pad, h + 2.0 * pad);
    if w <= 0.0 || h <= 0.0 {
        return Err(invalid("the formula has no visible ink"));
    }
    let mut svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w:.3}pt\" height=\"{h:.3}pt\" viewBox=\"{x:.3} {y:.3} {w:.3} {h:.3}\">"
    );
    if let Some([br, bg, bb, ba]) = background {
        let _ = write!(
            svg,
            "<rect x=\"{x:.3}\" y=\"{y:.3}\" width=\"{w:.3}\" height=\"{h:.3}\" fill=\"#{br:02x}{bg:02x}{bb:02x}\" fill-opacity=\"{:.3}\"/>",
            f64::from(ba) / 255.0
        );
    }
    svg.push_str(inner(&image.svg)?.trim());
    svg.push_str("</svg>\n");
    Ok(Rendered {
        svg,
        width_pt: w,
        height_pt: h,
        display,
    })
}

fn parse_tree(svg: &str) -> Result<usvg::Tree> {
    usvg::Tree::from_str(svg, &usvg::Options::default())
        .map_err(|error| anyhow!("cannot read the rendered SVG: {error}"))
}

fn png(svg: &str, width_pt: f64, height_pt: f64, dpi: f64) -> Result<(Vec<u8>, u32, u32)> {
    let width = (width_pt * dpi / 72.0).ceil().max(1.0) as u32;
    let height = (height_pt * dpi / 72.0).ceil().max(1.0) as u32;
    if u64::from(width) * u64::from(height) > MAX_PIXELS {
        return Err(invalid(format!(
            "a {width}x{height} PNG is too large; lower `dpi` or `size`"
        )));
    }
    let tree = parse_tree(svg)?;
    let mut pixmap = Pixmap::new(width, height).context("cannot allocate the image")?;
    let size = tree.size();
    let transform =
        Transform::from_scale(width as f32 / size.width(), height as f32 / size.height());
    resvg::render(&tree, transform, &mut pixmap.as_mut());
    let mut rgba = Vec::with_capacity(pixmap.data().len());
    for pixel in pixmap.pixels() {
        let color = pixel.demultiply();
        rgba.extend_from_slice(&[color.red(), color.green(), color.blue(), color.alpha()]);
    }
    let mut bytes = Vec::new();
    PngEncoder::new(&mut bytes)
        .write_image(&rgba, width, height, ExtendedColorType::Rgba8)
        .context("cannot encode PNG")?;
    Ok((bytes, width, height))
}

fn number(value: f32) -> String {
    let text = format!("{value:.4}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" || text.is_empty() {
        "0".to_owned()
    } else {
        text.to_owned()
    }
}

fn paint_rgb(paint: &Paint) -> Option<[f32; 3]> {
    match paint {
        Paint::Color(color) => Some([
            f32::from(color.red) / 255.0,
            f32::from(color.green) / 255.0,
            f32::from(color.blue) / 255.0,
        ]),
        _ => None,
    }
}

fn path_ops(data: &usvg::tiny_skia_path::Path, ops: &mut String) {
    let mut current = (0.0_f32, 0.0_f32);
    for segment in data.segments() {
        match segment {
            PathSegment::MoveTo(point) => {
                let _ = writeln!(ops, "{} {} m", number(point.x), number(point.y));
                current = (point.x, point.y);
            }
            PathSegment::LineTo(point) => {
                let _ = writeln!(ops, "{} {} l", number(point.x), number(point.y));
                current = (point.x, point.y);
            }
            PathSegment::QuadTo(control, point) => {
                let c1 = (
                    current.0 + 2.0 / 3.0 * (control.x - current.0),
                    current.1 + 2.0 / 3.0 * (control.y - current.1),
                );
                let c2 = (
                    point.x + 2.0 / 3.0 * (control.x - point.x),
                    point.y + 2.0 / 3.0 * (control.y - point.y),
                );
                let _ = writeln!(
                    ops,
                    "{} {} {} {} {} {} c",
                    number(c1.0),
                    number(c1.1),
                    number(c2.0),
                    number(c2.1),
                    number(point.x),
                    number(point.y)
                );
                current = (point.x, point.y);
            }
            PathSegment::CubicTo(first, second, point) => {
                let _ = writeln!(
                    ops,
                    "{} {} {} {} {} {} c",
                    number(first.x),
                    number(first.y),
                    number(second.x),
                    number(second.y),
                    number(point.x),
                    number(point.y)
                );
                current = (point.x, point.y);
            }
            PathSegment::Close => ops.push_str("h\n"),
        }
    }
}

fn draw_group(group: &usvg::Group, ops: &mut String) {
    for node in group.children() {
        match node {
            Node::Group(child) => draw_group(child, ops),
            Node::Path(path) if path.is_visible() => {
                let t = path.abs_transform();
                let fill = path
                    .fill()
                    .and_then(|fill| paint_rgb(fill.paint()).map(|rgb| (rgb, fill.rule())));
                let stroke = path.stroke().and_then(|stroke| {
                    paint_rgb(stroke.paint()).map(|rgb| (rgb, stroke.width().get()))
                });
                if fill.is_none() && stroke.is_none() {
                    continue;
                }
                let _ = writeln!(
                    ops,
                    "q {} {} {} {} {} {} cm",
                    number(t.sx),
                    number(t.ky),
                    number(t.kx),
                    number(t.sy),
                    number(t.tx),
                    number(t.ty)
                );
                if let Some(([r, g, b], _)) = fill {
                    let _ = writeln!(ops, "{} {} {} rg", number(r), number(g), number(b));
                }
                if let Some(([r, g, b], width)) = stroke {
                    let _ = writeln!(
                        ops,
                        "{} {} {} RG {} w",
                        number(r),
                        number(g),
                        number(b),
                        number(width)
                    );
                }
                path_ops(path.data(), ops);
                let paint = match (fill, stroke.is_some()) {
                    (Some((_, FillRule::EvenOdd)), true) => "B*",
                    (Some(_), true) => "B",
                    (Some((_, FillRule::EvenOdd)), false) => "f*",
                    (Some(_), false) => "f",
                    (None, _) => "S",
                };
                let _ = writeln!(ops, "{paint} Q");
            }
            _ => {}
        }
    }
}

fn pdf(svg: &str) -> Result<Vec<u8>> {
    let tree = parse_tree(svg)?;
    let size = tree.size();
    let width = size.width() * 0.75;
    let height = size.height() * 0.75;
    let mut ops = format!("0.75 0 0 -0.75 0 {} cm\n", number(height));
    draw_group(tree.root(), &mut ops);
    let mut doc = Document::with_version("1.7");
    let pages_id = doc.new_object_id();
    let mut content = Stream::new(lopdf::Dictionary::new(), ops.into_bytes());
    let _ = content.compress();
    let content_id = doc.add_object(content);
    let page_id = doc.add_object(dictionary! {
        "Type" => "Page",
        "Parent" => pages_id,
        "MediaBox" => vec![0.into(), 0.into(), Object::Real(f64::from(width)), Object::Real(f64::from(height))],
        "Contents" => content_id,
        "Resources" => dictionary! {},
    });
    doc.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages",
            "Kids" => vec![Object::Reference(page_id)],
            "Count" => 1,
        }),
    );
    let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
    doc.trailer.set("Root", catalog);
    let mut bytes = Vec::new();
    doc.save_to(&mut bytes).context("cannot write the PDF")?;
    Ok(bytes)
}

fn run(args: &Args) -> Result<Output> {
    let format = args.str("format")?;
    let rendered = render_svg(args)?;
    let path = output::target(args, None, "equation", "", format);
    let mut extra = json!({
        "format": format,
        "mode": if rendered.display { "display" } else { "inline" },
        "width_pt": (rendered.width_pt * 100.0).round() / 100.0,
        "height_pt": (rendered.height_pt * 100.0).round() / 100.0,
    });
    let bytes = match format {
        "png" => {
            let (bytes, width, height) = png(
                &rendered.svg,
                rendered.width_pt,
                rendered.height_pt,
                args.int("dpi")? as f64,
            )?;
            if let Some(object) = extra.as_object_mut() {
                drop(object.insert("pixels".to_owned(), json!(format!("{width}x{height}"))));
            }
            bytes
        }
        "pdf" => pdf(&rendered.svg)?,
        _ => rendered.svg.into_bytes(),
    };
    output::write(&path, &bytes)?;
    Ok(Output::written(&[path], extra))
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use crate::cli::run_tool;
    use crate::registry::find;

    fn render(args: Value) -> anyhow::Result<crate::output::Output> {
        let found = find("latex-editor").unwrap();
        run_tool(&found, args.as_object().cloned().unwrap())
    }

    #[test]
    fn renders_svg_png_and_pdf() {
        let dir = tempfile::tempdir().unwrap();
        let svg = dir.path().join("e.svg");
        render(json!({ "latex": "$$e^{i\\pi} + 1 = 0$$", "output": svg.display().to_string() }))
            .unwrap();
        let text = std::fs::read_to_string(&svg).unwrap();
        assert!(text.starts_with("<svg") && text.contains("<path"));
        let png = dir.path().join("e.png");
        let out = render(json!({ "latex": "\\sqrt[3]{x}", "format": "png", "dpi": 144, "output": png.display().to_string() })).unwrap();
        let image = image::open(&png).unwrap();
        assert!(image.width() > 20 && image.height() > 20);
        assert!(out.data["pixels"].is_string());
        let pdf = dir.path().join("e.pdf");
        render(json!({ "latex": "\\begin{cases} 1 & x > 0 \\\\ 0 & \\text{otherwise} \\end{cases}", "format": "pdf", "output": pdf.display().to_string() })).unwrap();
        let doc = lopdf::Document::load(&pdf).unwrap();
        assert_eq!(doc.get_pages().len(), 1);
        let content = doc.get_page_content(*doc.get_pages().values().next().unwrap());
        let ops = String::from_utf8_lossy(&content);
        assert!(ops.contains(" c\n") && ops.contains("f Q"));
    }

    #[test]
    fn inline_is_smaller_than_display() {
        let dir = tempfile::tempdir().unwrap();
        let inline = render(json!({ "latex": "$\\sum_{i=1}^n i$", "output": dir.path().join("a.svg").display().to_string() })).unwrap();
        let display = render(json!({ "latex": "\\sum_{i=1}^n i", "output": dir.path().join("b.svg").display().to_string() })).unwrap();
        assert_eq!(inline.data["mode"], "inline");
        assert_eq!(display.data["mode"], "display");
        assert!(inline.data["height_pt"].as_f64() < display.data["height_pt"].as_f64());
    }

    #[test]
    fn bad_math_is_invalid() {
        let dir = tempfile::tempdir().unwrap();
        for latex in ["\\frac{1}{", "\\notacommand{x}"] {
            let error = render(
                json!({ "latex": latex, "output": dir.path().join("x.svg").display().to_string() }),
            )
            .unwrap_err();
            assert!(
                error.downcast_ref::<crate::spec::Invalid>().is_some(),
                "{latex}: {error:#}"
            );
        }
        let error = render(json!({ "latex": "x", "color": "nope", "output": dir.path().join("y.svg").display().to_string() })).unwrap_err();
        assert!(error.downcast_ref::<crate::spec::Invalid>().is_some());
    }
}
