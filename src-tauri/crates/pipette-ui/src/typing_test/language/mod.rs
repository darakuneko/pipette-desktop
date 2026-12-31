// SPDX-License-Identifier: GPL-2.0-or-later
//! The dialog choosing what is typed (LanguageSelectorModal.tsx,
//! LanguagePackTab.tsx and AozoraCatalogTab.tsx): a word list, a sentence
//! pack, an Aozora work or an imported text.

mod entries;
mod rows;

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::{
    AppContext as _, Context, Entity, Global, PathPromptOptions, SharedString, Subscription,
    UniformListScrollHandle, WeakEntity, Window,
};
use pipette_i18n::Args;
use pipette_js_json::{Object, Value};
use pipette_typing_test::config::{Mode, TypingTestConfig};

use self::entries::{Filter, Pack, Text, Work};
use super::screen::TypingScreen;
use super::services::{AOZORA, Answer, MONKEYTYPE, TATOEBA, TypingServices};
use crate::i18n::Translate as _;

/// The tabs, in their order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Tab {
    Words,
    Sentences,
    Aozora,
    Import,
}

impl Tab {
    const ALL: [(Self, &'static str, &'static str); 4] = [
        (Self::Words, "existing", "editor.typingTest.language.tabMonkeytype"),
        (Self::Sentences, "tatoeba", "editor.typingTest.language.tabTatoeba"),
        (Self::Aozora, "aozora", "editor.typingTest.language.tabAozora"),
        (Self::Import, "import", "editor.typingTest.language.tabFileImport"),
    ];

    fn id(self) -> &'static str {
        Self::ALL.iter().find(|(tab, ..)| *tab == self).map_or("existing", |(_, id, _)| id)
    }

    /// The dataset the tab lists.
    fn provider(self) -> Option<&'static str> {
        match self {
            Self::Words => Some(MONKEYTYPE),
            Self::Sentences => Some(TATOEBA),
            Self::Aozora => Some(AOZORA),
            Self::Import => None,
        }
    }
}

/// What the run plays now.
#[derive(Debug, Clone, Default)]
pub(super) struct Current {
    language: Option<String>,
    tatoeba: Option<String>,
    text: Option<String>,
}

impl Current {
    pub(super) fn of(config: &TypingTestConfig, language: &str) -> Self {
        match &config.mode {
            Mode::FileImport { text_id } => Self { text: Some(text_id.clone()), ..Self::default() },
            Mode::Tatoeba { language, .. } => Self { tatoeba: Some(language.clone()), ..Self::default() },
            _ => Self { language: Some(language.to_owned()), ..Self::default() },
        }
    }

    fn tab(&self) -> Tab {
        match (&self.text, &self.tatoeba) {
            (Some(_), _) => Tab::Import,
            (None, Some(_)) => Tab::Sentences,
            _ => Tab::Words,
        }
    }
}

/// What an import answers when no file could be asked for.
fn failed() -> Value {
    let mut answer = Object::new();
    answer.insert("success", Value::Bool(false));
    Value::Object(answer)
}

/// What an import the user gave up answers.
fn cancelled() -> Value {
    let mut answer = Object::new();
    answer.insert("success", Value::Bool(false));
    answer.insert("error", Value::from("cancelled"));
    Value::Object(answer)
}

/// The Aozora catalog, thousands of works, kept for the program's run until
/// its dataset is updated.
struct Catalog(Rc<Vec<Work>>);

impl Global for Catalog {}

/// A row of a list.
#[derive(Debug, Clone)]
enum Row {
    Header(&'static str),
    Pack(Pack),
    /// A work, with its imported text.
    Work(Work, Option<Text>),
    Text(Text),
}

pub(super) struct LanguageDialog {
    screen: WeakEntity<TypingScreen>,
    services: Arc<dyn TypingServices>,
    tab: Tab,
    /// The user has chosen a tab.
    navigated: bool,
    current: Current,
    search: Entity<InputState>,
    filter: Filter,
    packs: HashMap<&'static str, Result<Vec<Pack>, ()>>,
    works: Option<Result<Rc<Vec<Work>>, ()>>,
    texts: Vec<Text>,
    /// The datasets with a newer version, and those taking it.
    updates: HashSet<&'static str>,
    /// The providers asked for a newer dataset.
    checked: HashSet<&'static str>,
    updating: HashSet<&'static str>,
    /// The packs and works being downloaded.
    busy: HashSet<String>,
    work_errors: HashMap<String, SharedString>,
    importing: bool,
    import_error: Option<SharedString>,
    /// The name an import waits to overwrite.
    overwrite: Option<String>,
    /// The imported text in play was deleted: closing without a choice goes
    /// back to the default.
    deleted_current: bool,
    rows: Vec<Row>,
    scroll: UniformListScrollHandle,
    _search: Subscription,
}

impl LanguageDialog {
    pub(super) fn new(
        screen: WeakEntity<TypingScreen>,
        services: Arc<dyn TypingServices>,
        current: Current,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx));
        let subscription = cx.subscribe(&search, |this, input, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                this.filter.search = input.read(cx).value().to_string();
                this.changed(cx);
            }
        });
        let mut dialog = Self {
            screen,
            services,
            tab: current.tab(),
            navigated: false,
            current,
            search,
            filter: Filter::default(),
            packs: HashMap::new(),
            works: None,
            texts: Vec::new(),
            updates: HashSet::new(),
            checked: HashSet::new(),
            updating: HashSet::new(),
            busy: HashSet::new(),
            work_errors: HashMap::new(),
            importing: false,
            import_error: None,
            overwrite: None,
            deleted_current: false,
            rows: Vec::new(),
            scroll: UniformListScrollHandle::new(),
            _search: subscription,
        };
        dialog.read_texts(cx);
        dialog.enter_tab(cx);
        dialog
    }

    /// Awaits `answer` and takes it, unless the dialog is closed by then.
    fn ask<T: 'static>(
        &self,
        answer: Answer<T>,
        then: impl FnOnce(&mut Self, T, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        cx.spawn(async move |this, cx| {
            let value = answer.await;
            let _ = this.update(cx, |this, cx| {
                then(this, value, cx);
                this.changed(cx);
            });
        })
        .detach();
    }

    /// The rows follow what was read and what is filtered.
    fn changed(&mut self, cx: &mut Context<Self>) {
        self.rows = self.make_rows();
        cx.notify();
    }

    fn make_rows(&self) -> Vec<Row> {
        let sections = |first: Vec<Row>, rest: Vec<Row>| {
            let mut rows = Vec::with_capacity(first.len() + rest.len() + 2);
            for (header, section) in [
                ("editor.typingTest.language.downloaded", first),
                ("editor.typingTest.language.available", rest),
            ] {
                if !section.is_empty() {
                    rows.push(Row::Header(header));
                    rows.extend(section);
                }
            }
            rows
        };
        match self.tab {
            Tab::Words | Tab::Sentences => {
                let provider = self.tab.provider().unwrap_or(MONKEYTYPE);
                let Some(Ok(packs)) = self.packs.get(provider) else { return Vec::new() };
                let (downloaded, available): (Vec<&Pack>, Vec<&Pack>) =
                    packs.iter().filter(|p| self.filter.pack(p)).partition(|p| p.downloaded);
                let rows = |packs: Vec<&Pack>| packs.into_iter().cloned().map(Row::Pack).collect();
                sections(rows(downloaded), rows(available))
            }
            Tab::Aozora => {
                let Some(Ok(works)) = &self.works else { return Vec::new() };
                let imported: HashMap<&str, &Text> = self
                    .texts
                    .iter()
                    .filter_map(|t| match &t.source {
                        Some((provider, id)) if provider == AOZORA => Some((id.as_str(), t)),
                        _ => None,
                    })
                    .collect();
                let (mut taken, mut rest) = (Vec::new(), Vec::new());
                for work in works.iter().filter(|w| self.filter.work(w)) {
                    match imported.get(work.id.as_str()) {
                        Some(&text) => taken.push(Row::Work(work.clone(), Some(text.clone()))),
                        None => rest.push(Row::Work(work.clone(), None)),
                    }
                }
                sections(taken, rest)
            }
            // Texts of a catalog are listed by their catalog's tab.
            Tab::Import => self
                .texts
                .iter()
                .filter(|t| t.source.is_none() && (!self.filter.romaji_only || t.romaji))
                .cloned()
                .map(Row::Text)
                .collect(),
        }
    }

    /// Reads what the tab shows, once.
    fn enter_tab(&mut self, cx: &mut Context<Self>) {
        let Some(provider) = self.tab.provider() else {
            self.changed(cx);
            return;
        };
        if self.tab == Tab::Aozora && self.works.is_none() {
            self.works = cx.try_global::<Catalog>().map(|catalog| Ok(Rc::clone(&catalog.0)));
        }
        let read = match self.tab {
            Tab::Aozora => self.works.is_some(),
            _ => self.packs.contains_key(provider),
        };
        if !read {
            self.read_packs(provider, cx);
        }
        // Also for a list that was kept: its dataset may have a newer one.
        if self.checked.insert(provider) {
            let answer = self.services.update_available(provider);
            self.ask(
                answer,
                move |this, available, _| {
                    if available {
                        this.updates.insert(provider);
                    }
                },
                cx,
            );
        }
        self.changed(cx);
    }

    fn read_packs(&self, provider: &'static str, cx: &mut Context<Self>) {
        let answer = self.services.packs(provider);
        self.ask(
            answer,
            move |this, list: Result<Vec<Value>, ()>, cx| {
                if provider == AOZORA {
                    let works = list.map(|l| Rc::new(l.iter().filter_map(Work::from_value).collect()));
                    if let Ok(works) = &works {
                        cx.set_global(Catalog(Rc::clone(works)));
                    }
                    this.works = Some(works);
                } else {
                    let packs = list.map(|l| l.iter().filter_map(Pack::from_value).collect());
                    this.packs.insert(provider, packs);
                }
            },
            cx,
        );
    }

    fn read_texts(&self, cx: &mut Context<Self>) {
        let answer = self.services.texts();
        self.ask(
            answer,
            |this, metas: Result<Vec<Value>, ()>, cx| {
                let Ok(metas) = metas else { return };
                this.texts = metas.iter().filter_map(Text::from_value).collect();
                // The run drops what it loaded of a text that changed.
                let _ = this.screen.update(cx, |screen, cx| screen.texts_changed(Some(&metas), cx));
                this.show_catalog_of_current(cx);
            },
            cx,
        );
    }

    /// A text of the catalog is shown on the catalog's tab.
    fn show_catalog_of_current(&mut self, cx: &mut Context<Self>) {
        let from_catalog = self.current.text.as_ref().is_some_and(|id| {
            self.texts.iter().any(|t| &t.id == id && t.source.as_ref().is_some_and(|s| s.0 == AOZORA))
        });
        if from_catalog && !self.navigated && self.tab == Tab::Import {
            self.tab = Tab::Aozora;
            self.enter_tab(cx);
        }
    }

    fn select_tab(&mut self, tab: Tab, window: &mut Window, cx: &mut Context<Self>) {
        self.navigated = true;
        if self.tab == tab {
            return;
        }
        self.tab = tab;
        self.filter = Filter::default();
        self.search.update(cx, |input, cx| input.set_value("", window, cx));
        // A catalog opens with the keys in its search field.
        if tab != Tab::Import {
            self.search.update(cx, |input, cx| input.focus(window, cx));
        }
        self.scroll = UniformListScrollHandle::new();
        self.enter_tab(cx);
    }

    fn download(&mut self, name: String, cx: &mut Context<Self>) {
        let Some(provider) = self.tab.provider() else { return };
        self.busy.insert(name.clone());
        let answer = self.services.download_pack(provider, name.clone());
        self.ask(
            answer,
            move |this, done, cx| {
                this.busy.remove(&name);
                if done {
                    this.set_status(provider, &name, true);
                    this.drop_pack(provider, &name, cx);
                }
            },
            cx,
        );
        self.changed(cx);
    }

    fn delete_pack(&mut self, name: String, cx: &mut Context<Self>) {
        let Some(provider) = self.tab.provider() else { return };
        let answer = self.services.delete_pack(provider, name.clone());
        self.ask(
            answer,
            move |this, done, cx| {
                if done {
                    this.set_status(provider, &name, false);
                    this.drop_pack(provider, &name, cx);
                }
            },
            cx,
        );
    }

    fn set_status(&mut self, provider: &str, name: &str, downloaded: bool) {
        if let Some(Ok(packs)) = self.packs.get_mut(provider)
            && let Some(pack) = packs.iter_mut().find(|p| p.name == name)
        {
            pack.downloaded = downloaded;
            pack.deletable = downloaded;
        }
    }

    /// The run forgets a copy of a pack that changed on disk.
    fn drop_pack(&self, provider: &'static str, name: &str, cx: &mut Context<Self>) {
        let _ = self.screen.update(cx, |screen, _| screen.drop_pack(provider, Some(name)));
    }

    fn apply_update(&mut self, provider: &'static str, cx: &mut Context<Self>) {
        self.updating.insert(provider);
        let answer = self.services.update_dataset(provider);
        self.ask(
            answer,
            move |this, changed, cx| {
                this.updating.remove(provider);
                // A failed update keeps the offer to try again.
                if changed {
                    this.updates.remove(provider);
                    let _ = this.screen.update(cx, |screen, _| screen.drop_pack(provider, None));
                    if provider == AOZORA && cx.has_global::<Catalog>() {
                        cx.remove_global::<Catalog>();
                    }
                    this.read_packs(provider, cx);
                }
            },
            cx,
        );
        self.changed(cx);
    }

    fn delete_text(&mut self, id: String, cx: &mut Context<Self>) {
        // Noted before the answer, so that closing meanwhile still sees it.
        if self.current.text.as_ref() == Some(&id) {
            self.deleted_current = true;
        }
        let answer = self.services.delete_text(id);
        self.ask(answer, |this, _, cx| this.read_texts(cx), cx);
    }

    fn import(&mut self, cx: &mut Context<Self>) {
        self.importing = true;
        self.import_error = None;
        self.overwrite = None;
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: None,
        });
        let services = Arc::clone(&self.services);
        let answer: Answer<Value> = Box::pin(async move {
            let path = |paths: Option<Vec<PathBuf>>| paths.and_then(|paths| paths.into_iter().next());
            match chosen.await {
                Ok(Ok(paths)) => match path(paths) {
                    Some(path) => services.import_text(path).await,
                    None => cancelled(),
                },
                err => {
                    log::warn!("[typing-test] no file could be asked for: {err:?}");
                    failed()
                }
            }
        });
        self.ask(
            answer,
            |this, response, cx| {
                this.importing = false;
                this.imported(&response, cx);
            },
            cx,
        );
        self.changed(cx);
    }

    fn confirm_overwrite(&mut self, cx: &mut Context<Self>) {
        self.overwrite = None;
        let answer = self.services.confirm_import();
        self.ask(answer, |this, response, cx| this.imported(&response, cx), cx);
        self.changed(cx);
    }

    fn imported(&mut self, response: &Value, cx: &mut Context<Self>) {
        let field = |key: &str| response.as_object().and_then(|o| o.get(key));
        if field("success") == Some(&Value::Bool(true)) {
            self.read_texts(cx);
            return;
        }
        let error = field("error").and_then(Value::as_str).unwrap_or_default();
        let key = match field("errorCode").and_then(Value::as_str) {
            // Held until the user confirms; the error is the name.
            Some("DUPLICATE_NAME") => {
                self.overwrite = Some(error.to_owned());
                return;
            }
            _ if error == "cancelled" => return,
            Some("NOT_UTF8") => "editor.typingTest.language.importErrorNotUtf8",
            Some("TOO_LARGE") => "editor.typingTest.language.importErrorTooLarge",
            Some("EMPTY_TEXT") => "editor.typingTest.language.importErrorEmpty",
            _ => "editor.typingTest.language.importFailed",
        };
        self.import_error = Some(cx.t(key));
    }

    fn import_work(&mut self, work_id: String, window: &mut Window, cx: &mut Context<Self>) {
        self.busy.insert(work_id.clone());
        self.work_errors.remove(&work_id);
        let answer = self.services.import_aozora(work_id.clone());
        cx.spawn_in(window, async move |this, cx| {
            let response = answer.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.busy.remove(&work_id);
                let field = |key: &str| response.as_object().and_then(|o| o.get(key));
                let imported = field("meta").and_then(Value::as_object).and_then(|m| m.get("id"));
                if let Some(id) = imported.and_then(Value::as_str) {
                    let _ = this.screen.update(cx, |screen, cx| {
                        screen.choose_import(id, cx);
                        screen.close_dialog(window, cx);
                    });
                    return;
                }
                let code = field("errorCode").and_then(Value::as_str).unwrap_or_default();
                let key = if code == "DUPLICATE_NAME" {
                    "editor.typingTest.language.catalogImportErrorDuplicate"
                } else {
                    "editor.typingTest.language.catalogImportErrorGeneric"
                };
                let message = cx.t_args(key, &Args::new().with("code", code));
                this.work_errors.insert(work_id, message);
                this.changed(cx);
            });
        })
        .detach();
        self.changed(cx);
    }

    fn choose(&mut self, row: &Row, window: &mut Window, cx: &mut Context<Self>) {
        let tab = self.tab;
        let _ = self.screen.update(cx, |screen, cx| {
            match row {
                Row::Pack(pack) if pack.downloaded && tab == Tab::Words => {
                    screen.choose_language(&pack.name, cx);
                }
                Row::Pack(pack) if pack.downloaded => screen.choose_sentences(&pack.name, cx),
                Row::Work(_, Some(text)) | Row::Text(text) => screen.choose_import(&text.id, cx),
                // The row only offers a download.
                _ => return,
            }
            screen.close_dialog(window, cx);
        });
    }

    pub(super) fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let reset = self.deleted_current;
        let _ = self.screen.update(cx, |screen, cx| {
            if reset {
                screen.reset_choice(cx);
            }
            screen.close_dialog(window, cx);
        });
    }

    fn is_current(&self, row: &Row) -> bool {
        match row {
            Row::Pack(pack) => match self.tab {
                Tab::Words => self.current.language.as_ref() == Some(&pack.name),
                _ => self.current.tatoeba.as_ref() == Some(&pack.name),
            },
            Row::Work(_, Some(text)) | Row::Text(text) => self.current.text.as_ref() == Some(&text.id),
            _ => false,
        }
    }

    fn failed(&self) -> bool {
        match self.tab {
            Tab::Aozora => matches!(self.works, Some(Err(()))),
            Tab::Words | Tab::Sentences => {
                self.tab.provider().is_some_and(|p| matches!(self.packs.get(p), Some(Err(()))))
            }
            Tab::Import => false,
        }
    }
}
