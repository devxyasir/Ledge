//! The season standing on one screen: its own transparent window,
//! click-through and never focused, holding a fixed pool of visuals
//! the Windows compositor moves by itself. Nothing here runs per
//! frame; a pool is built once when the season or its settings
//! change, and after that the program sleeps as it always did.
//! The piles grow on one slow compositor scale animation; in still
//! mode (reduced motion) their height is set outright, and the app's
//! rare five-minute tick re-sets it as they grow.
use crate::ui::Ctx;
use crate::views::seasons::{particle_colors, tint_color};
use crate::win;
use ledge_compose::glass::{span, ui_color};
use ledge_compose::parts::{falling, pulsing, spread, turning};
use ledge_compose::{Gfx, Layer as PaintLayer, Painter};
use ledge_core::color::{rgb, Color};
use ledge_core::rect;
use ledge_core::seasons::{
    clumps_for, counts_at, crumble_for, drift_height, fbm2, firefly_glow, flake_kind, flake_look, flowers, glints, grass_bend, grass_blades, gust_offset, hash01, leaf_look, mound_height, paint_scale,
    particle_style, pebbles, pile_full_secs, pile_scale, ripples, scattered_leaves, snow_light, streaks, sun_rays, Clump, FlakeKind, Quality, RunState, Season, SeasonsCfg, SnowField, Where,
    DRIFT_REPAINT_MS, TOUCH_RESTART_MS,
};

/// Winter's one colour grade, shared by caps, drifts, snowman and
/// falling snow: warm sunlit crest, clean lit snow, blue subsurface
/// glow in shadow, deep contact shade. Every surface mixes these,
/// so the season reads as one light, not four drawings.
pub mod snow_grade {
    use ledge_core::color::{rgb, Color};
    pub const CREST_WARM: u32 = 0xfff6e6;
    pub const LIT: u32 = 0xf7fbff;
    pub const MID: u32 = 0xdcebfb;
    pub const GLOW: u32 = 0x8fb9ec;
    pub const DEEP: u32 = 0x5f8fc9;
    pub const CONTACT: u32 = 0x4a74ad;
    pub const FRESH: u32 = 0xffffff;
    pub fn warm(t: f32) -> Color {
        rgb(LIT).mix(rgb(CREST_WARM), t.clamp(0.0, 1.0))
    }
}
use ledge_platform::util::Monitor;
use std::rc::Rc;
use std::time::Duration;
use windows::core::*;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::*;
use windows_numerics::{Vector2, Vector3};

/// What one screen's season should be right now. The app settles it
/// (season, pause state, where the bar stands); this module only
/// builds and shows it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub season: Option<Season>,
    pub run: RunState,
    pub cfg: SeasonsCfg,
    /// Summer after 19:00: fireflies instead of motes.
    pub evening: bool,
    /// How long this season has been showing, for the piles.
    pub elapsed: f32,
    pub bar_bottom: bool,
    /// Where the bar's islands stand, left and right, in units.
    /// The corner piles keep beside them, never over them.
    pub bar_span: Option<(f32, f32)>,
}

/// Everything a built pool depends on. When this changes, the pool
/// is rebuilt; when it does not, syncing costs a comparison.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Sig {
    season: Season,
    still: bool,
    cfg: SeasonsCfg,
    evening: bool,
    bar_bottom: bool,
    span: (i32, i32),
    /// In still mode the piles' height is set outright, so their
    /// growth re-enters here once a minute; while running, one slow
    /// animation owns it and this stays out.
    pile_minute: i32,
}

struct Built {
    win: isize,
    _target: DesktopWindowTarget,
    sig: Sig,
    particles: usize,
    shown: bool,
    /// Painted surfaces the visuals borrow brushes from.
    _keep: Vec<PaintLayer>,
    /// Winter's cursor trail: the drift fields, their painted
    /// layers to repaint when cut, and where clumps are thrown.
    winter: Option<WinterTrail>,
    /// Spring grass / autumn leaf segments the cursor can bend or
    /// scatter. Whole GPU surfaces move; no blade is touched by CPU.
    touch: Option<Touch>,
}

/// One corner drift's live snow: the field the cursor cuts, the
/// layer repainted from it, and the strip's place on the screen.
struct Drift {
    left: bool,
    width: f32,
    field: SnowField,
    layer: PaintLayer,
    /// A cut or refill not yet painted, and when it last painted:
    /// repaints are coalesced to the core budget, never per tick.
    dirty: bool,
    painted_at: std::time::Instant,
}

struct Segment {
    visual: SpriteVisual,
    x: f32,
    width: f32,
    touched_at: std::time::Instant,
}

struct Touch {
    root: ContainerVisual,
    segments: Vec<Segment>,
    debris: Vec<(SpriteVisual, std::time::Instant)>,
    free: Vec<SpriteVisual>,
    brush: Option<PaintLayer>,
    scale: f32,
    h: f32,
    season: Season,
    busy_until: std::time::Instant,
}

struct WinterTrail {
    repaints: u64,
    cuts: u64,
    root: ContainerVisual,
    drifts: Vec<Drift>,
    /// Clump visuals still falling, with when they may be dropped.
    clumps: Vec<(SpriteVisual, std::time::Instant)>,
    free: Vec<SpriteVisual>,
    clump_brush: Option<PaintLayer>,
    scale: f32,
    h: f32,
}

/// One screen's season, or nothing when it is Normal.
#[derive(Default)]
pub struct Seasons {
    built: Option<Built>,
}

impl Seasons {
    /// Bring this screen in line with the frame. Normal destroys the
    /// window outright, so nothing of the season is left running or
    /// held; paused hides it and keeps the pool for the way back.
    /// `force_z` re-asserts the z-order (the app asks every couple
    /// of seconds while a season stands, throttled by its look
    /// around, so windows that raise themselves cannot bury the
    /// desktop mode or climb over the above-all mode for long).
    pub fn sync(&mut self, gfx: &Rc<Gfx>, m: &Monitor, scale: f32, ctx: Ctx, frame: &Frame, force_z: bool) -> bool {
        let Some(season) = frame.season else {
            let had = self.built.take().is_some();
            return had;
        };
        if frame.run == RunState::Paused {
            if let Some(b) = &mut self.built {
                if b.shown {
                    win::visible(b.win, false);
                    b.shown = false;
                }
            }
            return false;
        }
        let sig = Sig {
            season,
            still: frame.run == RunState::Still,
            cfg: frame.cfg,
            evening: frame.evening,
            bar_bottom: frame.bar_bottom,
            span: frame.bar_span.map_or((-1, -1), |(l, r)| ((l / 8.0) as i32, (r / 8.0) as i32)),
            pile_minute: if frame.run == RunState::Still { (frame.elapsed / 60.0) as i32 } else { 0 },
        };
        let above = frame.cfg.place == Where::AboveAll;
        match &mut self.built {
            Some(b) if b.sig == sig => {
                let back = !b.shown;
                if back || force_z {
                    win::visible(b.win, true);
                    win::season_order(b.win, above);
                    b.shown = true;
                }
                back
            }
            Some(b) => {
                // Same window, new pool: the old visuals go with the
                // old root, the window and its place stay.
                match build(gfx, m, scale, ctx, frame, season) {
                    Ok((root, particles, keep, winter, touch)) => {
                        let _ = b._target.SetRoot(&root);
                        b.sig = sig;
                        b.particles = particles;
                        b._keep = keep;
                        b.winter = winter;
                        b.touch = touch;
                        win::visible(b.win, true);
                        win::season_order(b.win, above);
                        b.shown = true;
                    }
                    Err(_) => self.built = None,
                }
                true
            }
            None => {
                let made = (|| -> Result<Built> {
                    let win = win::season_window(m.x, m.y, m.w, m.h, above)?;
                    let target = unsafe { gfx.compositor.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(ledge_platform::util::hwnd(win), false)? };
                    let (root, particles, keep, winter, touch) = build(gfx, m, scale, ctx, frame, season).inspect_err(|_| win::destroy(win))?;
                    target.SetRoot(&root)?;
                    Ok(Built { win, _target: target, sig, particles, shown: true, _keep: keep, winter, touch })
                })();
                if let Ok(b) = made {
                    win::visible(b.win, true);
                    win::season_order(b.win, above);
                    self.built = Some(b);
                }
                true
            }
        }
    }

    /// Paint one drift if it is dirty and the repaint budget allows
    /// (or `force`, for the final whole state). The field is borrowed
    /// in place; nothing is cloned per repaint.
    fn paint_drift(drift: &mut Drift, scale: f32, quality: Quality, force: bool) -> bool {
        if !drift.dirty {
            return false;
        }
        let now = std::time::Instant::now();
        if !force && now.duration_since(drift.painted_at) < Duration::from_millis(DRIFT_REPAINT_MS) {
            return false;
        }
        let Drift { left, width, field, layer, .. } = drift;
        let (left, width) = (*left, *width);
        let _ = layer.paint(width, 170.0, paint_scale(scale, quality), |p| corner(p, width, Season::Winter, left, quality, Some(field)));
        let _ = layer.stretch();
        drift.dirty = false;
        drift.painted_at = now;
        true
    }

    /// (drift repaints, cuts) since this pool was built, for the log.
    pub fn stats(&self) -> (u64, u64) {
        self.built.as_ref().and_then(|b| b.winter.as_ref()).map_or((0, 0), |t| (t.repaints, t.cuts))
    }

    /// The cursor moved through this screen's snow at (`x`, `y`)
    /// interface units. Only the corner drifts live here; island
    /// caps are cut by the app, which owns the bar. Returns the
    /// clumps to throw, already placed, or nothing when the cursor
    /// is not in snow — the common case, and it costs a comparison.
    pub fn cut_drift(&mut self, gfx: &Rc<Gfx>, x: f32, y: f32, w: f32, quality: Quality, seed: u32) -> Vec<Clump> {
        let Some(b) = &mut self.built else { return vec![] };
        if !b.shown {
            return vec![];
        }
        let Some(t) = &mut b.winter else { return vec![] };
        let (h, scale) = (t.h, t.scale);
        if y < h - 175.0 {
            return vec![];
        }
        let mut result: Option<(bool, Vec<Clump>)> = None;
        for drift in &mut t.drifts {
            let u = if drift.left { x / drift.width } else { (w - x) / drift.width };
            if !(0.0..=1.0).contains(&u) {
                continue;
            }
            let seed_d = if drift.left { 0xD21F7 } else { 0xBEEF1 };
            let surface_y = h - drift_height(u, seed_d, 1.0);
            if y < surface_y - 6.0 {
                continue; // above the snow: nothing to cut
            }
            let taken = drift.field.cut(u, 30.0 / drift.width, 0.8);
            if taken <= 0.02 {
                return vec![];
            }
            drift.dirty = true;
            let painted = Self::paint_drift(drift, scale, quality, false);
            let mut out = clumps_for(taken, x, y, seed, quality);
            out.extend(crumble_for(taken, x, y, seed ^ 0xC12, quality));
            result = Some((painted, out));
            break;
        }
        let _ = gfx;
        match result {
            Some((painted, out)) => {
                t.cuts += 1;
                t.repaints += painted as u64;
                out
            }
            None => vec![],
        }
    }

    /// Throw clumps: each is one sprite visual whose fall is
    /// keyframed from the core gravity model, fading as it lands.
    /// The pool is capped; old clumps are dropped, never queued.
    pub fn throw_clumps(&mut self, gfx: &Rc<Gfx>, clumps: &[Clump], floor_y: f32) {
        let Some(b) = &mut self.built else { return };
        let Some(t) = &mut b.winter else { return };
        if clumps.is_empty() {
            return;
        }
        if t.clump_brush.is_none() {
            if let Ok(l) = gfx.layer() {
                let _ = l.paint(36.0, 36.0, t.scale, |p| {
                    // An irregular lump, not a ball: offset lobes,
                    // warm lit top, blue subsurface underside,
                    // grain speckle and a contact shade.
                    p.soft_ellipse(19.0, 24.0, 12.0, 7.0, rgb(snow_grade::CONTACT).alpha(0.45));
                    p.ellipse_gradient(18.0, 18.0, 13.5, 11.5, &[(0.0, rgb(snow_grade::CREST_WARM)), (0.45, rgb(snow_grade::LIT)), (0.8, rgb(snow_grade::MID)), (1.0, rgb(snow_grade::GLOW))]);
                    p.soft_ellipse(11.0, 14.0, 7.0, 5.5, Color::WHITE.alpha(0.95));
                    p.soft_ellipse(25.0, 22.0, 6.5, 5.0, rgb(snow_grade::GLOW).alpha(0.65));
                    for i in 0..16u32 {
                        let a = hash01(i * 37 + 5) * std::f32::consts::TAU;
                        let d = 3.0 + hash01(i * 41 + 2) * 9.0;
                        p.circle(18.0 + d * a.cos(), 18.0 + d * a.sin() * 0.82, 0.8, Color::WHITE.alpha(0.75));
                    }
                });
                let _ = l.stretch();
                t.clump_brush = Some(l);
            }
        }
        let Some(brush_layer) = &t.clump_brush else { return };
        let c = &gfx.compositor;
        let now = std::time::Instant::now();
        // Landed clumps go back to a small free list instead of
        // being destroyed and recreated on the next cut.
        let mut i = 0;
        while i < t.clumps.len() {
            if t.clumps[i].1 <= now {
                let (v, _) = t.clumps.swap_remove(i);
                if t.free.len() < 24 {
                    t.free.push(v);
                }
            } else {
                i += 1;
            }
        }
        for clump in clumps {
            if t.clumps.len() >= 72 {
                break;
            }
            let v = match t.free.pop() {
                Some(v) => v,
                None => match c.CreateSpriteVisual() {
                    Ok(v) => v,
                    Err(_) => continue,
                },
            };
            let d = clump.radius * 2.6 * t.scale;
            let _ = v.SetSize(Vector2 { X: d, Y: d });
            let _ = v.SetCenterPoint(Vector3 { X: d / 2.0, Y: d / 2.0, Z: 0.0 });
            let _ = v.SetBrush(brush_layer.brush());
            let land = clump.land_time(floor_y);
            let total = land + 0.55;
            if let Ok(ease) = c.CreateCubicBezierEasingFunction(Vector2 { X: 0.4, Y: 0.0 }, Vector2 { X: 0.6, Y: 1.0 }) {
                for (name, pick) in [(h!("Offset.X"), 0usize), (h!("Offset.Y"), 1usize), (h!("RotationAngleInDegrees"), 2usize)] {
                    if let Ok(a) = c.CreateScalarKeyFrameAnimation() {
                        for i in 0..=6 {
                            let tt = total * i as f32 / 6.0;
                            let (cx, cy, ang) = clump.at(tt, floor_y);
                            let value = match pick {
                                0 => (cx - clump.radius * 1.3) * t.scale,
                                1 => (cy - clump.radius * 1.3) * t.scale,
                                _ => ang,
                            };
                            let _ = a.InsertKeyFrameWithEasingFunction(i as f32 / 8.0, value, &ease);
                        }
                        let _ = a.SetDuration(span(Duration::from_secs_f32(total)));
                        let _ = v.StartAnimation(name, &a);
                    }
                }
                if let Ok(a) = c.CreateScalarKeyFrameAnimation() {
                    for (tt, o) in [(0.0, 1.0), (land / total, 1.0), (1.0, 0.0)] {
                        let _ = a.InsertKeyFrameWithEasingFunction(tt, o, &ease);
                    }
                    let _ = a.SetDuration(span(Duration::from_secs_f32(total)));
                    let _ = v.StartAnimation(h!("Opacity"), &a);
                }
            }
            // A reused visual is already in the tree; a new one joins it.
            let _ = t.root.Children().map(|ch| ch.InsertAtTop(&v));
            t.clumps.push((v, now + Duration::from_secs_f32(total + 0.1)));
        }
    }

    /// The cursor passes through spring grass or an autumn pile.
    /// Only whole painted segments move, by compositor keyframes:
    /// grass bends away and springs back, leaves scatter and settle.
    /// Returns true while anything is still moving. Far from the
    /// corners this is one comparison and nothing else.
    pub fn touch_corner(&mut self, gfx: &Rc<Gfx>, x: f32, y: f32, quality: Quality, seed: u32) -> bool {
        let Some(b) = &mut self.built else { return false };
        if !b.shown {
            return false;
        }
        let Some(t) = &mut b.touch else { return false };
        if y < t.h - 175.0 {
            return std::time::Instant::now() < t.busy_until;
        }
        let c = &gfx.compositor;
        let mut hit: Option<(usize, f32)> = None;
        for (i, seg) in t.segments.iter().enumerate() {
            if x >= seg.x - 26.0 && x <= seg.x + seg.width + 26.0 {
                let centre = seg.x + seg.width / 2.0;
                let strength = (-((x - centre) / (seg.width * 0.85)).powi(2)).exp();
                if strength > 0.18 && hit.is_none_or(|(_, s)| strength > s) {
                    hit = Some((i, strength));
                }
            }
        }
        let Some((i, strength)) = hit else {
            return std::time::Instant::now() < t.busy_until;
        };
        // A segment already bending does not restart its animation
        // on every tick; the compositor finishes the spring.
        if t.segments[i].touched_at.elapsed() < Duration::from_millis(TOUCH_RESTART_MS) {
            return true;
        }
        t.segments[i].touched_at = std::time::Instant::now();
        let season = t.season;
        let scale = t.scale;
        let seg = &t.segments[i];
        let centre = seg.x + seg.width / 2.0;
        let bend = grass_bend(x - centre) * strength;
        let Ok(ease) = c.CreateCubicBezierEasingFunction(Vector2 { X: 0.3, Y: 0.0 }, Vector2 { X: 0.4, Y: 1.0 }) else { return false };
        // Rotation about the segment's bottom centre: grass leans
        // away from the cursor, a leaf pile jumps and rustles back.
        let (dur, keys): (f32, [(f32, f32); 5]) = match season {
            Season::Spring => (1.15, [(0.0, 0.0), (0.14, bend * 0.16), (0.42, bend * -0.05), (0.68, bend * 0.025), (1.0, 0.0)]),
            _ => (0.95, [(0.0, 0.0), (0.16, bend * 0.22 + 1.4 * strength), (0.45, bend * -0.07), (0.72, bend * 0.03), (1.0, 0.0)]),
        };
        if let Ok(a) = c.CreateScalarKeyFrameAnimation() {
            for (tt, deg) in &keys {
                let _ = a.InsertKeyFrameWithEasingFunction(*tt, *deg, &ease);
            }
            let _ = a.SetDuration(span(Duration::from_secs_f32(dur)));
            let _ = seg.visual.StartAnimation(h!("RotationAngleInDegrees"), &a);
        }
        if season == Season::Autumn {
            // The pile lifts a little as leaves scatter.
            if let Ok(a) = c.CreateScalarKeyFrameAnimation() {
                let base = (t.h - 170.0) * scale;
                for (tt, dy) in [(0.0, 0.0), (0.18, -7.0 * strength), (0.5, -2.0 * strength), (1.0, 0.0)] {
                    let _ = a.InsertKeyFrameWithEasingFunction(tt, base + dy * scale, &ease);
                }
                let _ = a.SetDuration(span(Duration::from_secs_f32(dur)));
                let _ = seg.visual.StartAnimation(h!("Offset.Y"), &a);
            }
            let leaves = scattered_leaves(strength, x, y.min(t.h - 18.0), seed, quality);
            throw_debris(gfx, t, &leaves, t.h - 4.0);
        }
        t.busy_until = std::time::Instant::now() + Duration::from_secs_f32(dur);
        true
    }

    /// True while grass is still springing back or leaves falling.
    pub fn touch_busy(&mut self) -> bool {
        let Some(b) = &mut self.built else { return false };
        let Some(t) = &mut b.touch else { return false };
        let now = std::time::Instant::now();
        t.debris.retain(|(_, until)| *until > now);
        now < t.busy_until || !t.debris.is_empty()
    }

    /// Settling: refill cut drifts a step. True while any gap is
    /// still open or clumps still fall, so the app's trail timer
    /// can stop the moment the snow is whole and still.
    pub fn refill(&mut self, dt: f32, quality: Quality) -> bool {
        let Some(b) = &mut self.built else { return false };
        let Some(t) = &mut b.winter else { return false };
        let now = std::time::Instant::now();
        t.clumps.retain(|(_, until)| *until > now);
        let mut busy = !t.clumps.is_empty();
        let scale = t.scale;
        let mut painted = 0u64;
        for drift in &mut t.drifts {
            if drift.field.open() {
                let still_open = drift.field.refill(dt, 0.055);
                drift.dirty = true;
                // Coalesced while settling; the final whole drift
                // always paints, so no stale cut is left standing.
                if Self::paint_drift(drift, scale, quality, !still_open) {
                    painted += 1;
                }
                busy = busy || still_open || drift.dirty;
            } else if drift.dirty && Self::paint_drift(drift, scale, quality, true) {
                painted += 1;
            }
        }
        t.repaints += painted;
        busy
    }
}

impl Drop for Seasons {
    fn drop(&mut self) {
        if let Some(b) = self.built.take() {
            win::destroy(b.win);
        }
    }
}

/// Throw scattered leaves: gravity keyframes from the core model,
/// one shared leaf brush, capped pool, fading as they land.
fn throw_debris(gfx: &Rc<Gfx>, t: &mut Touch, items: &[Clump], floor_y: f32) {
    if items.is_empty() {
        return;
    }
    if t.brush.is_none() {
        if let Ok(l) = gfx.layer() {
            let _ = l.paint(44.0, 44.0, t.scale, |p| {
                leaf_shape(p, 22.0, 20.0, 15.0, 0.5, 0, rgb(0xe8762c), Quality::Full);
            });
            let _ = l.stretch();
            t.brush = Some(l);
        }
    }
    let Some(brush_layer) = &t.brush else { return };
    let c = &gfx.compositor;
    let now = std::time::Instant::now();
    let mut i = 0;
    while i < t.debris.len() {
        if t.debris[i].1 <= now {
            let (v, _) = t.debris.swap_remove(i);
            if t.free.len() < 16 {
                t.free.push(v);
            }
        } else {
            i += 1;
        }
    }
    for item in items {
        if t.debris.len() >= 64 {
            break;
        }
        let v = match t.free.pop() {
            Some(v) => v,
            None => match c.CreateSpriteVisual() {
                Ok(v) => v,
                Err(_) => continue,
            },
        };
        let d = item.radius * 3.4 * t.scale;
        let _ = v.SetSize(Vector2 { X: d, Y: d });
        let _ = v.SetCenterPoint(Vector3 { X: d / 2.0, Y: d / 2.0, Z: 0.0 });
        let _ = v.SetBrush(brush_layer.brush());
        let land = item.land_time(floor_y);
        let total = land + 0.7;
        if let Ok(ease) = c.CreateCubicBezierEasingFunction(Vector2 { X: 0.4, Y: 0.0 }, Vector2 { X: 0.6, Y: 1.0 }) {
            for (name, pick) in [(h!("Offset.X"), 0usize), (h!("Offset.Y"), 1usize), (h!("RotationAngleInDegrees"), 2usize)] {
                if let Ok(a) = c.CreateScalarKeyFrameAnimation() {
                    for i in 0..=8 {
                        let tt = total * i as f32 / 8.0;
                        let (cx, cy, ang) = item.at(tt, floor_y);
                        // Flutter: leaves sway as they fall.
                        let flutter = (tt * 7.0 + item.angle_deg).sin() * 9.0 * (tt / total.max(0.1));
                        let value = match pick {
                            0 => (cx + flutter - item.radius * 1.7) * t.scale,
                            1 => (cy - item.radius * 1.7) * t.scale,
                            _ => ang,
                        };
                        let _ = a.InsertKeyFrameWithEasingFunction(i as f32 / 10.0, value, &ease);
                    }
                    let _ = a.SetDuration(span(Duration::from_secs_f32(total)));
                    let _ = v.StartAnimation(name, &a);
                }
            }
            if let Ok(a) = c.CreateScalarKeyFrameAnimation() {
                for (tt, o) in [(0.0, 1.0), (land / total, 1.0), (1.0, 0.0)] {
                    let _ = a.InsertKeyFrameWithEasingFunction(tt, o, &ease);
                }
                let _ = a.SetDuration(span(Duration::from_secs_f32(total)));
                let _ = v.StartAnimation(h!("Opacity"), &a);
            }
        }
        let _ = t.root.Children().map(|ch| ch.InsertAtTop(&v));
        t.debris.push((v, now + Duration::from_secs_f32(total + 0.1)));
    }
}

/// Build the whole visual tree for one screen. Sizes below are units
/// of the interface unless they are multiplied by `scale` into the
/// physical pixels the compositor works in.
type BuiltPool = (ContainerVisual, usize, Vec<PaintLayer>, Option<WinterTrail>, Option<Touch>);

fn build(gfx: &Rc<Gfx>, m: &Monitor, scale: f32, ctx: Ctx, frame: &Frame, season: Season) -> Result<BuiltPool> {
    let c = &gfx.compositor;
    let root = c.CreateContainerVisual()?;
    let mut keep: Vec<PaintLayer> = vec![];
    let mut trail: Option<WinterTrail> = None;
    let mut touch: Option<Touch> = None;
    let still = frame.run == RunState::Still;
    let ps = paint_scale(scale, frame.cfg.quality);
    let (w, h) = (ctx.w, ctx.h);
    let px = |u: f32| u * scale;

    if frame.cfg.tint {
        for v in tint_edges(gfx, w, h, scale, tint_color(season))? {
            root.Children()?.InsertAtTop(&v)?;
        }
    }
    if season == Season::Summer && frame.cfg.piles {
        let (sun, mut layers) = sun(gfx, w, scale, ps, still)?;
        root.Children()?.InsertAtTop(&sun)?;
        keep.append(&mut layers);
    }
    if frame.cfg.piles {
        // Room beside the bar when the bar stands at the bottom;
        // the whole corner when it stands at the top.
        let (room_l, room_r) = match (frame.bar_bottom, frame.bar_span) {
            (true, Some((l, r))) => ((l - 14.0).max(0.0), (w - r - 14.0).max(0.0)),
            _ => (460.0, 460.0),
        };
        for (left, room) in [(true, room_l), (false, room_r)] {
            let width = room.min(460.0);
            if width < 80.0 {
                continue;
            }
            let quality = frame.cfg.quality;
            let x0 = if left { 0.0 } else { w - width };
            if matches!(season, Season::Spring | Season::Autumn) {
                // Static base mound, then painted segments above it
                // that sway in gusts and bend/scatter at the cursor.
                // Segments are GPU surfaces; blades and leaves inside
                // them are never touched by the CPU after painting.
                let base = gfx.layer()?;
                base.paint(width, 170.0, ps, |p| corner_base(p, width, season, left, quality))?;
                base.stretch()?;
                base.visual.SetOffset(Vector3 { X: px(x0), Y: px(h - 170.0), Z: 0.0 })?;
                base.visual.SetSize(Vector2 { X: px(width), Y: px(170.0) })?;
                base.visual.SetCenterPoint(Vector3 { X: if left { 0.0 } else { px(width) }, Y: px(170.0), Z: 0.0 })?;
                grow(&base.visual.cast()?, frame, still)?;
                root.Children()?.InsertAtTop(&base.visual)?;
                keep.push(base);
                let segs = 6usize;
                let seg_w = width / segs as f32;
                for i in 0..segs {
                    let sx = i as f32 * seg_w;
                    let layer = gfx.layer()?;
                    layer.paint(seg_w + 16.0, 170.0, ps, |p| {
                        p.inner(rect(-sx + 8.0, 0.0, width, 170.0), |p| {
                            corner_top(p, width, season, left, quality, (sx - 9.0, sx + seg_w + 9.0));
                        });
                    })?;
                    layer.stretch()?;
                    layer.visual.SetOffset(Vector3 { X: px(x0 + sx - 8.0), Y: px(h - 170.0), Z: 0.0 })?;
                    layer.visual.SetSize(Vector2 { X: px(seg_w + 16.0), Y: px(170.0) })?;
                    layer.visual.SetCenterPoint(Vector3 { X: px(seg_w / 2.0 + 8.0), Y: px(170.0), Z: 0.0 })?;
                    grow(&layer.visual.cast()?, frame, still)?;
                    if !still {
                        sway_seg(&layer.visual.cast()?, i as f32 / segs as f32 + if left { 0.0 } else { 0.37 }, season)?;
                    }
                    root.Children()?.InsertAtTop(&layer.visual)?;
                    let t =
                        touch.get_or_insert_with(|| Touch { root: root.clone(), segments: vec![], debris: vec![], free: vec![], brush: None, scale, h, season, busy_until: std::time::Instant::now() });
                    t.segments.push(Segment { visual: layer.visual.clone(), x: x0 + sx, width: seg_w, touched_at: std::time::Instant::now() - Duration::from_secs(1) });
                    keep.push(layer);
                }
                continue;
            }
            let layer = gfx.layer()?;
            layer.paint(width, 170.0, ps, |p| corner(p, width, season, left, quality, None))?;
            layer.stretch()?;
            layer.visual.SetOffset(Vector3 { X: px(x0), Y: px(h - 170.0), Z: 0.0 })?;
            layer.visual.SetSize(Vector2 { X: px(width), Y: px(170.0) })?;
            layer.visual.SetCenterPoint(Vector3 { X: if left { 0.0 } else { px(width) }, Y: px(170.0), Z: 0.0 })?;
            grow(&layer.visual.cast()?, frame, still)?;
            root.Children()?.InsertAtTop(&layer.visual)?;
            if season == Season::Winter {
                let t = trail.get_or_insert_with(|| WinterTrail { repaints: 0, cuts: 0, root: root.clone(), drifts: vec![], clumps: vec![], free: vec![], clump_brush: None, scale, h });
                t.drifts.push(Drift { left, width, field: SnowField::new(96), layer, dirty: false, painted_at: std::time::Instant::now() });
            } else {
                keep.push(layer);
            }
        }
        if season == Season::Winter && frame.cfg.snowman {
            if let Some((layer, x, y)) = snowman(gfx, w, h, scale, frame, room_l, room_r)? {
                layer.visual.SetOffset(Vector3 { X: px(x), Y: px(y), Z: 0.0 })?;
                root.Children()?.InsertAtTop(&layer.visual)?;
                keep.push(layer);
            }
        }
    }
    if season == Season::Spring && frame.cfg.butterfly && !still {
        let (v, mut layers) = butterfly(gfx, w, h, scale, frame.cfg.quality)?;
        root.Children()?.InsertAtTop(&v)?;
        keep.append(&mut layers);
    }

    let mut particles = 0;
    if frame.cfg.particles && !still {
        let counts = counts_at(frame.cfg.intensity, frame.cfg.quality, m.w, m.h, scale);
        let colors = particle_colors(season);
        let mut sprites = vec![];
        // Painted variants, shared by the pool: each is its own
        // flake/petal/leaf drawing, rendered sharp at this DPI.
        for variant in 0..frame.cfg.quality.sprite_variants() {
            let l = gfx.layer()?;
            let col = colors[variant % colors.len()];
            let evening = frame.evening;
            let quality = frame.cfg.quality;
            l.paint(36.0, 36.0, scale.min(1.25), |p| sprite(p, season, col, evening, variant, quality))?;
            l.stretch()?;
            sprites.push(l);
        }
        let pool = c.CreateContainerVisual()?;
        let mut n = 0u32;
        for (layer, count) in counts.iter().enumerate() {
            let style = particle_style(season, layer);
            // One container per depth layer carries the wind gust for
            // the whole layer: three animations, not one per particle.
            // Each particle keeps its own sway from `falling`.
            let layer_root = c.CreateContainerVisual()?;
            wind_x(&layer_root.cast()?, 0.0, layer, layer as f32 * 0.37, scale)?;
            pool.Children()?.InsertAtTop(&layer_root)?;
            for _ in 0..*count {
                n += 1;
                let seed = n * 31 + layer as u32 * 101;
                let look = flake_look(seed, frame.cfg.quality);
                let kind = flake_kind(layer, seed, frame.cfg.quality);
                let (fx, fp, fs, fv) = (spread(seed), spread(seed + 1), look.size_share, look.speed_share);
                let firefly = season == Season::Summer && frame.evening;
                // Invisible fireflies are never built at all.
                if firefly && fv > 0.45 {
                    continue;
                }
                particles += 1;
                let size = (style.size.0 + (style.size.1 - style.size.0) * fs)
                    * if kind == FlakeKind::Bokeh {
                        2.6
                    } else if kind == FlakeKind::FarSoft {
                        1.35
                    } else {
                        1.0
                    };
                let d = px(size);
                let v = c.CreateSpriteVisual()?;
                v.SetSize(Vector2 { X: d, Y: d })?;
                v.SetCenterPoint(Vector3 { X: d / 2.0, Y: d / 2.0, Z: 0.0 })?;
                let sprite_idx = if season != Season::Summer {
                    // Variant encodes kind in its low two bits; pick
                    // a variant of the right kind for this depth.
                    let want = match kind {
                        FlakeKind::FarSoft => 0,
                        FlakeKind::MidDot => 1,
                        FlakeKind::Crystal => 2,
                        FlakeKind::Bokeh => 3,
                    };
                    // Variants of this kind are want, want+4, ...;
                    // pick between them by arithmetic, no allocation.
                    let kinds = (sprites.len() / 4).max(1);
                    want + 4 * ((look.variant / 4) % kinds)
                } else {
                    look.variant % sprites.len()
                };
                v.SetBrush(sprites[sprite_idx].brush())?;
                layer_root.Children()?.InsertAtTop(&v)?;
                // Fireflies: fewer of them, slower, wandering more,
                // and breathing by size so the fall's own fade at
                // the ends of the screen stays honest.
                let speed = (style.speed.0 + (style.speed.1 - style.speed.0) * fv) * if firefly { 0.4 } else { 1.0 };
                let opacity = style.opacity;
                let secs = (h + 60.0) / speed.max(1.0);
                falling(&v.cast()?, px(fx * w), px(-30.0), px(h + 20.0), secs, fp, px(style.sway * if firefly { 1.7 } else { 1.0 }), 3.0 + 3.0 * fs, style.spin, opacity)?;
                if matches!(season, Season::Spring | Season::Autumn) && layer > 0 {
                    tumble(&v.cast()?, 1.4 + 2.2 * fs, fp)?;
                }
                if firefly {
                    twinkle(&v.cast()?, 1.6 + 1.8 * fs, fp)?;
                }
            }
        }
        root.Children()?.InsertAtTop(&pool)?;
        keep.extend(sprites);
        if season == Season::Winter && frame.cfg.quality == Quality::Full {
            if frame.cfg.piles {
                let (glint_visuals, glint_layer) = drift_glints(gfx, w, h, scale, frame)?;
                for v in glint_visuals {
                    root.Children()?.InsertAtTop(&v)?;
                }
                keep.push(glint_layer);
            }
            let (streak_visuals, streak_layer) = gust_streaks(gfx, w, h, scale)?;
            for v in streak_visuals {
                root.Children()?.InsertAtTop(&v)?;
            }
            keep.push(streak_layer);
        }
    }
    let winter = trail.map(|mut t| {
        t.root = root.clone();
        t
    });
    let touch = touch.map(|mut t| {
        t.root = root.clone();
        t
    });
    Ok((root, particles, keep, winter, touch))
}

/// A corner segment breathing in the wind: a slow rotation about
/// its base, sampled from the gust curve, out of step per segment.
fn sway_seg(v: &Visual, phase: f32, season: Season) -> Result<()> {
    let c = v.Compositor()?;
    let ease = c.CreateCubicBezierEasingFunction(Vector2 { X: 0.4, Y: 0.0 }, Vector2 { X: 0.6, Y: 1.0 })?;
    let amp = match season {
        Season::Spring => 0.85,
        Season::Autumn => 0.35,
        _ => 0.5,
    };
    let a = c.CreateScalarKeyFrameAnimation()?;
    for i in 0..=16 {
        let t = i as f32 / 16.0;
        let deg = ledge_core::seasons::gust(t * 42.0 + phase * 23.0) * amp + (t * std::f32::consts::TAU * 2.0 + phase * 9.0).sin() * amp * 0.35;
        a.InsertKeyFrameWithEasingFunction(t, deg, &ease)?;
    }
    a.SetDuration(span(Duration::from_secs(42)))?;
    a.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
    a.SetDelayTime(span(Duration::from_secs_f32(phase * 42.0)))?;
    a.SetDelayBehavior(AnimationDelayBehavior::SetInitialValueBeforeDelay)?;
    v.StartAnimation(h!("RotationAngleInDegrees"), &a)
}

/// A petal or leaf tumbling as it falls: scale X flips through
/// edge-on, the way a real leaf shows face, edge, back.
fn tumble(v: &Visual, secs: f32, phase: f32) -> Result<()> {
    let c = v.Compositor()?;
    let ease = c.CreateCubicBezierEasingFunction(Vector2 { X: 0.4, Y: 0.0 }, Vector2 { X: 0.6, Y: 1.0 })?;
    let a = c.CreateScalarKeyFrameAnimation()?;
    for (t, s) in [(0.0, 1.0), (0.25, 0.18), (0.5, -0.92), (0.75, -0.18), (1.0, 1.0)] {
        a.InsertKeyFrameWithEasingFunction(t, s, &ease)?;
    }
    a.SetDuration(span(Duration::from_secs_f32(secs.max(0.6))))?;
    a.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
    a.SetDelayTime(span(Duration::from_secs_f32(phase * secs)))?;
    a.SetDelayBehavior(AnimationDelayBehavior::SetInitialValueBeforeDelay)?;
    v.StartAnimation(h!("Scale.X"), &a)
}

/// The piles' slow growth: one linear scale animation from where
/// they stand now to full height, or the height set outright when
/// nothing may move.
fn grow(v: &Visual, frame: &Frame, still: bool) -> Result<()> {
    let now = pile_scale(frame.elapsed, frame.cfg.intensity);
    let at = |g: f32| Vector3 { X: 0.94 + 0.06 * g, Y: g, Z: 1.0 };
    if still || now >= 1.0 {
        return v.SetScale(at(now));
    }
    let c = v.Compositor()?;
    let left = (pile_full_secs(frame.cfg.intensity) - frame.elapsed).max(1.0);
    for (name, from, to) in [(h!("Scale.X"), at(now).X, 1.0), (h!("Scale.Y"), now, 1.0)] {
        let a = c.CreateScalarKeyFrameAnimation()?;
        a.InsertKeyFrame(0.0, from)?;
        a.InsertKeyFrameWithEasingFunction(1.0, to, &c.CreateLinearEasingFunction()?)?;
        a.SetDuration(span(Duration::from_secs_f32(left)))?;
        v.StartAnimation(name, &a)?;
    }
    Ok(())
}

/// A firefly breathing by size.
fn twinkle(v: &Visual, secs: f32, phase: f32) -> Result<()> {
    let c = v.Compositor()?;
    let ease = c.CreateCubicBezierEasingFunction(Vector2 { X: 0.4, Y: 0.0 }, Vector2 { X: 0.6, Y: 1.0 })?;
    for name in [h!("Scale.X"), h!("Scale.Y")] {
        let a = c.CreateScalarKeyFrameAnimation()?;
        for (t, s) in [(0.0, 0.75), (0.5, 1.3), (1.0, 0.75)] {
            a.InsertKeyFrameWithEasingFunction(t, s, &ease)?;
        }
        a.SetDuration(span(Duration::from_secs_f32(secs)))?;
        a.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
        a.SetDelayTime(span(Duration::from_secs_f32(phase * secs)))?;
        a.SetDelayBehavior(AnimationDelayBehavior::SetInitialValueBeforeDelay)?;
        v.StartAnimation(name, &a)?;
    }
    Ok(())
}

/// Soft coloured light at the four edges, fading into the screen.
/// Four thin gradient sprites; no full-screen surface is ever made.
fn tint_edges(gfx: &Gfx, w: f32, h: f32, scale: f32, col: Color) -> Result<Vec<SpriteVisual>> {
    let c = &gfx.compositor;
    let depth = 76.0 * scale;
    let mut out = vec![];
    // (offset, size, gradient start, gradient end)
    let edges = [
        ((0.0, 0.0), (w * scale, depth), (0.0, 0.0), (0.0, 1.0)),
        ((0.0, h * scale - depth), (w * scale, depth), (0.0, 1.0), (0.0, 0.0)),
        ((0.0, 0.0), (depth, h * scale), (0.0, 0.0), (1.0, 0.0)),
        ((w * scale - depth, 0.0), (depth, h * scale), (1.0, 0.0), (0.0, 0.0)),
    ];
    for ((x, y), (ew, eh), from, to) in edges {
        let brush = c.CreateLinearGradientBrush()?;
        brush.SetStartPoint(Vector2 { X: from.0, Y: from.1 })?;
        brush.SetEndPoint(Vector2 { X: to.0, Y: to.1 })?;
        for (at, a) in [(0.0, 0.25), (1.0, 0.0)] {
            brush.ColorStops()?.Append(&c.CreateColorGradientStopWithOffsetAndColor(at, ui_color(col.alpha(a)))?)?;
        }
        let v = c.CreateSpriteVisual()?;
        v.SetOffset(Vector3 { X: x, Y: y, Z: 0.0 })?;
        v.SetSize(Vector2 { X: ew, Y: eh })?;
        v.SetBrush(&brush)?;
        out.push(v);
    }
    Ok(out)
}

/// Summer's sun in the top corner: a soft bloom with no hard edge
/// anywhere, irregular rays layered until their edges dissolve,
/// faint lens orbs down the diagonal, breathing slowly. Still mode
/// stands as painted.
fn sun(gfx: &Rc<Gfx>, w: f32, scale: f32, ps: f32, still: bool) -> Result<(ContainerVisual, Vec<PaintLayer>)> {
    let c = &gfx.compositor;
    let root = c.CreateContainerVisual()?;
    let (cx, cy) = ((w - 84.0) * scale, 76.0 * scale);
    let rays = gfx.layer()?;
    rays.paint(680.0, 680.0, ps, |p| {
        // Each ray is three nested wedges, widest faintest, so the
        // edge is a gradient, never a line.
        for ray in sun_rays(0x5017, Quality::Full) {
            for (widen, alpha) in [(2.6, 0.028), (1.7, 0.05), (1.0, 0.085)] {
                let half = ray.width * widen;
                let (r0, r1) = (34.0, 330.0 * ray.len);
                let at = |ang: f32, r: f32| (340.0 + r * ang.cos(), 340.0 + r * ang.sin());
                p.polygon(&[at(ray.angle - half, r0), at(ray.angle + half, r0), at(ray.angle + half * 1.9, r1), at(ray.angle - half * 1.9, r1)], rgb(0xffd76e).alpha(alpha * ray.strength));
            }
        }
        // Warm haze pooling around the sun.
        p.soft_ellipse(340.0, 340.0, 250.0, 250.0, rgb(0xffc46e).alpha(0.30));
        p.soft_ellipse(340.0, 340.0, 150.0, 150.0, rgb(0xffd76e).alpha(0.42));
    })?;
    rays.stretch()?;
    rays.visual.SetSize(Vector2 { X: 680.0 * scale, Y: 680.0 * scale })?;
    rays.visual.SetOffset(Vector3 { X: cx - 340.0 * scale, Y: cy - 340.0 * scale, Z: 0.0 })?;
    rays.visual.SetCenterPoint(Vector3 { X: 340.0 * scale, Y: 340.0 * scale, Z: 0.0 })?;
    if !still {
        turning(&rays.visual.cast()?, 300.0)?;
    }
    root.Children()?.InsertAtTop(&rays.visual)?;
    // The bloom: many stops so the falloff is photographic.
    let brush = c.CreateRadialGradientBrush()?;
    for (at, col, a) in [(0.0, 0xffffff, 0.95), (0.10, 0xfff3c4, 0.88), (0.24, 0xffe9a8, 0.62), (0.42, 0xffd76e, 0.36), (0.64, 0xffc46e, 0.17), (0.84, 0xffb84e, 0.06), (1.0, 0xffb84e, 0.0)] {
        brush.ColorStops()?.Append(&c.CreateColorGradientStopWithOffsetAndColor(at, ui_color(rgb(col).alpha(a)))?)?;
    }
    let glow = c.CreateSpriteVisual()?;
    let d = 520.0 * scale;
    glow.SetSize(Vector2 { X: d, Y: d })?;
    glow.SetOffset(Vector3 { X: cx - d / 2.0, Y: cy - d / 2.0, Z: 0.0 })?;
    glow.SetBrush(&brush)?;
    if !still {
        pulsing(&glow.cast()?, 11.0, 0.86, 1.0, 0.0)?;
    }
    root.Children()?.InsertAtTop(&glow)?;
    // Lens orbs down the diagonal toward screen centre, very faint.
    let orbs = gfx.layer()?;
    orbs.paint(560.0, 420.0, ps, |p| {
        for (i, (fx, fy, r)) in [(0.82, 0.16, 26.0), (0.66, 0.30, 15.0), (0.52, 0.44, 34.0), (0.36, 0.60, 12.0), (0.22, 0.74, 20.0)].iter().enumerate() {
            let col = [rgb(0xffe9a8), rgb(0xb8e0c8), rgb(0xffc7dd), rgb(0xa8d8f0), rgb(0xffe9a8)][i];
            p.soft_ellipse(560.0 * fx, 420.0 * fy, *r, *r, col.alpha(0.20));
            p.arc(560.0 * fx, 420.0 * fy, r * 0.82, 1.6, 0.0, 1.0, col.alpha(0.28));
        }
    })?;
    orbs.stretch()?;
    orbs.visual.SetSize(Vector2 { X: 560.0 * scale, Y: 420.0 * scale })?;
    orbs.visual.SetOffset(Vector3 { X: cx - 560.0 * 0.86 * scale, Y: cy - 420.0 * 0.12 * scale, Z: 0.0 })?;
    root.Children()?.InsertAtTop(&orbs.visual)?;
    Ok((root, vec![rays, orbs]))
}

/// One particle's face, painted once per variant and shared by the
/// pool. Variant low bits encode depth kind like winter: 0 far soft,
/// 1 mid, 2 detailed near, 3 bokeh. Own-drawn shapes only.
fn sprite(p: &Painter, season: Season, col: Color, evening: bool, variant: usize, quality: Quality) {
    let seed = variant as u32 * 7919 + 29;
    match season {
        Season::Winter => winter_sprite(p, col, variant, quality),
        Season::Spring => petal_sprite(p, col, variant, quality),
        Season::Summer if evening => {
            // A firefly: layered glow, warm core, tiny dark body and
            // wing hints, so it reads as a living light, not a dot.
            let glow = firefly_glow(hash01(seed), 1.1);
            p.soft_ellipse(18.0, 18.0, 16.5, 16.5, rgb(0xc8f06e).alpha(0.55 * glow));
            p.soft_ellipse(18.0, 18.0, 10.0, 10.0, rgb(0xe4ff9a).alpha(0.75 * glow));
            p.soft_ellipse(18.0, 18.0, 5.2, 5.2, rgb(0xffffff).alpha(0.95));
            p.ellipse(18.0, 15.6, 2.6, 3.6, rgb(0x3a4028).alpha(0.9));
            p.ellipse(14.6, 14.2, 4.4, 2.0, Color::WHITE.alpha(0.34));
            p.ellipse(21.4, 14.2, 4.4, 2.0, Color::WHITE.alpha(0.34));
            p.circle(18.0, 19.4, 2.2, rgb(0xfff6c8));
        }
        Season::Summer => {
            // Pollen mote in sun: warm soft grain with a bright heart.
            p.soft_ellipse(18.0, 18.0, 13.0, 13.0, col.alpha(0.55));
            p.soft_ellipse(16.5, 16.5, 6.5, 6.5, rgb(0xfff6d8).alpha(0.85));
            p.circle(18.0, 18.0, 2.4, Color::WHITE.alpha(0.95));
            for i in 0..7u32 {
                let a = hash01(seed ^ i) * std::f32::consts::TAU;
                let d = 4.0 + hash01(seed ^ (i + 9)) * 7.0;
                p.circle(18.0 + d * a.cos(), 18.0 + d * a.sin(), 0.8, rgb(0xffe9a8).alpha(0.7));
            }
        }
        Season::Autumn => {
            let look = leaf_look(seed, quality);
            let palette = [rgb(0xe8762c), rgb(0xc94f1e), rgb(0xe8a33d), rgb(0x9c5a24), rgb(0xb83a1e), rgb(0xd9a441)];
            let col = palette[(look.tint * palette.len() as f32) as usize % palette.len()];
            match variant % 4 {
                0 => {
                    // Far leaf: soft silhouette, no detail.
                    p.soft_ellipse(18.0, 18.0, 13.0, 10.0, col.alpha(0.55));
                    p.soft_ellipse(15.0, 15.0, 7.0, 5.0, col.mix(Color::WHITE, 0.25).alpha(0.5));
                }
                3 if quality == Quality::Full => {
                    // Near bokeh leaf passing the camera.
                    p.soft_ellipse(18.0, 18.0, 16.5, 14.0, col.alpha(0.38));
                    p.arc(18.0, 18.0, 13.0, 2.4, 0.0, 1.0, col.mix(Color::WHITE, 0.4).alpha(0.45));
                    leaf_shape(p, 18.0, 18.0, 11.0, hash01(seed) * 3.0, look.shape, col.alpha(0.55), quality);
                }
                _ => leaf_shape(p, 18.0, 17.0, 14.5, (hash01(seed ^ 3) - 0.5) * 1.4, look.shape, col, quality),
            }
        }
    }
}

/// A spring petal by depth: far soft, mid with vein and notch, near
/// curled with shading, bokeh passing the camera.
fn petal_sprite(p: &Painter, col: Color, variant: usize, quality: Quality) {
    let seed = variant as u32 * 104729 + 7;
    let (cx, cy) = (18.0, 18.0);
    match variant % 4 {
        0 => {
            p.soft_ellipse(cx, cy, 14.0, 9.0, col.alpha(0.55));
            p.soft_ellipse(cx - 3.0, cy - 2.5, 7.5, 4.5, Color::WHITE.alpha(0.5));
        }
        3 if quality == Quality::Full => {
            p.soft_ellipse(cx, cy, 16.5, 12.0, col.alpha(0.36));
            p.arc(cx, cy, 13.5, 2.4, 0.0, 1.0, col.mix(Color::WHITE, 0.55).alpha(0.5));
            petal_shape(p, cx, cy, 12.0, 0.6, col.alpha(0.6));
        }
        _ => {
            let ang = (hash01(seed) - 0.5) * 1.8;
            petal_shape(p, cx, cy, 14.0, ang, col);
        }
    }
}

/// One petal: pointed oval with a notch, gradient shading, centre
/// vein and side veins, curled shadow edge.
fn petal_shape(p: &Painter, cx: f32, cy: f32, size: f32, angle: f32, col: Color) {
    let at = |dx: f32, dy: f32| {
        let (s, c) = angle.sin_cos();
        (cx + dx * c - dy * s, cy + dx * s + dy * c)
    };
    let pts: Vec<(f32, f32)> = (0..=14)
        .map(|i| {
            let t = i as f32 / 14.0;
            let a = t * std::f32::consts::TAU;
            // Teardrop with a small notch at the tip.
            let r = size * (0.62 + 0.38 * (a.cos() * 0.5 + 0.5));
            let notch = if (a - std::f32::consts::PI).abs() < 0.35 { 0.82 } else { 1.0 };
            at(r * a.sin() * 0.72, -r * a.cos() * notch)
        })
        .collect();
    p.soft_ellipse(cx + 1.5, cy + 3.0, size * 0.72, size * 0.5, col.mix(Color::BLACK, 0.35).alpha(0.35));
    p.polygon_gradient(&pts, &[(0.0, col.mix(Color::WHITE, 0.55).alpha(0.97)), (0.5, col.alpha(0.97)), (1.0, col.mix(Color::BLACK, 0.22).alpha(0.97))]);
    // Curl: a darker folded half.
    let fold: Vec<(f32, f32)> = pts.iter().filter(|pt| pt.0 >= cx).copied().collect();
    if fold.len() > 2 {
        p.polygon(&fold, col.mix(Color::BLACK, 0.18).alpha(0.35));
    }
    let (tx, ty) = at(0.0, -size * 0.92);
    let (bx, by) = at(0.0, size * 0.78);
    p.line(bx, by, tx, ty, 1.3, col.mix(Color::WHITE, 0.5).alpha(0.85));
    for k in 1..=3 {
        let t = k as f32 / 4.0;
        let (mx, my) = at(0.0, size * (0.7 - t * 1.5));
        for side in [-1.0f32, 1.0] {
            let (ex, ey) = at(side * size * 0.42 * (1.0 - t * 0.4), size * (0.45 - t * 1.5));
            p.line(mx, my, ex, ey, 0.8, col.mix(Color::WHITE, 0.35).alpha(0.55));
        }
    }
    let (hx, hy) = at(-size * 0.28, -size * 0.3);
    p.soft_ellipse(hx, hy, size * 0.34, size * 0.22, Color::WHITE.alpha(0.55));
}

/// One autumn leaf: shape family, gradient body, branching veins,
/// curled shadow side, stem. Size is half-length in units.
#[allow(clippy::too_many_arguments)]
fn leaf_shape(p: &Painter, cx: f32, cy: f32, size: f32, angle: f32, shape: usize, col: Color, quality: Quality) {
    let at = |dx: f32, dy: f32| {
        let (s, c) = angle.sin_cos();
        (cx + dx * c - dy * s, cy + dx * s + dy * c)
    };
    let outline: Vec<(f32, f32)> = match shape % 4 {
        0 => {
            // Maple: five pointed lobes.
            let mut v = vec![];
            for i in 0..10 {
                let a = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::TAU / 10.0;
                let r = if i % 2 == 0 { size } else { size * 0.52 };
                v.push(at(r * a.cos() * 0.92, r * a.sin()));
            }
            v
        }
        1 => {
            // Oak: lobed oval.
            (0..=18)
                .map(|i| {
                    let a = i as f32 / 18.0 * std::f32::consts::TAU;
                    let lobe = 0.82 + 0.18 * (a * 5.0).sin().abs();
                    at(size * 0.62 * lobe * a.sin(), -size * lobe * a.cos())
                })
                .collect()
        }
        3 => {
            // Birch: serrated triangle.
            (0..=16)
                .map(|i| {
                    let a = i as f32 / 16.0 * std::f32::consts::TAU;
                    let serr = 0.9 + 0.1 * (a * 9.0).sin();
                    at(size * 0.78 * serr * a.sin() * (1.0 - 0.25 * a.cos()), -size * serr * a.cos())
                })
                .collect()
        }
        _ => {
            // Oval pointed leaf.
            (0..=16)
                .map(|i| {
                    let a = i as f32 / 16.0 * std::f32::consts::TAU;
                    at(size * 0.58 * a.sin(), -size * a.cos() * (0.92 + 0.08 * a.cos()))
                })
                .collect()
        }
    };
    p.soft_ellipse(cx + 2.0, cy + size * 0.34, size * 0.66, size * 0.4, rgb(0x4a2a10).alpha(0.32));
    p.polygon_gradient(
        &outline,
        &[(0.0, col.mix(Color::WHITE, 0.38).alpha(0.98)), (0.45, col.alpha(0.98)), (0.8, col.mix(Color::BLACK, 0.18).alpha(0.98)), (1.0, col.mix(Color::BLACK, 0.34).alpha(0.98))],
    );
    // Curled half in shade.
    let fold: Vec<(f32, f32)> = outline.iter().filter(|pt| pt.0 >= cx).copied().collect();
    if fold.len() > 2 {
        p.polygon(&fold, col.mix(Color::BLACK, 0.22).alpha(0.32));
    }
    if quality == Quality::Full {
        // Spots and scorch marks, seeded by position.
        for i in 0..9u32 {
            let a = hash01((cx as u32) ^ (i * 37)) * std::f32::consts::TAU;
            let d = size * (0.2 + hash01(i * 41) * 0.62);
            p.circle(cx + d * a.cos() * 0.7, cy + d * a.sin(), 0.9 + hash01(i * 43) * 1.6, col.mix(Color::BLACK, 0.4).alpha(0.4));
        }
    }
    // Midrib and branching veins.
    let (tx, ty) = at(0.0, -size * 0.94);
    let (bx, by) = at(0.0, size * 0.86);
    p.line(bx, by, tx, ty, 1.7, col.mix(Color::BLACK, 0.42).alpha(0.9));
    p.line(bx - 0.7, by, tx - 0.7, ty, 0.8, col.mix(Color::WHITE, 0.45).alpha(0.7));
    for k in 1..=4 {
        let t = k as f32 / 5.0;
        let (mx, my) = at(0.0, size * (0.78 - t * 1.62));
        for side in [-1.0f32, 1.0] {
            let (ex, ey) = at(side * size * 0.5 * (1.0 - t * 0.45), size * (0.5 - t * 1.62));
            p.line(mx, my, ex, ey, 1.0, col.mix(Color::BLACK, 0.36).alpha(0.75));
            if quality == Quality::Full {
                let (fx, fy) = at(side * size * 0.34 * (1.0 - t * 0.45), size * (0.62 - t * 1.62));
                p.line((mx + ex) / 2.0, (my + ey) / 2.0, fx, fy, 0.7, col.mix(Color::BLACK, 0.3).alpha(0.55));
            }
        }
    }
    // Stem.
    let (sx, sy) = at(0.0, size * 1.18);
    p.line(bx, by, sx, sy, 2.0, rgb(0x6b3f18).alpha(0.95));
}

/// One spring flower head: overlapping shaded petals around a
/// textured centre, with a soft shadow.
fn flower_head(p: &Painter, cx: f32, cy: f32, size: f32, petals: usize, col: Color, open: f32) {
    p.soft_ellipse(cx + 1.5, cy + size * 0.55, size * 0.9, size * 0.42, rgb(0x1e4a22).alpha(0.4));
    for k in 0..petals {
        let a = k as f32 * std::f32::consts::TAU / petals as f32 + 0.35;
        let d = size * (0.42 + 0.3 * open);
        let (px, py) = (cx + d * a.cos(), cy + d * a.sin() * 0.88);
        petal_shape(p, px, py, size * (0.52 + 0.2 * open), a + std::f32::consts::FRAC_PI_2, col);
    }
    // Centre disc with pollen dots.
    p.ellipse_gradient(cx, cy, size * 0.34, size * 0.3, &[(0.0, rgb(0xffe9a8)), (0.6, rgb(0xffc46e)), (1.0, rgb(0xd98a2e))]);
    for i in 0..14u32 {
        let a = hash01((cx as u32) ^ (i * 31)) * std::f32::consts::TAU;
        let d = size * 0.26 * hash01(i * 37).sqrt();
        p.circle(cx + d * a.cos(), cy + d * a.sin() * 0.85, 0.75, rgb(0xa85a10).alpha(0.8));
    }
    p.circle(cx - size * 0.1, cy - size * 0.1, size * 0.09, Color::WHITE.alpha(0.85));
}

/// One falling snow sprite by kind. The variant number encodes the
/// kind the pool asks for: 0 far soft blur, 1 mid dot, 2 detailed
/// crystal, 3 near bokeh. Twelve variants share the pool, each
/// seeded irregular so neighbours never look stamped out.
fn winter_sprite(p: &Painter, col: Color, variant: usize, quality: Quality) {
    let seed = variant as u32 * 7919 + 13;
    let kind = match variant % 4 {
        0 => FlakeKind::FarSoft,
        1 => FlakeKind::MidDot,
        2 => FlakeKind::Crystal,
        _ => FlakeKind::Bokeh,
    };
    let (cx, cy) = (18.0, 18.0);
    match kind {
        FlakeKind::FarSoft => {
            // Out of focus: a wide, faint, warm-white haze.
            p.soft_ellipse(cx, cy, 15.0, 14.0, col.alpha(0.5));
            p.soft_ellipse(cx - 2.0, cy - 2.0, 8.5, 8.0, Color::WHITE.alpha(0.55));
        }
        FlakeKind::Bokeh => {
            // Very near the camera: a big soft disc with a bright
            // rim and a dimmer middle, like a lens bokeh ball.
            p.soft_ellipse(cx, cy, 16.5, 16.5, col.alpha(0.34));
            p.arc(cx, cy, 13.5, 2.6, 0.0, 1.0, Color::WHITE.alpha(0.5));
            p.soft_ellipse(cx - 4.0, cy - 5.0, 7.0, 6.0, Color::WHITE.alpha(0.4));
        }
        FlakeKind::Crystal if quality == Quality::Full => {
            // A branched crystal: six main arms, two levels of side
            // branches, hexagonal core, warm tip light and blue
            // shadow side. Arms differ in length and angle.
            p.soft_ellipse(cx, cy, 13.0, 13.0, rgb(snow_grade::GLOW).alpha(0.22));
            for arm in 0..6 {
                let a = arm as f32 * std::f32::consts::TAU / 6.0 + (hash01(seed ^ arm) - 0.5) * 0.16;
                let len = 10.5 + hash01(seed ^ (arm * 3 + 1)) * 5.0;
                let (tx, ty) = (cx + len * a.cos(), cy + len * a.sin());
                p.line(cx, cy, tx, ty, 1.9, col.alpha(0.95));
                p.line(cx, cy - 0.7, tx, ty - 0.7, 0.8, rgb(snow_grade::CREST_WARM).alpha(0.8));
                for (at, bl_share) in [(0.38, 0.42), (0.62, 0.34), (0.82, 0.22)] {
                    for side in [-0.78f32, 0.78] {
                        let bx = cx + len * at * a.cos();
                        let by = cy + len * at * a.sin();
                        let bl = len * bl_share * (0.8 + hash01(seed ^ (arm * 7 + (at * 10.0) as u32)) * 0.45);
                        p.line(bx, by, bx + bl * (a + side).cos(), by + bl * (a + side).sin(), 1.15, col.alpha(0.85));
                    }
                }
                p.circle(tx, ty, 1.3, Color::WHITE.alpha(0.95));
            }
            let hex: Vec<(f32, f32)> = (0..6)
                .map(|i| {
                    let a = i as f32 * std::f32::consts::TAU / 6.0 + 0.26;
                    (cx + 3.6 * a.cos(), cy + 3.6 * a.sin())
                })
                .collect();
            p.polygon(&hex, Color::WHITE.alpha(0.92));
            p.circle(cx, cy, 1.5, rgb(snow_grade::MID).alpha(0.9));
        }
        _ => {
            let r = 7.5 + hash01(seed ^ 9) * 5.0;
            let (ox, oy) = (cx + (hash01(seed ^ 10) - 0.5) * 3.0, cy + (hash01(seed ^ 11) - 0.5) * 3.0);
            p.soft_ellipse(ox, oy, r, r * (0.82 + hash01(seed ^ 12) * 0.3), col.alpha(0.95));
            p.soft_ellipse(ox + r * 0.3, oy + r * 0.34, r * 0.55, r * 0.42, rgb(snow_grade::GLOW).alpha(0.5));
            p.circle(ox - r * 0.24, oy - r * 0.28, r * 0.32, rgb(snow_grade::CREST_WARM).alpha(0.95));
        }
    }
}

/// Twinkling glints standing on the drifts: a handful of tiny
/// star sprites the compositor pulses out of step. Full quality
/// only, capped, and they sleep with the rest of the pool.
fn drift_glints(gfx: &Rc<Gfx>, w: f32, h: f32, scale: f32, frame: &Frame) -> Result<(Vec<SpriteVisual>, PaintLayer)> {
    let c = &gfx.compositor;
    let layer = gfx.layer()?;
    layer.paint(36.0, 36.0, scale, |p| {
        p.soft_ellipse(18.0, 18.0, 10.0, 10.0, rgb(snow_grade::CREST_WARM).alpha(0.5));
        p.line(4.0, 18.0, 32.0, 18.0, 1.6, Color::WHITE.alpha(0.95));
        p.line(18.0, 4.0, 18.0, 32.0, 1.6, Color::WHITE.alpha(0.9));
        p.line(9.0, 9.0, 27.0, 27.0, 1.0, Color::WHITE.alpha(0.55));
        p.line(27.0, 9.0, 9.0, 27.0, 1.0, Color::WHITE.alpha(0.55));
        p.circle(18.0, 18.0, 2.4, Color::WHITE);
    })?;
    layer.stretch()?;
    let mut out = vec![];
    for (left, seed) in [(true, 0xD21F7u32), (false, 0xBEEF1u32)] {
        for g in glints(seed, 7) {
            let height = drift_height(g.u, seed, 1.0);
            if height < 16.0 {
                continue;
            }
            let room = 460.0f32.min(w / 2.0);
            let x = if left { g.u * room } else { w - g.u * room };
            let y = h - height * g.share;
            let d = (9.0 + g.strength * 13.0) * scale;
            let v = c.CreateSpriteVisual()?;
            v.SetSize(Vector2 { X: d, Y: d })?;
            v.SetOffset(Vector3 { X: x * scale - d / 2.0, Y: y * scale - d / 2.0, Z: 0.0 })?;
            v.SetCenterPoint(Vector3 { X: d / 2.0, Y: d / 2.0, Z: 0.0 })?;
            v.SetBrush(layer.brush())?;
            // Brief flash, long rest: the core glint curve's shape.
            let ease = c.CreateCubicBezierEasingFunction(Vector2 { X: 0.4, Y: 0.0 }, Vector2 { X: 0.6, Y: 1.0 })?;
            let a = c.CreateScalarKeyFrameAnimation()?;
            for (t, o) in [(0.0, 0.0), (0.42, 0.0), (0.5, g.strength), (0.58, 0.0), (1.0, 0.0)] {
                a.InsertKeyFrameWithEasingFunction(t, o, &ease)?;
            }
            a.SetDuration(span(Duration::from_secs_f32(g.period_secs)))?;
            a.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
            a.SetDelayTime(span(Duration::from_secs_f32(g.phase * g.period_secs)))?;
            a.SetDelayBehavior(AnimationDelayBehavior::SetInitialValueBeforeDelay)?;
            v.StartAnimation(h!("Opacity"), &a)?;
            out.push(v);
        }
    }
    let _ = frame;
    Ok((out, layer))
}

/// Gust streaks: blown snow stretched sideways, fading in only
/// while the wind picks up. Capped at ten, Full quality only.
fn gust_streaks(gfx: &Rc<Gfx>, w: f32, h: f32, scale: f32) -> Result<(Vec<SpriteVisual>, PaintLayer)> {
    let c = &gfx.compositor;
    let layer = gfx.layer()?;
    layer.paint(180.0, 24.0, scale, |p| {
        for i in 0..5u32 {
            let y = 4.0 + i as f32 * 4.2;
            let len = 120.0 + hash01(i * 31) * 55.0;
            p.line(90.0 - len / 2.0, y, 90.0 + len / 2.0, y + 1.5, 1.7, Color::WHITE.alpha(0.34));
            p.line(90.0 - len / 3.0, y - 1.0, 90.0 + len / 3.0, y + 0.5, 1.0, rgb(snow_grade::CREST_WARM).alpha(0.4));
        }
    })?;
    layer.stretch()?;
    let mut out = vec![];
    for (i, st) in streaks(0x57EA, 8, Quality::Full).iter().enumerate() {
        let v = c.CreateSpriteVisual()?;
        let (vw, vh) = (st.len * 1.9 * scale, 24.0 * scale);
        v.SetSize(Vector2 { X: vw, Y: vh })?;
        v.SetCenterPoint(Vector3 { X: vw / 2.0, Y: vh / 2.0, Z: 0.0 })?;
        v.SetBrush(layer.brush())?;
        let y = (0.08 + st.y_share * 0.8) * h;
        falling(&v.cast()?, (hash01(i as u32 * 17) * w) * scale, y * scale, y * scale + 30.0 * scale, 26.0 + st.phase * 18.0, st.phase, 130.0 * scale, 6.0, 0.0, 0.0)?;
        wind_x(&v.cast()?, hash01(i as u32 * 17) * w * scale, 2, st.phase, scale)?;
        // Opacity follows the gust: invisible in calm, present in
        // a gust, sampled from the same curve as the falling snow.
        let ease = c.CreateCubicBezierEasingFunction(Vector2 { X: 0.4, Y: 0.0 }, Vector2 { X: 0.6, Y: 1.0 })?;
        let a = c.CreateScalarKeyFrameAnimation()?;
        for k in 0..=16 {
            let t = k as f32 / 16.0;
            let strength = ledge_core::seasons::streak_strength(st, t * 42.0);
            a.InsertKeyFrameWithEasingFunction(t, strength * 0.85, &ease)?;
        }
        a.SetDuration(span(Duration::from_secs(42)))?;
        a.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
        a.SetDelayTime(span(Duration::from_secs_f32(st.phase * 42.0)))?;
        a.SetDelayBehavior(AnimationDelayBehavior::SetInitialValueBeforeDelay)?;
        v.StartAnimation(h!("Opacity"), &a)?;
        out.push(v);
    }
    Ok((out, layer))
}

/// Wind on one falling visual: Offset.X sampled from the core gust
/// curve over a slow cycle, so gusts arrive, lean the snow, and
/// settle. One compositor animation; nothing runs per frame.
fn wind_x(v: &Visual, x: f32, layer: usize, phase: f32, scale: f32) -> Result<()> {
    let c = v.Compositor()?;
    let ease = c.CreateCubicBezierEasingFunction(Vector2 { X: 0.4, Y: 0.0 }, Vector2 { X: 0.6, Y: 1.0 })?;
    let cycle = 42.0f32;
    let a = c.CreateScalarKeyFrameAnimation()?;
    for i in 0..=16 {
        let t = i as f32 / 16.0;
        let sway = (t * std::f32::consts::TAU * 3.0 + phase * std::f32::consts::TAU).sin() * [3.0, 6.0, 10.0][layer.min(2)];
        a.InsertKeyFrameWithEasingFunction(t, x + (gust_offset(layer, t * cycle + phase * 19.0) + sway) * scale, &ease)?;
    }
    a.SetDuration(span(Duration::from_secs_f32(cycle)))?;
    a.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
    a.SetDelayTime(span(Duration::from_secs_f32(phase * cycle)))?;
    a.SetDelayBehavior(AnimationDelayBehavior::SetInitialValueBeforeDelay)?;
    v.StartAnimation(h!("Offset.X"), &a)
}

/// The corner decoration strip along the bottom of the screen.
/// Winter paints its drift; summer its sand; spring and autumn are
/// built as a static base plus moving segments (see build).
fn corner(p: &Painter, width: f32, season: Season, left: bool, quality: Quality, field: Option<&SnowField>) {
    match season {
        Season::Winter => winter_drift(p, width, left, quality, field),
        Season::Summer => summer_corner(p, width, left, quality),
        Season::Spring | Season::Autumn => {
            corner_base(p, width, season, left, quality);
            corner_top(p, width, season, left, quality, (0.0, width));
        }
    }
}

/// Mound profile points for a corner strip, corner at u=0.
fn mound_pts(width: f32, left: bool, seed: u32, lift: f32) -> Vec<(f32, f32)> {
    let steps = 72usize;
    let mut pts: Vec<(f32, f32)> = (0..=steps)
        .map(|i| {
            let u = i as f32 / steps as f32;
            let x = if left { u * width } else { width - u * width };
            (x, 170.0 - mound_height(u, seed, 1.0) - lift)
        })
        .collect();
    pts.push((if left { width } else { 0.0 }, 172.0));
    pts.push((if left { 0.0 } else { width }, 172.0));
    pts
}

fn corner_seed(left: bool) -> u32 {
    if left {
        0x5EED1
    } else {
        0x5EED2
    }
}

/// The still ground under spring grass or an autumn pile: shaded
/// soil/leaf-litter mound with texture and contact shadow.
fn corner_base(p: &Painter, width: f32, season: Season, left: bool, quality: Quality) {
    let seed = corner_seed(left);
    // Contact shadow feathering onto the desktop.
    for (lift, alpha) in [(-9.0, 0.14), (-5.0, 0.22), (-2.0, 0.3)] {
        p.polygon(&mound_pts(width, left, seed, lift), rgb(0x14240f).alpha(alpha));
    }
    let stops: &[(f32, Color)] = match season {
        Season::Spring => &[(0.0, rgb(0x8fd06e)), (0.35, rgb(0x5da85a)), (0.75, rgb(0x3f7a3c)), (1.0, rgb(0x274a28))],
        _ => &[(0.0, rgb(0xd97a2e)), (0.4, rgb(0xa85a24)), (0.8, rgb(0x7a3f16)), (1.0, rgb(0x4a2610))],
    };
    p.polygon_gradient(&mound_pts(width, left, seed, 0.0), stops);
    if quality == Quality::Lite {
        return;
    }
    // Texture: light pooling and grain across the slope.
    for i in 0..260u32 {
        let u = hash01(seed ^ (i * 31 + 3)).powf(1.2);
        let height = mound_height(u, seed, 1.0);
        if height < 8.0 {
            continue;
        }
        let share = hash01(seed ^ (i * 37 + 5));
        let x = if left { u * width } else { width - u * width };
        let y = 170.0 - height * share;
        let grain = fbm2(x / 8.0, y / 8.0, seed ^ 0xA17);
        let col = match season {
            Season::Spring => {
                if grain > 0.55 {
                    rgb(0xa8e08a)
                } else {
                    rgb(0x2e5c2e)
                }
            }
            _ => {
                if grain > 0.55 {
                    rgb(0xe8a33d)
                } else {
                    rgb(0x5e3412)
                }
            }
        };
        p.circle(x, y, 0.8 + grain * 1.5, col.alpha(0.25 + grain * 0.4));
    }
}

/// The moving top of a spring/autumn corner, painted per segment.
/// `view` limits painting to one segment's slice (with overlap), so
/// thousands of blades are painted once across the segments, then
/// only whole GPU surfaces move.
fn corner_top(p: &Painter, width: f32, season: Season, left: bool, quality: Quality, view: (f32, f32)) {
    match season {
        Season::Spring => spring_top(p, width, left, quality, view),
        Season::Autumn => autumn_top(p, width, left, quality, view),
        _ => {}
    }
}

fn in_view(x: f32, view: (f32, f32)) -> bool {
    x >= view.0 - 30.0 && x <= view.1 + 30.0
}

/// Spring grass and flowers: thousands of thin blades in three
/// depth rows, darker at the roots, lit at the tips, flowers with
/// real petals standing among them.
fn spring_top(p: &Painter, width: f32, left: bool, quality: Quality, view: (f32, f32)) {
    let seed = corner_seed(left);
    let blades = grass_blades(seed, width, quality);
    // Back row first, front row last.
    for depth in 0..3 {
        for b in blades.iter().filter(|b| b.depth == depth) {
            let x = if left { b.u * width } else { width - b.u * width };
            if !in_view(x, view) {
                continue;
            }
            let root_y = 172.0 - mound_height(b.u, seed, 1.0) * (0.30 + depth as f32 * 0.22) - depth as f32 * 3.0;
            let lean = if left { b.lean } else { -b.lean };
            let tip_x = x + lean;
            let tip_y = root_y - b.height;
            let mid_x = x + lean * 0.32;
            let mid_y = root_y - b.height * 0.55;
            let root_col = rgb(0x1e4a22).mix(rgb(0x3f7a3c), b.tint * 0.5);
            let tip_col = rgb(0x74c06e).mix(rgb(0xc8f0a0), b.tint);
            // Two tapered strokes: dark root half, lit tip half.
            p.line(x, root_y, mid_x, mid_y, b.width * 1.5, root_col.alpha(0.96));
            p.line(mid_x, mid_y, tip_x, tip_y, b.width * 0.85, tip_col.alpha(0.97));
            if quality == Quality::Full && depth == 2 {
                // A lit edge on front blades.
                p.line(mid_x - 0.7, mid_y, tip_x - 0.7, tip_y + 2.0, 0.7, rgb(0xe4ffb8).alpha(0.65));
            }
        }
    }
    // Flowers among the grass, stems first then heads.
    let cols = [rgb(0xff9ec4), rgb(0xffffff), rgb(0xffd76e), rgb(0xb78ae0), rgb(0xff8a7a)];
    for f in flowers(seed ^ 0xF10, width, quality) {
        let x = if left { f.u * width } else { width - f.u * width };
        if !in_view(x, view) {
            continue;
        }
        let root_y = 172.0 - mound_height(f.u, seed, 1.0) * 0.55;
        let head_y = root_y - f.stem;
        let bend = (f.phase - 0.5) * 12.0;
        p.line(x, root_y, x + bend * 0.4, root_y - f.stem * 0.55, 2.0, rgb(0x2e6b34));
        p.line(x + bend * 0.4, root_y - f.stem * 0.55, x + bend, head_y, 1.5, rgb(0x4e9a4a));
        // A leaf on the stem.
        p.ellipse(x + bend * 0.4 + 5.0, root_y - f.stem * 0.45, 6.5, 2.8, rgb(0x5da85a).alpha(0.95));
        let col = cols[(f.tint * cols.len() as f32) as usize % cols.len()];
        flower_head(p, x + bend, head_y, f.size, f.petals, col, f.open);
    }
    // Dew sparkles on the front grass at Full.
    if quality == Quality::Full {
        for i in 0..40u32 {
            let u = hash01(seed ^ (i * 53)).powf(1.2);
            let x = if left { u * width } else { width - u * width };
            if !in_view(x, view) {
                continue;
            }
            let y = 168.0 - mound_height(u, seed, 1.0) * 0.7 - hash01(seed ^ (i * 59)) * 26.0;
            p.circle(x, y, 1.1, Color::WHITE.alpha(0.8));
            p.line(x - 3.0, y, x + 3.0, y, 0.8, Color::WHITE.alpha(0.5));
        }
    }
}

/// Autumn pile top: hundreds of layered leaves with veins, darker
/// and flatter at the bottom, bright and curled on top.
fn autumn_top(p: &Painter, width: f32, left: bool, quality: Quality, view: (f32, f32)) {
    let seed = corner_seed(left);
    let palette = [rgb(0xe8762c), rgb(0xc94f1e), rgb(0xe8a33d), rgb(0x9c5a24), rgb(0xb83a1e), rgb(0xd9a441), rgb(0x8a6a2a)];
    let n = match quality {
        Quality::Full => 430,
        Quality::Lite => 170,
    };
    for layer in 0..3 {
        for i in 0..n {
            let s = seed ^ (i as u32).wrapping_mul(0x85EB) ^ (layer as u32 * 0x1234);
            if hash01(s ^ 1) * 3.0 < layer as f32 {
                continue;
            }
            let u = hash01(s ^ 2).powf(1.18);
            let x = if left { u * width } else { width - u * width };
            if !in_view(x, view) {
                continue;
            }
            let height = mound_height(u, seed, 1.0);
            let share = 0.12 + hash01(s ^ 3) * 0.85;
            let y = 172.0 - height * share - layer as f32 * 4.0;
            let look = leaf_look(s, quality);
            let mut col = palette[(look.tint * palette.len() as f32) as usize % palette.len()];
            if layer == 0 {
                col = col.mix(Color::BLACK, 0.38);
            } else if layer == 2 {
                col = col.mix(Color::WHITE, 0.10);
            }
            let size = (6.0 + hash01(s ^ 4) * 7.5) * (0.8 + layer as f32 * 0.16);
            let angle = hash01(s ^ 5) * std::f32::consts::TAU;
            // Deep layers are plain silhouettes; the top layer gets
            // full veins and curl.
            let q = if layer == 2 { quality } else { Quality::Lite };
            leaf_shape(p, x, y, size, angle, look.shape, col.alpha(0.97), q);
        }
    }
    // A few twigs poking out of the pile.
    for i in 0..10u32 {
        let u = hash01(seed ^ (i * 67)).powf(1.2);
        let x = if left { u * width } else { width - u * width };
        if !in_view(x, view) {
            continue;
        }
        let y = 170.0 - mound_height(u, seed, 1.0) * 0.8;
        let dir = if left { 1.0 } else { -1.0 };
        p.line(x, y, x + dir * (16.0 + hash01(seed ^ i) * 22.0), y - 8.0 - hash01(seed ^ (i + 3)) * 12.0, 2.6, rgb(0x5e3a18));
        p.line(x + dir * 10.0, y - 5.0, x + dir * 18.0, y - 16.0, 1.8, rgb(0x7a4a1e));
    }
}

/// Summer corner: realistic sand with grain, ripples, pebbles and
/// shells, dry grass tufts, warm light pooling on the crest.
fn summer_corner(p: &Painter, width: f32, left: bool, quality: Quality) {
    let seed = corner_seed(left) ^ 0x5A11;
    for (lift, alpha) in [(-9.0, 0.13), (-5.0, 0.2), (-2.0, 0.28)] {
        p.polygon(&mound_pts(width, left, seed, lift), rgb(0x6b4a1e).alpha(alpha));
    }
    p.polygon_gradient(&mound_pts(width, left, seed, 0.0), &[(0.0, rgb(0xffe9b8)), (0.3, rgb(0xf2d492)), (0.7, rgb(0xe0bc72)), (1.0, rgb(0xb98d4a))]);
    if quality == Quality::Full {
        // Sand grain: hundreds of speckles, bright and shadowed.
        for i in 0..950u32 {
            let u = hash01(seed ^ (i * 31)).powf(1.15);
            let height = mound_height(u, seed, 1.0);
            if height < 6.0 {
                continue;
            }
            let share = hash01(seed ^ (i * 37));
            let x = if left { u * width } else { width - u * width };
            let y = 170.0 - height * share;
            let grain = fbm2(x / 6.0, y / 6.0, seed ^ 0x6A11);
            let col = if grain > 0.55 { rgb(0xfff3d0) } else { rgb(0xc9a05a) };
            p.circle(x, y, 0.6 + grain * 0.9, col.alpha(0.3 + grain * 0.45));
        }
        // Wind ripples in the sand, lit crest and shadow trough.
        for r in ripples(seed, 22) {
            let height = mound_height(r.u, seed, 1.0);
            if height < 16.0 {
                continue;
            }
            let x0 = if left { r.u * width } else { width - r.u * width };
            let y0 = 170.0 - height * r.share;
            let dir = if left { 1.0 } else { -1.0 };
            for k in 0..6 {
                let t0 = k as f32 / 6.0;
                let t1 = (k + 1) as f32 / 6.0;
                let at = |t: f32| (x0 + dir * r.len * t, y0 + r.len * 0.16 * t + r.bow * (t * std::f32::consts::PI).sin());
                let (ax, ay) = at(t0);
                let (bx, by) = at(t1);
                let fade = (1.0 - t0) * r.strength;
                p.line(ax, ay + 1.7, bx, by + 1.7, 1.6, rgb(0xb98d4a).alpha(0.4 * fade));
                p.line(ax, ay, bx, by, 1.4, rgb(0xfff3d0).alpha(0.65 * fade));
            }
        }
        // Warm light pooling on the crest.
        for i in 0..50u32 {
            let u = hash01(seed ^ (i * 41)).powf(1.3);
            let height = mound_height(u, seed, 1.0);
            if height < 14.0 {
                continue;
            }
            let x = if left { u * width } else { width - u * width };
            let y = 170.0 - height * (0.75 + hash01(seed ^ (i * 43)) * 0.25);
            p.soft_ellipse(x, y, 18.0, 6.0, rgb(0xffe9a8).alpha(0.20));
        }
    }
    // Pebbles and shells resting in the sand, each with a shadow.
    for peb in pebbles(seed ^ 0x9EB, width, quality) {
        let x = if left { peb.u * width } else { width - peb.u * width };
        let height = mound_height(peb.u, seed, 1.0);
        let y = 170.0 - height * (0.15 + peb.share * 0.75);
        p.soft_ellipse(x + peb.size * 0.35, y + peb.size * 0.42, peb.size * 0.95, peb.size * 0.36, rgb(0x6b4a1e).alpha(0.45));
        if peb.shell {
            // A fan shell: ridged arcs from a hinge.
            let col = [rgb(0xf5b8a0), rgb(0xf2d0c0), rgb(0xe88a7a)][(peb.tint * 3.0) as usize % 3];
            p.ellipse_gradient(x, y, peb.size, peb.size * 0.82, &[(0.0, col.mix(Color::WHITE, 0.5)), (1.0, col.mix(Color::BLACK, 0.2))]);
            for k in 0..6 {
                let a = std::f32::consts::PI * (0.15 + 0.7 * k as f32 / 5.0);
                p.line(x, y + peb.size * 0.55, x + peb.size * a.cos(), y - peb.size * 0.8 * a.sin(), 1.1, col.mix(Color::BLACK, 0.3).alpha(0.7));
            }
            p.circle(x, y + peb.size * 0.55, peb.size * 0.2, col.mix(Color::BLACK, 0.25));
        } else {
            let col = [rgb(0xb8b0a4), rgb(0x9a8f80), rgb(0xcabfa8), rgb(0x8a7a68)][(peb.tint * 4.0) as usize % 4];
            p.ellipse_gradient(x, y, peb.size, peb.size * 0.72, &[(0.0, col.mix(Color::WHITE, 0.45)), (0.55, col), (1.0, col.mix(Color::BLACK, 0.32))]);
            p.soft_ellipse(x - peb.size * 0.3, y - peb.size * 0.3, peb.size * 0.36, peb.size * 0.22, Color::WHITE.alpha(0.55));
        }
    }
    // Dry grass tufts: pale, thin, leaning with the heat wind.
    let dry = grass_blades(seed ^ 0xD12, width * 0.42, quality);
    for b in dry.iter() {
        let x = if left { b.u * width } else { width - b.u * width };
        let root_y = 172.0 - mound_height(b.u, seed, 1.0) * 0.5;
        let lean = (if left { b.lean } else { -b.lean }) + 7.0;
        let col = rgb(0xd9b96a).mix(rgb(0xf2e0a8), b.tint);
        p.line(x, root_y, x + lean * 0.4, root_y - b.height * 0.55, b.width, col.mix(Color::BLACK, 0.25).alpha(0.9));
        p.line(x + lean * 0.4, root_y - b.height * 0.55, x + lean, root_y - b.height * 0.92, b.width * 0.7, col.alpha(0.95));
        if b.tint > 0.78 {
            // Seed head.
            p.ellipse(x + lean, root_y - b.height * 0.95, 2.2, 4.6, rgb(0xe8cf8a).alpha(0.95));
        }
    }
    // A green leaf or two resting there.
    for i in 0..7u32 {
        let u = hash01(seed ^ (i * 71)).powf(1.2);
        let x = if left { u * width } else { width - u * width };
        let y = 170.0 - mound_height(u, seed, 1.0) * (0.3 + hash01(seed ^ (i * 73)) * 0.5);
        leaf_shape(p, x, y, 8.0 + hash01(seed ^ i) * 5.0, hash01(seed ^ (i + 5)) * 3.0, 2, rgb(0x5da85a), quality);
    }
}

/// A corner drift: the core profile painted as a shaded slope —
/// blue in the hollows and underneath, lit white on the crest,
/// sparkles catching light, the cursor's cuts taken out of the
/// surface. Painted once per change, drawn by the GPU after that.
fn winter_drift(p: &Painter, width: f32, left: bool, quality: Quality, field: Option<&SnowField>) {
    let h = 170.0;
    let seed = if left { 0xD21F7 } else { 0xBEEF1 };
    let steps = 96usize;
    let surface = |i: usize| {
        let u = i as f32 / steps as f32;
        let present = field.map_or(1.0, |f| f.at(u));
        let height = drift_height(u, seed, 1.0) * (0.22 + 0.78 * present);
        let px = if left { u * width } else { width - u * width };
        (px, h - height, u, height)
    };
    let body = |inset: f32| {
        let mut pts: Vec<(f32, f32)> = (0..=steps)
            .map(|i| {
                let (x, y, _, height) = surface(i);
                (x, y + inset * (height / 90.0).clamp(0.0, 1.0))
            })
            .collect();
        pts.push((if left { width } else { 0.0 }, h + 2.0));
        pts.push((if left { 0.0 } else { width }, h + 2.0));
        pts
    };
    // Ambient occlusion where drift meets desktop: layered contact
    // shadows, darkest tight against the snow, feathering out.
    for (dy, alpha) in [(13.0, 0.16), (8.0, 0.24), (4.0, 0.34)] {
        let mut shadow: Vec<(f32, f32)> = (0..=steps)
            .map(|i| {
                let (x, y, _, _) = surface(i);
                (x, y + dy)
            })
            .collect();
        shadow.push((if left { width } else { 0.0 }, h));
        shadow.push((if left { 0.0 } else { width }, h));
        p.polygon(&shadow, rgb(snow_grade::CONTACT).alpha(alpha));
    }
    // Subsurface body: deep blue glow at the base, translucent
    // mid-slope, warm lit crest. Three passes at Full, one at Lite.
    let passes: &[(f32, &[(f32, Color)])] = if quality == Quality::Lite {
        &[(0.0, &[(0.0, rgb(snow_grade::GLOW).alpha(0.97)), (0.55, rgb(snow_grade::MID)), (1.0, rgb(snow_grade::LIT))])]
    } else {
        &[
            (0.0, &[(0.0, rgb(snow_grade::DEEP).alpha(0.96)), (0.45, rgb(snow_grade::GLOW)), (0.8, rgb(snow_grade::MID)), (1.0, rgb(snow_grade::LIT))]),
            (4.0, &[(0.0, rgb(snow_grade::GLOW).alpha(0.9)), (0.5, rgb(snow_grade::MID)), (1.0, rgb(snow_grade::LIT))]),
            (9.0, &[(0.0, rgb(snow_grade::MID).alpha(0.85)), (0.55, rgb(snow_grade::LIT)), (1.0, rgb(snow_grade::CREST_WARM))]),
        ]
    };
    for (inset, stops) in passes {
        p.polygon_gradient(&body(*inset), stops);
    }
    if quality == Quality::Full {
        // Light pooling and grain texture across the slope, from
        // the core noise field: soft patches, then fine speckle.
        for i in 0..90u32 {
            let u = hash01(seed ^ (i * 31 + 3)).powf(1.25);
            let height = drift_height(u, seed, 1.0);
            if height < 14.0 {
                continue;
            }
            let share = 0.15 + hash01(seed ^ (i * 37 + 5)) * 0.8;
            let px = if left { u * width } else { width - u * width };
            let py = h - height * share;
            let light = snow_light(px, py, share, seed);
            let col = if light.warm > 0.55 { rgb(snow_grade::CREST_WARM) } else { rgb(snow_grade::GLOW) };
            p.soft_ellipse(px, py, 14.0 + light.grain * 26.0, 6.0 + light.grain * 10.0, col.alpha(0.10 + light.glow * 0.13));
        }
        for i in 0..420u32 {
            let u = hash01(seed ^ (i * 41 + 7)).powf(1.3);
            let height = drift_height(u, seed, 1.0);
            if height < 10.0 {
                continue;
            }
            let share = hash01(seed ^ (i * 43 + 11));
            let px = if left { u * width } else { width - u * width };
            let py = h - height * share;
            let grain = fbm2(px / 7.0, py / 7.0, seed ^ 0xBEEF);
            let col = if grain > 0.55 { Color::WHITE } else { rgb(snow_grade::MID) };
            p.circle(px, py, 0.7 + grain * 0.9, col.alpha(0.28 + grain * 0.4));
        }
        // Sastrugi: curved wind ridges following the slope, lit on
        // top with a blue shadow line beneath each.
        let dir = if left { 1.0 } else { -1.0 };
        for r in ripples(seed, 26) {
            let height = drift_height(r.u, seed, 1.0);
            if height < 18.0 {
                continue;
            }
            let x0 = if left { r.u * width } else { width - r.u * width };
            let y0 = h - height * r.share;
            let seg = 7;
            for k in 0..seg {
                let t0 = k as f32 / seg as f32;
                let t1 = (k + 1) as f32 / seg as f32;
                let at = |t: f32| (x0 + dir * r.len * t, y0 + r.len * 0.20 * t + r.bow * (t * std::f32::consts::PI).sin());
                let (ax, ay) = at(t0);
                let (bx, by) = at(t1);
                let fade = (1.0 - t0) * r.strength;
                p.line(ax, ay + 1.8, bx, by + 1.8, 1.7, rgb(snow_grade::GLOW).alpha(0.30 * fade));
                p.line(ax, ay, bx, by, 1.5, Color::WHITE.alpha(0.5 * fade));
            }
        }
        // Fresh powder where the cursor's cuts have refilled:
        // lighter, brighter than settled snow.
        if let Some(f) = field {
            for i in 0..steps {
                let u = i as f32 / steps as f32;
                let fresh = f.fresh_at(u);
                if fresh > 0.05 {
                    let (x, y, _, _) = surface(i);
                    p.soft_ellipse(x, y + 5.0, width / steps as f32 * 1.6, 7.0, rgb(snow_grade::FRESH).alpha(fresh * 0.75));
                }
                // Crumbly cut walls shed grain dots along the edge.
                let edge = f.edge_at(u);
                if edge > 0.25 {
                    let (x, y, _, _) = surface(i);
                    for k in 0..3u32 {
                        let jx = (hash01(seed ^ (i as u32 * 13 + k)) - 0.5) * 9.0;
                        let jy = hash01(seed ^ (i as u32 * 17 + k)) * 9.0;
                        p.circle(x + jx, y + jy, 0.9 + edge, Color::WHITE.alpha(0.5 + edge * 0.4));
                    }
                }
            }
        }
    }
    // Warm crest highlight along the surface, brightest where the
    // snow stands tallest, with a blue line just beneath it.
    for i in 0..steps {
        let (x0, y0, _, h0) = surface(i);
        let (x1, y1, _, h1) = surface(i + 1);
        if h0 > 6.0 {
            let warm = ((h0 + h1) / 220.0).clamp(0.0, 1.0);
            p.line(x0, y0 + 2.6, x1, y1 + 2.6, 1.8, rgb(snow_grade::GLOW).alpha(0.45));
            p.line(x0, y0 + 0.9, x1, y1 + 0.9, 2.1, snow_grade::warm(warm).alpha(0.95));
        }
    }
}

/// Winter's snowman, in the bottom corner with the most room, clear
/// of the bar: beside it when there is room, above its strip when
/// there is not. Circles, a carrot, a scarf, stick arms: our own.
fn snowman(gfx: &Rc<Gfx>, w: f32, h: f32, scale: f32, frame: &Frame, room_l: f32, room_r: f32) -> Result<Option<(PaintLayer, f32, f32)>> {
    let (sw, sh) = (150.0, 196.0);
    let (x, bottom) = if !frame.bar_bottom || room_l >= sw + 16.0 {
        (12.0, h - 4.0)
    } else if room_r >= sw + 16.0 {
        (w - sw - 12.0, h - 4.0)
    } else {
        (12.0, h - 72.0)
    };
    let layer = gfx.layer()?;
    layer.paint(sw, sh, paint_scale(scale, frame.cfg.quality), |p| {
        // Volume and lighting: each ball is a vertical gradient
        // (lit top, blue-shaded underside) with a soft shadow side,
        // a bright rim on the lit side and a ground shadow.
        let ball = |p: &Painter, cx: f32, cy: f32, r: f32| {
            // One colour grade with the drifts: warm crest, lit
            // snow, blue subsurface underside.
            p.ellipse_gradient(cx, cy, r, r * 0.96, &[(0.0, rgb(snow_grade::CREST_WARM)), (0.4, rgb(snow_grade::LIT)), (0.75, rgb(snow_grade::MID)), (1.0, rgb(snow_grade::GLOW))]);
            // Shadow side lower right, warm bounce lower left.
            p.soft_ellipse(cx + r * 0.44, cy + r * 0.4, r * 0.62, r * 0.58, rgb(snow_grade::GLOW).alpha(0.6));
            p.soft_ellipse(cx - r * 0.5, cy + r * 0.52, r * 0.42, r * 0.3, rgb(snow_grade::CREST_WARM).alpha(0.5));
            // Grain texture over the whole ball.
            for i in 0..90u32 {
                let a = hash01((cy as u32) ^ (i * 37 + 1)) * std::f32::consts::TAU;
                let d = r * hash01(i * 41 + 3).sqrt() * 0.92;
                let (gx, gy) = (cx + d * a.cos(), cy + d * a.sin() * 0.94);
                let grain = fbm2(gx / 6.0, gy / 6.0, 0x5EED);
                let col = if grain > 0.55 { Color::WHITE } else { rgb(snow_grade::MID) };
                p.circle(gx, gy, 0.6 + grain * 0.8, col.alpha(0.22 + grain * 0.35));
            }
            // Rim light upper left, cool rim lower right.
            p.arc(cx, cy, r - 1.6, 2.6, 0.62, 0.94, rgb(snow_grade::CREST_WARM).alpha(0.98));
            p.arc(cx, cy, r - 1.8, 1.8, 0.08, 0.3, rgb(snow_grade::GLOW).alpha(0.8));
            // Sparkle glints.
            for i in 0..12u32 {
                let a = hash01((cx as u32) ^ (i * 53)) * std::f32::consts::TAU;
                let d = r * (0.2 + hash01(i * 59 + 3) * 0.68);
                let (gx, gy) = (cx + d * a.cos(), cy + d * a.sin() * 0.9);
                p.line(gx - 2.2, gy, gx + 2.2, gy, 0.9, Color::WHITE.alpha(0.85));
                p.line(gx, gy - 2.2, gx, gy + 2.2, 0.9, Color::WHITE.alpha(0.7));
            }
        };
        p.soft_ellipse(75.0, 192.0, 68.0, 12.0, rgb(snow_grade::CONTACT).alpha(0.55));
        p.soft_ellipse(75.0, 189.0, 46.0, 8.0, rgb(snow_grade::CONTACT).alpha(0.65));
        // Stick arms first, behind the body, tapered by segments.
        for (x0, y0, x1, y1) in [(48.0, 118.0, 12.0, 92.0), (102.0, 118.0, 138.0, 96.0)] {
            p.line(x0, y0, x1, y1, 5.0, rgb(0x6b3f18));
            p.line(x0, y0 - 1.4, x1, y1 - 1.4, 2.0, rgb(0x9c6a34));
        }
        p.line(24.0, 102.0, 15.0, 85.0, 3.4, rgb(0x7a4a1e));
        p.line(126.0, 104.0, 137.0, 87.0, 3.4, rgb(0x7a4a1e));
        ball(p, 75.0, 148.0, 42.0);
        // Ambient occlusion where each ball rests on the next.
        p.soft_ellipse(75.0, 120.0, 30.0, 9.0, rgb(snow_grade::CONTACT).alpha(0.5));
        ball(p, 75.0, 92.0, 30.0);
        p.soft_ellipse(75.0, 68.0, 21.0, 7.0, rgb(snow_grade::CONTACT).alpha(0.45));
        ball(p, 75.0, 48.0, 22.0);
        // Coal buttons with a glint.
        let coal = |p: &Painter, cx: f32, cy: f32, r: f32, seed: u32| {
            let pts: Vec<(f32, f32)> = (0..7)
                .map(|i| {
                    let a = i as f32 * std::f32::consts::TAU / 7.0;
                    let d = r * (0.78 + hash01(seed ^ i) * 0.4);
                    (cx + d * a.cos(), cy + d * a.sin())
                })
                .collect();
            p.polygon(&pts, rgb(0x1d232e));
            p.soft_ellipse(cx - r * 0.3, cy - r * 0.35, r * 0.42, r * 0.3, rgb(0x5a6a80).alpha(0.9));
            p.circle(cx - r * 0.34, cy - r * 0.4, r * 0.26, Color::WHITE.alpha(0.9));
        };
        for (i, y) in [84.0, 100.0, 140.0, 158.0].iter().enumerate() {
            coal(p, 75.0, *y, 3.6, i as u32 * 7 + 1);
        }
        coal(p, 67.0, 43.0, 3.1, 31);
        coal(p, 83.0, 43.0, 3.1, 47);
        p.circle(66.0, 42.0, 1.0, Color::WHITE.alpha(0.9));
        p.circle(82.0, 42.0, 1.0, Color::WHITE.alpha(0.9));
        for (dx, dy) in [(-8.0, 55.0), (-4.0, 58.0), (0.0, 59.0), (4.0, 58.0), (8.0, 55.0)] {
            p.circle(75.0 + dx, dy, 1.7, rgb(0x2e3440).alpha(0.85));
        }
        // The carrot: shaded, ridged, pointing a little up.
        p.polygon_gradient(&[(75.0, 45.0), (106.0, 49.5), (75.0, 54.5)], &[(0.0, rgb(0xf59a4a)), (1.0, rgb(0xc75a16))]);
        for (x, y0, y1) in [(82.0, 46.3, 53.6), (88.0, 47.1, 52.8), (94.0, 47.9, 52.0), (100.0, 48.7, 51.1)] {
            p.line(x, y0, x - 1.2, y1, 1.6, rgb(0xa34a10).alpha(0.75));
            p.line(x + 1.4, y0, x + 0.2, y1, 0.9, rgb(0xffc98a).alpha(0.8));
        }
        p.line(76.0, 46.6, 103.0, 49.6, 1.7, rgb(0xffd9a8).alpha(0.85));
        p.soft_ellipse(58.0, 53.0, 6.0, 5.0, rgb(0xffb7c5).alpha(0.8));
        p.soft_ellipse(92.0, 53.0, 6.0, 5.0, rgb(0xffb7c5).alpha(0.8));
        // The scarf: wrapped band with shading and a striped tail.
        p.fill_gradient(rect(50.0, 63.0, 50.0, 12.0), 6.0, &[(0.0, rgb(0xd95f70)), (0.55, rgb(0xc94f5e)), (1.0, rgb(0x9c3547))], false);
        p.fill_gradient(rect(85.0, 70.0, 14.0, 35.0), 5.0, &[(0.0, rgb(0xc94f5e)), (1.0, rgb(0x93303f))], false);
        // Knit chevrons on the band and tail, stripes and fringe.
        for i in 0..7 {
            let x = 54.0 + i as f32 * 6.4;
            p.line(x, 66.0, x + 3.2, 70.5, 1.5, rgb(0xf2d492).alpha(0.75));
            p.line(x + 3.2, 70.5, x + 6.4, 66.0, 1.5, rgb(0xf2d492).alpha(0.75));
        }
        for i in 0..3 {
            p.line(86.0, 80.0 + i as f32 * 8.0, 98.0, 80.0 + i as f32 * 8.0, 2.4, rgb(0xf2d492).alpha(0.85));
            p.line(88.0 + i as f32 * 4.0, 105.0, 88.0 + i as f32 * 4.0, 113.0, 2.2, rgb(0x93303f));
        }
        for row in 0..5 {
            let y = 74.0 + row as f32 * 6.0;
            p.line(87.0, y, 92.0, y + 3.4, 1.2, rgb(0x7e2838).alpha(0.7));
            p.line(92.0, y + 3.4, 97.0, y, 1.2, rgb(0x7e2838).alpha(0.7));
        }
        // A little snow cap of his own, uneven like the islands'.
        p.ellipse_gradient(75.0, 29.0, 20.0, 8.5, &[(0.0, rgb(0xffffff)), (1.0, rgb(0xc7def5))]);
        p.circle(68.0, 24.0, 6.5, rgb(0xffffff));
        p.circle(80.0, 22.5, 5.0, rgb(0xf4f9ff));
    })?;
    layer.stretch()?;
    layer.visual.SetSize(Vector2 { X: sw * scale, Y: sh * scale })?;
    Ok(Some((layer, x, bottom - sh)))
}

/// Spring's butterfly: two separately flapping wings with veins,
/// spots and scalloped edges, a fuzzy body and antennae, wandering
/// across the screen in the compositor, here for a while and gone
/// for a while. Wings scale about the body, like real flight.
fn butterfly(gfx: &Rc<Gfx>, w: f32, h: f32, scale: f32, quality: Quality) -> Result<(ContainerVisual, Vec<PaintLayer>)> {
    let c = &gfx.compositor;
    let root = c.CreateContainerVisual()?;
    let mut layers = vec![];
    // One wing pair side, painted pointing right; the left side is
    // the same painting mirrored by negative scale.
    let wing = gfx.layer()?;
    wing.paint(64.0, 64.0, scale, |p| {
        // Forewing: scalloped outline, gradient, veins, spots.
        let fore: Vec<(f32, f32)> = (0..=16)
            .map(|i| {
                let a = i as f32 / 16.0 * std::f32::consts::TAU;
                let scallop = 0.9 + 0.1 * (a * 6.0).sin();
                (30.0 + 27.0 * scallop * (a.cos() * 0.5 + 0.5), 26.0 + 19.0 * scallop * a.sin())
            })
            .collect();
        p.polygon_gradient(&fore, &[(0.0, rgb(0xe4c8ff).alpha(0.96)), (0.45, rgb(0xb78ae0).alpha(0.96)), (1.0, rgb(0x7a4ab8).alpha(0.96))]);
        // Hindwing with a tail.
        let hind: Vec<(f32, f32)> = (0..=16)
            .map(|i| {
                let a = i as f32 / 16.0 * std::f32::consts::TAU;
                let scallop = 0.88 + 0.12 * (a * 5.0).sin();
                (28.0 + 21.0 * scallop * (a.cos() * 0.5 + 0.5), 46.0 + 14.0 * scallop * a.sin())
            })
            .collect();
        p.polygon_gradient(&hind, &[(0.0, rgb(0xd8a8f0).alpha(0.96)), (1.0, rgb(0x8a5ac8).alpha(0.96))]);
        p.polygon(&[(42.0, 54.0), (56.0, 62.0), (44.0, 60.0)], rgb(0x8a5ac8).alpha(0.95));
        if quality == Quality::Full {
            // Veins radiating from the body.
            for (tx, ty) in [(52.0, 12.0), (56.0, 24.0), (50.0, 36.0), (44.0, 52.0), (34.0, 58.0)] {
                p.line(4.0, 34.0, tx, ty, 1.2, rgb(0x4a2a6e).alpha(0.65));
            }
            // Eyespots and edge dots.
            for (x, y, r) in [(44.0, 20.0, 5.2), (38.0, 46.0, 4.2)] {
                p.circle(x, y, r, rgb(0x4a2a6e).alpha(0.9));
                p.circle(x, y, r * 0.62, rgb(0xffc46e).alpha(0.95));
                p.circle(x - 1.0, y - 1.0, r * 0.3, Color::WHITE.alpha(0.95));
            }
            for i in 0..7 {
                let a = -0.9 + i as f32 * 0.3;
                p.circle(30.0 + 25.0 * a.cos(), 26.0 + 17.0 * a.sin(), 1.9, Color::WHITE.alpha(0.9));
            }
            p.soft_ellipse(24.0, 18.0, 13.0, 7.0, Color::WHITE.alpha(0.4));
        }
    })?;
    wing.stretch()?;
    let body = gfx.layer()?;
    body.paint(24.0, 64.0, scale, |p| {
        // Fuzzy segmented body, head, eyes, antennae with clubs.
        p.ellipse_gradient(12.0, 36.0, 5.2, 17.0, &[(0.0, rgb(0x6a5480)), (0.5, rgb(0x4a3a5e)), (1.0, rgb(0x2e2438))]);
        for i in 0..6 {
            let y = 26.0 + i as f32 * 4.6;
            p.arc(12.0, y, 4.4, 1.2, 0.28, 0.72, rgb(0x8a74a8).alpha(0.7));
        }
        p.circle(12.0, 16.0, 6.0, rgb(0x3a2e4a));
        p.circle(9.2, 14.6, 2.4, rgb(0x181020));
        p.circle(14.8, 14.6, 2.4, rgb(0x181020));
        p.circle(8.6, 13.8, 0.9, Color::WHITE.alpha(0.95));
        p.circle(14.2, 13.8, 0.9, Color::WHITE.alpha(0.95));
        for side in [-1.0f32, 1.0] {
            p.line(12.0, 11.0, 12.0 + side * 9.0, 2.0, 1.7, rgb(0x3a2e4a));
            p.circle(12.0 + side * 9.6, 1.8, 2.2, rgb(0xffc46e));
        }
    })?;
    body.stretch()?;
    // Wings anchored at the body, flapping out of the page by scale.
    for mirror in [1.0f32, -1.0] {
        let v = c.CreateSpriteVisual()?;
        let (vw, vh) = (64.0 * scale, 64.0 * scale);
        v.SetSize(Vector2 { X: vw, Y: vh })?;
        v.SetOffset(Vector3 { X: if mirror > 0.0 { 0.0 } else { -vw }, Y: 0.0, Z: 0.0 })?;
        v.SetCenterPoint(Vector3 { X: if mirror > 0.0 { 0.0 } else { vw }, Y: vh / 2.0, Z: 0.0 })?;
        v.SetBrush(wing.brush())?;
        let ease = c.CreateCubicBezierEasingFunction(Vector2 { X: 0.4, Y: 0.0 }, Vector2 { X: 0.6, Y: 1.0 })?;
        let a = c.CreateScalarKeyFrameAnimation()?;
        for (t, s) in [(0.0, 1.0), (0.32, 0.34), (0.55, 0.92), (0.78, 0.42), (1.0, 1.0)] {
            a.InsertKeyFrameWithEasingFunction(t, mirror * s, &ease)?;
        }
        a.SetDuration(span(Duration::from_millis(460)))?;
        a.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
        v.StartAnimation(h!("Scale.X"), &a)?;
        // Slight rise and fall with each flap.
        let a = c.CreateScalarKeyFrameAnimation()?;
        for (t, s) in [(0.0, 1.0), (0.5, 0.94), (1.0, 1.0)] {
            a.InsertKeyFrameWithEasingFunction(t, s, &ease)?;
        }
        a.SetDuration(span(Duration::from_millis(460)))?;
        a.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
        v.StartAnimation(h!("Scale.Y"), &a)?;
        root.Children()?.InsertAtTop(&v)?;
    }
    let bv = c.CreateSpriteVisual()?;
    bv.SetSize(Vector2 { X: 24.0 * scale, Y: 64.0 * scale })?;
    bv.SetOffset(Vector3 { X: -12.0 * scale, Y: 0.0, Z: 0.0 })?;
    bv.SetBrush(body.brush())?;
    root.Children()?.InsertAtTop(&bv)?;
    layers.push(wing);
    layers.push(body);
    // The path: in from the left flowers, wandering with bobbing,
    // out at the right, home again while invisible. 48s a round.
    let path = [(0.0, 0.06, 0.78), (0.08, 0.18, 0.60), (0.16, 0.30, 0.70), (0.24, 0.42, 0.52), (0.32, 0.55, 0.64), (0.40, 0.68, 0.48), (0.48, 0.84, 0.58), (0.56, 1.04, 0.50), (1.0, 0.06, 0.78)];
    let ease = c.CreateCubicBezierEasingFunction(Vector2 { X: 0.4, Y: 0.0 }, Vector2 { X: 0.6, Y: 1.0 })?;
    for (name, pick) in [(h!("Offset.X"), 1usize), (h!("Offset.Y"), 2usize)] {
        let a = c.CreateScalarKeyFrameAnimation()?;
        for k in &path {
            let value = if pick == 1 { k.1 * w * scale } else { k.2 * h * scale };
            a.InsertKeyFrameWithEasingFunction(k.0, value, &ease)?;
        }
        a.SetDuration(span(Duration::from_secs(48)))?;
        a.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
        root.StartAnimation(name, &a)?;
    }
    // Banking into turns.
    let a = c.CreateScalarKeyFrameAnimation()?;
    for (t, deg) in [(0.0, 8.0), (0.16, -10.0), (0.32, 12.0), (0.48, -8.0), (0.56, 6.0), (1.0, 8.0)] {
        a.InsertKeyFrameWithEasingFunction(t, deg, &ease)?;
    }
    a.SetDuration(span(Duration::from_secs(48)))?;
    a.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
    root.StartAnimation(h!("RotationAngleInDegrees"), &a)?;
    let a = c.CreateScalarKeyFrameAnimation()?;
    for (t, o) in [(0.0, 0.0), (0.04, 1.0), (0.48, 1.0), (0.54, 0.0), (1.0, 0.0)] {
        a.InsertKeyFrameWithEasingFunction(t, o, &ease)?;
    }
    a.SetDuration(span(Duration::from_secs(48)))?;
    a.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
    root.StartAnimation(h!("Opacity"), &a)?;
    Ok((root, layers))
}
