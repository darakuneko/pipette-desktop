// SPDX-License-Identifier: GPL-2.0-or-later
//! The run logs read so far, for Weak Spot Training's timings and the History
//! mistake ranking. The application reads what [`RunLogCache::next_fetch`]
//! asks and hands it back to [`RunLogCache::commit`].

use std::collections::{HashMap, HashSet};

use indexmap::IndexSet;

use crate::results::TypingTestResult;
use crate::run_log::RunKeystrokeLog;

/// The run ids the results name, in their order.
pub fn candidate_run_ids(results: &[TypingTestResult]) -> IndexSet<String> {
    results
        .iter()
        .filter_map(TypingTestResult::run_id)
        .filter(|id| !id.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Logs to read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FetchBatch {
    generation: u64,
    pub run_ids: Vec<String>,
}

#[derive(Debug, Clone, Default)]
pub struct RunLogCache {
    logs: HashMap<String, Option<RunKeystrokeLog>>,
    /// The ids that have a saved log; `None` while not read.
    available: Option<HashSet<String>>,
    generation: u64,
    refetch_all: bool,
}

impl RunLogCache {
    pub fn new() -> Self {
        Self::default()
    }

    /// The index of saved logs as read; an empty one when the read failed.
    /// Logs it does not list are dropped.
    pub fn set_index(&mut self, ids: impl IntoIterator<Item = String>) {
        self.available = Some(ids.into_iter().collect());
        self.keep_listed();
    }

    fn keep_listed(&mut self) {
        if let Some(available) = &self.available {
            self.logs.retain(|id, _| available.contains(id));
        }
    }

    /// Forgets the index until it is read again (another keyboard, a new
    /// result).
    pub fn clear_index(&mut self) {
        self.available = None;
    }

    /// A sync changed the keyboard's run logs: read the index and every log
    /// again. What is cached shows until then.
    pub fn sync_applied(&mut self) {
        self.generation += 1;
        self.refetch_all = true;
        self.available = None;
    }

    fn start_over(&mut self) {
        if self.refetch_all {
            self.refetch_all = false;
            self.logs.clear();
        }
    }

    /// The logs still to read for these ids, when the index is read.
    pub fn next_fetch(&mut self, candidates: &IndexSet<String>) -> Option<FetchBatch> {
        let available = self.available.as_ref()?;
        let run_ids: Vec<String> = candidates
            .iter()
            .filter(|id| available.contains(*id))
            .filter(|id| self.refetch_all || !self.logs.contains_key(*id))
            .cloned()
            .collect();
        if run_ids.is_empty() {
            self.start_over();
            return None;
        }
        Some(FetchBatch { generation: self.generation, run_ids })
    }

    /// Keeps the logs of a batch (`None` for one that could not be read). A
    /// batch from before a sync is dropped.
    pub fn commit(
        &mut self,
        batch: &FetchBatch,
        logs: impl IntoIterator<Item = (String, Option<RunKeystrokeLog>)>,
    ) {
        if batch.generation != self.generation {
            return;
        }
        self.start_over();
        self.logs.extend(logs);
        self.keep_listed();
    }

    /// The cached logs of these ids, without those the index no longer
    /// lists.
    pub fn view(&self, candidates: &IndexSet<String>) -> HashMap<String, RunKeystrokeLog> {
        candidates
            .iter()
            .filter(|id| self.available.as_ref().is_none_or(|a| a.contains(*id)))
            .filter_map(|id| Some((id.clone(), self.logs.get(id)?.clone()?)))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn log(run_id: &str, duration_ms: f64) -> RunKeystrokeLog {
        RunKeystrokeLog {
            run_id: run_id.to_owned(),
            uid: "kb".to_owned(),
            started_at: "2026-01-01T00:00:00.000Z".to_owned(),
            duration_ms,
            mode: "words".to_owned(),
            language: "english".to_owned(),
            char_correlation_unavailable: None,
            romaji_input: None,
            line_breaks: None,
            words: Vec::new(),
        }
    }

    fn ids(ids: &[&str]) -> IndexSet<String> {
        ids.iter().map(|&id| id.to_owned()).collect()
    }

    #[test]
    fn reads_each_indexed_log_once() {
        let mut cache = RunLogCache::new();
        let wanted = ids(&["a", "b", "c"]);
        assert_eq!(cache.next_fetch(&wanted), None);
        cache.set_index(["a".to_owned(), "b".to_owned()]);
        let batch = cache.next_fetch(&wanted).expect("a batch");
        assert_eq!(batch.run_ids, ["a", "b"]);
        cache.commit(&batch, [("a".to_owned(), Some(log("a", 1.0))), ("b".to_owned(), None)]);
        assert_eq!(cache.next_fetch(&wanted), None);
        assert_eq!(cache.view(&wanted).keys().collect::<Vec<_>>(), ["a"]);
    }

    #[test]
    fn a_sync_reads_everything_again_and_drops_older_batches() {
        let mut cache = RunLogCache::new();
        let wanted = ids(&["a"]);
        cache.set_index(["a".to_owned()]);
        let first = cache.next_fetch(&wanted).expect("a batch");
        cache.commit(&first, [("a".to_owned(), Some(log("a", 1.0)))]);
        cache.sync_applied();
        // The old log shows until the new one is in.
        assert_eq!(cache.view(&wanted)["a"].duration_ms, 1.0);
        assert_eq!(cache.next_fetch(&wanted), None);
        cache.set_index(["a".to_owned()]);
        let second = cache.next_fetch(&wanted).expect("a batch");
        cache.commit(&first, [("a".to_owned(), Some(log("a", 9.0)))]);
        assert_eq!(cache.view(&wanted)["a"].duration_ms, 1.0);
        cache.commit(&second, [("a".to_owned(), Some(log("a", 2.0)))]);
        assert_eq!(cache.view(&wanted)["a"].duration_ms, 2.0);
    }

    #[test]
    fn a_log_the_index_no_longer_lists_is_hidden() {
        let mut cache = RunLogCache::new();
        let wanted = ids(&["a"]);
        cache.set_index(["a".to_owned()]);
        let batch = cache.next_fetch(&wanted).expect("a batch");
        cache.commit(&batch, [("a".to_owned(), Some(log("a", 1.0)))]);
        cache.set_index(Vec::new());
        assert!(cache.view(&wanted).is_empty());
        assert!(cache.logs.is_empty());
    }

    #[test]
    fn only_listed_logs_are_held() {
        let mut cache = RunLogCache::new();
        let mut kept = 0;
        for run in 0..100 {
            // The index of a keyboard keeps its newest ten logs.
            let ids: Vec<String> = (run.max(9) - 9..=run).map(|n| n.to_string()).collect();
            cache.set_index(ids.clone());
            if let Some(batch) = cache.next_fetch(&ids.iter().cloned().collect()) {
                let logs = batch.run_ids.iter().map(|id| (id.clone(), Some(log(id, 1.0))));
                cache.commit(&batch, logs.collect::<Vec<_>>());
            }
            kept = cache.logs.len();
        }
        assert_eq!(kept, 10);
    }
}
