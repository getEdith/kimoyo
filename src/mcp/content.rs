use std::path::Path;

use serde_json::{Value, json};

use crate::registry::{self, Category};

const GUIDE: &str = include_str!("guide.md");
const FORMATS: &str = include_str!("../../docs/formats.md");
const LIMITATIONS: &str = include_str!("../../docs/limitations.md");

struct Document {
    uri: String,
    name: String,
    title: String,
    description: String,
    mime: &'static str,
}

fn documents() -> Vec<Document> {
    let mut list = vec![
        Document {
            uri: "kimoyo://guide".to_owned(),
            name: "guide".to_owned(),
            title: "Using Kimoyo from an agent".to_owned(),
            description:
                "How to search, describe and run tools; paths, outputs, previews and errors"
                    .to_owned(),
            mime: "text/markdown",
        },
        Document {
            uri: "kimoyo://formats".to_owned(),
            name: "formats".to_owned(),
            title: "Supported formats".to_owned(),
            description: "Every file format Kimoyo reads and writes, area by area".to_owned(),
            mime: "text/markdown",
        },
        Document {
            uri: "kimoyo://limitations".to_owned(),
            name: "limitations".to_owned(),
            title: "Limitations".to_owned(),
            description: "What Kimoyo does not do, or does only partly".to_owned(),
            mime: "text/markdown",
        },
    ];
    for category in Category::ALL {
        list.push(Document {
            uri: format!("kimoyo://tools/{}", category.slug()),
            name: format!("tools-{}", category.slug()),
            title: format!("{} tools", category.label()),
            description: format!("Every {} tool with a one-line summary", category.label()),
            mime: "text/markdown",
        });
    }
    list
}

pub fn list_resources() -> Value {
    let resources: Vec<Value> = documents()
        .into_iter()
        .map(|document| {
            json!({
                "uri": document.uri,
                "name": document.name,
                "title": document.title,
                "description": document.description,
                "mimeType": document.mime,
            })
        })
        .collect();
    json!({ "resources": resources })
}

pub fn list_templates() -> Value {
    json!({
        "resourceTemplates": [{
            "uriTemplate": "kimoyo://tool/{name}",
            "name": "tool",
            "title": "Kimoyo tool description",
            "description": "A tool's summary, argument schema and examples, as JSON",
            "mimeType": "application/json",
        }]
    })
}

fn category_page(category: Category) -> String {
    let mut text = format!("# {} tools\n\n", category.label());
    for tool in registry::tools()
        .iter()
        .filter(|tool| tool.category == category && tool.for_agents())
    {
        text.push_str(&format!("- `{}`: {}", tool.name, tool.summary));
        if !tool.aliases.is_empty() {
            let names: Vec<&str> = tool.aliases.iter().map(|alias| alias.name).collect();
            text.push_str(&format!(" (aliases: {})", names.join(", ")));
        }
        text.push('\n');
    }
    text
}

pub fn read_resource(uri: &str) -> Option<Value> {
    let (text, mime) = match uri {
        "kimoyo://guide" => (GUIDE.to_owned(), "text/markdown"),
        "kimoyo://formats" => (FORMATS.to_owned(), "text/markdown"),
        "kimoyo://limitations" => (LIMITATIONS.to_owned(), "text/markdown"),
        _ => {
            if let Some(slug) = uri.strip_prefix("kimoyo://tools/") {
                (category_page(Category::from_slug(slug)?), "text/markdown")
            } else {
                let name = uri.strip_prefix("kimoyo://tool/")?;
                let found = registry::find(name).filter(|found| found.tool.for_agents())?;
                (
                    serde_json::to_string(&crate::cli::describe_value(&found)).ok()?,
                    "application/json",
                )
            }
        }
    };
    Some(json!({ "contents": [{ "uri": uri, "mimeType": mime, "text": text }] }))
}

struct Prompt {
    name: &'static str,
    title: &'static str,
    description: &'static str,
    argument: &'static str,
    argument_help: &'static str,
    body: &'static str,
}

const PROMPTS: &[Prompt] = &[
    Prompt {
        name: "prepare-images-for-web",
        title: "Prepare images for the web",
        description: "Resize, compress and strip metadata from a set of images",
        argument: "path",
        argument_help: "An image, a folder or a glob such as photos/*.jpg",
        body: "Prepare the images at {path} for a website with the Kimoyo tools. Use image-metadata with preview true to look at one first. Then, writing into a new web/ folder next to them: resize anything wider than 1920 px (image-resize with width 1920 and no_enlarge true), strip camera and GPS metadata (remove-metadata), and compress (image-compress). Report the size before and after for each file.",
    },
    Prompt {
        name: "clean-pdf-for-sharing",
        title: "Clean a PDF for sharing",
        description: "Remove metadata, flatten forms and check a PDF before sending it",
        argument: "path",
        argument_help: "The PDF to clean",
        body: "Make {path} safe to share with the Kimoyo tools: inspect it with pdf-info, remove document metadata and XMP (pdf-remove-metadata), flatten form fields and annotations (pdf-flatten), and list attachments (pdf-attachments), telling me about any you find. Write the result next to the original with a -clean suffix and summarize what changed.",
    },
    Prompt {
        name: "make-social-assets",
        title: "Make social media assets",
        description: "Turn one image into correctly sized posts for the main platforms",
        argument: "path",
        argument_help: "The source image",
        body: "Use the Kimoyo tools to turn {path} into social media images: an Instagram post (1080x1080), an Instagram story (1080x1920), an X post (1600x900) and a LinkedIn post (1200x627), using social-image-resizer so nothing important is cropped. Look at each preview and fix any that crop badly. Put them in a social/ folder next to the source.",
    },
];

pub fn list_prompts() -> Value {
    let prompts: Vec<Value> = PROMPTS
        .iter()
        .map(|prompt| {
            json!({
                "name": prompt.name,
                "title": prompt.title,
                "description": prompt.description,
                "arguments": [{
                    "name": prompt.argument,
                    "description": prompt.argument_help,
                    "required": true,
                }],
            })
        })
        .collect();
    json!({ "prompts": prompts })
}

pub fn get_prompt(params: &Value) -> Option<Value> {
    let name = params.get("name").and_then(Value::as_str)?;
    let prompt = PROMPTS.iter().find(|prompt| prompt.name == name)?;
    let value = params
        .get("arguments")
        .and_then(|arguments| arguments.get(prompt.argument))
        .and_then(Value::as_str)
        .unwrap_or(".");
    Some(json!({
        "description": prompt.description,
        "messages": [{
            "role": "user",
            "content": { "type": "text", "text": prompt.body.replace(&format!("{{{}}}", prompt.argument), value) },
        }],
    }))
}

pub fn complete(params: &Value) -> Value {
    let argument = params.get("argument").unwrap_or(&Value::Null);
    let value = argument
        .get("value")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let reference = params.get("ref").unwrap_or(&Value::Null);
    let values: Vec<String> = match reference.get("type").and_then(Value::as_str) {
        Some("ref/prompt") => complete_path(value),
        Some("ref/resource") => Category::slugs()
            .into_iter()
            .filter(|slug| slug.starts_with(value))
            .map(str::to_owned)
            .collect(),
        _ => Vec::new(),
    };
    let total = values.len();
    let shown: Vec<String> = values.into_iter().take(100).collect();
    json!({ "completion": { "values": shown, "total": total, "hasMore": total > 100 } })
}

fn complete_path(value: &str) -> Vec<String> {
    let typed = crate::spec::normalize_path(value);
    let (folder, prefix) = if typed.is_empty() || typed.ends_with('/') {
        (typed.clone(), String::new())
    } else {
        let path = Path::new(&typed);
        let folder = path
            .parent()
            .map(|parent| parent.display().to_string())
            .unwrap_or_default();
        let prefix = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        (folder, prefix)
    };
    let listing = if folder.is_empty() {
        "."
    } else {
        folder.as_str()
    };
    let Ok(entries) = std::fs::read_dir(listing) else {
        return Vec::new();
    };
    let mut found: Vec<String> = entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !name.starts_with(&prefix) || name.starts_with('.') && !prefix.starts_with('.') {
                return None;
            }
            let joined = if folder.is_empty() {
                name
            } else if folder.ends_with('/') {
                format!("{folder}{name}")
            } else {
                format!("{folder}/{name}")
            };
            Some(if entry.path().is_dir() {
                format!("{joined}/")
            } else {
                joined
            })
        })
        .collect();
    found.sort();
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_listed_resource_reads() {
        for resource in list_resources()["resources"].as_array().unwrap() {
            let uri = resource["uri"].as_str().unwrap();
            let read = read_resource(uri).unwrap();
            assert!(
                !read["contents"][0]["text"].as_str().unwrap().is_empty(),
                "{uri}"
            );
        }
        let tool = read_resource("kimoyo://tool/image-resize").unwrap();
        assert!(
            tool["contents"][0]["text"]
                .as_str()
                .unwrap()
                .contains("width")
        );
        assert!(read_resource("kimoyo://tool/nope-nope").is_none());
    }

    #[test]
    fn prompts_fill_their_argument() {
        let prompt = get_prompt(&json!({
            "name": "clean-pdf-for-sharing",
            "arguments": { "path": "report.pdf" },
        }))
        .unwrap();
        let text = prompt["messages"][0]["content"]["text"].as_str().unwrap();
        assert!(text.contains("report.pdf") && !text.contains("{path}"));
    }

    #[test]
    fn completes_paths() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("alpha.png"), b"x").unwrap();
        std::fs::create_dir(dir.path().join("album")).unwrap();
        let typed = format!("{}/al", dir.path().display());
        let reply = complete(
            &json!({ "ref": { "type": "ref/prompt", "name": "x" }, "argument": { "name": "path", "value": typed } }),
        );
        let values: Vec<&str> = reply["completion"]["values"]
            .as_array()
            .unwrap()
            .iter()
            .map(|value| value.as_str().unwrap())
            .collect();
        assert_eq!(values.len(), 2);
        assert!(values.iter().any(|value| value.ends_with("album/")));
    }
}
