//! Send a single public address only after an authorized editor requests it.
use super::{discover, *};

fn origin(site: &Value) -> Option<url::Url> {
    let base = seo::origin(site, &env::var("RUSTLE_SITE_URL").unwrap_or_default());
    let url = url::Url::parse(&base).ok()?;
    let domain = url.domain()?;
    (url.scheme() == "https" && domain.contains('.') && !domain.ends_with(".localhost"))
        .then_some(url)
}

pub(crate) fn enabled(site: &Value) -> bool {
    site["noindex"] != true && discover::indexnow_key().is_some() && origin(site).is_some()
}

fn payload(site: &Value, entry: &Entry, key: &str) -> Option<Value> {
    let base = origin(site)?;
    let path = format!("/{}/{}", entry.kind, entry.slug);
    if !entry.content.published
        || seo::hidden(site, entry)
        || discover::redirect(site, &path).is_some()
    {
        return None;
    }
    let url = base.join(&path).ok()?;
    let metadata = Metadata::new(site, base.as_str(), &path, entry);
    if metadata.canonical != url.as_str() {
        return None;
    }
    Some(json!({
        "host": base.domain()?,
        "key": key,
        "keyLocation": format!("{base}{key}.txt"),
        "urlList": [url.as_str()],
    }))
}

pub(crate) async fn send(db: &Cms, kind: &str, slug: &str) -> Api<()> {
    let key = discover::indexnow_key().ok_or(MISSING)?;
    let site = db
        .setting::<Value>("seo")
        .await
        .map_err(database_error)?
        .unwrap_or_default();
    let entry = db.read(kind, slug, false).await.map_err(api_error)?;
    let body = payload(&site, &entry, &key).ok_or((
        StatusCode::UNPROCESSABLE_ENTITY,
        "IndexNow requires an indexable, canonical HTTPS page.",
    ))?;
    let error = (StatusCode::BAD_GATEWAY, "IndexNow did not accept the URL.");
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(std::time::Duration::from_secs(8))
        .build()
        .map_err(|_| error)?;
    let response = client
        .post("https://api.indexnow.org/indexnow")
        .json(&body)
        .send()
        .await
        .map_err(|_| error)?;
    match response.status().as_u16() {
        200 | 202 => Ok(()),
        _ => Err(error),
    }
}

#[test]
fn submissions_exclude_unpublished_redirected_and_noncanonical_content() {
    let mut site = json!({"baseUrl":"https://journal.example"});
    let mut item = Entry {
        kind: "posts".into(),
        slug: "story".into(),
        updated: 0,
        content: Content {
            title: "Story".into(),
            body: "Never send me".into(),
            published: true,
            fields: Default::default(),
        },
    };
    let build = |site: &Value, item: &Entry| payload(site, item, "site-key");
    assert_eq!(
        build(&site, &item).unwrap(),
        json!({
            "host":"journal.example","key":"site-key","keyLocation":"https://journal.example/site-key.txt",
            "urlList":["https://journal.example/posts/story"]
        })
    );
    item.content.published = false;
    assert!(build(&site, &item).is_none());
    item.content.published = true;
    for metadata in [
        json!({"noindex":true}),
        json!({"canonical":"https://other.example/"}),
    ] {
        item.content.fields.insert("seo".into(), metadata);
        assert!(build(&site, &item).is_none());
    }
    item.content.fields.clear();
    site["redirects"] = json!([{"from":"/posts/*","to":"/pages/$1"}]);
    assert!(build(&site, &item).is_none());
}
