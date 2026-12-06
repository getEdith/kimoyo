use std::fmt::Write as _;
use std::io::Write as _;

use anyhow::{Context, Result};
use fake::Fake as _;
use fake::faker::address::raw::{BuildingNumber, StateName, StreetName, ZipCode};
use fake::faker::company::raw::{CatchPhrase, CompanyName, Industry};
use fake::faker::internet::raw::IPv4;
use fake::faker::job::raw::Title as JobTitle;
use fake::faker::lorem::raw::{Paragraph, Sentence, Word};
use fake::faker::name::raw::{FirstName, LastName, Name};
use fake::faker::phone_number::raw::PhoneNumber;
use fake::locales::{DE_DE, Data, EN, FR_FR, IT_IT, JA_JP, PT_BR, ZH_CN};
use heck::{ToLowerCamelCase, ToUpperCamelCase};
use rand::rngs::StdRng;
use rand::{Rng, RngCore, SeedableRng};
use serde_json::{Map, Number, Value, json};

use super::convert::cell_text;
use super::schema::typescript;
use super::sink::{ArrayWriter, stream};
use super::sql::{
    ColumnType, DIALECTS, InsertOptions, InsertWriter, column_names, column_type, create_table,
};
use super::{OUT, invalid};
use crate::output::Output;
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, choice, int, short};
use crate::{aliases, examples, params};

const SEED_MAX: i64 = 9_007_199_254_740_991;

const DATASETS: &[&str] = &[
    "users",
    "orders",
    "products",
    "companies",
    "addresses",
    "posts",
    "transactions",
    "employees",
];

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "mock-data",
            Category::Data,
            "Generate realistic fake records (users, orders, products, companies...) or rows from a field:type schema, as JSON, CSV, SQL or TypeScript; seedable",
            params![
                choice("dataset", "Ready-made record shape", DATASETS).default("users"),
                short("schema", "Custom fields like `id:id, name:name, email:email, age:int(18..90), plan:enum(free|pro)`; overrides dataset").len(3, 2000).optional(),
                int("count", "Number of records", 1, 100_000).default("10"),
                choice("format", "Output format", &["json", "ndjson", "csv", "sql", "typescript"]).default("json"),
                int("seed", "Seed for repeatable output; random when omitted", 0, SEED_MAX).optional(),
                choice("dialect", "SQL dialect for format=sql", DIALECTS).default("postgres"),
                short("table", "Table name for format=sql; defaults to the dataset name").len(1, 128).optional(),
                OUT,
            ],
            mock_data,
        )
        .examples(examples![
            example("Seeded products as CSV", r##"{"dataset":"products","count":2,"seed":42,"format":"csv"}"##).expect("1,SKU-D52655,Handmade Glass Bicycle,Beauty,366.5,USD,309,2.39,true,2023-10-11T03:09:02Z"),
            example("Custom schema as JSON Lines", r##"{"schema":"id:id, plan:enum(free|pro), age:int(18..20)","count":3,"seed":7,"format":"ndjson"}"##).expect(r#"{"id":3,"plan":"pro","age":19}"#),
            example("Orders as a MySQL script", r##"{"dataset":"orders","count":20,"seed":1,"format":"sql","dialect":"mysql","output":"{out}/orders.sql"}"##).expect("records: 20"),
        ])
        .writes()
        .aliases(aliases![
            alias("mock-data-generator", "Fake records for testing"),
            alias("fake-data", "Fake records for testing"),
            alias("mock-json", "Fake JSON records from a schema").preset(&[("format", "json")]),
            alias("mock-csv", "Fake CSV rows from a schema").preset(&[("format", "csv")]),
            alias("mock-sql", "Fake SQL INSERT data").preset(&[("format", "sql")]),
        ]),
        Tool::new(
            "random-name",
            Category::Data,
            "Generate random person names, seedable, in several locales",
            params![
                int("count", "How many names", 1, 10_000).default("10"),
                choice("part", "Which part of the name", &["full", "first", "last"]).default("full"),
                choice("locale", "Name locale", &["en", "fr", "de", "it", "pt-br", "ja", "zh"]).default("en"),
                int("seed", "Seed for repeatable output; random when omitted", 0, SEED_MAX).optional(),
            ],
            random_name,
        )
        .examples(examples![
            example("Seeded full names", r##"{"count":3,"seed":1}"##).expect("Reuben Wiza\nPhilip Pollich\nCleveland Kautzer"),
            example("German first names", r##"{"count":2,"seed":1,"locale":"de","part":"first"}"##).expect("Christian\nAlexander"),
        ])
        .aliases(aliases![alias("random-name-generator", "Random person names")]),
    ]
}

#[derive(Debug, Clone, PartialEq)]
enum Kind {
    Id,
    Uuid,
    Int(i64, i64),
    Float(f64, f64),
    Price(f64, f64),
    Bool,
    Name,
    FirstName,
    LastName,
    Email,
    Username,
    Phone,
    Street,
    City,
    State,
    Country,
    CountryCode,
    Zip,
    Address,
    Latitude,
    Longitude,
    Company,
    CatchPhrase,
    Job,
    Industry,
    Department,
    Word,
    Words(usize),
    Sentence,
    Title,
    Paragraph,
    Date(i64, i64),
    DateTime(i64, i64),
    Time,
    Url,
    Domain,
    Ip,
    Color,
    Product,
    Category,
    Sku,
    Currency,
    Status(Vec<String>),
    OrderNumber,
    Total,
}

#[derive(Debug, Clone)]
struct Field {
    name: String,
    kind: Kind,
}

const TYPE_NAMES: &str = "id, uuid, int(a..b), float(a..b), price(a..b), bool, name, first_name, last_name, email, username, phone, street, city, state, country, country_code, zip, address, latitude, longitude, company, catch_phrase, job, industry, department, word, words(n), sentence, title, paragraph, date(year..year), datetime(year..year), time, url, domain, ip, color, product, category, sku, currency, enum(a|b|c), order_number, total";

fn range_args(args: &str, field: &str) -> Result<(f64, f64)> {
    let parts: Vec<&str> = if args.contains("..") {
        args.split("..").collect()
    } else {
        args.split(',').collect()
    };
    let numbers: Vec<f64> = parts
        .iter()
        .map(|part| part.trim().parse::<f64>())
        .collect::<Result<_, _>>()
        .map_err(|_| {
            invalid(format!(
                "`schema`: field `{field}` needs a range like (1..100)"
            ))
        })?;
    match numbers.as_slice() {
        [low, high] if low <= high && low.is_finite() && high.is_finite() => Ok((*low, *high)),
        _ => Err(invalid(format!(
            "`schema`: field `{field}` needs a range like (1..100) with the smaller number first"
        ))),
    }
}

fn year_days(field: &str, args: Option<&str>, default: (i64, i64)) -> Result<(i64, i64)> {
    let (from, to) = match args {
        Some(args) => {
            let (low, high) = range_args(args, field)?;
            (low as i64, high as i64)
        }
        None => default,
    };
    if !(1..=9999).contains(&from) || !(1..=9999).contains(&to) {
        return Err(invalid(format!(
            "`schema`: field `{field}` needs years between 1 and 9999"
        )));
    }
    Ok((days_from_civil(from, 1, 1), days_from_civil(to, 12, 31)))
}

fn parse_kind(field: &str, spec: &str) -> Result<Kind> {
    let spec = spec.trim();
    let (name, args) = match spec.find('(') {
        Some(open) if spec.ends_with(')') => (&spec[..open], Some(&spec[open + 1..spec.len() - 1])),
        _ => (spec, None),
    };
    let name = name.trim().to_ascii_lowercase().replace('-', "_");
    let range = |default: (f64, f64)| -> Result<(f64, f64)> {
        args.map_or(Ok(default), |args| range_args(args, field))
    };
    Ok(match name.as_str() {
        "id" | "serial" => Kind::Id,
        "uuid" | "guid" => Kind::Uuid,
        "int" | "integer" | "number" => {
            let (low, high) = range((1.0, 1000.0))?;
            Kind::Int(low as i64, high as i64)
        }
        "float" | "decimal" | "double" => {
            let (low, high) = range((0.0, 1.0))?;
            Kind::Float(low, high)
        }
        "price" | "amount" | "money" => {
            let (low, high) = range((1.0, 1000.0))?;
            Kind::Price(low, high)
        }
        "bool" | "boolean" => Kind::Bool,
        "name" | "full_name" => Kind::Name,
        "first_name" | "firstname" => Kind::FirstName,
        "last_name" | "lastname" | "surname" => Kind::LastName,
        "email" => Kind::Email,
        "username" | "user_name" => Kind::Username,
        "phone" | "phone_number" => Kind::Phone,
        "street" | "street_name" => Kind::Street,
        "city" => Kind::City,
        "state" => Kind::State,
        "country" => Kind::Country,
        "country_code" => Kind::CountryCode,
        "zip" | "zip_code" | "postcode" | "postal_code" => Kind::Zip,
        "address" => Kind::Address,
        "latitude" | "lat" => Kind::Latitude,
        "longitude" | "lng" | "lon" => Kind::Longitude,
        "company" | "company_name" => Kind::Company,
        "catch_phrase" | "slogan" => Kind::CatchPhrase,
        "job" | "job_title" => Kind::Job,
        "industry" => Kind::Industry,
        "department" => Kind::Department,
        "word" => Kind::Word,
        "words" => {
            let count = args
                .map(|args| args.trim().parse::<usize>())
                .transpose()
                .ok()
                .flatten()
                .unwrap_or(3);
            if !(1..=50).contains(&count) {
                return Err(invalid(format!(
                    "`schema`: field `{field}` takes words(1) to words(50)"
                )));
            }
            Kind::Words(count)
        }
        "sentence" | "text" => Kind::Sentence,
        "title" | "headline" => Kind::Title,
        "paragraph" => Kind::Paragraph,
        "date" => {
            let (from, to) = year_days(field, args, (2015, 2025))?;
            Kind::Date(from, to)
        }
        "datetime" | "timestamp" => {
            let (from, to) = year_days(field, args, (2020, 2025))?;
            Kind::DateTime(from, to)
        }
        "time" => Kind::Time,
        "url" | "website" => Kind::Url,
        "domain" => Kind::Domain,
        "ip" | "ipv4" => Kind::Ip,
        "color" | "colour" => Kind::Color,
        "product" | "product_name" => Kind::Product,
        "category" => Kind::Category,
        "sku" => Kind::Sku,
        "currency" => Kind::Currency,
        "enum" | "status" | "choice" | "oneof" => {
            let options: Vec<String> = args
                .unwrap_or("active|inactive|pending")
                .split(['|', ','])
                .map(|option| option.trim().to_owned())
                .filter(|option| !option.is_empty())
                .collect();
            if options.is_empty() {
                return Err(invalid(format!(
                    "`schema`: field `{field}` needs options like enum(a|b|c)"
                )));
            }
            Kind::Status(options)
        }
        "order_number" => Kind::OrderNumber,
        "total" => Kind::Total,
        other => {
            return Err(invalid(format!(
                "`schema`: field `{field}` has unknown type `{other}`; known types: {TYPE_NAMES}"
            )));
        }
    })
}

fn split_fields(schema: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut depth = 0usize;
    let mut start = 0;
    for (index, c) in schema.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            ',' | '\n' | ';' if depth == 0 => {
                parts.push(&schema[start..index]);
                start = index + 1;
            }
            _ => {}
        }
    }
    parts.push(&schema[start..]);
    parts
        .into_iter()
        .filter(|part| !part.trim().is_empty())
        .collect()
}

fn parse_schema(schema: &str) -> Result<Vec<Field>> {
    let mut fields: Vec<Field> = Vec::new();
    for part in split_fields(schema) {
        let (name, spec) = match part.split_once(':') {
            Some((name, spec)) => (name.trim(), spec.trim()),
            None => (part.trim(), part.trim()),
        };
        if name.is_empty()
            || name.chars().count() > 64
            || !name
                .chars()
                .all(|c| c.is_alphanumeric() || c == '_' || c == '-')
        {
            return Err(invalid(format!(
                "`schema`: `{name}` is not a valid field name (letters, digits, _ and -, at most 64)"
            )));
        }
        if fields.iter().any(|field| field.name == name) {
            return Err(invalid(format!("`schema`: field `{name}` appears twice")));
        }
        fields.push(Field {
            name: name.to_owned(),
            kind: parse_kind(name, spec)?,
        });
    }
    if fields.is_empty() {
        return Err(invalid("`schema` has no fields"));
    }
    if fields.len() > 200 {
        return Err(invalid("`schema` may have at most 200 fields"));
    }
    Ok(fields)
}

fn dataset_schema(dataset: &str) -> &'static str {
    match dataset {
        "orders" => {
            "id:id, order_number:order_number, customer:name, email:email, product:product, quantity:int(1..5), unit_price:price(5..300), total:total, currency:enum(USD), status:enum(pending|paid|shipped|delivered|cancelled|refunded), ordered_at:datetime"
        }
        "products" => {
            "id:id, sku:sku, name:product, category:category, price:price(2..900), currency:enum(USD), stock:int(0..500), rating:float(1..5), active:bool, created_at:datetime"
        }
        "companies" => {
            "id:id, name:company, industry:industry, catch_phrase:catch_phrase, website:url, employees:int(5..50000), founded:int(1950..2024), city:city, country:country"
        }
        "addresses" => {
            "id:id, street:address, city:city, state:state, zip:zip, country:country, country_code:country_code, latitude:latitude, longitude:longitude"
        }
        "posts" => {
            "id:id, title:title, author:name, body:paragraph, tags:words(3), likes:int(0..5000), published:bool, published_at:datetime"
        }
        "transactions" => {
            "id:uuid, type:enum(deposit|withdrawal|transfer|payment|refund), amount:price(1..5000), currency:currency, merchant:company, status:enum(completed|pending|failed), created_at:datetime"
        }
        "employees" => {
            "id:id, first_name:first_name, last_name:last_name, email:email, job_title:job, department:department, salary:int(35000..250000), hire_date:date(2005..2025), remote:bool"
        }
        _ => {
            "id:id, first_name:first_name, last_name:last_name, email:email, username:username, phone:phone, city:city, country:country, birth_date:date(1955..2006), active:bool, created_at:datetime"
        }
    }
}

const ADJECTIVES: &[&str] = &[
    "Ergonomic",
    "Rustic",
    "Sleek",
    "Handmade",
    "Practical",
    "Smart",
    "Refined",
    "Modern",
    "Compact",
    "Durable",
    "Classic",
    "Portable",
    "Premium",
    "Lightweight",
    "Vintage",
    "Eco",
];
const MATERIALS: &[&str] = &[
    "Steel", "Wooden", "Cotton", "Granite", "Rubber", "Bamboo", "Leather", "Glass", "Ceramic",
    "Wool", "Aluminum", "Linen", "Marble", "Copper",
];
const ITEMS: &[&str] = &[
    "Chair",
    "Keyboard",
    "Mouse",
    "Lamp",
    "Backpack",
    "Watch",
    "Headphones",
    "Table",
    "Shoes",
    "Jacket",
    "Bottle",
    "Mug",
    "Notebook",
    "Speaker",
    "Wallet",
    "Blanket",
    "Desk",
    "Bicycle",
    "Sunglasses",
    "Kettle",
];
const CATEGORIES: &[&str] = &[
    "Electronics",
    "Home",
    "Garden",
    "Toys",
    "Books",
    "Clothing",
    "Sports",
    "Beauty",
    "Grocery",
    "Automotive",
    "Health",
    "Outdoors",
];
const DEPARTMENTS: &[&str] = &[
    "Engineering",
    "Sales",
    "Marketing",
    "Finance",
    "Support",
    "Operations",
    "People",
    "Legal",
    "Design",
    "Product",
];
const PLACES: &[(&str, &str, &str)] = &[
    ("New York", "United States", "US"),
    ("Los Angeles", "United States", "US"),
    ("Chicago", "United States", "US"),
    ("Austin", "United States", "US"),
    ("Seattle", "United States", "US"),
    ("Toronto", "Canada", "CA"),
    ("Vancouver", "Canada", "CA"),
    ("Mexico City", "Mexico", "MX"),
    ("Sao Paulo", "Brazil", "BR"),
    ("Buenos Aires", "Argentina", "AR"),
    ("Bogota", "Colombia", "CO"),
    ("London", "United Kingdom", "GB"),
    ("Manchester", "United Kingdom", "GB"),
    ("Dublin", "Ireland", "IE"),
    ("Paris", "France", "FR"),
    ("Lyon", "France", "FR"),
    ("Berlin", "Germany", "DE"),
    ("Munich", "Germany", "DE"),
    ("Amsterdam", "Netherlands", "NL"),
    ("Madrid", "Spain", "ES"),
    ("Barcelona", "Spain", "ES"),
    ("Rome", "Italy", "IT"),
    ("Milan", "Italy", "IT"),
    ("Zurich", "Switzerland", "CH"),
    ("Stockholm", "Sweden", "SE"),
    ("Warsaw", "Poland", "PL"),
    ("Lisbon", "Portugal", "PT"),
    ("Cairo", "Egypt", "EG"),
    ("Lagos", "Nigeria", "NG"),
    ("Nairobi", "Kenya", "KE"),
    ("Cape Town", "South Africa", "ZA"),
    ("Dubai", "United Arab Emirates", "AE"),
    ("Mumbai", "India", "IN"),
    ("Bengaluru", "India", "IN"),
    ("Delhi", "India", "IN"),
    ("Singapore", "Singapore", "SG"),
    ("Tokyo", "Japan", "JP"),
    ("Osaka", "Japan", "JP"),
    ("Seoul", "South Korea", "KR"),
    ("Shanghai", "China", "CN"),
    ("Sydney", "Australia", "AU"),
    ("Melbourne", "Australia", "AU"),
    ("Auckland", "New Zealand", "NZ"),
];
const CURRENCIES: &[&str] = &["USD", "EUR", "GBP", "JPY", "INR", "CAD", "AUD", "CHF"];
const EMAIL_DOMAINS: &[&str] = &["example.com", "example.org", "example.net", "mail.example"];

fn pick<'a>(rng: &mut StdRng, items: &[&'a str]) -> &'a str {
    items[rng.random_range(0..items.len())]
}

fn ascii_slug(text: &str) -> String {
    text.chars()
        .filter_map(|c| {
            let lower = c.to_ascii_lowercase();
            if lower.is_ascii_alphanumeric() {
                Some(lower)
            } else {
                None
            }
        })
        .collect()
}

pub fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let yoe = year - era * 400;
    let month_index = (month + 9) % 12;
    let doy = (153 * month_index + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

pub fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

fn round_to(value: f64, places: i32) -> Value {
    let factor = 10f64.powi(places);
    Number::from_f64((value * factor).round() / factor).map_or(Value::Null, Value::Number)
}

struct Generator {
    rng: StdRng,
    fields: Vec<Field>,
}

impl Generator {
    fn person(&mut self, row: &Map<String, Value>) -> (String, String) {
        let from_fields = |keys: &[&str]| {
            keys.iter()
                .find_map(|key| row.get(*key).and_then(Value::as_str).map(str::to_owned))
        };
        let first = from_fields(&["first_name", "firstname"]);
        let last = from_fields(&["last_name", "lastname", "surname"]);
        if let (Some(first), Some(last)) = (first.clone(), last.clone()) {
            return (first, last);
        }
        if let Some(full) = from_fields(&["name", "full_name", "customer", "author"]) {
            let mut parts = full.split_whitespace();
            let first = parts.next().unwrap_or("user").to_owned();
            let last = parts.last().unwrap_or("").to_owned();
            return (first, last);
        }
        (
            first.unwrap_or_else(|| FirstName(EN).fake_with_rng::<String, _>(&mut self.rng)),
            last.unwrap_or_else(|| LastName(EN).fake_with_rng::<String, _>(&mut self.rng)),
        )
    }

    fn value(&mut self, kind: &Kind, index: usize, row: &Map<String, Value>) -> Value {
        let rng = &mut self.rng;
        match kind {
            Kind::Id => json!(index + 1),
            Kind::Uuid => {
                let mut bytes = [0u8; 16];
                rng.fill_bytes(&mut bytes);
                bytes[6] = (bytes[6] & 0x0f) | 0x40;
                bytes[8] = (bytes[8] & 0x3f) | 0x80;
                let hex = bytes.iter().fold(String::new(), |mut hex, byte| {
                    let _ = write!(hex, "{byte:02x}");
                    hex
                });
                json!(format!(
                    "{}-{}-{}-{}-{}",
                    &hex[0..8],
                    &hex[8..12],
                    &hex[12..16],
                    &hex[16..20],
                    &hex[20..32]
                ))
            }
            Kind::Int(low, high) => json!(rng.random_range(*low..=*high)),
            Kind::Float(low, high) | Kind::Price(low, high) => {
                round_to(rng.random_range(*low..=*high), 2)
            }
            Kind::Bool => json!(rng.random_bool(0.5)),
            Kind::Name => json!(Name(EN).fake_with_rng::<String, _>(rng)),
            Kind::FirstName => json!(FirstName(EN).fake_with_rng::<String, _>(rng)),
            Kind::LastName => json!(LastName(EN).fake_with_rng::<String, _>(rng)),
            Kind::Email => {
                let (first, last) = self.person(row);
                let rng = &mut self.rng;
                let local = match (ascii_slug(&first), ascii_slug(&last)) {
                    (f, l) if !f.is_empty() && !l.is_empty() => format!("{f}.{l}"),
                    (f, _) if !f.is_empty() => f,
                    _ => format!("user{}", rng.random_range(100..100_000)),
                };
                let suffix = if rng.random_bool(0.3) {
                    rng.random_range(1..100).to_string()
                } else {
                    String::new()
                };
                json!(format!("{local}{suffix}@{}", pick(rng, EMAIL_DOMAINS)))
            }
            Kind::Username => {
                let (first, last) = self.person(row);
                let rng = &mut self.rng;
                let first = ascii_slug(&first);
                let last = ascii_slug(&last);
                let initial = first.chars().next().map_or_else(String::new, String::from);
                json!(format!("{initial}{last}{}", rng.random_range(1..1000)))
            }
            Kind::Phone => json!(PhoneNumber(EN).fake_with_rng::<String, _>(rng)),
            Kind::Street => json!(StreetName(EN).fake_with_rng::<String, _>(rng)),
            Kind::City => json!(PLACES[rng.random_range(0..PLACES.len())].0),
            Kind::State => json!(StateName(EN).fake_with_rng::<String, _>(rng)),
            Kind::Country | Kind::CountryCode => {
                let place = row
                    .get("city")
                    .and_then(Value::as_str)
                    .and_then(|city| PLACES.iter().find(|place| place.0 == city))
                    .copied()
                    .unwrap_or_else(|| PLACES[rng.random_range(0..PLACES.len())]);
                if *kind == Kind::Country {
                    json!(place.1)
                } else {
                    json!(place.2)
                }
            }
            Kind::Zip => json!(ZipCode(EN).fake_with_rng::<String, _>(rng)),
            Kind::Address => {
                let number = BuildingNumber(EN).fake_with_rng::<String, _>(rng);
                let street = StreetName(EN).fake_with_rng::<String, _>(rng);
                json!(format!("{number} {street}"))
            }
            Kind::Latitude => round_to(rng.random_range(-90.0..=90.0), 6),
            Kind::Longitude => round_to(rng.random_range(-180.0..=180.0), 6),
            Kind::Company => json!(CompanyName(EN).fake_with_rng::<String, _>(rng)),
            Kind::CatchPhrase => json!(CatchPhrase(EN).fake_with_rng::<String, _>(rng)),
            Kind::Job => json!(JobTitle(EN).fake_with_rng::<String, _>(rng)),
            Kind::Industry => json!(Industry(EN).fake_with_rng::<String, _>(rng)),
            Kind::Department => json!(pick(rng, DEPARTMENTS)),
            Kind::Word => json!(Word(EN).fake_with_rng::<String, _>(rng)),
            Kind::Words(count) => {
                let words: Vec<String> = (0..*count)
                    .map(|_| Word(EN).fake_with_rng::<String, _>(rng))
                    .collect();
                json!(words.join(" "))
            }
            Kind::Sentence => json!(Sentence(EN, 5..12).fake_with_rng::<String, _>(rng)),
            Kind::Title => {
                let words: Vec<String> = (0..rng.random_range(3..7))
                    .map(|_| Word(EN).fake_with_rng::<String, _>(rng))
                    .collect();
                json!(words.join(" ").to_upper_camel_case_words())
            }
            Kind::Paragraph => json!(Paragraph(EN, 3..6).fake_with_rng::<String, _>(rng)),
            Kind::Date(from, to) => {
                let (year, month, day) = civil_from_days(rng.random_range(*from..=*to));
                json!(format!("{year:04}-{month:02}-{day:02}"))
            }
            Kind::DateTime(from, to) => {
                let (year, month, day) = civil_from_days(rng.random_range(*from..=*to));
                let seconds = rng.random_range(0..86_400);
                json!(format!(
                    "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
                    seconds / 3600,
                    seconds / 60 % 60,
                    seconds % 60
                ))
            }
            Kind::Time => {
                let seconds = rng.random_range(0..86_400);
                json!(format!(
                    "{:02}:{:02}:{:02}",
                    seconds / 3600,
                    seconds / 60 % 60,
                    seconds % 60
                ))
            }
            Kind::Url | Kind::Domain => {
                let base = ["company", "name", "merchant"]
                    .iter()
                    .find_map(|key| row.get(*key).and_then(Value::as_str))
                    .map(ascii_slug)
                    .filter(|slug| !slug.is_empty())
                    .unwrap_or_else(|| ascii_slug(&Word(EN).fake_with_rng::<String, _>(rng)));
                let domain = format!("{base}.example");
                if *kind == Kind::Url {
                    json!(format!("https://www.{domain}"))
                } else {
                    json!(domain)
                }
            }
            Kind::Ip => json!(IPv4(EN).fake_with_rng::<String, _>(rng)),
            Kind::Color => json!(format!("#{:06x}", rng.random_range(0..0x0100_0000))),
            Kind::Product => json!(format!(
                "{} {} {}",
                pick(rng, ADJECTIVES),
                pick(rng, MATERIALS),
                pick(rng, ITEMS)
            )),
            Kind::Category => json!(pick(rng, CATEGORIES)),
            Kind::Sku => json!(format!(
                "SKU-{}{:05}",
                (b'A' + rng.random_range(0..26)) as char,
                rng.random_range(0..100_000)
            )),
            Kind::Currency => json!(pick(rng, CURRENCIES)),
            Kind::Status(options) => json!(options[rng.random_range(0..options.len())]),
            Kind::OrderNumber => json!(format!("ORD-{:06}", 100_000 + index)),
            Kind::Total => {
                let quantity = ["quantity", "qty"]
                    .iter()
                    .find_map(|key| row.get(*key).and_then(Value::as_f64));
                let price = ["unit_price", "price"]
                    .iter()
                    .find_map(|key| row.get(*key).and_then(Value::as_f64));
                match (quantity, price) {
                    (Some(quantity), Some(price)) => round_to(quantity * price, 2),
                    _ => round_to(rng.random_range(5.0..=2000.0), 2),
                }
            }
        }
    }

    fn row(&mut self, index: usize) -> Value {
        let fields = std::mem::take(&mut self.fields);
        let mut row = Map::with_capacity(fields.len());
        for field in &fields {
            let value = self.value(&field.kind, index, &row);
            drop(row.insert(field.name.clone(), value));
        }
        self.fields = fields;
        Value::Object(row)
    }
}

trait TitleWords {
    fn to_upper_camel_case_words(&self) -> String;
}

impl TitleWords for String {
    fn to_upper_camel_case_words(&self) -> String {
        self.split(' ')
            .map(|word| {
                let mut chars = word.chars();
                chars.next().map_or_else(String::new, |first| {
                    first.to_uppercase().collect::<String>() + chars.as_str()
                })
            })
            .collect::<Vec<_>>()
            .join(" ")
    }
}

fn seed(args: &Args) -> u64 {
    args.opt_int("seed")
        .and_then(|seed| u64::try_from(seed).ok())
        .unwrap_or_else(|| rand::rng().random_range(0..1u64 << 32))
}

fn sql_column(kind: &Kind) -> ColumnType {
    match kind {
        Kind::Id => ColumnType::Integer,
        Kind::Int(low, high) => {
            if i32::try_from(*low).is_ok() && i32::try_from(*high).is_ok() {
                ColumnType::Integer
            } else {
                ColumnType::BigInteger
            }
        }
        Kind::Float(..) | Kind::Price(..) | Kind::Latitude | Kind::Longitude | Kind::Total => {
            ColumnType::Real
        }
        Kind::Bool => ColumnType::Boolean,
        Kind::Date(..) => ColumnType::Date,
        Kind::DateTime(..) => ColumnType::Timestamp,
        Kind::Status(options) => {
            let values: Vec<Value> = options.iter().map(|option| json!(option)).collect();
            column_type(&values.iter().collect::<Vec<_>>())
        }
        _ => ColumnType::Text,
    }
}

fn singular_name(dataset: &str) -> String {
    let base = match dataset {
        "companies" => "company".to_owned(),
        "addresses" => "address".to_owned(),
        other => other.strip_suffix('s').unwrap_or(other).to_owned(),
    };
    base.to_upper_camel_case()
}

fn mock_data(args: &Args) -> Result<Output> {
    let dataset = args.str("dataset")?;
    let custom = args.opt_str("schema");
    let fields = parse_schema(custom.unwrap_or_else(|| dataset_schema(dataset)))?;
    let headers: Vec<String> = fields.iter().map(|field| field.name.clone()).collect();
    let count = args.usize("count")?;
    let seed = seed(args);
    let name = if custom.is_some() { "records" } else { dataset };
    let format = args.str("format")?;
    let ext = match format {
        "ndjson" => "ndjson",
        "csv" => "csv",
        "sql" => "sql",
        "typescript" => "ts",
        _ => "json",
    };
    let facts = json!({ "records": count, "fields": headers, "seed": seed });
    let mut generator = Generator {
        rng: StdRng::seed_from_u64(seed),
        fields,
    };
    stream(args, name, ext, |sink| {
        match format {
            "ndjson" => {
                for index in 0..count {
                    if index > 0 {
                        sink.write_all(b"\n")?;
                    }
                    serde_json::to_writer(&mut *sink, &generator.row(index))?;
                }
            }
            "csv" => {
                let mut writer = csv::WriterBuilder::new().from_writer(&mut *sink);
                writer
                    .write_record(&headers)
                    .context("failed to write CSV")?;
                for index in 0..count {
                    let row = generator.row(index);
                    writer
                        .write_record(headers.iter().map(|key| cell_text(&row[key])))
                        .context("failed to write CSV")?;
                }
                writer.flush().context("failed to write CSV")?;
            }
            "sql" => {
                let dialect = args.str("dialect")?;
                let table_name = args.opt_str("table").unwrap_or(name);
                let options = InsertOptions {
                    table: table_name,
                    dialect,
                    batch: 500,
                    create: true,
                };
                let columns = column_names(&headers, dialect);
                let definitions: Vec<(String, ColumnType, bool)> = columns
                    .iter()
                    .zip(&generator.fields)
                    .map(|(column, field)| (column.clone(), sql_column(&field.kind), true))
                    .collect();
                let mut writer = InsertWriter::new(table_name, &columns, &options);
                writer.statement(sink, &create_table(table_name, &definitions, dialect))?;
                for index in 0..count {
                    let row = generator.row(index);
                    let values: Vec<Value> = headers.iter().map(|key| row[key].clone()).collect();
                    writer.row(sink, &values)?;
                }
                writer.close(sink)?;
            }
            "typescript" => {
                let type_name = singular_name(name);
                let first = generator.row(0);
                let declaration =
                    typescript(std::slice::from_ref(&first), &type_name, "interface", true);
                write!(
                    sink,
                    "{declaration}\n\nexport const {}: {type_name}[] = ",
                    name.to_lower_camel_case()
                )?;
                let mut writer = ArrayWriter::new(Some("  "));
                writer.item(sink, &first)?;
                for index in 1..count {
                    writer.item(sink, &generator.row(index))?;
                }
                writer.finish(sink)?;
                sink.write_all(b";")?;
            }
            _ => {
                let mut writer = ArrayWriter::new(Some("  "));
                for index in 0..count {
                    writer.item(sink, &generator.row(index))?;
                }
                writer.finish(sink)?;
            }
        }
        Ok(facts)
    })
}

fn names_in<L: Data + Copy>(locale: L, part: &str, count: usize, rng: &mut StdRng) -> Vec<String> {
    (0..count)
        .map(|_| match part {
            "first" => FirstName(locale).fake_with_rng::<String, _>(rng),
            "last" => LastName(locale).fake_with_rng::<String, _>(rng),
            _ => Name(locale).fake_with_rng::<String, _>(rng),
        })
        .collect()
}

fn random_name(args: &Args) -> Result<Output> {
    let count = args.usize("count")?;
    let part = args.str("part")?;
    let seed = seed(args);
    let mut rng = StdRng::seed_from_u64(seed);
    let names = match args.str("locale")? {
        "fr" => names_in(FR_FR, part, count, &mut rng),
        "de" => names_in(DE_DE, part, count, &mut rng),
        "it" => names_in(IT_IT, part, count, &mut rng),
        "pt-br" => names_in(PT_BR, part, count, &mut rng),
        "ja" => names_in(JA_JP, part, count, &mut rng),
        "zh" => names_in(ZH_CN, part, count, &mut rng),
        _ => names_in(EN, part, count, &mut rng),
    };
    Ok(Output::with(
        names.join("\n"),
        json!({ "names": names, "seed": seed }),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::data::table;

    fn run(name: &str, args: Value) -> Result<Output> {
        crate::tools::data::run_tool(name, args)
    }

    #[test]
    fn civil_dates_round_trip() {
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(days_from_civil(2000, 3, 1), 11_017);
        for days in [-1_000_000, -1, 0, 59, 11_016, 20_000, 2_932_896] {
            let (y, m, d) = civil_from_days(days);
            assert_eq!(days_from_civil(y, m, d), days);
        }
        assert_eq!(civil_from_days(19_782), (2024, 2, 29));
    }

    #[test]
    fn seeded_output_is_deterministic() {
        for dataset in DATASETS {
            let a = run(
                "mock-data",
                json!({ "dataset": dataset, "count": 25, "seed": 42 }),
            )
            .unwrap();
            let b = run(
                "mock-data",
                json!({ "dataset": dataset, "count": 25, "seed": 42 }),
            )
            .unwrap();
            let c = run(
                "mock-data",
                json!({ "dataset": dataset, "count": 25, "seed": 43 }),
            )
            .unwrap();
            assert_eq!(a.text, b.text);
            assert_ne!(a.text, c.text);
            let rows: Vec<Value> = serde_json::from_str(&a.text).unwrap();
            assert_eq!(rows.len(), 25);
        }
    }

    #[test]
    fn users_are_consistent() {
        let output = run("mock-data", json!({ "count": 50, "seed": 7 })).unwrap();
        let rows: Vec<Value> = serde_json::from_str(&output.text).unwrap();
        for (index, row) in rows.iter().enumerate() {
            assert_eq!(row["id"], index + 1);
            let email = row["email"].as_str().unwrap();
            let first = ascii_slug(row["first_name"].as_str().unwrap());
            assert!(email.starts_with(&first), "{email} vs {first}");
            assert!(email.contains("@example") || email.ends_with("@mail.example"));
            let birth = row["birth_date"].as_str().unwrap();
            let year: i64 = birth[..4].parse().unwrap();
            assert!((1955..=2006).contains(&year));
        }
        let orders = run(
            "mock-data",
            json!({ "dataset": "orders", "count": 20, "seed": 1 }),
        )
        .unwrap();
        for row in serde_json::from_str::<Vec<Value>>(&orders.text).unwrap() {
            let expected =
                (row["quantity"].as_f64().unwrap() * row["unit_price"].as_f64().unwrap() * 100.0)
                    .round()
                    / 100.0;
            assert_eq!(row["total"].as_f64().unwrap(), expected);
        }
    }

    #[test]
    fn custom_schema_and_formats() {
        let schema =
            "id:id, age:int(18..20), plan:enum(free|pro), score:float(0..1), when:date(2024..2024)";
        let csv = run(
            "mock-csv",
            json!({ "schema": schema, "count": 30, "seed": 3 }),
        )
        .unwrap();
        let table = table::parse(&csv.text, b',', true).unwrap();
        assert_eq!(table.headers, vec!["id", "age", "plan", "score", "when"]);
        assert_eq!(table.rows.len(), 30);
        for row in &table.rows {
            assert!(["18", "19", "20"].contains(&row[1].as_str()));
            assert!(["free", "pro"].contains(&row[2].as_str()));
            assert!(row[4].starts_with("2024-"));
        }
        let sql = run("mock-data", json!({ "schema": "id:id, name:name", "count": 2, "seed": 3, "format": "sql", "dialect": "mysql", "table": "people" })).unwrap();
        assert!(sql.text.starts_with("CREATE TABLE `people` (\n  `id` INT NOT NULL,\n  `name` TEXT NOT NULL\n);\n\nINSERT INTO `people` (`id`, `name`) VALUES\n  (1, '"));
        let ts = run(
            "mock-data",
            json!({ "dataset": "products", "count": 2, "seed": 3, "format": "typescript" }),
        )
        .unwrap();
        assert!(
            ts.text
                .starts_with("export interface Product {\n  id: number;\n  sku: string;")
        );
        assert!(ts.text.contains("export const products: Product[] = ["));
        let bad = run("mock-data", json!({ "schema": "id:id, x:wat" })).unwrap_err();
        assert!(
            bad.to_string()
                .starts_with("`schema`: field `x` has unknown type `wat`")
        );
        let range = run("mock-data", json!({ "schema": "x:int(9..1)" })).unwrap_err();
        assert!(range.downcast_ref::<crate::spec::Invalid>().is_some());
    }

    #[test]
    fn random_names() {
        let a = run("random-name", json!({ "count": 5, "seed": 9 })).unwrap();
        let b = run("random-name", json!({ "count": 5, "seed": 9 })).unwrap();
        assert_eq!(a.text, b.text);
        assert_eq!(a.text.lines().count(), 5);
        assert!(
            a.text
                .lines()
                .all(|line| line.split_whitespace().count() >= 2)
        );
        let first = run(
            "random-name",
            json!({ "count": 3, "seed": 9, "part": "first", "locale": "de" }),
        )
        .unwrap();
        assert!(first.text.lines().all(|line| !line.is_empty()));
    }

    #[test]
    fn streams_identically_to_files() {
        let dir = tempfile::tempdir().unwrap();
        for format in ["json", "ndjson", "csv", "sql", "typescript"] {
            let path = dir.path().join(format!("out.{format}"));
            let printed = run(
                "mock-data",
                json!({ "dataset": "orders", "count": 1200, "seed": 5, "format": format }),
            )
            .unwrap();
            let written = run(
                "mock-data",
                json!({ "dataset": "orders", "count": 1200, "seed": 5, "format": format, "output": path.display().to_string() }),
            )
            .unwrap();
            assert!(written.text.starts_with("Wrote "), "{}", written.text);
            let body = std::fs::read_to_string(&path).unwrap();
            assert_eq!(
                body.trim_end_matches('\n'),
                printed.text.trim_end_matches('\n'),
                "{format}"
            );
            assert!(body.ends_with('\n'));
        }
        let json_rows: Vec<Value> = serde_json::from_str(
            &run("mock-data", json!({ "count": 3, "seed": 2 }))
                .unwrap()
                .text,
        )
        .unwrap();
        let pretty = serde_json::to_string_pretty(&json_rows).unwrap();
        assert_eq!(
            run("mock-data", json!({ "count": 3, "seed": 2 }))
                .unwrap()
                .text,
            pretty
        );
    }

    #[test]
    fn sql_batches_and_static_types() {
        let sql = run(
            "mock-data",
            json!({ "schema": "id:id, big:int(0..9999999999), when:date(2020..2020), at:datetime, state:enum(2024-01-01|2024-02-01), ok:bool, p:price", "count": 501, "seed": 1, "format": "sql" }),
        )
        .unwrap();
        assert!(
            sql.text.starts_with("CREATE TABLE \"records\" (\n  \"id\" INTEGER NOT NULL,\n  \"big\" BIGINT NOT NULL,\n  \"when\" DATE NOT NULL,\n  \"at\" TIMESTAMP NOT NULL,\n  \"state\" DATE NOT NULL,\n  \"ok\" BOOLEAN NOT NULL,\n  \"p\" DOUBLE PRECISION NOT NULL\n);\n\nINSERT INTO \"records\""),
            "{}",
            &sql.text[..400]
        );
        assert_eq!(sql.text.matches("INSERT INTO").count(), 2);
        assert!(sql.text.ends_with(");"));
    }

    #[test]
    fn typescript_streams_after_the_interface() {
        let ts = run(
            "mock-data",
            json!({ "schema": "id:id, name:name", "count": 2, "seed": 4, "format": "typescript" }),
        )
        .unwrap();
        assert!(
            ts.text.starts_with("export interface Record {\n  id: number;\n  name: string;\n}\n\nexport const records: Record[] = [\n  {\n    \"id\": 1,"),
            "{}",
            ts.text
        );
        assert!(ts.text.ends_with("  }\n];"));
    }
}
