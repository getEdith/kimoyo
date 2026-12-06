use std::io::{self, IsTerminal as _};

use anyhow::Result;
use serde_json::{Map, Value, json};
use sysinfo::{CpuRefreshKind, MemoryRefreshKind, RefreshKind, System};

use super::graphics::{Colors, Protocol};
use crate::output::{Output, human_bytes};
use crate::registry::{Category, Tool, alias, example};
use crate::spec::Args;
use crate::{aliases, examples, params};

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "system-info",
            Category::Developer,
            "Describe this machine and terminal: OS, version, architecture, CPU, memory, terminal size and colors, locale, time zone and Kimoyo version",
            params![],
            system_info,
        )
        .aliases(aliases![
            alias("browser-info", "See details about this computer and terminal"),
            alias("device-info", "Show OS, CPU, memory and display details"),
        ])
        .examples(examples![example("Describe this machine", r##"{}"##).expect("Kimoyo")]),
    ]
}

fn env(key: &str) -> Option<String> {
    std::env::var(key).ok().filter(|value| !value.is_empty())
}

fn color_support() -> &'static str {
    if env("NO_COLOR").is_some() {
        return "disabled by NO_COLOR";
    }
    if env("TERM").as_deref() == Some("dumb") {
        return "none";
    }
    match Colors::current() {
        Colors::True => "24-bit truecolor",
        Colors::Ansi256 => "256 colors",
    }
}

fn locale() -> Option<String> {
    ["LC_ALL", "LC_CTYPE", "LANG"].into_iter().find_map(env)
}

#[allow(clippy::unnecessary_wraps)]
fn system_info(_: &Args) -> Result<Output> {
    let refresh = RefreshKind::nothing()
        .with_cpu(CpuRefreshKind::nothing())
        .with_memory(MemoryRefreshKind::nothing().with_ram());
    let system = System::new_with_specifics(refresh).ok();
    let cpu = system
        .as_ref()
        .and_then(|system| system.cpus().first())
        .map(|cpu| cpu.brand().trim().to_owned())
        .filter(|brand| !brand.is_empty());
    let logical = std::thread::available_parallelism().map_or(1, std::num::NonZeroUsize::get);
    let physical = System::physical_core_count().ok();
    let total_memory = system
        .as_ref()
        .map(System::total_memory)
        .filter(|bytes| *bytes > 0);
    let available_memory = system
        .as_ref()
        .map(System::available_memory)
        .filter(|bytes| *bytes > 0);
    let os = System::name().ok();
    let os_version = System::long_os_version()
        .ok()
        .or_else(|| System::os_version().ok());
    let kernel = System::kernel_version().ok();
    let uptime = System::uptime().ok();
    let terminal = io::stdout().is_terminal() || io::stderr().is_terminal();
    let size = if terminal {
        super::graphics::terminal_size()
    } else {
        None
    };
    let now = jiff::ZonedDateTime::now();
    let zone_name = now
        .time_zone()
        .iana_name()
        .map_or_else(|| now.offset().to_string(), str::to_owned);
    let graphics = Protocol::detect(&|key| std::env::var(key).ok());

    let mut lines = Vec::new();
    let mut data = Map::new();
    let mut add = |label: &str, key: &str, shown: Option<String>, value: Value| {
        if let Some(shown) = shown {
            lines.push(format!("{label:<14}{shown}"));
            drop(data.insert(key.to_owned(), value));
        }
    };
    add(
        "OS",
        "os",
        os.clone().or_else(|| Some(std::env::consts::OS.to_owned())),
        json!(os.as_deref().unwrap_or(std::env::consts::OS)),
    );
    add(
        "Version",
        "os_version",
        os_version.clone(),
        json!(os_version),
    );
    add("Kernel", "kernel", kernel.clone(), json!(kernel));
    add(
        "Architecture",
        "arch",
        Some(std::env::consts::ARCH.to_owned()),
        json!(std::env::consts::ARCH),
    );
    add("CPU", "cpu", cpu.clone(), json!(cpu));
    let cores = match physical {
        Some(physical) if physical != logical => format!("{physical} physical, {logical} logical"),
        _ => logical.to_string(),
    };
    add(
        "Cores",
        "cores",
        Some(cores),
        json!({ "logical": logical, "physical": physical }),
    );
    add(
        "Memory",
        "memory_bytes",
        total_memory.map(|total| match available_memory {
            Some(free) => format!(
                "{} total, {} available",
                human_bytes(total),
                human_bytes(free)
            ),
            None => format!("{} total", human_bytes(total)),
        }),
        json!({ "total": total_memory, "available": available_memory }),
    );
    add(
        "Uptime",
        "uptime_seconds",
        uptime.map(|seconds| {
            let (days, hours, minutes) = (seconds / 86_400, seconds / 3600 % 24, seconds / 60 % 60);
            if days > 0 {
                format!("{days}d {hours}h {minutes}m")
            } else {
                format!("{hours}h {minutes}m")
            }
        }),
        json!(uptime),
    );
    add(
        "Terminal",
        "terminal",
        Some(
            [env("TERM_PROGRAM"), env("TERM")]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(", "),
        )
        .filter(|text| !text.is_empty()),
        json!({ "program": env("TERM_PROGRAM"), "term": env("TERM"), "interactive": terminal }),
    );
    add(
        "Size",
        "terminal_size",
        size.map(|(cols, rows)| format!("{cols} columns x {rows} rows")),
        json!(size.map(|(cols, rows)| json!({ "columns": cols, "rows": rows }))),
    );
    add(
        "Colors",
        "colors",
        Some(color_support().to_owned()),
        json!(color_support()),
    );
    add(
        "Images",
        "image_protocol",
        Some(graphics.name().to_owned()),
        json!(graphics.name()),
    );
    add("Shell", "shell", env("SHELL"), json!(env("SHELL")));
    let found_locale = locale();
    add(
        "Locale",
        "locale",
        found_locale.clone(),
        json!(found_locale),
    );
    add(
        "Time zone",
        "time_zone",
        Some(format!("{zone_name} (UTC{})", now.offset())),
        json!(zone_name),
    );
    add(
        "Kimoyo",
        "kimoyo_version",
        Some(env!("CARGO_PKG_VERSION").to_owned()),
        json!(env!("CARGO_PKG_VERSION")),
    );
    Ok(Output::with(lines.join("\n"), Value::Object(data)))
}
