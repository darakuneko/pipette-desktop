// SPDX-License-Identifier: GPL-2.0-or-later
//! The question asked before a post is uploaded (useUploadConfirm.tsx):
//! whether it is public or private and, for a private one, how long its link
//! lasts. The window draws it over whatever asked.

use gpui_kit::{App, AppContext as _, Context, Entity, Global};

/// The lifetimes a private link can be given, in days.
pub const EXPIRY_DAYS: [u32; 7] = [1, 3, 7, 30, 60, 90, 180];
const DEFAULT_DAYS: u32 = 7;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Visibility {
    Public,
    Private,
}

/// What an upload was told to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Upload {
    Public,
    Private { days: u32 },
}

/// The open question.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Question {
    /// How the post that is updated is shown; `None` for a new one.
    pub current: Option<Visibility>,
    /// The post can only stay public.
    pub public_only: bool,
    pub chosen: Visibility,
    pub days: u32,
}

impl Question {
    /// Whether the answer gives the post another address: every update but
    /// public to public makes a new post.
    pub fn changes_address(&self) -> bool {
        self.current
            .is_some_and(|current| !(current == Visibility::Public && self.chosen == Visibility::Public))
    }
}

type Reply = Box<dyn FnOnce(Upload, &mut App)>;

struct Held(Entity<UploadConfirm>);

impl Global for Held {}

#[derive(Default)]
pub struct UploadConfirm {
    open: Option<(Question, Reply)>,
}

/// The one [`UploadConfirm`] of the app.
pub fn model(cx: &mut App) -> Entity<UploadConfirm> {
    if let Some(held) = cx.try_global::<Held>() {
        return held.0.clone();
    }
    let model = cx.new(|_| UploadConfirm::default());
    cx.set_global(Held(model.clone()));
    model
}

impl UploadConfirm {
    pub fn question(&self) -> Option<Question> {
        self.open.as_ref().map(|(question, _)| *question)
    }

    /// Asks about a new post, or about the update of one shown as `current`;
    /// `reply` is run when the user confirms. A question already open is
    /// dropped.
    pub fn ask(
        &mut self,
        current: Option<Visibility>,
        reply: impl FnOnce(Upload, &mut App) + 'static,
        cx: &mut Context<Self>,
    ) {
        let chosen = current.unwrap_or(Visibility::Public);
        let question = Question { current, public_only: false, chosen, days: DEFAULT_DAYS };
        self.open = Some((question, Box::new(reply)));
        cx.notify();
    }

    /// [`Self::ask`] about the update of a public post that is not to be made
    /// private.
    pub fn ask_public(&mut self, reply: impl FnOnce(Upload, &mut App) + 'static, cx: &mut Context<Self>) {
        self.ask(Some(Visibility::Public), reply, cx);
        if let Some((question, _)) = &mut self.open {
            question.public_only = true;
        }
    }

    pub fn choose(&mut self, visibility: Visibility, cx: &mut Context<Self>) {
        if let Some((question, _)) = &mut self.open {
            question.chosen = visibility;
            cx.notify();
        }
    }

    pub fn choose_days(&mut self, days: u32, cx: &mut Context<Self>) {
        if let Some((question, _)) = &mut self.open {
            question.days = days;
            cx.notify();
        }
    }

    pub fn cancel(&mut self, cx: &mut Context<Self>) {
        self.open = None;
        cx.notify();
    }

    pub fn confirm(&mut self, cx: &mut Context<Self>) {
        let Some((question, reply)) = self.open.take() else { return };
        let upload = match question.chosen {
            Visibility::Public => Upload::Public,
            Visibility::Private => Upload::Private { days: question.days },
        };
        cx.notify();
        cx.defer(move |cx| reply(upload, cx));
    }
}
