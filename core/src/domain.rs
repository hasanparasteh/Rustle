use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Content {
    pub title: String,
    pub body: String,
    #[serde(default)]
    pub published: bool,
    #[serde(default)]
    pub fields: serde_json::Map<String, serde_json::Value>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Entry {
    pub kind: String,
    pub slug: String,
    pub updated: i64,
    #[serde(flatten)]
    pub content: Content,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Summary {
    pub slug: String,
    pub title: String,
    pub updated: i64,
    pub published: bool,
}

#[derive(Debug, PartialEq)]
pub enum RuleError {
    Missing,
    InvalidSlug,
    Rejected(&'static str),
}

impl Content {
    pub fn validate(&self) -> Result<(), RuleError> {
        if self.title.trim().is_empty() || self.title.len() > 512 {
            return Err(RuleError::Rejected("title required, maximum 512 bytes"));
        }
        Ok(())
    }
}

pub fn validate_kind(kind: &str) -> Result<(), RuleError> {
    if !matches!(kind, "posts" | "pages") {
        return Err(RuleError::Missing);
    }
    Ok(())
}

pub fn validate(kind: &str, slug: &str) -> Result<(), RuleError> {
    validate_kind(kind)?;
    if slug.len() > 128
        || slug.split('-').any(|s| {
            s.is_empty()
                || !s
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        })
    {
        return Err(RuleError::InvalidSlug);
    }
    Ok(())
}

#[test]
fn routes_use_portable_keys() {
    assert!(validate("posts", "rust-2026").is_ok());
    assert!(validate("pages", &"x".repeat(128)).is_ok());
    assert!(validate("admin", "posts").is_err());
    for slug in ["", "-a", "a-", "a--b", "A", "a/b", "a.b", &"x".repeat(129)] {
        assert!(validate("posts", slug).is_err());
    }
}
