#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Input {
    Text,
    Long,
    Number { min: i64, max: i64, decimals: bool },
    Choice(&'static [&'static str]),
    Bool,
    Color,
    Date,
    Page,
    File,
}

#[derive(Debug, Clone, Copy)]
pub struct Item {
    pub name: &'static str,
    pub label: &'static str,
    pub input: Input,
    pub main: bool,
}

const fn item(name: &'static str, label: &'static str, input: Input) -> Item {
    Item {
        name,
        label,
        input,
        main: false,
    }
}

const fn main(name: &'static str, label: &'static str, input: Input) -> Item {
    Item {
        name,
        label,
        input,
        main: true,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    None,
    Area,
    Rects,
    Point,
    Line,
    Ink,
}

impl Mark {
    pub const fn slug(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Area => "area",
            Self::Rects => "rects",
            Self::Point => "point",
            Self::Line => "line",
            Self::Ink => "ink",
        }
    }

    pub const fn coords(self) -> &'static [&'static str] {
        match self {
            Self::None | Self::Ink => &[],
            Self::Area | Self::Rects => &["x", "y", "width", "height"],
            Self::Point => &["x", "y"],
            Self::Line => &["x1", "y1", "x2", "y2"],
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Variant {
    pub value: &'static str,
    pub label: &'static str,
    pub mark: Mark,
    pub fields: &'static [Item],
}

const fn variant(
    value: &'static str,
    label: &'static str,
    mark: Mark,
    fields: &'static [Item],
) -> Variant {
    Variant {
        value,
        label,
        mark,
        fields,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Canvas {
    None,
    Pdf,
    Image,
}

impl Canvas {
    pub const fn slug(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Pdf => "pdf",
            Self::Image => "image",
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub enum Shape {
    Tags,
    Options(&'static [&'static str]),
    Colors {
        stops: bool,
    },
    Numbers {
        per: &'static str,
        unit: &'static str,
    },
    Pairs {
        form: &'static str,
        typed: bool,
    },
    FormFields,
    Files,
    Record(&'static [Item]),
    Rows {
        key: Option<&'static str>,
        template: Option<&'static str>,
        canvas: Canvas,
        variants: &'static [Variant],
    },
}

const PAPERS: &[&str] = &["a3", "a4", "a5", "letter", "legal", "tabloid"];
const ALIGNS: &[&str] = &["left", "center", "right"];
const FONTS: &[&str] = &["regular", "bold", "mono"];
const NOTE_ICONS: &[&str] = &[
    "note",
    "comment",
    "key",
    "help",
    "paragraph",
    "newparagraph",
    "insert",
];
const ANGLES: &[&str] = &["90", "180", "270", "-90"];
const PERCENT: Input = Input::Number {
    min: 0,
    max: 1,
    decimals: true,
};
const POINTS: Input = Input::Number {
    min: 0,
    max: 100,
    decimals: true,
};

const PAGE: Item = main("page", "Page", Input::Page);
const OPACITY: Item = item("opacity", "Opacity", PERCENT);
const COMMENT: Item = item("comment", "Comment", Input::Text);
const FIELD_NAME: Item = main("name", "Name", Input::Text);

const PARTY: &[Item] = &[
    main("name", "Name", Input::Text),
    main("address", "Address", Input::Long),
    item("email", "Email", Input::Text),
    item("phone", "Phone", Input::Text),
    item("tax_id", "Tax ID", Input::Text),
    item("website", "Website", Input::Text),
    item("contact", "Contact person", Input::Text),
];

const LINE_ITEM: &[Variant] = &[variant(
    "item",
    "Line item",
    Mark::None,
    &[
        main("description", "Description", Input::Text),
        main(
            "quantity",
            "Quantity",
            Input::Number {
                min: 0,
                max: 1_000_000_000,
                decimals: true,
            },
        ),
        main(
            "unit_price",
            "Unit price",
            Input::Number {
                min: 0,
                max: 1_000_000_000_000,
                decimals: true,
            },
        ),
        item("unit", "Unit", Input::Text),
        item(
            "tax_rate",
            "Tax rate %",
            Input::Number {
                min: 0,
                max: 100,
                decimals: true,
            },
        ),
        item("sku", "SKU", Input::Text),
        item("date", "Date", Input::Date),
        item("category", "Category", Input::Text),
        item("note", "Note", Input::Text),
    ],
)];

const EDIT_OPS: &[Variant] = &[
    variant(
        "text",
        "Text",
        Mark::Point,
        &[
            PAGE,
            main("text", "Text", Input::Long),
            main(
                "font_size",
                "Size",
                Input::Number {
                    min: 1,
                    max: 500,
                    decimals: true,
                },
            ),
            main("font", "Font", Input::Choice(FONTS)),
            main("color", "Color", Input::Color),
            item("align", "Align", Input::Choice(ALIGNS)),
            item(
                "width",
                "Box width",
                Input::Number {
                    min: 1,
                    max: 20_000,
                    decimals: true,
                },
            ),
            item(
                "rotate",
                "Rotate",
                Input::Number {
                    min: -360,
                    max: 360,
                    decimals: true,
                },
            ),
            item(
                "line_height",
                "Line height",
                Input::Number {
                    min: 0,
                    max: 5,
                    decimals: true,
                },
            ),
            OPACITY,
        ],
    ),
    variant(
        "image",
        "Image",
        Mark::Area,
        &[
            PAGE,
            main("path", "Image", Input::File),
            item(
                "rotate",
                "Rotate",
                Input::Number {
                    min: -360,
                    max: 360,
                    decimals: true,
                },
            ),
            OPACITY,
        ],
    ),
    variant(
        "whiteout",
        "White out",
        Mark::Area,
        &[PAGE, item("color", "Color", Input::Color)],
    ),
    variant(
        "rect",
        "Rectangle",
        Mark::Area,
        &[
            PAGE,
            main("fill", "Fill", Input::Color),
            main("stroke", "Border", Input::Color),
            item("stroke_width", "Border width", POINTS),
            OPACITY,
        ],
    ),
    variant(
        "ellipse",
        "Ellipse",
        Mark::Area,
        &[
            PAGE,
            main("fill", "Fill", Input::Color),
            main("stroke", "Border", Input::Color),
            item("stroke_width", "Border width", POINTS),
            OPACITY,
        ],
    ),
    variant(
        "line",
        "Line",
        Mark::Line,
        &[
            PAGE,
            main("color", "Color", Input::Color),
            main("width", "Thickness", POINTS),
            OPACITY,
        ],
    ),
    variant(
        "rotate",
        "Rotate page",
        Mark::None,
        &[PAGE, main("angle", "Angle", Input::Choice(ANGLES))],
    ),
    variant("delete", "Delete page", Mark::None, &[PAGE]),
    variant(
        "blank",
        "Insert blank page",
        Mark::None,
        &[
            main(
                "after",
                "After page",
                Input::Number {
                    min: 0,
                    max: 100_000,
                    decimals: false,
                },
            ),
            main("size", "Paper", Input::Choice(PAPERS)),
            item("landscape", "Landscape", Input::Bool),
            item(
                "count",
                "Pages",
                Input::Number {
                    min: 1,
                    max: 100,
                    decimals: false,
                },
            ),
        ],
    ),
];

const MARKUP: &[Item] = &[
    PAGE,
    main("color", "Color", Input::Color),
    item("opacity", "Opacity", PERCENT),
    COMMENT,
];

const MARKUP_SEARCH: &[Item] = &[
    main("page", "Pages", Input::Page),
    main("text", "Find text", Input::Text),
    main("color", "Color", Input::Color),
    item("match_case", "Match case", Input::Bool),
    item("whole_word", "Whole words", Input::Bool),
    item("first_only", "First match only", Input::Bool),
    item("regex", "Text is a regular expression", Input::Bool),
    item("opacity", "Opacity", PERCENT),
    COMMENT,
];

const ANNOTATIONS: &[Variant] = &[
    variant("highlight", "Highlight", Mark::Rects, MARKUP),
    variant("underline", "Underline", Mark::Rects, MARKUP),
    variant("strikeout", "Strike out", Mark::Rects, MARKUP),
    variant("squiggly", "Squiggly", Mark::Rects, MARKUP),
    variant("highlight", "Highlight text", Mark::None, MARKUP_SEARCH),
    variant(
        "note",
        "Sticky note",
        Mark::Point,
        &[
            PAGE,
            main("text", "Note", Input::Long),
            main("icon", "Icon", Input::Choice(NOTE_ICONS)),
            main("color", "Color", Input::Color),
            item("open", "Open by default", Input::Bool),
            OPACITY,
        ],
    ),
    variant(
        "freetext",
        "Text box",
        Mark::Area,
        &[
            PAGE,
            main("text", "Text", Input::Long),
            main(
                "font_size",
                "Size",
                Input::Number {
                    min: 1,
                    max: 200,
                    decimals: true,
                },
            ),
            main("color", "Color", Input::Color),
            item("background", "Background", Input::Color),
            item("border", "Border", Input::Color),
            item("border_width", "Border width", POINTS),
            item("align", "Align", Input::Choice(ALIGNS)),
            OPACITY,
        ],
    ),
    variant(
        "ink",
        "Pen",
        Mark::Ink,
        &[
            PAGE,
            main("color", "Color", Input::Color),
            main("width", "Thickness", POINTS),
            OPACITY,
            COMMENT,
        ],
    ),
    variant(
        "rectangle",
        "Rectangle",
        Mark::Area,
        &[
            PAGE,
            main("color", "Border", Input::Color),
            main("fill", "Fill", Input::Color),
            item("border_width", "Border width", POINTS),
            OPACITY,
            COMMENT,
        ],
    ),
    variant(
        "ellipse",
        "Ellipse",
        Mark::Area,
        &[
            PAGE,
            main("color", "Border", Input::Color),
            main("fill", "Fill", Input::Color),
            item("border_width", "Border width", POINTS),
            OPACITY,
            COMMENT,
        ],
    ),
];

const REDACT_AREAS: &[Variant] = &[variant("area", "Black out", Mark::Area, &[PAGE])];
const FORM_FIELDS: &[Variant] = &[
    variant("text", "Text field", Mark::Area, &[PAGE, FIELD_NAME]),
    variant("multiline", "Text area", Mark::Area, &[PAGE, FIELD_NAME]),
    variant("checkbox", "Checkbox", Mark::Area, &[PAGE, FIELD_NAME]),
    variant(
        "dropdown",
        "Dropdown",
        Mark::Area,
        &[
            PAGE,
            FIELD_NAME,
            main("options", "Choices, separated by commas", Input::Text),
        ],
    ),
];
const IMAGE_REGIONS: &[Variant] = &[variant("region", "Hide area", Mark::Area, &[])];

const SORT_KEYS: &[Variant] = &[variant(
    "sort",
    "Sort by",
    Mark::None,
    &[
        main("column", "Column", Input::Text),
        main("direction", "Order", Input::Choice(&["asc", "desc"])),
    ],
)];

const CONDITIONS: &[Variant] = &[variant(
    "where",
    "Condition",
    Mark::None,
    &[
        main("column", "Column", Input::Text),
        main(
            "operator",
            "Test",
            Input::Choice(&[
                "=",
                "!=",
                ">",
                ">=",
                "<",
                "<=",
                "contains",
                "startswith",
                "endswith",
                "matches",
                "empty",
            ]),
        ),
        main("value", "Value", Input::Text),
    ],
)];

pub fn prominent(tool: &str, param: &str) -> bool {
    matches!(
        shape(tool, param),
        Some(
            Shape::FormFields
                | Shape::Rows {
                    canvas: Canvas::Pdf | Canvas::Image,
                    ..
                }
        )
    ) || matches!((tool, param), ("business-document", "client"))
}

pub fn help(tool: &str, param: &str) -> Option<&'static str> {
    Some(match (tool, param) {
        ("business-document", "seller") => "You, the business issuing the document.",
        ("business-document", "client") => "Who the document is for.",
        ("business-document", "ship_to") => "Where the goods go, if different from the client.",
        ("business-document", "items") => "One row for each product or service.",
        ("jwt-sign", "claims") => {
            "Values that look like numbers, true, false or null are sent as such; anything else is text."
        }
        ("query-string-build", "params") => "Repeat a name to send it more than once.",
        _ => return None,
    })
}

pub fn summary(tool: &str) -> Option<&'static str> {
    match tool {
        "pdf-edit" => Some(
            "Add text, images, shapes and white-out to PDF pages, and rotate, delete or insert pages",
        ),
        "query-string-build" => {
            Some("Build a URL query string from names and values, with repeated and nested keys")
        }
        _ => None,
    }
}

pub fn shape(tool: &str, param: &str) -> Option<Shape> {
    Some(match (tool, param) {
        ("gif-maker", "delays") => Shape::Numbers {
            per: "input",
            unit: "ms",
        },
        ("audio-mix", "gains") => Shape::Numbers {
            per: "input",
            unit: "dB",
        },
        ("audio-mix", "offsets") => Shape::Numbers {
            per: "input",
            unit: "s",
        },
        ("pdf-annotate", "annotations") => Shape::Rows {
            key: Some("type"),
            template: None,
            canvas: Canvas::Pdf,
            variants: ANNOTATIONS,
        },
        ("pdf-edit", "operations") => Shape::Rows {
            key: Some("op"),
            template: None,
            canvas: Canvas::Pdf,
            variants: EDIT_OPS,
        },
        ("pdf-redact", "areas") => Shape::Rows {
            key: None,
            template: None,
            canvas: Canvas::Pdf,
            variants: REDACT_AREAS,
        },
        ("image-redact", "regions") => Shape::Rows {
            key: None,
            template: Some("{x},{y},{width},{height}"),
            canvas: Canvas::Image,
            variants: IMAGE_REGIONS,
        },
        ("csv-sort-filter", "sort") => Shape::Rows {
            key: None,
            template: Some("{column}:{direction}"),
            canvas: Canvas::None,
            variants: SORT_KEYS,
        },
        ("csv-sort-filter", "where") => Shape::Rows {
            key: None,
            template: Some("{column} {operator} {value}"),
            canvas: Canvas::None,
            variants: CONDITIONS,
        },
        ("business-document", "items") => Shape::Rows {
            key: None,
            template: None,
            canvas: Canvas::None,
            variants: LINE_ITEM,
        },
        ("business-document", "seller" | "client" | "ship_to") => Shape::Record(PARTY),
        ("pdf-forms", "fields") => Shape::Rows {
            key: Some("type"),
            template: None,
            canvas: Canvas::Pdf,
            variants: FORM_FIELDS,
        },
        ("pdf-forms", "values") => Shape::FormFields,
        ("jwt-sign", "claims") => Shape::Pairs {
            form: "object",
            typed: true,
        },
        ("query-string-build", "params") => Shape::Pairs {
            form: "object",
            typed: false,
        },
        ("http-client" | "http-snippet", "headers") => Shape::Pairs {
            form: ": ",
            typed: false,
        },
        ("http-client", "query" | "form" | "multipart") | ("http-snippet", "form") => {
            Shape::Pairs {
                form: "=",
                typed: false,
            }
        }
        ("image-to-ico", "sizes") => Shape::Options(&["16", "24", "32", "48", "64", "128", "256"]),
        ("pdf-redact", "patterns") => {
            Shape::Options(&["emails", "phones", "cards", "ssn", "ips", "urls", "dates"])
        }
        ("text-redact", "kinds") => {
            Shape::Options(&["emails", "phones", "cards", "ips", "urls", "ssn"])
        }
        ("pdf-annotate", "kinds") => Shape::Options(&[
            "highlight",
            "underline",
            "strikeout",
            "squiggly",
            "note",
            "freetext",
            "ink",
            "rectangle",
            "ellipse",
            "line",
            "polygon",
            "polyline",
            "stamp",
            "caret",
            "fileattachment",
            "sound",
            "redact",
            "link",
        ]),
        ("css-gradient", "colors") => Shape::Colors { stops: true },
        ("background-generator" | "gradient-image" | "mesh-gradient-generator", "colors") => {
            Shape::Colors { stops: false }
        }
        ("tar-create" | "zip-create", "input") => Shape::Files,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry;
    use crate::spec::Kind;

    #[test]
    fn every_json_input_has_an_editor() {
        for tool in registry::tools() {
            for param in tool.params {
                if matches!(param.kind, Kind::Json) {
                    assert!(
                        shape(tool.name, param.name).is_some(),
                        "{}.{} is JSON but has no editor",
                        tool.name,
                        param.name
                    );
                }
            }
        }
    }

    #[test]
    fn editors_never_explain_themselves_in_json() {
        for tool in registry::tools() {
            for param in tool.params {
                let Some(shape) = shape(tool.name, param.name) else {
                    continue;
                };
                let shown = help(tool.name, param.name)
                    .or_else(|| super::super::editors::hint(&shape))
                    .unwrap_or(param.help);
                assert!(
                    !shown.contains('{') && !shown.contains("JSON"),
                    "{}.{} shows: {shown}",
                    tool.name,
                    param.name
                );
            }
        }
    }

    #[test]
    fn every_shape_names_a_real_input() {
        let pairs = [
            ("gif-maker", "delays"),
            ("pdf-edit", "operations"),
            ("pdf-annotate", "kinds"),
            ("image-redact", "regions"),
            ("csv-sort-filter", "where"),
            ("http-client", "multipart"),
            ("zip-create", "input"),
            ("css-gradient", "colors"),
        ];
        for (tool, param) in pairs {
            let found = registry::find(tool).unwrap();
            assert!(found.tool.param(param).is_some(), "{tool}.{param}");
            assert!(shape(tool, param).is_some(), "{tool}.{param}");
        }
        for tool in registry::tools() {
            for param in tool.params {
                if let Some(Shape::Numbers { per, .. }) = shape(tool.name, param.name) {
                    assert!(tool.param(per).is_some(), "{}.{per}", tool.name);
                }
            }
        }
    }
}
