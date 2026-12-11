# Developer

71 tools.

- [`ascii-table`](#ascii-table): ASCII table with decimal, hex, octal, binary, character and control-code names
- [`base32`](#base32): Encode or decode base32 (RFC 4648 standard or extended hex, or Crockford)
- [`base58`](#base58): Encode or decode Base58 (Bitcoin, Ripple or Flickr alphabet), optionally with a Base58Check checksum
- [`base64-decode`](#base64-decode): Decode base64 or a data: URL; text is printed, binary data is saved to a file with the right extension
- [`base64-encode`](#base64-encode): Encode text or any file as base64, standard or URL-safe, optionally as a data URL
- [`base85`](#base85): Encode or decode Base85: Ascii85 (Adobe, with z for zero groups), ZeroMQ Z85 or RFC 1924 (git, Python b85)
- [`chmod`](#chmod): Translate Unix permissions between octal (755), symbolic (u=rwx,g=rx,o=rx) and ls form (rwxr-xr-x), or apply a umask
- [`cidr-split`](#cidr-split): Split a CIDR block into smaller subnets by new prefix length or by count
- [`code-points`](#code-points): List the Unicode code points of text (U+1F600, 0x41 or 65), or build text from code points
- [`conventional-commit`](#conventional-commit): Build a Conventional Commits message, or validate an existing one
- [`cron`](#cron): Explain a cron expression in plain English and list its next run times in a time zone
- [`css-format`](#css-format): Pretty-print CSS one declaration per line, with strings, url() and comments kept intact
- [`css-minify`](#css-minify): Minify CSS by removing comments and whitespace, leaving strings and url() untouched
- [`curl-convert`](#curl-convert): Convert a curl command into fetch, axios, Python requests, Go, PHP, HTTPie or Rust reqwest code
- [`data-uri`](#data-uri): Turn any file into a base64 data URI with its MIME type detected, ready for HTML, CSS or Markdown
- [`git-branch-name`](#git-branch-name): Turn an issue title into a clean git branch name such as feature/ABC-12-add-login
- [`git-commands`](#git-commands): Searchable reference of everyday git commands, each with how to undo it
- [`github-url-parse`](#github-url-parse): Read owner, repo, branch, path and lines from any GitHub URL and build raw, clone, zip and API links
- [`gitignore`](#gitignore): Build a .gitignore from built-in templates (Node, Python, Go, Rust, Java, Next.js, Vite, macOS, Windows, JetBrains, VS Code...), merged without duplicates
- [`hex-decode`](#hex-decode): Decode hexadecimal bytes (any spacing, 0x or \x prefixes) back to text or a file
- [`hex-encode`](#hex-encode): Encode text or a file as hexadecimal bytes
- [`html-bundle`](#html-bundle): Combine HTML, CSS and JavaScript (inline text or files) into one self-contained HTML file that opens in any browser: linked stylesheets, scripts, images, fonts and CSS url() assets are inlined as data URIs, with optional minifying
- [`html-decode`](#html-decode): Decode HTML entities (named, decimal and hex) back to plain characters
- [`html-encode`](#html-encode): Escape text as HTML entities: just the special characters, or every non-ASCII character too
- [`html-format`](#html-format): Pretty-print HTML with consistent indentation, keeping pre, textarea, script and style content intact
- [`html-minify`](#html-minify): Minify HTML: drop comments and collapse whitespace, keeping pre and textarea exact and minifying inline CSS
- [`http-client`](#http-client): Send a real HTTP or HTTPS request over the network (GET, POST, PUT, PATCH, DELETE, HEAD) with headers, query, JSON, form, raw, file or multipart bodies, basic or bearer auth, redirects and a timeout, then show the status, headers, timing and body. Also runs a pasted curl command. This is the only Kimoyo tool that reaches the network
- [`http-headers`](#http-headers): Reference for common HTTP request, response and security headers with examples
- [`http-snippet`](#http-snippet): Generate an HTTP request as curl, fetch, axios, Python, Go, PHP, HTTPie or Rust code from method, URL, headers and body
- [`http-status`](#http-status): Look up HTTP status codes by number, class (4xx) or keyword, or list them all
- [`ip-convert`](#ip-convert): Convert an IP address between dotted, integer, hex, binary, IPv4-mapped IPv6 and reverse-DNS forms
- [`ip-range-to-cidr`](#ip-range-to-cidr): Turn an IP range (start and end) into the smallest list of CIDR blocks
- [`json-escape`](#json-escape): Escape text into a JSON string literal, or unescape a JSON string back to text
- [`json-to-typescript`](#json-to-typescript): Generate TypeScript interfaces from JSON samples, with optional fields and union types
- [`jwk-inspect`](#jwk-inspect): Inspect a JWK or JWKS: key type, size, curve, use, algorithm, private parts, RFC 7638 thumbprints and problems
- [`jwt-decode`](#jwt-decode): Decode a JSON Web Token: header, claims, issued/expiry times and status, with optional signature verification
- [`jwt-sign`](#jwt-sign): Create a signed JSON Web Token with HS256/384/512, RS256/384/512, PS256/384/512, ES256/384 or EdDSA
- [`keyboard-test`](#keyboard-test): Show every key press with its name, modifiers and the raw bytes the terminal sends, until Esc or Ctrl+C
- [`mime-lookup`](#mime-lookup): Find the MIME type for a file extension or name, or the extensions for a MIME type
- [`nanoid`](#nanoid): Generate compact, URL-safe Nano IDs with a custom size or alphabet
- [`number-base`](#number-base): Convert whole numbers of any size between bases 2 to 36 (binary, octal, decimal, hex, base36...)
- [`punycode`](#punycode): Convert internationalized domain names and URLs to Punycode (xn--) and back, using IDNA (UTS 46) rules
- [`query-string-build`](#query-string-build): Build a URL query string from a JSON object, with arrays and nested objects
- [`query-string-parse`](#query-string-parse): Parse a query string or URL into JSON; repeated and key\[\] parameters become arrays, a\[b\] nests
- [`random-string`](#random-string): Generate random strings from letters, digits, hex, symbols or your own alphabet
- [`regex-escape`](#regex-escape): Escape text so it matches literally inside a regular expression
- [`regex-extract`](#regex-extract): Pull out every match of a regular expression, or one capture group of it, one per line
- [`regex-library`](#regex-library): Ready-made regular expressions for emails, URLs, IPs, dates, UUIDs, colors, phones, postal codes, semver and more; list, show or test them
- [`regex-split`](#regex-split): Split text wherever a regular expression matches
- [`regex-test`](#regex-test): Run a regular expression against text and list every match with positions, numbered and named groups
- [`semver-bump`](#semver-bump): Increment a version the way npm version does: major, minor, patch, pre\* or prerelease
- [`semver-compare`](#semver-compare): Compare two semantic versions, or sort a list of them, using semver precedence
- [`semver-parse`](#semver-parse): Parse a semantic version into major, minor, patch, prerelease and build, with its next versions
- [`semver-range`](#semver-range): Check versions against an npm range (^1.2, ~1.2.3, >=1 \<2, 1.x, 1 - 2, \|\|) and find the best match
- [`sql-format`](#sql-format): Pretty-print SQL with indentation and optional keyword case
- [`sql-in-clause`](#sql-in-clause): Turn a list of values into a SQL IN (...) clause with correct quoting
- [`sql-minify`](#sql-minify): Minify SQL: strip comments and collapse whitespace, keeping strings and quoted names intact
- [`subnet`](#subnet): IPv4 and IPv6 subnet calculator: network, broadcast, masks, host range, address count and type
- [`system-info`](#system-info): Describe this machine and terminal: OS, version, architecture, CPU, memory, terminal size and colors, locale, time zone and Kimoyo version
- [`text-codes`](#text-codes): Convert text to binary, octal, decimal (ASCII) or hex codes and back
- [`timestamp`](#timestamp): Convert between Unix time (s, ms, us, ns), ISO 8601, RFC 2822 and HTTP dates in any IANA time zone, with relative time
- [`unicode-escape`](#unicode-escape): Escape text as \u sequences (JS, ES6, Python, Rust, CSS, HTML) or decode any of those escapes
- [`unicode-inspect`](#unicode-inspect): Show every character's code point, name, category, UTF-8 bytes and UTF-16 units
- [`url-clean`](#url-clean): Strip utm\_ and other tracking parameters (fbclid, gclid, msclkid, mc\_eid, igshid...) from every URL in the text
- [`url-decode`](#url-decode): Decode percent-encoded URL text; malformed escapes are left as they are
- [`url-encode`](#url-encode): Percent-encode text for URLs: a component, a whole URI, form data or every reserved character
- [`url-parse`](#url-parse): Split a URL into scheme, user, host, port, path segments, query parameters and fragment
- [`user-agent`](#user-agent): Parse a User-Agent string into browser, engine, operating system and device
- [`utm-build`](#utm-build): Add utm\_source, utm\_medium, utm\_campaign and other campaign parameters to a URL
- [`uuid`](#uuid): Generate UUIDs: random v4, time-ordered v7, name-based v5, nil or max, in several formats
- [`uuid-inspect`](#uuid-inspect): Validate a UUID and show its version, variant, embedded timestamp and other forms

## ascii-table

ASCII table with decimal, hex, octal, binary, character and control-code names

Printable characters:

```bash
kimoyo ascii-table --range printable
```

Search by name:

```bash
kimoyo ascii-table --query escape
```

Control codes only:

```bash
kimoyo ascii-table --range control
```

Over MCP (`run_tool`):

```json
{
  "name": "ascii-table",
  "arguments": {
    "range": "printable"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `range` | one of: all, printable, control, extended | no | `all` | Which characters |
| `query` | text, 1 to 50 characters | no |  | Only rows whose character, code or name contains this |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `ascii-chart`.

## base32

Encode or decode base32 (RFC 4648 standard or extended hex, or Crockford)

Encode text:

```bash
kimoyo base32 foobar
```

Decode:

```bash
kimoyo base32 MZXW6YTBOI====== --direction decode
```

Crockford alphabet:

```bash
kimoyo base32 hello --variant crockford
```

Over MCP (`run_tool`):

```json
{
  "name": "base32",
  "arguments": {
    "text": "foobar"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 16777216 characters | no |  | Text to encode, or base32 to decode |
| `input` | path to an existing file | no |  | File to encode instead of text |
| `direction` | one of: encode, decode | no | `encode` | Encode or decode |
| `variant` | one of: standard, hex, crockford | no | `standard` | Alphabet |
| `no_padding` | boolean | no | `false` | Leave out trailing = padding when encoding |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `base32-encoder`, `base32-decoder`.

## base58

Encode or decode Base58 (Bitcoin, Ripple or Flickr alphabet), optionally with a Base58Check checksum

Encode text:

```bash
kimoyo base58 'Hello World!'
```

Decode:

```bash
kimoyo base58 2NEpo7TZRRrLZSi2U --direction decode
```

Base58Check from hex:

```bash
kimoyo base58 00f54a5851e9372b87810a8e60cdd2e7cfd80b6e31 --check --from-hex
```

Over MCP (`run_tool`):

```json
{
  "name": "base58",
  "arguments": {
    "text": "Hello World!"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 16777216 characters | no |  | Text to encode, or Base58 to decode |
| `input` | path to an existing file | no |  | File to encode instead of text |
| `direction` | one of: encode, decode | no | `encode` | Encode or decode |
| `alphabet` | one of: bitcoin, ripple, flickr | no | `bitcoin` | Base58 alphabet |
| `check` | boolean | no | `false` | Base58Check: append or verify a 4-byte double SHA-256 checksum |
| `from_hex` | boolean | no | `false` | When encoding, read the text as hex bytes |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `base58-encode`, `base58-decode`, `base58check`.

## base64-decode

Decode base64 or a data: URL; text is printed, binary data is saved to a file with the right extension

Save a data URL as an image:

```bash
kimoyo base64-decode 'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==' -o out/pixel.png
```

Decode text:

```bash
kimoyo base64-decode SGVsbG8sIFpvw6s=
```

URL-safe input:

```bash
kimoyo base64-decode PDw_Pz8-Pg
```

Over MCP (`run_tool`):

```json
{
  "name": "base64-decode",
  "arguments": {
    "text": "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==",
    "output": "out/pixel.png"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 16777216 characters | yes |  | Base64 (standard or URL-safe, padding optional) or a data: URL |
| `to_file` | boolean | no | `false` | Always save the decoded bytes to a file, even when they are text |
| `output` | output path | no |  | File to write binary output to |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `base64-decoder`, `base64-to-file`, `base64-to-image`.

## base64-encode

Encode text or any file as base64, standard or URL-safe, optionally as a data URL

Encode text:

```bash
kimoyo base64-encode 'Hello, Zoë'
```

URL-safe without padding:

```bash
kimoyo base64-encode '<<???>>' --variant url --no-padding
```

Image as a data URL:

```bash
kimoyo base64-encode --input photo.png --data-url
```

Over MCP (`run_tool`):

```json
{
  "name": "base64-encode",
  "arguments": {
    "text": "Hello, Zoë"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 16777216 characters | no |  | Text to encode |
| `input` | path to an existing file | no |  | File to encode instead of text |
| `variant` | one of: standard, url | no | `standard` | Alphabet: standard (+/) or url (-\_) |
| `no_padding` | boolean | no | `false` | Leave out trailing = padding |
| `data_url` | boolean | no | `false` | Produce a data: URL with the detected MIME type |
| `wrap` | integer, 0 to 1000 | no | `0` | Break lines after this many characters (76 for MIME, 0 for none) |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `base64`, `base64-encoder`, `base64-url-encode`.

## base85

Encode or decode Base85: Ascii85 (Adobe, with z for zero groups), ZeroMQ Z85 or RFC 1924 (git, Python b85)

Ascii85 with delimiters:

```bash
kimoyo base85 'Hello, World!' --delimiters
```

Decode Z85:

```bash
kimoyo base85 HelloWorld --direction decode --variant z85
```

RFC 1924 like Python b85encode:

```bash
kimoyo base85 hello --variant rfc1924
```

Over MCP (`run_tool`):

```json
{
  "name": "base85",
  "arguments": {
    "text": "Hello, World!",
    "delimiters": true
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 16777216 characters | no |  | Text to encode, or Base85 to decode |
| `input` | path to an existing file | no |  | File to encode instead of text |
| `direction` | one of: encode, decode | no | `encode` | Encode or decode |
| `variant` | one of: ascii85, z85, rfc1924 | no | `ascii85` | Alphabet and framing |
| `delimiters` | boolean | no | `false` | Wrap Ascii85 output in \<~ ~> |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `ascii85`, `z85`, `base85-decode`.

## chmod

Translate Unix permissions between octal (755), symbolic (u=rwx,g=rx,o=rx) and ls form (rwxr-xr-x), or apply a umask

Octal to symbolic:

```bash
kimoyo chmod 755
```

Apply a relative change:

```bash
kimoyo chmod a+x --base 644
```

Read a umask:

```bash
kimoyo chmod 022 --umask
```

Over MCP (`run_tool`):

```json
{
  "name": "chmod",
  "arguments": {
    "mode": "755"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `mode` | text, 1 to 64 characters | yes |  | 755, 0644, 4755, rwxr-xr-x, -rw-r--r--, u=rwx,g=rx,o=, a+x or go-w |
| `base` | text, 1 to 4 characters | no | `000` | Starting permissions for relative changes like a+x (octal) |
| `umask` | boolean | no | `false` | Treat `mode` as a umask and show the resulting file and folder permissions |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `chmod-calculator`, `umask-calculator`.

## cidr-split

Split a CIDR block into smaller subnets by new prefix length or by count

Four equal subnets:

```bash
kimoyo cidr-split 10.0.0.0/24 --count 4
```

IPv6 by prefix length:

```bash
kimoyo cidr-split 2001:db8::/32 --new-prefix 34
```

Over MCP (`run_tool`):

```json
{
  "name": "cidr-split",
  "arguments": {
    "cidr": "10.0.0.0/24",
    "count": 4
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `cidr` | text, 2 to 100 characters | yes |  | Network to split, such as 10.0.0.0/16 or 2001:db8::/48 |
| `new_prefix` | integer, 0 to 128 | no |  | Prefix length of each piece |
| `count` | integer, 2 to 4096 | no |  | Number of pieces wanted (rounded up to a power of two) |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `cidr-splitter`, `subnet-divider`.

## code-points

List the Unicode code points of text (U+1F600, 0x41 or 65), or build text from code points

List code points:

```bash
kimoyo code-points 'A😀'
```

Hex notation:

```bash
kimoyo code-points 'Zoë' --format hex
```

Build text from decimals:

```bash
kimoyo code-points '72, 105' --format decimal
```

Over MCP (`run_tool`):

```json
{
  "name": "code-points",
  "arguments": {
    "text": "A😀"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 1000000 characters | yes |  | Text, or code points separated by spaces or commas |
| `direction` | one of: auto, encode, decode | no | `auto` | encode text, decode code points, or auto-detect |
| `format` | one of: unicode, hex, decimal | no | `unicode` | Notation for code points |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `code-point-converter`.

## conventional-commit

Build a Conventional Commits message, or validate an existing one

Build a message:

```bash
kimoyo conventional-commit --type fix --scope parser --description 'handle empty input'
```

Breaking change with footers:

```bash
kimoyo conventional-commit --type feat --scope api --description 'add paging' --breaking-note 'page param removed' --footers 'Refs: #12'
```

Validate a message:

```bash
kimoyo conventional-commit 'Added stuff'
```

Over MCP (`run_tool`):

```json
{
  "name": "conventional-commit",
  "arguments": {
    "type": "fix",
    "scope": "parser",
    "description": "handle empty input"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `message` or `message_file` | text, 1 to 100000 characters | no |  | Commit message to validate; leave out to build one |
| `type` | one of: feat, fix, docs, style, refactor, perf, test, build, ci, chore, revert | no |  | Commit type |
| `scope` | text, 1 to 50 characters | no |  | Optional scope, such as api or parser |
| `description` | text, 1 to 200 characters | no |  | Short imperative summary |
| `body` or `body_file` | text, 1 to 20000 characters | no |  | Longer explanation |
| `breaking` | boolean | no | `false` | Mark as a breaking change with ! |
| `breaking_note` | text, 1 to 1000 characters | no |  | Text for the BREAKING CHANGE footer |
| `footers` | list of 0 to 20 strings | no | `[]` | Footers such as `Refs: #123` or `Reviewed-by: Ann` |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `commit-message`, `commitlint`.

## cron

Explain a cron expression in plain English and list its next run times in a time zone

Weekday mornings:

```bash
kimoyo cron '30 9 * * 1-5' --count 3 --zone UTC --from 2026-01-01T00:00:00Z
```

Daily across a DST change:

```bash
kimoyo cron '30 2 * * *' --count 3 --zone America/New_York --from 2026-03-07
```

Shortcut:

```bash
kimoyo cron @hourly --count 2 --from 2026-01-01T00:10:00Z
```

Over MCP (`run_tool`):

```json
{
  "name": "cron",
  "arguments": {
    "expression": "30 9 * * 1-5",
    "zone": "UTC",
    "from": "2026-01-01T00:00:00Z",
    "count": 3
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `expression` | text, 1 to 200 characters | yes |  | Cron expression with 5, 6 (seconds first) or 7 (year last) fields, or @daily, @hourly... |
| `count` | integer, 1 to 100 | no | `5` | How many upcoming runs to list |
| `zone` | text, 1 to 64 characters | no | `UTC` | Time zone the schedule runs in: an IANA name, UTC, an offset, or local |
| `from` | text, 1 to 100 characters | no |  | Start listing after this time instead of now (any format `timestamp` accepts) |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `cron-helper`, `cron-explainer`, `crontab-guru`.

## css-format

Pretty-print CSS one declaration per line, with strings, url() and comments kept intact

Expand rules:

```bash
kimoyo css-format 'a{color:red;background:url("a b.png")}'
```

Media query with 4 spaces:

```bash
kimoyo css-format '@media (max-width:600px){.x{margin:0 auto}}' --indent 4
```

Over MCP (`run_tool`):

```json
{
  "name": "css-format",
  "arguments": {
    "css": "a{color:red;background:url(\"a b.png\")}"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `css` or `css_file` | text, 1 to 16777216 characters | yes |  | CSS stylesheet |
| `indent` | integer, 1 to 8 | no | `2` | Spaces per indentation level |
| `tabs` | boolean | no | `false` | Indent with tabs |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `css-formatter`, `css-beautifier`.

## css-minify

Minify CSS by removing comments and whitespace, leaving strings and url() untouched

Strip comments and spaces:

```bash
kimoyo css-minify '/* c */ a { color : red ; content: "a  b" }'
```

Keep license comments:

```bash
kimoyo css-minify '/*! MIT */ a { color: red }' --keep-license
```

Over MCP (`run_tool`):

```json
{
  "name": "css-minify",
  "arguments": {
    "css": "/* c */ a { color : red ; content: \"a  b\" }"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `css` or `css_file` | text, 1 to 16777216 characters | yes |  | CSS stylesheet |
| `keep_license` | boolean | no | `false` | Keep /\*! license \*/ comments |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `css-minifier`.

## curl-convert

Convert a curl command into fetch, axios, Python requests, Go, PHP, HTTPie or Rust reqwest code

JSON POST to fetch:

```bash
kimoyo curl-convert 'curl -X POST https://api.example.com/users -H '\''Content-Type: application/json'\'' -d '\''{"name":"Zoë","admin":true}'\'''
```

To Python requests:

```bash
kimoyo curl-convert 'curl -X POST https://api.example.com/users -H '\''Content-Type: application/json'\'' -d '\''{"name":"Zoë","admin":true}'\''' --target python
```

Auth, timeout and TLS flags to Go:

```bash
kimoyo curl-convert 'curl -sL -u ann:pw --max-time 10 -k https://x.dev/api -o out.json' --target go
```

Over MCP (`run_tool`):

```json
{
  "name": "curl-convert",
  "arguments": {
    "command": "curl -X POST https://api.example.com/users -H 'Content-Type: application/json' -d '{\"name\":\"Zoë\",\"admin\":true}'"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `command` or `command_file` | text, 5 to 1000000 characters | yes |  | The curl command, as copied from a browser or docs (bash, zsh or cmd quoting) |
| `target` | one of: curl, fetch, axios, python, go, php, httpie, rust, all | no | `fetch` | Language to generate, or all |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `curl-converter`, `curl-to-fetch`, `curl-to-python`, `curl-to-go`, `curl-to-axios`, `curl-to-php`, `curl-to-rust`, `curl-to-httpie`.

## data-uri

Turn any file into a base64 data URI with its MIME type detected, ready for HTML, CSS or Markdown

Image to a data URI:

```bash
kimoyo data-uri photo.png
```

SVG as a CSS url():

```bash
kimoyo data-uri icon.svg --format css
```

Markdown image:

```bash
kimoyo data-uri photo.png --format markdown
```

Over MCP (`run_tool`):

```json
{
  "name": "data-uri",
  "arguments": {
    "input": "photo.png"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | File to embed |
| `mime` | text, 3 to 255 characters | no |  | MIME type to use instead of the detected one |
| `format` | one of: data-uri, css, html, markdown, base64 | no | `data-uri` | Output form |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `image-to-base64`, `file-to-base64`, `data-uri-generator`.

## git-branch-name

Turn an issue title into a clean git branch name such as feature/ABC-12-add-login

Feature branch with ticket:

```bash
kimoyo git-branch-name 'Add OAuth login (Google & GitHub)!' --ticket abc-12
```

Short fix branch:

```bash
kimoyo git-branch-name 'Fix crash when the user uploads a very large file' --type fix --max-length 30
```

Over MCP (`run_tool`):

```json
{
  "name": "git-branch-name",
  "arguments": {
    "title": "Add OAuth login (Google & GitHub)!",
    "ticket": "abc-12"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `title` | text, 1 to 1000 characters | yes |  | Issue or task title |
| `type` | one of: feature, fix, bugfix, hotfix, chore, docs, refactor, test, release, none | no | `feature` | Branch prefix |
| `ticket` | text, 1 to 40 characters | no |  | Ticket ID such as ABC-123 |
| `max_length` | integer, 10 to 200 | no | `60` | Maximum branch name length |
| `separator` | one of: -, \_ | no | `-` | Word separator |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `branch-name-generator`.

## git-commands

Searchable reference of everyday git commands, each with how to undo it

Search by task:

```bash
kimoyo git-commands 'rename branch'
```

One category:

```bash
kimoyo git-commands --category tags
```

Over MCP (`run_tool`):

```json
{
  "name": "git-commands",
  "arguments": {
    "query": "rename branch"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `query` | text, 1 to 100 characters | no |  | Keyword such as undo commit, rename branch, stash or tag |
| `category` | one of: setup, basics, branches, remote, history, undo, stash, tags, rebase, inspect | no |  | Only this group |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `git-cheatsheet`, `git-undo`.

## github-url-parse

Read owner, repo, branch, path and lines from any GitHub URL and build raw, clone, zip and API links

Blob with a line range:

```bash
kimoyo github-url-parse 'https://github.com/rust-lang/rust/blob/master/src/main.rs#L10-L20'
```

SSH clone address:

```bash
kimoyo github-url-parse git@github.com:getEdith/kimoyo.git
```

Pull request:

```bash
kimoyo github-url-parse https://github.com/o/r/pull/42
```

Over MCP (`run_tool`):

```json
{
  "name": "github-url-parse",
  "arguments": {
    "url": "https://github.com/rust-lang/rust/blob/master/src/main.rs#L10-L20"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `url` | text, 1 to 2000 characters | yes |  | GitHub URL: repo, tree, blob, raw, commit, pull, issue, release, SSH clone or owner/repo |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `github-url-parser`, `github-raw-url`.

## gitignore

Build a .gitignore from built-in templates (Node, Python, Go, Rust, Java, Next.js, Vite, macOS, Windows, JetBrains, VS Code...), merged without duplicates

Rust on macOS:

```bash
kimoyo gitignore --templates rust macos
```

Node with extra patterns:

```bash
kimoyo gitignore --templates node vscode --extra '*.local.db'
```

List templates:

```bash
kimoyo gitignore
```

Over MCP (`run_tool`):

```json
{
  "name": "gitignore",
  "arguments": {
    "templates": [
      "rust",
      "macos"
    ]
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `templates` | list of 0 to 30 strings | no | `[]` | Templates to combine; leave empty to list them |
| `extra` | list of 0 to 200 strings | no | `[]` | Extra patterns to append |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `gitignore-generator`.

## hex-decode

Decode hexadecimal bytes (any spacing, 0x or \x prefixes) back to text or a file

Save raw bytes:

```bash
kimoyo hex-decode 'de ad be ef' -o out/bytes.bin
```

Hex to text:

```bash
kimoyo hex-decode '48 65 6c 6c 6f'
```

Escaped bytes:

```bash
kimoyo hex-decode '\x5a\x6f\xc3\xab'
```

Over MCP (`run_tool`):

```json
{
  "name": "hex-decode",
  "arguments": {
    "text": "de ad be ef",
    "output": "out/bytes.bin"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 16777216 characters | yes |  | Hex digits; spaces, colons, commas, 0x and \x are ignored |
| `to_file` | boolean | no | `false` | Always save the bytes to a file |
| `output` | output path | no |  | File to write binary output to |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `hex-decoder`, `hex-to-text`.

## hex-encode

Encode text or a file as hexadecimal bytes

Bytes with 0x prefixes:

```bash
kimoyo hex-encode 'Hi!' --separator space --prefix
```

Uppercase UTF-8 bytes:

```bash
kimoyo hex-encode 'Zoë' --uppercase
```

Encode a file with colons:

```bash
kimoyo hex-encode --input notes.txt --separator colon
```

Over MCP (`run_tool`):

```json
{
  "name": "hex-encode",
  "arguments": {
    "text": "Hi!",
    "separator": "space",
    "prefix": true
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 16777216 characters | no |  | Text to encode |
| `input` | path to an existing file | no |  | File to encode instead of text |
| `separator` | one of: none, space, colon, comma | no | `none` | Between bytes |
| `uppercase` | boolean | no | `false` | Use A-F instead of a-f |
| `prefix` | boolean | no | `false` | Prefix every byte with 0x |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `hex-encoder`, `text-to-hex`.

## html-bundle

Combine HTML, CSS and JavaScript (inline text or files) into one self-contained HTML file that opens in any browser: linked stylesheets, scripts, images, fonts and CSS url() assets are inlined as data URIs, with optional minifying

HTML, CSS and JS into one page:

```bash
kimoyo html-bundle --html '<h1>Hello</h1><button id="go">Go</button>' --css 'h1 { color: teal; }' --js 'document.getElementById('\''go'\'').onclick = () => alert('\''hi'\'');' --title Playground -o out/playground.html
```

Inline local images:

```bash
kimoyo html-bundle --html '<img src="photo.png" alt="Photo">' --base-dir project -o out/photo.html
```

Minify a page:

```bash
kimoyo html-bundle --html-file page.html --minify -o out/page.min.html
```

Over MCP (`run_tool`):

```json
{
  "name": "html-bundle",
  "arguments": {
    "html": "<h1>Hello</h1><button id=\"go\">Go</button>",
    "css": "h1 { color: teal; }",
    "js": "document.getElementById('go').onclick = () => alert('hi');",
    "title": "Playground",
    "output": "out/playground.html"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `html` | text, 1 to 16777216 characters | no |  | HTML page or body fragment; a fragment is wrapped in a full page |
| `html_file` | path to an existing file | no |  | HTML file to bundle; relative asset paths resolve from its folder |
| `css` | text, 1 to 16777216 characters | no |  | CSS to add in a \<style> tag |
| `css_files` | 1 to 100 paths to existing files | no |  | CSS files to add, in order; their url() assets resolve from each file's folder |
| `js` | text, 1 to 16777216 characters | no |  | JavaScript to add in a \<script> tag at the end of the body |
| `js_files` | 1 to 100 paths to existing files | no |  | JavaScript files to add, in order |
| `base_dir` | path to an existing folder | no |  | Folder that relative asset paths resolve from; defaults to the HTML file's folder, or the current folder |
| `title` | text, 1 to 300 characters | no |  | Page title, used when wrapping a fragment or replacing the page's title |
| `minify` | boolean | no | `false` | Minify the HTML, CSS and JavaScript |
| `output` | output path | no |  | Output HTML file |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `html-playground`, `css-playground`, `html-inliner`, `single-file-html`.

## html-decode

Decode HTML entities (named, decimal and hex) back to plain characters

Named, decimal and hex:

```bash
kimoyo html-decode '&lt;p&gt;Caf&eacute; &#233; &#xE9; &euro;'
```

Decode a file:

```bash
kimoyo html-decode --text-file page.html
```

Over MCP (`run_tool`):

```json
{
  "name": "html-decode",
  "arguments": {
    "text": "&lt;p&gt;Caf&eacute; &#233; &#xE9; &euro;"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 16777216 characters | yes |  | Text with entities like &amp;, &eacute;, &#233; or &#xE9; |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `html-entity-decoder`, `html-unescape`.

## html-encode

Escape text as HTML entities: just the special characters, or every non-ASCII character too

Escape markup:

```bash
kimoyo html-encode '<a href="x">Café & Zoë</a>'
```

Named entities for accents:

```bash
kimoyo html-encode 'Café ©' --scope non-ascii
```

Hex entities for emoji:

```bash
kimoyo html-encode 'Café 😀' --scope non-ascii --style hex
```

Over MCP (`run_tool`):

```json
{
  "name": "html-encode",
  "arguments": {
    "text": "<a href=\"x\">Café & Zoë</a>"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 16777216 characters | yes |  | Text to escape |
| `scope` | one of: minimal, non-ascii | no | `minimal` | minimal = & \< > " ', non-ascii = also every non-ASCII character |
| `style` | one of: named, hex, decimal | no | `named` | Entity style for non-ASCII characters |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `html-entities`, `html-encoder`, `html-escape`.

## html-format

Pretty-print HTML with consistent indentation, keeping pre, textarea, script and style content intact

Indent nested tags:

```bash
kimoyo html-format '<div><p>Hello <b>world</b></p><ul><li>One</li><li>Two</li></ul></div>'
```

Format a page with tabs:

```bash
kimoyo html-format --tabs --html-file page.html
```

Over MCP (`run_tool`):

```json
{
  "name": "html-format",
  "arguments": {
    "html": "<div><p>Hello <b>world</b></p><ul><li>One</li><li>Two</li></ul></div>"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `html` or `html_file` | text, 1 to 16777216 characters | yes |  | HTML markup |
| `indent` | integer, 1 to 8 | no | `2` | Spaces per indentation level |
| `tabs` | boolean | no | `false` | Indent with tabs |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `html-formatter`, `html-beautifier`.

## html-minify

Minify HTML: drop comments and collapse whitespace, keeping pre and textarea exact and minifying inline CSS

Collapse whitespace and inline CSS:

```bash
kimoyo html-minify $'<!-- note --><div>\n   <p>Hello   <b>world</b></p>\n<style> a { color : red ; } </style></div>'
```

Keep comments:

```bash
kimoyo html-minify '<!-- keep --><p>  a  </p>' --keep-comments
```

Over MCP (`run_tool`):

```json
{
  "name": "html-minify",
  "arguments": {
    "html": "<!-- note --><div>\n   <p>Hello   <b>world</b></p>\n<style> a { color : red ; } </style></div>"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `html` or `html_file` | text, 1 to 16777216 characters | yes |  | HTML markup |
| `keep_comments` | boolean | no | `false` | Keep HTML comments |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `html-minifier`.

## http-client

Send a real HTTP or HTTPS request over the network (GET, POST, PUT, PATCH, DELETE, HEAD) with headers, query, JSON, form, raw, file or multipart bodies, basic or bearer auth, redirects and a timeout, then show the status, headers, timing and body. Also runs a pasted curl command. This is the only Kimoyo tool that reaches the network

GET with a query:

```bash
kimoyo http-client http://127.0.0.1:8080/get --query 'q=kimoyo tools' page=2
```

POST JSON with a bearer token:

```bash
kimoyo http-client http://127.0.0.1:8080/items --method POST --json-body '{"name":"Zoë","admin":true}' --bearer secret-token
```

Run a curl command:

```bash
kimoyo http-client --curl 'curl -X PUT http://127.0.0.1:8080/items/7 -H '\''Content-Type: application/json'\'' -d '\''{"done":true}'\'''
```

Over MCP (`run_tool`):

```json
{
  "name": "http-client",
  "arguments": {
    "url": "http://127.0.0.1:8080/get",
    "query": [
      "q=kimoyo tools",
      "page=2"
    ]
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `url` | text, 1 to 8192 characters | no |  | URL to request; https:// is assumed when no scheme is given |
| `curl` or `curl_file` | text, 5 to 1000000 characters | no |  | A curl command to run instead of `url`, as copied from a browser or docs; the other arguments override its parts |
| `method` | one of: GET, POST, PUT, PATCH, DELETE, HEAD, OPTIONS | no |  | HTTP method; defaults to GET, or POST when a body is given |
| `headers` | list of 1 to 200 strings | no |  | Request headers as "Name: value" |
| `query` | list of 1 to 500 strings | no |  | Query parameters to append as key=value; they are URL-encoded |
| `json_body` or `json_body_file` | text, 1 to 16777216 characters | no |  | JSON body; sets Content-Type: application/json |
| `form` | list of 1 to 500 strings | no |  | URL-encoded form fields as key=value; sets Content-Type: application/x-www-form-urlencoded |
| `data` or `data_file` | text, 1 to 16777216 characters | no |  | Raw text body, sent as given |
| `body_file` | path to an existing file | no |  | Send this file's bytes as the body |
| `multipart` | list of 1 to 200 strings | no |  | multipart/form-data fields as name=value, or name=@path to upload a file |
| `content_type` | text, 1 to 200 characters | no |  | Content-Type for the body, overriding the default |
| `user` | text, 1 to 1000 characters | no |  | Basic auth credentials as user:password |
| `bearer` | text, 1 to 8000 characters | no |  | Bearer token for the Authorization header |
| `max_redirects` | integer, 0 to 50 | no |  | Redirects to follow; 0 returns the redirect response itself. Defaults to 10, or to 0 for a curl command without -L |
| `timeout` | number, 0.1 to 3600 | no |  | Give up after this many seconds for the whole request. Defaults to 30, or to the timeout set in the `curl` command |
| `max_mb` | integer, 1 to 2048 | no | `100` | Largest response body to read, in megabytes |
| `insecure` | boolean | no | `false` | Skip TLS certificate verification, like curl -k; only for local test servers |
| `raw` | boolean | no | `false` | Print the body exactly as received instead of pretty-printing JSON |
| `allow_error_status` | boolean | no | `false` | Return 4xx and 5xx responses as results instead of failing |
| `output` | output path | no |  | Save the response body to this file; nothing is written without it, so pass it for binary or very large bodies |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Reaches the network: it sends requests to the URLs you give it.

Writes files.

Aliases: `api-tester`, `rest-client`, `http-request`, `curl-runner`, `postman-alternative`.

## http-headers

Reference for common HTTP request, response and security headers with examples

One header:

```bash
kimoyo http-headers content-security-policy
```

CORS headers:

```bash
kimoyo http-headers cors
```

Over MCP (`run_tool`):

```json
{
  "name": "http-headers",
  "arguments": {
    "query": "content-security-policy"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `query` | text, 1 to 100 characters | no |  | Header name or keyword (cache, cors, security); leave out to list all |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `http-headers-reference`, `http-header-lookup`.

## http-snippet

Generate an HTTP request as curl, fetch, axios, Python, Go, PHP, HTTPie or Rust code from method, URL, headers and body

POST JSON as curl:

```bash
kimoyo http-snippet https://api.example.com/items --method POST --headers 'Accept: application/json' --body '{"a":1}'
```

Bearer token with fetch:

```bash
kimoyo http-snippet https://api.example.com/me --bearer tok123 --target fetch
```

Multipart upload with HTTPie:

```bash
kimoyo http-snippet x.dev/up --method POST --form n=1 f=@a.txt --target httpie
```

Over MCP (`run_tool`):

```json
{
  "name": "http-snippet",
  "arguments": {
    "url": "https://api.example.com/items",
    "method": "POST",
    "headers": [
      "Accept: application/json"
    ],
    "body": "{\"a\":1}"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `url` | text, 1 to 8000 characters | yes |  | Request URL |
| `method` | one of: GET, POST, PUT, PATCH, DELETE, HEAD, OPTIONS | no | `GET` | HTTP method |
| `headers` | list of 0 to 100 strings | no | `[]` | Headers as `Name: value` |
| `body` or `body_file` | text, 1 to 16777216 characters | no |  | Raw request body; JSON is detected |
| `form` | list of 0 to 100 strings | no | `[]` | Multipart fields as name=value, or name=@path for files |
| `user` | text, 1 to 1000 characters | no |  | Basic auth as user:password |
| `bearer` | text, 1 to 8000 characters | no |  | Bearer token for the Authorization header |
| `timeout` | integer, 0 to 3600 | no | `0` | Timeout in seconds (0 for none) |
| `insecure` | boolean | no | `false` | Skip TLS certificate checks |
| `follow` | boolean | no | `false` | Follow redirects |
| `target` | one of: curl, fetch, axios, python, go, php, httpie, rust, all | no | `curl` | Language to generate, or all |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `curl-generator`, `fetch-generator`, `axios-generator`, `httpie-generator`, `python-requests-generator`.

## http-status

Look up HTTP status codes by number, class (4xx) or keyword, or list them all

Look up a code:

```bash
kimoyo http-status 418
```

Search by keyword:

```bash
kimoyo http-status 'rate limit'
```

Every redirect:

```bash
kimoyo http-status 3xx
```

Over MCP (`run_tool`):

```json
{
  "name": "http-status",
  "arguments": {
    "query": "418"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `query` | text, 1 to 100 characters | no |  | Code (404), class (5xx) or keyword (redirect, rate limit); leave out to list all |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `http-status-codes`, `status-code-lookup`.

## ip-convert

Convert an IP address between dotted, integer, hex, binary, IPv4-mapped IPv6 and reverse-DNS forms

Dotted to every form:

```bash
kimoyo ip-convert 192.168.0.1
```

Integer back to an address:

```bash
kimoyo ip-convert 3232235521
```

Expand IPv6:

```bash
kimoyo ip-convert 2001:db8::1
```

Over MCP (`run_tool`):

```json
{
  "name": "ip-convert",
  "arguments": {
    "ip": "192.168.0.1"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `ip` | text, 1 to 200 characters | yes |  | IPv4 or IPv6 address, an integer, 0x hex, or dotted binary |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `ip-converter`, `ip-to-decimal`, `ip-to-binary`.

## ip-range-to-cidr

Turn an IP range (start and end) into the smallest list of CIDR blocks

Range in one argument:

```bash
kimoyo ip-range-to-cidr '192.168.0.10 - 192.168.0.20'
```

Start and end:

```bash
kimoyo ip-range-to-cidr 10.0.0.0 --end 10.0.3.255
```

Over MCP (`run_tool`):

```json
{
  "name": "ip-range-to-cidr",
  "arguments": {
    "start": "192.168.0.10 - 192.168.0.20"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `start` | text, 2 to 200 characters | yes |  | First address, or a whole range like 10.0.0.0 - 10.0.3.255 |
| `end` | text, 2 to 100 characters | no |  | Last address |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `range-to-cidr`.

## json-escape

Escape text into a JSON string literal, or unescape a JSON string back to text

Escape quotes and new lines:

```bash
kimoyo json-escape $'He said "hi"\nnext'
```

Unescape a JSON string:

```bash
kimoyo json-escape '"caf\u00e9\nbar"' --mode unescape
```

Wrap in quotes:

```bash
kimoyo json-escape $'tab\there' --wrap
```

Over MCP (`run_tool`):

```json
{
  "name": "json-escape",
  "arguments": {
    "text": "He said \"hi\"\nnext"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 1073741824 characters | yes |  | The text to escape, or the JSON string to unescape |
| `mode` | one of: escape, unescape | no | `escape` | Escape or unescape |
| `wrap` | boolean | no | `false` | Wrap escaped output in double quotes |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `json-unescape`, `json-stringify`.

## json-to-typescript

Generate TypeScript interfaces from JSON samples, with optional fields and union types

Interfaces for a file:

```bash
kimoyo json-to-typescript --text-file data.json
```

Optional fields as a type alias:

```bash
kimoyo json-to-typescript '[{"id":1,"name":"a"},{"id":2}]' --root User --style type --each
```

Over MCP (`run_tool`):

```json
{
  "name": "json-to-typescript",
  "arguments": {
    "text_file": "data.json"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 1073741824 characters | yes |  | A JSON sample; JSON Lines or several concatenated documents count as separate samples |
| `root` | text, 1 to 100 characters | no | `Root` | Name of the top-level type |
| `style` | one of: interface, type | no | `interface` | Declare object shapes as interfaces or type aliases |
| `each` | boolean | no | `false` | Treat the items of a top-level array as separate samples |
| `no_export` | boolean | no | `false` | Do not add the export keyword |
| `output` | output path | no |  | Write the result to this file instead of printing it |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `json-to-ts`, `json-to-interface`.

## jwk-inspect

Inspect a JWK or JWKS: key type, size, curve, use, algorithm, private parts, RFC 7638 thumbprints and problems

RFC 7638 thumbprint:

```bash
kimoyo jwk-inspect '{"kty":"RSA","n":"0vx7agoebGcQSuuPiLJXZptN9nndrQmbXEps2aiAFbWhM78LhWx4cbbfAAtVT86zwu1RK7aPFFxuhDR1L6tSoc_BJECPebWKRXjBZCiFV4n3oknjhMstn64tZ_2W-5JsGY4Hc5n9yBXArwl93lqt7_RN5w6Cf0h4QyQ5v-65YGjQR0_FDW2QvzqY368QQMicAtaSqzs8KJZgnYb9c7d0zgdAZHzu6qMQvRL5hajrn1n91CbOpbISD08qNLyrdkt-bFTWhAI4vMQFh6WeZu0fM4lFd2NcRwr3XPksINHaQ-G_xBniIqbw0Ls1jF44-csFCur-kEgU8awapJzKnqDKgw","e":"AQAB","alg":"RS256","kid":"2011-04-29"}'
```

A key set:

```bash
kimoyo jwk-inspect '{"keys":[{"kty":"EC","crv":"P-256","x":"MKBCTNIcKUSDii11ySs3526iDZ8AiTo7Tu6KPAqv7D4","y":"4Etl6SRW2YiLUrN5vfvVHuhp7x8PxltmWWlbbM4IFyM","use":"enc","kid":"1"},{"kty":"OKP","crv":"Ed25519","x":"11qYAYKxCrfVS_7TyWQHOg7hcvPapiMlrwIaaPcHURo"}]}'
```

Over MCP (`run_tool`):

```json
{
  "name": "jwk-inspect",
  "arguments": {
    "text": "{\"kty\":\"RSA\",\"n\":\"0vx7agoebGcQSuuPiLJXZptN9nndrQmbXEps2aiAFbWhM78LhWx4cbbfAAtVT86zwu1RK7aPFFxuhDR1L6tSoc_BJECPebWKRXjBZCiFV4n3oknjhMstn64tZ_2W-5JsGY4Hc5n9yBXArwl93lqt7_RN5w6Cf0h4QyQ5v-65YGjQR0_FDW2QvzqY368QQMicAtaSqzs8KJZgnYb9c7d0zgdAZHzu6qMQvRL5hajrn1n91CbOpbISD08qNLyrdkt-bFTWhAI4vMQFh6WeZu0fM4lFd2NcRwr3XPksINHaQ-G_xBniIqbw0Ls1jF44-csFCur-kEgU8awapJzKnqDKgw\",\"e\":\"AQAB\",\"alg\":\"RS256\",\"kid\":\"2011-04-29\"}"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 2 to 4194304 characters | yes |  | A JWK object or a JWKS {"keys": \[...\]} document |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `jwks-inspect`, `jwk-thumbprint`.

## jwt-decode

Decode a JSON Web Token: header, claims, issued/expiry times and status, with optional signature verification

Inspect a token:

```bash
kimoyo jwt-decode 'Bearer eyJ0eXAiOiJKV1QiLCJhbGciOiJIUzI1NiJ9.eyJzdWIiOiI0MiIsImV4cCI6MTcwMDAwMDAwMH0.YtAGwVmbSqO-1-OVgVzcvxNO6mor7H6OMBKx8jSP9ZM'
```

Verify an HMAC signature:

```bash
kimoyo jwt-decode eyJ0eXAiOiJKV1QiLCJhbGciOiJIUzI1NiJ9.eyJzdWIiOiI0MiIsImV4cCI6MTcwMDAwMDAwMH0.YtAGwVmbSqO-1-OVgVzcvxNO6mor7H6OMBKx8jSP9ZM --secret s3cret
```

Allow clock skew:

```bash
kimoyo jwt-decode eyJ0eXAiOiJKV1QiLCJhbGciOiJIUzI1NiJ9.eyJzdWIiOiI0MiIsImV4cCI6MTcwMDAwMDAwMH0.YtAGwVmbSqO-1-OVgVzcvxNO6mor7H6OMBKx8jSP9ZM --leeway 3600
```

Over MCP (`run_tool`):

```json
{
  "name": "jwt-decode",
  "arguments": {
    "token": "Bearer eyJ0eXAiOiJKV1QiLCJhbGciOiJIUzI1NiJ9.eyJzdWIiOiI0MiIsImV4cCI6MTcwMDAwMDAwMH0.YtAGwVmbSqO-1-OVgVzcvxNO6mor7H6OMBKx8jSP9ZM"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `token` or `token_file` | text, 5 to 100000 characters | yes |  | The JWT, with or without a `Bearer ` prefix |
| `secret` | text, 1 to 4096 characters | no |  | HMAC secret to verify HS256/384/512 signatures |
| `secret_base64` | boolean | no | `false` | The secret is base64 encoded |
| `key` | path to an existing file | no |  | Public key to verify RS/PS/ES/EdDSA signatures: PEM, JWK or JWKS (matched by kid) |
| `leeway` | integer, 0 to 86400 | no | `0` | Clock skew allowed when checking exp and nbf, in seconds |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `jwt-decoder`, `jwt-inspect`, `jwt-verify`.

## jwt-sign

Create a signed JSON Web Token with HS256/384/512, RS256/384/512, PS256/384/512, ES256/384 or EdDSA

HS256 with fixed claims:

```bash
kimoyo jwt-sign --claims '{"sub":"1234567890","name":"Zoë","admin":true}' --secret your-256-bit-secret --no-iat
```

Expiring session token:

```bash
kimoyo jwt-sign --claims '{"role":"editor"}' --secret s3cret --expires-in 1h30m --issuer kimoyo --subject user-42 --key-id main
```

HS512 with a base64 secret and jti:

```bash
kimoyo jwt-sign --algorithm HS512 --secret c2VjcmV0LWtleQ== --secret-base64 --jti
```

Over MCP (`run_tool`):

```json
{
  "name": "jwt-sign",
  "arguments": {
    "claims": {
      "sub": "1234567890",
      "name": "Zoë",
      "admin": true
    },
    "secret": "your-256-bit-secret",
    "no_iat": true
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `claims` | JSON value | no | `{}` | Claims as a JSON object |
| `algorithm` | one of: HS256, HS384, HS512, RS256, RS384, RS512, PS256, PS384, PS512, ES256, ES384, EdDSA | no | `HS256` | Signing algorithm |
| `secret` | text, 1 to 4096 characters | no |  | HMAC secret for HS algorithms |
| `secret_base64` | boolean | no | `false` | The secret is base64 encoded |
| `key` | path to an existing file | no |  | PKCS#8 or PKCS#1 PEM private key for RS, PS, ES and EdDSA |
| `expires_in` | text, 1 to 32 characters | no |  | Set exp this far ahead, such as 3600, 15m, 1h30m, 7d or 2w |
| `not_before` | text, 1 to 32 characters | no |  | Set nbf this far ahead, such as 0, 30s or 5m |
| `issuer` | text, 1 to 512 characters | no |  | iss claim |
| `subject` | text, 1 to 512 characters | no |  | sub claim |
| `audience` | text, 1 to 512 characters | no |  | aud claim |
| `key_id` | text, 1 to 256 characters | no |  | kid header |
| `jti` | boolean | no | `false` | Add a random UUID as the jti claim |
| `no_iat` | boolean | no | `false` | Do not add the iat claim |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `jwt-generator`, `jwt-encode`.

## keyboard-test

Show every key press with its name, modifiers and the raw bytes the terminal sends, until Esc or Ctrl+C

Test keys until Esc:

```bash
kimoyo keyboard-test
```

Stop after ten keys:

```bash
kimoyo keyboard-test --max-keys 10
```

Over MCP (`run_tool`):

```json
{
  "name": "keyboard-test",
  "arguments": {}
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `max_keys` | integer, 1 to 10000 | no | `10000` | Stop on its own after this many key presses |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Interactive: runs in a terminal and is not offered over MCP.

Aliases: `keyboard-tester`, `key-codes`.

## mime-lookup

Find the MIME type for a file extension or name, or the extensions for a MIME type

From a file name:

```bash
kimoyo mime-lookup photo.JPG
```

Extensions for a MIME type:

```bash
kimoyo mime-lookup image/webp
```

Compound extension:

```bash
kimoyo mime-lookup archive.tar.gz
```

Over MCP (`run_tool`):

```json
{
  "name": "mime-lookup",
  "arguments": {
    "query": "photo.JPG"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `query` | text, 1 to 255 characters | yes |  | Extension (png, .tar.gz), file name (photo.JPG) or MIME type (image/webp, image/\*) |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `mime-type-lookup`, `mime-types`.

## nanoid

Generate compact, URL-safe Nano IDs with a custom size or alphabet

Default Nano ID:

```bash
kimoyo nanoid
```

Short numeric codes:

```bash
kimoyo nanoid --size 6 --count 3 --alphabet 0123456789
```

Over MCP (`run_tool`):

```json
{
  "name": "nanoid",
  "arguments": {}
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `size` | integer, 2 to 256 | no | `21` | Characters per ID |
| `count` | integer, 1 to 10000 | no | `1` | How many to generate |
| `alphabet` | text, 2 to 256 characters | no | `_-0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ` | Characters to draw from |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `nanoid-generator`.

## number-base

Convert whole numbers of any size between bases 2 to 36 (binary, octal, decimal, hex, base36...)

Hex to every common base:

```bash
kimoyo number-base 0xFF
```

Big decimal to uppercase hex:

```bash
kimoyo number-base 123456789012345678901234567890 --to 16 --uppercase
```

Base 36 to decimal:

```bash
kimoyo number-base zz --from 36 --to 10
```

Over MCP (`run_tool`):

```json
{
  "name": "number-base",
  "arguments": {
    "number": "0xFF"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `number` | text, 1 to 2000 characters | yes |  | Number to convert; 0x, 0o and 0b prefixes are detected; \_ and spaces are ignored |
| `from` | integer, 2 to 36 | no |  | Base of the input (2 to 36); detected from the prefix, else 10 |
| `to` | integer, 2 to 36 | no |  | Target base (2 to 36); leave out to see the common bases |
| `uppercase` | boolean | no | `false` | Use uppercase letters for digits above 9 |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `number-base-converter`, `base-converter`, `hex-to-decimal`, `decimal-to-hex`, `decimal-to-binary`, `binary-to-decimal`.

## punycode

Convert internationalized domain names and URLs to Punycode (xn--) and back, using IDNA (UTS 46) rules

Domain to ASCII:

```bash
kimoyo punycode 'münchen.de'
```

Decode a URL:

```bash
kimoyo punycode 'https://xn--bcher-kva.example/path?q=1' --direction decode
```

Raw Punycode label:

```bash
kimoyo punycode mnchen-3ya --raw
```

Over MCP (`run_tool`):

```json
{
  "name": "punycode",
  "arguments": {
    "text": "münchen.de"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 100000 characters | yes |  | Domains, URLs or labels, one per line |
| `direction` | one of: auto, encode, decode | no | `auto` | auto encodes Unicode and decodes xn-- names |
| `raw` | boolean | no | `false` | Convert a bare Punycode string with no IDNA rules and no xn-- prefix |
| `strict` | boolean | no | `false` | Apply STD3 hostname rules and DNS length limits when encoding |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `idn`, `idn-to-ascii`, `punycode-decode`.

## query-string-build

Build a URL query string from a JSON object, with arrays and nested objects

Arrays with brackets:

```bash
kimoyo query-string-build --params '{"q":"rust lang","tags":["a","b"],"filter":{"min":1}}' --arrays brackets
```

Append to a URL:

```bash
kimoyo query-string-build --params '{"page":2,"sort":"new"}' --url 'https://x.dev/list#top'
```

Comma arrays, sorted, plus spaces:

```bash
kimoyo query-string-build --params '{"z":"a b","ids":[3,1,2]}' --arrays comma --plus-spaces --sort
```

Over MCP (`run_tool`):

```json
{
  "name": "query-string-build",
  "arguments": {
    "params": {
      "q": "rust lang",
      "tags": [
        "a",
        "b"
      ],
      "filter": {
        "min": 1
      }
    },
    "arrays": "brackets"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `params` | JSON value | yes |  | Parameters as a JSON object; arrays repeat keys, objects nest as a\[b\] |
| `url` | text, 1 to 2000 characters | no |  | Base URL to append the query to |
| `arrays` | one of: repeat, brackets, index, comma | no | `repeat` | How to write arrays |
| `plus_spaces` | boolean | no | `false` | Encode spaces as + instead of %20 |
| `sort` | boolean | no | `false` | Sort keys alphabetically |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `query-string-builder`.

## query-string-parse

Parse a query string or URL into JSON; repeated and key\[\] parameters become arrays, a\[b\] nests

Nested and repeated keys:

```bash
kimoyo query-string-parse 'https://x.dev/s?q=rust+lang&tags[]=a&tags[]=b&f[min]=1#top'
```

Flat keys:

```bash
kimoyo query-string-parse '?a[b]=1&a[b]=2' --flat
```

Over MCP (`run_tool`):

```json
{
  "name": "query-string-parse",
  "arguments": {
    "text": "https://x.dev/s?q=rust+lang&tags[]=a&tags[]=b&f[min]=1#top"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 1000000 characters | yes |  | Query string, with or without ?, or a full URL |
| `flat` | boolean | no | `false` | Do not interpret key\[\] and a\[b\] brackets |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `query-string-parser`, `query-params`.

## random-string

Generate random strings from letters, digits, hex, symbols or your own alphabet

128-bit hex token:

```bash
kimoyo random-string --length 32 --charset hex
```

Readable codes:

```bash
kimoyo random-string --length 10 --count 3 --charset uppercase --exclude-similar
```

Over MCP (`run_tool`):

```json
{
  "name": "random-string",
  "arguments": {
    "length": 32,
    "charset": "hex"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `length` | integer, 1 to 4096 | no | `16` | Characters per string |
| `count` | integer, 1 to 1000 | no | `1` | How many strings |
| `charset` | one of: alphanumeric, letters, lowercase, uppercase, digits, hex, base64url, symbols | no | `alphanumeric` | Characters to use |
| `alphabet` | text, 2 to 1024 characters | no |  | Custom characters to use instead of `charset` |
| `exclude_similar` | boolean | no | `false` | Leave out look-alike characters such as 0 O o 1 l I |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `random-string-generator`, `random-token`.

## regex-escape

Escape text so it matches literally inside a regular expression

Escape for Rust:

```bash
kimoyo regex-escape 'price: $5.00 (approx.)'
```

Escape for JavaScript:

```bash
kimoyo regex-escape '1/2 [a]' --flavor js
```

Over MCP (`run_tool`):

```json
{
  "name": "regex-escape",
  "arguments": {
    "text": "price: $5.00 (approx.)"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 1000000 characters | yes |  | Text to escape |
| `flavor` | one of: rust, js, pcre | no | `rust` | Regex dialect to escape for |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `escape-regex`.

## regex-extract

Pull out every match of a regular expression, or one capture group of it, one per line

Unique named group:

```bash
kimoyo regex-extract 'a=1, b=2, a=1' --pattern '(?<key>\w)=(\d)' --group key --unique
```

Sorted numbers:

```bash
kimoyo regex-extract 'v10 v2 v33' --pattern 'v(\d+)' --group 1 --sort
```

Over MCP (`run_tool`):

```json
{
  "name": "regex-extract",
  "arguments": {
    "text": "a=1, b=2, a=1",
    "pattern": "(?<key>\\w)=(\\d)",
    "group": "key",
    "unique": true
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 16777216 characters | yes |  | Text to search |
| `pattern` | text, 1 to 2000 characters | yes |  | Regular expression (Rust syntax), optionally written as /pattern/flags with flags i, m, s, x, U |
| `ignore_case` | boolean | no | `false` | Case-insensitive matching (flag i) |
| `multiline` | boolean | no | `false` | ^ and $ match at line breaks (flag m) |
| `dot_all` | boolean | no | `false` | . also matches newlines (flag s) |
| `extended` | boolean | no | `false` | Ignore whitespace and # comments in the pattern (flag x) |
| `group` | text, 1 to 64 characters | no | `0` | Capture group to output: a number or a group name (0 is the whole match) |
| `unique` | boolean | no | `false` | Drop repeated values |
| `sort` | boolean | no | `false` | Sort the values |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `regex-match-extractor`, `regex-extractor`.

## regex-library

Ready-made regular expressions for emails, URLs, IPs, dates, UUIDs, colors, phones, postal codes, semver and more; list, show or test them

Test candidates:

```bash
kimoyo regex-library email --text $'a@b.co\nnope'
```

Show a pattern:

```bash
kimoyo regex-library uuid
```

List every pattern:

```bash
kimoyo regex-library
```

Over MCP (`run_tool`):

```json
{
  "name": "regex-library",
  "arguments": {
    "name": "email",
    "text": "a@b.co\nnope"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `name` | one of: email, url, domain, ipv4, ipv4-cidr, ipv6, mac-address, port, uuid, hex-color, rgb-color, date-iso, date-us, date-eu, time-24h, time-12h, datetime-iso, phone-e164, phone-us, postal-us, postal-uk, postal-ca, postal-in, postal-de, postal-jp, semver, slug, username, credit-card, ssn-us, iban, hashtag, mention, jwt, base64, md5, sha1, sha256, git-sha, html-tag, html-comment, markdown-link, integer, number, currency-usd, latitude, longitude, unix-path, windows-path, emoji | no |  | Pattern to show or test; leave out to list all |
| `text` or `text_file` | text, 1 to 16777216 characters | no |  | Text to test, one candidate per line, and to search for matches |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `common-regex`, `regex-cheatsheet`.

## regex-split

Split text wherever a regular expression matches

Split on commas:

```bash
kimoyo regex-split 'a, b,,c' --pattern ',\s*' --remove-empty
```

At most two pieces:

```bash
kimoyo regex-split key=value=more --pattern = --limit 2
```

Over MCP (`run_tool`):

```json
{
  "name": "regex-split",
  "arguments": {
    "text": "a, b,,c",
    "pattern": ",\\s*",
    "remove_empty": true
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 16777216 characters | yes |  | Text to search |
| `pattern` | text, 1 to 2000 characters | yes |  | Regular expression (Rust syntax), optionally written as /pattern/flags with flags i, m, s, x, U |
| `ignore_case` | boolean | no | `false` | Case-insensitive matching (flag i) |
| `multiline` | boolean | no | `false` | ^ and $ match at line breaks (flag m) |
| `dot_all` | boolean | no | `false` | . also matches newlines (flag s) |
| `extended` | boolean | no | `false` | Ignore whitespace and # comments in the pattern (flag x) |
| `limit` | integer, 0 to 1000000 | no | `0` | Maximum number of pieces (0 for no limit) |
| `trim` | boolean | no | `false` | Trim spaces around every piece |
| `remove_empty` | boolean | no | `false` | Drop empty pieces |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `regex-splitter`.

## regex-test

Run a regular expression against text and list every match with positions, numbered and named groups

Named groups and a replacement:

```bash
kimoyo regex-test 'née 2024-05-01 and 1999-12-31' --pattern '(?<year>\d{4})-(\d{2})-(\d{2})' --replace '$year'
```

JavaScript literal with flags:

```bash
kimoyo regex-test 'Foo foo FOO' --pattern /foo/gi
```

Emails in a file:

```bash
kimoyo regex-test --pattern '[\w.+-]+@[\w-]+\.\w+' --text-file notes.txt
```

Over MCP (`run_tool`):

```json
{
  "name": "regex-test",
  "arguments": {
    "text": "née 2024-05-01 and 1999-12-31",
    "pattern": "(?<year>\\d{4})-(\\d{2})-(\\d{2})",
    "replace": "$year"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 16777216 characters | yes |  | Text to search |
| `pattern` | text, 1 to 2000 characters | yes |  | Regular expression (Rust syntax), optionally written as /pattern/flags with flags i, m, s, x, U |
| `ignore_case` | boolean | no | `false` | Case-insensitive matching (flag i) |
| `multiline` | boolean | no | `false` | ^ and $ match at line breaks (flag m) |
| `dot_all` | boolean | no | `false` | . also matches newlines (flag s) |
| `extended` | boolean | no | `false` | Ignore whitespace and # comments in the pattern (flag x) |
| `replace` | text, 0 to 2000 characters | no |  | Also show the text with every match replaced; $1 or ${name} refer to groups |
| `max_matches` | integer, 1 to 100000 | no | `1000` | Stop after this many matches |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `regex-tester`, `regex-match`.

## semver-bump

Increment a version the way npm version does: major, minor, patch, pre\* or prerelease

Minor release:

```bash
kimoyo semver-bump 1.2.3 --release minor
```

First release candidate:

```bash
kimoyo semver-bump 1.2.3 --release premajor --preid rc
```

Next prerelease:

```bash
kimoyo semver-bump 1.2.3-rc.0 --release prerelease
```

Over MCP (`run_tool`):

```json
{
  "name": "semver-bump",
  "arguments": {
    "version": "1.2.3",
    "release": "minor"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `version` | text, 1 to 256 characters | yes |  | Current version |
| `release` | one of: major, minor, patch, premajor, preminor, prepatch, prerelease | no | `patch` | Which part to bump |
| `preid` | text, 1 to 50 characters | no |  | Prerelease identifier such as alpha, beta or rc |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `version-bump`.

## semver-compare

Compare two semantic versions, or sort a list of them, using semver precedence

Compare two versions:

```bash
kimoyo semver-compare --versions 1.2.3 2.0.0
```

Sort prereleases:

```bash
kimoyo semver-compare --versions 1.0.0 1.0.0-rc.1 1.0.0-beta.11 1.0.0-beta.2 1.0.0-alpha
```

Newest first:

```bash
kimoyo semver-compare --versions 1.10.0 1.2.0 0.9.9 --descending
```

Over MCP (`run_tool`):

```json
{
  "name": "semver-compare",
  "arguments": {
    "versions": [
      "1.2.3",
      "2.0.0"
    ]
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `versions` | list of 2 to 1000 strings | yes |  | Two versions to compare, or more to sort |
| `descending` | boolean | no | `false` | Sort newest first |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `semver-sort`.

## semver-parse

Parse a semantic version into major, minor, patch, prerelease and build, with its next versions

Prerelease with build metadata:

```bash
kimoyo semver-parse v1.4.2-beta.3+sha.5
```

Next versions of a release:

```bash
kimoyo semver-parse 2.0.0
```

Over MCP (`run_tool`):

```json
{
  "name": "semver-parse",
  "arguments": {
    "version": "v1.4.2-beta.3+sha.5"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `version` | text, 1 to 256 characters | yes |  | Version such as 1.4.2-beta.3+sha.5 (a leading v is allowed) |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `semver-parser`, `semver-validate`.

## semver-range

Check versions against an npm range (^1.2, ~1.2.3, >=1 \<2, 1.x, 1 - 2, \|\|) and find the best match

Caret range:

```bash
kimoyo semver-range '^1.2.0' --versions 1.1.9 1.2.0 1.9.3 2.0.0
```

Union of ranges:

```bash
kimoyo semver-range '~0.3.1 || >=2 <2.1' --versions 0.3.9 0.4.0 2.0.5
```

Explain a range:

```bash
kimoyo semver-range 1.x
```

Over MCP (`run_tool`):

```json
{
  "name": "semver-range",
  "arguments": {
    "range": "^1.2.0",
    "versions": [
      "1.1.9",
      "1.2.0",
      "1.9.3",
      "2.0.0"
    ]
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `range` | text, 1 to 1000 characters | yes |  | npm-style range |
| `versions` | list of 0 to 10000 strings | no | `[]` | Versions to test |
| `include_prerelease` | boolean | no | `false` | Let prereleases satisfy ranges without a prerelease tag |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `semver-calculator`, `semver-checker`, `npm-range`.

## sql-format

Pretty-print SQL with indentation and optional keyword case

Pretty-print a query:

```bash
kimoyo sql-format 'select id, name from users where age > 18 and active = true order by name'
```

Lowercase keywords with tabs:

```bash
kimoyo sql-format 'SELECT a FROM t' --tabs --keywords lower
```

Over MCP (`run_tool`):

```json
{
  "name": "sql-format",
  "arguments": {
    "text": "select id, name from users where age > 18 and active = true order by name"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 1073741824 characters | yes |  | SQL to format |
| `indent` | integer, 1 to 8 | no | `2` | Spaces per level |
| `tabs` | boolean | no | `false` | Indent with tabs instead of spaces |
| `keywords` | one of: preserve, upper, lower | no | `upper` | Keyword case |
| `lines_between` | integer, 0 to 5 | no | `1` | Blank lines between statements |
| `dialect` | one of: generic, postgres, sqlserver | no | `generic` | Syntax to recognize |
| `output` | output path | no |  | Write the result to this file instead of printing it |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `sql-formatter`, `sql-beautifier`.

## sql-in-clause

Turn a list of values into a SQL IN (...) clause with correct quoting

Numbers stay unquoted:

```bash
kimoyo sql-in-clause $'1\n2\n3\n2' --column id
```

NOT IN with escaped quotes:

```bash
kimoyo sql-in-clause 'O'\''Brien,Smith' --column name --not
```

Chunks of two:

```bash
kimoyo sql-in-clause 1,2,3,4,5 --column id --chunk 2
```

Over MCP (`run_tool`):

```json
{
  "name": "sql-in-clause",
  "arguments": {
    "text": "1\n2\n3\n2",
    "column": "id"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 1073741824 characters | yes |  | Values separated by new lines, or by commas when there is a single line |
| `column` | text, 1 to 128 characters | no |  | Column name to put before IN |
| `quote` | one of: auto, always, never | no | `auto` | auto quotes values unless all are numbers |
| `separator` | one of: auto, newline, comma, tab, space | no | `auto` | How values are separated; auto uses new lines when present, otherwise commas |
| `dialect` | one of: postgres, mysql, sqlite, sqlserver | no | `postgres` | SQL dialect for string quoting |
| `keep_duplicates` | boolean | no | `false` | Keep repeated values |
| `not` | boolean | no | `false` | Generate NOT IN |
| `chunk` | integer, 0 to 100000 | no | `0` | Split into several IN lists of at most this many values (0 for one list) |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

## sql-minify

Minify SQL: strip comments and collapse whitespace, keeping strings and quoted names intact

Strip comments and spaces:

```bash
kimoyo sql-minify $'SELECT a, -- note\n  b\nFROM t /* x */ WHERE c = \'a  b\''
```

Keep comments:

```bash
kimoyo sql-minify $'SELECT 1 /* keep */\nFROM t' --keep-comments
```

Over MCP (`run_tool`):

```json
{
  "name": "sql-minify",
  "arguments": {
    "text": "SELECT a, -- note\n  b\nFROM t /* x */ WHERE c = 'a  b'"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 1073741824 characters | yes |  | SQL to minify |
| `keep_comments` | boolean | no | `false` | Keep /\* \*/ and -- comments |
| `output` | output path | no |  | Write the result to this file instead of printing it |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `sql-minifier`.

## subnet

IPv4 and IPv6 subnet calculator: network, broadcast, masks, host range, address count and type

IPv4 CIDR:

```bash
kimoyo subnet 192.168.1.130/26
```

Address with a netmask:

```bash
kimoyo subnet '10.20.30.40 255.255.240.0'
```

IPv6 prefix:

```bash
kimoyo subnet 2001:db8:abcd:12::1/48
```

Over MCP (`run_tool`):

```json
{
  "name": "subnet",
  "arguments": {
    "address": "192.168.1.130/26"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `address` | text, 2 to 100 characters | yes |  | CIDR (192.168.1.10/24, 2001:db8::/48), IP plus netmask (10.0.0.5 255.255.255.0), or a bare IP |
| `prefix` | integer, 0 to 128 | no |  | Prefix length when `address` has none (0 to 32 for IPv4, 0 to 128 for IPv6) |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `subnet-calculator`, `ip-subnet-calculator`, `cidr-calculator`, `ipv6-calculator`.

## system-info

Describe this machine and terminal: OS, version, architecture, CPU, memory, terminal size and colors, locale, time zone and Kimoyo version

Describe this machine:

```bash
kimoyo system-info
```

Over MCP (`run_tool`):

```json
{
  "name": "system-info",
  "arguments": {}
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `browser-info`, `device-info`.

## text-codes

Convert text to binary, octal, decimal (ASCII) or hex codes and back

Text to binary:

```bash
kimoyo text-codes Hi
```

Hex bytes back to text:

```bash
kimoyo text-codes 'C3 A9' --format hex --direction decode
```

Decimal code points:

```bash
kimoyo text-codes 'Hé' --format decimal --unit codepoints
```

Over MCP (`run_tool`):

```json
{
  "name": "text-codes",
  "arguments": {
    "text": "Hi"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 1000000 characters | yes |  | Text to encode, or codes to decode |
| `format` | one of: binary, octal, decimal, hex | no | `binary` | Number format of each code |
| `direction` | one of: auto, encode, decode | no | `auto` | encode text, decode codes, or auto-detect |
| `unit` | one of: bytes, codepoints | no | `bytes` | Encode UTF-8 bytes or Unicode code points |
| `separator` | text, 0 to 10 characters | no | ` ` | Between codes when encoding |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `binary-converter`, `text-to-binary`, `binary-to-text`, `ascii-converter`, `text-to-ascii`, `octal-converter`.

## timestamp

Convert between Unix time (s, ms, us, ns), ISO 8601, RFC 2822 and HTTP dates in any IANA time zone, with relative time

Unix seconds to dates:

```bash
kimoyo timestamp 1700000000 --zone UTC
```

Local time in another zone:

```bash
kimoyo timestamp '2024-07-04 09:30' --zone America/New_York
```

Milliseconds with a custom format:

```bash
kimoyo timestamp 1700000000123 --zone +05:30 --format '%A %d %B %Y %H:%M'
```

Over MCP (`run_tool`):

```json
{
  "name": "timestamp",
  "arguments": {
    "value": "1700000000",
    "zone": "UTC"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `value` | text, 1 to 100 characters | no | `now` | Unix time, ISO 8601, RFC 2822 or HTTP date, YYYY-MM-DD \[HH:MM\[:SS\]\], now, or an offset from now like -2h or +3d |
| `unit` | one of: auto, s, ms, us, ns | no | `auto` | Unit of a numeric value; auto picks by size |
| `zone` | text, 1 to 64 characters | no | `local` | Time zone: an IANA name like Europe/Berlin, UTC, an offset like +05:30, or local |
| `format` | text, 1 to 200 characters | no |  | Extra strftime output, such as %A %d %B %Y %H:%M |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `timestamp-converter`, `unix-timestamp`, `epoch-converter`.

## unicode-escape

Escape text as \u sequences (JS, ES6, Python, Rust, CSS, HTML) or decode any of those escapes

Escape for JavaScript:

```bash
kimoyo unicode-escape 'é😀'
```

Rust escapes:

```bash
kimoyo unicode-escape 'Zoë 👍' --style rust
```

Decode mixed escapes:

```bash
kimoyo unicode-escape '\u00e9\u{1F44D} &#x41;&#66;'
```

Over MCP (`run_tool`):

```json
{
  "name": "unicode-escape",
  "arguments": {
    "text": "é😀"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 1000000 characters | yes |  | Text to escape, or escapes to decode |
| `direction` | one of: auto, escape, unescape | no | `auto` | escape, unescape, or auto-detect |
| `style` | one of: js, es6, python, rust, css, html-hex, html-dec | no | `js` | Escape syntax |
| `scope` | one of: non-ascii, all | no | `non-ascii` | Which characters to escape |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `unicode-converter`, `unicode-unescape`.

## unicode-inspect

Show every character's code point, name, category, UTF-8 bytes and UTF-16 units

Inspect an emoji and an accent:

```bash
kimoyo unicode-inspect 'é😀'
```

Find invisible characters:

```bash
kimoyo unicode-inspect 'a​b'
```

Over MCP (`run_tool`):

```json
{
  "name": "unicode-inspect",
  "arguments": {
    "text": "é😀"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 10000 characters | yes |  | Text to inspect |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `unicode-inspector`, `character-info`.

## url-clean

Strip utm\_ and other tracking parameters (fbclid, gclid, msclkid, mc\_eid, igshid...) from every URL in the text

Strip tracking from text:

```bash
kimoyo url-clean 'See https://shop.dev/p?id=9&utm_source=x&fbclid=abc. Thanks'
```

Only utm parameters:

```bash
kimoyo url-clean 'https://a.dev/?utm_medium=cpc&gclid=1' --utm-only
```

Drop the whole query:

```bash
kimoyo url-clean 'https://a.dev/page?x=1&y=2' --all-params
```

Over MCP (`run_tool`):

```json
{
  "name": "url-clean",
  "arguments": {
    "text": "See https://shop.dev/p?id=9&utm_source=x&fbclid=abc. Thanks"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 16777216 characters | yes |  | One or more URLs, or text containing URLs |
| `remove` | list of 0 to 200 strings | no | `[]` | Extra parameter names to strip |
| `keep` | list of 0 to 200 strings | no | `[]` | Parameter names to keep even if they look like tracking |
| `utm_only` | boolean | no | `false` | Only strip utm\_\* parameters |
| `all_params` | boolean | no | `false` | Strip the whole query string |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `url-cleaner`, `utm-cleaner`, `tracking-param-remover`.

## url-decode

Decode percent-encoded URL text; malformed escapes are left as they are

Decode escapes:

```bash
kimoyo url-decode caf%C3%A9%20%26%20bar
```

Query string with plus signs:

```bash
kimoyo url-decode q=rust+lang%21 --plus-as-space
```

Over MCP (`run_tool`):

```json
{
  "name": "url-decode",
  "arguments": {
    "text": "caf%C3%A9%20%26%20bar"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 16777216 characters | yes |  | Percent-encoded text |
| `plus_as_space` | boolean | no | `false` | Treat + as a space, as in form data and query strings |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `url-decoder`, `percent-decode`.

## url-encode

Percent-encode text for URLs: a component, a whole URI, form data or every reserved character

Encode a component:

```bash
kimoyo url-encode 'a b&c=d/é'
```

Form encoding:

```bash
kimoyo url-encode 'a b&c=d/é' --mode form
```

Encode a whole URI:

```bash
kimoyo url-encode 'https://x.dev/a b?q=é' --mode uri
```

Over MCP (`run_tool`):

```json
{
  "name": "url-encode",
  "arguments": {
    "text": "a b&c=d/é"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 16777216 characters | yes |  | Text to encode |
| `mode` | one of: component, uri, form, strict | no | `component` | component = encodeURIComponent, uri = encodeURI, form = x-www-form-urlencoded (space as +), strict = only A-Z a-z 0-9 - . \_ ~ kept |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `url-encoder`, `percent-encode`.

## url-parse

Split a URL into scheme, user, host, port, path segments, query parameters and fragment

Full URL:

```bash
kimoyo url-parse 'https://user:p%40ss@example.com:8443/a/b%20c?q=1&q=2#frag'
```

Internationalized host:

```bash
kimoyo url-parse 'https://例え.jp/パス'
```

No scheme:

```bash
kimoyo url-parse 'example.com/docs?page=2'
```

Over MCP (`run_tool`):

```json
{
  "name": "url-parse",
  "arguments": {
    "url": "https://user:p%40ss@example.com:8443/a/b%20c?q=1&q=2#frag"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `url` | text, 1 to 100000 characters | yes |  | URL to parse; https:// is assumed when no scheme is given |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `url-parser`.

## user-agent

Parse a User-Agent string into browser, engine, operating system and device

iPhone Safari:

```bash
kimoyo user-agent 'Mozilla/5.0 (iPhone; CPU iPhone OS 17_4 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.4 Mobile/15E148 Safari/604.1'
```

Edge on Windows:

```bash
kimoyo user-agent 'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0.0.0 Safari/537.36 Edg/124.0.2478.51'
```

Search crawler:

```bash
kimoyo user-agent 'Mozilla/5.0 (compatible; Googlebot/2.1; +http://www.google.com/bot.html)'
```

Over MCP (`run_tool`):

```json
{
  "name": "user-agent",
  "arguments": {
    "user_agent": "Mozilla/5.0 (iPhone; CPU iPhone OS 17_4 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.4 Mobile/15E148 Safari/604.1"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `user_agent` | text, 1 to 4096 characters | yes |  | The User-Agent header value |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `user-agent-parser`, `ua-parser`.

## utm-build

Add utm\_source, utm\_medium, utm\_campaign and other campaign parameters to a URL

Newsletter link:

```bash
kimoyo utm-build 'https://example.com/landing?ref=home' --source newsletter --medium email --campaign 'spring sale'
```

Replace an existing source:

```bash
kimoyo utm-build 'https://example.com/?utm_source=old' --source google --medium cpc --term 'running shoes'
```

Over MCP (`run_tool`):

```json
{
  "name": "utm-build",
  "arguments": {
    "url": "https://example.com/landing?ref=home",
    "source": "newsletter",
    "medium": "email",
    "campaign": "spring sale"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `url` | text, 1 to 2000 characters | yes |  | Landing page URL |
| `source` | text, 1 to 500 characters | yes |  | utm\_source, such as newsletter or google |
| `medium` | text, 1 to 500 characters | no |  | utm\_medium, such as email or cpc |
| `campaign` | text, 1 to 500 characters | no |  | utm\_campaign, such as spring\_sale |
| `term` | text, 1 to 500 characters | no |  | utm\_term, the paid keyword |
| `content` | text, 1 to 500 characters | no |  | utm\_content, to tell links apart |
| `id` | text, 1 to 500 characters | no |  | utm\_id, the campaign ID |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `utm-builder`, `campaign-url-builder`.

## uuid

Generate UUIDs: random v4, time-ordered v7, name-based v5, nil or max, in several formats

Name-based v5:

```bash
kimoyo uuid --version v5 --namespace dns --name example.com
```

Five time-ordered v7:

```bash
kimoyo uuid --version v7 --count 5
```

Nil UUID in braces:

```bash
kimoyo uuid --version nil --format braces
```

Over MCP (`run_tool`):

```json
{
  "name": "uuid",
  "arguments": {
    "version": "v5",
    "namespace": "dns",
    "name": "example.com"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `version` | one of: v4, v7, v5, nil, max | no | `v4` | UUID version |
| `count` | integer, 1 to 10000 | no | `1` | How many to generate |
| `namespace` | text, 1 to 64 characters | no | `dns` | v5 namespace: dns, url, oid, x500 or any UUID |
| `name` | text, 1 to 2000 characters | no |  | v5 name to hash, such as example.com |
| `format` | one of: standard, uppercase, braces, urn, compact | no | `standard` | Output format |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `uuid-generator`, `guid-generator`, `uuid-v4`, `uuid-v7`, `uuid-v5`.

## uuid-inspect

Validate a UUID and show its version, variant, embedded timestamp and other forms

Read a v7 timestamp:

```bash
kimoyo uuid-inspect 017F22E2-79B0-7CC3-98C4-DC0C0C07398F
```

URN form:

```bash
kimoyo uuid-inspect urn:uuid:cfbff0d1-9375-5685-968c-48ce8b15ae17
```

Over MCP (`run_tool`):

```json
{
  "name": "uuid-inspect",
  "arguments": {
    "uuid": "017F22E2-79B0-7CC3-98C4-DC0C0C07398F"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `uuid` | text, 32 to 64 characters | yes |  | UUID in any common form (hyphens, braces, urn:uuid:, no hyphens) |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `uuid-validator`, `uuid-parser`.
