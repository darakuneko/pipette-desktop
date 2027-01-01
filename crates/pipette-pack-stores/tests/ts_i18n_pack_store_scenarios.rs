// SPDX-License-Identifier: GPL-2.0-or-later
//! Replays the recorded language pack scenarios through the handlers of
//! this crate (common/replay.rs). The sample packs a scenario imports are
//! the copies in tests/fixtures/sample-packs, the files the recording read:
//! the answers name their version and hash, which change whenever the
//! repository's sample-packs/i18n gain keys.

#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use common::Node;
use common::replay::{Tree, answer_outcome, export_choice, export_outcome, raw_of, replay_with};
use pipette_js_json::{Object, Value};
use pipette_pack_stores::i18n_handlers as handlers;

/// The recorded scenarios whose steps only list a file that is no index. The
/// recordings have the list replace it; here a read writes nothing.
const LISTS_OVER_NO_INDEX: &[&str] = &[
    "an index that is an array",
    "an index that is null",
    "an index whose metas is not a list",
    "an index with a byte order mark",
];

/// The recorded scenario that imports after such a list: the import writes
/// the index, without the built-in entry the next list adds.
const IMPORT_AFTER_A_LIST: &str = "an index that is not JSON";

fn depart(name: &str, tree: &[(String, Node)], notified: &mut Vec<String>, after: &mut Tree) {
    if LISTS_OVER_NO_INDEX.contains(&name) {
        notified.clear();
        *after = tree.iter().cloned().collect();
        after.extend([("sync/".to_owned(), Node::Dir), ("sync/i18n/".to_owned(), Node::Dir)]);
    }
    if name == IMPORT_AFTER_A_LIST {
        notified.remove(0);
        after.remove("sync/i18n/packs/builtin-english.json");
        let Some(Node::File(index)) = after.get_mut("sync/i18n/index.json") else { panic!("no index") };
        let mut root = pipette_js_json::parse(&String::from_utf8_lossy(index)).unwrap();
        let Value::Object(object) = &mut root else { panic!("not an object") };
        let Some(Value::Array(metas)) = object.get("metas").cloned() else { panic!("no metas") };
        object.insert("metas", Value::Array(metas[1..].to_vec()));
        *index = pipette_js_json::stringify_with_gap(&root, "  ").into_bytes();
    }
}

#[test]
fn the_language_pack_handlers_answer_and_write_as_recorded() {
    let play =
        &mut |h: &common::Harness, op: &str, step: &Object, effects: &mut common::replay::StepEffects| {
            let user_data = h.user_data().to_path_buf();
            let arg = |key: &str| step.get(key);
            let ctx = &h.ctx;
            let answer = match op {
                "list" => handlers::list(ctx),
                "get" => handlers::get(ctx, arg("id")),
                "hasName" => handlers::has_name(ctx, arg("name"), arg("excludeId")),
                "rename" => handlers::rename(ctx, arg("id"), arg("name")),
                "setEnabled" => handlers::set_enabled(ctx, arg("id"), arg("enabled")),
                "refreshCoverage" => handlers::refresh_coverage(ctx, arg("id"), arg("values")),
                "reorder" => handlers::reorder(ctx, arg("ids")),
                "delete" => handlers::delete(ctx, arg("id")),
                "hubPostId" => handlers::set_hub_post_id(
                    ctx,
                    arg("id"),
                    arg("hubPostId"),
                    arg("uploaderName"),
                    arg("hubUpdatedAt"),
                ),
                "importApply" => {
                    let raw = raw_of(arg("raw").unwrap().as_object().unwrap(), &user_data);
                    // The shim passes `options ?? {}` (src/tauri-shim/api/i18n-packs.ts).
                    let options = arg("options").cloned().unwrap_or_else(|| Value::Object(Object::new()));
                    handlers::import_apply(ctx, raw.as_ref(), Some(&options))
                }
                "export" => {
                    let chosen = export_choice(step, &user_data);
                    let exported = handlers::export(ctx, arg("id"), |name| {
                        effects.default_path = name.into();
                        chosen
                    });
                    return export_outcome(exported, &user_data);
                }
                other => panic!("unknown step {other}"),
            };
            answer_outcome(answer, &user_data)
        };
    replay_with("ts_i18n_pack_store_scenarios.json", play, &depart);
}
