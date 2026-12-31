// SPDX-License-Identifier: GPL-2.0-or-later
//! The PDF exports against the pages the shipped app writes for the same
//! saved layouts and definitions (tests/fixtures/pdf.json, recorded by
//! scripts/port-goldens/pipette-ui-pdf.ts), and the file and thumbnail made of
//! them.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use pipette_keyboard_data::VilFile;
use pipette_layout::{
    KeyboardDefinition, LayoutOptionValues, decode_layout_options, parse_definition_layout,
    parse_layout_labels,
};
use pipette_ui::pdf::{Document, KeymapSheet, LayoutSheet, analyze_card, keymap, layout_all, layout_current};
use serde_json::Value;

/// The time the goldens were recorded with.
const STAMP: &str = "2026-01-02 03:04";

fn fixture() -> Value {
    serde_json::from_str(include_str!("fixtures/pdf.json")).unwrap()
}

fn js(value: &Value) -> pipette_js_json::Value {
    pipette_js_json::parse(&value.to_string()).unwrap()
}

/// One page as read back from a file.
struct Page {
    size: (f64, f64),
    content: Vec<String>,
}

/// The pages of `file`, following its cross references.
fn pages(file: &[u8]) -> Vec<Page> {
    // One character a byte.
    let text: String = file.iter().map(|&b| char::from(b)).collect();
    let byte_at = |offset: usize| text.char_indices().nth(offset).unwrap().0;
    let table: usize = text.rsplit("startxref\n").next().unwrap().lines().next().unwrap().parse().unwrap();
    let table = &text[byte_at(table)..];
    assert!(table.starts_with("xref\n"), "the offset of the table is wrong");
    let objects: Vec<&str> = table
        .lines()
        .skip(3)
        .take_while(|line| line.ends_with("n "))
        .enumerate()
        .map(|(i, line)| {
            let offset: usize = line.split(' ').next().unwrap().parse().unwrap();
            let object = &text[byte_at(offset)..];
            let head = format!("{} 0 obj\n", i + 1);
            assert!(object.starts_with(&head), "object {} is not where the table says", i + 1);
            object[head.len()..].split("\nendobj").next().unwrap()
        })
        .collect();
    let object = |reference: &str| objects[reference.parse::<usize>().unwrap() - 1];
    let between = |body: &str, start: &str, end: &str| {
        body.split(start).nth(1).unwrap().split(end).next().unwrap().to_owned()
    };
    let kids = between(object("2"), "/Kids [", "]");
    kids.split(" 0 R")
        .map(str::trim)
        .filter(|kid| !kid.is_empty())
        .map(|kid| {
            let page = object(kid);
            let media = between(page, "/MediaBox [0 0 ", "]");
            let mut media = media.split(' ').map(|n| n.parse::<f64>().unwrap());
            let size = (media.next().unwrap(), media.next().unwrap());
            let stream = object(&between(page, "/Contents ", " 0 R"));
            let length: usize = between(stream, "/Length ", ">>").parse().unwrap();
            let stream = between(stream, "stream\n", "\nendstream");
            assert_eq!(stream.chars().count(), length);
            Page { size, content: stream.split('\n').map(str::to_owned).collect() }
        })
        .collect()
}

/// Whether two operator lines say the same: numbers within a millionth of a
/// point, and everything else as written.
fn same(ours: &str, theirs: &str) -> bool {
    if theirs.ends_with(" Tj") {
        return ours == theirs;
    }
    let (ours, theirs): (Vec<&str>, Vec<&str>) = (ours.split(' ').collect(), theirs.split(' ').collect());
    ours.len() == theirs.len()
        && ours.iter().zip(&theirs).all(|(a, b)| match (a.parse::<f64>(), b.parse::<f64>()) {
            (Ok(a), Ok(b)) => (a - b).abs() < 1e-6,
            _ => a == b,
        })
}

fn assert_pages(case: &str, document: &Document, golden: &Value) {
    let ours = pages(&document.to_bytes());
    let golden = golden.as_array().unwrap();
    assert_eq!(ours.len(), golden.len(), "{case}: pages");
    for (number, (page, want)) in ours.iter().zip(golden).enumerate() {
        let at = format!("{case}, page {}", number + 1);
        let size = (want["width"].as_f64().unwrap(), want["height"].as_f64().unwrap());
        assert!((page.size.0 - size.0).abs() < 1e-6 && (page.size.1 - size.1).abs() < 1e-6, "{at}: size");
        let want: Vec<&str> =
            want["content"].as_array().unwrap().iter().map(|l| l.as_str().unwrap()).collect();
        for (i, (ours, theirs)) in page.content.iter().zip(&want).enumerate() {
            let before = &page.content[i.saturating_sub(4)..i];
            assert!(same(ours, theirs), "{at}, line {i}: {ours:?} for {theirs:?} after {before:?}");
        }
        assert_eq!(page.content.len(), want.len(), "{at}: lines");
    }
}

fn keymap_of(case: &Value) -> Document {
    let vil = VilFile::from_value(js(&case["vil"])).unwrap();
    let name = case["deviceName"].as_str().unwrap();
    keymap(&KeymapSheet::of_file(&vil, None, 6, name).unwrap(), STAMP)
}

fn layout_of(case: &Value) -> LayoutSheet {
    let definition = KeyboardDefinition::from_value(js(&case["definition"]));
    let packed = case["layoutOptions"].as_i64().unwrap();
    let labels = definition.layout_labels();
    LayoutSheet {
        device_name: case["deviceName"].as_str().unwrap().to_owned(),
        keys: parse_definition_layout(&definition).unwrap().layout.unwrap().keys,
        options: parse_layout_labels(labels),
        values: labels.map_or_else(LayoutOptionValues::new, |labels| decode_layout_options(packed, labels)),
    }
}

#[test]
fn keymap_pages_match_the_shipped_app() {
    for case in fixture()["keymap"].as_array().unwrap() {
        assert_pages(case["name"].as_str().unwrap(), &keymap_of(case), &case["pages"]);
    }
}

#[test]
fn layout_option_pages_match_the_shipped_app() {
    for case in fixture()["layout"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let sheet = layout_of(case);
        assert_pages(&format!("{name} (all)"), &layout_all(&sheet, STAMP), &case["all"]);
        assert_pages(&format!("{name} (current)"), &layout_current(&sheet, STAMP), &case["current"]);
    }
}

#[test]
fn the_thumbnail_is_the_first_page_at_a_pixel_a_point() {
    let cases = fixture();
    let case = &cases["keymap"][0];
    let jpeg = keymap_of(case).thumbnail().unwrap();
    assert_eq!(&jpeg[..2], [0xff, 0xd8]);
    let picture = image::load_from_memory(&jpeg).unwrap().to_rgb8();
    let size = |key: &str| case["pages"][0][key].as_f64().unwrap().ceil() as u32;
    assert_eq!(picture.dimensions(), (size("width"), size("height")));
    let dark = picture.pixels().filter(|p| p.0.iter().all(|&channel| channel < 80)).count();
    let white = picture.pixels().filter(|p| p.0.iter().all(|&channel| channel > 245)).count();
    let all = (picture.width() * picture.height()) as usize;
    assert!(dark > all / 200 && white > all / 2, "{dark} dark and {white} white of {all}");
}

#[test]
fn the_analyze_card_is_a_dark_picture_with_an_accent_stripe() {
    let card = analyze_card("Corne", "2026/01/01 00:00 – 2026/01/07 00:00", 0, "This device").unwrap();
    let picture = image::load_from_memory_with_format(&card, image::ImageFormat::Jpeg).unwrap().to_rgb8();
    assert_eq!(picture.dimensions(), (800, 450));
    let near = |at: (u32, u32), want: [u8; 3]| {
        let got = picture.get_pixel(at.0, at.1).0;
        assert!(got.iter().zip(want).all(|(g, w)| g.abs_diff(w) < 12), "{at:?}: {got:?}");
    };
    near((400, 2), [0x0e, 0xa5, 0xe9]);
    near((790, 10), [0x0f, 0x17, 0x2a]);
    near((790, 440), [0x1e, 0x29, 0x3b]);
    if let Some(path) = std::env::var_os("PIPETTE_CARD") {
        std::fs::write(path, card).unwrap();
    }
}

/// A Japanese keyboard name is drawn where the system has a font for it, as
/// the web view draws it; without one the card is made without it.
#[test]
fn the_analyze_card_writes_japanese_with_a_system_font() {
    let ink = |name: &str| {
        let card = analyze_card(name, "range", 0, "device").unwrap();
        let picture = image::load_from_memory_with_format(&card, image::ImageFormat::Jpeg).unwrap().to_rgb8();
        // The light pixels of the name's line.
        let line = (48..600u32).flat_map(|x| (128..160u32).map(move |y| (x, y)));
        line.filter(|&(x, y)| picture.get_pixel(x, y).0[0] > 120).count()
    };
    let mut fonts = fontdb::Database::new();
    fonts.load_system_fonts();
    let japanese = fonts.faces().any(|face| {
        let has = |data: &[u8], index| {
            ttf_parser::Face::parse(data, index).is_ok_and(|face| face.glyph_index('\u{65e5}').is_some())
        };
        fonts.with_face_data(face.id, has) == Some(true)
    });
    assert_eq!(ink(""), 0);
    assert_eq!(ink("\u{65e5}\u{672c}\u{8a9e}") > 100, japanese);
    if let Some(path) = std::env::var_os("PIPETTE_CARD") {
        let name = "\u{81ea}\u{4f5c}\u{30ad}\u{30fc}\u{30dc}\u{30fc}\u{30c9} Corne v4";
        std::fs::write(path, analyze_card(name, "2026/01/01 – 2026/01/07", 0, "この端末").unwrap()).unwrap();
    }
}
