//! Keeps records in the browser's local storage.

use super::js;
use crate::store::{Kv, Memory};
use std::rc::Rc;
use web_sys::Storage;

struct Local(Storage);

impl Kv for Local {
    fn get(&self, key: &str) -> Option<String> {
        self.0.get_item(key).ok().flatten()
    }
    fn set(&self, key: &str, value: &str) -> bool {
        self.0.set_item(key, value).is_ok()
    }
    fn remove(&self, key: &str) {
        let _ = self.0.remove_item(key);
    }
    fn keys(&self) -> Vec<String> {
        let n = self.0.length().unwrap_or(0);
        (0..n).filter_map(|i| self.0.key(i).ok().flatten()).filter(|k| k.starts_with("tsumugu:")).collect()
    }
}

/// Local storage, or memory where the browser refuses it, as in some private windows
/// and embedded frames.
pub fn open() -> Rc<dyn Kv> {
    thread_local!(static KV: Rc<dyn Kv> = {
        let local = js::win().local_storage().ok().flatten().filter(|s| {
            let k = "tsumugu:test";
            s.set_item(k, "1").is_ok() && s.remove_item(k).is_ok()
        });
        match local {
            Some(s) => Rc::new(Local(s)),
            None => Rc::new(Memory::default()),
        }
    });
    KV.with(Rc::clone)
}
