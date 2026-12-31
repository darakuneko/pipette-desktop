// SPDX-License-Identifier: GPL-2.0-or-later
//! The keyboard widget's colours, fills and legend placement against what the
//! renderer's modules and components give (tests/fixtures, recorded by
//! scripts/port-goldens/pipette-ui-keyboard.ts).

use std::collections::HashMap;

use pipette_keycodes::KeycodeTable;
use pipette_layout::geometry::{encoder_face_shape, key_face_rect};
use pipette_layout::{KleKey, MatrixPos};
use pipette_ui::keyboard::{
    EncoderFlags, Fill, Heatmap, HeatmapCell, Hsl, KeyFlags, KeyLegend, KeyStyle, LabelRun, LabelTone,
    Outline, Part, chart_series_color, encoder_inner_rect, encoder_labels, encoder_style, key_labels,
    key_style, mask_inner_rect, palette_color_from_intensity,
};
use pipette_ui::theme::ColorScheme;
use pipette_ui::theme::color::parse_css_color;
use serde_json::Value;

fn fixture(name: &str) -> Value {
    let path = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
    let text = std::fs::read_to_string(&path).expect("the fixture is recorded");
    serde_json::from_str(&text).expect("the fixture is JSON")
}

fn list(value: &Value) -> &[Value] {
    value.as_array().expect("a list")
}

fn number(value: &Value) -> f64 {
    value.as_f64().expect("a number")
}

fn text(value: &Value) -> &str {
    value.as_str().expect("a string")
}

fn flag(value: &Value, name: &str) -> bool {
    value[name].as_bool().unwrap_or(false)
}

fn scheme(value: &Value) -> ColorScheme {
    match text(value) {
        "dark" => ColorScheme::Dark,
        _ => ColorScheme::Light,
    }
}

fn close(a: f64, b: f64, what: &str) {
    assert!((a - b).abs() < 1e-6, "{what}: {a} != {b}");
}

// The renderer names colours by CSS strings; the widget by type. The two are
// matched here only.

fn hsl_css(color: Hsl) -> String {
    format!("hsl({}, {}%, {}%)", color.hue, color.saturation, color.lightness)
}

fn css(color: Option<Hsl>) -> Value {
    color.map_or(Value::Null, |color| Value::String(hsl_css(color)))
}

const NAMED_FILLS: [(Fill, &str); 9] = [
    (Fill::Key, "var(--key-bg)"),
    (Fill::Hover, "var(--key-bg-hover)"),
    (Fill::Mask, "var(--key-mask-bg)"),
    (Fill::Selected, "var(--key-bg-active)"),
    (Fill::Highlighted, "var(--accent-alt)"),
    (Fill::MultiSelected, "var(--key-bg-multi-selected)"),
    (Fill::Pressed, "var(--success)"),
    (Fill::EverPressed, "#ccffcc"),
    (Fill::Duplicate, "var(--key-bg-duplicate)"),
];

/// An `hsl(h, s%, l%)` string, in any letter case and spacing.
fn parse_hsl(value: &str) -> Option<Hsl> {
    let lower = value.to_ascii_lowercase();
    let inner = lower.strip_prefix("hsl(")?.strip_suffix(')')?;
    let parts: Vec<&str> = inner.split(',').map(str::trim).collect();
    let [hue, saturation, lightness] = parts[..] else { return None };
    let number = |text: &str| text.parse::<f64>().ok();
    let percent = |text: &str| number(text.strip_suffix('%')?);
    Some(Hsl { hue: number(hue)?, saturation: percent(saturation)?, lightness: percent(lightness)? })
}

/// The fill a CSS value of the renderer is, if the widget has one for it.
fn fill_of(value: &str) -> Option<Fill> {
    let named = NAMED_FILLS.iter().find(|(_, name)| *name == value).map(|(fill, _)| *fill);
    named.or_else(|| parse_hsl(value).map(Fill::Hsl)).or_else(|| parse_css_color(value).map(Fill::Color))
}

#[test]
fn palette_and_inversion_match() {
    let golden = fixture("keyboard-colors.json");
    for case in list(&golden["intensity"]) {
        let got = palette_color_from_intensity(number(&case["value"]), scheme(&case["theme"]));
        assert_eq!(css(got), case["color"], "{case}");
    }
    for case in list(&golden["series"]) {
        let got = chart_series_color(number(&case["index"]), number(&case["total"]), scheme(&case["theme"]));
        assert_eq!(Value::String(hsl_css(got)), case["color"], "{case}");
    }
    let mut inverting = 0;
    for case in list(&golden["invert"]) {
        // A string that is no fill is never inverted by the renderer either,
        // but for `hsl()` text the test's parser does not read.
        let fill = fill_of(text(&case["fill"]));
        let got = fill.is_some_and(|fill| fill.inverts_label(scheme(&case["theme"])));
        if fill.is_some() {
            assert_eq!(Value::Bool(got), case["invert"], "{case}");
        }
        inverting += usize::from(got);
    }
    assert!(inverting > 10);
    assert!(palette_color_from_intensity(f64::NAN, ColorScheme::Light).is_none());
}

#[test]
fn heatmap_fills_match() {
    let golden = fixture("keyboard-colors.json");
    let position = |key: &str| {
        let (row, col) = key.split_once(',').expect("row,col");
        MatrixPos::new(row.parse().expect("row"), col.parse().expect("col"))
    };
    let cells: HashMap<MatrixPos, HeatmapCell> = list(&golden["heatmap"]["cells"])
        .iter()
        .map(|entry| {
            let cell = &entry[1];
            let cell = HeatmapCell {
                total: number(&cell["total"]),
                tap: number(&cell["tap"]),
                hold: number(&cell["hold"]),
            };
            (position(text(&entry[0])), cell)
        })
        .collect();
    for case in list(&golden["heatmap"]["cases"]) {
        let heatmap = Heatmap {
            cells: cells.clone(),
            max_total: number(&case["max"]["total"]),
            max_tap: number(&case["max"]["tap"]),
            max_hold: number(&case["max"]["hold"]),
        };
        let pos = position(text(&case["pos"]));
        let theme = scheme(&case["theme"]);
        assert_eq!(css(heatmap.outer_fill(pos, theme)), case["outer"], "{case}");
        assert_eq!(css(heatmap.inner_fill(pos, theme)), case["inner"], "{case}");
    }
}

/// The key a fixture describes.
fn kle_key(value: &Value) -> KleKey {
    let n = |name: &str| number(&value[name]);
    KleKey {
        x: n("x"),
        y: n("y"),
        width: n("width"),
        height: n("height"),
        x2: n("x2"),
        y2: n("y2"),
        width2: n("width2"),
        height2: n("height2"),
        rotation: n("rotation"),
        rotation_x: n("rotationX"),
        rotation_y: n("rotationY"),
        ..KleKey::default()
    }
}

fn fill_css(fill: Fill) -> String {
    match fill {
        Fill::Hsl(hsl) => hsl_css(hsl),
        Fill::Color(color) => {
            let channel = |v: f32| (v * 255.).round() as u8;
            if color.a >= 1. {
                format!("#{:02x}{:02x}{:02x}", channel(color.r), channel(color.g), channel(color.b))
            } else {
                let [r, g, b] = [color.r, color.g, color.b].map(channel);
                format!("rgba({r}, {g}, {b}, {})", (f64::from(color.a) * 10.).round() / 10.)
            }
        }
        other => {
            let named = NAMED_FILLS.iter().find(|(fill, _)| *fill == other);
            named.expect("a named fill").1.to_owned()
        }
    }
}

fn outline_css(outline: Outline) -> &'static str {
    match outline {
        Outline::Border => "var(--key-border)",
        Outline::Selected => "var(--key-bg-active)",
        Outline::MultiSelected => "var(--key-bg-multi-selected)",
    }
}

fn tone_css(tone: LabelTone) -> &'static str {
    match tone {
        LabelTone::Label => "var(--key-label)",
        LabelTone::Inverted => "var(--content-inverse)",
        LabelTone::Remap => "var(--key-label-remap)",
    }
}

fn check_paint(drawn: &Value, fill: Fill, outline: Outline, case: &Value) {
    assert_eq!(fill_css(fill), text(&drawn["fill"]), "fill of {case}");
    assert_eq!(outline_css(outline), text(&drawn["stroke"]), "stroke of {case}");
    close(f64::from(outline.width()), number(&drawn["width"]), "stroke width");
}

fn check_labels(runs: &[LabelRun], style: &KeyStyle, case: &Value) {
    let drawn = list(&case["drawn"]["labels"]);
    assert_eq!(runs.len(), drawn.len(), "labels of {case}");
    for (run, drawn) in runs.iter().zip(drawn) {
        assert_eq!(&*run.text, text(&drawn["text"]), "{case}");
        close(run.x, number(&drawn["x"]), &format!("label x of {case}"));
        close(run.y, number(&drawn["y"]), &format!("label y of {case}"));
        close(run.size, number(&drawn["size"]), &format!("label size of {case}"));
        let tone = if run.part == Part::Outer { style.label } else { style.inner_label };
        assert_eq!(tone_css(tone), text(&drawn["fill"]), "label colour of {case}");
    }
}

fn check_inner(inner: Option<(pipette_layout::rect_union::Rect, f64)>, style: &KeyStyle, case: &Value) {
    let drawn = &case["drawn"]["inner"];
    let Some((rect, corner)) = inner else {
        assert!(drawn.is_null(), "no inner rectangle expected in {case}");
        return;
    };
    for (got, name) in [(rect.x, "x"), (rect.y, "y"), (rect.w, "w"), (rect.h, "h"), (corner, "rx")] {
        close(got, number(&drawn[name]), &format!("inner {name} of {case}"));
    }
    check_paint(drawn, style.inner_fill, style.inner_outline, case);
}

/// The legend a case gives a key, from an override or from its keycode.
fn key_legend(table: &KeycodeTable, remap: &Value, props: &Value) -> KeyLegend {
    let given = &props["labelOverride"];
    if !given.is_null() {
        return KeyLegend {
            outer: text(&given["outer"]).to_owned().into(),
            inner: text(&given["inner"]).to_owned().into(),
            masked: flag(given, "masked"),
        };
    }
    let apply = |id: &str| remap[id].as_str().unwrap_or(id).to_owned();
    let apply: &dyn Fn(&str) -> String = &apply;
    KeyLegend::key(
        table,
        props["keycode"].as_str().unwrap_or("KC_A"),
        props["maskKeycode"].as_str(),
        flag(props, "remapLabel").then_some(apply),
    )
}

#[test]
fn keys_are_coloured_and_labelled_as_key_widget_draws_them() {
    let golden = fixture("keyboard-widgets.json");
    let table = KeycodeTable::new(6);
    let cases = list(&golden["keyCases"]);
    assert!(cases.len() > 900);
    for case in cases {
        let key = kle_key(&golden["keys"][number(&case["key"]) as usize]);
        let props = &case["props"];
        let scale = number(&case["scale"]);
        let theme = scheme(&case["theme"]);
        let legend = key_legend(&table, &golden["remap"], props);
        let hsl = |name: &str| props[name].as_str().map(|v| parse_hsl(v).expect("an hsl fill"));
        let flags = KeyFlags {
            masked: legend.masked,
            pressed: flag(props, "pressed"),
            selected: flag(props, "selected"),
            selected_mask_part: flag(props, "selectedMaskPart"),
            selected_fill: props["selectedFill"].as_bool().unwrap_or(true),
            multi_selected: flag(props, "multiSelected"),
            highlighted: flag(props, "highlighted"),
            ever_pressed: flag(props, "everPressed"),
            flashed: flag(props, "flashed"),
            remapped: flag(props, "remapped"),
            hover: None,
            heatmap_outer: hsl("heatmapOuterFill"),
            heatmap_inner: hsl("heatmapInnerFill"),
            custom: props["customFill"].as_str().map(|v| fill_of(v).expect("a colour")),
        };
        let style = key_style(&flags, theme);
        let drawn = &case["drawn"];
        check_paint(&drawn["face"], style.fill, style.outline, case);
        assert_eq!(flags.flashed, !drawn["flash"].is_null(), "flash of {case}");

        let face = key_face_rect(&key, scale);
        let inner = if legend.masked { mask_inner_rect(face, scale) } else { None };
        check_inner(inner, &style, case);
        check_labels(&key_labels(&legend, face, scale), &style, case);
    }
}

#[test]
fn encoders_are_coloured_and_labelled_as_encoder_widget_draws_them() {
    let golden = fixture("keyboard-widgets.json");
    let table = KeycodeTable::new(6);
    let cases = list(&golden["encoderCases"]);
    assert!(cases.len() > 500);
    for case in cases {
        let key = kle_key(&golden["encoders"][number(&case["key"]) as usize]);
        let props = &case["props"];
        let scale = number(&case["scale"]);
        let legend = KeyLegend::encoder(&table, text(&case["keycode"]));
        let flags = EncoderFlags {
            masked: legend.masked,
            selected: flag(props, "selected"),
            selected_mask_part: flag(props, "selectedMaskPart"),
            remapped: flag(props, "remapped"),
        };
        let style = encoder_style(&flags);
        let drawn = &case["drawn"];
        check_paint(&drawn["face"], style.fill, style.outline, case);
        assert_eq!(flag(props, "flashed"), !drawn["flash"].is_null(), "flash of {case}");

        let circle = encoder_face_shape(&key, scale);
        check_inner(legend.masked.then(|| encoder_inner_rect(circle)), &style, case);
        check_labels(&encoder_labels(&legend, circle, scale), &style, case);
    }
}
