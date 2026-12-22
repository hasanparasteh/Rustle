//! The editor and the public site share one renderer. The JSON API itself
//! treats blocks as ordinary custom fields.
use crate::domain::Content;
use crate::inline::safe_link;
use maud::{Html, html};
mod block;
pub mod design;
mod widgets;
pub use block::Block;

pub type Group = (&'static str, &'static [(&'static str, &'static str)]);
pub const GROUPS: &[Group] = &[
    (
        "Text",
        &[
            ("paragraph", "Paragraph"),
            ("h1", "Heading 1"),
            ("h2", "Heading 2"),
            ("h3", "Heading 3"),
            ("h4", "Heading 4"),
            ("h5", "Heading 5"),
            ("h6", "Heading 6"),
            ("list", "Bulleted list"),
            ("ordered", "Numbered list"),
            ("checklist", "Checklist"),
            ("quote", "Quote"),
            ("pullquote", "Pullquote"),
            ("table", "Table"),
            ("code", "Code"),
            ("pre", "Preformatted"),
            ("verse", "Verse"),
            ("address", "Address"),
            ("definition", "Definition list"),
            ("footnotes", "Footnotes"),
        ],
    ),
    (
        "Media",
        &[
            ("image", "Image"),
            ("video", "Video"),
            ("audio", "Audio"),
            ("file", "File"),
            ("gallery", "Gallery"),
            ("playlist", "Audio playlist"),
            ("cover", "Cover"),
            ("media-text", "Media & text"),
            ("embed", "Embed link"),
        ],
    ),
    (
        "Layout",
        &[
            ("columns", "Columns"),
            ("grid", "Grid"),
            ("group", "Group"),
            ("row", "Row"),
            ("stack", "Stack"),
            ("rule", "Separator"),
            ("spacer", "Spacer"),
            ("page-break", "Page break"),
            ("more", "Read more"),
            ("button", "Button"),
            ("buttons", "Buttons"),
            ("social", "Social links"),
            ("navigation", "Navigation"),
            ("toc", "Table of contents"),
        ],
    ),
    (
        "Interactive",
        &[
            ("details", "Details"),
            ("accordion", "Accordion"),
            ("tabs", "Tabs"),
            ("faq", "Question"),
            ("howto", "How-to step"),
            ("notice", "Notice"),
            ("callout", "Callout"),
            ("rating", "Rating"),
            ("progress", "Progress"),
        ],
    ),
    (
        "Site",
        &[
            ("latest-posts", "Latest posts"),
            ("page-list", "Page list"),
            ("home-link", "Home link"),
            ("site-title", "Site title"),
            ("site-logo", "Site logo"),
            ("site-description", "Site tagline"),
            ("post-title", "Post title"),
            ("post-author", "Author name"),
            ("post-excerpt", "Post excerpt"),
            ("post-image", "Featured image"),
            ("post-date", "Post date"),
            ("word-count", "Word count"),
            ("custom-field", "Custom field"),
            ("feed-link", "RSS link"),
        ],
    ),
];

pub fn known(kind: &str) -> bool {
    GROUPS
        .iter()
        .any(|(_, group)| group.iter().any(|(id, _)| *id == kind))
}

#[cfg(feature = "admin")]
pub const MAX_BLOCKS: usize = 500;

pub fn text(blocks: &[Block]) -> String {
    blocks
        .iter()
        .map(|b| {
            [b.label.as_str(), b.text.as_str()]
                .into_iter()
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join("\n")
        })
        .collect::<Vec<_>>()
        .join("\n\n")
}

pub fn blocks(content: &Content) -> Option<Vec<Block>> {
    let blocks: Vec<Block> = serde_json::from_value(content.fields.get("blocks")?.clone()).ok()?;
    let valid = blocks.iter().all(|block| known(&block.kind));
    (valid && !blocks.is_empty() && text(&blocks) == content.body).then_some(blocks)
}

fn inline(text: &str) -> Html {
    Html::from_already_escaped(crate::inline::render(text))
}

impl Block {
    fn heading(&self) -> bool {
        matches!(self.kind.as_str(), "h1" | "h2" | "h3" | "h4" | "h5" | "h6")
    }

    fn id(&self, index: usize) -> Option<String> {
        if !self.anchor.is_empty()
            && self
                .anchor
                .chars()
                .all(|c| c.is_alphanumeric() || "-_".contains(c))
        {
            return Some(self.anchor.clone());
        }
        self.heading().then(|| format!("heading-{}", index + 1))
    }

    fn image(&self, src: &str) -> Html {
        let media = &self.media;
        html! {
            img loading="lazy" src=(src) alt=(self.alt) width=[media.width]
                data-ratio=[(!media.ratio.is_empty()).then_some(&media.ratio)]
                data-position=[(!media.position.is_empty()).then_some(&media.position)];
        }
    }

    fn render(&self, index: usize, widgets: &widgets::Widgets<'_>) -> Html {
        let media = &self.media;
        let dest = safe_link(&self.url).then_some(self.url.as_str());
        let value = inline(&self.text);
        let class = match self.align.as_str() {
            "center" => "align-center",
            "right" => "align-right",
            "left" => "align-left",
            "wide" => "align-wide",
            "full" => "align-full",
            _ => "",
        };
        let style = match self.style.as_str() {
            "accent" | "muted" | "boxed" | "large" | "small" | "outline" | "round" => {
                self.style.as_str()
            }
            _ => "",
        };
        let design = design::selected(&self.design.join(" ")).join(" ");
        html! {
            div class=(format!("{class} {style}").trim()) id=[self.id(index)] dir="auto"
                data-design=[(!design.is_empty()).then_some(design)] {
                @match self.kind.as_str(){
                    "paragraph"=>p{ (value) },
                    "h1"=>h1{ (value) },
                    "h2"=>h2{ (value) },
                    "h3"=>h3{ (value) },
                    "h4"=>h4{ (value) },
                    "h5"=>h5{ (value) },
                    "h6"=>h6{ (value) },
                    "pre"=>pre{(self.text)},
                    "address"=>address{(value)},
                    "notice"|"callout"=>aside class=(self.kind){strong{(self.label)} p{(value)}},
                    "page-break"=>hr.page-break;,
                    "more"=>a.more href=(dest.unwrap_or("#")){(if self.text.is_empty(){"Read more"}else{&self.text})},
                    "group"=>section{h3{(self.label)} (value)},
                    "stack"|"row"|"buttons"|"social"|"grid"=>div class=(self.kind){
                        @for line in self.text.lines(){div{(inline(line))}}
                    },
                    "navigation"=>nav.row{
                        @for line in self.text.lines(){ (inline(line)) }
                    },
                    "accordion"=>div.accordion {
                        @for line in self.text.lines() {
                            @if let Some((title,body))=line.split_once('|') {
                                details name=(format!("accordion-{index}")) { summary{(title)} (inline(body)) }
                            }
                        }
                    },
                    "tabs"=>div.tabs {
                        @for (i,line) in self.text.lines().filter_map(|s|s.split_once('|')).enumerate() {
                            @let id=format!("tab-{index}-{i}");
                            input id=(id) name=(format!("tabs-{index}")) type="radio" checked[i==0];
                            label for=(id) { (line.0) }
                            section { (inline(line.1)) }
                        }
                    },
                    "playlist"=>ol.playlist {
                        @let titles = self.text.split('\n').chain(std::iter::repeat(""));
                        @for (src,title) in self.url.split_whitespace().zip(titles) {
                            @if safe_link(src) {
                                li {
                                    span { (inline(title)) }
                                    audio controls preload="none" src=(src) {}
                                }
                            }
                        }
                    },
                    "footnotes"=>ol.footnotes{@for line in self.text.lines(){li{(inline(line))}}},
                    "checklist"=>ul.checklist{
                        @for line in self.text.lines(){
                            li{input type="checkbox" checked[line.starts_with("[x]")] disabled;
                              (inline(line.trim_start_matches("[x]").trim_start_matches("[ ]")))}
                        }
                    },
                    "definition"=>dl{
                        @for line in self.text.lines(){
                            @if let Some((term,meaning))=line.split_once('|'){dt{(inline(term))}dd{(inline(meaning))}}
                        }
                    },
                    "progress"=>progress value=(self.text.trim().parse::<u8>().unwrap_or(0).min(100)) max="100" {(self.text)},
                    "rating"=>meter value=(self.text.trim().parse::<u8>().unwrap_or(0).min(5)) min="0" max="5" {(self.text)},
                    "media-text"=>div.media-text{
                        @if let Some(src)=dest{(self.image(src))}
                        div{(value)}
                    },
                    "rule"=>hr;,
                    "spacer"=>div.spacer {},
                    "verse"=>pre{ (self.text) },
                    "quote"|"pullquote"=>blockquote class=(self.kind) { (value) @if !self.label.is_empty(){cite{(self.label)}} },
                    "list"=>ul{ @for line in self.text.lines(){ li{ (inline(line)) } } },
                    "ordered"=>ol{ @for line in self.text.lines(){ li{ (inline(line)) } } },
                    "columns"=>div.columns{ @for cell in self.text.split('|'){ div{ (inline(cell.trim())) } } },
                    "code"=>pre{code{ (self.text) }},
                    "table"=>table{
                        @for (i,line) in self.text.lines().enumerate(){
                            tr{
                                @for cell in line.split('|'){
                                    @if i==0 {th{ (inline(cell.trim())) }}
                                    @else {td{ (inline(cell.trim())) }}
                                }
                            }
                        }
                    },
                    "image"|"cover"=>@if let Some(src)=dest{
                        figure class=(self.kind) {
                            @if safe_link(&self.label){a href=(self.label){(self.image(src))}}
                            @else{(self.image(src))}
                            figcaption{ (value) }
                        }
                    },
                    "gallery"=>div.gallery{
                        @let captions = self.text.split('\n').chain(std::iter::repeat(""));
                        @for (src,caption) in self.url.split_whitespace().zip(captions) {
                            @if safe_link(src) {
                                figure {
                                    (self.image(src))
                                    @if !caption.is_empty() { figcaption{(inline(caption))} }
                                }
                            }
                        }
                    },
                    "video"=>@if let Some(src)=dest {
                        figure{
                            video controls playsinline preload="metadata" src=(src)
                                width=[media.width] poster=[safe_link(&media.poster).then_some(&media.poster)]
                                data-ratio=[(!media.ratio.is_empty()).then_some(&media.ratio)]
                                data-position=[(!media.position.is_empty()).then_some(&media.position)]
                                loop[media.repeat] muted[media.muted || media.autoplay] autoplay[media.autoplay] {}
                            figcaption{(value)}
                        }
                    },
                    "audio"=>@if let Some(src)=dest {
                        audio controls preload="metadata" src=(src) loop[media.repeat] muted[media.muted] {}
                        (value)
                    },
                    "embed"=>@if let Some(url)=dest{
                        @if let Some(player)=embed(url){
                            iframe loading="lazy" title=(self.text) src=(player) allowfullscreen
                                referrerpolicy="no-referrer" sandbox="allow-scripts allow-same-origin allow-presentation" {}
                        }@else{a href=(url){(if self.text.is_empty(){url}else{&self.text})}}
                    },
                    "file"|"button"=>@if let Some(url)=dest{
                        a class=(self.kind) href=(url) download[self.kind=="file"]{
                            (if self.text.is_empty(){url}else{&self.text})
                        }
                    },
                    "faq"|"details"=>details{summary{ (self.label) } p{ (value) }},
                    "howto"=>section{ h3{ (self.label) } p{ (value) }},
                    _=>@if let Some(widget) = widgets.render(self) { (widget) } @else { p{ (value) } }
                }
            }
        }
    }
}

fn embed(raw: &str) -> Option<String> {
    let url = url::Url::parse(raw).ok()?;
    let domain = url.host_str()?;
    let video = match domain {
        "www.youtube.com" | "youtube.com" => {
            url.query_pairs().find(|(k, _)| k == "v")?.1.into_owned()
        }
        "youtu.be" | "vimeo.com" => url.path().strip_prefix('/')?.to_owned(),
        _ => return None,
    };
    if video.is_empty()
        || !video
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
    {
        return None;
    }
    let base = if domain == "vimeo.com" {
        "https://player.vimeo.com/video/"
    } else {
        "https://www.youtube-nocookie.com/embed/"
    };
    Some(format!("{base}{video}"))
}

pub async fn render(
    db: &crate::application::Cms,
    content: &Content,
    updated: i64,
    settings: Option<&serde_json::Value>,
) -> Result<Html, crate::application::Error> {
    let Some(blocks) = blocks(content) else {
        // A body supplied through the API is plain text until a writer saves blocks.
        return Ok(html! {
            @for paragraph in content.body.split("\n\n") {
                p dir="auto" {
                    @for (i,line) in paragraph.split('\n').enumerate() {
                        @if i != 0 { br; }
                        (line)
                    }
                }
            }
        });
    };
    let saved;
    let site = if let Some(site) = settings {
        site
    } else {
        saved = db.setting("seo").await?.unwrap_or_default();
        &saved
    };
    let widgets = widgets::Widgets {
        blocks: &blocks,
        content,
        updated,
        site,
        posts: widgets::list(db, &blocks, "latest-posts", "posts").await?,
        pages: widgets::list(db, &blocks, "page-list", "pages").await?,
    };
    let mut offset = 0;
    let sections = blocks.chunk_by(|a, b| a.group == b.group).map(|items| {
        let content = html! {
            @for (i, block) in items.iter().enumerate() {
                (block.render(offset + i, &widgets))
            }
        };
        offset += items.len();
        match items[0].group {
            Some(group) => html! {div class=(group.layout.name()) {(content)}},
            None => content,
        }
    });
    Ok(html! { div.rustle-blocks { @for section in sections { (section) } } })
}

#[test]
fn reference_lists_each_native_block() {
    let spec: serde_json::Value =
        serde_json::from_str(include_str!("../site/api/openapi.json")).unwrap();
    let types = GROUPS
        .iter()
        .flat_map(|(_, group)| group.iter().map(|(id, _)| id))
        .collect::<Vec<_>>();
    assert_eq!(
        spec["components"]["schemas"]["Block"]["properties"]["type"]["enum"],
        serde_json::json!(types)
    );
    let presets = design::OPTIONS
        .iter()
        .flat_map(|(_, options)| options.iter().map(|(id, _)| id))
        .collect::<Vec<_>>();
    let design = &spec["components"]["schemas"]["Block"]["properties"]["design"];
    assert_eq!(design["items"]["enum"], serde_json::json!(presets));
    assert_eq!(design["maxItems"], design::OPTIONS.len());
    let css = include_str!("../assets/blocks.css");
    for id in presets {
        assert!(css.contains(&format!("data-design~=\"{id}\"")), "{id}");
    }
}

#[test]
fn restricts_embedded_markup_and_link_protocols() {
    for raw in [
        "javascript:alert(1)",
        "//elsewhere.test",
        "/\\evil",
        "data:text/html,test",
        "https://a:b@host",
    ] {
        assert!(!safe_link(raw));
    }
    let html =
        inline("**bold** and *italic* [test](javascript:bad) <script>x()</script>").into_string();
    assert!(html.contains("<strong>bold</strong>") && html.contains("<em>italic</em>"));
    assert!(!html.contains("<script>") && !html.contains("javascript:"));
}
