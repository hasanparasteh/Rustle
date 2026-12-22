use rustle_plugin::{Value, json, register};

register!(reading_time);

pub fn reading_time(event: &Value) -> Value {
    if event["kind"] != "posts" {
        return json!({});
    }
    let body = event["content"]["body"].as_str().unwrap_or_default();
    let minutes = body.split_whitespace().count().div_ceil(225).max(1);
    json!({ "fields": { "reading_minutes": minutes } })
}

#[test]
fn rounds_up_and_skips_pages() {
    assert_eq!(reading_time(&json!({"kind":"pages"})), json!({}));
    let event = json!({"kind":"posts","content":{"body":"word ".repeat(226)}});
    assert_eq!(reading_time(&event)["fields"]["reading_minutes"], 2);
}
