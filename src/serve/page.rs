use std::path::Path;

use serde_json::Value;

use crate::output::human_bytes;
use crate::registry::{self, Category, Found};
use crate::spec::{self, Kind, Param};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Theme {
    System,
    Light,
    Dark,
}

impl Theme {
    pub fn from_cookie(header: Option<&str>) -> Self {
        let value = header
            .unwrap_or_default()
            .split(';')
            .filter_map(|pair| pair.trim().split_once('='))
            .find(|(key, _)| *key == "kimoyo-theme")
            .map(|(_, value)| value);
        match value {
            Some("light") => Self::Light,
            Some("dark") => Self::Dark,
            _ => Self::System,
        }
    }

    const fn attribute(self) -> &'static str {
        match self {
            Self::System => "",
            Self::Light => " data-theme=\"light\"",
            Self::Dark => " data-theme=\"dark\"",
        }
    }
}

pub fn esc(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&#39;"),
            other => escaped.push(other),
        }
    }
    escaped
}

const UPPER: &[&str] = &[
    "aac", "aes", "aiff", "api", "ascii", "av1", "avif", "bcrypt", "bmi", "bmp", "bson", "bz2",
    "cbor", "cidr", "cmyk", "crc", "css", "csv", "dds", "dns", "docx", "ean", "emi", "env", "epub",
    "exif", "exr", "flac", "gif", "gps", "gst", "gz", "h264", "hdr", "heic", "heif", "hevc", "hex",
    "hmac", "hsl", "html", "http", "iban", "icns", "ico", "ics", "id", "ini", "ip", "ipv4", "ipv6",
    "irr", "isbn", "jpeg", "jpg", "js", "json", "jwt", "lufs", "m4a", "md", "md5", "mkv", "mov",
    "mp3", "mp4", "npv", "ocr", "ogg", "opus", "otp", "pdf", "pem", "png", "pnm", "pptx", "qoi",
    "qr", "rgb", "roi", "rsa", "rtf", "sha", "sha1", "sha256", "sms", "sql", "srt", "ssh", "svg",
    "tar", "tga", "tiff", "toml", "totp", "tsv", "ulid", "upc", "url", "urls", "utf8", "uuid",
    "vat", "vcf", "vp9", "vtt", "wav", "webm", "webp", "xlsx", "xml", "xz", "yaml", "zip", "zst",
];

pub fn title(name: &str) -> String {
    name.split('-')
        .enumerate()
        .map(|(index, word)| {
            if UPPER.contains(&word) {
                word.to_ascii_uppercase()
            } else if index == 0 {
                let mut chars = word.chars();
                chars.next().map_or_else(String::new, |first| {
                    first.to_uppercase().chain(chars).collect()
                })
            } else {
                word.to_owned()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn label(name: &str) -> String {
    let text = name.replace('_', " ");
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(chars).collect()
    })
}

fn icon(category: &str, large: bool) -> String {
    format!(
        "<span class=\"icon c-{category}{}\" aria-hidden=\"true\"><svg viewBox=\"0 0 24 24\"><use href=\"/icons.svg#{category}\"/></svg></span>",
        if large { " lg" } else { "" }
    )
}

const SEARCH_ICON: &str = "<svg viewBox=\"0 0 24 24\" aria-hidden=\"true\"><circle cx=\"11\" cy=\"11\" r=\"7\"/><path d=\"m20 20-3.5-3.5\"/></svg>";
const LOGO: &str = "<svg viewBox=\"0 0 24 24\" fill=\"none\" aria-hidden=\"true\"><circle cx=\"12\" cy=\"12\" r=\"10\" stroke=\"currentColor\" stroke-width=\"1.6\"/><circle cx=\"12\" cy=\"2.9\" r=\"1.9\" fill=\"currentColor\"/><circle cx=\"20.6\" cy=\"9.2\" r=\"1.9\" fill=\"currentColor\"/><circle cx=\"17.3\" cy=\"19.4\" r=\"1.9\" fill=\"currentColor\"/><circle cx=\"6.7\" cy=\"19.4\" r=\"1.9\" fill=\"currentColor\"/><circle cx=\"3.4\" cy=\"9.2\" r=\"1.9\" fill=\"currentColor\"/></svg>";
const THEME_ICONS: &str = "<svg class=\"t-system\" viewBox=\"0 0 24 24\"><rect x=\"3\" y=\"4\" width=\"18\" height=\"12\" rx=\"2\"/><path d=\"M8 20h8M12 16v4\"/></svg><svg class=\"t-light\" viewBox=\"0 0 24 24\"><circle cx=\"12\" cy=\"12\" r=\"4\"/><path d=\"M12 2v2M12 20v2M4.9 4.9l1.4 1.4M17.7 17.7l1.4 1.4M2 12h2M20 12h2M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4\"/></svg><svg class=\"t-dark\" viewBox=\"0 0 24 24\"><path d=\"M20 14.5A8 8 0 0 1 9.5 4a8 8 0 1 0 10.5 10.5z\"/></svg>";

pub struct Frame<'a> {
    pub theme: Theme,
    pub title: &'a str,
    pub query: &'a str,
    pub api: bool,
}

pub fn layout(frame: &Frame<'_>, main: &str) -> String {
    let page_title = if frame.title.is_empty() {
        "Kimoyo".to_owned()
    } else {
        format!("{} \u{b7} Kimoyo", esc(frame.title))
    };
    format!(
        "<!doctype html>\n<html lang=\"en\"{theme}>\n<head>\n<meta charset=\"utf-8\">\n\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
         <title>{page_title}</title>\n<meta name=\"color-scheme\" content=\"light dark\">\n\
         <link rel=\"icon\" href=\"/icon.svg\" type=\"image/svg+xml\">\n\
         <link rel=\"stylesheet\" href=\"/app.css\">\n<script src=\"/app.js\" defer></script>\n</head>\n<body>\n\
         <header class=\"top\"><div class=\"wrap bar\">\
         <a class=\"brand\" href=\"/\" aria-label=\"Kimoyo home\">{LOGO}kimoyo</a>\
         <form class=\"search\" action=\"/\" role=\"search\">{SEARCH_ICON}\
         <input id=\"q\" name=\"q\" type=\"search\" value=\"{query}\" placeholder=\"Search tools\" autocomplete=\"off\" spellcheck=\"false\" aria-label=\"Search tools\"><kbd>/</kbd></form>\
         <nav class=\"links\"><a href=\"/api\"{api}>API</a>\
         <button class=\"theme\" type=\"button\" data-theme-toggle aria-label=\"Switch theme\" title=\"Switch theme\">{THEME_ICONS}</button></nav>\
         </div></header>\n<main id=\"app\" class=\"wrap\">{main}</main>\n\
         <footer class=\"wrap foot\"><span>Runs on this computer. Files never leave it.</span><span>v{version}</span></footer>\n\
         </body>\n</html>\n",
        theme = frame.theme.attribute(),
        query = esc(frame.query),
        api = if frame.api {
            " aria-current=\"page\""
        } else {
            ""
        },
        version = env!("CARGO_PKG_VERSION"),
    )
}

fn card(name: &str, category: &str, summary: &str) -> String {
    format!(
        "<a class=\"card\" href=\"/{}\">{}<strong>{}</strong><p>{}</p></a>",
        esc(name),
        icon(category, false),
        esc(&title(name)),
        esc(summary)
    )
}

pub fn home(category: Option<Category>) -> String {
    let tools: Vec<_> = registry::tools()
        .iter()
        .filter(|tool| tool.for_agents())
        .collect();
    let mut html = format!(
        "<section class=\"hero\"><h1>Every tool you need, on your computer</h1>\
         <p>{} tools for images, PDFs, audio, video, data and text. Nothing is uploaded anywhere.</p></section>\
         <nav class=\"chips\" aria-label=\"Categories\"><a class=\"chip\" href=\"/\"{}>All <span>{}</span></a>",
        tools.len(),
        if category.is_none() {
            " aria-current=\"page\""
        } else {
            ""
        },
        tools.len()
    );
    for each in Category::ALL {
        let count = tools.iter().filter(|tool| tool.category == each).count();
        if count == 0 {
            continue;
        }
        html.push_str(&format!(
            "<a class=\"chip\" href=\"/?category={}\"{}>{} <span>{count}</span></a>",
            each.slug(),
            if category == Some(each) {
                " aria-current=\"page\""
            } else {
                ""
            },
            esc(each.label())
        ));
    }
    html.push_str("</nav>");
    for each in Category::ALL {
        if category.is_some_and(|wanted| wanted != each) {
            continue;
        }
        let cards: String = tools
            .iter()
            .filter(|tool| tool.category == each)
            .map(|tool| card(tool.name, each.slug(), tool.summary))
            .collect();
        if cards.is_empty() {
            continue;
        }
        html.push_str(&format!(
            "<section class=\"group\"><h2>{}</h2><div class=\"grid\">{cards}</div></section>",
            esc(each.label())
        ));
    }
    html
}

pub fn results(query: &str) -> String {
    let search = registry::search(query, None);
    let cards: String = search
        .hits
        .iter()
        .filter(|hit| hit.tool.for_agents())
        .take(60)
        .map(|hit| card(hit.name, hit.tool.category.slug(), hit.summary))
        .collect();
    let mut html = format!(
        "<section class=\"hero small\"><h1>Results for \u{201c}{}\u{201d}</h1></section>",
        esc(query)
    );
    if search.nearest && !cards.is_empty() {
        html.push_str("<p class=\"note\">No tool matched every word. These are the closest.</p>");
    }
    if cards.is_empty() {
        html.push_str("<p class=\"empty\">No tools matched. Try fewer or different words.</p>");
    } else {
        html.push_str(&format!("<div class=\"grid\">{cards}</div>"));
    }
    html
}

pub fn not_found() -> String {
    "<section class=\"hero\"><h1>No such tool</h1><p><a href=\"/\">See every tool</a></p></section>"
        .to_owned()
}

fn is_file(param: &Param) -> bool {
    matches!(param.kind, Kind::File | Kind::Files { .. })
}

fn picker(param: &Param, primary: bool) -> String {
    let multiple = matches!(param.kind, Kind::Files { .. });
    let noun = if multiple { "files" } else { "file" };
    let (button, hint) = if primary {
        (
            format!(
                "<button type=\"button\" class=\"btn cta xl\" data-pick>Select {noun}</button>"
            ),
            format!("<small>or drop or paste {noun} here</small>"),
        )
    } else {
        (
            format!("<button type=\"button\" class=\"btn\" data-pick>Choose {noun}</button>"),
            String::new(),
        )
    };
    format!(
        "<div class=\"picker{}\" data-field data-name=\"{}\" data-kind=\"{}\">\
         <input type=\"file\" hidden{}><div class=\"drop{}\"><div class=\"empty-state\">{button}{hint}</div>\
         <ul class=\"files\"></ul><button type=\"button\" class=\"btn ghost add\" data-pick>{}</button></div></div>",
        if primary { " primary" } else { "" },
        param.name,
        if multiple { "files" } else { "file" },
        if multiple { " multiple" } else { "" },
        if primary { "" } else { " mini" },
        if multiple { "+ Add more" } else { "Replace" },
    )
}

fn field(param: &Param, main: bool) -> String {
    let id = format!("f-{}", param.name);
    let name = param.name;
    let default = param.default.unwrap_or_default();
    let wrap = |control: String| {
        format!(
            "<div class=\"field\"><label for=\"{id}\">{}</label>{control}<small>{}</small></div>",
            esc(&label(name)),
            esc(param.help)
        )
    };
    let data = |kind: &str| {
        format!(
            "data-field data-name=\"{name}\" data-kind=\"{kind}\" data-default=\"{}\"",
            esc(default)
        )
    };
    match param.kind {
        Kind::Bool => format!(
            "<label class=\"field toggle\" for=\"{id}\"><span><span class=\"label\">{}</span><small>{}</small></span>\
             <input type=\"checkbox\" class=\"switch\" id=\"{id}\" {}{}></label>",
            esc(&label(name)),
            esc(param.help),
            data("bool"),
            if default == "true" { " checked" } else { "" }
        ),
        Kind::Int { min, max } => wrap(format!(
            "<input type=\"number\" id=\"{id}\" step=\"1\" inputmode=\"numeric\" min=\"{min}\" max=\"{max}\" value=\"{}\" {}>",
            esc(default),
            data("int")
        )),
        Kind::Float { min, max } => wrap(format!(
            "<input type=\"number\" id=\"{id}\" step=\"any\" inputmode=\"decimal\" min=\"{min}\" max=\"{max}\" value=\"{}\" {}>",
            esc(default),
            data("float")
        )),
        Kind::Choice(options) => {
            let initial = param
                .default
                .or_else(|| param.required.then(|| options.first().copied()).flatten());
            let segmented = options.len() <= 5
                && initial.is_some()
                && options.iter().all(|option| option.len() <= 14);
            if segmented {
                let mut radios = String::new();
                for option in options {
                    radios.push_str(&format!(
                        "<label><input type=\"radio\" name=\"{name}\" value=\"{}\"{}><span>{}</span></label>",
                        esc(option),
                        if Some(*option) == initial {
                            " checked"
                        } else {
                            ""
                        },
                        esc(option)
                    ));
                }
                format!(
                    "<div class=\"field\"><span class=\"label\" id=\"{id}\">{}</span>\
                     <div class=\"seg\" role=\"radiogroup\" aria-labelledby=\"{id}\" {}>{radios}</div><small>{}</small></div>",
                    esc(&label(name)),
                    data("choice"),
                    esc(param.help)
                )
            } else {
                let mut select = format!("<select id=\"{id}\" {}>", data("choice"));
                if initial.is_none() {
                    select.push_str("<option value=\"\">Default</option>");
                }
                for option in options {
                    select.push_str(&format!(
                        "<option{}>{}</option>",
                        if Some(*option) == initial {
                            " selected"
                        } else {
                            ""
                        },
                        esc(option)
                    ));
                }
                select.push_str("</select>");
                wrap(select)
            }
        }
        Kind::File | Kind::Files { .. } => format!(
            "<div class=\"field\"><span class=\"label\">{}</span>{}<small>{}</small></div>",
            esc(&label(name)),
            picker(param, false),
            esc(param.help)
        ),
        Kind::List { .. } => wrap(format!(
            "<textarea id=\"{id}\" rows=\"4\" placeholder=\"One per line\" spellcheck=\"false\" {}></textarea>",
            data("list")
        )),
        Kind::Json => wrap(format!(
            "<textarea id=\"{id}\" rows=\"6\" placeholder=\"{{ }}\" spellcheck=\"false\" {}></textarea>",
            data("json")
        )),
        Kind::Text { max, .. } if max > spec::SHORT_MAX => wrap(format!(
            "<textarea id=\"{id}\" rows=\"6\" spellcheck=\"false\"{} {}>{}</textarea>",
            if main {
                " class=\"main\" data-main"
            } else {
                ""
            },
            data("text"),
            esc(default)
        )),
        Kind::Text { .. } => wrap(format!(
            "<input type=\"text\" id=\"{id}\" value=\"{}\" spellcheck=\"false\" {}>",
            esc(default),
            data("text")
        )),
        Kind::Dir => wrap(format!(
            "<input type=\"text\" id=\"{id}\" placeholder=\"Folder path\" spellcheck=\"false\" {}>",
            data("text")
        )),
        Kind::Out => String::new(),
    }
}

pub fn tool(found: &Found) -> String {
    let name = found.alias.map_or(found.tool.name, |alias| alias.name);
    let summary = found
        .alias
        .map_or(found.tool.summary, |alias| alias.summary);
    let preset = found.preset_values();
    let params: Vec<&Param> = found
        .tool
        .params
        .iter()
        .filter(|param| {
            !matches!(param.kind, Kind::Out)
                && param.name != "overwrite"
                && !preset.contains_key(param.name)
        })
        .collect();
    let primary = params
        .iter()
        .copied()
        .find(|param| is_file(param) && param.required);
    let rest: Vec<&Param> = params
        .iter()
        .copied()
        .filter(|param| primary.is_none_or(|primary| primary.name != param.name))
        .collect();
    let nothing_required = !rest.iter().any(|param| param.required);
    let shown: Vec<bool> = rest
        .iter()
        .enumerate()
        .map(|(index, param)| param.required || param.positional || (nothing_required && index < 2))
        .collect();
    let main_text = rest
        .iter()
        .zip(&shown)
        .find(|(param, shown)| {
            **shown && matches!(param.kind, Kind::Text { max, .. } if max > spec::SHORT_MAX)
        })
        .map(|(param, _)| param.name);
    let render = |want: bool| -> String {
        rest.iter()
            .zip(&shown)
            .filter(|(_, shown)| **shown == want)
            .map(|(param, _)| field(param, Some(param.name) == main_text))
            .collect()
    };
    let visible = render(true);
    let hidden = render(false);
    let hidden_count = shown.iter().filter(|shown| !**shown).count();
    let mut panel = String::new();
    if !visible.is_empty() {
        panel.push_str(&format!("<div class=\"fields\">{visible}</div>"));
    }
    if hidden_count > 0 {
        panel.push_str(&format!(
            "<details class=\"more{}\"><summary>More options ({hidden_count})</summary><div class=\"fields\">{hidden}</div></details>",
            if visible.is_empty() { " solo" } else { "" }
        ));
    }
    let panel = if panel.is_empty() {
        String::new()
    } else {
        format!("<div class=\"panel\">{panel}</div>")
    };
    format!(
        "<div class=\"tool\"><a class=\"back\" href=\"/\">\u{2190} All tools</a>\
         <header class=\"tool-head\">{icon}<h1>{title}</h1><p>{summary}</p></header>\
         <form class=\"run\" data-tool=\"{name}\" novalidate>{picker}\
         <div class=\"options\"{hide}>{panel}<div class=\"actions\"><button type=\"submit\" class=\"btn cta xl\">{title}</button></div>\
         <p class=\"error\" role=\"alert\"></p></div></form>\
         <div class=\"result\" aria-live=\"polite\"></div>\
         <template id=\"file-row\"><li><span class=\"ext\"></span><button type=\"button\" class=\"name\" disabled></button>\
         <span class=\"size\"></span><button type=\"button\" class=\"x\" aria-label=\"Remove\">\u{d7}</button><span class=\"progress\"></span></li></template></div>",
        icon = icon(found.tool.category.slug(), true),
        title = esc(&title(name)),
        summary = esc(summary),
        name = esc(name),
        picker = primary.map(|param| picker(param, true)).unwrap_or_default(),
        hide = if primary.is_some() { " hidden" } else { "" },
    )
}

const NATIVE_IMAGES: &[&str] = &[
    "image/png",
    "image/jpeg",
    "image/gif",
    "image/webp",
    "image/avif",
    "image/bmp",
    "image/svg+xml",
    "image/x-icon",
    "image/vnd.microsoft.icon",
];

const TEXT_EXTENSIONS: &[&str] = &[
    "txt", "md", "markdown", "csv", "tsv", "json", "jsonl", "ndjson", "yaml", "yml", "toml", "xml",
    "html", "htm", "css", "js", "mjs", "ts", "srt", "vtt", "ini", "env", "log", "sql", "sh", "py",
    "rs", "go", "rb", "java", "c", "h", "cpp", "ics", "vcf", "tex", "rtf", "diff", "patch", "pem",
    "pub", "key", "crt", "csr", "asc",
];

pub fn view_kind(path: &Path) -> Option<&'static str> {
    let mime = mime_guess::from_path(path).first_or_octet_stream();
    let essence = mime.essence_str();
    let extension = path
        .extension()
        .map(|ext| ext.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    if essence == "application/pdf" {
        Some("pdf")
    } else if NATIVE_IMAGES.contains(&essence) {
        Some("image")
    } else if crate::tools::preview::previewable(path) {
        Some("rendered")
    } else if mime.type_() == "video" {
        Some("video")
    } else if mime.type_() == "audio" {
        Some("audio")
    } else if mime.type_() == "text" || TEXT_EXTENSIONS.contains(&extension.as_str()) {
        Some("text")
    } else {
        None
    }
}

fn text_of(value: &Value, key: &str) -> String {
    value
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

fn extension_badge(name: &str) -> String {
    Path::new(name)
        .extension()
        .map(|ext| ext.to_string_lossy().chars().take(5).collect())
        .unwrap_or_else(|| "file".to_owned())
}

fn player(kind: &str, url: &str) -> String {
    if kind == "video" {
        format!(
            "<video src=\"{}\" controls preload=\"metadata\" playsinline></video>",
            esc(url)
        )
    } else {
        format!(
            "<audio src=\"{}\" controls preload=\"metadata\"></audio>",
            esc(url)
        )
    }
}

fn stage(file: &Value) -> String {
    let kind = text_of(file, "view");
    let url = text_of(file, "url");
    let preview = text_of(file, "preview");
    match kind.as_str() {
        "video" | "audio" => format!("<div class=\"stage {kind}\">{}</div>", player(&kind, &url)),
        "image" | "pdf" | "rendered" if !preview.is_empty() => format!(
            "<button type=\"button\" class=\"stage\" data-view=\"{}\" aria-label=\"Open {}\"><img src=\"{}\" alt=\"\"></button>",
            esc(&text_of(file, "viewer")),
            esc(&text_of(file, "name")),
            esc(if kind == "image" { &url } else { &preview })
        ),
        _ => String::new(),
    }
}

fn duration(ms: f64) -> String {
    if ms < 10.0 {
        format!("{ms:.1} ms")
    } else if ms < 1000.0 {
        format!("{ms:.0} ms")
    } else {
        format!("{:.2} s", ms / 1000.0)
    }
}

pub fn result(text: &str, data: &Value, files: &[Value]) -> String {
    let heading = match files.len() {
        0 => "Done".to_owned(),
        1 => "Your file is ready".to_owned(),
        count => format!("Your {count} files are ready"),
    };
    let elapsed = data
        .get("elapsed_ms")
        .and_then(Value::as_f64)
        .map(|ms| format!("<span>Finished in {}</span>", duration(ms)))
        .unwrap_or_default();
    let mut html = format!(
        "<div class=\"ready\"><span class=\"tick\"><svg viewBox=\"0 0 24 24\"><path d=\"m5 12.5 4.5 4.5L19 7.5\"/></svg></span>\
         <strong>{heading}</strong>{elapsed}</div>"
    );
    if let [only] = files {
        html.push_str(&stage(only));
    }
    if files.is_empty() {
        html.push_str(&format!(
            "<div class=\"text-out\"><pre>{}</pre><button type=\"button\" class=\"btn\" data-copy>Copy</button></div>",
            esc(text)
        ));
    } else {
        html.push_str("<div class=\"outs\">");
        for file in files {
            let name = text_of(file, "name");
            let viewer = text_of(file, "viewer");
            let preview = text_of(file, "preview");
            let thumb = if preview.is_empty() {
                esc(&extension_badge(&name))
            } else {
                format!("<img src=\"{}\" alt=\"\" loading=\"lazy\">", esc(&preview))
            };
            let (thumb, button) = if viewer.is_empty() {
                (format!("<div class=\"thumb\">{thumb}</div>"), String::new())
            } else {
                (
                    format!(
                        "<button type=\"button\" class=\"thumb\" data-view=\"{}\" aria-label=\"Preview {}\">{thumb}</button>",
                        esc(&viewer),
                        esc(&name)
                    ),
                    format!(
                        "<button type=\"button\" class=\"btn ghost\" data-view=\"{}\">Preview</button>",
                        esc(&viewer)
                    ),
                )
            };
            html.push_str(&format!(
                "<div class=\"out\">{thumb}<div class=\"meta\"><strong title=\"{}\">{}</strong><small>{}</small></div>{button}\
                 <a class=\"btn cta\" href=\"{}?download=1\" download=\"{}\">Download</a></div>",
                esc(&text_of(file, "path")),
                esc(&name),
                human_bytes(file.get("bytes").and_then(Value::as_u64).unwrap_or_default()),
                esc(&text_of(file, "url")),
                esc(&name)
            ));
        }
        html.push_str("</div>");
    }
    html.push_str(&format!(
        "<div class=\"again\"><button type=\"button\" class=\"btn\" data-edit>Change options</button>\
         <a class=\"btn ghost\" href=\"\" data-restart>Start over</a></div>\
         <details class=\"raw\"><summary>Raw result</summary><pre>{}</pre></details>",
        esc(&serde_json::to_string_pretty(data).unwrap_or_default())
    ));
    html
}

pub fn viewer(file: &Value, text: Option<&str>) -> String {
    let kind = text_of(file, "view");
    let name = text_of(file, "name");
    let url = text_of(file, "url");
    let body = match kind.as_str() {
        "pdf" => format!(
            "<iframe src=\"{}\" title=\"{}\"></iframe>",
            esc(&url),
            esc(&name)
        ),
        "image" => format!("<img src=\"{}\" alt=\"{}\">", esc(&url), esc(&name)),
        "rendered" => format!(
            "<img src=\"{}\" alt=\"{}\">",
            esc(&text_of(file, "preview")),
            esc(&name)
        ),
        "video" | "audio" => player(&kind, &url),
        "text" => format!(
            "<pre class=\"viewer-text\">{}</pre>",
            esc(text.unwrap_or_default())
        ),
        _ => "<p class=\"empty\">There is no preview for this kind of file.</p>".to_owned(),
    };
    format!(
        "<div class=\"viewer-bar\"><div class=\"meta\"><strong>{}</strong><small>{}</small></div>\
         <a class=\"btn cta\" href=\"{}?download=1\" download=\"{}\">Download</a>\
         <button type=\"button\" class=\"btn ghost close\" aria-label=\"Close\" data-close>\u{d7}</button></div>\
         <div class=\"viewer-body {kind}\">{body}</div>",
        esc(&name),
        human_bytes(
            file.get("bytes")
                .and_then(Value::as_u64)
                .unwrap_or_default()
        ),
        esc(&url),
        esc(&name)
    )
}

pub fn api(base: &str) -> String {
    let endpoint = |verb: &str, route: &str, text: &str| {
        format!(
            "<div class=\"endpoint\"><code class=\"route\"><span class=\"verb\">{verb}</span>{}</code><p>{}</p></div>",
            esc(route),
            esc(text)
        )
    };
    let example = format!(
        "curl {base}/api/search?q=resize+image\n\n\
         curl -X POST {base}/api/tools/kebab-case \\\n  -H 'X-Kimoyo: 1' -d '{{\"text\": \"Hello Big World\"}}'\n\n\
         curl -X POST {base}/api/tools/image-resize \\\n  -H 'X-Kimoyo: 1' -d '{{\"input\": \"photo.jpg\", \"width\": 800}}'"
    );
    [
        "<div class=\"doc\"><h1>API</h1><p>Every tool in this app is also a JSON endpoint on this computer. \
         Requests that change anything need the X-Kimoyo header, so other websites cannot call them.</p>"
            .to_owned(),
        endpoint("GET", "/api/tools", "Every tool with its category and summary."),
        endpoint("GET", "/api/search?q=compress pdf", "Find tools by keywords."),
        endpoint(
            "GET",
            "/api/tools/{name}",
            "One tool: its parameters, JSON Schema and examples.",
        ),
        endpoint(
            "POST",
            "/api/tools/{name}",
            "Run a tool. The body is a JSON object of arguments. Files are local paths.",
        ),
        endpoint(
            "POST",
            "/api/upload?name={file}",
            "Send raw file bytes; the reply has a path to pass to a tool.",
        ),
        endpoint(
            "GET",
            "/files/{id}",
            "Download a file a tool wrote. Add ?download=1 to save it.",
        ),
        format!("<h2>Examples</h2><pre>{}</pre></div>", esc(&example)),
    ]
    .concat()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles_read_like_names() {
        assert_eq!(title("qr-generator"), "QR generator");
        assert_eq!(title("jpg-to-png"), "JPG to PNG");
        assert_eq!(title("image-resize"), "Image resize");
    }

    #[test]
    fn escapes_markup() {
        assert_eq!(
            esc("<a href=\"x\">&'"),
            "&lt;a href=&quot;x&quot;&gt;&amp;&#39;"
        );
    }

    #[test]
    fn themes_come_from_the_cookie() {
        assert_eq!(
            Theme::from_cookie(Some("a=b; kimoyo-theme=dark")),
            Theme::Dark
        );
        assert_eq!(Theme::from_cookie(Some("kimoyo-theme=light")), Theme::Light);
        assert_eq!(Theme::from_cookie(None), Theme::System);
    }

    #[test]
    fn every_tool_page_renders_with_its_main_fields() {
        for tool in registry::tools().iter().filter(|tool| tool.for_agents()) {
            let html = super::tool(&Found { tool, alias: None });
            assert!(html.contains("type=\"submit\""), "{}", tool.name);
        }
        let qr = registry::find("qr-generator").unwrap();
        let html = super::tool(&qr);
        let open = html.find("<details").unwrap_or(html.len());
        assert!(html[..open].contains("data-name=\"text\""), "{html}");
    }
}
