use super::page::{concat, esc, label};
use super::shapes::{Canvas, Input, Item, Mark, Shape, Variant};
use crate::spec::Param;

const SWATCH: &str = "#000000";

fn control(item: &Item) -> String {
    let data = |kind: &str| format!("data-sub=\"{}\" data-type=\"{kind}\"", item.name);
    match item.input {
        Input::Text => format!(
            "<input type=\"text\" spellcheck=\"false\" {}>",
            data("text")
        ),
        Input::Long => format!(
            "<textarea rows=\"2\" spellcheck=\"false\" {}></textarea>",
            data("text")
        ),
        Input::Number { min, max, decimals } => format!(
            "<input type=\"number\" min=\"{min}\" max=\"{max}\" step=\"{}\" inputmode=\"decimal\" {}>",
            if decimals { "any" } else { "1" },
            data("number")
        ),
        Input::Choice(options) => {
            let mut html = format!("<select {}>", data("text"));
            if !item.main {
                html.push_str("<option value=\"\">Auto</option>");
            }
            for option in options {
                html.push_str(&format!("<option>{}</option>", esc(option)));
            }
            html.push_str("</select>");
            html
        }
        Input::Bool => format!(
            "<input type=\"checkbox\" class=\"switch\" {}>",
            data("bool")
        ),
        Input::Color => format!(
            "<span class=\"color\"><input type=\"color\" value=\"{SWATCH}\" data-swatch tabindex=\"-1\" aria-label=\"Pick a color\">\
             <input type=\"text\" placeholder=\"Default\" spellcheck=\"false\" {}></span>",
            data("text")
        ),
        Input::Date => format!("<input type=\"date\" {}>", data("text")),
        Input::Page => format!(
            "<input type=\"text\" placeholder=\"1, 2-4 or all\" value=\"1\" spellcheck=\"false\" {}>",
            data("page")
        ),
        Input::File => format!(
            "<span class=\"sub-file\" {}><input type=\"file\" accept=\"image/*\" hidden>\
             <button type=\"button\" class=\"btn small\" data-sub-pick>Choose image</button><span class=\"sub-file-name\"></span></span>",
            data("file")
        ),
    }
}

pub fn sub(item: &Item) -> String {
    let wide = matches!(item.input, Input::Long);
    if matches!(item.input, Input::Bool) {
        return format!(
            "<label class=\"sub check\">{}<span>{}</span></label>",
            control(item),
            esc(item.label)
        );
    }
    format!(
        "<label class=\"sub{}\"><span>{}</span>{}</label>",
        if wide { " wide" } else { "" },
        esc(item.label),
        control(item)
    )
}

fn coords(mark: Mark) -> String {
    if mark == Mark::Ink {
        return "<span class=\"ink-info\" data-ink>Drawn on the page</span>".to_owned();
    }
    let labels: &[&str] = match mark {
        Mark::Area | Mark::Rects => &["X", "Y", "Width", "Height"],
        Mark::Point => &["X", "Y"],
        Mark::Line => &["From X", "From Y", "To X", "To Y"],
        Mark::None | Mark::Ink => &[],
    };
    if labels.is_empty() {
        return String::new();
    }
    let inputs = concat(mark.coords().iter().zip(labels), |(name, text)| {
        format!(
            "<label class=\"coord\"><span>{text}</span><input type=\"number\" step=\"any\" min=\"0\" data-coord=\"{name}\"></label>"
        )
    });
    format!("<div class=\"coords\">{inputs}</div>")
}

fn row_template(index: usize, variant: &Variant) -> String {
    let main: String = variant
        .fields
        .iter()
        .filter(|item| item.main)
        .map(sub)
        .collect();
    let extra: String = variant
        .fields
        .iter()
        .filter(|item| !item.main)
        .map(sub)
        .collect();
    let extra = if extra.is_empty() {
        String::new()
    } else {
        format!(
            "<details class=\"row-more\"><summary>More</summary><div class=\"subs\">{extra}</div></details>"
        )
    };
    format!(
        "<template data-variant=\"{index}\" data-value=\"{}\" data-mark=\"{}\" data-label=\"{}\">\
         <li class=\"row\"><div class=\"row-head\"><span class=\"row-title\">{}</span><span class=\"row-where\"></span>\
         <span class=\"row-actions\"><button type=\"button\" data-move=\"-1\" aria-label=\"Move up\">\u{2191}</button>\
         <button type=\"button\" data-move=\"1\" aria-label=\"Move down\">\u{2193}</button>\
         <button type=\"button\" data-remove aria-label=\"Remove\">\u{d7}</button></span></div>\
         <div class=\"row-body\">{}<div class=\"subs\">{main}</div>{extra}</div></li></template>",
        esc(variant.value),
        variant.mark.slug(),
        esc(variant.label),
        esc(variant.label),
        coords(variant.mark)
    )
}

fn rows(
    param: &Param,
    key: Option<&str>,
    template: Option<&str>,
    canvas: Canvas,
    variants: &[Variant],
) -> String {
    let tools = concat(variants.iter().enumerate(), |(index, variant)| {
        let placed = variant.mark != Mark::None && canvas != Canvas::None;
        format!(
            "<button type=\"button\" class=\"tool-button{}\" data-add=\"{index}\"{}>{}{}</button>",
            if placed { " placed" } else { "" },
            if placed {
                " aria-pressed=\"false\""
            } else {
                ""
            },
            if placed { "" } else { "+ " },
            esc(variant.label)
        )
    });
    let templates: String = variants
        .iter()
        .enumerate()
        .map(|(index, variant)| row_template(index, variant))
        .collect();
    let stage = if canvas == Canvas::None {
        String::new()
    } else {
        format!(
            "<div class=\"canvas\" data-canvas=\"{}\"><p class=\"canvas-empty\">{}</p><div class=\"pages\"></div></div>",
            canvas.slug(),
            if canvas == Canvas::Pdf {
                "Choose a PDF above and its pages appear here. Pick a tool, then click or drag on a page."
            } else {
                "Choose an image above and it appears here. Drag on it to mark each area."
            }
        )
    };
    format!(
        "<div class=\"editor rows-editor\" data-field data-name=\"{}\" data-kind=\"rows\" data-key=\"{}\" data-template=\"{}\" data-canvas=\"{}\">\
         <div class=\"toolbar\" role=\"toolbar\">{tools}</div>{stage}<ol class=\"rows\"></ol>{templates}</div>",
        param.name,
        esc(key.unwrap_or_default()),
        esc(template.unwrap_or_default()),
        canvas.slug()
    )
}

fn record(param: &Param, items: &[Item]) -> String {
    let fields: String = items.iter().map(sub).collect();
    format!(
        "<div class=\"editor record\" data-field data-name=\"{}\" data-kind=\"record\"><div class=\"subs\">{fields}</div></div>",
        param.name
    )
}

fn pairs(param: &Param, form: &str, typed: bool) -> String {
    let (key, value) = match (param.name, form) {
        ("headers", _) => ("Header", "Value"),
        (_, "object") if typed => ("Claim", "Value"),
        _ => ("Name", "Value"),
    };
    format!(
        "<div class=\"editor pairs\" data-field data-name=\"{}\" data-kind=\"pairs\" data-form=\"{}\" data-typed=\"{}\">\
         <ol class=\"rows\"></ol><button type=\"button\" class=\"btn ghost small\" data-add-pair>+ Add</button>\
         <template><li class=\"pair\"><input type=\"text\" placeholder=\"{key}\" spellcheck=\"false\" data-pair-key>\
         <input type=\"text\" placeholder=\"{value}\" spellcheck=\"false\" data-pair-value>\
         <button type=\"button\" class=\"x\" data-remove-pair aria-label=\"Remove\">\u{d7}</button></li></template></div>",
        param.name,
        esc(form),
        u8::from(typed)
    )
}

fn options(param: &Param, values: &[&str]) -> String {
    let boxes = concat(values.iter(), |value| {
        format!(
            "<label class=\"check-chip\"><input type=\"checkbox\" value=\"{}\"><span>{}</span></label>",
            esc(value),
            esc(&label(value))
        )
    });
    format!(
        "<div class=\"editor checks\" data-field data-name=\"{}\" data-kind=\"options\">{boxes}</div>",
        param.name
    )
}

fn colors(param: &Param, stops: bool) -> String {
    let stop = if stops {
        "<input type=\"text\" class=\"stop\" placeholder=\"Stop, like 40%\" data-stop>"
    } else {
        ""
    };
    format!(
        "<div class=\"editor colors\" data-field data-name=\"{}\" data-kind=\"colors\">\
         <ol class=\"rows\"></ol><button type=\"button\" class=\"btn ghost small\" data-add-color>+ Add color</button>\
         <template><li class=\"color-row\"><span class=\"color\"><input type=\"color\" data-swatch tabindex=\"-1\" aria-label=\"Pick a color\">\
         <input type=\"text\" spellcheck=\"false\" data-color-value></span>{stop}\
         <button type=\"button\" class=\"x\" data-remove-color aria-label=\"Remove\">\u{d7}</button></li></template></div>",
        param.name
    )
}

fn numbers(param: &Param, per: &str, unit: &str) -> String {
    format!(
        "<div class=\"editor numbers\" data-field data-name=\"{}\" data-kind=\"numbers\" data-per=\"{}\" data-unit=\"{}\">\
         <p class=\"editor-empty\">Add files and a box for each one appears here.</p><ol class=\"rows\"></ol></div>",
        param.name,
        esc(per),
        esc(unit)
    )
}

fn tags(param: &Param) -> String {
    format!(
        "<div class=\"editor tags\" data-field data-name=\"{}\" data-kind=\"tags\"><ul class=\"tag-list\"></ul>\
         <input type=\"text\" placeholder=\"Type and press Enter\" spellcheck=\"false\" aria-label=\"Add {}\"></div>",
        param.name,
        esc(&label(param.name).to_lowercase())
    )
}

fn form_fields(param: &Param) -> String {
    format!(
        "<div class=\"editor form-fields\" data-field data-name=\"{}\" data-kind=\"formfields\">\
         <p class=\"editor-empty\">Choose a PDF form above and its fields appear here to fill in.</p>\
         <div class=\"subs\"></div></div>",
        param.name
    )
}

pub fn hint(shape: &Shape) -> Option<&'static str> {
    match shape {
        Shape::Rows {
            canvas: Canvas::Pdf,
            ..
        } => Some(
            "Pick a tool, then click or drag on a page. Each change is listed below, applied in order, and can be fine-tuned there.",
        ),
        Shape::Rows {
            canvas: Canvas::Image,
            ..
        } => Some("Drag on the image to mark each area. You can fine-tune the numbers below."),
        Shape::Rows { .. } => Some("Add as many as you need; they apply in order."),
        Shape::Numbers { .. } => {
            Some("One value for each file, in the order the files are listed.")
        }
        Shape::Tags => {
            Some("Type a value and press Enter. Press Backspace to remove the last one.")
        }
        Shape::FormFields => Some("Leave a field empty to keep what the form has."),
        Shape::Options(_)
        | Shape::Colors { .. }
        | Shape::Pairs { .. }
        | Shape::Files
        | Shape::Record(_) => None,
    }
}

pub fn render(shape: &Shape, param: &Param) -> String {
    match *shape {
        Shape::Rows {
            key,
            template,
            canvas,
            variants,
        } => rows(param, key, template, canvas, variants),
        Shape::Record(items) => record(param, items),
        Shape::Pairs { form, typed } => pairs(param, form, typed),
        Shape::Options(values) => options(param, values),
        Shape::Colors { stops } => colors(param, stops),
        Shape::Numbers { per, unit } => numbers(param, per, unit),
        Shape::Tags | Shape::Files => tags(param),
        Shape::FormFields => form_fields(param),
    }
}
