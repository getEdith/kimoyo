use std::fmt::Write as _;
use std::path::Path;

use anyhow::{Context, Result};
use barcoders::sym::code39::Code39;
use barcoders::sym::code128::Code128;
use barcoders::sym::ean8::EAN8;
use barcoders::sym::ean13::EAN13;
use image::imageops::FilterType;
use qrcode::{Color, EcLevel, QrCode};
use serde_json::{Value, json};

use super::render::{self, Face, GRAPHIC, Metrics, Rgba, esc, invalid, num};
use crate::output::{self, Output};
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, choice, files, flag, int, out, short, text};
use crate::{aliases, examples, params};

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "qr-generator",
            Category::Utilities,
            "Make a QR code for text, a URL, Wi-Fi, a vCard contact, email, SMS or a phone number, as PNG, SVG, JPG or WebP",
            params![
                text("text", "Text or URL to encode (for kind text or url)").len(1, 2_900).optional().pos(),
                choice("kind", "What the code holds", &["text", "url", "wifi", "vcard", "email", "sms", "phone"]).default("text"),
                short("ssid", "Wi-Fi network name").len(1, 32).optional(),
                short("password", "Wi-Fi password").len(1, 63).optional(),
                choice("security", "Wi-Fi security", &["wpa", "wep", "none"]).default("wpa"),
                flag("hidden", "The Wi-Fi network is hidden"),
                short("name", "Contact full name (vCard)").len(1, 100).optional(),
                short("org", "Company (vCard)").len(1, 100).optional(),
                short("job_title", "Job title (vCard)").len(1, 100).optional(),
                short("phone", "Phone number (vCard, SMS, phone)").len(3, 32).optional(),
                short("email", "Email address (vCard, email)").len(3, 254).optional(),
                short("website", "Website (vCard)").len(3, 300).optional(),
                short("address", "Street address (vCard)").len(1, 300).optional(),
                short("subject", "Email subject").len(1, 200).optional(),
                short("message", "Email body or SMS text").len(1, 1_000).optional(),
                choice("format", "Image format (defaults to the output extension, else png)", GRAPHIC).optional(),
                int("size", "Image width and height in pixels", 64, 4_096).default("512"),
                int("margin", "Quiet zone around the code, in modules", 0, 20).default("4"),
                choice("ecc", "Error correction level", &["low", "medium", "quartile", "high"]).default("medium"),
                short("fg", "Module color").len(1, 40).default("#000000"),
                short("bg", "Background color (transparent allowed)").len(1, 40).default("#ffffff"),
                out("Output image file"),
            ],
            qr_generator,
        )
        .examples(examples![
            example("Link to a website", r##"{"text":"https://kimoyo.pulkit.page","kind":"url","output":"{out}/site.png"}"##).expect("payload: https://kimoyo.pulkit.page"),
            example("Join a Wi-Fi network, as SVG", r##"{"kind":"wifi","ssid":"Home Net","password":"correct-horse","output":"{out}/wifi.svg"}"##).expect("WIFI:S:Home Net;T:WPA;P:correct-horse;;"),
            example("Contact card with high error correction", r##"{"kind":"vcard","name":"Ada Lovelace","email":"ada@example.com","phone":"+44 20 7946 0000","ecc":"high","size":600,"fg":"#1e1b4b","output":"{out}/contact.png"}"##).expect("BEGIN:VCARD"),
        ])
        .writes()
        .aliases(aliases![
            alias("qr-code", "Make a QR code"),
            alias("wifi-qr", "QR code that joins a Wi-Fi network").preset(&[("kind", "wifi")]),
            alias("vcard-qr", "QR code that saves a contact card").preset(&[("kind", "vcard")]),
            alias("url-qr", "QR code that opens a link").preset(&[("kind", "url")]),
        ]),
        Tool::new(
            "qr-scanner",
            Category::Utilities,
            "Read QR codes from images",
            params![files("input", "Images that contain QR codes").len(1, 100).pos()],
            qr_scanner,
        )
        .examples(examples![
            example("Read a QR code", r##"{"input":["{qr}"]}"##).expect("https://kimoyo.pulkit.page"),
        ])
        .aliases(aliases![
            alias("qr-reader", "Decode QR codes in images"),
            alias("qr-decoder", "Decode QR codes in images"),
        ]),
        Tool::new(
            "barcode-generator",
            Category::Business,
            "Make Code 128, EAN-13, UPC-A, EAN-8 or Code 39 barcodes with check digits, as PNG, SVG, JPG or WebP",
            params![
                short("data", "Value to encode; EAN and UPC check digits are added or verified").len(1, 80).pos(),
                choice("symbology", "Barcode type", &["code128", "ean13", "upca", "ean8", "code39"]).default("code128"),
                flag("checksum", "Add the optional mod 43 check character to Code 39"),
                int("module", "Width of the thinnest bar in pixels", 1, 20).default("3"),
                int("height", "Bar height in pixels", 10, 2_000).default("150"),
                int("margin", "Quiet zone on each side, in modules", 0, 50).default("10"),
                flag("no_text", "Leave out the human-readable text"),
                choice("format", "Image format (defaults to the output extension, else png)", GRAPHIC).optional(),
                short("fg", "Bar color").len(1, 40).default("#000000"),
                short("bg", "Background color (transparent allowed)").len(1, 40).default("#ffffff"),
                out("Output image file"),
            ],
            barcode_generator,
        )
        .examples(examples![
            example("EAN-13 with its check digit", r##"{"data":"590123412345","symbology":"ean13","output":"{out}/ean.png"}"##).expect("5901234123457"),
            example("Code 128 as SVG", r##"{"data":"KIMOYO-2026","output":"{out}/code128.svg"}"##).expect("symbology: code128"),
            example("UPC-A without text", r##"{"data":"03600029145","symbology":"upca","no_text":true,"module":2,"height":80,"output":"{out}/upc.png"}"##).expect("036000291452"),
        ])
        .writes()
        .aliases(aliases![
            alias("ean-barcode", "Make an EAN-13 barcode with its check digit").preset(&[("symbology", "ean13")]),
            alias("upc-barcode", "Make a UPC-A barcode with its check digit").preset(&[("symbology", "upca")]),
            alias("code128-barcode", "Make a Code 128 barcode").preset(&[("symbology", "code128")]),
        ]),
    ]
}

fn field_escape(value: &str) -> String {
    let mut out = String::new();
    for c in value.chars() {
        if matches!(c, '\\' | ';' | ',' | ':' | '"') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

fn vcard_escape(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace(';', "\\;")
        .replace(',', "\\,")
        .replace('\n', "\\n")
}

fn percent(value: &str) -> String {
    let mut out = String::new();
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(byte as char);
        } else {
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

fn need<'a>(args: &'a Args, key: &str, kind: &str) -> Result<&'a str> {
    args.opt_str(key)
        .ok_or_else(|| invalid(format!("kind `{kind}` needs `{key}`")))
}

pub fn qr_payload(args: &Args) -> Result<String> {
    let kind = args.str("kind")?;
    Ok(match kind {
        "url" => {
            let url = need(args, "text", kind)?.trim();
            if url.contains("://") || url.starts_with("mailto:") {
                url.to_owned()
            } else {
                format!("https://{url}")
            }
        }
        "wifi" => {
            let ssid = need(args, "ssid", kind)?;
            let security = args.str("security")?;
            let mut payload = format!("WIFI:S:{};", field_escape(ssid));
            if security == "none" {
                payload.push_str("T:nopass;");
            } else {
                let password = need(args, "password", kind)?;
                let _ = write!(
                    payload,
                    "T:{};P:{};",
                    security.to_uppercase(),
                    field_escape(password)
                );
            }
            if args.bool("hidden") {
                payload.push_str("H:true;");
            }
            payload.push(';');
            payload
        }
        "vcard" => {
            let name = need(args, "name", kind)?.trim();
            let (first, last) = name.rsplit_once(' ').unwrap_or((name, ""));
            let mut card = format!(
                "BEGIN:VCARD\nVERSION:3.0\nN:{};{};;;\nFN:{}\n",
                vcard_escape(last),
                vcard_escape(first),
                vcard_escape(name)
            );
            for (key, label) in [
                ("org", "ORG"),
                ("job_title", "TITLE"),
                ("phone", "TEL;TYPE=CELL"),
                ("email", "EMAIL"),
                ("website", "URL"),
            ] {
                if let Some(value) = args.opt_str(key) {
                    let _ = writeln!(card, "{label}:{}", vcard_escape(value));
                }
            }
            if let Some(address) = args.opt_str("address") {
                let _ = writeln!(card, "ADR;TYPE=WORK:;;{};;;;", vcard_escape(address));
            }
            if let Some(note) = args.opt_str("message") {
                let _ = writeln!(card, "NOTE:{}", vcard_escape(note));
            }
            card.push_str("END:VCARD");
            card
        }
        "email" => {
            let to = need(args, "email", kind)?;
            let mut query = Vec::new();
            if let Some(subject) = args.opt_str("subject") {
                query.push(format!("subject={}", percent(subject)));
            }
            if let Some(body) = args.opt_str("message") {
                query.push(format!("body={}", percent(body)));
            }
            if query.is_empty() {
                format!("mailto:{to}")
            } else {
                format!("mailto:{to}?{}", query.join("&"))
            }
        }
        "sms" => {
            let phone = need(args, "phone", kind)?;
            format!(
                "SMSTO:{phone}:{}",
                args.opt_str("message").unwrap_or_default()
            )
        }
        "phone" => format!("tel:{}", need(args, "phone", kind)?.replace(' ', "")),
        _ => need(args, "text", kind)?.to_owned(),
    })
}

fn ec_level(name: &str) -> EcLevel {
    match name {
        "low" => EcLevel::L,
        "quartile" => EcLevel::Q,
        "high" => EcLevel::H,
        _ => EcLevel::M,
    }
}

pub struct QrLayout {
    pub svg: String,
    pub modules: usize,
    pub version: String,
}

pub fn qr_svg(
    payload: &str,
    ecc: &str,
    size: u32,
    margin: u32,
    fg: Rgba,
    bg: Rgba,
) -> Result<QrLayout> {
    let code = QrCode::with_error_correction_level(payload.as_bytes(), ec_level(ecc)).map_err(
        |error| {
            invalid(format!(
                "cannot fit {} bytes in a QR code at {ecc} error correction: {error}",
                payload.len()
            ))
        },
    )?;
    let modules = code.width();
    let total = modules as u32 + margin * 2;
    if total > size {
        return Err(invalid(format!(
            "size {size} is too small for a {total}-module code; use at least {total}"
        )));
    }
    let cell = size / total;
    let offset = (size - cell * modules as u32) / 2;
    let colors = code.to_colors();
    let mut path = String::new();
    for y in 0..modules {
        let mut x = 0;
        while x < modules {
            if colors.get(y * modules + x) == Some(&Color::Dark) {
                let start = x;
                while x < modules && colors.get(y * modules + x) == Some(&Color::Dark) {
                    x += 1;
                }
                let _ = write!(
                    path,
                    "M{} {}h{}v{}h-{}z",
                    offset + start as u32 * cell,
                    offset + y as u32 * cell,
                    (x - start) as u32 * cell,
                    cell,
                    (x - start) as u32 * cell
                );
            } else {
                x += 1;
            }
        }
    }
    let mut svg = render::svg_open(size, size);
    if bg.a > 0 {
        let _ = write!(
            svg,
            "<rect width=\"{size}\" height=\"{size}\" fill=\"{}\"/>",
            bg.css()
        );
    }
    let _ = write!(
        svg,
        "<path d=\"{path}\" fill=\"{}\" shape-rendering=\"crispEdges\"/></svg>",
        fg.css()
    );
    let version = match code.version() {
        qrcode::Version::Normal(number) => number.to_string(),
        qrcode::Version::Micro(number) => format!("M{number}"),
    };
    Ok(QrLayout {
        svg,
        modules,
        version,
    })
}

fn qr_generator(args: &Args) -> Result<Output> {
    let payload = qr_payload(args)?;
    let fg = render::color(args, "fg")?;
    let bg = render::color(args, "bg")?;
    let size = args.uint("size")?;
    let ecc = args.str("ecc")?;
    let layout = qr_svg(&payload, ecc, size, args.uint("margin")?, fg, bg)?;
    let format = render::format(args, GRAPHIC, "png");
    let path = output::target(args, None, "qr-code", "", &format);
    let mut verified = Value::Null;
    if format == "svg" {
        output::write(&path, layout.svg.as_bytes())?;
    } else {
        let image = render::render(&layout.svg, size, size)?;
        verified = Value::Bool(scan_rgba(&image).iter().any(|code| code.text == payload));
        output::write(&path, &render::encode(&image, &format, 95)?)?;
    }
    Ok(Output::written(
        &[path],
        json!({
            "kind": args.str("kind")?,
            "payload": payload,
            "version": layout.version,
            "modules": layout.modules,
            "ecc": ecc,
            "size": size,
            "format": format,
            "verified": verified,
        }),
    ))
}

pub struct Found {
    pub text: String,
    pub version: usize,
    pub bounds: Vec<[i32; 2]>,
}

fn scan_gray(width: usize, height: usize, pixel: &dyn Fn(usize, usize) -> u8) -> Vec<Found> {
    let mut prepared = rqrr::PreparedImage::prepare_from_greyscale(width, height, pixel);
    let mut found = Vec::new();
    for grid in prepared.detect_grids() {
        if let Ok((meta, text)) = grid.decode() {
            found.push(Found {
                text,
                version: meta.version.0,
                bounds: grid.bounds.iter().map(|point| [point.x, point.y]).collect(),
            });
        }
    }
    found
}

pub fn scan_rgba(image: &image::RgbaImage) -> Vec<Found> {
    let gray: Vec<u8> = image
        .pixels()
        .map(|pixel| {
            let [r, g, b, a] = pixel.0;
            let luma = (u32::from(r) * 299 + u32::from(g) * 587 + u32::from(b) * 114) / 1000;
            ((luma * u32::from(a) + 255 * (255 - u32::from(a))) / 255) as u8
        })
        .collect();
    let (width, height) = (image.width() as usize, image.height() as usize);
    let at = |x: usize, y: usize| gray.get(y * width + x).copied().unwrap_or(255);
    let mut found = scan_gray(width, height, &at);
    if found.is_empty() {
        found = scan_gray(width, height, &|x, y| 255 - at(x, y));
    }
    found
}

fn scan_path(path: &Path) -> Result<Vec<Found>> {
    let mut image = render::load_rgba(path)?;
    let longest = image.width().max(image.height());
    let mut scale = 1.0;
    if longest > 2_400 {
        scale = 2_400.0 / f64::from(longest);
        image = image::imageops::resize(
            &image,
            (f64::from(image.width()) * scale).round() as u32,
            (f64::from(image.height()) * scale).round() as u32,
            FilterType::Triangle,
        );
    }
    let mut found = scan_rgba(&image);
    if found.is_empty() && longest > 800 {
        let factor = 800.0 / f64::from(image.width().max(image.height()));
        let small = image::imageops::resize(
            &image,
            (f64::from(image.width()) * factor).round().max(1.0) as u32,
            (f64::from(image.height()) * factor).round().max(1.0) as u32,
            FilterType::Triangle,
        );
        found = scan_rgba(&small);
        scale *= factor;
    }
    for code in &mut found {
        for point in &mut code.bounds {
            *point = [
                (f64::from(point[0]) / scale).round() as i32,
                (f64::from(point[1]) / scale).round() as i32,
            ];
        }
    }
    Ok(found)
}

fn qr_scanner(args: &Args) -> Result<Output> {
    let inputs = args.paths("input");
    let mut results = Vec::new();
    let mut lines = Vec::new();
    let mut total = 0;
    for path in &inputs {
        let found =
            scan_path(path).with_context(|| format!("while scanning {}", path.display()))?;
        total += found.len();
        let codes: Vec<Value> = found
            .iter()
            .map(
                |code| json!({ "text": code.text, "version": code.version, "bounds": code.bounds }),
            )
            .collect();
        for code in &found {
            if inputs.len() > 1 {
                lines.push(format!("{}: {}", path.display(), code.text));
            } else {
                lines.push(code.text.clone());
            }
        }
        if found.is_empty() && inputs.len() > 1 {
            lines.push(format!("{}: no QR code found", path.display()));
        }
        results.push(json!({ "file": path.display().to_string(), "codes": codes }));
    }
    if total == 0 && inputs.len() == 1 {
        lines.push("No QR code found".to_owned());
    }
    Ok(Output::with(
        lines.join("\n"),
        json!({ "count": total, "results": results }),
    ))
}

fn digits(data: &str) -> Result<Vec<u8>> {
    data.chars()
        .map(|c| {
            c.to_digit(10)
                .map(|digit| digit as u8)
                .ok_or_else(|| invalid(format!("`data` must be digits only, found `{c}`")))
        })
        .collect()
}

pub fn gtin_check(body: &[u8]) -> u8 {
    let sum: u32 = body
        .iter()
        .rev()
        .enumerate()
        .map(|(index, digit)| u32::from(*digit) * if index % 2 == 0 { 3 } else { 1 })
        .sum();
    ((10 - sum % 10) % 10) as u8
}

fn complete_gtin(data: &str, length: usize, label: &str) -> Result<(String, u8)> {
    let values = digits(data)?;
    if values.len() == length - 1 {
        let check = gtin_check(&values);
        return Ok((format!("{data}{check}"), check));
    }
    if values.len() == length {
        let (body, given) = values.split_at(length - 1);
        let check = gtin_check(body);
        if given.first() != Some(&check) {
            return Err(invalid(format!(
                "{label} check digit is wrong: expected {check}, got {}",
                given.first().copied().unwrap_or_default()
            )));
        }
        return Ok((data.to_owned(), check));
    }
    Err(invalid(format!(
        "{label} needs {} digits (or {length} with the check digit), got {}",
        length - 1,
        values.len()
    )))
}

const CODE39_CHARS: &str = "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ-. $/+%";

struct Bars {
    bits: Vec<u8>,
    full: String,
    check: Value,
    long: Vec<(usize, usize)>,
    labels: Vec<(String, f64, f64)>,
    left_pad: usize,
    right_pad: usize,
}

fn encode_bars(data: &str, symbology: &str, checksum: bool) -> Result<Bars> {
    let library = |error: barcoders::error::Error| {
        invalid(format!("cannot encode `{data}` as {symbology}: {error}"))
    };
    Ok(match symbology {
        "ean13" | "upca" => {
            let upc = symbology == "upca";
            let (full, check) = if upc {
                complete_gtin(data, 12, "UPC-A")?
            } else {
                complete_gtin(data, 13, "EAN-13")?
            };
            let ean = if upc {
                format!("0{full}")
            } else {
                full.clone()
            };
            let bits = EAN13::new(&ean[..12]).map_err(library)?.encode();
            let chars: Vec<String> = full.chars().map(String::from).collect();
            let mut labels = Vec::new();
            let mut long = vec![(0, 3), (45, 50), (92, 95)];
            if upc {
                long.extend([(3, 10), (85, 92)]);
                labels.push((chars[0].clone(), -4.0, 0.7));
                for (index, label) in chars[1..6].iter().enumerate() {
                    labels.push((label.clone(), 13.5 + 7.0 * index as f64, 1.0));
                }
                for (index, label) in chars[6..11].iter().enumerate() {
                    labels.push((label.clone(), 53.5 + 7.0 * index as f64, 1.0));
                }
                labels.push((chars[11].clone(), 99.0, 0.7));
            } else {
                labels.push((chars[0].clone(), -4.5, 1.0));
                for (index, label) in chars[1..7].iter().enumerate() {
                    labels.push((label.clone(), 6.5 + 7.0 * index as f64, 1.0));
                }
                for (index, label) in chars[7..13].iter().enumerate() {
                    labels.push((label.clone(), 53.5 + 7.0 * index as f64, 1.0));
                }
            }
            Bars {
                bits,
                full,
                check: json!(check),
                long,
                labels,
                left_pad: if upc { 9 } else { 11 },
                right_pad: if upc { 9 } else { 7 },
            }
        }
        "ean8" => {
            let (full, check) = complete_gtin(data, 8, "EAN-8")?;
            let bits = EAN8::new(&full[..7]).map_err(library)?.encode();
            let chars: Vec<String> = full.chars().map(String::from).collect();
            let mut labels = Vec::new();
            for (index, label) in chars[0..4].iter().enumerate() {
                labels.push((label.clone(), 6.5 + 7.0 * index as f64, 1.0));
            }
            for (index, label) in chars[4..8].iter().enumerate() {
                labels.push((label.clone(), 39.5 + 7.0 * index as f64, 1.0));
            }
            Bars {
                bits,
                full,
                check: json!(check),
                long: vec![(0, 3), (31, 36), (64, 67)],
                labels,
                left_pad: 7,
                right_pad: 7,
            }
        }
        "code39" => {
            let upper = data.to_uppercase();
            if let Some(bad) = upper.chars().find(|c| !CODE39_CHARS.contains(*c)) {
                return Err(invalid(format!(
                    "Code 39 cannot hold `{bad}`; use A-Z, 0-9, space and - . $ / + %"
                )));
            }
            let (bits, check) = if checksum {
                let sum: usize = upper.chars().filter_map(|c| CODE39_CHARS.find(c)).sum();
                let check = CODE39_CHARS.chars().nth(sum % 43).unwrap_or('0');
                (
                    Code39::with_checksum(&upper).map_err(library)?.encode(),
                    json!(check.to_string()),
                )
            } else {
                (Code39::new(&upper).map_err(library)?.encode(), Value::Null)
            };
            Bars {
                bits,
                full: upper.clone(),
                check,
                long: Vec::new(),
                labels: vec![(format!("*{upper}*"), f64::NAN, 1.0)],
                left_pad: 0,
                right_pad: 0,
            }
        }
        _ => {
            if let Some(bad) = data.chars().find(|c| !(' '..='~').contains(c)) {
                return Err(invalid(format!(
                    "Code 128 here takes printable ASCII only, found `{bad}`"
                )));
            }
            let numeric = data.len() >= 4
                && data.len().is_multiple_of(2)
                && data.chars().all(|c| c.is_ascii_digit());
            let prefixed = if numeric {
                format!("\u{106}{data}")
            } else {
                format!("\u{181}{data}")
            };
            let bits = Code128::new(prefixed).map_err(library)?.encode();
            Bars {
                bits,
                full: data.to_owned(),
                check: Value::Null,
                long: Vec::new(),
                labels: vec![(data.to_owned(), f64::NAN, 1.0)],
                left_pad: 0,
                right_pad: 0,
            }
        }
    })
}

fn barcode_generator(args: &Args) -> Result<Output> {
    let data = args.str("data")?.trim();
    if data.is_empty() {
        return Err(invalid("`data` is blank"));
    }
    let symbology = args.str("symbology")?;
    let bars = encode_bars(data, symbology, args.bool("checksum"))?;
    let module = args.int("module")? as f64;
    let bar_height = args.int("height")? as f64;
    let margin = args.usize("margin")?;
    let show_text = !args.bool("no_text");
    let fg = render::color(args, "fg")?;
    let bg = render::color(args, "bg")?;
    let left = margin.max(if show_text { bars.left_pad } else { 0 });
    let right = margin.max(if show_text { bars.right_pad } else { 0 });
    let font_size = (module * 9.0).max(12.0);
    let mono = Metrics::new(Face::Mono)?;
    let guard_extra = if bars.long.is_empty() {
        0.0
    } else {
        module * 5.0
    };
    let top = (module * 4.0).max(8.0);
    let mut width_modules = bars.bits.len() + left + right;
    if show_text && bars.long.is_empty() {
        let text_width = mono.width(&bars.labels[0].0, font_size) / module;
        width_modules = width_modules.max(text_width.ceil() as usize + 4);
    }
    let width = (width_modules as f64 * module).round() as u32;
    let baseline = top + bar_height + mono.cap_height() * font_size + module * 2.0;
    let height = if show_text {
        (baseline.max(top + bar_height + guard_extra) + top).round() as u32
    } else {
        (top + bar_height + guard_extra + top).round() as u32
    };
    let x0 = ((width as f64 - bars.bits.len() as f64 * module) / 2.0).round();
    let x0 = if bars.long.is_empty() {
        x0
    } else {
        left as f64 * module
    };
    let mut svg = render::svg_open(width, height);
    if bg.a > 0 {
        let _ = write!(
            svg,
            "<rect width=\"{width}\" height=\"{height}\" fill=\"{}\"/>",
            bg.css()
        );
    }
    let mut path = String::new();
    let mut index = 0;
    while index < bars.bits.len() {
        if bars.bits.get(index) == Some(&1) {
            let start = index;
            while bars.bits.get(index) == Some(&1) {
                index += 1;
            }
            let is_long = show_text
                && bars
                    .long
                    .iter()
                    .any(|(from, to)| start >= *from && start < *to);
            let extra = if is_long || !show_text {
                guard_extra
            } else {
                0.0
            };
            let _ = write!(
                path,
                "M{} {}h{}v{}h-{}z",
                num(x0 + start as f64 * module),
                num(top),
                num((index - start) as f64 * module),
                num(bar_height + extra),
                num((index - start) as f64 * module)
            );
        } else {
            index += 1;
        }
    }
    let _ = write!(
        svg,
        "<path d=\"{path}\" fill=\"{}\" shape-rendering=\"crispEdges\"/>",
        fg.css()
    );
    if show_text {
        for (label, position, scale) in &bars.labels {
            let size = font_size * scale;
            let x = if position.is_nan() {
                width as f64 / 2.0
            } else {
                x0 + position * module
            };
            let _ = write!(
                svg,
                "<text x=\"{}\" y=\"{}\" text-anchor=\"middle\" {} fill=\"{}\">{}</text>",
                num(x),
                num(baseline),
                Face::Mono.attrs(size),
                fg.css(),
                esc(label)
            );
        }
    }
    svg.push_str("</svg>");
    let format = render::format(args, GRAPHIC, "png");
    let path = output::target(args, None, &format!("barcode-{symbology}"), "", &format);
    render::save_graphic(&path, &svg, width, height, &format)?;
    Ok(Output::written(
        &[path],
        json!({
            "symbology": symbology,
            "data": bars.full,
            "check": bars.check,
            "modules": bars.bits.len(),
            "width": width,
            "height": height,
            "format": format,
        }),
    ))
}

#[cfg(test)]
mod tests {
    use serde_json::Map;

    use super::*;
    use crate::spec::validate;

    fn run(name: &str, args: Value) -> Result<Output> {
        let tool = tools().into_iter().find(|tool| tool.name == name).unwrap();
        let map: Map<String, Value> = args.as_object().cloned().unwrap();
        (tool.run)(&validate(tool.params, map)?)
    }

    #[test]
    fn qr_round_trips() {
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("q.png");
        let output = run(
            "qr-generator",
            json!({ "text": "https://example.com/a?b=1", "size": 300, "output": out.to_string_lossy() }),
        )
        .unwrap();
        assert_eq!(output.data["verified"], json!(true));
        let image = image::open(&out).unwrap();
        assert_eq!((image.width(), image.height()), (300, 300));
        let scanned = run("qr-scanner", json!({ "input": [out.to_string_lossy()] })).unwrap();
        assert_eq!(scanned.data["count"], 1);
        assert_eq!(
            scanned.data["results"][0]["codes"][0]["text"],
            "https://example.com/a?b=1"
        );
    }

    #[test]
    fn wifi_and_vcard_payloads() {
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("w.png");
        let output = run(
            "qr-generator",
            json!({ "kind": "wifi", "ssid": "Home;Net", "password": "p@ss", "output": out.to_string_lossy() }),
        )
        .unwrap();
        assert_eq!(output.data["payload"], "WIFI:S:Home\\;Net;T:WPA;P:p@ss;;");
        assert_eq!(output.data["verified"], json!(true));
        let card = dir.path().join("v.svg");
        let output = run(
            "qr-generator",
            json!({ "kind": "vcard", "name": "Ada Lovelace", "email": "ada@example.com", "output": card.to_string_lossy() }),
        )
        .unwrap();
        let payload = output.data["payload"].as_str().unwrap();
        assert!(payload.contains("N:Lovelace;Ada;;;") && payload.contains("EMAIL:ada@example.com"));
        assert!(std::fs::read_to_string(&card).unwrap().starts_with("<svg"));
        assert!(run("qr-generator", json!({ "kind": "wifi" })).is_err());
    }

    #[test]
    fn check_digits() {
        assert_eq!(gtin_check(&[4, 0, 0, 6, 3, 8, 1, 3, 3, 3, 9, 3]), 1);
        assert_eq!(gtin_check(&[0, 3, 6, 0, 0, 0, 2, 9, 1, 4, 5]), 2);
        assert_eq!(gtin_check(&[9, 6, 3, 8, 5, 0, 7]), 4);
        assert_eq!(
            complete_gtin("400638133393", 13, "EAN-13").unwrap().0,
            "4006381333931"
        );
        assert!(complete_gtin("4006381333932", 13, "EAN-13").is_err());
    }

    #[test]
    fn barcodes_render() {
        let dir = tempfile::tempdir().unwrap();
        for (symbology, data, check) in [
            ("ean13", "400638133393", json!(1)),
            ("upca", "03600029145", json!(2)),
            ("ean8", "9638507", json!(4)),
            ("code128", "Kimoyo-128", Value::Null),
            ("code39", "ABC-123", Value::Null),
        ] {
            let out = dir.path().join(format!("{symbology}.png"));
            let output = run(
                "barcode-generator",
                json!({ "data": data, "symbology": symbology, "output": out.to_string_lossy() }),
            )
            .unwrap();
            assert_eq!(output.data["check"], check, "{symbology}");
            let image = image::open(&out).unwrap();
            assert_eq!(image.width(), output.data["width"].as_u64().unwrap() as u32);
        }
        let output = run(
            "barcode-generator",
            json!({ "data": "400638133393", "symbology": "ean13", "format": "svg", "output": dir.path().join("e.svg").to_string_lossy() }),
        )
        .unwrap();
        assert_eq!(output.data["modules"], 95);
        assert!(
            run(
                "barcode-generator",
                json!({ "data": "12AB", "symbology": "ean13" })
            )
            .is_err()
        );
    }
}
