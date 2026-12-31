// SPDX-License-Identifier: GPL-2.0-or-later
//! The marked-up messages (react-i18next's `<Trans components>`): a message
//! split at the tags of the components the caller draws.

use crate::args::Args;
use crate::translate::Catalog;

/// A piece of a marked-up message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Span {
    Text(String),
    /// `<name>children</name>`, where `name` is one of the components the
    /// caller asked for. The children are one text, or none.
    Tag {
        name: String,
        children: Vec<Span>,
    },
}

struct Component<'a> {
    name: &'a str,
    open: String,
    close: String,
    /// Cleared once no closing tag follows, so that it is not searched for
    /// again.
    closes: bool,
}

fn text(text: &str) -> Option<Span> {
    (!text.is_empty()).then(|| Span::Text(text.to_owned()))
}

/// Splits at each `<name>...</name>` of `components`, from left to right;
/// tags do not nest, and everything else is text.
fn split(message: &str, components: &[&str]) -> Vec<Span> {
    let mut components: Vec<Component> = components
        .iter()
        .map(|&name| Component { name, open: format!("<{name}>"), close: format!("</{name}>"), closes: true })
        .collect();
    let mut spans = Vec::new();
    let (mut copied, mut from) = (0, 0);
    while let Some(found) = message[from..].find('<') {
        let at = from + found;
        from = at + 1;
        let rest = &message[at..];
        let Some(component) = components.iter_mut().find(|c| c.closes && rest.starts_with(&c.open)) else {
            continue;
        };
        let inner = &rest[component.open.len()..];
        let Some(len) = inner.find(&component.close) else {
            component.closes = false;
            continue;
        };
        spans.extend(text(&message[copied..at]));
        let children = text(&inner[..len]).into_iter().collect();
        spans.push(Span::Tag { name: component.name.to_owned(), children });
        copied = at + component.open.len() + len + component.close.len();
        from = copied;
    }
    spans.extend(text(&message[copied..]));
    spans
}

impl Catalog {
    /// The message of `key` as spans. `components` are the tag names the
    /// caller draws (the `components` of `<Trans>`).
    pub fn rich(&self, key: &str, args: &Args, components: &[&str]) -> Vec<Span> {
        split(&self.t(key, args), components)
    }
}
