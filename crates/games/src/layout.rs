//! Pure layout maths for the game hub and Tic Tac Toe board.
//!
//! The shell paints what this module places. Every text row gets its
//! own band inside its card, the action (Play button or Coming soon
//! pill) gets a band of its own below the stats, and the thumbnail
//! band is handed to the painter as a clip rectangle, so no label can
//! ever sit on another label and no art can spill outside its box,
//! at any window size or display scaling. Text widths are estimated
//! with a deliberately generous per-character model; the shell also
//! measures with the real font and shrinks through [`fit_size`].

/// A plain rectangle in interface units.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Box {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}
impl Box {
    pub fn new(x: f32, y: f32, w: f32, h: f32) -> Box {
        Box { x, y, w, h }
    }
    pub fn right(&self) -> f32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }
    pub fn cx(&self) -> f32 {
        self.x + self.w / 2.0
    }
    pub fn cy(&self) -> f32 {
        self.y + self.h / 2.0
    }
    pub fn overlaps(&self, other: &Box) -> bool {
        self.x < other.right() && other.x < self.right() && self.y < other.bottom() && other.y < self.bottom()
    }
    pub fn inside(&self, outer: &Box) -> bool {
        self.x >= outer.x - 0.01 && self.y >= outer.y - 0.01 && self.right() <= outer.right() + 0.01 && self.bottom() <= outer.bottom() + 0.01
    }
}

/// Generous text width estimate: wider than the real UI font for the
/// same string, so a layout that fits here fits on screen in both
/// English and Polish (Polish words run longer and carry diacritics,
/// which measure like their base letters).
pub fn text_width(text: &str, size: f32, weight: u16) -> f32 {
    let factor: f32 = text
        .chars()
        .map(|c| match c {
            ' ' => 0.34,
            'i' | 'l' | 'j' | 'I' | '.' | ',' | ':' | ';' | '|' | '!' | '\'' | '·' => 0.34,
            'm' | 'w' | 'M' | 'W' => 0.94,
            c if c.is_uppercase() => 0.74,
            c if c.is_ascii_digit() => 0.60,
            '—' | '–' => 0.62,
            _ => 0.60,
        })
        .sum();
    factor * size * if weight >= 700 { 1.05 } else { 1.0 }
}

/// The largest size at or below `base` whose estimated width fits
/// `max_w`, never below `min`. The shell feeds the real measured
/// width in as `measured_at_base` when it has it.
pub fn fit_size(text: &str, max_w: f32, base: f32, min: f32, weight: u16) -> f32 {
    let w = text_width(text, base, weight);
    if w <= max_w || w <= 0.0 {
        return base;
    }
    (base * max_w / w).clamp(min, base)
}

/// One hub card, split into bands that cannot overlap.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Card {
    pub card: Box,
    /// Thumbnail art; the painter clips to exactly this box.
    pub art: Box,
    pub name: Box,
    pub detail: Box,
    /// Play button or Coming soon pill, in its own band.
    pub action: Box,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Hub {
    pub cards: Vec<Card>,
    pub footer: Box,
    pub cols: usize,
}

pub const GAP: f32 = 14.0;
pub const FOOTER_H: f32 = 54.0;
const PAD: f32 = 12.0;
const NAME_H: f32 = 24.0;
/// Two lines: Polish stats are long, and shrinking them to one
/// line would make them unreadable.
const DETAIL_H: f32 = 36.0;
const ACTION_H: f32 = 38.0;
const ROW_GAP: f32 = 5.0;

/// Lay out `count` cards inside a content box of `w` × `h` interface
/// units. Three columns when there is room, two when narrow; the
/// thumbnail band absorbs whatever height is left, so the text and
/// action bands keep their full height at every size.
pub fn hub(w: f32, h: f32, count: usize) -> Hub {
    let cols = if w >= 660.0 { 3 } else { 2 };
    let rows = count.div_ceil(cols).max(1);
    let card_w = ((w - GAP * (cols - 1) as f32) / cols as f32).max(120.0);
    let grid_h = (h - FOOTER_H - GAP).max(120.0);
    let card_h = ((grid_h - GAP * (rows - 1) as f32) / rows as f32).clamp(150.0, 252.0);
    let mut cards = Vec::with_capacity(count);
    for i in 0..count {
        let card = Box::new((i % cols) as f32 * (card_w + GAP), (i / cols) as f32 * (card_h + GAP), card_w, card_h);
        let inner_w = (card.w - PAD * 2.0).max(40.0);
        let action = Box::new(card.x + PAD, card.bottom() - PAD - ACTION_H, inner_w, ACTION_H);
        let detail = Box::new(card.x + PAD, action.y - ROW_GAP - DETAIL_H, inner_w, DETAIL_H);
        let name = Box::new(card.x + PAD, detail.y - ROW_GAP - NAME_H, inner_w, NAME_H);
        let art_h = (name.y - ROW_GAP - (card.y + PAD)).max(20.0);
        let art = Box::new(card.x + PAD, card.y + PAD, inner_w, art_h);
        cards.push(Card { card, art, name, detail, action });
    }
    let footer_y = rows as f32 * card_h + (rows - 1) as f32 * GAP + GAP;
    Hub { cards, footer: Box::new(0.0, footer_y.min(h - FOOTER_H).max(0.0), w, FOOTER_H), cols }
}

/// Tic Tac Toe: the status line is centred on the board itself, not
/// on the window, so "Your turn" always sits over the middle cell.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Board {
    pub status: Box,
    pub board: Box,
    pub side: Box,
    pub cell: f32,
    pub gap: f32,
}

pub fn board(w: f32, h: f32) -> Board {
    let side_w = 252.0f32.min(w * 0.38).max(168.0);
    let status_h = 40.0;
    let side = ((h - status_h - 8.0).min(w - side_w - 28.0)).clamp(168.0, 560.0);
    let board_x = ((w - side_w - 24.0 - side) / 2.0).max(0.0);
    let board = Box::new(board_x, status_h + 8.0, side, side);
    let status = Box::new(board.x, 0.0, board.w, status_h);
    let side_box = Box::new(w - side_w, 0.0, side_w, h);
    let gap = (side * 0.028).clamp(7.0, 14.0);
    Board { status, board, side: side_box, cell: (side - gap * 2.0) / 3.0, gap }
}

impl Board {
    pub fn cell_box(&self, i: usize) -> Box {
        Box::new(self.board.x + (i % 3) as f32 * (self.cell + self.gap), self.board.y + (i / 3) as f32 * (self.cell + self.gap), self.cell, self.cell)
    }
}

/// Particle counts by quality: Lite keeps the feel, drops the cost.
pub fn particles(lite: bool, reduced_motion: bool) -> usize {
    match (lite, reduced_motion) {
        (_, true) => 0,
        (true, false) => 14,
        (false, false) => 42,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // The longest hub strings in both languages, stats included.
    const NAMES: [&str; 10] = ["Tic Tac Toe", "Kółko i krzyżyk", "Sudoku", "Runner", "Biegacz", "Bubble Shooter", "Strzelanka bąbelkowa", "Gem Match", "Dopasuj klejnoty", "Coming soon"];
    const DETAILS: [&str; 8] = [
        "Won 128 · Lost 96 · Drawn 41",
        "Wygrane 128 · Przegrane 96 · Remisy 41",
        "Won 37 · Four difficulties",
        "Wygrane 37 · Cztery poziomy trudności",
        "Vs computer or two players",
        "Z komputerem albo we dwoje",
        "Pop three or more",
        "Zbij trzy lub więcej",
    ];

    #[test]
    fn hub_bands_never_overlap_at_any_scaling() {
        // Content boxes for a 1920×1080 screen at 100/150/200%
        // scaling (logical units shrink as scaling grows), plus a
        // small laptop and the fullscreen size.
        for (w, h) in [(836.0, 560.0), (836.0, 470.0), (836.0, 426.0), (700.0, 420.0), (560.0, 560.0), (1500.0, 800.0)] {
            let layout = hub(w, h, 5);
            assert_eq!(layout.cards.len(), 5);
            for c in &layout.cards {
                for band in [c.art, c.name, c.detail, c.action] {
                    assert!(band.inside(&c.card), "band {band:?} escapes card {:?} at {w}x{h}", c.card);
                }
                assert!(!c.art.overlaps(&c.name), "art/name overlap at {w}x{h}");
                assert!(!c.name.overlaps(&c.detail), "name/detail overlap at {w}x{h}");
                assert!(!c.detail.overlaps(&c.action), "detail/action overlap at {w}x{h}");
                assert!(!c.name.overlaps(&c.action), "name/action overlap at {w}x{h}");
                // Coming soon / Play live in the action band, below
                // the name: they can never cover it.
                assert!(c.action.y >= c.name.bottom());
                assert!(c.action.h >= 34.0, "action target too small at {w}x{h}");
            }
            for (i, a) in layout.cards.iter().enumerate() {
                for b in &layout.cards[i + 1..] {
                    assert!(!a.card.overlaps(&b.card), "cards overlap at {w}x{h}");
                }
                assert!(!a.card.overlaps(&layout.footer), "card/footer overlap at {w}x{h}");
            }
        }
    }

    #[test]
    fn hub_text_fits_in_english_and_polish() {
        for (w, h) in [(836.0, 560.0), (700.0, 420.0), (560.0, 560.0)] {
            let layout = hub(w, h, 5);
            let name_w = layout.cards[0].name.w;
            let detail_w = layout.cards[0].detail.w;
            for name in NAMES {
                let size = fit_size(name, name_w, 16.0, 11.0, 700);
                assert!(text_width(name, size, 700) <= name_w + 0.5, "{name} at {size} overflows {name_w}");
                assert!(size >= 11.0);
            }
            for detail in DETAILS {
                // Two wrapped lines at full size, and no single word
                // wider than the band.
                assert!(text_width(detail, 12.0, 400) <= detail_w * 1.92, "{detail} overflows two lines of {detail_w}");
                for word in detail.split_whitespace() {
                    assert!(text_width(word, 12.0, 400) <= detail_w, "{word} overflows {detail_w}");
                }
            }
            // The action band is the full inner width: "Play now" /
            // "Zagraj" and "Coming soon" / "Wkrótce" always fit.
            let action_w = layout.cards[0].action.w;
            for label in ["Play now", "Zagraj", "Coming soon", "Wkrótce"] {
                assert!(text_width(label, 13.0, 600) + 44.0 <= action_w, "{label} overflows action band {action_w}");
            }
        }
    }

    #[test]
    fn status_is_centred_on_the_board() {
        for (w, h) in [(836.0, 560.0), (700.0, 420.0), (1200.0, 700.0)] {
            let b = board(w, h);
            assert!((b.status.cx() - b.board.cx()).abs() < 0.01, "status not centred on board at {w}x{h}");
            assert_eq!(b.status.w, b.board.w);
            assert!(!b.status.overlaps(&b.board));
            assert!(!b.board.overlaps(&b.side), "board/side overlap at {w}x{h}");
            for i in 0..9 {
                assert!(b.cell_box(i).inside(&b.board));
            }
            for label in ["Your turn", "Twój ruch", "Computer is thinking…", "Komputer myśli…"] {
                let size = fit_size(label, b.status.w - 32.0, 19.0, 12.0, 700);
                assert!(text_width(label, size, 700) <= b.status.w - 31.5);
            }
        }
    }

    #[test]
    fn lite_and_reduced_motion_cut_particles() {
        assert_eq!(particles(false, false), 42);
        assert_eq!(particles(true, false), 14);
        assert_eq!(particles(false, true), 0);
        assert_eq!(particles(true, true), 0);
    }
}
