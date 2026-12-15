use super::page::{concat, esc, field, icon, is_file, title};
use super::shapes::{self, Item, Mark, Shape, Variant};
use crate::registry::{Category, Found};
use crate::spec::{self, Kind, Param};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Workspace {
    PdfEditor,
    Pdf,
    Image,
    Media,
    Files,
    Text,
    Live,
}

impl Workspace {
    pub const fn slug(self) -> &'static str {
        match self {
            Self::PdfEditor => "editor",
            Self::Pdf => "pdf",
            Self::Image => "image",
            Self::Media => "media",
            Self::Files => "files",
            Self::Text => "text",
            Self::Live => "live",
        }
    }
}

struct Group {
    tool: &'static str,
    param: &'static str,
    label: &'static str,
    only: &'static [&'static str],
}

const EDITOR_GROUPS: &[(&str, &[Group])] = &[
    (
        "pdf-edit",
        &[
            Group {
                tool: "pdf-edit",
                param: "operations",
                label: "Add",
                only: &["text", "image", "whiteout", "rect", "ellipse", "line"],
            },
            Group {
                tool: "pdf-annotate",
                param: "annotations",
                label: "Mark up",
                only: &["highlight", "underline", "strikeout", "note", "ink"],
            },
            Group {
                tool: "pdf-redact",
                param: "areas",
                label: "Redact",
                only: &["area"],
            },
        ],
    ),
    (
        "pdf-annotate",
        &[Group {
            tool: "pdf-annotate",
            param: "annotations",
            label: "Annotate",
            only: &[],
        }],
    ),
    (
        "pdf-redact",
        &[Group {
            tool: "pdf-redact",
            param: "areas",
            label: "Redact",
            only: &[],
        }],
    ),
    (
        "image-redact",
        &[Group {
            tool: "image-redact",
            param: "regions",
            label: "Hide",
            only: &[],
        }],
    ),
];

const TOOL_ICONS: &[(&str, &str)] = &[
    ("select", "<path d=\"M5 3l14 8-6 1.5L10 19z\"/>"),
    ("text", "<path d=\"M5 6V4h14v2M12 4v16M9 20h6\"/>"),
    (
        "image",
        "<rect x=\"3\" y=\"4\" width=\"18\" height=\"16\" rx=\"2\"/><circle cx=\"9\" cy=\"10\" r=\"1.6\"/><path d=\"m3 17 5-5 4 4 3-3 6 6\"/>",
    ),
    (
        "whiteout",
        "<path d=\"m7 21-4-4 10-10 7 7-7 7z\"/><path d=\"M10 21h11\"/>",
    ),
    (
        "rect",
        "<rect x=\"4\" y=\"5\" width=\"16\" height=\"14\" rx=\"1\"/>",
    ),
    (
        "rectangle",
        "<rect x=\"4\" y=\"5\" width=\"16\" height=\"14\" rx=\"1\"/>",
    ),
    (
        "ellipse",
        "<ellipse cx=\"12\" cy=\"12\" rx=\"9\" ry=\"7\"/>",
    ),
    ("line", "<path d=\"M5 19 19 5\"/>"),
    (
        "highlight",
        "<path d=\"m9 11 6-6 4 4-6 6zM9 11l-4 4v3h3l4-4\"/><path d=\"M3 21h18\"/>",
    ),
    ("underline", "<path d=\"M7 4v7a5 5 0 0 0 10 0V4M5 20h14\"/>"),
    (
        "strikeout",
        "<path d=\"M4 12h16M16 6.5C15 5 13.6 4.5 12 4.5c-2.5 0-4 1.3-4 3 0 4 8 2.5 8 6.5 0 1.9-1.7 3.5-4.3 3.5-1.8 0-3.3-.6-4.2-2\"/>",
    ),
    (
        "squiggly",
        "<path d=\"M3 15c2-3 3-3 5 0s3 3 5 0 3-3 5 0 2 2 3 1M6 4v6M12 4v6\"/>",
    ),
    (
        "note",
        "<path d=\"M4 4h16v11l-5 5H4z\"/><path d=\"M15 20v-5h5\"/>",
    ),
    (
        "freetext",
        "<rect x=\"3\" y=\"5\" width=\"18\" height=\"14\" rx=\"2\"/><path d=\"M8 10h8M12 10v5\"/>",
    ),
    ("ink", "<path d=\"M3 20c3-1 4-5 7-5s2 4 5 4 4-6 6-9\"/>"),
    (
        "area",
        "<rect x=\"4\" y=\"7\" width=\"16\" height=\"10\" fill=\"currentColor\"/>",
    ),
    (
        "region",
        "<rect x=\"4\" y=\"7\" width=\"16\" height=\"10\" fill=\"currentColor\"/>",
    ),
];

const ICON_UNDO: &str = "<svg viewBox=\"0 0 24 24\"><path d=\"M9 14 4 9l5-5\"/><path d=\"M4 9h10a6 6 0 0 1 0 12h-3\"/></svg>";
const ICON_REDO: &str = "<svg viewBox=\"0 0 24 24\"><path d=\"m15 14 5-5-5-5\"/><path d=\"M20 9H10a6 6 0 0 0 0 12h3\"/></svg>";
const ICON_MINUS: &str = "<svg viewBox=\"0 0 24 24\"><circle cx=\"11\" cy=\"11\" r=\"7\"/><path d=\"M8 11h6M20 20l-4-4\"/></svg>";
const ICON_PLUS: &str = "<svg viewBox=\"0 0 24 24\"><circle cx=\"11\" cy=\"11\" r=\"7\"/><path d=\"M8 11h6M11 8v6M20 20l-4-4\"/></svg>";
const ICON_FIT: &str =
    "<svg viewBox=\"0 0 24 24\"><path d=\"M4 9V4h5M20 9V4h-5M4 15v5h5M20 15v5h-5\"/></svg>";
const ICON_ROTATE_LEFT: &str = "<svg viewBox=\"0 0 24 24\"><path d=\"M4 4v6h6\"/><path d=\"M4.5 15a8 8 0 1 0 1.9-8.3L4 10\"/></svg>";
const ICON_ROTATE_RIGHT: &str = "<svg viewBox=\"0 0 24 24\"><path d=\"M20 4v6h-6\"/><path d=\"M19.5 15a8 8 0 1 1-1.9-8.3L20 10\"/></svg>";
const ICON_TRASH: &str =
    "<svg viewBox=\"0 0 24 24\"><path d=\"M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13\"/></svg>";
const ICON_PAGE_PLUS: &str =
    "<svg viewBox=\"0 0 24 24\"><path d=\"M6 3h8l4 4v14H6z\"/><path d=\"M12 10v6M9 13h6\"/></svg>";
const ICON_PLAY: &str =
    "<svg viewBox=\"0 0 24 24\"><path d=\"M7 4v16l13-8z\" fill=\"currentColor\"/></svg>";
const ICON_UPLOAD: &str =
    "<svg viewBox=\"0 0 24 24\"><path d=\"M12 16V4M7 9l5-5 5 5M4 16v4h16v-4\"/></svg>";

fn tool_icon(value: &str) -> &'static str {
    TOOL_ICONS
        .iter()
        .find(|(name, _)| *name == value)
        .map_or("<circle cx=\"12\" cy=\"12\" r=\"6\"/>", |(_, path)| path)
}

fn primary(found: &Found, params: &[&'static Param]) -> Option<&'static Param> {
    params
        .iter()
        .copied()
        .find(|param| is_file(found.tool.name, param) && param.required)
}

pub fn kind(found: &Found) -> Workspace {
    let name = found.tool.name;
    if EDITOR_GROUPS.iter().any(|(tool, _)| *tool == name) {
        return Workspace::PdfEditor;
    }
    let params: Vec<&'static Param> = found.tool.params.iter().collect();
    if primary(found, &params).is_some() {
        return match found.tool.category {
            Category::Pdf => Workspace::Pdf,
            Category::Image | Category::Design | Category::Social => Workspace::Image,
            Category::Media => Workspace::Media,
            _ => Workspace::Files,
        };
    }
    let long_text = found.tool.params.iter().any(|param| {
        matches!(param.kind, Kind::Text { max, .. } if max > spec::SHORT_MAX) && param.required
    });
    if long_text {
        Workspace::Text
    } else {
        Workspace::Live
    }
}

fn accept(workspace: Workspace) -> &'static str {
    match workspace {
        Workspace::Pdf | Workspace::PdfEditor => " accept=\"application/pdf,.pdf\"",
        Workspace::Image => {
            " accept=\"image/*,.heic,.heif,.heics,.jxl,.psd,.tif,.tiff,.svg,.ico,.icns,.qoi,.exr,.hdr,.jp2,.dds,.tga\""
        }
        Workspace::Media => " accept=\"audio/*,video/*\"",
        Workspace::Files | Workspace::Text | Workspace::Live => "",
    }
}

fn picker(param: &Param, workspace: Workspace) -> String {
    let multiple = matches!(param.kind, Kind::Files { .. } | Kind::List { .. });
    format!(
        "<div class=\"picker primary\" data-field data-name=\"{}\" data-kind=\"{}\">\
         <input type=\"file\" hidden{}{}><div class=\"drop has-list\">\
         <ul class=\"files\"></ul><button type=\"button\" class=\"btn ghost small add\" data-pick>{}</button></div></div>",
        param.name,
        if multiple { "files" } else { "file" },
        if multiple { " multiple" } else { "" },
        accept(workspace),
        if multiple {
            "+ Add files"
        } else {
            "Replace file"
        },
    )
}

fn empty_stage(param: &Param, workspace: Workspace) -> String {
    let multiple = matches!(param.kind, Kind::Files { .. } | Kind::List { .. });
    let noun = match workspace {
        Workspace::Pdf | Workspace::PdfEditor => {
            if multiple {
                "PDF files"
            } else {
                "a PDF"
            }
        }
        Workspace::Image => {
            if multiple {
                "images"
            } else {
                "an image"
            }
        }
        Workspace::Media => {
            if multiple {
                "audio or video files"
            } else {
                "an audio or video file"
            }
        }
        _ => {
            if multiple {
                "files"
            } else {
                "a file"
            }
        }
    };
    format!(
        "<div class=\"stage-empty\" data-empty><div class=\"drop-hero\"><span class=\"drop-icon\">{ICON_UPLOAD}</span>\
         <button type=\"button\" class=\"btn cta xl\" data-pick-primary>Choose {noun}</button>\
         <small>or drop {}, or paste from the clipboard</small></div></div>",
        if multiple { "them here" } else { "it here" }
    )
}

fn stage_bar(extra: &str) -> String {
    format!(
        "<div class=\"stage-bar\">{extra}<span class=\"grow\"></span>\
         <div class=\"view-switch\" role=\"group\" aria-label=\"Show\" hidden>\
         <button type=\"button\" data-show=\"original\" aria-pressed=\"true\">Original</button>\
         <button type=\"button\" data-show=\"result\" aria-pressed=\"false\">Result</button></div>\
         <div class=\"zoom\" role=\"group\" aria-label=\"Zoom\">\
         <button type=\"button\" class=\"icon-button\" data-zoom=\"out\" aria-label=\"Zoom out\" title=\"Zoom out\">{ICON_MINUS}</button>\
         <span class=\"zoom-level\" data-zoom-level>100%</span>\
         <button type=\"button\" class=\"icon-button\" data-zoom=\"in\" aria-label=\"Zoom in\" title=\"Zoom in\">{ICON_PLUS}</button>\
         <button type=\"button\" class=\"icon-button\" data-zoom=\"fit\" aria-label=\"Fit to width\" title=\"Fit to width\">{ICON_FIT}</button></div></div>"
    )
}

fn pdf_view(editor: bool) -> String {
    let rail_actions = if editor {
        format!(
            "<span class=\"rail-actions\">\
             <button type=\"button\" class=\"icon-button\" data-page-op=\"rotate-left\" aria-label=\"Rotate page left\" title=\"Rotate page left\">{ICON_ROTATE_LEFT}</button>\
             <button type=\"button\" class=\"icon-button\" data-page-op=\"rotate-right\" aria-label=\"Rotate page right\" title=\"Rotate page right\">{ICON_ROTATE_RIGHT}</button>\
             <button type=\"button\" class=\"icon-button\" data-page-op=\"delete\" aria-label=\"Delete page\" title=\"Delete page\">{ICON_TRASH}</button></span>"
        )
    } else {
        String::new()
    };
    let rail_foot = if editor {
        format!(
            "<div class=\"rail-foot\"><button type=\"button\" class=\"btn small\" data-page-op=\"blank\">{ICON_PAGE_PLUS}Insert blank page</button></div>"
        )
    } else {
        String::new()
    };
    format!(
        "<div class=\"doc-view\" data-pdf-view hidden><div class=\"rail\"><div class=\"rail-head\"><span data-page-count>Pages</span>{rail_actions}</div>\
         <p class=\"rail-hint\" data-rail-hint hidden></p><div class=\"thumbs\" data-thumbs></div>{rail_foot}</div>\
         <div class=\"viewport\" data-viewport><div class=\"pages\" data-pages></div><p class=\"loading\" data-loading hidden>Rendering pages\u{2026}</p></div></div>"
    )
}

fn stage(
    workspace: Workspace,
    media: Workspace,
    primary: Option<&Param>,
    main_text: Option<&Param>,
) -> String {
    let empty = primary
        .map(|param| empty_stage(param, media))
        .unwrap_or_default();
    match workspace {
        Workspace::PdfEditor | Workspace::Pdf => format!(
            "<section class=\"stage\" data-stage>{}{empty}{}</section>",
            stage_bar(""),
            pdf_view(workspace == Workspace::PdfEditor)
        ),
        Workspace::Image => format!(
            "<section class=\"stage\" data-stage>{}{empty}<div class=\"image-view\" data-image-view hidden>\
             <div class=\"viewport checker\" data-viewport><div class=\"frame\" data-frame><img data-image alt=\"\" draggable=\"false\"><svg class=\"overlay\" data-overlay></svg></div></div>\
             <div class=\"filmstrip\" data-strip hidden></div></div></section>",
            stage_bar("<span class=\"dims\" data-dims></span>")
        ),
        Workspace::Media => format!(
            "<section class=\"stage\" data-stage>{empty}<div class=\"media-view\" data-media-view hidden>\
             <div class=\"screen\" data-screen></div>\
             <div class=\"timeline\" data-timeline><canvas data-wave></canvas><div class=\"selection\" data-selection hidden>\
             <span class=\"handle\" data-handle=\"start\"></span><span class=\"handle\" data-handle=\"end\"></span></div>\
             <div class=\"playhead\" data-playhead></div><div class=\"markers\" data-markers></div></div>\
             <div class=\"transport\"><button type=\"button\" class=\"btn small\" data-play>{ICON_PLAY}<span>Play</span></button>\
             <span class=\"time\" data-time>0:00.0</span><span class=\"grow\"></span><span class=\"time faint\" data-range></span></div></div></section>"
        ),
        Workspace::Files => format!(
            "<section class=\"stage\" data-stage>{empty}<div class=\"files-view\" data-files-view hidden><ul class=\"file-cards\" data-file-cards></ul></div></section>"
        ),
        Workspace::Text => {
            let input = main_text
                .map(|param| field("", param, true))
                .unwrap_or_default();
            format!(
                "<section class=\"stage split\" data-stage><div class=\"pane\"><div class=\"pane-head\">Input</div><div class=\"pane-body\">{input}</div></div>\
                 <div class=\"pane\"><div class=\"pane-head\">Output<span class=\"grow\"></span><span class=\"live-state\" data-live-state></span></div>\
                 <div class=\"pane-body output\" data-output><p class=\"placeholder\">The result appears here as you type.</p></div></div></section>"
            )
        }
        Workspace::Live => {
            "<section class=\"stage live\" data-stage><div class=\"pane\"><div class=\"pane-head\">Result<span class=\"grow\"></span><span class=\"live-state\" data-live-state></span></div>\
             <div class=\"pane-body output\" data-output><p class=\"placeholder\">Fill in the settings and the result appears here.</p></div></div></section>"
                .to_owned()
        }
    }
}

fn sub_control(item: &Item) -> String {
    super::editors::sub(item)
}

fn editor_templates(tool: &str) -> (String, String) {
    let Some((_, groups)) = EDITOR_GROUPS.iter().find(|(name, _)| *name == tool) else {
        return (String::new(), String::new());
    };
    let mut toolbar = format!(
        "<button type=\"button\" class=\"tool-icon\" data-tool=\"select\" aria-pressed=\"true\" title=\"Select and move (V)\" aria-label=\"Select\"><svg viewBox=\"0 0 24 24\">{}</svg></button>",
        tool_icon("select")
    );
    let mut templates = String::new();
    for group in *groups {
        let Some(Shape::Rows { variants, key, .. }) = shapes::shape(group.tool, group.param) else {
            continue;
        };
        toolbar.push_str("<span class=\"tool-sep\"></span>");
        for (index, variant) in variants.iter().enumerate() {
            if variant.mark == Mark::None
                || (!group.only.is_empty() && !group.only.contains(&variant.value))
            {
                continue;
            }
            toolbar.push_str(&format!(
                "<button type=\"button\" class=\"tool-icon\" data-tool=\"{}:{index}\" aria-pressed=\"false\" title=\"{}: {}\" aria-label=\"{}\"><svg viewBox=\"0 0 24 24\">{}</svg></button>",
                group.tool,
                esc(group.label),
                esc(variant.label),
                esc(variant.label),
                tool_icon(variant.value)
            ));
            templates.push_str(&variant_template(group, key, index, variant));
        }
    }
    (toolbar, templates)
}

fn variant_template(group: &Group, key: Option<&str>, index: usize, variant: &Variant) -> String {
    let fields = concat(
        variant.fields.iter().filter(|item| item.name != "page"),
        sub_control,
    );
    format!(
        "<template data-object=\"{}:{index}\" data-group=\"{}\" data-param=\"{}\" data-key=\"{}\" data-value=\"{}\" data-mark=\"{}\" data-label=\"{}\"><div class=\"subs\">{fields}</div></template>",
        group.tool,
        group.tool,
        group.param,
        esc(key.unwrap_or_default()),
        esc(variant.value),
        variant.mark.slug(),
        esc(variant.label)
    )
}

fn verb(found: &Found, workspace: Workspace) -> String {
    match workspace {
        Workspace::PdfEditor if found.tool.category == Category::Pdf => "Export PDF".to_owned(),
        Workspace::PdfEditor => "Export".to_owned(),
        Workspace::Text | Workspace::Live if !found.tool.writes => "Run".to_owned(),
        _ => title(found.alias.map_or(found.tool.name, |alias| alias.name)),
    }
}

fn live(found: &Found, workspace: Workspace) -> bool {
    matches!(workspace, Workspace::Text | Workspace::Live)
        && !found.tool.network
        && !found.tool.isolated
}

pub fn render(found: &Found) -> String {
    let workspace = kind(found);
    let tool_name = found.tool.name;
    let media = if workspace == Workspace::PdfEditor && found.tool.category != Category::Pdf {
        Workspace::Image
    } else {
        workspace
    };
    let name = found.alias.map_or(tool_name, |alias| alias.name);
    let summary = shapes::summary(name).unwrap_or_else(|| {
        found
            .alias
            .map_or(found.tool.summary, |alias| alias.summary)
    });
    let preset = found.preset_values();
    let editor_params: Vec<&str> = EDITOR_GROUPS
        .iter()
        .find(|(tool, _)| *tool == tool_name)
        .map(|(_, groups)| {
            groups
                .iter()
                .filter(|group| group.tool == tool_name)
                .map(|group| group.param)
                .collect()
        })
        .unwrap_or_default();
    let params: Vec<&'static Param> = found
        .tool
        .params
        .iter()
        .filter(|param| {
            !matches!(param.kind, Kind::Out)
                && param.name != "overwrite"
                && !preset.contains_key(param.name)
                && !editor_params.contains(&param.name)
        })
        .collect();
    let primary = primary(found, &params);
    let main_text = (workspace == Workspace::Text)
        .then(|| {
            params.iter().copied().find(|param| {
                param.required
                    && matches!(param.kind, Kind::Text { max, .. } if max > spec::SHORT_MAX)
            })
        })
        .flatten();
    let rest: Vec<&'static Param> = params
        .iter()
        .copied()
        .filter(|param| {
            primary.is_none_or(|primary| primary.name != param.name)
                && main_text.is_none_or(|main| main.name != param.name)
        })
        .collect();
    let nothing_required = !rest.iter().any(|param| param.required);
    let shown: Vec<bool> = rest
        .iter()
        .enumerate()
        .map(|(index, param)| {
            param.required
                || param.positional
                || shapes::prominent(tool_name, param.name)
                || (nothing_required && index < 3)
                || matches!(workspace, Workspace::Live) && index < 8
        })
        .collect();
    let render = |want: bool| -> String {
        concat(
            rest.iter().zip(&shown).filter(|(_, shown)| **shown == want),
            |(param, _)| field(tool_name, param, false),
        )
    };
    let visible = render(true);
    let hidden = render(false);
    let hidden_count = shown.iter().filter(|shown| !**shown).count();
    let mut side = String::new();
    if workspace == Workspace::PdfEditor {
        side.push_str(
            "<section class=\"side-section\" data-props><h2 data-props-title>Document</h2><div data-props-body>\
             <p class=\"faint\" data-doc-info>Choose a PDF to start.</p></div></section>",
        );
    }
    if let Some(param) = primary {
        side.push_str(&format!(
            "<section class=\"side-section\"><h2>{}</h2>{}</section>",
            if matches!(param.kind, Kind::Files { .. } | Kind::List { .. }) {
                "Files"
            } else {
                "File"
            },
            picker(param, media)
        ));
    }
    if !visible.is_empty() {
        side.push_str(&format!(
            "<section class=\"side-section\"><h2>Settings</h2><div class=\"fields\">{visible}</div></section>"
        ));
    }
    if hidden_count > 0 {
        side.push_str(&format!(
            "<details class=\"side-section side-more\"><summary>More options ({hidden_count})</summary><div class=\"fields\">{hidden}</div></details>"
        ));
    }
    let solo = side.is_empty() && matches!(workspace, Workspace::Text | Workspace::Live);
    if !matches!(workspace, Workspace::Text | Workspace::Live) {
        side.push_str(
            "<section class=\"side-section side-output\" data-side-output hidden><h2>Output</h2><div data-side-result></div></section>",
        );
    }
    let (toolbar, templates) = if workspace == Workspace::PdfEditor {
        editor_templates(tool_name)
    } else {
        (String::new(), String::new())
    };
    let toolstrip = if toolbar.is_empty() {
        String::new()
    } else {
        format!(
            "<div class=\"toolstrip\" role=\"toolbar\" aria-label=\"Editing tools\">\
             <button type=\"button\" class=\"tool-icon\" data-undo disabled title=\"Undo (Cmd+Z)\" aria-label=\"Undo\">{ICON_UNDO}</button>\
             <button type=\"button\" class=\"tool-icon\" data-redo disabled title=\"Redo (Shift+Cmd+Z)\" aria-label=\"Redo\">{ICON_REDO}</button>\
             <span class=\"tool-sep\"></span>{toolbar}<span class=\"tool-hint\" data-tool-hint>Choose a PDF to start editing</span></div>"
        )
    };
    let category = found.tool.category;
    format!(
        "<form class=\"app run ws-{slug}\" data-tool=\"{name}\" data-workspace=\"{slug}\" data-category=\"{cat_slug}\"{live} novalidate>\
         <header class=\"app-head\">{icon}<div class=\"app-title\"><small>{category}</small><h1>{heading}</h1></div>\
         <p class=\"app-summary\" title=\"{summary}\">{summary}</p>\
         <div class=\"app-actions\"><span class=\"local-badge\" title=\"Files never leave this computer\"><i></i>Local</span>\
         <a class=\"btn\" data-download hidden>Download</a>\
         <button type=\"submit\" class=\"btn cta\" data-run>{verb}</button></div></header>\
         {toolstrip}<p class=\"error-bar\" role=\"alert\" data-error hidden></p>\
         <div class=\"app-body{solo}\">{stage}<aside class=\"side\" aria-label=\"Settings\">{side}</aside></div>\
         <footer class=\"status\"><span data-status-left>{status}</span><span class=\"grow\"></span><span data-status-right>Runs on this computer, nothing is uploaded</span><button type=\"button\" class=\"status-cancel\" data-cancel hidden>Cancel</button></footer>\
         {templates}\
         <template id=\"file-row\"><li draggable=\"true\"><span class=\"grip\" aria-hidden=\"true\">\u{2807}</span><span class=\"ext\"></span><button type=\"button\" class=\"name\" disabled></button>\
         <span class=\"size\"></span><button type=\"button\" class=\"x\" aria-label=\"Remove\">\u{d7}</button></li></template>\
         <template id=\"viewer\"><div class=\"viewer-bar\"><div class=\"meta\"><strong data-slot=\"name\"></strong><small data-slot=\"size\"></small></div>\
         <a class=\"btn cta\" data-slot=\"download\">Download</a>\
         <button type=\"button\" class=\"btn ghost close\" aria-label=\"Close\" data-close>\u{d7}</button></div>\
         <div class=\"viewer-body\" data-slot=\"body\"></div></template></form>",
        slug = workspace.slug(),
        solo = if solo { " solo" } else { "" },
        cat_slug = category.slug(),
        name = esc(name),
        live = if live(found, workspace) {
            " data-live"
        } else {
            ""
        },
        icon = icon(category.slug(), false),
        category = esc(category.label()),
        heading = esc(&title(name)),
        summary = esc(summary),
        verb = esc(&verb(found, workspace)),
        stage = stage(workspace, media, primary, main_text),
        status = if primary.is_some() {
            "No file yet"
        } else {
            "Ready"
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry;

    #[test]
    fn every_tool_gets_a_workspace_with_its_inputs() {
        for tool in registry::tools().iter().filter(|tool| tool.for_agents()) {
            let found = Found { tool, alias: None };
            let html = render(&found);
            assert!(html.contains("data-run"), "{}", tool.name);
            for param in tool.params {
                if matches!(param.kind, Kind::Out) || param.name == "overwrite" {
                    continue;
                }
                let handled_by_editor = EDITOR_GROUPS.iter().any(|(name, groups)| {
                    *name == tool.name
                        && groups
                            .iter()
                            .any(|group| group.tool == tool.name && group.param == param.name)
                });
                assert!(
                    handled_by_editor || html.contains(&format!("data-name=\"{}\"", param.name)),
                    "{} has no control for `{}`",
                    tool.name,
                    param.name
                );
            }
        }
    }

    #[test]
    fn workspaces_fit_the_tools() {
        let check = |name: &str, expected: Workspace| {
            let found = registry::find(name).unwrap();
            assert_eq!(kind(&found), expected, "{name}");
        };
        check("pdf-edit", Workspace::PdfEditor);
        check("image-redact", Workspace::PdfEditor);
        check("pdf-compress", Workspace::Pdf);
        check("image-resize", Workspace::Image);
        check("video-trim", Workspace::Media);
        check("kebab-case", Workspace::Text);
        check("qr-generator", Workspace::Live);
        check("zip-create", Workspace::Files);
    }
}
