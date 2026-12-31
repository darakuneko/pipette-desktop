// SPDX-License-Identifier: GPL-2.0-or-later
//! What each keyboard still owes: reports written to it and not answered. A
//! keyboard answers in the order asked, so while it owes any, the next answer
//! is not that of the next report.

use std::collections::HashMap;
use std::ffi::{CStr, CString};
use std::sync::{Mutex, MutexGuard, PoisonError};

use pipette_protocol::Report;

#[derive(Default)]
struct Keyboard {
    /// Reports written and not answered yet.
    count: u32,
    /// A report could not be written or an answer did not come: the count
    /// alone does not tell.
    unsure: bool,
    /// The question whether it has caught up that is open: its answer says so
    /// at once.
    question: Option<Report>,
    /// The questions in a row answered with a version and followed by quiet,
    /// while the count said more was to come.
    quiet_answers: u32,
    /// What it answers cannot be what it was sent: nothing more is written to
    /// it until it has been plugged in again.
    distrusted: bool,
}

/// By path, as that is where an answer arrives, whoever wrote the report.
#[derive(Default)]
pub(crate) struct Owed {
    keyboards: Mutex<HashMap<CString, Keyboard>>,
}

impl Owed {
    fn lock(&self) -> MutexGuard<'_, HashMap<CString, Keyboard>> {
        self.keyboards.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn with<R>(&self, path: &CStr, work: impl FnOnce(&mut Keyboard) -> R) -> R {
        work(self.lock().entry(path.to_owned()).or_default())
    }

    /// Whether the keyboard has to be asked before it is trusted again.
    pub(crate) fn behind(&self, path: &CStr) -> bool {
        self.with(path, |k| k.count > 0 || k.unsure || k.question.is_some())
    }

    /// The answers still to come.
    pub(crate) fn count(&self, path: &CStr) -> u32 {
        self.with(path, |k| k.count)
    }

    pub(crate) fn open_question(&self, path: &CStr) -> bool {
        self.with(path, |k| k.question.is_some())
    }

    pub(crate) fn wrote(&self, path: &CStr) {
        self.with(path, |k| k.count = k.count.saturating_add(1));
    }

    pub(crate) fn asked(&self, path: &CStr, question: Report) {
        self.wrote(path);
        self.with(path, |k| k.question = Some(question));
    }

    pub(crate) fn unsure(&self, path: &CStr) {
        self.with(path, |k| k.unsure = true);
    }

    /// Takes a report read from the keyboard. `true` when it answers the open
    /// question: everything written before it has then been answered.
    pub(crate) fn read(&self, path: &CStr, report: &Report) -> bool {
        self.with(path, |k| {
            // The firmware puts the version into bytes 1 and 2.
            let answers = k.question.is_some_and(|q| report[0] == q[0] && report[3..] == q[3..]);
            if answers {
                *k = Keyboard::default();
            } else {
                k.count = k.count.saturating_sub(1);
            }
            answers
        })
    }

    /// Counts one more question answered and followed by quiet though more
    /// was owed; gives how many there have been in a row.
    pub(crate) fn quiet_answer(&self, path: &CStr) -> u32 {
        self.with(path, |k| {
            k.quiet_answers += 1;
            k.quiet_answers
        })
    }

    /// A question was not answered that way: the row starts again.
    pub(crate) fn unanswered(&self, path: &CStr) {
        self.with(path, |k| k.quiet_answers = 0);
    }

    pub(crate) fn distrust(&self, path: &CStr) {
        self.with(path, |k| {
            k.distrusted = true;
            k.question = None;
        });
    }

    pub(crate) fn distrusted(&self, path: &CStr) -> bool {
        self.with(path, |k| k.distrusted)
    }

    /// The keyboard owes nothing more, or has gone.
    pub(crate) fn settled(&self, path: &CStr) {
        self.lock().remove(path);
    }

    /// Forgets the keyboards that are no longer listed: one plugged in again
    /// starts afresh.
    pub(crate) fn keep(&self, listed: &[&CStr]) {
        self.lock().retain(|path, _| listed.contains(&path.as_c_str()));
    }
}
