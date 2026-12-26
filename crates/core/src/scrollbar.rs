//! The visible scrollbar on the right edge of a scrolled part: where the
//! thumb stands, how tall it is, and what a press on each part means.
//! All sizes are interface units; `y` is measured from the top of the
//! visible part, so the up arrow occupies `0..ARROW` and the down arrow
//! the last `ARROW` units.
use crate::{rect, Rect};

/// How wide the whole strip is, arrows included.
pub const WIDTH: f32 = 14.0;
/// How tall each arrow button at the ends is.
pub const ARROW: f32 = 16.0;
/// The thumb never gets smaller than this, however long the content is.
pub const MIN_THUMB: f32 = 28.0;
/// How far one press of an arrow button scrolls.
pub const STEP: f32 = 56.0;
/// Room a scrolled list keeps free on its right, so its cards never run
/// under the bar: the strip itself, plus clear space beside it. Kept
/// whether or not the bar shows, so rows do not jump sideways when a
/// page grows past its viewport.
pub const CONTENT_GUTTER: f32 = WIDTH + 10.0;

/// How wide scrolled content may be inside a viewport of this width.
pub fn content_width(viewport: f32) -> f32 {
    if viewport.is_finite() {
        (viewport - CONTENT_GUTTER).max(0.0)
    } else {
        0.0
    }
}

/// What a point of the strip is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Up,
    Down,
    Thumb,
    /// The empty track above the thumb: a page up.
    TrackUp,
    /// The empty track below the thumb: a page down.
    TrackDown,
}

/// How far the content can scroll; 0 when it all fits.
pub fn limit(content: f32, viewport: f32) -> f32 {
    if content.is_finite() && viewport.is_finite() {
        (content - viewport).max(0.0)
    } else {
        0.0
    }
}

/// The track between the arrows; 0 when there is no room for a bar.
fn track(viewport: f32) -> f32 {
    let track = viewport - 2.0 * ARROW;
    // Below this the thumb could not move, so no bar is shown at all.
    if track >= MIN_THUMB {
        track
    } else {
        0.0
    }
}

/// Where the thumb stands and how tall it is, or `None` when the content
/// fits (or the visible part is too short for a bar) and nothing shows.
pub fn thumb(scroll: f32, content: f32, viewport: f32) -> Option<(f32, f32)> {
    let (limit, track) = (limit(content, viewport), track(viewport));
    if limit <= 0.0 || track <= 0.0 {
        return None;
    }
    let h = (track * viewport / content).clamp(MIN_THUMB, track);
    let y = ARROW + (track - h) * scroll.clamp(0.0, limit) / limit;
    Some((y, h))
}

/// The scroll that puts the thumb's top at `y`: the inverse of `thumb`,
/// for dragging. Clamped to the ends, so dragging past them stops there.
pub fn scroll_for_thumb(y: f32, content: f32, viewport: f32) -> f32 {
    let (limit, track) = (limit(content, viewport), track(viewport));
    let Some((_, h)) = thumb(0.0, content, viewport) else { return 0.0 };
    let travel = track - h;
    if travel <= 0.0 || !y.is_finite() {
        return 0.0;
    }
    ((y - ARROW) / travel).clamp(0.0, 1.0) * limit
}

/// How far a press on the track, or PageUp/PageDown, scrolls: most of a
/// page, so a line or two of the old page stays in sight.
pub fn page(viewport: f32) -> f32 {
    if viewport.is_finite() {
        (viewport * 0.9).max(STEP)
    } else {
        STEP
    }
}

/// What is at a point of the strip: `x` across it, `y` down the visible
/// part. `None` off the strip, or when no bar shows.
pub fn part_at(x: f32, y: f32, scroll: f32, content: f32, viewport: f32) -> Option<Part> {
    let (ty, th) = thumb(scroll, content, viewport)?;
    if !(0.0..WIDTH).contains(&x) || !(0.0..viewport).contains(&y) {
        return None;
    }
    Some(if y < ARROW {
        Part::Up
    } else if y >= viewport - ARROW {
        Part::Down
    } else if y < ty {
        Part::TrackUp
    } else if y >= ty + th {
        Part::TrackDown
    } else {
        Part::Thumb
    })
}

/// What pressing a part does. The shell turns this into its own press
/// handling, so the arrows, the track and the thumb cannot drift apart
/// between what is painted, what is hit and what scrolls.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// An arrow button: one `STEP` in this direction, -1 or 1.
    Step(i8),
    /// The empty track: one page in this direction, -1 or 1.
    Page(i8),
    /// The thumb: grab it and drag.
    Drag,
}
impl Part {
    pub fn action(self) -> Action {
        match self {
            Part::Up => Action::Step(-1),
            Part::Down => Action::Step(1),
            Part::TrackUp => Action::Page(-1),
            Part::TrackDown => Action::Page(1),
            Part::Thumb => Action::Drag,
        }
    }
}

/// Everything painted for one scrollbar, in strip coordinates (`x` across
/// the strip, `y` down the visible part): the rail behind it all, the
/// track line between the arrows, the two arrow buttons and the thumb.
/// Painting and hit-testing both read this, so a part is exactly where it
/// is drawn. `None` when no bar shows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fixture {
    pub rail: Rect,
    pub track: Rect,
    pub up: Rect,
    pub down: Rect,
    pub thumb: Rect,
}
pub fn fixture(scroll: f32, content: f32, viewport: f32) -> Option<Fixture> {
    let (ty, th) = thumb(scroll, content, viewport)?;
    Some(Fixture {
        rail: rect(2.0, 0.0, WIDTH - 4.0, viewport),
        track: rect(WIDTH / 2.0 - 1.5, ARROW, 3.0, (viewport - 2.0 * ARROW).max(0.0)),
        up: rect(0.0, 0.0, WIDTH, ARROW),
        down: rect(0.0, viewport - ARROW, WIDTH, ARROW),
        thumb: rect(3.0, ty + 0.5, WIDTH - 6.0, (th - 1.0).max(1.0)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: f32, b: f32) -> bool {
        (a - b).abs() < 0.01
    }

    #[test]
    fn no_bar_when_it_all_fits() {
        assert_eq!(thumb(0.0, 400.0, 400.0), None);
        assert_eq!(thumb(0.0, 300.0, 400.0), None);
        assert_eq!(part_at(7.0, 10.0, 0.0, 300.0, 400.0), None);
        assert_eq!(limit(300.0, 400.0), 0.0);
        // Too short for arrows and a moving thumb: no bar either.
        assert_eq!(thumb(0.0, 900.0, 50.0), None);
        assert_eq!(thumb(0.0, f32::NAN, 400.0), None);
    }

    #[test]
    fn the_thumb_shows_how_much_is_seen_and_where() {
        // Half the content visible: the thumb is half the track.
        let track = 400.0 - 2.0 * ARROW;
        let (y, h) = thumb(0.0, 800.0, 400.0).unwrap();
        assert!(near(h, track / 2.0) && near(y, ARROW), "{y} {h}");
        // Scrolled to the end, the thumb ends where the track ends.
        let (y, h) = thumb(400.0, 800.0, 400.0).unwrap();
        assert!(near(y + h, 400.0 - ARROW), "{y} {h}");
        // Halfway through the scroll is halfway along the travel.
        let (y, _) = thumb(200.0, 800.0, 400.0).unwrap();
        assert!(near(y, ARROW + (track - h) / 2.0), "{y}");
        // Past either end is clamped, not beyond the track.
        assert_eq!(thumb(-50.0, 800.0, 400.0), thumb(0.0, 800.0, 400.0));
        assert_eq!(thumb(9999.0, 800.0, 400.0), thumb(400.0, 800.0, 400.0));
    }

    #[test]
    fn a_long_page_still_gets_a_thumb_worth_grabbing() {
        let (_, h) = thumb(0.0, 100_000.0, 400.0).unwrap();
        assert_eq!(h, MIN_THUMB);
        // And it still reaches the bottom of the track at the end.
        let (y, h) = thumb(100_000.0 - 400.0, 100_000.0, 400.0).unwrap();
        assert!(near(y + h, 400.0 - ARROW), "{y} {h}");
    }

    #[test]
    fn dragging_the_thumb_is_the_inverse() {
        for (content, viewport) in [(800.0, 400.0), (100_000.0, 400.0), (620.0, 538.0), (401.0, 400.0)] {
            for scroll in [0.0, limit(content, viewport) / 3.0, limit(content, viewport)] {
                let (y, _) = thumb(scroll, content, viewport).unwrap();
                assert!(near(scroll_for_thumb(y, content, viewport), scroll), "{content} {viewport} {scroll}");
            }
        }
        // Dragging past the ends stops at the ends.
        assert_eq!(scroll_for_thumb(-100.0, 800.0, 400.0), 0.0);
        assert_eq!(scroll_for_thumb(10_000.0, 800.0, 400.0), 400.0);
        assert_eq!(scroll_for_thumb(100.0, 300.0, 400.0), 0.0, "nothing to scroll");
    }

    #[test]
    fn each_part_of_the_strip_is_its_own() {
        // Content twice the viewport, scrolled halfway: thumb in the middle.
        let at = |x, y| part_at(x, y, 200.0, 800.0, 400.0);
        assert_eq!(at(7.0, 0.0), Some(Part::Up));
        assert_eq!(at(7.0, ARROW - 1.0), Some(Part::Up));
        assert_eq!(at(7.0, 399.0), Some(Part::Down));
        assert_eq!(at(7.0, 400.0 - ARROW), Some(Part::Down));
        let (y, h) = thumb(200.0, 800.0, 400.0).unwrap();
        assert_eq!(at(7.0, y + h / 2.0), Some(Part::Thumb));
        assert_eq!(at(7.0, y - 1.0), Some(Part::TrackUp));
        assert_eq!(at(7.0, y + h + 1.0), Some(Part::TrackDown));
        assert_eq!(at(-1.0, 200.0), None, "left of the strip");
        assert_eq!(at(WIDTH, 200.0), None, "right of the strip");
        assert_eq!(at(7.0, 400.0), None, "below the visible part");
    }

    #[test]
    fn content_keeps_clear_of_the_bar() {
        // The Settings body: cards end a full gutter before the right
        // edge, so the strip (WIDTH) plus clear space stands beside
        // them, never over a button.
        assert_eq!(CONTENT_GUTTER, WIDTH + 10.0);
        assert!(near(content_width(612.0), 612.0 - CONTENT_GUTTER));
        assert!(content_width(612.0) + WIDTH < 612.0, "the bar fits in the gutter with room to spare");
        assert_eq!(content_width(10.0), 0.0, "never negative");
        assert_eq!(content_width(f32::NAN), 0.0);
    }

    #[test]
    fn a_page_keeps_a_little_of_the_old_one() {
        assert!(near(page(400.0), 360.0));
        assert_eq!(page(40.0), STEP, "never less than an arrow step");
        assert_eq!(page(f32::NAN), STEP);
    }

    #[test]
    fn the_painted_fixture_is_what_a_press_hits() {
        // The Settings sheet's scrolled part: 538 units tall (a 620 sheet
        // less its heading and margins), a long page of rows in it,
        // scrolled a little so every part of the bar is on show.
        let (scroll, content, viewport) = (300.0, 1600.0, 538.0);
        let f = fixture(scroll, content, viewport).expect("a long Settings page shows its bar");
        // Rail and track stand behind everything, arrows at the ends,
        // the thumb between them and inside the track's span.
        assert_eq!(f.rail, rect(2.0, 0.0, WIDTH - 4.0, viewport));
        assert_eq!((f.track.y, f.track.bottom()), (ARROW, viewport - ARROW));
        assert_eq!(f.up, rect(0.0, 0.0, WIDTH, ARROW));
        assert_eq!(f.down, rect(0.0, viewport - ARROW, WIDTH, ARROW));
        let (ty, th) = thumb(scroll, content, viewport).unwrap();
        assert!(near(f.thumb.y, ty + 0.5) && near(f.thumb.h, th - 1.0), "{f:?}");
        assert!(f.thumb.y >= f.track.y && f.thumb.bottom() <= f.track.bottom(), "the thumb rides the track: {f:?}");
        // A press at the centre of each painted part hits that part and
        // does what that part promises: arrows step, track pages, the
        // thumb is grabbed. Nothing painted is covered by another part.
        let press = |r: Rect| part_at(r.cx(), r.cy(), scroll, content, viewport).map(|p| (p, p.action()));
        assert_eq!(press(f.up), Some((Part::Up, Action::Step(-1))));
        assert_eq!(press(f.down), Some((Part::Down, Action::Step(1))));
        assert_eq!(press(f.thumb), Some((Part::Thumb, Action::Drag)));
        let above = rect(0.0, f.track.y, WIDTH, ty - f.track.y);
        let below = rect(0.0, ty + th, WIDTH, f.track.bottom() - (ty + th));
        assert_eq!(press(above), Some((Part::TrackUp, Action::Page(-1))));
        assert_eq!(press(below), Some((Part::TrackDown, Action::Page(1))));
        // The amounts those actions scroll by, PageUp/PageDown included.
        assert_eq!(STEP, 56.0);
        assert!(near(page(viewport), viewport * 0.9));
        // A page that fits paints nothing and hits nothing.
        assert_eq!(fixture(0.0, viewport, viewport), None);
    }
}
