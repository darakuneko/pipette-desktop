// SPDX-License-Identifier: GPL-2.0-or-later
//! The characters of a card: Liberation Sans's, and for one it lacks (a
//! Japanese name) a font of the system, as the web view draws it. A character
//! no font has is left out.

use fontdb::{Database, FaceInfo, ID, Style};
use tiny_skia::Path;
use ttf_parser::Face;

use super::raster::glyph;

/// A character as a face draws it: its outline in font units, none for a
/// blank one, and its size and advance in them.
pub(super) struct Glyph {
    pub(super) path: Option<Path>,
    pub(super) units_per_em: f32,
    pub(super) advance: f32,
}

fn glyph_of(face: &Face, c: char) -> Option<Glyph> {
    let id = face.glyph_index(c)?;
    let advance = f32::from(face.glyph_hor_advance(id).unwrap_or(0));
    Some(Glyph { path: glyph(face, c), units_per_em: f32::from(face.units_per_em()), advance })
}

/// Which of two faces with a character is taken: an upright one, then a sans
/// serif, then one for Japanese, then the closest weight.
fn rank(info: &FaceInfo, bold: bool) -> (bool, bool, bool, u16) {
    let family = info.families.first().map(|(name, _)| name.to_lowercase()).unwrap_or_default();
    let sans = ["sans", "gothic", "hiragino", "meiryo"].iter().any(|word| family.contains(word));
    let japanese = family.contains("jp") || family.contains("japan");
    let weight = info.weight.0.abs_diff(if bold { 700 } else { 400 });
    (info.style != Style::Normal, !sans, !japanese, weight)
}

/// The system's fonts, read when a character first needs them.
#[derive(Default)]
pub(super) struct SystemFonts {
    fonts: Option<Database>,
    /// The face of the last character found, tried first for the next.
    last: Option<(bool, ID)>,
}

impl SystemFonts {
    pub(super) fn glyph(&mut self, c: char, bold: bool) -> Option<Glyph> {
        let fonts = self.fonts.get_or_insert_with(|| {
            let mut fonts = Database::new();
            fonts.load_system_fonts();
            fonts
        });
        let in_face = |id: ID| {
            fonts.with_face_data(id, |data, index| glyph_of(&Face::parse(data, index).ok()?, c)).flatten()
        };
        if let Some((_, id)) = self.last.filter(|last| last.0 == bold)
            && let Some(found) = in_face(id)
        {
            return Some(found);
        }
        let mut faces: Vec<&FaceInfo> = fonts.faces().collect();
        faces.sort_by_cached_key(|info| rank(info, bold));
        let (id, found) = faces.iter().find_map(|info| Some((info.id, in_face(info.id)?)))?;
        self.last = Some((bold, id));
        Some(found)
    }
}
