use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;

use anyhow::{Context, Result};
use heck::{
    ToKebabCase, ToLowerCamelCase, ToShoutySnakeCase, ToSnakeCase, ToTitleCase, ToTrainCase,
    ToUpperCamelCase,
};
use rand::seq::SliceRandom as _;
use regex::{Regex, RegexBuilder};
use serde_json::{Value, json};
use unicode_normalization::UnicodeNormalization as _;
use unicode_segmentation::UnicodeSegmentation as _;

use crate::output::Output;
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, choice, flag, int, short, text};
use crate::{aliases, examples, params};

const TEXT_IN: crate::spec::Param = text("text", "The input text").pos();

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "text-stats",
            Category::Text,
            "Count words, characters, bytes, lines, sentences and paragraphs, with reading time and readability",
            params![TEXT_IN, int("wpm", "Reading speed in words per minute", 50, 1000).default("238")],
            text_stats,
        )
        .examples(examples![
            example("Count a file", r##"{"text_file":"{txt}"}"##).expect("words"),
            example("Use a slower reading speed", r##"{"text":"One two three. Four five.","wpm":120}"##).expect("words: 5"),
        ])
        .aliases(aliases![
            alias("word-counter", "Count words in text"),
            alias("character-counter", "Count characters with and without spaces, and bytes"),
            alias("reading-time", "Estimate reading and speaking time"),
            alias("sentence-counter", "Count sentences and average sentence length"),
            alias("paragraph-counter", "Count paragraphs"),
            alias("line-counter", "Count lines, blank lines and the longest line"),
            alias("text-analyzer", "Full statistics for a piece of text"),
        ]),
        Tool::new(
            "case",
            Category::Text,
            "Convert text between camelCase, snake_case, kebab-case, Title Case and other cases",
            params![
                TEXT_IN,
                choice("to", "Target case", CASES),
            ],
            case,
        )
        .examples(examples![
            example("To snake_case", r##"{"text":"Hello Big World","to":"snake"}"##).expect("hello_big_world"),
            example("To Title Case", r##"{"text":"the quick brown fox","to":"title"}"##).expect("The Quick Brown Fox"),
        ])
        .aliases(aliases![
            alias("case-converter", "Convert text between cases"),
            alias("camel-case", "Convert text to camelCase").preset(&[("to", "camel")]),
            alias("pascal-case", "Convert text to PascalCase").preset(&[("to", "pascal")]),
            alias("snake-case", "Convert text to snake_case").preset(&[("to", "snake")]),
            alias("kebab-case", "Convert text to kebab-case").preset(&[("to", "kebab")]),
            alias("constant-case", "Convert text to CONSTANT_CASE").preset(&[("to", "constant")]),
            alias("dot-case", "Convert text to dot.case").preset(&[("to", "dot")]),
            alias("path-case", "Convert text to path/case").preset(&[("to", "path")]),
            alias("lowercase", "Convert text to lowercase").preset(&[("to", "lower")]),
            alias("uppercase", "Convert text to UPPERCASE").preset(&[("to", "upper")]),
            alias("title-case", "Convert text to Title Case").preset(&[("to", "title")]),
            alias("sentence-case", "Convert text to Sentence case").preset(&[("to", "sentence")]),
        ]),
        Tool::new(
            "dedupe-lines",
            Category::Text,
            "Remove repeated lines, keeping the first of each",
            params![
                TEXT_IN,
                flag("ignore_case", "Treat lines that differ only in case as duplicates"),
                flag("trim", "Ignore leading and trailing spaces when comparing"),
            ],
            dedupe_lines,
        )
        .examples(examples![
            example("Drop repeated lines", r##"{"text":"b\na\nb\nA","ignore_case":true}"##).expect("b\na"),
        ])
        .aliases(aliases![alias("remove-duplicate-lines", "Keep the first of every repeated line")]),
        Tool::new(
            "sort-lines",
            Category::Text,
            "Sort lines alphabetically, naturally, numerically or by length",
            params![
                TEXT_IN,
                choice("order", "How to sort", &["alpha", "natural", "numeric", "length"]).default("natural"),
                flag("reverse", "Sort in descending order"),
                flag("ignore_case", "Ignore case when sorting"),
                flag("unique", "Drop duplicate lines after sorting"),
            ],
            sort_lines,
        )
        .examples(examples![
            example("Natural sort", r##"{"text":"file10\nfile2\nfile1"}"##).expect("file1\nfile2\nfile10"),
            example("Longest first", r##"{"text":"bb\na\nccc","order":"length","reverse":true}"##).expect("ccc\nbb\na"),
        ]),
        Tool::new(
            "reverse-lines",
            Category::Text,
            "Reverse the order of lines",
            params![TEXT_IN],
            reverse_lines,
        )
        .examples(examples![
            example("Reverse order", r##"{"text":"1\n2\n3"}"##).expect("3\n2\n1"),
        ]),
        Tool::new(
            "reverse-text",
            Category::Text,
            "Reverse text by characters or by words",
            params![TEXT_IN, choice("by", "What to reverse", &["characters", "words"]).default("characters")],
            reverse_text,
        )
        .examples(examples![
            example("Reverse characters", r##"{"text":"kimoyo"}"##).expect("oyomik"),
            example("Reverse words", r##"{"text":"one two three","by":"words"}"##).expect("three two one"),
        ]),
        Tool::new(
            "remove-empty-lines",
            Category::Text,
            "Delete blank and whitespace-only lines",
            params![TEXT_IN],
            remove_empty_lines,
        )
        .examples(examples![
            example("Drop blank lines", r##"{"text":"a\n\n  \nb"}"##).expect("a\nb"),
        ]),
        Tool::new(
            "shuffle-lines",
            Category::Text,
            "Randomize the order of lines",
            params![TEXT_IN],
            shuffle_lines,
        )
        .examples(examples![
            example("Shuffle a list", r##"{"text":"red\ngreen\nblue"}"##),
        ]),
        Tool::new(
            "trim-whitespace",
            Category::Text,
            "Remove spaces and tabs at the start and/or end of every line",
            params![TEXT_IN, choice("side", "Which side to trim", &["both", "start", "end"]).default("both")],
            trim_whitespace,
        )
        .examples(examples![
            example("Trim both sides", r##"{"text":"  a  \n\tb "}"##).expect("a\nb"),
        ]),
        Tool::new(
            "remove-extra-spaces",
            Category::Text,
            "Collapse runs of spaces and tabs into one space",
            params![TEXT_IN],
            remove_extra_spaces,
        )
        .examples(examples![
            example("Collapse spaces", r##"{"text":"too    many   spaces"}"##).expect("too many spaces"),
        ]),
        Tool::new(
            "line-numbers",
            Category::Text,
            "Add or remove line numbers",
            params![
                TEXT_IN,
                choice("mode", "Add or remove numbers", &["add", "remove"]).default("add"),
                int("start", "First line number", 0, 1_000_000_000).default("1"),
                short("separator", "Text between the number and the line").len(0, 20).default(". "),
            ],
            line_numbers,
        )
        .examples(examples![
            example("Number lines", r##"{"text":"alpha\nbeta"}"##).expect("1. alpha"),
            example("Remove numbers", r##"{"text":"1. alpha\n2. beta","mode":"remove"}"##).expect("alpha\nbeta"),
        ]),
        Tool::new(
            "extract",
            Category::Text,
            "Pull URLs, emails, numbers, phone numbers, hashtags, mentions or IP addresses out of text",
            params![
                TEXT_IN,
                choice("kind", "What to extract", &["urls", "emails", "numbers", "phones", "hashtags", "mentions", "ips"]),
                flag("unique", "Drop repeated matches"),
            ],
            extract,
        )
        .examples(examples![
            example("Emails from a file", r##"{"text_file":"{txt}","kind":"emails"}"##).expect("a@b.co"),
            example("Unique URLs", r##"{"text":"see https://a.com and https://a.com","kind":"urls","unique":true}"##).expect("\"count\":1"),
        ])
        .aliases(aliases![
            alias("extract-urls", "Pull every link out of text").preset(&[("kind", "urls")]),
            alias("extract-emails", "Find every email address").preset(&[("kind", "emails")]),
            alias("extract-numbers", "Pull every number out of text").preset(&[("kind", "numbers")]),
            alias("extract-phone-numbers", "Find phone numbers in text").preset(&[("kind", "phones")]),
            alias("extract-hashtags", "Collect #hashtags from posts").preset(&[("kind", "hashtags")]),
            alias("extract-mentions", "Collect @mentions from posts").preset(&[("kind", "mentions")]),
        ]),
        Tool::new(
            "text-diff",
            Category::Text,
            "Compare two texts and show the differences as a unified diff",
            params![
                text("before", "The original text"),
                text("after", "The changed text"),
                choice("by", "Granularity", &["lines", "words", "chars"]).default("lines"),
                int("context", "Unchanged lines to show around each change", 0, 1000).default("3"),
            ],
            text_diff,
        )
        .examples(examples![
            example("Line diff", r##"{"before":"a\nb\n","after":"a\nc\n"}"##).expect("+c"),
            example("Word diff", r##"{"before":"the red car","after":"the blue car","by":"words"}"##).expect("{+blue+}"),
        ])
        .aliases(aliases![
            alias("diff-checker", "Compare two versions of any text"),
            alias("markdown-diff", "Compare two Markdown documents"),
        ]),
        Tool::new(
            "find-replace",
            Category::Text,
            "Find and replace text with plain or regular-expression search",
            params![
                TEXT_IN,
                short("find", "What to look for").len(1, 2000),
                short("replace", "Replacement text; with regex, $1 refers to a capture group").len(0, 2000).default(""),
                flag("regex", "Treat `find` as a regular expression"),
                flag("ignore_case", "Match regardless of case"),
                flag("whole_word", "Only match whole words"),
            ],
            find_replace,
        )
        .examples(examples![
            example("Plain replace", r##"{"text":"cat and cat","find":"cat","replace":"dog"}"##).expect("dog and dog"),
            example("Regex with groups", r##"{"text":"2026-12-06","find":"(\\d+)-(\\d+)-(\\d+)","replace":"$3/$2/$1","regex":true}"##).expect("06/12/2026"),
        ]),
        Tool::new(
            "markdown-to-html",
            Category::Text,
            "Convert Markdown (with tables, task lists and footnotes) to HTML",
            params![TEXT_IN, flag("document", "Wrap the result in a complete HTML page")],
            markdown_to_html,
        )
        .examples(examples![
            example("Render a file", r##"{"text_file":"{md}"}"##).expect("<h1>"),
            example("Full page", r##"{"text":"# Hi","document":true}"##).expect("<!doctype html>"),
        ])
        .aliases(aliases![alias("markdown-preview", "Render Markdown as HTML")]),
        Tool::new(
            "html-to-markdown",
            Category::Text,
            "Convert HTML to clean Markdown",
            params![TEXT_IN],
            html_to_markdown,
        )
        .examples(examples![
            example("Convert a page", r##"{"text_file":"{html}"}"##).expect("# Hello"),
        ]),
        Tool::new(
            "rtf-to-markdown",
            Category::Text,
            "Convert Rich Text Format (.rtf, as TextEdit and Word save it) to Markdown, keeping headings, bold, italic, lists, tables and links",
            params![text("text", "The RTF document").pos()],
            rtf_to_markdown,
        )
        .examples(examples![
            example("Convert a TextEdit document", r##"{"text_file":"{rtf}"}"##).expect("Trip to Zürich: **book** the *train*"),
        ])
        .aliases(aliases![
            alias("rtf-to-text", "Read the text of an RTF document, as Markdown"),
            alias("textedit-to-markdown", "Convert a TextEdit .rtf document to Markdown"),
        ]),
        Tool::new(
            "markdown-toc",
            Category::Text,
            "Generate a linked table of contents from Markdown headings",
            params![
                TEXT_IN,
                int("min_level", "Smallest heading level to include", 1, 6).default("1"),
                int("max_level", "Largest heading level to include", 1, 6).default("3"),
            ],
            markdown_toc,
        )
        .examples(examples![
            example("Table of contents", r##"{"text_file":"{md}"}"##).expect("[Added](#added)"),
        ]),
        Tool::new(
            "markdown-format",
            Category::Text,
            "Reformat Markdown consistently: headings, lists, emphasis, code fences and tables",
            params![TEXT_IN],
            markdown_format,
        )
        .examples(examples![
            example("Normalize Markdown", r##"{"text":"Title\n=====\n\n* a\n* b"}"##).expect("# Title"),
        ])
        .aliases(aliases![alias("markdown-formatter", "Tidy and normalize Markdown")]),
        Tool::new(
            "text-clean",
            Category::Text,
            "Clean pasted text: normalize line endings, remove invisible characters, collapse spaces and blank lines",
            params![
                TEXT_IN,
                flag("remove_blank_lines", "Remove blank lines entirely instead of keeping one between paragraphs"),
                flag("join_lines", "Join hard-wrapped lines inside each paragraph"),
                flag("straight_quotes", "Turn curly quotes and apostrophes into straight ones"),
            ],
            text_clean,
        )
        .examples(examples![
            example("Clean pasted text", r##"{"text":"  Hello\u200b   world\r\n\r\n\r\nnext ","join_lines":true}"##).expect("Hello world\n\nnext"),
        ])
        .aliases(aliases![alias("text-cleaner", "Clean up messy pasted text")]),
        Tool::new(
            "markdown-links",
            Category::Text,
            "List every link and image in a Markdown document",
            params![TEXT_IN],
            markdown_links,
        )
        .examples(examples![
            example("List links", r##"{"text_file":"{md}"}"##).expect("https://example.com"),
        ])
        .aliases(aliases![alias("markdown-link-extractor", "Extract links from Markdown")]),
        Tool::new(
            "word-frequency",
            Category::Text,
            "Most used words, with common stop words optionally ignored",
            params![
                TEXT_IN,
                int("top", "How many words to list", 1, 10_000).default("25"),
                flag("include_stop_words", "Count words like \"the\" and \"and\" too"),
            ],
            word_frequency,
        )
        .examples(examples![
            example("Top words", r##"{"text_file":"{txt}","top":5}"##).expect("total_words"),
        ]),
        Tool::new(
            "duplicate-words",
            Category::Text,
            "Find accidental doubled words like \"the the\"",
            params![TEXT_IN],
            duplicate_words,
        )
        .examples(examples![
            example("Find doubles", r##"{"text":"This is the the end"}"##).expect("the the"),
        ])
        .aliases(aliases![alias("duplicate-word-finder", "Overused words and accidental doubles")]),
        Tool::new(
            "repeated-phrases",
            Category::Text,
            "Find phrases of two or more words that appear more than once",
            params![
                TEXT_IN,
                int("min_words", "Shortest phrase length in words", 2, 10).default("3"),
                int("max_words", "Longest phrase length in words", 2, 12).default("6"),
            ],
            repeated_phrases,
        )
        .examples(examples![
            example("Repeated phrases", r##"{"text":"we will win. we will win again","min_words":2}"##).expect("we will win"),
        ])
        .aliases(aliases![alias("repeated-phrase-finder", "Phrases you used more than once")]),
        Tool::new(
            "strip-html",
            Category::Text,
            "Remove HTML tags and decode entities, leaving plain text",
            params![TEXT_IN],
            strip_html,
        )
        .examples(examples![
            example("Plain text from HTML", r##"{"text_file":"{html}"}"##).expect("Hello & welcome"),
        ])
        .aliases(aliases![alias("strip-html-tags", "Plain text from HTML markup")]),
        Tool::new(
            "quotes",
            Category::Text,
            "Turn curly quotes and apostrophes into straight ones, or the reverse",
            params![TEXT_IN, choice("to", "Quote style to produce", &["straight", "curly"]).default("straight")],
            quotes,
        )
        .examples(examples![
            example("Straighten quotes", r##"{"text":"\u201chello\u201d it\u2019s"}"##).expect("\"hello\" it's"),
            example("Curl quotes", r##"{"text":"\"hi\"","to":"curly"}"##).expect("“hi”"),
        ])
        .aliases(aliases![alias("smart-quotes", "Replace curly quotes with straight ones")]),
        Tool::new(
            "fancy-text",
            Category::Social,
            "Style text with Unicode letters (bold, italic, script, bubble, small caps, upside down...) that paste anywhere",
            params![TEXT_IN.len(1, 10_000), choice("style", "Unicode style, or `all` to see every style", FANCY).default("all")],
            fancy_text,
        )
        .examples(examples![
            example("All styles", r##"{"text":"Kimoyo"}"##).expect("bold"),
            example("Bold only", r##"{"text":"Hi","style":"bold"}"##).expect("𝐇"),
        ])
        .aliases(aliases![
            alias("fancy-text-generator", "Unicode text styles"),
            alias("bold-text-generator", "Bold Unicode text").preset(&[("style", "bold")]),
            alias("italic-text-generator", "Italic Unicode text").preset(&[("style", "italic")]),
            alias("cursive-text-generator", "Script and cursive Unicode letters").preset(&[("style", "script")]),
            alias("strikethrough-text", "Strike through text with combining marks").preset(&[("style", "strikethrough")]),
            alias("upside-down-text", "Flip text upside down").preset(&[("style", "upside-down")]),
            alias("small-caps-text", "Small caps Unicode text").preset(&[("style", "small-caps")]),
            alias("bubble-text", "Circled letters").preset(&[("style", "circled")]),
        ]),
        Tool::new(
            "plain-text",
            Category::Text,
            "Turn Unicode-styled text (bold, italic, circled, small caps...) back into normal letters",
            params![TEXT_IN],
            plain_text,
        )
        .examples(examples![
            example("Unstyle text", r##"{"text":"\ud835\udc07\ud835\udc22"}"##).expect("Hi"),
        ])
        .aliases(aliases![alias("fancy-to-plain-text", "Unicode-styled text back to normal letters")]),
        Tool::new(
            "whitespace-visualizer",
            Category::Text,
            "Reveal tabs, non-breaking spaces, zero-width and other invisible characters",
            params![TEXT_IN],
            whitespace_visualizer,
        )
        .examples(examples![
            example("Show invisibles", r##"{"text":"a\tb\u00a0c"}"##).expect("tab"),
        ]),
        Tool::new(
            "lorem-ipsum",
            Category::Text,
            "Generate placeholder words, sentences or paragraphs",
            params![
                choice("unit", "What to count", &["words", "sentences", "paragraphs"]).default("paragraphs"),
                int("count", "How many", 1, 1000).default("3"),
            ],
            lorem_ipsum,
        )
        .examples(examples![
            example("Three paragraphs", r##"{}"##).expect("Lorem ipsum"),
            example("Ten words", r##"{"unit":"words","count":10}"##).expect("Lorem"),
        ]),
        Tool::new(
            "slug",
            Category::Text,
            "Turn a title into a clean URL slug",
            params![
                TEXT_IN.len(1, 10_000),
                short("separator", "Word separator").len(1, 3).default("-"),
                int("max_length", "Cut the slug at this many characters (0 for no limit)", 0, 2000).default("0"),
            ],
            slug,
        )
        .examples(examples![
            example("URL slug", r##"{"text":"H\u00e9llo, W\u00f6rld! 2026"}"##).expect("hello-world-2026"),
            example("Underscore and limit", r##"{"text":"A very long title for a post","separator":"_","max_length":12}"##).expect("a_very_long"),
        ])
        .aliases(aliases![alias("slug-generator", "Turn titles into URL slugs")]),
        Tool::new(
            "rot13",
            Category::Text,
            "Rotate letters by 13 (or any shift), the classic Caesar cipher",
            params![TEXT_IN, int("shift", "How many letters to rotate by", 1, 25).default("13")],
            rot13,
        )
        .examples(examples![
            example("ROT13", r##"{"text":"Hello"}"##).expect("Uryyb"),
            example("Caesar shift 3", r##"{"text":"abc","shift":3}"##).expect("def"),
        ])
        .aliases(aliases![alias("caesar-cipher", "Shift letters by any amount")]),
        Tool::new(
            "morse-code",
            Category::Text,
            "Convert text to Morse code or Morse code back to text",
            params![TEXT_IN.len(1, 100_000), choice("direction", "Which way to convert", &["auto", "encode", "decode"]).default("auto")],
            morse_code,
        )
        .examples(examples![
            example("Encode", r##"{"text":"SOS"}"##).expect("... --- ..."),
            example("Decode", r##"{"text":"... --- ..."}"##).expect("SOS"),
        ]),
        Tool::new(
            "social-count",
            Category::Social,
            "Count characters the way X, Threads, Bluesky, Mastodon, Instagram, LinkedIn and others do, with limits",
            params![TEXT_IN.len(1, 1_000_000)],
            social_count,
        )
        .examples(examples![
            example("Check platform limits", r##"{"text":"Shipping kimoyo today"}"##).expect("X post"),
        ])
        .aliases(aliases![alias("social-character-counter", "Character counts and limits per platform")]),
        Tool::new(
            "thread-splitter",
            Category::Social,
            "Split long text into numbered posts that fit a platform's limit",
            params![
                TEXT_IN,
                choice("platform", "Platform whose limit to use", &["x", "threads", "bluesky", "mastodon", "linkedin"]).default("x"),
                flag("no_numbers", "Do not add 1/n counters"),
            ],
            thread_splitter,
        )
        .examples(examples![
            example("Split for X", r##"{"text_file":"{txt}","platform":"x"}"##).expect("posts"),
        ]),
        Tool::new(
            "hashtags",
            Category::Social,
            "Turn words or phrases into clean, unique #CamelCase hashtags",
            params![TEXT_IN.len(1, 100_000), flag("lowercase", "Keep hashtags lowercase instead of CamelCase")],
            hashtags,
        )
        .examples(examples![
            example("Make hashtags", r##"{"text":"rust lang, open source, rust lang"}"##).expect("#RustLang #OpenSource"),
        ])
        .aliases(aliases![alias("hashtag-formatter", "Words into clean unique hashtags")]),
        Tool::new(
            "line-break-formatter",
            Category::Social,
            "Keep blank lines in Instagram and LinkedIn posts by filling them with an invisible character",
            params![TEXT_IN],
            line_break_formatter,
        )
        .examples(examples![
            example("Keep blank lines", r##"{"text":"Line one\n\nLine two"}"##).expect("Line one"),
        ])
        .aliases(aliases![alias("caption-formatter", "Format a caption so line breaks survive")]),
        Tool::new(
            "text-redact",
            Category::Security,
            "Mask emails, phone numbers, card numbers, IPs, URLs and custom words in text",
            params![
                TEXT_IN,
                crate::spec::list("kinds", "What to redact: emails, phones, cards, ips, urls, ssn")
                    .default("[]")
                    .item_len(20),
                crate::spec::list("words", "Extra words or phrases to redact").default("[]"),
                short("mask", "Replacement text").len(1, 50).default("[REDACTED]"),
            ],
            text_redact,
        )
        .examples(examples![
            example("Redact a file", r##"{"text_file":"{txt}"}"##).expect("[REDACTED]"),
            example("Redact names", r##"{"text":"Ask Ada or Linus","words":["Ada","Linus"],"mask":"***"}"##).expect("Ask *** or ***"),
        ])
        .aliases(aliases![alias("text-redactor", "Hide personal data in text")]),
    ]
}

const CASES: &[&str] = &[
    "camel",
    "pascal",
    "snake",
    "kebab",
    "constant",
    "dot",
    "path",
    "train",
    "lower",
    "upper",
    "title",
    "sentence",
    "alternating",
    "inverse",
];

fn lines(text: &str) -> Vec<&str> {
    text.lines().collect()
}

fn joined(lines: &[impl AsRef<str>], original: &str) -> String {
    let mut text = lines
        .iter()
        .map(AsRef::as_ref)
        .collect::<Vec<&str>>()
        .join("\n");
    if original.ends_with('\n') && !text.is_empty() {
        text.push('\n');
    }
    text
}

fn sentence_count(text: &str) -> usize {
    text.unicode_sentences()
        .filter(|sentence| sentence.chars().any(char::is_alphanumeric))
        .count()
}

fn syllables(word: &str) -> usize {
    let word = word.to_lowercase();
    let mut count = 0;
    let mut previous_vowel = false;
    for c in word.chars() {
        let vowel = matches!(c, 'a' | 'e' | 'i' | 'o' | 'u' | 'y');
        if vowel && !previous_vowel {
            count += 1;
        }
        previous_vowel = vowel;
    }
    if word.ends_with('e') && count > 1 && !word.ends_with("le") {
        count -= 1;
    }
    count.max(1)
}

fn duration(minutes: f64) -> String {
    let seconds = (minutes * 60.0).round() as u64;
    if seconds < 60 {
        format!("{seconds} sec")
    } else {
        format!("{} min {} sec", seconds / 60, seconds % 60)
    }
}

fn text_stats(args: &Args) -> Result<Output> {
    let text = args.str("text")?;
    let words: Vec<&str> = text.unicode_words().collect();
    let characters = text.graphemes(true).count();
    let no_spaces = text
        .graphemes(true)
        .filter(|g| !g.chars().all(char::is_whitespace))
        .count();
    let all_lines = lines(text);
    let blank = all_lines
        .iter()
        .filter(|line| line.trim().is_empty())
        .count();
    let longest = all_lines
        .iter()
        .map(|line| line.chars().count())
        .max()
        .unwrap_or(0);
    let paragraphs = text
        .split("\n\n")
        .filter(|block| !block.trim().is_empty())
        .count();
    let sentences = sentence_count(text);
    let wpm = args.f64("wpm").unwrap_or(238.0);
    let reading = words.len() as f64 / wpm;
    let speaking = words.len() as f64 / 150.0;
    let syllable_total: usize = words.iter().map(|word| syllables(word)).sum();
    let flesch = if words.is_empty() || sentences == 0 {
        None
    } else {
        let wps = words.len() as f64 / sentences as f64;
        let spw = syllable_total as f64 / words.len() as f64;
        Some(((206.835 - 1.015 * wps - 84.6 * spw) * 10.0).round() / 10.0)
    };
    let unique: HashSet<String> = words.iter().map(|word| word.to_lowercase()).collect();
    let data = json!({
        "words": words.len(),
        "unique_words": unique.len(),
        "characters": characters,
        "characters_no_spaces": no_spaces,
        "bytes": text.len(),
        "lines": all_lines.len(),
        "blank_lines": blank,
        "longest_line": longest,
        "sentences": sentences,
        "paragraphs": paragraphs,
        "average_words_per_sentence": if sentences == 0 { 0.0 } else { ((words.len() as f64 / sentences as f64) * 10.0).round() / 10.0 },
        "reading_time": duration(reading),
        "reading_seconds": (reading * 60.0).round(),
        "speaking_time": duration(speaking),
        "speaking_seconds": (speaking * 60.0).round(),
        "flesch_reading_ease": flesch,
    });
    let mut out = String::new();
    for (key, value) in data.as_object().into_iter().flatten() {
        let _ = writeln!(
            out,
            "{key}: {}",
            value
                .as_str()
                .map_or_else(|| value.to_string(), str::to_owned)
        );
    }
    Ok(Output::with(out, data))
}

fn sentence_case(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut start = true;
    for c in text.chars() {
        if start && c.is_alphabetic() {
            out.extend(c.to_uppercase());
            start = false;
        } else {
            out.extend(c.to_lowercase());
        }
        if matches!(c, '.' | '!' | '?' | '\n') {
            start = true;
        }
    }
    out
}

fn convert_case(text: &str, to: &str) -> String {
    let per_line =
        |convert: &dyn Fn(&str) -> String| text.lines().map(convert).collect::<Vec<_>>().join("\n");
    match to {
        "camel" => per_line(&|line| line.to_lower_camel_case()),
        "pascal" => per_line(&|line| line.to_upper_camel_case()),
        "snake" => per_line(&|line| line.to_snake_case()),
        "kebab" => per_line(&|line| line.to_kebab_case()),
        "constant" => per_line(&|line| line.to_shouty_snake_case()),
        "dot" => per_line(&|line| line.to_snake_case().replace('_', ".")),
        "path" => per_line(&|line| line.to_snake_case().replace('_', "/")),
        "train" => per_line(&|line| line.to_train_case()),
        "lower" => text.to_lowercase(),
        "upper" => text.to_uppercase(),
        "title" => per_line(&|line| line.to_title_case()),
        "sentence" => sentence_case(text),
        "alternating" => {
            let mut upper = false;
            text.chars()
                .map(|c| {
                    if c.is_alphabetic() {
                        upper = !upper;
                        if upper {
                            c.to_lowercase().collect::<String>()
                        } else {
                            c.to_uppercase().collect::<String>()
                        }
                    } else {
                        c.to_string()
                    }
                })
                .collect()
        }
        _ => text
            .chars()
            .map(|c| {
                if c.is_uppercase() {
                    c.to_lowercase().collect::<String>()
                } else {
                    c.to_uppercase().collect::<String>()
                }
            })
            .collect(),
    }
}

fn case(args: &Args) -> Result<Output> {
    Ok(Output::text(convert_case(
        args.str("text")?,
        args.str("to")?,
    )))
}

fn dedupe_lines(args: &Args) -> Result<Output> {
    let text = args.str("text")?;
    let ignore_case = args.bool("ignore_case");
    let trim = args.bool("trim");
    let mut seen = HashSet::new();
    let all = lines(text);
    let kept: Vec<&str> = all
        .iter()
        .copied()
        .filter(|line| {
            let mut key = if trim {
                line.trim().to_owned()
            } else {
                (*line).to_owned()
            };
            if ignore_case {
                key = key.to_lowercase();
            }
            seen.insert(key)
        })
        .collect();
    let removed = all.len() - kept.len();
    Ok(Output::with(
        joined(&kept, text),
        json!({ "result": joined(&kept, text), "removed": removed, "kept": kept.len() }),
    ))
}

fn natural_key(text: &str) -> Vec<(String, u128)> {
    let mut parts = Vec::new();
    let mut letters = String::new();
    let mut digits = String::new();
    for c in text.chars() {
        if c.is_ascii_digit() {
            digits.push(c);
        } else {
            if !digits.is_empty() {
                parts.push((
                    std::mem::take(&mut letters),
                    digits.parse().unwrap_or(u128::MAX),
                ));
                digits.clear();
            }
            letters.push(c);
        }
    }
    parts.push((letters, digits.parse().unwrap_or(0)));
    parts
}

fn leading_number(text: &str) -> f64 {
    static NUMBER: std::sync::LazyLock<Option<Regex>> = std::sync::LazyLock::new(|| {
        Regex::new(r"[-+]?\d[\d,]*(?:\.\d+)?(?:[eE][-+]?\d+)?|[-+]?\.\d+").ok()
    });
    NUMBER
        .as_ref()
        .and_then(|re| {
            re.find(text)
                .and_then(|found| found.as_str().replace(',', "").parse().ok())
        })
        .unwrap_or(f64::INFINITY)
}

fn sort_lines(args: &Args) -> Result<Output> {
    let text = args.str("text")?;
    let ignore_case = args.bool("ignore_case");
    let mut all: Vec<String> = text.lines().map(str::to_owned).collect();
    let key = |line: &String| {
        if ignore_case {
            line.to_lowercase()
        } else {
            line.clone()
        }
    };
    match args.str("order")? {
        "alpha" => all.sort_by_key(key),
        "numeric" => {
            let mut keyed: Vec<(f64, String)> = all
                .drain(..)
                .map(|line| (leading_number(&line), line))
                .collect();
            keyed.sort_by(|a, b| a.0.total_cmp(&b.0));
            all = keyed.into_iter().map(|(_, line)| line).collect();
        }
        "length" => all.sort_by(|a, b| {
            a.chars()
                .count()
                .cmp(&b.chars().count())
                .then_with(|| key(a).cmp(&key(b)))
        }),
        _ => all.sort_by_key(|line| natural_key(&key(line))),
    }
    if args.bool("reverse") {
        all.reverse();
    }
    if args.bool("unique") {
        all.dedup();
    }
    Ok(Output::text(joined(&all, text)))
}

fn reverse_lines(args: &Args) -> Result<Output> {
    let text = args.str("text")?;
    let mut all = lines(text);
    all.reverse();
    Ok(Output::text(joined(&all, text)))
}

fn reverse_text(args: &Args) -> Result<Output> {
    let text = args.str("text")?;
    let result = if args.str("by")? == "words" {
        text.lines()
            .map(|line| line.split_whitespace().rev().collect::<Vec<_>>().join(" "))
            .collect::<Vec<_>>()
            .join("\n")
    } else {
        text.graphemes(true).rev().collect()
    };
    Ok(Output::text(result))
}

fn remove_empty_lines(args: &Args) -> Result<Output> {
    let text = args.str("text")?;
    let kept: Vec<&str> = text
        .lines()
        .filter(|line| !line.trim().is_empty())
        .collect();
    Ok(Output::text(joined(&kept, text)))
}

fn shuffle_lines(args: &Args) -> Result<Output> {
    let text = args.str("text")?;
    let mut all = lines(text);
    all.shuffle(&mut rand::rng());
    Ok(Output::text(joined(&all, text)))
}

fn trim_whitespace(args: &Args) -> Result<Output> {
    let text = args.str("text")?;
    let side = args.str("side")?;
    let trimmed: Vec<&str> = text
        .lines()
        .map(|line| match side {
            "start" => line.trim_start(),
            "end" => line.trim_end(),
            _ => line.trim(),
        })
        .collect();
    Ok(Output::text(joined(&trimmed, text)))
}

fn remove_extra_spaces(args: &Args) -> Result<Output> {
    let text = args.str("text")?;
    let re = Regex::new(r"[ \t\u{00A0}]+")?;
    let cleaned: Vec<String> = text
        .lines()
        .map(|line| re.replace_all(line, " ").trim().to_owned())
        .collect();
    Ok(Output::text(joined(&cleaned, text)))
}

fn line_numbers(args: &Args) -> Result<Output> {
    let text = args.str("text")?;
    let result: Vec<String> = if args.str("mode")? == "remove" {
        let re = Regex::new(r"^\s*\d+(?:[.):\]|-]|\s)\s?")?;
        text.lines()
            .map(|line| re.replace(line, "").into_owned())
            .collect()
    } else {
        let start = args.int("start")?;
        let separator = args.str("separator")?;
        let count = text.lines().count() as i64;
        let width = (start + count).to_string().len();
        text.lines()
            .zip(start..)
            .map(|(line, number)| format!("{number:>width$}{separator}{line}"))
            .collect()
    };
    Ok(Output::text(joined(&result, text)))
}

fn extract_regex(kind: &str) -> Result<Regex> {
    let pattern = match kind {
        "urls" => r#"(?i)\b(?:https?://|www\.)[^\s<>"'`]+[^\s<>"'`.,;:!?)\]}]"#,
        "emails" => r"(?i)\b[a-z0-9._%+-]+@[a-z0-9.-]+\.[a-z]{2,}\b",
        "numbers" => r"[-+]?\d[\d,]*(?:\.\d+)?(?:[eE][-+]?\d+)?",
        "phones" => {
            r"(?:\+\d{1,3}[\s.-]?)?(?:\(\d{2,4}\)[\s.-]?)?\d{2,4}[\s.-]?\d{3,4}[\s.-]?\d{3,4}"
        }
        "hashtags" => r"(?:^|[^\w&])#(\w*[\p{L}_]\w*)",
        "mentions" => r"(?:^|[^\w.])@([A-Za-z0-9_](?:[A-Za-z0-9_.]*[A-Za-z0-9_])?)",
        _ => r"\b(?:(?:25[0-5]|2[0-4]\d|1?\d?\d)\.){3}(?:25[0-5]|2[0-4]\d|1?\d?\d)\b",
    };
    Ok(Regex::new(pattern)?)
}

fn extract_all(text: &str, kind: &str) -> Result<Vec<String>> {
    let re = extract_regex(kind)?;
    Ok(re
        .captures_iter(text)
        .filter_map(|captures| {
            let found = match kind {
                "hashtags" => captures.get(1).map(|m| format!("#{}", m.as_str())),
                "mentions" => captures.get(1).map(|m| format!("@{}", m.as_str())),
                _ => captures.get(0).map(|m| m.as_str().trim().to_owned()),
            }?;
            if kind == "phones" && found.chars().filter(char::is_ascii_digit).count() < 7 {
                return None;
            }
            Some(found)
        })
        .collect())
}

fn extract(args: &Args) -> Result<Output> {
    let kind = args.str("kind")?;
    let mut found = extract_all(args.str("text")?, kind)?;
    if args.bool("unique") {
        let mut seen = HashSet::new();
        found.retain(|item| seen.insert(item.to_lowercase()));
    }
    Ok(Output::with(
        found.join("\n"),
        json!({ "kind": kind, "count": found.len(), "items": found }),
    ))
}

fn text_diff(args: &Args) -> Result<Output> {
    let before = args.str("before")?;
    let after = args.str("after")?;
    let by = args.str("by")?;
    let algorithm = similar::TextDiff::configure()
        .algorithm(similar::Algorithm::Patience)
        .clone();
    let diff = match by {
        "words" => algorithm.diff_words(before, after),
        "chars" => algorithm.diff_chars(before, after),
        _ => algorithm.diff_lines(before, after),
    };
    let ratio = f64::from(diff.ratio());
    let mut added = 0;
    let mut removed = 0;
    for change in diff.iter_all_changes() {
        match change.tag() {
            similar::ChangeTag::Insert => added += 1,
            similar::ChangeTag::Delete => removed += 1,
            similar::ChangeTag::Equal => {}
        }
    }
    let text = if by == "lines" {
        diff.unified_diff()
            .context_radius(args.usize("context")?)
            .header("before", "after")
            .to_string()
    } else {
        let mut out = String::new();
        for change in diff.iter_all_changes() {
            match change.tag() {
                similar::ChangeTag::Insert => {
                    let _ = write!(out, "{{+{}+}}", change.value());
                }
                similar::ChangeTag::Delete => {
                    let _ = write!(out, "[-{}-]", change.value());
                }
                similar::ChangeTag::Equal => out.push_str(change.value()),
            }
        }
        out
    };
    let identical = added == 0 && removed == 0;
    let summary = if identical {
        "The texts are identical.".to_owned()
    } else {
        text.clone()
    };
    Ok(Output::with(
        summary,
        json!({
            "identical": identical,
            "added": added,
            "removed": removed,
            "similarity": (ratio * 1000.0).round() / 1000.0,
            "diff": text,
        }),
    ))
}

fn find_replace(args: &Args) -> Result<Output> {
    let text = args.str("text")?;
    let find = args.str("find")?;
    let replace = args.str("replace")?;
    let mut pattern = if args.bool("regex") {
        find.to_owned()
    } else {
        regex::escape(find)
    };
    if args.bool("whole_word") {
        pattern = format!(r"\b(?:{pattern})\b");
    }
    let re = RegexBuilder::new(&pattern)
        .case_insensitive(args.bool("ignore_case"))
        .size_limit(50 * 1024 * 1024)
        .build()
        .map_err(|error| crate::spec::Invalid(format!("`find` is not a valid pattern: {error}")))?;
    let count = re.find_iter(text).count();
    let result = if args.bool("regex") {
        re.replace_all(text, replace).into_owned()
    } else {
        re.replace_all(text, regex::NoExpand(replace)).into_owned()
    };
    Ok(Output::with(
        result.clone(),
        json!({ "result": result, "replacements": count }),
    ))
}

pub fn markdown_options() -> pulldown_cmark::Options {
    let mut options = pulldown_cmark::Options::empty();
    options.insert(pulldown_cmark::Options::ENABLE_TABLES);
    options.insert(pulldown_cmark::Options::ENABLE_FOOTNOTES);
    options.insert(pulldown_cmark::Options::ENABLE_STRIKETHROUGH);
    options.insert(pulldown_cmark::Options::ENABLE_TASKLISTS);
    options.insert(pulldown_cmark::Options::ENABLE_HEADING_ATTRIBUTES);
    options
}

pub fn markdown_html(markdown: &str) -> String {
    let parser = pulldown_cmark::Parser::new_ext(markdown, markdown_options());
    let mut html = String::new();
    pulldown_cmark::html::push_html(&mut html, parser);
    html
}

fn markdown_to_html(args: &Args) -> Result<Output> {
    let html = markdown_html(args.str("text")?);
    let result = if args.bool("document") {
        format!(
            "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<title>Document</title>\n<style>body{{max-width:46rem;margin:2rem auto;padding:0 1rem;font:16px/1.6 system-ui,sans-serif}}pre{{overflow:auto;padding:1rem;background:#f5f5f5}}table{{border-collapse:collapse}}td,th{{border:1px solid #ddd;padding:.4rem}}</style>\n</head>\n<body>\n{html}</body>\n</html>\n"
        )
    } else {
        html
    };
    Ok(Output::text(result))
}

fn rtf_to_markdown(args: &Args) -> Result<Output> {
    let markdown = super::rtf::to_markdown(args.str("text")?).ok_or_else(|| {
        crate::spec::unsupported("this is not an RTF document: RTF starts with {\\rtf")
    })?;
    Ok(Output::text(markdown))
}

fn html_to_markdown(args: &Args) -> Result<Output> {
    let markdown = htmd::convert(args.str("text")?).context("failed to convert the HTML")?;
    Ok(Output::text(markdown))
}

fn anchor(title: &str) -> String {
    title
        .to_lowercase()
        .chars()
        .filter_map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' {
                Some(c)
            } else if c == ' ' {
                Some('-')
            } else {
                None
            }
        })
        .collect()
}

fn markdown_toc(args: &Args) -> Result<Output> {
    use pulldown_cmark::{Event, Parser, Tag, TagEnd};
    let min = args.int("min_level")?;
    let max = args.int("max_level")?;
    let mut entries: Vec<(i64, String)> = Vec::new();
    let mut current: Option<(i64, String)> = None;
    for event in Parser::new_ext(args.str("text")?, markdown_options()) {
        match event {
            Event::Start(Tag::Heading { level, .. }) => {
                current = Some((level as i64, String::new()));
            }
            Event::Text(text) | Event::Code(text) => {
                if let Some((_, title)) = current.as_mut() {
                    title.push_str(&text);
                }
            }
            Event::End(TagEnd::Heading(_)) => {
                if let Some(entry) = current.take() {
                    entries.push(entry);
                }
            }
            _ => {}
        }
    }
    let mut counts: HashMap<String, usize> = HashMap::new();
    let mut out = String::new();
    let mut items = Vec::new();
    for (level, title) in entries {
        let base = anchor(&title);
        let seen = counts.entry(base.clone()).or_insert(0);
        let slug = if *seen == 0 {
            base.clone()
        } else {
            format!("{base}-{seen}")
        };
        *seen += 1;
        if level < min || level > max {
            continue;
        }
        let indent = "  ".repeat(usize::try_from(level - min).unwrap_or(0));
        let _ = writeln!(out, "{indent}- [{title}](#{slug})");
        items.push(json!({ "level": level, "title": title, "anchor": slug }));
    }
    Ok(Output::with(
        out.clone(),
        json!({ "toc": out, "headings": items }),
    ))
}

fn markdown_format(args: &Args) -> Result<Output> {
    let parser = pulldown_cmark::Parser::new_ext(args.str("text")?, markdown_options());
    let mut out = String::new();
    drop(
        pulldown_cmark_to_cmark::cmark(parser, &mut out, markdown_options())
            .map_err(|error| anyhow::anyhow!("failed to write Markdown: {error}"))?,
    );
    if !out.ends_with('\n') {
        out.push('\n');
    }
    Ok(Output::text(out))
}

fn text_clean(args: &Args) -> Result<Output> {
    let raw = args.str("text")?.replace("\r\n", "\n").replace('\r', "\n");
    let cleaned: String = raw
        .chars()
        .filter_map(|c| match c {
            '\u{200b}' | '\u{200c}' | '\u{200d}' | '\u{2060}' | '\u{feff}' | '\u{ad}' => None,
            '\u{a0}' | '\u{2007}' | '\u{202f}' | '\t' => Some(' '),
            c if c.is_control() && c != '\n' => None,
            c => Some(c),
        })
        .collect();
    let cleaned = if args.bool("straight_quotes") {
        cleaned
            .chars()
            .map(|c| match c {
                '\u{2018}' | '\u{2019}' | '\u{201a}' | '\u{201b}' => '\'',
                '\u{201c}' | '\u{201d}' | '\u{201e}' | '\u{201f}' => '"',
                other => other,
            })
            .collect()
    } else {
        cleaned
    };
    let spaces = Regex::new(" {2,}")?;
    let lines: Vec<String> = cleaned
        .lines()
        .map(|line| spaces.replace_all(line.trim(), " ").into_owned())
        .collect();
    let mut paragraphs: Vec<Vec<String>> = vec![Vec::new()];
    for line in lines {
        if line.is_empty() {
            if paragraphs
                .last()
                .is_some_and(|paragraph| !paragraph.is_empty())
            {
                paragraphs.push(Vec::new());
            }
        } else if let Some(paragraph) = paragraphs.last_mut() {
            paragraph.push(line);
        }
    }
    paragraphs.retain(|paragraph| !paragraph.is_empty());
    let separator = if args.bool("remove_blank_lines") {
        "\n"
    } else {
        "\n\n"
    };
    let joiner = if args.bool("join_lines") { " " } else { "\n" };
    let result = paragraphs
        .iter()
        .map(|paragraph| paragraph.join(joiner))
        .collect::<Vec<_>>()
        .join(separator);
    let removed = args
        .str("text")?
        .chars()
        .count()
        .saturating_sub(result.chars().count());
    Ok(Output::with(
        result.clone(),
        json!({ "result": result, "characters_removed": removed, "paragraphs": paragraphs.len() }),
    ))
}

fn markdown_links(args: &Args) -> Result<Output> {
    use pulldown_cmark::{Event, Parser, Tag};
    let mut items = Vec::new();
    for event in Parser::new_ext(args.str("text")?, markdown_options()) {
        match event {
            Event::Start(Tag::Link {
                dest_url, title, ..
            }) => {
                items.push(json!({ "kind": "link", "url": dest_url.to_string(), "title": title.to_string() }));
            }
            Event::Start(Tag::Image {
                dest_url, title, ..
            }) => {
                items.push(json!({ "kind": "image", "url": dest_url.to_string(), "title": title.to_string() }));
            }
            _ => {}
        }
    }
    let text: Vec<String> = items
        .iter()
        .map(|item| {
            format!(
                "{}\t{}",
                item["kind"].as_str().unwrap_or_default(),
                item["url"].as_str().unwrap_or_default()
            )
        })
        .collect();
    Ok(Output::with(
        text.join("\n"),
        json!({ "count": items.len(), "links": items }),
    ))
}

const STOP_WORDS: &[&str] = &[
    "a", "about", "after", "all", "also", "am", "an", "and", "any", "are", "as", "at", "be",
    "because", "been", "but", "by", "can", "could", "did", "do", "does", "for", "from", "had",
    "has", "have", "he", "her", "him", "his", "how", "i", "if", "in", "into", "is", "it", "its",
    "just", "me", "my", "no", "not", "of", "on", "one", "or", "our", "out", "she", "so", "some",
    "than", "that", "the", "their", "them", "then", "there", "these", "they", "this", "to", "up",
    "us", "was", "we", "were", "what", "when", "which", "who", "will", "with", "would", "you",
    "your",
];

fn word_frequency(args: &Args) -> Result<Output> {
    let include = args.bool("include_stop_words");
    let mut counts: HashMap<String, usize> = HashMap::new();
    let mut total = 0;
    for word in args.str("text")?.unicode_words() {
        let word = word.to_lowercase();
        total += 1;
        if !include && STOP_WORDS.contains(&word.as_str()) {
            continue;
        }
        *counts.entry(word).or_insert(0) += 1;
    }
    let mut sorted: Vec<(String, usize)> = counts.into_iter().collect();
    sorted.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    sorted.truncate(args.usize("top")?);
    let mut out = String::new();
    for (word, count) in &sorted {
        let _ = writeln!(out, "{count:>6}  {word}");
    }
    let items: Vec<Value> = sorted
        .iter()
        .map(|(word, count)| json!({ "word": word, "count": count, "share": (*count as f64 / total.max(1) as f64 * 10000.0).round() / 100.0 }))
        .collect();
    Ok(Output::with(
        out,
        json!({ "total_words": total, "words": items }),
    ))
}

fn duplicate_words(args: &Args) -> Result<Output> {
    let text = args.str("text")?;
    let mut items = Vec::new();
    let words: Vec<(usize, &str)> = text.unicode_word_indices().collect();
    for pair in words.windows(2) {
        if let [(start, first), (_, second)] = pair {
            if first.to_lowercase() == second.to_lowercase() {
                let line = text
                    .get(..*start)
                    .map_or(1, |head| head.matches('\n').count() + 1);
                items.push(json!({ "word": first, "line": line, "offset": start }));
            }
        }
    }
    let out = if items.is_empty() {
        "No doubled words found.".to_owned()
    } else {
        items
            .iter()
            .map(|item| {
                format!(
                    "line {}: \"{} {}\"",
                    item["line"],
                    item["word"].as_str().unwrap_or_default(),
                    item["word"].as_str().unwrap_or_default()
                )
            })
            .collect::<Vec<_>>()
            .join("\n")
    };
    Ok(Output::with(
        out,
        json!({ "count": items.len(), "doubles": items }),
    ))
}

fn repeated_phrases(args: &Args) -> Result<Output> {
    let min = args.usize("min_words")?;
    let max = args.usize("max_words")?.max(min);
    let words: Vec<String> = args
        .str("text")?
        .unicode_words()
        .map(str::to_lowercase)
        .collect();
    let mut counts: HashMap<String, usize> = HashMap::new();
    for size in min..=max {
        for window in words.windows(size) {
            *counts.entry(window.join(" ")).or_insert(0) += 1;
        }
    }
    let mut repeated: Vec<(String, usize)> =
        counts.into_iter().filter(|(_, count)| *count > 1).collect();
    repeated.sort_by(|a, b| {
        b.1.cmp(&a.1)
            .then_with(|| b.0.split(' ').count().cmp(&a.0.split(' ').count()))
            .then_with(|| a.0.cmp(&b.0))
    });
    let kept: Vec<(String, usize)> = repeated
        .iter()
        .filter(|(phrase, count)| {
            !repeated.iter().any(|(longer, other)| {
                other == count && longer.len() > phrase.len() && longer.contains(phrase.as_str())
            })
        })
        .take(200)
        .cloned()
        .collect();
    let mut out = String::new();
    for (phrase, count) in &kept {
        let _ = writeln!(out, "{count:>4}x  {phrase}");
    }
    if kept.is_empty() {
        out.push_str("No repeated phrases found.");
    }
    let items: Vec<Value> = kept
        .iter()
        .map(|(phrase, count)| json!({ "phrase": phrase, "count": count }))
        .collect();
    Ok(Output::with(out, json!({ "phrases": items })))
}

pub fn decode_entities(text: &str) -> String {
    let re = Regex::new(r"&(#x[0-9a-fA-F]+|#\d+|[a-zA-Z][a-zA-Z0-9]*);").ok();
    let Some(re) = re else {
        return text.to_owned();
    };
    re.replace_all(text, |captures: &regex::Captures<'_>| {
        let body = captures.get(1).map_or("", |m| m.as_str());
        let decoded = if let Some(hex) = body.strip_prefix("#x").or_else(|| body.strip_prefix("#X"))
        {
            u32::from_str_radix(hex, 16).ok().and_then(char::from_u32)
        } else if let Some(decimal) = body.strip_prefix('#') {
            decimal.parse().ok().and_then(char::from_u32)
        } else {
            named_entity(body)
        };
        decoded.map_or_else(
            || captures.get(0).map_or("", |m| m.as_str()).to_owned(),
            |c| c.to_string(),
        )
    })
    .into_owned()
}

fn named_entity(name: &str) -> Option<char> {
    Some(match name {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        "nbsp" => '\u{a0}',
        "copy" => '\u{a9}',
        "reg" => '\u{ae}',
        "trade" => '\u{2122}',
        "hellip" => '\u{2026}',
        "mdash" => '\u{2014}',
        "ndash" => '\u{2013}',
        "lsquo" => '\u{2018}',
        "rsquo" => '\u{2019}',
        "ldquo" => '\u{201c}',
        "rdquo" => '\u{201d}',
        "bull" => '\u{2022}',
        "middot" => '\u{b7}',
        "deg" => '\u{b0}',
        "euro" => '\u{20ac}',
        "pound" => '\u{a3}',
        "yen" => '\u{a5}',
        "cent" => '\u{a2}',
        "sect" => '\u{a7}',
        "para" => '\u{b6}',
        "times" => '\u{d7}',
        "divide" => '\u{f7}',
        "laquo" => '\u{ab}',
        "raquo" => '\u{bb}',
        _ => return None,
    })
}

fn strip_html(args: &Args) -> Result<Output> {
    let text = args.str("text")?;
    let blocks = Regex::new(
        r"(?is)<(script|style|head|noscript)\b.*?</\s*(script|style|head|noscript)\s*>",
    )?;
    let breaks = Regex::new(r"(?i)<\s*(br|/p|/div|/li|/h[1-6]|/tr|/blockquote)\b[^>]*>")?;
    let tags = Regex::new(r"(?s)<!--.*?-->|<[^>]+>")?;
    let spaces = Regex::new(r"[ \t]+")?;
    let blank = Regex::new(r"\n{3,}")?;
    let cleaned = blocks.replace_all(text, "");
    let cleaned = breaks.replace_all(&cleaned, "\n");
    let cleaned = tags.replace_all(&cleaned, "");
    let cleaned = decode_entities(&cleaned);
    let cleaned = spaces.replace_all(&cleaned, " ");
    let cleaned: Vec<&str> = cleaned.lines().map(str::trim).collect();
    let cleaned = blank
        .replace_all(&cleaned.join("\n"), "\n\n")
        .trim()
        .to_owned();
    Ok(Output::text(cleaned))
}

fn quotes(args: &Args) -> Result<Output> {
    let text = args.str("text")?;
    let result = if args.str("to")? == "straight" {
        text.chars()
            .map(|c| match c {
                '\u{2018}' | '\u{2019}' | '\u{201a}' | '\u{201b}' | '\u{2032}' => '\'',
                '\u{201c}' | '\u{201d}' | '\u{201e}' | '\u{201f}' | '\u{2033}' | '\u{ab}'
                | '\u{bb}' => '"',
                other => other,
            })
            .collect()
    } else {
        let mut out = String::with_capacity(text.len());
        let mut previous = ' ';
        for c in text.chars() {
            let opening = previous.is_whitespace() || "([{-\u{2014}".contains(previous);
            out.push(match (c, opening) {
                ('"', true) => '\u{201c}',
                ('"', false) => '\u{201d}',
                ('\'', true) => '\u{2018}',
                ('\'', false) => '\u{2019}',
                (other, _) => other,
            });
            previous = c;
        }
        out
    };
    Ok(Output::text(result))
}

const FANCY: &[&str] = &[
    "all",
    "bold",
    "italic",
    "bold-italic",
    "script",
    "bold-script",
    "fraktur",
    "double-struck",
    "sans",
    "sans-bold",
    "sans-italic",
    "monospace",
    "circled",
    "squared",
    "fullwidth",
    "small-caps",
    "upside-down",
    "strikethrough",
    "underline",
];

fn offset_char(base: u32, index: u32) -> Option<char> {
    char::from_u32(base + index)
}

fn math_char(
    c: char,
    upper: u32,
    lower: u32,
    digits: Option<u32>,
    exceptions: &[(char, char)],
) -> char {
    if let Some((_, mapped)) = exceptions.iter().find(|(from, _)| *from == c) {
        return *mapped;
    }
    let code = c as u32;
    let mapped = if c.is_ascii_uppercase() {
        offset_char(upper, code - 'A' as u32)
    } else if c.is_ascii_lowercase() {
        offset_char(lower, code - 'a' as u32)
    } else if c.is_ascii_digit() {
        digits.and_then(|base| offset_char(base, code - '0' as u32))
    } else {
        None
    };
    mapped.unwrap_or(c)
}

const SMALL_CAPS: &str = "ᴀʙᴄᴅᴇꜰɢʜɪᴊᴋʟᴍɴᴏᴘǫʀꜱᴛᴜᴠᴡxʏᴢ";

fn upside_down(c: char) -> char {
    const FROM: &str =
        "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789.,'\"?!()[]{}<>&_;";
    const TO: &str =
        "ɐqɔpǝɟƃɥᴉɾʞlɯuodbɹsʇnʌʍxʎz∀qƆpƎℲפHIſʞ˥WNOԀQɹS┴∩ΛMX⅄Z0ƖᄅƐㄣϛ9ㄥ86˙'„,¿¡)(][}{><⅋‾؛";
    FROM.chars()
        .position(|from| from == c)
        .and_then(|index| TO.chars().nth(index))
        .unwrap_or(c)
}

fn style(text: &str, style: &str) -> String {
    let map = |f: &dyn Fn(char) -> char| text.chars().map(f).collect::<String>();
    match style {
        "bold" => map(&|c| math_char(c, 0x1D400, 0x1D41A, Some(0x1D7CE), &[])),
        "italic" => map(&|c| math_char(c, 0x1D434, 0x1D44E, None, &[('h', '\u{210E}')])),
        "bold-italic" => map(&|c| math_char(c, 0x1D468, 0x1D482, None, &[])),
        "script" => map(&|c| {
            math_char(
                c,
                0x1D49C,
                0x1D4B6,
                None,
                &[
                    ('B', '\u{212C}'),
                    ('E', '\u{2130}'),
                    ('F', '\u{2131}'),
                    ('H', '\u{210B}'),
                    ('I', '\u{2110}'),
                    ('L', '\u{2112}'),
                    ('M', '\u{2133}'),
                    ('R', '\u{211B}'),
                    ('e', '\u{212F}'),
                    ('g', '\u{210A}'),
                    ('o', '\u{2134}'),
                ],
            )
        }),
        "bold-script" => map(&|c| math_char(c, 0x1D4D0, 0x1D4EA, None, &[])),
        "fraktur" => map(&|c| {
            math_char(
                c,
                0x1D504,
                0x1D51E,
                None,
                &[
                    ('C', '\u{212D}'),
                    ('H', '\u{210C}'),
                    ('I', '\u{2111}'),
                    ('R', '\u{211C}'),
                    ('Z', '\u{2128}'),
                ],
            )
        }),
        "double-struck" => map(&|c| {
            math_char(
                c,
                0x1D538,
                0x1D552,
                Some(0x1D7D8),
                &[
                    ('C', '\u{2102}'),
                    ('H', '\u{210D}'),
                    ('N', '\u{2115}'),
                    ('P', '\u{2119}'),
                    ('Q', '\u{211A}'),
                    ('R', '\u{211D}'),
                    ('Z', '\u{2124}'),
                ],
            )
        }),
        "sans" => map(&|c| math_char(c, 0x1D5A0, 0x1D5BA, Some(0x1D7E2), &[])),
        "sans-bold" => map(&|c| math_char(c, 0x1D5D4, 0x1D5EE, Some(0x1D7EC), &[])),
        "sans-italic" => map(&|c| math_char(c, 0x1D608, 0x1D622, None, &[])),
        "monospace" => map(&|c| math_char(c, 0x1D670, 0x1D68A, Some(0x1D7F6), &[])),
        "circled" => map(&|c| {
            if c == '0' {
                '\u{24EA}'
            } else if ('1'..='9').contains(&c) {
                offset_char(0x2460, c as u32 - '1' as u32).unwrap_or(c)
            } else {
                math_char(c, 0x24B6, 0x24D0, None, &[])
            }
        }),
        "squared" => map(&|c| math_char(c.to_ascii_uppercase(), 0x1F130, 0x1F130, None, &[])),
        "fullwidth" => map(&|c| match c {
            ' ' => '\u{3000}',
            '!'..='~' => offset_char(0xFF01, c as u32 - '!' as u32).unwrap_or(c),
            other => other,
        }),
        "small-caps" => map(&|c| {
            if c.is_ascii_lowercase() {
                SMALL_CAPS
                    .chars()
                    .nth((c as u32 - 'a' as u32) as usize)
                    .unwrap_or(c)
            } else {
                c
            }
        }),
        "upside-down" => text.chars().rev().map(upside_down).collect(),
        "strikethrough" => text.chars().flat_map(|c| [c, '\u{0336}']).collect(),
        _ => text.chars().flat_map(|c| [c, '\u{0332}']).collect(),
    }
}

fn fancy_text(args: &Args) -> Result<Output> {
    let text = args.str("text")?;
    let chosen = args.str("style")?;
    if chosen != "all" {
        let result = style(text, chosen);
        return Ok(Output::with(
            result.clone(),
            json!({ "style": chosen, "result": result }),
        ));
    }
    let mut out = String::new();
    let mut data = serde_json::Map::new();
    for name in FANCY.iter().skip(1) {
        let result = style(text, name);
        let _ = writeln!(out, "{name:<14} {result}");
        drop(data.insert((*name).to_owned(), Value::String(result)));
    }
    Ok(Output::with(out, Value::Object(data)))
}

fn plain_text(args: &Args) -> Result<Output> {
    let text = args.str("text")?;
    let result: String = text
        .nfkc()
        .filter(|c| !matches!(c, '\u{0332}' | '\u{0336}' | '\u{0335}' | '\u{0338}'))
        .map(|c| {
            SMALL_CAPS
                .chars()
                .position(|small| small == c && c != 'x')
                .and_then(|index| char::from_u32('a' as u32 + index as u32))
                .unwrap_or(c)
        })
        .collect();
    Ok(Output::text(result))
}

fn whitespace_visualizer(args: &Args) -> Result<Output> {
    let text = args.str("text")?;
    let mut out = String::with_capacity(text.len() * 2);
    let mut counts: HashMap<&'static str, usize> = HashMap::new();
    for c in text.chars() {
        let (shown, name): (String, Option<&'static str>) = match c {
            ' ' => ("\u{b7}".to_owned(), Some("space")),
            '\t' => ("\u{2192}\t".to_owned(), Some("tab")),
            '\n' => ("\u{b6}\n".to_owned(), Some("newline")),
            '\r' => ("\u{240d}".to_owned(), Some("carriage return")),
            '\u{a0}' => ("\u{237d}".to_owned(), Some("no-break space")),
            '\u{200b}' => ("<ZWSP>".to_owned(), Some("zero-width space")),
            '\u{200c}' => ("<ZWNJ>".to_owned(), Some("zero-width non-joiner")),
            '\u{200d}' => ("<ZWJ>".to_owned(), Some("zero-width joiner")),
            '\u{feff}' => ("<BOM>".to_owned(), Some("byte order mark")),
            '\u{2060}' => ("<WJ>".to_owned(), Some("word joiner")),
            c if c.is_whitespace() => (format!("<U+{:04X}>", c as u32), Some("other whitespace")),
            c if c.is_control() => (format!("<U+{:04X}>", c as u32), Some("control character")),
            c => (c.to_string(), None),
        };
        if let Some(name) = name {
            *counts.entry(name).or_insert(0) += 1;
        }
        out.push_str(&shown);
    }
    let mut sorted: Vec<(&str, usize)> = counts.into_iter().collect();
    sorted.sort_unstable();
    let counts_json: serde_json::Map<String, Value> = sorted
        .iter()
        .map(|(name, count)| ((*name).to_owned(), Value::from(*count)))
        .collect();
    Ok(Output::with(
        out.clone(),
        json!({ "visible": out, "counts": counts_json }),
    ))
}

fn lorem_ipsum(args: &Args) -> Result<Output> {
    let count = args.usize("count")?;
    let result = match args.str("unit")? {
        "words" => lipsum::lipsum(count),
        "sentences" => (0..count)
            .map(|index| {
                let mut sentence = if index == 0 {
                    lipsum::lipsum(12)
                } else {
                    lipsum::lipsum_words(8 + index % 7)
                };
                if !sentence.ends_with('.') {
                    sentence = sentence
                        .trim_end_matches([',', ';', ':', '?', '!'])
                        .to_owned()
                        + ".";
                }
                let mut chars = sentence.chars();
                chars.next().map_or_else(String::new, |first| {
                    first.to_uppercase().chain(chars).collect()
                })
            })
            .collect::<Vec<_>>()
            .join(" "),
        _ => (0..count)
            .map(|index| {
                if index == 0 {
                    lipsum::lipsum(60)
                } else {
                    lipsum::lipsum_words(50 + index % 20)
                }
            })
            .collect::<Vec<_>>()
            .join("\n\n"),
    };
    Ok(Output::text(result))
}

pub fn slugify(text: &str, separator: &str) -> String {
    let mut out = String::new();
    let mut pending = false;
    for c in text.nfkd() {
        if c.is_ascii_alphanumeric() {
            if pending && !out.is_empty() {
                out.push_str(separator);
            }
            pending = false;
            out.push(c.to_ascii_lowercase());
        } else if c.is_alphanumeric()
            && !c.is_ascii()
            && !unicode_normalization::char::is_combining_mark(c)
        {
            if pending && !out.is_empty() {
                out.push_str(separator);
            }
            pending = false;
            out.extend(c.to_lowercase());
        } else if !unicode_normalization::char::is_combining_mark(c) && c != '\'' && c != '\u{2019}'
        {
            pending = true;
        }
    }
    out
}

fn slug(args: &Args) -> Result<Output> {
    let separator = args.str("separator")?;
    let mut result = slugify(args.str("text")?, separator);
    let max = args.usize("max_length")?;
    if max > 0 && result.chars().count() > max {
        result = result.chars().take(max).collect::<String>();
        let trimmed = result.trim_end_matches(separator).len();
        result.truncate(trimmed);
    }
    Ok(Output::text(result))
}

fn rot13(args: &Args) -> Result<Output> {
    let shift = u8::try_from(args.int("shift")?)?;
    let result: String = args
        .str("text")?
        .chars()
        .map(|c| {
            let base = if c.is_ascii_lowercase() {
                b'a'
            } else if c.is_ascii_uppercase() {
                b'A'
            } else {
                return c;
            };
            char::from((c as u8 - base + shift) % 26 + base)
        })
        .collect();
    Ok(Output::text(result))
}

const MORSE: &[(char, &str)] = &[
    ('A', ".-"),
    ('B', "-..."),
    ('C', "-.-."),
    ('D', "-.."),
    ('E', "."),
    ('F', "..-."),
    ('G', "--."),
    ('H', "...."),
    ('I', ".."),
    ('J', ".---"),
    ('K', "-.-"),
    ('L', ".-.."),
    ('M', "--"),
    ('N', "-."),
    ('O', "---"),
    ('P', ".--."),
    ('Q', "--.-"),
    ('R', ".-."),
    ('S', "..."),
    ('T', "-"),
    ('U', "..-"),
    ('V', "...-"),
    ('W', ".--"),
    ('X', "-..-"),
    ('Y', "-.--"),
    ('Z', "--.."),
    ('0', "-----"),
    ('1', ".----"),
    ('2', "..---"),
    ('3', "...--"),
    ('4', "....-"),
    ('5', "....."),
    ('6', "-...."),
    ('7', "--..."),
    ('8', "---.."),
    ('9', "----."),
    ('.', ".-.-.-"),
    (',', "--..--"),
    ('?', "..--.."),
    ('\'', ".----."),
    ('!', "-.-.--"),
    ('/', "-..-."),
    ('(', "-.--."),
    (')', "-.--.-"),
    ('&', ".-..."),
    (':', "---..."),
    (';', "-.-.-."),
    ('=', "-...-"),
    ('+', ".-.-."),
    ('-', "-....-"),
    ('_', "..--.-"),
    ('"', ".-..-."),
    ('$', "...-..-"),
    ('@', ".--.-."),
];

fn morse_code(args: &Args) -> Result<Output> {
    let text = args.str("text")?;
    let looks_like_morse = text
        .chars()
        .all(|c| matches!(c, '.' | '-' | ' ' | '/' | '\n' | '\t' | '|'));
    let decode = match args.str("direction")? {
        "encode" => false,
        "decode" => true,
        _ => looks_like_morse,
    };
    let result = if decode {
        text.split(['/', '|', '\n'])
            .map(|word| {
                word.split_whitespace()
                    .map(|code| {
                        MORSE
                            .iter()
                            .find(|(_, morse)| *morse == code)
                            .map_or('?', |(letter, _)| *letter)
                    })
                    .collect::<String>()
            })
            .filter(|word| !word.is_empty())
            .collect::<Vec<_>>()
            .join(" ")
    } else {
        text.split_whitespace()
            .map(|word| {
                word.chars()
                    .filter_map(|c| {
                        let upper = c.to_ascii_uppercase();
                        MORSE
                            .iter()
                            .find(|(letter, _)| *letter == upper)
                            .map(|(_, code)| *code)
                    })
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .collect::<Vec<_>>()
            .join(" / ")
    };
    Ok(Output::with(
        result.clone(),
        json!({ "direction": if decode { "decode" } else { "encode" }, "result": result }),
    ))
}

fn x_weight(text: &str) -> usize {
    let urls = extract_regex("urls").ok();
    let mut stripped = text.to_owned();
    let mut weight = 0;
    if let Some(re) = urls {
        weight += re.find_iter(text).count() * 23;
        stripped = re.replace_all(text, "").into_owned();
    }
    for c in stripped.nfc() {
        let code = c as u32;
        let light = code <= 0x10FF
            || (0x2000..=0x200D).contains(&code)
            || (0x2010..=0x201F).contains(&code)
            || (0x2032..=0x2037).contains(&code);
        weight += if light { 1 } else { 2 };
    }
    weight
}

const PLATFORMS: &[(&str, &str, usize)] = &[
    ("x", "X post", 280),
    ("threads", "Threads post", 500),
    ("bluesky", "Bluesky post", 300),
    ("mastodon", "Mastodon post", 500),
    ("instagram", "Instagram caption", 2200),
    ("linkedin", "LinkedIn post", 3000),
    ("tiktok", "TikTok caption", 4000),
    ("facebook", "Facebook post", 63206),
    ("youtube-title", "YouTube title", 100),
    ("youtube-description", "YouTube description", 5000),
    ("pinterest", "Pinterest description", 500),
    ("meta-description", "SEO meta description", 160),
];

fn platform_length(text: &str, platform: &str) -> usize {
    match platform {
        "x" => x_weight(text),
        "bluesky" | "threads" | "mastodon" => text.graphemes(true).count(),
        _ => text.chars().count(),
    }
}

fn social_count(args: &Args) -> Result<Output> {
    let text = args.str("text")?;
    let mut out = String::new();
    let mut items = Vec::new();
    for (key, label, limit) in PLATFORMS {
        let used = platform_length(text, key);
        let left = *limit as i64 - used as i64;
        let status = if left >= 0 { "fits" } else { "too long" };
        let _ = writeln!(
            out,
            "{label:<22} {used:>6} / {limit:<6} {status} ({left} left)"
        );
        items.push(json!({ "platform": key, "label": label, "used": used, "limit": limit, "remaining": left, "fits": left >= 0 }));
    }
    Ok(Output::with(
        out,
        json!({
            "characters": text.chars().count(),
            "graphemes": text.graphemes(true).count(),
            "words": text.unicode_words().count(),
            "platforms": items,
        }),
    ))
}

fn thread_splitter(args: &Args) -> Result<Output> {
    let text = args.str("text")?;
    let platform = args.str("platform")?;
    let limit = PLATFORMS
        .iter()
        .find(|(key, _, _)| *key == platform)
        .map_or(280, |(_, _, limit)| *limit);
    let numbered = !args.bool("no_numbers");
    let reserve = if numbered { 8 } else { 0 };
    let budget = limit.saturating_sub(reserve).max(20);
    let mut posts: Vec<String> = Vec::new();
    let mut current = String::new();
    for word in text.split_whitespace() {
        let candidate = if current.is_empty() {
            word.to_owned()
        } else {
            format!("{current} {word}")
        };
        if platform_length(&candidate, platform) <= budget {
            current = candidate;
            continue;
        }
        if !current.is_empty() {
            posts.push(std::mem::take(&mut current));
        }
        if platform_length(word, platform) <= budget {
            word.clone_into(&mut current);
        } else {
            let mut piece = String::new();
            for c in word.chars() {
                piece.push(c);
                if platform_length(&piece, platform) >= budget {
                    posts.push(std::mem::take(&mut piece));
                }
            }
            current = piece;
        }
    }
    if !current.is_empty() {
        posts.push(current);
    }
    let total = posts.len();
    if numbered && total > 1 {
        for (index, post) in posts.iter_mut().enumerate() {
            post.push_str(&format!(" {}/{total}", index + 1));
        }
    }
    let out = posts.join("\n\n---\n\n");
    let items: Vec<Value> = posts
        .iter()
        .map(|post| json!({ "text": post, "length": platform_length(post, platform) }))
        .collect();
    Ok(Output::with(
        out,
        json!({ "platform": platform, "limit": limit, "count": total, "posts": items }),
    ))
}

fn hashtags(args: &Args) -> Result<Output> {
    let text = args.str("text")?;
    let lowercase = args.bool("lowercase");
    let mut seen = HashSet::new();
    let mut tags = Vec::new();
    for phrase in text.split([',', '\n', ';']) {
        let phrase = phrase.trim().trim_start_matches('#');
        if phrase.is_empty() {
            continue;
        }
        let parts: Vec<String> = phrase
            .split(|c: char| !c.is_alphanumeric())
            .filter(|part| !part.is_empty())
            .map(|part| {
                if lowercase {
                    part.to_lowercase()
                } else {
                    let mut chars = part.chars();
                    chars.next().map_or_else(String::new, |first| {
                        first.to_uppercase().chain(chars).collect()
                    })
                }
            })
            .collect();
        if parts.is_empty() {
            continue;
        }
        let tag = format!("#{}", parts.concat());
        if seen.insert(tag.to_lowercase()) {
            tags.push(tag);
        }
    }
    Ok(Output::with(
        tags.join(" "),
        json!({ "count": tags.len(), "hashtags": tags }),
    ))
}

fn line_break_formatter(args: &Args) -> Result<Output> {
    let text = args.str("text")?;
    let result: Vec<String> = text
        .lines()
        .map(|line| {
            if line.trim().is_empty() {
                "\u{2800}".to_owned()
            } else {
                line.trim_end().to_owned()
            }
        })
        .collect();
    Ok(Output::text(result.join("\n")))
}

fn text_redact(args: &Args) -> Result<Output> {
    let text = args.str("text")?;
    let mask = args.str("mask")?;
    let mut kinds = args.strings("kinds");
    if kinds.is_empty() {
        kinds = ["emails", "phones", "cards", "ips", "ssn"]
            .map(str::to_owned)
            .to_vec();
    }
    let mut result = text.to_owned();
    let mut counts = serde_json::Map::new();
    for kind in &kinds {
        let pattern = match kind.as_str() {
            "emails" => r"(?i)\b[a-z0-9._%+-]+@[a-z0-9.-]+\.[a-z]{2,}\b",
            "phones" => {
                r"(?:\+\d{1,3}[\s.-]?)?(?:\(\d{2,4}\)[\s.-]?)?\d{3,4}[\s.-]?\d{3,4}(?:[\s.-]?\d{2,4})?"
            }
            "cards" => r"\b(?:\d[ -]?){12,18}\d\b",
            "ips" => r"\b(?:(?:25[0-5]|2[0-4]\d|1?\d?\d)\.){3}(?:25[0-5]|2[0-4]\d|1?\d?\d)\b",
            "urls" => r#"(?i)\b(?:https?://|www\.)[^\s<>"']+"#,
            "ssn" => r"\b\d{3}-\d{2}-\d{4}\b",
            other => {
                return Err(anyhow::Error::new(crate::spec::Invalid(format!(
                    "`kinds` item `{other}` is not one of emails, phones, cards, ips, urls, ssn"
                ))));
            }
        };
        let re = Regex::new(pattern)?;
        let mut count = 0;
        result = re
            .replace_all(&result, |captures: &regex::Captures<'_>| {
                let found = captures.get(0).map_or("", |m| m.as_str());
                if kind == "phones" && found.chars().filter(char::is_ascii_digit).count() < 7 {
                    return found.to_owned();
                }
                count += 1;
                mask.to_owned()
            })
            .into_owned();
        drop(counts.insert(kind.clone(), Value::from(count)));
    }
    let words = args.strings("words");
    if !words.is_empty() {
        let word_char = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
        let alternatives: Vec<String> = words
            .iter()
            .filter(|word| !word.is_empty())
            .map(|word| {
                let start = if word_char(word.chars().next()) {
                    r"\b"
                } else {
                    ""
                };
                let end = if word_char(word.chars().last()) {
                    r"\b"
                } else {
                    ""
                };
                format!("{start}{}{end}", regex::escape(word))
            })
            .collect();
        let re = RegexBuilder::new(&format!("(?:{})", alternatives.join("|")))
            .case_insensitive(true)
            .build()?;
        let count = re.find_iter(&result).count();
        result = re.replace_all(&result, regex::NoExpand(mask)).into_owned();
        drop(counts.insert("words".to_owned(), Value::from(count)));
    }
    Ok(Output::with(
        result.clone(),
        json!({ "result": result, "redacted": counts }),
    ))
}

#[cfg(test)]
mod tests {
    use serde_json::Map;

    use super::*;
    use crate::spec::validate;

    fn run(name: &str, args: Value) -> Output {
        let tool = tools().into_iter().find(|tool| tool.name == name).unwrap();
        let map: Map<String, Value> = args.as_object().cloned().unwrap();
        (tool.run)(&validate(tool.params, map).unwrap()).unwrap()
    }

    #[test]
    fn converts_cases() {
        assert_eq!(
            run("case", json!({ "text": "hello big world", "to": "camel" })).text,
            "helloBigWorld"
        );
        assert_eq!(
            run("case", json!({ "text": "helloBigWorld", "to": "snake" })).text,
            "hello_big_world"
        );
        assert_eq!(
            run(
                "case",
                json!({ "text": "hello world. bye", "to": "sentence" })
            )
            .text,
            "Hello world. Bye"
        );
    }

    #[test]
    fn counts_text() {
        let output = run(
            "text-stats",
            json!({ "text": "One two three. Four five!\n\nSix." }),
        );
        assert_eq!(output.data["words"], 6);
        assert_eq!(output.data["sentences"], 3);
        assert_eq!(output.data["paragraphs"], 2);
    }

    #[test]
    fn sorts_naturally() {
        let output = run("sort-lines", json!({ "text": "a10\na2\na1" }));
        assert_eq!(output.text, "a1\na2\na10");
    }

    #[test]
    fn extracts_items() {
        let output = run(
            "extract",
            json!({ "text": "mail a@b.co or c@d.org, see https://x.com/a.", "kind": "emails" }),
        );
        assert_eq!(output.data["count"], 2);
        let output = run(
            "extract",
            json!({ "text": "see https://x.com/a.", "kind": "urls" }),
        );
        assert_eq!(output.data["items"][0], "https://x.com/a");
    }

    #[test]
    fn styles_round_trip() {
        let bold = run("fancy-text", json!({ "text": "Hi 5", "style": "bold" })).text;
        assert_ne!(bold, "Hi 5");
        assert_eq!(run("plain-text", json!({ "text": bold })).text, "Hi 5");
    }

    #[test]
    fn morse_round_trip() {
        let code = run("morse-code", json!({ "text": "SOS Hi" })).text;
        assert_eq!(code, "... --- ... / .... ..");
        assert_eq!(run("morse-code", json!({ "text": code })).text, "SOS HI");
    }

    #[test]
    fn slugs() {
        assert_eq!(
            run("slug", json!({ "text": "Héllo, Wörld! It's 2026" })).text,
            "hello-world-its-2026"
        );
    }

    #[test]
    fn redacts() {
        let output = run(
            "text-redact",
            json!({ "text": "mail me at a@b.com or 555-123-4567" }),
        );
        assert_eq!(output.text, "mail me at [REDACTED] or [REDACTED]");
    }

    #[test]
    fn redacts_words_with_symbols() {
        let output = run(
            "text-redact",
            json!({ "text": "C++ and -6 but not ab-6", "kinds": ["emails"], "words": ["C++", "-6"], "mask": "#" }),
        );
        assert_eq!(output.text, "# and # but not ab#");
    }

    #[test]
    fn diffs() {
        let output = run(
            "text-diff",
            json!({ "before": "a\nb\n", "after": "a\nc\n" }),
        );
        assert_eq!(output.data["added"], 1);
        assert!(output.text.contains("-b") && output.text.contains("+c"));
    }

    #[test]
    fn cleans_text() {
        let output = run(
            "text-clean",
            json!({ "text": "  Hello\u{200b}   world\r\n\r\n\r\n\u{a0}next\tline  ", "join_lines": true }),
        );
        assert_eq!(output.text, "Hello world\n\nnext line");
    }

    #[test]
    fn formats_markdown() {
        let output = run(
            "markdown-format",
            json!({ "text": "Title\n=====\n\n* a\n* b\n" }),
        );
        assert!(output.text.starts_with("# Title"), "{}", output.text);
        assert!(output.text.contains("* a\n* b"), "{}", output.text);
    }

    #[test]
    fn splits_threads() {
        let text = "word ".repeat(200);
        let output = run("thread-splitter", json!({ "text": text, "platform": "x" }));
        for post in output.data["posts"].as_array().unwrap() {
            assert!(post["length"].as_u64().unwrap() <= 280);
        }
    }
}
