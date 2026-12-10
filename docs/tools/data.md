# Data, JSON and CSV

52 tools.

- [`cbor-to-json`](#cbor-to-json): Decode a CBOR file (or a CBOR sequence) to JSON, with byte strings, bignums and tags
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
- [`csv-to-xlsx`](#csv-to-xlsx): Convert CSV to an Excel .xlsx workbook with a bold, frozen, filterable header, real numbers and sized columns
- [`csv-validate`](#csv-validate): Check CSV for ragged rows, quoting problems, blank lines and bad headers, with line numbers
- [`env-json`](#env-json): Convert .env files to JSON or JSON to .env, with quotes, multi-line values, export and ${VAR} expansion
- [`har-summary`](#har-summary): Summarize a browser .har capture: requests, bytes, timing, status codes, slowest and largest requests, by domain and type
- [`html-table-to-csv`](#html-table-to-csv): Extract a table from HTML to CSV, TSV or JSON, expanding colspan and rowspan and decoding entities
- [`ini-json`](#ini-json): Convert INI files to JSON or JSON to INI, with sections, quoted values and key\[\] arrays
- [`jq`](#jq): Filter, sort, group and reshape JSON, JSON Lines, YAML or TOML with a jq program (select, map, sort\_by, group\_by, keys, length, string interpolation and the rest of the jq language)
- [`json-diff`](#json-diff): Structural diff of two JSON documents with the JSON path of every change
- [`json-flatten`](#json-flatten): Flatten nested JSON into a single object of path keys
- [`json-format`](#json-format): Pretty-print or minify JSON with any indent, tabs and optional recursive key sorting
- [`json-merge`](#json-merge): Deep-merge JSON documents, or apply an RFC 7386 JSON Merge Patch where null deletes a key
- [`json-patch`](#json-patch): Apply a JSON Patch (RFC 6902: add, remove, replace, move, copy, test) to a JSON document, all or nothing
- [`json-patch-diff`](#json-patch-diff): Create the JSON Patch (RFC 6902) that turns one JSON document into another
- [`json-path`](#json-path): Query JSON with a JSONPath expression (RFC 9535), like $.store.book\[?@.price \< 10\].title
- [`json-schema`](#json-schema): Generate a JSON Schema (draft 2020-12) from one or more JSON samples
- [`json-to-cbor`](#json-to-cbor): Encode JSON as a CBOR (RFC 8949) file, reporting the size saved
- [`json-to-csv`](#json-to-csv): Convert a JSON array of objects (or JSON Lines) to CSV, flattening nested objects into dotted columns
- [`json-to-msgpack`](#json-to-msgpack): Encode JSON as a MessagePack file, reporting the size saved
- [`json-to-plist`](#json-to-plist): Encode JSON as an Apple property list, in XML or binary form
- [`json-tree`](#json-tree): Show JSON as an indented tree with the type and size of every node
- [`json-unflatten`](#json-unflatten): Rebuild nested JSON from an object of path keys like a.b\[0\].c
- [`json-validate`](#json-validate): Check JSON and report the line and column of the first error with a readable message
- [`markdown-table-to-csv`](#markdown-table-to-csv): Convert a GitHub-flavored Markdown table to CSV, TSV or JSON, with inline formatting stripped
- [`mock-data`](#mock-data): Generate realistic fake records (users, orders, products, companies...) or rows from a field:type schema, as JSON, CSV, SQL or TypeScript; seedable
- [`msgpack-to-json`](#msgpack-to-json): Decode a MessagePack file (or a stream of values) to JSON, with binary, extension and timestamp values
- [`ndjson-json`](#ndjson-json): Convert NDJSON / JSON Lines to a JSON array, or a JSON array to one record per line
- [`percentile`](#percentile): Percentiles of a list of numbers, and the percentile rank of a value
- [`plist-to-json`](#plist-to-json): Decode an Apple property list (binary, XML or old-style text, such as .plist, .webloc and .strings files) to JSON, with dates as RFC 3339 text
- [`properties-json`](#properties-json): Convert Java .properties files to JSON or JSON to .properties, with escapes, \uXXXX and line continuations
- [`random-name`](#random-name): Generate random person names, seedable, in several locales
- [`sql-insert`](#sql-insert): Generate SQL INSERT statements (and optionally CREATE TABLE) from CSV or JSON for PostgreSQL, MySQL, SQLite or SQL Server
- [`sql-insert-to-csv`](#sql-insert-to-csv): Turn SQL INSERT statements (MySQL, PostgreSQL, SQLite dumps) back into CSV, TSV or typed JSON rows
- [`statistics`](#statistics): Descriptive statistics: count, sum, mean, median, mode, range, variance, standard deviation, quartiles, IQR and outliers
- [`toml-json`](#toml-json): Convert TOML to JSON or JSON to TOML
- [`xlsx-to-csv`](#xlsx-to-csv): Convert Excel and OpenDocument spreadsheets (.xlsx, .xlsm, .xlsb, .xls, .ods) to CSV, TSV or JSON, one file per sheet
- [`xml-format`](#xml-format): Pretty-print or minify XML, keeping comments, CDATA and mixed content intact
- [`xml-to-json`](#xml-to-json): Convert XML to JSON with attributes, text and repeated elements as arrays
- [`xml-validate`](#xml-validate): Check that XML is well-formed and report the line and column of the first error
- [`yaml-format`](#yaml-format): Validate and normalize YAML, reporting the line and column of syntax errors
- [`yaml-json`](#yaml-json): Convert YAML to JSON or JSON to YAML, with multi-document YAML and merge keys

## cbor-to-json

Decode a CBOR file (or a CBOR sequence) to JSON, with byte strings, bignums and tags

Decode to JSON:

```bash
kimoyo cbor-to-json data.cbor --indent 0
```

Over MCP (`run_tool`):

```json
{
  "name": "cbor-to-json",
  "arguments": {
    "input": "data.cbor",
    "indent": 0
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | The CBOR file |
| `bytes` | one of: base64, hex, array | no | `base64` | How to show binary strings in JSON |
| `keep_tags` | boolean | no | `false` | Wrap tagged values as {"tag": n, "value": v} instead of unwrapping them |
| `indent` | integer, 0 to 8 | no | `2` | Spaces per JSON level; 0 writes one line |
| `output` | output path | no |  | Write the result to this file instead of printing it |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `cbor-decode`.

## csv-analyze

Profile every CSV column: type, filled and empty counts, unique values, min, max, mean and median

Profile a file:

```bash
kimoyo csv-analyze --text-file data.csv
```

Semicolon data:

```bash
kimoyo csv-analyze $'a;b\n1;x\n2;y' --delimiter semicolon
```

Over MCP (`run_tool`):

```json
{
  "name": "csv-analyze",
  "arguments": {
    "text_file": "data.csv"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 1073741824 characters | yes |  | CSV data |
| `delimiter` | one of: auto, comma, tab, semicolon, pipe | no | `auto` | Field separator of the input; auto detects comma, tab, semicolon or pipe |
| `no_header` | boolean | no | `false` | The first row is data; name columns column\_1, column\_2, ... |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `csv-analyzer`, `csv-profile`.

## csv-chart

Draw a bar, line or pie chart from CSV columns as an SVG image

Bar chart of one column:

```bash
kimoyo csv-chart --x name --y score -o out/scores.svg --text-file data.csv
```

Pie chart of rows per city:

```bash
kimoyo csv-chart --chart pie --x city --aggregate count --title Cities -o out/cities.svg --text-file data.csv
```

Line chart of two series:

```bash
kimoyo csv-chart $'month,sales,costs\nJan,10,7\nFeb,14,9\nMar,9,8' --chart line --title Q1 -o out/q1.svg
```

Over MCP (`run_tool`):

```json
{
  "name": "csv-chart",
  "arguments": {
    "text_file": "data.csv",
    "x": "name",
    "y": [
      "score"
    ],
    "output": "out/scores.svg"
  }
}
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
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `csv-to-chart`, `csv-bar-chart`, `csv-line-chart`, `csv-pie-chart`.

## csv-clean

Trim cells, drop empty rows and columns, remove duplicate rows and normalize headers; with no step flags every step runs

Every cleanup step:

```bash
kimoyo csv-clean $'  Name ,Age\n Ada , 36\n,\nAda,36\n'
```

Only remove duplicate rows:

```bash
kimoyo csv-clean --dedupe -o out/clean.csv --text-file data.csv
```

Over MCP (`run_tool`):

```json
{
  "name": "csv-clean",
  "arguments": {
    "text": "  Name ,Age\n Ada , 36\n,\nAda,36\n"
  }
}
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
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `csv-cleaner`.

## csv-delimiter

Change the field separator of CSV data (comma, tab, semicolon, pipe) with correct quoting

Comma to semicolon:

```bash
kimoyo csv-delimiter --to semicolon --text-file data.csv
```

TSV to CSV with quoting:

```bash
kimoyo csv-delimiter $'a\tb\n1\tx,y' --delimiter tab --to comma
```

Over MCP (`run_tool`):

```json
{
  "name": "csv-delimiter",
  "arguments": {
    "text_file": "data.csv",
    "to": "semicolon"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 1073741824 characters | yes |  | CSV data |
| `delimiter` | one of: auto, comma, tab, semicolon, pipe | no | `auto` | Field separator of the input; auto detects comma, tab, semicolon or pipe |
| `to` | one of: comma, tab, semicolon, pipe | no | `comma` | Separator to write |
| `output` | output path | no |  | Write the result to this file instead of printing it |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `csv-delimiter-converter`, `tsv-to-csv`, `csv-to-tsv`.

## csv-duplicates

Find, remove or extract duplicate CSV rows, comparing all columns or chosen ones

Report duplicate rows:

```bash
kimoyo csv-duplicates --text-file data.csv
```

Keep the first row per name:

```bash
kimoyo csv-duplicates --columns name --action remove --text-file data.csv
```

Rows whose email repeats in any case:

```bash
kimoyo csv-duplicates $'email\nA@x.com\na@x.com\nb@x.com' --action extract --ignore-case
```

Over MCP (`run_tool`):

```json
{
  "name": "csv-duplicates",
  "arguments": {
    "text_file": "data.csv"
  }
}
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
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `csv-dedupe`.

## csv-format

Render CSV as an aligned text table or a Markdown table

Aligned text table:

```bash
kimoyo csv-format --text-file data.csv
```

Markdown table:

```bash
kimoyo csv-format --style markdown --text-file data.csv
```

Cut long cells:

```bash
kimoyo csv-format $'id,note\n1,a very long note indeed' --max-width 8
```

Over MCP (`run_tool`):

```json
{
  "name": "csv-format",
  "arguments": {
    "text_file": "data.csv"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 1073741824 characters | yes |  | CSV data |
| `delimiter` | one of: auto, comma, tab, semicolon, pipe | no | `auto` | Field separator of the input; auto detects comma, tab, semicolon or pipe |
| `no_header` | boolean | no | `false` | The first row is data; name columns column\_1, column\_2, ... |
| `style` | one of: table, markdown | no | `table` | Output style |
| `max_width` | integer, 0 to 1000 | no | `0` | Cut cells longer than this many characters (0 for no limit) |
| `output` | output path | no |  | Write the result to this file instead of printing it |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `csv-formatter`, `csv-to-markdown`.

## csv-merge-columns

Join several CSV columns into one with a separator

Join first and last name:

```bash
kimoyo csv-merge-columns $'first,last,age\nAda,Lovelace,36' --columns first last --name full
```

Address without empty parts:

```bash
kimoyo csv-merge-columns $'street,city,zip\nMain St,,10001' --columns street city zip --separator ', ' --name address --skip-empty
```

Over MCP (`run_tool`):

```json
{
  "name": "csv-merge-columns",
  "arguments": {
    "text": "first,last,age\nAda,Lovelace,36",
    "columns": [
      "first",
      "last"
    ],
    "name": "full"
  }
}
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
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

## csv-missing

Report, drop or fill missing CSV values (empty, NA, N/A, null, None, NaN, -)

Report missing values:

```bash
kimoyo csv-missing --text-file data.csv
```

Fill with the column mean:

```bash
kimoyo csv-missing --columns score --action fill --fill mean --text-file data.csv
```

Drop incomplete rows:

```bash
kimoyo csv-missing --action drop -o out/complete.csv --text-file data.csv
```

Over MCP (`run_tool`):

```json
{
  "name": "csv-missing",
  "arguments": {
    "text_file": "data.csv"
  }
}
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
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `csv-missing-values`.

## csv-sort-filter

Sort CSV rows by columns, filter them with conditions like `age >= 18` or `name contains ann`, and pick columns

Filter, sort and select:

```bash
kimoyo csv-sort-filter --sort age:desc --where 'age >= 30' --select name age --text-file data.csv
```

First city containing on:

```bash
kimoyo csv-sort-filter --where 'city contains on' --limit 1 --text-file data.csv
```

Match any condition:

```bash
kimoyo csv-sort-filter --where 'score empty' 'name startswith G' --any --select name --text-file data.csv
```

Over MCP (`run_tool`):

```json
{
  "name": "csv-sort-filter",
  "arguments": {
    "text_file": "data.csv",
    "where": [
      "age >= 30"
    ],
    "sort": [
      "age:desc"
    ],
    "select": [
      "name",
      "age"
    ]
  }
}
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
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `csv-studio`, `csv-sort`, `csv-filter`.

## csv-split-column

Split one CSV column into several by a separator

Split full names:

```bash
kimoyo csv-split-column $'id,full\n1,Ada Lovelace\n2,Linus Torvalds' --column full --separator ' ' --into first last
```

Keep the original column:

```bash
kimoyo csv-split-column $'tags\na;b' --column tags --separator ';' --keep
```

Over MCP (`run_tool`):

```json
{
  "name": "csv-split-column",
  "arguments": {
    "text": "id,full\n1,Ada Lovelace\n2,Linus Torvalds",
    "column": "full",
    "separator": " ",
    "into": [
      "first",
      "last"
    ]
  }
}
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
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

## csv-to-json

Convert CSV to JSON objects, arrays or JSON Lines, optionally typing numbers, booleans and nulls

Typed objects:

```bash
kimoyo csv-to-json --typed --indent 0 --text-file data.csv
```

JSON Lines into a file:

```bash
kimoyo csv-to-json --layout ndjson -o out/data.ndjson --text-file data.csv
```

Dotted headers to nested objects:

```bash
kimoyo csv-to-json $'id,user.name,user.city\n1,Ada,London' --typed --unflatten --indent 0
```

Over MCP (`run_tool`):

```json
{
  "name": "csv-to-json",
  "arguments": {
    "text_file": "data.csv",
    "typed": true,
    "indent": 0
  }
}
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
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `tsv-to-json`.

## csv-to-xlsx

Convert CSV to an Excel .xlsx workbook with a bold, frozen, filterable header, real numbers and sized columns

Convert a CSV file:

```bash
kimoyo csv-to-xlsx -o out/people.xlsx --text-file data.csv
```

Name the sheet and keep text:

```bash
kimoyo csv-to-xlsx $'zip,city\n02134,Boston\n94105,San Francisco\n' --text-only --sheet Places -o out/zips.xlsx
```

Over MCP (`run_tool`):

```json
{
  "name": "csv-to-xlsx",
  "arguments": {
    "text_file": "data.csv",
    "output": "out/people.xlsx"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 1073741824 characters | yes |  | CSV data |
| `delimiter` | one of: auto, comma, tab, semicolon, pipe | no | `auto` | Field separator of the input; auto detects comma, tab, semicolon or pipe |
| `no_header` | boolean | no | `false` | The first row is data, not a header |
| `text_only` | boolean | no | `false` | Store every cell as text instead of turning numbers and true/false into numbers and booleans |
| `sheet` | text, 1 to 31 characters | no | `Sheet1` | Worksheet name |
| `output` | output path | no |  | The .xlsx file to write |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `csv-to-excel`, `tsv-to-xlsx`.

## csv-validate

Check CSV for ragged rows, quoting problems, blank lines and bad headers, with line numbers

Find ragged rows and blank lines:

```bash
kimoyo csv-validate $'a,b\n1,2,3\n\n4\n'
```

A clean file:

```bash
kimoyo csv-validate --text-file data.csv
```

Over MCP (`run_tool`):

```json
{
  "name": "csv-validate",
  "arguments": {
    "text": "a,b\n1,2,3\n\n4\n"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 1073741824 characters | yes |  | CSV data |
| `delimiter` | one of: auto, comma, tab, semicolon, pipe | no | `auto` | Field separator of the input; auto detects comma, tab, semicolon or pipe |
| `no_header` | boolean | no | `false` | The first row is data; name columns column\_1, column\_2, ... |
| `max_issues` | integer, 1 to 10000 | no | `100` | Most issues to list |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `csv-validator`, `csv-lint`.

## env-json

Convert .env files to JSON or JSON to .env, with quotes, multi-line values, export and ${VAR} expansion

Parse a .env file:

```bash
kimoyo env-json $'# app\nexport HOST=localhost\nPORT=8080 # web\nGREETING="Hello\\nWorld"\nRAW=\'$HOME stays\'\n' --indent 0
```

Expand references:

```bash
kimoyo env-json $'HOST=db.local\nPORT=5432\nURL=postgres://${HOST}:$PORT/app\n' --expand --indent 0
```

JSON to .env:

```bash
kimoyo env-json '{"db":{"host":"localhost","password":"p@ss word"},"debug":true}' --uppercase
```

Over MCP (`run_tool`):

```json
{
  "name": "env-json",
  "arguments": {
    "text": "# app\nexport HOST=localhost\nPORT=8080 # web\nGREETING=\"Hello\\nWorld\"\nRAW='$HOME stays'\n",
    "indent": 0
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 1073741824 characters | yes |  | .env content or JSON |
| `to` | one of: auto, json, env | no | `auto` | Target format; auto turns a JSON object into .env and anything else into JSON |
| `expand` | boolean | no | `false` | Expand ${VAR} and $VAR references to earlier keys in double-quoted and unquoted values |
| `uppercase` | boolean | no | `false` | Uppercase keys when writing .env |
| `typed` | boolean | no | `false` | Turn unquoted numbers and true/false into JSON numbers and booleans |
| `indent` | integer, 0 to 8 | no | `2` | Spaces per JSON level; 0 writes one line |
| `output` | output path | no |  | Write the result to this file instead of printing it |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `env-to-json`, `dotenv-to-json`, `json-to-env`.

## har-summary

Summarize a browser .har capture: requests, bytes, timing, status codes, slowest and largest requests, by domain and type

Summarize a capture:

```bash
kimoyo har-summary --text-file session.har
```

Only the slowest request:

```bash
kimoyo har-summary --top 1 --text-file session.har
```

Over MCP (`run_tool`):

```json
{
  "name": "har-summary",
  "arguments": {
    "text_file": "session.har"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 2 to 1073741824 characters | yes |  | The HAR file contents (JSON) |
| `top` | integer, 1 to 1000 | no | `5` | How many slowest, largest and failed requests to list |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `har-analyze`, `har-viewer`.

## html-table-to-csv

Extract a table from HTML to CSV, TSV or JSON, expanding colspan and rowspan and decoding entities

Table to CSV:

```bash
kimoyo html-table-to-csv '<table><tr><th>Name</th><th>Score</th></tr><tr><td>Zoë &amp; Ada</td><td>91.5</td></tr><tr><td colspan="2">Total</td></tr></table>'
```

List the tables on a page:

```bash
kimoyo html-table-to-csv '<table><caption>Prices</caption><tr><th>Item</th></tr><tr><td>Tea</td></tr></table><table><tr><td>x</td></tr></table>' --list
```

Second table as JSON:

```bash
kimoyo html-table-to-csv '<table><tr><td>skip</td></tr></table><table><thead><tr><th>id</th><th>city</th></tr></thead><tbody><tr><td>1</td><td>Zürich</td></tr></tbody></table>' --table 2 --to json
```

Over MCP (`run_tool`):

```json
{
  "name": "html-table-to-csv",
  "arguments": {
    "text": "<table><tr><th>Name</th><th>Score</th></tr><tr><td>Zoë &amp; Ada</td><td>91.5</td></tr><tr><td colspan=\"2\">Total</td></tr></table>"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 1073741824 characters | yes |  | HTML containing one or more \<table> elements |
| `table` | integer, 1 to 100000 | no | `1` | Which table to convert, counting from 1 in document order |
| `header` | one of: auto, first-row, none | no | `auto` | auto uses the first row when it is all \<th> cells |
| `spans` | one of: repeat, empty | no | `repeat` | Fill cells covered by colspan or rowspan with the spanning value or leave them empty |
| `to` | one of: csv, tsv, json | no | `csv` | Output format |
| `list` | boolean | no | `false` | Only list the tables found, with their size and header |
| `output` | output path | no |  | Write the result to this file instead of printing it |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `html-table-to-json`, `html-table-extractor`.

## ini-json

Convert INI files to JSON or JSON to INI, with sections, quoted values and key\[\] arrays

INI to JSON:

```bash
kimoyo ini-json $'name = demo\n\n[server]\nport = 8080\ntls = false\nhosts[] = a\nhosts[] = b\n' --typed --indent 0
```

JSON to INI:

```bash
kimoyo ini-json '{"title":"Demo; v2","db":{"host":"localhost","port":5432}}'
```

Nested sections:

```bash
kimoyo ini-json $'[server.http]\nport = 80\n[server.https]\nport = 443\n' --typed --nest-sections --indent 0
```

Over MCP (`run_tool`):

```json
{
  "name": "ini-json",
  "arguments": {
    "text": "name = demo\n\n[server]\nport = 8080\ntls = false\nhosts[] = a\nhosts[] = b\n",
    "typed": true,
    "indent": 0
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 1073741824 characters | yes |  | INI or JSON |
| `to` | one of: auto, json, ini | no | `auto` | Target format; auto turns a JSON object into INI and anything else into JSON |
| `typed` | boolean | no | `false` | Turn unquoted numbers and true/false into JSON numbers and booleans |
| `nest_sections` | boolean | no | `false` | Split dotted section names like \[server.http\] into nested objects |
| `indent` | integer, 0 to 8 | no | `2` | Spaces per JSON level; 0 writes one line |
| `output` | output path | no |  | Write the result to this file instead of printing it |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `ini-to-json`, `json-to-ini`.

## jq

Filter, sort, group and reshape JSON, JSON Lines, YAML or TOML with a jq program (select, map, sort\_by, group\_by, keys, length, string interpolation and the rest of the jq language)

Active users' names and emails:

```bash
kimoyo jq --query '[.users[] | select(.active) | {name, id}]' --compact --text-file data.json
```

Sort rows and keep two fields:

```bash
kimoyo jq '[{"n":"b","v":2},{"n":"a","v":9}]' --query 'sort_by(.n) | map({n, v})' --compact
```

Count rows per city in JSON Lines:

```bash
kimoyo jq $'{"city":"Rome"}\n{"city":"Oslo"}\n{"city":"Rome"}' --query 'group_by(.city) | map({city: .[0].city, count: length})' --compact
```

Strings from YAML, unquoted:

```bash
kimoyo jq $'tags:\n- red\n- blue' --query '.tags[]' --raw
```

Over MCP (`run_tool`):

```json
{
  "name": "jq",
  "arguments": {
    "text_file": "data.json",
    "query": "[.users[] | select(.active) | {name, id}]",
    "compact": true
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 1073741824 characters | yes |  | The JSON, JSON Lines, YAML or TOML document |
| `query` | text, 1 to 20000 characters | yes |  | jq program, like .users\[\] \| select(.active) \| {name, email} |
| `format` | one of: auto, json, jsonl, yaml, toml | no | `auto` | Input format; auto reads JSON, then JSON Lines, then YAML, then TOML |
| `raw` | boolean | no | `false` | Print string results without quotes, one per line, like jq -r |
| `compact` | boolean | no | `false` | Print each result on one line instead of indenting it |
| `limit` | integer, 1 to 1000000 | no | `100000` | Stop after this many results |
| `output` | output path | no |  | Write the result to this file instead of printing it |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `jaq`, `json-filter`, `yaml-query`, `toml-query`, `jsonl-query`.

## json-diff

Structural diff of two JSON documents with the JSON path of every change

Changed, added and removed values:

```bash
kimoyo json-diff --before '{"a":1,"b":[1,2]}' --after '{"a":2,"b":[1,2,3],"c":true}'
```

Compare a file with an edited copy:

```bash
kimoyo json-diff --after '{"users":[],"meta":{"count":0}}' --before-file data.json
```

Formatting differences are ignored:

```bash
kimoyo json-diff --before '{"x":[1,2]}' --after '{ "x": [1, 2] }'
```

Over MCP (`run_tool`):

```json
{
  "name": "json-diff",
  "arguments": {
    "before": "{\"a\":1,\"b\":[1,2]}",
    "after": "{\"a\":2,\"b\":[1,2,3],\"c\":true}"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `before` or `before_file` | text, 1 to 1073741824 characters | yes |  | The original JSON |
| `after` or `after_file` | text, 1 to 1073741824 characters | yes |  | The changed JSON |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `json-compare`.

## json-flatten

Flatten nested JSON into a single object of path keys

Flatten with bracket indexes:

```bash
kimoyo json-flatten --brackets --text-file data.json
```

Custom separator:

```bash
kimoyo json-flatten '{"a":{"b":{"c":1}}}' --separator /
```

Over MCP (`run_tool`):

```json
{
  "name": "json-flatten",
  "arguments": {
    "text_file": "data.json",
    "brackets": true
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 1073741824 characters | yes |  | The JSON document |
| `separator` | text, 1 to 5 characters | no | `.` | Text between path segments |
| `brackets` | boolean | no | `false` | Write array indexes as \[0\] instead of .0 |
| `output` | output path | no |  | Write the result to this file instead of printing it |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

## json-format

Pretty-print or minify JSON with any indent, tabs and optional recursive key sorting

Pretty-print a file with 4 spaces:

```bash
kimoyo json-format --indent 4 --text-file data.json
```

Minify and sort keys:

```bash
kimoyo json-format '{"b": [1, 2], "a": {"d": 1, "c": null}}' --indent 0 --sort-keys
```

Indent with tabs into a file:

```bash
kimoyo json-format --tabs -o out/pretty.json --text-file data.json
```

Over MCP (`run_tool`):

```json
{
  "name": "json-format",
  "arguments": {
    "text_file": "data.json",
    "indent": 4
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 1073741824 characters | yes |  | The JSON document |
| `indent` | integer, 0 to 8 | no | `2` | Spaces per level; 0 minifies to one line |
| `tabs` | boolean | no | `false` | Indent with tabs instead of spaces |
| `sort_keys` | boolean | no | `false` | Sort object keys alphabetically at every level |
| `output` | output path | no |  | Write the result to this file instead of printing it |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `json-formatter`, `json-beautifier`, `json-studio`, `json-minifier`, `json-minify`, `json-sort-keys`.

## json-merge

Deep-merge JSON documents, or apply an RFC 7386 JSON Merge Patch where null deletes a key

Deep merge settings:

```bash
kimoyo json-merge '{"server":{"host":"localhost","port":80},"tags":["a"]}' --patch '{"server":{"port":8080,"tls":true},"tags":["b"]}' --arrays union --indent 0
```

RFC 7386 merge patch:

```bash
kimoyo json-merge '{"title":"Goodbye!","author":{"givenName":"John","familyName":"Doe"},"tags":["example","sample"]}' --patch '{"title":"Hello!","author":{"familyName":null},"tags":["example"]}' --mode merge-patch --indent 0
```

Several overlays in order:

```bash
kimoyo json-merge '{"a":1}' --patch $'{"b":2}\n{"a":3}' --indent 0
```

Over MCP (`run_tool`):

```json
{
  "name": "json-merge",
  "arguments": {
    "text": "{\"server\":{\"host\":\"localhost\",\"port\":80},\"tags\":[\"a\"]}",
    "patch": "{\"server\":{\"port\":8080,\"tls\":true},\"tags\":[\"b\"]}",
    "arrays": "union",
    "indent": 0
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 1073741824 characters | yes |  | The base JSON document |
| `patch` or `patch_file` | text, 1 to 1073741824 characters | yes |  | One or more JSON documents merged on top in order (separate several with new lines) |
| `mode` | one of: deep, merge-patch | no | `deep` | deep: overlay values recursively, null is kept; merge-patch: RFC 7386, null removes the key |
| `arrays` | one of: replace, concat, union | no | `replace` | How deep mode combines two arrays |
| `indent` | integer, 0 to 8 | no | `2` | Spaces per JSON level; 0 writes one line |
| `output` | output path | no |  | Write the result to this file instead of printing it |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `json-merge-patch`, `json-deep-merge`.

## json-patch

Apply a JSON Patch (RFC 6902: add, remove, replace, move, copy, test) to a JSON document, all or nothing

Apply operations:

```bash
kimoyo json-patch '{"name":"Ada","tags":["math"]}' --patch '[{"op":"replace","path":"/name","value":"Ada Lovelace"},{"op":"add","path":"/tags/-","value":"code"},{"op":"add","path":"/born","value":1815}]' --indent 0
```

Guard with a test:

```bash
kimoyo json-patch --patch '[{"op":"test","path":"/meta/count","value":2},{"op":"remove","path":"/users/1"},{"op":"replace","path":"/meta/count","value":1}]' --indent 0 --text-file data.json
```

Move and copy:

```bash
kimoyo json-patch '{"a":{"b":1},"c":[]}' --patch '[{"op":"move","from":"/a/b","path":"/b"},{"op":"copy","from":"/b","path":"/c/0"}]' --indent 0
```

Over MCP (`run_tool`):

```json
{
  "name": "json-patch",
  "arguments": {
    "text": "{\"name\":\"Ada\",\"tags\":[\"math\"]}",
    "patch": "[{\"op\":\"replace\",\"path\":\"/name\",\"value\":\"Ada Lovelace\"},{\"op\":\"add\",\"path\":\"/tags/-\",\"value\":\"code\"},{\"op\":\"add\",\"path\":\"/born\",\"value\":1815}]",
    "indent": 0
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 1073741824 characters | yes |  | The JSON document to change |
| `patch` or `patch_file` | text, 2 to 1073741824 characters | yes |  | The JSON Patch: an array of operations |
| `indent` | integer, 0 to 8 | no | `2` | Spaces per JSON level; 0 writes one line |
| `output` | output path | no |  | Write the result to this file instead of printing it |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `json-patch-apply`.

## json-patch-diff

Create the JSON Patch (RFC 6902) that turns one JSON document into another

Diff two documents:

```bash
kimoyo json-patch-diff '{"name":"Ada","tags":["math","code"],"old":true}' --target '{"name":"Ada L.","tags":["math"],"new":1}' --indent 0
```

Identical documents:

```bash
kimoyo json-patch-diff '{"a":[1,2]}' --target '{ "a" : [1, 2] }'
```

Over MCP (`run_tool`):

```json
{
  "name": "json-patch-diff",
  "arguments": {
    "text": "{\"name\":\"Ada\",\"tags\":[\"math\",\"code\"],\"old\":true}",
    "target": "{\"name\":\"Ada L.\",\"tags\":[\"math\"],\"new\":1}",
    "indent": 0
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 1073741824 characters | yes |  | The original JSON |
| `target` or `target_file` | text, 1 to 1073741824 characters | yes |  | The changed JSON |
| `indent` | integer, 0 to 8 | no | `2` | Spaces per JSON level; 0 writes one line |
| `output` | output path | no |  | Write the result to this file instead of printing it |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `json-patch-create`, `json-patch-generate`.

## json-path

Query JSON with a JSONPath expression (RFC 9535), like $.store.book\[?@.price \< 10\].title

Filter with a condition:

```bash
kimoyo json-path --query '$.users[?@.active == true].name' --text-file data.json
```

Every id with its path:

```bash
kimoyo json-path --query '$..id' --paths --text-file data.json
```

Over MCP (`run_tool`):

```json
{
  "name": "json-path",
  "arguments": {
    "text_file": "data.json",
    "query": "$.users[?@.active == true].name"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 1073741824 characters | yes |  | The JSON document |
| `query` | text, 1 to 2000 characters | yes |  | JSONPath expression starting with $ |
| `paths` | boolean | no | `false` | Return the normalized path of every match with its value |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `jsonpath`, `json-query`.

## json-schema

Generate a JSON Schema (draft 2020-12) from one or more JSON samples

Schema with formats and a title:

```bash
kimoyo json-schema '{"id":1,"email":"a@b.co","tags":["x"]}' --title User
```

Each array item is a sample:

```bash
kimoyo json-schema '[{"id":1,"name":"a"},{"id":2}]' --each
```

Schema of a file into a file:

```bash
kimoyo json-schema -o out/schema.json --text-file data.json
```

Over MCP (`run_tool`):

```json
{
  "name": "json-schema",
  "arguments": {
    "text": "{\"id\":1,\"email\":\"a@b.co\",\"tags\":[\"x\"]}",
    "title": "User"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 1073741824 characters | yes |  | A JSON sample; JSON Lines or several concatenated documents count as separate samples |
| `each` | boolean | no | `false` | Treat the items of a top-level array as separate samples |
| `title` | text, 1 to 200 characters | no |  | Schema title |
| `no_formats` | boolean | no | `false` | Do not detect string formats like date-time, email, uri and uuid |
| `output` | output path | no |  | Write the result to this file instead of printing it |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `json-schema-generator`.

## json-to-cbor

Encode JSON as a CBOR (RFC 8949) file, reporting the size saved

Encode a JSON file:

```bash
kimoyo json-to-cbor -o out/data.cbor --text-file data.json
```

Encode inline JSON:

```bash
kimoyo json-to-cbor '{"a":[1,2,3]}' -o out/tiny.cbor
```

Over MCP (`run_tool`):

```json
{
  "name": "json-to-cbor",
  "arguments": {
    "text_file": "data.json",
    "output": "out/data.cbor"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 1073741824 characters | yes |  | The JSON document |
| `output` | output path | no |  | The .cbor file to write |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `cbor-encode`.

## json-to-csv

Convert a JSON array of objects (or JSON Lines) to CSV, flattening nested objects into dotted columns

Nested objects become dotted columns:

```bash
kimoyo json-to-csv '[{"id":1,"user":{"name":"Ada"}},{"id":2,"user":{"name":"Linus"}}]'
```

JSON Lines to TSV:

```bash
kimoyo json-to-csv $'{"a":1,"b":"x"}\n{"a":2,"c":true}' --delimiter tab
```

Write a CSV file:

```bash
kimoyo json-to-csv -o out/data.csv --text-file data.json
```

Over MCP (`run_tool`):

```json
{
  "name": "json-to-csv",
  "arguments": {
    "text": "[{\"id\":1,\"user\":{\"name\":\"Ada\"}},{\"id\":2,\"user\":{\"name\":\"Linus\"}}]"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 1073741824 characters | yes |  | JSON array of objects, a single object, or JSON Lines |
| `delimiter` | one of: comma, tab, semicolon, pipe | no | `comma` | Field separator to write |
| `no_flatten` | boolean | no | `false` | Keep nested objects as JSON text instead of dotted columns |
| `output` | output path | no |  | Write the result to this file instead of printing it |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `json-to-tsv`.

## json-to-msgpack

Encode JSON as a MessagePack file, reporting the size saved

Encode a JSON file:

```bash
kimoyo json-to-msgpack -o out/data.msgpack --text-file data.json
```

Encode inline JSON:

```bash
kimoyo json-to-msgpack '{"compact":true,"schema":0}' -o out/tiny.msgpack
```

Over MCP (`run_tool`):

```json
{
  "name": "json-to-msgpack",
  "arguments": {
    "text_file": "data.json",
    "output": "out/data.msgpack"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 1073741824 characters | yes |  | The JSON document |
| `output` | output path | no |  | The .msgpack file to write |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `msgpack-encode`.

## json-to-plist

Encode JSON as an Apple property list, in XML or binary form

JSON file to binary plist:

```bash
kimoyo json-to-plist --format binary -o out/data.plist --text-file data.json
```

JSON to XML plist:

```bash
kimoyo json-to-plist '{"name":"Kimoyo","count":3}'
```

Over MCP (`run_tool`):

```json
{
  "name": "json-to-plist",
  "arguments": {
    "text_file": "data.json",
    "format": "binary",
    "output": "out/data.plist"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 1073741824 characters | yes |  | The JSON document |
| `format` | one of: xml, binary | no | `xml` | xml writes the text form, binary the compact form macOS uses for preferences |
| `output` | output path | no |  | Write the result to this file instead of printing it |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `plist-encode`.

## json-tree

Show JSON as an indented tree with the type and size of every node

Top two levels of a file:

```bash
kimoyo json-tree --max-depth 2 --text-file data.json
```

Types of mixed values:

```bash
kimoyo json-tree '[1,"two",null,{"k":true}]'
```

Over MCP (`run_tool`):

```json
{
  "name": "json-tree",
  "arguments": {
    "text_file": "data.json",
    "max_depth": 2
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 1073741824 characters | yes |  | The JSON document |
| `max_depth` | integer, 1 to 128 | no | `32` | Deepest level to show |
| `max_items` | integer, 1 to 100000 | no | `100` | Children to show per object or array before summarizing |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `json-viewer`.

## json-unflatten

Rebuild nested JSON from an object of path keys like a.b\[0\].c

Rebuild nested objects and arrays:

```bash
kimoyo json-unflatten '{"user.name":"Ada","user.tags[0]":"math"}'
```

Slash-separated keys into a file:

```bash
kimoyo json-unflatten '{"a/b":1,"a/c":2}' --separator / -o out/nested.json
```

Over MCP (`run_tool`):

```json
{
  "name": "json-unflatten",
  "arguments": {
    "text": "{\"user.name\":\"Ada\",\"user.tags[0]\":\"math\"}"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 1073741824 characters | yes |  | The JSON document |
| `separator` | text, 1 to 5 characters | no | `.` | Text between path segments |
| `output` | output path | no |  | Write the result to this file instead of printing it |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

## json-validate

Check JSON and report the line and column of the first error with a readable message

Validate a file:

```bash
kimoyo json-validate --text-file data.json
```

Locate a trailing comma:

```bash
kimoyo json-validate '{"a": 1,}'
```

Over MCP (`run_tool`):

```json
{
  "name": "json-validate",
  "arguments": {
    "text_file": "data.json"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 1073741824 characters | yes |  | The JSON document |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `json-validator`, `json-lint`.

## markdown-table-to-csv

Convert a GitHub-flavored Markdown table to CSV, TSV or JSON, with inline formatting stripped

Table to CSV:

```bash
kimoyo markdown-table-to-csv $'| Tool | Speed |\n| :--- | ---: |\n| **kimoyo** | `fast` |\n| a \\| b | 2 |\n'
```

Table from a file as JSON:

```bash
kimoyo markdown-table-to-csv --to json --text-file notes.md
```

Over MCP (`run_tool`):

```json
{
  "name": "markdown-table-to-csv",
  "arguments": {
    "text": "| Tool | Speed |\n| :--- | ---: |\n| **kimoyo** | `fast` |\n| a \\| b | 2 |\n"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 1073741824 characters | yes |  | Markdown containing one or more pipe tables |
| `table` | integer, 1 to 100000 | no | `1` | Which table to convert, counting from 1 in document order |
| `to` | one of: csv, tsv, json | no | `csv` | Output format |
| `list` | boolean | no | `false` | Only list the tables found, with their size and header |
| `output` | output path | no |  | Write the result to this file instead of printing it |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `markdown-table-to-json`, `md-table-to-csv`.

## mock-data

Generate realistic fake records (users, orders, products, companies...) or rows from a field:type schema, as JSON, CSV, SQL or TypeScript; seedable

Seeded products as CSV:

```bash
kimoyo mock-data --dataset products --count 2 --format csv --seed 42
```

Custom schema as JSON Lines:

```bash
kimoyo mock-data --schema 'id:id, plan:enum(free|pro), age:int(18..20)' --count 3 --format ndjson --seed 7
```

Orders as a MySQL script:

```bash
kimoyo mock-data --dataset orders --count 20 --format sql --seed 1 --dialect mysql -o out/orders.sql
```

Over MCP (`run_tool`):

```json
{
  "name": "mock-data",
  "arguments": {
    "dataset": "products",
    "count": 2,
    "seed": 42,
    "format": "csv"
  }
}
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
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `mock-data-generator`, `fake-data`, `mock-json`, `mock-csv`, `mock-sql`.

## msgpack-to-json

Decode a MessagePack file (or a stream of values) to JSON, with binary, extension and timestamp values

Decode to JSON:

```bash
kimoyo msgpack-to-json data.msgpack --indent 0
```

Over MCP (`run_tool`):

```json
{
  "name": "msgpack-to-json",
  "arguments": {
    "input": "data.msgpack",
    "indent": 0
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | The MessagePack file |
| `bytes` | one of: base64, hex, array | no | `base64` | How to show binary strings in JSON |
| `indent` | integer, 0 to 8 | no | `2` | Spaces per JSON level; 0 writes one line |
| `output` | output path | no |  | Write the result to this file instead of printing it |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `msgpack-decode`.

## ndjson-json

Convert NDJSON / JSON Lines to a JSON array, or a JSON array to one record per line

JSON Lines to an array:

```bash
kimoyo ndjson-json $'{"id":1,"name":"Ada"}\n{"id":2,"name":"Zoë"}\n' --indent 0
```

Array to JSON Lines:

```bash
kimoyo ndjson-json '[{"id":1},{"id":2},[3]]' --to ndjson
```

Write a .ndjson file:

```bash
kimoyo ndjson-json --to ndjson -o out/users.ndjson --text-file data.json
```

Over MCP (`run_tool`):

```json
{
  "name": "ndjson-json",
  "arguments": {
    "text": "{\"id\":1,\"name\":\"Ada\"}\n{\"id\":2,\"name\":\"Zoë\"}\n",
    "indent": 0
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 1073741824 characters | yes |  | JSON Lines, or a JSON array |
| `to` | one of: auto, json, ndjson | no | `auto` | Target format; auto turns a JSON array into JSON Lines and anything else into a JSON array |
| `indent` | integer, 0 to 8 | no | `2` | Spaces per JSON level; 0 writes one line |
| `output` | output path | no |  | Write the result to this file instead of printing it |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `ndjson-to-json`, `jsonl-to-json`, `json-to-ndjson`, `json-to-jsonl`, `json-lines`.

## percentile

Percentiles of a list of numbers, and the percentile rank of a value

Chosen percentiles and a rank:

```bash
kimoyo percentile '1 2 3 4 5 6 7 8 9 10' --p 50 90 --rank 7
```

Nearest rank on a CSV column:

```bash
kimoyo percentile --p 50 --method nearest --column score --text-file data.csv
```

Over MCP (`run_tool`):

```json
{
  "name": "percentile",
  "arguments": {
    "text": "1 2 3 4 5 6 7 8 9 10",
    "p": [
      "50",
      "90"
    ],
    "rank": 7
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 1073741824 characters | yes |  | Numbers separated by spaces, commas, semicolons or new lines; or CSV data when `column` is given |
| `p` | list of 0 to 100 strings | no | `[]` | Percentiles to compute, 0 to 100; defaults to 10, 25, 50, 75, 90, 95, 99 |
| `method` | one of: linear, exclusive, nearest | no | `linear` | linear interpolates like Excel PERCENTILE.INC and NumPy; exclusive is PERCENTILE.EXC; nearest is the nearest-rank method |
| `rank` | number, -1000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000 to 1000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000 | no |  | Also report the percentile rank of this value |
| `column` | text, 1 to 200 characters | no |  | Read the numbers from this CSV column (name or #1, #2...) |
| `delimiter` | one of: auto, comma, tab, semicolon, pipe | no | `auto` | Field separator of the input; auto detects comma, tab, semicolon or pipe |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `percentile-calculator`.

## plist-to-json

Decode an Apple property list (binary, XML or old-style text, such as .plist, .webloc and .strings files) to JSON, with dates as RFC 3339 text

Decode a binary plist:

```bash
kimoyo plist-to-json data.plist --indent 0
```

Over MCP (`run_tool`):

```json
{
  "name": "plist-to-json",
  "arguments": {
    "input": "data.plist",
    "indent": 0
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | The property list file |
| `bytes` | one of: base64, hex, array | no | `base64` | How to show binary strings in JSON |
| `indent` | integer, 0 to 8 | no | `2` | Spaces per JSON level; 0 writes one line |
| `output` | output path | no |  | Write the result to this file instead of printing it |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `plist-decode`, `webloc-to-json`.

## properties-json

Convert Java .properties files to JSON or JSON to .properties, with escapes, \uXXXX and line continuations

Parse .properties:

```bash
kimoyo properties-json $'# app\ndb.host = localhost\ndb.port: 5432\ngreeting = Gr\\u00fc\\u00dfe \\\n    aus Z\\u00fcrich\n' --nest --typed --indent 0
```

JSON to .properties:

```bash
kimoyo properties-json '{"app":{"name":"Zoë'\''s app","tags":["a","b"]},"path":"C:\\temp"}' --ascii
```

Over MCP (`run_tool`):

```json
{
  "name": "properties-json",
  "arguments": {
    "text": "# app\ndb.host = localhost\ndb.port: 5432\ngreeting = Gr\\u00fc\\u00dfe \\\n    aus Z\\u00fcrich\n",
    "nest": true,
    "typed": true,
    "indent": 0
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 1073741824 characters | yes |  | .properties content or JSON |
| `to` | one of: auto, json, properties | no | `auto` | Target format; auto turns a JSON object into .properties and anything else into JSON |
| `nest` | boolean | no | `false` | Turn dotted keys like db.host into nested objects |
| `ascii` | boolean | no | `false` | Escape non-ASCII characters as \uXXXX when writing, for ISO-8859-1 readers |
| `typed` | boolean | no | `false` | Turn unquoted numbers and true/false into JSON numbers and booleans |
| `indent` | integer, 0 to 8 | no | `2` | Spaces per JSON level; 0 writes one line |
| `output` | output path | no |  | Write the result to this file instead of printing it |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `properties-to-json`, `json-to-properties`.

## random-name

Generate random person names, seedable, in several locales

Seeded full names:

```bash
kimoyo random-name --count 3 --seed 1
```

German first names:

```bash
kimoyo random-name --count 2 --part first --locale de --seed 1
```

Over MCP (`run_tool`):

```json
{
  "name": "random-name",
  "arguments": {
    "count": 3,
    "seed": 1
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `count` | integer, 1 to 10000 | no | `10` | How many names |
| `part` | one of: full, first, last | no | `full` | Which part of the name |
| `locale` | one of: en, fr, de, it, pt-br, ja, zh | no | `en` | Name locale |
| `seed` | integer, 0 to 9007199254740991 | no |  | Seed for repeatable output; random when omitted |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `random-name-generator`.

## sql-insert

Generate SQL INSERT statements (and optionally CREATE TABLE) from CSV or JSON for PostgreSQL, MySQL, SQLite or SQL Server

CSV file with CREATE TABLE:

```bash
kimoyo sql-insert --table people --batch 2 --create --text-file data.csv
```

JSON for SQLite:

```bash
kimoyo sql-insert '[{"id":1,"ok":true}]' --table t --dialect sqlite
```

MySQL script file:

```bash
kimoyo sql-insert --from json --table exports --dialect mysql -o out/insert.sql --text-file data.json
```

Over MCP (`run_tool`):

```json
{
  "name": "sql-insert",
  "arguments": {
    "text_file": "data.csv",
    "table": "people",
    "create": true,
    "batch": 2
  }
}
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
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `sql-insert-generator`, `csv-to-sql`, `json-to-sql`.

## sql-insert-to-csv

Turn SQL INSERT statements (MySQL, PostgreSQL, SQLite dumps) back into CSV, TSV or typed JSON rows

Inserts to CSV:

```bash
kimoyo sql-insert-to-csv 'INSERT INTO users (id, name, email) VALUES (1, '\''Ada'\'', '\''ada@example.com'\''), (2, '\''O'\'''\''Brien'\'', NULL);'
```

Typed JSON from a MySQL dump:

```bash
kimoyo sql-insert-to-csv 'INSERT INTO `orders` VALUES (7,'\''Zoë'\'',19.99,TRUE,NOW());' --to json
```

Pick one table:

```bash
kimoyo sql-insert-to-csv $'INSERT INTO a (x) VALUES (1);\nINSERT INTO b (y) VALUES (\'two\');' --table b
```

Over MCP (`run_tool`):

```json
{
  "name": "sql-insert-to-csv",
  "arguments": {
    "text": "INSERT INTO users (id, name, email) VALUES (1, 'Ada', 'ada@example.com'), (2, 'O''Brien', NULL);"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 1073741824 characters | yes |  | SQL containing INSERT INTO ... VALUES statements |
| `table` | text, 1 to 200 characters | no |  | Table to extract when the SQL inserts into several |
| `backslash` | one of: auto, escape, literal | no | `auto` | Whether backslashes escape characters inside strings; auto treats them as escapes when the dump uses MySQL backticks |
| `to` | one of: csv, tsv, json | no | `csv` | Output format |
| `list` | boolean | no | `false` | Only list the tables found, with their size and header |
| `output` | output path | no |  | Write the result to this file instead of printing it |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `sql-to-csv`, `sql-insert-to-json`.

## statistics

Descriptive statistics: count, sum, mean, median, mode, range, variance, standard deviation, quartiles, IQR and outliers

Numbers separated by spaces:

```bash
kimoyo statistics '4 8 15 16 23 42'
```

One CSV column:

```bash
kimoyo statistics --column age --text-file data.csv
```

Over MCP (`run_tool`):

```json
{
  "name": "statistics",
  "arguments": {
    "text": "4 8 15 16 23 42"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 1073741824 characters | yes |  | Numbers separated by spaces, commas, semicolons or new lines; or CSV data when `column` is given |
| `column` | text, 1 to 200 characters | no |  | Read the numbers from this CSV column (name or #1, #2...) |
| `delimiter` | one of: auto, comma, tab, semicolon, pipe | no | `auto` | Field separator of the input; auto detects comma, tab, semicolon or pipe |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `standard-deviation`, `standard-deviation-calculator`, `statistics-calculator`, `descriptive-statistics`.

## toml-json

Convert TOML to JSON or JSON to TOML

TOML file to JSON:

```bash
kimoyo toml-json --indent 0 --text-file config.toml
```

JSON to TOML:

```bash
kimoyo toml-json '{"server":{"port":8080,"hosts":["a","b"]}}'
```

Over MCP (`run_tool`):

```json
{
  "name": "toml-json",
  "arguments": {
    "text_file": "config.toml",
    "indent": 0
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 1073741824 characters | yes |  | TOML or JSON |
| `to` | one of: auto, json, toml | no | `auto` | Target format; auto turns JSON into TOML and anything else into JSON |
| `indent` | integer, 0 to 8 | no | `2` | Spaces per JSON level; 0 writes one line |
| `output` | output path | no |  | Write the result to this file instead of printing it |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `toml-to-json`, `json-to-toml`.

## xlsx-to-csv

Convert Excel and OpenDocument spreadsheets (.xlsx, .xlsm, .xlsb, .xls, .ods) to CSV, TSV or JSON, one file per sheet

Every sheet to CSV:

```bash
kimoyo xlsx-to-csv book.xlsx -o out
```

List the sheets:

```bash
kimoyo xlsx-to-csv book.xlsx --list-sheets
```

One sheet as JSON:

```bash
kimoyo xlsx-to-csv book.xlsx --sheet 1 --to json -o out/prices.json
```

Over MCP (`run_tool`):

```json
{
  "name": "xlsx-to-csv",
  "arguments": {
    "input": "book.xlsx",
    "output": "out"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | The spreadsheet |
| `sheet` | text, 1 to 200 characters | no |  | Sheet name or 1-based number; all sheets when omitted |
| `to` | one of: csv, tsv, json | no | `csv` | Output format |
| `list_sheets` | boolean | no | `false` | Only list the sheets and their sizes |
| `output` | output path | no |  | Output file for one sheet, or a folder for several |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `excel-to-csv`, `ods-to-csv`, `xlsx-to-json`, `excel-to-json`.

## xml-format

Pretty-print or minify XML, keeping comments, CDATA and mixed content intact

Pretty-print a feed:

```bash
kimoyo xml-format --text-file feed.xml
```

Minify and drop comments:

```bash
kimoyo xml-format '<a> <b>1</b> <!-- c --> </a>' --indent 0 --strip-comments
```

Over MCP (`run_tool`):

```json
{
  "name": "xml-format",
  "arguments": {
    "text_file": "feed.xml"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 1073741824 characters | yes |  | The XML document |
| `indent` | integer, 0 to 8 | no | `2` | Spaces per level; 0 minifies |
| `tabs` | boolean | no | `false` | Indent with tabs instead of spaces |
| `strip_comments` | boolean | no | `false` | Drop comments |
| `output` | output path | no |  | Write the result to this file instead of printing it |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `xml-formatter`, `xml-beautifier`, `xml-minifier`.

## xml-to-json

Convert XML to JSON with attributes, text and repeated elements as arrays

Repeated elements become arrays:

```bash
kimoyo xml-to-json --indent 0 --text-file feed.xml
```

Typed values:

```bash
kimoyo xml-to-json '<p n="2">7</p>' --typed --indent 0
```

Plain attribute keys and a custom text key:

```bash
kimoyo xml-to-json '<item sku="A1">Pen</item>' --attr-prefix '' --text-key value --indent 0
```

Over MCP (`run_tool`):

```json
{
  "name": "xml-to-json",
  "arguments": {
    "text_file": "feed.xml",
    "indent": 0
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 1073741824 characters | yes |  | The XML document |
| `attr_prefix` | text, 0 to 5 characters | no | `@` | Prefix for attribute keys |
| `text_key` | text, 1 to 20 characters | no | `#text` | Key for element text next to attributes or children |
| `typed` | boolean | no | `false` | Turn numeric and true/false text into JSON numbers and booleans |
| `indent` | integer, 0 to 8 | no | `2` | Spaces per JSON level; 0 writes one line |
| `output` | output path | no |  | Write the result to this file instead of printing it |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `xml-json-converter`.

## xml-validate

Check that XML is well-formed and report the line and column of the first error

Check a file:

```bash
kimoyo xml-validate --text-file feed.xml
```

Find a mismatched tag:

```bash
kimoyo xml-validate '<a><b></a>'
```

Over MCP (`run_tool`):

```json
{
  "name": "xml-validate",
  "arguments": {
    "text_file": "feed.xml"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 1073741824 characters | yes |  | The XML document |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `xml-validator`.

## yaml-format

Validate and normalize YAML, reporting the line and column of syntax errors

Sort keys:

```bash
kimoyo yaml-format $'b: 1\na: [1, 2]' --sort-keys
```

Normalize a file:

```bash
kimoyo yaml-format -o out/clean.yaml --text-file config.yaml
```

Over MCP (`run_tool`):

```json
{
  "name": "yaml-format",
  "arguments": {
    "text": "b: 1\na: [1, 2]",
    "sort_keys": true
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 1073741824 characters | yes |  | The YAML document |
| `sort_keys` | boolean | no | `false` | Sort mapping keys alphabetically at every level |
| `output` | output path | no |  | Write the result to this file instead of printing it |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `yaml-formatter`, `yaml-validator`.

## yaml-json

Convert YAML to JSON or JSON to YAML, with multi-document YAML and merge keys

YAML file to one-line JSON:

```bash
kimoyo yaml-json --indent 0 --text-file config.yaml
```

JSON file to YAML:

```bash
kimoyo yaml-json --to yaml --text-file data.json
```

Resolve anchors and merge keys:

```bash
kimoyo yaml-json $'base: &b\n  port: 80\nweb:\n  <<: *b\n  host: a' --indent 0
```

Over MCP (`run_tool`):

```json
{
  "name": "yaml-json",
  "arguments": {
    "text_file": "config.yaml",
    "indent": 0
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 1073741824 characters | yes |  | YAML or JSON |
| `to` | one of: auto, json, yaml | no | `auto` | Target format; auto turns JSON into YAML and anything else into JSON |
| `indent` | integer, 0 to 8 | no | `2` | Spaces per JSON level; 0 writes one line |
| `output` | output path | no |  | Write the result to this file instead of printing it |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `yaml-to-json`, `json-to-yaml`, `yaml-json-converter`.
