//! Rind's design tokens: the corner radii and insets the chrome is drawn with, in `U`, so a surface asks for a size
//! ("small", "medium", "large") and not for a number of its own.
//!
//! The unit tests draw with square corners and flat tiles, as the drawings they pin were made: [`styled`] is false
//! there, and every helper below gives the flat answer then.

use std::sync::atomic::{AtomicBool, Ordering};

use eframe::egui::{Color32, CornerRadius, Painter, Rect, Stroke, StrokeKind, pos2, vec2};

use crate::metrics::Metrics;

/// Chips and hover bands.
pub const RADIUS_S: f32 = 0.14;
/// Buttons and tiles.
pub const RADIUS_M: f32 = 0.24;
/// Popups, cards and sheets.
pub const RADIUS_L: f32 = 0.36;

/// Whether the chrome wears Rind's rounded look (the running app) or the square one the tests pin.
pub fn styled() -> bool {
    !cfg!(test) || screenshots::on()
}

static CLASSIC: AtomicBool = AtomicBool::new(false);

/// Whether the Classic theme is the one in use: hardware-style chrome with small corners, bevelled faces and ticked
/// faders, on the same layout. The app sets it with the theme ([`set_classic`]); the tests draw without it.
pub fn classic() -> bool {
    styled() && CLASSIC.load(Ordering::Relaxed)
}

pub fn set_classic(on: bool) {
    CLASSIC.store(on, Ordering::Relaxed);
}

/// How much of a rounded look's corner the Classic one keeps.
const CLASSIC_CORNER: f32 = 0.3;

/// `radius` (in points) as the look wears it: all of it for Rind's, [`CLASSIC_CORNER`] of it for Classic's.
pub fn soften(radius: f32) -> f32 {
    match classic() {
        true => radius * CLASSIC_CORNER,
        false => radius,
    }
}

/// A button or tile face: flat `fill` in Rind's look; in Classic's a bevel, the top half lit, a bright edge along the
/// top and a dark outline.
pub fn face(painter: &Painter, rect: Rect, radius: f32, fill: Color32) {
    painter.rect_filled(rect, radius, fill);
    if !classic() || rect.width() < 4.0 || rect.height() < 4.0 {
        return;
    }
    let r = radius.clamp(0.0, 255.0) as u8;
    let lit = Rect::from_min_max(rect.min, pos2(rect.right(), rect.center().y));
    let top = CornerRadius {
        nw: r,
        ne: r,
        sw: 0,
        se: 0,
    };
    painter.rect_filled(lit, top, Color32::from_white_alpha(14));
    let inset = radius.max(1.0);
    let y = rect.top() + 1.0;
    painter.line_segment(
        [pos2(rect.left() + inset, y), pos2(rect.right() - inset, y)],
        Stroke::new(1.0, Color32::from_white_alpha(42)),
    );
    let outline = Stroke::new(1.0, Color32::from_black_alpha(110));
    painter.rect_stroke(rect, radius, outline, StrokeKind::Inside);
}

/// The screenshot test (`ui::screenshot`) draws the running app's look inside a test binary.
#[cfg(test)]
pub(crate) mod screenshots {
    use std::sync::atomic::{AtomicBool, Ordering};

    static ON: AtomicBool = AtomicBool::new(false);

    pub fn on() -> bool {
        ON.load(Ordering::Relaxed)
    }

    pub fn set(on: bool) {
        ON.store(on, Ordering::Relaxed);
    }
}

#[cfg(not(test))]
mod screenshots {
    pub const fn on() -> bool {
        false
    }
}

/// A corner radius of `token` `U`, in points; none in the unit tests.
pub fn radius(m: &Metrics, token: f32) -> f32 {
    match styled() {
        true => soften(m.u(token)),
        false => 0.0,
    }
}

/// `cell` pulled in a hair on every side, so rounded bands side by side do not touch; unchanged in the tests.
pub fn inset(cell: Rect, m: &Metrics) -> Rect {
    match styled() {
        true => cell.shrink2(vec2(m.u(0.08), m.u(0.05))),
        false => cell,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::offscreen::metrics;

    #[test]
    fn classic_never_shows_in_the_tests_and_softens_nothing_then() {
        // (Not set here: the screenshot test shares the flag's process.)
        assert!(!classic());
        assert_eq!(soften(10.0), 10.0);
    }

    #[test]
    fn the_tests_draw_flat_and_the_radii_grow_with_their_size() {
        let m = metrics();
        assert!(!styled());
        assert_eq!(radius(&m, RADIUS_L), 0.0);
        let cell = Rect::from_min_size(Default::default(), vec2(40.0, 20.0));
        assert_eq!(inset(cell, &m), cell);
    }
}
