# Text

31 tools.

- [`case`](#case): Convert text between camelCase, snake_case, kebab-case, Title Case and other cases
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

Convert text between camelCase, snake_case, kebab-case, Title Case and other cases

```bash
kimoyo case "..." --to camel
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 16777216 characters | yes |  | The input text |
| `to` | one of: camel, pascal, snake, kebab, constant, dot, path, train, lower, upper, title, sentence, alternating, inverse | yes |  | Target case |

Aliases: `case-converter`, `camel-case`, `pascal-case`, `snake-case`, `kebab-case`, `constant-case`, `dot-case`, `path-case`, `lowercase`, `uppercase`, `title-case`, `sentence-case`.

## dedupe-lines

Remove repeated lines, keeping the first of each

```bash
kimoyo dedupe-lines "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 16777216 characters | yes |  | The input text |
| `ignore_case` | boolean | no | `false` | Treat lines that differ only in case as duplicates |
| `trim` | boolean | no | `false` | Ignore leading and trailing spaces when comparing |

Aliases: `remove-duplicate-lines`.

## duplicate-words

Find accidental doubled words like "the the"

```bash
kimoyo duplicate-words "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 16777216 characters | yes |  | The input text |

Aliases: `duplicate-word-finder`.

## extract

Pull URLs, emails, numbers, phone numbers, hashtags, mentions or IP addresses out of text

```bash
kimoyo extract "..." --kind urls
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 16777216 characters | yes |  | The input text |
| `kind` | one of: urls, emails, numbers, phones, hashtags, mentions, ips | yes |  | What to extract |
| `unique` | boolean | no | `false` | Drop repeated matches |

Aliases: `extract-urls`, `extract-emails`, `extract-numbers`, `extract-phone-numbers`, `extract-hashtags`, `extract-mentions`.

## find-replace

Find and replace text with plain or regular-expression search

```bash
kimoyo find-replace "..." --find "..."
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

```bash
kimoyo html-to-markdown "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 16777216 characters | yes |  | The input text |

## line-numbers

Add or remove line numbers

```bash
kimoyo line-numbers "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 16777216 characters | yes |  | The input text |
| `mode` | one of: add, remove | no | `add` | Add or remove numbers |
| `start` | integer, 0 to 1000000000 | no | `1` | First line number |
| `separator` | text, 0 to 20 characters | no | `. ` | Text between the number and the line |

## lorem-ipsum

Generate placeholder words, sentences or paragraphs

```bash
kimoyo lorem-ipsum
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `unit` | one of: words, sentences, paragraphs | no | `paragraphs` | What to count |
| `count` | integer, 1 to 1000 | no | `3` | How many |

## markdown-format

Reformat Markdown consistently: headings, lists, emphasis, code fences and tables

```bash
kimoyo markdown-format "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 16777216 characters | yes |  | The input text |

Aliases: `markdown-formatter`.

## markdown-links

List every link and image in a Markdown document

```bash
kimoyo markdown-links "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 16777216 characters | yes |  | The input text |

Aliases: `markdown-link-extractor`.

## markdown-to-html

Convert Markdown (with tables, task lists and footnotes) to HTML

```bash
kimoyo markdown-to-html "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 16777216 characters | yes |  | The input text |
| `document` | boolean | no | `false` | Wrap the result in a complete HTML page |

Aliases: `markdown-preview`.

## markdown-toc

Generate a linked table of contents from Markdown headings

```bash
kimoyo markdown-toc "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 16777216 characters | yes |  | The input text |
| `min_level` | integer, 1 to 6 | no | `1` | Smallest heading level to include |
| `max_level` | integer, 1 to 6 | no | `3` | Largest heading level to include |

## morse-code

Convert text to Morse code or Morse code back to text

```bash
kimoyo morse-code "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 100000 characters | yes |  | The input text |
| `direction` | one of: auto, encode, decode | no | `auto` | Which way to convert |

## plain-text

Turn Unicode-styled text (bold, italic, circled, small caps...) back into normal letters

```bash
kimoyo plain-text "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 16777216 characters | yes |  | The input text |

Aliases: `fancy-to-plain-text`.

## quotes

Turn curly quotes and apostrophes into straight ones, or the reverse

```bash
kimoyo quotes "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 16777216 characters | yes |  | The input text |
| `to` | one of: straight, curly | no | `straight` | Quote style to produce |

Aliases: `smart-quotes`.

## remove-empty-lines

Delete blank and whitespace-only lines

```bash
kimoyo remove-empty-lines "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 16777216 characters | yes |  | The input text |

## remove-extra-spaces

Collapse runs of spaces and tabs into one space

```bash
kimoyo remove-extra-spaces "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 16777216 characters | yes |  | The input text |

## repeated-phrases

Find phrases of two or more words that appear more than once

```bash
kimoyo repeated-phrases "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 16777216 characters | yes |  | The input text |
| `min_words` | integer, 2 to 10 | no | `3` | Shortest phrase length in words |
| `max_words` | integer, 2 to 12 | no | `6` | Longest phrase length in words |

Aliases: `repeated-phrase-finder`.

## reverse-lines

Reverse the order of lines

```bash
kimoyo reverse-lines "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 16777216 characters | yes |  | The input text |

## reverse-text

Reverse text by characters or by words

```bash
kimoyo reverse-text "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 16777216 characters | yes |  | The input text |
| `by` | one of: characters, words | no | `characters` | What to reverse |

## rot13

Rotate letters by 13 (or any shift), the classic Caesar cipher

```bash
kimoyo rot13 "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 16777216 characters | yes |  | The input text |
| `shift` | integer, 1 to 25 | no | `13` | How many letters to rotate by |

Aliases: `caesar-cipher`.

## shuffle-lines

Randomize the order of lines

```bash
kimoyo shuffle-lines "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 16777216 characters | yes |  | The input text |

## slug

Turn a title into a clean URL slug

```bash
kimoyo slug "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 10000 characters | yes |  | The input text |
| `separator` | text, 1 to 3 characters | no | `-` | Word separator |
| `max_length` | integer, 0 to 2000 | no | `0` | Cut the slug at this many characters (0 for no limit) |

Aliases: `slug-generator`.

## sort-lines

Sort lines alphabetically, naturally, numerically or by length

```bash
kimoyo sort-lines "..."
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

```bash
kimoyo strip-html "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 16777216 characters | yes |  | The input text |

Aliases: `strip-html-tags`.

## text-clean

Clean pasted text: normalize line endings, remove invisible characters, collapse spaces and blank lines

```bash
kimoyo text-clean "..."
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

```bash
kimoyo text-diff --before "..." --after "..."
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

```bash
kimoyo text-stats "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 16777216 characters | yes |  | The input text |
| `wpm` | integer, 50 to 1000 | no | `238` | Reading speed in words per minute |

Aliases: `word-counter`, `character-counter`, `reading-time`, `sentence-counter`, `paragraph-counter`, `line-counter`, `text-analyzer`.

## trim-whitespace

Remove spaces and tabs at the start and/or end of every line

```bash
kimoyo trim-whitespace "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 16777216 characters | yes |  | The input text |
| `side` | one of: both, start, end | no | `both` | Which side to trim |

## whitespace-visualizer

Reveal tabs, non-breaking spaces, zero-width and other invisible characters

```bash
kimoyo whitespace-visualizer "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 16777216 characters | yes |  | The input text |

## word-frequency

Most used words, with common stop words optionally ignored

```bash
kimoyo word-frequency "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 16777216 characters | yes |  | The input text |
| `top` | integer, 1 to 10000 | no | `25` | How many words to list |
| `include_stop_words` | boolean | no | `false` | Count words like "the" and "and" too |
