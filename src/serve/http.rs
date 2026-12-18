use std::fs::File;
use std::io::{self, BufRead as _, BufReader, Read, Seek as _, SeekFrom, Write as _};
use std::net::TcpStream;
use std::path::Path;

use anyhow::{Context, Result, bail};
use flate2::Compression;
use flate2::write::GzEncoder;
use serde_json::Value;

const HEAD_MAX: usize = 64 * 1024;
const HEADERS_MAX: usize = 100;

pub struct Request {
    pub method: String,
    pub path: String,
    pub query: Vec<(String, String)>,
    headers: Vec<(String, String)>,
    pub length: u64,
}

impl Request {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }

    pub fn param(&self, name: &str) -> Option<&str> {
        self.query
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }
}

pub fn read_request(reader: &mut BufReader<TcpStream>) -> Result<Option<Request>> {
    let mut used = 0;
    let mut line = String::new();
    let mut next_line = |line: &mut String| -> Result<usize> {
        line.clear();
        let read = reader
            .by_ref()
            .take((HEAD_MAX - used) as u64)
            .read_line(line)?;
        used += read;
        if used >= HEAD_MAX {
            bail!("request head is too large");
        }
        Ok(read)
    };
    if next_line(&mut line)? == 0 {
        return Ok(None);
    }
    let mut parts = line.split_whitespace();
    let (Some(method), Some(target)) = (parts.next(), parts.next()) else {
        bail!("malformed request line");
    };
    let method = method.to_owned();
    let parsed = url::Url::parse(&format!("http://local{target}")).context("malformed target")?;
    let path = parsed.path().to_owned();
    let query = parsed.query_pairs().into_owned().collect();
    let mut headers = Vec::new();
    loop {
        if next_line(&mut line)? == 0 {
            bail!("connection closed inside the request head");
        }
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if trimmed.is_empty() {
            break;
        }
        if headers.len() >= HEADERS_MAX {
            bail!("too many headers");
        }
        if let Some((name, value)) = trimmed.split_once(':') {
            headers.push((name.trim().to_owned(), value.trim().to_owned()));
        }
    }
    let mut request = Request {
        method,
        path,
        query,
        headers,
        length: 0,
    };
    if request
        .header("transfer-encoding")
        .is_some_and(|value| !value.eq_ignore_ascii_case("identity"))
    {
        bail!("chunked request bodies are not supported");
    }
    request.length = match request.header("content-length") {
        Some(raw) => raw.parse().context("invalid content-length")?,
        None => 0,
    };
    Ok(Some(request))
}

pub enum Body {
    Bytes(Vec<u8>),
    Static(&'static [u8]),
    File(File, u64),
    Parts(Vec<Body>),
}

impl Body {
    fn length(&self) -> u64 {
        match self {
            Self::Bytes(bytes) => bytes.len() as u64,
            Self::Static(bytes) => bytes.len() as u64,
            Self::File(_, length) => *length,
            Self::Parts(parts) => parts.iter().map(Self::length).sum(),
        }
    }

    fn write(self, stream: &mut TcpStream) -> io::Result<()> {
        match self {
            Self::Bytes(bytes) => stream.write_all(&bytes),
            Self::Static(bytes) => stream.write_all(bytes),
            Self::File(mut file, length) => {
                let copied = io::copy(&mut (&mut file).take(length), stream)?;
                if copied == length {
                    Ok(())
                } else {
                    Err(io::Error::new(
                        io::ErrorKind::UnexpectedEof,
                        "a file shrank while it was being sent",
                    ))
                }
            }
            Self::Parts(parts) => parts.into_iter().try_for_each(|part| part.write(stream)),
        }
    }
}

pub struct Response {
    pub status: u16,
    pub content_type: String,
    pub body: Body,
    pub headers: Vec<(&'static str, String)>,
    pub keep: Option<tempfile::TempDir>,
}

impl Response {
    pub fn new(status: u16, content_type: &str, body: Body) -> Self {
        Self {
            status,
            content_type: content_type.to_owned(),
            body,
            headers: Vec::new(),
            keep: None,
        }
    }

    pub fn json(status: u16, value: &Value) -> Self {
        Self::new(
            status,
            "application/json; charset=utf-8",
            Body::Bytes(serde_json::to_vec(value).unwrap_or_default()),
        )
    }

    pub fn error(status: u16, message: &str) -> Self {
        Self::json(status, &serde_json::json!({ "error": message }))
    }

    pub fn compress(mut self, accept: Option<&str>) -> Self {
        let wants = accept.is_some_and(|accept| {
            accept.split(',').any(|item| {
                item.split(';')
                    .next()
                    .is_some_and(|name| name.trim() == "gzip")
            })
        });
        let textual = self.content_type.starts_with("text/")
            || self.content_type.starts_with("application/json")
            || self.content_type.starts_with("image/svg");
        let bytes: &[u8] = match &self.body {
            Body::Bytes(bytes) => bytes,
            Body::Static(bytes) => bytes,
            Body::File(..) | Body::Parts(_) => return self,
        };
        if !wants || !textual || bytes.len() < 1024 {
            return self;
        }
        let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
        if encoder.write_all(bytes).is_err() {
            return self;
        }
        let Ok(packed) = encoder.finish() else {
            return self;
        };
        self.body = Body::Bytes(packed);
        self.headers.push(("Content-Encoding", "gzip".to_owned()));
        self.headers.push(("Vary", "Accept-Encoding".to_owned()));
        self
    }

    pub fn header(mut self, name: &'static str, value: String) -> Self {
        self.headers.push((name, value));
        self
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Span {
    Whole,
    Part(u64, u64),
    Unsatisfiable,
}

fn byte_range(header: Option<&str>, length: u64) -> Span {
    let Some(spec) = header.and_then(|header| header.trim().strip_prefix("bytes=")) else {
        return Span::Whole;
    };
    let Some((start, end)) = spec.split_once('-').filter(|_| !spec.contains(',')) else {
        return Span::Whole;
    };
    let (start, end) = (start.trim(), end.trim());
    let parsed = if start.is_empty() {
        end.parse::<u64>().ok().map(|suffix| {
            (suffix > 0 && length > 0).then(|| (length.saturating_sub(suffix), length - 1))
        })
    } else {
        start.parse::<u64>().ok().and_then(|start| {
            let end = if end.is_empty() {
                Some(length.saturating_sub(1))
            } else {
                end.parse::<u64>()
                    .ok()
                    .map(|end| end.min(length.saturating_sub(1)))
            };
            end.map(|end| (start < length && start <= end).then_some((start, end)))
        })
    };
    match parsed {
        None => Span::Whole,
        Some(None) => Span::Unsatisfiable,
        Some(Some((start, end))) => Span::Part(start, end),
    }
}

pub fn file(path: &Path, content_type: &str, range: Option<&str>) -> Result<Response> {
    let mut file = File::open(path).with_context(|| format!("cannot read {}", path.display()))?;
    let length = file
        .metadata()
        .with_context(|| format!("cannot read {}", path.display()))?
        .len();
    let response = match byte_range(range, length) {
        Span::Whole => Response::new(200, content_type, Body::File(file, length)),
        Span::Unsatisfiable => Response::new(416, content_type, Body::Bytes(Vec::new()))
            .header("Content-Range", format!("bytes */{length}")),
        Span::Part(start, end) => {
            file.seek(SeekFrom::Start(start))
                .with_context(|| format!("cannot read {}", path.display()))?;
            Response::new(206, content_type, Body::File(file, end - start + 1))
                .header("Content-Range", format!("bytes {start}-{end}/{length}"))
        }
    };
    Ok(response
        .header("Accept-Ranges", "bytes".to_owned())
        .header("Cache-Control", "no-store".to_owned()))
}

const fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        204 => "No Content",
        206 => "Partial Content",
        416 => "Range Not Satisfiable",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        409 => "Conflict",
        413 => "Payload Too Large",
        422 => "Unprocessable Content",
        _ => "Internal Server Error",
    }
}

pub fn write_response(stream: &mut TcpStream, response: Response) -> io::Result<()> {
    let length = response.body.length();
    let mut head = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {length}\r\nConnection: close\r\n\
         X-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\n\
         Content-Security-Policy: default-src 'self'; img-src 'self' data: blob:; \
         media-src 'self' blob:; frame-src 'self' blob:; \
         frame-ancestors 'self'; base-uri 'none'; form-action 'none'\r\n",
        response.status,
        reason(response.status),
        response.content_type,
    );
    for (name, value) in &response.headers {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    head.push_str("\r\n");
    stream.write_all(head.as_bytes())?;
    response.body.write(stream)?;
    stream.flush()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn byte_ranges_follow_the_http_rules() {
        assert_eq!(byte_range(None, 100), Span::Whole);
        assert_eq!(byte_range(Some("bytes=0-9"), 100), Span::Part(0, 9));
        assert_eq!(byte_range(Some("bytes=90-"), 100), Span::Part(90, 99));
        assert_eq!(byte_range(Some("bytes=-10"), 100), Span::Part(90, 99));
        assert_eq!(byte_range(Some("bytes=50-500"), 100), Span::Part(50, 99));
        assert_eq!(byte_range(Some("bytes=100-"), 100), Span::Unsatisfiable);
        assert_eq!(byte_range(Some("bytes=0-1,5-6"), 100), Span::Whole);
        assert_eq!(byte_range(Some("items=0-1"), 100), Span::Whole);
    }
}
