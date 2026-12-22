use super::Group;

// Each row is a single choice. Themes can override the corresponding
// data-design selectors without accepting CSS from a post.
pub const OPTIONS: &[Group] = &[
    (
        "Text color",
        &[
            ("tone-accent", "Accent"),
            ("tone-soft", "Muted"),
            ("tone-ink", "Ink"),
            ("tone-white", "White"),
            ("tone-blue", "Blue"),
            ("tone-rust", "Rust"),
        ],
    ),
    (
        "Background",
        &[
            ("bg-wash", "Subtle"),
            ("bg-ink", "Ink"),
            ("bg-paper", "Paper"),
            ("bg-violet", "Violet"),
        ],
    ),
    (
        "Font family",
        &[
            ("font-sans", "Sans serif"),
            ("font-serif", "Serif"),
            ("font-mono", "Monospace"),
        ],
    ),
    (
        "Font size",
        &[
            ("size-small", "Small"),
            ("size-large", "Large"),
            ("size-xl", "Extra large"),
        ],
    ),
    (
        "Font weight",
        &[
            ("weight-regular", "Regular"),
            ("weight-medium", "Medium"),
            ("weight-bold", "Bold"),
        ],
    ),
    (
        "Line height",
        &[
            ("line-tight", "Tight"),
            ("line-normal", "Normal"),
            ("line-loose", "Loose"),
        ],
    ),
    (
        "Letter spacing",
        &[("tracking-tight", "Tight"), ("tracking-wide", "Wide")],
    ),
    (
        "Letter case",
        &[
            ("case-upper", "Uppercase"),
            ("case-lower", "Lowercase"),
            ("case-title", "Capitalize"),
        ],
    ),
    (
        "Padding",
        &[
            ("pad-none", "None"),
            ("pad-sm", "Small"),
            ("pad-md", "Medium"),
            ("pad-lg", "Large"),
        ],
    ),
    (
        "Vertical margin",
        &[
            ("space-none", "None"),
            ("space-sm", "Small"),
            ("space-md", "Medium"),
            ("space-lg", "Large"),
        ],
    ),
    (
        "Border",
        &[
            ("line-solid", "Solid"),
            ("line-dashed", "Dashed"),
            ("line-double", "Double"),
        ],
    ),
    (
        "Corner radius",
        &[
            ("radius-sm", "Small"),
            ("radius-md", "Medium"),
            ("radius-lg", "Large"),
        ],
    ),
    (
        "Shadow",
        &[("shadow-soft", "Soft"), ("shadow-hard", "Hard")],
    ),
];

pub fn selected(input: &str) -> Vec<String> {
    if input.is_empty() {
        return Vec::new();
    }
    OPTIONS
        .iter()
        .filter_map(|(_, choices)| {
            let value = input
                .split_ascii_whitespace()
                .find(|token| choices.iter().any(|(id, _)| id == token))?;
            Some(value.to_owned())
        })
        .collect()
}

#[test]
fn keep_one_known_value_per_control() {
    assert_eq!(
        selected("font-mono font-serif bad(); tone-white"),
        ["tone-white", "font-mono"]
    );
}
