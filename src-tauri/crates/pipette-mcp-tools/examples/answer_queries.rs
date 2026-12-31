// SPDX-License-Identifier: GPL-2.0-or-later
//! Answers the analytics reads of the golden recorder
//! (`scripts/port-goldens/pipette-mcp-tools.ts`) from a database made of its
//! rows, as the Tauri app's commands answer them. One JSON request per line of
//! standard input: `["load", data]` or `[member, arguments]`.

use std::io::{BufRead as _, Write as _};
use std::path::Path;

use pipette_js_json::Value;
use pipette_typing_analytics::keymap_snapshots::{save_snapshot_request, snapshot_for_range_request};
use pipette_typing_analytics::queries::{Context, Query};
use pipette_typing_analytics_db::TypingAnalyticsDb;

const OWN: &str = "own-machine";

type Failure = Box<dyn std::error::Error>;

fn load(db: &mut TypingAnalyticsDb, user_data: &Path, data: &Value) -> Result<(), Failure> {
    let data = data.as_object().ok_or("no data")?;
    let rows = data.get("rows").and_then(Value::as_str).ok_or("no rows")?;
    db.apply_day_jsonl(&rows.replace("\"OWN\"", &format!("\"{OWN}\"")))?;
    let snapshot = data.get("keymapSnapshot").ok_or("no snapshot")?;
    save_snapshot_request(user_data, snapshot, || Ok(OWN.to_owned()), 0);
    Ok(())
}

fn answer(db: &TypingAnalyticsDb, user_data: &Path, member: &str, args: &[Value]) -> Result<String, Failure> {
    if member == "typingAnalyticsGetKeymapSnapshotForRange" {
        let arg = |i: usize| args.get(i).unwrap_or(&Value::Null);
        let found = snapshot_for_range_request(user_data, arg(0), arg(1), arg(2), || Ok(OWN.to_owned()))?;
        return Ok(pipette_js_json::stringify(&found));
    }
    let query = Query::from_member(member).ok_or_else(|| format!("unknown member {member}"))?;
    let cx =
        Context { db, user_data, own_hash: OWN, os_platform: "linux", os_release: "6.8.0", recorder: None };
    Ok(query.answer(args, &cx)?)
}

fn main() -> Result<(), Failure> {
    let dir = tempfile::tempdir()?;
    let mut db = TypingAnalyticsDb::open(&dir.path().join("analytics.db"))?;
    let mut out = std::io::stdout().lock();
    for line in std::io::stdin().lock().lines() {
        let request = pipette_js_json::parse(&line?)?;
        let Value::Array(request) = request else { return Err("not a request".into()) };
        let name = request.first().and_then(Value::as_str).ok_or("no name")?;
        let answer = match request.get(1) {
            Some(data) if name == "load" => {
                load(&mut db, dir.path(), data)?;
                "null".to_owned()
            }
            Some(Value::Array(args)) => answer(&db, dir.path(), name, args)?,
            _ => return Err("no arguments".into()),
        };
        writeln!(out, "{answer}")?;
        out.flush()?;
    }
    Ok(())
}
