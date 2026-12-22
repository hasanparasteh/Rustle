use crate::Content;

type Hook = fn(&str, &str, &mut Content) -> Result<(), &'static str>;

pub const BEFORE_SAVE: &[Hook] = &[word_count];

fn word_count(kind: &str, _: &str, content: &mut Content) -> Result<(), &'static str> {
    if kind == "posts" {
        content.fields.insert(
            "words".into(),
            content.body.split_whitespace().count().into(),
        );
    }
    Ok(())
}

#[cfg(feature = "admin")]
pub mod admin;
