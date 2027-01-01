// SPDX-License-Identifier: GPL-2.0-or-later
//! The values a message is called with: the options object of `t(key, {...})`.

use std::borrow::Cow;

/// One value of [`Args`].
#[derive(Clone, Debug, PartialEq)]
pub enum Arg {
    /// A string. A `count` of this kind picks no plural form.
    Text(String),
    /// A number, written in a message as JavaScript writes it.
    Number(f64),
    /// A value the caller names but does not have: its placeholder is
    /// written as nothing, while the placeholder of a name that is not given
    /// at all is left as it is.
    Undefined,
}

impl Arg {
    /// The text a placeholder writes for the value; `None` for
    /// [`Arg::Undefined`].
    pub(crate) fn text(&self) -> Option<Cow<'_, str>> {
        match self {
            Arg::Text(text) => Some(Cow::Borrowed(text)),
            Arg::Number(n) => Some(Cow::Owned(crate::js::number(*n))),
            Arg::Undefined => None,
        }
    }
}

impl From<&str> for Arg {
    fn from(value: &str) -> Self {
        Arg::Text(value.to_owned())
    }
}

impl From<String> for Arg {
    fn from(value: String) -> Self {
        Arg::Text(value)
    }
}

impl From<&String> for Arg {
    fn from(value: &String) -> Self {
        Arg::Text(value.clone())
    }
}

impl<T: Into<Arg>> From<Option<T>> for Arg {
    fn from(value: Option<T>) -> Self {
        value.map_or(Arg::Undefined, Into::into)
    }
}

macro_rules! number_arg {
    ($($kind:ty),*) => {$(
        impl From<$kind> for Arg {
            fn from(value: $kind) -> Self {
                Arg::Number(f64::from(value))
            }
        }
    )*};
}
number_arg!(f64, i32, u32, i16, u16, i8, u8);

macro_rules! wide_number_arg {
    ($($kind:ty),*) => {$(
        impl From<$kind> for Arg {
            fn from(value: $kind) -> Self {
                // Rounded past 2^53, as a JavaScript number is.
                #[allow(clippy::cast_precision_loss)]
                Arg::Number(value as f64)
            }
        }
    )*};
}
wide_number_arg!(i64, u64, isize, usize);

/// The named values of one call. `count` picks the plural form;
/// `defaultValue` is the message of a key no catalog has.
///
/// ```
/// use pipette_i18n::{Args, Catalog};
///
/// let pack = pipette_js_json::parse(
///     r#"{"files_one": "{{count}} file of {{total}}", "files_other": "{{count}} files of {{total}}"}"#,
/// )?;
/// let text = Catalog::with_pack("p", &pack).t("files", &Args::new().with("count", 1).with("total", 3));
/// assert_eq!(text, "1 file of 3");
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Args {
    entries: Vec<(String, Arg)>,
}

impl Args {
    pub const fn new() -> Self {
        Self { entries: Vec::new() }
    }

    /// Sets `name`, replacing the value it had.
    #[must_use]
    pub fn with(mut self, name: impl Into<String>, value: impl Into<Arg>) -> Self {
        self.set(name, value);
        self
    }

    /// Sets `name`, replacing the value it had.
    pub fn set(&mut self, name: impl Into<String>, value: impl Into<Arg>) {
        let name = name.into();
        let value = value.into();
        match self.entries.iter_mut().find(|(have, _)| *have == name) {
            Some(entry) => entry.1 = value,
            None => self.entries.push((name, value)),
        }
    }

    pub fn get(&self, name: &str) -> Option<&Arg> {
        self.entries.iter().find(|(have, _)| have == name).map(|(_, value)| value)
    }
}
