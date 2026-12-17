use std::env;
use std::ffi::OsString;
use std::path::PathBuf;

use kimoyo::{BudgetFormat, ImageTarget, SizeBudget};

fn main() -> kimoyo::Result<()> {
    let input = env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .ok_or_else(|| kimoyo::Error::msg("usage: cargo run --example library -- <image>"))?;

    let info = kimoyo::image_info(&input)?;
    println!(
        "{}: {}x{} {}, {} bytes",
        input.display(),
        info.width,
        info.height,
        info.format,
        info.bytes
    );

    let webp = input.with_extension("library.webp");
    let converted = kimoyo::convert_image(&input, &webp, ImageTarget::Webp, Some(80))?;
    println!(
        "{}: {} -> {} bytes",
        converted.output.display(),
        converted.bytes_before,
        converted.bytes_after
    );

    let budget = SizeBudget {
        max_bytes: 50_000,
        min_quality: 40,
        max_width: Some(1200),
        max_height: None,
        format: BudgetFormat::Jpeg,
    };
    let small = input.with_extension("library.jpg");
    let compressed = kimoyo::compress_image_to_size(&input, &small, &budget)?;
    println!(
        "{}: {} bytes at quality {:?}, fits: {}",
        compressed.output.display(),
        compressed.bytes,
        compressed.quality,
        compressed.fits
    );

    let slug = kimoyo::run("kebab-case", &[OsString::from("Hello World")])?;
    println!("kebab-case: {slug}");
    Ok(())
}
