// SPDX-License-Identifier: GPL-2.0-or-later
//! A [`Document`] as a PDF file, with the content streams jsPDF writes and
//! the standard Helvetica fonts, which a viewer brings itself.

use std::fmt::Write as _;

use super::canvas::{Color, Document, Font, Op, Page, Style, Text};

const FONTS: [Font; 3] = [Font::Normal, Font::Bold, Font::Italic];
/// The objects before the first page: the catalog, the page tree and the
/// fonts.
const BEFORE_PAGES: usize = 2 + FONTS.len();

/// A number as `toFixed(16)` writes it, without its trailing zeros.
fn number(value: f64) -> String {
    let mut text = format!("{value:.16}");
    text.truncate(text.trim_end_matches('0').len());
    text
}

fn color(color: Color, gray: &str, rgb: &str) -> String {
    let part = |value: f64| {
        let mut text = format!("{value:.*}", color.digits);
        text.truncate(text.trim_end_matches('0').len());
        text
    };
    let [r, g, b] = color.parts;
    if color.gray {
        format!("{} {gray}", part(r))
    } else {
        format!("{} {} {} {rgb}", part(r), part(g), part(b))
    }
}

fn numbers(values: &[f64]) -> String {
    values.iter().map(|&v| number(v)).collect::<Vec<_>>().join(" ")
}

fn text_lines(text: &Text, out: &mut Vec<u8>) {
    let head = format!(
        "BT\n/F{} {} Tf\n{} TL\n{}\n{} {} Td\n(",
        text.font.resource(),
        text.size,
        number(text.size * 1.15),
        color(text.color, "g", "rg"),
        number(text.at.0),
        number(text.at.1),
    );
    out.extend_from_slice(head.as_bytes());
    for &byte in &text.bytes {
        if matches!(byte, b'\\' | b'(' | b')') {
            out.push(b'\\');
        }
        out.push(byte);
    }
    out.extend_from_slice(b") Tj\nET");
}

/// The content stream of `page`.
pub(super) fn content(page: &Page) -> Vec<u8> {
    let mut out = Vec::new();
    for op in &page.ops {
        if !out.is_empty() {
            out.push(b'\n');
        }
        let line = match op {
            Op::LineWidth(width) => format!("{} w", number(*width)),
            Op::Stroke(c) => color(*c, "G", "RG"),
            Op::Fill(c) => color(*c, "g", "rg"),
            Op::Move(x, y) => format!("{} m", numbers(&[*x, *y])),
            Op::Line(x, y) => format!("{} l", numbers(&[*x, *y])),
            Op::Curve(points) => format!("{} c", numbers(points)),
            Op::Close => "h".to_owned(),
            Op::Paint(Style::Stroke) => "S".to_owned(),
            Op::Paint(Style::FillStroke) => "B".to_owned(),
            Op::Save => "q".to_owned(),
            Op::Restore => "Q".to_owned(),
            Op::Transform(matrix) => format!("{} cm", numbers(matrix)),
            Op::Text(text) => {
                text_lines(text, &mut out);
                continue;
            }
        };
        out.extend_from_slice(line.as_bytes());
    }
    out
}

/// Appends the objects of a file and keeps where each starts.
#[derive(Default)]
struct Objects {
    bytes: Vec<u8>,
    starts: Vec<usize>,
}

impl Objects {
    fn add(&mut self, body: &[u8]) {
        self.starts.push(self.bytes.len());
        let head = format!("{} 0 obj\n", self.starts.len());
        self.bytes.extend_from_slice(head.as_bytes());
        self.bytes.extend_from_slice(body);
        self.bytes.extend_from_slice(b"\nendobj\n");
    }
}

impl Document {
    /// The document as a PDF file.
    pub fn to_bytes(&self) -> Vec<u8> {
        // The bytes above 127 in the comment say that the file is binary.
        let mut objects = Objects { bytes: b"%PDF-1.3\n%\xe2\xe3\xcf\xd3\n".to_vec(), ..Objects::default() };
        objects.add(b"<</Type /Catalog /Pages 2 0 R>>");
        // Each page is followed by its contents.
        let kids: Vec<String> =
            (0..self.pages.len()).map(|i| format!("{} 0 R", BEFORE_PAGES + 1 + i * 2)).collect();
        let tree = format!("<</Type /Pages /Kids [{}] /Count {}>>", kids.join(" "), self.pages.len());
        objects.add(tree.as_bytes());
        let mut resources = String::new();
        for (i, font) in FONTS.into_iter().enumerate() {
            let body = format!(
                "<</Type /Font /Subtype /Type1 /BaseFont /{} /Encoding /WinAnsiEncoding>>",
                font.base()
            );
            objects.add(body.as_bytes());
            // Writing to a `String` does not fail.
            let _ = write!(resources, "/F{} {} 0 R ", font.resource(), 3 + i);
        }
        for (i, page) in self.pages.iter().enumerate() {
            let body = format!(
                "<</Type /Page /Parent 2 0 R /Resources <</Font <<{resources}>>>> /MediaBox [0 0 {} {}] /Contents {} 0 R>>",
                number(page.width),
                number(page.height),
                BEFORE_PAGES + 2 + i * 2,
            );
            objects.add(body.as_bytes());
            let stream = content(page);
            let mut body = format!("<</Length {}>>\nstream\n", stream.len()).into_bytes();
            body.extend_from_slice(&stream);
            body.extend_from_slice(b"\nendstream");
            objects.add(&body);
        }
        let Objects { mut bytes, starts } = objects;
        let table = bytes.len();
        let mut end = format!("xref\n0 {}\n0000000000 65535 f \n", starts.len() + 1);
        for start in &starts {
            let _ = writeln!(end, "{start:010} 00000 n ");
        }
        let _ = write!(end, "trailer\n<</Size {} /Root 1 0 R>>\nstartxref\n{table}\n%%EOF", starts.len() + 1);
        bytes.extend_from_slice(end.as_bytes());
        bytes
    }
}
