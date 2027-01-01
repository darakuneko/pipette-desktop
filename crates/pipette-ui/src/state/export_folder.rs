// SPDX-License-Identifier: GPL-2.0-or-later
//! Where files are exported to. Every dialog that asks for a place starts in the
//! folder of the last export, whichever it was of.
//!
//! The dialogs that open a file are left to the system, which remembers the
//! folder itself.

use std::path::{Path, PathBuf};

use gpui_kit::{App, AppContext as _, AsyncApp, PathPromptOptions, Task};

use super::AppState;

/// The setting: this computer's own, kept between starts.
const LAST_EXPORT_FOLDER: &str = "lastExportFolder";

/// The folder of the last export while it is there, or else the home folder.
async fn folder(cx: &mut AsyncApp) -> PathBuf {
    let last = cx.update(|cx| {
        let config = cx.try_global::<AppState>()?.config.read(cx);
        config.text(LAST_EXPORT_FOLDER).map(PathBuf::from)
    });
    // It may be on a drive that is slow to answer.
    let there = cx.background_spawn(async move { last.filter(|folder| folder.is_dir()) }).await;
    there.or_else(std::env::home_dir).unwrap_or_else(|| PathBuf::from("."))
}

fn remember(folder: &Path, cx: &mut App) {
    // One that is no text could not be read back.
    let Some(folder) = folder.to_str().filter(|folder| !folder.is_empty()) else { return };
    let Some(config) = cx.try_global::<AppState>().map(|state| state.config.clone()) else { return };
    if config.read(cx).text(LAST_EXPORT_FOLDER) != Some(folder) {
        config.update(cx, |config, cx| config.set(LAST_EXPORT_FOLDER, folder.into(), cx));
    }
}

/// Asks where to save a file, `name` being offered; `None` when the dialog was
/// closed without a place. The dialog asks before a file that exists is taken.
pub(crate) fn ask_for_file(name: String, cx: &App) -> Task<Result<Option<PathBuf>, String>> {
    cx.spawn(async move |cx| {
        let start = folder(cx).await;
        let chosen = cx.update(|cx| cx.prompt_for_new_path(&start, Some(&name)));
        let path = chosen.await.map_err(|err| err.to_string())?.map_err(|err| format!("{err:#}"))?;
        if let Some(folder) = path.as_deref().and_then(Path::parent) {
            cx.update(|cx| remember(folder, cx));
        }
        Ok(path)
    })
}

/// Asks for a folder to put files in; `None` when none was chosen.
pub(crate) fn ask_for_folder(cx: &App) -> Task<Result<Option<PathBuf>, String>> {
    cx.spawn(async move |cx| {
        let start = folder(cx).await;
        let chosen = cx.update(|cx| {
            // Elsewhere the system starts where a folder was last chosen.
            #[cfg(any(target_os = "linux", target_os = "freebsd"))]
            gpui_platform_linux::start_next_open_dialog_in(start);
            #[cfg(not(any(target_os = "linux", target_os = "freebsd")))]
            drop(start);
            cx.prompt_for_paths(PathPromptOptions {
                files: false,
                directories: true,
                multiple: false,
                prompt: None,
            })
        });
        let paths = chosen.await.map_err(|err| err.to_string())?.map_err(|err| format!("{err:#}"))?;
        let chosen = paths.and_then(|paths| paths.into_iter().next());
        if let Some(folder) = &chosen {
            cx.update(|cx| remember(folder, cx));
        }
        Ok(chosen)
    })
}
