// SPDX-License-Identifier: GPL-2.0-or-later
//! Applying a keyboard file, with its rollback (`applyVilFile` of
//! `useKeyboardPersistence.ts`).

use pipette_keyboard_data::apply::{
    ApplyError as PlanError, ApplyPlan, DeviceWrite, LayoutFile, Skipped, needs_unlock, plan_apply_vil_file,
};
use pipette_vial::{Protocol, ProtocolError};

use super::link::Link;
use super::unlock::Needs;
use super::{Core, EditError};
use crate::ticket::Reply;

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ApplyError {
    /// Nothing was written.
    #[error(transparent)]
    NotStarted(#[from] EditError),
    /// The file cannot be read as this keyboard's; nothing was written.
    #[error("{0}")]
    Plan(String),
    /// The file's macros do not fit in the keyboard's macro memory; nothing
    /// was written.
    #[error("{0}")]
    MacrosTooLarge(String),
    /// A write failed and the keyboard was put back.
    #[error("The file could not be applied and the keyboard was restored: {0}")]
    RolledBack(String),
    /// A write failed and so did putting back: the keyboard and the screen
    /// may disagree.
    #[error("The file could not be applied and the keyboard may be partly changed: {0}")]
    NotRolledBack(String),
}

impl ApplyError {
    /// The translation key.
    pub fn key(&self) -> &'static str {
        match self {
            Self::RolledBack(_) => "error.applyRolledBack",
            Self::NotRolledBack(_) => "error.applyNotRolledBack",
            Self::MacrosTooLarge(_) => "error.macrosTooLarge",
            Self::NotStarted(_) | Self::Plan(_) => "error.loadFailed",
        }
    }
}

/// What a file that was applied, or would be, does not bring over.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Applied {
    /// What of the file the keyboard cannot take, which keeps its value.
    pub skipped: Vec<Skipped>,
    /// Macros written without the text characters a macro cannot type.
    pub text_left_out: Vec<usize>,
    /// The file names no Vial protocol a keyboard reports: its numbers were
    /// taken as this keyboard's.
    pub unknown_protocol: bool,
    /// The file is of a keyboard with another uid.
    pub other_keyboard: bool,
}

fn report(plan: &ApplyPlan) -> Applied {
    Applied {
        skipped: plan.skipped.clone(),
        text_left_out: plan.text_left_out.clone(),
        unknown_protocol: plan.unknown_protocol,
        other_keyboard: plan.other_keyboard,
    }
}

fn write_one(p: &Protocol<Link>, write: &DeviceWrite) -> Result<(), ProtocolError> {
    match write {
        DeviceWrite::Keycode { layer, row, col, keycode } => p.set_keycode(*layer, *row, *col, *keycode),
        DeviceWrite::Encoder { layer, index, direction, keycode } => {
            p.set_encoder(*layer, *index, *direction, *keycode)
        }
        DeviceWrite::MacroBuffer(bytes) => p.set_macro_buffer(bytes),
        DeviceWrite::LayoutOptions(options) => p.set_layout_options(*options),
        DeviceWrite::TapDance { index, entry } => p.set_tap_dance(*index, entry),
        DeviceWrite::Combo { index, entry } => p.set_combo(*index, entry),
        DeviceWrite::KeyOverride { index, entry } => p.set_key_override(*index, entry),
        DeviceWrite::AltRepeatKey { index, entry } => p.set_alt_repeat_key(*index, entry),
        DeviceWrite::QmkSetting { qsid, data } => p.qmk_settings_set(*qsid, data),
    }
}

impl Core {
    fn write_all(&self, writes: &[DeviceWrite]) -> Result<(), EditError> {
        for write in writes {
            self.send(|p| write_one(p, write))?;
        }
        Ok(())
    }

    /// The plan of `file` for the keyboard as it is now.
    fn plan(&self, file: &LayoutFile) -> Result<ApplyPlan, ApplyError> {
        let keyboard = self.keyboard.as_ref().ok_or(EditError::NotConnected)?;
        plan_apply_vil_file(file, &keyboard.data, &keyboard.table).map_err(|err| match err {
            PlanError::MacrosTooLong { .. } => ApplyError::MacrosTooLarge(err.to_string()),
            PlanError::Data(_) => ApplyError::Plan(err.to_string()),
        })
    }

    /// What applying `file` would not bring over. Writes nothing.
    pub(crate) fn preview_file(&mut self, file: &LayoutFile, reply: Reply<Result<Applied, ApplyError>>) {
        reply.send(self.plan(file).map(|plan| report(&plan)));
    }

    /// Writes a file to the open keyboard. A locked keyboard is unlocked
    /// first, and the writes and their rollback are planned only then, from
    /// the state the keyboard is in at that moment.
    pub(crate) fn apply_file(&mut self, file: LayoutFile, reply: Reply<Result<Applied, ApplyError>>) {
        // A file that cannot be applied asks for no unlock. What is written
        // is planned again at its turn.
        if let Err(err) = self.plan(&file) {
            reply.send(Err(err));
            return;
        }
        let needs =
            |core: &Core| Needs::unlock_if(core.keyboard.as_ref().is_some_and(|k| needs_unlock(&k.data)));
        self.submit_unlocked(needs, false, move |core, gate| {
            let result = gate.map_err(ApplyError::from).and_then(|()| core.apply_now(&file));
            reply.send(result);
        });
    }

    fn apply_now(&mut self, file: &LayoutFile) -> Result<Applied, ApplyError> {
        let plan = self.plan(file)?;
        if let Err(err) = self.write_all(&plan.writes) {
            log::error!("Applying a file failed: {err}");
            let Err(rollback) = self.write_all(&plan.rollback) else {
                return Err(ApplyError::RolledBack(err.to_string()));
            };
            log::error!("The rollback failed: {rollback}");
            self.restored();
            return Err(ApplyError::NotRolledBack(err.to_string()));
        }
        let applied = report(&plan);
        let names = plan.layer_names;
        let keyboard = self.keyboard_mut().ok_or(EditError::NotConnected)?;
        keyboard.data = plan.state;
        let uid = keyboard.uid();
        // A file's names are the file's, not the keyboard's.
        if let Some(names) = names
            && self.live()
            && self.settings().is_some_and(|s| s.uid == uid)
        {
            let list = names.into_iter().map(pipette_js_json::Value::String).collect();
            self.set_setting("layerNames", pipette_js_json::Value::Array(list));
        }
        self.keymap_changed();
        self.restored();
        Ok(applied)
    }

    /// The keyboard may differ from what the history and an open apply dialog
    /// were made of.
    fn restored(&mut self) {
        self.restore_seq += 1;
        self.history.clear();
        self.dirty = true;
    }
}
