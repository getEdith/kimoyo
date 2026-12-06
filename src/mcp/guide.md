# Using Kimoyo from an agent

Kimoyo is a local toolbox: images, PDFs, audio and video, CSV and JSON, text, encoding, hashing, keys, colors, QR codes, archives and calculators. Every tool runs on this machine.

## Finding and running tools

1. `search_tools` with plain words, for example `resize photo`, `merge pdf`, `extract audio from video` or `csv to json`. Results are ranked; aliases are listed as hints. When nothing matches, the closest names come back and words no tool mentions are named, which usually means the format or feature is not supported.
2. `describe_tool` returns the strict JSON schema plus runnable examples. Copy an example and change it.
3. `run_tool` with `name` and `arguments`.

## Paths

- Relative paths start at the folder named in the server instructions (the client's first root when it shares roots, otherwise the folder the server started in). Absolute paths, `~/...` and `file://` URIs also work.
- A file-list argument such as `input` takes one path, a list of paths, a folder (its files) or a glob such as `photos/*.jpg` or `shots/**/*.png`.

## Outputs

- Tools that write files take `output`. Leave it out to write next to the input with a suffix; existing files are never replaced.
- An existing `output` file is only replaced with `overwrite: true`, which is also the only way to write over the input.
- When one file is written, a name without an extension gets the right one. When several are written, `output` must be a folder.
- Tools that only return text or data also take `output`; a `.json` name saves the structured result.
- Results larger than about 24 KB are saved to a file in the system temp folder and summarized, with the path in `full_result`.
- The first image, SVG or PDF a tool writes comes back as an image preview. Pass `preview: true` to a read-only tool such as `image-metadata` to see its input, or `preview: false` to skip previews.

## Errors

- `Invalid arguments`: fix the call. The message names the argument and what it accepts.
- `Unsupported input`: the file cannot be handled (format, codec, corrupt or truncated). Retrying with other arguments will not help.
- `Failed`: the operation itself failed, for example a network error or nothing to act on.
- `Cancelled`: the client cancelled the call.

Long jobs report progress when the client sends a progress token, and stop when the call is cancelled.
