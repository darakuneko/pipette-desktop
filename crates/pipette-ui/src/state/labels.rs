// SPDX-License-Identifier: GPL-2.0-or-later
//! The Key Labels: the installed legend packs, and each one read when it is
//! first asked for (`useKeyLabels` and `useKeyLabelLookup`).

use std::collections::HashMap;
use std::sync::Arc;

use gpui_kit::{App, AppContext as _, Context, Entity};
use indexmap::IndexMap;
use pipette_js_json::{JsString, Value};
use pipette_keyboard_stores::{QWERTY_ENTRY_ID, StoreContext, get_key_label, list_key_labels};
use pipette_keycodes::{KeycodeTable, KeymapRewriteTable, build_keymap_rewrite_table};

use super::packs::{ListProblem, PackKind};
use crate::picker::labels::KeyLabels;

/// The layout whose legends are the keycodes' own.
pub const QWERTY_LAYOUT: &str = QWERTY_ENTRY_ID;

/// One installed pack.
#[derive(Debug, PartialEq, Eq)]
pub struct LabelPack {
    pub name: String,
    pub labels: KeyLabels,
    /// The rewrite the map stands for, when it only exchanges QWERTY keys.
    rewrite: Option<KeymapRewriteTable>,
    /// The author marks the map as one to write to the keymap
    /// (`keymapApplicable`).
    applicable: bool,
}

impl LabelPack {
    /// What writing the pack to the keymap changes, when it can be
    /// (`isKeymapWritable`); its legends then show what a rewrite would type.
    pub fn writable(&self) -> Option<&KeymapRewriteTable> {
        self.rewrite.as_ref().filter(|table| self.applicable && !table.is_empty())
    }

    /// The legends the key picker takes: none for a map that only exchanges
    /// keys, whose characters the picker shows already.
    pub fn picker_labels(&self) -> Option<&KeyLabels> {
        self.rewrite.is_none().then_some(&self.labels)
    }
}

/// One entry of the footer's keyboard layout select.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LayoutChoice {
    pub id: String,
    pub name: String,
}

pub struct LabelsModel {
    stores: StoreContext,
    choices: Vec<LayoutChoice>,
    /// The list cannot be used.
    problem: ListProblem,
    /// `None` for an id that has no pack.
    packs: HashMap<String, Option<Arc<LabelPack>>>,
    revision: u64,
}

fn list(stores: &StoreContext) -> Vec<LayoutChoice> {
    let entries = list_key_labels(stores, false).unwrap_or_else(|err| {
        log::warn!("The key labels could not be listed: {err:?}");
        Vec::new()
    });
    let text = |value: Option<&Value>| value.and_then(Value::as_str).map(str::to_owned);
    let mut choices: Vec<LayoutChoice> = entries
        .iter()
        .filter_map(|entry| Some(LayoutChoice { id: text(entry.get("id"))?, name: text(entry.get("name"))? }))
        .collect();
    if !choices.iter().any(|choice| choice.id == QWERTY_LAYOUT) {
        choices.push(LayoutChoice { id: QWERTY_LAYOUT.to_owned(), name: "QWERTY".to_owned() });
    }
    choices
}

fn string_map(value: Option<&Value>) -> HashMap<String, String> {
    let Some(Value::Object(map)) = value else { return HashMap::new() };
    map.iter()
        .filter_map(|(key, value)| Some((key.as_str()?.to_owned(), value.as_str()?.to_owned())))
        .collect()
}

pub(super) fn read(stores: &StoreContext, table: &KeycodeTable, id: &str) -> Option<Arc<LabelPack>> {
    let record = get_key_label(stores, &JsString::from(id))
        .map_err(|err| log::debug!("No key label {id}: {err:?}"))
        .ok()?;
    let data = record.get("data")?.as_object()?;
    let map = string_map(data.get("map"));
    let applicable = data.get("keymapApplicable") == Some(&Value::Bool(true));
    let ordered: IndexMap<String, String> = match data.get("map") {
        Some(Value::Object(object)) => object
            .iter()
            .filter_map(|(k, v)| Some((k.as_str()?.to_owned(), v.as_str()?.to_owned())))
            .collect(),
        _ => IndexMap::new(),
    };
    let rewrite = build_keymap_rewrite_table(table, &ordered).ok();
    Some(Arc::new(LabelPack {
        name: data.get("name").and_then(Value::as_str).unwrap_or(id).to_owned(),
        labels: KeyLabels { composite: string_map(data.get("compositeLabels")), map },
        rewrite,
        applicable,
    }))
}

impl LabelsModel {
    pub fn new(stores: StoreContext, cx: &mut App) -> Entity<Self> {
        cx.new(|_| {
            let choices = list(&stores);
            let problem = ListProblem::of(&stores, PackKind::KeyLabels);
            Self { stores, choices, problem, packs: HashMap::new(), revision: 0 }
        })
    }

    pub fn problem(&self) -> &ListProblem {
        &self.problem
    }

    /// The user has read what is said about the list.
    pub fn dismiss_problem(&mut self, cx: &mut Context<Self>) {
        self.problem.dismiss();
        cx.notify();
    }

    /// The layouts the select offers, in the store's order.
    pub fn choices(&self) -> &[LayoutChoice] {
        &self.choices
    }

    /// Goes up when the store's content changed.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// The pack of `id`; `None` for QWERTY, which changes no legend, and for
    /// an id that is not installed.
    pub fn pack(&mut self, id: &str) -> Option<Arc<LabelPack>> {
        if id == QWERTY_LAYOUT {
            return None;
        }
        let stores = &self.stores;
        let read = || read(stores, &KeycodeTable::new(6), id);
        self.packs.entry(id.to_owned()).or_insert_with(read).clone()
    }

    /// The store changed.
    pub fn reload(&mut self, cx: &mut Context<Self>) {
        self.choices = list(&self.stores);
        self.problem.follow(&self.stores, PackKind::KeyLabels);
        self.packs.clear();
        self.revision += 1;
        cx.notify();
    }
}
