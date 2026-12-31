// SPDX-License-Identifier: GPL-2.0-or-later
//! The Google sign-in of the sync: its status, the sign-in through the
//! browser and the sign-out, on the services' account steps
//! (`pipette_services::sync::account`). A sign-in or sign-out keeps the
//! pending units with the account they were changed under.

use pipette_google_auth::AuthError;
use pipette_services::sync::account::SyncAccount;
use pipette_sync::account::AccountSwitchError;
use serde::Serialize;
use tauri::State;
use ts_rs::TS;

use super::SyncSecrets;
use super::result::SyncOperationResult;
use crate::command_error::CommandError;
use crate::shell::AuthBrowser;

/// `SyncAuthStatus` of src/shared/types/sync.ts, without the optional
/// `email`, which is never set.
#[derive(Debug, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct SyncAuthStatus {
    authenticated: bool,
}

impl From<Result<(), AuthError>> for SyncOperationResult {
    fn from(result: Result<(), AuthError>) -> Self {
        let Err(err) = result else { return Self::SUCCESS };
        let reason = match &err {
            AuthError::Switch(refusal) => {
                refusal.downcast_ref::<AccountSwitchError>().and_then(AccountSwitchError::reason)
            }
            _ => None,
        };
        Self::failure(err.to_string(), reason)
    }
}

impl From<Result<(), AccountSwitchError>> for SyncOperationResult {
    fn from(result: Result<(), AccountSwitchError>) -> Self {
        match result {
            Ok(()) => Self::SUCCESS,
            Err(err) => Self::failure(err.to_string(), err.reason()),
        }
    }
}

/// Whether the sync is signed in: Google tokens are stored and readable,
/// or the Hub test account is set.
#[tauri::command]
pub async fn sync_auth_status(sync: State<'_, SyncSecrets>) -> Result<SyncAuthStatus, CommandError> {
    Ok(SyncAuthStatus { authenticated: sync.auth.is_authenticated().await })
}

/// Signs in through the browser (`SyncAccount::sign_in`).
#[tauri::command]
pub async fn sync_auth_start(
    account: State<'_, SyncAccount>,
    browser: State<'_, AuthBrowser>,
) -> Result<SyncOperationResult, CommandError> {
    Ok(account.sign_in(browser.inner()).await.into())
}

/// Signs out (`SyncAccount::sign_out`).
#[tauri::command]
pub async fn sync_auth_sign_out(
    account: State<'_, SyncAccount>,
) -> Result<SyncOperationResult, CommandError> {
    Ok(account.sign_out().await.into())
}

#[cfg(test)]
mod tests {
    use pipette_sync::account::{ACCOUNT_SWITCH_BUSY_MESSAGE, SIGN_OUT_PASSWORD_CHANGING};

    use super::*;

    #[test]
    fn answers_as_wrap_ipc_does() {
        let json = |result: SyncOperationResult| serde_json::to_value(result).unwrap();
        assert_eq!(json(Ok::<(), AuthError>(()).into()), serde_json::json!({ "success": true }));
        assert_eq!(
            json(Err::<(), _>(AuthError::Switch(Box::new(AccountSwitchError::Busy))).into()),
            serde_json::json!({ "success": false, "error": ACCOUNT_SWITCH_BUSY_MESSAGE, "reason": "syncBusy" })
        );
        assert_eq!(
            json(Err::<(), _>(AuthError::TimedOut).into()),
            serde_json::json!({ "success": false, "error": "OAuth flow timed out" })
        );
        assert_eq!(
            json(Err::<(), _>(AccountSwitchError::PasswordChanging).into()),
            serde_json::json!({ "success": false, "error": SIGN_OUT_PASSWORD_CHANGING })
        );
        assert_eq!(
            json(Err::<(), _>(AccountSwitchError::Busy).into()),
            serde_json::json!({ "success": false, "error": ACCOUNT_SWITCH_BUSY_MESSAGE, "reason": "syncBusy" })
        );
    }
}
