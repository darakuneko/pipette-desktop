// SPDX-License-Identifier: GPL-2.0-or-later
//! Shapes of the drawing as GPUI primitives. SVG centres an outline on the
//! shape's edge, and so do these.

use gpui_kit::{
    BorderStyle, Bounds, LineJoin, Path, PathBuilder, PathStyle, Pixels, Point, Rgba, StrokeOptions, Window,
    point, px, quad, size,
};
use pipette_layout::geometry::Rotation;
use pipette_layout::rect_union::{PathSegment, Point as DesignPoint, Rect, polygon_to_path};

use super::scene::Face;

/// From design pixels of the drawing to window pixels.
#[derive(Clone, Copy, Debug)]
pub(super) struct Frame {
    /// The widget's top left corner in the window.
    pub(super) origin: Point<Pixels>,
    /// The design coordinates drawn there.
    pub(super) start: DesignPoint,
    /// Window pixels per design pixel: the UI zoom.
    pub(super) zoom: f32,
}

impl Frame {
    /// A point relative to the widget.
    pub(super) fn offset(&self, (x, y): DesignPoint) -> Point<Pixels> {
        point(px((x - self.start.0) as f32 * self.zoom), px((y - self.start.1) as f32 * self.zoom))
    }

    pub(super) fn point(&self, at: DesignPoint) -> Point<Pixels> {
        self.origin + self.offset(at)
    }

    pub(super) fn rect(&self, rect: Rect) -> Bounds<Pixels> {
        Bounds::new(self.point((rect.x, rect.y)), size(self.length(rect.w), self.length(rect.h)))
    }

    pub(super) fn length(&self, value: f64) -> Pixels {
        px(value as f32 * self.zoom)
    }
}

/// An upright rounded rectangle with a fill and an outline of `width` design
/// pixels centred on its edge.
pub(super) fn rounded(
    frame: &Frame,
    rect: Rect,
    corner: f64,
    fill: Rgba,
    (width, color): (f32, Rgba),
    window: &mut Window,
) {
    let grow = f64::from(width) / 2.;
    let outer = Rect { x: rect.x - grow, y: rect.y - grow, w: rect.w + grow * 2., h: rect.h + grow * 2. };
    if outer.w <= 0. || outer.h <= 0. {
        return;
    }
    let radius = (corner + grow).min(outer.w / 2.).min(outer.h / 2.);
    let border = if width > 0. { px(width * frame.zoom) } else { px(0.) };
    window.paint_quad(quad(frame.rect(outer), frame.length(radius), fill, border, color, BorderStyle::Solid));
}

/// The outline of a face as path segments, unrotated.
pub(super) fn segments(face: &Face) -> Vec<PathSegment> {
    match face {
        Face::Path(path) => path.clone(),
        Face::Rounded { rect, corner } => {
            let Rect { x, y, w, h } = *rect;
            if !(w > 0. && h > 0.) {
                return Vec::new();
            }
            polygon_to_path(&[(x, y), (x + w, y), (x + w, y + h), (x, y + h)], *corner)
        }
        Face::Circle { cx, cy, r } => {
            let (cx, cy, r) = (*cx, *cy, *r);
            let mut path = vec![PathSegment::MoveTo((cx + r, cy))];
            for to in [(cx, cy + r), (cx - r, cy), (cx, cy - r), (cx + r, cy)] {
                path.push(PathSegment::ArcTo { radius: r, to });
            }
            path.push(PathSegment::Close);
            path
        }
    }
}

/// How a path is painted.
#[derive(Clone, Copy)]
pub(super) enum Pen<'a> {
    Fill,
    /// An outline of this many design pixels.
    Stroke(f32),
    /// A dashed outline; the lengths are design pixels.
    Dashed(f32, &'a [f32]),
}

/// The path of `outline`, turned by `rotation`; `None` for an empty one.
pub(super) fn path(
    frame: &Frame,
    outline: &[PathSegment],
    rotation: Option<Rotation>,
    pen: Pen<'_>,
) -> Option<Path> {
    if outline.is_empty() {
        return None;
    }
    let at = |p: DesignPoint| frame.point(rotation.map_or(p, |rotation| rotation.apply(p)));
    let mut builder = match pen {
        Pen::Fill => PathBuilder::fill(),
        Pen::Stroke(width) | Pen::Dashed(width, _) => PathBuilder::stroke(px(width * frame.zoom)),
    };
    if let Pen::Dashed(_, dashes) = pen {
        let dashes: Vec<Pixels> = dashes.iter().map(|&length| px(length * frame.zoom)).collect();
        builder = builder.dash_array(&dashes);
    }
    for segment in outline {
        match *segment {
            PathSegment::MoveTo(to) => builder.move_to(at(to)),
            PathSegment::LineTo(to) => builder.line_to(at(to)),
            PathSegment::ArcTo { radius, to } => {
                let radius = frame.length(radius);
                builder.arc_to(point(radius, radius), px(0.), false, true, at(to));
            }
            PathSegment::Close => builder.close(),
        }
    }
    builder.build().ok()
}

/// A polyline of `width` design pixels with round joins.
pub(super) fn polyline(frame: &Frame, points: &[DesignPoint], width: f32) -> Option<Path> {
    let (first, rest) = points.split_first()?;
    if rest.is_empty() {
        return None;
    }
    let style =
        StrokeOptions { line_width: width * frame.zoom, line_join: LineJoin::Round, ..Default::default() };
    let mut builder = PathBuilder::default().with_style(PathStyle::Stroke(style));
    builder.move_to(frame.point(*first));
    for &point in rest {
        builder.line_to(frame.point(point));
    }
    builder.build().ok()
}
