//! The game hub's behaviour: loading and saving progress safely,
//! the computer's move, pause, and the little generated tones.
//! Rules live in `ledge-games`; this only ties them to the shell.
use crate::app::{App, Tick};
use crate::state::*;
use crate::views::topic;
use ledge_games::bubble::{self, MAX_AIM};
use ledge_games::{BubbleGame, BubbleState, Mode, Outcome, Placed, Round, RunnerState, Save, SudokuDifficulty, SudokuGame, SudokuState};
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
            // Reopening mid-flight or on the countdown: frames
            // resume from now, never from the stale clock.
            if self.st.games.screen == GameScreen::BubblePlay && !self.st.games.paused && self.st.games.bubble.as_ref().is_some_and(|g| g.flying.is_some()) {
                self.st.games.bubble_clock = Some(Instant::now());
                self.after(Tick::Game, 16);
            } else if matches!(self.st.games.screen, GameScreen::Bubble | GameScreen::BubblePlay) && self.st.games.save.lives.next_in(util::now()).is_some() {
                self.after(Tick::Game, 1000);
            }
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
        if self.st.games.bubble.is_none() {
            self.st.games.bubble = self.st.games.save.bubble_game.clone();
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
        if self.st.games.bubble.is_some() {
            self.st.games.save.bubble_game = self.st.games.bubble.clone();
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

    fn runner_seed(&mut self) -> u64 {
        self.st.games.runner_seed = self.st.games.runner_seed.wrapping_add(1);
        (util::now() as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ self.st.games.runner_seed.wrapping_mul(0xBF58_476D_1CE4_E5B9)
    }
    fn runner_start(&mut self) {
        let seed = self.runner_seed();
        self.st.games.runner.restart(seed);
        self.st.games.runner_new_best = false;
        self.st.games.paused = false;
        self.st.games.runner_clock = Some(Instant::now());
        self.after(Tick::Game, 16);
    }
    fn runner_died(&mut self) {
        let score = self.st.games.runner.score();
        self.st.games.runner_new_best = self.st.games.save.runner_stats.record(score);
        self.st.games.save.progress_mut("runner").best_score = self.st.games.save.runner_stats.best;
        self.games_tone(200, 200);
        self.games_save();
    }

    fn bubble_seed(&mut self) -> u64 {
        self.st.games.bubble_seed = self.st.games.bubble_seed.wrapping_add(1);
        (util::now() as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ self.st.games.bubble_seed.wrapping_mul(0xBF58_476D_1CE4_E5B9)
    }
    /// Furthest Bubble level open: one past the last win, at least 1.
    pub fn bubble_unlocked(&self) -> u32 {
        self.st.games.save.progress.get("bubble").map_or(1, |p| p.level.max(1)).min(bubble::LEVELS.len() as u32)
    }
    /// Start a level fresh. Locked levels and an empty lives pool
    /// refuse: the level select shows why (lock, refill countdown).
    fn bubble_start(&mut self, number: u32) {
        if number == 0 || number > self.bubble_unlocked() || !self.st.games.save.lives.can_play(util::now()) {
            self.st.games.screen = GameScreen::Bubble;
            self.after(Tick::Game, 1000);
            return;
        }
        let seed = self.bubble_seed();
        self.st.games.bubble = Some(BubbleGame::new(number, seed));
        self.st.games.screen = GameScreen::BubblePlay;
        self.st.games.paused = false;
        self.st.games.bubble_aim = 0.0;
        self.st.games.bubble_fx.clear();
        self.st.games.bubble_clock = Some(Instant::now());
        self.games_save();
    }
    /// The pointer moved over the games window: aim follows it.
    /// `local` is in window units; repaint only when the aim
    /// actually changes, so a still pointer costs nothing.
    pub fn bubble_pointer(&mut self, local: (f32, f32), win: (f32, f32)) {
        if self.panel() != Some(&What::Games) || self.st.games.screen != GameScreen::BubblePlay || self.st.games.paused {
            return;
        }
        if !self.st.games.bubble.as_ref().is_some_and(|g| g.state == BubbleState::Playing && g.flying.is_none()) {
            return;
        }
        let content = ledge_core::rect(22.0, 72.0, (win.0 - 44.0).max(60.0), (win.1 - 90.0).max(60.0));
        let board = crate::views::games::bubble_board(content);
        let scale = board.w / bubble::BOARD_W;
        let (sx, sy) = (board.x + bubble::SHOOTER_X * scale, board.y + bubble::SHOOTER_Y * scale);
        if local.1 > sy + 26.0 {
            return;
        }
        let angle = (local.0 - sx).atan2(sy - local.1).clamp(-MAX_AIM, MAX_AIM);
        if (angle - self.st.games.bubble_aim).abs() > 0.0015 {
            self.st.games.bubble_aim = angle;
            self.dirty |= topic::VIEW;
        }
    }
    /// Record a finished level once: stars and unlock on a win,
    /// one shared life on a fail.
    fn bubble_finished(&mut self) {
        let Some(game) = &mut self.st.games.bubble else { return };
        if game.state == BubbleState::Playing || game.recorded {
            return;
        }
        game.recorded = true;
        let (level, stars, score, won) = (game.level, game.stars(), game.score, game.state == BubbleState::Won);
        if won {
            self.st.games.save.progress_mut("bubble").record(level, stars, score);
            self.games_tone(990, 170);
        } else {
            self.st.games.save.lives.lose(util::now());
            self.games_tone(200, 200);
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
            GameAct::Runner => {
                self.st.games.screen = GameScreen::Runner;
                self.st.games.paused = false;
                if self.st.games.runner.state == RunnerState::Running {
                    self.st.games.runner_clock = Some(Instant::now());
                    self.after(Tick::Game, 16);
                }
            }
            GameAct::RunnerJump => {
                if !self.st.games.paused {
                    match self.st.games.runner.state {
                        RunnerState::Dead => self.runner_start(),
                        _ => {
                            if self.st.games.runner.jump() {
                                self.games_tone(760, 45);
                                self.st.games.runner_clock = Some(Instant::now());
                                self.after(Tick::Game, 16);
                            }
                        }
                    }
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
            GameAct::Bubble => {
                self.st.games.screen = GameScreen::Bubble;
                self.st.games.paused = false;
                self.after(Tick::Game, 1000);
            }
            GameAct::BubbleLevel(number) => self.bubble_start(number),
            GameAct::BubbleContinue => {
                if self.st.games.bubble.as_ref().is_some_and(|g| g.state == BubbleState::Playing) {
                    self.st.games.screen = GameScreen::BubblePlay;
                    self.st.games.paused = false;
                    self.st.games.bubble_clock = Some(Instant::now());
                    self.after(Tick::Game, 16);
                } else {
                    self.st.games.screen = GameScreen::Bubble;
                }
            }
            GameAct::BubbleLevels => {
                self.st.games.screen = GameScreen::Bubble;
                self.st.games.paused = false;
                self.st.games.bubble_clock = None;
                self.after(Tick::Game, 1000);
                self.games_save();
            }
            GameAct::BubbleShoot => {
                if self.st.games.screen == GameScreen::BubblePlay && !self.st.games.paused {
                    let aim = self.st.games.bubble_aim;
                    if self.st.games.bubble.as_mut().is_some_and(|g| g.shoot(aim)) {
                        self.games_tone(520, 40);
                        self.st.games.bubble_clock = Some(Instant::now());
                        self.after(Tick::Game, 16);
                        self.games_save();
                    }
                }
            }
            GameAct::BubbleSwap => {
                if self.st.games.screen == GameScreen::BubblePlay && !self.st.games.paused && self.st.games.bubble.as_mut().is_some_and(|g| g.swap()) {
                    self.games_tone(640, 35);
                    self.games_save();
                }
            }
            GameAct::BubbleAim(step) => {
                if self.st.games.screen == GameScreen::BubblePlay && !self.st.games.paused {
                    self.st.games.bubble_aim = (self.st.games.bubble_aim + step as f32 / 1000.0).clamp(-MAX_AIM, MAX_AIM);
                }
            }
            GameAct::Hub => {
                self.st.games.screen = GameScreen::Hub;
                self.st.games.paused = false;
                self.st.games.runner_clock = None;
                self.st.games.bubble_clock = None;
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
                if self.st.games.screen == GameScreen::BubblePlay {
                    // Restarting mid-level is free; replaying a
                    // finished level is a fresh start, lives and all.
                    let (level, finished) = self.st.games.bubble.as_ref().map_or((1, true), |g| (g.level, g.state != BubbleState::Playing));
                    if finished {
                        self.bubble_start(level);
                    } else {
                        let seed = self.bubble_seed();
                        self.st.games.bubble = Some(BubbleGame::new(level, seed));
                        self.st.games.paused = false;
                        self.st.games.bubble_aim = 0.0;
                        self.st.games.bubble_fx.clear();
                        self.st.games.bubble_clock = Some(Instant::now());
                        self.games_save();
                    }
                } else if self.st.games.screen == GameScreen::Runner {
                    self.runner_start();
                } else if self.st.games.screen == GameScreen::Sudoku {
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
                if matches!(self.st.games.screen, GameScreen::TicTacToe | GameScreen::Sudoku | GameScreen::Runner | GameScreen::BubblePlay) {
                    self.st.games.paused = true;
                    self.st.games.sudoku_clock = None;
                    self.st.games.runner_clock = None;
                    self.st.games.bubble_clock = None;
                    self.games_save();
                }
            }
            GameAct::Resume => {
                self.st.games.paused = false;
                self.st.games.sudoku_clock = Some(Instant::now());
                self.st.games.runner_clock = Some(Instant::now());
                self.st.games.bubble_clock = Some(Instant::now());
                self.after(Tick::Game, if matches!(self.st.games.screen, GameScreen::Runner | GameScreen::BubblePlay) { 16 } else { 250 });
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
        // Runner frames: real elapsed time, duck read live from the
        // key, and nothing scheduled once the run ends or pauses.
        let runner_running = self.st.games.screen == GameScreen::Runner && !self.st.games.paused && self.st.games.runner.state == RunnerState::Running;
        if runner_running {
            let now = Instant::now();
            let dt = self.st.games.runner_clock.map_or(0.016, |at| now.duration_since(at).as_secs_f32());
            self.st.games.runner_clock = Some(now);
            let duck = crate::win::held(windows::Win32::UI::Input::KeyboardAndMouse::VK_DOWN);
            let events = self.st.games.runner.step(dt, duck);
            if events.landed {
                self.games_tone(420, 35);
            }
            if events.milestone {
                self.games_tone(980, 70);
            }
            if events.died {
                self.runner_died();
            }
        }
        // Bubble flight and effects: frames only while a bubble
        // flies or shards/falls are alive; a still aim, a pause and
        // a closed hub schedule nothing.
        let bubble_active =
            self.st.games.screen == GameScreen::BubblePlay && !self.st.games.paused && (self.st.games.bubble.as_ref().is_some_and(|g| g.flying.is_some()) || !self.st.games.bubble_fx.is_empty());
        if bubble_active {
            let now = Instant::now();
            let dt = self.st.games.bubble_clock.map_or(0.016, |at| now.duration_since(at).as_secs_f32());
            self.st.games.bubble_clock = Some(now);
            let events = self.st.games.bubble.as_mut().map(|g| g.step(dt)).unwrap_or_default();
            if !events.popped.is_empty() || !events.dropped.is_empty() {
                if !events.popped.is_empty() {
                    self.games_tone(880, 70);
                }
                if !events.dropped.is_empty() {
                    self.games_tone(660, 60);
                }
                if self.st.look.animations {
                    let shards = if self.st.games.save.lite { 2 } else { 5 };
                    for (row, col, colour) in &events.popped {
                        let (x, y) = bubble::center(*row, *col);
                        for j in 0..shards {
                            let ang = (j as f32 * 2.399 + (*row * 7 + *col) as f32) % std::f32::consts::TAU;
                            let speed = 90.0 + (j % 3) as f32 * 55.0;
                            self.st.games.bubble_fx.push(BubbleFx { x, y, vx: ang.cos() * speed, vy: ang.sin() * speed - 60.0, colour: *colour, falling: false, born: now });
                        }
                    }
                    for (x, y, colour) in &events.dropped {
                        self.st.games.bubble_fx.push(BubbleFx { x: *x, y: *y, vx: 0.0, vy: 30.0, colour: *colour, falling: true, born: now });
                    }
                    self.st.games.bubble_fx.truncate(240);
                }
            }
            if events.landed.is_some() {
                self.games_save();
            }
            if events.finished {
                self.bubble_finished();
            }
            self.st.games.bubble_fx.retain(|fx| fx.born.elapsed().as_secs_f32() < if fx.falling { 1.15 } else { 0.55 });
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
        let bubble_still_active =
            self.st.games.screen == GameScreen::BubblePlay && !self.st.games.paused && (self.st.games.bubble.as_ref().is_some_and(|g| g.flying.is_some()) || !self.st.games.bubble_fx.is_empty());
        if (runner_running && self.st.games.runner.state == RunnerState::Running) || bubble_still_active {
            self.after(Tick::Game, 16);
        } else if matches!(self.st.games.screen, GameScreen::Bubble | GameScreen::BubblePlay) && self.st.games.save.lives.next_in(util::now()).is_some() {
            // Only the refill countdown ticks, once a second.
            self.st.games.save.lives.refill(util::now());
            self.after(Tick::Game, 1000);
        } else if self.st.games.landed.is_some_and(|at| at.elapsed().as_millis() < 650) || flashing {
            self.after(Tick::Game, 50);
        } else if sudoku_running {
            self.after(Tick::Game, 250);
        }
    }

    /// Another program took the keyboard: the game pauses itself.
    pub fn games_auto_pause(&mut self) {
        if self.panel() == Some(&What::Games)
            && ((self.st.games.screen == GameScreen::TicTacToe && !self.st.games.round.over())
                || (self.st.games.screen == GameScreen::Sudoku && self.st.games.sudoku.as_ref().is_some_and(|g| g.state == SudokuState::Playing))
                || (self.st.games.screen == GameScreen::Runner && self.st.games.runner.state == RunnerState::Running)
                || (self.st.games.screen == GameScreen::BubblePlay && self.st.games.bubble.as_ref().is_some_and(|g| g.state == BubbleState::Playing)))
        {
            self.st.games.paused = true;
            self.st.games.sudoku_clock = None;
            self.st.games.runner_clock = None;
            self.st.games.bubble_clock = None;
            self.games_save();
            self.dirty |= topic::VIEW;
        }
    }
}
