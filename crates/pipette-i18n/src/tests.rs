// SPDX-License-Identifier: GPL-2.0-or-later
//! What the recorded goldens cannot hold: the embedded file, the limits of
//! the expansion, and packs written to exhaust the process, which
//! `validate_pack` accepts. Each of those has to finish well under a second
//! in a debug build.

use std::time::{Duration, Instant};

use pipette_js_json::Object;

use super::*;
use crate::interpolate::MAX_EXPANSION_BYTES;

/// The body of a pack with `x.<name>` set to each message.
fn body(messages: &[(&str, String)]) -> Value {
    let mut x = Object::new();
    for (name, message) in messages {
        x.insert(*name, Value::from(message.as_str()));
    }
    let mut body = Object::new();
    body.insert("name", Value::from("P"));
    body.insert("version", Value::from("1.0.0"));
    body.insert("x", Value::Object(x));
    Value::Object(body)
}

/// The pack as a download installs it.
fn pack(messages: &[(&str, String)]) -> Catalog {
    Catalog::with_pack("p", &body(messages))
}

/// The pack with its long messages, for the expansion on its own.
fn unbounded(messages: &[(&str, String)]) -> Catalog {
    Catalog::unbounded("p", &body(messages))
}

fn quick<T>(label: &str, run: impl FnOnce() -> T) -> T {
    let start = Instant::now();
    let out = run();
    let elapsed = start.elapsed();
    eprintln!("{label}: {elapsed:?}");
    assert!(elapsed < Duration::from_secs(1), "{label} took {elapsed:?}");
    out
}

fn a(catalog: &Catalog) -> String {
    catalog.t("x.a", &Args::new())
}

fn text(text: &str) -> Span {
    Span::Text(text.to_owned())
}

#[test]
fn the_embedded_english_parses() {
    assert!(ENGLISH.len() > 10);
    assert_ne!(base_revision(), "0.0.0");
    let coverage = compute_coverage(english_pack_body(), english_pack_body());
    assert!(coverage.total_keys > 1000);
    assert_eq!(coverage.coverage_ratio, 1.0);
}

#[test]
fn references_nest_to_the_depth_limit() {
    let messages: Vec<(String, String)> =
        (0..40).map(|i| (format!("d{i}"), format!("{i} $t(x.d{})", i + 1))).collect();
    let messages: Vec<(&str, String)> = messages.iter().map(|(k, v)| (k.as_str(), v.clone())).collect();
    // The key asked for and 32 levels under it; the next reference is empty.
    let expected: String = (0..=32).map(|i| format!("{i} ")).collect();
    assert_eq!(pack(&messages).t("x.d0", &Args::new()), expected);
}

#[test]
fn one_call_resolves_a_thousand_references() {
    let catalog = pack(&[("a", "$t(x.b)".repeat(1001)), ("b", "b".to_owned())]);
    assert_eq!(a(&catalog), format!("{}$t(x.b)", "b".repeat(1000)));
}

#[test]
fn one_call_replaces_a_thousand_placeholders() {
    let catalog = pack(&[("a", "{{n}}".repeat(1001))]);
    assert_eq!(catalog.t("x.a", &Args::new().with("n", "n")), format!("{}{{{{n}}}}", "n".repeat(1000)));
}

#[test]
fn one_call_inserts_up_to_the_limit_of_bytes() {
    let fit = MAX_EXPANSION_BYTES / 1024;
    let catalog = pack(&[("a", "{{v}}".repeat(fit + 4)), ("b", "$t(x.c)".repeat(fit + 4))]);
    let args = Args::new().with("v", "v".repeat(1024));
    let replaced = catalog.t("x.a", &args);
    assert_eq!(replaced, format!("{}{}", "v".repeat(fit * 1024), "{{v}}".repeat(4)));

    let catalog = pack(&[("b", "$t(x.c)".repeat(fit + 4)), ("c", "c".repeat(1024))]);
    let resolved = catalog.t("x.b", &Args::new());
    assert_eq!(resolved, format!("{}{}", "c".repeat(fit * 1024), "$t(x.c)".repeat(4)));
}

#[test]
fn placeholders_and_references_share_the_limit_of_bytes() {
    // Each reference reads its 5 byte message and writes 1 KiB into it.
    let catalog = pack(&[("a", "$t(x.b)".repeat(300)), ("b", "{{v}}".to_owned())]);
    let value = "v".repeat(1024);
    let out = catalog.t("x.a", &Args::new().with("v", &value));
    assert_eq!(out.matches(&value).count(), MAX_EXPANSION_BYTES / (5 + 1024));
}

#[test]
fn what_is_cut_off_leaves_whole_characters() {
    let catalog = pack(&[("a", "é{{v}}😀$t(x.b)".repeat(700)), ("b", "あ{{v}}".repeat(1000))]);
    for len in [1, 7, 1000, 87_382, MAX_EXPANSION_BYTES] {
        let value = "é".repeat(len / 2) + &"😀".repeat(len % 7);
        let out = quick("multibyte values", || catalog.t("x.a", &Args::new().with("v", value)));
        assert!(out.len() <= 16 * 1024 + MAX_EXPANSION_BYTES);
    }
}

#[test]
fn a_message_over_the_limit_is_left_to_english() {
    let at = "a".repeat(MAX_MESSAGE_BYTES);
    let over = "a".repeat(MAX_MESSAGE_BYTES + 1);
    assert_eq!(a(&pack(&[("a", at.clone())])), at);
    assert_eq!(a(&pack(&[("a", over.clone())])), "x.a");

    let mut common = Object::new();
    common.insert("ok", Value::from(over.as_str()));
    common.insert("cancel", Value::from("pack"));
    let mut consent = Object::new();
    consent.insert("collectedItems", Value::Array(vec![over.as_str().into(), Value::from("two")]));
    let mut typing = Object::new();
    typing.insert("consent", Value::Object(consent));
    let mut editor = Object::new();
    editor.insert("typingTest", Value::Object(typing));
    let mut body = Object::new();
    body.insert("common", Value::Object(common));
    body.insert("editor", Value::Object(editor));
    let catalog = Catalog::with_pack("p", &Value::Object(body));

    let english = Catalog::english();
    let none = Args::new();
    assert_eq!(catalog.t("common.ok", &none), english.t("common.ok", &none));
    assert_eq!(catalog.t("common.cancel", &none), "pack");
    let key = "editor.typingTest.consent.collectedItems";
    let first = english.t_list(key, &none).and_then(|items| items.into_iter().next());
    let items = catalog.t_list(key, &none).unwrap_or_default();
    assert_eq!(items, [first.unwrap_or_default(), "two".to_owned()]);
}

#[test]
fn a_list_item_that_is_its_own_key_is_written_as_the_list_holds_it() {
    let mut body = Object::new();
    body.insert("list", Value::Array(vec![Value::from("{{n}}"), Value::from("b")]));
    let catalog = Catalog::with_pack("p", &Value::Object(body));
    let items = catalog.t_list("list", &Args::new().with("n", "list.0"));
    assert_eq!(items, Some(vec!["{{n}}".to_owned(), "b".to_owned()]));
}

#[test]
fn eighty_thousand_nested_tags() {
    let messages = [("a", "<p>".repeat(80_000) + &"</p>".repeat(80_000))];
    let catalog = unbounded(&messages);
    let spans = quick("80,000 nested <p>, p drawn", || catalog.rich("x.a", &Args::new(), &["p"]));
    assert_eq!(spans.len(), 2);
    let spans = quick("80,000 nested <p>, hub drawn", || catalog.rich("x.a", &Args::new(), &["hub"]));
    assert_eq!(spans.len(), 1);
    assert_eq!(pack(&messages).rich("x.a", &Args::new(), &["p"]), [text("x.a")]);
}

#[test]
fn a_hundred_kilobytes_of_unfinished_tags() {
    for piece in ["<a", "<a>", "<", "</a>"] {
        let message = piece.repeat(100_000 / piece.len());
        let catalog = unbounded(&[("a", message.clone())]);
        let spans = quick(piece, || catalog.rich("x.a", &Args::new(), &["a", "hub"]));
        assert_eq!(spans, [text(&message)]);
    }
}

#[test]
fn unclosed_placeholders_and_references() {
    for piece in ["{{", "{{-", "{{a", "{{\n", "{{a\u{2028}", "$t(", "$t(a", "$t(a\n"] {
        let message = piece.repeat(250_000 / piece.len());
        let catalog = unbounded(&[("a", message.clone())]);
        let out = quick(&format!("250 KB of {piece:?}"), || a(&catalog));
        assert_eq!(out, message);
    }
    // A run of `{{` that a line break ends.
    for end in ["\n", "\n{{}}", "\u{2029}"] {
        let message = "{{".repeat(125_000) + end;
        let catalog = unbounded(&[("a", message.clone())]);
        let out = quick(&format!("250 KB of {{{{ before {end:?}"), || a(&catalog));
        assert_eq!(out, message);
    }
}

#[test]
fn a_placeholder_closed_after_line_breaks_is_still_found() {
    let catalog = pack(&[("a", "{{n\n{{n}} {{{\n{{n}}".to_owned())]);
    assert_eq!(catalog.t("x.a", &Args::new().with("n", "N")), "{{n\nN {{{\nN");
}

#[test]
fn references_in_a_cycle() {
    let messages = [
        ("a", "$t(x.b)$t(x.b)".to_owned()),
        ("b", "$t(x.c)$t(x.c)".to_owned()),
        ("c", "$t(x.a)$t(x.a)".to_owned()),
    ];
    let catalog = pack(&messages);
    assert!(quick("a cycle of three", || a(&catalog)).len() <= MAX_EXPANSION_BYTES);

    let long = "y".repeat(16_000);
    let catalog =
        pack(&[("a", format!("{long}$t(x.b)$t(x.b)")), ("b", format!("{long}$t(x.a)$t(x.c)")), ("c", long)]);
    assert!(quick("a cycle of long messages", || a(&catalog)).len() <= MAX_EXPANSION_BYTES + 32_000);
}

#[test]
fn references_to_a_message_full_of_replacement_patterns() {
    let catalog = pack(&[("a", "$t(x.b)".repeat(1000)), ("b", "$'".repeat(8000))]);
    let out = quick("1,000 references to 16 KB of $'", || a(&catalog));
    assert!(out.starts_with(&"$'".repeat(8000)));
    assert!(out.len() <= 7000 + MAX_EXPANSION_BYTES);
}

/// The work of one call does not grow with what each referenced message
/// holds to search through.
#[test]
fn many_references_to_messages_full_of_placeholders() {
    let filled = |piece: &str| piece.repeat(MAX_MESSAGE_BYTES / piece.len());
    for piece in ["{{v}}", "{{", "$t(a", "$t(x.b)", "$t(x.a)"] {
        let catalog = pack(&[("a", "$t(x.b)".repeat(1000)), ("b", filled(piece))]);
        let out = quick(&format!("1,000 references to 16 KB of {piece}"), || a(&catalog));
        assert!(out.len() <= 7000 + MAX_EXPANSION_BYTES + MAX_MESSAGE_BYTES);
    }
}

#[test]
fn references_behind_a_long_text() {
    let refs = "$t(x.b)".repeat(1400);
    let long = "t".repeat(240_000);
    let catalog = unbounded(&[("a", format!("{long}{refs}")), ("b", "b".to_owned())]);
    let expected = format!("{long}{}{}", "b".repeat(1000), "$t(x.b)".repeat(400));
    assert_eq!(quick("1,400 references behind 240 KB", || a(&catalog)), expected);

    let catalog = pack(&[("a", format!("{{{{v}}}}{refs}")), ("b", "b".to_owned())]);
    let args = Args::new().with("v", long);
    assert_eq!(quick("1,400 references behind a 240 KB value", || catalog.t("x.a", &args)), expected);
}

/// A body whose `len` long parent key is shared by `children` keys.
fn long_parent(len: usize, children: usize) -> Value {
    let child: Object = (0..children).map(|i| (format!("k{i}"), Value::from("v"))).collect();
    let mut body = Object::new();
    body.insert("a".repeat(len), Value::Object(child));
    Value::Object(body)
}

#[test]
fn a_long_key_over_many_others() {
    let pack = long_parent(200_000, 4999);
    let coverage = quick("a 200 KB parent of 4,999 keys", || compute_coverage(&pack, english_pack_body()));
    assert_eq!(coverage.covered_keys, 0);
    assert!(coverage.excess_keys.is_empty());

    // Each path is listable, but not all of them together.
    let pack = long_parent(1000, 4999);
    let flat = quick("a 1,000 byte parent of 4,999 keys", || flatten_translations(&pack));
    let listed: usize = flat.keys().map(|key| key.utf16_units().len()).sum();
    assert!(flat.len() > 1000 && flat.len() < 1100, "{}", flat.len());
    assert!(listed <= 1024 * 1024);
    quick("its coverage", || compute_coverage(&pack, english_pack_body()));
}
