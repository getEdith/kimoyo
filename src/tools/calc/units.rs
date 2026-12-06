use anyhow::Result;
use serde_json::{Value, json};

use super::{bad, clean, num, table};
use crate::output::Output;
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, choice, float, short};
use crate::{aliases, examples, params};

#[derive(Debug, Clone, Copy)]
enum Conv {
    Linear(f64),
    Inverse(f64),
    Celsius,
    Fahrenheit,
    Kelvin,
    Rankine,
}

#[derive(Debug, Clone, Copy)]
struct Unit {
    symbol: &'static str,
    name: &'static str,
    aliases: &'static [&'static str],
    conv: Conv,
}

const fn u(
    symbol: &'static str,
    name: &'static str,
    aliases: &'static [&'static str],
    factor: f64,
) -> Unit {
    Unit {
        symbol,
        name,
        aliases,
        conv: Conv::Linear(factor),
    }
}

const fn special(
    symbol: &'static str,
    name: &'static str,
    aliases: &'static [&'static str],
    conv: Conv,
) -> Unit {
    Unit {
        symbol,
        name,
        aliases,
        conv,
    }
}

struct Quantity {
    key: &'static str,
    label: &'static str,
    signed: bool,
    units: &'static [Unit],
}

const LENGTH: &[Unit] = &[
    u("m", "meter", &["meter", "meters", "metre", "metres"], 1.0),
    u(
        "km",
        "kilometer",
        &["kilometer", "kilometers", "kilometre", "kilometres"],
        1000.0,
    ),
    u(
        "cm",
        "centimeter",
        &["centimeter", "centimeters", "centimetre", "centimetres"],
        0.01,
    ),
    u(
        "mm",
        "millimeter",
        &["millimeter", "millimeters", "millimetre", "millimetres"],
        0.001,
    ),
    u(
        "um",
        "micrometer",
        &["micrometer", "micrometers", "micron", "microns"],
        1e-6,
    ),
    u(
        "nm",
        "nanometer",
        &["nanometer", "nanometers", "nanometre", "nanometres"],
        1e-9,
    ),
    u("mi", "mile", &["mile", "miles"], 1609.344),
    u("yd", "yard", &["yard", "yards"], 0.9144),
    u("ft", "foot", &["foot", "feet", "'"], 0.3048),
    u("in", "inch", &["inch", "inches", "\""], 0.0254),
    u(
        "nmi",
        "nautical mile",
        &["nautical mile", "nautical miles", "nautical-mile"],
        1852.0,
    ),
    u(
        "au",
        "astronomical unit",
        &["astronomical unit", "astronomical units"],
        149_597_870_700.0,
    ),
    u(
        "ly",
        "light year",
        &["light year", "light years", "light-year", "light-years"],
        9_460_730_472_580_800.0,
    ),
];

const MASS: &[Unit] = &[
    u(
        "kg",
        "kilogram",
        &["kilogram", "kilograms", "kilo", "kilos", "kgs"],
        1.0,
    ),
    u("g", "gram", &["gram", "grams", "gr."], 0.001),
    u("mg", "milligram", &["milligram", "milligrams"], 1e-6),
    u("ug", "microgram", &["microgram", "micrograms", "mcg"], 1e-9),
    u(
        "t",
        "tonne",
        &["tonne", "tonnes", "metric ton", "metric tons"],
        1000.0,
    ),
    u("lb", "pound", &["pound", "pounds", "lbs"], 0.453_592_37),
    u("oz", "ounce", &["ounce", "ounces"], 0.028_349_523_125),
    u("st", "stone", &["stone", "stones"], 6.350_293_18),
    u(
        "ton",
        "short ton",
        &["short ton", "short tons", "us ton", "tons"],
        907.184_74,
    ),
    u(
        "long-ton",
        "long ton",
        &["long ton", "long tons", "uk ton", "imperial ton"],
        1_016.046_908_8,
    ),
    u("ct", "carat", &["carat", "carats"], 0.0002),
    u("gr", "grain", &["grain", "grains"], 0.000_064_798_91),
];

const TEMPERATURE: &[Unit] = &[
    special(
        "C",
        "Celsius",
        &["celsius", "centigrade", "degc"],
        Conv::Celsius,
    ),
    special("F", "Fahrenheit", &["fahrenheit", "degf"], Conv::Fahrenheit),
    special("K", "Kelvin", &["kelvin", "kelvins"], Conv::Kelvin),
    special("R", "Rankine", &["rankine"], Conv::Rankine),
];

const SPEED: &[Unit] = &[
    u(
        "m/s",
        "meter per second",
        &["mps", "meters per second", "metres per second"],
        1.0,
    ),
    u(
        "km/h",
        "kilometer per hour",
        &[
            "kph",
            "kmh",
            "km/hr",
            "kmph",
            "kilometers per hour",
            "kilometres per hour",
        ],
        1.0 / 3.6,
    ),
    u(
        "mph",
        "mile per hour",
        &["mi/h", "miles per hour"],
        0.447_04,
    ),
    u(
        "kn",
        "knot",
        &["knot", "knots", "kt", "kts"],
        1852.0 / 3600.0,
    ),
    u(
        "ft/s",
        "foot per second",
        &["fps", "feet per second"],
        0.3048,
    ),
];

const AREA: &[Unit] = &[
    u(
        "m2",
        "square meter",
        &[
            "sq m",
            "sqm",
            "square meter",
            "square meters",
            "square metre",
            "square metres",
        ],
        1.0,
    ),
    u(
        "km2",
        "square kilometer",
        &["sq km", "square kilometer", "square kilometers"],
        1e6,
    ),
    u(
        "cm2",
        "square centimeter",
        &["sq cm", "square centimeter", "square centimeters"],
        1e-4,
    ),
    u(
        "mm2",
        "square millimeter",
        &["sq mm", "square millimeter", "square millimeters"],
        1e-6,
    ),
    u("ha", "hectare", &["hectare", "hectares"], 10_000.0),
    u("acre", "acre", &["acres", "ac"], 4_046.856_422_4),
    u(
        "ft2",
        "square foot",
        &["sq ft", "sqft", "square foot", "square feet"],
        0.092_903_04,
    ),
    u(
        "in2",
        "square inch",
        &["sq in", "square inch", "square inches"],
        0.000_645_16,
    ),
    u(
        "yd2",
        "square yard",
        &["sq yd", "square yard", "square yards"],
        0.836_127_36,
    ),
    u(
        "mi2",
        "square mile",
        &["sq mi", "square mile", "square miles"],
        2_589_988.110_336,
    ),
];

const VOLUME: &[Unit] = &[
    u(
        "L",
        "liter",
        &["l", "liter", "liters", "litre", "litres"],
        1.0,
    ),
    u(
        "mL",
        "milliliter",
        &[
            "ml",
            "milliliter",
            "milliliters",
            "millilitre",
            "millilitres",
        ],
        0.001,
    ),
    u(
        "m3",
        "cubic meter",
        &[
            "cbm",
            "cubic meter",
            "cubic meters",
            "cubic metre",
            "cubic metres",
        ],
        1000.0,
    ),
    u(
        "cm3",
        "cubic centimeter",
        &["cc", "cubic centimeter", "cubic centimeters"],
        0.001,
    ),
    u(
        "gal",
        "US gallon",
        &["gallon", "gallons", "us gal", "us gallon", "us gallons"],
        3.785_411_784,
    ),
    u(
        "imp-gal",
        "imperial gallon",
        &[
            "imperial gallon",
            "imperial gallons",
            "uk gallon",
            "uk gallons",
            "imp gal",
        ],
        4.546_09,
    ),
    u(
        "qt",
        "US quart",
        &["quart", "quarts", "us quart"],
        0.946_352_946,
    ),
    u(
        "pt",
        "US pint",
        &["pint", "pints", "us pint"],
        0.473_176_473,
    ),
    u(
        "imp-pt",
        "imperial pint",
        &["imperial pint", "uk pint", "uk pints"],
        0.568_261_25,
    ),
    u("cup", "US cup", &["cups", "us cup"], 0.236_588_236_5),
    u(
        "floz",
        "US fluid ounce",
        &["fl oz", "fl-oz", "fluid ounce", "fluid ounces"],
        0.029_573_529_562_5,
    ),
    u(
        "imp-floz",
        "imperial fluid ounce",
        &["uk fl oz", "imperial fluid ounce"],
        0.028_413_062_5,
    ),
    u(
        "tbsp",
        "tablespoon",
        &["tablespoon", "tablespoons"],
        0.014_786_764_781_25,
    ),
    u(
        "tsp",
        "teaspoon",
        &["teaspoon", "teaspoons"],
        0.004_928_921_593_75,
    ),
    u(
        "ft3",
        "cubic foot",
        &["cu ft", "cubic foot", "cubic feet"],
        28.316_846_592,
    ),
    u(
        "in3",
        "cubic inch",
        &["cu in", "cubic inch", "cubic inches"],
        0.016_387_064,
    ),
];

const DATA: &[Unit] = &[
    u("B", "byte", &["byte", "bytes"], 1.0),
    u("kB", "kilobyte", &["KB", "kilobyte", "kilobytes"], 1e3),
    u("MB", "megabyte", &["megabyte", "megabytes"], 1e6),
    u("GB", "gigabyte", &["gigabyte", "gigabytes"], 1e9),
    u("TB", "terabyte", &["terabyte", "terabytes"], 1e12),
    u("PB", "petabyte", &["petabyte", "petabytes"], 1e15),
    u("EB", "exabyte", &["exabyte", "exabytes"], 1e18),
    u("KiB", "kibibyte", &["kibibyte", "kibibytes"], 1024.0),
    u("MiB", "mebibyte", &["mebibyte", "mebibytes"], 1_048_576.0),
    u(
        "GiB",
        "gibibyte",
        &["gibibyte", "gibibytes"],
        1_073_741_824.0,
    ),
    u(
        "TiB",
        "tebibyte",
        &["tebibyte", "tebibytes"],
        1_099_511_627_776.0,
    ),
    u(
        "PiB",
        "pebibyte",
        &["pebibyte", "pebibytes"],
        1_125_899_906_842_624.0,
    ),
    u(
        "EiB",
        "exbibyte",
        &["exbibyte", "exbibytes"],
        1_152_921_504_606_846_976.0,
    ),
    u("b", "bit", &["bit", "bits"], 0.125),
    u("kbit", "kilobit", &["Kb", "kilobit", "kilobits"], 125.0),
    u("Mbit", "megabit", &["Mb", "megabit", "megabits"], 125_000.0),
    u(
        "Gbit",
        "gigabit",
        &["Gb", "gigabit", "gigabits"],
        125_000_000.0,
    ),
    u(
        "Tbit",
        "terabit",
        &["Tb", "terabit", "terabits"],
        125_000_000_000.0,
    ),
    u("Kibit", "kibibit", &["kibibit", "kibibits"], 128.0),
    u("Mibit", "mebibit", &["mebibit", "mebibits"], 131_072.0),
    u("Gibit", "gibibit", &["gibibit", "gibibits"], 134_217_728.0),
];

const TIME: &[Unit] = &[
    u("ns", "nanosecond", &["nanosecond", "nanoseconds"], 1e-9),
    u("us", "microsecond", &["microsecond", "microseconds"], 1e-6),
    u("ms", "millisecond", &["millisecond", "milliseconds"], 1e-3),
    u("s", "second", &["sec", "secs", "second", "seconds"], 1.0),
    u("min", "minute", &["mins", "minute", "minutes"], 60.0),
    u("h", "hour", &["hr", "hrs", "hour", "hours"], 3600.0),
    u("d", "day", &["day", "days"], 86_400.0),
    u("wk", "week", &["w", "week", "weeks"], 604_800.0),
    u("mo", "month (average)", &["month", "months"], 2_629_746.0),
    u(
        "yr",
        "year (average Gregorian)",
        &["y", "year", "years"],
        31_556_952.0,
    ),
    u("decade", "decade", &["decades"], 315_569_520.0),
    u("century", "century", &["centuries"], 3_155_695_200.0),
];

const PRESSURE: &[Unit] = &[
    u("Pa", "pascal", &["pascal", "pascals"], 1.0),
    u(
        "hPa",
        "hectopascal",
        &["hectopascal", "hectopascals"],
        100.0,
    ),
    u("kPa", "kilopascal", &["kilopascal", "kilopascals"], 1000.0),
    u("MPa", "megapascal", &["megapascal", "megapascals"], 1e6),
    u("bar", "bar", &["bars"], 100_000.0),
    u("mbar", "millibar", &["millibar", "millibars"], 100.0),
    u(
        "atm",
        "standard atmosphere",
        &["atmosphere", "atmospheres"],
        101_325.0,
    ),
    u(
        "psi",
        "pound per square inch",
        &["lbf/in2"],
        6_894.757_293_168_361,
    ),
    u("mmHg", "millimeter of mercury", &["mm hg"], 133.322_387_415),
    u("inHg", "inch of mercury", &["in hg"], 3_386.388_640_341),
    u("torr", "torr", &["torrs"], 101_325.0 / 760.0),
];

const ENERGY: &[Unit] = &[
    u("J", "joule", &["joule", "joules"], 1.0),
    u("kJ", "kilojoule", &["kilojoule", "kilojoules"], 1e3),
    u("MJ", "megajoule", &["megajoule", "megajoules"], 1e6),
    u("cal", "calorie", &["calorie", "calories"], 4.184),
    u(
        "kcal",
        "kilocalorie",
        &["Cal", "kilocalorie", "kilocalories"],
        4184.0,
    ),
    u("Wh", "watt hour", &["watt hour", "watt hours"], 3600.0),
    u(
        "kWh",
        "kilowatt hour",
        &["kilowatt hour", "kilowatt hours"],
        3.6e6,
    ),
    u(
        "MWh",
        "megawatt hour",
        &["megawatt hour", "megawatt hours"],
        3.6e9,
    ),
    u(
        "BTU",
        "British thermal unit",
        &["btu", "btus"],
        1_055.055_852_62,
    ),
    u("therm", "therm", &["therms"], 105_505_585.262),
    u(
        "eV",
        "electronvolt",
        &["electronvolt", "electronvolts"],
        1.602_176_634e-19,
    ),
    u(
        "ft-lbf",
        "foot-pound",
        &["foot-pound", "foot-pounds", "ft lbf"],
        1.355_817_948_331_400_4,
    ),
];

const POWER: &[Unit] = &[
    u("W", "watt", &["watt", "watts"], 1.0),
    u("mW", "milliwatt", &["milliwatt", "milliwatts"], 1e-3),
    u("kW", "kilowatt", &["kilowatt", "kilowatts"], 1e3),
    u("MW", "megawatt", &["megawatt", "megawatts"], 1e6),
    u("GW", "gigawatt", &["gigawatt", "gigawatts"], 1e9),
    u(
        "hp",
        "mechanical horsepower",
        &["horsepower", "bhp"],
        745.699_871_582_270_2,
    ),
    u(
        "PS",
        "metric horsepower",
        &["metric horsepower", "cv"],
        735.498_75,
    ),
    u(
        "BTU/h",
        "BTU per hour",
        &["btu/hr", "btuh"],
        0.293_071_070_172_222,
    ),
    u(
        "kcal/h",
        "kilocalorie per hour",
        &["kcal/hr"],
        4184.0 / 3600.0,
    ),
];

const DATA_RATE: &[Unit] = &[
    u("bps", "bit per second", &["bit/s", "b/s"], 1.0),
    u(
        "kbps",
        "kilobit per second",
        &["kbit/s", "kb/s", "Kbps"],
        1e3,
    ),
    u("Mbps", "megabit per second", &["Mbit/s", "Mb/s"], 1e6),
    u("Gbps", "gigabit per second", &["Gbit/s", "Gb/s"], 1e9),
    u("Tbps", "terabit per second", &["Tbit/s", "Tb/s"], 1e12),
    u("B/s", "byte per second", &["Bps", "byte/s"], 8.0),
    u(
        "kB/s",
        "kilobyte per second",
        &["KB/s", "kBps", "KBps"],
        8e3,
    ),
    u("MB/s", "megabyte per second", &["MBps"], 8e6),
    u("GB/s", "gigabyte per second", &["GBps"], 8e9),
    u("KiB/s", "kibibyte per second", &["KiBps"], 8_192.0),
    u("MiB/s", "mebibyte per second", &["MiBps"], 8_388_608.0),
    u("GiB/s", "gibibyte per second", &["GiBps"], 8_589_934_592.0),
];

const FUEL: &[Unit] = &[
    u("km/L", "kilometers per liter", &["kmpl", "km/l"], 1.0),
    special(
        "L/100km",
        "liters per 100 km",
        &["l/100km", "l/100 km", "lp100km"],
        Conv::Inverse(100.0),
    ),
    u(
        "mpg",
        "miles per US gallon",
        &["mpg-us", "us mpg", "miles per gallon"],
        1.609_344 / 3.785_411_784,
    ),
    u(
        "mpg-uk",
        "miles per imperial gallon",
        &["uk mpg", "imperial mpg", "mpg-imp"],
        1.609_344 / 4.546_09,
    ),
];

const ANGLE: &[Unit] = &[
    u("deg", "degree", &["degree", "degrees", "°"], 1.0),
    u(
        "rad",
        "radian",
        &["radian", "radians"],
        180.0 / std::f64::consts::PI,
    ),
    u("grad", "gradian", &["gon", "gradian", "gradians"], 0.9),
    u(
        "arcmin",
        "arcminute",
        &["arcminute", "arcminutes"],
        1.0 / 60.0,
    ),
    u(
        "arcsec",
        "arcsecond",
        &["arcsecond", "arcseconds"],
        1.0 / 3600.0,
    ),
    u(
        "turn",
        "turn",
        &["turns", "rev", "revolution", "revolutions"],
        360.0,
    ),
    u(
        "mrad",
        "milliradian",
        &["milliradian", "milliradians", "mil"],
        0.18 / std::f64::consts::PI,
    ),
];

const FREQUENCY: &[Unit] = &[
    u("Hz", "hertz", &["hertz"], 1.0),
    u("kHz", "kilohertz", &["kilohertz"], 1e3),
    u("MHz", "megahertz", &["megahertz"], 1e6),
    u("GHz", "gigahertz", &["gigahertz"], 1e9),
    u("rpm", "revolution per minute", &["rev/min"], 1.0 / 60.0),
];

const FORCE: &[Unit] = &[
    u("N", "newton", &["newton", "newtons"], 1.0),
    u("kN", "kilonewton", &["kilonewton", "kilonewtons"], 1e3),
    u("MN", "meganewton", &["meganewton", "meganewtons"], 1e6),
    u("dyn", "dyne", &["dyne", "dynes"], 1e-5),
    u(
        "kgf",
        "kilogram-force",
        &["kilogram-force", "kilopond", "kp"],
        9.806_65,
    ),
    u(
        "lbf",
        "pound-force",
        &["pound-force", "pounds-force"],
        4.448_221_615_260_5,
    ),
    u(
        "ozf",
        "ounce-force",
        &["ounce-force"],
        0.278_013_850_953_781_2,
    ),
    u(
        "kip",
        "kip",
        &["kips", "kilopound-force"],
        4_448.221_615_260_5,
    ),
    u(
        "pdl",
        "poundal",
        &["poundal", "poundals"],
        0.138_254_954_376,
    ),
];

const TORQUE: &[Unit] = &[
    u(
        "Nm",
        "newton meter",
        &[
            "N m",
            "N*m",
            "N-m",
            "N.m",
            "N·m",
            "newton meter",
            "newton meters",
            "newton metre",
            "newton metres",
        ],
        1.0,
    ),
    u(
        "kNm",
        "kilonewton meter",
        &["kN m", "kN*m", "kN-m", "kN·m", "kilonewton meter"],
        1e3,
    ),
    u(
        "Ncm",
        "newton centimeter",
        &["N cm", "N*cm", "N-cm", "N·cm"],
        0.01,
    ),
    u(
        "lbf-ft",
        "pound-foot",
        &[
            "lb-ft",
            "lbf ft",
            "lb ft",
            "lbf*ft",
            "pound-foot",
            "pound-feet",
            "pound foot",
        ],
        1.355_817_948_331_400_4,
    ),
    u(
        "lbf-in",
        "pound-inch",
        &[
            "lb-in",
            "lbf in",
            "lb in",
            "lbf*in",
            "pound-inch",
            "inch-pound",
            "in-lb",
        ],
        0.112_984_829_027_616_7,
    ),
    u(
        "ozf-in",
        "ounce-inch",
        &["oz-in", "ozf in", "oz in", "ounce-inch", "inch-ounce"],
        0.007_061_551_814_226_04,
    ),
    u(
        "kgf-m",
        "kilogram-force meter",
        &["kgf m", "kgf*m", "kgm", "kilogram-force meter"],
        9.806_65,
    ),
];

const QUANTITIES: &[Quantity] = &[
    Quantity {
        key: "length",
        label: "Length",
        signed: false,
        units: LENGTH,
    },
    Quantity {
        key: "mass",
        label: "Mass and weight",
        signed: false,
        units: MASS,
    },
    Quantity {
        key: "temperature",
        label: "Temperature",
        signed: true,
        units: TEMPERATURE,
    },
    Quantity {
        key: "speed",
        label: "Speed",
        signed: false,
        units: SPEED,
    },
    Quantity {
        key: "area",
        label: "Area",
        signed: false,
        units: AREA,
    },
    Quantity {
        key: "volume",
        label: "Volume",
        signed: false,
        units: VOLUME,
    },
    Quantity {
        key: "data",
        label: "Data size",
        signed: false,
        units: DATA,
    },
    Quantity {
        key: "time",
        label: "Time",
        signed: false,
        units: TIME,
    },
    Quantity {
        key: "pressure",
        label: "Pressure",
        signed: false,
        units: PRESSURE,
    },
    Quantity {
        key: "energy",
        label: "Energy",
        signed: false,
        units: ENERGY,
    },
    Quantity {
        key: "power",
        label: "Power",
        signed: false,
        units: POWER,
    },
    Quantity {
        key: "data-rate",
        label: "Data transfer rate",
        signed: false,
        units: DATA_RATE,
    },
    Quantity {
        key: "fuel-economy",
        label: "Fuel economy",
        signed: false,
        units: FUEL,
    },
    Quantity {
        key: "angle",
        label: "Angle",
        signed: true,
        units: ANGLE,
    },
    Quantity {
        key: "frequency",
        label: "Frequency",
        signed: false,
        units: FREQUENCY,
    },
    Quantity {
        key: "force",
        label: "Force",
        signed: false,
        units: FORCE,
    },
    Quantity {
        key: "torque",
        label: "Torque",
        signed: false,
        units: TORQUE,
    },
];

const QUANTITY_CHOICES: &[&str] = &[
    "auto",
    "length",
    "mass",
    "temperature",
    "speed",
    "area",
    "volume",
    "data",
    "time",
    "pressure",
    "energy",
    "power",
    "data-rate",
    "fuel-economy",
    "angle",
    "frequency",
    "force",
    "torque",
];

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "unit-converter",
            Category::Utilities,
            "Convert length, weight, temperature, speed, area, volume, data size (SI and IEC), time, pressure, energy, power, data rate, fuel economy, angle, frequency, force and torque",
            params![
                float("value", "Amount to convert", -1e18, 1e18).pos(),
                short("from", "Unit to convert from, e.g. km, lb, F, GiB, mph, L/100km").len(1, 40),
                short("to", "Unit to convert to; leave out to see the value in every unit of that quantity").len(1, 40).optional(),
                choice("quantity", "Kind of quantity; auto detects it from the units", QUANTITY_CHOICES).default("auto"),
            ],
            unit_converter,
        )
        .examples(examples![
            example("Kilometers to miles", r##"{"value":5,"from":"km","to":"mi"}"##).expect("5 km = 3.10685596119 mi"),
            example("Every pressure unit", r##"{"value":1,"from":"atm"}"##).expect("101,325"),
            example("Torque", r##"{"value":100,"from":"lb-ft","to":"Nm"}"##).expect("100 lbf-ft = 135.581794833 Nm"),
        ])
        .aliases(aliases![
            alias("unit-convert", "Convert between units of any common quantity"),
            alias("length-converter", "Convert meters, feet, inches, miles and more").preset(&[("quantity", "length")]),
            alias("distance-converter", "Convert kilometers, miles and other distances").preset(&[("quantity", "length")]),
            alias("weight-converter", "Convert kilograms, pounds, ounces, stone and more").preset(&[("quantity", "mass")]),
            alias("mass-converter", "Convert units of mass").preset(&[("quantity", "mass")]),
            alias("temperature-converter", "Convert Celsius, Fahrenheit, Kelvin and Rankine").preset(&[("quantity", "temperature")]),
            alias("speed-converter", "Convert km/h, mph, m/s and knots").preset(&[("quantity", "speed")]),
            alias("area-converter", "Convert square meters, square feet, acres and hectares").preset(&[("quantity", "area")]),
            alias("volume-converter", "Convert liters, gallons, cups and more").preset(&[("quantity", "volume")]),
            alias("bytes-converter", "Convert bytes, KB, MB, GB, KiB, MiB, GiB and bits").preset(&[("quantity", "data")]),
            alias("data-storage-converter", "Convert data sizes between SI and IEC units").preset(&[("quantity", "data")]),
            alias("time-converter", "Convert seconds, minutes, hours, days, weeks and years").preset(&[("quantity", "time")]),
            alias("pressure-converter", "Convert Pa, bar, psi, atm and mmHg").preset(&[("quantity", "pressure")]),
            alias("energy-converter", "Convert joules, calories, kWh and BTU").preset(&[("quantity", "energy")]),
            alias("power-converter", "Convert watts, kilowatts and horsepower").preset(&[("quantity", "power")]),
            alias("data-rate-converter", "Convert Mbps, MB/s and other transfer rates").preset(&[("quantity", "data-rate")]),
            alias("bandwidth-converter", "Convert network speeds between bits and bytes per second").preset(&[("quantity", "data-rate")]),
            alias("fuel-economy-converter", "Convert mpg, km/L and L/100km").preset(&[("quantity", "fuel-economy")]),
            alias("angle-converter", "Convert degrees, radians, gradians and turns").preset(&[("quantity", "angle")]),
            alias("frequency-converter", "Convert Hz, kHz, MHz, GHz and rpm").preset(&[("quantity", "frequency")]),
            alias("force-converter", "Convert newtons, kilonewtons, pound-force and kilogram-force").preset(&[("quantity", "force")]),
            alias("torque-converter", "Convert newton meters, pound-feet and pound-inches").preset(&[("quantity", "torque")]),
        ]),
    ]
}

fn normalize(text: &str) -> String {
    let trimmed = text.trim();
    if trimmed == "°" {
        return "deg".to_owned();
    }
    trimmed
        .replace(['µ', 'μ'], "u")
        .replace('²', "2")
        .replace('³', "3")
        .replace("°", "")
        .trim()
        .to_owned()
}

fn matches(text: &str, filter: Option<usize>) -> Vec<(usize, usize)> {
    let wanted = normalize(text);
    let lower = wanted.to_lowercase();
    let candidates = || {
        QUANTITIES
            .iter()
            .enumerate()
            .filter(move |(index, _)| filter.is_none_or(|only| only == *index))
            .flat_map(|(qi, quantity)| {
                quantity
                    .units
                    .iter()
                    .enumerate()
                    .map(move |(ui, unit)| (qi, ui, unit))
            })
    };
    let exact: Vec<(usize, usize)> = candidates()
        .filter(|(_, _, unit)| unit.symbol == wanted || unit.aliases.contains(&wanted.as_str()))
        .map(|(qi, ui, _)| (qi, ui))
        .collect();
    if !exact.is_empty() {
        return exact;
    }
    candidates()
        .filter(|(_, _, unit)| {
            unit.symbol.to_lowercase() == lower
                || unit.name.to_lowercase() == lower
                || unit
                    .aliases
                    .iter()
                    .any(|alias| alias.to_lowercase() == lower)
        })
        .map(|(qi, ui, _)| (qi, ui))
        .collect()
}

fn unit_at(qi: usize, ui: usize) -> Result<(&'static Quantity, &'static Unit)> {
    let quantity = QUANTITIES
        .get(qi)
        .ok_or_else(|| anyhow::anyhow!("unknown quantity index"))?;
    let unit = quantity
        .units
        .get(ui)
        .ok_or_else(|| anyhow::anyhow!("unknown unit index"))?;
    Ok((quantity, unit))
}

fn unknown_unit(text: &str, filter: Option<usize>) -> anyhow::Error {
    let scope: Vec<&Quantity> = QUANTITIES
        .iter()
        .enumerate()
        .filter(|(index, _)| filter.is_none_or(|only| only == *index))
        .map(|(_, quantity)| quantity)
        .collect();
    let listing: Vec<String> = scope
        .iter()
        .map(|quantity| {
            let symbols: Vec<&str> = quantity.units.iter().map(|unit| unit.symbol).collect();
            format!("{}: {}", quantity.key, symbols.join(", "))
        })
        .collect();
    bad(format!(
        "unknown unit \"{}\". Known units: {}",
        text.trim(),
        listing.join("; ")
    ))
}

fn to_base(conv: Conv, value: f64) -> f64 {
    match conv {
        Conv::Linear(factor) => value * factor,
        Conv::Inverse(scale) => scale / value,
        Conv::Celsius => value + 273.15,
        Conv::Fahrenheit => (value - 32.0) * 5.0 / 9.0 + 273.15,
        Conv::Kelvin => value,
        Conv::Rankine => value * 5.0 / 9.0,
    }
}

fn from_base(conv: Conv, value: f64) -> f64 {
    match conv {
        Conv::Linear(factor) => value / factor,
        Conv::Inverse(scale) => scale / value,
        Conv::Celsius => value - 273.15,
        Conv::Fahrenheit => (value - 273.15) * 9.0 / 5.0 + 32.0,
        Conv::Kelvin => value,
        Conv::Rankine => value * 9.0 / 5.0,
    }
}

pub(super) fn convert(value: f64, from: &str, to: &str, quantity: &str) -> Result<f64> {
    let filter = QUANTITIES.iter().position(|q| q.key == quantity);
    let from_hits = matches(from, filter);
    let (qi, ui) = *from_hits
        .first()
        .ok_or_else(|| unknown_unit(from, filter))?;
    let to_hits = matches(to, Some(qi));
    let (_, ti) = *to_hits.first().ok_or_else(|| unknown_unit(to, Some(qi)))?;
    let (_, from_unit) = unit_at(qi, ui)?;
    let (_, to_unit) = unit_at(qi, ti)?;
    Ok(from_base(to_unit.conv, to_base(from_unit.conv, value)))
}

fn unit_converter(args: &Args) -> Result<Output> {
    let value = args.f64("value")?;
    let from = args.str("from")?;
    let to = args.opt_str("to");
    let quantity = args.str("quantity")?;
    let filter = QUANTITIES.iter().position(|q| q.key == quantity);
    let from_hits = matches(from, filter);
    if from_hits.is_empty() {
        return Err(unknown_unit(from, filter));
    }
    let chosen = match to {
        Some(to) => from_hits
            .iter()
            .find_map(|(qi, ui)| matches(to, Some(*qi)).first().map(|(_, ti)| (*qi, *ui, Some(*ti))))
            .ok_or_else(|| {
                let quantities: Vec<&str> = from_hits
                    .iter()
                    .filter_map(|(qi, _)| QUANTITIES.get(*qi).map(|q| q.key))
                    .collect();
                bad(format!(
                    "cannot convert \"{}\" ({}) to \"{}\": the units measure different things or \"{}\" is unknown",
                    from.trim(),
                    quantities.join(" or "),
                    to.trim(),
                    to.trim()
                ))
            })?,
        None => from_hits
            .first()
            .map(|(qi, ui)| (*qi, *ui, None))
            .ok_or_else(|| unknown_unit(from, filter))?,
    };
    let (qi, ui, ti) = chosen;
    let (quantity, from_unit) = unit_at(qi, ui)?;
    if !quantity.signed && value < 0.0 {
        return Err(bad(format!(
            "`value` must not be negative for {}",
            quantity.key
        )));
    }
    if matches!(from_unit.conv, Conv::Inverse(_)) && value == 0.0 {
        return Err(bad("`value` must be greater than zero for L/100km"));
    }
    let base = to_base(from_unit.conv, value);
    if quantity.key == "temperature" && base < -1e-9 {
        return Err(bad(format!(
            "{} {} is below absolute zero",
            num(value),
            from_unit.symbol
        )));
    }
    if quantity.key == "fuel-economy" && value == 0.0 {
        return Err(bad("`value` must be greater than zero for fuel economy"));
    }
    if let Some(ti) = ti {
        let (_, to_unit) = unit_at(qi, ti)?;
        let result = from_base(to_unit.conv, base);
        let text = format!(
            "{} {} = {} {}",
            num(value),
            from_unit.symbol,
            num(result),
            to_unit.symbol
        );
        return Ok(Output::with(
            text,
            json!({
                "quantity": quantity.key,
                "value": clean(value),
                "from": from_unit.symbol,
                "from_name": from_unit.name,
                "to": to_unit.symbol,
                "to_name": to_unit.name,
                "result": clean(result),
                "factor": if let (Conv::Linear(a), Conv::Linear(b)) = (from_unit.conv, to_unit.conv) { clean(a / b) } else { Value::Null },
            }),
        ));
    }
    let mut rows = Vec::new();
    let mut items = Vec::new();
    for unit in quantity.units {
        let result = from_base(unit.conv, base);
        rows.push(vec![
            unit.symbol.to_owned(),
            unit.name.to_owned(),
            num(result),
        ]);
        items.push(json!({ "unit": unit.symbol, "name": unit.name, "value": clean(result) }));
    }
    let text = format!(
        "{} {} ({}) in every {} unit:\n{}",
        num(value),
        from_unit.symbol,
        from_unit.name,
        quantity.label.to_lowercase(),
        table(&["unit", "name", "value"], &rows)
    );
    Ok(Output::with(
        text,
        json!({
            "quantity": quantity.key,
            "value": clean(value),
            "from": from_unit.symbol,
            "conversions": items,
        }),
    ))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::tools::calc::testing::{close, run_in};

    fn run(name: &str, args: serde_json::Value) -> anyhow::Result<Output> {
        run_in(&tools(), name, args)
    }

    #[test]
    fn converts_temperatures() {
        let out = run(
            "unit-converter",
            json!({ "value": 100, "from": "C", "to": "F" }),
        )
        .unwrap();
        close(&out.data["result"], 212.0, 1e-9);
        assert_eq!(out.text, "100 C = 212 F");
        let out = run(
            "temperature-converter",
            json!({ "value": -40, "from": "°F", "to": "celsius" }),
        )
        .unwrap();
        close(&out.data["result"], -40.0, 1e-9);
        let out = run(
            "unit-converter",
            json!({ "value": 0, "from": "K", "to": "C" }),
        )
        .unwrap();
        close(&out.data["result"], -273.15, 1e-9);
        let out = run(
            "unit-converter",
            json!({ "value": 98.6, "from": "F", "to": "K" }),
        )
        .unwrap();
        close(&out.data["result"], 310.15, 1e-9);
        assert!(
            run(
                "unit-converter",
                json!({ "value": -300, "from": "C", "to": "F" })
            )
            .is_err()
        );
    }

    #[test]
    fn converts_lengths_and_data() {
        let out = run(
            "unit-converter",
            json!({ "value": 1, "from": "mi", "to": "km" }),
        )
        .unwrap();
        close(&out.data["result"], 1.609344, 1e-12);
        let out = run(
            "bytes-converter",
            json!({ "value": 1, "from": "GiB", "to": "MB" }),
        )
        .unwrap();
        close(&out.data["result"], 1073.741824, 1e-9);
        let out = run(
            "unit-converter",
            json!({ "value": 100, "from": "Mbps", "to": "MB/s" }),
        )
        .unwrap();
        close(&out.data["result"], 12.5, 1e-12);
        let out = run(
            "unit-converter",
            json!({ "value": 8, "from": "b", "to": "B" }),
        )
        .unwrap();
        close(&out.data["result"], 1.0, 1e-12);
        let out = run(
            "unit-converter",
            json!({ "value": 30, "from": "mpg", "to": "L/100km" }),
        )
        .unwrap();
        close(&out.data["result"], 7.84049, 1e-5);
        let out = run(
            "unit-converter",
            json!({ "value": 1, "from": "acre", "to": "ft2" }),
        )
        .unwrap();
        close(&out.data["result"], 43560.0, 1e-6);
        let out = run(
            "unit-converter",
            json!({ "value": 1, "from": "turn", "to": "rad" }),
        )
        .unwrap();
        close(&out.data["result"], std::f64::consts::TAU, 1e-12);
    }

    #[test]
    fn auto_detects_and_lists() {
        let out = run(
            "unit-converter",
            json!({ "value": 2, "from": "m", "to": "ft" }),
        )
        .unwrap();
        assert_eq!(out.data["quantity"], "length");
        let out = run(
            "unit-converter",
            json!({ "value": 2, "from": "min", "to": "s" }),
        )
        .unwrap();
        close(&out.data["result"], 120.0, 1e-12);
        let out = run("weight-converter", json!({ "value": 1, "from": "kg" })).unwrap();
        assert_eq!(
            out.data["conversions"].as_array().unwrap().len(),
            MASS.len()
        );
        assert!(
            run(
                "unit-converter",
                json!({ "value": 1, "from": "kg", "to": "m" })
            )
            .is_err()
        );
        assert!(
            run(
                "unit-converter",
                json!({ "value": 1, "from": "parsec", "to": "m" })
            )
            .is_err()
        );
        assert!(
            run(
                "unit-converter",
                json!({ "value": -1, "from": "kg", "to": "lb" })
            )
            .is_err()
        );
    }

    #[test]
    fn exact_definitions() {
        let convert = |value: f64, from: &str, to: &str| {
            run(
                "unit-converter",
                json!({ "value": value, "from": from, "to": to }),
            )
            .unwrap()
            .data["result"]
                .as_f64()
                .unwrap()
        };
        let cases = [
            (1.0, "in", "cm", 2.54),
            (1.0, "mi", "km", 1.609344),
            (1.0, "lb", "kg", 0.45359237),
            (1.0, "oz", "g", 28.349523125),
            (1.0, "st", "lb", 14.0),
            (0.0, "C", "F", 32.0),
            (-40.0, "C", "F", -40.0),
            (0.0, "K", "F", -459.67),
            (0.0, "K", "R", 0.0),
            (1.0, "KiB", "B", 1024.0),
            (1.0, "TB", "GiB", 931.322574615),
            (1.0, "m/s", "km/h", 3.6),
            (1.0, "kn", "km/h", 1.852),
            (1.0, "acre", "m2", 4046.8564224),
            (1.0, "gal", "L", 3.785411784),
            (1.0, "kWh", "J", 3.6e6),
            (1.0, "cal", "J", 4.184),
            (1.0, "Gbps", "MB/s", 125.0),
            (1.0, "day", "s", 86400.0),
            (180.0, "deg", "rad", std::f64::consts::PI),
            (5.0, "L/100km", "mpg", 47.0429166667),
            (1.0, "kgf", "N", 9.80665),
            (1.0, "lbf", "N", 4.4482216152605),
            (1.0, "kip", "lbf", 1000.0),
            (100.0, "lb-ft", "Nm", 135.581794833),
            (1.0, "N*m", "lbf-in", 8.85074579133),
            (1.0, "kgf-m", "Nm", 9.80665),
        ];
        for (value, from, to, expected) in cases {
            let result = convert(value, from, to);
            assert!(
                (result - expected).abs() <= expected.abs() * 1e-10 + 1e-12,
                "{value} {from} -> {to}: expected {expected}, got {result}"
            );
        }
    }

    #[test]
    fn force_and_torque_lists_and_ambiguity() {
        let out = run("unit-converter", json!({ "value": 1, "from": "kN" })).unwrap();
        assert_eq!(out.data["quantity"], "force");
        assert!(out.text.contains("pound-force"), "{}", out.text);
        let out = run(
            "torque-converter",
            json!({ "value": 50, "from": "Nm", "to": "lb-ft" }),
        )
        .unwrap();
        assert_eq!(out.data["quantity"], "torque");
        assert_eq!(out.text, "50 Nm = 36.8781074639 lbf-ft");
        let out = run(
            "unit-converter",
            json!({ "value": 3, "from": "nm", "to": "m" }),
        )
        .unwrap();
        assert_eq!(out.data["quantity"], "length");
        let out = run(
            "unit-converter",
            json!({ "value": 1, "from": "ft-lbf", "to": "J" }),
        )
        .unwrap();
        assert_eq!(out.data["quantity"], "energy");
        assert!(
            run(
                "unit-converter",
                json!({ "value": 1, "from": "Nm", "to": "J" })
            )
            .is_err()
        );
        assert!(
            run(
                "unit-converter",
                json!({ "value": -1, "from": "N", "to": "lbf" })
            )
            .is_err()
        );
    }

    #[test]
    fn extreme_values_and_formatting() {
        let out = run(
            "unit-converter",
            json!({ "value": 1e18, "from": "TB", "to": "bit" }),
        )
        .unwrap();
        assert_eq!(out.text, "1e18 TB = 8e30 b");
        let out = run("unit-converter", json!({ "value": 1, "from": "m" })).unwrap();
        assert!(out.text.contains("6.68458712227e-12"), "{}", out.text);
        assert!(
            run(
                "unit-converter",
                json!({ "value": -1, "from": "K", "to": "C" })
            )
            .is_err()
        );
        assert!(
            run(
                "unit-converter",
                json!({ "value": -459.68, "from": "F", "to": "C" })
            )
            .is_err()
        );
        let out = run(
            "unit-converter",
            json!({ "value": -459.67, "from": "F", "to": "K" }),
        )
        .unwrap();
        close(&out.data["result"], 0.0, 1e-9);
        assert!(
            run(
                "unit-converter",
                json!({ "value": 0, "from": "L/100km", "to": "mpg" })
            )
            .is_err()
        );
        assert!(
            run(
                "unit-converter",
                json!({ "value": 0, "from": "mpg", "to": "L/100km" })
            )
            .is_err()
        );
        assert!(
            run(
                "unit-converter",
                json!({ "value": 1, "from": "parsec", "to": "m" })
            )
            .is_err()
        );
        let out = run(
            "unit-converter",
            json!({ "value": 20, "from": "°C", "to": "°F" }),
        )
        .unwrap();
        close(&out.data["result"], 68.0, 1e-9);
        let out = run(
            "unit-converter",
            json!({ "value": 1, "from": "µm", "to": "nm" }),
        )
        .unwrap();
        close(&out.data["result"], 1000.0, 1e-9);
    }
}
