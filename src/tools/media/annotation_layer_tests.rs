use serde_json::{Value, json};

use super::super::annotation_raster::{
    self, Align, Anchor, Arrow, CaptionStyle, Gradient, Outline, PlainText, Raster, Shadow,
};
use super::super::annotation_raster_fallback as fallback;
use super::super::linear::{FrameTime, LinearCanvas, Output};
use super::super::timeline::{Plan, changed_ranges};
use super::*;

fn plan(annotations: &Value) -> Value {
    json!({
        "version": 2,
        "canvas": {"width": 64, "height": 36, "fps": {"num": 30, "den": 1}, "frames": 30},
        "sources": [
            {"id": "screen", "path": "screen.mov", "kind": "video"},
            {"id": "logo", "path": "logo.png", "kind": "image"}
        ],
        "clips": [{"source": "screen", "start": 0, "end": 30, "mute": true}],
        "annotations": annotations
    })
}

fn problem(annotations: &Value) -> String {
    match Plan::parse(&plan(annotations)).and_then(Plan::resolve) {
        Ok(_) => String::new(),
        Err(error) => format!("{error:#}"),
    }
}

fn caption() -> Value {
    json!({"start": 0, "end": 10, "text": {"content": "Hello"}})
}

#[test]
fn annotation_plans_are_checked_when_the_plan_resolves() {
    assert_eq!(problem(&json!([caption()])), "");
    assert!(
        problem(&json!([{"start": 4, "end": 4, "text": {"content": "x"}}]))
            .contains("after `start`")
    );
    assert!(
        problem(&json!([{"start": 40, "end": 50, "text": {"content": "x"}}]))
            .contains("before the timeline's last frame")
    );
    assert!(problem(&json!([{"start": 0, "end": 5}])).contains("exactly one of"));
    assert!(
        problem(&json!([{"start": 0, "end": 5, "arrow": {}, "blur": {}}]))
            .contains("exactly one of")
    );
    assert!(
        problem(&json!([{"start": 0, "end": 5, "image": {"source": "screen"}}]))
            .contains("no image source has the id `screen`")
    );
    assert_eq!(
        problem(&json!([{"start": 0, "end": 5, "image": {"source": "logo"}}])),
        ""
    );
    assert!(
        problem(&json!([{"start": 0, "end": 5, "text": {"content": "x", "color": "nope"}}]))
            .contains("is not a color")
    );
    assert!(
        problem(&json!([{"start": 0, "end": 5, "text": {"content": "x", "words": [{"start": 0, "end": 1}]}}]))
            .contains("needs `highlight`")
    );
    assert!(
        problem(
            &json!([{"start": 0, "end": 5, "text": {"content": "x", "color": "#fff", "style": {}}}])
        )
        .contains("replaces")
    );
    assert!(
        problem(&json!([{"start": 0, "end": 5, "blur": {"mode": "mosaic", "amount": 0}}]))
            .contains("at least 1")
    );
    assert!(
        problem(&json!([{"start": 0, "end": 5, "text": {"content": "x", "size": 3}}]))
            .contains("size")
    );
    assert!(problem(&json!({"start": 0})).contains("`annotations` is not valid"));
}

#[test]
fn version_one_plans_refuse_annotations() {
    let mut older = plan(&json!([caption()]));
    older["version"] = json!(1);
    let error = format!(
        "{:#}",
        Plan::parse(&older).and_then(Plan::resolve).unwrap_err()
    );
    assert!(
        error.contains("`annotations` needs `plan.version` 2"),
        "{error}"
    );
}

#[test]
fn changed_annotations_rerender_only_their_frames() {
    let resolve = |annotations: &Value| {
        Plan::parse(&plan(annotations))
            .and_then(Plan::resolve)
            .unwrap()
    };
    let before = resolve(&json!([caption()]));
    let mut moved = caption();
    moved["start"] = json!(20);
    moved["end"] = json!(25);
    let after = resolve(&json!([moved]));
    assert_eq!(changed_ranges(&before, &before), Vec::<[u64; 2]>::new());
    assert_eq!(changed_ranges(&before, &after), vec![[0, 10], [20, 25]]);
}

#[test]
fn highlighted_words_follow_the_caption_clock() {
    let text = "one two  three four";
    assert_eq!(
        annotation_raster::words(text),
        ["one", "two", "three", "four"]
    );
    assert_eq!(annotation_raster::word_range(text, 0), Some((0, 3)));
    assert_eq!(annotation_raster::word_range(text, 1), Some((4, 3)));
    assert_eq!(annotation_raster::word_range(text, 2), Some((8, 5)));
    assert_eq!(annotation_raster::word_range(text, 4), None);
    let item = Item {
        start: 0,
        end: 61,
        position: (50.0, 80.0),
        extent: (60.0, 12.0),
        drawing: Drawing::Arrow([0.0; 3]),
    };
    let at = |frame: u64, words: &[(f64, f64)]| {
        active_word(
            &item,
            words,
            "one two three four",
            frame as f64 * 1000.0 / 30.0,
            (30, 1),
        )
    };
    assert_eq!(
        [7, 15, 22, 37, 52, 60].map(|frame| at(frame, &[])),
        [Some(0), Some(1), Some(1), Some(2), Some(3), Some(3)]
    );
    assert_eq!(at(7, &[(0.0, 0.05), (0.05, 0.5)]), Some(1));
}

#[test]
fn regions_follow_studio_coordinates() {
    let item = Item {
        start: 0,
        end: 1,
        position: (50.0, 80.0),
        extent: (60.0, 12.0),
        drawing: Drawing::Arrow([0.0; 3]),
    };
    assert_eq!(item.text_size((640, 360)), (384, 43));
    let (left, top) = item.text_origin((640, 360));
    assert!(
        (left - 128.0).abs() < 1e-9 && (top - 266.6).abs() < 1e-9,
        "{left} {top}"
    );
    let region = item.region((640, 360));
    assert!((region.y - 266.4).abs() < 1e-9 && (region.height - 43.2).abs() < 1e-9);
}

fn style() -> CaptionStyle {
    CaptionStyle {
        canvas: (64.0, 36.0),
        font_family: "Geist".to_owned(),
        font_style: "Bold".to_owned(),
        font_size: 10.0,
        line_advance: 12.0,
        alignment: Align::Center,
        anchor: Anchor::Top,
        font_bounds: false,
        x: 32.0,
        y: 4.0,
        width: 60.0,
        fill: [1.0, 1.0, 1.0, 1.0],
        outline: Some(Outline {
            width: 1.0,
            color: [0.0, 0.0, 0.0, 0.8],
        }),
        shadow: Some(Shadow {
            x: 1.0,
            y: 1.0,
            blur: 1.0,
            stroke_width: 1.0,
            color: [0.0, 0.0, 0.0, 1.0],
            stroke_color: None,
        }),
        gradient: Some(Gradient {
            start_y: 20.0,
            end_y: 36.0,
            stops: vec![(0.0, [0.0; 4]), (1.0, [0.0, 0.0, 0.0, 0.5])],
        }),
    }
}

fn inked(raster: &Raster) -> usize {
    raster.rgba.chunks(4).filter(|px| px[3] > 0).count()
}

#[test]
fn the_fallback_renderer_draws_every_kind() {
    let text = fallback::plain_text(&PlainText {
        text: "Hi there".to_owned(),
        font_size: 14.0,
        color: [1.0, 1.0, 1.0],
        plate: None,
        highlight: Some((3, 5)),
        size: (128, 24),
    })
    .unwrap();
    assert_eq!((text.width, text.height), (128, 24));
    assert!(inked(&text) > 40);
    let highlighted = text
        .rgba
        .chunks(4)
        .filter(|px| px[3] == 255 && px[2] < 128 && px[0] > 200)
        .count();
    assert!(highlighted > 5, "{highlighted}");
    let plate = fallback::plain_text(&PlainText {
        text: String::new(),
        font_size: 14.0,
        color: [1.0; 3],
        plate: Some([0.0, 0.0, 1.0]),
        highlight: None,
        size: (16, 16),
    })
    .unwrap();
    assert!(plate.rgba.chunks(4).all(|px| px == [0, 0, 255, 255]));
    let arrow = fallback::arrow(&Arrow {
        canvas: (64, 36),
        region: [8.0, 8.0, 40.0, 20.0],
        color: [0.0, 1.0, 0.0],
        line_width: 2.0,
    });
    assert!(inked(&arrow) > 60);
    let rasters = fallback::caption("Hello world", &style(), (64, 36)).unwrap();
    assert!(inked(&rasters.text) > 40);
    assert!(
        rasters
            .shadow
            .as_ref()
            .is_some_and(|shadow| inked(shadow) > 40)
    );
    assert!(inked(&rasters.gradient) > 64 * 10);
    let mut narrow = style();
    narrow.y = 35.0;
    assert!(fallback::check_caption("Hello", &narrow).is_err());
}

#[test]
fn styled_captions_blend_in_srgb_over_the_frame() {
    let style = style();
    let rasters = fallback::caption("Hello world", &style, (64, 36)).unwrap();
    let raster = caption_raster(&rasters, &style, (64, 36));
    assert_eq!(raster.rgba.len(), 64 * 36 * 4);
    let mut canvas = LinearCanvas::filled(64, 36, Output::Rec709, [0.5, 0.5, 0.5]);
    let before = canvas.pixel(0, 0);
    paint_encoded(&mut canvas, &raster, Affine::IDENTITY);
    let after = canvas.pixel(0, 0);
    assert!((before[0] - after[0]).abs() < 1e-4, "{before:?} {after:?}");
    let shaded = canvas.pixel(32, 35);
    assert!(shaded[0] < before[0], "{shaded:?}");
    let half = to_linear(over([0.0, 0.0, 0.0, 0.5], to_encoded([0.2, 0.2, 0.2, 1.0])));
    let expected = srgb_to_linear(encode(0.2) * 0.5);
    assert!((half[0] - expected).abs() < 1e-6);
}

#[test]
fn the_layer_draws_only_while_shown() {
    let annotations = json!([
        {"start": 2, "end": 4, "position": {"x": 50, "y": 50}, "size": {"width": 50, "height": 50}, "blur": {"amount": 2}},
        {"start": 3, "end": 5, "position": {"x": 50, "y": 50}, "size": {"width": 50, "height": 50}, "blur": {"mode": "mosaic", "amount": 4}}
    ]);
    let layer = layer(&annotations, &[], (32, 32), (30, 1), 10, Space::Srgb)
        .unwrap()
        .unwrap();
    let time = |frame: u64| FrameTime {
        frame,
        seconds: frame as f64 / 30.0,
    };
    assert!(!layer.active(time(1)));
    assert!(layer.active(time(2)) && layer.active(time(4)));
    assert!(!layer.active(time(5)));
    let bounds = layer.bounds(time(3)).unwrap();
    assert!(bounds.x == 0 && bounds.width == 32, "{bounds:?}");
    let mut canvas = LinearCanvas::blank(32, 32, Output::Rec709);
    canvas.rows(0..32, |y, row| {
        for (x, pixel) in row.iter_mut().enumerate() {
            let value = ((x + y) % 2) as f32;
            *pixel = [value, value, value, 1.0];
        }
    });
    layer.draw(time(2), &mut canvas).unwrap();
    let middle = canvas.pixel(16, 16)[0];
    assert!((middle - 0.5).abs() < 0.1, "{middle}");
    assert_eq!(canvas.pixel(0, 0)[0], 0.0);
}

const CORE_TEXT_LIMIT: f64 = 0.1;
const PANGRAM: &str = "The quick brown fox jumps over the lazy dog";
const CORE_TEXT_WIDTHS: [(f32, &str, f64, f64); 15] = [
    (16.0, "GIF", 26.24, 26.24),
    (16.0, "Hello world", 90.032, 91.168),
    (16.0, "AVATAR To Type", 127.008, 134.96),
    (16.0, "office waffle", 100.08, 104.496),
    (16.0, PANGRAM, 351.344, 356.768),
    (21.5, "GIF", 35.26, 35.26),
    (21.5, "Hello world", 120.9805, 122.507),
    (21.5, "AVATAR To Type", 170.667, 181.3525),
    (21.5, "office waffle", 134.4825, 140.4165),
    (21.5, PANGRAM, 472.1185, 479.407),
    (100.0, "GIF", 164.0, 164.0),
    (100.0, "Hello world", 562.7, 569.8),
    (100.0, "AVATAR To Type", 793.8, 843.5),
    (100.0, "office waffle", 625.5, 653.1),
    (100.0, PANGRAM, 2195.9, 2229.8),
];
const CORE_TEXT_LINES: [(f32, [f64; 3], [f64; 3]); 4] = [
    (16.0, [159.312, 154.64, 30.096], [15.0, 36.0, 57.0]),
    (21.5, [214.0755, 207.7975, 40.4415], [20.0, 47.0, 74.0]),
    (32.0, [318.624, 309.28, 60.192], [29.0, 68.0, 107.0]),
    (100.0, [995.7, 966.5, 188.1], [92.0, 216.0, 340.0]),
];
const CORE_TEXT_HEIGHTS: [(f32, [f32; 3]); 3] = [
    (16.0, [19.0, 40.0, 61.0]),
    (21.5, [25.0, 52.0, 79.0]),
    (32.0, [36.5, 75.5, 114.5]),
];

type Breaks = (
    f32,
    f32,
    &'static str,
    &'static [&'static str],
    &'static [&'static str],
);
type CaptionLines = &'static [(&'static str, f64)];

const CORE_TEXT_BREAKS: [Breaks; 8] = [
    (
        16.0,
        60.0,
        "a Supercalifragilistic day",
        &["a ", "Superc", "alifragi", "listic ", "day"],
        &["a ", "Superc", "alifragi", "listic ", "day"],
    ),
    (
        32.0,
        100.0,
        "a Supercalifragilistic day",
        &["a ", "Super", "califr", "agilist", "ic day"],
        &["a ", "Super", "califr", "agilis", "tic ", "day"],
    ),
    (
        16.0,
        60.0,
        "officeofficeoffice",
        &["officeo", "fficeoff", "ice"],
        &["officeo", "fficeof", "fice"],
    ),
    (
        16.0,
        24.0,
        "officeofficeoffice",
        &["off", "ice", "off", "ice", "off", "ice"],
        &["of", "fic", "eo", "ffi", "ce", "of", "fic", "e"],
    ),
    (
        16.0,
        41.0,
        "affluffluffluffl",
        &["afflu", "ffluff", "luffl"],
        &["afflu", "ffluf", "fluff", "l"],
    ),
    (
        16.0,
        41.0,
        "ne\u{301}e\u{301}e\u{301}e\u{301}e\u{301}e\u{301}e\u{301}e\u{301}",
        &[
            "ne\u{301}e\u{301}e\u{301}",
            "e\u{301}e\u{301}e\u{301}e\u{301}",
            "e\u{301}",
        ],
        &[
            "ne\u{301}e\u{301}e\u{301}",
            "e\u{301}e\u{301}e\u{301}e\u{301}",
            "e\u{301}",
        ],
    ),
    (
        16.0,
        24.0,
        "x\u{327}x\u{327}x\u{327}x\u{327}x\u{327}",
        &["x\u{327}x\u{327}", "x\u{327}x\u{327}", "x\u{327}"],
        &["x\u{327}x\u{327}", "x\u{327}x\u{327}", "x\u{327}"],
    ),
    (
        16.0,
        60.0,
        "well-known-hyphenated",
        &["well-", "known-", "hyphen", "ated"],
        &["well-", "known", "-", "hyphen", "ated"],
    ),
];
const CORE_TEXT_CAPTIONS: [(f64, f64, &str, CaptionLines, [f64; 2]); 2] = [
    (
        21.5,
        226.0,
        PANGRAM,
        &[
            ("The quick brown fox ", 223.0),
            ("jumps over the lazy ", 216.0),
            ("dog", 41.0),
        ],
        [20.0, 5.0],
    ),
    (
        33.0,
        200.0,
        "AVATAR To Type",
        &[("AVATAR To ", 196.0), ("Type", 80.0)],
        [31.0, 8.0],
    ),
];

fn close(ours: f32, core_text: f64, what: &str) {
    assert!(
        (f64::from(ours) - core_text).abs() <= CORE_TEXT_LIMIT,
        "{what}: {ours} here, {core_text} in Core Text"
    );
}

#[test]
fn fallback_text_measures_like_core_text() {
    let (kerned, plain) = (
        fallback::Typeface::bold(false).unwrap(),
        fallback::Typeface::bold(true).unwrap(),
    );
    for (size, text, with_kerning, without) in CORE_TEXT_WIDTHS {
        let line: Vec<(usize, char)> = text.chars().enumerate().collect();
        let what = format!("{text} at {size}");
        close(kerned.width(size, &line), with_kerning, &what);
        close(
            plain.width(size, &line),
            without,
            &format!("{what} without kerning"),
        );
    }
}

#[test]
fn fallback_text_wraps_like_core_text() {
    let face = fallback::Typeface::bold(false).unwrap();
    for (size, widths, baselines) in CORE_TEXT_LINES {
        let lines = fallback::plain_lines(&face, size, PANGRAM, (size * 10.0, 1000.0));
        let words: Vec<String> = lines
            .iter()
            .map(|line| line.text.iter().map(|(_, c)| *c).collect::<String>())
            .map(|line| line.trim_end().to_owned())
            .collect();
        assert_eq!(
            words,
            ["The quick brown fox", "jumps over the lazy", "dog"],
            "{size}"
        );
        for (row, line) in lines.iter().enumerate() {
            let kept = words[row].chars().count();
            let what = format!("line {row} at {size}");
            close(face.width(size, &line.text[..kept]), widths[row], &what);
            close(line.baseline, baselines[row], &what);
        }
    }
    for (size, heights) in CORE_TEXT_HEIGHTS {
        for (row, height) in heights.into_iter().enumerate() {
            let shown =
                |height| fallback::plain_lines(&face, size, PANGRAM, (size * 10.0, height)).len();
            assert_eq!(shown(height), row + 1, "{size} in {height}");
            assert_eq!(shown(height - 0.5), row.max(1), "{size} under {height}");
        }
    }
}

fn joined(line: &[(usize, char)]) -> String {
    line.iter().map(|(_, c)| *c).collect()
}

#[test]
fn fallback_text_breaks_long_words_like_core_text() {
    for (size, limit, text, kerned, plain) in CORE_TEXT_BREAKS {
        for (font_bounds, wanted) in [(false, kerned), (true, plain)] {
            let face = fallback::Typeface::bold(font_bounds).unwrap();
            let lines = fallback::plain_lines(&face, size, text, (limit, 10_000.0));
            let ours: Vec<String> = lines.iter().map(|line| joined(&line.text)).collect();
            assert_eq!(
                ours, wanted,
                "{size} in {limit}, font_bounds {font_bounds}: ours, then Core Text's"
            );
        }
    }
    let face = fallback::Typeface::bold(false).unwrap();
    let ours: Vec<String> = fallback::plain_lines(&face, 16.0, "offe\u{301}", (8.0, 10_000.0))
        .iter()
        .map(|line| joined(&line.text))
        .collect();
    assert_eq!(ours, ["o", "ff", "e\u{301}"]);
}

#[test]
fn fallback_font_bounds_captions_are_placed_like_core_text() {
    for (size, width, text, wanted, [ascent, descent]) in CORE_TEXT_CAPTIONS {
        let mut style = style();
        style.canvas = (400.0, 300.0);
        style.font_size = size;
        style.line_advance = 40.0;
        style.font_bounds = true;
        style.anchor = Anchor::Bottom;
        style.width = width;
        (style.x, style.y) = (200.0, 200.0);
        let (_, placed) = fallback::place(text, &style, (400, 300)).unwrap();
        assert_eq!(placed.lines.len(), wanted.len());
        let first = 200.0 - descent - 40.0 * (wanted.len() - 1) as f64;
        for (row, ((line, (x, baseline)), (words, drawn))) in
            placed.lines.iter().zip(wanted).enumerate()
        {
            assert_eq!(joined(line), *words);
            close(*x, 200.0 - drawn / 2.0, words);
            close(*baseline, first + 40.0 * row as f64, words);
        }
        style.anchor = Anchor::Top;
        style.y = 100.0;
        let (_, placed) = fallback::place(text, &style, (400, 300)).unwrap();
        close(placed.lines[0].1.1, 100.0 + ascent, text);
    }
}

#[test]
fn fallback_text_is_drawn_at_its_font_size() {
    let raster = fallback::plain_text(&PlainText {
        text: "GIF".to_owned(),
        font_size: 100.0,
        color: [1.0; 3],
        plate: None,
        highlight: None,
        size: (400, 200),
    })
    .unwrap();
    let inside: Vec<(usize, usize)> = raster
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .enumerate()
        .filter(|(_, pixel)| pixel[3] > 127)
        .map(|(index, _)| (index % raster.width, index / raster.width))
        .collect();
    let left = inside.iter().map(|at| at.0).min().unwrap();
    let right = inside.iter().map(|at| at.0).max().unwrap();
    let top = inside.iter().map(|at| at.1).min().unwrap();
    let bottom = inside.iter().map(|at| at.1).max().unwrap();
    assert!(
        (150..=160).contains(&(right - left + 1)) && (70..=75).contains(&(bottom - top + 1)),
        "{left} to {right}, {top} to {bottom}"
    );
}
