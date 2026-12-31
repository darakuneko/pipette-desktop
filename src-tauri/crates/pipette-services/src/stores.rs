// SPDX-License-Identifier: GPL-2.0-or-later
//! The context every store works with (crates/pipette-keyboard-stores).

use std::path::Path;
use std::sync::Arc;

use pipette_entry_store::{SystemClock, WriteLocks};
use pipette_keyboard_stores::StoreContext;

/// The stores of `user_data` (the pack stores included), with the one set
/// of write locks of the process; `notify` is told each changed sync unit.
pub fn context(user_data: &Path, notify: Arc<dyn Fn(&str) + Send + Sync>) -> StoreContext {
    StoreContext::new(
        user_data,
        Arc::new(SystemClock),
        Arc::new(WriteLocks::new()),
        Arc::new(move |unit: &str| notify(unit)),
    )
}
