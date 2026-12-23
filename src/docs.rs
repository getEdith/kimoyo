use std::fs;
use std::path::Path;

use anyhow::{Context, Result};
use serde_json::{Value, json};

use crate::registry::{self, Category, Tool};
use crate::spec::Kind;

fn example(tool: &Tool) -> String {
    let mut parts = vec![format!("kimoyo {}", tool.name)];
    for param in tool.params.iter().filter(|param| param.required) {
        let sample = match param.kind {
            Kind::Text { .. } => "\"...\"".to_owned(),
            Kind::Int { min, .. } => min.max(1).to_string(),
            Kind::Float { min, .. } => format!("{}", min.max(1.0)),
            Kind::Bool => String::new(),
            Kind::Choice(options) => options.first().copied().unwrap_or_default().to_owned(),
            Kind::File | Kind::Files { .. } => "<file>".to_owned(),
            Kind::Dir => "<folder>".to_owned(),
            Kind::Out => "<output>".to_owned(),
            Kind::List { .. } => "a b c".to_owned(),
            Kind::Json => "'{...}'".to_owned(),
        };
        if param.positional {
            parts.push(sample);
        } else {
            parts.push(format!("--{} {sample}", param.flag_name()));
        }
    }
    parts.join(" ").trim().to_owned()
}

fn cell(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 8);
    let mut in_code = false;
    for c in text.chars() {
        match c {
            '`' => {
                in_code = !in_code;
                out.push(c);
            }
            '|' => out.push_str("\\|"),
            '*' | '_' | '<' | '[' | ']' if !in_code => {
                out.push('\\');
                out.push(c);
            }
            _ => out.push(c),
        }
    }
    out
}

fn page(category: Category) -> String {
    let tools: Vec<&Tool> = registry::tools()
        .iter()
        .filter(|tool| tool.category == category)
        .collect();
    let mut text = format!("# {}\n\n{} tools.\n\n", category.label(), tools.len());
    for tool in &tools {
        text.push_str(&format!(
            "- [`{}`](#{}): {}\n",
            tool.name,
            tool.name,
            cell(tool.summary)
        ));
    }
    for tool in tools {
        text.push_str(&format!("\n## {}\n\n{}\n\n", tool.name, cell(tool.summary)));
        if tool.examples.is_empty() {
            text.push_str(&format!("```bash\n{}\n```\n\n", example(tool)));
        } else {
            for sample in tool.examples {
                if let Ok(line) = crate::examples::cli(tool, sample) {
                    text.push_str(&format!("{}:\n\n```bash\n{line}\n```\n\n", sample.title));
                }
            }
            if let Some(first) = tool.examples.first() {
                if let Ok(args) = crate::examples::display_args(first) {
                    text.push_str(&format!(
                        "Over MCP (`run_tool`):\n\n```json\n{}\n```\n\n",
                        serde_json::to_string_pretty(
                            &json!({ "name": tool.name, "arguments": args })
                        )
                        .unwrap_or_default()
                    ));
                }
            }
        }
        if tool.params.is_empty() {
            text.push_str("Takes no arguments.\n");
        } else {
            text.push_str("| Argument | Type | Required | Default | Description |\n");
            text.push_str("| --- | --- | --- | --- | --- |\n");
            for param in tool.params {
                let mut name = format!("`{}`", param.name);
                if param.accepts_file() {
                    name.push_str(&format!(" or `{}`", param.file_key()));
                }
                text.push_str(&format!(
                    "| {name} | {} | {} | {} | {} |\n",
                    cell(&param.type_label()),
                    if param.required { "yes" } else { "no" },
                    param
                        .default
                        .map(|value| format!("`{value}`"))
                        .unwrap_or_default(),
                    cell(param.help),
                ));
            }
        }
        if tool.terminal {
            text.push_str("\nInteractive: runs in a terminal and is not offered over MCP.\n");
        }
        if tool.device {
            text.push_str("\nUses a camera, microphone or the screen, so it needs that device and permission to use it.\n");
        }
        if tool.network {
            text.push_str("\nReaches the network: it sends requests to the URLs you give it.\n");
        }
        if tool.macos {
            text.push_str("\nNeeds macOS: it runs on Apple's on-device Vision framework and reports an unsupported error on other systems.\n");
        }
        if tool.writes {
            text.push_str("\nWrites files.\n");
        }
        if !tool.aliases.is_empty() {
            let names: Vec<String> = tool
                .aliases
                .iter()
                .map(|alias| format!("`{}`", alias.name))
                .collect();
            text.push_str(&format!("\nAliases: {}.\n", names.join(", ")));
        }
    }
    text
}

fn index() -> String {
    let (tools, aliases) = registry::count_names();
    let mut text = format!(
        "# Tool reference\n\nGenerated from the registry by `kimoyo docs`. {tools} tools and {aliases} aliases.\n\n| Category | Tools |\n| --- | --- |\n"
    );
    for category in Category::ALL {
        let count = registry::tools()
            .iter()
            .filter(|tool| tool.category == category)
            .count();
        text.push_str(&format!(
            "| [{}](./{}.md) | {count} |\n",
            category.label(),
            category.slug()
        ));
    }
    text
}

fn catalog() -> Value {
    let tools: Vec<Value> = registry::tools()
        .iter()
        .map(|tool| {
            json!({
                "name": tool.name,
                "category": tool.category.slug(),
                "summary": tool.summary,
                "writesFiles": tool.writes,
                "terminal": tool.terminal,
                "device": tool.device,
                "network": tool.network,
                "macosOnly": tool.macos,
                "aliases": tool.aliases.iter().map(|alias| alias.name).collect::<Vec<_>>(),
            })
        })
        .collect();
    json!({ "version": env!("CARGO_PKG_VERSION"), "tools": tools })
}

fn llms() -> String {
    let (tools, aliases) = registry::count_names();
    let mut text = format!(
        "# Kimoyo\n\n> {tools} local tools (plus {aliases} aliases) for images, PDFs, audio, video containers, data, text, encoding, hashing, keys, colors, QR codes and calculators in one native binary, with a built-in MCP server.\n\n\
         Install with `npm i -g kimoyo` or `curl -fsSL https://kimoyo.pulkit.page/install.sh | sh`. \
         Run `kimoyo <tool> --help`, `kimoyo describe <tool> --json` for the JSON Schema, and `kimoyo mcp install` to connect Claude Code, Codex, Cursor, VS Code, Windsurf and Gemini CLI. \
         Over MCP the default tools are search_tools, describe_tool and run_tool; `kimoyo mcp --tools all` exposes every tool directly.\n"
    );
    for category in Category::ALL {
        let members: Vec<&Tool> = registry::tools()
            .iter()
            .filter(|tool| tool.category == category)
            .collect();
        if members.is_empty() {
            continue;
        }
        text.push_str(&format!("\n## {}\n\n", category.label()));
        for tool in members {
            text.push_str(&format!("- `{}`: {}\n", tool.name, tool.summary));
        }
    }
    text
}

pub fn write(out: &str) -> Result<()> {
    let folder = Path::new(out);
    fs::create_dir_all(folder).with_context(|| format!("failed to create {out}"))?;
    fs::write(folder.join("README.md"), index())?;
    for category in Category::ALL {
        fs::write(
            folder.join(format!("{}.md", category.slug())),
            page(category),
        )?;
    }
    fs::write(
        folder.join("catalog.json"),
        serde_json::to_string_pretty(&catalog())? + "\n",
    )?;
    fs::write(folder.join("llms.txt"), llms())?;
    Ok(())
}
