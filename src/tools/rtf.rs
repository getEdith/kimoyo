use std::fmt::Write as _;

const SKIPPED: &[&str] = &[
    "author",
    "buptim",
    "colortbl",
    "comment",
    "creatim",
    "datastore",
    "doccomm",
    "expandedcolortbl",
    "filetbl",
    "fonttbl",
    "footer",
    "footerf",
    "footerl",
    "footerr",
    "generator",
    "header",
    "headerf",
    "headerl",
    "headerr",
    "info",
    "keywords",
    "latentstyles",
    "listoverridetable",
    "listtable",
    "nonshppict",
    "object",
    "operator",
    "pgdsctbl",
    "pict",
    "printim",
    "revtbl",
    "revtim",
    "rsidtbl",
    "shpinst",
    "stylesheet",
    "subject",
    "themedata",
    "title",
    "xmlnstbl",
];

const CP1252: [char; 32] = [
    '\u{20ac}', '\u{81}', '\u{201a}', '\u{192}', '\u{201e}', '\u{2026}', '\u{2020}', '\u{2021}',
    '\u{2c6}', '\u{2030}', '\u{160}', '\u{2039}', '\u{152}', '\u{8d}', '\u{17d}', '\u{8f}',
    '\u{90}', '\u{2018}', '\u{2019}', '\u{201c}', '\u{201d}', '\u{2022}', '\u{2013}', '\u{2014}',
    '\u{2dc}', '\u{2122}', '\u{161}', '\u{203a}', '\u{153}', '\u{9d}', '\u{17e}', '\u{178}',
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Target {
    Text,
    Skip,
    Marker,
    Instruction,
}

#[derive(Clone, Copy)]
struct State {
    target: Target,
    bold: bool,
    italic: bool,
    skip_after_unicode: usize,
    field: Option<usize>,
}

#[derive(Clone)]
struct Run {
    text: String,
    bold: bool,
    italic: bool,
    link: Option<String>,
}

#[derive(Default)]
struct Paragraph {
    runs: Vec<Run>,
    marker: String,
    in_table: bool,
}

struct Field {
    instruction: String,
    start: usize,
}

#[derive(Default)]
struct Converter {
    blocks: Vec<String>,
    paragraph: Paragraph,
    cells: Vec<String>,
    rows: Vec<Vec<String>>,
    fields: Vec<Field>,
    pending_high: Option<u16>,
    skip: usize,
    cp1252: bool,
}

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if matches!(c, '\\' | '*' | '_' | '`' | '[' | ']') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

fn styled(run: &Run) -> String {
    let core = run.text.trim();
    if core.is_empty() {
        return run.text.clone();
    }
    let lead = &run.text[..run.text.len() - run.text.trim_start().len()];
    let tail = &run.text[run.text.trim_end().len()..];
    let mut body = escape(core);
    if run.italic {
        body = format!("*{body}*");
    }
    if run.bold {
        body = format!("**{body}**");
    }
    if let Some(url) = &run.link {
        body = format!("[{body}]({url})");
    }
    format!("{}{body}{}", escape(lead), escape(tail))
}

fn render_runs(runs: &[Run]) -> String {
    let mut merged: Vec<Run> = Vec::new();
    for run in runs {
        match merged.last_mut() {
            Some(last)
                if last.bold == run.bold && last.italic == run.italic && last.link == run.link =>
            {
                last.text.push_str(&run.text);
            }
            _ => merged.push(run.clone()),
        }
    }
    merged.iter().map(styled).collect()
}

fn list_prefix(marker: &str) -> Option<String> {
    let marker = marker.trim();
    if marker.is_empty() {
        return None;
    }
    let digits = marker.trim_end_matches(['.', ')']);
    if !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit()) {
        return Some(format!("{digits}. "));
    }
    Some("- ".to_owned())
}

impl Converter {
    fn push_char(&mut self, state: &State, c: char) {
        match state.target {
            Target::Skip => {}
            Target::Marker => self.paragraph.marker.push(c),
            Target::Instruction => {
                if let Some(field) = self.fields.last_mut() {
                    field.instruction.push(c);
                }
            }
            Target::Text => {
                let floor = self.fields.last().map_or(0, |field| field.start);
                if self.paragraph.runs.len() > floor
                    && let Some(last) = self.paragraph.runs.last_mut()
                {
                    if last.bold == state.bold && last.italic == state.italic && last.link.is_none()
                    {
                        last.text.push(c);
                        return;
                    }
                }
                self.paragraph.runs.push(Run {
                    text: c.to_string(),
                    bold: state.bold,
                    italic: state.italic,
                    link: None,
                });
            }
        }
    }

    fn push_unicode(&mut self, state: &State, value: i64) {
        let unit = if value < 0 { value + 65_536 } else { value } as u32;
        if (0xd800..0xdc00).contains(&unit) {
            self.pending_high = Some(unit as u16);
            return;
        }
        let c = match self.pending_high.take() {
            Some(high) if (0xdc00..0xe000).contains(&unit) => {
                char::decode_utf16([high, unit as u16])
                    .next()
                    .and_then(Result::ok)
            }
            _ => char::from_u32(unit),
        };
        if let Some(c) = c {
            self.push_char(state, c);
        }
    }

    fn push_byte(&mut self, state: &State, byte: u8) {
        let c = if self.cp1252 && (0x80..0xa0).contains(&byte) {
            CP1252[usize::from(byte - 0x80)]
        } else {
            char::from(byte)
        };
        self.push_char(state, c);
    }

    fn finish_paragraph(&mut self) {
        let paragraph = std::mem::take(&mut self.paragraph);
        let text = render_runs(&paragraph.runs);
        if paragraph.in_table {
            self.paragraph.in_table = true;
            return;
        }
        self.flush_table();
        let prefix = list_prefix(&paragraph.marker);
        if text.trim().is_empty() && prefix.is_none() {
            self.blocks.push(String::new());
            return;
        }
        self.blocks
            .push(format!("{}{}", prefix.unwrap_or_default(), text.trim_end()));
    }

    fn finish_cell(&mut self) {
        let paragraph = std::mem::take(&mut self.paragraph);
        let text = render_runs(&paragraph.runs).trim().replace('|', "\\|");
        self.cells.push(text);
        self.paragraph.in_table = true;
    }

    fn finish_row(&mut self) {
        if !self.cells.is_empty() {
            self.rows.push(std::mem::take(&mut self.cells));
        }
        self.paragraph.in_table = false;
    }

    fn flush_table(&mut self) {
        if self.rows.is_empty() {
            return;
        }
        let width = self.rows.iter().map(Vec::len).max().unwrap_or(0);
        let mut table = String::new();
        for (index, row) in self.rows.iter().enumerate() {
            let mut cells = row.clone();
            cells.resize(width, String::new());
            let _ = writeln!(table, "| {} |", cells.join(" | "));
            if index == 0 {
                let _ = writeln!(table, "|{}", " --- |".repeat(width));
            }
        }
        self.rows.clear();
        self.blocks.push(table.trim_end().to_owned());
    }

    fn end_field(&mut self, field: Field) {
        let url = field
            .instruction
            .trim()
            .strip_prefix("HYPERLINK")
            .map(|rest| rest.trim().trim_matches('"').to_owned())
            .filter(|url| !url.is_empty());
        let Some(url) = url else {
            return;
        };
        let start = field.start.min(self.paragraph.runs.len());
        let linked: Vec<Run> = self.paragraph.runs.drain(start..).collect();
        if linked.is_empty() {
            return;
        }
        let text: String = linked.iter().map(|run| run.text.as_str()).collect();
        self.paragraph.runs.push(Run {
            text,
            bold: linked[0].bold,
            italic: linked[0].italic,
            link: Some(url),
        });
    }

    fn markdown(mut self) -> String {
        if !self.paragraph.runs.is_empty() || !self.paragraph.marker.is_empty() {
            self.paragraph.in_table = false;
            self.finish_paragraph();
        }
        self.flush_table();
        let mut out = String::new();
        let mut blank = true;
        for block in self.blocks {
            if block.is_empty() {
                blank = true;
                continue;
            }
            let list = block.starts_with("- ")
                || block
                    .split_once(". ")
                    .is_some_and(|(n, _)| n.chars().all(|c| c.is_ascii_digit()));
            if !out.is_empty() {
                out.push('\n');
                if blank || !list {
                    out.push('\n');
                }
            }
            out.push_str(&block);
            blank = !list;
        }
        out
    }
}

pub fn to_markdown(rtf: &str) -> Option<String> {
    if !rtf.trim_start().starts_with("{\\rtf") {
        return None;
    }
    let chars: Vec<char> = rtf.chars().collect();
    let mut converter = Converter::default();
    let mut state = State {
        target: Target::Text,
        bold: false,
        italic: false,
        skip_after_unicode: 1,
        field: None,
    };
    let mut stack: Vec<State> = Vec::new();
    let mut fresh_group = false;
    let mut starred = false;
    let mut index = 0;
    while index < chars.len() {
        let c = chars[index];
        index += 1;
        match c {
            '{' => {
                stack.push(state);
                fresh_group = true;
                starred = false;
                continue;
            }
            '}' => {
                if state.target == Target::Text && state.field.is_some() {
                    if let Some(depth) = state.field {
                        if depth == stack.len() {
                            if let Some(field) = converter.fields.pop() {
                                converter.end_field(field);
                            }
                        }
                    }
                }
                state = stack.pop().unwrap_or(state);
                converter.skip = 0;
                continue;
            }
            '\r' | '\n' => continue,
            '\\' => {}
            other => {
                if starred {
                    state.target = Target::Skip;
                    starred = false;
                }
                fresh_group = false;
                if converter.skip > 0 {
                    converter.skip -= 1;
                } else {
                    converter.push_char(&state, other);
                }
                continue;
            }
        }
        let Some(&next) = chars.get(index) else {
            break;
        };
        if !next.is_ascii_alphabetic() {
            index += 1;
            let star = next == '*';
            if converter.skip > 0 && !star {
                converter.skip -= 1;
                if next == '\'' {
                    index += 2;
                }
                continue;
            }
            if starred && !star {
                state.target = Target::Skip;
                starred = false;
            }
            match next {
                '*' => {
                    if fresh_group {
                        starred = true;
                        continue;
                    }
                }
                '\'' => {
                    let hex: String = chars.iter().skip(index).take(2).collect();
                    index += hex.len();
                    if let Ok(byte) = u8::from_str_radix(&hex, 16) {
                        converter.push_byte(&state, byte);
                    }
                }
                '~' => converter.push_char(&state, '\u{a0}'),
                '_' => converter.push_char(&state, '-'),
                '\n' | '\r' => converter.finish_paragraph(),
                '-' => {}
                literal => converter.push_char(&state, literal),
            }
            fresh_group = false;
            continue;
        }
        let start = index;
        while chars.get(index).is_some_and(char::is_ascii_alphabetic) {
            index += 1;
        }
        let word: String = chars[start..index].iter().collect();
        let number_start = index;
        if chars.get(index) == Some(&'-') {
            index += 1;
        }
        while chars.get(index).is_some_and(char::is_ascii_digit) {
            index += 1;
        }
        let parameter: Option<i64> = chars[number_start..index]
            .iter()
            .collect::<String>()
            .parse()
            .ok();
        if chars.get(index) == Some(&' ') {
            index += 1;
        }
        let first = fresh_group;
        fresh_group = false;
        if converter.skip > 0 {
            converter.skip -= 1;
            continue;
        }
        if std::mem::take(&mut starred) && word != "fldinst" {
            state.target = Target::Skip;
            continue;
        }
        if first && SKIPPED.contains(&word.as_str()) {
            state.target = Target::Skip;
            continue;
        }
        if state.target == Target::Skip {
            continue;
        }
        match word.as_str() {
            "ansicpg" => converter.cp1252 = parameter == Some(1252),
            "ansi" => converter.cp1252 = true,
            "par" => converter.finish_paragraph(),
            "line" => converter.push_char(&state, '\n'),
            "tab" => converter.push_char(&state, '\t'),
            "emdash" => converter.push_char(&state, '\u{2014}'),
            "endash" => converter.push_char(&state, '\u{2013}'),
            "bullet" => converter.push_char(&state, '\u{2022}'),
            "lquote" => converter.push_char(&state, '\u{2018}'),
            "rquote" => converter.push_char(&state, '\u{2019}'),
            "ldblquote" => converter.push_char(&state, '\u{201c}'),
            "rdblquote" => converter.push_char(&state, '\u{201d}'),
            "b" => state.bold = parameter != Some(0),
            "i" => state.italic = parameter != Some(0),
            "plain" => {
                state.bold = false;
                state.italic = false;
            }
            "uc" => state.skip_after_unicode = parameter.unwrap_or(1).clamp(0, 16) as usize,
            "u" => {
                if let Some(value) = parameter {
                    converter.push_unicode(&state, value);
                    converter.skip = state.skip_after_unicode;
                }
            }
            "intbl" => converter.paragraph.in_table = true,
            "cell" | "nestcell" => converter.finish_cell(),
            "row" | "nestrow" => converter.finish_row(),
            "listtext" | "pntext" if first => state.target = Target::Marker,
            "field" if first => {
                converter.fields.push(Field {
                    instruction: String::new(),
                    start: converter.paragraph.runs.len(),
                });
                state.field = Some(stack.len());
            }
            "fldinst" if first => state.target = Target::Instruction,
            "fldrslt" if first => state.target = Target::Text,
            _ => {}
        }
    }
    Some(converter.markdown())
}

#[cfg(test)]
mod tests {
    use super::to_markdown;

    #[test]
    fn converts_textedit_rich_text() {
        let rtf = r#"{\rtf1\ansi\ansicpg1252\cocoartf2908
{\fonttbl\f0\fswiss\fcharset0 Helvetica;}
{\colortbl;\red255\green255\blue255;}
{\*\expandedcolortbl;;}
\pard\f0\b\fs48 Trip notes\
\pard\b0\fs24 Hello {\b bold} and {\i italic}, caf\'e9 \'96 \'93quoted\'94 \uc0\u26085 \u26412  \u55357 \u56832 .\
{\listtext	\uc0舦 	}First\
{\listtext	\uc0舦 	}Second\
{\field{\*\fldinst{HYPERLINK "https://example.com"}}{\fldrslt a_link}}\
}"#;
        let markdown = to_markdown(rtf).unwrap();
        assert_eq!(
            markdown,
            "**Trip notes**\n\nHello **bold** and *italic*, café – “quoted” 日本 😀.\n\n- First\n- Second\n\n[a\\_link](https://example.com)"
        );
    }

    #[test]
    fn converts_tables_and_numbered_lists() {
        let rtf = r"{\rtf1\ansi
\trowd\cellx1000\cellx2000\pard\intbl Name\cell Qty\cell\row
\trowd\cellx1000\cellx2000\pard\intbl Apple\cell 3\cell\row
\pard{\listtext 1.\tab}one\par
{\listtext 2.\tab}two\par
}";
        let markdown = to_markdown(rtf).unwrap();
        assert_eq!(
            markdown,
            "| Name | Qty |\n| --- | --- |\n| Apple | 3 |\n\n1. one\n2. two"
        );
    }

    #[test]
    fn rejects_other_text_and_survives_damage() {
        assert!(to_markdown("hello").is_none());
        let rtf = r"{\rtf1\ansi{\b bold \'zz 香9999999 {{{}}}}}}} tail\";
        let markdown = to_markdown(rtf).unwrap();
        assert!(markdown.contains("tail"), "{markdown}");
        for cut in 0..rtf.len() {
            if rtf.is_char_boundary(cut) {
                drop(to_markdown(&rtf[..cut]));
            }
        }
        let mut seed = 7u64;
        let source = rtf.as_bytes();
        for _ in 0..2_000 {
            let mut bytes = source.to_vec();
            for _ in 0..3 {
                seed = seed
                    .wrapping_mul(6_364_136_223_846_793_005)
                    .wrapping_add(1_442_695_040_888_963_407);
                let at = (seed >> 33) as usize % bytes.len();
                bytes[at] = b"{}\\'0u-9 x*"[(seed >> 20) as usize % 11];
            }
            drop(to_markdown(&String::from_utf8_lossy(&bytes)));
        }
    }
}
