// SPDX-License-Identifier: GPL-2.0-or-later
//! A keyboard file as read, with what reading it could not take over.

use crate::vil_file::VilFile;

use super::report::{Place, Skipped};

#[derive(Clone, Debug, PartialEq)]
pub struct LayoutFile {
    pub file: VilFile,
    /// Places whose value in the file could not be read: the values `file`
    /// holds there are not to be applied.
    pub lost: Vec<Skipped>,
    /// Places the file does not mention although `file` holds a value there.
    pub unmentioned: Vec<Place>,
    /// Macros taken without the text characters a macro cannot type. The user
    /// is to confirm these before the file is applied.
    pub text_left_out: Vec<usize>,
}

impl From<VilFile> for LayoutFile {
    /// A file taken as it is: a snapshot or a backup.
    fn from(file: VilFile) -> Self {
        Self { file, lost: Vec::new(), unmentioned: Vec::new(), text_left_out: Vec::new() }
    }
}
