// SPDX-License-Identifier: GPL-2.0-or-later
//! What the screen asks of the application's services: the word lists and
//! sentence packs, the imported texts and every keyboard's results. The
//! answers are the values the stores give.

use std::future::Future;
use std::pin::Pin;

use std::path::PathBuf;

use pipette_js_json::Value;
use pipette_typing_test::heatmap::HeatmapCells;

/// An answer that comes later.
pub type Answer<T> = Pin<Box<dyn Future<Output = T> + Send>>;

/// The dataset providers.
pub const MONKEYTYPE: &str = "monkeytype";
pub const TATOEBA: &str = "tatoeba";
pub const AOZORA: &str = "aozora";

/// The services. Failures that the screen only reports are `false` or
/// [`Err`]; the implementation logs them.
pub trait TypingServices: Send + Sync {
    /// The packs of `provider`, or its catalog, each with its `status`.
    fn packs(&self, provider: &'static str) -> Answer<Result<Vec<Value>, ()>>;

    /// A downloaded pack, `None` when it is not.
    fn pack(&self, provider: &'static str, name: String) -> Answer<Result<Option<Value>, ()>>;

    fn download_pack(&self, provider: &'static str, name: String) -> Answer<bool>;

    fn delete_pack(&self, provider: &'static str, name: String) -> Answer<bool>;

    /// Whether the Hub has a newer dataset.
    fn update_available(&self, provider: &'static str) -> Answer<bool>;

    /// Takes the newer dataset; whether anything changed.
    fn update_dataset(&self, provider: &'static str) -> Answer<bool>;

    /// The imported texts' metas.
    fn texts(&self) -> Answer<Result<Vec<Value>, ()>>;

    /// An imported text as `{meta, data}`, `None` when there is none.
    fn text(&self, id: String) -> Answer<Result<Option<Value>, ()>>;

    fn delete_text(&self, id: String) -> Answer<bool>;

    /// Imports the text file the user chose.
    fn import_text(&self, path: PathBuf) -> Answer<Value>;

    /// Saves the import held for a name that is taken.
    fn confirm_import(&self) -> Answer<Value>;

    /// Downloads a work of the Aozora catalog into the texts: `{success,
    /// meta?, errorCode?, error?}`.
    fn import_aozora(&self, work_id: String) -> Answer<Value>;

    /// Every keyboard's saved results, each with its `keyboardName`.
    fn all_results(&self) -> Answer<Vec<Value>>;

    /// The ids of the runs of a keyboard that have a saved keystroke log.
    fn run_log_ids(&self, uid: String) -> Answer<Result<Vec<String>, ()>>;

    /// A saved run log, `None` when there is none.
    fn run_log(&self, uid: String, run_id: String) -> Answer<Result<Option<Value>, ()>>;

    /// Writes the CSV `content` to the file the user chose.
    fn export_csv(&self, path: PathBuf, content: String) -> Answer<bool>;

    /// The presses of a layer since `since_ms` on the wall clock, by
    /// `"row,col"`.
    fn matrix_heatmap(&self, uid: String, layer: u32, since_ms: f64) -> Answer<Result<HeatmapCells, ()>>;
}
