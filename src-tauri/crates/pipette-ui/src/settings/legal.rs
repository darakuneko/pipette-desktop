// SPDX-License-Identifier: GPL-2.0-or-later
//! The legal text of the About tab (legal-content.ts), in English as there.

/// The sections, each a title and its paragraphs.
pub const LEGAL_SECTIONS: [(&str, &[&str]); 5] = [
    (
        "Legal Information",
        &[
            "Pipette is open-source software distributed under the GPL-3.0-or-later license.",
            "Pipette communicates with connected keyboards via USB HID. Keymap changes are written directly to the keyboard\u{2019}s firmware.",
            "Pipette stores application settings and saved keymaps locally. This data remains on your device unless you explicitly enable sync or upload to Pipette Hub.",
        ],
    ),
    (
        "Google Drive Integration",
        &[
            "If synchronization is enabled, Pipette uses Google Drive appDataFolder to store encrypted sync data. The appDataFolder is not regular Google Drive storage \u{2014} it is a hidden, app-specific folder that only Pipette can access. Your personal Drive files are never touched.",
        ],
    ),
    (
        "Pipette Hub Service",
        &[
            "Data uploaded to Pipette Hub is subject to Pipette Hub\u{2019}s Terms of Service. Uploaded content (keymaps, thumbnails, metadata) is stored on Pipette Hub\u{2019}s servers and may be publicly visible.",
        ],
    ),
    (
        "Typing Test Text Sources",
        &[
            "Tatoeba-based Typing Test sentence packs are curated from the Tatoeba Project (https://tatoeba.org) and its contributors. Most language packs are licensed under CC BY 2.0 FR (https://creativecommons.org/licenses/by/2.0/fr/); the English, Bangla, Kabyle, and Russian packs are dedicated to the public domain under CC0 1.0 (https://creativecommons.org/publicdomain/zero/1.0/).",
            "These packs are a curated, modified snapshot of the Tatoeba corpus (filtered, de-duplicated, and length-limited), not the original data.",
            "Aozora Bunko catalog works are texts whose Japanese copyright has expired or been explicitly waived by the rights holder, and are in the public domain. Catalog metadata (titles, authors) is derived from Aozora Bunko's official index (https://www.aozora.gr.jp/) and provided via Pipette Hub; work texts are downloaded directly from Aozora Bunko. Ruby and editorial annotation markup is programmatically cleaned during import.",
        ],
    ),
    (
        "Disclaimer",
        &[
            "Pipette is provided as-is, without warranty of any kind. Use of the software is at your own risk.",
        ],
    ),
];
