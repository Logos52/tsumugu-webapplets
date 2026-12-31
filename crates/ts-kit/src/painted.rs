use std::cell::RefCell;
use ts_core::prelude::*;

#[derive(Debug, Default)]
pub struct Gallery {
    ready: RefCell<BTreeMap<String, Rc<str>>>,
}

#[derive(Clone, Debug)]
pub struct Arrived {
    id: String,
    text: Result<String, Fault>,
}

impl Gallery {
    pub fn get(&self, id: &str) -> Option<Rc<str>> {
        self.ready.borrow().get(id).cloned()
    }

    pub fn has(&self, id: &str) -> bool {
        self.ready.borrow().contains_key(id)
    }

    pub fn gather<M: 'static>(&self, all: BTreeSet<String>, cx: &mut Cx<M>, wrap: impl Fn(Arrived) -> M + Clone + 'static) {
        for id in all.into_iter().filter(|id| !self.has(id)) {
            let wrap = wrap.clone();
            cx.fetch_pack(&format!("painted/{id}.json"), move |text| Some(wrap(Arrived { id: id.clone(), text })));
        }
    }

    pub fn take(&self, a: Arrived) -> Result<(), Fault> {
        let name = format!("painted/{}", a.id);
        let data: String = serde_json::from_str(&a.text?).map_err(|e| Fault::pack(&name, e))?;
        if !data.starts_with("data:image/") || data.contains(['"', '<', '>']) {
            return Err(Fault::pack(&name, "it is not a picture"));
        }
        self.ready.borrow_mut().insert(a.id, format!("<img src=\"{data}\" alt=\"\" draggable=\"false\">").into());
        Ok(())
    }
}
