use std::sync::OnceLock;

use anyhow::Result;
use serde_json::{Map, Value};

use crate::output::Output;
use crate::spec::{Args, Kind, Param};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Category {
    Image,
    Pdf,
    Media,
    Data,
    Developer,
    Text,
    Design,
    Files,
    Security,
    Business,
    Social,
    Utilities,
}

impl Category {
    pub const ALL: [Self; 12] = [
        Self::Image,
        Self::Pdf,
        Self::Media,
        Self::Data,
        Self::Developer,
        Self::Text,
        Self::Design,
        Self::Files,
        Self::Security,
        Self::Business,
        Self::Social,
        Self::Utilities,
    ];

    pub const fn slug(self) -> &'static str {
        match self {
            Self::Image => "image",
            Self::Pdf => "pdf",
            Self::Media => "media",
            Self::Data => "data",
            Self::Developer => "developer",
            Self::Text => "text",
            Self::Design => "design",
            Self::Files => "files",
            Self::Security => "security",
            Self::Business => "business",
            Self::Social => "social",
            Self::Utilities => "utilities",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Image => "Images",
            Self::Pdf => "PDF",
            Self::Media => "Audio and video",
            Self::Data => "Data, JSON and CSV",
            Self::Developer => "Developer",
            Self::Text => "Text",
            Self::Design => "Design and color",
            Self::Files => "Files and archives",
            Self::Security => "Security and privacy",
            Self::Business => "Business and documents",
            Self::Social => "Social media",
            Self::Utilities => "Calculators and converters",
        }
    }

    pub fn from_slug(slug: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|category| category.slug() == slug)
    }

    pub fn slugs() -> Vec<&'static str> {
        Self::ALL.iter().map(|category| category.slug()).collect()
    }
}

pub type Runner = fn(&Args) -> Result<Output>;

#[derive(Debug, Clone, Copy)]
pub struct Alias {
    pub name: &'static str,
    pub summary: &'static str,
    pub preset: &'static [(&'static str, &'static str)],
}

pub const fn alias(name: &'static str, summary: &'static str) -> Alias {
    Alias {
        name,
        summary,
        preset: &[],
    }
}

impl Alias {
    pub const fn preset(self, preset: &'static [(&'static str, &'static str)]) -> Self {
        Self { preset, ..self }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Example {
    pub title: &'static str,
    pub args: &'static str,
    pub expect: &'static str,
}

pub const fn example(title: &'static str, args: &'static str) -> Example {
    Example {
        title,
        args,
        expect: "",
    }
}

impl Example {
    pub const fn expect(self, expect: &'static str) -> Self {
        Self { expect, ..self }
    }
}

#[derive(Debug, Clone, Copy)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "writes, terminal, device and network are independent markers"
)]
pub struct Tool {
    pub name: &'static str,
    pub category: Category,
    pub summary: &'static str,
    pub params: &'static [Param],
    pub run: Runner,
    pub writes: bool,
    pub terminal: bool,
    pub device: bool,
    pub network: bool,
    pub aliases: &'static [Alias],
    pub examples: &'static [Example],
}

impl Tool {
    pub const fn new(
        name: &'static str,
        category: Category,
        summary: &'static str,
        params: &'static [Param],
        run: Runner,
    ) -> Self {
        Self {
            name,
            category,
            summary,
            params,
            run,
            writes: false,
            terminal: false,
            device: false,
            network: false,
            aliases: &[],
            examples: &[],
        }
    }

    pub const fn terminal(self) -> Self {
        Self {
            terminal: true,
            ..self
        }
    }

    #[expect(
        dead_code,
        reason = "the screen, camera and microphone tools arrive in a follow-up change"
    )]
    pub const fn device(self) -> Self {
        Self {
            device: true,
            ..self
        }
    }

    pub const fn network(self) -> Self {
        Self {
            network: true,
            ..self
        }
    }

    pub const fn for_agents(&self) -> bool {
        !self.terminal
    }

    pub const fn writes(self) -> Self {
        Self {
            writes: true,
            ..self
        }
    }

    pub const fn aliases(self, aliases: &'static [Alias]) -> Self {
        Self { aliases, ..self }
    }

    pub const fn examples(self, examples: &'static [Example]) -> Self {
        Self { examples, ..self }
    }

    pub fn param(&self, name: &str) -> Option<&Param> {
        self.params.iter().find(|param| param.name == name)
    }

    pub fn mcp_name(&self) -> String {
        self.name.replace('-', "_")
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Found {
    pub tool: &'static Tool,
    pub alias: Option<&'static Alias>,
}

impl Found {
    pub fn apply_preset(&self, map: &mut Map<String, Value>) {
        let Some(alias) = self.alias else {
            return;
        };
        for (key, raw) in alias.preset {
            if map.contains_key(*key) {
                continue;
            }
            let value = match self.tool.param(key).map(|param| param.kind) {
                Some(Kind::Int { .. }) => raw.parse::<i64>().map_or(Value::Null, Value::from),
                Some(Kind::Float { .. }) => raw.parse::<f64>().map_or(Value::Null, Value::from),
                Some(Kind::Bool) => Value::Bool(*raw == "true"),
                _ => Value::String((*raw).to_owned()),
            };
            drop(map.insert((*key).to_owned(), value));
        }
    }
}

pub fn tools() -> &'static [Tool] {
    static TOOLS: OnceLock<Vec<Tool>> = OnceLock::new();
    TOOLS.get_or_init(|| {
        let mut tools = crate::tools::all();
        tools.sort_by(|a, b| a.category.cmp(&b.category).then(a.name.cmp(b.name)));
        tools
    })
}

pub fn find(name: &str) -> Option<Found> {
    let wanted = name.replace('_', "-");
    let all = tools();
    if let Some(tool) = all.iter().find(|tool| tool.name == wanted) {
        return Some(Found { tool, alias: None });
    }
    all.iter().find_map(|tool| {
        tool.aliases
            .iter()
            .find(|alias| alias.name == wanted)
            .map(|alias| Found {
                tool,
                alias: Some(alias),
            })
    })
}

#[derive(Debug, Clone)]
pub struct Hit {
    pub name: &'static str,
    pub tool: &'static Tool,
    pub summary: &'static str,
    pub alias: Option<&'static Alias>,
    pub score: u32,
}

fn score(query: &[String], haystack_name: &str, summary: &str, extra: &str) -> u32 {
    let name = haystack_name.to_lowercase();
    let summary = summary.to_lowercase();
    let extra = extra.to_lowercase();
    let mut total = 0;
    for word in query {
        let word = word.as_str();
        let points = if name == word {
            40
        } else if name.split('-').any(|part| part == word) {
            20
        } else if name.contains(word) {
            12
        } else if summary
            .split(|c: char| !c.is_alphanumeric())
            .any(|part| part == word)
        {
            8
        } else if summary.contains(word) {
            5
        } else if extra.contains(word) {
            2
        } else {
            return 0;
        };
        total += points;
    }
    total
}

pub fn search(query: &str, category: Option<Category>) -> Vec<Hit> {
    let words: Vec<String> = query
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
        .collect();
    let mut hits = Vec::new();
    for tool in tools() {
        if category.is_some_and(|wanted| wanted != tool.category) {
            continue;
        }
        let extra = format!("{} {}", tool.category.slug(), tool.category.label());
        let tool_score = if words.is_empty() {
            1
        } else {
            score(&words, tool.name, tool.summary, &extra)
        };
        if tool_score > 0 {
            hits.push(Hit {
                name: tool.name,
                tool,
                summary: tool.summary,
                alias: None,
                score: tool_score + 1,
            });
        }
        if words.is_empty() {
            continue;
        }
        for alias in tool.aliases {
            let alias_score = score(&words, alias.name, alias.summary, &extra);
            if alias_score > 0 && alias_score > tool_score {
                hits.push(Hit {
                    name: alias.name,
                    tool,
                    summary: alias.summary,
                    alias: Some(alias),
                    score: alias_score,
                });
            }
        }
    }
    hits.sort_by(|a, b| b.score.cmp(&a.score).then(a.name.cmp(b.name)));
    hits
}

pub fn count_names() -> (usize, usize) {
    let all = tools();
    (all.len(), all.iter().map(|tool| tool.aliases.len()).sum())
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;
    use crate::spec::Kind;

    #[test]
    fn names_are_unique_and_well_formed() {
        let mut seen = HashSet::new();
        for tool in tools() {
            for name in
                std::iter::once(tool.name).chain(tool.aliases.iter().map(|alias| alias.name))
            {
                assert!(seen.insert(name), "duplicate tool name {name}");
                assert!(
                    !name.is_empty()
                        && name.len() <= 60
                        && name
                            .chars()
                            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'),
                    "bad tool name {name}"
                );
                assert!(
                    !matches!(
                        name,
                        "list"
                            | "search"
                            | "describe"
                            | "mcp"
                            | "completions"
                            | "update"
                            | "docs"
                            | "help"
                    ),
                    "tool name {name} clashes with a built-in command"
                );
            }
        }
    }

    #[test]
    fn params_are_consistent() {
        for tool in tools() {
            assert!(!tool.summary.is_empty(), "{} has no summary", tool.name);
            let mut names = HashSet::new();
            let mut positional = 0;
            for param in tool.params {
                assert!(
                    param.name != "json",
                    "{}: `json` clashes with the global --json flag",
                    tool.name
                );
                assert!(
                    names.insert(param.name),
                    "{}: duplicate param {}",
                    tool.name,
                    param.name
                );
                assert!(
                    param
                        .name
                        .chars()
                        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_'),
                    "{}: bad param name {}",
                    tool.name,
                    param.name
                );
                if param.accepts_file() {
                    assert!(
                        tool.param(&param.file_key()).is_none(),
                        "{}: {} clashes with a file alternative",
                        tool.name,
                        param.name
                    );
                }
                if param.positional {
                    positional += 1;
                }
                if let Some(default) = param.default {
                    match param.kind {
                        Kind::Int { min, max } => {
                            let value: i64 = default.parse().unwrap();
                            assert!(
                                value >= min && value <= max,
                                "{}: default of {} out of range",
                                tool.name,
                                param.name
                            );
                        }
                        Kind::Float { min, max } => {
                            let value: f64 = default.parse().unwrap();
                            assert!(
                                value >= min && value <= max,
                                "{}: default of {} out of range",
                                tool.name,
                                param.name
                            );
                        }
                        Kind::Choice(options) => {
                            assert!(
                                options.contains(&default),
                                "{}: default of {} not an option",
                                tool.name,
                                param.name
                            );
                        }
                        _ => {}
                    }
                }
            }
            assert!(
                positional <= 1,
                "{} has more than one positional",
                tool.name
            );
            for alias in tool.aliases {
                for (key, _) in alias.preset {
                    assert!(
                        tool.param(key).is_some(),
                        "{}: alias {} presets unknown {key}",
                        tool.name,
                        alias.name
                    );
                }
            }
        }
    }
}
