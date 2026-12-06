use std::fs::{self, File};
use std::io::{self, BufWriter, Write};
use std::path::PathBuf;

use anyhow::{Context, Result};
use serde_json::{Map, Value};

use crate::output::{self, Output};
use crate::spec::Args;

enum Target {
    File(PathBuf, BufWriter<File>),
    Memory(Vec<u8>),
}

pub struct Sink {
    target: Target,
    last: Option<u8>,
}

impl Sink {
    fn open(args: &Args, base: &str, ext: &str) -> Result<Self> {
        let target = if args.has("output") {
            let path = output::target(args, None, base, "", ext);
            if let Some(parent) = path
                .parent()
                .filter(|parent| !parent.as_os_str().is_empty())
            {
                fs::create_dir_all(parent)
                    .with_context(|| format!("failed to create {}", parent.display()))?;
            }
            let file = File::create(&path)
                .with_context(|| format!("failed to write {}", path.display()))?;
            Target::File(path, BufWriter::with_capacity(1 << 16, file))
        } else {
            Target::Memory(Vec::new())
        };
        Ok(Self { target, last: None })
    }

    fn discard(self) {
        if let Target::File(path, writer) = self.target {
            drop(writer);
            drop(fs::remove_file(path));
        }
    }

    fn finish(mut self, facts: Value) -> Result<Output> {
        match self.target {
            Target::File(path, mut writer) => {
                if self.last.is_some_and(|byte| byte != b'\n') {
                    writer.write_all(b"\n")?;
                }
                writer
                    .flush()
                    .with_context(|| format!("failed to write {}", path.display()))?;
                drop(writer);
                Ok(Output::written(&[path], facts))
            }
            Target::Memory(ref mut bytes) => {
                let text =
                    String::from_utf8(std::mem::take(bytes)).context("output was not UTF-8")?;
                let mut data = match facts {
                    Value::Object(map) => map,
                    _ => Map::new(),
                };
                drop(data.insert("result".to_owned(), Value::String(text.clone())));
                Ok(Output::with(text, Value::Object(data)))
            }
        }
    }
}

impl Write for Sink {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let written = match &mut self.target {
            Target::File(_, writer) => writer.write(buf)?,
            Target::Memory(bytes) => {
                bytes.extend_from_slice(buf);
                buf.len()
            }
        };
        if written > 0 {
            self.last = buf.get(written - 1).copied();
        }
        Ok(written)
    }

    fn flush(&mut self) -> io::Result<()> {
        match &mut self.target {
            Target::File(_, writer) => writer.flush(),
            Target::Memory(_) => Ok(()),
        }
    }
}

pub fn stream(
    args: &Args,
    base: &str,
    ext: &str,
    body: impl FnOnce(&mut Sink) -> Result<Value>,
) -> Result<Output> {
    let mut sink = Sink::open(args, base, ext)?;
    match body(&mut sink) {
        Ok(facts) => sink.finish(facts),
        Err(error) => {
            sink.discard();
            Err(error)
        }
    }
}

pub struct ArrayWriter {
    indent: Option<Vec<u8>>,
    buffer: Vec<u8>,
    items: usize,
}

impl ArrayWriter {
    pub fn new(indent: Option<&str>) -> Self {
        Self {
            indent: indent.map(|unit| unit.as_bytes().to_vec()),
            buffer: Vec::new(),
            items: 0,
        }
    }

    pub fn item(&mut self, out: &mut impl Write, value: &Value) -> Result<()> {
        match &self.indent {
            None => {
                out.write_all(if self.items == 0 { b"[" } else { b"," })?;
                serde_json::to_writer(&mut *out, value)?;
            }
            Some(unit) => {
                out.write_all(if self.items == 0 { b"[\n" } else { b",\n" })?;
                self.buffer.clear();
                let formatter = serde_json::ser::PrettyFormatter::with_indent(unit);
                let mut serializer =
                    serde_json::Serializer::with_formatter(&mut self.buffer, formatter);
                serde::Serialize::serialize(value, &mut serializer)?;
                out.write_all(unit)?;
                let mut start = 0;
                for (index, byte) in self.buffer.iter().enumerate() {
                    if *byte == b'\n' {
                        out.write_all(&self.buffer[start..=index])?;
                        out.write_all(unit)?;
                        start = index + 1;
                    }
                }
                out.write_all(&self.buffer[start..])?;
            }
        }
        self.items += 1;
        Ok(())
    }

    pub fn finish(self, out: &mut impl Write) -> Result<usize> {
        match (self.items, &self.indent) {
            (0, _) => out.write_all(b"[]")?,
            (_, None) => out.write_all(b"]")?,
            (_, Some(_)) => out.write_all(b"\n]")?,
        }
        Ok(self.items)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn array(values: &[Value], indent: Option<&str>) -> String {
        let mut out = Vec::new();
        let mut writer = ArrayWriter::new(indent);
        for value in values {
            writer.item(&mut out, value).unwrap();
        }
        writer.finish(&mut out).unwrap();
        String::from_utf8(out).unwrap()
    }

    #[test]
    fn matches_serde_json_rendering() {
        let values = vec![
            json!({ "a": 1, "b": { "c": [1, 2, { "d": "x\ny" }] }, "e": [] , "f": {} }),
            json!([]),
            json!("plain"),
            json!(null),
        ];
        for unit in [None, Some("  "), Some("\t"), Some("    ")] {
            let expected = super::super::json::render(&Value::Array(values.clone()), unit).unwrap();
            assert_eq!(array(&values, unit), expected);
        }
        assert_eq!(array(&[], Some("  ")), "[]");
        assert_eq!(array(&[], None), "[]");
    }

    #[test]
    fn files_end_with_a_newline_and_failures_leave_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("out.json");
        let mut map = Map::new();
        drop(map.insert("output".to_owned(), json!(path.display().to_string())));
        let args = Args::from_map(map);
        let output = stream(&args, "data", "json", |sink| {
            sink.write_all(b"[1]")?;
            Ok(json!({ "rows": 1 }))
        })
        .unwrap();
        assert!(output.text.starts_with("Wrote "));
        assert_eq!(fs::read_to_string(&path).unwrap(), "[1]\n");
        let failed = dir.path().join("failed.json");
        let mut map = Map::new();
        drop(map.insert("output".to_owned(), json!(failed.display().to_string())));
        let args = Args::from_map(map);
        let error = stream(&args, "data", "json", |sink| {
            sink.write_all(b"[1")?;
            Err(super::super::invalid("broken"))
        })
        .unwrap_err();
        assert_eq!(error.to_string(), "broken");
        assert!(!failed.exists());
        let printed = stream(&Args::default(), "data", "json", |sink| {
            sink.write_all("[\"ü\"]".as_bytes())?;
            Ok(json!({}))
        })
        .unwrap();
        assert_eq!(printed.text, "[\"ü\"]");
        assert_eq!(printed.data["result"], "[\"ü\"]");
    }
}
