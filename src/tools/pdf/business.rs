use std::collections::BTreeMap;

use anyhow::Result;
use lopdf::{Dictionary, Document, Object, Stream, dictionary};
use serde_json::{Map, Value, json};

use super::common::{invalid, parse_color, pdf_now, real, save, today};
use super::draw::{Canvas, Rgb, TextRun};
use super::font::{Face3, Fonts, key};
use super::images::{Embedded, embed_image};
use crate::output::{self, Output};
use crate::spec::Args;

pub const KINDS: &[&str] = &[
    "invoice",
    "receipt",
    "quote",
    "bill",
    "expense-report",
    "packing-slip",
    "timesheet",
    "purchase-order",
    "proforma",
    "credit-note",
];

const INK: Rgb = [0.12, 0.13, 0.15];
const MUTED: Rgb = [0.42, 0.45, 0.5];
const LINE: Rgb = [0.86, 0.88, 0.91];
const ZEBRA: Rgb = [0.975, 0.98, 0.985];
const WHITE: Rgb = [1.0, 1.0, 1.0];

struct Kind {
    title: &'static str,
    prefix: &'static str,
    to_label: &'static str,
    from_label: Option<&'static str>,
    number_label: &'static str,
    date_label: &'static str,
    due_label: Option<&'static str>,
    total_label: &'static str,
}

fn kind(name: &str) -> Kind {
    let base = Kind {
        title: "Invoice",
        prefix: "INV",
        to_label: "Bill to",
        from_label: None,
        number_label: "Invoice no.",
        date_label: "Issue date",
        due_label: Some("Due date"),
        total_label: "Total due",
    };
    match name {
        "receipt" => Kind {
            title: "Receipt",
            prefix: "RCT",
            to_label: "Received from",
            number_label: "Receipt no.",
            date_label: "Payment date",
            due_label: None,
            total_label: "Total paid",
            ..base
        },
        "quote" => Kind {
            title: "Quote",
            prefix: "QUO",
            to_label: "Prepared for",
            number_label: "Quote no.",
            due_label: Some("Valid until"),
            total_label: "Total",
            ..base
        },
        "bill" => Kind {
            title: "Bill",
            prefix: "BILL",
            number_label: "Bill no.",
            ..base
        },
        "expense-report" => Kind {
            title: "Expense report",
            prefix: "EXP",
            to_label: "Submitted to",
            from_label: Some("Submitted by"),
            number_label: "Report no.",
            date_label: "Date",
            due_label: None,
            total_label: "Total expenses",
        },
        "packing-slip" => Kind {
            title: "Packing slip",
            prefix: "PS",
            to_label: "Ship to",
            number_label: "Order no.",
            date_label: "Ship date",
            due_label: None,
            total_label: "Total items",
            ..base
        },
        "timesheet" => Kind {
            title: "Invoice",
            number_label: "Invoice no.",
            ..base
        },
        "purchase-order" => Kind {
            title: "Purchase order",
            prefix: "PO",
            to_label: "Vendor",
            number_label: "PO no.",
            date_label: "Order date",
            due_label: Some("Delivery date"),
            total_label: "Total",
            ..base
        },
        "proforma" => Kind {
            title: "Proforma invoice",
            prefix: "PRO",
            number_label: "Proforma no.",
            due_label: Some("Valid until"),
            total_label: "Total",
            ..base
        },
        "credit-note" => Kind {
            title: "Credit note",
            prefix: "CN",
            to_label: "Credit to",
            number_label: "Credit note no.",
            due_label: None,
            total_label: "Total credit",
            ..base
        },
        _ => base,
    }
}

struct Party {
    name: String,
    lines: Vec<String>,
}

const PARTY_KEYS: &[&str] = &[
    "name", "address", "email", "phone", "tax_id", "website", "contact",
];

fn text_field(
    object: &Map<String, Value>,
    key: &str,
    label: &str,
    max: usize,
) -> Result<Option<String>> {
    match object.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(text)) => {
            let text = text.trim();
            if text.chars().count() > max {
                return Err(invalid(format!(
                    "{label}.{key} is longer than {max} characters"
                )));
            }
            Ok((!text.is_empty()).then(|| text.to_owned()))
        }
        Some(Value::Number(number)) if key == "phone" || key == "tax_id" => {
            Ok(Some(number.to_string()))
        }
        Some(other) => Err(invalid(format!(
            "{label}.{key} must be a string, got {other}"
        ))),
    }
}

fn party(value: Option<&Value>, label: &str, required: bool) -> Result<Option<Party>> {
    let object = match value {
        None | Some(Value::Null) if !required => return Ok(None),
        None | Some(Value::Null) => {
            return Err(invalid(format!(
                "`{label}` is required: an object like {{\"name\": \"Acme Ltd\", \"address\": \"1 Main St\\nSpringfield\", \"email\": \"billing@acme.test\"}}"
            )));
        }
        Some(Value::String(name)) if !name.trim().is_empty() => {
            return Ok(Some(Party {
                name: name.trim().to_owned(),
                lines: Vec::new(),
            }));
        }
        Some(Value::Object(object)) => object,
        Some(other) => {
            return Err(invalid(format!(
                "`{label}` must be an object with at least a name, got {other}"
            )));
        }
    };
    if let Some(unknown) = object.keys().find(|k| !PARTY_KEYS.contains(&k.as_str())) {
        return Err(invalid(format!(
            "`{label}` has an unknown field `{unknown}`; allowed: {}",
            PARTY_KEYS.join(", ")
        )));
    }
    let name = text_field(object, "name", label, 200)?
        .ok_or_else(|| invalid(format!("`{label}.name` is required")))?;
    let mut lines = Vec::new();
    if let Some(contact) = text_field(object, "contact", label, 200)? {
        lines.push(contact);
    }
    match object.get("address") {
        None | Some(Value::Null) => {}
        Some(Value::String(text)) => {
            if text.chars().count() > 1000 {
                return Err(invalid(format!(
                    "{label}.address is longer than 1000 characters"
                )));
            }
            lines.extend(
                text.lines()
                    .map(str::trim)
                    .filter(|l| !l.is_empty())
                    .map(str::to_owned),
            );
        }
        Some(Value::Array(items)) => {
            if items.len() > 10 {
                return Err(invalid(format!("{label}.address has more than 10 lines")));
            }
            for item in items {
                let line = item
                    .as_str()
                    .ok_or_else(|| invalid(format!("{label}.address lines must be strings")))?;
                if !line.trim().is_empty() {
                    lines.push(line.trim().to_owned());
                }
            }
        }
        Some(other) => {
            return Err(invalid(format!(
                "{label}.address must be a string or a list of lines, got {other}"
            )));
        }
    }
    for (key, prefix) in [
        ("email", ""),
        ("phone", ""),
        ("website", ""),
        ("tax_id", "Tax ID: "),
    ] {
        if let Some(value) = text_field(object, key, label, 200)? {
            lines.push(format!("{prefix}{value}"));
        }
    }
    Ok(Some(Party { name, lines }))
}

struct Item {
    description: String,
    detail: Vec<String>,
    quantity: f64,
    price: f64,
    rate: Option<f64>,
    unit: Option<String>,
    date: Option<String>,
    category: Option<String>,
    sku: Option<String>,
    amount: i64,
}

const ITEM_KEYS: &[&str] = &[
    "description",
    "quantity",
    "unit_price",
    "hours",
    "rate",
    "unit",
    "sku",
    "date",
    "tax_rate",
    "category",
    "note",
];

fn num(
    object: &Map<String, Value>,
    key: &str,
    index: usize,
    min: f64,
    max: f64,
) -> Result<Option<f64>> {
    match object.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Number(n)) => {
            let value = n.as_f64().unwrap_or(f64::NAN);
            if !value.is_finite() || value < min || value > max {
                return Err(invalid(format!(
                    "items[{index}].{key} must be between {min} and {max}, got {value}"
                )));
            }
            Ok(Some(value))
        }
        Some(Value::String(text)) => {
            let value: f64 = text.trim().replace(',', "").parse().map_err(|_| {
                invalid(format!(
                    "items[{index}].{key} must be a number, got \"{text}\""
                ))
            })?;
            if !value.is_finite() || value < min || value > max {
                return Err(invalid(format!(
                    "items[{index}].{key} must be between {min} and {max}, got {value}"
                )));
            }
            Ok(Some(value))
        }
        Some(other) => Err(invalid(format!(
            "items[{index}].{key} must be a number, got {other}"
        ))),
    }
}

fn parse_date(text: &str, label: &str) -> Result<jiff::civil::Date> {
    text.trim().parse::<jiff::civil::Date>().map_err(|_| {
        invalid(format!(
            "`{label}` must be a date like 2026-03-31, got \"{text}\""
        ))
    })
}

fn show_date(date: jiff::civil::Date) -> String {
    date.strftime("%-d %b %Y").to_string()
}

fn items(value: &Value, kind_name: &str, decimals: u32) -> Result<Vec<Item>> {
    let array = value
        .as_array()
        .ok_or_else(|| invalid("`items` must be a JSON array of objects like [{\"description\": \"Design work\", \"quantity\": 2, \"unit_price\": 150}]"))?;
    if array.is_empty() || array.len() > 1000 {
        return Err(invalid(format!(
            "`items` must hold 1 to 1000 line items, got {}",
            array.len()
        )));
    }
    let scale = 10f64.powi(decimals as i32);
    let mut out = Vec::with_capacity(array.len());
    for (index, value) in array.iter().enumerate() {
        let object = value
            .as_object()
            .ok_or_else(|| invalid(format!("items[{index}] must be an object, got {value}")))?;
        if let Some(unknown) = object.keys().find(|k| !ITEM_KEYS.contains(&k.as_str())) {
            return Err(invalid(format!(
                "items[{index}] has an unknown field `{unknown}`; allowed: {}",
                ITEM_KEYS.join(", ")
            )));
        }
        let label = format!("items[{index}]");
        let description = text_field(object, "description", &label, 1000)?
            .ok_or_else(|| invalid(format!("items[{index}].description is required")))?;
        if object.contains_key("quantity") && object.contains_key("hours") {
            return Err(invalid(format!(
                "items[{index}] has both quantity and hours; use one"
            )));
        }
        if object.contains_key("unit_price") && object.contains_key("rate") {
            return Err(invalid(format!(
                "items[{index}] has both unit_price and rate; use one"
            )));
        }
        let quantity = num(object, "quantity", index, 0.0, 1e9)?
            .or(num(object, "hours", index, 0.0, 1e6)?)
            .unwrap_or(1.0);
        let price =
            num(object, "unit_price", index, 0.0, 1e12)?.or(num(object, "rate", index, 0.0, 1e12)?);
        let price = match price {
            Some(price) => price,
            None if kind_name == "packing-slip" => 0.0,
            None => {
                return Err(invalid(format!(
                    "items[{index}] needs unit_price (or rate)"
                )));
            }
        };
        let date = text_field(object, "date", &label, 40)?
            .map(|d| parse_date(&d, &format!("items[{index}].date")).map(show_date))
            .transpose()?;
        let mut detail = Vec::new();
        if let Some(note) = text_field(object, "note", &label, 500)? {
            detail.push(note);
        }
        let amount = (quantity * price * scale).round();
        if amount.abs() > 9e15 {
            return Err(invalid(format!("items[{index}] amount is too large")));
        }
        out.push(Item {
            description,
            detail,
            quantity,
            price,
            rate: num(object, "tax_rate", index, 0.0, 100.0)?,
            unit: text_field(object, "unit", &label, 20)?,
            date,
            category: text_field(object, "category", &label, 60)?,
            sku: text_field(object, "sku", &label, 60)?,
            amount: amount as i64,
        });
    }
    Ok(out)
}

fn currency(code: &str) -> (String, u32) {
    let symbol = match code {
        "USD" => "$",
        "EUR" => "\u{20ac}",
        "GBP" => "\u{a3}",
        "INR" => "\u{20b9}",
        "JPY" | "CNY" => "\u{a5}",
        "AUD" => "A$",
        "CAD" => "CA$",
        "NZD" => "NZ$",
        "SGD" => "S$",
        "HKD" => "HK$",
        "KRW" => "\u{20a9}",
        "BRL" => "R$",
        "MXN" => "MX$",
        "ZAR" => "R",
        "CHF" => "CHF ",
        "SEK" | "NOK" | "DKK" => "kr ",
        "PLN" => "z\u{142} ",
        "TRY" => "\u{20ba}",
        "RUB" => "\u{20bd}",
        "ILS" => "\u{20aa}",
        "PHP" => "\u{20b1}",
        "NGN" => "\u{20a6}",
        "VND" => "\u{20ab}",
        "THB" => "\u{e3f}",
        _ => "",
    };
    let decimals = if matches!(
        code,
        "JPY" | "KRW" | "VND" | "CLP" | "ISK" | "HUF" | "TWD" | "UGX"
    ) {
        0
    } else {
        2
    };
    let prefix = if symbol.is_empty() {
        format!("{code} ")
    } else {
        symbol.to_owned()
    };
    (prefix, decimals)
}

struct Money {
    prefix: String,
    decimals: u32,
}

impl Money {
    fn format(&self, minor: i64) -> String {
        let negative = minor < 0;
        let minor = minor.unsigned_abs();
        let scale = 10u64.pow(self.decimals);
        let whole = (minor / scale).to_string();
        let mut grouped = String::new();
        for (index, c) in whole.chars().enumerate() {
            if index > 0 && (whole.len() - index).is_multiple_of(3) {
                grouped.push(',');
            }
            grouped.push(c);
        }
        let fraction = if self.decimals > 0 {
            format!(".{:0width$}", minor % scale, width = self.decimals as usize)
        } else {
            String::new()
        };
        format!(
            "{}{}{grouped}{fraction}",
            if negative { "-" } else { "" },
            self.prefix
        )
    }

    fn plain(&self, value: f64) -> String {
        let minor = (value * 10f64.powi(self.decimals as i32)).round() as i64;
        self.format(minor)
    }
}

fn quantity(value: f64) -> String {
    let text = format!("{value:.3}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

struct Sheet {
    doc: Document,
    fonts: Fonts,
    pages: Vec<Canvas>,
    current: usize,
    margin: f64,
}

#[derive(Clone, Copy, PartialEq)]
enum Pos {
    Left,
    Right,
    Center,
}

impl Sheet {
    fn canvas(&mut self) -> &mut Canvas {
        if self.pages.is_empty() {
            self.pages.push(Canvas::default());
        }
        let index = self.current.min(self.pages.len() - 1);
        &mut self.pages[index]
    }

    fn add_page(&mut self) {
        self.pages.push(Canvas::default());
        self.current = self.pages.len() - 1;
    }

    fn width_of(&self, text: &str, face: Face3, size: f32) -> f64 {
        f64::from(self.fonts.get(face).width(text, size))
    }

    fn text(
        &mut self,
        text: &str,
        (x, y): (f64, f64),
        size: f32,
        face: Face3,
        color: Rgb,
        pos: Pos,
    ) {
        let w = self.width_of(text, face, size);
        let x = match pos {
            Pos::Left => x,
            Pos::Right => x - w,
            Pos::Center => x - w / 2.0,
        };
        let run = TextRun::new(key(face), size, color, x, y);
        if let Some(canvas) = self.pages.get_mut(self.current) {
            canvas.text(&run, self.fonts.get_mut(face), text);
        }
    }

    fn wrap(&self, text: &str, face: Face3, size: f32, max: f64) -> Vec<String> {
        let mut lines = Vec::new();
        for paragraph in text.lines() {
            let mut line = String::new();
            for word in paragraph.split_whitespace() {
                let candidate = if line.is_empty() {
                    word.to_owned()
                } else {
                    format!("{line} {word}")
                };
                if self.width_of(&candidate, face, size) <= max || line.is_empty() {
                    line = candidate;
                } else {
                    lines.push(std::mem::take(&mut line));
                    word.clone_into(&mut line);
                }
                while self.width_of(&line, face, size) > max && line.chars().count() > 1 {
                    let mut head = String::new();
                    for c in line.chars() {
                        head.push(c);
                        if self.width_of(&head, face, size) > max {
                            head.pop();
                            break;
                        }
                    }
                    let rest: String = line.chars().skip(head.chars().count().max(1)).collect();
                    lines.push(if head.is_empty() {
                        line.chars().take(1).collect()
                    } else {
                        head
                    });
                    line = rest;
                }
            }
            lines.push(line);
        }
        if lines.is_empty() {
            lines.push(String::new());
        }
        lines
    }
}

struct Column {
    label: &'static str,
    width: f64,
    pos: Pos,
}

pub fn business_document(args: &Args) -> Result<Output> {
    let kind_name = args.str("kind")?;
    let spec = kind(kind_name);
    let code = args.str("currency")?.to_uppercase();
    if code.len() != 3 || !code.chars().all(|c| c.is_ascii_uppercase()) {
        return Err(invalid(format!(
            "`currency` must be a three-letter ISO code like USD, EUR or INR, got \"{code}\""
        )));
    }
    let (prefix, decimals) = currency(&code);
    let scale = 10f64.powi(decimals as i32);
    let seller = party(args.value("seller"), "seller", true)?
        .ok_or_else(|| invalid("`seller` is required"))?;
    let client = party(
        args.value("client"),
        "client",
        kind_name != "expense-report",
    )?;
    let ship_to = party(args.value("ship_to"), "ship_to", false)?;
    let list = items(args.json("items")?, kind_name, decimals)?;
    let date = match args.opt_str("date") {
        Some(text) => parse_date(text, "date")?,
        None => parse_date(&today(), "date")?,
    };
    if args.has("due_date") && args.has("due_days") {
        return Err(invalid("pass `due_date` or `due_days`, not both"));
    }
    let due = match (args.opt_str("due_date"), args.opt_int("due_days")) {
        (Some(text), _) => {
            let due = parse_date(text, "due_date")?;
            if due < date {
                return Err(invalid("`due_date` is before the document date"));
            }
            Some(due)
        }
        (None, Some(days)) => Some(
            date.checked_add(jiff::Span::new().days(days))
                .map_err(|_| invalid("`due_days` gives a date out of range"))?,
        ),
        (None, None) => None,
    };
    if args.opt_f64("discount").unwrap_or(0.0) > 0.0 && args.has("discount_amount") {
        return Err(invalid(
            "pass `discount` (percent) or `discount_amount`, not both",
        ));
    }
    let number = args.opt_str("number").map_or_else(
        || format!("{}-{}", spec.prefix, date.strftime("%Y%m%d")),
        str::to_owned,
    );
    let money = Money {
        prefix: prefix.clone(),
        decimals,
    };
    let priced = kind_name != "packing-slip";
    let subtotal: i64 = list.iter().map(|item| item.amount).sum();
    let discount: i64 = match args.opt_f64("discount_amount") {
        Some(amount) => {
            let minor = (amount * scale).round() as i64;
            if minor > subtotal {
                return Err(invalid("`discount_amount` is larger than the subtotal"));
            }
            minor
        }
        None => (subtotal as f64 * args.f64("discount")? / 100.0).round() as i64,
    };
    let default_rate = args.f64("tax_rate")?;
    let mut by_rate: BTreeMap<i64, i64> = BTreeMap::new();
    for item in &list {
        let rate = item.rate.unwrap_or(default_rate);
        *by_rate.entry((rate * 1000.0).round() as i64).or_default() += item.amount;
    }
    let mut taxes: Vec<(f64, i64)> = Vec::new();
    for (rate, base) in &by_rate {
        if *rate == 0 {
            continue;
        }
        let share = if subtotal > 0 {
            discount as f64 * *base as f64 / subtotal as f64
        } else {
            0.0
        };
        let tax = ((*base as f64 - share) * (*rate as f64 / 1000.0) / 100.0).round() as i64;
        taxes.push((*rate as f64 / 1000.0, tax));
    }
    let shipping = (args.f64("shipping")? * scale).round() as i64;
    let total = subtotal - discount + taxes.iter().map(|t| t.1).sum::<i64>() + shipping;
    let paid = match args.opt_f64("paid") {
        Some(amount) => (amount * scale).round() as i64,
        None if kind_name == "receipt" => total,
        None => 0,
    };
    let accent = parse_color(args.str("accent")?)?;
    let (width, height) = if args.str("paper")? == "letter" {
        (612.0, 792.0)
    } else {
        (595.28, 841.89)
    };
    let mut doc = Document::with_version("1.7");
    let fonts = Fonts::new(&mut doc)?;
    let logo: Option<Embedded> = match args.opt_path("logo") {
        Some(path) => {
            let bytes = std::fs::read(&path)
                .map_err(|error| invalid(format!("cannot read {}: {error}", path.display())))?;
            Some(embed_image(&mut doc, &bytes, &path.display().to_string())?)
        }
        None => None,
    };
    let mut sheet = Sheet {
        doc,
        fonts,
        pages: vec![Canvas::default()],
        current: 0,
        margin: 48.0,
    };
    let has_symbol = prefix
        .chars()
        .all(|c| c.is_ascii() || sheet.fonts.regular.has(c));
    let money = if has_symbol {
        money
    } else {
        Money {
            prefix: format!("{code} "),
            decimals,
        }
    };
    let left = sheet.margin;
    let right = width - sheet.margin;
    let content_width = right - left;
    let mut y = height - sheet.margin;

    let title = args.opt_str("title").unwrap_or(spec.title).to_owned();
    sheet.text(
        &title.to_uppercase(),
        (right, y - 22.0),
        22.0,
        Face3::Bold,
        accent,
        Pos::Right,
    );
    let mut meta: Vec<(String, String)> = vec![
        (spec.number_label.to_owned(), number.clone()),
        (spec.date_label.to_owned(), show_date(date)),
    ];
    if let (Some(label), Some(due)) = (spec.due_label, due) {
        meta.push((label.to_owned(), show_date(due)));
    }
    if let Some(reference) = args.opt_str("reference") {
        meta.push(("Reference".to_owned(), reference.to_owned()));
    }
    let mut meta_y = y - 46.0;
    for (label, value) in &meta {
        sheet.text(value, (right, meta_y), 9.5, Face3::Bold, INK, Pos::Right);
        let value_w = sheet.width_of(value, Face3::Bold, 9.5);
        sheet.text(
            label,
            (right - value_w - 12.0, meta_y),
            9.0,
            Face3::Regular,
            MUTED,
            Pos::Right,
        );
        meta_y -= 15.0;
    }
    if kind_name == "receipt"
        || (paid >= total
            && total > 0
            && priced
            && kind_name != "quote"
            && kind_name != "purchase-order")
    {
        let label = "PAID";
        let w = sheet.width_of(label, Face3::Bold, 10.0) + 16.0;
        let canvas = sheet.canvas();
        canvas.rect(right - w, meta_y - 6.0, w, 18.0, [0.06, 0.55, 0.33]);
        sheet.text(
            label,
            (right - w / 2.0, meta_y - 0.5),
            10.0,
            Face3::Bold,
            WHITE,
            Pos::Center,
        );
        meta_y -= 24.0;
    }
    let mut seller_y = y;
    if let Some(logo) = &logo {
        let (iw, ih) = logo.display_size();
        let scale = (150.0 / iw).min(52.0 / ih);
        let (w, h) = (iw * scale, ih * scale);
        logo.draw(sheet.canvas(), "Logo", left, seller_y - h, w, h);
        seller_y -= h + 12.0;
    }
    let seller_label = spec.from_label;
    if let Some(label) = seller_label {
        sheet.text(
            &label.to_uppercase(),
            (left, seller_y - 8.0),
            7.5,
            Face3::Bold,
            MUTED,
            Pos::Left,
        );
        seller_y -= 14.0;
    }
    let max_seller = content_width * 0.55;
    for line in sheet.wrap(&seller.name, Face3::Bold, 15.0, max_seller) {
        sheet.text(
            &line,
            (left, seller_y - 15.0),
            15.0,
            Face3::Bold,
            INK,
            Pos::Left,
        );
        seller_y -= 19.0;
    }
    seller_y -= 2.0;
    for line in &seller.lines {
        for part in sheet.wrap(line, Face3::Regular, 9.0, max_seller) {
            sheet.text(
                &part,
                (left, seller_y - 9.0),
                9.0,
                Face3::Regular,
                MUTED,
                Pos::Left,
            );
            seller_y -= 13.0;
        }
    }
    y = seller_y.min(meta_y) - 14.0;
    sheet.canvas().rect(left, y, content_width, 1.6, accent);
    y -= 22.0;

    let mut parties: Vec<(&str, &Party)> = Vec::new();
    if let Some(client) = &client {
        parties.push((spec.to_label, client));
    }
    if let Some(ship) = &ship_to {
        parties.push(("Ship to", ship));
    }
    let column = content_width / 2.0;
    let mut lowest = y;
    for (index, (label, party)) in parties.iter().enumerate() {
        let x = left + column * index as f64;
        let mut py = y;
        sheet.text(
            &label.to_uppercase(),
            (x, py - 7.5),
            7.5,
            Face3::Bold,
            MUTED,
            Pos::Left,
        );
        py -= 20.0;
        for line in sheet.wrap(&party.name, Face3::Bold, 11.0, column - 16.0) {
            sheet.text(&line, (x, py), 11.0, Face3::Bold, INK, Pos::Left);
            py -= 15.0;
        }
        for line in &party.lines {
            for part in sheet.wrap(line, Face3::Regular, 9.0, column - 16.0) {
                sheet.text(&part, (x, py), 9.0, Face3::Regular, MUTED, Pos::Left);
                py -= 13.0;
            }
        }
        lowest = lowest.min(py);
    }
    y = if parties.is_empty() { y } else { lowest - 16.0 };

    let numeric = 78.0;
    let columns: Vec<Column> = match kind_name {
        "packing-slip" => vec![
            Column {
                label: "Item",
                width: content_width - numeric * 1.6 - 70.0,
                pos: Pos::Left,
            },
            Column {
                label: "SKU",
                width: 70.0 + numeric * 0.6,
                pos: Pos::Left,
            },
            Column {
                label: "Qty",
                width: numeric,
                pos: Pos::Right,
            },
        ],
        "timesheet" => vec![
            Column {
                label: "Date",
                width: 82.0,
                pos: Pos::Left,
            },
            Column {
                label: "Description",
                width: content_width - 82.0 - numeric * 3.0,
                pos: Pos::Left,
            },
            Column {
                label: "Hours",
                width: numeric,
                pos: Pos::Right,
            },
            Column {
                label: "Rate",
                width: numeric,
                pos: Pos::Right,
            },
            Column {
                label: "Amount",
                width: numeric,
                pos: Pos::Right,
            },
        ],
        "expense-report" => vec![
            Column {
                label: "Date",
                width: 82.0,
                pos: Pos::Left,
            },
            Column {
                label: "Category",
                width: 96.0,
                pos: Pos::Left,
            },
            Column {
                label: "Description",
                width: content_width - 178.0 - numeric,
                pos: Pos::Left,
            },
            Column {
                label: "Amount",
                width: numeric,
                pos: Pos::Right,
            },
        ],
        _ => vec![
            Column {
                label: "Description",
                width: content_width - numeric * 3.0 + 18.0,
                pos: Pos::Left,
            },
            Column {
                label: "Qty",
                width: numeric - 18.0,
                pos: Pos::Right,
            },
            Column {
                label: "Unit price",
                width: numeric,
                pos: Pos::Right,
            },
            Column {
                label: "Amount",
                width: numeric,
                pos: Pos::Right,
            },
        ],
    };
    let cells = |item: &Item| -> Vec<String> {
        let qty = match &item.unit {
            Some(unit) => format!("{} {unit}", quantity(item.quantity)),
            None => quantity(item.quantity),
        };
        match kind_name {
            "packing-slip" => vec![
                item.description.clone(),
                item.sku.clone().unwrap_or_default(),
                qty,
            ],
            "timesheet" => vec![
                item.date.clone().unwrap_or_default(),
                item.description.clone(),
                qty,
                money.plain(item.price),
                money.format(item.amount),
            ],
            "expense-report" => vec![
                item.date.clone().unwrap_or_default(),
                item.category.clone().unwrap_or_default(),
                item.description.clone(),
                money.format(item.amount),
            ],
            _ => vec![
                item.description.clone(),
                qty,
                money.plain(item.price),
                money.format(item.amount),
            ],
        }
    };
    let detail = |item: &Item| -> Vec<String> {
        let mut extra = item.detail.clone();
        if !matches!(kind_name, "packing-slip") {
            if let Some(sku) = &item.sku {
                extra.push(format!("SKU {sku}"));
            }
        }
        if !matches!(kind_name, "timesheet" | "expense-report") {
            if let Some(date) = &item.date {
                extra.push(date.clone());
            }
            if let Some(category) = &item.category {
                extra.push(category.clone());
            }
        }
        if let Some(rate) = item.rate {
            if rate != default_rate && priced {
                extra.push(format!("Tax {}%", quantity(rate)));
            }
        }
        extra
    };
    let pad = 7.0;
    let header_h = 22.0;
    let bottom = sheet.margin + 24.0;
    let draw_header = |sheet: &mut Sheet, y: f64| {
        sheet
            .canvas()
            .rect(left, y - header_h, content_width, header_h, accent);
        let mut x = left;
        for column in &columns {
            let tx = if column.pos == Pos::Right {
                x + column.width - pad
            } else {
                x + pad
            };
            sheet.text(
                &column.label.to_uppercase(),
                (tx, y - 14.5),
                7.5,
                Face3::Bold,
                WHITE,
                column.pos,
            );
            x += column.width;
        }
        y - header_h
    };
    y = draw_header(&mut sheet, y);
    let wide = columns
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.width.total_cmp(&b.1.width))
        .map_or(0, |(index, _)| index);
    for (row, item) in list.iter().enumerate() {
        let values = cells(item);
        let wrapped: Vec<Vec<String>> = values
            .iter()
            .zip(&columns)
            .map(|(value, column)| sheet.wrap(value, Face3::Regular, 9.5, column.width - 2.0 * pad))
            .collect();
        let extra = detail(item);
        let extra_lines: Vec<String> = extra
            .iter()
            .flat_map(|line| sheet.wrap(line, Face3::Regular, 8.0, columns[wide].width - 2.0 * pad))
            .collect();
        let main_lines = wrapped.iter().map(Vec::len).max().unwrap_or(1);
        let row_h = 2.0 * pad + main_lines as f64 * 13.0 + extra_lines.len() as f64 * 11.0;
        if y - row_h < bottom {
            sheet.add_page();
            let top = height - sheet.margin;
            y = draw_header(&mut sheet, top);
        }
        if row % 2 == 1 {
            sheet
                .canvas()
                .rect(left, y - row_h, content_width, row_h, ZEBRA);
        }
        let mut x = left;
        for (index, (lines, column)) in wrapped.iter().zip(&columns).enumerate() {
            let mut ty = y - pad - 9.5;
            for line in lines {
                let tx = if column.pos == Pos::Right {
                    x + column.width - pad
                } else {
                    x + pad
                };
                let face = if index == wide {
                    Face3::Bold
                } else {
                    Face3::Regular
                };
                let face = if column.pos == Pos::Right && index + 1 == columns.len() && priced {
                    Face3::Bold
                } else {
                    face
                };
                sheet.text(line, (tx, ty), 9.5, face, INK, column.pos);
                ty -= 13.0;
            }
            if index == wide {
                for line in &extra_lines {
                    sheet.text(
                        line,
                        (x + pad, ty + 1.5),
                        8.0,
                        Face3::Regular,
                        MUTED,
                        Pos::Left,
                    );
                    ty -= 11.0;
                }
            }
            x += column.width;
        }
        y -= row_h;
        sheet.canvas().line((left, y), (right, y), 0.5, LINE);
    }

    let mut totals: Vec<(String, String, bool)> = Vec::new();
    if priced {
        totals.push(("Subtotal".to_owned(), money.format(subtotal), false));
        if discount > 0 {
            let label = match args.opt_f64("discount_amount") {
                Some(_) => "Discount".to_owned(),
                None => format!("Discount ({}%)", quantity(args.f64("discount")?)),
            };
            totals.push((label, money.format(-discount), false));
        }
        let tax_label = args.str("tax_label")?;
        for (rate, amount) in &taxes {
            totals.push((
                format!("{tax_label} ({}%)", quantity(*rate)),
                money.format(*amount),
                false,
            ));
        }
        if shipping > 0 {
            totals.push(("Shipping".to_owned(), money.format(shipping), false));
        }
        totals.push((spec.total_label.to_owned(), money.format(total), true));
        if paid > 0 && kind_name != "receipt" {
            totals.push(("Amount paid".to_owned(), money.format(-paid), false));
            totals.push(("Balance due".to_owned(), money.format(total - paid), true));
        }
    } else {
        let count: f64 = list.iter().map(|item| item.quantity).sum();
        totals.push((spec.total_label.to_owned(), quantity(count), true));
    }
    let notes: Vec<(&str, String)> = [
        ("Notes", args.opt_str("notes")),
        ("Terms", args.opt_str("terms")),
        ("Payment details", args.opt_str("payment")),
    ]
    .into_iter()
    .filter_map(|(label, text)| text.map(|t| (label, t.to_owned())))
    .collect();
    let box_w = 230.0;
    let totals_h = totals.len() as f64 * 18.0 + 30.0;
    let note_w = content_width - box_w - 30.0;
    let note_lines: Vec<(String, Vec<String>)> = notes
        .iter()
        .map(|(label, text)| {
            (
                (*label).to_owned(),
                sheet.wrap(text, Face3::Regular, 8.5, note_w),
            )
        })
        .collect();
    let notes_h: f64 = note_lines
        .iter()
        .map(|(_, lines)| 18.0 + lines.len() as f64 * 12.0 + 8.0)
        .sum();
    if y - totals_h.max(notes_h) - 10.0 < bottom {
        sheet.add_page();
        y = height - sheet.margin;
    }
    let mut ty = y - 16.0;
    let box_x = right - box_w;
    for (label, value, strong) in &totals {
        if *strong {
            ty -= 4.0;
            sheet.canvas().rect(
                box_x,
                ty - 8.0,
                box_w,
                24.0,
                [
                    accent[0] * 0.12 + 0.88,
                    accent[1] * 0.12 + 0.88,
                    accent[2] * 0.12 + 0.88,
                ],
            );
            sheet.text(
                label,
                (box_x + 10.0, ty),
                10.5,
                Face3::Bold,
                accent,
                Pos::Left,
            );
            sheet.text(
                value,
                (right - 10.0, ty),
                11.5,
                Face3::Bold,
                accent,
                Pos::Right,
            );
            ty -= 26.0;
        } else {
            sheet.text(
                label,
                (box_x + 10.0, ty),
                9.5,
                Face3::Regular,
                MUTED,
                Pos::Left,
            );
            sheet.text(
                value,
                (right - 10.0, ty),
                9.5,
                Face3::Regular,
                INK,
                Pos::Right,
            );
            ty -= 18.0;
        }
    }
    let mut ny = y - 16.0;
    for (label, lines) in &note_lines {
        sheet.text(
            &label.to_uppercase(),
            (left, ny),
            7.5,
            Face3::Bold,
            MUTED,
            Pos::Left,
        );
        ny -= 15.0;
        for line in lines {
            sheet.text(line, (left, ny), 8.5, Face3::Regular, INK, Pos::Left);
            ny -= 12.0;
        }
        ny -= 8.0;
    }
    let footer = args
        .opt_str("footer")
        .map(str::to_owned)
        .or_else(|| match kind_name {
            "invoice" | "timesheet" | "bill" | "proforma" => {
                Some("Thank you for your business.".to_owned())
            }
            "receipt" => Some("Thank you for your payment.".to_owned()),
            _ => None,
        });
    let pages = sheet.pages.len();
    for index in 0..pages {
        sheet.current = index;
        let label = format!("{number}  \u{b7}  Page {} of {pages}", index + 1);
        let base = sheet.margin - 20.0;
        sheet
            .canvas()
            .line((left, base + 14.0), (right, base + 14.0), 0.5, LINE);
        sheet.text(
            &label,
            (right, base),
            7.5,
            Face3::Regular,
            MUTED,
            Pos::Right,
        );
        if let Some(footer) = &footer {
            sheet.text(footer, (left, base), 7.5, Face3::Regular, MUTED, Pos::Left);
        }
    }
    let Sheet {
        mut doc,
        fonts,
        pages: canvases,
        ..
    } = sheet;
    let pages_id = doc.new_object_id();
    let mut kids = Vec::new();
    for canvas in canvases {
        let content = doc.add_object(Stream::new(Dictionary::new(), canvas.into_bytes()));
        let page = doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "MediaBox" => vec![0.into(), 0.into(), real(width), real(height)],
            "Contents" => content,
        });
        kids.push(Object::Reference(page));
    }
    let mut resources = dictionary! { "Font" => fonts.resource_dict() };
    if let Some(logo) = &logo {
        resources.set("XObject", dictionary! { "Logo" => logo.id });
    }
    let count = kids.len() as i64;
    doc.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! { "Type" => "Pages", "Kids" => kids, "Count" => count, "Resources" => resources }),
    );
    fonts.embed(&mut doc)?;
    let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
    doc.trailer.set("Root", catalog);
    let info = doc.add_object(dictionary! {
        "Title" => lopdf::text_string(&format!("{title} {number}")),
        "Author" => lopdf::text_string(&seller.name),
        "Producer" => Object::string_literal("Kimoyo"),
        "CreationDate" => Object::string_literal(pdf_now()),
    });
    doc.trailer.set("Info", info);
    let safe: String = number
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let path = output::target(args, None, &format!("{kind_name}-{safe}"), "", "pdf");
    save(&mut doc, &path)?;
    let mut data = json!({
        "kind": kind_name,
        "number": number,
        "pages": count,
        "currency": code,
        "items": list.len(),
    });
    if priced {
        data["subtotal"] = json!(subtotal as f64 / scale);
        data["discount"] = json!(discount as f64 / scale);
        data["tax"] = json!(taxes.iter().map(|t| t.1).sum::<i64>() as f64 / scale);
        data["shipping"] = json!(shipping as f64 / scale);
        data["total"] = json!(total as f64 / scale);
        data["paid"] = json!(paid as f64 / scale);
        data["balance_due"] = json!((total - paid) as f64 / scale);
        data["total_formatted"] = json!(money.format(total));
    }
    Ok(Output::written(&[path], data))
}
