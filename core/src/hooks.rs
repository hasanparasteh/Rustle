//! The extension port is synchronous. Registrations are immutable snapshots.
//! An operation can finish on the old snapshot while a new one is installed.
use crate::domain::{Content, RuleError};
use serde::Serialize;
use std::{
    collections::BTreeMap,
    sync::{Arc, RwLock},
};

#[derive(Clone, Copy, Serialize)]
pub struct Event<'a> {
    pub hook: &'static str,
    pub kind: &'a str,
    pub slug: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content: Option<&'a Content>,
}

/// Filters can change content and reject a pending operation. An observer
/// receives only an immutable event, so it cannot undo a successful write.
pub trait Plugin: Send + Sync {
    fn observe(&self, _event: Event<'_>) {}
    fn filter(
        &self,
        _event: Event<'_>,
        _content: Option<&mut Content>,
    ) -> Result<(), &'static str> {
        Ok(())
    }
}

type Listener = Arc<dyn Plugin>;
#[derive(Default)]
pub struct Registry(BTreeMap<String, Vec<Listener>>);

impl Registry {
    pub fn register(&mut self, names: &[String], listener: Listener) {
        for name in names {
            self.0
                .entry(name.clone())
                .or_default()
                .push(listener.clone());
        }
    }
}

#[derive(Clone, Default)]
pub struct Hooks(Arc<RwLock<Arc<Registry>>>);

impl Hooks {
    pub fn replace(&self, registry: Registry) {
        *self.0.write().expect("hook registry") = Arc::new(registry);
    }
    fn snapshot(&self) -> Arc<Registry> {
        self.0.read().expect("hook registry").clone()
    }
    pub fn notify(&self, hook: &'static str, kind: &str, slug: &str, content: Option<&Content>) {
        if let Some(listeners) = self.snapshot().0.get(hook) {
            let event = Event {
                hook,
                kind,
                slug,
                content,
            };
            for listener in listeners {
                listener.observe(event);
            }
        }
    }
    pub fn filter(
        &self,
        hook: &'static str,
        kind: &str,
        slug: &str,
        mut content: Option<&mut Content>,
    ) -> Result<(), RuleError> {
        if let Some(listeners) = self.snapshot().0.get(hook) {
            let event = Event {
                hook,
                kind,
                slug,
                content: None,
            };
            for listener in listeners {
                listener
                    .filter(event, content.as_deref_mut())
                    .map_err(RuleError::Rejected)?;
            }
        }
        Ok(())
    }
}
