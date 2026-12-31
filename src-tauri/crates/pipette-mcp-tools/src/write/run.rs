// SPDX-License-Identifier: GPL-2.0-or-later
//! The steps every write takes: show what changes and wait for the user's
//! approval (auto approval answers at once), check nothing moved meanwhile,
//! unlock when needed, check again, save a backup, write, and report.
//!
//! The "before" the tool read when it was called is compared with a fresh
//! read when the write's turn comes, after the approval and after the unlock;
//! a difference refuses the write. A write whose request lists nothing
//! answers `{ changed: false }` without asking.
//!
//! Writes run one at a time. Each has [`DEADLINE`] from the moment it arrives
//! and stops when its caller cancels it, until the write starts: a started
//! write runs to its end (a half-applied restore is worse than a late one).
//! The deadline is a minute under the bridge's five minutes
//! (`pipette_mcp_wire::ToolKind::timeout`), so a write started just before it
//! still answers in time.
//!
//! The keyboard is the one of the connection that was open when the tool was
//! called; the session refuses its commands once another is open.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use pipette_services::mcp::backups;
use pipette_session::{ApplyError, Connection, KeyboardCommands, SetKeysOptions, Ticket};
use serde_json::{Map, Value, json};
use tokio::time::{Instant, sleep};

use super::{Act, Before, Plan};
use crate::args::as_args;
use crate::ports::{Cancel, Changed, Outcome};
use crate::shown::{Shown, require};
use crate::{McpTools, Result};

const DEADLINE: Duration = Duration::from_secs(4 * 60);
/// How often a wait looks at the keyboard and the caller.
const POLL: Duration = Duration::from_millis(100);
/// How long `set_layer_name` waits for the name to reach the settings file.
const LAYER_NAME_SAVE_TIMEOUT: Duration = Duration::from_secs(5);

const REJECTED: &str = "rejected by the user";
const SUPERSEDED: &str = "replaced by a newer request before the user answered";
const DISCONNECTED: &str = "the keyboard was disconnected before the user answered";
pub(crate) const CANCELLED: &str =
    "cancelled: the client stopped waiting or the time ran out; nothing was written";
const STALE: &str =
    "the values changed after the request was made; nothing was written. Read them again and retry";
pub(crate) const SWITCHED: &str =
    "the keyboard shown in Pipette changed while the write waited; nothing was written";
pub(crate) const QUITTING: &str = "Pipette is quitting; nothing was written";
const UNLOCK_CANCELLED: &str = "the unlock was cancelled: the client stopped waiting or the time ran out";
const UNLOCK_REFUSED: &str = "the user cancelled the unlock";
const UNLOCK_SWITCHED: &str =
    "the keyboard shown in Pipette changed while the write waited for the unlock; nothing was written";

fn refusal(outcome: Outcome) -> &'static str {
    match outcome {
        Outcome::Approved => "",
        Outcome::Rejected => REJECTED,
        Outcome::Superseded => SUPERSEDED,
        Outcome::Disconnected => DISCONNECTED,
        Outcome::Cancelled => CANCELLED,
    }
}

impl McpTools {
    /// Plans `tool` on the keyboard shown now, then takes it through the
    /// steps of a write.
    pub(crate) async fn write(&self, tool: &str, args: &Value, cancel: Cancel) -> Result<Value> {
        let cancel = cancel.within(DEADLINE);
        let shown = require(self.shown())?;
        let args = as_args(args)?;
        let plan = self.plan(tool, &args, &shown).await?;
        let _turn = self.writes.lock().await;
        self.run_plan(&shown, plan, &cancel).await.map(Value::Object)
    }

    /// Whether the keyboard the write is for is still the open one.
    pub(crate) fn still_shown(&self, at: &Shown) -> bool {
        self.shown().is_some_and(|s| s.snapshot.generation == at.snapshot.generation && s.uid == at.uid)
    }

    fn may_go_on(&self, cancel: &Cancel) -> Result<()> {
        if self.app.quitting() {
            Err(QUITTING.into())
        } else if cancel.is_cancelled() {
            Err(CANCELLED.into())
        } else {
            Ok(())
        }
    }

    fn check_shown(&self, at: &Shown, cancel: &Cancel) -> Result<()> {
        self.may_go_on(cancel)?;
        if self.still_shown(at) { Ok(()) } else { Err(SWITCHED.into()) }
    }

    fn read_before(&self, at: &Shown, plan: &Plan) -> Result<String> {
        match &plan.before {
            Before::Keyboard(read) => Ok(read(&require(self.shown()).map_err(|_| SWITCHED)?.keyboard)),
            Before::Fingers => self.finger_fingerprint(&at.uid),
        }
    }

    async fn check_unchanged(&self, at: &Shown, plan: &Plan, cancel: &Cancel) -> Result<()> {
        self.check_shown(at, cancel)?;
        // What was asked of the session before shows in its snapshot.
        let _ = self.session.flushed().await;
        let current = self.read_before(at, plan)?;
        // A switch or a cancel meanwhile is reported as such, not as a change
        // of the values.
        self.check_shown(at, cancel)?;
        if current == plan.seen { Ok(()) } else { Err(STALE.into()) }
    }

    /// Asks for the approval, and ends the wait when the keyboard goes away
    /// or the application begins to quit.
    async fn approval(&self, at: &Shown, plan: &Plan, cancel: &Cancel) -> Result<()> {
        let asked = cancel.child();
        let mut answer = self.app.approve(plan.request.clone(), at.device_name.clone(), asked.clone());
        let outcome = loop {
            tokio::select! {
                outcome = &mut answer => break outcome,
                () = sleep(POLL) => {
                    if self.app.quitting() {
                        asked.cancel();
                        return Err(QUITTING.into());
                    }
                    if matches!(self.session.snapshot().connection, Connection::Disconnected) {
                        asked.cancel();
                        return Err(DISCONNECTED.into());
                    }
                    if asked.is_cancelled() {
                        break Outcome::Cancelled;
                    }
                }
            }
        };
        if outcome == Outcome::Approved { Ok(()) } else { Err(refusal(outcome).into()) }
    }

    async fn run_plan(&self, at: &Shown, plan: Plan, cancel: &Cancel) -> Result<Map<String, Value>> {
        self.check_unchanged(at, &plan, cancel).await?;
        if !plan.has_changes {
            return Ok(super::summary(json!({ "changed": false })));
        }
        self.approval(at, &plan, cancel).await?;
        let done = self.approved(at, plan, cancel).await;
        self.app.approval_done();
        done
    }

    async fn approved(&self, at: &Shown, plan: Plan, cancel: &Cancel) -> Result<Map<String, Value>> {
        self.check_unchanged(at, &plan, cancel).await?;
        let snapshot = self.session.snapshot();
        let locked = snapshot.keyboard.as_ref().is_some_and(|k| !k.unlocked());
        // A keyboard in the middle of an unlock ignores every write and
        // echoes it back, which looks like a success.
        let unlocking = snapshot.unlock.is_some() && at.keyboard.vial_protocol() >= 0.0;
        if plan.unlock && locked || unlocking {
            self.wait_unlock(at, cancel).await?;
        }
        self.check_unchanged(at, &plan, cancel).await?;
        let mut backup_id = None;
        if plan.request.backup {
            backup_id = Some(self.back_up(at, plan.request.tool).await?);
            self.check_unchanged(at, &plan, cancel).await?;
        }
        self.may_go_on(cancel)?;
        self.execute(at, plan.act, cancel).await?;
        let mut answer = super::summary(json!({ "changed": true }));
        answer.extend(plan.summary);
        if let Some(id) = backup_id {
            answer.insert("backupId".into(), id.into());
        }
        Ok(answer)
    }

    async fn back_up(&self, at: &Shown, tool: &str) -> Result<String> {
        let keyboard = require(self.shown()).map_err(|_| SWITCHED)?.keyboard;
        let file = keyboard.data.serialize(&keyboard.table).to_value();
        let json = pipette_js_json::stringify(&file);
        let user_data = self.services.analytics.user_data().to_path_buf();
        let saved = backups::answer_save(user_data, at.uid.clone(), json, format!("MCP: {tool}")).await;
        match saved.entry {
            Some(entry) if saved.success => Ok(entry.id),
            _ => {
                let why = saved.error.unwrap_or_else(|| "unknown error".into());
                Err(format!("the backup could not be saved ({why}); nothing was written"))
            }
        }
    }

    /// Shows the unlock dialog and waits for the keyboard to be unlocked. A
    /// caller that stops waiting leaves the dialog: the keyboard ignores every
    /// other command until the sequence is over.
    async fn wait_unlock(&self, at: &Shown, cancel: &Cancel) -> Result<()> {
        self.session.on(&at.snapshot).request_unlock(false);
        let _ = self.session.flushed().await;
        loop {
            let snapshot = self.session.snapshot();
            if !self.still_shown(at) {
                return Err(UNLOCK_SWITCHED.into());
            }
            let unlocked = snapshot.keyboard.as_ref().is_some_and(|k| k.unlocked());
            if snapshot.unlock.is_none() {
                return if unlocked { Ok(()) } else { Err(UNLOCK_REFUSED.into()) };
            }
            if cancel.is_cancelled() || self.app.quitting() {
                return Err(UNLOCK_CANCELLED.into());
            }
            sleep(POLL).await;
        }
    }

    /// The commands on the keyboard of the write, with the flag that takes
    /// back one that still waits for an unlock.
    fn commands(&self, at: &Shown) -> (KeyboardCommands<'_>, Arc<AtomicBool>) {
        let stop = Arc::new(AtomicBool::new(false));
        (self.session.on(&at.snapshot).until(Arc::clone(&stop)), stop)
    }

    /// The answer of a command. One that waits behind an unlock when the
    /// caller stops waiting is not made; the unlock dialog stays.
    async fn settle<T>(&self, ticket: Ticket<T>, stop: &AtomicBool, cancel: &Cancel) -> Result<T> {
        let mut ticket = ticket;
        loop {
            tokio::select! {
                answer = &mut ticket => return answer.map_err(|e| e.to_string()),
                () = sleep(POLL) => {
                    let gone = cancel.is_cancelled() || self.app.quitting();
                    if gone && self.session.snapshot().unlock.is_some() {
                        stop.store(true, Ordering::SeqCst);
                        return Err(UNLOCK_CANCELLED.into());
                    }
                }
            }
        }
    }

    /// The writes of several places, stopped when the application quits, and
    /// the undo history dropped after them: its steps write old values without
    /// reading the keyboard, and a failed write may still have reached it.
    async fn write_places<T>(
        &self,
        at: &Shown,
        start: impl FnOnce(&KeyboardCommands<'_>, Arc<AtomicBool>) -> Ticket<T>,
        cancel: &Cancel,
    ) -> Result<T> {
        let (commands, stop) = self.commands(at);
        // Stops between two places; the flag of the commands only before the
        // first.
        let between = Arc::new(AtomicBool::new(false));
        let mut ticket = start(&commands, Arc::clone(&between));
        let written = loop {
            tokio::select! {
                answer = &mut ticket => break answer.map_err(|e| e.to_string()),
                () = sleep(POLL) => {
                    if self.app.quitting() {
                        between.store(true, Ordering::SeqCst);
                    }
                    let gone = cancel.is_cancelled() || self.app.quitting();
                    if gone && self.session.snapshot().unlock.is_some() {
                        stop.store(true, Ordering::SeqCst);
                        // Nothing was written, so the history stands.
                        return Err(UNLOCK_CANCELLED.into());
                    }
                }
            }
        };
        let _ = self.session.on(&at.snapshot).clear_history().await;
        written
    }

    async fn execute(&self, at: &Shown, act: Act, cancel: &Cancel) -> Result<()> {
        let (commands, stop) = self.commands(at);
        let failed = |e: pipette_session::EditError| e.to_string();
        match act {
            Act::Keys(writes) => {
                let count = writes.len();
                let start = |commands: &KeyboardCommands<'_>, between| {
                    commands.set_keys(writes, SetKeysOptions { record: false, stop: Some(between) })
                };
                self.write_places(at, start, cancel).await?.map_err(|err| {
                    format!(
                        "only {} of {count} keys were written ({}); see list_backups",
                        err.applied, err.cause
                    )
                })
            }
            Act::Encoder(write) => {
                let start = |commands: &KeyboardCommands<'_>, between| {
                    commands.set_encoders(vec![write], Some(between))
                };
                self.write_places(at, start, cancel).await?.map_err(|err| err.cause.to_string())
            }
            Act::LayerName { layer, name } => {
                let ticket = commands.set_layer_name(layer, name.clone());
                self.settle(ticket, &stop, cancel).await?.map_err(failed)?;
                self.confirm_layer_name(&at.uid, layer, &name).await
            }
            Act::Fingers(assignments) => self.save_fingers(&at.uid, assignments).await,
            Act::Entry { index, entry } => {
                self.settle(commands.set_entry(index, entry), &stop, cancel).await?.map_err(failed)
            }
            Act::LayoutOptions(packed) => {
                self.settle(commands.set_layout_options(packed), &stop, cancel).await?.map_err(failed)
            }
            Act::Macros { buffer, parsed } => {
                let ticket = commands.set_macros(buffer, Some(parsed));
                self.settle(ticket, &stop, cancel).await?.map_err(failed)
            }
            Act::Qmk { qsid, data } => {
                self.settle(commands.set_qmk_setting(qsid, data), &stop, cancel).await?.map_err(failed)
            }
            Act::Lighting(changes) => {
                for change in changes {
                    self.may_go_on(cancel)?;
                    self.settle(commands.set_lighting(change), &stop, cancel).await?.map_err(failed)?;
                }
                self.settle(commands.save_lighting(), &stop, cancel).await?.map_err(failed)?;
                self.app.changed(Changed::Lighting);
                Ok(())
            }
            Act::Restore { file, source } => {
                let ticket = commands.apply_file((*file).into());
                let size = at.keyboard.data.macro_buffer_size;
                let applied = self.settle(ticket, &stop, cancel).await?;
                applied.map(drop).map_err(|err| match err {
                    ApplyError::MacrosTooLarge(_) => source.macros_too_large(size),
                    ApplyError::RolledBack(_) => {
                        "the restore failed and the keyboard was put back as it was".into()
                    }
                    ApplyError::NotRolledBack(_) => {
                        "the restore failed part way; the keyboard may be partly changed (see list_backups)"
                            .into()
                    }
                    err => err.to_string(),
                })
            }
        }
    }

    /// Waits until the settings file holds the layer's name.
    async fn confirm_layer_name(&self, uid: &str, layer: usize, name: &str) -> Result<()> {
        let until = Instant::now() + LAYER_NAME_SAVE_TIMEOUT;
        loop {
            let saved = self.settings(uid).ok().and_then(|settings| match settings.get("layerNames") {
                Some(pipette_js_json::Value::Array(names)) => {
                    Some(names.get(layer).and_then(pipette_js_json::Value::as_str).unwrap_or("").to_owned())
                }
                _ => None,
            });
            if saved.unwrap_or_default() == name {
                return Ok(());
            }
            if Instant::now() >= until {
                return Err("the layer name is shown in Pipette but could not be confirmed saved".into());
            }
            sleep(POLL).await;
        }
    }
}
