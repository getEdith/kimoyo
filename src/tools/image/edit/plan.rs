use anyhow::Result;
use image::Rgba;
use serde::Deserialize;
use serde_json::{Map, Value};

use super::super::common::parse_color;
use crate::spec::Invalid;

fn invalid(message: impl Into<String>) -> anyhow::Error {
    anyhow::Error::new(Invalid(message.into()))
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Area {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Area {
    pub const FULL: Self = Self {
        x: 0.0,
        y: 0.0,
        width: 1.0,
        height: 1.0,
    };

    pub fn clamped(self) -> Self {
        let x = self.x.clamp(0.0, 1.0);
        let y = self.y.clamp(0.0, 1.0);
        Self {
            x,
            y,
            width: self.width.clamp(0.0, 1.0 - x),
            height: self.height.clamp(0.0, 1.0 - y),
        }
    }

    pub fn pixels(self, width: u32, height: u32) -> Option<(u32, u32, u32, u32)> {
        let area = self.clamped();
        let (w, h) = (f64::from(width), f64::from(height));
        let x = (area.x * w).round();
        let y = (area.y * h).round();
        let right = (x + (area.width * w).round().max(1.0)).min(w);
        let bottom = (y + (area.height * h).round().max(1.0)).min(h);
        if right <= x || bottom <= y {
            return None;
        }
        Some((x as u32, y as u32, (right - x) as u32, (bottom - y) as u32))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Adjust {
    pub exposure: f64,
    pub brightness: f64,
    pub contrast: f64,
    pub saturation: f64,
    pub vibrance: f64,
    pub warmth: f64,
    pub tint: f64,
    pub highlights: f64,
    pub shadows: f64,
    pub sharpness: f64,
    pub vignette: f64,
    pub grain: f64,
}

impl Adjust {
    fn validate(&self) -> Result<()> {
        let signed = [
            ("exposure", self.exposure),
            ("brightness", self.brightness),
            ("contrast", self.contrast),
            ("saturation", self.saturation),
            ("vibrance", self.vibrance),
            ("warmth", self.warmth),
            ("tint", self.tint),
            ("highlights", self.highlights),
            ("shadows", self.shadows),
        ];
        for (name, value) in signed {
            within(&format!("adjust.{name}"), value, -1.0, 1.0)?;
        }
        for (name, value) in [
            ("sharpness", self.sharpness),
            ("vignette", self.vignette),
            ("grain", self.grain),
        ] {
            within(&format!("adjust.{name}"), value, 0.0, 1.0)?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Preset {
    #[default]
    None,
    Mono,
    Noir,
    Chrome,
    Fade,
    Instant,
    Process,
    Tonal,
    Transfer,
    Sepia,
    Vivid,
    Warm,
    Cool,
    Vintage,
}

pub const PRESETS: &[&str] = &[
    "none", "mono", "noir", "chrome", "fade", "instant", "process", "tonal", "transfer", "sepia",
    "vivid", "warm", "cool", "vintage",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameKind {
    Solid,
    Rounded,
    Polaroid,
    Shadow,
}

#[derive(Debug, Clone, Copy)]
pub struct Frame {
    pub kind: FrameKind,
    pub width: f64,
    pub color: Rgba<u8>,
    pub radius: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RedactStyle {
    Blur,
    Pixelate,
    Solid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextAlign {
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShapeKind {
    Rectangle,
    Ellipse,
    Line,
    Arrow,
}

#[derive(Debug, Clone)]
pub struct TextStyle {
    pub text: String,
    pub font: String,
    pub size: f64,
    pub color: Rgba<u8>,
    pub align: TextAlign,
    pub bold: bool,
    pub italic: bool,
    pub stroke_color: Option<Rgba<u8>>,
    pub stroke_width: f64,
    pub shadow: bool,
    pub background: Option<Rgba<u8>>,
}

#[derive(Debug, Clone)]
pub struct ShapeStyle {
    pub shape: ShapeKind,
    pub stroke_color: Rgba<u8>,
    pub stroke_width: f64,
    pub fill: Option<Rgba<u8>>,
    pub corner_radius: f64,
    pub start: Point,
    pub end: Point,
}

#[derive(Debug, Clone)]
pub struct Drawing {
    pub strokes: Vec<Vec<Point>>,
    pub color: Rgba<u8>,
    pub width: f64,
    pub highlighter: bool,
}

#[derive(Debug, Clone)]
pub enum Content {
    Redact {
        style: RedactStyle,
        strength: f64,
        color: Rgba<u8>,
    },
    Text(TextStyle),
    Shape(ShapeStyle),
    Drawing(Drawing),
    Sticker(String),
    Image(String),
}

#[derive(Debug, Clone)]
pub struct Layer {
    pub content: Content,
    pub frame: Area,
    pub rotation: f64,
    pub opacity: f64,
}

impl Layer {
    pub fn is_redaction(&self) -> bool {
        matches!(self.content, Content::Redact { .. })
    }
}

#[derive(Debug, Clone)]
pub struct Plan {
    pub turns: u32,
    pub flip_horizontal: bool,
    pub flip_vertical: bool,
    pub straighten: f64,
    pub crop: Area,
    pub adjust: Adjust,
    pub preset: Preset,
    pub preset_strength: f64,
    pub layers: Vec<Layer>,
    pub frame: Option<Frame>,
}

const TOP: &[&str] = &[
    "version",
    "turns",
    "flip_horizontal",
    "flip_vertical",
    "straighten",
    "crop",
    "adjust",
    "preset",
    "preset_strength",
    "layers",
    "frame",
];
const COMMON: &[&str] = &["kind", "frame", "rotation", "opacity"];
const REDACT: &[&str] = &["style", "strength", "color"];
const TEXT: &[&str] = &[
    "text",
    "font",
    "size",
    "color",
    "align",
    "bold",
    "italic",
    "stroke_color",
    "stroke_width",
    "shadow",
    "background",
];
const SHAPE: &[&str] = &[
    "shape",
    "stroke_color",
    "stroke_width",
    "fill",
    "corner_radius",
    "start",
    "end",
];
const DRAWING: &[&str] = &["strokes", "color", "width", "highlighter"];
const STICKER: &[&str] = &["text"];
const IMAGE: &[&str] = &["path"];
const FRAME: &[&str] = &["style", "width", "color", "radius"];

fn within(name: &str, value: f64, min: f64, max: f64) -> Result<f64> {
    if !value.is_finite() || value < min || value > max {
        return Err(invalid(format!(
            "plan `{name}` must be a number from {min} to {max}, got {value}"
        )));
    }
    Ok(value)
}

fn known(object: &Map<String, Value>, allowed: &[&str], context: &str) -> Result<()> {
    if let Some(key) = object.keys().find(|key| !allowed.contains(&key.as_str())) {
        return Err(invalid(format!(
            "plan {context} has an unknown field `{key}`; allowed: {}",
            allowed.join(", ")
        )));
    }
    Ok(())
}

struct Fields<'a> {
    object: &'a Map<String, Value>,
    context: String,
}

impl Fields<'_> {
    fn name(&self, key: &str) -> String {
        format!("{}.{key}", self.context)
    }

    fn number(&self, key: &str, default: f64, min: f64, max: f64) -> Result<f64> {
        match self.object.get(key) {
            None | Some(Value::Null) => Ok(default),
            Some(value) => {
                let number = value.as_f64().ok_or_else(|| {
                    invalid(format!("plan `{}` must be a number", self.name(key)))
                })?;
                within(&self.name(key), number, min, max)
            }
        }
    }

    fn flag(&self, key: &str, default: bool) -> Result<bool> {
        match self.object.get(key) {
            None | Some(Value::Null) => Ok(default),
            Some(Value::Bool(value)) => Ok(*value),
            Some(_) => Err(invalid(format!(
                "plan `{}` must be true or false",
                self.name(key)
            ))),
        }
    }

    fn string(&self, key: &str) -> Result<Option<String>> {
        match self.object.get(key) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::String(text)) => Ok(Some(text.clone())),
            Some(_) => Err(invalid(format!("plan `{}` must be text", self.name(key)))),
        }
    }

    fn required(&self, key: &str) -> Result<String> {
        self.string(key)?
            .ok_or_else(|| invalid(format!("plan `{}` is required", self.name(key))))
    }

    fn color(&self, key: &str, default: &str) -> Result<Rgba<u8>> {
        let text = self.string(key)?.unwrap_or_else(|| default.to_owned());
        self.parse_color(key, &text)
    }

    fn parse_color(&self, key: &str, text: &str) -> Result<Rgba<u8>> {
        parse_color(text).map_err(|_| {
            invalid(format!(
                "plan `{}` is not a color: `{text}`; use #rrggbb or #rrggbbaa",
                self.name(key)
            ))
        })
    }

    fn optional_color(&self, key: &str) -> Result<Option<Rgba<u8>>> {
        self.string(key)?
            .map(|text| self.parse_color(key, &text))
            .transpose()
    }

    fn choice<'c>(&self, key: &str, default: &'c str, options: &[&'c str]) -> Result<&'c str> {
        let Some(text) = self.string(key)? else {
            return Ok(default);
        };
        options
            .iter()
            .copied()
            .find(|option| *option == text)
            .ok_or_else(|| {
                invalid(format!(
                    "plan `{}` must be one of {}, got `{text}`",
                    self.name(key),
                    options.join(", ")
                ))
            })
    }

    fn point(&self, key: &str, default: Point) -> Result<Point> {
        match self.object.get(key) {
            None | Some(Value::Null) => Ok(default),
            Some(value) => point_of(value, &self.name(key)),
        }
    }
}

fn point_of(value: &Value, name: &str) -> Result<Point> {
    let point: Point = serde_json::from_value(value.clone())
        .map_err(|error| invalid(format!("plan `{name}` must be {{x, y}}: {error}")))?;
    within(&format!("{name}.x"), point.x, -1_000.0, 1_000.0)?;
    within(&format!("{name}.y"), point.y, -1_000.0, 1_000.0)?;
    Ok(point)
}

fn area_of(value: &Value, name: &str) -> Result<Area> {
    let area: Area = serde_json::from_value(value.clone()).map_err(|error| {
        invalid(format!(
            "plan `{name}` must be {{x, y, width, height}}: {error}"
        ))
    })?;
    for (key, number) in [("x", area.x), ("y", area.y)] {
        within(&format!("{name}.{key}"), number, -1_000.0, 1_000.0)?;
    }
    for (key, number) in [("width", area.width), ("height", area.height)] {
        within(&format!("{name}.{key}"), number, 0.0, 1_000.0)?;
    }
    Ok(area)
}

fn object<'a>(value: &'a Value, name: &str) -> Result<&'a Map<String, Value>> {
    value
        .as_object()
        .ok_or_else(|| invalid(format!("plan `{name}` must be an object")))
}

impl Plan {
    pub fn parse(text: &str) -> Result<Self> {
        let value: Value = serde_json::from_str(text)
            .map_err(|error| invalid(format!("the plan is not valid JSON: {error}")))?;
        let root = object(&value, "plan")?;
        known(root, TOP, "")?;
        let top = Fields {
            object: root,
            context: String::new(),
        };
        let version = root
            .get("version")
            .and_then(Value::as_u64)
            .ok_or_else(|| invalid("plan `version` is required and must be 1"))?;
        if version != 1 {
            return Err(invalid(format!(
                "plan version {version} is not supported; use version 1"
            )));
        }
        let name = |key: &str| key.to_owned();
        let number = |key: &str, default: f64, min: f64, max: f64| -> Result<f64> {
            match root.get(key) {
                None | Some(Value::Null) => Ok(default),
                Some(value) => within(
                    &name(key),
                    value
                        .as_f64()
                        .ok_or_else(|| invalid(format!("plan `{key}` must be a number")))?,
                    min,
                    max,
                ),
            }
        };
        let turns = number("turns", 0.0, 0.0, 3.0)?;
        if turns.fract() != 0.0 {
            return Err(invalid("plan `turns` must be a whole number from 0 to 3"));
        }
        let crop = match root.get("crop") {
            None | Some(Value::Null) => Area::FULL,
            Some(value) => {
                let area = area_of(value, "crop")?;
                within("crop.x", area.x, 0.0, 1.0)?;
                within("crop.y", area.y, 0.0, 1.0)?;
                within("crop.width", area.width, 0.0, 1.0)?;
                within("crop.height", area.height, 0.0, 1.0)?;
                let clamped = area.clamped();
                if clamped.width <= 0.0 || clamped.height <= 0.0 {
                    return Err(invalid(
                        "plan `crop` is empty: its width and height inside the image must be above 0",
                    ));
                }
                area
            }
        };
        let adjust = match root.get("adjust") {
            None | Some(Value::Null) => Adjust::default(),
            Some(value) => {
                let adjust: Adjust = serde_json::from_value(value.clone())
                    .map_err(|error| invalid(format!("plan `adjust`: {error}")))?;
                adjust.validate()?;
                adjust
            }
        };
        let preset: Preset = serde_json::from_value(Value::String(
            top.choice("preset", "none", PRESETS)?.to_owned(),
        ))
        .map_err(|error| invalid(format!("plan `preset`: {error}")))?;
        let layers = match root.get("layers") {
            None | Some(Value::Null) => Vec::new(),
            Some(Value::Array(items)) => items
                .iter()
                .enumerate()
                .map(|(index, item)| layer(item, index))
                .collect::<Result<Vec<_>>>()?,
            Some(_) => return Err(invalid("plan `layers` must be an array")),
        };
        let frame = match root.get("frame") {
            None | Some(Value::Null) => None,
            Some(value) => Some(frame(value)?),
        };
        Ok(Self {
            turns: turns as u32,
            flip_horizontal: top.flag("flip_horizontal", false)?,
            flip_vertical: top.flag("flip_vertical", false)?,
            straighten: number("straighten", 0.0, -45.0, 45.0)?,
            crop,
            adjust,
            preset,
            preset_strength: number("preset_strength", 1.0, 0.0, 1.0)?,
            layers,
            frame,
        })
    }

    pub fn needs_alpha(&self) -> bool {
        self.frame
            .is_some_and(|frame| matches!(frame.kind, FrameKind::Rounded | FrameKind::Shadow))
    }
}

fn frame(value: &Value) -> Result<Frame> {
    let map = object(value, "frame")?;
    known(map, FRAME, "`frame`")?;
    let fields = Fields {
        object: map,
        context: "frame".to_owned(),
    };
    let kind = match fields.choice(
        "style",
        "solid",
        &["solid", "rounded", "polaroid", "shadow"],
    )? {
        "rounded" => FrameKind::Rounded,
        "polaroid" => FrameKind::Polaroid,
        "shadow" => FrameKind::Shadow,
        _ => FrameKind::Solid,
    };
    Ok(Frame {
        kind,
        width: fields.number("width", 0.04, 0.0, 1.0)?,
        color: fields.color("color", "#FFFFFF")?,
        radius: fields.number("radius", 0.06, 0.0, 1.0)?,
    })
}

fn layer(value: &Value, index: usize) -> Result<Layer> {
    let context = format!("layers[{index}]");
    let map = object(value, &context)?;
    let kind = map
        .get("kind")
        .and_then(Value::as_str)
        .ok_or_else(|| {
            invalid(format!(
                "plan `{context}.kind` is required: redact, text, shape, drawing, sticker or image"
            ))
        })?
        .to_owned();
    let extra = match kind.as_str() {
        "redact" => REDACT,
        "text" => TEXT,
        "shape" => SHAPE,
        "drawing" => DRAWING,
        "sticker" => STICKER,
        "image" => IMAGE,
        other => {
            return Err(invalid(format!(
                "plan `{context}.kind` `{other}` is not one of redact, text, shape, drawing, sticker or image"
            )));
        }
    };
    let allowed: Vec<&str> = COMMON.iter().chain(extra).copied().collect();
    known(map, &allowed, &format!("`{context}` ({kind})"))?;
    let fields = Fields {
        object: map,
        context: context.clone(),
    };
    let frame = map.get("frame").map_or(Ok(Area::FULL), |value| {
        area_of(value, &format!("{context}.frame"))
    })?;
    let rotation = fields.number("rotation", 0.0, -3_600.0, 3_600.0)?;
    let opacity = fields.number("opacity", 1.0, 0.0, 1.0)?;
    let content = match kind.as_str() {
        "redact" => Content::Redact {
            style: match fields.choice("style", "pixelate", &["blur", "pixelate", "solid"])? {
                "blur" => RedactStyle::Blur,
                "solid" => RedactStyle::Solid,
                _ => RedactStyle::Pixelate,
            },
            strength: fields.number("strength", 0.6, 0.0, 1.0)?,
            color: fields.color("color", "#000000")?,
        },
        "text" => Content::Text(TextStyle {
            text: fields.required("text")?,
            font: fields.string("font")?.unwrap_or_else(|| "sans".to_owned()),
            size: fields.number("size", 0.07, 0.0, 10.0)?,
            color: fields.color("color", "#FFFFFF")?,
            align: match fields.choice("align", "center", &["left", "center", "right"])? {
                "left" => TextAlign::Left,
                "right" => TextAlign::Right,
                _ => TextAlign::Center,
            },
            bold: fields.flag("bold", true)?,
            italic: fields.flag("italic", false)?,
            stroke_color: fields.optional_color("stroke_color")?,
            stroke_width: fields.number("stroke_width", 0.0, 0.0, 1.0)?,
            shadow: fields.flag("shadow", true)?,
            background: fields.optional_color("background")?,
        }),
        "shape" => Content::Shape(ShapeStyle {
            shape: match fields
                .string("shape")?
                .ok_or_else(|| invalid(format!("plan `{context}.shape` is required")))?
                .as_str()
            {
                "rectangle" => ShapeKind::Rectangle,
                "ellipse" => ShapeKind::Ellipse,
                "line" => ShapeKind::Line,
                "arrow" => ShapeKind::Arrow,
                other => {
                    return Err(invalid(format!(
                        "plan `{context}.shape` must be one of rectangle, ellipse, line, arrow, got `{other}`"
                    )));
                }
            },
            stroke_color: fields.color("stroke_color", "#FF3B30")?,
            stroke_width: fields.number("stroke_width", 0.008, 0.0, 1.0)?,
            fill: fields.optional_color("fill")?,
            corner_radius: fields.number("corner_radius", 0.0, 0.0, 1.0)?,
            start: fields.point("start", Point { x: 0.0, y: 1.0 })?,
            end: fields.point("end", Point { x: 1.0, y: 0.0 })?,
        }),
        "drawing" => {
            let strokes = match map.get("strokes") {
                Some(Value::Array(strokes)) => strokes
                    .iter()
                    .enumerate()
                    .map(|(stroke_index, stroke)| {
                        let name = format!("{context}.strokes[{stroke_index}]");
                        stroke
                            .as_array()
                            .ok_or_else(|| {
                                invalid(format!("plan `{name}` must be an array of points"))
                            })?
                            .iter()
                            .enumerate()
                            .map(|(point_index, point)| {
                                point_of(point, &format!("{name}[{point_index}]"))
                            })
                            .collect::<Result<Vec<_>>>()
                    })
                    .collect::<Result<Vec<_>>>()?,
                _ => {
                    return Err(invalid(format!(
                        "plan `{context}.strokes` is required: an array of strokes, each an array of {{x, y}} points"
                    )));
                }
            };
            Content::Drawing(Drawing {
                strokes,
                color: fields.color("color", "#FF3B30")?,
                width: fields.number("width", 0.01, 0.0, 1.0)?,
                highlighter: fields.flag("highlighter", false)?,
            })
        }
        "sticker" => Content::Sticker(fields.required("text")?),
        _ => Content::Image(fields.required("path")?),
    };
    Ok(Layer {
        content,
        frame,
        rotation,
        opacity,
    })
}
