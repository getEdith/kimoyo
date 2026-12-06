use anyhow::Result;
use lopdf::{Document, Object, ObjectId};
use serde_json::{Map, Value};

use super::common::{invalid, parse_color, parse_pages, resolve};
use super::draw::{Geometry, Rgb, apply};

pub const COORD_MAX: f64 = 20_000.0;

pub struct Obj<'a> {
    map: &'a Map<String, Value>,
    label: String,
}

fn kind_of(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "a boolean",
        Value::Number(_) => "a number",
        Value::String(_) => "a string",
        Value::Array(_) => "an array",
        Value::Object(_) => "an object",
    }
}

impl<'a> Obj<'a> {
    pub fn new(value: &'a Value, label: impl Into<String>, allowed: &[&str]) -> Result<Self> {
        let label = label.into();
        let map = value.as_object().ok_or_else(|| {
            invalid(format!(
                "{label} must be a JSON object, got {}",
                kind_of(value)
            ))
        })?;
        if let Some(key) = map.keys().find(|key| !allowed.contains(&key.as_str())) {
            return Err(invalid(format!(
                "{label}: unknown key `{key}`; allowed keys are {}",
                allowed.join(", ")
            )));
        }
        Ok(Self { map, label })
    }

    pub fn label(&self) -> &str {
        &self.label
    }

    pub fn has(&self, key: &str) -> bool {
        self.get(key).is_some()
    }

    fn get(&self, key: &str) -> Option<&'a Value> {
        self.map.get(key).filter(|value| !value.is_null())
    }

    fn wrong(&self, key: &str, wanted: &str, value: &Value) -> anyhow::Error {
        invalid(format!(
            "{}.{key} must be {wanted}, got {}",
            self.label,
            kind_of(value)
        ))
    }

    fn missing(&self, key: &str) -> anyhow::Error {
        invalid(format!("{} is missing `{key}`", self.label))
    }

    pub fn num(&self, key: &str, min: f64, max: f64) -> Result<Option<f64>> {
        let Some(value) = self.get(key) else {
            return Ok(None);
        };
        let number = value
            .as_f64()
            .filter(|number| number.is_finite())
            .ok_or_else(|| self.wrong(key, "a number", value))?;
        if number < min || number > max {
            return Err(invalid(format!(
                "{}.{key} must be between {min} and {max}, got {number}",
                self.label
            )));
        }
        Ok(Some(number))
    }

    pub fn need_num(&self, key: &str, min: f64, max: f64) -> Result<f64> {
        self.num(key, min, max)?.ok_or_else(|| self.missing(key))
    }

    pub fn int(&self, key: &str, min: i64, max: i64) -> Result<Option<i64>> {
        let Some(value) = self.get(key) else {
            return Ok(None);
        };
        let number = value
            .as_i64()
            .ok_or_else(|| self.wrong(key, "an integer", value))?;
        if number < min || number > max {
            return Err(invalid(format!(
                "{}.{key} must be between {min} and {max}, got {number}",
                self.label
            )));
        }
        Ok(Some(number))
    }

    pub fn text(&self, key: &str, max: usize) -> Result<Option<&'a str>> {
        let Some(value) = self.get(key) else {
            return Ok(None);
        };
        let text = value
            .as_str()
            .ok_or_else(|| self.wrong(key, "a string", value))?;
        let count = text.chars().count();
        if count == 0 || count > max {
            return Err(invalid(format!(
                "{}.{key} must be 1 to {max} characters long, got {count}",
                self.label
            )));
        }
        Ok(Some(text))
    }

    pub fn need_text(&self, key: &str, max: usize) -> Result<&'a str> {
        self.text(key, max)?.ok_or_else(|| self.missing(key))
    }

    pub fn flag(&self, key: &str) -> Result<bool> {
        match self.get(key) {
            None => Ok(false),
            Some(Value::Bool(on)) => Ok(*on),
            Some(other) => Err(self.wrong(key, "true or false", other)),
        }
    }

    pub fn choice(&self, key: &str, options: &[&'static str]) -> Result<Option<&'static str>> {
        let Some(value) = self.get(key) else {
            return Ok(None);
        };
        let text = value
            .as_str()
            .ok_or_else(|| self.wrong(key, "a string", value))?;
        options
            .iter()
            .find(|option| option.eq_ignore_ascii_case(text))
            .copied()
            .map(Some)
            .ok_or_else(|| {
                invalid(format!(
                    "{}.{key} must be one of {}, got \"{text}\"",
                    self.label,
                    options.join(", ")
                ))
            })
    }

    pub fn color(&self, key: &str) -> Result<Option<Rgb>> {
        let Some(text) = self.text(key, 7)? else {
            return Ok(None);
        };
        parse_color(text)
            .map(Some)
            .map_err(|error| invalid(format!("{}.{key}: {error}", self.label)))
    }

    pub fn array(&self, key: &str, min: usize, max: usize) -> Result<Option<&'a Vec<Value>>> {
        let Some(value) = self.get(key) else {
            return Ok(None);
        };
        let items = value
            .as_array()
            .ok_or_else(|| self.wrong(key, "an array", value))?;
        if items.len() < min || items.len() > max {
            return Err(invalid(format!(
                "{}.{key} must hold {min} to {max} items, got {}",
                self.label,
                items.len()
            )));
        }
        Ok(Some(items))
    }

    pub fn pages(&self, key: &str, count: u32) -> Result<Option<Vec<u32>>> {
        let Some(value) = self.get(key) else {
            return Ok(None);
        };
        let spec = match value {
            Value::Number(_) => {
                let number = value
                    .as_u64()
                    .ok_or_else(|| self.wrong(key, "a page number or a page list", value))?;
                number.to_string()
            }
            Value::String(text) if !text.trim().is_empty() && text.len() <= 2000 => text.clone(),
            other => return Err(self.wrong(key, "a page number or a page list", other)),
        };
        parse_pages(&spec, count)
            .map(Some)
            .map_err(|error| invalid(format!("{}.{key}: {error}", self.label)))
    }

    pub fn need_pages(&self, key: &str, count: u32) -> Result<Vec<u32>> {
        self.pages(key, count)?.ok_or_else(|| self.missing(key))
    }

    pub fn page(&self, key: &str, count: u32) -> Result<Option<u32>> {
        let Some(page) = self.int(key, 1, i64::from(u32::MAX))? else {
            return Ok(None);
        };
        if page > i64::from(count) {
            return Err(invalid(format!(
                "{}.{key}: page {page} is out of range; the document has {count} page{}",
                self.label,
                if count == 1 { "" } else { "s" }
            )));
        }
        Ok(u32::try_from(page).ok())
    }
}

pub fn numbers(value: &Value, label: &str, len: usize, min: f64, max: f64) -> Result<Vec<f64>> {
    let items = value.as_array().filter(|items| items.len() == len);
    let Some(items) = items else {
        return Err(invalid(format!(
            "{label} must be an array of {len} numbers"
        )));
    };
    let mut out = Vec::with_capacity(len);
    for item in items {
        let number = item
            .as_f64()
            .filter(|number| number.is_finite())
            .ok_or_else(|| invalid(format!("{label} must hold only numbers")))?;
        if number < min || number > max {
            return Err(invalid(format!(
                "{label} values must be between {min} and {max}, got {number}"
            )));
        }
        out.push(number);
    }
    Ok(out)
}

pub fn user_point(g: &Geometry, x: f64, y: f64) -> (f64, f64) {
    apply(g.to_user(), x, g.height - y)
}

pub fn user_rect(g: &Geometry, x: f64, y: f64, w: f64, h: f64) -> [f64; 4] {
    g.visual_rect_to_user(x, g.height - y - h, w, h)
}

pub fn visual_rect(g: &Geometry, rect: [f64; 4]) -> [f64; 4] {
    let m = g.to_visual();
    let corners = [
        apply(m, rect[0], rect[1]),
        apply(m, rect[2], rect[1]),
        apply(m, rect[0], rect[3]),
        apply(m, rect[2], rect[3]),
    ];
    let x0 = corners.iter().map(|p| p.0).fold(f64::INFINITY, f64::min);
    let x1 = corners
        .iter()
        .map(|p| p.0)
        .fold(f64::NEG_INFINITY, f64::max);
    let y0 = corners.iter().map(|p| p.1).fold(f64::INFINITY, f64::min);
    let y1 = corners
        .iter()
        .map(|p| p.1)
        .fold(f64::NEG_INFINITY, f64::max);
    [x0, g.height - y1, x1 - x0, y1 - y0]
}

pub fn check_point(label: &str, g: &Geometry, page: u32, x: f64, y: f64) -> Result<()> {
    if x < 0.0 || y < 0.0 || x > g.width + 0.01 || y > g.height + 0.01 {
        return Err(invalid(format!(
            "{label}: point ({x}, {y}) is outside page {page}, which is {:.1} x {:.1} pt; x and y are points from the top-left corner",
            g.width, g.height
        )));
    }
    Ok(())
}

pub fn annots(doc: &Document, page: ObjectId) -> Vec<Object> {
    doc.get_dictionary(page)
        .ok()
        .and_then(|dict| dict.get(b"Annots").ok())
        .map(|object| match resolve(doc, object) {
            Object::Array(items) => items.clone(),
            _ => Vec::new(),
        })
        .unwrap_or_default()
}

pub fn set_annots(doc: &mut Document, page: ObjectId, items: Vec<Object>) -> Result<()> {
    let dict = doc
        .get_dictionary_mut(page)
        .map_err(|error| anyhow::anyhow!("page object is not a dictionary: {error}"))?;
    if items.is_empty() {
        drop(dict.remove(b"Annots"));
    } else {
        dict.set("Annots", Object::Array(items));
    }
    Ok(())
}

pub fn hex(color: Rgb) -> String {
    let channel = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!(
        "#{:02x}{:02x}{:02x}",
        channel(color[0]),
        channel(color[1]),
        channel(color[2])
    )
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn rejects_unknown_keys_and_bad_values() {
        let value = json!({ "x": 1, "y": "2", "nope": true });
        assert!(Obj::new(&value, "op", &["x", "y"]).is_err());
        let value = json!({ "x": 1, "y": "2" });
        let obj = Obj::new(&value, "op", &["x", "y"]).unwrap();
        assert_eq!(obj.num("x", 0.0, 5.0).unwrap(), Some(1.0));
        assert!(obj.num("y", 0.0, 5.0).is_err());
        assert!(obj.num("x", 2.0, 5.0).is_err());
        assert!(obj.need_num("z", 0.0, 1.0).is_err());
        let value = json!({ "page": "2-3", "color": "#zzz" });
        let obj = Obj::new(&value, "op", &["page", "color"]).unwrap();
        assert_eq!(obj.pages("page", 4).unwrap(), Some(vec![2, 3]));
        assert!(obj.pages("page", 2).is_err());
        assert!(obj.color("color").is_err());
        assert!(Obj::new(&json!([1]), "op", &[]).is_err());
    }

    #[test]
    fn maps_top_left_points_to_user_space() {
        let g = Geometry::new([0.0, 0.0, 612.0, 792.0], 0);
        assert_eq!(user_point(&g, 10.0, 20.0), (10.0, 772.0));
        assert_eq!(
            user_rect(&g, 10.0, 20.0, 100.0, 50.0),
            [10.0, 722.0, 110.0, 772.0]
        );
        let back = visual_rect(&g, [10.0, 722.0, 110.0, 772.0]);
        assert_eq!(back, [10.0, 20.0, 100.0, 50.0]);
        let turned = Geometry::new([0.0, 0.0, 612.0, 792.0], 90);
        let rect = user_rect(&turned, 10.0, 20.0, 100.0, 50.0);
        let again = visual_rect(&turned, rect);
        for (a, b) in again.iter().zip([10.0, 20.0, 100.0, 50.0]) {
            assert!((a - b).abs() < 1e-9, "{again:?}");
        }
        assert_eq!(hex([1.0, 0.0, 0.5]), "#ff0080");
    }
}
