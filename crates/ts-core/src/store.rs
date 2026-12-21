//! What the learner has done, kept on the device.
//!
//! Every key starts with `tsumugu:{learnerId}:`. An applet's own state is under its slug.
//! Records that several applets use are under `shared-…`:
//!
//! - `shared-log-0001` and so on: every scored action of every applet, 100 in each key
//! - `shared-words`: status, mnemonic and reading choice for each word
//! - `shared-srs`: review dates
//! - `shared-cards`: cards the learner made
//! - `shared-prefs`: reading aid, theme, sound

use crate::types::{AppletResult, ErrorCode, Fault, Ruby, Theme};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Map, Value, json};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
pub use ts_sched::known::Status;

/// A place to keep text under a key: the browser's storage, or memory in tests.
pub trait Kv {
    fn get(&self, key: &str) -> Option<String>;
    /// False when the text could not be kept.
    fn set(&self, key: &str, value: &str) -> bool;
    fn remove(&self, key: &str);
    fn keys(&self) -> Vec<String>;
    /// False when nothing outlives the page, for example in a private window.
    fn lasting(&self) -> bool {
        true
    }
}

#[derive(Default)]
pub struct Memory(RefCell<BTreeMap<String, String>>);

impl Kv for Memory {
    fn get(&self, key: &str) -> Option<String> {
        self.0.borrow().get(key).cloned()
    }
    fn set(&self, key: &str, value: &str) -> bool {
        self.0.borrow_mut().insert(key.into(), value.into());
        true
    }
    fn remove(&self, key: &str) {
        self.0.borrow_mut().remove(key);
    }
    fn keys(&self) -> Vec<String> {
        self.0.borrow().keys().cloned().collect()
    }
    fn lasting(&self) -> bool {
        false
    }
}

/// What is known about one word besides the dictionary.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct WordNote {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<Status>,
    /// The learner's sound-alike keyword.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keyword: Option<String>,
    /// The learner's picture or story for the word.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mnemonic: Option<String>,
    /// Reading aid for this word only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ruby: Option<Ruby>,
}

/// A card the learner made from a photo or from a sentence they met.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct OwnCard {
    pub id: String,
    /// "photo" or "sentence".
    pub kind: String,
    pub w: String,
    #[serde(default)]
    pub zy: String,
    #[serde(default)]
    pub py: String,
    #[serde(default)]
    pub en: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sentence: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sentence_en: Option<String>,
    /// Title of the story or clip it came from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    /// Seconds into the audio.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio_at: Option<f64>,
    /// ISO time.
    pub made: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Prefs {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ruby: Option<Ruby>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme: Option<Theme>,
    #[serde(default = "yes")]
    pub sound: bool,
}

fn yes() -> bool {
    true
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs { ruby: None, theme: None, sound: true }
    }
}

const LOG: &str = "shared-log-";
const LOG_PART: usize = 100;
const LOG_PARTS: usize = 60;

struct Cached<T> {
    raw: Option<String>,
    val: Rc<T>,
    fresh: bool,
}

impl<T: Default> Default for Cached<T> {
    fn default() -> Self {
        Cached { raw: None, val: Rc::new(T::default()), fresh: false }
    }
}

/// The results read so far, and the text each part of them came from.
#[derive(Default)]
struct Log {
    rows: Rc<Vec<AppletResult>>,
    /// Key, text and number of results.
    parts: Vec<(String, String, usize)>,
    fresh: bool,
}

struct Inner {
    kv: Rc<dyn Kv>,
    learner: String,
    slug: &'static str,
    words: RefCell<Cached<BTreeMap<String, WordNote>>>,
    srs: RefCell<Cached<BTreeMap<String, ts_sched::fsrs::Card>>>,
    cards: RefCell<Cached<Vec<OwnCard>>>,
    log: RefCell<Log>,
}

/// The learner's records. Cloning gives another handle to the same records.
#[derive(Clone)]
pub struct Store(Rc<Inner>);

impl Store {
    pub fn new(kv: Rc<dyn Kv>, learner: &str, slug: &'static str) -> Store {
        Store(Rc::new(Inner {
            kv,
            learner: learner.into(),
            slug,
            words: RefCell::default(),
            srs: RefCell::default(),
            cards: RefCell::default(),
            log: RefCell::default(),
        }))
    }
    fn key(&self, name: &str) -> String {
        format!("tsumugu:{}:{name}", self.0.learner)
    }
    /// False when nothing outlives the page.
    pub fn lasting(&self) -> bool {
        self.0.kv.lasting()
    }
    /// Forgets what was read, because another applet or tab wrote to the records.
    pub fn refresh(&self) {
        self.0.words.borrow_mut().fresh = false;
        self.0.srs.borrow_mut().fresh = false;
        self.0.cards.borrow_mut().fresh = false;
        self.0.log.borrow_mut().fresh = false;
    }

    fn read<T: Default + DeserializeOwned>(&self, cell: &RefCell<Cached<T>>, name: &str) -> Rc<T> {
        let mut c = cell.borrow_mut();
        if !c.fresh {
            let raw = self.0.kv.get(&self.key(name));
            if raw != c.raw {
                c.val = Rc::new(raw.as_deref().and_then(|r| serde_json::from_str(r).ok()).unwrap_or_default());
                c.raw = raw;
            }
            c.fresh = true;
        }
        c.val.clone()
    }
    fn change<T: Default + Clone + Serialize + DeserializeOwned>(
        &self,
        cell: &RefCell<Cached<T>>,
        name: &str,
        f: impl FnOnce(&mut T),
    ) -> bool {
        // Read again first: another tab may have written since.
        cell.borrow_mut().fresh = false;
        let mut v = (*self.read(cell, name)).clone();
        f(&mut v);
        let Ok(raw) = serde_json::to_string(&v) else { return false };
        let kept = self.0.kv.set(&self.key(name), &raw);
        let mut c = cell.borrow_mut();
        c.raw = Some(raw);
        c.val = Rc::new(v);
        c.fresh = true;
        kept
    }

    /// This applet's own saved state.
    pub fn own(&self) -> Option<Value> {
        serde_json::from_str(&self.0.kv.get(&self.key(self.0.slug))?).ok()
    }
    pub fn set_own(&self, raw: &str) -> bool {
        self.0.kv.set(&self.key(self.0.slug), raw)
    }
    pub fn clear_own(&self) {
        self.0.kv.remove(&self.key(self.0.slug));
    }

    pub fn words(&self) -> Rc<BTreeMap<String, WordNote>> {
        self.read(&self.0.words, "shared-words")
    }
    pub fn word(&self, w: &str) -> WordNote {
        self.words().get(w).cloned().unwrap_or_default()
    }
    pub fn set_word(&self, w: &str, f: impl FnOnce(&mut WordNote)) {
        self.change(&self.0.words, "shared-words", |m| {
            let note = m.entry(w.to_string()).or_default();
            f(note);
            if *note == WordNote::default() {
                m.remove(w);
            }
        });
    }

    /// Review dates. Keys name the item and what is recalled, for example `"桌子|meaning"`
    /// or `"桌|write"`, so reading and writing are scheduled apart.
    pub fn reviews(&self) -> Rc<BTreeMap<String, ts_sched::fsrs::Card>> {
        self.read(&self.0.srs, "shared-srs")
    }
    pub fn set_review(&self, key: &str, card: ts_sched::fsrs::Card) {
        self.change(&self.0.srs, "shared-srs", |m| {
            m.insert(key.to_string(), card);
        });
    }

    pub fn cards(&self) -> Rc<Vec<OwnCard>> {
        self.read(&self.0.cards, "shared-cards")
    }
    /// Adds a card, or replaces the one with the same id.
    pub fn put_card(&self, card: OwnCard) {
        self.change(&self.0.cards, "shared-cards", |v| match v.iter_mut().find(|c| c.id == card.id) {
            Some(c) => *c = card,
            None => v.push(card),
        });
    }
    pub fn remove_card(&self, id: &str) {
        self.change(&self.0.cards, "shared-cards", |v| v.retain(|c| c.id != id));
    }

    pub fn prefs(&self) -> Prefs {
        self.0.kv.get(&self.key("shared-prefs")).and_then(|r| serde_json::from_str(&r).ok()).unwrap_or_default()
    }
    pub fn set_prefs(&self, p: Prefs) {
        if let Ok(raw) = serde_json::to_string(&p) {
            self.0.kv.set(&self.key("shared-prefs"), &raw);
        }
    }

    fn log_parts(&self) -> Vec<String> {
        let start = self.key(LOG);
        let mut k: Vec<String> = self.0.kv.keys().into_iter().filter(|k| k.starts_with(&start)).collect();
        k.sort();
        k
    }
    /// Every scored action of every applet, oldest first.
    pub fn log(&self) -> Rc<Vec<AppletResult>> {
        let log = &mut *self.0.log.borrow_mut();
        if log.fresh {
            return log.rows.clone();
        }
        let old = std::mem::take(&mut log.parts);
        let rows = Rc::make_mut(&mut log.rows);
        // `at` results still hold. After the first part that changed, all are read again.
        let (mut at, mut holds) = (0, true);
        for (i, key) in self.log_parts().into_iter().enumerate() {
            let text = self.0.kv.get(&key).unwrap_or_default();
            // A part only grows at its end.
            let (kept, from) = match old.get(i) {
                Some((k, t, n)) if holds && *k == key && text.starts_with(t.as_str()) => (*n, t.len()),
                _ => (0, 0),
            };
            if holds && from < text.len() {
                rows.truncate(at + kept);
                holds = false;
            }
            let start = at;
            if holds {
                at += kept;
            } else {
                rows.extend(text[from..].lines().filter_map(|l| serde_json::from_str::<AppletResult>(l).ok()));
                at = rows.len();
            }
            log.parts.push((key, text, at - start));
        }
        rows.truncate(at);
        log.fresh = true;
        log.rows.clone()
    }
    pub(crate) fn append(&self, r: &AppletResult) {
        let Ok(line) = serde_json::to_string(r) else { return };
        let parts = self.log_parts();
        let mut key = parts.last().cloned().unwrap_or_else(|| self.key(&format!("{LOG}0001")));
        let mut body = self.0.kv.get(&key).unwrap_or_default();
        if body.lines().count() >= LOG_PART {
            let n: usize = key.rsplit('-').next().and_then(|s| s.parse().ok()).unwrap_or(0);
            key = self.key(&format!("{LOG}{:04}", n + 1));
            body.clear();
            if parts.len() >= LOG_PARTS {
                self.0.kv.remove(&parts[0]);
            }
        }
        if !body.is_empty() {
            body.push('\n');
        }
        body.push_str(&line);
        self.0.kv.set(&key, &body);
        let log = &mut *self.0.log.borrow_mut();
        match log.parts.last_mut() {
            // The usual case: one more line in the part that is known already.
            Some((k, t, n))
                if log.fresh
                    && *k == key
                    && body.starts_with(t.as_str())
                    && body.len() == t.len() + usize::from(!t.is_empty()) + line.len() =>
            {
                *t = body;
                *n += 1;
                Rc::make_mut(&mut log.rows).push(r.clone());
            }
            _ => log.fresh = false,
        }
    }

    /// Everything of this learner as one JSON file.
    pub fn export(&self, now: f64) -> String {
        let start = self.key("");
        let mut data = Map::new();
        for k in self.0.kv.keys() {
            let Some(name) = k.strip_prefix(&start) else { continue };
            let raw = self.0.kv.get(&k).unwrap_or_default();
            let v = if name.starts_with(LOG) {
                Value::Array(raw.lines().filter_map(|l| serde_json::from_str(l).ok()).collect())
            } else {
                serde_json::from_str(&raw).unwrap_or(Value::String(raw))
            };
            data.insert(name.to_string(), v);
        }
        let file = json!({
            "format": "tsumugu-webapplets",
            "version": 1,
            "learnerId": self.0.learner,
            "savedAt": crate::time::iso(now),
            "data": data,
        });
        serde_json::to_string_pretty(&file).unwrap_or_default()
    }

    /// Replaces this learner's records with those in an exported file.
    /// The file is checked first, so a wrong file changes nothing.
    pub fn import(&self, text: &str) -> Result<usize, Fault> {
        let bad = |m: &str| Fault::new(ErrorCode::BadConfig, m);
        let v: Value = serde_json::from_str(text).map_err(|_| bad("This file is not JSON. Choose a file that was exported here."))?;
        if v["format"] != "tsumugu-webapplets" || v["version"] != 1 {
            return Err(bad("This file was not exported by these applets."));
        }
        let data = v["data"].as_object().ok_or_else(|| bad("The file has no records in it."))?;
        let mut lines: Vec<(String, String)> = Vec::new();
        for (name, v) in data {
            if name.is_empty() || name.contains(':') {
                return Err(bad("The file has a record with a wrong name."));
            }
            let raw = if name.starts_with(LOG) {
                let a = v.as_array().ok_or_else(|| bad("The log in this file cannot be read."))?;
                if a.iter().any(|r| serde_json::from_value::<AppletResult>(r.clone()).is_err()) {
                    return Err(bad("The log in this file cannot be read."));
                }
                a.iter().map(Value::to_string).collect::<Vec<_>>().join("\n")
            } else {
                v.to_string()
            };
            lines.push((self.key(name), raw));
        }
        let start = self.key("");
        for k in self.0.kv.keys().into_iter().filter(|k| k.starts_with(&start)) {
            self.0.kv.remove(&k);
        }
        for (k, raw) in &lines {
            self.0.kv.set(k, raw);
        }
        self.refresh();
        Ok(lines.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store(kv: &Rc<Memory>, slug: &'static str) -> Store {
        Store::new(kv.clone(), "guest", slug)
    }
    fn result(n: usize) -> AppletResult {
        AppletResult {
            applet: "a".into(),
            learner_id: "guest".into(),
            item_id: n.to_string(),
            at: crate::time::iso(n as f64),
            correct: Some(true),
            error_type: None,
            hints_used: None,
            confidence: None,
            duration_ms: None,
            detail: None,
        }
    }

    #[test]
    fn log_is_kept_in_parts_and_in_order() {
        let kv = Rc::new(Memory::default());
        let s = store(&kv, "a");
        assert_eq!(s.log().len(), 0);
        for n in 0..250 {
            s.append(&result(n));
        }
        assert_eq!(kv.keys().len(), 3);
        let fresh = store(&kv, "b");
        let ids: Vec<usize> = fresh.log().iter().map(|r| r.item_id.parse().unwrap()).collect();
        assert_eq!(ids, (0..250).collect::<Vec<_>>());
        assert_eq!(s.log().len(), 250);
    }

    #[test]
    fn old_parts_are_dropped() {
        let kv = Rc::new(Memory::default());
        let s = store(&kv, "a");
        for n in 0..(LOG_PART * LOG_PARTS + 1) {
            s.append(&result(n));
        }
        let l = store(&kv, "a").log();
        assert_eq!(l.len(), LOG_PART * (LOG_PARTS - 1) + 1);
        assert_eq!(l[0].item_id, "100");
    }

    #[test]
    fn two_tabs_do_not_lose_each_others_words() {
        let kv = Rc::new(Memory::default());
        let (a, b) = (store(&kv, "a"), store(&kv, "b"));
        a.words();
        b.words();
        a.set_word("桌子", |w| w.status = Some(Status::Known));
        b.set_word("書", |w| w.status = Some(Status::Learning));
        assert_eq!(b.words().len(), 2);
        assert_eq!(a.word("書").status, None, "a has not been told yet");
        a.refresh();
        assert_eq!(a.word("書").status, Some(Status::Learning));
        a.set_word("桌子", |w| w.status = None);
        assert_eq!(a.words().len(), 1);
    }

    /// The log of `s` is what a store that never read before finds.
    fn same_log(kv: &Rc<Memory>, s: &Store) -> usize {
        assert_eq!(s.log(), store(kv, "fresh").log());
        s.log().len()
    }

    #[test]
    fn the_log_stays_right_however_it_changes() {
        let kv = Rc::new(Memory::default());
        let (a, b) = (store(&kv, "a"), store(&kv, "b"));
        assert_eq!(same_log(&kv, &a), 0);
        for i in 0..250 {
            let (one, other) = if i % 3 == 0 { (&b, &a) } else { (&a, &b) };
            one.append(&result(i));
            other.refresh();
            if i % 7 == 0 {
                assert_eq!(same_log(&kv, &a), i + 1);
                assert_eq!(same_log(&kv, &b), i + 1);
            }
        }
        // An earlier part changes, then the last one goes, then all of them.
        let keys = a.log_parts();
        assert_eq!(keys.len(), 3);
        kv.set(&keys[0], &kv.get(&keys[1]).unwrap());
        a.refresh();
        assert_eq!(same_log(&kv, &a), 250);
        kv.remove(&keys[2]);
        a.refresh();
        assert_eq!(same_log(&kv, &a), 200);
        a.append(&result(7));
        assert_eq!(same_log(&kv, &a), 201);
        for k in a.log_parts() {
            kv.remove(&k);
        }
        a.refresh();
        assert_eq!(same_log(&kv, &a), 0);
    }

    #[test]
    fn a_full_log_drops_its_oldest_part() {
        let kv = Rc::new(Memory::default());
        let a = store(&kv, "a");
        for i in 0..LOG_PART * LOG_PARTS {
            a.append(&result(i));
        }
        assert_eq!(same_log(&kv, &a), LOG_PART * LOG_PARTS);
        a.append(&result(1));
        assert_eq!(same_log(&kv, &a), LOG_PART * (LOG_PARTS - 1) + 1);
    }

    #[test]
    fn export_and_import_round_trip() {
        let kv = Rc::new(Memory::default());
        let s = store(&kv, "a");
        s.set_own(r#"{"x":1}"#);
        s.append(&result(1));
        s.append(&result(2));
        s.set_word("桌子", |w| w.mnemonic = Some("joe's table".into()));
        let file = s.export(0.0);

        let kv2 = Rc::new(Memory::default());
        let t = store(&kv2, "a");
        t.set_own(r#"{"x":9}"#);
        kv2.set("tsumugu:other:a", "1");
        assert_eq!(t.import(&file).unwrap(), 3);
        assert_eq!(t.own(), s.own());
        assert_eq!(t.log(), s.log());
        assert_eq!(t.word("桌子").mnemonic.as_deref(), Some("joe's table"));
        assert_eq!(t.export(0.0), file);
        assert_eq!(kv2.get("tsumugu:other:a").as_deref(), Some("1"), "other learners are left alone");
    }

    #[test]
    fn a_wrong_file_changes_nothing() {
        let kv = Rc::new(Memory::default());
        let s = store(&kv, "a");
        s.set_own("5");
        for bad in [
            "",
            "{}",
            r#"{"format":"tsumugu-webapplets","version":1}"#,
            r#"{"format":"tsumugu-webapplets","version":1,"data":{"shared-log-0001":[{"no":1}]}}"#,
        ] {
            assert!(s.import(bad).is_err());
        }
        assert_eq!(s.own(), Some(json!(5)));
    }

    #[test]
    fn the_log_keeps_order_and_drops_the_oldest_part() {
        let kv = Rc::new(Memory::default());
        let s = store(&kv, "a");
        for i in 0..250 {
            s.append(&result(i));
        }
        let ids: Vec<usize> = s.log().iter().map(|r| r.item_id.parse().unwrap()).collect();
        assert_eq!(ids, (0..250).collect::<Vec<_>>());
        for i in 250..6100 {
            s.append(&result(i));
        }
        let log = s.log();
        assert_eq!(log.len(), 6000);
        assert_eq!(log.first().unwrap().item_id, "100");
        assert_eq!(log.last().unwrap().item_id, "6099");
        assert!(kv.keys().iter().filter(|k| k.contains("shared-log-")).count() <= 60);
    }
}
