//! Bubble Shooter rules: a hex grid hanging from the ceiling, aim
//! with a wall bounce, pop three or more of a colour, and whatever
//! is left hanging falls. Pure and unit tested; the shell only
//! paints and feeds it aim, clicks and time. Coordinates are board
//! units, origin top-left, y down. All twenty level layouts are our
//! own, drawn as rows of colour digits below.
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

/// Columns in an even row; odd rows hold one fewer and sit offset.
pub const COLS: usize = 10;
/// Rows the grid can hold. A bubble settling in `FAIL_ROW` or below
/// has crossed the line.
pub const MAX_ROWS: usize = 13;
pub const FAIL_ROW: usize = 12;
pub const RADIUS: f32 = 20.0;
pub const BOARD_W: f32 = COLS as f32 * RADIUS * 2.0;
/// Vertical distance between hex rows: sqrt(3) * radius.
pub const ROW_H: f32 = 34.641_02;
/// The line bubbles must not cross.
pub const DEAD_Y: f32 = RADIUS + FAIL_ROW as f32 * ROW_H + RADIUS;
pub const SHOOTER_X: f32 = BOARD_W / 2.0;
pub const SHOOTER_Y: f32 = DEAD_Y + 52.0;
pub const BOARD_H: f32 = SHOOTER_Y + RADIUS + 14.0;
/// Steepest aim, radians from straight up (about 75 degrees).
pub const MAX_AIM: f32 = 1.31;
pub const COLOURS: u8 = 6;
const SPEED: f32 = 920.0;

pub fn cols_in_row(row: usize) -> usize {
    if row % 2 == 0 {
        COLS
    } else {
        COLS - 1
    }
}

/// Centre of a cell in board units.
pub fn center(row: usize, col: usize) -> (f32, f32) {
    let offset = if row % 2 == 1 { RADIUS } else { 0.0 };
    (RADIUS + offset + col as f32 * RADIUS * 2.0, RADIUS + row as f32 * ROW_H)
}

/// The six hex neighbours of a cell, honouring the offset rows:
/// an even row leans left into the rows around it, an odd row right.
pub fn neighbours(row: usize, col: usize) -> Vec<(usize, usize)> {
    let (r, c) = (row as i32, col as i32);
    let deltas: [(i32, i32); 6] = if row % 2 == 0 { [(-1, -1), (-1, 0), (0, -1), (0, 1), (1, -1), (1, 0)] } else { [(-1, 0), (-1, 1), (0, -1), (0, 1), (1, 0), (1, 1)] };
    deltas
        .into_iter()
        .filter_map(|(dr, dc)| {
            let (nr, nc) = (r + dr, c + dc);
            (nr >= 0 && (nr as usize) < MAX_ROWS && nc >= 0 && (nc as usize) < cols_in_row(nr as usize)).then_some((nr as usize, nc as usize))
        })
        .collect()
}

/// One hand-designed level: rows of colour digits ('.' is empty,
/// even rows ten wide, odd rows nine) and the shots allowed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Level {
    pub rows: &'static [&'static str],
    pub shots: u32,
}
impl Level {
    pub fn bubble_count(&self) -> usize {
        self.rows.iter().flat_map(|r| r.chars()).filter(|c| *c != '.').count()
    }
    pub fn colours(&self) -> u8 {
        self.rows.iter().flat_map(|r| r.chars()).filter_map(|c| c.to_digit(10)).max().map_or(0, |m| m as u8 + 1)
    }
    /// Score needed for two and three stars. One star is the win
    /// itself; drops and saved shots are how the rest is earned.
    pub fn star_thresholds(&self) -> (u64, u64) {
        let n = self.bubble_count() as u64;
        (n * 18, n * 30)
    }
}

/// Twenty levels of our own: two colours and four rows at first,
/// six colours, deeper boards and tighter shots by the end.
pub const LEVELS: [Level; 20] = [
    Level { rows: &["0000111111", "000011111", "1111000000", "111100000"], shots: 16 },
    Level { rows: &["0011001100", "001100110", "1100110011", "110011001"], shots: 16 },
    Level { rows: &["0002221111", "000222111", "1112220000", "111222000"], shots: 18 },
    Level { rows: &["0120120120", "012012012", "0120120120", "012012012"], shots: 18 },
    Level { rows: &["0001112223", "000111222", "3332221110", "333222111", "0001112223"], shots: 20 },
    Level { rows: &["0011223300", "001122330", "3300112233", "330011223", "1122330011"], shots: 20 },
    Level { rows: &["000....111", "000...111", "222....333", "222...333", "111....000"], shots: 20 },
    Level { rows: &["0123012301", "012301230", "2301230123", "230123012", "0123012301"], shots: 21 },
    Level { rows: &["0001112223", "444333222", "2223334440", "111000444", "3332221110", "000111222"], shots: 22 },
    Level { rows: &["0011001100", "223322332", "0011001100", "443344334", "0011001100", "223322332"], shots: 22 },
    Level { rows: &["0123401234", "012340123", "4321043210", "432104321", "0123401234", "012340123"], shots: 23 },
    Level { rows: &["0000111122", "333344445", "5555444433", "222211110", "0000111122", "333344445"], shots: 23 },
    Level { rows: &["0..11..220", "0.11..22.", "33..44..55", "33..44..5", "0..11..220", "0.11..22."], shots: 24 },
    Level { rows: &["0123450123", "450123450", "3450123450", "234501234", "1234501234", "012345012"], shots: 25 },
    Level { rows: &["0001112223", "444555000", "1112223334", "555000111", "2223334445", "000111222", "3334445550"], shots: 25 },
    Level { rows: &["0011223344", "550011223", "3445500112", "233445500", "1122334455", "001122334", "5500112233"], shots: 26 },
    Level { rows: &["0.0.1.1.2.", "0.0.1.1.2", "3.3.4.4.5.", "3.3.4.4.5", "0.0.1.1.2.", "0.0.1.1.2", "3.3.4.4.5."], shots: 26 },
    Level { rows: &["0123454321", "123450123", "2345012345", "345012345", "4501234501", "501234501", "0123454321"], shots: 27 },
    Level { rows: &["0001112223", "333444555", "2221110003", "444555222", "1110003334", "555444111", "0002223334", "111555000"], shots: 28 },
    Level { rows: &["0123450123", "345012345", "5012345012", "234501234", "0123450123", "345012345", "5012345012", "234501234"], shots: 28 },
];

/// Level by its 1-based number.
pub fn level(number: u32) -> Option<&'static Level> {
    LEVELS.get(number.checked_sub(1)? as usize)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum BubbleState {
    Playing,
    Won,
    Failed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum FailReason {
    ShotsOut,
    CrossedLine,
}

/// A bubble in flight, in board units.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Flying {
    pub colour: u8,
    pub x: f32,
    pub y: f32,
    pub vx: f32,
    pub vy: f32,
}

/// What one step of flight did, so the shell can burst, drop and
/// sound exactly what happened.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ShotEvents {
    /// Where the flying bubble settled, when it did.
    pub landed: Option<(usize, usize)>,
    /// Popped cells: row, column, colour.
    pub popped: Vec<(usize, usize, u8)>,
    /// Bubbles cut loose, by centre and colour, for the fall.
    pub dropped: Vec<(f32, f32, u8)>,
    /// The level just ended, win or fail.
    pub finished: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BubbleGame {
    pub level: u32,
    /// Row-major cells, `MAX_ROWS * COLS`; the tenth column of odd
    /// rows is always empty.
    pub board: Vec<Option<u8>>,
    pub current: u8,
    pub next: u8,
    pub shots_left: u32,
    pub shots_total: u32,
    pub score: u64,
    pub state: BubbleState,
    pub fail_reason: Option<FailReason>,
    pub flying: Option<Flying>,
    /// The shell has recorded this ending (stars, life) already.
    pub recorded: bool,
    rng: u64,
}
impl Default for BubbleGame {
    fn default() -> Self {
        BubbleGame::new(1, 1)
    }
}
impl BubbleGame {
    pub fn new(number: u32, seed: u64) -> BubbleGame {
        let number = number.clamp(1, LEVELS.len() as u32);
        let spec = level(number).expect("clamped level exists");
        let mut board = vec![None; MAX_ROWS * COLS];
        for (row, text) in spec.rows.iter().enumerate() {
            for (col, ch) in text.chars().enumerate() {
                if let Some(d) = ch.to_digit(10) {
                    if col < cols_in_row(row) && (d as u8) < COLOURS {
                        board[row * COLS + col] = Some(d as u8);
                    }
                }
            }
        }
        let mut game = BubbleGame {
            level: number,
            board,
            current: 0,
            next: 0,
            shots_left: spec.shots,
            shots_total: spec.shots,
            score: 0,
            state: BubbleState::Playing,
            fail_reason: None,
            flying: None,
            recorded: false,
            rng: seed | 1,
        };
        game.current = game.pick_colour();
        game.next = game.pick_colour();
        game
    }

    pub fn get(&self, row: usize, col: usize) -> Option<u8> {
        (row < MAX_ROWS && col < cols_in_row(row)).then(|| self.board.get(row * COLS + col).copied().flatten()).flatten()
    }
    fn set(&mut self, row: usize, col: usize, colour: Option<u8>) {
        if row < MAX_ROWS && col < cols_in_row(row) {
            self.board[row * COLS + col] = colour;
        }
    }
    pub fn bubbles_left(&self) -> usize {
        self.board.iter().filter(|c| c.is_some()).count()
    }
    pub fn colours_present(&self) -> Vec<u8> {
        let mut present: Vec<u8> = self.board.iter().flatten().copied().collect();
        present.sort_unstable();
        present.dedup();
        present
    }
    pub fn spec(&self) -> &'static Level {
        level(self.level).unwrap_or(&LEVELS[0])
    }
    /// Stars for the score as it stands; a win is always at least one.
    pub fn stars(&self) -> u8 {
        if self.state != BubbleState::Won {
            return 0;
        }
        let (two, three) = self.spec().star_thresholds();
        if self.score >= three {
            3
        } else if self.score >= two {
            2
        } else {
            1
        }
    }

    fn rand(&mut self) -> u64 {
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.rng = x | 1;
        x
    }
    /// A colour that is actually on the board, so a shot is never
    /// useless before it is fired.
    fn pick_colour(&mut self) -> u8 {
        let present = self.colours_present();
        if present.is_empty() {
            return 0;
        }
        present[(self.rand() % present.len() as u64) as usize]
    }

    /// Swap the loaded bubble with the next one.
    pub fn swap(&mut self) -> bool {
        if self.state != BubbleState::Playing || self.flying.is_some() {
            return false;
        }
        std::mem::swap(&mut self.current, &mut self.next);
        true
    }

    /// Fire the loaded bubble at `angle` radians from straight up.
    pub fn shoot(&mut self, angle: f32) -> bool {
        if self.state != BubbleState::Playing || self.flying.is_some() || self.shots_left == 0 || !angle.is_finite() {
            return false;
        }
        let angle = angle.clamp(-MAX_AIM, MAX_AIM);
        self.shots_left -= 1;
        self.flying = Some(Flying { colour: self.current, x: SHOOTER_X, y: SHOOTER_Y, vx: angle.sin() * SPEED, vy: -angle.cos() * SPEED });
        self.current = self.next;
        self.next = self.pick_colour();
        if !self.colours_present().contains(&self.current) {
            self.current = self.pick_colour();
        }
        true
    }

    /// Dotted aim path from the shooter, bouncing off the side walls
    /// and stopping at the ceiling or the first bubble it would hit.
    pub fn trajectory(&self, angle: f32) -> Vec<(f32, f32)> {
        let angle = if angle.is_finite() { angle.clamp(-MAX_AIM, MAX_AIM) } else { 0.0 };
        let (mut x, mut y) = (SHOOTER_X, SHOOTER_Y);
        let (mut vx, vy) = (angle.sin(), -angle.cos());
        let mut points = Vec::new();
        let step = 6.0;
        for i in 0..260 {
            x += vx * step;
            y += vy * step;
            if x < RADIUS {
                x = RADIUS + (RADIUS - x);
                vx = -vx;
                points.push((x, y));
            } else if x > BOARD_W - RADIUS {
                x = BOARD_W - RADIUS - (x - (BOARD_W - RADIUS));
                vx = -vx;
                points.push((x, y));
            }
            if y <= RADIUS || self.touches(x, y).is_some() {
                points.push((x.clamp(RADIUS, BOARD_W - RADIUS), y.max(RADIUS)));
                break;
            }
            if i % 3 == 2 {
                points.push((x, y));
            }
        }
        points
    }

    /// Where a shot at `angle` would settle, for the aim ghost.
    pub fn aim_cell(&self, angle: f32) -> Option<(usize, usize)> {
        let points = self.trajectory(angle);
        let (x, y) = *points.last()?;
        self.snap(x, y, self.touches(x, y))
    }

    /// The settled bubble a flying centre at (x, y) would touch.
    fn touches(&self, x: f32, y: f32) -> Option<(usize, usize)> {
        let mut best: Option<((usize, usize), f32)> = None;
        for row in 0..MAX_ROWS {
            for col in 0..cols_in_row(row) {
                if self.get(row, col).is_none() {
                    continue;
                }
                let (cx, cy) = center(row, col);
                let d = (cx - x).hypot(cy - y);
                if d < RADIUS * 1.92 && best.is_none_or(|(_, bd)| d < bd) {
                    best = Some(((row, col), d));
                }
            }
        }
        best.map(|(cell, _)| cell)
    }

    /// The empty cell a bubble arriving at (x, y) snaps to: beside
    /// the bubble it touched, or on the ceiling row, nearest first.
    pub fn snap(&self, x: f32, y: f32, touched: Option<(usize, usize)>) -> Option<(usize, usize)> {
        let empty = |row: usize, col: usize| self.get(row, col).is_none();
        let mut candidates: Vec<(usize, usize)> = match touched {
            Some((row, col)) => neighbours(row, col).into_iter().filter(|&(r, c)| empty(r, c)).collect(),
            None => (0..cols_in_row(0)).filter(|&c| empty(0, c)).map(|c| (0, c)).collect(),
        };
        if candidates.is_empty() {
            // Boxed in: any empty cell hanging off the cluster or
            // the ceiling, nearest to where the bubble arrived.
            for row in 0..MAX_ROWS {
                for col in 0..cols_in_row(row) {
                    if empty(row, col) && (row == 0 || neighbours(row, col).iter().any(|&(r, c)| self.get(r, c).is_some())) {
                        candidates.push((row, col));
                    }
                }
            }
        }
        candidates.into_iter().min_by(|a, b| {
            let da = {
                let (cx, cy) = center(a.0, a.1);
                (cx - x).hypot(cy - y)
            };
            let db = {
                let (cx, cy) = center(b.0, b.1);
                (cx - x).hypot(cy - y)
            };
            da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
        })
    }

    /// Advance the flying bubble. Resolving a landing pops, drops,
    /// scores and ends the level exactly once.
    pub fn step(&mut self, dt: f32) -> ShotEvents {
        let mut events = ShotEvents::default();
        if self.state != BubbleState::Playing || dt <= 0.0 || !dt.is_finite() {
            return events;
        }
        let Some(mut fly) = self.flying else { return events };
        // Substep so a fast bubble can never tunnel through another.
        let chunks = ((dt / (1.0 / 240.0)).ceil() as usize).clamp(1, 40);
        let h = dt.min(0.05) / chunks as f32;
        for _ in 0..chunks {
            fly.x += fly.vx * h;
            fly.y += fly.vy * h;
            if fly.x < RADIUS {
                fly.x = RADIUS + (RADIUS - fly.x);
                fly.vx = -fly.vx;
            } else if fly.x > BOARD_W - RADIUS {
                fly.x = BOARD_W - RADIUS - (fly.x - (BOARD_W - RADIUS));
                fly.vx = -fly.vx;
            }
            let touched = self.touches(fly.x, fly.y);
            if fly.y <= RADIUS || touched.is_some() {
                self.flying = None;
                if let Some((row, col)) = self.snap(fly.x, fly.y, touched) {
                    self.set(row, col, Some(fly.colour));
                    events.landed = Some((row, col));
                    self.resolve(row, col, &mut events);
                }
                return events;
            }
        }
        self.flying = Some(fly);
        events
    }

    /// Connected group of one colour containing a cell.
    pub fn group(&self, row: usize, col: usize) -> Vec<(usize, usize)> {
        let Some(colour) = self.get(row, col) else { return Vec::new() };
        let mut seen = HashSet::from([(row, col)]);
        let mut stack = vec![(row, col)];
        while let Some((r, c)) = stack.pop() {
            for (nr, nc) in neighbours(r, c) {
                if self.get(nr, nc) == Some(colour) && seen.insert((nr, nc)) {
                    stack.push((nr, nc));
                }
            }
        }
        seen.into_iter().collect()
    }

    /// Every bubble still hanging from the ceiling.
    fn anchored(&self) -> HashSet<(usize, usize)> {
        let mut seen = HashSet::new();
        let mut stack: Vec<(usize, usize)> = (0..cols_in_row(0)).filter(|&c| self.get(0, c).is_some()).map(|c| (0, c)).collect();
        while let Some((r, c)) = stack.pop() {
            if !seen.insert((r, c)) {
                continue;
            }
            for (nr, nc) in neighbours(r, c) {
                if self.get(nr, nc).is_some() && !seen.contains(&(nr, nc)) {
                    stack.push((nr, nc));
                }
            }
        }
        seen
    }

    fn resolve(&mut self, row: usize, col: usize, events: &mut ShotEvents) {
        let group = self.group(row, col);
        if group.len() >= 3 {
            let colour = self.get(row, col).unwrap_or(0);
            self.score += group.len() as u64 * 10 + (group.len() as u64 - 3) * 5;
            for (r, c) in group {
                self.set(r, c, None);
                events.popped.push((r, c, colour));
            }
            // Whatever the pop cut loose falls, and pays better.
            let anchored = self.anchored();
            for r in 0..MAX_ROWS {
                for c in 0..cols_in_row(r) {
                    if let Some(colour) = self.get(r, c) {
                        if !anchored.contains(&(r, c)) {
                            self.set(r, c, None);
                            let (x, y) = center(r, c);
                            events.dropped.push((x, y, colour));
                            self.score += 25;
                        }
                    }
                }
            }
        }
        // Keep the queue honest: never load a colour that is gone.
        if self.bubbles_left() > 0 {
            if !self.colours_present().contains(&self.current) {
                self.current = self.pick_colour();
            }
            if !self.colours_present().contains(&self.next) {
                self.next = self.pick_colour();
            }
        }
        if self.bubbles_left() == 0 {
            self.state = BubbleState::Won;
            self.score += self.shots_left as u64 * 30;
            events.finished = true;
        } else if (FAIL_ROW..MAX_ROWS).any(|r| (0..cols_in_row(r)).any(|c| self.get(r, c).is_some())) {
            self.state = BubbleState::Failed;
            self.fail_reason = Some(FailReason::CrossedLine);
            events.finished = true;
        } else if self.shots_left == 0 {
            self.state = BubbleState::Failed;
            self.fail_reason = Some(FailReason::ShotsOut);
            events.finished = true;
        }
    }

    /// Pull a saved game back into range; false when it is not a
    /// game at all and should be dropped.
    pub fn sanitize(&mut self) -> bool {
        if !(1..=LEVELS.len() as u32).contains(&self.level) {
            return false;
        }
        self.board.resize(MAX_ROWS * COLS, None);
        self.board.truncate(MAX_ROWS * COLS);
        for row in 0..MAX_ROWS {
            for col in 0..COLS {
                let cell = &mut self.board[row * COLS + col];
                if col >= cols_in_row(row) || cell.is_some_and(|c| c >= COLOURS) {
                    *cell = None;
                }
            }
        }
        self.shots_total = self.shots_total.clamp(1, 200);
        self.shots_left = self.shots_left.min(self.shots_total);
        self.score = self.score.min(10_000_000);
        self.rng |= 1;
        if self.current >= COLOURS {
            self.current = 0;
        }
        if self.next >= COLOURS {
            self.next = 0;
        }
        if let Some(fly) = self.flying {
            let ok = fly.colour < COLOURS && [fly.x, fly.y, fly.vx, fly.vy].iter().all(|v| v.is_finite()) && fly.x > -50.0 && fly.x < BOARD_W + 50.0 && fly.y > -50.0 && fly.y < BOARD_H + 50.0;
            if !ok {
                self.flying = None;
                self.shots_left = (self.shots_left + 1).min(self.shots_total);
            }
        }
        if self.bubbles_left() == 0 && self.flying.is_none() {
            self.state = BubbleState::Won;
        } else if self.state == BubbleState::Won {
            self.state = BubbleState::Playing;
            self.recorded = false;
        }
        if self.state == BubbleState::Playing && self.flying.is_none() && self.shots_left == 0 && self.bubbles_left() > 0 {
            self.state = BubbleState::Failed;
            self.fail_reason = Some(FailReason::ShotsOut);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn empty_game() -> BubbleGame {
        let mut game = BubbleGame::new(1, 7);
        game.board = vec![None; MAX_ROWS * COLS];
        game.shots_left = 10;
        game.shots_total = 10;
        game
    }
    fn put(game: &mut BubbleGame, row: usize, col: usize, colour: u8) {
        game.set(row, col, Some(colour));
    }
    /// Fire and step until the bubble lands.
    fn fire(game: &mut BubbleGame, angle: f32) -> ShotEvents {
        assert!(game.shoot(angle), "shot should fire");
        for _ in 0..600 {
            let events = game.step(1.0 / 60.0);
            if events.landed.is_some() || game.flying.is_none() {
                return events;
            }
        }
        panic!("bubble never landed");
    }

    #[test]
    fn hex_neighbours_honour_offset_rows() {
        // Even row: leans left above and below.
        let even = neighbours(2, 4);
        for cell in [(1, 3), (1, 4), (2, 3), (2, 5), (3, 3), (3, 4)] {
            assert!(even.contains(&cell), "even row missing {cell:?}");
        }
        // Odd row: leans right, and neighbours are mutual.
        let odd = neighbours(3, 4);
        for cell in [(2, 4), (2, 5), (3, 3), (3, 5), (4, 4), (4, 5)] {
            assert!(odd.contains(&cell), "odd row missing {cell:?}");
        }
        for row in 0..MAX_ROWS {
            for col in 0..cols_in_row(row) {
                for (nr, nc) in neighbours(row, col) {
                    assert!(neighbours(nr, nc).contains(&(row, col)), "({row},{col}) -> ({nr},{nc}) not mutual");
                    let (x1, y1) = center(row, col);
                    let (x2, y2) = center(nr, nc);
                    assert!(((x1 - x2).hypot(y1 - y2) - RADIUS * 2.0).abs() < 0.01, "neighbours must touch");
                }
            }
        }
        assert_eq!(neighbours(0, 0).len(), 2, "corner has two neighbours");
    }

    #[test]
    fn all_twenty_levels_are_valid_and_hang_from_the_ceiling() {
        assert_eq!(LEVELS.len(), 20);
        let mut last_colours = 0;
        for (i, spec) in LEVELS.iter().enumerate() {
            for (row, text) in spec.rows.iter().enumerate() {
                assert_eq!(text.chars().count(), cols_in_row(row), "level {} row {row} width", i + 1);
                for ch in text.chars() {
                    assert!(ch == '.' || ch.to_digit(10).is_some_and(|d| (d as u8) < COLOURS), "level {} bad cell {ch}", i + 1);
                }
            }
            let game = BubbleGame::new(i as u32 + 1, 3);
            assert_eq!(game.bubbles_left(), spec.bubble_count());
            assert_eq!(game.anchored().len(), spec.bubble_count(), "level {} has a floating bubble", i + 1);
            assert!(spec.shots >= 10 && spec.shots <= 40, "level {} shots", i + 1);
            assert!(spec.colours() >= 2 && spec.colours() <= COLOURS);
            let (two, three) = spec.star_thresholds();
            assert!(two < three && two > 0);
            last_colours = last_colours.max(spec.colours());
        }
        assert_eq!(last_colours, COLOURS, "later levels use the full palette");
        assert!(LEVELS[19].bubble_count() > LEVELS[0].bubble_count(), "boards deepen");
        assert!(level(0).is_none() && level(21).is_none() && level(20).is_some());
    }

    #[test]
    fn trajectory_bounces_off_the_wall_and_stops_at_bubbles() {
        let game = empty_game();
        let points = game.trajectory(-1.1);
        assert!(points.len() > 8);
        // It reaches the left wall, then comes back right: a bounce.
        let wall = points.iter().position(|(x, _)| *x <= RADIUS + 6.0).expect("aim should reach the wall");
        assert!(points[wall + 1..].iter().any(|(x, _)| *x > RADIUS + 30.0), "no bounce shown: {points:?}");
        assert!(points.iter().all(|(x, y)| *x >= RADIUS - 0.1 && *x <= BOARD_W - RADIUS + 0.1 && *y >= RADIUS - 0.1));
        // Straight up into a settled bubble stops below it.
        let mut blocked = empty_game();
        put(&mut blocked, 0, 4, 0);
        put(&mut blocked, 0, 5, 0);
        let points = blocked.trajectory(0.0);
        let last = points.last().unwrap();
        assert!(last.1 > RADIUS + 20.0, "trajectory should stop at the bubble, ended {last:?}");
    }

    #[test]
    fn aim_cell_matches_where_the_shot_lands() {
        let mut game = empty_game();
        put(&mut game, 0, 4, 0);
        put(&mut game, 0, 5, 0);
        game.current = 1;
        game.next = 1;
        let preview = game.aim_cell(0.0);
        let events = fire(&mut game, 0.0);
        assert_eq!(preview, events.landed);
    }

    #[test]
    fn snap_picks_the_nearest_empty_neighbour_or_ceiling_cell() {
        let mut game = empty_game();
        put(&mut game, 0, 4, 0);
        // Arriving under-left of the bubble snaps to its lower-left.
        let (x, y) = center(1, 3);
        assert_eq!(game.snap(x, y + 6.0, Some((0, 4))), Some((1, 3)));
        // Ceiling arrival snaps onto the top row.
        let (x, _) = center(0, 7);
        assert_eq!(game.snap(x + 4.0, RADIUS, None), Some((0, 7)));
        // Never snaps onto a taken or invalid cell.
        for row in 0..4 {
            for col in 0..cols_in_row(row) {
                let (x, y) = center(row, col);
                if let Some((r, c)) = game.snap(x, y, Some((0, 4))) {
                    assert!(game.get(r, c).is_none() && c < cols_in_row(r));
                }
            }
        }
    }

    #[test]
    fn three_of_a_colour_pop_and_loose_bubbles_drop() {
        let mut game = empty_game();
        // Two reds on the ceiling hold a blue pair beneath them.
        put(&mut game, 0, 4, 0);
        put(&mut game, 0, 5, 0);
        put(&mut game, 1, 3, 1);
        put(&mut game, 2, 3, 1);
        put(&mut game, 0, 0, 2);
        game.current = 0;
        game.next = 2;
        // Shoot red up the middle; it lands beside the reds, pops
        // all three, and the blues lose their anchor and fall.
        let events = fire(&mut game, 0.0);
        assert_eq!(events.popped.len(), 3, "popped {events:?}");
        assert_eq!(events.dropped.len(), 2, "dropped {events:?}");
        assert_eq!(game.bubbles_left(), 1, "only the far green remains");
        assert!(game.score >= 3 * 10 + 2 * 25);
        assert_eq!(game.state, BubbleState::Playing);
    }

    #[test]
    fn two_of_a_colour_do_not_pop() {
        let mut game = empty_game();
        put(&mut game, 0, 4, 0);
        put(&mut game, 0, 0, 1);
        game.current = 0;
        game.next = 1;
        let events = fire(&mut game, 0.0);
        assert!(events.popped.is_empty());
        assert_eq!(game.bubbles_left(), 3);
    }

    #[test]
    fn swap_exchanges_current_and_next_only_while_playing() {
        let mut game = BubbleGame::new(3, 5);
        let (a, b) = (game.current, game.next);
        assert!(game.swap());
        assert_eq!((game.current, game.next), (b, a));
        assert!(game.shoot(0.0));
        assert!(!game.swap(), "no swap mid-flight");
        assert!(!game.shoot(0.0), "no second shot mid-flight");
    }

    #[test]
    fn queue_only_loads_colours_on_the_board() {
        for seed in 0..40 {
            let game = BubbleGame::new(1 + seed % 20, seed as u64 * 7919 + 1);
            let present = game.colours_present();
            assert!(present.contains(&game.current) && present.contains(&game.next));
        }
    }

    #[test]
    fn clearing_the_board_wins_with_shot_bonus_and_stars() {
        let mut game = empty_game();
        put(&mut game, 0, 4, 0);
        put(&mut game, 0, 5, 0);
        game.current = 0;
        game.next = 0;
        let shots = game.shots_left;
        let events = fire(&mut game, 0.0);
        assert!(events.finished);
        assert_eq!(game.state, BubbleState::Won);
        assert_eq!(game.score, 30 + (shots - 1) as u64 * 30, "pop plus saved-shot bonus");
        assert!((1..=3).contains(&game.stars()));
        assert!(!game.shoot(0.0), "no shooting after the win");
    }

    #[test]
    fn running_out_of_shots_fails() {
        let mut game = empty_game();
        put(&mut game, 0, 0, 0);
        put(&mut game, 0, 9, 1);
        game.current = 0;
        game.next = 1;
        game.shots_left = 1;
        let events = fire(&mut game, 0.9);
        assert!(events.finished);
        assert_eq!(game.state, BubbleState::Failed);
        assert_eq!(game.fail_reason, Some(FailReason::ShotsOut));
        assert_eq!(game.stars(), 0);
    }

    #[test]
    fn settling_below_the_line_fails() {
        let mut game = empty_game();
        // A column hanging to just above the line; one more bubble
        // under it crosses.
        for row in 0..FAIL_ROW {
            put(&mut game, row, 4, (row % 2) as u8);
        }
        game.current = 2;
        game.next = 0;
        let events = fire(&mut game, 0.0);
        assert!(events.finished, "{events:?}");
        assert_eq!(game.state, BubbleState::Failed);
        assert_eq!(game.fail_reason, Some(FailReason::CrossedLine));
    }

    #[test]
    fn a_bounced_shot_flies_and_lands() {
        let mut game = empty_game();
        put(&mut game, 0, 0, 0);
        game.current = 0;
        game.next = 0;
        // Hard left: off the wall and up to the ceiling.
        let events = fire(&mut game, -1.25);
        assert!(events.landed.is_some());
        assert_eq!(game.bubbles_left(), 2);
    }

    #[test]
    fn sanitize_repairs_a_tampered_save() {
        let mut game = BubbleGame::new(4, 9);
        game.board[3] = Some(99);
        game.board[COLS + 9] = Some(1); // invalid tenth cell of an odd row
        game.shots_left = 999;
        game.current = 42;
        game.flying = Some(Flying { colour: 0, x: f32::NAN, y: 0.0, vx: 0.0, vy: -1.0 });
        assert!(game.sanitize());
        assert_eq!(game.get(0, 3), None);
        assert!(game.shots_left <= game.shots_total);
        assert!(game.current < COLOURS);
        assert!(game.flying.is_none());
        let mut bogus = BubbleGame::new(1, 1);
        bogus.level = 99;
        assert!(!bogus.sanitize());
    }

    #[test]
    fn a_game_round_trips_through_json() {
        let mut game = BubbleGame::new(6, 123);
        assert!(game.shoot(0.3));
        game.step(0.05);
        let bytes = serde_json::to_vec(&game).unwrap();
        let mut back: BubbleGame = serde_json::from_slice(&bytes).unwrap();
        assert!(back.sanitize());
        assert_eq!(back.level, 6);
        assert_eq!(back.board, game.board);
        assert_eq!(back.shots_left, game.shots_left);
    }
}
