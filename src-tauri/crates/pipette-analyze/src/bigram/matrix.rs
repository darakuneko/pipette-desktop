// SPDX-License-Identifier: GPL-2.0-or-later
//! The most frequent keys as both axes of a matrix of pairs.

use indexmap::IndexMap;
use serde::Serialize;

use super::{BigramEntry, HistTotal, parse_bigram_id};

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct BigramMatrix {
    pub keys: Vec<i64>,
    /// `cells[from][to]`, `None` for a pair never typed.
    pub cells: Vec<Vec<Option<HistTotal>>>,
}

/// The `top_n` keycodes by the pairs they are in, on either side, and the
/// pairs between them.
pub fn aggregate_key_matrix(entries: &[BigramEntry], top_n: usize) -> BigramMatrix {
    if entries.is_empty() || top_n == 0 {
        return BigramMatrix::default();
    }
    let mut totals: IndexMap<i64, f64> = IndexMap::new();
    let mut parsed = Vec::new();
    for entry in entries {
        let Some((prev, curr)) = parse_bigram_id(&entry.ngram_id) else { continue };
        parsed.push((prev, curr, entry));
        *totals.entry(prev).or_insert(0.0) += entry.count;
        *totals.entry(curr).or_insert(0.0) += entry.count;
    }
    let mut ranked: Vec<(i64, f64)> = totals.into_iter().collect();
    ranked.sort_by(|a, b| pipette_stats::js::compare(b.1, a.1).then(a.0.cmp(&b.0)));
    let keys: Vec<i64> = ranked.into_iter().take(top_n).map(|(k, _)| k).collect();
    let index = |code: i64| keys.iter().position(|&k| k == code);
    let mut cells: Vec<Vec<Option<HistTotal>>> = vec![vec![None; keys.len()]; keys.len()];
    for (prev, curr, entry) in parsed {
        let (Some(i), Some(j)) = (index(prev), index(curr)) else { continue };
        cells[i][j].get_or_insert_with(HistTotal::default).add(entry.count, &entry.hist);
    }
    BigramMatrix { keys, cells }
}
