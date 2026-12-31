// SPDX-License-Identifier: GPL-2.0-or-later
//! The word lists, sentence packs and imported texts a run can be built
//! from. The application loads them and puts them here; `english` is built
//! in.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock};

use pipette_js_json::{JsString, Value};
use pipette_typing_text::{MAX_WORDS, parse_file_import_text};

use crate::value;
use crate::words::tatoeba::TatoebaPack;

const ENGLISH_JSON: &str = include_str!("../../data/english.json");

/// The bundled english word list.
pub(crate) fn english() -> Arc<[JsString]> {
    static ENGLISH: LazyLock<Arc<[JsString]>> = LazyLock::new(|| {
        let words = pipette_js_json::parse(ENGLISH_JSON)
            .ok()
            .and_then(|data| language_words(&data))
            .unwrap_or_default();
        words.into()
    });
    ENGLISH.clone()
}

/// The words of a language data value (an object with `words`).
fn language_words(data: &Value) -> Option<Vec<JsString>> {
    value::get_array(data, "words").map(value::strings)
}

/// An imported text split the way it is played.
#[derive(Debug, Clone, PartialEq)]
pub struct FileImportTextData {
    pub name: JsString,
    pub words: Vec<JsString>,
    /// The words that end a line: Enter advances past them.
    pub line_breaks: Vec<usize>,
    /// The leading whitespace of each line, for display.
    pub indents: Vec<JsString>,
    /// Whether the text is kana only, as the store says.
    pub romaji_capable: bool,
}

impl FileImportTextData {
    pub fn new(name: JsString, text: &JsString, romaji_capable: bool) -> Self {
        let units = text.utf16_units();
        let parsed = parse_file_import_text(&units, MAX_WORDS);
        let owned =
            |slices: &[&[u16]]| slices.iter().map(|s| JsString::from_utf16(s.to_vec())).collect::<Vec<_>>();
        Self {
            name,
            words: owned(&parsed.words),
            line_breaks: parsed.line_breaks.clone(),
            indents: owned(&parsed.indents),
            romaji_capable,
        }
    }
}

#[derive(Debug, Clone)]
struct CachedText {
    data: Arc<FileImportTextData>,
    /// The body filename and name of the store's meta when the text was
    /// read: saving new text writes a new filename, and a rename changes
    /// the name, so the pair tells a stale entry apart.
    filename: JsString,
    meta_name: JsString,
}

/// When a read of an imported text started, to tell whether the texts have
/// been dropped or revalidated since.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReadTicket(u64);

/// The loaded word sources.
#[derive(Debug, Clone, Default)]
pub struct TextLibrary {
    /// Counts the drops and revalidations of imported texts.
    generation: u64,
    languages: HashMap<String, Arc<[JsString]>>,
    tatoeba: HashMap<String, Arc<TatoebaPack>>,
    file_imports: HashMap<String, CachedText>,
}

impl TextLibrary {
    pub fn new() -> Self {
        Self::default()
    }

    /// The words of a language, when it is loaded.
    pub fn language(&self, name: &str) -> Option<Arc<[JsString]>> {
        match self.languages.get(name) {
            Some(words) => Some(words.clone()),
            None => (name == crate::config::DEFAULT_LANGUAGE).then(english),
        }
    }

    /// The words of a language, or english when it is not loaded.
    pub fn language_or_english(&self, name: &str) -> Arc<[JsString]> {
        self.language(name).unwrap_or_else(english)
    }

    /// Keeps the language data of a `lang_get` answer. Returns whether it is
    /// language data; other answers are not kept.
    pub fn insert_language(&mut self, name: &str, data: &Value) -> bool {
        let Some(words) = language_words(data) else { return false };
        self.languages.insert(name.to_owned(), words.into());
        true
    }

    pub fn remove_language(&mut self, name: &str) {
        self.languages.remove(name);
    }

    pub fn tatoeba_pack(&self, language: &str) -> Option<Arc<TatoebaPack>> {
        self.tatoeba.get(language).cloned()
    }

    /// Keeps a downloaded sentence pack. Returns whether `data` is one.
    pub fn insert_tatoeba_pack(&mut self, language: &str, data: &Value) -> bool {
        let Some(pack) = TatoebaPack::from_value(data) else { return false };
        self.tatoeba.insert(language.to_owned(), Arc::new(pack));
        true
    }

    /// Drops one sentence pack, or all of them.
    pub fn clear_tatoeba_packs(&mut self, language: Option<&str>) {
        match language {
            Some(language) => {
                self.tatoeba.remove(language);
            }
            None => self.tatoeba.clear(),
        }
    }

    pub fn file_import(&self, text_id: &str) -> Option<Arc<FileImportTextData>> {
        self.file_imports.get(text_id).map(|c| c.data.clone())
    }

    /// Take before reading a text from the store, and give to
    /// [`Self::insert_file_import`] with what was read.
    pub fn read_ticket(&self) -> ReadTicket {
        ReadTicket(self.generation)
    }

    /// Keeps the text of a typing test text store record (`{meta, data}`).
    /// Returns whether it was kept: not when it is no record, or when the
    /// texts were dropped or revalidated after `ticket` was taken, as it may
    /// be the text from before.
    pub fn insert_file_import(&mut self, ticket: ReadTicket, text_id: &str, record: &Value) -> bool {
        if ticket != self.read_ticket() {
            return false;
        }
        let (Some(meta), Some(data)) = (value::get(record, "meta"), value::get(record, "data")) else {
            return false;
        };
        let (Some(name), Some(text)) = (value::get_string(data, "name"), value::get_string(data, "text"))
        else {
            return false;
        };
        let romaji_capable = value::get_bool(meta, "romajiCapable") == Some(true);
        let cached = CachedText {
            data: Arc::new(FileImportTextData::new(name, &text, romaji_capable)),
            filename: value::get_string(meta, "filename").unwrap_or_else(|| "".into()),
            meta_name: value::get_string(meta, "name").unwrap_or_else(|| "".into()),
        };
        self.file_imports.insert(text_id.to_owned(), cached);
        true
    }

    /// Drops one imported text, or all of them.
    pub fn clear_file_imports(&mut self, text_id: Option<&str>) {
        self.generation += 1;
        match text_id {
            Some(id) => {
                self.file_imports.remove(id);
            }
            None => self.file_imports.clear(),
        }
    }

    /// After a sync of the texts: drops those deleted, rewritten or renamed.
    /// `metas` is the store's list; `None` (it could not be read) drops all.
    pub fn revalidate_file_imports(&mut self, metas: Option<&[Value]>) {
        self.generation += 1;
        let current: HashMap<&str, &Value> =
            metas.unwrap_or_default().iter().filter_map(|m| Some((value::get_str(m, "id")?, m))).collect();
        self.file_imports.retain(|id, entry| {
            current.get(id.as_str()).is_some_and(|meta| {
                value::get_string(meta, "filename").as_ref() == Some(&entry.filename)
                    && value::get_string(meta, "name").as_ref() == Some(&entry.meta_name)
            })
        });
    }
}
