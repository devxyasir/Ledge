//! Seasons: which one is showing, how much of it, and when it must stop.
//! Everything here is decided without Windows, so all of it is tested.
//! The shell only paints what this module settles.
//!
//! `Auto` follows the weather when Ledge already knows it (the weather
//! town is set up and a reading is in hand; nothing here ever turns the
//! weather on), and the date otherwise. A strong weather signal wins
//! over the date: snow or freezing is winter in any month, real heat is
//! summer, a cool windy day is autumn, mild spring rain is spring.
//! Anything weaker leaves the date in charge.
use crate::feeds::Sky;
use serde::{Deserialize, Serialize};

/// One of the four, as painted.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Season {
    Spring,
    Summer,
    Autumn,
    Winter,
}
impl Season {
    pub const ALL: [Season; 4] = [Season::Spring, Season::Summer, Season::Autumn, Season::Winter];
    /// The English name; the shell puts it through `tr`.
    pub fn name(self) -> &'static str {
        match self {
            Season::Spring => "Spring",
            Season::Summer => "Summer",
            Season::Autumn => "Autumn",
            Season::Winter => "Winter",
        }
    }
}

/// What the user picked. `Normal` is the old desktop, untouched, and
/// the default: seasons are opt-in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Mode {
    #[default]
    Normal,
    Spring,
    Summer,
    Autumn,
    Winter,
    Auto,
}
impl Mode {
    pub const ALL: [Mode; 6] = [Mode::Normal, Mode::Spring, Mode::Summer, Mode::Autumn, Mode::Winter, Mode::Auto];
    /// The season a manual pick stands for; `Normal` and `Auto` stand
    /// for none by themselves.
    pub fn manual(self) -> Option<Season> {
        match self {
            Mode::Spring => Some(Season::Spring),
            Mode::Summer => Some(Season::Summer),
            Mode::Autumn => Some(Season::Autumn),
            Mode::Winter => Some(Season::Winter),
            Mode::Normal | Mode::Auto => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Hemisphere {
    #[default]
    North,
    South,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Intensity {
    Light,
    #[default]
    Medium,
    Heavy,
}
impl Intensity {
    pub const ALL: [Intensity; 3] = [Intensity::Light, Intensity::Medium, Intensity::Heavy];
}

/// How richly a season is drawn. `Lite` is for weak PCs: fewer
/// particles, fewer sprite variations, simpler shading, no sparkle
/// pass and no cursor trail clumps beyond a handful.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Quality {
    #[default]
    Full,
    Lite,
}
impl Quality {
    pub const ALL: [Quality; 2] = [Quality::Full, Quality::Lite];
    /// Share of the particle pool this quality carries.
    pub fn share(self) -> f32 {
        match self {
            Quality::Full => 1.0,
            Quality::Lite => 0.45,
        }
    }
    /// Painted sprite variations shared by the pool.
    pub fn sprite_variants(self) -> usize {
        match self {
            Quality::Full => 8,
            Quality::Lite => 4,
        }
    }
}

/// Where the season stands: on the desktop, under every window, or
/// above the windows (still under the bar and its panels, and clicks
/// always pass through either way).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Where {
    Desktop,
    /// The default, so picking a season is seen at once.
    #[default]
    AboveAll,
}

/// The `[seasons]` section of the settings. An old file without it
/// reads as `Normal`: nothing changes until the user asks.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SeasonsCfg {
    pub mode: Mode,
    pub hemisphere: Hemisphere,
    pub intensity: Intensity,
    pub quality: Quality,
    #[serde(rename = "where")]
    pub place: Where,
    /// Falling (or drifting) things.
    pub particles: bool,
    /// The corner piles, grass, shells and leaf heaps.
    pub piles: bool,
    /// The decoration along the top edge of each bar island.
    pub caps: bool,
    /// The soft coloured light at the edges of the screen.
    pub tint: bool,
    /// Winter's snowman, in a bottom corner.
    pub snowman: bool,
    /// Spring's occasional butterfly.
    pub butterfly: bool,
}
impl Default for SeasonsCfg {
    fn default() -> Self {
        SeasonsCfg {
            mode: Mode::Normal,
            hemisphere: Hemisphere::North,
            intensity: Intensity::Medium,
            quality: Quality::Full,
            place: Where::AboveAll,
            particles: true,
            piles: true,
            caps: true,
            tint: true,
            snowman: true,
            butterfly: true,
        }
    }
}

/// The meteorological season of a month (1-12): spring is March to May
/// in the north, and the south is shifted by six months. A month
/// outside 1-12 is held inside it rather than trusted.
pub fn date_season(month: u8, hemisphere: Hemisphere) -> Season {
    let m = month.clamp(1, 12);
    let m = match hemisphere {
        Hemisphere::North => m,
        Hemisphere::South => (m + 5) % 12 + 1,
    };
    match m {
        3..=5 => Season::Spring,
        6..=8 => Season::Summer,
        9..=11 => Season::Autumn,
        _ => Season::Winter,
    }
}

/// What the weather says, in the terms the decision needs. The shell
/// fills this from the weather Ledge already has; `None` there means
/// the weather is not set up or not read yet, and the date decides.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WeatherSignal {
    /// Degrees Celsius, as reported.
    pub temp_c: f32,
    pub sky: Sky,
    /// Wind in km/h, as reported.
    pub wind_kmh: f32,
}

/// Why this season, in words the shell can show: "Winter - snow
/// reported", "Summer - 31°C, clear", "Autumn - by date".
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Reason {
    /// Picked by hand; it overrides weather and date alike.
    Manual,
    /// Nothing stronger spoke, so the calendar did.
    ByDate,
    SnowReported,
    /// Freezing or near it; carries the temperature.
    Freezing(f32),
    /// Real heat; carries the temperature.
    Hot(f32),
    /// Warm and clear; carries the temperature.
    WarmClear(f32),
    /// Cool and windy.
    CoolWindy,
    /// Mild rain at spring temperatures.
    MildRain,
    /// Mild and bright at spring temperatures.
    MildBright,
}

/// The season the weather insists on, if it insists at all. Ordered
/// strongest first; the thresholds are the whole definition:
///
/// - snow reported, at any temperature: winter;
/// - 3 °C or colder: winter (0 °C and under is "freezing");
/// - 30 °C or warmer: summer; 25 °C or warmer under a clear or partly
///   clear sky: summer;
/// - 4-12 °C with wind of 28 km/h or more: autumn;
/// - rain at 8-19 °C while the date says spring: spring;
/// - clear or partly at 14-24 °C while the date says spring: spring.
///
/// The spring rules ask the date too, because mild rain is just as
/// autumnal; they only confirm a spring the calendar already expects,
/// so a mild wet October stays autumn by date. Everything else is
/// `None`: the weather has no strong opinion and the date decides.
pub fn weather_season(w: &WeatherSignal, month: u8, hemisphere: Hemisphere) -> Option<(Season, Reason)> {
    let t = w.temp_c;
    if !t.is_finite() {
        return None;
    }
    let by_date = date_season(month, hemisphere);
    if w.sky == Sky::Snow {
        return Some((Season::Winter, Reason::SnowReported));
    }
    if t <= 3.0 {
        return Some((Season::Winter, Reason::Freezing(t)));
    }
    if t >= 30.0 {
        return Some((Season::Summer, Reason::Hot(t)));
    }
    if t >= 25.0 && matches!(w.sky, Sky::Clear | Sky::Partly) {
        return Some((Season::Summer, Reason::WarmClear(t)));
    }
    if (4.0..=12.0).contains(&t) && w.wind_kmh >= 28.0 {
        return Some((Season::Autumn, Reason::CoolWindy));
    }
    if by_date == Season::Spring && w.sky == Sky::Rain && (8.0..=19.0).contains(&t) {
        return Some((Season::Spring, Reason::MildRain));
    }
    if by_date == Season::Spring && matches!(w.sky, Sky::Clear | Sky::Partly) && (14.0..25.0).contains(&t) {
        return Some((Season::Spring, Reason::MildBright));
    }
    None
}

/// What is showing and why. `season` is `None` only for `Normal`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Detected {
    pub season: Option<Season>,
    pub reason: Reason,
}

/// The whole decision. A manual pick overrides everything; `Auto`
/// takes a strong weather signal when one is handed in, and the date
/// (with the hemisphere) otherwise. `weather` must only be `Some`
/// when the weather feature is already configured and read: this
/// function never asks for a reading by itself.
pub fn resolved(mode: Mode, month: u8, hemisphere: Hemisphere, weather: Option<&WeatherSignal>) -> Detected {
    match mode {
        Mode::Normal => Detected { season: None, reason: Reason::Manual },
        Mode::Auto => match weather.and_then(|w| weather_season(w, month, hemisphere)) {
            Some((season, reason)) => Detected { season: Some(season), reason },
            None => Detected { season: Some(date_season(month, hemisphere)), reason: Reason::ByDate },
        },
        manual => Detected { season: manual.manual(), reason: Reason::Manual },
    }
}

/// The date-only form, for callers with no weather to hand in.
pub fn resolved_season(mode: Mode, month: u8, hemisphere: Hemisphere) -> Option<Season> {
    resolved(mode, month, hemisphere, None).season
}

/// Summer's fireflies come out in the evening: from 19:00 to 23:59
/// local time. Before that the same pool drifts as pale motes.
pub fn fireflies_on(season: Season, hour: u8) -> bool {
    season == Season::Summer && (19..24).contains(&hour)
}

/// The three depth layers, far to near. Near things are bigger,
/// faster and plainer to see; far things are small, slow and faint.
pub const LAYERS: usize = 3;

/// How many particles one 1920x1080 screen carries, per layer.
pub fn layer_counts(intensity: Intensity) -> [usize; LAYERS] {
    match intensity {
        Intensity::Light => [24, 18, 10],
        Intensity::Medium => [48, 36, 20],
        Intensity::Heavy => [84, 60, 36],
    }
}

/// The fixed pool: no screen ever carries more than this many
/// particle visuals, however large it is. The pool is made once and
/// the compositor moves it; nothing is allocated per frame, because
/// there are no frames on our side at all.
pub const POOL_CAP: usize = 220;

/// Particle counts for one screen of `w`x`h` physical pixels: the
/// table above, scaled by area against 1920x1080, held between half
/// and the pool cap. Each layer keeps at least a few, so a small
/// screen still has depth.
pub fn counts_for(intensity: Intensity, w: i32, h: i32) -> [usize; LAYERS] {
    let area = (w.max(1) as f64 * h.max(1) as f64) / (1920.0 * 1080.0);
    let k = area.clamp(0.5, 1.6);
    let mut out = layer_counts(intensity).map(|n| ((n as f64 * k).round() as usize).max(4));
    // The cap is the promise; trim the far layer first, it is the
    // least missed.
    while out.iter().sum::<usize>() > POOL_CAP {
        let far = out.iter().rposition(|n| *n > 4).unwrap_or(0);
        out[far] -= 1;
    }
    out
}

/// Particle counts at a quality: Lite keeps the three depths but
/// thins every layer, so a weak PC still sees depth, just less of it.
pub fn counts_for_quality(intensity: Intensity, quality: Quality, w: i32, h: i32) -> [usize; LAYERS] {
    let full = counts_for(intensity, w, h);
    if quality == Quality::Full {
        return full;
    }
    full.map(|n| ((n as f32 * quality.share()).round() as usize).max(3))
}

/// Counts for a screen of physical `w`x`h` at `scale`: the pool is
/// sized by the logical area the eye sees, so a 200% screen does not
/// carry 60% more particles than the same screen at 100%.
pub fn counts_at(intensity: Intensity, quality: Quality, w: i32, h: i32, scale: f32) -> [usize; LAYERS] {
    let k = if scale.is_finite() && scale > 0.25 { scale } else { 1.0 };
    counts_for_quality(intensity, quality, (w as f32 / k) as i32, (h as f32 / k) as i32)
}

/// Cursor-touch wakeup budget: far from the corners the pointer is
/// only watched for arrival, near them it is followed gently, and
/// while snow settles or grass springs back it is followed closest.
/// Far wakeups drop from about 7 a second to about 3.
pub fn touch_interval_ms(busy: bool, near: bool) -> u64 {
    if busy {
        50
    } else if near {
        70
    } else {
        320
    }
}

/// Repaint budgets: a cut or refilling drift repaints at most this
/// often (the field itself still moves every tick, and the final
/// whole state always paints), island caps likewise, and a grass or
/// leaf segment does not restart its bend animation more often.
pub const DRIFT_REPAINT_MS: u64 = 90;
pub const CAP_REPAINT_MS: u64 = 120;
pub const TOUCH_RESTART_MS: u64 = 180;

/// Decorative surfaces are soft art: painting them past this scale
/// buys no visible sharpness and costs memory with the square of
/// the scale. Full keeps 1.5x, Lite paints at 1x and stretches.
pub fn paint_scale(scale: f32, quality: Quality) -> f32 {
    let cap = match quality {
        Quality::Full => 1.5,
        Quality::Lite => 1.0,
    };
    if scale.is_finite() && scale > 0.0 {
        scale.min(cap)
    } else {
        1.0
    }
}

pub fn total(counts: [usize; LAYERS]) -> usize {
    counts.iter().sum()
}

/// How one layer of one season moves and looks, in units of the
/// interface: the size range of a particle, its fall speed range,
/// how far it sways sideways, how much it turns, and its opacity.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ParticleStyle {
    pub size: (f32, f32),
    pub speed: (f32, f32),
    pub sway: f32,
    pub spin: f32,
    pub opacity: f32,
}

/// Far, middle and near for each season. Snow falls straightest,
/// petals drift, leaves sway and turn the most, summer motes barely
/// move at all (the evening fireflies reuse the pool more slowly).
pub fn particle_style(season: Season, layer: usize) -> ParticleStyle {
    let layer = layer.min(LAYERS - 1);
    let (size, speed, sway, spin, opacity) = match season {
        Season::Winter => ([(2.0, 3.5), (3.5, 5.5), (5.5, 8.5)][layer], [(14.0, 24.0), (26.0, 42.0), (44.0, 68.0)][layer], [6.0, 10.0, 16.0][layer], 0.0, [0.45, 0.7, 0.95][layer]),
        Season::Spring => {
            ([(4.0, 6.0), (6.0, 9.0), (9.0, 13.0)][layer], [(10.0, 18.0), (18.0, 30.0), (30.0, 46.0)][layer], [18.0, 28.0, 40.0][layer], [40.0, 70.0, 110.0][layer], [0.5, 0.75, 0.95][layer])
        }
        Season::Summer => ([(2.0, 3.0), (3.0, 4.5), (4.5, 6.5)][layer], [(5.0, 9.0), (8.0, 14.0), (12.0, 20.0)][layer], [10.0, 16.0, 24.0][layer], 0.0, [0.4, 0.6, 0.85][layer]),
        Season::Autumn => {
            ([(5.0, 7.0), (7.0, 11.0), (11.0, 16.0)][layer], [(16.0, 26.0), (28.0, 44.0), (46.0, 70.0)][layer], [22.0, 34.0, 48.0][layer], [90.0, 150.0, 220.0][layer], [0.55, 0.8, 0.95][layer])
        }
    };
    ParticleStyle { size, speed, sway, spin, opacity }
}

/// How tall the corner piles stand, 0-1 of their full height, after
/// `elapsed_secs` of this season showing. They start at a little over
/// half, so the corner is dressed at once, and grow to the cap over
/// about 25 minutes (faster when it is coming down heavier). The cap
/// is hard: an hour or a week later they are no taller.
/// How long the piles take to reach their full height.
pub fn pile_full_secs(intensity: Intensity) -> f32 {
    match intensity {
        Intensity::Light => 35.0 * 60.0,
        Intensity::Medium => 25.0 * 60.0,
        Intensity::Heavy => 15.0 * 60.0,
    }
}

pub fn pile_scale(elapsed_secs: f32, intensity: Intensity) -> f32 {
    const START: f32 = 0.55;
    let full = pile_full_secs(intensity);
    let t = if elapsed_secs.is_finite() { elapsed_secs.max(0.0) } else { 0.0 };
    START + (1.0 - START) * (t / full).clamp(0.0, 1.0)
}

/// What the world is doing that a season must respect.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Conditions {
    /// A full-screen app or game has this screen.
    pub fullscreen: bool,
    pub battery_saver: bool,
    pub locked: bool,
    pub display_off: bool,
    /// Windows animation effects are off.
    pub reduced_motion: bool,
}

/// Run, stand still (the decorations stay, nothing falls), or go away
/// altogether until the world lets it back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunState {
    Run,
    Still,
    Paused,
}

/// The pause decision. Locked, dark, full screen or saving battery:
/// paused, the overlay hides. Reduced motion alone: still, the piles
/// and caps stay and nothing moves. Anything paused beats still.
pub fn decide(c: &Conditions) -> RunState {
    if c.fullscreen || c.battery_saver || c.locked || c.display_off {
        RunState::Paused
    } else if c.reduced_motion {
        RunState::Still
    } else {
        RunState::Run
    }
}

/// A rough memory estimate for the log and the settings page, in
/// bytes: each particle is one compositor visual with two or three
/// animations on it, the still decorations are a few small painted
/// surfaces per screen, and the sprites are shared. It is an estimate
/// of our own objects, not a measurement; the compositor's own
/// bookkeeping on the graphics card is not ours to count from here.
pub fn estimated_memory(particles_per_screen: usize, screens: usize) -> usize {
    estimated_bytes(None, Quality::Full, 1.0, particles_per_screen, screens)
}

/// Estimated own memory: particle visuals and their animations, plus
/// the painted surfaces at the capped paint scale (two corners, the
/// spring/autumn segments over them, summer's sun and orbs, the
/// shared sprite variants), four bytes a pixel. An estimate of our
/// objects, not a measurement of the compositor.
pub fn estimated_bytes(season: Option<Season>, quality: Quality, scale: f32, particles_per_screen: usize, screens: usize) -> usize {
    let ps = paint_scale(scale, quality) as f64;
    let px = |w: f64, h: f64| (w * h * ps * ps * 4.0) as usize;
    let mut still = px(460.0, 170.0) * 2 + quality.sprite_variants() * px(36.0, 36.0);
    match season {
        Some(Season::Spring | Season::Autumn) => still += px(460.0 + 6.0 * 16.0, 170.0) * 2,
        Some(Season::Summer) => still += px(680.0, 680.0) + px(560.0, 420.0),
        Some(Season::Winter) => still += px(150.0, 196.0),
        None => {}
    }
    screens.max(1) * (particles_per_screen.min(POOL_CAP) * 1024 + still)
}

// ---------------------------------------------------------------------
// The winter art model: procedural shapes and the cursor's trail.
// Everything is a pure function of position, seed and time, so the
// shell paints the same snow the tests describe, at any DPI, and no
// picture file is ever loaded.

/// A deterministic 0..1 hash, the seed of every irregular shape.
pub fn hash01(seed: u32) -> f32 {
    let mut x = seed.wrapping_mul(0x9E3779B1);
    x ^= x >> 15;
    x = x.wrapping_mul(0x85EBCA6B);
    x ^= x >> 13;
    (x % 100_000) as f32 / 100_000.0
}

/// Smooth 1-D value noise in 0..1: irregular, never repeating at any
/// period the eye can find, and the same at every DPI because it is
/// evaluated in interface units, not pixels.
pub fn noise1(x: f32, seed: u32) -> f32 {
    let xi = x.floor();
    let f = x - xi;
    let u = f * f * (3.0 - 2.0 * f);
    let a = hash01(seed ^ (xi as i32 as u32).wrapping_mul(0x27D4EB2D));
    let b = hash01(seed ^ ((xi as i32 + 1) as u32).wrapping_mul(0x27D4EB2D));
    a + (b - a) * u
}

/// Layered noise: broad swells with finer unevenness on top.
pub fn fbm1(x: f32, seed: u32) -> f32 {
    // Five octaves, each turned and offset so no octave's lattice
    // lines up with another's: broad swells, drift shoulders, wind
    // crust, grain, and a whisper of sparkle-scale unevenness.
    0.38 * noise1(x, seed)
        + 0.26 * noise1(x * 2.13 + 13.1, seed ^ 0x51F7)
        + 0.18 * noise1(x * 4.71 + 7.7, seed ^ 0xA53A)
        + 0.11 * noise1(x * 9.83 + 3.9, seed ^ 0x3C6E)
        + 0.07 * noise1(x * 21.7 + 17.3, seed ^ 0x9E37)
}

/// Ridged noise 0..1: sharp crests where the noise crosses its
/// middle, the way wind packs snow into sastrugi ridges.
pub fn ridged1(x: f32, seed: u32) -> f32 {
    let n = fbm1(x, seed);
    (1.0 - (2.0 * n - 1.0).abs()).powf(1.6)
}

/// Smooth 2-D value noise in 0..1 for surface texture: grain and
/// shading variation across a drift or cap, evaluated in interface
/// units so it stays sharp at every DPI.
pub fn noise2(x: f32, y: f32, seed: u32) -> f32 {
    let (xi, yi) = (x.floor(), y.floor());
    let (fx, fy) = (x - xi, y - yi);
    let (u, v) = (fx * fx * (3.0 - 2.0 * fx), fy * fy * (3.0 - 2.0 * fy));
    let at = |dx: i32, dy: i32| hash01(seed ^ ((xi as i32 + dx) as u32).wrapping_mul(0x27D4EB2D) ^ ((yi as i32 + dy) as u32).wrapping_mul(0x165667B1));
    let (a, b, c, d) = (at(0, 0), at(1, 0), at(0, 1), at(1, 1));
    a + (b - a) * u + (c - a) * v + (a - b - c + d) * u * v
}

/// Layered 2-D noise: broad light pooling with fine grain on top.
pub fn fbm2(x: f32, y: f32, seed: u32) -> f32 {
    0.45 * noise2(x, y, seed)
        + 0.30 * noise2(x * 2.31 + 9.2, y * 2.31 + 4.7, seed ^ 0x51F7)
        + 0.16 * noise2(x * 5.17 + 3.1, y * 5.17 + 11.9, seed ^ 0xA53A)
        + 0.09 * noise2(x * 11.3 + 7.3, y * 11.3 + 1.7, seed ^ 0x3C6E)
}

/// How light sits in snow at a point: `warm` is the sunlit share
/// (crests and high ground catch warm light), `glow` is the blue
/// subsurface translucency that fills shadowed snow from inside.
/// Both 0..1; the shell mixes its palette by them, so every snow
/// surface shares one colour grade.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SnowLight {
    pub warm: f32,
    pub glow: f32,
    pub grain: f32,
}

pub fn snow_light(x: f32, y: f32, height_share: f32, seed: u32) -> SnowLight {
    let pool = fbm2(x / 90.0, y / 90.0, seed);
    let grain = fbm2(x / 7.0, y / 7.0, seed ^ 0xBEEF);
    let h = height_share.clamp(0.0, 1.0);
    SnowLight {
        warm: (h * 0.75 + pool * 0.45 - 0.12).clamp(0.0, 1.0),
        // Translucency is strongest just under a lit crest, where
        // light enters and scatters: mid heights, pooled hollows.
        glow: ((1.0 - (h - 0.45).abs() * 1.8) * (0.45 + 0.55 * pool)).clamp(0.0, 1.0),
        grain,
    }
}

/// One sparkle glint: where it sits, its strength, and the phase of
/// its twinkle, so glints breathe out of step like real snow.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Glint {
    pub u: f32,
    pub share: f32,
    pub strength: f32,
    pub phase: f32,
    pub period_secs: f32,
}

pub fn glints(seed: u32, count: usize) -> Vec<Glint> {
    (0..count)
        .map(|i| {
            let s = seed ^ (i as u32).wrapping_mul(0x9E37);
            Glint { u: hash01(s ^ 1).powf(1.35), share: 0.2 + 0.75 * hash01(s ^ 2), strength: 0.35 + 0.65 * hash01(s ^ 3), phase: hash01(s ^ 4), period_secs: 2.6 + hash01(s ^ 5) * 3.8 }
        })
        .collect()
}

/// A glint's brightness at a moment: mostly dark, a brief flash as
/// the crystal catches the light, never a steady dot.
pub fn glint_brightness(g: &Glint, t_secs: f32) -> f32 {
    if !t_secs.is_finite() {
        return 0.0;
    }
    let cycle = (t_secs / g.period_secs + g.phase).fract();
    let flash = (-((cycle - 0.5) * 6.0).powi(2)).exp();
    g.strength * flash
}

/// One wind-carved ripple (sastrugi) on a drift: a curved ridge
/// line the shell strokes along the slope.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ripple {
    pub u: f32,
    pub share: f32,
    pub len: f32,
    pub bow: f32,
    pub strength: f32,
}

pub fn ripples(seed: u32, count: usize) -> Vec<Ripple> {
    (0..count)
        .map(|i| {
            let s = seed ^ (i as u32).wrapping_mul(0x85EB);
            Ripple { u: 0.04 + hash01(s ^ 1) * 0.72, share: 0.18 + hash01(s ^ 2) * 0.62, len: 22.0 + hash01(s ^ 3) * 52.0, bow: (hash01(s ^ 4) - 0.5) * 14.0, strength: 0.3 + hash01(s ^ 5) * 0.7 }
        })
        .collect()
}

/// Icicle hints under a cap's edge: seeded x shares and lengths,
/// always short enough to stay in the island's top strip and clear
/// of its words.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drip {
    pub u: f32,
    pub len: f32,
    pub width: f32,
}

pub fn cap_drips(seed: u32, w: f32, quality: Quality) -> Vec<Drip> {
    if w < 60.0 {
        return vec![];
    }
    let count = match quality {
        Quality::Full => ((w / 46.0) as usize).clamp(2, 14),
        Quality::Lite => ((w / 90.0) as usize).clamp(1, 6),
    };
    (0..count)
        .filter_map(|i| {
            let s = seed ^ (i as u32).wrapping_mul(0x27D4);
            // Only some spots grow one; irregular spacing.
            if hash01(s ^ 9) < 0.3 {
                return None;
            }
            Some(Drip { u: 0.06 + hash01(s ^ 1) * 0.88, len: 2.2 + hash01(s ^ 2) * 3.6, width: 1.1 + hash01(s ^ 3) * 1.3 })
        })
        .collect()
}

/// What kind of falling snow a sprite is, by depth: far snow is a
/// soft blur, near snow is a detailed crystal, and the nearest few
/// are big out-of-focus bokeh discs drifting past the camera.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlakeKind {
    FarSoft,
    MidDot,
    Crystal,
    Bokeh,
}

pub fn flake_kind(layer: usize, seed: u32, quality: Quality) -> FlakeKind {
    match layer.min(LAYERS - 1) {
        0 => FlakeKind::FarSoft,
        1 => {
            if quality == Quality::Full && hash01(seed ^ 0xC0FFEE) > 0.72 {
                FlakeKind::Crystal
            } else {
                FlakeKind::MidDot
            }
        }
        _ => {
            if quality == Quality::Full && hash01(seed ^ 0xB0CE) > 0.78 {
                FlakeKind::Bokeh
            } else if quality == Quality::Full {
                FlakeKind::Crystal
            } else {
                FlakeKind::MidDot
            }
        }
    }
}

/// A gust streak: blown snow drawn out sideways while a gust lasts.
/// Strength follows the gust curve, so streaks only appear when the
/// wind actually picks up.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Streak {
    pub y_share: f32,
    pub len: f32,
    pub strength: f32,
    pub phase: f32,
}

pub fn streaks(seed: u32, count: usize, quality: Quality) -> Vec<Streak> {
    if quality == Quality::Lite {
        return vec![];
    }
    (0..count.min(14))
        .map(|i| {
            let s = seed ^ (i as u32).wrapping_mul(0x1656);
            Streak { y_share: hash01(s ^ 1), len: 46.0 + hash01(s ^ 2) * 90.0, strength: 0.25 + hash01(s ^ 3) * 0.55, phase: hash01(s ^ 4) }
        })
        .collect()
}

pub fn streak_strength(streak: &Streak, t_secs: f32) -> f32 {
    let g = gust(t_secs + streak.phase * 31.0).abs();
    streak.strength * ((g - 0.35) / 0.65).clamp(0.0, 1.0)
}

/// Wind at a moment, -1..1: slow gusts, never a steady push. The
/// compositor keyframes sample this, so falling snow leans into a
/// gust and settles again without any per-frame work.
pub fn gust(t_secs: f32) -> f32 {
    if !t_secs.is_finite() {
        return 0.0;
    }
    let t = t_secs;
    (0.55 * (t * 0.11).sin() + 0.30 * (t * 0.23 + 1.7).sin() + 0.15 * (t * 0.53 + 4.1).sin()).clamp(-1.0, 1.0)
}

/// How far a layer leans sideways at a moment, in units: near snow
/// is carried furthest, far snow barely notices.
pub fn gust_offset(layer: usize, t_secs: f32) -> f32 {
    gust(t_secs) * [4.0, 9.0, 16.0][layer.min(LAYERS - 1)]
}

/// One falling flake's own look, from its seed: size and speed
/// shares inside its layer's range, a tint share between the layer's
/// colours, a starting angle and how soft its edge is. Twelve
/// painted variants cover the pool; these shares keep neighbours
/// from ever looking stamped out.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlakeLook {
    pub size_share: f32,
    pub speed_share: f32,
    pub tint_share: f32,
    pub angle_deg: f32,
    pub softness: f32,
    pub variant: usize,
}

pub fn flake_look(seed: u32, quality: Quality) -> FlakeLook {
    FlakeLook {
        size_share: hash01(seed ^ 0x11),
        speed_share: hash01(seed ^ 0x22),
        tint_share: hash01(seed ^ 0x33),
        angle_deg: hash01(seed ^ 0x44) * 360.0,
        softness: hash01(seed ^ 0x55),
        variant: (hash01(seed ^ 0x66) * quality.sprite_variants() as f32) as usize % quality.sprite_variants(),
    }
}

/// The deepest snow an island cap may reach, in units. The island
/// is 40 units tall and its words and buttons stand in the middle;
/// the cap lives in the top strip and can never reach them.
pub const CAP_MAX_DEPTH: f32 = 9.0;

/// Snow depth on an island cap at `x` units from its left edge, for
/// an island `w` wide, `growth` 0..1 of the season's settling.
/// Uneven along the top, tapering where the island rounds away at
/// the ends, so the cap follows the island's own shape.
pub fn cap_depth(x: f32, w: f32, seed: u32, growth: f32) -> f32 {
    if w <= 0.0 || !x.is_finite() {
        return 0.0;
    }
    let u = (x / w).clamp(0.0, 1.0);
    // Rounded ends: full depth only away from the corners.
    let end = ((u.min(1.0 - u) * w) / 22.0).clamp(0.0, 1.0);
    let taper = end * end * (3.0 - 2.0 * end);
    let uneven = 0.42 + 1.0 * fbm1(x / 34.0, seed) + 0.12 * ridged1(x / 57.0, seed ^ 0xA53A);
    CAP_MAX_DEPTH * growth.clamp(0.0, 1.0) * taper * uneven.min(1.15)
}

/// Height of a corner drift at `u` 0..1 from the corner into the
/// screen, `growth` 0..1: a natural slope, steep at the corner,
/// feathering out, with uneven mounds along it. In units.
pub fn drift_height(u: f32, seed: u32, growth: f32) -> f32 {
    let u = u.clamp(0.0, 1.0);
    let slope = (1.0 - u).powf(1.6);
    let mounds = 0.58 + 0.85 * fbm1(u * 5.2, seed) + 0.18 * ridged1(u * 3.1 + 0.7, seed ^ 0x51F7);
    118.0 * growth.clamp(0.0, 1.0) * slope * mounds
}

/// Sparkle points on a drift: seeded positions that catch the light.
/// Returns (u across, height share, strength); the shell twinkles a
/// few of them slowly. Lite quality asks for none.
pub fn sparkles(seed: u32, count: usize) -> Vec<(f32, f32, f32)> {
    (0..count)
        .map(|i| {
            let s = seed ^ (i as u32).wrapping_mul(0x9E37);
            (hash01(s ^ 1).powf(1.4), 0.25 + 0.7 * hash01(s ^ 2), 0.35 + 0.65 * hash01(s ^ 3))
        })
        .collect()
}

/// A strip of settled snow the cursor can cut through: `bins`
/// columns across a width, each holding how much of its full depth
/// is present (1 = untouched). Cutting lowers the columns under the
/// cursor; the gap refills slowly, as fresh snow settles. Pure and
/// bounded: a fixed number of columns, no allocation after making.
#[derive(Clone, Debug, PartialEq)]
pub struct SnowField {
    pub bins: Vec<f32>,
    /// Fresh-powder share per column: refilled snow is lighter and
    /// bluer than settled snow, and ages back over a minute or so.
    pub fresh: Vec<f32>,
}

impl SnowField {
    pub fn new(bins: usize) -> Self {
        SnowField { bins: vec![1.0; bins.clamp(8, 256)], fresh: vec![0.0; bins.clamp(8, 256)] }
    }
    /// Depth share at `u` 0..1 across the strip, smoothed between
    /// columns so a cut has soft walls, not steps.
    pub fn at(&self, u: f32) -> f32 {
        let n = self.bins.len();
        let x = u.clamp(0.0, 1.0) * (n - 1) as f32;
        let i = x.floor() as usize;
        let f = x - i as f32;
        let a = self.bins[i];
        let b = self.bins[(i + 1).min(n - 1)];
        a + (b - a) * f
    }
    /// Fresh-powder share at `u`, smoothed like the depth.
    pub fn fresh_at(&self, u: f32) -> f32 {
        let n = self.fresh.len();
        let x = u.clamp(0.0, 1.0) * (n - 1) as f32;
        let i = x.floor() as usize;
        let f = x - i as f32;
        let a = self.fresh[i];
        let b = self.fresh[(i + 1).min(n - 1)];
        a + (b - a) * f
    }
    /// How crumbly the cut edge is at `u`: steep depth change means
    /// a fresh wall that sheds grains.
    pub fn edge_at(&self, u: f32) -> f32 {
        let d = 0.012;
        ((self.at((u + d).min(1.0)) - self.at((u - d).max(0.0))).abs() * 2.4).clamp(0.0, 1.0)
    }
    /// The cursor passes at `u`, `radius` of the strip's width,
    /// `strength` 0..1 of the depth taken. Returns how much snow
    /// came away (0..1 across the cut), which the shell turns into
    /// falling clumps. Already-bare snow gives nothing more.
    pub fn cut(&mut self, u: f32, radius: f32, strength: f32) -> f32 {
        let n = self.bins.len();
        let centre = u.clamp(0.0, 1.0) * (n - 1) as f32;
        let r = (radius.clamp(0.001, 0.5) * n as f32).max(0.6);
        let mut taken = 0.0;
        for (i, bin) in self.bins.iter_mut().enumerate() {
            let d = (i as f32 - centre).abs() / r;
            if d >= 1.0 {
                continue;
            }
            // A soft round brush: deepest in the middle.
            let bite = strength.clamp(0.0, 1.0) * (1.0 - d * d);
            let before = *bin;
            *bin = (*bin - bite).clamp(0.0, 1.0);
            taken += before - *bin;
        }
        (taken / (2.0 * r)).clamp(0.0, 1.0)
    }
    /// Fresh snow settles: every column climbs back toward full at
    /// `rate` of the missing depth per second. Returns true while
    /// any gap is still visibly open, so the shell can sleep the
    /// moment the strip is whole again.
    pub fn refill(&mut self, dt_secs: f32, rate: f32) -> bool {
        if !dt_secs.is_finite() || dt_secs <= 0.0 {
            return self.open();
        }
        let k = 1.0 - (-rate.max(0.0) * dt_secs).exp();
        let age = (-dt_secs / 75.0).exp();
        for (bin, fresh) in self.bins.iter_mut().zip(self.fresh.iter_mut()) {
            let gained = (1.0 - *bin) * k;
            *bin += gained;
            // New snow lands fresh; old fresh snow settles and dims.
            *fresh = (*fresh * age + gained * 2.2).clamp(0.0, 1.0);
            if *bin > 0.995 {
                *bin = 1.0;
            }
        }
        self.open() || self.fresh.iter().any(|f| *f > 0.04)
    }
    pub fn open(&self) -> bool {
        self.bins.iter().any(|b| *b < 0.995)
    }
    pub fn reset(&mut self) {
        self.bins.iter_mut().for_each(|b| *b = 1.0);
        self.fresh.iter_mut().for_each(|f| *f = 0.0);
    }
}

/// One clump of snow knocked loose by the cursor. The shell hands
/// these to the compositor as keyframes sampled from this motion;
/// the model itself is plain gravity with a soft landing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Clump {
    pub x: f32,
    pub y: f32,
    pub vx: f32,
    pub vy: f32,
    pub radius: f32,
    pub angle_deg: f32,
    pub spin_deg: f32,
    /// 0 = shadowed blue, 1 = warm lit crest; picks its sprite.
    pub shade: f32,
}

impl Clump {
    /// Where the clump is `t` seconds after it broke away, falling
    /// to `floor_y` and resting there. Gravity in units/s^2.
    pub fn at(&self, t: f32, floor_y: f32) -> (f32, f32, f32) {
        const G: f32 = 620.0;
        let t = t.max(0.0);
        let y = self.y + self.vy * t + 0.5 * G * t * t;
        let landed = y >= floor_y - self.radius;
        let y = if landed { floor_y - self.radius } else { y };
        // Sideways drift eases out as it falls and stops on landing.
        let drift = self.vx * (1.0 - (-2.2 * t).exp()) / 2.2;
        let angle = if landed { self.angle_deg + self.spin_deg * self.land_time(floor_y) } else { self.angle_deg + self.spin_deg * t };
        (self.x + drift, y, angle)
    }
    /// Seconds until it reaches the floor.
    pub fn land_time(&self, floor_y: f32) -> f32 {
        const G: f32 = 620.0;
        let drop = (floor_y - self.radius - self.y).max(0.0);
        // Solve 0.5 g t^2 + vy t - drop = 0 for the positive root.
        let disc = self.vy * self.vy + 2.0 * G * drop;
        ((-self.vy + disc.sqrt()) / G).clamp(0.05, 3.0)
    }
}

/// The clumps a cut throws off: count follows how much snow came
/// away and the quality (Lite throws a handful, Full a small burst),
/// each seeded so no two bursts repeat.
pub fn clumps_for(taken: f32, x: f32, y: f32, seed: u32, quality: Quality) -> Vec<Clump> {
    if taken <= 0.02 {
        return vec![];
    }
    let most = match quality {
        Quality::Full => 14,
        Quality::Lite => 5,
    };
    let n = ((taken * most as f32).round() as usize).clamp(1, most);
    (0..n)
        .map(|i| {
            let s = seed ^ (i as u32).wrapping_mul(0x85EB);
            Clump {
                x: x + (hash01(s ^ 1) - 0.5) * 26.0,
                y: y + (hash01(s ^ 2) - 0.5) * 6.0,
                vx: (hash01(s ^ 3) - 0.5) * 90.0,
                vy: -14.0 - hash01(s ^ 4) * 38.0,
                radius: 1.6 + hash01(s ^ 5) * 3.4,
                angle_deg: hash01(s ^ 6) * 360.0,
                spin_deg: (hash01(s ^ 7) - 0.5) * 260.0,
                shade: hash01(s ^ 8),
            }
        })
        .collect()
}

/// Fine crumble grains shed from a cut edge: smaller and more
/// numerous than clumps, short-lived, capped hard.
pub fn crumble_for(taken: f32, x: f32, y: f32, seed: u32, quality: Quality) -> Vec<Clump> {
    if taken <= 0.02 || quality == Quality::Lite {
        return vec![];
    }
    let n = ((taken * 22.0).round() as usize).clamp(2, 22);
    (0..n)
        .map(|i| {
            let s = seed ^ (i as u32).wrapping_mul(0x3C6E);
            Clump {
                x: x + (hash01(s ^ 1) - 0.5) * 40.0,
                y: y + (hash01(s ^ 2) - 0.5) * 8.0,
                vx: (hash01(s ^ 3) - 0.5) * 130.0,
                vy: -6.0 - hash01(s ^ 4) * 30.0,
                radius: 0.6 + hash01(s ^ 5) * 1.3,
                angle_deg: hash01(s ^ 6) * 360.0,
                spin_deg: (hash01(s ^ 7) - 0.5) * 420.0,
                shade: hash01(s ^ 8),
            }
        })
        .collect()
}

// ---------------------------------------------------------------------
// The spring, summer and autumn art model: the same procedural,
// seeded, DPI-independent approach as winter. The shell paints these
// once into GPU surfaces; after that the compositor moves whole
// segments, so thousands of grass blades cost no per-blade CPU work.

/// One grass blade: where it roots (share across the corner strip),
/// how tall, which way it leans, its width, its tint share between
/// root-dark and sunlit green, and its sway phase. Depth 0 is the
/// back row (shorter, darker), 2 the front (taller, lit).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GrassBlade {
    pub u: f32,
    pub height: f32,
    pub lean: f32,
    pub width: f32,
    pub tint: f32,
    pub phase: f32,
    pub depth: usize,
}

/// How many blades one corner strip carries. Full quality is
/// thousands per corner, painted once; Lite keeps the look thinner.
pub fn grass_count(width: f32, quality: Quality) -> usize {
    let per = match quality {
        Quality::Full => 6.0,
        Quality::Lite => 2.2,
    };
    ((width.max(0.0) * per) as usize).clamp(0, 3200)
}

pub fn grass_blades(seed: u32, width: f32, quality: Quality) -> Vec<GrassBlade> {
    let n = grass_count(width, quality);
    (0..n)
        .map(|i| {
            let s = seed ^ (i as u32).wrapping_mul(0x9E3779B1);
            // Roots cluster toward the corner and in tufts: a power
            // curve plus noise clumping, never an even comb.
            let u = (hash01(s ^ 1).powf(1.25) * 0.92 + noise1(i as f32 * 0.013, seed) * 0.08).clamp(0.0, 1.0);
            let depth = match hash01(s ^ 2) {
                x if x < 0.42 => 0,
                x if x < 0.78 => 1,
                _ => 2,
            };
            // Taller near the corner, feathering into the screen.
            let corner = 1.0 - u * 0.55;
            let height = (16.0 + hash01(s ^ 3).powf(1.4) * 46.0) * corner * [0.72, 0.9, 1.08][depth];
            GrassBlade {
                u,
                height,
                lean: (hash01(s ^ 4) - 0.42) * 15.0 + gust(hash01(s ^ 5) * 40.0) * 3.0,
                width: 0.9 + hash01(s ^ 6) * 1.1,
                tint: (hash01(s ^ 7) * 0.75 + depth as f32 * 0.14).clamp(0.0, 1.0),
                phase: hash01(s ^ 8),
                depth,
            }
        })
        .collect()
}

/// How far grass bends away from a cursor `dx` units to its side:
/// strongest at the cursor, gone by 90 units, always away.
pub fn grass_bend(dx: f32) -> f32 {
    if !dx.is_finite() {
        return 0.0;
    }
    let away = if dx < 0.0 { 1.0 } else { -1.0 };
    away * 16.0 * (-(dx / 42.0).powi(2)).exp()
}

/// One spring flower: position share, stem height, petal count and
/// size, colour share, and how open it is. Petals are drawn as real
/// overlapping petals by the shell, not dots.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flower {
    pub u: f32,
    pub stem: f32,
    pub petals: usize,
    pub size: f32,
    pub tint: f32,
    pub open: f32,
    pub phase: f32,
}

pub fn flowers(seed: u32, width: f32, quality: Quality) -> Vec<Flower> {
    let n = match quality {
        Quality::Full => ((width / 15.0) as usize).clamp(4, 34),
        Quality::Lite => ((width / 30.0) as usize).clamp(3, 16),
    };
    (0..n)
        .map(|i| {
            let s = seed ^ (i as u32).wrapping_mul(0x85EBCA6B);
            Flower {
                u: (hash01(s ^ 1).powf(1.2) * 0.94).clamp(0.0, 1.0),
                stem: 22.0 + hash01(s ^ 2) * 38.0,
                petals: 5 + (hash01(s ^ 3) * 4.0) as usize,
                size: 4.2 + hash01(s ^ 4) * 4.6,
                tint: hash01(s ^ 5),
                open: 0.55 + hash01(s ^ 6) * 0.45,
                phase: hash01(s ^ 7),
            }
        })
        .collect()
}

/// One falling leaf's look: shape family (0 maple, 1 oak, 2 oval,
/// 3 birch), colour share across the autumn palette, curl, vein
/// count and tumble rate. Variants share painted sprites; these
/// shares keep neighbours from looking stamped out.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LeafLook {
    pub shape: usize,
    pub tint: f32,
    pub curl: f32,
    pub veins: usize,
    pub tumble: f32,
    pub variant: usize,
}

pub fn leaf_look(seed: u32, quality: Quality) -> LeafLook {
    LeafLook {
        shape: (hash01(seed ^ 0xA1) * 4.0) as usize % 4,
        tint: hash01(seed ^ 0xA2),
        curl: hash01(seed ^ 0xA3),
        veins: 3 + (hash01(seed ^ 0xA4) * 4.0) as usize,
        tumble: 0.6 + hash01(seed ^ 0xA5) * 1.1,
        variant: (hash01(seed ^ 0xA6) * quality.sprite_variants() as f32) as usize % quality.sprite_variants(),
    }
}

/// Leaves a cursor scattering through an autumn pile throws up:
/// reuse the gravity clump model, lighter and more fluttery.
pub fn scattered_leaves(strength: f32, x: f32, y: f32, seed: u32, quality: Quality) -> Vec<Clump> {
    if strength <= 0.02 {
        return vec![];
    }
    let most = match quality {
        Quality::Full => 16,
        Quality::Lite => 6,
    };
    let n = ((strength.clamp(0.0, 1.0) * most as f32).round() as usize).clamp(1, most);
    (0..n)
        .map(|i| {
            let s = seed ^ (i as u32).wrapping_mul(0x27D4EB2D);
            Clump {
                x: x + (hash01(s ^ 1) - 0.5) * 54.0,
                y: y + (hash01(s ^ 2) - 0.5) * 10.0,
                vx: (hash01(s ^ 3) - 0.5) * 170.0,
                vy: -46.0 - hash01(s ^ 4) * 78.0,
                radius: 3.2 + hash01(s ^ 5) * 4.4,
                angle_deg: hash01(s ^ 6) * 360.0,
                spin_deg: (hash01(s ^ 7) - 0.5) * 640.0,
                shade: hash01(s ^ 8),
            }
        })
        .collect()
}

/// One sun ray: angle, angular width, length share and strength.
/// Irregular on purpose; the shell layers soft copies so no ray
/// ever has a hard edge.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SunRay {
    pub angle: f32,
    pub width: f32,
    pub len: f32,
    pub strength: f32,
}

pub fn sun_rays(seed: u32, quality: Quality) -> Vec<SunRay> {
    let n = match quality {
        Quality::Full => 14,
        Quality::Lite => 8,
    };
    (0..n)
        .map(|i| {
            let s = seed ^ (i as u32).wrapping_mul(0x165667B1);
            SunRay {
                angle: i as f32 * std::f32::consts::TAU / n as f32 + (hash01(s ^ 1) - 0.5) * 0.24,
                width: 0.035 + hash01(s ^ 2) * 0.075,
                len: 0.55 + hash01(s ^ 3) * 0.45,
                strength: 0.3 + hash01(s ^ 4) * 0.7,
            }
        })
        .collect()
}

/// A firefly's glow at a moment: a slow breathing pulse with a
/// bright crest and a long dim rest, never a steady lamp.
pub fn firefly_glow(phase: f32, t_secs: f32) -> f32 {
    if !t_secs.is_finite() {
        return 0.0;
    }
    let cycle = (t_secs / 3.4 + phase).fract();
    let crest = (-((cycle - 0.32) * 3.4).powi(2)).exp();
    (0.08 + 0.92 * crest).clamp(0.0, 1.0)
}

/// One pebble or shell resting in summer sand.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pebble {
    pub u: f32,
    pub share: f32,
    pub size: f32,
    pub tint: f32,
    pub shell: bool,
    pub angle: f32,
}

pub fn pebbles(seed: u32, width: f32, quality: Quality) -> Vec<Pebble> {
    let n = match quality {
        Quality::Full => ((width / 13.0) as usize).clamp(6, 40),
        Quality::Lite => ((width / 26.0) as usize).clamp(4, 20),
    };
    (0..n)
        .map(|i| {
            let s = seed ^ (i as u32).wrapping_mul(0x9E3779B1);
            Pebble {
                u: hash01(s ^ 1).powf(1.15),
                share: hash01(s ^ 2),
                size: 2.4 + hash01(s ^ 3).powf(1.6) * 8.5,
                tint: hash01(s ^ 4),
                shell: hash01(s ^ 5) > 0.68,
                angle: hash01(s ^ 6) * std::f32::consts::TAU,
            }
        })
        .collect()
}

/// Height of a spring/autumn corner mound at `u` from the corner:
/// the same natural slope family as winter drifts, lower and
/// broader, with uneven mounds. In units.
pub fn mound_height(u: f32, seed: u32, growth: f32) -> f32 {
    let u = u.clamp(0.0, 1.0);
    let slope = (1.0 - u).powf(1.35);
    let mounds = 0.52 + 0.8 * fbm1(u * 4.6, seed) + 0.16 * ridged1(u * 2.7 + 0.4, seed ^ 0x51F7);
    86.0 * growth.clamp(0.0, 1.0) * slope * mounds
}

/// What the visuals cost, counted before they are built: the numbers
/// the log and Settings report, and the budget they are held to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VisualCost {
    pub particles: usize,
    pub sprite_variants: usize,
    pub still_surfaces: usize,
    pub estimated_bytes: usize,
}

pub fn visual_cost(intensity: Intensity, quality: Quality, w: i32, h: i32, screens: usize) -> VisualCost {
    let particles = total(counts_for_quality(intensity, quality, w, h));
    VisualCost { particles, sprite_variants: quality.sprite_variants(), still_surfaces: screens * 6, estimated_bytes: estimated_bytes(None, quality, 1.0, particles, screens.max(1)) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn signal(temp_c: f32, sky: Sky, wind_kmh: f32) -> WeatherSignal {
        WeatherSignal { temp_c, sky, wind_kmh }
    }

    #[test]
    fn the_date_decides_in_both_hemispheres() {
        use Hemisphere::*;
        use Season::*;
        // North, every month, boundaries included.
        let north = [Winter, Winter, Spring, Spring, Spring, Summer, Summer, Summer, Autumn, Autumn, Autumn, Winter];
        for (i, want) in north.iter().enumerate() {
            assert_eq!(date_season(i as u8 + 1, North), *want, "north month {}", i + 1);
        }
        // South is the same year turned half way round.
        let south = [Summer, Summer, Autumn, Autumn, Autumn, Winter, Winter, Winter, Spring, Spring, Spring, Summer];
        for (i, want) in south.iter().enumerate() {
            assert_eq!(date_season(i as u8 + 1, South), *want, "south month {}", i + 1);
        }
        // The boundary months by name: February is winter, March spring.
        assert_eq!((date_season(2, North), date_season(3, North)), (Winter, Spring));
        assert_eq!((date_season(8, South), date_season(9, South)), (Winter, Spring));
        // A month that cannot exist is held, not trusted.
        assert_eq!(date_season(0, North), Winter);
        assert_eq!(date_season(13, North), Winter);
    }

    #[test]
    fn normal_is_nothing_and_manual_overrides() {
        for month in 1..=12 {
            assert_eq!(resolved_season(Mode::Normal, month, Hemisphere::North), None);
            assert_eq!(resolved_season(Mode::Winter, month, Hemisphere::South), Some(Season::Winter));
        }
        assert_eq!(resolved_season(Mode::Auto, 12, Hemisphere::North), Some(Season::Winter));
        assert_eq!(resolved_season(Mode::Auto, 12, Hemisphere::South), Some(Season::Summer));
        // Even snow in July cannot move a manual pick, or Normal.
        let snow = signal(-2.0, Sky::Snow, 10.0);
        assert_eq!(resolved(Mode::Summer, 7, Hemisphere::North, Some(&snow)).season, Some(Season::Summer));
        assert_eq!(resolved(Mode::Normal, 7, Hemisphere::North, Some(&snow)).season, None);
        assert_eq!(resolved(Mode::Spring, 1, Hemisphere::North, Some(&snow)).reason, Reason::Manual);
    }

    #[test]
    fn strong_weather_wins_and_weak_weather_falls_back_to_the_date() {
        use Hemisphere::North;
        // Snow reported in July is winter, and says why.
        let d = resolved(Mode::Auto, 7, North, Some(&signal(1.0, Sky::Snow, 5.0)));
        assert_eq!((d.season, d.reason), (Some(Season::Winter), Reason::SnowReported));
        // Freezing in April is winter; the boundary is 3 degrees.
        assert_eq!(resolved(Mode::Auto, 4, North, Some(&signal(0.0, Sky::Clear, 0.0))).season, Some(Season::Winter));
        assert_eq!(resolved(Mode::Auto, 4, North, Some(&signal(3.0, Sky::Cloudy, 0.0))).season, Some(Season::Winter));
        assert_eq!(resolved(Mode::Auto, 4, North, Some(&signal(3.5, Sky::Cloudy, 0.0))).reason, Reason::ByDate);
        // Heat: 31 clear is summer in December, 25 clear too, 25 in rain is not.
        let d = resolved(Mode::Auto, 12, North, Some(&signal(31.0, Sky::Clear, 5.0)));
        assert_eq!((d.season, d.reason), (Some(Season::Summer), Reason::Hot(31.0)));
        assert_eq!(resolved(Mode::Auto, 12, North, Some(&signal(25.0, Sky::Partly, 5.0))).reason, Reason::WarmClear(25.0));
        assert_eq!(resolved(Mode::Auto, 12, North, Some(&signal(25.0, Sky::Rain, 5.0))).reason, Reason::ByDate);
        assert_eq!(resolved(Mode::Auto, 12, North, Some(&signal(30.0, Sky::Rain, 5.0))).season, Some(Season::Summer));
        // Cool and windy is autumn in May; calm or warmer is not.
        let d = resolved(Mode::Auto, 5, North, Some(&signal(9.0, Sky::Cloudy, 34.0)));
        assert_eq!((d.season, d.reason), (Some(Season::Autumn), Reason::CoolWindy));
        assert_eq!(resolved(Mode::Auto, 5, North, Some(&signal(9.0, Sky::Cloudy, 27.0))).reason, Reason::ByDate);
        assert_eq!(resolved(Mode::Auto, 5, North, Some(&signal(13.0, Sky::Cloudy, 40.0))).reason, Reason::ByDate);
        // Mild spring rain and mild bright spring days confirm spring.
        assert_eq!(resolved(Mode::Auto, 4, North, Some(&signal(12.0, Sky::Rain, 10.0))).reason, Reason::MildRain);
        assert_eq!(resolved(Mode::Auto, 4, North, Some(&signal(18.0, Sky::Clear, 5.0))).reason, Reason::MildBright);
        // The same mild rain in October does not make it spring.
        let d = resolved(Mode::Auto, 10, North, Some(&signal(12.0, Sky::Rain, 10.0)));
        assert_eq!((d.season, d.reason), (Some(Season::Autumn), Reason::ByDate));
        // No weather at all (not set up, or not read yet): the date.
        let d = resolved(Mode::Auto, 10, North, None);
        assert_eq!((d.season, d.reason), (Some(Season::Autumn), Reason::ByDate));
        // A broken reading is no reading.
        assert_eq!(resolved(Mode::Auto, 10, North, Some(&signal(f32::NAN, Sky::Snow, 0.0))).reason, Reason::ByDate);
        // The south: snow in January (their summer) still wins.
        assert_eq!(resolved(Mode::Auto, 1, Hemisphere::South, Some(&signal(0.0, Sky::Snow, 5.0))).season, Some(Season::Winter));
        assert_eq!(resolved(Mode::Auto, 1, Hemisphere::South, None).season, Some(Season::Summer));
    }

    #[test]
    fn counts_rise_with_intensity_and_never_pass_the_pool() {
        let (l, m, h) = (layer_counts(Intensity::Light), layer_counts(Intensity::Medium), layer_counts(Intensity::Heavy));
        for layer in 0..LAYERS {
            assert!(l[layer] < m[layer] && m[layer] < h[layer], "layer {layer}");
        }
        assert!(total(h) <= POOL_CAP);
        // A wall of a screen is capped; a small one keeps some depth.
        for (w, hh) in [(800, 600), (1920, 1080), (3840, 2160), (7680, 4320), (1, 1)] {
            for i in Intensity::ALL {
                let c = counts_for(i, w, hh);
                assert!(total(c) <= POOL_CAP, "{w}x{hh} {i:?} {c:?}");
                assert!(c.iter().all(|n| *n >= 4));
            }
        }
        assert!(total(counts_for(Intensity::Heavy, 3840, 2160)) > total(counts_for(Intensity::Heavy, 1920, 1080)));
        // Near things are bigger, faster and plainer than far ones.
        for season in Season::ALL {
            let (far, near) = (particle_style(season, 0), particle_style(season, 2));
            assert!(near.size.0 > far.size.0 && near.speed.0 > far.speed.0 && near.opacity > far.opacity, "{season:?}");
        }
    }

    #[test]
    fn piles_grow_to_a_cap_and_stay_there() {
        for i in Intensity::ALL {
            assert_eq!(pile_scale(0.0, i), 0.55);
            assert!(pile_scale(600.0, i) > pile_scale(60.0, i));
            assert_eq!(pile_scale(60.0 * 60.0, i), 1.0);
            assert_eq!(pile_scale(7.0 * 24.0 * 3600.0, i), 1.0);
            assert_eq!(pile_scale(-5.0, i), 0.55);
            assert_eq!(pile_scale(f32::NAN, i), 0.55);
        }
        // Heavier weather piles up faster.
        assert!(pile_scale(600.0, Intensity::Heavy) > pile_scale(600.0, Intensity::Light));
    }

    #[test]
    fn the_pause_matrix() {
        let calm = Conditions::default();
        assert_eq!(decide(&calm), RunState::Run);
        assert_eq!(decide(&Conditions { reduced_motion: true, ..calm }), RunState::Still);
        for c in [
            Conditions { fullscreen: true, ..calm },
            Conditions { battery_saver: true, ..calm },
            Conditions { locked: true, ..calm },
            Conditions { display_off: true, ..calm },
            // Paused beats still when both speak.
            Conditions { fullscreen: true, reduced_motion: true, ..calm },
            Conditions { battery_saver: true, reduced_motion: true, ..calm },
        ] {
            assert_eq!(decide(&c), RunState::Paused, "{c:?}");
        }
    }

    #[test]
    fn fireflies_only_on_summer_evenings() {
        assert!(fireflies_on(Season::Summer, 19));
        assert!(fireflies_on(Season::Summer, 23));
        assert!(!fireflies_on(Season::Summer, 18));
        assert!(!fireflies_on(Season::Summer, 3));
        assert!(!fireflies_on(Season::Winter, 21));
    }

    #[test]
    fn the_default_is_normal_and_old_files_load() {
        let d = SeasonsCfg::default();
        assert_eq!((d.mode, d.hemisphere, d.intensity), (Mode::Normal, Hemisphere::North, Intensity::Medium));
        // A section with one key keeps the rest at their defaults.
        let c: SeasonsCfg = toml::from_str("mode = \"winter\"\n").unwrap();
        assert_eq!((c.mode, c.particles, c.snowman), (Mode::Winter, true, true));
        let c: SeasonsCfg = toml::from_str("mode = \"auto\"\nhemisphere = \"south\"\nintensity = \"heavy\"\nwhere = \"desktop\"\nparticles = false\n").unwrap();
        assert_eq!((c.mode, c.hemisphere, c.intensity, c.place, c.particles), (Mode::Auto, Hemisphere::South, Intensity::Heavy, Where::Desktop, false));
        // Written back under the same names.
        let text = toml::to_string_pretty(&c).unwrap();
        assert!(text.contains("where = \"desktop\""), "{text}");
        assert_eq!(toml::from_str::<SeasonsCfg>(&text).unwrap(), c);
    }

    #[test]
    fn the_memory_estimate_is_bounded_by_the_pool() {
        assert!(estimated_memory(10_000, 2) == estimated_memory(POOL_CAP, 2));
        assert!(estimated_memory(104, 1) < 1024 * 1024);
        assert!(estimated_memory(104, 2) > estimated_memory(104, 1));
    }
    #[test]
    fn lite_thins_every_layer_and_keeps_depth() {
        for i in Intensity::ALL {
            let full = counts_for_quality(i, Quality::Full, 1920, 1080);
            let lite = counts_for_quality(i, Quality::Lite, 1920, 1080);
            assert_eq!(full, counts_for(i, 1920, 1080));
            for layer in 0..LAYERS {
                assert!(lite[layer] >= 3 && lite[layer] < full[layer], "{i:?} layer {layer}");
            }
            assert!(total(lite) * 2 < total(full) + 8);
        }
        assert!(Quality::Lite.sprite_variants() < Quality::Full.sprite_variants());
        let c = SeasonsCfg::default();
        assert_eq!(c.quality, Quality::Full);
        let c: SeasonsCfg = toml::from_str("quality = \"lite\"\n").unwrap();
        assert_eq!(c.quality, Quality::Lite);
    }

    #[test]
    fn gusts_lean_and_settle_and_near_snow_moves_most() {
        let mut peak = 0.0f32;
        for i in 0..600 {
            let g = gust(i as f32 * 0.5);
            assert!((-1.0..=1.0).contains(&g));
            peak = peak.max(g.abs());
        }
        assert!(peak > 0.55, "gusts actually gust: {peak}");
        assert_eq!(gust(f32::NAN), 0.0);
        for t in [3.0, 17.0, 42.0] {
            assert!(gust_offset(2, t).abs() >= gust_offset(0, t).abs());
        }
    }

    #[test]
    fn flake_looks_vary_and_stay_in_range() {
        let mut variants = std::collections::HashSet::new();
        for seed in 0..200u32 {
            let look = flake_look(seed * 31 + 7, Quality::Full);
            assert!((0.0..1.0).contains(&look.size_share));
            assert!((0.0..360.0).contains(&look.angle_deg));
            variants.insert(look.variant);
        }
        assert!(variants.len() >= 7, "variants used: {}", variants.len());
        assert!(flake_look(5, Quality::Lite).variant < Quality::Lite.sprite_variants());
    }

    #[test]
    fn the_cap_is_uneven_tapered_and_never_reaches_the_words() {
        let (w, seed) = (320.0, 42u32);
        let depths: Vec<f32> = (0..=64).map(|i| cap_depth(w * i as f32 / 64.0, w, seed, 1.0)).collect();
        assert!(depths.iter().all(|d| *d <= CAP_MAX_DEPTH * 1.16));
        assert!(depths[0] < 0.6 && depths[64] < 0.6, "tapers at the rounded ends");
        let mid: Vec<f32> = depths[16..48].to_vec();
        let (lo, hi) = mid.iter().fold((f32::MAX, 0.0f32), |(lo, hi), d| (lo.min(*d), hi.max(*d)));
        assert!(hi - lo > 1.2, "uneven surface: {lo}..{hi}");
        // Growth: a fresh season wears less than a settled one.
        assert!(cap_depth(160.0, w, seed, 0.3) < cap_depth(160.0, w, seed, 1.0));
        assert_eq!(cap_depth(160.0, w, seed, 0.0), 0.0);
        // Different islands, different snow.
        assert_ne!(cap_depth(160.0, w, 1, 1.0), cap_depth(160.0, w, 2, 1.0));
    }

    #[test]
    fn drifts_slope_down_from_the_corner_with_mounds() {
        let hs: Vec<f32> = (0..=20).map(|i| drift_height(i as f32 / 20.0, 9, 1.0)).collect();
        assert!(hs[0] > 70.0 && hs[20] < 1.0);
        assert!(hs[2] > hs[14]);
        // Not a smooth ramp: the mounds break the line somewhere.
        let breaks = hs.windows(3).filter(|w| w[1] > w[0] + 0.5).count();
        assert!(breaks >= 1 || hs.windows(2).any(|w| (w[0] - w[1]).abs() > 14.0), "{hs:?}");
        assert!(drift_height(0.1, 9, 0.4) < drift_height(0.1, 9, 1.0));
        let sp = sparkles(3, 24);
        assert_eq!(sp.len(), 24);
        assert!(sp.iter().all(|(u, h, s)| (0.0..=1.0).contains(u) && *h > 0.0 && *s > 0.0));
    }

    #[test]
    fn the_cursor_cuts_a_trail_and_it_refills() {
        let mut field = SnowField::new(64);
        assert!(!field.open());
        let taken = field.cut(0.5, 0.06, 0.9);
        assert!(taken > 0.25, "snow came away: {taken}");
        assert!(field.at(0.5) < 0.35, "a gap in the middle");
        assert!(field.at(0.05) > 0.98, "untouched far away");
        assert!(field.open());
        // Cutting bare snow again takes almost nothing.
        assert!(field.cut(0.5, 0.06, 0.9) < taken * 0.6);
        // Refill: slow at first, whole in the end, then sleep.
        assert!(field.refill(1.0, 0.08));
        let mut guard = 0;
        while field.refill(1.0, 0.08) {
            guard += 1;
            assert!(guard < 300, "refills in finite time");
        }
        assert_eq!(field.at(0.5), 1.0);
        // A trail swept across leaves a path, not a hole.
        let mut swept = SnowField::new(96);
        for i in 0..=20 {
            swept.cut(0.15 + 0.035 * i as f32, 0.045, 0.75);
        }
        assert!(swept.at(0.5) < 0.6 && swept.at(0.02) > 0.95);
        swept.reset();
        assert!(!swept.open());
    }

    #[test]
    fn clumps_fall_with_gravity_and_land() {
        let clumps = clumps_for(0.8, 100.0, 40.0, 77, Quality::Full);
        assert!(clumps.len() >= 8 && clumps.len() <= 14);
        assert!(clumps_for(0.8, 100.0, 40.0, 77, Quality::Lite).len() <= 5);
        assert!(clumps_for(0.0, 0.0, 0.0, 1, Quality::Full).is_empty());
        for c in &clumps {
            let floor = 300.0;
            let land = c.land_time(floor);
            assert!((0.05..=3.0).contains(&land));
            let (_, y0, _) = c.at(0.0, floor);
            let (_, y_mid, _) = c.at(land * 0.6, floor);
            let (_, y_end, _) = c.at(land + 1.0, floor);
            assert!(y_mid > y0 - 12.0, "falls after its little hop");
            assert_eq!(y_end, floor - c.radius, "rests on the floor");
            // Gravity: the second half of the fall is faster.
            let (_, ya, _) = c.at(land * 0.4, floor);
            let (_, yb, _) = c.at(land * 0.8, floor);
            assert!(yb - ya > 0.0);
        }
        // No two bursts alike.
        assert_ne!(clumps_for(0.8, 0.0, 0.0, 1, Quality::Full)[0].x, clumps_for(0.8, 0.0, 0.0, 2, Quality::Full)[0].x);
    }

    #[test]
    fn the_visual_cost_is_counted_and_lite_is_cheaper() {
        let full = visual_cost(Intensity::Medium, Quality::Full, 1920, 1080, 1);
        let lite = visual_cost(Intensity::Medium, Quality::Lite, 1920, 1080, 1);
        assert_eq!(full.particles, 104);
        assert!(lite.particles < full.particles / 2 + 4);
        assert!(lite.estimated_bytes < full.estimated_bytes);
        assert!(full.estimated_bytes < 60 * 1024 * 1024, "inside the memory budget");
    }
    #[test]
    fn wakeup_and_paint_budgets_hold() {
        // Far from the corners: at most about three wakeups a second.
        assert!(60_000 / touch_interval_ms(false, false) <= 200);
        assert!(touch_interval_ms(true, true) < touch_interval_ms(false, true));
        assert!(touch_interval_ms(false, true) < touch_interval_ms(false, false));
        // Repaints are coalesced, never per tick.
        let budgets = [DRIFT_REPAINT_MS, CAP_REPAINT_MS, TOUCH_RESTART_MS];
        assert!(budgets.iter().all(|ms| *ms >= 80));
        // The same logical screen carries the same pool at any DPI.
        assert_eq!(counts_at(Intensity::Medium, Quality::Full, 3840, 2160, 2.0), counts_at(Intensity::Medium, Quality::Full, 1920, 1080, 1.0));
        assert_eq!(total(counts_at(Intensity::Medium, Quality::Full, 3840, 2160, 2.0)), 104);
        // Decorative paint scale is capped; Lite is cheaper at 200%.
        assert_eq!(paint_scale(2.0, Quality::Full), 1.5);
        assert_eq!(paint_scale(2.0, Quality::Lite), 1.0);
        assert_eq!(paint_scale(1.0, Quality::Full), 1.0);
        let full = estimated_bytes(Some(Season::Summer), Quality::Full, 2.0, 104, 1);
        let lite = estimated_bytes(Some(Season::Summer), Quality::Lite, 2.0, 47, 1);
        assert!(lite < full / 2, "lite {lite} full {full}");
        assert!(full < 60 * 1024 * 1024);
        assert!(Quality::Full.sprite_variants() <= 8);
    }
    #[test]
    fn snow_light_glows_blue_in_hollows_and_warms_on_crests() {
        let crest = snow_light(120.0, 20.0, 1.0, 7);
        let hollow = snow_light(120.0, 60.0, 0.1, 7);
        assert!(crest.warm > hollow.warm);
        assert!(hollow.glow > 0.0 && crest.glow <= 1.0);
        for i in 0..50 {
            let l = snow_light(i as f32 * 37.0, i as f32 * 11.0, (i % 10) as f32 / 10.0, 3);
            assert!((0.0..=1.0).contains(&l.warm) && (0.0..=1.0).contains(&l.glow) && (0.0..=1.0).contains(&l.grain));
        }
        // Texture varies across a surface, smoothly.
        assert_ne!(fbm2(1.0, 2.0, 5), fbm2(9.0, 2.0, 5));
        assert!((fbm2(5.0, 5.0, 5) - fbm2(5.05, 5.0, 5)).abs() < 0.05);
        assert!((0.0..=1.0).contains(&ridged1(3.3, 5)));
    }

    #[test]
    fn glints_flash_and_rest_and_streaks_follow_gusts() {
        let gs = glints(9, 30);
        assert_eq!(gs.len(), 30);
        let mut lit = 0;
        for t in 0..120 {
            for g in &gs {
                let b = glint_brightness(g, t as f32 * 0.25);
                assert!((0.0..=1.0).contains(&b));
                if b > 0.5 {
                    lit += 1;
                }
            }
        }
        assert!(lit > 0 && lit < 30 * 120 / 3, "glints flash briefly: {lit}");
        assert!(streaks(1, 10, Quality::Lite).is_empty());
        let st = streaks(1, 20, Quality::Full);
        assert!(st.len() <= 14);
        assert!(st.iter().all(|s| (0.0..=1.0).contains(&streak_strength(s, 12.0))));
    }

    #[test]
    fn drips_stay_short_and_kinds_follow_depth() {
        for w in [80.0, 320.0, 900.0] {
            for d in cap_drips(4, w, Quality::Full) {
                assert!(d.len <= 5.8 && (0.0..=1.0).contains(&d.u));
            }
        }
        assert!(cap_drips(4, 40.0, Quality::Full).is_empty());
        assert_eq!(flake_kind(0, 1, Quality::Full), FlakeKind::FarSoft);
        let near: Vec<_> = (0..200u32).map(|s| flake_kind(2, s * 17, Quality::Full)).collect();
        assert!(near.contains(&FlakeKind::Bokeh) && near.contains(&FlakeKind::Crystal));
        assert!((0..50u32).all(|s| flake_kind(2, s, Quality::Lite) == FlakeKind::MidDot));
    }

    #[test]
    fn refill_lands_fresh_then_ages_and_edges_crumble() {
        let mut field = SnowField::new(64);
        field.cut(0.5, 0.06, 0.9);
        assert!(field.edge_at(0.44) > 0.15, "cut wall is crumbly");
        assert_eq!(field.fresh_at(0.5), 0.0);
        for _ in 0..20 {
            field.refill(1.0, 0.08);
        }
        assert!(field.fresh_at(0.5) > 0.1, "refill is fresh powder");
        for _ in 0..400 {
            if !field.refill(1.0, 0.08) {
                break;
            }
        }
        assert!(field.fresh_at(0.5) < 0.05, "fresh snow settles");
        assert!(crumble_for(0.8, 0.0, 0.0, 1, Quality::Full).len() >= 8);
        assert!(crumble_for(0.8, 0.0, 0.0, 1, Quality::Lite).is_empty());
        assert!(clumps_for(0.8, 0.0, 0.0, 1, Quality::Full).iter().all(|c| (0.0..=1.0).contains(&c.shade)));
    }

    #[test]
    fn grass_is_thousands_varied_and_lite_is_thinner() {
        let full = grass_blades(7, 460.0, Quality::Full);
        assert!(full.len() > 2000, "{}", full.len());
        assert!(grass_count(460.0, Quality::Lite) < full.len() / 2);
        assert!(full.iter().all(|b| (0.0..=1.0).contains(&b.u) && b.height > 4.0 && b.depth < 3));
        let heights: std::collections::HashSet<i32> = full.iter().map(|b| b.height as i32).collect();
        assert!(heights.len() > 30);
        // Front row stands taller than the back row on average.
        let avg = |d: usize| {
            let v: Vec<f32> = full.iter().filter(|b| b.depth == d).map(|b| b.height).collect();
            v.iter().sum::<f32>() / v.len() as f32
        };
        assert!(avg(2) > avg(0));
    }

    #[test]
    fn grass_bends_away_from_the_cursor_and_settles() {
        assert!(grass_bend(-10.0) > 8.0);
        assert!(grass_bend(10.0) < -8.0);
        assert!(grass_bend(300.0).abs() < 0.1);
        assert_eq!(grass_bend(f32::NAN), 0.0);
    }

    #[test]
    fn flowers_leaves_rays_and_pebbles_vary() {
        let f = flowers(3, 460.0, Quality::Full);
        assert!(f.len() > flowers(3, 460.0, Quality::Lite).len());
        assert!(f.iter().all(|x| (5..=8).contains(&x.petals) && x.size > 3.0));
        let shapes: std::collections::HashSet<usize> = (0..80).map(|i| leaf_look(i * 31, Quality::Full).shape).collect();
        assert_eq!(shapes.len(), 4);
        assert!(sun_rays(1, Quality::Full).len() > sun_rays(1, Quality::Lite).len());
        assert!(pebbles(2, 460.0, Quality::Full).iter().any(|p| p.shell));
        assert!(mound_height(0.0, 5, 1.0) > mound_height(0.9, 5, 1.0));
    }

    #[test]
    fn fireflies_pulse_and_scattered_leaves_fall() {
        assert!(firefly_glow(0.0, 3.4 * 0.32) > 0.9);
        assert!(firefly_glow(0.0, 3.4 * 0.9) < 0.35);
        let leaves = scattered_leaves(1.0, 100.0, 500.0, 9, Quality::Full);
        assert_eq!(leaves.len(), 16);
        assert!(scattered_leaves(1.0, 0.0, 0.0, 9, Quality::Lite).len() < leaves.len());
        assert!(leaves.iter().all(|l| l.land_time(900.0) > 0.0));
        assert!(scattered_leaves(0.0, 0.0, 0.0, 9, Quality::Full).is_empty());
    }
}
