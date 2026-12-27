//! Game rules and saved progress for Ledge. No Windows code, no
//! drawing: the shell paints what this crate decides, and every rule
//! here is unit tested. Games are added one at a time; the shared
//! system (lives, progress, a save that can never crash the app)
//! lives here so each new game only brings its own rules.
use serde::{Deserialize, Serialize};

pub mod bubble;
pub mod layout;
pub mod runner;
pub mod sudoku;
pub use bubble::{BubbleGame, BubbleState, FailReason, Flying, ShotEvents};
pub use runner::{darkness_at, Obstacle, ObstacleKind, RunnerGame, RunnerState, RunnerStats};
use std::collections::BTreeMap;
pub use sudoku::{count_solutions, Placed, SudokuDifficulty, SudokuGame, SudokuState, SudokuStats};

/// Lives a player starts with, and the most they can hold.
pub const MAX_LIVES: u32 = 5;
/// One life comes back every twenty minutes.
pub const REFILL_SECS: i64 = 20 * 60;

/// The shared lives pool. Losing a level in a level game costs one;
/// there are no payments and no ads, and unlimited is a plain option.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Lives {
    pub count: u32,
    /// When the next refill is due, in unix seconds; 0 when full.
    pub next_at: i64,
    pub unlimited: bool,
}
impl Default for Lives {
    fn default() -> Self {
        Lives { count: MAX_LIVES, next_at: 0, unlimited: false }
    }
}
impl Lives {
    /// Bring the count up to date for `now`. Returns true if it changed.
    /// A clock that went backwards never takes lives away.
    pub fn refill(&mut self, now: i64) -> bool {
        if self.unlimited || self.count >= MAX_LIVES {
            let changed = self.next_at != 0;
            self.next_at = 0;
            return changed;
        }
        if self.next_at == 0 {
            self.next_at = now + REFILL_SECS;
            return true;
        }
        let mut changed = false;
        while self.count < MAX_LIVES && now >= self.next_at {
            self.count += 1;
            changed = true;
            if self.count >= MAX_LIVES {
                self.next_at = 0;
            } else {
                self.next_at += REFILL_SECS;
            }
        }
        changed
    }
    /// Spend one life on a failed level. False when there are none to
    /// spend (the level simply cannot start), true otherwise. With
    /// unlimited on, nothing is ever spent.
    pub fn lose(&mut self, now: i64) -> bool {
        self.refill(now);
        if self.unlimited {
            return true;
        }
        if self.count == 0 {
            return false;
        }
        if self.count == MAX_LIVES {
            self.next_at = now + REFILL_SECS;
        }
        self.count -= 1;
        true
    }
    /// Can a level start now?
    pub fn can_play(&mut self, now: i64) -> bool {
        self.refill(now);
        self.unlimited || self.count > 0
    }
    /// Seconds until the next life, when one is on its way.
    pub fn next_in(&self, now: i64) -> Option<i64> {
        (!self.unlimited && self.count < MAX_LIVES && self.next_at > now).then(|| self.next_at - now)
    }
    fn sanitize(&mut self) {
        self.count = self.count.min(MAX_LIVES);
        if self.count >= MAX_LIVES {
            self.next_at = 0;
        }
        if self.next_at < 0 {
            self.next_at = 0;
        }
    }
}

/// Progress in one game: the furthest level reached, stars per level
/// and the best score. Level games fill this in; the hub reads it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Progress {
    pub level: u32,
    pub stars: BTreeMap<u32, u8>,
    pub best_score: u64,
}
impl Progress {
    pub fn total_stars(&self) -> u32 {
        self.stars.values().map(|s| (*s).min(3) as u32).sum()
    }
    /// Record finishing `level` with `stars` and `score`; keeps the best.
    pub fn record(&mut self, level: u32, stars: u8, score: u64) {
        let entry = self.stars.entry(level).or_insert(0);
        *entry = (*entry).max(stars.min(3));
        self.level = self.level.max(level.saturating_add(1));
        self.best_score = self.best_score.max(score);
    }
    fn sanitize(&mut self) {
        self.level = self.level.min(10_000);
        self.stars.retain(|level, stars| *level <= 10_000 && *stars > 0);
        for stars in self.stars.values_mut() {
            *stars = (*stars).min(3);
        }
    }
}

/// Tic Tac Toe results, kept across sessions.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TttStats {
    pub wins: u32,
    pub losses: u32,
    pub draws: u32,
    pub streak: i32,
    pub best_streak: u32,
}
impl TttStats {
    pub fn record(&mut self, outcome: Outcome) {
        match outcome {
            Outcome::Won => {
                self.wins = self.wins.saturating_add(1);
                self.streak = if self.streak > 0 { self.streak + 1 } else { 1 };
                self.best_streak = self.best_streak.max(self.streak as u32);
            }
            Outcome::Lost => {
                self.losses = self.losses.saturating_add(1);
                self.streak = if self.streak < 0 { self.streak - 1 } else { -1 };
            }
            Outcome::Draw => {
                self.draws = self.draws.saturating_add(1);
                self.streak = 0;
            }
        }
    }
    fn sanitize(&mut self) {
        self.streak = self.streak.clamp(-100_000, 100_000);
    }
}

/// A finished round, from the first player's side.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Won,
    Lost,
    Draw,
}

/// Everything the games remember, in one small file. Reading it can
/// never fail the app: anything unreadable becomes a fresh save, and
/// anything out of range is pulled back into range.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Save {
    pub version: u32,
    pub lives: Lives,
    pub sound_on: bool,
    /// Lite quality: fewer particles, simpler shading.
    #[serde(default)]
    pub lite: bool,
    pub ttt: TttStats,
    /// Per game, by its id ("sudoku", "bubble", "match3", ...).
    pub progress: BTreeMap<String, Progress>,
    /// The Tic Tac Toe round in progress, so closing keeps it.
    pub ttt_round: Option<Round>,
    pub sudoku_stats: SudokuStats,
    /// The Sudoku game in progress, so closing keeps it.
    pub sudoku_game: Option<SudokuGame>,
    /// Runner best score and runs.
    #[serde(default)]
    pub runner_stats: RunnerStats,
    /// The Bubble Shooter level in progress, so closing keeps it.
    #[serde(default)]
    pub bubble_game: Option<BubbleGame>,
}
impl Default for Save {
    fn default() -> Self {
        Save {
            version: 1,
            lives: Lives::default(),
            sound_on: false,
            lite: false,
            ttt: TttStats::default(),
            progress: BTreeMap::new(),
            ttt_round: None,
            sudoku_stats: SudokuStats::default(),
            sudoku_game: None,
            runner_stats: RunnerStats::default(),
            bubble_game: None,
        }
    }
}
impl Save {
    /// Parse a save file's bytes. Corrupt, truncated, from the future
    /// or simply not JSON: all become a fresh save rather than an
    /// error, so a bad file can never crash or block the app.
    pub fn parse(bytes: &[u8]) -> Save {
        let mut save: Save = serde_json::from_slice(bytes).unwrap_or_default();
        save.sanitize();
        save
    }
    pub fn to_bytes(&self) -> Vec<u8> {
        serde_json::to_vec_pretty(self).unwrap_or_else(|_| b"{}".to_vec())
    }
    fn sanitize(&mut self) {
        self.version = 1;
        self.lives.sanitize();
        self.ttt.sanitize();
        self.progress.retain(|id, _| !id.is_empty() && id.len() <= 32);
        for progress in self.progress.values_mut() {
            progress.sanitize();
        }
        if let Some(round) = &mut self.ttt_round {
            round.sanitize();
        }
        self.sudoku_stats.sanitize();
        self.runner_stats.sanitize();
        if let Some(game) = &mut self.sudoku_game {
            if !game.sanitize() {
                self.sudoku_game = None;
            }
        }
        if let Some(game) = &mut self.bubble_game {
            if !game.sanitize() {
                self.bubble_game = None;
            }
        }
    }
    pub fn progress_mut(&mut self, game: &str) -> &mut Progress {
        self.progress.entry(game.to_string()).or_default()
    }
}

/// A mark on the board.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Mark {
    X,
    O,
}
impl Mark {
    pub fn other(self) -> Mark {
        match self {
            Mark::X => Mark::O,
            Mark::O => Mark::X,
        }
    }
}

/// How hard the computer plays.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Difficulty {
    Easy,
    #[default]
    Medium,
    Unbeatable,
}

/// Who is playing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Mode {
    #[default]
    Computer,
    TwoPlayers,
}

pub const LINES: [[usize; 3]; 8] = [[0, 1, 2], [3, 4, 5], [6, 7, 8], [0, 3, 6], [1, 4, 7], [2, 5, 8], [0, 4, 8], [2, 4, 6]];

/// One Tic Tac Toe round. X always starts; in computer mode the
/// player is X and the computer is O.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Round {
    pub board: [Option<Mark>; 9],
    pub mode: Mode,
    pub difficulty: Difficulty,
    /// Moves played, in order, so the last one can pop.
    pub moves: [Option<u8>; 9],
    pub played: u8,
}
impl Default for Round {
    fn default() -> Self {
        Round { board: [None; 9], mode: Mode::Computer, difficulty: Difficulty::Medium, moves: [None; 9], played: 0 }
    }
}
impl Round {
    pub fn new(mode: Mode, difficulty: Difficulty) -> Round {
        Round { mode, difficulty, ..Round::default() }
    }
    pub fn turn(&self) -> Mark {
        if self.played % 2 == 0 {
            Mark::X
        } else {
            Mark::O
        }
    }
    pub fn winner(&self) -> Option<(Mark, [usize; 3])> {
        winner_of(&self.board)
    }
    pub fn over(&self) -> bool {
        self.winner().is_some() || self.played >= 9
    }
    pub fn outcome(&self) -> Option<Outcome> {
        match self.winner() {
            Some((Mark::X, _)) => Some(Outcome::Won),
            Some((Mark::O, _)) => Some(Outcome::Lost),
            None if self.played >= 9 => Some(Outcome::Draw),
            None => None,
        }
    }
    /// Play a cell. False when the cell is taken, the round is over,
    /// or it is the computer's turn in computer mode.
    pub fn play(&mut self, cell: usize) -> bool {
        if cell >= 9 || self.over() || self.board[cell].is_some() {
            return false;
        }
        if self.mode == Mode::Computer && self.turn() == Mark::O {
            return false;
        }
        self.place(cell);
        true
    }
    fn place(&mut self, cell: usize) {
        self.board[cell] = Some(self.turn());
        if (self.played as usize) < 9 {
            self.moves[self.played as usize] = Some(cell as u8);
        }
        self.played = self.played.saturating_add(1).min(9);
    }
    /// The computer's move, when it is its turn. `seed` makes the
    /// easy and medium choices vary; unbeatable ignores it.
    pub fn computer_move(&mut self, seed: u64) -> Option<usize> {
        if self.mode != Mode::Computer || self.over() || self.turn() != Mark::O {
            return None;
        }
        let cell = ai_move(&self.board, Mark::O, self.difficulty, seed)?;
        self.place(cell);
        Some(cell)
    }
    pub fn last_move(&self) -> Option<usize> {
        (self.played > 0).then(|| self.moves[(self.played - 1) as usize].map(|c| c as usize)).flatten()
    }
    fn sanitize(&mut self) {
        // Rebuild from the move list: a save whose board and moves
        // disagree, or that repeats a cell, becomes the longest
        // honest prefix of itself.
        let mut board = [None; 9];
        let mut played = 0u8;
        for (i, cell) in self.moves.iter().enumerate() {
            let Some(cell) = cell.map(|c| c as usize).filter(|c| *c < 9) else { break };
            if board[cell].is_some() || winner_of(&board).is_some() {
                break;
            }
            board[cell] = Some(if i % 2 == 0 { Mark::X } else { Mark::O });
            played += 1;
        }
        self.board = board;
        self.played = played;
        for slot in self.moves.iter_mut().skip(played as usize) {
            *slot = None;
        }
    }
}

pub fn winner_of(board: &[Option<Mark>; 9]) -> Option<(Mark, [usize; 3])> {
    LINES.iter().find_map(|line| {
        let mark = board[line[0]]?;
        (board[line[1]] == Some(mark) && board[line[2]] == Some(mark)).then_some((mark, *line))
    })
}

fn empty_cells(board: &[Option<Mark>; 9]) -> Vec<usize> {
    (0..9).filter(|i| board[*i].is_none()).collect()
}

/// A tiny deterministic shuffle source, so easy and medium vary
/// without a random-number dependency.
fn pick(cells: &[usize], seed: u64) -> Option<usize> {
    if cells.is_empty() {
        return None;
    }
    let mut x = seed ^ 0x9E37_79B9_7F4A_7C15;
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    Some(cells[(x % cells.len() as u64) as usize])
}

fn winning_cell(board: &[Option<Mark>; 9], mark: Mark) -> Option<usize> {
    empty_cells(board).into_iter().find(|cell| {
        let mut trial = *board;
        trial[*cell] = Some(mark);
        winner_of(&trial).is_some_and(|(m, _)| m == mark)
    })
}

/// The computer's choice for `mark` at this difficulty.
pub fn ai_move(board: &[Option<Mark>; 9], mark: Mark, difficulty: Difficulty, seed: u64) -> Option<usize> {
    let cells = empty_cells(board);
    match difficulty {
        // Easy mostly wanders, but takes an obvious win now and then.
        Difficulty::Easy => {
            if seed % 4 == 0 {
                if let Some(cell) = winning_cell(board, mark) {
                    return Some(cell);
                }
            }
            pick(&cells, seed)
        }
        // Medium takes wins and blocks losses, then prefers the
        // middle and corners, with some variety.
        Difficulty::Medium => {
            if let Some(cell) = winning_cell(board, mark) {
                return Some(cell);
            }
            if let Some(cell) = winning_cell(board, mark.other()) {
                return Some(cell);
            }
            if seed % 5 == 0 {
                return pick(&cells, seed);
            }
            let preferred: Vec<usize> = [4, 0, 2, 6, 8, 1, 3, 5, 7].into_iter().filter(|c| cells.contains(c)).collect();
            pick(&preferred[..preferred.len().min(3)], seed)
        }
        Difficulty::Unbeatable => best_move(board, mark),
    }
}

/// Minimax with depth: wins sooner and loses later, so the play
/// looks deliberate. Never loses.
fn best_move(board: &[Option<Mark>; 9], mark: Mark) -> Option<usize> {
    fn score(board: &[Option<Mark>; 9], me: Mark, turn: Mark, depth: i32) -> i32 {
        match winner_of(board) {
            Some((m, _)) if m == me => 10 - depth,
            Some(_) => depth - 10,
            None => {
                let cells = empty_cells(board);
                if cells.is_empty() {
                    return 0;
                }
                let scores = cells.into_iter().map(|cell| {
                    let mut trial = *board;
                    trial[cell] = Some(turn);
                    score(&trial, me, turn.other(), depth + 1)
                });
                if turn == me {
                    scores.max().unwrap_or(0)
                } else {
                    scores.min().unwrap_or(0)
                }
            }
        }
    }
    empty_cells(board).into_iter().max_by_key(|cell| {
        let mut trial = *board;
        trial[*cell] = Some(mark);
        score(&trial, mark, mark.other(), 0)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lives_refill_one_every_twenty_minutes() {
        let mut lives = Lives::default();
        assert!(lives.lose(1_000));
        assert_eq!(lives.count, 4);
        assert_eq!(lives.next_in(1_000), Some(REFILL_SECS));
        assert!(!lives.refill(1_000 + REFILL_SECS - 1));
        assert_eq!(lives.count, 4);
        assert!(lives.refill(1_000 + REFILL_SECS));
        assert_eq!(lives.count, 5);
        assert_eq!(lives.next_in(2_000), None);
    }

    #[test]
    fn lives_catch_up_after_a_long_absence_and_stop_at_full() {
        let mut lives = Lives { count: 0, next_at: 100, unlimited: false };
        assert!(!lives.can_play(99));
        assert!(lives.refill(100 + REFILL_SECS * 10));
        assert_eq!(lives.count, MAX_LIVES);
        assert_eq!(lives.next_at, 0);
    }

    #[test]
    fn unlimited_lives_are_never_spent() {
        let mut lives = Lives { count: 0, next_at: 0, unlimited: true };
        assert!(lives.can_play(0));
        assert!(lives.lose(0));
        assert_eq!(lives.count, 0);
        assert_eq!(lives.next_in(0), None);
    }

    #[test]
    fn a_backwards_clock_takes_nothing_away() {
        let mut lives = Lives { count: 2, next_at: 10_000, unlimited: false };
        assert!(!lives.refill(5));
        assert_eq!(lives.count, 2);
    }

    #[test]
    fn progress_keeps_the_best_stars_and_score() {
        let mut p = Progress::default();
        p.record(1, 2, 100);
        p.record(1, 3, 50);
        p.record(2, 1, 200);
        assert_eq!(p.level, 3);
        assert_eq!(p.total_stars(), 4);
        assert_eq!(p.best_score, 200);
        p.record(3, 9, 0);
        assert_eq!(p.stars[&3], 3);
    }

    #[test]
    fn a_corrupt_save_is_a_fresh_save_not_a_crash() {
        for bytes in [&b""[..], b"not json", b"{", b"[1,2", b"\xff\xfe{}", b"{\"lives\":{\"count\":999}}"] {
            let save = Save::parse(bytes);
            assert!(save.lives.count <= MAX_LIVES);
            assert_eq!(save.version, 1);
        }
        let save = Save::parse(br#"{"sound_on":true,"ttt":{"wins":3}}"#);
        assert!(save.sound_on);
        assert_eq!(save.ttt.wins, 3);
    }

    #[test]
    fn a_save_round_trips() {
        let mut save = Save::default();
        save.lives.lose(500);
        save.ttt.record(Outcome::Won);
        save.progress_mut("bubble").record(4, 3, 900);
        let mut round = Round::new(Mode::Computer, Difficulty::Unbeatable);
        round.play(4);
        save.ttt_round = Some(round);
        let mut sudoku = SudokuGame::generate(SudokuDifficulty::Medium, 99);
        sudoku.tick(30, false);
        save.sudoku_game = Some(sudoku);
        save.sudoku_stats.record_win(SudokuDifficulty::Medium, 300);
        save.runner_stats.record(321);
        save.bubble_game = Some(BubbleGame::new(5, 42));
        assert_eq!(Save::parse(&save.to_bytes()), save);
    }

    #[test]
    fn a_tampered_round_becomes_its_honest_prefix() {
        let save =
            Save::parse(br#"{"ttt_round":{"board":[null,null,null,null,null,null,null,null,null],"mode":"Computer","difficulty":"Easy","moves":[4,4,0,99,null,null,null,null,null],"played":9}}"#);
        let round = save.ttt_round.unwrap();
        assert_eq!(round.played, 1);
        assert_eq!(round.board[4], Some(Mark::X));
        assert_eq!(round.turn(), Mark::O);
    }

    #[test]
    fn x_starts_and_turns_alternate() {
        let mut round = Round::new(Mode::TwoPlayers, Difficulty::Easy);
        assert_eq!(round.turn(), Mark::X);
        assert!(round.play(0));
        assert_eq!(round.turn(), Mark::O);
        assert!(!round.play(0), "taken cell");
        assert!(!round.play(9), "off the board");
        assert!(round.play(1));
        assert_eq!(round.last_move(), Some(1));
    }

    #[test]
    fn a_win_ends_the_round_with_its_line() {
        let mut round = Round::new(Mode::TwoPlayers, Difficulty::Easy);
        for cell in [0, 3, 1, 4, 2] {
            assert!(round.play(cell));
        }
        assert_eq!(round.winner(), Some((Mark::X, [0, 1, 2])));
        assert_eq!(round.outcome(), Some(Outcome::Won));
        assert!(!round.play(8));
    }

    #[test]
    fn a_full_board_without_a_line_is_a_draw() {
        let mut round = Round::new(Mode::TwoPlayers, Difficulty::Easy);
        for cell in [0, 1, 2, 4, 3, 5, 7, 6, 8] {
            assert!(round.play(cell), "cell {cell}");
        }
        assert_eq!(round.outcome(), Some(Outcome::Draw));
    }

    #[test]
    fn the_computer_only_moves_on_its_turn() {
        let mut round = Round::new(Mode::Computer, Difficulty::Medium);
        assert_eq!(round.computer_move(1), None);
        assert!(round.play(4));
        assert!(!round.play(0), "not the player's turn");
        assert!(round.computer_move(1).is_some());
        assert_eq!(round.turn(), Mark::X);
        let mut two = Round::new(Mode::TwoPlayers, Difficulty::Medium);
        two.play(4);
        assert_eq!(two.computer_move(1), None);
    }

    #[test]
    fn medium_takes_the_win_and_blocks_the_loss() {
        let mut board = [None; 9];
        board[0] = Some(Mark::O);
        board[1] = Some(Mark::O);
        board[3] = Some(Mark::X);
        board[4] = Some(Mark::X);
        assert_eq!(ai_move(&board, Mark::O, Difficulty::Medium, 7), Some(2), "takes its win");
        board[1] = None;
        assert_eq!(ai_move(&board, Mark::O, Difficulty::Medium, 7), Some(5), "blocks the player's win");
    }

    #[test]
    fn unbeatable_never_loses() {
        // Every possible player line against the computer, both as
        // the second player (the game's own shape) and the first.
        fn walk(board: [Option<Mark>; 9], computer: Mark, turn: Mark) {
            if let Some((mark, _)) = winner_of(&board) {
                assert_eq!(mark, computer, "computer lost on {board:?}");
                return;
            }
            let cells = empty_cells(&board);
            if cells.is_empty() {
                return;
            }
            if turn == computer {
                let cell = ai_move(&board, computer, Difficulty::Unbeatable, 0).unwrap();
                let mut next = board;
                next[cell] = Some(computer);
                walk(next, computer, turn.other());
            } else {
                for cell in cells {
                    let mut next = board;
                    next[cell] = Some(turn);
                    walk(next, computer, turn.other());
                }
            }
        }
        walk([None; 9], Mark::O, Mark::X);
        walk([None; 9], Mark::X, Mark::X);
    }

    #[test]
    fn unbeatable_takes_the_fastest_win() {
        let mut board = [None; 9];
        board[0] = Some(Mark::O);
        board[1] = Some(Mark::O);
        board[4] = Some(Mark::X);
        assert_eq!(ai_move(&board, Mark::O, Difficulty::Unbeatable, 0), Some(2));
    }

    #[test]
    fn easy_varies_with_the_seed_and_stays_legal() {
        let board = [None; 9];
        let choices: std::collections::HashSet<usize> = (0..40).filter_map(|seed| ai_move(&board, Mark::O, Difficulty::Easy, seed)).collect();
        assert!(choices.len() > 3, "easy should wander: {choices:?}");
        assert!(choices.iter().all(|c| *c < 9));
    }

    #[test]
    fn stats_track_streaks() {
        let mut stats = TttStats::default();
        stats.record(Outcome::Won);
        stats.record(Outcome::Won);
        stats.record(Outcome::Lost);
        stats.record(Outcome::Draw);
        assert_eq!((stats.wins, stats.losses, stats.draws, stats.streak, stats.best_streak), (2, 1, 1, 0, 2));
    }
}
