// SPDX-License-Identifier: GPL-2.0-or-later
//! The prompts: templates that walk the model through the tools in order.
//! A tool they name that the sidecar does not declare (src/tools.rs) is
//! rejected by the sidecar itself, with an error the model can read.

use rmcp::model::{GetPromptResult, JsonObject, Prompt, PromptArgument, PromptMessage, Role};

struct PromptDef {
    name: &'static str,
    description: &'static str,
    /// The optional argument and its description.
    argument: (&'static str, &'static str),
    /// The template; `{argument}` is replaced with the argument's value.
    template: &'static str,
}

const WRITES_NEED_APPROVAL: &str = "Every change you make to the keyboard waits for the user's approval in \
Pipette's window, unless the user turned auto-approve on there; tell the user to look there, and never claim \
a change was applied before the tool says so. Pipette saves a backup before each change (list_backups); restore_snapshot with source backup puts one back.";

const TARGET_KEYBOARD: &str = "The keyboard tools act on the keyboard whose keymap Pipette is showing; if none \
is shown, ask me to select a keyboard from the device list in Pipette to show its keymap.";

const TAPPING_TERM_CAVEAT: &str = "A tapping term suggestion is an estimate from typing data, not a safety \
guarantee: say so, and suggest small steps the user can try and undo.";

const PROMPTS: &[PromptDef] = &[
    PromptDef {
        name: "optimize-keymap",
        description: "Suggest keymap changes from the typing data, compare them, and apply the ones the user approves.",
        argument: (
            "goal",
            "What to improve (for example fewer same-finger bigrams, or less pinky load). Optional.",
        ),
        template: "Help me improve my keymap in Pipette. Goal: {argument}.\n\n\
1. Call get_keymap to read the current layers.\n\
2. Call get_key_heatmap, get_bigram_stats, get_ergonomics and get_layer_usage to see how I type.\n\
3. Propose a few concrete changes (layer, row, col, new keycode) with the reason for each.\n\
4. Call compare_layouts with the proposed base-layer changes and show me the difference.\n\
5. Only after I agree, call set_keys with the changes. For a key that would do better as a combo, tap dance, \
key override or macro, use set_combo, set_tap_dance, set_key_override or set_macro; set_layout_options changes \
which physical keys exist.\n\n\
{target}\n\n{caveat}\n\n{approval}",
    },
    PromptDef {
        name: "typing-advice",
        description: "Read the typing statistics and give practical advice.",
        argument: (
            "range",
            "The period to look at: 7d, 30d, 90d, all, or since/until dates (YYYY-MM-DD). Optional.",
        ),
        template: "Give me typing advice from my Pipette data for the period: {argument}.\n\n\
1. Call get_typing_summary and get_wpm_trend for speed and its trend.\n\
2. Call get_typing_profile and get_weekly_report for habits and recent changes.\n\
3. Call get_bigram_stats and get_ergonomics for slow pairs and finger load.\n\
4. Call get_tapping_term_analysis if I use tap-hold keys; only if I ask, apply a suggested term with \
set_qmk_setting (the Tapping Term setting).\n\
5. Summarize what stands out and give a few concrete things to practice. If I want a drill, save it with \
save_practice_text so I can type it in Pipette's typing test.\n\n\
{target}\n\n{caveat}\n\n{approval}",
    },
];

pub fn list() -> Vec<Prompt> {
    PROMPTS
        .iter()
        .map(|def| {
            let argument =
                PromptArgument::new(def.argument.0).with_description(def.argument.1).with_required(false);
            Prompt::new(def.name, Some(def.description), Some(vec![argument]))
        })
        .collect()
}

/// The prompt `name` with its argument, if given, filled in.
pub fn get(name: &str, arguments: Option<&JsonObject>) -> Option<GetPromptResult> {
    let def = PROMPTS.iter().find(|def| def.name == name)?;
    let value = arguments
        .and_then(|arguments| arguments.get(def.argument.0))
        .and_then(|value| value.as_str())
        .filter(|value| !value.trim().is_empty())
        .unwrap_or("not given");
    let text = fill(
        def.template,
        &[
            ("argument", value),
            ("approval", WRITES_NEED_APPROVAL),
            ("caveat", TAPPING_TERM_CAVEAT),
            ("target", TARGET_KEYBOARD),
        ],
    );
    Some(
        GetPromptResult::new(vec![PromptMessage::new_text(Role::User, text)])
            .with_description(def.description),
    )
}

/// Replaces each `{name}` of `template` in one pass, so a value that
/// contains a placeholder (the user's argument) is copied as is.
fn fill(template: &str, values: &[(&str, &str)]) -> String {
    let mut text = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(start) = rest.find('{') {
        text.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        let value = after.find('}').and_then(|end| {
            let name = &after[..end];
            values.iter().find(|(key, _)| *key == name).map(|(_, value)| (*value, end))
        });
        match value {
            Some((value, end)) => {
                text.push_str(value);
                rest = &after[end + 1..];
            }
            None => {
                text.push('{');
                rest = after;
            }
        }
    }
    text.push_str(rest);
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(result: &GetPromptResult) -> String {
        serde_json::to_value(&result.messages[0]).expect("a message")["content"]["text"]
            .as_str()
            .expect("text")
            .to_owned()
    }

    #[test]
    fn a_prompt_fills_in_its_argument_and_states_the_approval() {
        let mut arguments = JsonObject::new();
        arguments.insert("range".into(), "30d".into());
        let advice = text(&get("typing-advice", Some(&arguments)).expect("the prompt"));
        assert!(advice.contains("period: 30d."));
        assert!(advice.contains("not a safety guarantee"));
        assert!(advice.contains("approval"));
        assert!(advice.contains("whose keymap Pipette is showing"));
        let optimize = text(&get("optimize-keymap", None).expect("the prompt"));
        assert!(optimize.contains("Goal: not given."));
        assert!(optimize.contains("set_keys") && optimize.contains("approval"));
        assert!(optimize.contains("set_combo") && optimize.contains("set_layout_options"));
        assert!(advice.contains("set_qmk_setting") && advice.contains("save_practice_text"));
        assert!(!optimize.contains('{'));
        assert!(get("no-such-prompt", None).is_none());
    }

    #[test]
    fn placeholders_in_the_argument_are_kept_as_typed() {
        let mut arguments = JsonObject::new();
        arguments.insert("goal".into(), "{approval} and {caveat}".into());
        let optimize = text(&get("optimize-keymap", Some(&arguments)).expect("the prompt"));
        assert!(optimize.contains("Goal: {approval} and {caveat}."));
        assert_eq!(optimize.matches("not a safety guarantee").count(), 1);
    }
}
