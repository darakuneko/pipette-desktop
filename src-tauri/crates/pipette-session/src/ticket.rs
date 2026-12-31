// SPDX-License-Identifier: GPL-2.0-or-later
//! The result of a command: a [`Ticket`] the caller waits on or awaits, and
//! the [`Reply`] that fills it.
//!
//! The session's owner answers through an [`Outbox`], emptied once it has
//! published: whoever gets an answer then finds its effect in the snapshot.

use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::task::{Context, Poll, Waker};

/// The work was dropped before it answered: the session or the queue it ran
/// on is gone.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("The session is closed")]
pub struct Closed;

type Delivery = Box<dyn FnOnce() + Send>;

/// Answers held back until the state they belong to is published.
#[derive(Clone, Default)]
pub(crate) struct Outbox(Arc<Mutex<Vec<Delivery>>>);

impl Outbox {
    fn put(&self, delivery: Delivery) {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).push(delivery);
    }

    pub(crate) fn flush(&self) {
        let held = std::mem::take(&mut *self.0.lock().unwrap_or_else(PoisonError::into_inner));
        held.into_iter().for_each(|deliver| deliver());
    }
}

struct State<T> {
    value: Option<Result<T, Closed>>,
    done: bool,
    waker: Option<Waker>,
}

struct Slot<T> {
    state: Mutex<State<T>>,
    ready: Condvar,
}

impl<T> Slot<T> {
    fn lock(&self) -> MutexGuard<'_, State<T>> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn settle(&self, value: Result<T, Closed>) {
        let waker = {
            let mut state = self.lock();
            if state.done {
                return;
            }
            state.done = true;
            state.value = Some(value);
            state.waker.take()
        };
        self.ready.notify_all();
        if let Some(waker) = waker {
            waker.wake();
        }
    }
}

/// The receiving end: a future, and blocking calls for threads without an
/// executor.
pub struct Ticket<T>(Arc<Slot<T>>);

/// The sending end. Dropped unsent, the ticket answers [`Closed`].
pub struct Reply<T> {
    slot: Option<Arc<Slot<T>>>,
    outbox: Option<Outbox>,
}

/// A connected pair.
pub fn ticket<T>() -> (Reply<T>, Ticket<T>) {
    let state = State { value: None, done: false, waker: None };
    let slot = Arc::new(Slot { state: Mutex::new(state), ready: Condvar::new() });
    (Reply { slot: Some(Arc::clone(&slot)), outbox: None }, Ticket(slot))
}

/// A pair whose answer waits in `outbox`.
pub(crate) fn deferred<T>(outbox: &Outbox) -> (Reply<T>, Ticket<T>) {
    let (mut reply, result) = ticket();
    reply.outbox = Some(outbox.clone());
    (reply, result)
}

impl<T: Send + 'static> Reply<T> {
    pub fn send(mut self, value: T) {
        if let Some(outbox) = self.outbox.take() {
            // The waiting answer keeps the reply, so that dropping the outbox
            // unsent still settles the ticket.
            outbox.put(Box::new(move || self.send(value)));
        } else if let Some(slot) = self.slot.take() {
            slot.settle(Ok(value));
        }
    }

    /// The same reply, answering at once: for work outside the owner.
    pub(crate) fn immediate(mut self) -> Self {
        self.outbox = None;
        self
    }
}

impl<T> Drop for Reply<T> {
    fn drop(&mut self) {
        if let Some(slot) = self.slot.take() {
            slot.settle(Err(Closed));
        }
    }
}

impl<T> Ticket<T> {
    /// Blocks until the answer.
    pub fn wait(self) -> Result<T, Closed> {
        let mut state = self.0.lock();
        loop {
            if state.done {
                return state.value.take().unwrap_or(Err(Closed));
            }
            state = self.0.ready.wait(state).unwrap_or_else(PoisonError::into_inner);
        }
    }

    /// The answer, if there is one. It is given out once.
    pub fn try_take(&mut self) -> Option<Result<T, Closed>> {
        self.0.lock().value.take()
    }
}

impl<T> Future for Ticket<T> {
    type Output = Result<T, Closed>;

    fn poll(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Self::Output> {
        let mut state = self.0.lock();
        if state.done {
            return Poll::Ready(state.value.take().unwrap_or(Err(Closed)));
        }
        state.waker = Some(context.waker().clone());
        Poll::Pending
    }
}
