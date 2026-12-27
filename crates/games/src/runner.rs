//! Runner rules: our fox, jump and duck, ground and air obstacles,
//! rising speed, day turning to night. Pure and unit tested; the
//! shell only paints and feeds it time and keys. Coordinates are
//! interface units in a fixed world, ground at y = 0, up is positive.
use serde::{Deserialize, Serialize};

pub const WORLD_W: f32 = 820.0;
pub const FOX_X: f32 = 110.0;
pub const FOX_W: f32 = 54.0;
pub const FOX_H: f32 = 46.0;
pub const DUCK_H: f32 = 30.0;
const GRAVITY: f32 = 2600.0;
const JUMP_V: f32 = 920.0;
const FAST_FALL: f32 = 3400.0;
pub const START_SPEED: f32 = 330.0;
pub const MAX_SPEED: f32 = 780.0;
/// One full day-and-night turn, in seconds of running.
pub const DAY_CYCLE: f32 = 48.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunnerState {
    Ready,
    Running,
    Dead,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ObstacleKind {
    Rock,
    Stump,
    Bush,
    /// Flies at head height: duck under it, or time a jump over it.
    Bird,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Obstacle {
    pub kind: ObstacleKind,
    /// Left edge in world units; moves left as the fox runs.
    pub x: f32,
    pub w: f32,
    pub h: f32,
    /// Bottom edge above the ground (0 for ground obstacles).
    pub alt: f32,
    pub passed: bool,
}
impl Obstacle {
    fn new(kind: ObstacleKind, x: f32, variant: u64) -> Obstacle {
        let v = (variant % 3) as f32;
        let (w, h, alt) = match kind {
            ObstacleKind::Rock => (34.0 + v * 7.0, 30.0 + v * 6.0, 0.0),
            ObstacleKind::Stump => (30.0 + v * 5.0, 38.0 + v * 7.0, 0.0),
            ObstacleKind::Bush => (46.0 + v * 9.0, 32.0 + v * 5.0, 0.0),
            ObstacleKind::Bird => (44.0, 26.0, DUCK_H + 2.0 + v * 3.0),
        };
        Obstacle { kind, x, w, h, alt, passed: false }
    }
    /// Fair hitbox: shrunk well inside the painted shape.
    pub fn hitbox(&self) -> (f32, f32, f32, f32) {
        let inset = match self.kind {
            ObstacleKind::Bird => 9.0,
            _ => 7.0,
        };
        (self.x + inset, self.alt + 3.0, self.w - inset * 2.0, self.h - 6.0)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StepEvents {
    pub landed: bool,
    pub passed: u32,
    pub died: bool,
    /// Crossed another 100 points.
    pub milestone: bool,
}

#[derive(Clone, Debug)]
pub struct RunnerGame {
    pub state: RunnerState,
    /// Seconds run this attempt.
    pub t: f32,
    pub dist: f32,
    /// Fox feet above the ground.
    pub y: f32,
    pub vy: f32,
    pub ducking: bool,
    pub obstacles: Vec<Obstacle>,
    spawn_in: f32,
    rng: u64,
    land_timer: f32,
    pub passed: u32,
    last_milestone: u64,
}
impl Default for RunnerGame {
    fn default() -> Self {
        RunnerGame::new(1)
    }
}
impl RunnerGame {
    pub fn new(seed: u64) -> RunnerGame {
        RunnerGame {
            state: RunnerState::Ready,
            t: 0.0,
            dist: 0.0,
            y: 0.0,
            vy: 0.0,
            ducking: false,
            obstacles: Vec::new(),
            spawn_in: 520.0,
            rng: seed | 1,
            land_timer: 0.0,
            passed: 0,
            last_milestone: 0,
        }
    }
    pub fn restart(&mut self, seed: u64) {
        *self = RunnerGame::new(seed);
        self.state = RunnerState::Running;
    }
    pub fn score(&self) -> u64 {
        (self.dist / 12.0) as u64
    }
    pub fn speed(&self) -> f32 {
        (START_SPEED + self.dist * 0.018).min(MAX_SPEED)
    }
    pub fn airborne(&self) -> bool {
        self.y > 0.5
    }
    /// Squash-and-stretch factor: >1 stretched rising, <1 squashed
    /// on landing or ducking. The painter scales the fox by it.
    pub fn squash(&self) -> f32 {
        if self.airborne() {
            1.0 + (self.vy / JUMP_V).clamp(-0.5, 1.0) * 0.13
        } else if self.land_timer > 0.0 {
            1.0 - (self.land_timer / 0.16).min(1.0) * 0.20
        } else if self.ducking {
            0.78
        } else {
            1.0
        }
    }
    /// 0 at dawn, 0.5 at dusk, 1 back to dawn.
    pub fn day_phase(&self) -> f32 {
        (self.t / DAY_CYCLE).rem_euclid(1.0)
    }
    /// 0 in full day, 1 in full night, smooth at dawn and dusk.
    pub fn darkness(&self) -> f32 {
        darkness_at(self.day_phase())
    }
    pub fn fox_hitbox(&self) -> (f32, f32, f32, f32) {
        let h = if self.ducking && !self.airborne() { DUCK_H } else { FOX_H };
        // Generous: ears, tail and scarf never kill you.
        (FOX_X + 10.0, self.y + 2.0, FOX_W - 18.0, h - 8.0)
    }
    fn rand(&mut self) -> u64 {
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.rng = x;
        x
    }
    /// Jump if grounded. From Ready it starts the run; from Dead it
    /// does nothing (restart is a deliberate press).
    pub fn jump(&mut self) -> bool {
        match self.state {
            RunnerState::Ready => {
                self.state = RunnerState::Running;
                self.vy = JUMP_V;
                true
            }
            RunnerState::Running if !self.airborne() => {
                self.vy = JUMP_V;
                self.ducking = false;
                true
            }
            _ => false,
        }
    }
    /// Advance the world. `duck` is whether Down is held right now.
    pub fn step(&mut self, dt: f32, duck: bool) -> StepEvents {
        let mut events = StepEvents::default();
        if self.state != RunnerState::Running || dt <= 0.0 {
            return events;
        }
        let dt = dt.min(0.05);
        self.t += dt;
        self.ducking = duck;
        // Vertical physics, with fast fall while ducking in the air.
        if self.airborne() || self.vy > 0.0 {
            let g = if duck && self.vy < 200.0 { FAST_FALL } else { GRAVITY };
            self.vy -= g * dt;
            self.y += self.vy * dt;
            if self.y <= 0.0 {
                self.y = 0.0;
                self.vy = 0.0;
                self.land_timer = 0.16;
                events.landed = true;
            }
        }
        if self.land_timer > 0.0 {
            self.land_timer = (self.land_timer - dt).max(0.0);
        }
        // The world moves left; speed rises with distance.
        let travel = self.speed() * dt;
        self.dist += travel;
        for obstacle in &mut self.obstacles {
            obstacle.x -= travel;
            if !obstacle.passed && obstacle.x + obstacle.w < FOX_X {
                obstacle.passed = true;
                self.passed += 1;
                events.passed += 1;
            }
        }
        self.obstacles.retain(|o| o.x + o.w > -60.0);
        // Spawning keeps a fair, jumpable gap at the current speed:
        // at least the distance covered in 0.85s, plus variety.
        self.spawn_in -= travel;
        if self.spawn_in <= 0.0 {
            let roll = self.rand();
            let kind = match roll % 10 {
                0..=2 => ObstacleKind::Rock,
                3..=5 => ObstacleKind::Stump,
                6..=7 => ObstacleKind::Bush,
                _ => ObstacleKind::Bird,
            };
            self.obstacles.push(Obstacle::new(kind, WORLD_W + 40.0, roll >> 8));
            let gap = self.speed() * 0.85 + 190.0 + (roll % 260) as f32;
            self.spawn_in = gap;
        }
        let milestone = self.score() / 100;
        if milestone > self.last_milestone {
            self.last_milestone = milestone;
            events.milestone = true;
        }
        // Collision last, on shrunk boxes both sides.
        let (fx, fy, fw, fh) = self.fox_hitbox();
        let hit = self.obstacles.iter().any(|o| {
            let (ox, oy, ow, oh) = o.hitbox();
            fx < ox + ow && fx + fw > ox && fy < oy + oh && fy + fh > oy
        });
        if hit {
            self.state = RunnerState::Dead;
            events.died = true;
        }
        events
    }
}

/// Smooth darkness for a day phase: day, dusk, night, dawn.
pub fn darkness_at(phase: f32) -> f32 {
    let p = phase.rem_euclid(1.0);
    // Day until 0.38, dusk to 0.52, night to 0.86, dawn to 1.
    let smooth = |a: f32, b: f32, x: f32| {
        let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    if p < 0.38 {
        0.0
    } else if p < 0.52 {
        smooth(0.38, 0.52, p)
    } else if p < 0.86 {
        1.0
    } else {
        1.0 - smooth(0.86, 1.0, p)
    }
}

/// Runner results kept across sessions.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RunnerStats {
    pub best: u64,
    pub runs: u32,
}
impl RunnerStats {
    /// Record a finished run; true when it is a new best.
    pub fn record(&mut self, score: u64) -> bool {
        self.runs = self.runs.saturating_add(1);
        let best = score > self.best;
        self.best = self.best.max(score);
        best
    }
    pub fn sanitize(&mut self) {
        self.best = self.best.min(10_000_000);
        self.runs = self.runs.min(1_000_000);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(game: &mut RunnerGame, secs: f32, duck: bool) {
        let steps = (secs / 0.016) as usize;
        for _ in 0..steps {
            game.step(0.016, duck);
        }
    }

    #[test]
    fn jump_rises_lands_and_reports_it() {
        let mut game = RunnerGame::new(3);
        assert!(game.jump());
        assert_eq!(game.state, RunnerState::Running);
        run(&mut game, 0.2, false);
        assert!(game.y > 60.0, "fox should be up: {}", game.y);
        assert!(game.squash() > 1.0 || game.vy < 0.0);
        let mut landed = false;
        let mut squash = 1.0;
        for _ in 0..80 {
            if game.step(0.016, false).landed {
                landed = true;
                squash = game.squash();
                break;
            }
        }
        assert!(landed);
        assert_eq!(game.y, 0.0);
        assert!(squash < 1.0, "landing squash {squash}");
    }

    #[test]
    fn ducking_in_the_air_falls_fast_and_ducking_lowers_the_fox() {
        let mut fast = RunnerGame::new(3);
        fast.jump();
        run(&mut fast, 0.35, false);
        let top = fast.y;
        run(&mut fast, 0.2, true);
        let mut slow = RunnerGame::new(3);
        slow.jump();
        run(&mut slow, 0.55, false);
        assert!(fast.y < slow.y, "fast fall {} vs {}", fast.y, slow.y);
        assert!(top > 0.0);
        let mut game = RunnerGame::new(3);
        game.state = RunnerState::Running;
        game.step(0.016, true);
        assert!(game.ducking);
        assert_eq!(game.fox_hitbox().3, DUCK_H - 8.0);
        assert!(game.squash() < 0.85);
    }

    #[test]
    fn speed_and_score_rise_with_distance_and_speed_caps() {
        let mut game = RunnerGame::new(5);
        game.state = RunnerState::Running;
        let start = game.speed();
        game.dist = 20_000.0;
        assert!(game.speed() > start);
        game.dist = 10_000_000.0;
        assert_eq!(game.speed(), MAX_SPEED);
        assert!(game.score() > 0);
    }

    #[test]
    fn obstacles_spawn_with_fair_gaps_and_pass() {
        let mut game = RunnerGame::new(42);
        game.state = RunnerState::Running;
        // Invincible test fox: keep it high so spawning is observed.
        for _ in 0..600 {
            game.y = 400.0;
            game.vy = 0.0;
            game.step(0.016, false);
            game.state = RunnerState::Running;
        }
        assert!(game.passed >= 3, "obstacles should pass: {}", game.passed);
        let xs: Vec<f32> = game.obstacles.iter().map(|o| o.x).collect();
        for pair in xs.windows(2) {
            assert!(pair[1] - pair[0] > 300.0, "gap too tight: {xs:?}");
        }
    }

    #[test]
    fn hitting_a_rock_ends_the_run_but_a_jump_clears_it() {
        let mut game = RunnerGame::new(7);
        game.state = RunnerState::Running;
        game.obstacles.push(Obstacle::new(ObstacleKind::Rock, FOX_X + 30.0, 0));
        let mut died = false;
        for _ in 0..30 {
            died |= game.step(0.016, false).died;
        }
        assert!(died);
        assert_eq!(game.state, RunnerState::Dead);
        assert!(!game.jump(), "dead fox does not jump; restart is deliberate");

        let mut game = RunnerGame::new(7);
        game.jump();
        game.obstacles.push(Obstacle::new(ObstacleKind::Rock, FOX_X + 130.0, 0));
        run(&mut game, 0.8, false);
        assert_eq!(game.state, RunnerState::Running);
        assert_eq!(game.passed, 1);
    }

    #[test]
    fn a_bird_hits_a_standing_fox_and_misses_a_ducking_one() {
        let mut standing = RunnerGame::new(9);
        standing.state = RunnerState::Running;
        standing.obstacles.push(Obstacle::new(ObstacleKind::Bird, FOX_X + 30.0, 0));
        run(&mut standing, 0.4, false);
        assert_eq!(standing.state, RunnerState::Dead);

        let mut ducking = RunnerGame::new(9);
        ducking.state = RunnerState::Running;
        ducking.obstacles.push(Obstacle::new(ObstacleKind::Bird, FOX_X + 30.0, 0));
        run(&mut ducking, 0.6, true);
        assert_eq!(ducking.state, RunnerState::Running);
        assert_eq!(ducking.passed, 1);
    }

    #[test]
    fn day_turns_to_night_and_back_smoothly() {
        assert_eq!(darkness_at(0.1), 0.0);
        assert_eq!(darkness_at(0.7), 1.0);
        let dusk = darkness_at(0.45);
        assert!(dusk > 0.2 && dusk < 0.8, "dusk {dusk}");
        let dawn = darkness_at(0.93);
        assert!(dawn > 0.2 && dawn < 0.8, "dawn {dawn}");
        let mut game = RunnerGame::new(1);
        game.t = DAY_CYCLE * 0.7;
        assert_eq!(game.darkness(), 1.0);
        game.t = DAY_CYCLE * 1.1;
        assert_eq!(game.darkness(), 0.0);
    }

    #[test]
    fn milestones_fire_every_hundred_points() {
        let mut game = RunnerGame::new(11);
        game.state = RunnerState::Running;
        game.dist = 1190.0;
        game.y = 400.0;
        let mut fired = false;
        for _ in 0..40 {
            game.y = 400.0;
            game.vy = 0.0;
            fired |= game.step(0.016, false).milestone;
            game.state = RunnerState::Running;
        }
        assert!(fired);
        assert!(game.score() >= 100);
    }

    #[test]
    fn stats_keep_the_best_and_sanitize() {
        let mut stats = RunnerStats::default();
        assert!(stats.record(120));
        assert!(!stats.record(80));
        assert_eq!((stats.best, stats.runs), (120, 2));
        let mut wild = RunnerStats { best: u64::MAX, runs: u32::MAX };
        wild.sanitize();
        assert!(wild.best <= 10_000_000 && wild.runs <= 1_000_000);
    }

    #[test]
    fn ready_and_dead_games_do_not_move() {
        let mut game = RunnerGame::new(2);
        assert_eq!(game.step(0.016, false), StepEvents::default());
        assert_eq!(game.dist, 0.0);
        game.state = RunnerState::Dead;
        game.step(0.016, false);
        assert_eq!(game.dist, 0.0);
        game.restart(2);
        assert_eq!(game.state, RunnerState::Running);
        assert_eq!(game.score(), 0);
    }
}
