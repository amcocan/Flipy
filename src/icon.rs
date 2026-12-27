//! The menu-bar penguin, drawn as a template image so AppKit tints it for
//! light and dark menu bars. Black is "ink"; cleared pixels show the bar.
//!
//! The shape is the black path of assets/Flipy02.svg, which is also the
//! source of the app icon (see scripts/make-art.swift). Its white path is
//! left out: templates only use opacity, so it would fill in the face.

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::Bool;
use objc2_app_kit::{
    NSBezierPath, NSColor, NSCompositingOperation, NSGraphicsContext, NSImage, NSWindingRule,
};
use objc2_foundation::{NSPoint, NSRect, NSSize};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Variant {
    Normal,
    /// Penguin with a "!" badge: Accessibility permission is missing.
    NeedsPermission,
}

const SIZE: f64 = 18.0;

const SVG: &str = include_str!("../assets/Flipy02.svg");
/// Side of the SVG's square viewBox.
const VIEW_BOX: f64 = 1080.0;
/// SVG units to points: makes the penguin about 17 points tall.
const SCALE: f64 = 0.016;

/// (centre x, centre y, radius) on the 18-point grid.
type Circle = (f64, f64, f64);

/// An SVG path command with absolute coordinates.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Segment {
    Move([f64; 2]),
    Line([f64; 2]),
    Curve([f64; 6]),
    Close,
}

/// The `d` attribute of the first (black) path in `svg`.
fn first_path(svg: &str) -> Option<&str> {
    let (_, rest) = svg.split_once("<path d=\"")?;
    rest.split_once('"').map(|(d, _)| d)
}

/// Parses path data made of absolute M, L, C and Z commands, the only ones
/// the artwork uses. Returns `None` for anything else.
fn parse_path(d: &str) -> Option<Vec<Segment>> {
    fn numbers<const N: usize>(args: &str) -> Option<[f64; N]> {
        let values: Result<Vec<f64>, _> = args
            .split([' ', ',', '\n', '\t'])
            .filter(|s| !s.is_empty())
            .map(str::parse)
            .collect();
        values.ok()?.try_into().ok()
    }

    let mut segments = Vec::new();
    let mut rest = d.trim();
    while let Some(command) = rest.chars().next() {
        let args = &rest[command.len_utf8()..];
        let end = args
            .find(|c: char| c.is_ascii_alphabetic())
            .unwrap_or(args.len());
        segments.push(match command {
            'M' => Segment::Move(numbers(&args[..end])?),
            'L' => Segment::Line(numbers(&args[..end])?),
            'C' => Segment::Curve(numbers(&args[..end])?),
            'Z' if args[..end].trim().is_empty() => Segment::Close,
            _ => return None,
        });
        rest = &args[end..];
    }
    Some(segments)
}

/// Maps SVG coordinates (y down) to the centred 18-point grid (y up).
fn to_grid(x: f64, y: f64) -> NSPoint {
    NSPoint::new(
        SIZE / 2.0 + (x - VIEW_BOX / 2.0) * SCALE,
        SIZE / 2.0 - (y - VIEW_BOX / 2.0) * SCALE,
    )
}

fn penguin_path() -> Retained<NSBezierPath> {
    let path = NSBezierPath::bezierPath();
    // The face, belly and eyes are nested subpaths.
    path.setWindingRule(NSWindingRule::EvenOdd);
    // The SVG is compiled in and a test checks that it parses.
    for segment in first_path(SVG).and_then(parse_path).unwrap_or_default() {
        match segment {
            Segment::Move([x, y]) => path.moveToPoint(to_grid(x, y)),
            Segment::Line([x, y]) => path.lineToPoint(to_grid(x, y)),
            Segment::Curve([x1, y1, x2, y2, x, y]) => path
                .curveToPoint_controlPoint1_controlPoint2(
                    to_grid(x, y),
                    to_grid(x1, y1),
                    to_grid(x2, y2),
                ),
            Segment::Close => path.closePath(),
        }
    }
    path
}

pub fn penguin(variant: Variant) -> Retained<NSImage> {
    let handler = RcBlock::new(move |_rect: NSRect| -> Bool {
        draw(variant);
        Bool::YES
    });
    let image =
        NSImage::imageWithSize_flipped_drawingHandler(NSSize::new(SIZE, SIZE), false, &handler);
    image.setTemplate(true);
    image
}

fn circle((cx, cy, r): Circle) -> Retained<NSBezierPath> {
    NSBezierPath::bezierPathWithOvalInRect(NSRect::new(
        NSPoint::new(cx - r, cy - r),
        NSSize::new(r * 2.0, r * 2.0),
    ))
}

fn set_op(op: NSCompositingOperation) {
    if let Some(ctx) = NSGraphicsContext::currentContext() {
        ctx.setCompositingOperation(op);
    }
}

fn draw(variant: Variant) {
    NSColor::blackColor().setFill();
    penguin_path().fill();

    if variant == Variant::NeedsPermission {
        // Bottom right, so the face stays visible. Knock out a ring, then a
        // solid badge with a cleared "!".
        set_op(NSCompositingOperation::Clear);
        circle((14.4, 3.6, 3.8)).fill();
        set_op(NSCompositingOperation::SourceOver);
        circle((14.4, 3.6, 3.1)).fill();
        set_op(NSCompositingOperation::Clear);
        NSBezierPath::bezierPathWithRect(NSRect::new(
            NSPoint::new(13.85, 3.4),
            NSSize::new(1.1, 2.5),
        ))
        .fill();
        circle((14.4, 2.1, 0.6)).fill();
        set_op(NSCompositingOperation::SourceOver);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn artwork_parses_and_fits_the_view_box() {
        let segments = first_path(SVG).and_then(parse_path).unwrap();
        // Body, face and belly, two eyes.
        let subpaths = segments.iter().filter(|s| matches!(s, Segment::Move(_)));
        assert_eq!(subpaths.count(), 4);
        for segment in &segments {
            let coords: &[f64] = match segment {
                Segment::Move(p) | Segment::Line(p) => p,
                Segment::Curve(p) => p,
                Segment::Close => &[],
            };
            assert!(coords.iter().all(|c| (0.0..=VIEW_BOX).contains(c)));
        }
    }

    #[test]
    fn rejects_unsupported_path_data() {
        assert_eq!(parse_path("M 0 0 h 5"), None);
        assert_eq!(parse_path("M 0"), None);
    }
}
