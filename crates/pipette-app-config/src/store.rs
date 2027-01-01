// SPDX-License-Identifier: GPL-2.0-or-later
//! The store: the config's reads, writes and change listeners on
//! config.json.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use pipette_js_json::{Object, Value};

use crate::AppConfigError;
use crate::defaults::DEFAULTS;
use crate::file::{INTERNAL_KEY, read_store, with_current_internal, write_store};

/// The file name in the userData directory.
pub const CONFIG_FILE_NAME: &str = "config.json";

type Listener = Box<dyn Fn(&str, &Value) + Send + Sync>;

/// `<userData>/config.json`. Nothing is cached: every read reads the file,
/// and every write reads it, changes it and writes all of it, as conf does.
/// One lock orders the operations of this process.
pub struct AppConfigStore {
    path: PathBuf,
    lock: Mutex<()>,
    listeners: Mutex<Vec<Listener>>,
}

impl AppConfigStore {
    /// Opens the config of the userData directory `dir`:
    /// - the defaults are merged in shallowly (`Object.assign({}, defaults,
    ///   file)`), and the result is written only when a default key is
    ///   missing: keys out of the defaults' order alone do not cause a write;
    /// - the `language` migration runs once.
    ///
    /// A file that is not JSON is renamed to
    /// `config.json.corrupt-<epoch ms>` with a warning and the config starts
    /// from the defaults. Other errors are logged; the store then reports
    /// them on each call.
    pub fn open(dir: &Path) -> Self {
        let store =
            Self { path: dir.join(CONFIG_FILE_NAME), lock: Mutex::new(()), listeners: Mutex::default() };
        if let Err(err) = store.start() {
            log::error!("[app-config] failed to load {}: {err}", store.path.display());
        }
        store
    }

    fn start(&self) -> Result<(), AppConfigError> {
        let file = match read_store(&self.path) {
            Err(AppConfigError::Parse(err)) => {
                self.set_corrupt_file_aside(&err)?;
                Object::new()
            }
            result => result?,
        };
        let mut with_defaults = DEFAULTS.values.clone();
        for (key, value) in file.iter() {
            with_defaults.insert(key.clone(), value.clone());
        }
        if DEFAULTS.values.keys().any(|key| key.as_str().is_some_and(|key| !file.contains_key(key))) {
            let _guard = self.lock();
            write_store(&self.path, with_defaults)?;
        }
        self.migrate_language()
    }

    fn set_corrupt_file_aside(&self, err: &pipette_js_json::ParseError) -> Result<(), AppConfigError> {
        let epoch_ms = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis());
        let aside = self.path.with_file_name(format!("{CONFIG_FILE_NAME}.corrupt-{epoch_ms}"));
        std::fs::rename(&self.path, &aside)?;
        log::warn!(
            "[app-config] {} is not valid JSON ({err}); moved it to {} and starting from the defaults",
            self.path.display(),
            aside.display()
        );
        Ok(())
    }

    /// The `language` migration: `en` and anything that is
    /// not a `pack:` id or `builtin:en` (strings or not) becomes `builtin:en`;
    /// `ja` also sets `oneShotNotice: 'ja-removed'`, in a second write.
    fn migrate_language(&self) -> Result<(), AppConfigError> {
        let raw = self.get("language")?;
        let kept = match &raw {
            // A lone surrogate after the ASCII prefix still starts with it.
            Some(Value::String(s)) => s == "builtin:en" || s.to_string_lossy().starts_with("pack:"),
            _ => false,
        };
        if kept {
            return Ok(());
        }
        self.set("language", "builtin:en".into())?;
        if raw.as_ref().and_then(Value::as_str) == Some("ja") {
            self.set("oneShotNotice", "ja-removed".into())?;
        }
        Ok(())
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    fn lock(&self) -> MutexGuard<'_, ()> {
        self.lock.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The whole config (the `appConfigGetAll` answer).
    /// Empty when the file is gone; the defaults are not merged in again.
    pub fn get_all(&self) -> Result<Object, AppConfigError> {
        let _guard = self.lock();
        read_store(&self.path)
    }

    pub fn get(&self, key: &str) -> Result<Option<Value>, AppConfigError> {
        Ok(self.get_all()?.get(key).cloned())
    }

    /// `store.set(key, value)`: writes even when the value is the same, then
    /// tells the listeners, under the same store lock
    /// ([`subscribe`](Self::subscribe)). A new key goes last, unless it is an
    /// array index. Only top-level keys: a key conf would read as a property
    /// path is refused, as is `__internal__`.
    pub fn set(&self, key: &str, value: Value) -> Result<(), AppConfigError> {
        check_key(key)?;
        let _guard = self.lock();
        self.set_locked(key, value.clone())?;
        self.notify(key, &value);
        Ok(())
    }

    /// [`set`](Self::set) for a caller holding the store lock.
    fn set_locked(&self, key: &str, value: Value) -> Result<(), AppConfigError> {
        let mut store = read_store(&self.path)?;
        store.insert(key, value);
        write_store(&self.path, store)
    }

    /// The `appConfigSet` IPC handler: a key outside
    /// `SETTABLE_APP_CONFIG_KEYS` is ignored; otherwise the value (the
    /// renderer's `JSON.stringify` of it, `None` for `undefined`) is
    /// [`set`](Self::set).
    pub fn set_from_renderer(&self, key: &str, value_json: Option<&str>) -> Result<(), AppConfigError> {
        if !DEFAULTS.is_settable(key) {
            return Ok(());
        }
        let value_json = value_json.ok_or(AppConfigError::Undefined)?;
        let value = pipette_js_json::parse(value_json).map_err(AppConfigError::InvalidValue)?;
        self.set(key, value)
    }

    /// Tells the listeners `key` and `value`. The caller holds the store lock.
    fn notify(&self, key: &str, value: &Value) {
        let listeners = self.listeners.lock().unwrap_or_else(PoisonError::into_inner);
        for listener in listeners.iter() {
            listener(key, value);
        }
    }

    /// `store.clear()`: the defaults only, plus the current `__internal__`.
    /// Tells no listener.
    pub fn clear(&self) -> Result<(), AppConfigError> {
        self.replace(DEFAULTS.values.clone())
    }

    /// [`clear`](Self::clear), then tells the listeners each default key
    /// with the value written for it, under the same store lock as
    /// [`set`](Self::set), so what they apply
    /// follows the cleared config. A key without a default that was set
    /// before the clear (and is now unset) is told after them as `null`, so
    /// a listener reading it with `is_truthy` turns it off.
    pub fn clear_and_notify(&self) -> Result<(), AppConfigError> {
        let _guard = self.lock();
        let before = read_store(&self.path)?;
        write_store(&self.path, with_current_internal(&self.path, DEFAULTS.values.clone()))?;
        for (key, value) in DEFAULTS.values.iter() {
            if let Some(key) = key.as_str() {
                self.notify(key, value);
            }
        }
        for key in before.keys().filter_map(|key| key.as_str()) {
            if key != INTERNAL_KEY && !DEFAULTS.values.contains_key(key) {
                self.notify(key, &Value::Null);
            }
        }
        Ok(())
    }

    /// Saves `config` as the whole content, plus the
    /// current `__internal__` when it has none.
    pub fn replace(&self, config: Object) -> Result<(), AppConfigError> {
        let _guard = self.lock();
        write_store(&self.path, with_current_internal(&self.path, config))
    }

    /// `listener` gets each key and value [`set`](Self::set) (and so
    /// [`set_from_renderer`](Self::set_from_renderer)) stores and
    /// [`clear_and_notify`](Self::clear_and_notify) writes; [`clear`](Self::clear),
    /// [`replace`](Self::replace) and [`open`](Self::open) tell it nothing. It
    /// runs under the store lock, so it hears concurrent sets in the order
    /// they were saved and the last one heard is the one stored; it must not
    /// use the store, which would deadlock, nor wait for work that does.
    pub fn subscribe(&self, listener: impl Fn(&str, &Value) + Send + Sync + 'static) {
        self.listeners.lock().unwrap_or_else(PoisonError::into_inner).push(Box::new(listener));
    }
}

/// The path segments dot-prop refuses to follow.
const DISALLOWED_SEGMENTS: [&str; 3] = ["__proto__", "prototype", "constructor"];

fn check_key(key: &str) -> Result<(), AppConfigError> {
    if key == INTERNAL_KEY || key.starts_with(&format!("{INTERNAL_KEY}.")) {
        return Err(AppConfigError::ReservedKey);
    }
    if key.contains(['.', '[', ']', '\\']) || DISALLOWED_SEGMENTS.contains(&key) {
        return Err(AppConfigError::PathKey(key.to_owned()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use tempfile::TempDir;

    use super::*;

    #[test]
    fn refuses_keys_conf_reads_as_paths() {
        let tmp = TempDir::new().unwrap();
        let dir = tmp.path().to_path_buf();
        let store = AppConfigStore::open(&dir);
        for key in ["a.b", "a[0]", "a\\.b", "__proto__", "constructor", "prototype"] {
            assert!(matches!(store.set(key, Value::Null), Err(AppConfigError::PathKey(_))), "{key}");
        }
        assert!(matches!(store.set("__internal__.x", Value::Null), Err(AppConfigError::ReservedKey)));
    }

    /// Every set is told, a key the renderer may not set only when it is set
    /// directly; `clear` tells nothing.
    #[test]
    fn every_set_reaches_the_listeners() {
        let tmp = TempDir::new().unwrap();
        let dir = tmp.path().to_path_buf();
        let store = AppConfigStore::open(&dir);
        let seen = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&seen);
        store.subscribe(move |key, value| sink.lock().unwrap().push((key.to_owned(), value.clone())));
        store.set("zoomFactor", 120.0.into()).unwrap();
        store.set("packsPulledOnce", true.into()).unwrap();
        store.clear().unwrap();
        store.set_from_renderer("windowState", Some("{}")).unwrap();
        store.set_from_renderer("zoomFactor", Some("150")).unwrap();
        store.set_from_renderer("zoomFactor", Some("150")).unwrap();
        let seen = seen.lock().unwrap().clone();
        let zoom = |percent: f64| ("zoomFactor".to_owned(), Value::from(percent));
        assert_eq!(
            seen,
            [zoom(120.0), ("packsPulledOnce".to_owned(), true.into()), zoom(150.0), zoom(150.0)]
        );
    }

    /// `clear_and_notify` writes the defaults as `clear` does and tells the
    /// listeners every default key with its default, in the defaults'
    /// order, then each key without a default that was set as `null`.
    #[test]
    fn clear_and_notify_tells_the_listeners_every_default() {
        let tmp = TempDir::new().unwrap();
        let store = AppConfigStore::open(tmp.path());
        store.set("zoomFactor", 150.0.into()).unwrap();
        store.set("debugMode", true.into()).unwrap();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&seen);
        store.subscribe(move |key, value| sink.lock().unwrap().push((key.to_owned(), value.clone())));
        store.clear_and_notify().unwrap();

        let mut expected: Vec<(String, Value)> = DEFAULTS
            .values
            .iter()
            .map(|(key, value)| (key.as_str().unwrap().to_owned(), value.clone()))
            .collect();
        let defaults = expected.clone();
        expected.push(("debugMode".to_owned(), Value::Null));
        assert_eq!(*seen.lock().unwrap(), expected);
        assert!(defaults.iter().any(|(key, value)| key == "zoomFactor" && *value == 100.0.into()));
        assert!(!defaults.iter().any(|(key, _)| key == "debugMode"));
        let other = AppConfigStore::open(&tmp.path().join("other"));
        other.clear().unwrap();
        let without_internal = |store: &AppConfigStore| {
            let mut all = store.get_all().unwrap();
            all.remove(INTERNAL_KEY);
            all
        };
        assert_eq!(without_internal(&store), without_internal(&other));
    }

    /// Sets from several threads at once: each listener call finds its own
    /// value in the file, so no other set was saved between the save and the
    /// notification, and the listeners hear the sets in the order they were
    /// saved; the last value heard is the one stored.
    #[test]
    fn listeners_hear_the_sets_in_the_order_they_were_saved() {
        let tmp = TempDir::new().unwrap();
        let store = Arc::new(AppConfigStore::open(tmp.path()));
        let path = store.path().to_owned();
        let heard = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&heard);
        store.subscribe(move |_, value| {
            // Leaves time for another thread's set to come in.
            std::thread::sleep(std::time::Duration::from_micros(200));
            let on_disk = read_store(&path).unwrap().get("zoomFactor").cloned();
            assert_eq!(on_disk.as_ref(), Some(value), "a later set was saved before this one was heard");
            sink.lock().unwrap().push(value.clone());
        });
        let threads: Vec<_> = (0..8)
            .map(|t| {
                let store = Arc::clone(&store);
                std::thread::spawn(move || {
                    for i in 0..20 {
                        store.set_from_renderer("zoomFactor", Some(&(t * 1000 + i).to_string())).unwrap();
                    }
                })
            })
            .collect();
        for thread in threads {
            thread.join().unwrap();
        }
        let heard = heard.lock().unwrap();
        assert_eq!(heard.len(), 8 * 20);
        assert_eq!(heard.last(), store.get("zoomFactor").unwrap().as_ref());
    }
}
