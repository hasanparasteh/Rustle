use super::*;
use maud::{Html, html};

pub fn script_json(data: &Value) -> String {
    data.to_string()
        .replace('<', "\\u003c")
        .replace('>', "\\u003e")
        .replace('&', "\\u0026")
}

pub fn head(site: &Value, base: &str, entry: &Entry, meta: &Metadata) -> Html {
    let seo = entry.content.fields.get("seo").unwrap_or(&Value::Null);
    let mut robots = vec![
        if hidden(site, entry) {
            "noindex"
        } else {
            "index"
        },
        if seo["nofollow"] == true {
            "nofollow"
        } else {
            "follow"
        },
    ];
    for key in ["noarchive", "nosnippet", "noimageindex", "notranslate"] {
        if seo[key] == true {
            robots.push(key)
        }
    }
    robots.push(match value(seo, "maxImagePreview") {
        "none" => "max-image-preview:none",
        "standard" => "max-image-preview:standard",
        _ => "max-image-preview:large",
    });
    let x_image = absolute(base, value(seo, "xImage"));
    let x_image = first(&[&x_image, &meta.image]);
    let single = entry.kind == "posts" && !entry.slug.is_empty();
    let alt = entry
        .content
        .fields
        .get("alt")
        .and_then(Value::as_str)
        .unwrap_or_default();
    html! {
        title{(meta.title)}
        meta name="description" content=(meta.description);
        meta name="robots" content=(robots.join(", "));
        meta name="author" content=(meta.author);
        link rel="canonical" href=(meta.canonical);
        link rel="stylesheet" href="/_rustle/blocks.css";
        @if site["rss"] != false {
            link rel="alternate" type="application/rss+xml" href="/rss.xml" title=(site_name(site));
        }
        @if site["sitemap"] != false && site["noindex"] != true {
            link rel="sitemap" type="application/xml" href="/sitemap.xml";
        }
        @for (key,label) in [
            ("google","google-site-verification"),("bing","msvalidate.01"),
            ("baidu","baidu-site-verification"),("yandex","yandex-verification"),
            ("pinterest","p:domain_verify"),("ahrefs","ahrefs-site-verification")
        ]{
            @if !value(site,key).is_empty(){meta name=(label) content=(value(site,key));}
        }
        @if site["openGraph"]!=false{
            meta property="og:url" content=(meta.canonical);
            meta property="og:type" content=(if single{"article"}else{"website"});
            meta property="og:site_name" content=(site_name(site));
            meta property="og:locale" content=(first(&[value(site,"locale"),"en_US"]));
            meta property="og:title" content=(meta.social_title);
            meta property="og:description" content=(meta.social_description);
            @if !meta.image.is_empty(){
                meta property="og:image" content=(meta.image);
                @if !alt.is_empty(){meta property="og:image:alt" content=(alt);}
            }
            @if single{
                meta property="article:modified_time" content=(iso_date(entry.updated));
                @if !value(seo,"published").is_empty(){meta property="article:published_time" content=(value(seo,"published"));}
            }
        }
        @if site["xCards"]!=false{
            meta name="twitter:card" content=(if x_image.is_empty(){"summary"}else{"summary_large_image"});
            meta name="twitter:title" content=(first(&[value(seo,"xTitle"),&meta.social_title]));
            meta name="twitter:description" content=(first(&[value(seo,"xDescription"),&meta.social_description]));
            @if !x_image.is_empty(){meta name="twitter:image" content=(x_image);}
            @if !value(site,"twitter").is_empty(){meta name="twitter:site" content=(value(site,"twitter"));}
            @if single&&site["slack"]!=false{
                meta name="twitter:label1" content="Written by";
                meta name="twitter:data1" content=(meta.author);
                meta name="twitter:label2" content="Reading time";
                meta name="twitter:data2" content=(format!("{} min",entry.content.body.split_whitespace().count().div_ceil(225).max(1)));
            }
        }
        @if site["schema"]!=false{
            script type="application/ld+json"{ (Html::from_already_escaped(script_json(&meta.graph(site,base,entry)))) }
        }
    }
}

#[test]
fn prevents_script_termination() {
    let text = script_json(&json!({"description":"</script><script>1</script>"}));
    assert!(!text.contains('<'));
    assert_eq!(
        serde_json::from_str::<Value>(&text).unwrap()["description"],
        "</script><script>1</script>"
    );
}
