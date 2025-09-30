use alloc::borrow::ToOwned;
use alloc::collections::BTreeMap;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use core::cell::RefCell;
use core::fmt;
use core::fmt::Write;
use core::sync::atomic::AtomicU64;
use core::write;
use hashbrown::HashMap;

use tracing::{
    Level, Subscriber,
    field::{Field, Visit},
};

pub struct MySubscriber {
    id_counter: AtomicU64,
    level: Level,
    store: Rc<RefCell<BTreeMap<u64, ObjVisitor>>>,
    context: Rc<RefCell<Vec<u64>>>,
}

/// Safety: As long as we are operating in a wasm32 environment
unsafe impl Send for MySubscriber {}
/// Safety: As long as we are operating in a wasm32 environment
unsafe impl Sync for MySubscriber {}

impl Subscriber for MySubscriber {
    fn enabled(&self, metadata: &tracing::Metadata<'_>) -> bool {
        if self.level >= *metadata.level() {
            return true;
        }
        false
    }

    fn new_span(&self, span: &tracing::span::Attributes<'_>) -> tracing::span::Id {
        let id = self
            .id_counter
            .fetch_add(1, core::sync::atomic::Ordering::SeqCst);

        //Record the span values and store for events, etc
        let mut visitor = ObjVisitor::new_name(span.metadata().name());
        span.values().record(&mut visitor);

        self.store.borrow_mut().insert(id, visitor);

        tracing::span::Id::from_u64(id)
    }

    fn record(&self, span: &tracing::span::Id, values: &tracing::span::Record<'_>) {
        let mut binding = self.store.borrow_mut();
        let visitor = binding.get_mut(&span.into_u64()).unwrap();
        values.record(visitor);
    }

    fn record_follows_from(&self, span: &tracing::span::Id, follows: &tracing::span::Id) {
        let mut binding = self.store.borrow_mut();
        let visitor = binding.get_mut(&span.into_u64()).unwrap();
        visitor.record_str_pair("follows", format!("{}", follows.into_u64()).as_str());
    }

    fn event(&self, event: &tracing::Event<'_>) {
        let mut e: String = format!("{} ", event.metadata().level());
        let mut visitor = ObjVisitor::new_name(event.metadata().name());
        event.record(&mut visitor);

        if event.is_contextual() {
            for id in self.context.borrow().iter() {
                if let Some(ancestor) = self.store.borrow().get(id) {
                    e.push_str(format!("{}:", ancestor).as_str());
                }
            }
        }
        e.push_str(format!(" {}", visitor).as_str());

        crate::host::log(e.as_str());
    }

    fn enter(&self, span: &tracing::span::Id) {
        self.context.borrow_mut().push(span.into_u64());
    }

    fn exit(&self, span: &tracing::span::Id) {
        if let Some(id) = self.context.borrow_mut().pop() {
            assert!(id == span.into_u64())
        }
    }

    fn clone_span(&self, id: &tracing::span::Id) -> tracing::span::Id {
        if let Some(v) = self.store.borrow_mut().get_mut(&id.into_u64()) {
            v.clones += 1;
        }
        tracing::span::Id::from_u64(id.into_u64())
    }

    fn drop_span(&self, id: tracing::span::Id) {
        let mut borrow = self.store.borrow_mut();
        if let Some(v) = borrow.get_mut(&id.into_u64()) {
            if v.clones == 0 {
                borrow.remove(&id.into_u64());
            } else {
                v.clones -= 1;
            }
        }
    }
}

impl MySubscriber {
    pub fn new() -> Self {
        Self {
            id_counter: AtomicU64::new(1),
            level: Level::TRACE,
            store: Rc::new(RefCell::new(BTreeMap::new())),
            context: Rc::new(RefCell::new(Vec::new())),
        }
    }
}

struct ObjVisitor {
    name: String,
    clones: u32,
    fields: HashMap<String, String>,
}

impl ObjVisitor {
    fn new() -> Self {
        Self {
            name: String::new(),
            clones: 0,
            fields: HashMap::new(),
        }
    }
    fn new_name(str: &str) -> Self {
        Self {
            name: String::from(str),
            clones: 0,
            fields: HashMap::new(),
        }
    }
    fn record_str_pair(&mut self, key: &str, value: &str) {
        self.fields.insert(key.to_owned(), value.to_owned());
    }
}

impl Visit for ObjVisitor {
    fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
        self.fields
            .insert(field.name().to_owned(), format!("{:?}", value));
    }
}

impl core::fmt::Display for ObjVisitor {
    fn fmt(&self, mut f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        if !self.name.is_empty() && self.fields.len() == 1 && self.fields.get("message").is_some(){
            return write!(&mut f, "{} {}", self.name, self.fields.get("message").unwrap());
        }
        if self.name.is_empty() {
            let _ = write!(&mut f, "{{");
        } else {
            let _ = write!(&mut f, "{}{{", self.name);
        }
        for (i, (k, v)) in self.fields.iter().enumerate() {
            if (i + 1) == self.fields.len() {
                let _ = write!(&mut f, "{} = \"{}\"", k, v);
            } else {
                let _ = write!(&mut f, "{} = \"{}\", ", k, v);
            }
        }
        write!(&mut f, "}}")
    }
}

impl core::default::Default for ObjVisitor {
    fn default() -> Self {
        ObjVisitor::new()
    }
}
