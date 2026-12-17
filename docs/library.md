# Rust library

The `kimoyo` crate is also a library. A Rust program can call any Kimoyo tool in-process, with no binary on `PATH` and no child process, and get its result back as JSON. Typed functions cover the image, video and audio work an embedding app needs most.

```toml
[dependencies]
kimoyo = "0.7"
```

The library and the CLI are the same code, so a tool behaves the same way from Rust as from the command line, and the crate builds with the same Rust version (1.100.1 or later).

## Any tool: `kimoyo::run`

`run` takes a tool name and the arguments you would type after it on the command line, and returns the tool's JSON result, the same value `kimoyo <tool> --json` prints. It never reads standard input, so pass text and files as arguments.

```rust
use std::ffi::OsString;

let slug = kimoyo::run("kebab-case", &[OsString::from("Hello World")])?;
assert_eq!(slug["result"], "hello-world");
let video = kimoyo::run("video-info", &[OsString::from("clip.mp4")])?;
println!("{}", video["video_codec"]);
```

An unknown tool or an invalid argument returns an error with the same message the CLI shows. Every tool and its arguments are in the [tool reference](tools/README.md).

## Typed functions

| Function | What it does | Returns |
| --- | --- | --- |
| `image_info(path)` | Size, format, alpha, animation and GPS EXIF of an image | `ImageInfo` |
| `video_info(path)` | Size, duration, frame rate, codecs, container and bitrate of a video | `VideoInfo` |
| `audio_info(path)` | Codec, container, channels, sample rate, duration and bitrate of an audio file | `AudioInfo` |
| `optimize_image_lossless(input, output)` | Shrink an image without changing a pixel: recompress a PNG losslessly, or drop the metadata of other formats | `Written` |
| `convert_image(input, output, target, quality)` | Convert to WebP or AVIF (`ImageTarget`) at an optional quality | `Written` |
| `compress_image_to_size(input, output, &budget)` | Find the highest quality that fits a byte budget, optionally resizing and changing format (`SizeBudget`, `BudgetFormat`) | `Compressed` |
| `strip_image_metadata(input, output)` | Remove EXIF (including GPS), XMP, IPTC and comments without re-encoding, keeping orientation and the color profile | `Written` |
| `transcode_video(input, output, &options)` | Re-encode to H.264 or AV1 with optional caps on resolution, bitrate and frame rate, or without audio (`Transcode`, `VideoCodec`, `MaxResolution`) | `Written` |

`Written` carries the output path, the sizes before and after, and the tool's full JSON result. Errors are `kimoyo::Error` (an `anyhow::Error`), and `kimoyo::Result` is the matching result type.

Every function is safe to call from many threads at once.

## A runnable example

[`examples/library.rs`](https://github.com/getEdith/kimoyo/blob/main/examples/library.rs) inspects an image, converts it to WebP, compresses it to fit 50 KB and runs one tool through `run`:

```bash
cargo run --release --example library -- photo.jpg
```

```rust
use kimoyo::{BudgetFormat, ImageTarget, SizeBudget};

let info = kimoyo::image_info("photo.jpg")?;
println!("{}x{} {}", info.width, info.height, info.format);

kimoyo::convert_image("photo.jpg", "photo.webp", ImageTarget::Webp, Some(80))?;

let budget = SizeBudget {
    max_bytes: 50_000,
    min_quality: 40,
    max_width: Some(1200),
    max_height: None,
    format: BudgetFormat::Jpeg,
};
let compressed = kimoyo::compress_image_to_size("photo.jpg", "small.jpg", &budget)?;
println!("{} bytes, fits: {}", compressed.bytes, compressed.fits);
```

## Versions

The library follows [semantic versioning](https://semver.org) from 0.7.0. A release that changes the public API in a way that breaks callers raises the minor version (0.7 to 0.8) while Kimoyo is below 1.0; patch releases add tools and fix bugs without breaking the API. Tools reached through `run` can gain arguments and JSON fields in any release.
