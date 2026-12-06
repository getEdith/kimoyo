use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use regex::{Captures, Regex};
use serde_json::json;

use super::{invalid, unsupported};
use crate::output::{self, Output};
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, dir, file, files, flag, out, short, text};
use crate::{aliases, examples, params};

const ASSET_MAX: u64 = 64 * 1024 * 1024;
const IMPORT_DEPTH: usize = 8;

pub fn tool() -> Tool {
    Tool::new(
        "html-bundle",
        Category::Developer,
        "Combine HTML, CSS and JavaScript (inline text or files) into one self-contained HTML file that opens in any browser: linked stylesheets, scripts, images, fonts and CSS url() assets are inlined as data URIs, with optional minifying",
        params![
            text("html", "HTML page or body fragment; a fragment is wrapped in a full page").no_file().len(1, 16 * 1024 * 1024).optional(),
            file("html_file", "HTML file to bundle; relative asset paths resolve from its folder").optional(),
            text("css", "CSS to add in a <style> tag").no_file().len(1, 16 * 1024 * 1024).optional(),
            files("css_files", "CSS files to add, in order; their url() assets resolve from each file's folder").len(1, 100).optional(),
            text("js", "JavaScript to add in a <script> tag at the end of the body").no_file().len(1, 16 * 1024 * 1024).optional(),
            files("js_files", "JavaScript files to add, in order").len(1, 100).optional(),
            dir("base_dir", "Folder that relative asset paths resolve from; defaults to the HTML file's folder, or the current folder").optional(),
            short("title", "Page title, used when wrapping a fragment or replacing the page's title").len(1, 300).optional(),
            flag("minify", "Minify the HTML, CSS and JavaScript"),
            out("Output HTML file"),
        ],
        run,
    )
    .writes()
    .examples(examples![
        example("HTML, CSS and JS into one page", r##"{"html":"<h1>Hello</h1><button id=\"go\">Go</button>","css":"h1 { color: teal; }","js":"document.getElementById('go').onclick = () => alert('hi');","title":"Playground","output":"{out}/playground.html"}"##).expect("styles: 1"),
        example("Inline local images", r##"{"html":"<img src=\"photo.png\" alt=\"Photo\">","base_dir":"{dir}","output":"{out}/photo.html"}"##).expect("assets: 1"),
        example("Minify a page", r##"{"html_file":"{html}","minify":true,"output":"{out}/page.min.html"}"##).expect("minified: true"),
    ])
    .aliases(aliases![
        alias("html-playground", "Build a single HTML page from HTML, CSS and JavaScript"),
        alias("css-playground", "Try CSS on HTML and save it as one page"),
        alias("html-inliner", "Inline CSS, scripts and images into one HTML file"),
        alias("single-file-html", "Make a self-contained HTML file"),
    ])
}

#[derive(Default)]
struct Stats {
    assets: usize,
    styles: usize,
    scripts: usize,
    warnings: Vec<String>,
}

struct Patterns {
    attr: Regex,
    link: Regex,
    script: Regex,
    media: Regex,
    style_block: Regex,
    style_attr: Regex,
    css_url: Regex,
    css_import: Regex,
    protected: Regex,
    comment: Regex,
    space: Regex,
    title: Regex,
}

impl Patterns {
    fn new() -> Result<Self> {
        Ok(Self {
            attr: Regex::new(
                r#"(?s)([A-Za-z_:][-A-Za-z0-9_:.]*)\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s"'=<>`]+))"#,
            )?,
            link: Regex::new(r"(?is)<link\b[^>]*>")?,
            script: Regex::new(r"(?is)<script\b([^>]*)>\s*</script\s*>")?,
            media: Regex::new(r"(?is)<(?:img|source|audio|video|track|embed|input|link)\b[^>]*>")?,
            style_block: Regex::new(r"(?is)(<style\b[^>]*>)(.*?)(</style\s*>)")?,
            style_attr: Regex::new(r#"(?is)(\sstyle\s*=\s*)(?:"([^"]*)"|'([^']*)')"#)?,
            css_url: Regex::new(r#"(?i)url\(\s*(?:"([^"]*)"|'([^']*)'|([^)"'\s]*))\s*\)"#)?,
            css_import: Regex::new(
                r#"(?i)@import\s+(?:url\(\s*)?["']?([^"')\s;]+)["']?\s*\)?\s*([^;]*);"#,
            )?,
            protected: Regex::new(
                r"(?is)<pre\b.*?</pre\s*>|<textarea\b.*?</textarea\s*>|<script\b.*?</script\s*>|<style\b.*?</style\s*>",
            )?,
            comment: Regex::new(r"(?s)<!--.*?-->")?,
            space: Regex::new(r"\s+")?,
            title: Regex::new(r"(?is)<title\b[^>]*>.*?</title\s*>")?,
        })
    }

    fn attrs(&self, tag: &str) -> Vec<(String, String, std::ops::Range<usize>)> {
        self.attr
            .captures_iter(tag)
            .filter_map(|caps| {
                let name = caps.get(1)?.as_str().to_ascii_lowercase();
                let value = caps
                    .get(2)
                    .or_else(|| caps.get(3))
                    .or_else(|| caps.get(4))?;
                Some((name, value.as_str().to_owned(), value.range()))
            })
            .collect()
    }

    fn attr_value(&self, tag: &str, name: &str) -> Option<String> {
        self.attrs(tag)
            .into_iter()
            .find(|(key, _, _)| key == name)
            .map(|(_, value, _)| value)
    }
}

fn local_path(base: &Path, reference: &str) -> Option<PathBuf> {
    let reference = reference.trim();
    let lower = reference.to_ascii_lowercase();
    if reference.is_empty()
        || reference.starts_with('#')
        || reference.starts_with("//")
        || lower.contains("://")
        || ["data:", "mailto:", "javascript:", "tel:", "about:", "blob:"]
            .iter()
            .any(|scheme| lower.starts_with(scheme))
    {
        return None;
    }
    let absolute = std::path::absolute(base).ok()?;
    let base_url = url::Url::from_directory_path(&absolute).ok()?;
    let joined = base_url.join(reference).ok()?;
    joined.to_file_path().ok()
}

fn read_asset(path: &Path, reference: &str, stats: &mut Stats) -> Option<Vec<u8>> {
    match fs::metadata(path) {
        Ok(meta) if meta.is_file() && meta.len() <= ASSET_MAX => match fs::read(path) {
            Ok(bytes) => Some(bytes),
            Err(error) => {
                stats
                    .warnings
                    .push(format!("cannot read {reference}: {error}"));
                None
            }
        },
        Ok(meta) if meta.is_file() => {
            stats.warnings.push(format!(
                "{reference} is larger than {} MB and was left linked",
                ASSET_MAX / 1024 / 1024
            ));
            None
        }
        _ => {
            stats.warnings.push(format!("not found: {reference}"));
            None
        }
    }
}

fn data_uri(path: &Path, bytes: &[u8]) -> String {
    let mime = mime_guess::from_path(path).first_or_octet_stream();
    format!(
        "data:{};base64,{}",
        mime.essence_str(),
        STANDARD.encode(bytes)
    )
}

fn inline_css(
    patterns: &Patterns,
    css: &str,
    base: &Path,
    depth: usize,
    stats: &mut Stats,
) -> String {
    let imported = patterns
        .css_import
        .replace_all(css, |caps: &Captures<'_>| {
            let whole = caps.get(0).map_or("", |m| m.as_str()).to_owned();
            let reference = caps.get(1).map_or("", |m| m.as_str());
            let media = caps.get(2).map_or("", |m| m.as_str()).trim();
            let Some(path) = local_path(base, reference) else {
                return whole;
            };
            if depth >= IMPORT_DEPTH {
                stats
                    .warnings
                    .push(format!("@import {reference} is nested too deeply"));
                return whole;
            }
            let Some(bytes) = read_asset(&path, reference, stats) else {
                return whole;
            };
            let folder = path.parent().map(Path::to_path_buf).unwrap_or_default();
            let text = String::from_utf8_lossy(&bytes).into_owned();
            let inner = inline_css(patterns, &text, &folder, depth + 1, stats);
            stats.assets += 1;
            if media.is_empty() {
                inner
            } else {
                format!("@media {media} {{\n{inner}\n}}")
            }
        })
        .into_owned();
    patterns
        .css_url
        .replace_all(&imported, |caps: &Captures<'_>| {
            let whole = caps.get(0).map_or("", |m| m.as_str()).to_owned();
            let reference = caps
                .get(1)
                .or_else(|| caps.get(2))
                .or_else(|| caps.get(3))
                .map_or("", |m| m.as_str());
            let Some(path) = local_path(base, reference) else {
                return whole;
            };
            let Some(bytes) = read_asset(&path, reference, stats) else {
                return whole;
            };
            stats.assets += 1;
            format!("url(\"{}\")", data_uri(&path, &bytes))
        })
        .into_owned()
}

fn safe_in_tag(content: &str, tag: &str) -> String {
    let lower = content.to_ascii_lowercase();
    let needle = format!("</{tag}");
    if !lower.contains(&needle) {
        return content.to_owned();
    }
    let mut out = String::with_capacity(content.len() + 8);
    let mut rest = content;
    while let Some(index) = rest.to_ascii_lowercase().find(&needle) {
        out.push_str(&rest[..index]);
        out.push_str("<\\/");
        rest = &rest[index + 2..];
    }
    out.push_str(rest);
    out
}

fn without_attrs(patterns: &Patterns, tag_attrs: &str, drop_names: &[&str]) -> String {
    let mut kept = String::new();
    for caps in patterns.attr.captures_iter(tag_attrs) {
        let name = caps.get(1).map_or("", |m| m.as_str());
        if drop_names.contains(&name.to_ascii_lowercase().as_str()) {
            continue;
        }
        kept.push(' ');
        kept.push_str(caps.get(0).map_or("", |m| m.as_str()));
    }
    for word in tag_attrs.split_whitespace() {
        if !word.contains('=')
            && word.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
            && !drop_names.contains(&word.to_ascii_lowercase().as_str())
            && !kept.contains(word)
        {
            kept.push(' ');
            kept.push_str(word);
        }
    }
    kept
}

fn inline_styles(patterns: &Patterns, html: &str, base: &Path, stats: &mut Stats) -> String {
    let blocks = patterns
        .style_block
        .replace_all(html, |caps: &Captures<'_>| {
            let open = caps.get(1).map_or("", |m| m.as_str());
            let body = caps.get(2).map_or("", |m| m.as_str());
            let close = caps.get(3).map_or("", |m| m.as_str());
            format!(
                "{open}{}{close}",
                inline_css(patterns, body, base, 0, stats)
            )
        })
        .into_owned();
    patterns
        .style_attr
        .replace_all(&blocks, |caps: &Captures<'_>| {
            let prefix = caps.get(1).map_or("", |m| m.as_str());
            let (value, quote) = match (caps.get(2), caps.get(3)) {
                (Some(value), _) => (value.as_str(), '"'),
                (None, Some(value)) => (value.as_str(), '\''),
                (None, None) => ("", '"'),
            };
            let decoded = value.replace("&quot;", "\"");
            let inlined = inline_css(patterns, &decoded, base, 0, stats);
            let encoded = if quote == '"' {
                inlined.replace('"', "&quot;")
            } else {
                inlined
            };
            format!("{prefix}{quote}{encoded}{quote}")
        })
        .into_owned()
}

fn inline_links(patterns: &Patterns, html: &str, base: &Path, stats: &mut Stats) -> String {
    patterns
        .link
        .replace_all(html, |caps: &Captures<'_>| {
            let tag = caps.get(0).map_or("", |m| m.as_str()).to_owned();
            let rel = patterns
                .attr_value(&tag, "rel")
                .unwrap_or_default()
                .to_ascii_lowercase();
            if !rel.split_whitespace().any(|word| word == "stylesheet") {
                return tag;
            }
            let Some(reference) = patterns.attr_value(&tag, "href") else {
                return tag;
            };
            let Some(path) = local_path(base, &reference) else {
                return tag;
            };
            let Some(bytes) = read_asset(&path, &reference, stats) else {
                return tag;
            };
            let folder = path.parent().map(Path::to_path_buf).unwrap_or_default();
            let css = inline_css(
                patterns,
                &String::from_utf8_lossy(&bytes),
                &folder,
                0,
                stats,
            );
            stats.assets += 1;
            let media = patterns
                .attr_value(&tag, "media")
                .map(|media| format!(" media=\"{}\"", media.replace('"', "&quot;")))
                .unwrap_or_default();
            format!("<style{media}>\n{}\n</style>", safe_in_tag(&css, "style"))
        })
        .into_owned()
}

fn inline_scripts(patterns: &Patterns, html: &str, base: &Path, stats: &mut Stats) -> String {
    patterns
        .script
        .replace_all(html, |caps: &Captures<'_>| {
            let whole = caps.get(0).map_or("", |m| m.as_str()).to_owned();
            let attrs = caps.get(1).map_or("", |m| m.as_str());
            let Some(reference) = patterns.attr_value(attrs, "src") else {
                return whole;
            };
            let Some(path) = local_path(base, &reference) else {
                return whole;
            };
            let Some(bytes) = read_asset(&path, &reference, stats) else {
                return whole;
            };
            stats.assets += 1;
            let kept = without_attrs(
                patterns,
                attrs,
                &["src", "integrity", "crossorigin", "defer", "async"],
            );
            format!(
                "<script{kept}>\n{}\n</script>",
                safe_in_tag(&String::from_utf8_lossy(&bytes), "script")
            )
        })
        .into_owned()
}

fn inline_media(patterns: &Patterns, html: &str, base: &Path, stats: &mut Stats) -> String {
    patterns
        .media
        .replace_all(html, |caps: &Captures<'_>| {
            let tag = caps.get(0).map_or("", |m| m.as_str()).to_owned();
            let is_link = tag
                .get(..5)
                .is_some_and(|head| head.eq_ignore_ascii_case("<link"));
            if is_link {
                let rel = patterns
                    .attr_value(&tag, "rel")
                    .unwrap_or_default()
                    .to_ascii_lowercase();
                if !rel.contains("icon") {
                    return tag;
                }
            }
            let wanted: &[&str] = if is_link {
                &["href"]
            } else {
                &["src", "poster"]
            };
            let mut out = tag.clone();
            let mut edits: Vec<(std::ops::Range<usize>, String)> = Vec::new();
            for (name, value, range) in patterns.attrs(&tag) {
                if !wanted.contains(&name.as_str()) {
                    continue;
                }
                let Some(path) = local_path(base, &value) else {
                    continue;
                };
                let Some(bytes) = read_asset(&path, &value, stats) else {
                    continue;
                };
                stats.assets += 1;
                edits.push((range, data_uri(&path, &bytes)));
            }
            for (range, replacement) in edits.into_iter().rev() {
                out.replace_range(range, &replacement);
            }
            out
        })
        .into_owned()
}

fn is_full_page(html: &str) -> bool {
    let head: String = html
        .trim_start()
        .chars()
        .take(200)
        .collect::<String>()
        .to_ascii_lowercase();
    head.starts_with("<!doctype") || head.starts_with("<html") || head.contains("<head")
}

fn escape_text(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn insert_before(html: &mut String, closing: &str, block: &str) -> bool {
    match html.to_ascii_lowercase().rfind(closing) {
        Some(index) => {
            html.insert_str(index, block);
            true
        }
        None => false,
    }
}

fn add_head(html: &mut String, block: &str) {
    if insert_before(html, "</head", block) {
        return;
    }
    let lower = html.to_ascii_lowercase();
    let after_open = lower.find("<body").or_else(|| {
        lower
            .find("<html")
            .and_then(|start| lower[start..].find('>').map(|end| start + end + 1))
    });
    match after_open {
        Some(index) => html.insert_str(index, block),
        None => html.insert_str(0, block),
    }
}

fn add_body(html: &mut String, block: &str) {
    if !insert_before(html, "</body", block) && !insert_before(html, "</html", block) {
        html.push_str(block);
    }
}

fn minify_js(source: &str, stats: &mut Stats) -> String {
    match minifier::js::minify(source) {
        Ok(minified) => minified.to_string(),
        Err(error) => {
            stats
                .warnings
                .push(format!("left a script unminified: {error}"));
            source.to_owned()
        }
    }
}

fn minify_css(source: &str, stats: &mut Stats) -> String {
    match minifier::css::minify(source) {
        Ok(minified) => minified.to_string(),
        Err(error) => {
            stats
                .warnings
                .push(format!("left a stylesheet unminified: {error}"));
            source.to_owned()
        }
    }
}

fn script_is_js(open_tag: &str, patterns: &Patterns) -> bool {
    patterns.attr_value(open_tag, "type").is_none_or(|kind| {
        let kind = kind.trim().to_ascii_lowercase();
        kind.is_empty()
            || kind == "module"
            || kind.contains("javascript")
            || kind.contains("ecmascript")
    })
}

fn minify_protected(patterns: &Patterns, block: &str, stats: &mut Stats) -> String {
    let lower = block.to_ascii_lowercase();
    let tag = if lower.starts_with("<script") {
        "script"
    } else if lower.starts_with("<style") {
        "style"
    } else {
        return block.to_owned();
    };
    let Some(open_end) = block.find('>').map(|index| index + 1) else {
        return block.to_owned();
    };
    let Some(close_start) = lower.rfind(&format!("</{tag}")) else {
        return block.to_owned();
    };
    if close_start < open_end {
        return block.to_owned();
    }
    let open = &block[..open_end];
    let body = &block[open_end..close_start];
    let close = &block[close_start..];
    let body = if tag == "style" {
        minify_css(body, stats)
    } else if script_is_js(open, patterns) && !body.trim().is_empty() {
        minify_js(body, stats)
    } else {
        body.to_owned()
    };
    format!("{open}{}{close}", body.trim())
}

fn minify_html(patterns: &Patterns, html: &str, stats: &mut Stats) -> String {
    let collapse = |text: &str| -> String {
        let without_comments = patterns.comment.replace_all(text, |caps: &Captures<'_>| {
            let whole = caps.get(0).map_or("", |m| m.as_str());
            if whole.starts_with("<!--[if") {
                whole.to_owned()
            } else {
                String::new()
            }
        });
        patterns
            .space
            .replace_all(&without_comments, " ")
            .into_owned()
    };
    let mut out = String::with_capacity(html.len());
    let mut last = 0;
    for found in patterns.protected.find_iter(html) {
        out.push_str(&collapse(&html[last..found.start()]));
        out.push_str(&minify_protected(patterns, found.as_str(), stats));
        last = found.end();
    }
    out.push_str(&collapse(&html[last..]));
    out.trim().to_owned()
}

fn read_text(path: &Path) -> Result<String> {
    let bytes = fs::read(path).with_context(|| format!("failed to read {}", path.display()))?;
    String::from_utf8(bytes)
        .map_err(|_| unsupported(format!("{} is not UTF-8 text", path.display())))
}

fn run(args: &Args) -> Result<Output> {
    let patterns = Patterns::new()?;
    let html_file = args.opt_path("html_file");
    let source = match (args.opt_str("html"), &html_file) {
        (Some(_), Some(_)) => return Err(invalid("pass either `html` or `html_file`, not both")),
        (Some(text), None) => text.to_owned(),
        (None, Some(path)) => read_text(path)?,
        (None, None) => String::new(),
    };
    let css_files = args.paths("css_files");
    let js_files = args.paths("js_files");
    if source.trim().is_empty()
        && !args.has("css")
        && !args.has("js")
        && css_files.is_empty()
        && js_files.is_empty()
    {
        return Err(invalid(
            "pass some `html`, `html_file`, `css`, `css_files`, `js` or `js_files` to bundle",
        ));
    }
    let base = args
        .opt_path("base_dir")
        .or_else(|| {
            html_file
                .as_ref()
                .and_then(|path| path.parent().map(Path::to_path_buf))
        })
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or_else(|| PathBuf::from("."));
    let title = args.opt_str("title");
    let mut stats = Stats::default();
    let mut html = if is_full_page(&source) {
        source
    } else {
        format!(
            "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<title>{}</title>\n</head>\n<body>\n{source}\n</body>\n</html>\n",
            escape_text(title.unwrap_or("Bundle"))
        )
    };
    if let Some(title) = title {
        let tag = format!("<title>{}</title>", escape_text(title));
        if patterns.title.is_match(&html) {
            html = patterns
                .title
                .replace(&html, regex::NoExpand(&tag))
                .into_owned();
        } else {
            add_head(&mut html, &format!("{tag}\n"));
        }
    }
    html = inline_styles(&patterns, &html, &base, &mut stats);
    html = inline_links(&patterns, &html, &base, &mut stats);
    html = inline_scripts(&patterns, &html, &base, &mut stats);
    html = inline_media(&patterns, &html, &base, &mut stats);
    let mut styles = Vec::new();
    for path in &css_files {
        let folder = path.parent().map(Path::to_path_buf).unwrap_or_default();
        styles.push(inline_css(
            &patterns,
            &read_text(path)?,
            &folder,
            0,
            &mut stats,
        ));
    }
    if let Some(css) = args.opt_str("css") {
        styles.push(inline_css(&patterns, css, &base, 0, &mut stats));
    }
    if !styles.is_empty() {
        stats.styles = styles.len();
        let block = format!(
            "<style>\n{}\n</style>\n",
            safe_in_tag(&styles.join("\n"), "style")
        );
        add_head(&mut html, &block);
    }
    let mut scripts = Vec::new();
    for path in &js_files {
        scripts.push(read_text(path)?);
    }
    if let Some(js) = args.opt_str("js") {
        scripts.push(js.to_owned());
    }
    if !scripts.is_empty() {
        stats.scripts = scripts.len();
        let mut block = String::new();
        for script in &scripts {
            block.push_str("<script>\n");
            block.push_str(&safe_in_tag(script, "script"));
            block.push_str("\n</script>\n");
        }
        add_body(&mut html, &block);
    }
    let minify = args.bool("minify");
    if minify {
        html = minify_html(&patterns, &html, &mut stats);
    }
    let stem_source = html_file
        .as_deref()
        .or_else(|| css_files.first().map(PathBuf::as_path));
    let suffix = if html_file.is_some() { "bundle" } else { "" };
    let path = output::target(args, stem_source, "bundle", suffix, "html");
    output::write(&path, html.as_bytes())?;
    let mut extra = json!({
        "assets": stats.assets,
        "styles": stats.styles,
        "scripts": stats.scripts,
        "minified": minify,
    });
    if !stats.warnings.is_empty() {
        if let Some(object) = extra.as_object_mut() {
            drop(object.insert("warnings".to_owned(), json!(stats.warnings)));
        }
    }
    Ok(Output::written(&[path], extra))
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use crate::cli::run_tool;
    use crate::registry::find;

    fn bundle(name: &str, args: Value) -> crate::output::Output {
        let found = find(name).unwrap();
        run_tool(&found, args.as_object().cloned().unwrap()).unwrap()
    }

    #[test]
    fn inlines_linked_assets() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("css/img")).unwrap();
        std::fs::write(root.join("css/img/dot.png"), [0x89, b'P', b'N', b'G']).unwrap();
        std::fs::write(
            root.join("css/base.css"),
            "body{background:url(img/dot.png)}",
        )
        .unwrap();
        std::fs::write(
            root.join("css/site.css"),
            "@import \"base.css\";\nh1{color:red}",
        )
        .unwrap();
        std::fs::write(root.join("app.js"), "console.log('</script>')").unwrap();
        std::fs::write(
            root.join("logo.svg"),
            "<svg xmlns=\"http://www.w3.org/2000/svg\"/>",
        )
        .unwrap();
        std::fs::write(
            root.join("index.html"),
            "<!doctype html><html><head><link rel=\"stylesheet\" href=\"css/site.css\"><link rel=\"icon\" href=\"logo.svg\"></head><body><img src='logo.svg'><img src=\"https://example.com/x.png\"><img src=\"gone.png\"><script src=\"app.js\" defer></script></body></html>",
        )
        .unwrap();
        let target = root.join("out.html");
        let out = bundle(
            "html-playground",
            json!({ "html_file": root.join("index.html").display().to_string(), "js": "let x = 1;", "output": target.display().to_string() }),
        );
        let html = std::fs::read_to_string(&target).unwrap();
        assert!(!html.contains("href=\"css/site.css\""));
        assert!(html.contains("h1{color:red}"));
        assert!(html.contains("url(\"data:image/png;base64,"));
        assert!(html.contains("href=\"data:image/svg+xml;base64,"));
        assert!(html.contains("src='data:image/svg+xml;base64,"));
        assert!(html.contains("https://example.com/x.png"));
        assert!(html.contains("console.log('<\\/script>')"));
        assert!(!html.contains("src=\"app.js\""));
        assert!(html.contains("let x = 1;"));
        assert_eq!(out.data["assets"], 6);
        assert_eq!(out.data["scripts"], 1);
        assert_eq!(out.data["warnings"][0], "not found: gone.png");
    }

    #[test]
    fn wraps_fragments_and_minifies() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("page.html");
        bundle(
            "css-playground",
            json!({
                "html": "<!-- note -->\n<div class=\"card\">\n   <p>Hi   there</p>\n</div>\n<pre>  keep   this  </pre>",
                "css": ".card {\n  color: red;\n}\n",
                "js": "function add(a, b) {\n  return a + b;\n}\n",
                "title": "Demo & test",
                "minify": true,
                "output": target.display().to_string(),
            }),
        );
        let html = std::fs::read_to_string(&target).unwrap();
        assert!(html.starts_with("<!doctype html>"));
        assert!(html.contains("<title>Demo &amp; test</title>"));
        assert!(!html.contains("note"));
        assert!(html.contains("<p>Hi there</p>"));
        assert!(html.contains("<pre>  keep   this  </pre>"));
        assert!(html.contains(".card{color:red;}"));
        assert!(html.contains("function add(a,b){return a+b;}"));
    }

    #[test]
    fn needs_something_to_bundle() {
        let found = find("html-bundle").unwrap();
        let error = run_tool(&found, serde_json::Map::new()).unwrap_err();
        assert!(error.downcast_ref::<crate::spec::Invalid>().is_some());
        let dir = tempfile::tempdir().unwrap();
        let binary = dir.path().join("page.html");
        std::fs::write(&binary, [0xff, 0xfe, 0x00, 0xc3]).unwrap();
        let error = run_tool(
            &found,
            json!({ "html_file": binary.display().to_string() })
                .as_object()
                .cloned()
                .unwrap(),
        )
        .unwrap_err();
        assert!(error.downcast_ref::<crate::spec::Unsupported>().is_some());
    }
}
