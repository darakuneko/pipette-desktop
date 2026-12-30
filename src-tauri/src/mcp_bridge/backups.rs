// SPDX-License-Identifier: GPL-2.0-or-later
//! The commands of the backups an MCP write saves before it changes a
//! keyboard (`pipette_services::mcp::backups`).

use pipette_services::mcp::backups::{self, BackupAnswer};

use crate::command_error::CommandError;

#[tauri::command]
pub async fn mcp_backup_save(
    user_data: tauri::State<'_, crate::UserDataDir>,
    uid: String,
    json: String,
    label: String,
) -> Result<BackupAnswer, CommandError> {
    Ok(backups::answer_save(user_data.0.clone(), uid, json, label).await)
}

#[tauri::command]
pub async fn mcp_backup_list(
    user_data: tauri::State<'_, crate::UserDataDir>,
    uid: String,
) -> Result<BackupAnswer, CommandError> {
    Ok(backups::answer_list(user_data.0.clone(), uid).await)
}

#[tauri::command]
pub async fn mcp_backup_load(
    user_data: tauri::State<'_, crate::UserDataDir>,
    uid: String,
    id: String,
) -> Result<BackupAnswer, CommandError> {
    Ok(backups::answer_load(user_data.0.clone(), uid, id).await)
}
