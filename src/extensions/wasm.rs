use crate::{application::StorageResult, domain::Content};
use rustle_core::hooks::{Event, Plugin};
use serde::Deserialize;
use serde_json::{Map, Value};
use wasmi::{Config, Engine, Instance, Linker, Module, Store, StoreLimits, StoreLimitsBuilder};

pub struct Guest(Module);

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Output {
    reject: bool,
    title: Option<String>,
    body: Option<String>,
    fields: Map<String, Value>,
    log: Option<String>,
}

impl Guest {
    pub fn load(bytes: &[u8]) -> StorageResult<Self> {
        if bytes.len() > 2 * 1024 * 1024 {
            return Err("module exceeds 2 MiB".into());
        }
        let mut config = Config::default();
        config.consume_fuel(true);
        let module = Module::new(&Engine::new(&config), bytes)?;
        if module.imports().next().is_some() {
            return Err("guest imports are disabled".into());
        }
        let guest = Self(module);
        let (store, instance) = guest.instance()?;
        instance
            .get_memory(&store, "memory")
            .ok_or("missing memory")?;
        instance.get_typed_func::<u32, u32>(&store, "allocate")?;
        instance.get_typed_func::<(), u64>(&store, "handle")?;
        Ok(guest)
    }
    fn instance(&self) -> StorageResult<(Store<StoreLimits>, Instance)> {
        let limits = StoreLimitsBuilder::new()
            .memory_size(16 * 1024 * 1024)
            .memories(1)
            .tables(1)
            .table_elements(4096)
            .instances(1)
            .build();
        let engine = self.0.engine();
        let mut store = Store::new(engine, limits);
        store.limiter(|limits| limits);
        store.set_fuel(8_000_000)?;
        let instance = Linker::new(engine).instantiate_and_start(&mut store, &self.0)?;
        Ok((store, instance))
    }
    fn call(&self, event: Event<'_>) -> StorageResult<Output> {
        let bytes = serde_json::to_vec(&event)?;
        let (mut store, instance) = self.instance()?;
        let memory = instance
            .get_memory(&store, "memory")
            .ok_or("missing memory")?;
        let ptr = instance
            .get_typed_func::<u32, u32>(&store, "allocate")?
            .call(&mut store, bytes.len().try_into()?)?;
        memory.write(&mut store, ptr as usize, &bytes)?;
        let result = instance
            .get_typed_func::<(), u64>(&store, "handle")?
            .call(&mut store, ())?;
        let len = result as u32 as usize;
        if len > 256 * 1024 {
            return Err("plugin response exceeds 256 KiB".into());
        }
        let mut data = vec![0; len];
        memory.read(&store, (result >> 32) as usize, &mut data)?;
        let output: Output = serde_json::from_slice(&data)?;
        if let Some(msg) = &output.log {
            eprintln!(
                "plugin {}: {:?}",
                event.hook,
                msg.chars().take(512).collect::<String>()
            );
        }
        Ok(output)
    }
}
impl Plugin for Guest {
    fn observe(&self, event: Event<'_>) {
        if self.call(event).is_err() {
            eprintln!("plugin observer failed on {}", event.hook);
        }
    }
    fn filter(&self, event: Event<'_>, content: Option<&mut Content>) -> Result<(), &'static str> {
        let out = self
            .call(Event {
                content: content.as_deref(),
                ..event
            })
            .map_err(|_| "plugin failed")?;
        if out.reject {
            return Err("rejected by a plugin");
        }
        if let Some(content) = content {
            if let Some(title) = out.title {
                content.title = title;
            }
            if let Some(body) = out.body {
                content.body = body;
            }
            content.fields.extend(out.fields);
        }
        Ok(())
    }
}
