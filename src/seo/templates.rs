//! Shared by the public renderer and the WebAssembly snippet preview.
pub const DEFAULT_TITLE: &str = "%%title%% %%sep%% %%site%%";
pub const DEFAULT_DESCRIPTION: &str = "%%excerpt%%";

pub struct Variables<'a> {
    pub title: &'a str,
    pub site: &'a str,
    pub separator: &'a str,
    pub excerpt: &'a str,
    pub author: &'a str,
    pub year: &'a str,
}

impl Variables<'_> {
    pub fn expand(&self, template: &str) -> String {
        // Expand each variable once. Never interpret text inside an author's value.
        let mut out = String::new();
        let mut rest = template;
        while let Some((before, tail)) = rest.split_once("%%") {
            let Some((key, after)) = tail.split_once("%%") else {
                break;
            };
            out.push_str(before);
            out.push_str(match key {
                "title" => self.title,
                "site" | "sitename" => self.site,
                "sep" => self.separator,
                "excerpt" => self.excerpt,
                "author" => self.author,
                "year" => self.year,
                _ => key,
            });
            rest = after;
        }
        out.push_str(rest);
        out.trim().to_owned()
    }
}

pub fn summary(text: &str, limit: usize) -> String {
    let plain = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut chars = plain
        .chars()
        .filter(|c| !matches!(c, '*' | '~' | '`' | '#'));
    let mut result = chars.by_ref().take(limit).collect::<String>();
    if chars.next().is_some() {
        result.push('…')
    }
    result
}

#[test]
fn template_expansion_does_not_reinterpret_a_title() {
    let vars = Variables {
        title: "%%site%%",
        site: "Journal",
        separator: "·",
        excerpt: "An excerpt",
        author: "Editor",
        year: "2026",
    };
    assert_eq!(vars.expand(DEFAULT_TITLE), "%%site%% · Journal");
    assert_eq!(vars.expand(DEFAULT_DESCRIPTION), "An excerpt");
    assert_eq!(vars.expand("%%author%% / %%year%%"), "Editor / 2026");
}
