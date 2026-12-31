// SPDX-License-Identifier: GPL-2.0-or-later
//! The drawing commands of a document, kept as the calls of the shipped app's
//! PDF library (jsPDF) make them: millimetres from the page's top left in,
//! PDF points and operators out. [`Document::to_bytes`] writes them as a PDF
//! and the thumbnail draws the same ones.

use super::metrics::{BOLD, ITALIC, Metrics, NORMAL};

/// PDF points in a millimetre.
pub(super) const POINTS: f64 = 72. / 25.4;
/// The distance between lines, in font sizes.
const LINE_HEIGHT: f64 = 1.15;
/// The line width a document starts with, in millimetres.
const FIRST_LINE_WIDTH: f64 = 0.200025;
/// A4 landscape as the library names it, in points.
const A4: (f64, f64) = (841.89, 595.28);
/// The share of a quarter circle's radius its Bézier handles take.
pub(super) const ARC: f64 = 4. / 3. * (std::f64::consts::SQRT_2 - 1.);

/// A face of Helvetica.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Font {
    Normal,
    Bold,
    Italic,
}

impl Font {
    pub(super) fn metrics(self) -> &'static Metrics {
        match self {
            Self::Normal => &NORMAL,
            Self::Bold => &BOLD,
            Self::Italic => &ITALIC,
        }
    }

    /// The name the content streams give the font.
    pub(super) fn resource(self) -> u8 {
        match self {
            Self::Normal => 1,
            Self::Bold => 2,
            Self::Italic => 3,
        }
    }

    pub(super) fn base(self) -> &'static str {
        match self {
            Self::Normal => "Helvetica",
            Self::Bold => "Helvetica-Bold",
            Self::Italic => "Helvetica-Oblique",
        }
    }
}

/// The advance of `byte` in font sizes.
pub(super) fn advance(font: Font, byte: u8) -> f64 {
    let at = usize::from(byte.saturating_sub(32));
    f64::from(font.metrics().widths.get(at).copied().unwrap_or(0)) / 100.
}

/// A colour as it is written: rounded to `digits` places, one part for gray.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Color {
    pub(super) parts: [f64; 3],
    pub(super) gray: bool,
    pub(super) digits: usize,
}

impl Color {
    fn new([r, g, b]: [u8; 3], digits: usize) -> Self {
        let round = |channel: u8| {
            let scale = 10f64.powi(i32::try_from(digits).unwrap_or(2));
            (f64::from(channel) / 255. * scale).round() / scale
        };
        Self { parts: [round(r), round(g), round(b)], gray: r == g && g == b, digits }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Style {
    Stroke,
    FillStroke,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Text {
    pub(super) font: Font,
    pub(super) size: f64,
    pub(super) color: Color,
    /// The baseline's start, in points from the bottom left.
    pub(super) at: (f64, f64),
    /// WinAnsi bytes.
    pub(super) bytes: Vec<u8>,
}

/// One operator, in points from the page's bottom left.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Op {
    LineWidth(f64),
    Stroke(Color),
    Fill(Color),
    Move(f64, f64),
    Line(f64, f64),
    Curve([f64; 6]),
    Close,
    Paint(Style),
    Save,
    Restore,
    Transform([f64; 6]),
    Text(Text),
}

pub(super) struct Page {
    /// Points.
    pub(super) width: f64,
    pub(super) height: f64,
    /// The height the page was laid out for, in millimetres.
    pub(super) millimetres: f64,
    pub(super) ops: Vec<Op>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Align {
    Left,
    Center,
    Right,
}

/// A step of a path, from where the one before ended.
#[derive(Clone, Copy, Debug)]
pub(super) enum Step {
    Line(f64, f64),
    Curve([f64; 6]),
}

/// The pages of one export.
pub struct Document {
    pub(super) pages: Vec<Page>,
}

/// Draws a document page by page.
pub(super) struct Canvas {
    document: Document,
    current: usize,
    line_width: f64,
    stroke: Color,
    text_color: Color,
    font: Font,
    size: f64,
}

impl Canvas {
    /// A document whose first page is `width` by `height` millimetres.
    pub(super) fn new(width: f64, height: f64) -> Self {
        let mut canvas = Self::empty();
        canvas.add_page(width, height);
        canvas
    }

    /// A document that starts with an A4 landscape page, which is a little
    /// off its millimetres.
    pub(super) fn a4() -> Self {
        let mut canvas = Self::empty();
        canvas.push_page(A4, 210.);
        canvas
    }

    fn empty() -> Self {
        let black = Color::new([0; 3], 2);
        Self {
            document: Document { pages: Vec::new() },
            current: 0,
            line_width: FIRST_LINE_WIDTH,
            stroke: black,
            text_color: Color::new([0; 3], 3),
            font: Font::Normal,
            size: 16.,
        }
    }

    pub(super) fn finish(self) -> Document {
        self.document
    }

    pub(super) fn add_page(&mut self, width: f64, height: f64) {
        self.push_page((width * POINTS, height * POINTS), height);
    }

    fn push_page(&mut self, (width, height): (f64, f64), millimetres: f64) {
        let ops = vec![Op::LineWidth(self.line_width * POINTS), Op::Stroke(self.stroke)];
        self.document.pages.push(Page { width, height, millimetres, ops });
        self.current = self.document.pages.len() - 1;
    }

    pub(super) fn pages(&self) -> usize {
        self.document.pages.len()
    }

    /// Draws on the page `index` from here on.
    pub(super) fn set_page(&mut self, index: usize) {
        self.current = index;
    }

    fn page(&mut self) -> &mut Page {
        &mut self.document.pages[self.current]
    }

    /// The height the current page was laid out for, in millimetres.
    pub(super) fn laid_out_height(&self) -> f64 {
        self.document.pages[self.current].millimetres
    }

    fn page_height(&self) -> f64 {
        self.document.pages[self.current].height
    }

    fn push(&mut self, op: Op) {
        self.page().ops.push(op);
    }

    /// The point `(x, y)` millimetres from the top left.
    fn point(&self, x: f64, y: f64) -> (f64, f64) {
        (x * POINTS, self.page_height() - y * POINTS)
    }

    pub(super) fn set_line_width(&mut self, width: f64) {
        self.line_width = width;
        self.push(Op::LineWidth(width * POINTS));
    }

    pub(super) fn set_draw_gray(&mut self, gray: u8) {
        self.stroke = Color::new([gray; 3], 2);
        self.push(Op::Stroke(self.stroke));
    }

    pub(super) fn set_fill_color(&mut self, color: [u8; 3]) {
        self.push(Op::Fill(Color::new(color, 2)));
    }

    pub(super) fn set_fill_gray(&mut self, gray: u8) {
        self.set_fill_color([gray; 3]);
    }

    pub(super) fn set_text_color(&mut self, color: [u8; 3]) {
        self.text_color = Color::new(color, 3);
    }

    pub(super) fn set_text_gray(&mut self, gray: u8) {
        self.set_text_color([gray; 3]);
    }

    pub(super) fn set_font(&mut self, font: Font) {
        self.font = font;
    }

    pub(super) fn set_font_size(&mut self, size: f64) {
        self.size = size;
    }

    /// The width of `text` in millimetres, with the kerning jsPDF measures
    /// with (`getTextWidth`).
    pub(super) fn text_width(&self, text: &str) -> f64 {
        let bytes = latin1(text);
        let kerning = self.font.metrics().kerning;
        let mut before = 0;
        let mut width = 0.;
        for &byte in &bytes {
            let found = kerning.binary_search_by_key(&(byte, before), |&(c, p, _)| (c, p));
            let shift = found.map_or(0., |at| f64::from(kerning[at].2) / 100.);
            width += advance(self.font, byte) + shift;
            before = byte;
        }
        width * self.size / POINTS
    }

    /// Writes `text` at `(x, y)`, the middle of the line there when `middle`,
    /// else its baseline.
    pub(super) fn text(&mut self, text: &str, x: f64, y: f64, align: Align, middle: bool) {
        if text.is_empty() {
            return;
        }
        let bytes = latin1(text);
        let height = self.size / POINTS;
        let y = if middle { y + (height / 2. - height * (LINE_HEIGHT - 1.)) } else { y };
        // The alignment is measured without kerning, which the PDF does not
        // apply either.
        let width: f64 = bytes.iter().map(|&b| advance(self.font, b)).sum::<f64>() * self.size / POINTS;
        let x = match align {
            Align::Left => x,
            Align::Center => x - width / 2.,
            Align::Right => x - width,
        };
        let at = self.point(x, y);
        let text = Text { font: self.font, size: self.size, color: self.text_color, at, bytes };
        self.push(Op::Text(text));
    }

    /// A closed path from `(x, y)`, painted as `style`.
    pub(super) fn path(&mut self, steps: &[Step], x: f64, y: f64, style: Style) {
        let start = self.point(x, y);
        self.push(Op::Move(start.0, start.1));
        let (mut x, mut y) = (x, y);
        for step in steps {
            match *step {
                Step::Line(dx, dy) => {
                    (x, y) = (x + dx, y + dy);
                    let to = self.point(x, y);
                    self.push(Op::Line(to.0, to.1));
                }
                Step::Curve([x1, y1, x2, y2, dx, dy]) => {
                    let first = self.point(x + x1, y + y1);
                    let second = self.point(x + x2, y + y2);
                    (x, y) = (x + dx, y + dy);
                    let to = self.point(x, y);
                    self.push(Op::Curve([first.0, first.1, second.0, second.1, to.0, to.1]));
                }
            }
        }
        self.push(Op::Close);
        self.push(Op::Paint(style));
    }

    pub(super) fn rounded_rect(&mut self, x: f64, y: f64, w: f64, h: f64, radius: f64, style: Style) {
        let (rx, ry) = (radius.min(w * 0.5), radius.min(h * 0.5));
        let steps = [
            Step::Line(w - 2. * rx, 0.),
            Step::Curve([rx * ARC, 0., rx, ry - ry * ARC, rx, ry]),
            Step::Line(0., h - 2. * ry),
            Step::Curve([0., ry * ARC, -(rx * ARC), ry, -rx, ry]),
            Step::Line(-w + 2. * rx, 0.),
            Step::Curve([-(rx * ARC), 0., -rx, -(ry * ARC), -rx, -ry]),
            Step::Line(0., -h + 2. * ry),
            Step::Curve([0., -(ry * ARC), rx * ARC, -ry, rx, -ry]),
        ];
        self.path(&steps, x + rx, y, style);
    }

    pub(super) fn circle(&mut self, x: f64, y: f64, r: f64, style: Style) {
        let handle = ARC * r;
        let start = self.point(x + r, y);
        self.push(Op::Move(start.0, start.1));
        for [a, b, c] in [
            [(x + r, y - handle), (x + handle, y - r), (x, y - r)],
            [(x - handle, y - r), (x - r, y - handle), (x - r, y)],
            [(x - r, y + handle), (x - handle, y + r), (x, y + r)],
            [(x + handle, y + r), (x + r, y + handle), (x + r, y)],
        ] {
            let (a, b, c) = (self.point(a.0, a.1), self.point(b.0, b.1), self.point(c.0, c.1));
            self.push(Op::Curve([a.0, a.1, b.0, b.1, c.0, c.1]));
        }
        self.push(Op::Paint(style));
    }

    pub(super) fn save(&mut self) {
        self.push(Op::Save);
    }

    pub(super) fn restore(&mut self) {
        self.push(Op::Restore);
    }

    /// Turns what follows `degrees` clockwise around `(x, y)` millimetres
    /// from the top left.
    pub(super) fn rotate(&mut self, degrees: f64, x: f64, y: f64) {
        let (x, y) = self.point(x, y);
        let (sin, cos) = (-degrees).to_radians().sin_cos();
        self.push(Op::Transform([cos, sin, -sin, cos, x * (1. - cos) + y * sin, y * (1. - cos) - x * sin]));
    }
}

/// `text` in WinAnsi; the exports take out what it cannot hold beforehand.
fn latin1(text: &str) -> Vec<u8> {
    text.chars().map(|c| u8::try_from(c).unwrap_or(b'?')).collect()
}
