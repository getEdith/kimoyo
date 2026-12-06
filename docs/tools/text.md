# Text

31 tools.

- [`case`](#case): Convert text between camelCase, snake\_case, kebab-case, Title Case and other cases
- [`dedupe-lines`](#dedupe-lines): Remove repeated lines, keeping the first of each
- [`duplicate-words`](#duplicate-words): Find accidental doubled words like "the the"
- [`extract`](#extract): Pull URLs, emails, numbers, phone numbers, hashtags, mentions or IP addresses out of text
- [`find-replace`](#find-replace): Find and replace text with plain or regular-expression search
- [`html-to-markdown`](#html-to-markdown): Convert HTML to clean Markdown
- [`line-numbers`](#line-numbers): Add or remove line numbers
- [`lorem-ipsum`](#lorem-ipsum): Generate placeholder words, sentences or paragraphs
- [`markdown-format`](#markdown-format): Reformat Markdown consistently: headings, lists, emphasis, code fences and tables
- [`markdown-links`](#markdown-links): List every link and image in a Markdown document
- [`markdown-to-html`](#markdown-to-html): Convert Markdown (with tables, task lists and footnotes) to HTML
- [`markdown-toc`](#markdown-toc): Generate a linked table of contents from Markdown headings
- [`morse-code`](#morse-code): Convert text to Morse code or Morse code back to text
- [`plain-text`](#plain-text): Turn Unicode-styled text (bold, italic, circled, small caps...) back into normal letters
- [`quotes`](#quotes): Turn curly quotes and apostrophes into straight ones, or the reverse
- [`remove-empty-lines`](#remove-empty-lines): Delete blank and whitespace-only lines
- [`remove-extra-spaces`](#remove-extra-spaces): Collapse runs of spaces and tabs into one space
- [`repeated-phrases`](#repeated-phrases): Find phrases of two or more words that appear more than once
- [`reverse-lines`](#reverse-lines): Reverse the order of lines
- [`reverse-text`](#reverse-text): Reverse text by characters or by words
- [`rot13`](#rot13): Rotate letters by 13 (or any shift), the classic Caesar cipher
- [`shuffle-lines`](#shuffle-lines): Randomize the order of lines
- [`slug`](#slug): Turn a title into a clean URL slug
- [`sort-lines`](#sort-lines): Sort lines alphabetically, naturally, numerically or by length
- [`strip-html`](#strip-html): Remove HTML tags and decode entities, leaving plain text
- [`text-clean`](#text-clean): Clean pasted text: normalize line endings, remove invisible characters, collapse spaces and blank lines
- [`text-diff`](#text-diff): Compare two texts and show the differences as a unified diff
- [`text-stats`](#text-stats): Count words, characters, bytes, lines, sentences and paragraphs, with reading time and readability
- [`trim-whitespace`](#trim-whitespace): Remove spaces and tabs at the start and/or end of every line
- [`whitespace-visualizer`](#whitespace-visualizer): Reveal tabs, non-breaking spaces, zero-width and other invisible characters
- [`word-frequency`](#word-frequency): Most used words, with common stop words optionally ignored

## case

Convert text between camelCase, snake\_case, kebab-case, Title Case and other cases

To snake_case:

```bash
kimoyo case 'Hello Big World' --to snake
```

To Title Case:

```bash
kimoyo case 'the quick brown fox' --to title
```

Over MCP (`run_tool`):

```json
{
  "name": "case",
  "arguments": {
    "text": "Hello Big World",
    "to": "snake"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 16777216 characters | yes |  | The input text |
| `to` | one of: camel, pascal, snake, kebab, constant, dot, path, train, lower, upper, title, sentence, alternating, inverse | yes |  | Target case |

Aliases: `case-converter`, `camel-case`, `pascal-case`, `snake-case`, `kebab-case`, `constant-case`, `dot-case`, `path-case`, `lowercase`, `uppercase`, `title-case`, `sentence-case`.

## dedupe-lines

Remove repeated lines, keeping the first of each

Drop repeated lines:

```bash
kimoyo dedupe-lines $'b\na\nb\nA' --ignore-case
```

Over MCP (`run_tool`):

```json
{
  "name": "dedupe-lines",
  "arguments": {
    "text": "b\na\nb\nA",
    "ignore_case": true
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 16777216 characters | yes |  | The input text |
| `ignore_case` | boolean | no | `false` | Treat lines that differ only in case as duplicates |
| `trim` | boolean | no | `false` | Ignore leading and trailing spaces when comparing |

Aliases: `remove-duplicate-lines`.

## duplicate-words

Find accidental doubled words like "the the"

Find doubles:

```bash
kimoyo duplicate-words 'This is the the end'
```

Over MCP (`run_tool`):

```json
{
  "name": "duplicate-words",
  "arguments": {
    "text": "This is the the end"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 16777216 characters | yes |  | The input text |

Aliases: `duplicate-word-finder`.

## extract

Pull URLs, emails, numbers, phone numbers, hashtags, mentions or IP addresses out of text

Emails from a file:

```bash
kimoyo extract --kind emails --text-file notes.txt
```

Unique URLs:

```bash
kimoyo extract 'see https://a.com and https://a.com' --kind urls --unique
```

Over MCP (`run_tool`):

```json
{
  "name": "extract",
  "arguments": {
    "text_file": "notes.txt",
    "kind": "emails"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 16777216 characters | yes |  | The input text |
| `kind` | one of: urls, emails, numbers, phones, hashtags, mentions, ips | yes |  | What to extract |
| `unique` | boolean | no | `false` | Drop repeated matches |

Aliases: `extract-urls`, `extract-emails`, `extract-numbers`, `extract-phone-numbers`, `extract-hashtags`, `extract-mentions`.

## find-replace

Find and replace text with plain or regular-expression search

Plain replace:

```bash
kimoyo find-replace 'cat and cat' --find cat --replace dog
```

Regex with groups:

```bash
kimoyo find-replace 2026-12-06 --find '(\d+)-(\d+)-(\d+)' --replace '$3/$2/$1' --regex
```

Over MCP (`run_tool`):

```json
{
  "name": "find-replace",
  "arguments": {
    "text": "cat and cat",
    "find": "cat",
    "replace": "dog"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 16777216 characters | yes |  | The input text |
| `find` | text, 1 to 2000 characters | yes |  | What to look for |
| `replace` | text, 0 to 2000 characters | no | `` | Replacement text; with regex, $1 refers to a capture group |
| `regex` | boolean | no | `false` | Treat `find` as a regular expression |
| `ignore_case` | boolean | no | `false` | Match regardless of case |
| `whole_word` | boolean | no | `false` | Only match whole words |

## html-to-markdown

Convert HTML to clean Markdown

Convert a page:

```bash
kimoyo html-to-markdown --text-file page.html
```

Over MCP (`run_tool`):

```json
{
  "name": "html-to-markdown",
  "arguments": {
    "text_file": "page.html"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 16777216 characters | yes |  | The input text |

## line-numbers

Add or remove line numbers

Number lines:

```bash
kimoyo line-numbers $'alpha\nbeta'
```

Remove numbers:

```bash
kimoyo line-numbers $'1. alpha\n2. beta' --mode remove
```

Over MCP (`run_tool`):

```json
{
  "name": "line-numbers",
  "arguments": {
    "text": "alpha\nbeta"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 16777216 characters | yes |  | The input text |
| `mode` | one of: add, remove | no | `add` | Add or remove numbers |
| `start` | integer, 0 to 1000000000 | no | `1` | First line number |
| `separator` | text, 0 to 20 characters | no | `. ` | Text between the number and the line |

## lorem-ipsum

Generate placeholder words, sentences or paragraphs

Three paragraphs:

```bash
kimoyo lorem-ipsum
```

Ten words:

```bash
kimoyo lorem-ipsum --unit words --count 10
```

Over MCP (`run_tool`):

```json
{
  "name": "lorem-ipsum",
  "arguments": {}
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `unit` | one of: words, sentences, paragraphs | no | `paragraphs` | What to count |
| `count` | integer, 1 to 1000 | no | `3` | How many |

## markdown-format

Reformat Markdown consistently: headings, lists, emphasis, code fences and tables

Normalize Markdown:

```bash
kimoyo markdown-format $'Title\n=====\n\n* a\n* b'
```

Over MCP (`run_tool`):

```json
{
  "name": "markdown-format",
  "arguments": {
    "text": "Title\n=====\n\n* a\n* b"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 16777216 characters | yes |  | The input text |

Aliases: `markdown-formatter`.

## markdown-links

List every link and image in a Markdown document

List links:

```bash
kimoyo markdown-links --text-file notes.md
```

Over MCP (`run_tool`):

```json
{
  "name": "markdown-links",
  "arguments": {
    "text_file": "notes.md"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 16777216 characters | yes |  | The input text |

Aliases: `markdown-link-extractor`.

## markdown-to-html

Convert Markdown (with tables, task lists and footnotes) to HTML

Render a file:

```bash
kimoyo markdown-to-html --text-file notes.md
```

Full page:

```bash
kimoyo markdown-to-html '# Hi' --document
```

Over MCP (`run_tool`):

```json
{
  "name": "markdown-to-html",
  "arguments": {
    "text_file": "notes.md"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 16777216 characters | yes |  | The input text |
| `document` | boolean | no | `false` | Wrap the result in a complete HTML page |

Aliases: `markdown-preview`.

## markdown-toc

Generate a linked table of contents from Markdown headings

Table of contents:

```bash
kimoyo markdown-toc --text-file notes.md
```

Over MCP (`run_tool`):

```json
{
  "name": "markdown-toc",
  "arguments": {
    "text_file": "notes.md"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 16777216 characters | yes |  | The input text |
| `min_level` | integer, 1 to 6 | no | `1` | Smallest heading level to include |
| `max_level` | integer, 1 to 6 | no | `3` | Largest heading level to include |

## morse-code

Convert text to Morse code or Morse code back to text

Encode:

```bash
kimoyo morse-code SOS
```

Decode:

```bash
kimoyo morse-code '... --- ...'
```

Over MCP (`run_tool`):

```json
{
  "name": "morse-code",
  "arguments": {
    "text": "SOS"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 100000 characters | yes |  | The input text |
| `direction` | one of: auto, encode, decode | no | `auto` | Which way to convert |

## plain-text

Turn Unicode-styled text (bold, italic, circled, small caps...) back into normal letters

Unstyle text:

```bash
kimoyo plain-text '𝐇𝐢'
```

Over MCP (`run_tool`):

```json
{
  "name": "plain-text",
  "arguments": {
    "text": "𝐇𝐢"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 16777216 characters | yes |  | The input text |

Aliases: `fancy-to-plain-text`.

## quotes

Turn curly quotes and apostrophes into straight ones, or the reverse

Straighten quotes:

```bash
kimoyo quotes '“hello” it’s'
```

Curl quotes:

```bash
kimoyo quotes '"hi"' --to curly
```

Over MCP (`run_tool`):

```json
{
  "name": "quotes",
  "arguments": {
    "text": "“hello” it’s"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 16777216 characters | yes |  | The input text |
| `to` | one of: straight, curly | no | `straight` | Quote style to produce |

Aliases: `smart-quotes`.

## remove-empty-lines

Delete blank and whitespace-only lines

Drop blank lines:

```bash
kimoyo remove-empty-lines $'a\n\n  \nb'
```

Over MCP (`run_tool`):

```json
{
  "name": "remove-empty-lines",
  "arguments": {
    "text": "a\n\n  \nb"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 16777216 characters | yes |  | The input text |

## remove-extra-spaces

Collapse runs of spaces and tabs into one space

Collapse spaces:

```bash
kimoyo remove-extra-spaces 'too    many   spaces'
```

Over MCP (`run_tool`):

```json
{
  "name": "remove-extra-spaces",
  "arguments": {
    "text": "too    many   spaces"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 16777216 characters | yes |  | The input text |

## repeated-phrases

Find phrases of two or more words that appear more than once

Repeated phrases:

```bash
kimoyo repeated-phrases 'we will win. we will win again' --min-words 2
```

Over MCP (`run_tool`):

```json
{
  "name": "repeated-phrases",
  "arguments": {
    "text": "we will win. we will win again",
    "min_words": 2
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 16777216 characters | yes |  | The input text |
| `min_words` | integer, 2 to 10 | no | `3` | Shortest phrase length in words |
| `max_words` | integer, 2 to 12 | no | `6` | Longest phrase length in words |

Aliases: `repeated-phrase-finder`.

## reverse-lines

Reverse the order of lines

Reverse order:

```bash
kimoyo reverse-lines $'1\n2\n3'
```

Over MCP (`run_tool`):

```json
{
  "name": "reverse-lines",
  "arguments": {
    "text": "1\n2\n3"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 16777216 characters | yes |  | The input text |

## reverse-text

Reverse text by characters or by words

Reverse characters:

```bash
kimoyo reverse-text kimoyo
```

Reverse words:

```bash
kimoyo reverse-text 'one two three' --by words
```

Over MCP (`run_tool`):

```json
{
  "name": "reverse-text",
  "arguments": {
    "text": "kimoyo"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 16777216 characters | yes |  | The input text |
| `by` | one of: characters, words | no | `characters` | What to reverse |

## rot13

Rotate letters by 13 (or any shift), the classic Caesar cipher

ROT13:

```bash
kimoyo rot13 Hello
```

Caesar shift 3:

```bash
kimoyo rot13 abc --shift 3
```

Over MCP (`run_tool`):

```json
{
  "name": "rot13",
  "arguments": {
    "text": "Hello"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 16777216 characters | yes |  | The input text |
| `shift` | integer, 1 to 25 | no | `13` | How many letters to rotate by |

Aliases: `caesar-cipher`.

## shuffle-lines

Randomize the order of lines

Shuffle a list:

```bash
kimoyo shuffle-lines $'red\ngreen\nblue'
```

Over MCP (`run_tool`):

```json
{
  "name": "shuffle-lines",
  "arguments": {
    "text": "red\ngreen\nblue"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 16777216 characters | yes |  | The input text |

## slug

Turn a title into a clean URL slug

URL slug:

```bash
kimoyo slug 'Héllo, Wörld! 2026'
```

Underscore and limit:

```bash
kimoyo slug 'A very long title for a post' --separator _ --max-length 12
```

Over MCP (`run_tool`):

```json
{
  "name": "slug",
  "arguments": {
    "text": "Héllo, Wörld! 2026"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 10000 characters | yes |  | The input text |
| `separator` | text, 1 to 3 characters | no | `-` | Word separator |
| `max_length` | integer, 0 to 2000 | no | `0` | Cut the slug at this many characters (0 for no limit) |

Aliases: `slug-generator`.

## sort-lines

Sort lines alphabetically, naturally, numerically or by length

Natural sort:

```bash
kimoyo sort-lines $'file10\nfile2\nfile1'
```

Longest first:

```bash
kimoyo sort-lines $'bb\na\nccc' --order length --reverse
```

Over MCP (`run_tool`):

```json
{
  "name": "sort-lines",
  "arguments": {
    "text": "file10\nfile2\nfile1"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 16777216 characters | yes |  | The input text |
| `order` | one of: alpha, natural, numeric, length | no | `natural` | How to sort |
| `reverse` | boolean | no | `false` | Sort in descending order |
| `ignore_case` | boolean | no | `false` | Ignore case when sorting |
| `unique` | boolean | no | `false` | Drop duplicate lines after sorting |

## strip-html

Remove HTML tags and decode entities, leaving plain text

Plain text from HTML:

```bash
kimoyo strip-html --text-file page.html
```

Over MCP (`run_tool`):

```json
{
  "name": "strip-html",
  "arguments": {
    "text_file": "page.html"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 16777216 characters | yes |  | The input text |

Aliases: `strip-html-tags`.

## text-clean

Clean pasted text: normalize line endings, remove invisible characters, collapse spaces and blank lines

Clean pasted text:

```bash
kimoyo text-clean $'  Hello​   world\r\n\r\n\r\nnext ' --join-lines
```

Over MCP (`run_tool`):

```json
{
  "name": "text-clean",
  "arguments": {
    "text": "  Hello​   world\r\n\r\n\r\nnext ",
    "join_lines": true
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 16777216 characters | yes |  | The input text |
| `remove_blank_lines` | boolean | no | `false` | Remove blank lines entirely instead of keeping one between paragraphs |
| `join_lines` | boolean | no | `false` | Join hard-wrapped lines inside each paragraph |
| `straight_quotes` | boolean | no | `false` | Turn curly quotes and apostrophes into straight ones |

Aliases: `text-cleaner`.

## text-diff

Compare two texts and show the differences as a unified diff

Line diff:

```bash
kimoyo text-diff --before $'a\nb\n' --after $'a\nc\n'
```

Word diff:

```bash
kimoyo text-diff --before 'the red car' --after 'the blue car' --by words
```

Over MCP (`run_tool`):

```json
{
  "name": "text-diff",
  "arguments": {
    "before": "a\nb\n",
    "after": "a\nc\n"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `before` or `before_file` | text, 1 to 16777216 characters | yes |  | The original text |
| `after` or `after_file` | text, 1 to 16777216 characters | yes |  | The changed text |
| `by` | one of: lines, words, chars | no | `lines` | Granularity |
| `context` | integer, 0 to 1000 | no | `3` | Unchanged lines to show around each change |

Aliases: `diff-checker`, `markdown-diff`.

## text-stats

Count words, characters, bytes, lines, sentences and paragraphs, with reading time and readability

Count a file:

```bash
kimoyo text-stats --text-file notes.txt
```

Use a slower reading speed:

```bash
kimoyo text-stats 'One two three. Four five.' --wpm 120
```

Over MCP (`run_tool`):

```json
{
  "name": "text-stats",
  "arguments": {
    "text_file": "notes.txt"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 16777216 characters | yes |  | The input text |
| `wpm` | integer, 50 to 1000 | no | `238` | Reading speed in words per minute |

Aliases: `word-counter`, `character-counter`, `reading-time`, `sentence-counter`, `paragraph-counter`, `line-counter`, `text-analyzer`.

## trim-whitespace

Remove spaces and tabs at the start and/or end of every line

Trim both sides:

```bash
kimoyo trim-whitespace $'  a  \n\tb '
```

Over MCP (`run_tool`):

```json
{
  "name": "trim-whitespace",
  "arguments": {
    "text": "  a  \n\tb "
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 16777216 characters | yes |  | The input text |
| `side` | one of: both, start, end | no | `both` | Which side to trim |

## whitespace-visualizer

Reveal tabs, non-breaking spaces, zero-width and other invisible characters

Show invisibles:

```bash
kimoyo whitespace-visualizer $'a\tb c'
```

Over MCP (`run_tool`):

```json
{
  "name": "whitespace-visualizer",
  "arguments": {
    "text": "a\tb c"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 16777216 characters | yes |  | The input text |

## word-frequency

Most used words, with common stop words optionally ignored

Top words:

```bash
kimoyo word-frequency --top 5 --text-file notes.txt
```

Over MCP (`run_tool`):

```json
{
  "name": "word-frequency",
  "arguments": {
    "text_file": "notes.txt",
    "top": 5
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 16777216 characters | yes |  | The input text |
| `top` | integer, 1 to 10000 | no | `25` | How many words to list |
| `include_stop_words` | boolean | no | `false` | Count words like "the" and "and" too |
