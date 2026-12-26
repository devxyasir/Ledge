//! Where the islands go: side by side, the whole row in the middle of the screen.

use crate::{rect, Rect};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Item<K> {
    pub kind: K,
    pub w: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed<K> {
    pub kind: K,
    pub x: f32,
    pub w: f32,
}

/// A row of islands, centred as a whole.
pub fn row<K: Copy>(items: &[Item<K>], width: f32, gap: f32) -> Vec<Placed<K>> {
    let total = items.iter().map(|i| i.w + gap).sum::<f32>() - gap;
    let mut x = ((width - total) / 2.0).round();
    let mut out = Vec::with_capacity(items.len());
    for i in items {
        out.push(Placed { kind: i.kind, x, w: i.w });
        x += i.w + gap;
    }
    out
}

/// One island of a row takes a different width and the others make room for it. `hold` says which
/// point of it stays where it was: 0 is the left edge, 1 the right one. Who no longer fits is left out.
pub fn grow<K: Copy + PartialEq>(row: &[Placed<K>], who: K, w: f32, hold: f32, width: f32, gap: f32, margin: f32) -> Vec<Placed<K>> {
    let Some(at) = row.iter().position(|p| p.kind == who) else { return row.to_vec() };
    let (old, last) = (row[at], (width - margin - w).max(margin));
    let new = Placed { x: (old.x + (old.w - w) * hold).round().clamp(margin, last), w, ..old };
    let mut out = vec![new];
    let mut x = new.x;
    for p in row[..at].iter().rev() {
        x -= gap + p.w;
        if x < margin {
            break;
        }
        out.insert(0, Placed { x, ..*p });
    }
    let mut x = new.x + new.w + gap;
    for p in &row[at + 1..] {
        if x + p.w > width - margin {
            break;
        }
        out.push(Placed { x, ..*p });
        x += p.w + gap;
    }
    out
}

/// Which words the bar still has room for, on a screen `width` units
/// wide. As the screen narrows the date beside the time goes first,
/// then the weather's degrees (its sky stays). The time itself is
/// not in here: it never hides, and the bar layout never drops the
/// clock island to make room.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BarText {
    pub date: bool,
    pub weather: bool,
}
pub fn bar_text(width: f32) -> BarText {
    BarText { date: width >= 1150.0, weather: width >= 950.0 }
}

/// How many apps fit. With overflow one slot goes to the "more" button.
pub fn fit_apps(count: usize, slot: f32, pad: f32, room: f32) -> usize {
    let slots = ((room - pad) / slot).floor().max(1.0) as usize;
    if count <= slots {
        count
    } else {
        slots.saturating_sub(1)
    }
}

/// Where a panel floats beside the bar: centred over the island it
/// belongs to, `gap` away from it on the side away from the screen's
/// edge, and never off the screen. The island itself does not move or
/// grow; that is the whole point of floating.
pub fn floating_panel(screen: (f32, f32), island: Rect, size: (f32, f32), gap: f32, margin: f32, bottom: bool) -> Rect {
    let x = (island.cx() - size.0 / 2.0).clamp(margin, (screen.0 - size.0 - margin).max(margin));
    let y = if bottom { island.y - gap - size.1 } else { island.bottom() + gap };
    rect(x.round(), y.clamp(margin, (screen.1 - size.1 - margin).max(margin)).round(), size.0, size.1)
}

/// Where a dragged thing belongs, given the centres of all things in order (its own included).
/// A neighbour gives way only once the pointer passes its centre.
pub fn drop_index(centres: &[f32], from: usize, x: f32) -> usize {
    let mut i = from;
    while i + 1 < centres.len() && x > centres[i + 1] {
        i += 1;
    }
    while i > 0 && x < centres[i - 1] {
        i -= 1;
    }
    i
}

pub fn move_item<T>(v: &mut Vec<T>, from: usize, to: usize) {
    if from != to && from < v.len() && to < v.len() {
        let x = v.remove(from);
        v.insert(to, x);
    }
}

/// `items` in a remembered order: the saved ones that are still there, in
/// saved order, then the rest in their own order. Saved entries that are
/// gone are dropped and new items append, so a remembered order can be
/// kept while things come and go.
pub fn apply_order<T: Copy + PartialEq>(items: &[T], saved: &[T]) -> Vec<T> {
    let mut out: Vec<T> = Vec::with_capacity(items.len());
    for s in saved {
        if items.contains(s) && !out.contains(s) {
            out.push(*s);
        }
    }
    for i in items {
        if !out.contains(i) {
            out.push(*i);
        }
    }
    out
}

/// Where a card dragged over a grid of slots belongs, given the slot
/// centres in each direction. A neighbour gives way only once the pointer
/// passes its centre, as in `drop_index`; the last row may be short, so
/// the result never passes the last card.
pub fn grid_target(centres_x: &[f32], centres_y: &[f32], cols: usize, count: usize, from: usize, x: f32, y: f32) -> usize {
    if cols == 0 || count == 0 || from >= count {
        return from.min(count.saturating_sub(1));
    }
    let col = drop_index(centres_x, from % cols, x);
    let row = drop_index(centres_y, from / cols, y);
    (row * cols + col).min(count - 1)
}

/// Where a window of that size goes when it is dropped at a point: around it, but never over the
/// edges of `work`, and no larger than that.
pub fn land(size: (f32, f32), at: (f32, f32), work: Rect) -> Rect {
    let (w, h) = (size.0.min(work.w), size.1.min(work.h));
    let within = |v: f32, a: f32, b: f32| v.clamp(a, b.max(a)).round();
    rect(within(at.0 - w / 2.0, work.x, work.right() - w), within(at.1 - h / 2.0, work.y, work.bottom() - h), w, h)
}

/// Preview cards grouped by profile: the order cards stand in when
/// grouping is on, given each card's profile key (`None` for a window
/// with no known profile). Groups stand in the order their first card
/// appears, cards keep their order inside a group, so a dragged order
/// still counts within a profile.
pub fn group_order(keys: &[Option<String>]) -> Vec<usize> {
    let mut groups: Vec<&Option<String>> = vec![];
    for k in keys {
        if !groups.contains(&k) {
            groups.push(k);
        }
    }
    groups.iter().flat_map(|g| keys.iter().enumerate().filter(move |(_, k)| k == g).map(|(i, _)| i)).collect()
}

/// Where preview cards (or compact rows) stand in their panel.
#[derive(Clone, Debug, PartialEq)]
pub struct PreviewLayout {
    /// One slot per card, in display order.
    pub slots: Vec<Rect>,
    /// One header row per group, empty when headers are off.
    pub headers: Vec<Rect>,
    /// The panel size that holds it all.
    pub size: (f32, f32),
}

/// Lay out preview cards group by group. `group_sizes` counts the
/// cards of each profile group in display order (one group when
/// grouping is off). Cards wrap at `cols`; a header row of
/// `header_h` stands over each group when it is not zero. Compact
/// rows are one column of short rows instead of cards, whatever the
/// card size says.
pub fn preview_layout(group_sizes: &[usize], card: (f32, f32), cols: usize, header_h: f32, compact: bool) -> PreviewLayout {
    let (origin, gap) = (13.0, 6.0);
    let total: usize = group_sizes.iter().sum();
    let (slot_w, slot_h, cols) = if compact { (440.0, 46.0, 1) } else { (card.0, card.1, cols.max(1)) };
    let row_len = group_sizes.iter().map(|n| (*n).min(cols)).max().unwrap_or(0).max(1);
    let width = origin * 2.0 + row_len as f32 * slot_w + (row_len - 1) as f32 * gap;
    let mut slots = Vec::with_capacity(total);
    let mut headers = vec![];
    let mut y = origin;
    for n in group_sizes {
        if *n == 0 {
            continue;
        }
        if header_h > 0.0 {
            headers.push(rect(origin, y, width - origin * 2.0, header_h));
            y += header_h + gap;
        }
        for i in 0..*n {
            slots.push(rect(origin + (i % cols) as f32 * (slot_w + gap), y + (i / cols) as f32 * (slot_h + gap), slot_w, slot_h));
        }
        y += n.div_ceil(cols) as f32 * (slot_h + gap);
    }
    let height = if total == 0 { origin * 2.0 + slot_h } else { y - gap + origin };
    PreviewLayout { slots, headers, size: (width, height) }
}

/// The slot whose centre is nearest a point, among the allowed ones.
/// A dragged preview card lands there; restricting the allowed slots
/// to its own profile group keeps grouping honest while dragging.
pub fn nearest_slot(slots: &[Rect], allowed: &[bool], x: f32, y: f32) -> Option<usize> {
    slots
        .iter()
        .enumerate()
        .filter(|(i, _)| allowed.get(*i).copied().unwrap_or(true))
        .min_by(|(_, a), (_, b)| {
            let d = |r: &Rect| (r.cx() - x).powi(2) + (r.cy() - y).powi(2);
            d(a).total_cmp(&d(b))
        })
        .map(|(i, _)| i)
}

/// Wrap labelled chips into rows that fit `avail`, keeping order.
/// Each chip keeps its own width, so a long name is never squeezed
/// into an ellipsis to make room for its neighbours: it moves to
/// the next row instead. Returns rows of item indices. A chip wider
/// than the whole row stands alone, at its full width.
pub fn chip_rows(widths: &[f32], avail: f32, gap: f32) -> Vec<Vec<usize>> {
    let mut rows: Vec<Vec<usize>> = Vec::new();
    let mut used = 0.0;
    for (i, w) in widths.iter().enumerate() {
        let need = if rows.last().is_some_and(|r: &Vec<usize>| !r.is_empty()) { used + gap + w } else { *w };
        if need <= avail || rows.last().is_none_or(|r| r.is_empty()) {
            if rows.is_empty() {
                rows.push(Vec::new());
            }
            rows.last_mut().unwrap().push(i);
            used = need;
        } else {
            rows.push(vec![i]);
            used = *w;
        }
    }
    rows
}

#[cfg(test)]
mod chip_tests {
    use super::*;
    #[test]
    fn provider_names_wrap_instead_of_truncating() {
        // DeepSeek OpenAI OpenRouter Ollama Custom Claude Codex OpenCode
        let widths = [92.0, 78.0, 104.0, 74.0, 80.0, 78.0, 76.0, 96.0];
        let rows = chip_rows(&widths, 560.0, 6.0);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows.concat(), (0..8).collect::<Vec<_>>(), "every chip, in order, none dropped");
        for row in &rows {
            let total: f32 = row.iter().map(|i| widths[*i]).sum::<f32>() + 6.0 * (row.len() - 1) as f32;
            assert!(total <= 560.0, "row fits at full chip widths: {total}");
        }
        // Short pickers stay on one row; an over-wide chip stands alone.
        assert_eq!(chip_rows(&[60.0, 60.0], 200.0, 6.0), vec![vec![0, 1]]);
        assert_eq!(chip_rows(&[300.0, 60.0], 200.0, 6.0), vec![vec![0], vec![1]]);
        assert!(chip_rows(&[], 200.0, 6.0).is_empty());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_dropped_window_stays_on_its_screen() {
        let work = rect(-1920.0, 360.0, 1920.0, 1040.0);
        assert_eq!(land((800.0, 600.0), (-960.0, 880.0), work), rect(-1360.0, 580.0, 800.0, 600.0));
        assert_eq!(land((800.0, 600.0), (-1919.0, 361.0), work), rect(-1920.0, 360.0, 800.0, 600.0));
        assert_eq!(land((800.0, 600.0), (-1.0, 1399.0), work), rect(-800.0, 800.0, 800.0, 600.0));
        assert_eq!(land((2560.0, 1400.0), (-5.0, 900.0), work), work);
    }
    fn it(k: char, w: f32) -> Item<char> {
        Item { kind: k, w }
    }
    fn even(p: &[Placed<char>]) -> bool {
        p.windows(2).all(|w| (w[1].x - w[0].x - w[0].w - 8.0).abs() < 1e-3)
    }
    #[test]
    fn the_row_is_centred_whatever_is_in_it() {
        for items in [vec![it('p', 230.0)], vec![it('s', 232.0), it('p', 230.0), it('a', 346.0), it('i', 96.0)], vec![it('p', 200.0), it('a', 300.0)]] {
            let p = row(&items, 1920.0, 8.0);
            let last = p.last().unwrap();
            assert!(even(&p) && p.len() == items.len(), "{p:?}");
            assert!((p[0].x - (1920.0 - last.x - last.w)).abs() <= 1.0, "{p:?}");
        }
    }
    #[test]
    fn neighbours_step_back_from_the_one_that_grows() {
        let r = row(&[it('s', 200.0), it('p', 200.0), it('a', 300.0)], 1200.0, 8.0);
        let p = grow(&r, 'p', 400.0, 0.5, 1200.0, 8.0, 8.0);
        assert!(even(&p) && p.len() == 3);
        assert_eq!(p[1].x + 200.0, r[1].x + 100.0, "it stays over the same place");
        // The one at the end grows outwards and nobody has to move.
        let p = grow(&r, 's', 300.0, 1.0, 1200.0, 8.0, 8.0);
        assert_eq!((p[0].x + p[0].w, p[1], p[2]), (r[0].x + r[0].w, r[1], r[2]));
    }
    #[test]
    fn what_grows_stays_on_the_screen() {
        let r = row(&[it('w', 100.0), it('s', 200.0), it('p', 200.0), it('a', 300.0)], 1000.0, 8.0);
        let p = grow(&r, 's', 400.0, 1.0, 1000.0, 8.0, 8.0);
        assert_eq!(p[0], Placed { kind: 's', x: 8.0, w: 400.0 });
        assert!(even(&p) && p.last().unwrap().x + p.last().unwrap().w <= 992.0);
        assert_eq!(p.iter().map(|p| p.kind).collect::<String>(), "spa", "the outermost gives way");
    }
    #[test]
    fn a_narrow_screen_loses_the_date_then_the_weather_words() {
        // A wide screen keeps both; narrowing loses the date first,
        // then the weather words, and never gets either back.
        assert_eq!(bar_text(1920.0), BarText { date: true, weather: true });
        assert_eq!(bar_text(1366.0), BarText { date: true, weather: true });
        assert_eq!(bar_text(1150.0), BarText { date: true, weather: true });
        assert_eq!(bar_text(1149.0), BarText { date: false, weather: true });
        assert_eq!(bar_text(1024.0), BarText { date: false, weather: true });
        assert_eq!(bar_text(950.0), BarText { date: false, weather: true });
        assert_eq!(bar_text(949.0), BarText { date: false, weather: false });
        assert_eq!(bar_text(800.0), BarText { date: false, weather: false });
        assert_eq!(bar_text(0.0), BarText { date: false, weather: false });
        // There is no width at which the weather words stand without
        // the date having gone first.
        for w in (0..=2560).step_by(40) {
            let t = bar_text(w as f32);
            assert!(!t.date || t.weather, "{w}: the date never outlives the weather words");
        }
    }
    #[test]
    fn overflow_keeps_room_for_more() {
        assert_eq!(fit_apps(5, 40.0, 10.0, 210.0), 5);
        assert_eq!(fit_apps(6, 40.0, 10.0, 210.0), 4);
        assert_eq!(fit_apps(3, 40.0, 10.0, 0.0), 0);
    }
    #[test]
    fn a_remembered_order_prunes_the_dead_and_appends_the_new() {
        assert_eq!(apply_order(&[1, 2, 3], &[3, 1, 9]), [3, 1, 2]);
        assert_eq!(apply_order(&[1, 2, 3], &[]), [1, 2, 3]);
        assert_eq!(apply_order(&[1, 2], &[2, 2, 1]), [2, 1], "a saved entry twice counts once");
        assert_eq!(apply_order::<i32>(&[], &[1, 2]), Vec::<i32>::new());
        assert_eq!(apply_order(&[7], &[1, 2]), [7], "nothing saved survives: the new one stands alone");
    }
    #[test]
    fn a_dragged_card_lands_where_the_pointer_passed() {
        // Four columns of preview cards, two rows, six cards.
        let (cx, cy) = ([143.0, 409.0, 675.0, 941.0], [108.0, 304.0]);
        let at = |from, x, y| grid_target(&cx, &cy, 4, 6, from, x, y);
        assert_eq!(at(0, 143.0, 108.0), 0, "still over its own slot");
        assert_eq!(at(0, 400.0, 108.0), 0, "the neighbour's centre not passed yet");
        assert_eq!(at(0, 500.0, 108.0), 1);
        assert_eq!(at(0, 700.0, 108.0), 2);
        assert_eq!(at(3, 100.0, 108.0), 0, "dragged back across the row");
        assert_eq!(at(5, 100.0, 304.0), 4, "within the short last row");
        assert_eq!(at(0, 960.0, 320.0), 5, "past the end of the short row is the last card");
        assert_eq!(at(5, 960.0, 90.0), 3, "up a row");
        assert_eq!(grid_target(&cx, &cy, 4, 0, 0, 500.0, 108.0), 0);
        // Moving by the target keeps every card exactly once.
        let mut v = vec![1, 2, 3, 4, 5, 6];
        move_item(&mut v, 0, at(0, 700.0, 108.0));
        assert_eq!(v, [2, 3, 1, 4, 5, 6]);
    }
    #[test]
    fn a_floating_panel_stands_beside_the_bar_not_in_it() {
        // Bottom edge: the panel ends `gap` above the island, centred
        // over it, and the island's own place is untouched.
        let island = rect(1600.0, 1024.0, 220.0, 40.0);
        let p = floating_panel((1920.0, 1080.0), island, (384.0, 500.0), 10.0, 8.0, true);
        assert_eq!(p.bottom(), island.y - 10.0);
        assert_eq!(p.cx(), island.cx());
        assert_eq!(island, rect(1600.0, 1024.0, 220.0, 40.0));
        // Top edge: below the island instead.
        let island = rect(100.0, 8.0, 220.0, 40.0);
        let p = floating_panel((1920.0, 1080.0), island, (384.0, 500.0), 10.0, 8.0, false);
        assert_eq!(p.y, island.bottom() + 10.0);
        // At the screen's side it slides back on, and a panel taller
        // than the room above the bar still starts on the screen.
        let p = floating_panel((800.0, 600.0), rect(760.0, 544.0, 40.0, 40.0), (384.0, 590.0), 10.0, 8.0, true);
        assert!(p.x >= 8.0 && p.right() <= 792.0 && p.y >= 8.0, "{p:?}");
    }
    #[test]
    fn neighbours_wait_for_the_pointer() {
        let c = [20.0, 60.0, 100.0, 140.0];
        assert_eq!(drop_index(&c, 1, 95.0), 1);
        assert_eq!(drop_index(&c, 1, 101.0), 2);
        assert_eq!(drop_index(&c, 1, 500.0), 3);
        assert_eq!(drop_index(&c, 3, 19.0), 0);
        let mut v = vec![1, 2, 3, 4];
        move_item(&mut v, 0, 2);
        assert_eq!(v, [2, 3, 1, 4]);
    }
}

/// The strip reserved for the bar on one monitor, in physical pixels
/// (`left, top, right, bottom`): the full width of the monitor, `height`
/// pixels tall, against the selected edge and no other. A top bar
/// reserves at the top only and a bottom bar at the bottom only, so
/// maximised windows give up space at that edge alone.
pub fn strip_rect(x: i32, y: i32, w: i32, h: i32, height: i32, bottom: bool) -> (i32, i32, i32, i32) {
    let height = height.clamp(0, h.max(0));
    if bottom {
        (x, y + h - height, x + w, y + h)
    } else {
        (x, y, x + w, y + height)
    }
}

/// Width of the show-desktop click strip, and of the line painted in it.
pub const DESKTOP_CORNER_W: f32 = 8.0;
pub const DESKTOP_LINE_W: f32 = 2.0;
/// How far past the bar's own strip the corner strip reaches inward, on
/// either edge, trial or installed. A maximised browser's chrome (its
/// tab strip and window buttons, about 40 units) and the Windows 11
/// taskbar (48 units) both stand in the corner when no space is
/// reserved for the bar; the strip must reach past them so part of it
/// is ours to click even if their window wins the extreme corner.
pub const CORNER_INWARD: f32 = 48.0;
/// Height allowed for the Windows taskbar in trial mode (`--try`).
pub const TASKBAR_H: f32 = CORNER_INWARD;

/// The show-desktop corner: a click strip 8 units wide reaching the very
/// corner of the screen, on the bar's edge, `reach + CORNER_INWARD`
/// units tall. Units are interface units, so at 200% scaling it is 16
/// physical pixels wide and the visible 2-unit line is 4. The inward
/// reach is the same on the top edge as the bottom and in trial mode
/// as installed: a top bar meets a maximised browser's chrome exactly
/// as a bottom bar meets the taskbar, and reserving space is a setting
/// that may be off, so neither edge may rely on the corner being free.
pub fn desktop_corner(w: f32, h: f32, reach: f32, bottom: bool, _trial: bool) -> Rect {
    let reach = reach + CORNER_INWARD;
    rect(w - DESKTOP_CORNER_W, if bottom { h - reach } else { 0.0 }, DESKTOP_CORNER_W, reach)
}
/// The visible line inside that strip: 2 units wide, near the corner, its
/// height and centre (`mid`, from the bar's edge) given by the caller. In
/// trial mode on the bottom edge the line is painted just above the
/// taskbar instead of behind it, at the same offset from the taskbar's top
/// as it would have from the screen's edge when installed. On the top
/// edge the line stays at the bar's own centre, over the browser chrome
/// behind the topmost overlay.
pub fn desktop_line(w: f32, h: f32, line_h: f32, mid: f32, bottom: bool, trial: bool) -> Rect {
    let mid = if trial && bottom { mid + TASKBAR_H } else { mid };
    let y = if bottom { h - mid - line_h / 2.0 } else { mid - line_h / 2.0 };
    rect(w - 3.5, y, DESKTOP_LINE_W, line_h)
}
/// The line's own frame, generously: 16 units wide against the right
/// edge and 14 units past the line at each end. A press here counts as
/// a press on the corner even where it falls outside the 8-unit strip,
/// so aiming at the painted line itself cannot miss into the browser's
/// window buttons beside it.
pub fn desktop_line_frame(w: f32, h: f32, line_h: f32, mid: f32, bottom: bool, trial: bool) -> Rect {
    let line = desktop_line(w, h, line_h, mid, bottom, trial);
    let y = (line.y - 14.0).max(0.0);
    rect(w - 16.0, y, 16.0, (line.bottom() + 14.0).min(h) - y)
}
/// The corner strip as a physical-pixel mask box (`left, top, right,
/// bottom`) for the input window's region, at `scale` physical pixels per
/// unit on a screen `screen_w` physical pixels wide. The right side is the
/// screen's own edge, not the rounded strip edge, so the extreme corner
/// pixel is always inside the mask even when the unit width is fractional.
pub fn desktop_corner_mask(corner: Rect, scale: f32, screen_w: i32) -> (i32, i32, i32, i32) {
    ((corner.x * scale).round() as i32, (corner.y * scale).round() as i32, screen_w, (corner.bottom() * scale).round() as i32)
}

#[cfg(test)]
mod corner_tests {
    use super::*;
    #[test]
    fn the_reserved_strip_stands_on_the_selected_edge_only() {
        let (x, y, w, h, height) = (-1920, 0, 1920, 1080, 87);
        assert_eq!(strip_rect(x, y, w, h, height, true), (x, h - height, x + w, h), "bottom bar, bottom strip");
        assert_eq!(strip_rect(x, y, w, h, height, false), (x, y, x + w, height), "top bar, top strip and nothing at the bottom");
        assert_eq!(strip_rect(0, 0, 800, 600, 900, true), (0, 0, 800, 600));
        assert_eq!(strip_rect(0, 0, 800, 600, -5, false), (0, 0, 800, 0));
    }
    #[test]
    fn the_corner_reaches_past_the_chrome_on_both_edges() {
        // Trial or installed, top or bottom: the strip reaches the very
        // corner and CORNER_INWARD past the bar's own reach, so part of
        // it stands clear of a maximised browser's chrome at the top
        // and of the taskbar at the bottom.
        for (w, h) in [(1920.0, 1080.0), (1280.0, 720.0)] {
            for trial in [false, true] {
                let bottom = desktop_corner(w, h, 58.0, true, trial);
                assert_eq!((bottom.x, bottom.w, bottom.right(), bottom.bottom()), (w - 8.0, 8.0, w, h));
                assert_eq!(bottom.h, 58.0 + CORNER_INWARD);
                assert!(bottom.contains(w - 1.0, h - 58.0 - CORNER_INWARD + 1.0), "clear of the taskbar");
                let top = desktop_corner(w, h, 58.0, false, trial);
                assert_eq!((top.x, top.y, top.right()), (w - 8.0, 0.0, w));
                assert_eq!(top.h, 58.0 + CORNER_INWARD);
                assert!(top.contains(w - 1.0, 58.0 + CORNER_INWARD - 1.0), "clear of the browser chrome");
                // The line sits inside the strip on either edge; only a
                // trial bottom bar moves it, above the taskbar.
                let line = desktop_line(w, h, 23.0, 31.0, false, trial);
                assert_eq!(line.cy(), 31.0);
                assert!(top.contains(line.cx(), line.cy()));
                let line = desktop_line(w, h, 23.0, 31.0, true, trial);
                assert!(bottom.contains(line.cx(), line.cy()));
                if trial {
                    assert!(line.bottom() <= h - TASKBAR_H, "above the taskbar: {line:?}");
                } else {
                    assert_eq!(line.cy(), h - 31.0);
                }
            }
        }
        let c = desktop_corner(960.0, 540.0, 58.0, true, false);
        assert_eq!((c.w * 2.0, desktop_line(960.0, 540.0, 23.0, 31.0, true, false).w * 2.0), (16.0, 4.0));
    }
    #[test]
    fn the_line_frame_catches_a_press_on_the_line_itself() {
        let (w, h) = (1920.0, 1080.0);
        for (bottom, trial) in [(false, false), (false, true), (true, false), (true, true)] {
            let line = desktop_line(w, h, 23.0, 31.0, bottom, trial);
            let frame = desktop_line_frame(w, h, 23.0, 31.0, bottom, trial);
            assert_eq!((frame.x, frame.right()), (w - 16.0, w));
            // The whole painted line, and a little past it on every
            // side a pointer can reach, is inside the frame.
            assert!(frame.contains(line.x, line.y) && frame.contains(line.right() - 0.1, line.bottom() - 0.1));
            assert!(frame.contains(w - 12.0, line.cy()), "left of the strip still counts");
            assert!(frame.y >= 0.0 && frame.bottom() <= h);
        }
    }
    #[test]
    fn the_corner_mask_in_physical_pixels_at_each_scaling() {
        // 1920x1080 physical pixels, a 58-unit bar strip: the mask is
        // 8 units wide, reaches the screen's right edge, and starts
        // CORNER_INWARD past the strip on either edge, trial or not.
        let (pw, ph, reach) = (1920, 1080, 58.0);
        for (scale, strip_px, bottom_top, top_bottom) in [(1.0, 8, 974, 106), (1.5, 12, 921, 159), (2.0, 16, 868, 212)] {
            let (w, h) = (pw as f32 / scale, ph as f32 / scale);
            for trial in [false, true] {
                assert_eq!(desktop_corner_mask(desktop_corner(w, h, reach, true, trial), scale, pw), (pw - strip_px, bottom_top, pw, ph), "bottom at {scale} trial={trial}");
                assert_eq!(desktop_corner_mask(desktop_corner(w, h, reach, false, trial), scale, pw), (pw - strip_px, 0, pw, top_bottom), "top at {scale} trial={trial}");
            }
            let c = desktop_corner(w, h, reach, false, false);
            assert!(c.contains((pw - 1) as f32 / scale, 1.0 / scale), "extreme top corner pixel at {scale}");
            assert!(c.contains((pw - 1) as f32 / scale, (top_bottom - 1) as f32 / scale), "past the chrome at {scale}");
        }
        let (w, h) = (1366.0 / 1.5, 768.0 / 1.5);
        let mask = desktop_corner_mask(desktop_corner(w, h, reach, true, true), 1.5, 1366);
        assert_eq!(mask, (1354, 609, 1366, 768));
        assert_eq!(mask.2 - mask.0, 12, "still 8 units wide in physical pixels");
    }
}

#[cfg(test)]
mod preview_tests {
    use super::*;
    fn keys(v: &[Option<&str>]) -> Vec<Option<String>> {
        v.iter().map(|k| k.map(str::to_string)).collect()
    }
    #[test]
    fn cards_group_by_profile_keeping_their_order_inside() {
        // Work, Personal, Work, none, Personal: groups in first-seen
        // order, dragged order kept inside each.
        assert_eq!(group_order(&keys(&[Some("work"), Some("home"), Some("work"), None, Some("home")])), [0, 2, 1, 4, 3]);
        assert_eq!(group_order(&keys(&[None, None])), [0, 1]);
        assert!(group_order(&[]).is_empty());
    }
    #[test]
    fn medium_cards_stand_where_they_always_have() {
        // One group, no header, medium cards: the old panel exactly.
        let l = preview_layout(&[5], (260.0, 190.0), 4, 0.0, false);
        assert_eq!(l.slots[0], rect(13.0, 13.0, 260.0, 190.0));
        assert_eq!(l.slots[4], rect(13.0, 209.0, 260.0, 190.0));
        assert_eq!(l.size, (4.0 * 266.0 + 20.0, 2.0 * 196.0 + 20.0));
        assert!(l.headers.is_empty());
        // Smaller and larger cards scale the panel with them.
        assert!(preview_layout(&[2], (204.0, 150.0), 4, 0.0, false).size.0 < l.size.0);
        assert!(preview_layout(&[2], (324.0, 236.0), 4, 0.0, false).slots[1].x > 260.0);
    }
    #[test]
    fn grouped_cards_get_a_header_row_each() {
        let l = preview_layout(&[2, 1], (260.0, 190.0), 4, 30.0, false);
        assert_eq!(l.headers.len(), 2);
        assert_eq!(l.slots[0].y, 13.0 + 36.0);
        // The second group starts below the first group's cards and
        // its own header.
        assert_eq!(l.slots[2].y, 13.0 + 36.0 + 196.0 + 36.0);
        assert_eq!(l.size.1, l.slots[2].bottom() + 13.0);
    }
    #[test]
    fn compact_rows_are_one_short_column() {
        let l = preview_layout(&[9], (324.0, 236.0), 4, 0.0, true);
        assert_eq!(l.slots.len(), 9);
        assert!(l.slots.iter().all(|r| r.x == 13.0 && r.h == 46.0));
        assert_eq!(l.size, (466.0, 13.0 + 9.0 * 52.0 - 6.0 + 13.0));
    }
    #[test]
    fn a_dragged_card_lands_on_the_nearest_allowed_slot() {
        let l = preview_layout(&[2, 2], (260.0, 190.0), 4, 30.0, false);
        let (x, y) = (l.slots[3].cx(), l.slots[3].cy());
        assert_eq!(nearest_slot(&l.slots, &[true; 4], x, y), Some(3));
        // Restricted to the first group, the same point lands there.
        assert_eq!(nearest_slot(&l.slots, &[true, true, false, false], x, y), Some(1));
        assert_eq!(nearest_slot(&[], &[], x, y), None);
    }
}
