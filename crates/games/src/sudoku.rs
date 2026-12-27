//! Sudoku rules: a generator whose every puzzle has exactly one
//! solution (proven by counting solutions while clues are removed),
//! notes, undo, hints, three mistakes, and a pause-aware timer.
//! Pure logic, no Windows code, fully unit tested.
use serde::{Deserialize, Serialize};

pub const MAX_MISTAKES: u8 = 3;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SudokuDifficulty {
    #[default]
    Easy,
    Medium,
    Hard,
    Expert,
}
impl SudokuDifficulty {
    pub const ALL: [SudokuDifficulty; 4] = [Self::Easy, Self::Medium, Self::Hard, Self::Expert];
    pub fn index(self) -> usize {
        self as usize
    }
    /// Cells the generator tries to remove. It stops early only when
    /// removing more would break the one-solution promise.
    fn removals(self) -> usize {
        match self {
            Self::Easy => 40,
            Self::Medium => 47,
            Self::Hard => 52,
            Self::Expert => 56,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SudokuState {
    #[default]
    Playing,
    Won,
    Failed,
}

/// What placing a digit did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Placed {
    Correct,
    Wrong,
    NoteOn,
    NoteOff,
    Erased,
    Rejected,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
struct Snapshot {
    entries: Vec<u8>,
    notes: Vec<u16>,
}
impl Default for Snapshot {
    fn default() -> Self {
        Snapshot { entries: vec![0; 81], notes: vec![0; 81] }
    }
}

/// One Sudoku game, saved whole so closing the hub keeps it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SudokuGame {
    pub difficulty: SudokuDifficulty,
    /// The givens; 0 is a cell to fill.
    pub puzzle: Vec<u8>,
    pub solution: Vec<u8>,
    /// What is on the board now, givens included.
    pub entries: Vec<u8>,
    /// Pencil notes per cell, bit `d` set means digit `d` is noted.
    pub notes: Vec<u16>,
    pub notes_mode: bool,
    pub mistakes: u8,
    pub hints: u32,
    pub elapsed_secs: u64,
    pub state: SudokuState,
    /// The win has been counted in the stats already.
    pub recorded: bool,
    history: Vec<Snapshot>,
}
impl Default for SudokuGame {
    fn default() -> Self {
        SudokuGame::generate(SudokuDifficulty::Easy, 0x5EED)
    }
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        let mut x = self.0.max(1);
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
    fn shuffle<T>(&mut self, items: &mut [T]) {
        for i in (1..items.len()).rev() {
            let j = (self.next() % (i as u64 + 1)) as usize;
            items.swap(i, j);
        }
    }
}

fn peers(cell: usize) -> impl Iterator<Item = usize> {
    let (row, col) = (cell / 9, cell % 9);
    (0..81).filter(move |&i| i != cell && (i / 9 == row || i % 9 == col || (i / 27 == row / 3 && (i % 9) / 3 == col / 3)))
}

fn candidates(grid: &[u8; 81], cell: usize) -> u16 {
    let mut used = 0u16;
    for peer in peers(cell) {
        if grid[peer] != 0 {
            used |= 1 << grid[peer];
        }
    }
    0b11_1111_1110 & !used
}

/// Count solutions of `grid`, stopping at `limit`. This is the proof
/// behind "exactly one solution": the generator only keeps a removal
/// while this still answers 1.
pub fn count_solutions(grid: &[u8], limit: usize) -> usize {
    if grid.len() != 81 || grid.iter().any(|d| *d > 9) {
        return 0;
    }
    let mut board = [0u8; 81];
    board.copy_from_slice(grid);
    // A given that already clashes has no solution at all.
    for cell in 0..81 {
        if board[cell] != 0 && peers(cell).any(|p| board[p] == board[cell]) {
            return 0;
        }
    }
    fn walk(board: &mut [u8; 81], limit: usize, found: &mut usize) {
        if *found >= limit {
            return;
        }
        // Fewest candidates first keeps the count fast.
        let mut best: Option<(usize, u16)> = None;
        for cell in 0..81 {
            if board[cell] == 0 {
                let c = candidates(board, cell);
                if c == 0 {
                    return;
                }
                if best.is_none_or(|(_, bc)| c.count_ones() < bc.count_ones()) {
                    best = Some((cell, c));
                }
            }
        }
        let Some((cell, cands)) = best else {
            *found += 1;
            return;
        };
        for digit in 1..=9u8 {
            if cands & (1 << digit) != 0 {
                board[cell] = digit;
                walk(board, limit, found);
                board[cell] = 0;
                if *found >= limit {
                    return;
                }
            }
        }
    }
    let mut found = 0;
    walk(&mut board, limit.max(1), &mut found);
    found
}

fn full_grid(rng: &mut Rng) -> [u8; 81] {
    fn fill(board: &mut [u8; 81], rng: &mut Rng) -> bool {
        let Some(cell) = (0..81).find(|i| board[*i] == 0) else { return true };
        let mut digits: Vec<u8> = (1..=9).collect();
        rng.shuffle(&mut digits);
        let cands = candidates(board, cell);
        for digit in digits {
            if cands & (1 << digit) != 0 {
                board[cell] = digit;
                if fill(board, rng) {
                    return true;
                }
                board[cell] = 0;
            }
        }
        false
    }
    let mut board = [0u8; 81];
    fill(&mut board, rng);
    board
}

impl SudokuGame {
    /// Generate a puzzle at `difficulty` from `seed`. Every removal
    /// is kept only while the puzzle still has exactly one solution.
    pub fn generate(difficulty: SudokuDifficulty, seed: u64) -> SudokuGame {
        let mut best: Option<SudokuGame> = None;
        // A few tries so the harder levels really land near their
        // clue target; the first that reaches it wins.
        for attempt in 0..6u64 {
            let mut rng = Rng(seed ^ attempt.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (difficulty.index() as u64) << 32);
            let solution = full_grid(&mut rng);
            let mut puzzle = solution;
            let mut order: Vec<usize> = (0..81).collect();
            rng.shuffle(&mut order);
            let mut removed = 0;
            for cell in order {
                if removed >= difficulty.removals() {
                    break;
                }
                let keep = puzzle[cell];
                puzzle[cell] = 0;
                if count_solutions(&puzzle, 2) == 1 {
                    removed += 1;
                } else {
                    puzzle[cell] = keep;
                }
            }
            let game = SudokuGame {
                difficulty,
                puzzle: puzzle.to_vec(),
                solution: solution.to_vec(),
                entries: puzzle.to_vec(),
                notes: vec![0; 81],
                notes_mode: false,
                mistakes: 0,
                hints: 0,
                elapsed_secs: 0,
                state: SudokuState::Playing,
                recorded: false,
                history: Vec::new(),
            };
            if removed >= difficulty.removals() {
                return game;
            }
            if best.as_ref().is_none_or(|b: &SudokuGame| game.clues() < b.clues()) {
                best = Some(game);
            }
        }
        best.unwrap_or_else(|| SudokuGame::generate(SudokuDifficulty::Easy, seed))
    }

    pub fn clues(&self) -> usize {
        self.puzzle.iter().filter(|d| **d != 0).count()
    }
    pub fn given(&self, cell: usize) -> bool {
        self.puzzle.get(cell).is_some_and(|d| *d != 0)
    }
    pub fn wrong(&self, cell: usize) -> bool {
        self.entries.get(cell).is_some_and(|d| *d != 0) && self.entries[cell] != self.solution[cell]
    }
    fn snapshot(&mut self) {
        self.history.push(Snapshot { entries: self.entries.clone(), notes: self.notes.clone() });
        if self.history.len() > 200 {
            self.history.remove(0);
        }
    }
    fn clear_peer_notes(&mut self, cell: usize, digit: u8) {
        for peer in peers(cell) {
            self.notes[peer] &= !(1 << digit);
        }
        self.notes[cell] = 0;
    }
    fn check_win(&mut self) {
        if self.state == SudokuState::Playing && self.entries == self.solution {
            self.state = SudokuState::Won;
        }
    }

    /// Place `digit` (1-9) in `cell`, or toggle it as a note when
    /// notes mode is on. A wrong digit stays on the board in red
    /// and costs one of the three mistakes.
    pub fn place(&mut self, cell: usize, digit: u8) -> Placed {
        if cell >= 81 || !(1..=9).contains(&digit) || self.state != SudokuState::Playing || self.given(cell) {
            return Placed::Rejected;
        }
        if self.notes_mode {
            if self.entries[cell] != 0 {
                return Placed::Rejected;
            }
            self.snapshot();
            self.notes[cell] ^= 1 << digit;
            return if self.notes[cell] & (1 << digit) != 0 { Placed::NoteOn } else { Placed::NoteOff };
        }
        if self.entries[cell] == digit {
            return Placed::Rejected;
        }
        self.snapshot();
        self.entries[cell] = digit;
        if digit == self.solution[cell] {
            self.clear_peer_notes(cell, digit);
            self.check_win();
            Placed::Correct
        } else {
            self.notes[cell] = 0;
            self.mistakes = self.mistakes.saturating_add(1).min(MAX_MISTAKES);
            if self.mistakes >= MAX_MISTAKES {
                self.state = SudokuState::Failed;
            }
            Placed::Wrong
        }
    }

    pub fn erase(&mut self, cell: usize) -> Placed {
        if cell >= 81 || self.state != SudokuState::Playing || self.given(cell) {
            return Placed::Rejected;
        }
        if self.entries[cell] == 0 && self.notes[cell] == 0 {
            return Placed::Rejected;
        }
        self.snapshot();
        self.entries[cell] = 0;
        self.notes[cell] = 0;
        Placed::Erased
    }

    /// Undo the last entry, note, erase or hint. Mistakes already
    /// made stay counted, and a failed game stays failed.
    pub fn undo(&mut self) -> bool {
        if self.state != SudokuState::Playing {
            return false;
        }
        let Some(snap) = self.history.pop() else { return false };
        self.entries = snap.entries;
        self.notes = snap.notes;
        true
    }
    pub fn can_undo(&self) -> bool {
        self.state == SudokuState::Playing && !self.history.is_empty()
    }

    /// Reveal one correct cell: the first empty or wrong one at or
    /// after `from`, wrapping round. Returns the cell revealed.
    pub fn hint(&mut self, from: usize) -> Option<usize> {
        if self.state != SudokuState::Playing {
            return None;
        }
        let cell = (0..81).map(|i| (from + i) % 81).find(|&c| !self.given(c) && self.entries[c] != self.solution[c])?;
        self.snapshot();
        self.entries[cell] = self.solution[cell];
        self.clear_peer_notes(cell, self.solution[cell]);
        self.hints = self.hints.saturating_add(1);
        self.check_win();
        Some(cell)
    }

    /// Start the same puzzle again from its givens.
    pub fn restart(&mut self) {
        self.entries = self.puzzle.clone();
        self.notes = vec![0; 81];
        self.mistakes = 0;
        self.hints = 0;
        self.elapsed_secs = 0;
        self.state = SudokuState::Playing;
        self.recorded = false;
        self.history.clear();
    }

    /// The timer only moves while the game is being played and is
    /// not paused; the shell calls this once a second.
    pub fn tick(&mut self, secs: u64, paused: bool) {
        if !paused && self.state == SudokuState::Playing {
            self.elapsed_secs = self.elapsed_secs.saturating_add(secs).min(86_400);
        }
    }

    /// A saved game that does not check out is dropped, never
    /// trusted: lengths, digits, givens inside the solution, and
    /// the solution itself a legal complete grid.
    pub fn sanitize(&mut self) -> bool {
        let ok_len = self.puzzle.len() == 81 && self.solution.len() == 81 && self.entries.len() == 81 && self.notes.len() == 81;
        if !ok_len || self.puzzle.iter().chain(&self.solution).chain(&self.entries).any(|d| *d > 9) {
            return false;
        }
        if self.solution.contains(&0) || count_solutions(&self.solution, 2) != 1 {
            return false;
        }
        if (0..81).any(|c| self.puzzle[c] != 0 && self.puzzle[c] != self.solution[c]) {
            return false;
        }
        for cell in 0..81 {
            if self.given(cell) {
                self.entries[cell] = self.puzzle[cell];
                self.notes[cell] = 0;
            }
            self.notes[cell] &= 0b11_1111_1110;
            if self.entries[cell] != 0 {
                self.notes[cell] = 0;
            }
        }
        self.mistakes = self.mistakes.min(MAX_MISTAKES);
        self.elapsed_secs = self.elapsed_secs.min(86_400);
        self.history.retain(|s| s.entries.len() == 81 && s.notes.len() == 81);
        self.history.truncate(200);
        if self.entries == self.solution {
            self.state = SudokuState::Won;
        } else if self.mistakes >= MAX_MISTAKES {
            self.state = SudokuState::Failed;
        } else if self.state != SudokuState::Playing {
            self.state = SudokuState::Playing;
            self.recorded = false;
        }
        true
    }
}

/// Sudoku results across sessions, with the best time per difficulty.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SudokuStats {
    pub played: [u32; 4],
    pub won: [u32; 4],
    pub best_secs: [Option<u64>; 4],
}
impl SudokuStats {
    pub fn record_win(&mut self, difficulty: SudokuDifficulty, secs: u64) {
        let i = difficulty.index();
        self.won[i] = self.won[i].saturating_add(1);
        let best = &mut self.best_secs[i];
        if best.is_none_or(|b| secs < b) {
            *best = Some(secs);
        }
    }
    pub fn record_played(&mut self, difficulty: SudokuDifficulty) {
        let i = difficulty.index();
        self.played[i] = self.played[i].saturating_add(1);
    }
    pub fn sanitize(&mut self) {
        for best in self.best_secs.iter_mut() {
            if best.is_some_and(|s| s == 0 || s > 86_400) {
                *best = None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_difficulty_has_exactly_one_solution() {
        for difficulty in SudokuDifficulty::ALL {
            for seed in [1u64, 42, 9_876_543] {
                let game = SudokuGame::generate(difficulty, seed);
                assert_eq!(count_solutions(&game.puzzle, 2), 1, "{difficulty:?} seed {seed} clues {}", game.clues());
                assert_eq!(count_solutions(&game.solution, 2), 1);
                assert!((0..81).all(|c| game.puzzle[c] == 0 || game.puzzle[c] == game.solution[c]));
            }
        }
    }

    #[test]
    fn harder_means_fewer_clues() {
        let clues: Vec<usize> = SudokuDifficulty::ALL.iter().map(|d| SudokuGame::generate(*d, 7).clues()).collect();
        assert!(clues[0] > clues[1] && clues[1] > clues[2] && clues[2] >= clues[3], "{clues:?}");
        assert!(clues[0] <= 45 && clues[3] <= 30, "{clues:?}");
    }

    #[test]
    fn the_solver_counts_and_rejects() {
        assert_eq!(count_solutions(&[0u8; 81], 2), 2, "empty grid has many");
        let mut clash = [0u8; 81];
        clash[0] = 5;
        clash[1] = 5;
        assert_eq!(count_solutions(&clash, 2), 0);
        assert_eq!(count_solutions(&[0u8; 80], 2), 0);
    }

    fn game() -> SudokuGame {
        SudokuGame::generate(SudokuDifficulty::Easy, 123)
    }
    fn empty_cell(g: &SudokuGame) -> usize {
        (0..81).find(|c| !g.given(*c)).unwrap()
    }

    #[test]
    fn correct_wrong_and_given_cells() {
        let mut g = game();
        let cell = empty_cell(&g);
        let right = g.solution[cell];
        let wrong_digit = if right == 9 { 1 } else { right + 1 };
        assert_eq!(g.place(cell, wrong_digit), Placed::Wrong);
        assert_eq!(g.mistakes, 1);
        assert!(g.wrong(cell));
        assert_eq!(g.place(cell, right), Placed::Correct);
        assert!(!g.wrong(cell));
        let given = (0..81).find(|c| g.given(*c)).unwrap();
        assert_eq!(g.place(given, 1), Placed::Rejected);
        assert_eq!(g.erase(given), Placed::Rejected);
    }

    #[test]
    fn three_mistakes_fail_the_game() {
        let mut g = game();
        let empties: Vec<usize> = (0..81).filter(|c| !g.given(*c)).take(3).collect();
        for cell in empties {
            let wrong_digit = if g.solution[cell] == 9 { 1 } else { g.solution[cell] + 1 };
            assert_eq!(g.place(cell, wrong_digit), Placed::Wrong);
        }
        assert_eq!(g.state, SudokuState::Failed);
        assert_eq!(g.place(empty_cell(&g), 1), Placed::Rejected);
        assert!(!g.undo(), "failed stays failed");
        g.restart();
        assert_eq!((g.state, g.mistakes, g.elapsed_secs), (SudokuState::Playing, 0, 0));
        assert_eq!(g.entries, g.puzzle);
    }

    #[test]
    fn notes_toggle_and_clear_from_peers() {
        let mut g = game();
        let cell = empty_cell(&g);
        let digit = g.solution[cell];
        g.notes_mode = true;
        assert_eq!(g.place(cell, digit), Placed::NoteOn);
        assert_eq!(g.place(cell, digit), Placed::NoteOff);
        assert_eq!(g.place(cell, digit), Placed::NoteOn);
        // Note the same digit on a peer, then play it for real.
        let peer = peers(cell).find(|p| !g.given(*p) && g.entries[*p] == 0).unwrap();
        assert_eq!(g.place(peer, digit), Placed::NoteOn);
        g.notes_mode = false;
        assert_eq!(g.place(cell, digit), Placed::Correct);
        assert_eq!(g.notes[cell], 0);
        assert_eq!(g.notes[peer] & (1 << digit), 0, "peer note cleared");
    }

    #[test]
    fn undo_walks_back_but_keeps_mistakes() {
        let mut g = game();
        let cell = empty_cell(&g);
        let wrong_digit = if g.solution[cell] == 9 { 1 } else { g.solution[cell] + 1 };
        g.place(cell, wrong_digit);
        assert!(g.can_undo());
        assert!(g.undo());
        assert_eq!(g.entries[cell], 0);
        assert_eq!(g.mistakes, 1, "the mistake still counts");
        assert!(!g.undo());
        g.place(cell, g.solution[cell]);
        g.erase(cell);
        assert!(g.undo());
        assert_eq!(g.entries[cell], g.solution[cell]);
    }

    #[test]
    fn hints_reveal_and_can_finish() {
        let mut g = game();
        let first = g.hint(0).unwrap();
        assert_eq!(g.entries[first], g.solution[first]);
        assert_eq!(g.hints, 1);
        while g.state == SudokuState::Playing {
            assert!(g.hint(0).is_some());
        }
        assert_eq!(g.state, SudokuState::Won);
        assert_eq!(g.hint(0), None);
    }

    #[test]
    fn filling_the_board_wins() {
        let mut g = game();
        for cell in 0..81 {
            if !g.given(cell) {
                assert_eq!(g.place(cell, g.solution[cell]), Placed::Correct);
            }
        }
        assert_eq!(g.state, SudokuState::Won);
    }

    #[test]
    fn the_timer_is_pause_aware() {
        let mut g = game();
        g.tick(5, false);
        g.tick(5, true);
        assert_eq!(g.elapsed_secs, 5);
        g.state = SudokuState::Won;
        g.tick(5, false);
        assert_eq!(g.elapsed_secs, 5);
    }

    #[test]
    fn stats_keep_the_best_time_per_difficulty() {
        let mut stats = SudokuStats::default();
        stats.record_played(SudokuDifficulty::Hard);
        stats.record_win(SudokuDifficulty::Hard, 600);
        stats.record_win(SudokuDifficulty::Hard, 450);
        stats.record_win(SudokuDifficulty::Hard, 900);
        assert_eq!(stats.best_secs[SudokuDifficulty::Hard.index()], Some(450));
        assert_eq!(stats.won[SudokuDifficulty::Hard.index()], 3);
        assert_eq!(stats.best_secs[0], None);
    }

    #[test]
    fn a_tampered_game_is_dropped_not_trusted() {
        let mut g = game();
        assert!(g.sanitize());
        let mut bad = g.clone();
        bad.solution[0] = if bad.solution[0] == 9 { 1 } else { bad.solution[0] + 1 };
        assert!(!bad.sanitize());
        let mut short = g.clone();
        short.entries.truncate(40);
        assert!(!short.sanitize());
        // Entries on givens are pulled back to the given.
        let given = (0..81).find(|c| g.given(*c)).unwrap();
        g.entries[given] = if g.puzzle[given] == 9 { 1 } else { g.puzzle[given] + 1 };
        assert!(g.sanitize());
        assert_eq!(g.entries[given], g.puzzle[given]);
    }
}
