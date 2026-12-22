use rustle_core::{
    domain::Content,
    hooks::{Event, Plugin},
};

pub struct WordCount;

impl Plugin for WordCount {
    fn filter(&self, event: Event<'_>, content: Option<&mut Content>) -> Result<(), &'static str> {
        if let Some(post) = content.filter(|_| event.kind == "posts") {
            post.fields
                .insert("words".into(), post.body.split_whitespace().count().into());
        }
        Ok(())
    }
}
