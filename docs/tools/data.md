# Data, JSON and CSV

33 tools.

- [`csv-analyze`](#csv-analyze): Profile every CSV column: type, filled and empty counts, unique values, min, max, mean and median
- [`csv-chart`](#csv-chart): Draw a bar, line or pie chart from CSV columns as an SVG image
- [`csv-clean`](#csv-clean): Trim cells, drop empty rows and columns, remove duplicate rows and normalize headers; with no step flags every step runs
- [`csv-delimiter`](#csv-delimiter): Change the field separator of CSV data (comma, tab, semicolon, pipe) with correct quoting
- [`csv-duplicates`](#csv-duplicates): Find, remove or extract duplicate CSV rows, comparing all columns or chosen ones
- [`csv-format`](#csv-format): Render CSV as an aligned text table or a Markdown table
- [`csv-merge-columns`](#csv-merge-columns): Join several CSV columns into one with a separator
- [`csv-missing`](#csv-missing): Report, drop or fill missing CSV values (empty, NA, N/A, null, None, NaN, -)
- [`csv-sort-filter`](#csv-sort-filter): Sort CSV rows by columns, filter them with conditions like `age >= 18` or `name contains ann`, and pick columns
- [`csv-split-column`](#csv-split-column): Split one CSV column into several by a separator
- [`csv-to-json`](#csv-to-json): Convert CSV to JSON objects, arrays or JSON Lines, optionally typing numbers, booleans and nulls
- [`csv-validate`](#csv-validate): Check CSV for ragged rows, quoting problems, blank lines and bad headers, with line numbers
- [`json-diff`](#json-diff): Structural diff of two JSON documents with the JSON path of every change
- [`json-flatten`](#json-flatten): Flatten nested JSON into a single object of path keys
- [`json-format`](#json-format): Pretty-print or minify JSON with any indent, tabs and optional recursive key sorting
- [`json-path`](#json-path): Query JSON with a JSONPath expression (RFC 9535), like $.store.book\[?@.price \< 10\].title
- [`json-schema`](#json-schema): Generate a JSON Schema (draft 2020-12) from one or more JSON samples
- [`json-to-csv`](#json-to-csv): Convert a JSON array of objects (or JSON Lines) to CSV, flattening nested objects into dotted columns
- [`json-tree`](#json-tree): Show JSON as an indented tree with the type and size of every node
- [`json-unflatten`](#json-unflatten): Rebuild nested JSON from an object of path keys like a.b\[0\].c
- [`json-validate`](#json-validate): Check JSON and report the line and column of the first error with a readable message
- [`mock-data`](#mock-data): Generate realistic fake records (users, orders, products, companies...) or rows from a field:type schema, as JSON, CSV, SQL or TypeScript; seedable
- [`percentile`](#percentile): Percentiles of a list of numbers, and the percentile rank of a value
- [`random-name`](#random-name): Generate random person names, seedable, in several locales
- [`sql-insert`](#sql-insert): Generate SQL INSERT statements (and optionally CREATE TABLE) from CSV or JSON for PostgreSQL, MySQL, SQLite or SQL Server
- [`statistics`](#statistics): Descriptive statistics: count, sum, mean, median, mode, range, variance, standard deviation, quartiles, IQR and outliers
- [`toml-json`](#toml-json): Convert TOML to JSON or JSON to TOML
- [`xlsx-to-csv`](#xlsx-to-csv): Convert Excel and OpenDocument spreadsheets (.xlsx, .xlsm, .xlsb, .xls, .ods) to CSV, TSV or JSON, one file per sheet
- [`xml-format`](#xml-format): Pretty-print or minify XML, keeping comments, CDATA and mixed content intact
- [`xml-to-json`](#xml-to-json): Convert XML to JSON with attributes, text and repeated elements as arrays
- [`xml-validate`](#xml-validate): Check that XML is well-formed and report the line and column of the first error
- [`yaml-format`](#yaml-format): Validate and normalize YAML, reporting the line and column of syntax errors
- [`yaml-json`](#yaml-json): Convert YAML to JSON or JSON to YAML, with multi-document YAML and merge keys

## csv-analyze

Profile every CSV column: type, filled and empty counts, unique values, min, max, mean and median

```bash
kimoyo csv-analyze "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 1073741824 characters | yes |  | CSV data |
| `delimiter` | one of: auto, comma, tab, semicolon, pipe | no | `auto` | Field separator of the input; auto detects comma, tab, semicolon or pipe |
| `no_header` | boolean | no | `false` | The first row is data; name columns column\_1, column\_2, ... |

Aliases: `csv-analyzer`, `csv-profile`.

## csv-chart

Draw a bar, line or pie chart from CSV columns as an SVG image

```bash
kimoyo csv-chart "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 1073741824 characters | yes |  | CSV data |
| `chart` | one of: bar, line, pie | no | `bar` | Chart type |
| `x` | text, 1 to 200 characters | no |  | Label column (name or #1, #2...); defaults to the first column |
| `y` | list of 0 to 10 strings | no | `[]` | Value columns; defaults to every numeric column (pie uses the first) |
| `aggregate` | one of: none, sum, mean, count | no | `none` | Combine rows that share a label: none plots every row, count counts rows per label |
| `title` | text, 1 to 200 characters | no |  | Chart title |
| `width` | integer, 200 to 4000 | no | `800` | Image width in pixels |
| `height` | integer, 150 to 3000 | no | `500` | Image height in pixels |
| `delimiter` | one of: auto, comma, tab, semicolon, pipe | no | `auto` | Field separator of the input; auto detects comma, tab, semicolon or pipe |
| `output` | output path | no |  | Write the result to this file instead of printing it |

Writes files.

Aliases: `csv-to-chart`, `csv-bar-chart`, `csv-line-chart`, `csv-pie-chart`.

## csv-clean

Trim cells, drop empty rows and columns, remove duplicate rows and normalize headers; with no step flags every step runs

```bash
kimoyo csv-clean "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 1073741824 characters | yes |  | CSV data |
| `delimiter` | one of: auto, comma, tab, semicolon, pipe | no | `auto` | Field separator of the input; auto detects comma, tab, semicolon or pipe |
| `trim` | boolean | no | `false` | Trim spaces around every cell and header |
| `drop_empty_rows` | boolean | no | `false` | Remove rows where every cell is empty |
| `drop_empty_columns` | boolean | no | `false` | Remove columns where every cell is empty |
| `dedupe` | boolean | no | `false` | Remove exact duplicate rows, keeping the first |
| `normalize_headers` | boolean | no | `false` | Turn headers into unique snake\_case names |
| `output` | output path | no |  | Write the result to this file instead of printing it |

Writes files.

Aliases: `csv-cleaner`.

## csv-delimiter

Change the field separator of CSV data (comma, tab, semicolon, pipe) with correct quoting

```bash
kimoyo csv-delimiter "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 1073741824 characters | yes |  | CSV data |
| `delimiter` | one of: auto, comma, tab, semicolon, pipe | no | `auto` | Field separator of the input; auto detects comma, tab, semicolon or pipe |
| `to` | one of: comma, tab, semicolon, pipe | no | `comma` | Separator to write |
| `output` | output path | no |  | Write the result to this file instead of printing it |

Writes files.

Aliases: `csv-delimiter-converter`, `tsv-to-csv`, `csv-to-tsv`.

## csv-duplicates

Find, remove or extract duplicate CSV rows, comparing all columns or chosen ones

```bash
kimoyo csv-duplicates "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 1073741824 characters | yes |  | CSV data |
| `delimiter` | one of: auto, comma, tab, semicolon, pipe | no | `auto` | Field separator of the input; auto detects comma, tab, semicolon or pipe |
| `no_header` | boolean | no | `false` | The first row is data; name columns column\_1, column\_2, ... |
| `columns` | list of 0 to 1000 strings | no | `[]` | Columns to compare (names or #1, #2...); all columns when empty |
| `action` | one of: report, remove, extract | no | `report` | report lists duplicate groups; remove keeps the first of each; extract keeps only rows that repeat |
| `ignore_case` | boolean | no | `false` | Treat values that differ only in case as equal |
| `trim` | boolean | no | `false` | Ignore spaces around values when comparing |
| `output` | output path | no |  | Write the result to this file instead of printing it |

Writes files.

Aliases: `csv-dedupe`.

## csv-format

Render CSV as an aligned text table or a Markdown table

```bash
kimoyo csv-format "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 1073741824 characters | yes |  | CSV data |
| `delimiter` | one of: auto, comma, tab, semicolon, pipe | no | `auto` | Field separator of the input; auto detects comma, tab, semicolon or pipe |
| `no_header` | boolean | no | `false` | The first row is data; name columns column\_1, column\_2, ... |
| `style` | one of: table, markdown | no | `table` | Output style |
| `max_width` | integer, 0 to 1000 | no | `0` | Cut cells longer than this many characters (0 for no limit) |
| `output` | output path | no |  | Write the result to this file instead of printing it |

Writes files.

Aliases: `csv-formatter`, `csv-to-markdown`.

## csv-merge-columns

Join several CSV columns into one with a separator

```bash
kimoyo csv-merge-columns "..." --columns a b c
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 1073741824 characters | yes |  | CSV data |
| `delimiter` | one of: auto, comma, tab, semicolon, pipe | no | `auto` | Field separator of the input; auto detects comma, tab, semicolon or pipe |
| `columns` | list of 2 to 100 strings | yes |  | Columns to merge, in order |
| `separator` | text, 0 to 20 characters | no | ` ` | Text placed between values |
| `name` | text, 1 to 200 characters | no |  | Name of the merged column; defaults to the joined names |
| `keep` | boolean | no | `false` | Keep the original columns |
| `skip_empty` | boolean | no | `false` | Leave out empty values instead of adding extra separators |
| `output` | output path | no |  | Write the result to this file instead of printing it |

Writes files.

## csv-missing

Report, drop or fill missing CSV values (empty, NA, N/A, null, None, NaN, -)

```bash
kimoyo csv-missing "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 1073741824 characters | yes |  | CSV data |
| `delimiter` | one of: auto, comma, tab, semicolon, pipe | no | `auto` | Field separator of the input; auto detects comma, tab, semicolon or pipe |
| `no_header` | boolean | no | `false` | The first row is data; name columns column\_1, column\_2, ... |
| `columns` | list of 0 to 1000 strings | no | `[]` | Columns to check; all columns when empty |
| `action` | one of: report, drop, fill | no | `report` | What to do with missing values |
| `fill` | one of: value, mean, median, mode, previous | no | `value` | How to fill: a fixed value, the column mean, median or mode, or the previous value |
| `value` | text, 0 to 200 characters | no | `` | Replacement used by fill=value |
| `strict` | boolean | no | `false` | Only count empty cells as missing |
| `output` | output path | no |  | Write the result to this file instead of printing it |

Writes files.

Aliases: `csv-missing-values`.

## csv-sort-filter

Sort CSV rows by columns, filter them with conditions like `age >= 18` or `name contains ann`, and pick columns

```bash
kimoyo csv-sort-filter "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 1073741824 characters | yes |  | CSV data |
| `delimiter` | one of: auto, comma, tab, semicolon, pipe | no | `auto` | Field separator of the input; auto detects comma, tab, semicolon or pipe |
| `no_header` | boolean | no | `false` | The first row is data; name columns column\_1, column\_2, ... |
| `sort` | list of 0 to 20 strings | no | `[]` | Sort keys like `price`, `price:desc` or `name:asc`, most important first |
| `where` | list of 0 to 50 strings | no | `[]` | Conditions: column = != > >= \< \<= value, or column contains\|startswith\|endswith\|matches value, or column empty\|notempty |
| `any` | boolean | no | `false` | Keep rows matching any condition instead of all |
| `select` | list of 0 to 1000 strings | no | `[]` | Columns to output, in order; all when empty |
| `limit` | integer, 0 to 100000000 | no | `0` | Keep at most this many rows (0 for no limit) |
| `output` | output path | no |  | Write the result to this file instead of printing it |

Writes files.

Aliases: `csv-studio`, `csv-sort`, `csv-filter`.

## csv-split-column

Split one CSV column into several by a separator

```bash
kimoyo csv-split-column "..." --column "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 1073741824 characters | yes |  | CSV data |
| `delimiter` | one of: auto, comma, tab, semicolon, pipe | no | `auto` | Field separator of the input; auto detects comma, tab, semicolon or pipe |
| `column` | text, 1 to 200 characters | yes |  | Column to split (name or #1, #2...) |
| `separator` | text, 1 to 20 characters | no | `,` | Text to split on |
| `into` | list of 0 to 100 strings | no | `[]` | Names for the new columns; the last one keeps any remainder |
| `keep` | boolean | no | `false` | Keep the original column |
| `keep_spaces` | boolean | no | `false` | Do not trim the split parts |
| `output` | output path | no |  | Write the result to this file instead of printing it |

Writes files.

## csv-to-json

Convert CSV to JSON objects, arrays or JSON Lines, optionally typing numbers, booleans and nulls

```bash
kimoyo csv-to-json "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 1073741824 characters | yes |  | CSV data |
| `delimiter` | one of: auto, comma, tab, semicolon, pipe | no | `auto` | Field separator of the input; auto detects comma, tab, semicolon or pipe |
| `no_header` | boolean | no | `false` | The first row is data; name columns column\_1, column\_2, ... |
| `typed` | boolean | no | `false` | Turn numbers, true/false and empty cells into JSON numbers, booleans and null |
| `unflatten` | boolean | no | `false` | Turn dotted headers like user.name into nested objects |
| `layout` | one of: objects, arrays, ndjson | no | `objects` | objects: one object per row; arrays: header row then value rows; ndjson: one object per line |
| `indent` | integer, 0 to 8 | no | `2` | Spaces per JSON level; 0 writes one line |
| `output` | output path | no |  | Write the result to this file instead of printing it |

Writes files.

Aliases: `tsv-to-json`.

## csv-validate

Check CSV for ragged rows, quoting problems, blank lines and bad headers, with line numbers

```bash
kimoyo csv-validate "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 1073741824 characters | yes |  | CSV data |
| `delimiter` | one of: auto, comma, tab, semicolon, pipe | no | `auto` | Field separator of the input; auto detects comma, tab, semicolon or pipe |
| `no_header` | boolean | no | `false` | The first row is data; name columns column\_1, column\_2, ... |
| `max_issues` | integer, 1 to 10000 | no | `100` | Most issues to list |

Aliases: `csv-validator`, `csv-lint`.

## json-diff

Structural diff of two JSON documents with the JSON path of every change

```bash
kimoyo json-diff --before "..." --after "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `before` or `before_file` | text, 1 to 1073741824 characters | yes |  | The original JSON |
| `after` or `after_file` | text, 1 to 1073741824 characters | yes |  | The changed JSON |

Aliases: `json-compare`.

## json-flatten

Flatten nested JSON into a single object of path keys

```bash
kimoyo json-flatten "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 1073741824 characters | yes |  | The JSON document |
| `separator` | text, 1 to 5 characters | no | `.` | Text between path segments |
| `brackets` | boolean | no | `false` | Write array indexes as \[0\] instead of .0 |
| `output` | output path | no |  | Write the result to this file instead of printing it |

Writes files.

## json-format

Pretty-print or minify JSON with any indent, tabs and optional recursive key sorting

```bash
kimoyo json-format "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 1073741824 characters | yes |  | The JSON document |
| `indent` | integer, 0 to 8 | no | `2` | Spaces per level; 0 minifies to one line |
| `tabs` | boolean | no | `false` | Indent with tabs instead of spaces |
| `sort_keys` | boolean | no | `false` | Sort object keys alphabetically at every level |
| `output` | output path | no |  | Write the result to this file instead of printing it |

Writes files.

Aliases: `json-formatter`, `json-beautifier`, `json-studio`, `json-minifier`, `json-minify`, `json-sort-keys`.

## json-path

Query JSON with a JSONPath expression (RFC 9535), like $.store.book\[?@.price \< 10\].title

```bash
kimoyo json-path "..." --query "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 1073741824 characters | yes |  | The JSON document |
| `query` | text, 1 to 2000 characters | yes |  | JSONPath expression starting with $ |
| `paths` | boolean | no | `false` | Return the normalized path of every match with its value |

Aliases: `jsonpath`, `json-query`.

## json-schema

Generate a JSON Schema (draft 2020-12) from one or more JSON samples

```bash
kimoyo json-schema "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 1073741824 characters | yes |  | A JSON sample; JSON Lines or several concatenated documents count as separate samples |
| `each` | boolean | no | `false` | Treat the items of a top-level array as separate samples |
| `title` | text, 1 to 200 characters | no |  | Schema title |
| `no_formats` | boolean | no | `false` | Do not detect string formats like date-time, email, uri and uuid |
| `output` | output path | no |  | Write the result to this file instead of printing it |

Writes files.

Aliases: `json-schema-generator`.

## json-to-csv

Convert a JSON array of objects (or JSON Lines) to CSV, flattening nested objects into dotted columns

```bash
kimoyo json-to-csv "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 1073741824 characters | yes |  | JSON array of objects, a single object, or JSON Lines |
| `delimiter` | one of: comma, tab, semicolon, pipe | no | `comma` | Field separator to write |
| `no_flatten` | boolean | no | `false` | Keep nested objects as JSON text instead of dotted columns |
| `output` | output path | no |  | Write the result to this file instead of printing it |

Writes files.

Aliases: `json-to-tsv`.

## json-tree

Show JSON as an indented tree with the type and size of every node

```bash
kimoyo json-tree "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 1073741824 characters | yes |  | The JSON document |
| `max_depth` | integer, 1 to 128 | no | `32` | Deepest level to show |
| `max_items` | integer, 1 to 100000 | no | `100` | Children to show per object or array before summarizing |

Aliases: `json-viewer`.

## json-unflatten

Rebuild nested JSON from an object of path keys like a.b\[0\].c

```bash
kimoyo json-unflatten "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 1073741824 characters | yes |  | The JSON document |
| `separator` | text, 1 to 5 characters | no | `.` | Text between path segments |
| `output` | output path | no |  | Write the result to this file instead of printing it |

Writes files.

## json-validate

Check JSON and report the line and column of the first error with a readable message

```bash
kimoyo json-validate "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 1073741824 characters | yes |  | The JSON document |

Aliases: `json-validator`, `json-lint`.

## mock-data

Generate realistic fake records (users, orders, products, companies...) or rows from a field:type schema, as JSON, CSV, SQL or TypeScript; seedable

```bash
kimoyo mock-data
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `dataset` | one of: users, orders, products, companies, addresses, posts, transactions, employees | no | `users` | Ready-made record shape |
| `schema` | text, 3 to 2000 characters | no |  | Custom fields like `id:id, name:name, email:email, age:int(18..90), plan:enum(free\|pro)`; overrides dataset |
| `count` | integer, 1 to 100000 | no | `10` | Number of records |
| `format` | one of: json, ndjson, csv, sql, typescript | no | `json` | Output format |
| `seed` | integer, 0 to 9007199254740991 | no |  | Seed for repeatable output; random when omitted |
| `dialect` | one of: postgres, mysql, sqlite, sqlserver | no | `postgres` | SQL dialect for format=sql |
| `table` | text, 1 to 128 characters | no |  | Table name for format=sql; defaults to the dataset name |
| `output` | output path | no |  | Write the result to this file instead of printing it |

Writes files.

Aliases: `mock-data-generator`, `fake-data`, `mock-json`, `mock-csv`, `mock-sql`.

## percentile

Percentiles of a list of numbers, and the percentile rank of a value

```bash
kimoyo percentile "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 1073741824 characters | yes |  | Numbers separated by spaces, commas, semicolons or new lines; or CSV data when `column` is given |
| `p` | list of 0 to 100 strings | no | `[]` | Percentiles to compute, 0 to 100; defaults to 10, 25, 50, 75, 90, 95, 99 |
| `method` | one of: linear, exclusive, nearest | no | `linear` | linear interpolates like Excel PERCENTILE.INC and NumPy; exclusive is PERCENTILE.EXC; nearest is the nearest-rank method |
| `rank` | number, -1000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000 to 1000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000 | no |  | Also report the percentile rank of this value |
| `column` | text, 1 to 200 characters | no |  | Read the numbers from this CSV column (name or #1, #2...) |
| `delimiter` | one of: auto, comma, tab, semicolon, pipe | no | `auto` | Field separator of the input; auto detects comma, tab, semicolon or pipe |

Aliases: `percentile-calculator`.

## random-name

Generate random person names, seedable, in several locales

```bash
kimoyo random-name
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `count` | integer, 1 to 10000 | no | `10` | How many names |
| `part` | one of: full, first, last | no | `full` | Which part of the name |
| `locale` | one of: en, fr, de, it, pt-br, ja, zh | no | `en` | Name locale |
| `seed` | integer, 0 to 9007199254740991 | no |  | Seed for repeatable output; random when omitted |

Aliases: `random-name-generator`.

## sql-insert

Generate SQL INSERT statements (and optionally CREATE TABLE) from CSV or JSON for PostgreSQL, MySQL, SQLite or SQL Server

```bash
kimoyo sql-insert "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 1073741824 characters | yes |  | CSV data, a JSON array of objects, or JSON Lines |
| `from` | one of: auto, csv, json | no | `auto` | Input format; auto detects JSON by its opening bracket |
| `table` | text, 1 to 128 characters | no | `data` | Table name, optionally schema-qualified like public.users |
| `dialect` | one of: postgres, mysql, sqlite, sqlserver | no | `postgres` | SQL dialect for quoting and types |
| `batch` | integer, 1 to 10000 | no | `100` | Rows per INSERT statement (SQL Server allows at most 1000) |
| `create` | boolean | no | `false` | Add a CREATE TABLE statement with inferred column types |
| `all_text` | boolean | no | `false` | Quote every CSV value as text instead of inferring numbers and booleans |
| `delimiter` | one of: auto, comma, tab, semicolon, pipe | no | `auto` | Field separator of the input; auto detects comma, tab, semicolon or pipe |
| `output` | output path | no |  | Write the result to this file instead of printing it |

Writes files.

Aliases: `sql-insert-generator`, `csv-to-sql`, `json-to-sql`.

## statistics

Descriptive statistics: count, sum, mean, median, mode, range, variance, standard deviation, quartiles, IQR and outliers

```bash
kimoyo statistics "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 1073741824 characters | yes |  | Numbers separated by spaces, commas, semicolons or new lines; or CSV data when `column` is given |
| `column` | text, 1 to 200 characters | no |  | Read the numbers from this CSV column (name or #1, #2...) |
| `delimiter` | one of: auto, comma, tab, semicolon, pipe | no | `auto` | Field separator of the input; auto detects comma, tab, semicolon or pipe |

Aliases: `standard-deviation`, `standard-deviation-calculator`, `statistics-calculator`, `descriptive-statistics`.

## toml-json

Convert TOML to JSON or JSON to TOML

```bash
kimoyo toml-json "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 1073741824 characters | yes |  | TOML or JSON |
| `to` | one of: auto, json, toml | no | `auto` | Target format; auto turns JSON into TOML and anything else into JSON |
| `indent` | integer, 0 to 8 | no | `2` | Spaces per JSON level; 0 writes one line |
| `output` | output path | no |  | Write the result to this file instead of printing it |

Writes files.

Aliases: `toml-to-json`, `json-to-toml`.

## xlsx-to-csv

Convert Excel and OpenDocument spreadsheets (.xlsx, .xlsm, .xlsb, .xls, .ods) to CSV, TSV or JSON, one file per sheet

```bash
kimoyo xlsx-to-csv <file>
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | The spreadsheet |
| `sheet` | text, 1 to 200 characters | no |  | Sheet name or 1-based number; all sheets when omitted |
| `to` | one of: csv, tsv, json | no | `csv` | Output format |
| `list_sheets` | boolean | no | `false` | Only list the sheets and their sizes |
| `output` | output path | no |  | Output file for one sheet, or a folder for several |

Writes files.

Aliases: `excel-to-csv`, `ods-to-csv`, `xlsx-to-json`, `excel-to-json`.

## xml-format

Pretty-print or minify XML, keeping comments, CDATA and mixed content intact

```bash
kimoyo xml-format "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 1073741824 characters | yes |  | The XML document |
| `indent` | integer, 0 to 8 | no | `2` | Spaces per level; 0 minifies |
| `tabs` | boolean | no | `false` | Indent with tabs instead of spaces |
| `strip_comments` | boolean | no | `false` | Drop comments |
| `output` | output path | no |  | Write the result to this file instead of printing it |

Writes files.

Aliases: `xml-formatter`, `xml-beautifier`, `xml-minifier`.

## xml-to-json

Convert XML to JSON with attributes, text and repeated elements as arrays

```bash
kimoyo xml-to-json "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 1073741824 characters | yes |  | The XML document |
| `attr_prefix` | text, 0 to 5 characters | no | `@` | Prefix for attribute keys |
| `text_key` | text, 1 to 20 characters | no | `#text` | Key for element text next to attributes or children |
| `typed` | boolean | no | `false` | Turn numeric and true/false text into JSON numbers and booleans |
| `indent` | integer, 0 to 8 | no | `2` | Spaces per JSON level; 0 writes one line |
| `output` | output path | no |  | Write the result to this file instead of printing it |

Writes files.

Aliases: `xml-json-converter`.

## xml-validate

Check that XML is well-formed and report the line and column of the first error

```bash
kimoyo xml-validate "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 1073741824 characters | yes |  | The XML document |

Aliases: `xml-validator`.

## yaml-format

Validate and normalize YAML, reporting the line and column of syntax errors

```bash
kimoyo yaml-format "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 1073741824 characters | yes |  | The YAML document |
| `sort_keys` | boolean | no | `false` | Sort mapping keys alphabetically at every level |
| `output` | output path | no |  | Write the result to this file instead of printing it |

Writes files.

Aliases: `yaml-formatter`, `yaml-validator`.

## yaml-json

Convert YAML to JSON or JSON to YAML, with multi-document YAML and merge keys

```bash
kimoyo yaml-json "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 1073741824 characters | yes |  | YAML or JSON |
| `to` | one of: auto, json, yaml | no | `auto` | Target format; auto turns JSON into YAML and anything else into JSON |
| `indent` | integer, 0 to 8 | no | `2` | Spaces per JSON level; 0 writes one line |
| `output` | output path | no |  | Write the result to this file instead of printing it |

Writes files.

Aliases: `yaml-to-json`, `json-to-yaml`, `yaml-json-converter`.
