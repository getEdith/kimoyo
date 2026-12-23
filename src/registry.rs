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
    reason = "writes, terminal, device, network and macos are independent markers"
)]
pub struct Tool {
    pub saves: bool,
    pub isolated: bool,
    pub name: &'static str,
    pub category: Category,
    pub summary: &'static str,
    pub params: &'static [Param],
    pub run: Runner,
    pub writes: bool,
    pub terminal: bool,
    pub device: bool,
    pub network: bool,
    pub macos: bool,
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
            saves: false,
            isolated: false,
            name,
            category,
            summary,
            params,
            run,
            writes: false,
            terminal: false,
            device: false,
            network: false,
            macos: false,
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

    pub const fn isolated(self) -> Self {
        Self {
            isolated: true,
            ..self
        }
    }

    pub const fn network(self) -> Self {
        Self {
            network: true,
            ..self
        }
    }

    pub const fn macos(self) -> Self {
        Self {
            macos: true,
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
    pub fn preset_values(&self) -> Map<String, Value> {
        let Some(alias) = self.alias else {
            return Map::new();
        };
        alias
            .preset
            .iter()
            .map(|(key, raw)| {
                let value = match self.tool.param(key).map(|param| param.kind) {
                    Some(Kind::Int { .. }) => raw.parse::<i64>().map_or(Value::Null, Value::from),
                    Some(Kind::Float { .. }) => raw.parse::<f64>().map_or(Value::Null, Value::from),
                    Some(Kind::Bool) => Value::Bool(*raw == "true"),
                    _ => Value::String((*raw).to_owned()),
                };
                ((*key).to_owned(), value)
            })
            .collect()
    }

    pub fn apply_preset(&self, map: &mut Map<String, Value>) {
        for (key, value) in self.preset_values() {
            if !map.contains_key(&key) {
                drop(map.insert(key, value));
            }
        }
    }
}

const SAVE: Param = crate::spec::out(
    "Save the result to this file instead of returning it inline; a .json name saves the structured result",
);
const OVERWRITE: Param = crate::spec::flag(
    "overwrite",
    "Replace `output` when it already exists, including when it is the input file",
);

fn complete(mut tool: Tool) -> Tool {
    let mut params: Vec<Param> = tool.params.to_vec();
    if tool.param("output").is_none() {
        params.push(SAVE);
        tool.saves = true;
    }
    if tool.param("overwrite").is_none() {
        params.push(OVERWRITE);
    }
    tool.params = Box::leak(params.into_boxed_slice());
    tool
}

pub const RESULT_FIELDS: &str = include_str!("tools/results.json");

const COMMON_FIELDS: &[(&str, &str, &str)] = &[
    (
        "files",
        "array",
        "Files written, each with `path` and `bytes`",
    ),
    ("elapsed_ms", "number", "How long the tool ran"),
    ("notes", "array", "Hints about how the arguments were read"),
    (
        "warnings",
        "array",
        "Things that did not go as asked but did not stop the tool",
    ),
    (
        "truncated",
        "boolean",
        "True when the full result was saved to `full_result` instead",
    ),
    (
        "full_result",
        "string",
        "Path of the file that holds a truncated result in full",
    ),
    ("full_bytes", "number", "Size of the full result"),
    ("preview", "object", "The start of a truncated result"),
];

fn result_fields() -> &'static Map<String, Value> {
    static FIELDS: OnceLock<Map<String, Value>> = OnceLock::new();
    FIELDS.get_or_init(|| serde_json::from_str(RESULT_FIELDS).unwrap_or_default())
}

impl Tool {
    pub fn result_fields(&self) -> Map<String, Value> {
        result_fields()
            .get(self.name)
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default()
    }

    pub fn output_schema(&self) -> Value {
        let mut properties = Map::new();
        for (name, kind, help) in COMMON_FIELDS {
            drop(properties.insert(
                (*name).to_owned(),
                serde_json::json!({ "type": [kind, "null"], "description": help }),
            ));
        }
        for (name, kinds) in self.result_fields() {
            let mut kinds: Vec<Value> = kinds.as_array().cloned().unwrap_or_default();
            if !kinds.contains(&Value::String("null".to_owned())) {
                kinds.push(Value::String("null".to_owned()));
            }
            drop(properties.insert(name, serde_json::json!({ "type": kinds })));
        }
        serde_json::json!({
            "type": "object",
            "properties": properties,
            "additionalProperties": true,
        })
    }
}

pub fn tools() -> &'static [Tool] {
    static TOOLS: OnceLock<Vec<Tool>> = OnceLock::new();
    TOOLS.get_or_init(|| {
        let mut tools: Vec<Tool> = crate::tools::all().into_iter().map(complete).collect();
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
    pub aliases: Vec<&'static str>,
    pub score: f64,
}

#[derive(Debug, Clone, Default)]
pub struct Search {
    pub hits: Vec<Hit>,
    pub nearest: bool,
    pub unknown: Vec<String>,
}

const STOPWORDS: &[&str] = &[
    "a", "an", "and", "as", "at", "by", "for", "from", "i", "in", "into", "is", "it", "me", "my",
    "of", "on", "or", "please", "some", "that", "the", "this", "to", "with", "want", "need", "how",
    "do", "can", "file", "files", "tool", "using", "use",
];

const SYNONYMS: &[&[&str]] = &[
    &[
        "concat",
        "concatenate",
        "join",
        "merge",
        "combine",
        "stitch",
        "append",
    ],
    &[
        "hash", "checksum", "digest", "sha256", "sha1", "sha512", "md5", "sha", "blake3",
    ],
    &[
        "thumbnail",
        "thumb",
        "still",
        "frame",
        "snapshot",
        "poster",
        "preview",
    ],
    &["id3", "tag", "metadata", "vorbis", "comments"],
    &["mp3", "audio", "sound", "music", "song"],
    &["video", "movie", "film", "mp4", "mov", "footage"],
    &["image", "photo", "picture", "img", "pic", "graphic"],
    &["jpg", "jpeg"],
    &["tif", "tiff"],
    &["yml", "yaml"],
    &[
        "compress", "shrink", "reduce", "smaller", "optimize", "minify", "squeeze",
    ],
    &["resize", "scale", "dimension"],
    &["remove", "strip", "delete", "clean", "erase", "drop"],
    &["extract", "pull", "rip", "grab", "export", "dump"],
    &[
        "convert",
        "conversion",
        "transform",
        "transcode",
        "turn",
        "change",
    ],
    &[
        "list", "show", "view", "contents", "inspect", "browse", "ls",
    ],
    &["split", "separate", "chop", "divide", "burst"],
    &["trim", "cut", "shorten", "clip"],
    &["rotate", "spin", "orientation"],
    &["gif", "animation", "animated"],
    &["watermark", "stamp", "overlay"],
    &["encrypt", "protect", "lock", "password"],
    &["decrypt", "unlock", "unprotect"],
    &["subtitle", "caption", "srt", "vtt"],
    &["speed", "fast", "slow", "tempo"],
    &["volume", "loud", "loudness", "gain", "normalize"],
    &[
        "instagram",
        "social",
        "tiktok",
        "youtube",
        "twitter",
        "linkedin",
        "facebook",
        "reel",
        "story",
    ],
    &["color", "colour", "palette"],
    &["favicon", "icon", "ico"],
    &["uuid", "guid"],
    &["sort", "order", "rank"],
    &["jq", "jsonpath", "query", "select", "filter"],
    &["diff", "compare", "difference", "delta"],
    &["batch", "bulk", "many", "multiple", "folder", "directory"],
    &[
        "info",
        "information",
        "details",
        "properties",
        "probe",
        "duration",
        "resolution",
        "codec",
    ],
    &["count", "number", "statistics", "stats", "total", "sum"],
    &["unzip", "decompress", "extract"],
    &["zip", "archive", "tar", "bundle"],
    &["ocr", "scan", "scanned"],
    &["sign", "signature"],
    &["record", "capture"],
    &["page", "pages", "sheet"],
    &["webpage", "html", "website"],
    &["translate", "language"],
];

const NAME_WEIGHT: f64 = 4.0;
const ALIAS_WEIGHT: f64 = 3.0;
const SUMMARY_WEIGHT: f64 = 2.0;
const ALIAS_SUMMARY_WEIGHT: f64 = 1.5;
const CHOICE_WEIGHT: f64 = 1.0;
const CATEGORY_WEIGHT: f64 = 0.75;
const SYNONYM_FACTOR: f64 = 0.55;
const PREFIX_FACTOR: f64 = 0.5;

struct Entry {
    tool: &'static Tool,
    terms: std::collections::HashMap<String, f64>,
    alias_terms: Vec<(&'static str, std::collections::HashSet<String>)>,
}

struct Index {
    entries: Vec<Entry>,
    frequency: std::collections::HashMap<String, usize>,
}

fn stemmer() -> &'static rust_stemmers::Stemmer {
    static STEMMER: OnceLock<rust_stemmers::Stemmer> = OnceLock::new();
    STEMMER.get_or_init(|| rust_stemmers::Stemmer::create(rust_stemmers::Algorithm::English))
}

fn stem(word: &str) -> String {
    if word.chars().any(|c| c.is_ascii_digit()) || word.len() <= 3 {
        word.to_owned()
    } else {
        stemmer().stem(word).into_owned()
    }
}

fn words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
        .collect()
}

fn terms(text: &str) -> Vec<String> {
    words(text).iter().map(|word| stem(word)).collect()
}

fn expansions(term: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for group in SYNONYMS {
        if group.iter().any(|word| stem(word) == term) {
            for word in *group {
                let stemmed = stem(word);
                if stemmed != term && !found.contains(&stemmed) {
                    found.push(stemmed);
                }
            }
        }
    }
    found
}

fn index() -> &'static Index {
    static INDEX: OnceLock<Index> = OnceLock::new();
    INDEX.get_or_init(|| {
        let mut entries = Vec::new();
        let mut frequency: std::collections::HashMap<String, usize> =
            std::collections::HashMap::new();
        for tool in tools() {
            let mut weights: std::collections::HashMap<String, f64> =
                std::collections::HashMap::new();
            let mut add = |text: &str, weight: f64| {
                for term in terms(text) {
                    let slot = weights.entry(term).or_insert(0.0);
                    *slot = slot.max(weight);
                }
            };
            add(tool.name, NAME_WEIGHT);
            add(tool.summary, SUMMARY_WEIGHT);
            add(
                &format!("{} {}", tool.category.slug(), tool.category.label()),
                CATEGORY_WEIGHT,
            );
            for param in tool.params {
                if let Kind::Choice(options) = param.kind {
                    add(&options.join(" "), CHOICE_WEIGHT);
                }
            }
            let mut alias_terms = Vec::new();
            for alias in tool.aliases {
                add(alias.name, ALIAS_WEIGHT);
                add(alias.summary, ALIAS_SUMMARY_WEIGHT);
                alias_terms.push((alias.name, terms(alias.name).into_iter().collect()));
            }
            for term in weights.keys() {
                *frequency.entry(term.clone()).or_insert(0) += 1;
            }
            entries.push(Entry {
                tool,
                terms: weights,
                alias_terms,
            });
        }
        Index { entries, frequency }
    })
}

struct Query {
    terms: Vec<(String, Vec<String>)>,
    target: Option<String>,
}

fn parse_query(query: &str) -> Query {
    let raw = words(query);
    let target = raw
        .windows(2)
        .rfind(|pair| pair[0] == "to" || pair[0] == "into")
        .map(|pair| stem(&pair[1]));
    let mut seen = std::collections::HashSet::new();
    let terms = raw
        .iter()
        .filter(|word| !STOPWORDS.contains(&word.as_str()))
        .map(|word| stem(word))
        .filter(|term| seen.insert(term.clone()))
        .map(|term| {
            let more = expansions(&term);
            (term, more)
        })
        .collect();
    Query { terms, target }
}

fn match_weight(
    entry: &Entry,
    term: &str,
    more: &[String],
    frequency: &dyn Fn(&str) -> f64,
) -> f64 {
    if let Some(weight) = entry.terms.get(term) {
        return weight * frequency(term);
    }
    let synonym = more
        .iter()
        .filter_map(|other| {
            entry
                .terms
                .get(other)
                .map(|weight| weight * frequency(other))
        })
        .fold(0.0_f64, f64::max);
    if synonym > 0.0 {
        return synonym * SYNONYM_FACTOR;
    }
    if term.len() >= 4 {
        return entry
            .terms
            .iter()
            .filter(|(candidate, _)| candidate.len() > term.len() && candidate.starts_with(term))
            .map(|(candidate, weight)| weight * frequency(candidate) * PREFIX_FACTOR)
            .fold(0.0_f64, f64::max);
    }
    0.0
}

fn direction(tool: &Tool, target: &str) -> f64 {
    let Some((from, to)) = tool.name.split_once("-to-") else {
        return 1.0;
    };
    let to_terms = terms(to);
    if to_terms.iter().any(|term| term == target) {
        1.6
    } else if terms(from).iter().any(|term| term == target) {
        0.35
    } else {
        1.0
    }
}

pub fn search(query: &str, category: Option<Category>) -> Search {
    let index = index();
    let parsed = parse_query(query);
    let in_category = |entry: &&Entry| category.is_none_or(|wanted| wanted == entry.tool.category);
    if parsed.terms.is_empty() {
        let hits = index
            .entries
            .iter()
            .filter(in_category)
            .map(|entry| Hit {
                name: entry.tool.name,
                tool: entry.tool,
                summary: entry.tool.summary,
                aliases: Vec::new(),
                score: 1.0,
            })
            .collect();
        return Search {
            hits,
            nearest: false,
            unknown: Vec::new(),
        };
    }
    let total = index.entries.len() as f64;
    let frequency = |term: &str| {
        let count = index.frequency.get(term).copied().unwrap_or(0) as f64;
        (1.0 + total / (1.0 + count)).ln()
    };
    let mut scored: Vec<(usize, Hit)> = Vec::new();
    for entry in index.entries.iter().filter(in_category) {
        let mut matched = 0;
        let mut score = 0.0;
        for (term, more) in &parsed.terms {
            let weight = match_weight(entry, term, more, &frequency);
            if weight > 0.0 {
                matched += 1;
                score += weight;
            }
        }
        if matched == 0 {
            continue;
        }
        if let Some(target) = &parsed.target {
            score *= direction(entry.tool, target);
        }
        let wanted: std::collections::HashSet<&String> =
            parsed.terms.iter().map(|(term, _)| term).collect();
        let mut aliases: Vec<(&'static str, usize)> = entry
            .alias_terms
            .iter()
            .map(|(name, alias_terms)| {
                (
                    *name,
                    alias_terms.iter().filter(|t| wanted.contains(t)).count(),
                )
            })
            .filter(|(_, count)| *count > 0)
            .collect();
        aliases.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
        scored.push((
            matched,
            Hit {
                name: entry.tool.name,
                tool: entry.tool,
                summary: entry.tool.summary,
                aliases: aliases.into_iter().take(3).map(|(name, _)| name).collect(),
                score,
            },
        ));
    }
    let best = scored
        .iter()
        .map(|(matched, _)| *matched)
        .max()
        .unwrap_or(0);
    let unknown: Vec<String> = parsed
        .terms
        .iter()
        .filter(|(term, more)| {
            !index.frequency.contains_key(term)
                && more
                    .iter()
                    .all(|other| !index.frequency.contains_key(other))
        })
        .map(|(term, _)| term.clone())
        .collect();
    if best == 0 {
        return Search {
            hits: nearest(query, category),
            nearest: true,
            unknown,
        };
    }
    let floor = best.div_ceil(2).max(1);
    let mut hits: Vec<(usize, Hit)> = scored
        .into_iter()
        .filter(|(matched, _)| *matched >= floor)
        .collect();
    hits.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then(b.1.score.total_cmp(&a.1.score))
            .then(a.1.name.cmp(b.1.name))
    });
    Search {
        hits: hits.into_iter().map(|(_, hit)| hit).collect(),
        nearest: false,
        unknown,
    }
}

impl Search {
    pub fn names(&self, count: usize) -> Vec<&'static str> {
        self.hits.iter().take(count).map(|hit| hit.name).collect()
    }

    pub fn render(&self, limit: usize) -> (String, Value) {
        let items: Vec<Value> = self
            .hits
            .iter()
            .take(limit)
            .map(|hit| {
                let mut item = serde_json::json!({
                    "name": hit.name,
                    "category": hit.tool.category.slug(),
                    "summary": hit.summary,
                    "writes_files": hit.tool.writes,
                });
                if let (false, Some(object)) = (hit.aliases.is_empty(), item.as_object_mut()) {
                    drop(object.insert("aliases".to_owned(), serde_json::json!(hit.aliases)));
                }
                item
            })
            .collect();
        let mut text = String::new();
        if self.nearest && !items.is_empty() {
            text.push_str("No tool matched every keyword. Closest names:\n");
        }
        for hit in self.hits.iter().take(limit) {
            text.push_str(&format!("{}: {}", hit.name, hit.summary));
            if !hit.aliases.is_empty() {
                text.push_str(&format!(" (also: {})", hit.aliases.join(", ")));
            }
            text.push('\n');
        }
        let note = self.note();
        if let Some(note) = &note {
            text.push_str(note);
        } else if items.is_empty() {
            text.push_str("No tools matched. Try fewer or different keywords, or list a category.");
        }
        let mut data = serde_json::json!({
            "tools": items,
            "total": self.hits.len(),
            "nearest": self.nearest,
        });
        if let (Some(note), Some(object)) = (note, data.as_object_mut()) {
            drop(object.insert("note".to_owned(), Value::String(note)));
        }
        (text.trim_end().to_owned(), data)
    }

    fn note(&self) -> Option<String> {
        if self.unknown.is_empty() {
            return None;
        }
        Some(format!(
            "No Kimoyo tool mentions {}; that format or feature is probably not supported.",
            self.unknown
                .iter()
                .map(|term| format!("`{term}`"))
                .collect::<Vec<_>>()
                .join(", ")
        ))
    }
}

fn nearest(query: &str, category: Option<Category>) -> Vec<Hit> {
    let wanted = words(query);
    let mut hits: Vec<Hit> = tools()
        .iter()
        .filter(|tool| category.is_none_or(|category| category == tool.category))
        .filter_map(|tool| {
            let names =
                std::iter::once(tool.name).chain(tool.aliases.iter().map(|alias| alias.name));
            let score = names
                .flat_map(|name| name.split('-'))
                .flat_map(|part| {
                    wanted
                        .iter()
                        .map(move |word| strsim::jaro_winkler(part, word))
                })
                .fold(0.0_f64, f64::max);
            (score >= 0.8).then_some(Hit {
                name: tool.name,
                tool,
                summary: tool.summary,
                aliases: Vec::new(),
                score,
            })
        })
        .collect();
    hits.sort_by(|a, b| b.score.total_cmp(&a.score).then(a.name.cmp(b.name)));
    hits.truncate(5);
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

    fn top(query: &str) -> Vec<&'static str> {
        search(query, None)
            .hits
            .iter()
            .take(5)
            .map(|hit| hit.name)
            .collect()
    }

    #[test]
    fn search_understands_natural_phrasing() {
        for (query, wanted) in [
            ("extract audio from video", "extract-audio"),
            ("concatenate videos", "video-concat"),
            ("hash file sha256", "file-hash"),
            ("list zip contents", "zip-list"),
            ("resize image", "image-resize"),
            ("merge pdf", "pdf-merge"),
            ("csv to json", "csv-to-json"),
        ] {
            let found = top(query);
            assert!(found.contains(&wanted), "{query}: {found:?}");
        }
    }

    #[test]
    fn search_matches_words_not_substrings() {
        let found = top("har");
        assert!(!found.contains(&"image-sharpen"), "{found:?}");
    }

    #[test]
    fn search_collapses_aliases() {
        let result = search("jpg to png", None);
        let names: Vec<&str> = result.hits.iter().map(|hit| hit.name).collect();
        let unique: HashSet<&str> = names.iter().copied().collect();
        assert_eq!(names.len(), unique.len());
        assert!(result.hits.iter().all(|hit| hit.name == hit.tool.name));
    }

    #[test]
    fn search_offers_nearest_on_miss() {
        let result = search("imgae-resze", None);
        assert!(result.nearest);
        assert!(!result.hits.is_empty());
    }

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
                            | "run"
                            | "catalog"
                            | "mcp"
                            | "serve"
                            | "completions"
                            | "update"
                            | "docs"
                            | "help"
                            | "jobs"
                            | "api"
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
