// SPDX-License-Identifier: GPL-2.0-or-later
//! The requests a pack window makes of the Hub, each with what it stores
//! here. They run off the main thread, on the services' runtime.

use std::sync::Arc;

use pipette_hub::key_labels::{self, HUB_ERROR_KEY_LABEL_DUPLICATE};
use pipette_hub::packs::{self, PackKind as HubPack};
use pipette_js_json::{JsString, Object, Value};
use pipette_keyboard_stores::StoreContext;
use pipette_pack_stores::i18n::{self as language_packs, SavePackInput};
use pipette_pack_stores::theme::{self as theme_packs, SaveThemeInput};
use pipette_pack_stores::{Field, i18n_validate::validate_pack};
use pipette_services::hub::Hub;

use super::files::measured_input;
use super::{Message, PackKind, rows};
use crate::state::hub::{localized, outcome};
use crate::theme::ThemePack;

/// One post a search of the Hub found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HubItem {
    pub post: String,
    pub name: String,
    /// Empty for key labels, which have none.
    pub version: String,
    pub author: String,
}

/// The Hub's time of the posts asked about, by their id; a post that is not
/// in it is gone.
pub type Timestamps = Vec<(String, String)>;

/// What the requests of a pack window are made with.
#[derive(Clone)]
pub(super) struct Target {
    pub(super) hub: Arc<Hub>,
    pub(super) stores: StoreContext,
    pub(super) kind: PackKind,
}

fn text(object: &Object, key: &str) -> String {
    object.get(key).and_then(Value::as_str).unwrap_or_default().to_owned()
}

fn value(text: &str) -> Value {
    Value::from(text)
}

fn object(entries: &[(&str, Value)]) -> Value {
    Value::Object(entries.iter().map(|(key, value)| (*key, value.clone())).collect())
}

/// Why a key label request failed (`translateError`).
fn label_error(code: &str, error: &str) -> Message {
    match code {
        "DUPLICATE_NAME" => Message::Key("keyLabels.errorDuplicate".to_owned()),
        "INVALID_FILE" => Message::Key("keyLabels.errorImportFailed".to_owned()),
        "INVALID_NAME" => Message::Key("keyLabels.errorInvalidName".to_owned()),
        _ if error == HUB_ERROR_KEY_LABEL_DUPLICATE => Message::Key("keyLabels.errorDuplicate".to_owned()),
        _ => localized(Some(error), "keyLabels.errorGeneric"),
    }
}

/// The `data` of a key label answer, or its error code and text.
fn label_answer(answer: &str) -> Result<Option<Value>, (String, String)> {
    let parsed = pipette_js_json::parse(answer).map_err(|err| (String::new(), err.to_string()))?;
    let answer = parsed.as_object().cloned().unwrap_or_default();
    if answer.get("success") == Some(&Value::Bool(true)) {
        return Ok(answer.get("data").cloned());
    }
    Err((text(&answer, "errorCode"), text(&answer, "error")))
}

/// The `data` of a key label answer.
fn label_data(answer: &str) -> Result<Option<Value>, Message> {
    label_answer(answer).map_err(|(code, error)| label_error(&code, &error))
}

/// The failure of a pack request: the Hub's text, else `fallback`.
fn said(error: String, fallback: &str) -> Message {
    if error.is_empty() { Message::Key(fallback.to_owned()) } else { Message::Text(error) }
}

fn items(data: Option<&Value>, author: &str) -> Vec<HubItem> {
    let items = data.and_then(Value::as_object).and_then(|data| data.get("items"));
    let Some(Value::Array(items)) = items else { return Vec::new() };
    items
        .iter()
        .filter_map(Value::as_object)
        .map(|item| HubItem {
            post: text(item, "id"),
            name: text(item, "name"),
            version: text(item, "version"),
            author: text(item, author),
        })
        .collect()
}

fn timestamps_of(data: Option<&Value>) -> Timestamps {
    let items = data.and_then(Value::as_object).and_then(|data| data.get("items"));
    let Some(Value::Array(items)) = items else { return Vec::new() };
    items
        .iter()
        .filter_map(Value::as_object)
        .map(|item| (text(item, "id"), text(item, "updated_at")))
        .collect()
}

impl Target {
    fn packs(&self) -> HubPack {
        if self.kind == PackKind::Theme { HubPack::Theme } else { HubPack::I18n }
    }

    /// The posts that match `query`; an empty one lists the newest.
    pub(super) async fn search(&self, query: &str) -> Result<Vec<HubItem>, Message> {
        let http = self.hub.http();
        if self.kind == PackKind::KeyLabels {
            let params = object(&[("q", value(query)), ("perPage", Value::from(50.))]);
            let answer = key_labels::list(http, Some(&params)).await;
            // A failed search says why, in the Hub's or the network's words.
            let data =
                label_answer(&answer).map_err(|(_, error)| said(error, "keyLabels.errorSearchFailed"))?;
            return Ok(items(data.as_ref(), "uploader_name"));
        }
        let params = object(&[("q", value(query))]);
        let answer = outcome(packs::list(http, self.packs(), Some(&params)).await)
            .map_err(|err| said(err, "i18n.errorGeneric"))?;
        Ok(items(answer.get("data"), "uploaderName"))
    }

    pub(super) async fn timestamps(&self, posts: &[String]) -> Result<Timestamps, Message> {
        let ids = Value::Array(posts.iter().map(|post| value(post)).collect());
        let http = self.hub.http();
        if self.kind == PackKind::KeyLabels {
            let data = label_data(&key_labels::timestamps(http, Some(&ids)).await)?;
            return Ok(timestamps_of(data.as_ref()));
        }
        let answer = outcome(packs::timestamps(http, self.packs(), Some(&ids)).await)
            .map_err(|err| said(err, "i18n.errorGeneric"))?;
        Ok(timestamps_of(answer.get("data")))
    }

    /// The `pack` of the installed language or theme pack `id`.
    fn pack_of(&self, id: &str) -> Result<Value, Message> {
        let id = JsString::from(id);
        let record = if self.kind == PackKind::Theme {
            theme_packs::get_pack(&self.stores, &id)
        } else {
            language_packs::get_pack(&self.stores, &id)
        };
        let record = record.map_err(Message::from)?;
        record.get("pack").cloned().ok_or_else(|| Message::Key("i18n.errorGeneric".to_owned()))
    }

    /// Posts the installed pack `id`, and links it to the new post.
    pub(super) async fn upload(&self, id: &str) -> Result<(), Message> {
        let token = self.hub.token();
        if self.kind == PackKind::KeyLabels {
            let answer = key_labels::upload(token, &self.stores, Some(&value(id))).await;
            return label_data(&answer).map(drop);
        }
        let pack = self.pack_of(id)?;
        let params = object(&[("entryId", value(id)), ("pack", pack)]);
        outcome(packs::upload(token, &self.stores, self.packs(), Some(&params)).await)
            .map(drop)
            .map_err(|err| said(err, "hub.uploadFailed"))
    }

    /// Replaces the post `post` with the installed pack `id` as it is now.
    pub(super) async fn push(&self, id: &str, post: &str) -> Result<(), Message> {
        let token = self.hub.token();
        if self.kind == PackKind::KeyLabels {
            let answer = key_labels::update(token, &self.stores, Some(&value(id))).await;
            return label_data(&answer).map(drop);
        }
        let pack = self.pack_of(id)?;
        let params = object(&[("postId", value(post)), ("entryId", value(id)), ("pack", pack)]);
        outcome(packs::update(token, &self.stores, self.packs(), Some(&params)).await)
            .map(drop)
            .map_err(|err| localized(Some(&err), "hub.updateFailed"))
    }

    /// Takes the post of the installed pack `id` off the Hub; the pack stays.
    pub(super) async fn remove(&self, id: &str, post: &str) -> Result<(), Message> {
        let token = self.hub.token();
        if self.kind == PackKind::KeyLabels {
            let answer = key_labels::delete(token, &self.stores, Some(&value(id))).await;
            return label_data(&answer).map(drop);
        }
        let (post, id) = (value(post), value(id));
        outcome(packs::delete(token, &self.stores, self.packs(), Some(&post), Some(&id)).await)
            .map(drop)
            .map_err(|err| said(err, "hub.removeFailed"))
    }

    /// The uploader and Hub time of `post`, from the posts of its name; both
    /// absent when they cannot be had.
    async fn posted_as(&self, name: &str, post: &str) -> (Field<JsString>, Field<JsString>) {
        let params = object(&[("name", value(name))]);
        let listed = outcome(packs::list(self.hub.http(), self.packs(), Some(&params)).await).ok();
        let found = listed
            .as_ref()
            .and_then(|answer| answer.get("data"))
            .and_then(Value::as_object)
            .and_then(|data| data.get("items"));
        let Some(Value::Array(found)) = found else { return (Field::Inherit, Field::Inherit) };
        let item = found.iter().filter_map(Value::as_object).find(|item| text(item, "id") == post);
        let field = |key: &str| {
            let value = item.map(|item| text(item, key)).filter(|value| !value.is_empty());
            value.map_or(Field::Inherit, |value| Field::Set(JsString::from(value.as_str())))
        };
        (field("uploaderName"), field("updatedAt"))
    }

    /// Brings the installed pack `id` up to its post `post`.
    pub(super) async fn sync(&self, id: &str, post: &str) -> Result<(), Message> {
        if self.kind == PackKind::KeyLabels {
            let answer = key_labels::sync(self.hub.http(), &self.stores, Some(&value(id))).await;
            return label_data(&answer).map(drop);
        }
        self.download(post, Some(id)).await.map(drop)
    }

    /// The colors of the theme post `post`.
    pub(super) async fn theme(&self, post: &str) -> Option<ThemePack> {
        let answer = packs::download(self.hub.http(), HubPack::Theme, Some(&value(post))).await;
        let data = outcome(answer).ok()?.get("data").cloned()?;
        ThemePack::from_value(&data).map_err(|err| log::warn!("[hub] a theme cannot be shown: {err}")).ok()
    }

    /// Downloads the post `post` and saves it over the pack `into`, or else
    /// as the store places it. Gives the saved entry.
    pub(super) async fn download(&self, post: &str, into: Option<&str>) -> Result<rows::Named, Message> {
        let http = self.hub.http();
        if self.kind == PackKind::KeyLabels {
            let answer = key_labels::download(http, &self.stores, Some(&value(post))).await;
            let meta = label_data(&answer)?;
            let meta = meta.as_ref().and_then(Value::as_object).cloned().unwrap_or_default();
            return Ok((text(&meta, "id"), text(&meta, "name")));
        }
        let fallback =
            if self.kind == PackKind::Theme { "themePacks.parseError" } else { "i18n.errorGeneric" };
        let answer = outcome(packs::download(http, self.packs(), Some(&value(post))).await)
            .map_err(|err| said(err, fallback))?;
        let data = answer.get("data").cloned().ok_or_else(|| Message::Key(fallback.to_owned()))?;
        if self.kind == PackKind::Theme {
            let name = data.as_object().map(|pack| text(pack, "name")).unwrap_or_default();
            let (uploader_name, hub_updated_at) = self.posted_as(&name, post).await;
            let input = SaveThemeInput {
                id: into.map(JsString::from),
                pack: Some(data),
                hub_post_id: Field::Set(JsString::from(post)),
                hub_updated_at,
                uploader_name,
            };
            let meta = theme_packs::save_pack(&self.stores, input)?;
            return Ok(super::files::saved_meta(&meta));
        }
        // A language post holds the pack inside its export.
        let pack = data.as_object().and_then(|data| data.get("pack")).cloned();
        let pack = pack.ok_or_else(|| Message::Key(fallback.to_owned()))?;
        let check = validate_pack(Some(&pack));
        if let Some(error) = check.errors.first() {
            return Err(Message::Text(error.to_string_lossy().into_owned()));
        }
        if !check.dangerous_keys.is_empty() {
            return Err(Message::Key("i18n.preview.dangerousWarning".to_owned()));
        }
        let name = pack.as_object().map(|pack| text(pack, "name")).unwrap_or_default();
        let (uploader_name, hub_updated_at) = self.posted_as(&name, post).await;
        let input = SavePackInput {
            id: into.map(JsString::from),
            hub_post_id: Field::Set(JsString::from(post)),
            hub_updated_at,
            uploader_name,
            ..measured_input(pack)
        };
        let meta = language_packs::save_pack(&self.stores, input)?;
        Ok(super::files::saved_meta(&meta))
    }
}
