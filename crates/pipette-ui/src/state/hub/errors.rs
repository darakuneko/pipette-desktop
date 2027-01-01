// SPDX-License-Identifier: GPL-2.0-or-later
//! What a failed Hub request is told as (hub-error-i18n.ts).

use pipette_hub::token::{
    HUB_ERROR_ACCOUNT_DEACTIVATED, HUB_ERROR_DISPLAY_NAME_CONFLICT, HUB_ERROR_NOT_AUTHENTICATED,
    HUB_ERROR_RATE_LIMITED,
};

use crate::state::packs::Message;

const INVALID_PAYLOAD: &str = "INVALID_PAYLOAD:";

/// The key of the whole text the app or the Hub answers with.
fn sentinel(raw: &str) -> Option<&'static str> {
    Some(match raw {
        HUB_ERROR_ACCOUNT_DEACTIVATED => "hub.accountDeactivated",
        HUB_ERROR_RATE_LIMITED => "hub.rateLimited",
        HUB_ERROR_DISPLAY_NAME_CONFLICT => "hub.displayNameTaken",
        HUB_ERROR_NOT_AUTHENTICATED => "hub.notSignedIn",
        "Saved filter entry not found" => "hub.error.entryNotFound",
        "Saved filter payload is not valid JSON" => "hub.error.malformedSavedPayload",
        "Unsupported saved filter version" => "hub.error.unsupportedSavedVersion",
        "Saved filter has no range" => "hub.error.noRange",
        "No keymap snapshot recorded for this range" => "hub.error.noSnapshot",
        "Invalid uid" | "Invalid entryId" | "Invalid post ID" => "hub.error.invalidId",
        "Title must not be empty" => "hub.error.titleEmpty",
        "Title too long" => "hub.error.titleTooLong",
        _ => return None,
    })
}

/// The key of a reason after `INVALID_PAYLOAD:`.
fn payload_key(reason: &str) -> &'static str {
    let known = [
        ("keystrokes below threshold", "hub.error.keystrokesBelow"),
        ("range exceeds 30 days", "hub.error.rangeExceeds"),
        ("unsupported version", "hub.error.unsupportedVersion"),
        ("kind mismatch", "hub.error.kindMismatch"),
    ];
    let found = known.iter().find(|(start, _)| reason.starts_with(start));
    match found {
        Some((_, key)) => key,
        None if reason.contains(" must be array") => "hub.error.malformedPayload",
        None => "hub.error.invalidPayload",
    }
}

/// The status of the first `: <three digits>` that ends a word, as an HTTP
/// error of the Hub has it.
fn status(raw: &str) -> Option<&str> {
    raw.match_indices(':').find_map(|(at, _)| {
        let rest = &raw[at + 1..];
        let code = rest.trim_start();
        if code.len() == rest.len() {
            return None;
        }
        let digits = code.get(..3)?;
        let ends = code[3..].chars().next().is_none_or(char::is_whitespace);
        (digits.bytes().all(|b| b.is_ascii_digit()) && ends).then_some(digits)
    })
}

/// What `raw` is told as; `fallback` when nothing is known of it.
pub fn localized(raw: Option<&str>, fallback: &str) -> Message {
    let key = |key: &str| Message::Key(key.to_owned());
    let Some(raw) = raw.filter(|raw| !raw.is_empty()) else { return key(fallback) };
    if let Some(found) = sentinel(raw) {
        return key(found);
    }
    // Also where the reason is inside the body of an HTTP error.
    if let Some(at) = raw.find(INVALID_PAYLOAD) {
        return key(payload_key(raw[at + INVALID_PAYLOAD.len()..].trim()));
    }
    match status(raw) {
        Some("401") => key("hub.error.authFailed"),
        Some("403") => key("hub.accountDeactivated"),
        Some("413") => key("hub.error.payloadTooLarge"),
        Some("429") => key("hub.rateLimited"),
        _ => key(fallback),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key_of(raw: &str) -> Message {
        localized(Some(raw), "hub.uploadFailed")
    }

    fn key(key: &str) -> Message {
        Message::Key(key.to_owned())
    }

    #[test]
    fn what_is_known_has_its_own_text() {
        for (raw, want) in [
            (HUB_ERROR_ACCOUNT_DEACTIVATED, "hub.accountDeactivated"),
            (HUB_ERROR_RATE_LIMITED, "hub.rateLimited"),
            (HUB_ERROR_NOT_AUTHENTICATED, "hub.notSignedIn"),
            ("Saved filter has no range", "hub.error.noRange"),
            ("Invalid post ID", "hub.error.invalidId"),
            ("INVALID_PAYLOAD: kind mismatch", "hub.error.kindMismatch"),
            ("INVALID_PAYLOAD: minuteStats must be array", "hub.error.malformedPayload"),
            ("INVALID_PAYLOAD: peakRecords must be an object", "hub.error.invalidPayload"),
            (
                r#"Hub upload failed: 400 {"ok":false,"error":"INVALID_PAYLOAD: range exceeds 30 days"}"#,
                "hub.error.rangeExceeds",
            ),
            ("Hub upload failed: 401 Unauthorized", "hub.error.authFailed"),
            ("Hub upload failed: 403 forbidden", "hub.accountDeactivated"),
            ("Hub upload failed: 413 too large", "hub.error.payloadTooLarge"),
            ("Hub upload failed: 429", "hub.rateLimited"),
        ] {
            assert_eq!(key_of(raw), key(want), "{raw}");
        }
    }

    #[test]
    fn anything_else_is_the_fallback() {
        for raw in [
            None,
            Some(""),
            Some("network unreachable"),
            Some("Hub upload failed: 500 boom"),
            Some("port:4010 refused"),
        ] {
            assert_eq!(localized(raw, "hub.updateFailed"), key("hub.updateFailed"), "{raw:?}");
        }
    }
}
