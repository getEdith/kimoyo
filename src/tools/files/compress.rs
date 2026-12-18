use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, BufRead as _, BufReader, Read, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow};
use serde_json::json;

use super::crypt::transform;
use super::{display_name, invalid, read_head, unsupported};
use crate::output::{self, Output};
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, choice, files, int, out};
use crate::{aliases, examples, params};

const ZSTD_FRAME: usize = 8 * 1024 * 1024;
const XZ_MAX_PRESET: u32 = 6;
const XZ_MEMORY_LIMIT_KB: u32 = 512 * 1024;
const ZSTD_MAX_WINDOW: u64 = 512 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Gzip,
    Xz,
    Bzip2,
    Zstd,
}

impl Format {
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "gzip" => Some(Self::Gzip),
            "xz" => Some(Self::Xz),
            "bzip2" => Some(Self::Bzip2),
            "zstd" => Some(Self::Zstd),
            _ => None,
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Gzip => "gzip",
            Self::Xz => "xz",
            Self::Bzip2 => "bzip2",
            Self::Zstd => "zstd",
        }
    }

    pub const fn extension(self) -> &'static str {
        match self {
            Self::Gzip => "gz",
            Self::Xz => "xz",
            Self::Bzip2 => "bz2",
            Self::Zstd => "zst",
        }
    }

    const fn suffixes(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Self::Gzip => &[(".tgz", ".tar"), (".gz", ""), (".gzip", ""), (".z", "")],
            Self::Xz => &[(".txz", ".tar"), (".xz", "")],
            Self::Bzip2 => &[
                (".tbz2", ".tar"),
                (".tbz", ".tar"),
                (".bz2", ""),
                (".bzip2", ""),
            ],
            Self::Zstd => &[(".tzst", ".tar"), (".zst", ""), (".zstd", "")],
        }
    }

    pub fn sniff(head: &[u8]) -> Option<Self> {
        if head.starts_with(&[0x1f, 0x8b]) {
            Some(Self::Gzip)
        } else if head.starts_with(&[0xfd, b'7', b'z', b'X', b'Z', 0x00]) {
            Some(Self::Xz)
        } else if head.len() >= 4 && head.starts_with(b"BZh") && (b'1'..=b'9').contains(&head[3]) {
            Some(Self::Bzip2)
        } else if head.starts_with(&[0x28, 0xb5, 0x2f, 0xfd]) {
            Some(Self::Zstd)
        } else {
            None
        }
    }
}

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "compress-file",
            Category::Files,
            "Compress single files with gzip, xz, bzip2 or zstd, streaming with bounded memory",
            params![
                files("input", "Files to compress; each becomes its own compressed file").pos().streamed(),
                choice("format", "Compression format", &["gzip", "xz", "bzip2", "zstd"]).default("gzip"),
                int("level", "Level from 1 (fastest) to 9 (smallest); xz stops at preset 6 to stay under 100 MB of memory and zstd always uses its fast level", 1, 9).default("6"),
                out("Compressed file to write, or a folder when several inputs are given (default: the input name plus .gz, .xz, .bz2 or .zst)"),
            ],
            compress_file,
        )
        .writes()
        .examples(examples![
            example("Gzip a file", r##"{"input":["{txt}"],"output":"{out}/notes.txt.gz"}"##)
                .expect("format: gzip"),
            example("Smallest xz of several files", r##"{"input":["{csv}","{json}"],"format":"xz","level":9,"output":"{out}"}"##)
                .expect("Wrote 2 files"),
            example("bzip2 a file", r##"{"input":["{txt}"],"format":"bzip2","output":"{out}/notes.txt.bz2"}"##)
                .expect("format: bzip2"),
        ])
        .aliases(aliases![
            alias("gzip", "Compress a file with gzip").preset(&[("format", "gzip")]),
            alias("xz-compress", "Compress a file with xz").preset(&[("format", "xz")]),
            alias("bzip2-compress", "Compress a file with bzip2").preset(&[("format", "bzip2")]),
            alias("zstd-compress", "Compress a file with Zstandard").preset(&[("format", "zstd")]),
            alias("file-compressor", "Make a single file smaller"),
        ]),
        Tool::new(
            "decompress-file",
            Category::Files,
            "Decompress gzip, xz, bzip2 or zstd files, detecting the format from the content; a corrupt or truncated stream is reported and nothing is written",
            params![
                files("input", "Compressed files (.gz, .tgz, .xz, .bz2, .zst and so on)").pos().streamed(),
                out("File to write, or a folder when several inputs are given (default: the input name without its compression extension)"),
            ],
            decompress_file,
        )
        .writes()
        .examples(examples![
            example("Gunzip a file", r##"{"input":["{gz}"],"output":"{out}/notes.txt"}"##)
                .expect("format: gzip"),
            example("Decompress into a folder", r##"{"input":["{gz}"],"output":"{out}/"}"##)
                .expect("notes.txt"),
        ])
        .aliases(aliases![
            alias("gunzip", "Decompress a .gz file"),
            alias("unxz", "Decompress an .xz file"),
            alias("bunzip2", "Decompress a .bz2 file"),
            alias("zstd-decompress", "Decompress a .zst Zstandard file"),
            alias("file-decompressor", "Unpack a single compressed file"),
        ]),
    ]
}

pub struct ZstdWriter<W: Write> {
    inner: W,
    buffer: Vec<u8>,
    frames: u64,
}

impl<W: Write> ZstdWriter<W> {
    pub fn new(inner: W) -> Self {
        Self {
            inner,
            buffer: Vec::with_capacity(ZSTD_FRAME),
            frames: 0,
        }
    }

    fn emit(&mut self) -> io::Result<()> {
        let frame = ruzstd::encoding::compress_to_vec(
            self.buffer.as_slice(),
            ruzstd::encoding::CompressionLevel::Fastest,
        );
        self.inner.write_all(&frame)?;
        self.buffer.clear();
        self.frames += 1;
        Ok(())
    }

    pub fn finish(mut self) -> io::Result<W> {
        if !self.buffer.is_empty() || self.frames == 0 {
            self.emit()?;
        }
        self.inner.flush()?;
        Ok(self.inner)
    }
}

impl<W: Write> Write for ZstdWriter<W> {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        let room = ZSTD_FRAME - self.buffer.len();
        let take = data.len().min(room);
        self.buffer
            .extend_from_slice(data.get(..take).unwrap_or_default());
        if self.buffer.len() >= ZSTD_FRAME {
            self.emit()?;
        }
        Ok(take)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

pub enum Encoder<W: Write> {
    Gzip(flate2::write::GzEncoder<W>),
    Xz(lzma_rust2::XzWriter<W>),
    Bzip2(bzip2::write::BzEncoder<W>),
    Zstd(ZstdWriter<W>),
}

impl<W: Write> Encoder<W> {
    pub fn new(format: Format, level: u32, name: Option<&str>, writer: W) -> io::Result<Self> {
        Ok(match format {
            Format::Gzip => {
                let builder = flate2::GzBuilder::new();
                let builder = match name {
                    Some(name) => builder.filename(name.as_bytes()),
                    None => builder,
                };
                Self::Gzip(builder.write(writer, flate2::Compression::new(level)))
            }
            Format::Xz => Self::Xz(lzma_rust2::XzWriter::new(
                writer,
                lzma_rust2::XzOptions::with_preset(level.min(XZ_MAX_PRESET)),
            )?),
            Format::Bzip2 => Self::Bzip2(bzip2::write::BzEncoder::new(
                writer,
                bzip2::Compression::new(level),
            )),
            Format::Zstd => Self::Zstd(ZstdWriter::new(writer)),
        })
    }

    pub fn finish(self) -> io::Result<W> {
        match self {
            Self::Gzip(encoder) => encoder.finish(),
            Self::Xz(encoder) => encoder.finish(),
            Self::Bzip2(encoder) => encoder.finish(),
            Self::Zstd(encoder) => encoder.finish(),
        }
    }
}

impl<W: Write> Write for Encoder<W> {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        match self {
            Self::Gzip(encoder) => encoder.write(data),
            Self::Xz(encoder) => encoder.write(data),
            Self::Bzip2(encoder) => encoder.write(data),
            Self::Zstd(encoder) => encoder.write(data),
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        match self {
            Self::Gzip(encoder) => encoder.flush(),
            Self::Xz(encoder) => encoder.flush(),
            Self::Bzip2(encoder) => encoder.flush(),
            Self::Zstd(encoder) => encoder.flush(),
        }
    }
}

struct ZstdFrames<R: Read> {
    decoder:
        Option<ruzstd::decoding::StreamingDecoder<BufReader<R>, ruzstd::decoding::FrameDecoder>>,
}

impl<R: Read> ZstdFrames<R> {
    fn new(reader: R) -> io::Result<Self> {
        let decoder = ruzstd::decoding::StreamingDecoder::new_with_max_window_size(
            BufReader::new(reader),
            ZSTD_MAX_WINDOW,
        )
        .map_err(io::Error::other)?;
        Ok(Self {
            decoder: Some(decoder),
        })
    }
}

impl<R: Read> Read for ZstdFrames<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        loop {
            let Some(decoder) = self.decoder.as_mut() else {
                return Ok(0);
            };
            let read = decoder.read(buf)?;
            if read > 0 || buf.is_empty() {
                return Ok(read);
            }
            let Some(finished) = self.decoder.take() else {
                return Ok(0);
            };
            let mut source = finished.into_inner();
            if source.fill_buf()?.is_empty() {
                return Ok(0);
            }
            self.decoder = Some(
                ruzstd::decoding::StreamingDecoder::new_with_max_window_size(
                    source,
                    ZSTD_MAX_WINDOW,
                )
                .map_err(io::Error::other)?,
            );
        }
    }
}

pub fn decoder<'a, R: Read + 'a>(format: Format, reader: R) -> Result<Box<dyn Read + 'a>> {
    Ok(match format {
        Format::Gzip => Box::new(flate2::read::MultiGzDecoder::new(reader)),
        Format::Bzip2 => Box::new(bzip2::read::MultiBzDecoder::new(reader)),
        Format::Xz => Box::new(lzma_rust2::XzReader::new_mem_limit(
            reader,
            true,
            XZ_MEMORY_LIMIT_KB,
        )),
        Format::Zstd => Box::new(ZstdFrames::new(reader).map_err(|error| corrupt(format, &error))?),
    })
}

fn compress_stream(
    format: Format,
    level: u32,
    name: &str,
    mut reader: impl Read,
    writer: &mut impl Write,
) -> Result<u64> {
    let failed = |error: io::Error| anyhow!("compression failed: {error}");
    let mut encoder = Encoder::new(format, level, Some(name), writer).map_err(failed)?;
    let count = io::copy(&mut reader, &mut encoder).map_err(failed)?;
    let _ = encoder.finish().map_err(failed)?;
    Ok(count)
}

fn corrupt(format: Format, error: &dyn std::fmt::Display) -> anyhow::Error {
    unsupported(format!(
        "the {} stream is corrupt or truncated: {error}",
        format.name()
    ))
}

fn decompress_stream(format: Format, reader: impl Read, writer: &mut impl Write) -> Result<u64> {
    let mut source = decoder(format, reader)?;
    let mut buffer = vec![0u8; 256 * 1024];
    let mut total = 0u64;
    loop {
        let read = match source.read(&mut buffer) {
            Ok(0) => return Ok(total),
            Ok(read) => read,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(corrupt(format, &error)),
        };
        writer
            .write_all(buffer.get(..read).unwrap_or_default())
            .context("failed to write the decompressed output")?;
        total += read as u64;
    }
}

fn compress_file(args: &Args) -> Result<Output> {
    let inputs = args.paths("input");
    let format = Format::parse(args.str("format")?)
        .ok_or_else(|| invalid("`format` must be gzip, xz, bzip2 or zstd"))?;
    let level = args.uint("level")?;
    let targets = output::targets(args, &inputs, "", &|input| {
        input.extension().map_or_else(
            || format.extension().to_owned(),
            |ext| format!("{}.{}", ext.to_string_lossy(), format.extension()),
        )
    })?;
    let mut original = 0u64;
    let mut packed = 0u64;
    for (input, target) in inputs.iter().zip(&targets) {
        let name = display_name(input);
        original += transform(input, target, |reader, writer| {
            compress_stream(format, level, &name, reader, writer)
        })?;
        packed += fs::metadata(target).map_or(0, |meta| meta.len());
    }
    Ok(Output::written(
        &targets,
        json!({
            "format": format.name(),
            "original_bytes": original,
            "compressed_bytes": packed,
            "saved": percent_saved(packed, original),
        }),
    ))
}

fn percent_saved(packed: u64, original: u64) -> String {
    if original == 0 {
        "0%".to_owned()
    } else {
        format!("{:.1}%", (1.0 - packed as f64 / original as f64) * 100.0)
    }
}

pub fn plain_name(input: &Path, format: Format) -> String {
    let name = display_name(input);
    for (suffix, replacement) in format.suffixes() {
        let Some(cut) = name.len().checked_sub(suffix.len()).filter(|cut| *cut > 0) else {
            continue;
        };
        if let (Some(stem), Some(tail)) = (name.get(..cut), name.get(cut..)) {
            if tail.eq_ignore_ascii_case(suffix) {
                return format!("{stem}{replacement}");
            }
        }
    }
    format!("{name}.out")
}

fn free(path: PathBuf, taken: &HashSet<PathBuf>) -> PathBuf {
    let open = |candidate: &PathBuf| !candidate.exists() && !taken.contains(candidate);
    if open(&path) {
        return path;
    }
    let stem = path
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default();
    let ext = path
        .extension()
        .map(|ext| format!(".{}", ext.to_string_lossy()))
        .unwrap_or_default();
    let parent = path.parent().map(Path::to_path_buf).unwrap_or_default();
    (2..10_000)
        .map(|index| parent.join(format!("{stem}-{index}{ext}")))
        .find(|candidate| open(candidate))
        .unwrap_or(path)
}

fn destinations(args: &Args, inputs: &[PathBuf], names: &[String]) -> Vec<PathBuf> {
    let output = args.opt_path("output");
    let folder = inputs.len() > 1
        || output.as_ref().is_some_and(|path| path.is_dir())
        || args.opt_str("output").is_some_and(|raw| raw.ends_with('/'));
    let mut taken = HashSet::new();
    inputs
        .iter()
        .zip(names)
        .map(|(input, name)| {
            if let Some(path) = output.as_ref().filter(|_| !folder) {
                return path.clone();
            }
            let base = output
                .clone()
                .unwrap_or_else(|| input.parent().map(Path::to_path_buf).unwrap_or_default());
            let path = free(base.join(name), &taken);
            taken.insert(path.clone());
            path
        })
        .collect()
}

fn decompress_file(args: &Args) -> Result<Output> {
    let inputs = args.paths("input");
    let mut formats = Vec::with_capacity(inputs.len());
    for input in &inputs {
        let head = read_head(input, 8)?;
        formats.push(Format::sniff(&head).ok_or_else(|| {
            unsupported(format!(
                "{} is not a gzip, xz, bzip2 or zstd file",
                input.display()
            ))
        })?);
    }
    let names: Vec<String> = inputs
        .iter()
        .zip(&formats)
        .map(|(input, format)| plain_name(input, *format))
        .collect();
    let targets = destinations(args, &inputs, &names);
    let mut packed = 0u64;
    let mut original = 0u64;
    for ((input, target), format) in inputs.iter().zip(&targets).zip(&formats) {
        packed += fs::metadata(input).map_or(0, |meta| meta.len());
        original += transform(input, target, |reader, writer| {
            decompress_stream(*format, reader, writer)
        })?;
    }
    let mut names: Vec<&str> = formats.iter().map(|format| format.name()).collect();
    names.dedup();
    Ok(Output::written(
        &targets,
        json!({
            "format": names.join(", "),
            "compressed_bytes": packed,
            "original_bytes": original,
        }),
    ))
}

pub fn open_any(path: &Path) -> Result<(Option<Format>, Box<dyn Read>)> {
    let format = Format::sniff(&read_head(path, 8)?);
    let file = BufReader::new(
        File::open(path).with_context(|| format!("failed to open {}", path.display()))?,
    );
    Ok(match format {
        Some(format) => (Some(format), decoder(format, file)?),
        None => (None, Box::new(file)),
    })
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use super::*;
    use crate::spec::validate;

    fn run(name: &str, value: Value) -> Result<Output> {
        let tool = tools().into_iter().find(|tool| tool.name == name).unwrap();
        let map = value.as_object().cloned().unwrap();
        (tool.run)(&validate(tool.params, map)?)
    }

    fn text_sample() -> Vec<u8> {
        let mut data = Vec::new();
        for line in 0..20_000 {
            data.extend_from_slice(format!("line {line}: the quick brown fox\n").as_bytes());
        }
        data
    }

    fn noise(len: usize) -> Vec<u8> {
        let mut state = 0x2545_f491_4f6c_dd1du64;
        (0..len)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                (state >> 24) as u8
            })
            .collect()
    }

    #[test]
    fn every_format_round_trips_text_noise_and_empty() {
        let dir = tempfile::tempdir().unwrap();
        let samples = [
            ("text.txt", text_sample()),
            ("noise.bin", noise(300_000)),
            ("empty.dat", Vec::new()),
        ];
        for (name, data) in &samples {
            fs::write(dir.path().join(name), data).unwrap();
        }
        for format in ["gzip", "xz", "bzip2", "zstd"] {
            for (name, data) in &samples {
                let input = dir.path().join(name);
                let packed = dir.path().join(format!("{format}-{name}.pack"));
                let made = run(
                    "compress-file",
                    json!({ "input": [input.display().to_string()], "format": format, "output": packed.display().to_string() }),
                )
                .unwrap();
                assert_eq!(made.data["format"], format);
                assert_eq!(made.data["original_bytes"], data.len());
                let head = read_head(&packed, 8).unwrap();
                assert_eq!(Format::sniff(&head).map(Format::name), Some(format));
                let restored = dir.path().join(format!("{format}-{name}.out"));
                let opened = run(
                    "decompress-file",
                    json!({ "input": [packed.display().to_string()], "output": restored.display().to_string() }),
                )
                .unwrap();
                assert_eq!(opened.data["original_bytes"], data.len());
                assert_eq!(&fs::read(&restored).unwrap(), data, "{format} {name}");
            }
            let packed_text = fs::metadata(dir.path().join(format!("{format}-text.txt.pack")))
                .unwrap()
                .len();
            assert!(packed_text * 5 < text_sample().len() as u64, "{format}");
        }
    }

    #[test]
    fn zstd_spans_several_frames() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("big.bin");
        let mut data = noise(ZSTD_FRAME + 12_345);
        data.extend_from_slice(&text_sample());
        fs::write(&input, &data).unwrap();
        run(
            "compress-file",
            json!({ "input": [input.display().to_string()], "format": "zstd" }),
        )
        .unwrap();
        let packed = dir.path().join("big.bin.zst");
        assert!(packed.exists());
        let (format, mut reader) = open_any(&packed).unwrap();
        assert_eq!(format, Some(Format::Zstd));
        let mut restored = Vec::new();
        reader.read_to_end(&mut restored).unwrap();
        assert_eq!(restored, data);
        let frames = fs::read(&packed)
            .unwrap()
            .windows(4)
            .filter(|window| *window == [0x28, 0xb5, 0x2f, 0xfd])
            .count();
        assert!(frames >= 2);
    }

    #[test]
    fn default_names_and_collisions() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("report final.txt");
        fs::write(&input, "hello hello hello").unwrap();
        let first = run(
            "compress-file",
            json!({ "input": [input.display().to_string()] }),
        )
        .unwrap();
        let packed = dir.path().join("report final.txt.gz");
        assert_eq!(first.files, vec![packed.clone()]);
        let second = run(
            "compress-file",
            json!({ "input": [input.display().to_string()] }),
        )
        .unwrap();
        assert_eq!(second.files, vec![dir.path().join("report final.txt-2.gz")]);
        let opened = run(
            "decompress-file",
            json!({ "input": [packed.display().to_string()] }),
        )
        .unwrap();
        assert_eq!(opened.files, vec![dir.path().join("report final-2.txt")]);
        assert_eq!(
            plain_name(Path::new("backup.TGZ"), Format::Gzip),
            "backup.tar"
        );
        assert_eq!(plain_name(Path::new("logs.tar.xz"), Format::Xz), "logs.tar");
        assert_eq!(plain_name(Path::new("blob"), Format::Zstd), "blob.out");
        assert_eq!(
            plain_name(Path::new("ünïcode.txt.bz2"), Format::Bzip2),
            "ünïcode.txt"
        );
        let out = dir.path().join("several");
        let many = run(
            "compress-file",
            json!({ "input": [input.display().to_string(), packed.display().to_string()], "format": "xz", "output": out.display().to_string() }),
        )
        .unwrap();
        assert_eq!(
            many.files,
            vec![
                out.join("report final.txt.xz"),
                out.join("report final.txt.gz.xz")
            ]
        );
    }

    #[test]
    fn rejects_garbage_and_truncation() {
        let dir = tempfile::tempdir().unwrap();
        let plain = dir.path().join("plain.txt");
        fs::write(&plain, "not compressed at all").unwrap();
        let error = run(
            "decompress-file",
            json!({ "input": [plain.display().to_string()] }),
        )
        .unwrap_err();
        assert!(error.downcast_ref::<crate::spec::Unsupported>().is_some());
        assert!(
            error
                .to_string()
                .contains("not a gzip, xz, bzip2 or zstd file")
        );
        let source = dir.path().join("text.txt");
        fs::write(&source, text_sample()).unwrap();
        for format in ["gzip", "xz", "bzip2", "zstd"] {
            let packed = dir.path().join(format!("full.{format}"));
            run(
                "compress-file",
                json!({ "input": [source.display().to_string()], "format": format, "output": packed.display().to_string() }),
            )
            .unwrap();
            let bytes = fs::read(&packed).unwrap();
            let cut = dir.path().join(format!("cut.{format}"));
            fs::write(&cut, &bytes[..bytes.len() / 2]).unwrap();
            let target = dir.path().join(format!("cut-{format}.txt"));
            let error = run(
                "decompress-file",
                json!({ "input": [cut.display().to_string()], "output": target.display().to_string() }),
            )
            .unwrap_err();
            assert!(
                error.downcast_ref::<crate::spec::Unsupported>().is_some(),
                "{format}: {error:#}"
            );
            assert!(!target.exists(), "{format} left a partial file");
        }
        let leftovers: Vec<String> = fs::read_dir(dir.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|name| {
                Path::new(name)
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("part"))
            })
            .collect();
        assert!(leftovers.is_empty(), "{leftovers:?}");
    }
}
