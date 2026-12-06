# Developer

63 tools.

- [`ascii-table`](#ascii-table): ASCII table with decimal, hex, octal, binary, character and control-code names
- [`base32`](#base32): Encode or decode base32 (RFC 4648 standard or extended hex, or Crockford)
- [`base64-decode`](#base64-decode): Decode base64 or a data: URL; text is printed, binary data is saved to a file with the right extension
- [`base64-encode`](#base64-encode): Encode text or any file as base64, standard or URL-safe, optionally as a data URL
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
- [`html-decode`](#html-decode): Decode HTML entities (named, decimal and hex) back to plain characters
- [`html-encode`](#html-encode): Escape text as HTML entities: just the special characters, or every non-ASCII character too
- [`html-format`](#html-format): Pretty-print HTML with consistent indentation, keeping pre, textarea, script and style content intact
- [`html-minify`](#html-minify): Minify HTML: drop comments and collapse whitespace, keeping pre and textarea exact and minifying inline CSS
- [`http-headers`](#http-headers): Reference for common HTTP request, response and security headers with examples
- [`http-snippet`](#http-snippet): Generate an HTTP request as curl, fetch, axios, Python, Go, PHP, HTTPie or Rust code from method, URL, headers and body
- [`http-status`](#http-status): Look up HTTP status codes by number, class (4xx) or keyword, or list them all
- [`ip-convert`](#ip-convert): Convert an IP address between dotted, integer, hex, binary, IPv4-mapped IPv6 and reverse-DNS forms
- [`ip-range-to-cidr`](#ip-range-to-cidr): Turn an IP range (start and end) into the smallest list of CIDR blocks
- [`json-escape`](#json-escape): Escape text into a JSON string literal, or unescape a JSON string back to text
- [`json-to-typescript`](#json-to-typescript): Generate TypeScript interfaces from JSON samples, with optional fields and union types
- [`jwt-decode`](#jwt-decode): Decode a JSON Web Token: header, claims, issued/expiry times and status, with optional signature verification
- [`jwt-sign`](#jwt-sign): Create a signed JSON Web Token with HS256/384/512, RS256/384/512, PS256/384/512, ES256/384 or EdDSA
- [`mime-lookup`](#mime-lookup): Find the MIME type for a file extension or name, or the extensions for a MIME type
- [`nanoid`](#nanoid): Generate compact, URL-safe Nano IDs with a custom size or alphabet
- [`number-base`](#number-base): Convert whole numbers of any size between bases 2 to 36 (binary, octal, decimal, hex, base36...)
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

```bash
kimoyo ascii-table
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `range` | one of: all, printable, control, extended | no | `all` | Which characters |
| `query` | text, 1 to 50 characters | no |  | Only rows whose character, code or name contains this |

Aliases: `ascii-chart`.

## base32

Encode or decode base32 (RFC 4648 standard or extended hex, or Crockford)

```bash
kimoyo base32
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 16777216 characters | no |  | Text to encode, or base32 to decode |
| `input` | path to an existing file | no |  | File to encode instead of text |
| `direction` | one of: encode, decode | no | `encode` | Encode or decode |
| `variant` | one of: standard, hex, crockford | no | `standard` | Alphabet |
| `no_padding` | boolean | no | `false` | Leave out trailing = padding when encoding |

Aliases: `base32-encoder`, `base32-decoder`.

## base64-decode

Decode base64 or a data: URL; text is printed, binary data is saved to a file with the right extension

```bash
kimoyo base64-decode "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 16777216 characters | yes |  | Base64 (standard or URL-safe, padding optional) or a data: URL |
| `to_file` | boolean | no | `false` | Always save the decoded bytes to a file, even when they are text |
| `output` | output path | no |  | File to write binary output to |

Writes files.

Aliases: `base64-decoder`, `base64-to-file`, `base64-to-image`.

## base64-encode

Encode text or any file as base64, standard or URL-safe, optionally as a data URL

```bash
kimoyo base64-encode
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 16777216 characters | no |  | Text to encode |
| `input` | path to an existing file | no |  | File to encode instead of text |
| `variant` | one of: standard, url | no | `standard` | Alphabet: standard (+/) or url (-\_) |
| `no_padding` | boolean | no | `false` | Leave out trailing = padding |
| `data_url` | boolean | no | `false` | Produce a data: URL with the detected MIME type |
| `wrap` | integer, 0 to 1000 | no | `0` | Break lines after this many characters (76 for MIME, 0 for none) |

Aliases: `base64`, `base64-encoder`, `base64-url-encode`.

## chmod

Translate Unix permissions between octal (755), symbolic (u=rwx,g=rx,o=rx) and ls form (rwxr-xr-x), or apply a umask

```bash
kimoyo chmod "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `mode` | text, 1 to 64 characters | yes |  | 755, 0644, 4755, rwxr-xr-x, -rw-r--r--, u=rwx,g=rx,o=, a+x or go-w |
| `base` | text, 1 to 4 characters | no | `000` | Starting permissions for relative changes like a+x (octal) |
| `umask` | boolean | no | `false` | Treat `mode` as a umask and show the resulting file and folder permissions |

Aliases: `chmod-calculator`, `umask-calculator`.

## cidr-split

Split a CIDR block into smaller subnets by new prefix length or by count

```bash
kimoyo cidr-split "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `cidr` | text, 2 to 100 characters | yes |  | Network to split, such as 10.0.0.0/16 or 2001:db8::/48 |
| `new_prefix` | integer, 0 to 128 | no |  | Prefix length of each piece |
| `count` | integer, 2 to 4096 | no |  | Number of pieces wanted (rounded up to a power of two) |

Aliases: `cidr-splitter`, `subnet-divider`.

## code-points

List the Unicode code points of text (U+1F600, 0x41 or 65), or build text from code points

```bash
kimoyo code-points "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 1000000 characters | yes |  | Text, or code points separated by spaces or commas |
| `direction` | one of: auto, encode, decode | no | `auto` | encode text, decode code points, or auto-detect |
| `format` | one of: unicode, hex, decimal | no | `unicode` | Notation for code points |

Aliases: `code-point-converter`.

## conventional-commit

Build a Conventional Commits message, or validate an existing one

```bash
kimoyo conventional-commit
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

Aliases: `commit-message`, `commitlint`.

## cron

Explain a cron expression in plain English and list its next run times in a time zone

```bash
kimoyo cron "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `expression` | text, 1 to 200 characters | yes |  | Cron expression with 5, 6 (seconds first) or 7 (year last) fields, or @daily, @hourly... |
| `count` | integer, 1 to 100 | no | `5` | How many upcoming runs to list |
| `zone` | text, 1 to 64 characters | no | `UTC` | Time zone the schedule runs in: an IANA name, UTC, an offset, or local |
| `from` | text, 1 to 100 characters | no |  | Start listing after this time instead of now (any format `timestamp` accepts) |

Aliases: `cron-helper`, `cron-explainer`, `crontab-guru`.

## css-format

Pretty-print CSS one declaration per line, with strings, url() and comments kept intact

```bash
kimoyo css-format "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `css` or `css_file` | text, 1 to 16777216 characters | yes |  | CSS stylesheet |
| `indent` | integer, 1 to 8 | no | `2` | Spaces per indentation level |
| `tabs` | boolean | no | `false` | Indent with tabs |

Aliases: `css-formatter`, `css-beautifier`.

## css-minify

Minify CSS by removing comments and whitespace, leaving strings and url() untouched

```bash
kimoyo css-minify "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `css` or `css_file` | text, 1 to 16777216 characters | yes |  | CSS stylesheet |
| `keep_license` | boolean | no | `false` | Keep /\*! license \*/ comments |

Aliases: `css-minifier`.

## curl-convert

Convert a curl command into fetch, axios, Python requests, Go, PHP, HTTPie or Rust reqwest code

```bash
kimoyo curl-convert "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `command` or `command_file` | text, 5 to 1000000 characters | yes |  | The curl command, as copied from a browser or docs (bash, zsh or cmd quoting) |
| `target` | one of: curl, fetch, axios, python, go, php, httpie, rust, all | no | `fetch` | Language to generate, or all |

Aliases: `curl-converter`, `curl-to-fetch`, `curl-to-python`, `curl-to-go`, `curl-to-axios`, `curl-to-php`, `curl-to-rust`, `curl-to-httpie`.

## data-uri

Turn any file into a base64 data URI with its MIME type detected, ready for HTML, CSS or Markdown

```bash
kimoyo data-uri <file>
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | File to embed |
| `mime` | text, 3 to 255 characters | no |  | MIME type to use instead of the detected one |
| `format` | one of: data-uri, css, html, markdown, base64 | no | `data-uri` | Output form |

Aliases: `image-to-base64`, `file-to-base64`, `data-uri-generator`.

## git-branch-name

Turn an issue title into a clean git branch name such as feature/ABC-12-add-login

```bash
kimoyo git-branch-name "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `title` | text, 1 to 1000 characters | yes |  | Issue or task title |
| `type` | one of: feature, fix, bugfix, hotfix, chore, docs, refactor, test, release, none | no | `feature` | Branch prefix |
| `ticket` | text, 1 to 40 characters | no |  | Ticket ID such as ABC-123 |
| `max_length` | integer, 10 to 200 | no | `60` | Maximum branch name length |
| `separator` | one of: -, \_ | no | `-` | Word separator |

Aliases: `branch-name-generator`.

## git-commands

Searchable reference of everyday git commands, each with how to undo it

```bash
kimoyo git-commands
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `query` | text, 1 to 100 characters | no |  | Keyword such as undo commit, rename branch, stash or tag |
| `category` | one of: setup, basics, branches, remote, history, undo, stash, tags, rebase, inspect | no |  | Only this group |

Aliases: `git-cheatsheet`, `git-undo`.

## github-url-parse

Read owner, repo, branch, path and lines from any GitHub URL and build raw, clone, zip and API links

```bash
kimoyo github-url-parse "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `url` | text, 1 to 2000 characters | yes |  | GitHub URL: repo, tree, blob, raw, commit, pull, issue, release, SSH clone or owner/repo |

Aliases: `github-url-parser`, `github-raw-url`.

## gitignore

Build a .gitignore from built-in templates (Node, Python, Go, Rust, Java, Next.js, Vite, macOS, Windows, JetBrains, VS Code...), merged without duplicates

```bash
kimoyo gitignore
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `templates` | list of 0 to 30 strings | no | `[]` | Templates to combine; leave empty to list them |
| `extra` | list of 0 to 200 strings | no | `[]` | Extra patterns to append |

Aliases: `gitignore-generator`.

## hex-decode

Decode hexadecimal bytes (any spacing, 0x or \x prefixes) back to text or a file

```bash
kimoyo hex-decode "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 16777216 characters | yes |  | Hex digits; spaces, colons, commas, 0x and \x are ignored |
| `to_file` | boolean | no | `false` | Always save the bytes to a file |
| `output` | output path | no |  | File to write binary output to |

Writes files.

Aliases: `hex-decoder`, `hex-to-text`.

## hex-encode

Encode text or a file as hexadecimal bytes

```bash
kimoyo hex-encode
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 16777216 characters | no |  | Text to encode |
| `input` | path to an existing file | no |  | File to encode instead of text |
| `separator` | one of: none, space, colon, comma | no | `none` | Between bytes |
| `uppercase` | boolean | no | `false` | Use A-F instead of a-f |
| `prefix` | boolean | no | `false` | Prefix every byte with 0x |

Aliases: `hex-encoder`, `text-to-hex`.

## html-decode

Decode HTML entities (named, decimal and hex) back to plain characters

```bash
kimoyo html-decode "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 16777216 characters | yes |  | Text with entities like &amp;, &eacute;, &#233; or &#xE9; |

Aliases: `html-entity-decoder`, `html-unescape`.

## html-encode

Escape text as HTML entities: just the special characters, or every non-ASCII character too

```bash
kimoyo html-encode "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 16777216 characters | yes |  | Text to escape |
| `scope` | one of: minimal, non-ascii | no | `minimal` | minimal = & \< > " ', non-ascii = also every non-ASCII character |
| `style` | one of: named, hex, decimal | no | `named` | Entity style for non-ASCII characters |

Aliases: `html-entities`, `html-encoder`, `html-escape`.

## html-format

Pretty-print HTML with consistent indentation, keeping pre, textarea, script and style content intact

```bash
kimoyo html-format "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `html` or `html_file` | text, 1 to 16777216 characters | yes |  | HTML markup |
| `indent` | integer, 1 to 8 | no | `2` | Spaces per indentation level |
| `tabs` | boolean | no | `false` | Indent with tabs |

Aliases: `html-formatter`, `html-beautifier`.

## html-minify

Minify HTML: drop comments and collapse whitespace, keeping pre and textarea exact and minifying inline CSS

```bash
kimoyo html-minify "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `html` or `html_file` | text, 1 to 16777216 characters | yes |  | HTML markup |
| `keep_comments` | boolean | no | `false` | Keep HTML comments |

Aliases: `html-minifier`.

## http-headers

Reference for common HTTP request, response and security headers with examples

```bash
kimoyo http-headers
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `query` | text, 1 to 100 characters | no |  | Header name or keyword (cache, cors, security); leave out to list all |

Aliases: `http-headers-reference`, `http-header-lookup`.

## http-snippet

Generate an HTTP request as curl, fetch, axios, Python, Go, PHP, HTTPie or Rust code from method, URL, headers and body

```bash
kimoyo http-snippet "..."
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

Aliases: `curl-generator`, `fetch-generator`, `axios-generator`, `httpie-generator`, `python-requests-generator`.

## http-status

Look up HTTP status codes by number, class (4xx) or keyword, or list them all

```bash
kimoyo http-status
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `query` | text, 1 to 100 characters | no |  | Code (404), class (5xx) or keyword (redirect, rate limit); leave out to list all |

Aliases: `http-status-codes`, `status-code-lookup`.

## ip-convert

Convert an IP address between dotted, integer, hex, binary, IPv4-mapped IPv6 and reverse-DNS forms

```bash
kimoyo ip-convert "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `ip` | text, 1 to 200 characters | yes |  | IPv4 or IPv6 address, an integer, 0x hex, or dotted binary |

Aliases: `ip-converter`, `ip-to-decimal`, `ip-to-binary`.

## ip-range-to-cidr

Turn an IP range (start and end) into the smallest list of CIDR blocks

```bash
kimoyo ip-range-to-cidr "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `start` | text, 2 to 200 characters | yes |  | First address, or a whole range like 10.0.0.0 - 10.0.3.255 |
| `end` | text, 2 to 100 characters | no |  | Last address |

Aliases: `range-to-cidr`.

## json-escape

Escape text into a JSON string literal, or unescape a JSON string back to text

```bash
kimoyo json-escape "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 1073741824 characters | yes |  | The text to escape, or the JSON string to unescape |
| `mode` | one of: escape, unescape | no | `escape` | Escape or unescape |
| `wrap` | boolean | no | `false` | Wrap escaped output in double quotes |

Aliases: `json-unescape`, `json-stringify`.

## json-to-typescript

Generate TypeScript interfaces from JSON samples, with optional fields and union types

```bash
kimoyo json-to-typescript "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 1073741824 characters | yes |  | A JSON sample; JSON Lines or several concatenated documents count as separate samples |
| `root` | text, 1 to 100 characters | no | `Root` | Name of the top-level type |
| `style` | one of: interface, type | no | `interface` | Declare object shapes as interfaces or type aliases |
| `each` | boolean | no | `false` | Treat the items of a top-level array as separate samples |
| `no_export` | boolean | no | `false` | Do not add the export keyword |
| `output` | output path | no |  | Write the result to this file instead of printing it |

Writes files.

Aliases: `json-to-ts`, `json-to-interface`.

## jwt-decode

Decode a JSON Web Token: header, claims, issued/expiry times and status, with optional signature verification

```bash
kimoyo jwt-decode "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `token` or `token_file` | text, 5 to 100000 characters | yes |  | The JWT, with or without a `Bearer ` prefix |
| `secret` | text, 1 to 4096 characters | no |  | HMAC secret to verify HS256/384/512 signatures |
| `secret_base64` | boolean | no | `false` | The secret is base64 encoded |
| `key` | path to an existing file | no |  | Public key to verify RS/PS/ES/EdDSA signatures: PEM, JWK or JWKS (matched by kid) |
| `leeway` | integer, 0 to 86400 | no | `0` | Clock skew allowed when checking exp and nbf, in seconds |

Aliases: `jwt-decoder`, `jwt-inspect`, `jwt-verify`.

## jwt-sign

Create a signed JSON Web Token with HS256/384/512, RS256/384/512, PS256/384/512, ES256/384 or EdDSA

```bash
kimoyo jwt-sign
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

Aliases: `jwt-generator`, `jwt-encode`.

## mime-lookup

Find the MIME type for a file extension or name, or the extensions for a MIME type

```bash
kimoyo mime-lookup "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `query` | text, 1 to 255 characters | yes |  | Extension (png, .tar.gz), file name (photo.JPG) or MIME type (image/webp, image/\*) |

Aliases: `mime-type-lookup`, `mime-types`.

## nanoid

Generate compact, URL-safe Nano IDs with a custom size or alphabet

```bash
kimoyo nanoid
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `size` | integer, 2 to 256 | no | `21` | Characters per ID |
| `count` | integer, 1 to 10000 | no | `1` | How many to generate |
| `alphabet` | text, 2 to 256 characters | no | `_-0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ` | Characters to draw from |

Aliases: `nanoid-generator`.

## number-base

Convert whole numbers of any size between bases 2 to 36 (binary, octal, decimal, hex, base36...)

```bash
kimoyo number-base "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `number` | text, 1 to 2000 characters | yes |  | Number to convert; 0x, 0o and 0b prefixes are detected; \_ and spaces are ignored |
| `from` | integer, 2 to 36 | no |  | Base of the input (2 to 36); detected from the prefix, else 10 |
| `to` | integer, 2 to 36 | no |  | Target base (2 to 36); leave out to see the common bases |
| `uppercase` | boolean | no | `false` | Use uppercase letters for digits above 9 |

Aliases: `number-base-converter`, `base-converter`, `hex-to-decimal`, `decimal-to-hex`, `decimal-to-binary`, `binary-to-decimal`.

## query-string-build

Build a URL query string from a JSON object, with arrays and nested objects

```bash
kimoyo query-string-build --params '{...}'
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `params` | JSON value | yes |  | Parameters as a JSON object; arrays repeat keys, objects nest as a\[b\] |
| `url` | text, 1 to 2000 characters | no |  | Base URL to append the query to |
| `arrays` | one of: repeat, brackets, index, comma | no | `repeat` | How to write arrays |
| `plus_spaces` | boolean | no | `false` | Encode spaces as + instead of %20 |
| `sort` | boolean | no | `false` | Sort keys alphabetically |

Aliases: `query-string-builder`.

## query-string-parse

Parse a query string or URL into JSON; repeated and key\[\] parameters become arrays, a\[b\] nests

```bash
kimoyo query-string-parse "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 1000000 characters | yes |  | Query string, with or without ?, or a full URL |
| `flat` | boolean | no | `false` | Do not interpret key\[\] and a\[b\] brackets |

Aliases: `query-string-parser`, `query-params`.

## random-string

Generate random strings from letters, digits, hex, symbols or your own alphabet

```bash
kimoyo random-string
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `length` | integer, 1 to 4096 | no | `16` | Characters per string |
| `count` | integer, 1 to 1000 | no | `1` | How many strings |
| `charset` | one of: alphanumeric, letters, lowercase, uppercase, digits, hex, base64url, symbols | no | `alphanumeric` | Characters to use |
| `alphabet` | text, 2 to 1024 characters | no |  | Custom characters to use instead of `charset` |
| `exclude_similar` | boolean | no | `false` | Leave out look-alike characters such as 0 O o 1 l I |

Aliases: `random-string-generator`, `random-token`.

## regex-escape

Escape text so it matches literally inside a regular expression

```bash
kimoyo regex-escape "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 1000000 characters | yes |  | Text to escape |
| `flavor` | one of: rust, js, pcre | no | `rust` | Regex dialect to escape for |

Aliases: `escape-regex`.

## regex-extract

Pull out every match of a regular expression, or one capture group of it, one per line

```bash
kimoyo regex-extract "..." --pattern "..."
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

Aliases: `regex-match-extractor`, `regex-extractor`.

## regex-library

Ready-made regular expressions for emails, URLs, IPs, dates, UUIDs, colors, phones, postal codes, semver and more; list, show or test them

```bash
kimoyo regex-library
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `name` | one of: email, url, domain, ipv4, ipv4-cidr, ipv6, mac-address, port, uuid, hex-color, rgb-color, date-iso, date-us, date-eu, time-24h, time-12h, datetime-iso, phone-e164, phone-us, postal-us, postal-uk, postal-ca, postal-in, postal-de, postal-jp, semver, slug, username, credit-card, ssn-us, iban, hashtag, mention, jwt, base64, md5, sha1, sha256, git-sha, html-tag, html-comment, markdown-link, integer, number, currency-usd, latitude, longitude, unix-path, windows-path, emoji | no |  | Pattern to show or test; leave out to list all |
| `text` or `text_file` | text, 1 to 16777216 characters | no |  | Text to test, one candidate per line, and to search for matches |

Aliases: `common-regex`, `regex-cheatsheet`.

## regex-split

Split text wherever a regular expression matches

```bash
kimoyo regex-split "..." --pattern "..."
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

Aliases: `regex-splitter`.

## regex-test

Run a regular expression against text and list every match with positions, numbered and named groups

```bash
kimoyo regex-test "..." --pattern "..."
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

Aliases: `regex-tester`, `regex-match`.

## semver-bump

Increment a version the way npm version does: major, minor, patch, pre\* or prerelease

```bash
kimoyo semver-bump "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `version` | text, 1 to 256 characters | yes |  | Current version |
| `release` | one of: major, minor, patch, premajor, preminor, prepatch, prerelease | no | `patch` | Which part to bump |
| `preid` | text, 1 to 50 characters | no |  | Prerelease identifier such as alpha, beta or rc |

Aliases: `version-bump`.

## semver-compare

Compare two semantic versions, or sort a list of them, using semver precedence

```bash
kimoyo semver-compare --versions a b c
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `versions` | list of 2 to 1000 strings | yes |  | Two versions to compare, or more to sort |
| `descending` | boolean | no | `false` | Sort newest first |

Aliases: `semver-sort`.

## semver-parse

Parse a semantic version into major, minor, patch, prerelease and build, with its next versions

```bash
kimoyo semver-parse "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `version` | text, 1 to 256 characters | yes |  | Version such as 1.4.2-beta.3+sha.5 (a leading v is allowed) |

Aliases: `semver-parser`, `semver-validate`.

## semver-range

Check versions against an npm range (^1.2, ~1.2.3, >=1 \<2, 1.x, 1 - 2, \|\|) and find the best match

```bash
kimoyo semver-range "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `range` | text, 1 to 1000 characters | yes |  | npm-style range |
| `versions` | list of 0 to 10000 strings | no | `[]` | Versions to test |
| `include_prerelease` | boolean | no | `false` | Let prereleases satisfy ranges without a prerelease tag |

Aliases: `semver-calculator`, `semver-checker`, `npm-range`.

## sql-format

Pretty-print SQL with indentation and optional keyword case

```bash
kimoyo sql-format "..."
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

Writes files.

Aliases: `sql-formatter`, `sql-beautifier`.

## sql-in-clause

Turn a list of values into a SQL IN (...) clause with correct quoting

```bash
kimoyo sql-in-clause "..."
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

## sql-minify

Minify SQL: strip comments and collapse whitespace, keeping strings and quoted names intact

```bash
kimoyo sql-minify "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 1073741824 characters | yes |  | SQL to minify |
| `keep_comments` | boolean | no | `false` | Keep /\* \*/ and -- comments |
| `output` | output path | no |  | Write the result to this file instead of printing it |

Writes files.

Aliases: `sql-minifier`.

## subnet

IPv4 and IPv6 subnet calculator: network, broadcast, masks, host range, address count and type

```bash
kimoyo subnet "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `address` | text, 2 to 100 characters | yes |  | CIDR (192.168.1.10/24, 2001:db8::/48), IP plus netmask (10.0.0.5 255.255.255.0), or a bare IP |
| `prefix` | integer, 0 to 128 | no |  | Prefix length when `address` has none (0 to 32 for IPv4, 0 to 128 for IPv6) |

Aliases: `subnet-calculator`, `ip-subnet-calculator`, `cidr-calculator`, `ipv6-calculator`.

## text-codes

Convert text to binary, octal, decimal (ASCII) or hex codes and back

```bash
kimoyo text-codes "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 1000000 characters | yes |  | Text to encode, or codes to decode |
| `format` | one of: binary, octal, decimal, hex | no | `binary` | Number format of each code |
| `direction` | one of: auto, encode, decode | no | `auto` | encode text, decode codes, or auto-detect |
| `unit` | one of: bytes, codepoints | no | `bytes` | Encode UTF-8 bytes or Unicode code points |
| `separator` | text, 0 to 10 characters | no | ` ` | Between codes when encoding |

Aliases: `binary-converter`, `text-to-binary`, `binary-to-text`, `ascii-converter`, `text-to-ascii`, `octal-converter`.

## timestamp

Convert between Unix time (s, ms, us, ns), ISO 8601, RFC 2822 and HTTP dates in any IANA time zone, with relative time

```bash
kimoyo timestamp
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `value` | text, 1 to 100 characters | no | `now` | Unix time, ISO 8601, RFC 2822 or HTTP date, YYYY-MM-DD \[HH:MM\[:SS\]\], now, or an offset from now like -2h or +3d |
| `unit` | one of: auto, s, ms, us, ns | no | `auto` | Unit of a numeric value; auto picks by size |
| `zone` | text, 1 to 64 characters | no | `local` | Time zone: an IANA name like Europe/Berlin, UTC, an offset like +05:30, or local |
| `format` | text, 1 to 200 characters | no |  | Extra strftime output, such as %A %d %B %Y %H:%M |

Aliases: `timestamp-converter`, `unix-timestamp`, `epoch-converter`.

## unicode-escape

Escape text as \u sequences (JS, ES6, Python, Rust, CSS, HTML) or decode any of those escapes

```bash
kimoyo unicode-escape "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 1000000 characters | yes |  | Text to escape, or escapes to decode |
| `direction` | one of: auto, escape, unescape | no | `auto` | escape, unescape, or auto-detect |
| `style` | one of: js, es6, python, rust, css, html-hex, html-dec | no | `js` | Escape syntax |
| `scope` | one of: non-ascii, all | no | `non-ascii` | Which characters to escape |

Aliases: `unicode-converter`, `unicode-unescape`.

## unicode-inspect

Show every character's code point, name, category, UTF-8 bytes and UTF-16 units

```bash
kimoyo unicode-inspect "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 10000 characters | yes |  | Text to inspect |

Aliases: `unicode-inspector`, `character-info`.

## url-clean

Strip utm\_ and other tracking parameters (fbclid, gclid, msclkid, mc\_eid, igshid...) from every URL in the text

```bash
kimoyo url-clean "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 16777216 characters | yes |  | One or more URLs, or text containing URLs |
| `remove` | list of 1 to 10000 strings | no | `[]` | Extra parameter names to strip |
| `keep` | list of 1 to 10000 strings | no | `[]` | Parameter names to keep even if they look like tracking |
| `utm_only` | boolean | no | `false` | Only strip utm\_\* parameters |
| `all_params` | boolean | no | `false` | Strip the whole query string |

Aliases: `url-cleaner`, `utm-cleaner`, `tracking-param-remover`.

## url-decode

Decode percent-encoded URL text; malformed escapes are left as they are

```bash
kimoyo url-decode "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 16777216 characters | yes |  | Percent-encoded text |
| `plus_as_space` | boolean | no | `false` | Treat + as a space, as in form data and query strings |

Aliases: `url-decoder`, `percent-decode`.

## url-encode

Percent-encode text for URLs: a component, a whole URI, form data or every reserved character

```bash
kimoyo url-encode "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 16777216 characters | yes |  | Text to encode |
| `mode` | one of: component, uri, form, strict | no | `component` | component = encodeURIComponent, uri = encodeURI, form = x-www-form-urlencoded (space as +), strict = only A-Z a-z 0-9 - . \_ ~ kept |

Aliases: `url-encoder`, `percent-encode`.

## url-parse

Split a URL into scheme, user, host, port, path segments, query parameters and fragment

```bash
kimoyo url-parse "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `url` | text, 1 to 100000 characters | yes |  | URL to parse; https:// is assumed when no scheme is given |

Aliases: `url-parser`.

## user-agent

Parse a User-Agent string into browser, engine, operating system and device

```bash
kimoyo user-agent "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `user_agent` | text, 1 to 4096 characters | yes |  | The User-Agent header value |

Aliases: `user-agent-parser`, `ua-parser`.

## utm-build

Add utm\_source, utm\_medium, utm\_campaign and other campaign parameters to a URL

```bash
kimoyo utm-build "..." --source "..."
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

Aliases: `utm-builder`, `campaign-url-builder`.

## uuid

Generate UUIDs: random v4, time-ordered v7, name-based v5, nil or max, in several formats

```bash
kimoyo uuid
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `version` | one of: v4, v7, v5, nil, max | no | `v4` | UUID version |
| `count` | integer, 1 to 10000 | no | `1` | How many to generate |
| `namespace` | text, 1 to 64 characters | no | `dns` | v5 namespace: dns, url, oid, x500 or any UUID |
| `name` | text, 1 to 2000 characters | no |  | v5 name to hash, such as example.com |
| `format` | one of: standard, uppercase, braces, urn, compact | no | `standard` | Output format |

Aliases: `uuid-generator`, `guid-generator`, `uuid-v4`, `uuid-v7`, `uuid-v5`.

## uuid-inspect

Validate a UUID and show its version, variant, embedded timestamp and other forms

```bash
kimoyo uuid-inspect "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `uuid` | text, 32 to 64 characters | yes |  | UUID in any common form (hyphens, braces, urn:uuid:, no hyphens) |

Aliases: `uuid-validator`, `uuid-parser`.
