//! The game hub's behaviour: loading and saving progress safely,
//! the computer's move, pause, and the little generated tones.
//! Rules live in `ledge-games`; this only ties them to the shell.
use crate::app::{App, Tick};
use crate::state::*;
use crate::views::topic;
use ledge_games::{Mode, Outcome, Placed, Round, Save, SudokuDifficulty, SudokuGame, SudokuState};
use ledge_platform::util;
use std::path::PathBuf;
use std::time::Instant;

fn save_path() -> PathBuf {
    util::data_dir().join("games.json")
}

impl App {
    /// Read the save once, when the hub first opens. A corrupt file
    /// is quarantined beside the save and a fresh one starts: it can
    /// never crash or block the app.
    pub fn games_load(&mut self) {
        if self.st.games.loaded {
            self.st.games.save.lives.refill(util::now());
            return;
        }
        self.st.games.loaded = true;
        let path = save_path();
        if let Ok(bytes) = std::fs::read(&path) {
            let parsed: Result<Save, _> = serde_json::from_slice(&bytes);
            match parsed {
                Ok(_) => self.st.games.save = Save::parse(&bytes),
                Err(_) => {
                    let quarantine = util::data_dir().join(format!("games.corrupt-{}.json", util::now()));
                    let _ = std::fs::rename(&path, quarantine);
                    self.st.games.save = Save::default();
                }
            }
        }
        self.st.games.save.lives.refill(util::now());
        if let Some(round) = self.st.games.save.ttt_round {
            self.st.games.round = round;
        }
        if self.st.games.sudoku.is_none() {
            self.st.games.sudoku = self.st.games.save.sudoku_game.clone();
        }
    }

    /// Write the save atomically, keeping the previous good copy as
    /// a backup. The round in progress rides along, so closing the
    /// hub keeps it.
    pub fn games_save(&mut self) {
        if !self.st.games.loaded {
            return;
        }
        self.st.games.save.ttt_round = Some(self.st.games.round);
        if self.st.games.sudoku.is_some() {
            self.st.games.save.sudoku_game = self.st.games.sudoku.clone();
        }
        let path = save_path();
        if path.exists() {
            let _ = std::fs::copy(&path, util::data_dir().join("games.bak.json"));
        }
        let _ = ledge_core::store::write_atomic(&path, &self.st.games.save.to_bytes());
    }

    fn games_tone(&self, freq: u32, ms: u32) {
        if !self.st.games.save.sound_on {
            return;
        }
        // Our own generated tone, on its own thread so it never
        // blocks the interface. No sound files are used.
        std::thread::spawn(move || unsafe {
            let _ = windows::Win32::System::Diagnostics::Debug::Beep(freq, ms);
        });
    }

    fn games_round_over(&mut self) {
        let Some(outcome) = self.st.games.round.outcome() else { return };
        match outcome {
            Outcome::Won => self.st.games.score.0 += 1,
            Outcome::Draw => self.st.games.score.1 += 1,
            Outcome::Lost => self.st.games.score.2 += 1,
        }
        // All-time stats count computer games from the player's side;
        // two-player rounds only count in the session score.
        if self.st.games.round.mode == Mode::Computer {
            self.st.games.save.ttt.record(outcome);
        }
        self.games_tone(
            match outcome {
                Outcome::Won => 880,
                Outcome::Draw => 520,
                Outcome::Lost => 300,
            },
            140,
        );
        self.games_save();
    }

    fn games_new_round(&mut self) {
        let (mode, difficulty) = (self.st.games.round.mode, self.st.games.round.difficulty);
        self.st.games.round = Round::new(mode, difficulty);
        self.st.games.paused = false;
        self.st.games.thinking = false;
        self.st.games.landed = None;
        self.games_save();
    }

    fn sudoku_new(&mut self, difficulty: SudokuDifficulty) {
        self.st.games.sudoku_seed = self.st.games.sudoku_seed.wrapping_add(1);
        let seed = (util::now() as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ self.st.games.sudoku_seed.wrapping_mul(0xBF58_476D_1CE4_E5B9);
        self.st.games.sudoku = Some(SudokuGame::generate(difficulty, seed));
        self.st.games.save.sudoku_stats.record_played(difficulty);
        self.st.games.sudoku_selected = 40;
        self.st.games.sudoku_flash = None;
        self.st.games.paused = false;
        self.st.games.sudoku_clock = Some(Instant::now());
        self.after(Tick::Game, 250);
        self.games_save();
    }

    fn sudoku_after_move(&mut self, placed: Placed, cell: usize) {
        match placed {
            Placed::Correct => self.games_tone(700, 50),
            Placed::Wrong => {
                self.st.games.sudoku_flash = Some((cell, Instant::now(), true));
                self.games_tone(220, 110);
                self.after(Tick::Game, 50);
            }
            Placed::NoteOn | Placed::NoteOff | Placed::Erased => self.games_tone(520, 35),
            Placed::Rejected => return,
        }
        let mut won = None;
        let mut failed = false;
        if let Some(game) = &mut self.st.games.sudoku {
            if game.state == SudokuState::Won && !game.recorded {
                game.recorded = true;
                won = Some((game.difficulty, game.elapsed_secs));
            }
            failed = game.state == SudokuState::Failed;
        }
        if let Some((difficulty, secs)) = won {
            self.st.games.save.sudoku_stats.record_win(difficulty, secs);
            self.games_tone(880, 160);
        }
        if failed {
            self.games_tone(180, 180);
        }
        self.games_save();
    }

    pub fn game_act(&mut self, act: GameAct) {
        self.games_load();
        match act {
            GameAct::TicTacToe => {
                self.st.games.screen = GameScreen::TicTacToe;
                self.st.games.paused = false;
            }
            GameAct::Sudoku => {
                self.st.games.screen = GameScreen::Sudoku;
                self.st.games.paused = false;
                if self.st.games.sudoku.is_none() {
                    self.sudoku_new(SudokuDifficulty::Easy);
                } else {
                    self.st.games.sudoku_clock = Some(Instant::now());
                    self.after(Tick::Game, 250);
                }
            }
            GameAct::SudokuCell(cell) => {
                if cell < 81 {
                    self.st.games.sudoku_selected = cell;
                }
            }
            GameAct::SudokuDigit(digit) => {
                if !self.st.games.paused {
                    let cell = self.st.games.sudoku_selected;
                    if let Some(game) = &mut self.st.games.sudoku {
                        let placed = game.place(cell, digit);
                        self.sudoku_after_move(placed, cell);
                    }
                }
            }
            GameAct::SudokuNotes => {
                if let Some(game) = &mut self.st.games.sudoku {
                    game.notes_mode = !game.notes_mode;
                    self.games_save();
                }
            }
            GameAct::SudokuErase => {
                if !self.st.games.paused {
                    let cell = self.st.games.sudoku_selected;
                    if let Some(game) = &mut self.st.games.sudoku {
                        let placed = game.erase(cell);
                        self.sudoku_after_move(placed, cell);
                    }
                }
            }
            GameAct::SudokuUndo => {
                if !self.st.games.paused {
                    if let Some(game) = &mut self.st.games.sudoku {
                        if game.undo() {
                            self.games_tone(480, 40);
                            self.games_save();
                        }
                    }
                }
            }
            GameAct::SudokuHint => {
                if !self.st.games.paused {
                    let from = self.st.games.sudoku_selected;
                    let hinted = self.st.games.sudoku.as_mut().and_then(|game| game.hint(from));
                    if let Some(cell) = hinted {
                        self.st.games.sudoku_selected = cell;
                        self.st.games.sudoku_flash = Some((cell, Instant::now(), false));
                        self.after(Tick::Game, 50);
                        self.sudoku_after_move(Placed::Correct, cell);
                    }
                }
            }
            GameAct::SudokuNew(difficulty) => self.sudoku_new(difficulty),
            GameAct::Hub => {
                self.st.games.screen = GameScreen::Hub;
                self.st.games.paused = false;
                self.games_save();
            }
            GameAct::Help => self.st.games.screen = GameScreen::Help,
            GameAct::Cell(cell) => {
                if self.st.games.paused || self.st.games.thinking {
                    return;
                }
                if self.st.games.round.play(cell) {
                    self.st.games.landed = Some(Instant::now());
                    self.games_tone(660, 60);
                    if self.st.games.round.over() {
                        self.games_round_over();
                    } else if self.st.games.round.mode == Mode::Computer {
                        self.st.games.thinking = true;
                        self.after(Tick::Game, 420);
                    }
                    self.after(Tick::Game, 50);
                    self.games_save();
                }
            }
            GameAct::NewRound => self.games_new_round(),
            GameAct::Restart => {
                if self.st.games.screen == GameScreen::Sudoku {
                    if let Some(game) = &mut self.st.games.sudoku {
                        game.restart();
                    }
                    self.st.games.paused = false;
                    self.st.games.sudoku_flash = None;
                    self.st.games.sudoku_clock = Some(Instant::now());
                    self.after(Tick::Game, 250);
                    self.games_save();
                } else {
                    self.games_new_round();
                    self.st.games.score = (0, 0, 0);
                }
            }
            GameAct::Pause => {
                if matches!(self.st.games.screen, GameScreen::TicTacToe | GameScreen::Sudoku) {
                    self.st.games.paused = true;
                    self.st.games.sudoku_clock = None;
                    self.games_save();
                }
            }
            GameAct::Resume => {
                self.st.games.paused = false;
                self.st.games.sudoku_clock = Some(Instant::now());
                self.after(Tick::Game, 250);
            }
            GameAct::Sound => {
                self.st.games.save.sound_on = !self.st.games.save.sound_on;
                self.games_save();
                self.games_tone(740, 70);
            }
            GameAct::Lite => {
                self.st.games.save.lite = !self.st.games.save.lite;
                self.games_save();
            }
            GameAct::Unlimited => {
                self.st.games.save.lives.unlimited = !self.st.games.save.lives.unlimited;
                self.games_save();
            }
            GameAct::Mode(mode) => {
                self.st.games.round.mode = mode;
                self.games_new_round();
            }
            GameAct::Difficulty(difficulty) => {
                self.st.games.round.difficulty = difficulty;
                self.games_new_round();
            }
            GameAct::Fullscreen => {
                self.st.games.fullscreen = !self.st.games.fullscreen;
                if self.st.games.fullscreen {
                    self.st.games.offset = (0.0, 0.0);
                }
            }
        }
        self.dirty |= topic::VIEW;
    }

    /// The computer moves, and the pop animation repaints while it
    /// lasts. Nothing is scheduled while the hub is closed or paused
    /// beyond the move already on its way.
    pub fn game_tick(&mut self) {
        if self.panel() != Some(&What::Games) {
            self.st.games.thinking = false;
            return;
        }
        if self.st.games.thinking && !self.st.games.paused {
            let seed = util::now() as u64 ^ (self.st.games.round.played as u64).wrapping_mul(0x9E37_79B9);
            if self.st.games.round.computer_move(seed).is_some() {
                self.st.games.landed = Some(Instant::now());
                self.games_tone(440, 60);
                if self.st.games.round.over() {
                    self.games_round_over();
                } else {
                    self.games_save();
                }
            }
            self.st.games.thinking = false;
        }
        // The Sudoku timer counts whole seconds, only while playing
        // and unpaused; the clock restarts on resume, so paused and
        // closed time never counts.
        let sudoku_running = self.st.games.screen == GameScreen::Sudoku && !self.st.games.paused && self.st.games.sudoku.as_ref().is_some_and(|g| g.state == SudokuState::Playing);
        if sudoku_running {
            if let Some(clock) = self.st.games.sudoku_clock {
                let secs = clock.elapsed().as_secs();
                if secs > 0 {
                    if let Some(game) = &mut self.st.games.sudoku {
                        game.tick(secs, false);
                    }
                    self.st.games.sudoku_clock = Some(clock + std::time::Duration::from_secs(secs));
                }
            } else {
                self.st.games.sudoku_clock = Some(Instant::now());
            }
        }
        self.dirty |= topic::VIEW;
        let flashing = self.st.games.sudoku_flash.is_some_and(|(_, at, _)| at.elapsed().as_millis() < 600);
        if self.st.games.landed.is_some_and(|at| at.elapsed().as_millis() < 650) || flashing {
            self.after(Tick::Game, 50);
        } else if sudoku_running {
            self.after(Tick::Game, 250);
        }
    }

    /// Another program took the keyboard: the game pauses itself.
    pub fn games_auto_pause(&mut self) {
        if self.panel() == Some(&What::Games)
            && ((self.st.games.screen == GameScreen::TicTacToe && !self.st.games.round.over())
                || (self.st.games.screen == GameScreen::Sudoku && self.st.games.sudoku.as_ref().is_some_and(|g| g.state == SudokuState::Playing)))
        {
            self.st.games.paused = true;
            self.st.games.sudoku_clock = None;
            self.games_save();
            self.dirty |= topic::VIEW;
        }
    }
}
