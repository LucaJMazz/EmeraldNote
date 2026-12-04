//! Selection handles: the little box around a chosen stroke.
//!
//! Everything here works in *screen* coordinates, because handles must stay
//! the same size on screen whether you are zoomed in or out. The app converts
//! the stroke's page-space rectangle to a screen rectangle before calling in.

use eframe::egui::{
    Color32, CursorIcon, Modifiers, Painter, Pos2, Rect, Stroke as LineStroke, StrokeKind, Vec2,
};

/// Side length of a resize handle, in screen points.
const HANDLE_SIZE: f32 = 10.0;
/// Extra room around a handle that still counts as a hit.
const HIT_SLOP: f32 = 8.0;
/// How far above the box the round rotate knob floats.
const ROTATE_OFFSET: f32 = 26.0;
/// Radius of the round rotate knob.
const ROTATE_RADIUS: f32 = 5.0;

const OUTLINE: Color32 = Color32::from_rgb(120, 190, 255);
const HANDLE_FILL: Color32 = Color32::from_rgb(235, 245, 255);
const HANDLE_EDGE: Color32 = Color32::from_rgb(25, 40, 55);

/// The eight squares around a selection, corners first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Handle {
    TopLeft,
    Top,
    TopRight,
    Right,
    BottomRight,
    Bottom,
    BottomLeft,
    Left,
}

/// All handles, in a fixed order so drawing is stable.
pub const ALL: [Handle; 8] = [
    Handle::TopLeft,
    Handle::Top,
    Handle::TopRight,
    Handle::Right,
    Handle::BottomRight,
    Handle::Bottom,
    Handle::BottomLeft,
    Handle::Left,
];

impl Handle {
    /// Where this handle sits in the box, as fractions from 0 to 1.
    /// (0, 0) is the top-left corner, (1, 1) the bottom-right.
    fn unit(self) -> Vec2 {
        match self {
            Handle::TopLeft => Vec2::new(0.0, 0.0),
            Handle::Top => Vec2::new(0.5, 0.0),
            Handle::TopRight => Vec2::new(1.0, 0.0),
            Handle::Right => Vec2::new(1.0, 0.5),
            Handle::BottomRight => Vec2::new(1.0, 1.0),
            Handle::Bottom => Vec2::new(0.5, 1.0),
            Handle::BottomLeft => Vec2::new(0.0, 1.0),
            Handle::Left => Vec2::new(0.0, 0.5),
        }
    }

    /// The point that stays still while this handle is dragged: the opposite
    /// corner or edge of the box.
    pub fn anchor(self, rect: Rect) -> Pos2 {
        let u = self.unit();
        Pos2::new(
            rect.min.x + rect.width() * (1.0 - u.x),
            rect.min.y + rect.height() * (1.0 - u.y),
        )
    }

    /// This handle's own position on the box.
    pub fn position(self, rect: Rect) -> Pos2 {
        let u = self.unit();
        Pos2::new(
            rect.min.x + rect.width() * u.x,
            rect.min.y + rect.height() * u.y,
        )
    }

    /// Which axes this handle stretches: (horizontal, vertical).
    /// Corner handles stretch both; edge handles stretch only one.
    pub fn scales(self) -> (bool, bool) {
        let u = self.unit();
        ((u.x - 0.5).abs() > 0.01, (u.y - 0.5).abs() > 0.01)
    }

    /// Is this handle on the left edge of the box?
    pub fn is_left(self) -> bool {
        self.unit().x < 0.5
    }

    /// Is this handle on the top edge of the box?
    pub fn is_top(self) -> bool {
        self.unit().y < 0.5
    }

    /// The mouse cursor that hints at what this handle does.
    pub fn cursor(self) -> CursorIcon {
        match self {
            Handle::TopLeft | Handle::BottomRight => CursorIcon::ResizeNwSe,
            Handle::TopRight | Handle::BottomLeft => CursorIcon::ResizeNeSw,
            Handle::Left | Handle::Right => CursorIcon::ResizeHorizontal,
            Handle::Top | Handle::Bottom => CursorIcon::ResizeVertical,
        }
    }
}

/// Work out the page-axis scale for a resize drag.
///
/// The box is always the axis-aligned selection box in page coordinates.
/// `A` is the opposite corner/side, or the box centre while Alt is held.
///
/// * Side handles change only their own page axis (the other factor is 1).
/// * A corner without Shift keeps proportions: the larger absolute factor is
///   used for both axes, keeping that factor's sign.
/// * Shift gives independent `sx`/`sy`; Shift+Alt scales independently from
///   the centre.
///
/// Factors are allowed to pass through zero and become negative so the item
/// flips instead of jumping.  Extreme values are clamped to avoid overflow.
pub fn resize_factors(
    rect: Rect,
    handle: Handle,
    pointer: Pos2,
    modifiers: &Modifiers,
) -> (Pos2, f32, f32) {
    let anchor = if modifiers.alt {
        rect.center()
    } else {
        handle.anchor(rect)
    };
    let moving = handle.position(rect);
    let (scales_x, scales_y) = handle.scales();

    let dx = moving.x - anchor.x;
    let dy = moving.y - anchor.y;

    let mut sx = if scales_x && dx.abs() > 1e-4 {
        ((pointer.x - anchor.x) / dx).clamp(-20.0, 20.0)
    } else {
        1.0
    };
    let mut sy = if scales_y && dy.abs() > 1e-4 {
        ((pointer.y - anchor.y) / dy).clamp(-20.0, 20.0)
    } else {
        1.0
    };

    // A corner without Shift keeps the item's proportions.  Use one signed
    // factor for both axes: the one with the larger magnitude.
    if scales_x && scales_y && !modifiers.shift {
        let s = if sx.abs() >= sy.abs() { sx } else { sy };
        sx = s;
        sy = s;
    }

    (anchor, sx, sy)
}

/// A small square around every handle position.
fn handle_rects(rect: Rect) -> [(Handle, Rect); 8] {
    ALL.map(|handle| {
        let square = Rect::from_center_size(handle.position(rect), Vec2::splat(HANDLE_SIZE));
        (handle, square)
    })
}

/// Which handle is under the pointer, if any.
pub fn hit(rect: Rect, pointer: Pos2) -> Option<Handle> {
    handle_rects(rect)
        .into_iter()
        .find(|(_, square)| square.expand(HIT_SLOP).contains(pointer))
        .map(|(handle, _)| handle)
}

/// The middle of the round rotate knob, above the top edge.
pub fn rotate_handle(rect: Rect) -> Pos2 {
    rect.center_top() - Vec2::new(0.0, ROTATE_OFFSET)
}

/// Is the pointer on the rotate knob?
pub fn hit_rotate(rect: Rect, pointer: Pos2) -> bool {
    pointer.distance(rotate_handle(rect)) <= ROTATE_RADIUS + HIT_SLOP
}

/// Draw the selection box, its eight handles and (for things that can turn)
/// the rotate knob.
pub fn paint(painter: &Painter, rect: Rect, show_rotate: bool) {
    painter.rect_stroke(
        rect,
        0.0,
        LineStroke::new(1.5, OUTLINE),
        StrokeKind::Outside,
    );

    if show_rotate {
        let knob = rotate_handle(rect);
        painter.line_segment([rect.center_top(), knob], LineStroke::new(1.5, OUTLINE));
        painter.circle(
            knob,
            ROTATE_RADIUS,
            HANDLE_FILL,
            LineStroke::new(1.5, OUTLINE),
        );
    }

    for (_, square) in handle_rects(rect) {
        painter.rect_filled(square, 1.0, HANDLE_FILL);
        painter.rect_stroke(
            square,
            1.0,
            LineStroke::new(1.0, HANDLE_EDGE),
            StrokeKind::Inside,
        );
    }
}
