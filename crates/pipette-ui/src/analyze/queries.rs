// SPDX-License-Identifier: GPL-2.0-or-later
//! The answers the screen holds: a query is sent once while it is running or
//! its answer is held, and an answer that is no longer awaited is dropped.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use gpui_kit::Task;

use super::ports::{Data, Query};

/// The answers kept beyond the ones shown, so that going back to a view reads
/// nothing again.
const KEPT: usize = 12;

enum Slot {
    /// Dropping the task drops the answer.
    Running(#[allow(dead_code, reason = "held to be dropped")] Task<()>),
    Ready(Arc<Data>),
    Failed(String),
}

#[derive(Default)]
pub struct Queries {
    slots: HashMap<Query, Slot>,
    /// The queries with a slot, the longest unused first.
    used: Vec<Query>,
}

impl Queries {
    /// Makes the held queries fit `wanted`: a running one that is not wanted
    /// is given up, old answers are let go, and each wanted query that is not
    /// held is started with `send`.
    pub fn ensure(&mut self, wanted: &[Query], mut send: impl FnMut(Query) -> Task<()>) {
        let shown: HashSet<&Query> = wanted.iter().collect();
        self.slots.retain(|query, slot| !matches!(slot, Slot::Running(_)) || shown.contains(query));
        let slots = &self.slots;
        self.used.retain(|query| slots.contains_key(query) && !shown.contains(query));
        let surplus = self.used.len().saturating_sub(KEPT);
        for old in self.used.drain(..surplus) {
            self.slots.remove(&old);
        }
        for query in wanted {
            if !self.slots.contains_key(query) {
                self.slots.insert(query.clone(), Slot::Running(send(query.clone())));
            }
            if !self.used.contains(query) {
                self.used.push(query.clone());
            }
        }
    }

    /// Takes the answer of `query`; `false` when it is no longer awaited.
    pub fn finish(&mut self, query: &Query, answer: Result<Data, String>) -> bool {
        let Some(slot @ Slot::Running(_)) = self.slots.get_mut(query) else { return false };
        *slot = match answer {
            Ok(data) => Slot::Ready(Arc::new(data)),
            Err(err) => Slot::Failed(err),
        };
        true
    }

    pub fn get(&self, query: &Query) -> Option<&Arc<Data>> {
        match self.slots.get(query) {
            Some(Slot::Ready(data)) => Some(data),
            _ => None,
        }
    }

    /// Why `query` could not be answered.
    pub fn error(&self, query: &Query) -> Option<&str> {
        match self.slots.get(query) {
            Some(Slot::Failed(err)) => Some(err),
            _ => None,
        }
    }

    /// Forgets the answers `of` picks, so that they are asked again.
    pub fn forget(&mut self, of: impl Fn(&Query) -> bool) {
        self.slots.retain(|query, _| !of(query));
        self.used.retain(|query| !of(query));
    }

    /// Whether `query` is running or answered.
    pub fn has(&self, query: &Query) -> bool {
        self.slots.contains_key(query)
    }

    pub fn is_running(&self, query: &Query) -> bool {
        matches!(self.slots.get(query), Some(Slot::Running(_)))
    }

    /// Puts `data` in place of the held answer of `query`, as after a change
    /// the screen itself made.
    pub fn replace(&mut self, query: &Query, data: Data) {
        if let Some(slot) = self.slots.get_mut(query) {
            *slot = Slot::Ready(Arc::new(data));
        }
    }

    /// Forgets every answer and every read under way: the data has changed.
    pub fn clear(&mut self) {
        self.slots.clear();
        self.used.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn daily(uid: &str) -> Query {
        Query::Devices { uid: uid.to_owned() }
    }

    fn ensure(queries: &mut Queries, wanted: &[Query]) -> Vec<Query> {
        let mut sent = Vec::new();
        queries.ensure(wanted, |query| {
            sent.push(query);
            Task::ready(())
        });
        sent
    }

    #[test]
    fn a_query_is_sent_once() {
        let mut queries = Queries::default();
        assert_eq!(ensure(&mut queries, &[daily("a"), daily("a")]), [daily("a")]);
        assert!(ensure(&mut queries, &[daily("a")]).is_empty());
        assert!(queries.finish(&daily("a"), Ok(Data::Snapshots(Vec::new()))));
        assert!(ensure(&mut queries, &[daily("a")]).is_empty());
        assert!(ensure(&mut queries, &[daily("b")]) == [daily("b")]);
        assert!(ensure(&mut queries, &[daily("a")]).is_empty());
    }

    #[test]
    fn an_answer_no_longer_awaited_is_dropped() {
        let mut queries = Queries::default();
        ensure(&mut queries, &[daily("a")]);
        ensure(&mut queries, &[daily("b")]);
        assert!(!queries.finish(&daily("a"), Ok(Data::Snapshots(Vec::new()))));
        assert!(queries.get(&daily("a")).is_none());
        assert_eq!(ensure(&mut queries, &[daily("a")]), [daily("a")]);
    }

    #[test]
    fn a_failure_is_kept_until_the_data_changes() {
        let mut queries = Queries::default();
        ensure(&mut queries, &[daily("a")]);
        queries.finish(&daily("a"), Err("broken".to_owned()));
        assert_eq!(queries.error(&daily("a")), Some("broken"));
        assert!(ensure(&mut queries, &[daily("a")]).is_empty());
        queries.clear();
        assert_eq!(ensure(&mut queries, &[daily("a")]), [daily("a")]);
    }

    #[test]
    fn old_answers_are_let_go() {
        let mut queries = Queries::default();
        for i in 0..=KEPT + 1 {
            let query = daily(&i.to_string());
            ensure(&mut queries, std::slice::from_ref(&query));
            queries.finish(&query, Ok(Data::Snapshots(Vec::new())));
        }
        assert!(queries.get(&daily("0")).is_none());
        assert!(queries.get(&daily("1")).is_some());
    }
}
