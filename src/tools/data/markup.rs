use anyhow::Result;
use quick_xml::events::Event;
use serde_json::{Map, Value, json};

use super::convert::typed_cell;
use super::json::{indent_unit, render};
use super::{DATA_MAX, OUT, emit, invalid, line_col};
use crate::output::Output;
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, Param, flag, int, short, text};
use crate::{aliases, examples, params};

const XML_IN: Param = text("text", "The XML document").pos().len(1, DATA_MAX);

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "xml-format",
            Category::Data,
            "Pretty-print or minify XML, keeping comments, CDATA and mixed content intact",
            params![
                XML_IN,
                int("indent", "Spaces per level; 0 minifies", 0, 8).default("2"),
                flag("tabs", "Indent with tabs instead of spaces"),
                flag("strip_comments", "Drop comments"),
                OUT,
            ],
            xml_format,
        )
        .examples(examples![
            example("Pretty-print a feed", r##"{"text_file":"{xml}"}"##).expect("<entry id=\"1\">\n    <title>Hello</title>"),
            example("Minify and drop comments", r##"{"text":"<a> <b>1</b> <!-- c --> </a>","indent":0,"strip_comments":true}"##).expect("<a><b>1</b></a>"),
        ])
        .writes()
        .aliases(aliases![
            alias("xml-formatter", "Pretty-print XML"),
            alias("xml-beautifier", "Pretty-print XML"),
            alias("xml-minifier", "Minify XML").preset(&[("indent", "0")]),
        ]),
        Tool::new(
            "xml-validate",
            Category::Data,
            "Check that XML is well-formed and report the line and column of the first error",
            params![XML_IN],
            xml_validate,
        )
        .examples(examples![
            example("Check a file", r##"{"text_file":"{xml}"}"##).expect("Well-formed XML: root <feed>, 9 elements, 2 attributes, depth 4"),
            example("Find a mismatched tag", r##"{"text":"<a><b></a>"}"##).expect("Invalid XML at line 1, column 7"),
        ])
        .aliases(aliases![alias(
            "xml-validator",
            "Check XML for well-formedness"
        )]),
        Tool::new(
            "xml-to-json",
            Category::Data,
            "Convert XML to JSON with attributes, text and repeated elements as arrays",
            params![
                XML_IN,
                short("attr_prefix", "Prefix for attribute keys")
                    .len(0, 5)
                    .default("@"),
                short(
                    "text_key",
                    "Key for element text next to attributes or children"
                )
                .len(1, 20)
                .default("#text"),
                flag(
                    "typed",
                    "Turn numeric and true/false text into JSON numbers and booleans"
                ),
                int("indent", "Spaces per JSON level; 0 writes one line", 0, 8).default("2"),
                OUT,
            ],
            xml_to_json,
        )
        .examples(examples![
            example("Repeated elements become arrays", r##"{"text_file":"{xml}","indent":0}"##).expect(r#""tags":{"tag":["a","b"]}"#),
            example("Typed values", r##"{"text":"<p n=\"2\">7</p>","typed":true,"indent":0}"##).expect(r##"{"p":{"@n":2,"#text":7}}"##),
            example("Plain attribute keys and a custom text key", r##"{"text":"<item sku=\"A1\">Pen</item>","attr_prefix":"","text_key":"value","indent":0}"##).expect(r#"{"item":{"sku":"A1","value":"Pen"}}"#),
        ])
        .writes()
        .aliases(aliases![alias("xml-json-converter", "Convert XML to JSON")]),
    ]
}

#[derive(Debug)]
enum Node {
    Element { open: String, children: Vec<Node> },
    Text(String),
    Reference(String),
    CData(String),
    Comment(String),
    Instruction(String),
    Declaration(String),
    DocType(String),
}

fn xml_error(text: &str, offset: u64, message: impl std::fmt::Display) -> anyhow::Error {
    let (line, column) = line_col(text, usize::try_from(offset).unwrap_or(usize::MAX));
    invalid(format!(
        "invalid XML at line {line}, column {column}: {message}"
    ))
}

fn normalize_tag(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut quote: Option<char> = None;
    let mut space = false;
    for c in raw.chars() {
        match quote {
            Some(open) => {
                out.push(c);
                if c == open {
                    quote = None;
                }
            }
            None if c.is_whitespace() => space = true,
            None => {
                if space && !out.is_empty() {
                    out.push(' ');
                }
                space = false;
                if c == '"' || c == '\'' {
                    quote = Some(c);
                }
                out.push(c);
            }
        }
    }
    out
}

fn parse_nodes(text: &str) -> Result<Vec<Node>> {
    let mut reader = quick_xml::Reader::from_str(text);
    let mut stack: Vec<(String, Vec<Node>, u64)> = Vec::new();
    let mut top: Vec<Node> = Vec::new();
    loop {
        let before = reader.buffer_position();
        let event = reader
            .read_event()
            .map_err(|error| xml_error(text, reader.error_position(), error))?;
        let node = match event {
            Event::Eof => break,
            Event::Start(start) => {
                stack.push((normalize_tag(&start), Vec::new(), before));
                continue;
            }
            Event::End(_) => {
                let Some((open, children, _)) = stack.pop() else {
                    return Err(xml_error(
                        text,
                        before,
                        "closing tag without an opening tag",
                    ));
                };
                Node::Element { open, children }
            }
            Event::Empty(start) => Node::Element {
                open: normalize_tag(&start),
                children: Vec::new(),
            },
            Event::Text(content) => Node::Text(content.to_string()),
            Event::GeneralRef(reference) => Node::Reference(reference.to_string()),
            Event::CData(content) => Node::CData(content.to_string()),
            Event::Comment(content) => Node::Comment(content.to_string()),
            Event::PI(content) => Node::Instruction(content.to_string()),
            Event::Decl(content) => Node::Declaration(content.to_string()),
            Event::DocType(content) => Node::DocType(content.to_string()),
        };
        match stack.last_mut() {
            Some((_, children, _)) => children.push(node),
            None => top.push(node),
        }
    }
    if let Some((open, _, offset)) = stack.last() {
        let name = open.split_whitespace().next().unwrap_or_default();
        return Err(xml_error(
            text,
            *offset,
            format!("element <{name}> is never closed"),
        ));
    }
    if !top.iter().any(|node| matches!(node, Node::Element { .. })) {
        return Err(invalid("invalid XML: no root element"));
    }
    Ok(top)
}

fn is_blank(node: &Node) -> bool {
    matches!(node, Node::Text(text) if text.trim().is_empty())
}

struct Printer<'a> {
    unit: Option<&'a str>,
    strip_comments: bool,
    out: String,
}

impl Printer<'_> {
    fn newline(&mut self, depth: usize) {
        if let Some(unit) = self.unit {
            if !self.out.is_empty() {
                self.out.push('\n');
            }
            for _ in 0..depth {
                self.out.push_str(unit);
            }
        }
    }

    fn inline(&mut self, node: &Node) {
        match node {
            Node::Element { open, children } => {
                if children.is_empty() {
                    self.out.push_str(&format!("<{open}/>"));
                } else {
                    self.out.push_str(&format!("<{open}>"));
                    for child in children {
                        self.inline(child);
                    }
                    let name = open.split_whitespace().next().unwrap_or_default();
                    self.out.push_str(&format!("</{name}>"));
                }
            }
            Node::Text(text) => self.out.push_str(text),
            other => self.leaf(other),
        }
    }

    fn leaf(&mut self, node: &Node) {
        match node {
            Node::Reference(name) => self.out.push_str(&format!("&{name};")),
            Node::CData(text) => self.out.push_str(&format!("<![CDATA[{text}]]>")),
            Node::Comment(text) => {
                if !self.strip_comments {
                    self.out.push_str(&format!("<!--{text}-->"));
                }
            }
            Node::Instruction(text) | Node::Declaration(text) => {
                self.out.push_str(&format!("<?{text}?>"));
            }
            Node::DocType(text) => self.out.push_str(&format!("<!DOCTYPE {text}>")),
            Node::Text(text) => self.out.push_str(text.trim()),
            Node::Element { .. } => self.inline(node),
        }
    }

    fn block(&mut self, node: &Node, depth: usize) {
        if is_blank(node) || (self.strip_comments && matches!(node, Node::Comment(_))) {
            return;
        }
        self.newline(depth);
        let Node::Element { open, children } = node else {
            self.leaf(node);
            return;
        };
        let mixed = children.iter().any(|child| {
            matches!(child, Node::Reference(_) | Node::CData(_))
                || (matches!(child, Node::Text(_)) && !is_blank(child))
        });
        if mixed {
            self.inline(node);
            return;
        }
        let visible: Vec<&Node> = children
            .iter()
            .filter(|child| {
                !(is_blank(child) || (self.strip_comments && matches!(child, Node::Comment(_))))
            })
            .collect();
        if visible.is_empty() {
            self.out.push_str(&format!("<{open}/>"));
            return;
        }
        self.out.push_str(&format!("<{open}>"));
        for child in visible {
            self.block(child, depth + 1);
        }
        self.newline(depth);
        let name = open.split_whitespace().next().unwrap_or_default();
        self.out.push_str(&format!("</{name}>"));
    }
}

fn count_elements(nodes: &[Node]) -> usize {
    nodes
        .iter()
        .map(|node| match node {
            Node::Element { children, .. } => 1 + count_elements(children),
            _ => 0,
        })
        .sum()
}

fn format_xml(text: &str, unit: Option<&str>, strip_comments: bool) -> Result<(String, usize)> {
    let nodes = parse_nodes(text.strip_prefix('\u{feff}').unwrap_or(text))?;
    let mut printer = Printer {
        unit,
        strip_comments,
        out: String::with_capacity(text.len()),
    };
    for node in &nodes {
        printer.block(node, 0);
    }
    Ok((printer.out, count_elements(&nodes)))
}

fn xml_format(args: &Args) -> Result<Output> {
    let unit = indent_unit(args)?;
    let (result, elements) = format_xml(
        args.str("text")?,
        unit.as_deref(),
        args.bool("strip_comments"),
    )?;
    emit(
        args,
        result,
        "formatted",
        "xml",
        json!({ "elements": elements }),
    )
}

fn parse_document(text: &str) -> std::result::Result<roxmltree::Document<'_>, roxmltree::Error> {
    roxmltree::Document::parse_with_options(
        text,
        roxmltree::ParsingOptions {
            allow_dtd: true,
            ..roxmltree::ParsingOptions::default()
        },
    )
}

fn xml_validate(args: &Args) -> Result<Output> {
    let raw = args.str("text")?;
    let text = raw.strip_prefix('\u{feff}').unwrap_or(raw);
    match parse_document(text) {
        Ok(document) => {
            let root = document.root_element();
            let mut elements = 0;
            let mut attributes = 0;
            let mut depth = 0;
            for node in root.descendants().filter(roxmltree::Node::is_element) {
                elements += 1;
                attributes += node.attributes().len();
                depth = depth.max(node.ancestors().filter(roxmltree::Node::is_element).count());
            }
            let name = qualified(root);
            Ok(Output::with(
                format!(
                    "Well-formed XML: root <{name}>, {elements} elements, {attributes} attributes, depth {depth}"
                ),
                json!({ "valid": true, "root": name, "elements": elements, "attributes": attributes, "depth": depth }),
            ))
        }
        Err(error) => {
            let position = error.pos();
            let message = error.to_string();
            let message = message
                .rfind(" at ")
                .map_or(message.as_str(), |index| &message[..index])
                .to_owned();
            let line = position.row as usize;
            let column = position.col as usize;
            let snippet = super::excerpt(text, line, column);
            Ok(Output::with(
                format!("Invalid XML at line {line}, column {column}: {message}\n\n{snippet}"),
                json!({ "valid": false, "line": line, "column": column, "message": message }),
            ))
        }
    }
}

fn qualified(node: roxmltree::Node<'_, '_>) -> String {
    let name = node.tag_name();
    match name.namespace().and_then(|uri| node.lookup_prefix(uri)) {
        Some(prefix) if !prefix.is_empty() => format!("{prefix}:{}", name.name()),
        _ => name.name().to_owned(),
    }
}

struct JsonOptions<'a> {
    attr_prefix: &'a str,
    text_key: &'a str,
    typed: bool,
}

fn scalar(text: &str, options: &JsonOptions<'_>) -> Value {
    if options.typed {
        match typed_cell(text) {
            value @ (Value::Number(_) | Value::Bool(_)) => value,
            _ => Value::String(text.to_owned()),
        }
    } else {
        Value::String(text.to_owned())
    }
}

fn add_child(map: &mut Map<String, Value>, key: String, value: Value) {
    match map.get_mut(&key) {
        Some(Value::Array(items)) => items.push(value),
        Some(existing) => {
            let first = std::mem::take(existing);
            *existing = Value::Array(vec![first, value]);
        }
        None => drop(map.insert(key, value)),
    }
}

fn element_json(node: roxmltree::Node<'_, '_>, options: &JsonOptions<'_>) -> Value {
    let mut map = Map::new();
    for attribute in node.attributes() {
        let name = match attribute
            .namespace()
            .and_then(|uri| node.lookup_prefix(uri))
        {
            Some(prefix) if !prefix.is_empty() => format!("{prefix}:{}", attribute.name()),
            _ => attribute.name().to_owned(),
        };
        drop(map.insert(
            format!("{}{name}", options.attr_prefix),
            scalar(attribute.value(), options),
        ));
    }
    let mut text = String::new();
    for child in node.children() {
        if child.is_element() {
            add_child(&mut map, qualified(child), element_json(child, options));
        } else if child.is_text() {
            text.push_str(child.text().unwrap_or_default());
        }
    }
    let trimmed = text.trim();
    if map.is_empty() {
        return if trimmed.is_empty() {
            Value::Null
        } else {
            scalar(trimmed, options)
        };
    }
    if !trimmed.is_empty() {
        add_child(
            &mut map,
            options.text_key.to_owned(),
            scalar(trimmed, options),
        );
    }
    Value::Object(map)
}

fn xml_to_json(args: &Args) -> Result<Output> {
    let raw = args.str("text")?;
    let text = raw.strip_prefix('\u{feff}').unwrap_or(raw);
    let document = parse_document(text).map_err(|error| {
        let position = error.pos();
        let message = error.to_string();
        let message = message
            .rfind(" at ")
            .map_or(message.as_str(), |index| &message[..index])
            .to_owned();
        invalid(format!(
            "invalid XML at line {}, column {}: {message}",
            position.row, position.col
        ))
    })?;
    let options = JsonOptions {
        attr_prefix: args.str("attr_prefix").unwrap_or(""),
        text_key: args.str("text_key")?,
        typed: args.bool("typed"),
    };
    let root = document.root_element();
    let mut map = Map::new();
    drop(map.insert(qualified(root), element_json(root, &options)));
    let result = render(&Value::Object(map), indent_unit(args)?.as_deref())?;
    let elements = root
        .descendants()
        .filter(roxmltree::Node::is_element)
        .count();
    emit(
        args,
        result,
        "data",
        "json",
        json!({ "elements": elements }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(name: &str, args: Value) -> Result<Output> {
        crate::tools::data::run_tool(name, args)
    }

    const DOC: &str = "<?xml version=\"1.0\"?>\n<!-- top --><catalog   xmlns:x=\"urn:x\"><book id=\"1\"   x:lang='en'><title>Rust &amp; XML</title><p>Mixed <b>bold</b> text</p><empty></empty><![CDATA[<raw>]]></book>\n<book id=\"2\"><title>Two</title></book></catalog>";

    #[test]
    fn pretty_prints_and_minifies() {
        let pretty = run("xml-format", json!({ "text": DOC })).unwrap();
        assert_eq!(
            pretty.text,
            "<?xml version=\"1.0\"?>\n<!-- top -->\n<catalog xmlns:x=\"urn:x\">\n  <book id=\"1\" x:lang='en'><title>Rust &amp; XML</title><p>Mixed <b>bold</b> text</p><empty/><![CDATA[<raw>]]></book>\n  <book id=\"2\">\n    <title>Two</title>\n  </book>\n</catalog>"
        );
        let minified = run(
            "xml-format",
            json!({ "text": pretty.text, "indent": 0, "strip_comments": true }),
        )
        .unwrap();
        assert_eq!(
            minified.text,
            "<?xml version=\"1.0\"?><catalog xmlns:x=\"urn:x\"><book id=\"1\" x:lang='en'><title>Rust &amp; XML</title><p>Mixed <b>bold</b> text</p><empty/><![CDATA[<raw>]]></book><book id=\"2\"><title>Two</title></book></catalog>"
        );
        let broken = run("xml-format", json!({ "text": "<a>\n  <b></c>\n</a>" })).unwrap_err();
        assert!(broken.downcast_ref::<crate::spec::Invalid>().is_some());
        assert!(
            broken.to_string().starts_with("invalid XML at line 2"),
            "{broken}"
        );
        let open = run("xml-format", json!({ "text": "<a>\n<b>" })).unwrap_err();
        assert!(open.to_string().contains("<b> is never closed"), "{open}");
    }

    #[test]
    fn validates() {
        let good = run("xml-validate", json!({ "text": DOC })).unwrap();
        assert_eq!(good.data["valid"], true);
        assert_eq!(good.data["elements"], 8);
        let bad = run("xml-validate", json!({ "text": "<a>\n  <b>x</a>" })).unwrap();
        assert_eq!(bad.data["valid"], false);
        assert_eq!(bad.data["line"], 2);
    }

    #[test]
    fn converts_to_json() {
        let output = run(
            "xml-to-json",
            json!({ "text": DOC, "indent": 0, "typed": true }),
        )
        .unwrap();
        assert_eq!(
            output.text,
            "{\"catalog\":{\"book\":[{\"@id\":1,\"@x:lang\":\"en\",\"title\":\"Rust & XML\",\"p\":{\"b\":\"bold\",\"#text\":\"Mixed  text\"},\"empty\":null,\"#text\":\"<raw>\"},{\"@id\":2,\"title\":\"Two\"}]}}"
        );
    }

    #[test]
    fn xml_entities_namespaces_and_cdata() {
        let output = run(
            "xml-to-json",
            json!({ "text": "<a xmlns:x=\"u\"><x:b>&lt;é&gt;</x:b><![CDATA[<raw>]]></a>", "indent": 0 }),
        )
        .unwrap();
        assert_eq!(output.text, r##"{"a":{"x:b":"<é>","#text":"<raw>"}}"##);
        let bom = run(
            "xml-validate",
            json!({ "text": "\u{feff}<?xml version=\"1.0\"?>\r\n<r>\r\n  <c/>\r\n</r>\r\n" }),
        )
        .unwrap();
        assert!(
            bom.text.starts_with("Well-formed XML: root <r>"),
            "{}",
            bom.text
        );
        let mut deep = String::new();
        for _ in 0..500 {
            deep.push_str("<d>");
        }
        for _ in 0..500 {
            deep.push_str("</d>");
        }
        let formatted = run("xml-format", json!({ "text": deep, "indent": 0 })).unwrap();
        assert_eq!(formatted.text.len(), 3497);
        assert_eq!(formatted.text.matches("</d>").count(), 499);
        assert!(formatted.text.contains("<d><d/></d>"));
        let bad = run("xml-format", json!({ "text": "<a></b>" })).unwrap_err();
        assert!(bad.downcast_ref::<crate::spec::Invalid>().is_some());
    }
}
