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
    const PER_PARTICLE: usize = 1536;
    const PER_SCREEN_STILL: usize = 512 * 1024;
    const SHARED_SPRITES: usize = 64 * 1024;
    screens * (particles_per_screen.min(POOL_CAP) * PER_PARTICLE + PER_SCREEN_STILL) + SHARED_SPRITES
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
}
