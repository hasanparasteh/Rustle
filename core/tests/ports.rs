use rustle_core::{
    application::{Cms, Error, StorageResult, Store},
    domain::{Content, Entry, RuleError, Summary},
    hooks::{Event, Hooks, Plugin, Registry},
};
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct Memory(Mutex<Option<Entry>>);

#[async_trait::async_trait]
impl Store for Memory {
    async fn save(&self, entry: &Entry) -> StorageResult<()> {
        *self.0.lock().unwrap() = Some(entry.clone());
        Ok(())
    }
    async fn get(&self, kind: &str, slug: &str) -> StorageResult<Option<Entry>> {
        Ok(self
            .0
            .lock()
            .unwrap()
            .clone()
            .filter(|e| e.kind == kind && e.slug == slug))
    }
    async fn delete(&self, _: &str, _: &str) -> StorageResult<bool> {
        Ok(self.0.lock().unwrap().take().is_some())
    }
    async fn list(&self, _: &str, _: bool, _: u32) -> StorageResult<Vec<Summary>> {
        Err("offline".into())
    }
}

#[derive(Default)]
struct Audit(Mutex<Vec<&'static str>>);

impl Plugin for Audit {
    fn observe(&self, event: Event<'_>) {
        if event.kind == "settings" || event.hook.starts_with("store.") {
            assert!(event.content.is_none());
        }
        self.0.lock().unwrap().push(event.hook);
    }
    fn filter(&self, event: Event<'_>, content: Option<&mut Content>) -> Result<(), &'static str> {
        self.observe(event);
        match event.hook {
            "content.before_delete" => return Err("protected"),
            "content.before_save" => content.unwrap().title.push('!'),
            "content.after_read" => content.unwrap().title.push('?'),
            _ => {}
        }
        Ok(())
    }
}
fn draft() -> Content {
    Content {
        title: "Draft".into(),
        body: "".into(),
        published: false,
        fields: Default::default(),
    }
}
#[tokio::test]
async fn filters_run_in_order_respect_privacy_and_can_be_replaced() {
    let audit = Arc::new(Audit::default());
    let cms = Cms::new(Arc::new(Memory::default()), Hooks::default(), || 123);
    let mut registry = Registry::default();
    let mut names = vec![
        "content.before_save",
        "content.before_draft",
        "store.before",
        "store.after",
        "content.after_draft",
        "content.after_save",
    ];
    let order = names.clone();
    names.extend([
        "content.before_delete",
        "content.after_read",
        "settings.after_save",
        "store.error",
    ]);
    registry.register(
        &names.into_iter().map(str::to_string).collect::<Vec<_>>(),
        audit.clone(),
    );
    cms.hooks.replace(registry);
    let saved = cms.save("posts".into(), "a".into(), draft()).await.unwrap();
    assert_eq!(saved.updated, 123);
    assert_eq!(*audit.0.lock().unwrap(), order);
    assert!(matches!(
        cms.read("posts", "a", false).await,
        Err(Error::Rule(RuleError::Missing))
    ));
    assert!(!audit.0.lock().unwrap().contains(&"content.after_read"));
    assert_eq!(
        cms.read("posts", "a", true).await.unwrap().content.title,
        "Draft!?"
    );
    assert!(matches!(
        cms.remove("posts", "a").await,
        Err(Error::Rule(RuleError::Rejected("protected")))
    ));
    assert!(matches!(
        cms.list("posts", false, 0).await,
        Err(Error::Storage(_))
    ));
    assert!(audit.0.lock().unwrap().contains(&"store.error"));
    cms.hooks.replace(Registry::default());
    assert_eq!(
        cms.read("posts", "a", true).await.unwrap().content.title,
        "Draft!"
    );
    cms.remove("posts", "a").await.unwrap();
}
#[tokio::test]
async fn settings_do_not_reach_content_filters() {
    let mut registry = Registry::default();
    let audit = Arc::new(Audit::default());
    registry.register(
        &["settings.after_save".into(), "content.before_save".into()],
        audit.clone(),
    );
    let cms = Cms::new(Arc::new(Memory::default()), Hooks::default(), || 0);
    cms.hooks.replace(registry);
    cms.save_setting("private", &"secret").await.unwrap();
    assert_eq!(
        cms.setting::<String>("private").await.unwrap().as_deref(),
        Some("secret")
    );
    assert!(cms.read("settings", "private", true).await.is_err());
    assert_eq!(*audit.0.lock().unwrap(), ["settings.after_save"]);
}
