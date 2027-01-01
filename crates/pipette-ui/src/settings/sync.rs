// SPDX-License-Identifier: GPL-2.0-or-later
//! The Data tab's forms (useSettingsSync.ts, SettingsDataTab.tsx,
//! PasswordSection.tsx, use-password-change-status.ts): what is typed, which
//! request waits for its answer, and what is asked of the owner. What a
//! request does to the account, the password or Google Drive is the sync
//! service's to decide; the form only shows its answers.

use zeroize::Zeroizing;

/// The message a password that no longer opens Google Drive's check gives.
const PASSWORD_MISMATCH: &str = "sync.passwordMismatch";
/// The strength a new password needs.
const MIN_STRENGTH: u8 = 4;

/// A password on its way to the owner. It is zeroed when dropped and never
/// printed.
#[derive(Clone, PartialEq, Eq)]
pub struct Secret(Zeroizing<String>);

impl Secret {
    pub fn new(value: impl Into<String>) -> Self {
        Self(Zeroizing::new(value.into()))
    }

    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Secret(..)")
    }
}

/// Whether the stored password can be read on this machine.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StoredPassword {
    Readable,
    #[default]
    NoPasswordFile,
    DecryptFailed,
    KeystoreUnavailable,
}

/// The state of the sync as the status line shows it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SyncState {
    #[default]
    None,
    Pending,
    Syncing,
    Synced,
    Error,
    Partial,
}

impl SyncState {
    pub const fn id(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Pending => "pending",
            Self::Syncing => "syncing",
            Self::Synced => "synced",
            Self::Error => "error",
            Self::Partial => "partial",
        }
    }
}

/// The progress of the running sync.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Progress {
    /// Counts the progress events, so that each one is told from the last.
    pub seq: u64,
    pub message: Option<String>,
    pub sync_unit: Option<String>,
    pub current: Option<u32>,
    pub total: Option<u32>,
}

/// How the last whole sync ended.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LastResult {
    /// Counts the results.
    pub seq: u64,
    pub message: Option<String>,
    pub failed_units: Vec<String>,
    /// The time it ended, as `formatDate` writes it.
    pub time: Option<String>,
}

/// The steps of a password change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChangeStep {
    Locking,
    Reencrypting,
    Committing,
    Cleanup,
}

impl ChangeStep {
    pub const fn id(self) -> &'static str {
        match self {
            Self::Locking => "locking",
            Self::Reencrypting => "reencrypting",
            Self::Committing => "committing",
            Self::Cleanup => "cleanup",
        }
    }
}

/// This machine's unfinished password change.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum ChangeStatus {
    #[default]
    None,
    InProgress {
        /// Turning to the new password, or back to the old one.
        to_new: bool,
        step: ChangeStep,
        lock_lost: bool,
        /// The files neither password opens, as `(id, name)`.
        undecryptable: Vec<(String, String)>,
    },
    /// The state file cannot be read.
    Invalid,
    KeysUnavailable {
        to_new: bool,
        step: ChangeStep,
    },
}

/// A password change lock on Google Drive.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DriveLock {
    /// When it was taken, as `formatDate` writes it.
    pub started_at: Option<String>,
    pub own_machine: bool,
}

/// What the owner knows about the account and the sync.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SyncData {
    pub authenticated: bool,
    pub password: StoredPassword,
    /// Whether Drive's password check is being looked up.
    pub checking_remote: bool,
    /// Whether Drive has a password check, once known.
    pub has_remote_password: Option<bool>,
    /// The look-up failed.
    pub unavailable: bool,
    pub state: SyncState,
    pub progress: Option<Progress>,
    pub last_result: Option<LastResult>,
    /// Why sync cannot run, as `SyncCredentialFailureReason` names it.
    pub readiness: Option<&'static str>,
    pub auto_sync: bool,
    /// A newer app wrote to Drive, which stops the sync.
    pub format_update_required: bool,
    /// Turning Hub on is on, which signing out also turns off.
    pub hub_enabled: bool,
    pub change: ChangeStatus,
    /// Looked up only while this machine has no change of its own.
    pub lock: Option<DriveLock>,
}

impl SyncData {
    fn has_password(&self) -> bool {
        self.password == StoredPassword::Readable
    }
}

/// Which password form is open.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PasswordMode {
    #[default]
    Idle,
    Change,
    /// Entering a password changed on another machine.
    Reenter,
}

/// The strength of a typed password, from 0 to 4, and what to say about it.
pub use pipette_services::sync::password_strength::PasswordStrength as Strength;

/// A text to show: a text key, or a message of the service, which is looked up
/// as a key and shown as it is when there is none.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message(pub String);

impl From<&str> for Message {
    fn from(key: &str) -> Self {
        Self(key.to_owned())
    }
}

/// What the form asks of the owner.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SyncRequest {
    SignIn,
    SignOut,
    /// Turn Hub off, as the sign-out or its own switch asks.
    HubOff,
    /// Rate the typed password, and answer with the same `id`.
    CheckStrength {
        id: u64,
        password: Secret,
    },
    /// Set, change or replace the stored password, by `mode`.
    SavePassword {
        mode: PasswordMode,
        password: Secret,
    },
    RefreshPasswordStatus,
    RetryRemoteCheck,
    SetAutoSync(bool),
    /// Download the favorites and the connected keyboard, then upload both.
    SyncNow,
    Resume,
    Revert,
    Abandon,
    ReleaseLocks,
    DeleteUndecryptable(String),
}

/// Why a sign-in or sign-out did not happen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AccountFailure {
    /// Sync work kept running.
    Busy,
    /// The service's message, when it gave one.
    Other(Option<String>),
}

/// Why a password was not saved.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PasswordFailure {
    pub error: Option<String>,
    /// The `SyncCredentialFailureReason`, or `syncBusy`.
    pub reason: Option<String>,
}

/// The owner's answer to a request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SyncAnswer {
    SignedIn(Result<(), AccountFailure>),
    SignedOut(Result<(), AccountFailure>),
    Strength {
        id: u64,
        strength: Strength,
    },
    PasswordSaved(Result<(), PasswordFailure>),
    Synced,
    /// A change action ended; the failure's message, if it failed. The owner
    /// gives the new change status first.
    ChangeDone(Option<String>),
}

/// The step that takes a second press.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Confirming {
    SignOut,
    Abandon,
    Release,
    File(String),
}

#[derive(Clone, Debug, Default)]
pub struct SyncForm {
    pub mode: PasswordMode,
    password: Secret,
    pub strength: Option<Strength>,
    strength_id: u64,
    pub password_error: Option<Message>,
    change_mismatch: bool,
    /// The mismatch reports a saved password already answered.
    resolved_result: Option<u64>,
    resolved_progress: Option<u64>,
    /// A password is being saved, or a sync asked for runs.
    pub busy: bool,
    pub authenticating: bool,
    pub auth_error: Option<Message>,
    pub sign_out_error: Option<Message>,
    pub change_running: bool,
    pub change_error: Option<Message>,
    pub confirming: Option<Confirming>,
}

impl Default for Secret {
    fn default() -> Self {
        Self::new("")
    }
}

impl SyncForm {
    pub fn password(&self) -> &str {
        self.password.expose()
    }

    /// The stored password no longer opens Drive's password check.
    pub fn password_mismatch(&self, data: &SyncData) -> bool {
        let reported = |message: &Option<String>, seq: u64, resolved: Option<u64>| {
            message.as_deref() == Some(PASSWORD_MISMATCH) && resolved != Some(seq)
        };
        data.has_password()
            && (self.change_mismatch
                || data
                    .last_result
                    .as_ref()
                    .is_some_and(|r| reported(&r.message, r.seq, self.resolved_result))
                || data
                    .progress
                    .as_ref()
                    .is_some_and(|p| reported(&p.message, p.seq, self.resolved_progress)))
    }

    /// Nothing that syncs can be started.
    pub fn sync_disabled(&self, data: &SyncData) -> bool {
        self.busy
            || !data.authenticated
            || !data.has_password()
            || data.state == SyncState::Syncing
            || data.unavailable
    }

    pub fn can_save_password(&self, data: &SyncData) -> bool {
        let weak = self.mode != PasswordMode::Reenter
            && self.strength.as_ref().is_some_and(|s| s.score < MIN_STRENGTH);
        !self.password().is_empty() && !weak && !data.unavailable
    }

    /// Takes new data after `before`.
    pub fn follow(&mut self, before: &SyncData, data: &SyncData) {
        if before.authenticated != data.authenticated {
            if self.confirming == Some(Confirming::SignOut) {
                self.confirming = None;
            }
            self.sign_out_error = None;
        }
        // What was typed for another state of the stored password does not
        // stay in a field out of sight.
        if before.password != data.password && self.mode == PasswordMode::Idle && !self.busy {
            self.drop_typed();
        }
        self.give_way_to_change(data);
        let gone = match &self.confirming {
            Some(Confirming::Abandon) => !matches!(
                data.change,
                ChangeStatus::InProgress { .. }
                    | ChangeStatus::KeysUnavailable { .. }
                    | ChangeStatus::Invalid
            ),
            Some(Confirming::File(id)) => !matches!(&data.change,
                ChangeStatus::InProgress { undecryptable, .. } if undecryptable.iter().any(|(have, _)| have == id)),
            Some(Confirming::Release) => data.lock.is_none(),
            _ => false,
        };
        if gone {
            self.confirming = None;
        }
    }

    /// Whether a password change is being started from the form, which then
    /// stays until it is answered.
    pub fn saving_change(&self) -> bool {
        self.busy && self.mode == PasswordMode::Change
    }

    /// A change that stopped part-way takes the form's place; the form's error
    /// goes with it.
    fn give_way_to_change(&mut self, data: &SyncData) {
        if data.change != ChangeStatus::None && self.mode == PasswordMode::Change && !self.busy {
            self.change_error = self.password_error.clone();
            self.clear_password();
        }
    }

    fn drop_typed(&mut self) {
        self.password = Secret::default();
        self.strength = None;
        // A rating still on its way is of the dropped text.
        self.strength_id += 1;
    }

    pub fn clear_password(&mut self) {
        self.drop_typed();
        self.password_error = None;
        self.mode = PasswordMode::Idle;
    }

    pub fn start_change(&mut self) {
        self.change_error = None;
        self.clear_password();
        self.mode = PasswordMode::Change;
    }

    pub fn start_reenter(&mut self) {
        self.change_error = None;
        self.clear_password();
        self.mode = PasswordMode::Reenter;
    }

    pub fn type_password(&mut self, value: &str) -> Option<SyncRequest> {
        if value == self.password() {
            return None;
        }
        self.password = Secret::new(value);
        self.password_error = None;
        self.strength = None;
        self.strength_id += 1;
        (!value.is_empty())
            .then(|| SyncRequest::CheckStrength { id: self.strength_id, password: self.password.clone() })
    }

    pub fn save_password(&mut self) -> Option<SyncRequest> {
        if self.busy || self.password().is_empty() {
            return None;
        }
        let strong = self.strength.as_ref().is_some_and(|s| s.score >= MIN_STRENGTH);
        if self.mode != PasswordMode::Reenter && !strong {
            self.password_error = Some("sync.passwordTooWeak".into());
            return None;
        }
        self.busy = true;
        Some(SyncRequest::SavePassword { mode: self.mode, password: self.password.clone() })
    }

    pub fn sign_in(&mut self) -> Option<SyncRequest> {
        if self.authenticating {
            return None;
        }
        self.authenticating = true;
        self.auth_error = None;
        Some(SyncRequest::SignIn)
    }

    /// The second press of Disconnect.
    pub fn sign_out(&mut self) -> SyncRequest {
        self.confirming = None;
        self.sign_out_error = None;
        SyncRequest::SignOut
    }

    pub fn sync_now(&mut self) -> Option<SyncRequest> {
        if self.busy {
            return None;
        }
        self.busy = true;
        Some(SyncRequest::SyncNow)
    }

    /// The auto sync switch; turning it on also syncs once.
    pub fn toggle_auto_sync(&mut self, data: &SyncData) -> Vec<SyncRequest> {
        let on = !data.auto_sync;
        let mut requests = vec![SyncRequest::SetAutoSync(on)];
        if on && data.authenticated && data.has_password() {
            requests.extend(self.sync_now());
        }
        requests
    }

    /// Starts an action on the unfinished change or the lock.
    pub fn change_action(&mut self, request: SyncRequest) -> Option<SyncRequest> {
        if self.change_running {
            return None;
        }
        self.change_running = true;
        self.change_error = None;
        Some(request)
    }

    /// Takes the owner's answer, and asks what follows from it.
    pub fn answer(&mut self, answer: SyncAnswer, data: &SyncData) -> Vec<SyncRequest> {
        match answer {
            SyncAnswer::SignedIn(result) => {
                self.authenticating = false;
                self.auth_error = match result {
                    Ok(()) => None,
                    Err(AccountFailure::Busy) => Some("sync.signInBusy".into()),
                    Err(AccountFailure::Other(message)) => Some(
                        message.filter(|m| !m.is_empty()).map_or_else(|| "sync.authFailed".into(), Message),
                    ),
                };
            }
            // Hub stays on when the sign-out is refused: the account is still
            // signed in.
            SyncAnswer::SignedOut(Ok(())) => return vec![SyncRequest::HubOff],
            SyncAnswer::SignedOut(Err(failure)) => {
                self.sign_out_error = Some(match failure {
                    AccountFailure::Busy => "sync.signOutBusy".into(),
                    AccountFailure::Other(message) => {
                        message.map_or_else(|| "sync.authFailed".into(), Message)
                    }
                });
            }
            SyncAnswer::Strength { id, strength } => {
                if id == self.strength_id {
                    self.strength = Some(strength);
                }
            }
            SyncAnswer::PasswordSaved(Ok(())) => {
                // A saved password matches Drive: every mismatch reported so
                // far is answered.
                self.resolved_result = data.last_result.as_ref().map(|r| r.seq);
                self.resolved_progress = data.progress.as_ref().map(|p| p.seq);
                self.change_mismatch = false;
                let reentered = self.mode == PasswordMode::Reenter;
                self.clear_password();
                self.busy = false;
                if reentered {
                    return self.sync_now().into_iter().collect();
                }
            }
            SyncAnswer::PasswordSaved(Err(failure)) => {
                self.busy = false;
                if self.mode == PasswordMode::Change && failure.error.as_deref() == Some(PASSWORD_MISMATCH) {
                    self.change_mismatch = true;
                }
                // `syncBusy` only comes from a sign-in or sign-out.
                self.password_error = Some(match failure.reason.filter(|r| r != "syncBusy") {
                    Some(reason) => Message(format!("sync.changePasswordError.{reason}")),
                    None => failure.error.map_or_else(|| "sync.passwordSetFailed".into(), Message),
                });
                // The stored password's row takes the field's place.
                if self.mode == PasswordMode::Idle && data.password == StoredPassword::Readable {
                    self.drop_typed();
                }
                self.give_way_to_change(data);
            }
            SyncAnswer::Synced => self.busy = false,
            SyncAnswer::ChangeDone(failure) => {
                self.change_running = false;
                if failure.is_none() {
                    self.confirming = None;
                }
                self.change_error = failure.map(Message);
            }
        }
        Vec::new()
    }
}
