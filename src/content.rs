//! The editor and the public site share one renderer. The JSON API itself
//! treats blocks as ordinary custom fields.
use crate::domain::Content;
use crate::inline::safe_link;
use maud::{Html, html};
use serde::{Deserialize, Serialize};

pub const TYPES: &[(&str, &str)] = &[
    ("paragraph", "Paragraph"),
    ("h2", "Heading 2"),
    ("h3", "Heading 3"),
    ("h4", "Heading 4"),
    ("quote", "Quote"),
    ("list", "Bulleted list"),
    ("ordered", "Numbered list"),
    ("image", "Image"),
    ("video", "Video"),
    ("audio", "Audio"),
    ("file", "File"),
    ("gallery", "Gallery"),
    ("cover", "Cover"),
    ("code", "Code"),
    ("rule", "Separator"),
    ("button", "Button"),
    ("table", "Table"),
    ("spacer", "Spacer"),
    ("details", "Details"),
    ("faq", "Question"),
    ("howto", "How-to step"),
    ("verse", "Verse"),
    ("columns", "Columns"),
    ("pullquote", "Pullquote"),
    ("embed", "Embed link"),
    ("h5", "Heading 5"),
    ("h6", "Heading 6"),
    ("pre", "Preformatted"),
    ("checklist", "Checklist"),
    ("notice", "Notice"),
    ("media-text", "Media & text"),
    ("row", "Row"),
    ("stack", "Stack"),
    ("group", "Group"),
    ("buttons", "Buttons"),
    ("social", "Social links"),
    ("toc", "Table of contents"),
    ("footnotes", "Footnotes"),
    ("page-break", "Page break"),
    ("more", "Read more"),
    ("address", "Address"),
    ("definition", "Definition list"),
    ("callout", "Callout"),
    ("rating", "Rating"),
    ("progress", "Progress"),
];

#[derive(Default, Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Block {
    #[serde(rename = "type")]
    pub kind: String,
    pub text: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub label: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub url: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub alt: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub align: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub style: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub anchor: String,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub locked: bool,
}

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
    let valid = blocks
        .iter()
        .all(|block| TYPES.iter().any(|(id, _)| block.kind == *id));
    (valid && !blocks.is_empty() && text(&blocks) == content.body).then_some(blocks)
}

fn inline(text: &str) -> Html {
    Html::from_already_escaped(crate::inline::render(text))
}

impl Block {
    fn heading(&self) -> bool {
        matches!(self.kind.as_str(), "h2" | "h3" | "h4" | "h5" | "h6")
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

    fn render(&self, index: usize) -> Html {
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
        html! {
            div class=(format!("{class} {style}").trim()) id=[self.id(index)] dir="auto" {
                @match self.kind.as_str(){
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
                    "stack"|"row"|"buttons"|"social"=>div class=(self.kind){
                        @for line in self.text.lines(){div{(inline(line))}}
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
                        @if let Some(src)=dest{img loading="lazy" src=(src) alt=(self.alt);}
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
                            @if safe_link(&self.label){a href=(self.label){img loading="lazy" src=(src) alt=(self.alt);}}
                            @else{img loading="lazy" src=(src) alt=(self.alt);}
                            figcaption{ (value) }
                        }
                    },
                    "gallery"=>div.gallery{
                        @for src in self.url.split_whitespace().filter(|s|safe_link(s)){
                            img loading="lazy" src=(src) alt=(self.alt);
                        }
                    },
                    "video"=>@if let Some(src)=dest {
                        figure{video controls playsinline preload="metadata" src=(src){} figcaption{(value)}}
                    },
                    "audio"=>@if let Some(src)=dest {audio controls preload="metadata" src=(src){} (value)},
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
                    _=>p{ (value) }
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

pub fn render(content: &Content) -> Html {
    match blocks(content) {
        Some(blocks) => html! { div.rustle-blocks{
            @for (i,block) in blocks.iter().enumerate(){
                @if block.kind=="toc"{
                    nav.toc{ol{
                        @for (id,heading) in blocks.iter().enumerate().filter(|(_,b)|b.heading()){
                            li{a href=(format!("#{}",heading.id(id).unwrap_or_default())){(heading.text)}}
                        }
                    }}
                }@else{(block.render(i))}
            }
        }},
        None => html! {(content.body)},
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
