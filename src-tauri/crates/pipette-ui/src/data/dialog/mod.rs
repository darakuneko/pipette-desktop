// SPDX-License-Identifier: GPL-2.0-or-later
//! The window: its tree, the page it shows, what waits for an answer and what
//! its parts send.

mod application;
mod cloud;
mod favorites;
mod hub;
mod saves;
mod trash;
mod tree;
mod types;
mod typing;

use std::collections::HashSet;

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, ClickEvent, Context, Entity, EventEmitter, IntoElement, Render, SharedString,
    Subscription, TestSupportExt as _, Window, div,
};

use super::model::{CloudTarget, NavPath, Segment};
use crate::components::{Modal, ModalBody, ModalHeader, ModalHeight};
use crate::i18n::Translate as _;
use crate::metrics::{LINE_XS, MODAL_DATA, MODAL_DATA_MAX_HEIGHT, MODAL_HEIGHT_80VH, TEXT_XS, rem, space};
use crate::theme::ActivePalette as _;
pub use types::{
    Content, DataAnswer, DataEvent, DataProps, DataRequest, DayRow, FavoriteRow, Features, HubPost, HubPosts,
    PostAsk, SaveFormat, SaveRow, TrashRow, TypingImport,
};

/// The longest name a saved entry can be given.
const NAME_LIMIT: usize = 200;

/// The step that takes a second press, one at a time on a page.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Confirming {
    Entry(String),
    /// The removal of a saved entry's post.
    Removal(String),
    Target(CloudTarget),
    File(String),
}

struct Rename {
    id: String,
    before: String,
    input: Entity<InputState>,
    _events: Subscription,
}

/// What belongs to the open page and goes with it.
#[derive(Default)]
struct Page {
    confirming: Option<Confirming>,
    confirming_all: bool,
    /// The request being waited for.
    waiting: Option<(u64, DataRequest)>,
    error: Option<String>,
    /// The post a rename or delete failed on, and what is said of it.
    post_error: Option<(String, &'static str)>,
    imported: Option<(usize, usize)>,
    rename: Option<Rename>,
    /// The chosen days of the typing records, in the order they were chosen.
    selected: Vec<String>,
    /// Deleting the chosen days waits for its second press.
    confirming_days: bool,
    /// What the import or export of typing records says.
    typing_status: Option<typing::Status>,
}

pub struct DataDialog {
    props: DataProps,
    path: Option<NavPath>,
    expanded: HashSet<String>,
    page: Page,
    /// The number of the last request.
    number: u64,
    /// The import or export of the app's data, during which the window stays.
    moving: Option<u64>,
    data_imported: Option<Result<(), String>>,
    /// Why the last export of the app's data failed; shown in place of the
    /// import's outcome until the next export or import that ends.
    export_error: Option<String>,
}

impl EventEmitter<DataEvent> for DataDialog {}

impl DataDialog {
    pub fn new(props: DataProps) -> Self {
        Self {
            props,
            path: None,
            expanded: HashSet::new(),
            page: Page::default(),
            number: 0,
            moving: None,
            data_imported: None,
            export_error: None,
        }
    }

    /// The open page and the open groups of the tree, to start the next
    /// window with.
    pub fn place(&self) -> (Option<NavPath>, HashSet<String>) {
        (self.path.clone(), self.expanded.clone())
    }

    /// Takes up where [`DataDialog::place`] was.
    pub fn resume(&mut self, place: (Option<NavPath>, HashSet<String>), cx: &mut Context<Self>) {
        (self.path, self.expanded) = place;
        self.page = Page::default();
        for uid in self.expanded.iter().filter_map(|node| node.strip_prefix(tree::DEVICES)) {
            cx.emit(DataEvent::ShowDevices(uid.to_owned()));
        }
        if let Some(path) = &self.path {
            cx.emit(DataEvent::Open(path.clone()));
        }
        cx.notify();
    }

    pub fn path(&self) -> Option<&NavPath> {
        self.path.as_ref()
    }

    /// Shows `path`; what was begun on another page is dropped.
    pub fn open(&mut self, path: NavPath, cx: &mut Context<Self>) {
        if self.path.as_ref().is_some_and(|open| open.same_page(&path)) {
            self.path = Some(path);
        } else {
            self.path = Some(path.clone());
            self.page = Page::default();
            cx.emit(DataEvent::Open(path));
        }
        cx.notify();
    }

    pub fn set_props(&mut self, props: DataProps, window: &mut Window, cx: &mut Context<Self>) {
        let before = std::mem::replace(&mut self.props, props);
        // Days read again are chosen again.
        if typing::days_of(&before.content) != typing::days_of(&self.props.content) {
            self.page.selected.clear();
            self.page.confirming_days = false;
        }
        // The Hub's pages go with the Hub.
        if matches!(self.path, Some(NavPath::Hub { .. })) && self.props.hub_posts.is_none() {
            self.path = None;
            self.page = Page::default();
        }
        // A keyboard's page takes the name it has now.
        if let Some(NavPath::Keyboard { uid, name }) = &mut self.path
            && let Some(keyboard) = self.props.stored.iter().find(|keyboard| keyboard.uid == *uid)
        {
            name.clone_from(&keyboard.name);
        }
        self.drop_vanished(window, cx);
        cx.notify();
    }

    /// A rename or confirmation whose row is gone goes too.
    fn drop_vanished(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let ids: Vec<&str> = match &self.props.content {
            _ if matches!(self.path, Some(NavPath::Hub { .. })) => {
                self.props.hub_posts.iter().flat_map(|hub| &hub.posts).map(|post| post.id.as_str()).collect()
            }
            Content::Favorites { entries, .. } => entries.iter().map(|row| row.id.as_str()).collect(),
            Content::Saves { entries, .. } => entries.iter().flatten().map(|row| row.id.as_str()).collect(),
            Content::Trash { entries, .. } => entries.iter().flatten().map(|row| row.id.as_str()).collect(),
            Content::None | Content::Typing { .. } => Vec::new(),
        };
        let gone = |id: &String| !ids.contains(&id.as_str());
        if matches!(&self.page.confirming, Some(Confirming::Entry(id) | Confirming::Removal(id)) if gone(id))
        {
            self.page.confirming = None;
        }
        if self.page.rename.as_ref().is_some_and(|rename| gone(&rename.id)) {
            self.page.rename = None;
            window.blur(cx);
        }
    }

    /// The owner's answer to the request `number`.
    pub fn answer(&mut self, number: u64, answer: DataAnswer, cx: &mut Context<Self>) {
        if self.moving == Some(number) {
            self.moving = None;
            match answer {
                // A dialog the user closed leaves the last outcome.
                DataAnswer::DataImported(Some(outcome)) => {
                    self.data_imported = Some(outcome);
                    self.export_error = None;
                }
                DataAnswer::Done(Err(message)) => self.export_error = Some(message.unwrap_or_default()),
                _ => {}
            }
            cx.notify();
            return;
        }
        let Some((waited, request)) = self.page.waiting.clone() else { return };
        if waited != number {
            return;
        }
        self.page.waiting = None;
        match (request, answer) {
            (DataRequest::ImportFavorites(_), DataAnswer::Imported(result)) => self.page.imported = result,
            (DataRequest::ImportFavorites(_), DataAnswer::Done(Err(_))) => {
                self.page.imported = None;
                self.page.error = Some("favoriteStore.importFailed".to_owned());
            }
            (
                DataRequest::ExportFavorite { .. } | DataRequest::ExportFavorites(_),
                DataAnswer::Done(Err(_)),
            ) => self.page.error = Some("favoriteStore.exportFailed".to_owned()),
            (DataRequest::ExportSave { format, .. }, DataAnswer::Done(Err(_))) => {
                let key = match format {
                    SaveFormat::Vil => "error.saveFailed",
                    SaveFormat::KeymapC => "error.exportKeymapCFailed",
                    SaveFormat::Pdf => "error.exportPdfFailed",
                };
                self.page.error = Some(key.to_owned());
            }
            (DataRequest::RenamePost { post, .. }, DataAnswer::Done(Err(_))) => {
                self.page.post_error = Some((post, "hub.renameFailed"));
            }
            (DataRequest::DeletePost(post), DataAnswer::Done(result)) => match result {
                Ok(()) => self.page.confirming = None,
                Err(_) => self.page.post_error = Some((post, "hub.deleteFailed")),
            },
            (DataRequest::DeleteKeyboard(_), DataAnswer::Done(Ok(()))) => {
                // The keyboard's page has nothing left to show.
                self.path = None;
                self.page = Page::default();
            }
            (DataRequest::ResetCloud(_) | DataRequest::DeleteCloudFile(_), DataAnswer::Done(Ok(()))) => {
                self.page.confirming = None;
                cx.emit(DataEvent::ScanSync);
            }
            (DataRequest::RestoreTrash(_) | DataRequest::DeleteTrash(_), DataAnswer::Done(result)) => {
                self.page.confirming = None;
                self.page.error = result.err().map(failure);
                // Drive may have changed whatever the outcome.
                cx.emit(DataEvent::Open(NavPath::Trash));
            }
            (DataRequest::ResetAppSettings, DataAnswer::Done(Ok(()))) => self.page.confirming_all = false,
            (
                DataRequest::DeleteTypingDays { .. } | DataRequest::DeleteAllTyping { .. },
                DataAnswer::Done(result),
            ) => match result {
                Ok(()) => {
                    self.page.confirming_all = false;
                    self.page.confirming_days = false;
                    self.page.selected.clear();
                }
                // The confirmation stays, to try again or give up.
                Err(message) => self.page.error = Some(failure(message)),
            },
            (DataRequest::ExportTyping { .. }, DataAnswer::TypingExported(written)) => {
                self.page.typing_status = written.map(typing::Status::Exported);
            }
            (DataRequest::ExportTyping { .. }, DataAnswer::Done(Err(message))) => {
                self.page.typing_status = None;
                self.page.error = Some(failure(message));
            }
            (DataRequest::ImportTyping, DataAnswer::TypingImported(result)) => {
                self.page.typing_status = None;
                match result {
                    Some(Ok(import)) => {
                        if import.imported > 0 {
                            self.page.selected.clear();
                        }
                        self.page.typing_status = Some(typing::Status::Imported(import));
                    }
                    Some(Err(message)) => self.page.error = Some(failure(Some(message))),
                    None => {}
                }
            }
            (
                DataRequest::DeleteKeyboard(_)
                | DataRequest::ResetCloud(_)
                | DataRequest::DeleteCloudFile(_)
                | DataRequest::ResetAppSettings,
                DataAnswer::Done(Err(message)),
            ) => self.page.error = Some(failure(message)),
            _ => {}
        }
        cx.notify();
    }

    /// Sends `request` under a number of its own and returns the number.
    fn send(&mut self, request: DataRequest, cx: &mut Context<Self>) -> u64 {
        self.number += 1;
        cx.emit(DataEvent::Request { number: self.number, request });
        cx.notify();
        self.number
    }

    /// Sends a request the page waits for, one at a time.
    fn ask(&mut self, request: DataRequest, cx: &mut Context<Self>) {
        if self.page.waiting.is_some() {
            return;
        }
        self.page.error = None;
        self.page.post_error = None;
        let number = self.send(request.clone(), cx);
        self.page.waiting = Some((number, request));
    }

    fn busy(&self) -> bool {
        self.page.waiting.is_some()
    }

    fn start_rename(&mut self, id: String, label: String, window: &mut Window, cx: &mut Context<Self>) {
        let value = label.clone();
        let input = cx.new(|cx| InputState::new(window, cx).default_value(value));
        let events = cx.subscribe_in(&input, window, |this, _, event: &InputEvent, _, cx| {
            if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                this.commit_rename(cx);
            }
        });
        input.update(cx, |input, cx| input.focus(window, cx));
        self.page.rename = Some(Rename { id, before: label, input, _events: events });
        cx.notify();
    }

    fn commit_rename(&mut self, cx: &mut Context<Self>) {
        let Some(rename) = self.page.rename.take() else { return };
        let typed: String = rename.input.read(cx).value().chars().take(NAME_LIMIT).collect();
        let typed = typed.trim();
        // An emptied or unchanged name keeps the old one.
        if !typed.is_empty() && typed != rename.before {
            let label = typed.to_owned();
            if matches!(self.path, Some(NavPath::Hub { .. })) {
                self.ask(DataRequest::RenamePost { post: rename.id, title: label }, cx);
            } else if let Content::Favorites { kind, .. } = self.props.content {
                self.send(DataRequest::RenameFavorite { kind, id: rename.id, label }, cx);
            }
        }
        cx.notify();
    }

    /// A click that changes the window's state.
    fn click(
        cx: &mut Context<Self>,
        run: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
        cx.listener(move |this, _, window, cx| {
            run(this, window, cx);
            cx.notify();
        })
    }

    fn breadcrumb(&self, path: &NavPath, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let segments: Vec<String> = path
            .breadcrumb()
            .into_iter()
            .map(|segment| match segment {
                Segment::Key(key) => cx.t(&key).to_string(),
                Segment::Name(name) => name,
            })
            .collect();
        let palette = cx.palette();
        div()
            .id("data-nav-breadcrumb")
            .role(gpui_kit::Role::Label)
            .aria_label(SharedString::from(segments.join(" \u{203a} ")))
            .test_support()
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_between()
            .gap(space(2.))
            .px(space(5.))
            .pt(space(3.))
            .pb(space(2.))
            .text_size(TEXT_XS)
            .line_height(LINE_XS)
            .text_color(palette.content_muted)
            .child(div().flex().flex_wrap().min_w_0().children(segments.iter().enumerate().flat_map(
                |(i, text)| {
                    let arrow = (i > 0).then(|| div().mx(space(1.)).child("\u{203a}"));
                    arrow.into_iter().chain([div().child(SharedString::from(text.clone()))])
                },
            )))
            .children(path.uid().map(|uid| {
                div()
                    .flex_shrink_0()
                    .font_family(cx.theme().mono_font_family.clone())
                    .child(SharedString::from(uid.to_owned()))
            }))
    }
}

/// A page's scrolling part and the part that stays under it.
#[derive(Default)]
struct Shown {
    /// Over the scrolling part.
    head: Option<AnyElement>,
    body: Option<AnyElement>,
    footer: Option<AnyElement>,
}

impl From<AnyElement> for Shown {
    fn from(body: AnyElement) -> Self {
        Self { head: None, body: Some(body), footer: None }
    }
}

/// The text of a failure, which may come without a message.
fn failure(message: Option<String>) -> String {
    message.unwrap_or_else(|| "statusBar.sync.error".to_owned())
}

impl Render for DataDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = cx.palette();
        let title = cx.t("dataModal.title");
        let moving = self.moving.is_some();
        let entity = cx.entity();
        let close = move |_: &mut Window, cx: &mut App| {
            entity.update(cx, |_, cx| cx.emit(DataEvent::Close));
        };
        let shown = match self.path.clone() {
            None => Shown::default(),
            Some(path) => match &path {
                NavPath::Keyboard { uid, .. } => saves::view(self, uid, cx),
                NavPath::Typing { uid, .. } => typing::view(self, uid, None, cx),
                NavPath::DeviceTyping { uid, hash, .. } => typing::view(self, uid, Some(hash), cx),
                NavPath::Favorites(kind) => favorites::view(self, *kind, cx),
                NavPath::Application => application::view(self, cx).into(),
                NavPath::CloudData => cloud::view(self, cx).into(),
                NavPath::Trash => trash::view(self, cx).into(),
                NavPath::Hub { keyboard } => hub::view(self, keyboard, cx).into(),
            },
        };
        let breadcrumb = self.path.clone().map(|path| self.breadcrumb(&path, cx));
        // Each page keeps its own scroll position.
        let page = self.path.as_ref().map(|path| format!("{path:?}")).unwrap_or_default();
        let header_close = close.clone();
        let mut modal = Modal::new("data-modal", title.clone())
            .width(MODAL_DATA)
            .wide()
            .height(ModalHeight::AtMost(MODAL_DATA_MAX_HEIGHT, MODAL_HEIGHT_80VH))
            .bg(palette.surface_alt)
            .child(
                div().pb(space(2.)).child(
                    ModalHeader::new(title, "data-modal-close", move |window, cx| header_close(window, cx))
                        .closable(!moving),
                ),
            )
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_shrink_0()
                            .min_h_0()
                            .w(rem(220.))
                            .border_r_1()
                            .border_color(palette.edge)
                            .child(
                                ModalBody::new("data-nav")
                                    .px(space(0.))
                                    .pb(space(0.))
                                    .child(tree::view(self, cx)),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .min_h_0()
                            .children(breadcrumb)
                            .children(shown.head.map(|head| div().flex_shrink_0().px(space(5.)).child(head)))
                            .child(ModalBody::new("data-content").tab(page).children(shown.body))
                            .children(shown.footer.map(|footer| {
                                div().flex_shrink_0().px(space(5.)).pb(space(5.)).child(footer)
                            })),
                    ),
            );
        if moving {
            modal = modal.ignore_backdrop();
        } else {
            modal = modal.on_close(close);
        }
        modal
    }
}
