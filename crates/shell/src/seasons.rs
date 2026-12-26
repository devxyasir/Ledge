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
use ledge_core::seasons::{counts_for, particle_style, pile_full_secs, pile_scale, total, RunState, Season, SeasonsCfg, Where};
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
                    Ok((root, particles, keep)) => {
                        let _ = b._target.SetRoot(&root);
                        b.sig = sig;
                        b.particles = particles;
                        b._keep = keep;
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
                    let (root, particles, keep) = build(gfx, m, scale, ctx, frame, season).inspect_err(|_| win::destroy(win))?;
                    target.SetRoot(&root)?;
                    Ok(Built { win, _target: target, sig, particles, shown: true, _keep: keep })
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
}

impl Drop for Seasons {
    fn drop(&mut self) {
        if let Some(b) = self.built.take() {
            win::destroy(b.win);
        }
    }
}

/// Build the whole visual tree for one screen. Sizes below are units
/// of the interface unless they are multiplied by `scale` into the
/// physical pixels the compositor works in.
fn build(gfx: &Rc<Gfx>, m: &Monitor, scale: f32, ctx: Ctx, frame: &Frame, season: Season) -> Result<(ContainerVisual, usize, Vec<PaintLayer>)> {
    let c = &gfx.compositor;
    let root = c.CreateContainerVisual()?;
    let mut keep: Vec<PaintLayer> = vec![];
    let still = frame.run == RunState::Still;
    let (w, h) = (ctx.w, ctx.h);
    let px = |u: f32| u * scale;

    if frame.cfg.tint {
        for v in tint_edges(gfx, w, h, scale, tint_color(season))? {
            root.Children()?.InsertAtTop(&v)?;
        }
    }
    if season == Season::Summer && frame.cfg.piles {
        let (sun, mut layers) = sun(gfx, w, scale, still)?;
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
            let layer = gfx.layer()?;
            layer.paint(width, 170.0, scale, |p| corner(p, width, season, left))?;
            layer.stretch()?;
            let x = if left { 0.0 } else { w - width };
            layer.visual.SetOffset(Vector3 { X: px(x), Y: px(h - 170.0), Z: 0.0 })?;
            layer.visual.SetSize(Vector2 { X: px(width), Y: px(170.0) })?;
            // Grow from the corner it stands in.
            layer.visual.SetCenterPoint(Vector3 { X: if left { 0.0 } else { px(width) }, Y: px(170.0), Z: 0.0 })?;
            grow(&layer.visual.cast()?, frame, still)?;
            root.Children()?.InsertAtTop(&layer.visual)?;
            keep.push(layer);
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
        let (v, layer) = butterfly(gfx, w, h, scale)?;
        root.Children()?.InsertAtTop(&v)?;
        keep.push(layer);
    }

    let mut particles = 0;
    if frame.cfg.particles && !still {
        let counts = counts_for(frame.cfg.intensity, m.w, m.h);
        particles = total(counts);
        let colors = particle_colors(season);
        let mut sprites = vec![];
        for col in &colors {
            let l = gfx.layer()?;
            let col = *col;
            l.paint(28.0, 28.0, scale, |p| sprite(p, season, col, frame.evening))?;
            l.stretch()?;
            sprites.push(l);
        }
        let pool = c.CreateContainerVisual()?;
        let mut n = 0u32;
        for (layer, count) in counts.iter().enumerate() {
            let style = particle_style(season, layer);
            for _ in 0..*count {
                n += 1;
                let seed = n * 31 + layer as u32 * 101;
                let (fx, fp, fs, fv) = (spread(seed), spread(seed + 1), spread(seed + 2), spread(seed + 3));
                let size = style.size.0 + (style.size.1 - style.size.0) * fs;
                let d = px(size);
                let v = c.CreateSpriteVisual()?;
                v.SetSize(Vector2 { X: d, Y: d })?;
                v.SetCenterPoint(Vector3 { X: d / 2.0, Y: d / 2.0, Z: 0.0 })?;
                v.SetBrush(sprites[(n as usize) % sprites.len()].brush())?;
                pool.Children()?.InsertAtTop(&v)?;
                let firefly = season == Season::Summer && frame.evening;
                // Fireflies: fewer of them, slower, wandering more,
                // and breathing by size so the fall's own fade at
                // the ends of the screen stays honest.
                let speed = (style.speed.0 + (style.speed.1 - style.speed.0) * fv) * if firefly { 0.4 } else { 1.0 };
                let opacity = style.opacity * if firefly && fv > 0.45 { 0.0 } else { 1.0 };
                let secs = (h + 60.0) / speed.max(1.0);
                falling(&v.cast()?, px(fx * w), px(-30.0), px(h + 20.0), secs, fp, px(style.sway * if firefly { 1.7 } else { 1.0 }), 3.0 + 3.0 * fs, style.spin, opacity)?;
                if firefly && opacity > 0.0 {
                    twinkle(&v.cast()?, 1.6 + 1.8 * fs, fp)?;
                }
            }
        }
        root.Children()?.InsertAtTop(&pool)?;
        keep.extend(sprites);
    }
    Ok((root, particles, keep))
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
    let depth = 110.0 * scale;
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
        for (at, a) in [(0.0, 0.20), (1.0, 0.0)] {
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

/// Summer's sun in the top corner: a radial glow breathing slowly,
/// and light rays turning once in four minutes. In still mode both
/// stand as painted.
fn sun(gfx: &Rc<Gfx>, w: f32, scale: f32, still: bool) -> Result<(ContainerVisual, Vec<PaintLayer>)> {
    let c = &gfx.compositor;
    let root = c.CreateContainerVisual()?;
    let (cx, cy) = ((w - 84.0) * scale, 76.0 * scale);
    // The rays, painted once and turned by the compositor.
    let rays = gfx.layer()?;
    rays.paint(640.0, 640.0, scale, |p| {
        for i in 0..12 {
            let a = i as f32 * std::f32::consts::TAU / 12.0;
            let half = 0.055;
            let (r0, r1) = (40.0, 318.0);
            let at = |ang: f32, r: f32| (320.0 + r * ang.cos(), 320.0 + r * ang.sin());
            p.polygon(&[at(a - half, r0), at(a + half, r0), at(a + half * 2.2, r1), at(a - half * 2.2, r1)], rgb(0xffd76e).alpha(if i % 2 == 0 { 0.10 } else { 0.045 }));
        }
    })?;
    rays.stretch()?;
    rays.visual.SetSize(Vector2 { X: 640.0 * scale, Y: 640.0 * scale })?;
    rays.visual.SetOffset(Vector3 { X: cx - 320.0 * scale, Y: cy - 320.0 * scale, Z: 0.0 })?;
    rays.visual.SetCenterPoint(Vector3 { X: 320.0 * scale, Y: 320.0 * scale, Z: 0.0 })?;
    if !still {
        turning(&rays.visual.cast()?, 240.0)?;
    }
    root.Children()?.InsertAtTop(&rays.visual)?;
    // The glow itself.
    let brush = c.CreateRadialGradientBrush()?;
    for (at, a) in [(0.0, 0.85), (0.35, 0.45), (0.7, 0.16), (1.0, 0.0)] {
        brush.ColorStops()?.Append(&c.CreateColorGradientStopWithOffsetAndColor(at, ui_color(rgb(0xffd76e).alpha(a)))?)?;
    }
    let glow = c.CreateSpriteVisual()?;
    let d = 460.0 * scale;
    glow.SetSize(Vector2 { X: d, Y: d })?;
    glow.SetOffset(Vector3 { X: cx - d / 2.0, Y: cy - d / 2.0, Z: 0.0 })?;
    glow.SetBrush(&brush)?;
    if !still {
        pulsing(&glow.cast()?, 9.0, 0.82, 1.0, 0.0)?;
    }
    root.Children()?.InsertAtTop(&glow)?;
    Ok((root, vec![rays]))
}

/// One particle's face, painted once per colour and shared by the
/// whole pool: a snowflake's soft dot, a petal, a mote or firefly,
/// a leaf. Own-drawn shapes only.
fn sprite(p: &Painter, season: Season, col: Color, evening: bool) {
    match season {
        Season::Winter => {
            p.circle(14.0, 14.0, 12.0, col.alpha(0.28));
            p.circle(14.0, 14.0, 8.0, col.alpha(0.65));
            p.circle(14.0, 14.0, 4.6, col);
        }
        Season::Spring => {
            p.ellipse(14.0, 14.0, 11.0, 7.0, col.alpha(0.92));
            p.ellipse(11.0, 11.5, 5.5, 3.2, Color::WHITE.alpha(0.45));
        }
        Season::Summer if evening => {
            p.circle(14.0, 14.0, 13.0, rgb(0xd8f78a).alpha(0.30));
            p.circle(14.0, 14.0, 7.0, rgb(0xeaffa8).alpha(0.75));
            p.circle(14.0, 14.0, 3.4, rgb(0xffffff));
        }
        Season::Summer => {
            p.circle(14.0, 14.0, 10.0, col.alpha(0.35));
            p.circle(14.0, 14.0, 4.2, col.alpha(0.9));
        }
        Season::Autumn => {
            p.polygon(&[(14.0, 2.0), (23.0, 10.0), (20.0, 21.0), (14.0, 17.0), (8.0, 21.0), (5.0, 10.0)], col.alpha(0.95));
            p.line(14.0, 17.0, 14.0, 26.0, 2.0, rgb(0x7a4a1e));
            p.line(14.0, 6.0, 14.0, 17.0, 1.4, col.alpha(0.6).mix(Color::BLACK, 0.25));
        }
    }
}

/// The corner decoration, painted into a strip along the bottom of
/// the screen: uneven mounds and what lives on them. `left` mirrors
/// the painting so both corners lean into the screen the same way.
fn corner(p: &Painter, width: f32, season: Season, left: bool) {
    let h = 170.0;
    let x = |u: f32| if left { u } else { width - u };
    // Three uneven mounds, the tall one at the corner itself.
    let mounds = [(0.10, 0.46, 52.0), (0.38, 0.34, 34.0), (0.66, 0.26, 22.0), (0.90, 0.18, 13.0)];
    let (base, shade) = match season {
        Season::Winter => (rgb(0xffffff), rgb(0xc9def5)),
        Season::Spring => (rgb(0x6db85f), rgb(0x4e8f45)),
        Season::Summer => (rgb(0xf2d492), rgb(0xe0bc72)),
        Season::Autumn => (rgb(0xd97a2e), rgb(0xa85a24)),
    };
    for (i, (fx, fr, ry)) in mounds.iter().enumerate() {
        let cx = x(width * fx);
        let rx = width * fr;
        p.ellipse(cx, h + 6.0, rx, ry + 10.0, shade.alpha(0.85));
        p.ellipse(cx, h + 2.0, rx * 0.94, *ry, base.alpha(0.97));
        if season == Season::Autumn && i % 2 == 1 {
            p.ellipse(cx, h - ry * 0.4, rx * 0.6, ry * 0.55, rgb(0xe8a33d).alpha(0.8));
        }
    }
    // What stands on the mounds, spread by the same fixed seeds.
    for i in 0..26u32 {
        let fx = spread(i * 41 + 7);
        let cx = x(14.0 + fx * (width - 28.0).max(1.0));
        let top = h - 8.0 - (1.0 - fx) * 44.0 * spread(i * 43 + 3) - spread(i * 47 + 5) * 14.0;
        match season {
            Season::Winter => {
                if i % 3 == 0 {
                    p.circle(cx, top, 1.8, Color::WHITE.alpha(0.95));
                    p.line(cx - 4.0, top, cx + 4.0, top, 1.1, Color::WHITE.alpha(0.7));
                    p.line(cx, top - 4.0, cx, top + 4.0, 1.1, Color::WHITE.alpha(0.7));
                } else {
                    p.circle(cx, top + 6.0, 2.4, rgb(0xdcecfb).alpha(0.8));
                }
            }
            Season::Spring => {
                let tall = 12.0 + spread(i * 53 + 1) * 16.0;
                p.line(cx, top + 12.0, cx - 3.0, top + 12.0 - tall, 1.7, rgb(0x4e8f45));
                p.line(cx + 3.0, top + 12.0, cx + 6.0, top + 12.0 - tall * 0.8, 1.7, rgb(0x74c06e));
                if i % 2 == 0 {
                    let col = [rgb(0xff9ec4), rgb(0xffffff), rgb(0xffd76e), rgb(0xb78ae0)][(i / 2) as usize % 4];
                    let (fx2, fy) = (cx + 1.5, top + 10.0 - tall);
                    for k in 0..5 {
                        let a = k as f32 * std::f32::consts::TAU / 5.0;
                        p.circle(fx2 + 3.4 * a.cos(), fy + 3.4 * a.sin(), 2.8, col);
                    }
                    p.circle(fx2, fy, 2.0, rgb(0xffc46e));
                }
            }
            Season::Summer => {
                if i % 3 == 0 {
                    // A shell: fan arcs on the sand.
                    p.arc(cx, top + 8.0, 8.0, 2.4, 0.22, 0.78, rgb(0xf5b8a0));
                    p.arc(cx, top + 8.0, 4.8, 2.0, 0.22, 0.78, rgb(0xe88a7a));
                    p.line(cx, top + 8.0, cx - 6.0, top + 2.0, 1.4, rgb(0xe88a7a).alpha(0.8));
                    p.line(cx, top + 8.0, cx + 6.0, top + 2.0, 1.4, rgb(0xe88a7a).alpha(0.8));
                } else if i % 3 == 1 {
                    // A green leaf resting there.
                    p.ellipse(cx, top + 6.0, 9.0, 4.6, rgb(0x5da85a).alpha(0.9));
                    p.line(cx - 8.0, top + 6.0, cx + 8.0, top + 6.0, 1.3, rgb(0x3f7a3c));
                } else {
                    p.circle(cx, top + 8.0, 2.2, rgb(0xffffff).alpha(0.85));
                }
            }
            Season::Autumn => {
                let col = [rgb(0xe8762c), rgb(0xc94f1e), rgb(0xe8a33d), rgb(0x9c5a24)][i as usize % 4];
                let s = 6.0 + spread(i * 59 + 2) * 5.0;
                let turn = spread(i * 61 + 4) * std::f32::consts::TAU;
                let at = |dx: f32, dy: f32| (cx + dx * turn.cos() - dy * turn.sin(), top + 6.0 + dx * turn.sin() + dy * turn.cos());
                p.polygon(&[at(0.0, -s), at(s * 0.8, 0.0), at(s * 0.4, s * 0.7), at(-s * 0.4, s * 0.7), at(-s * 0.8, 0.0)], col.alpha(0.95));
            }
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
    layer.paint(sw, sh, scale, |p| {
        let snow = rgb(0xffffff);
        let shade = rgb(0xd7e7f7);
        p.ellipse(75.0, 188.0, 56.0, 10.0, rgb(0xb9d2ee).alpha(0.65));
        // Stick arms first, behind the body.
        p.line(48.0, 118.0, 12.0, 92.0, 4.5, rgb(0x7a4a1e));
        p.line(24.0, 102.0, 16.0, 86.0, 3.5, rgb(0x7a4a1e));
        p.line(102.0, 118.0, 138.0, 96.0, 4.5, rgb(0x7a4a1e));
        p.line(126.0, 104.0, 136.0, 88.0, 3.5, rgb(0x7a4a1e));
        p.circle(75.0, 148.0, 42.0, snow);
        p.ellipse(88.0, 158.0, 30.0, 34.0, shade.alpha(0.55));
        p.circle(75.0, 92.0, 30.0, snow);
        p.ellipse(84.0, 100.0, 20.0, 24.0, shade.alpha(0.5));
        p.circle(75.0, 48.0, 22.0, snow);
        // Buttons, eyes, smile.
        for y in [84.0, 100.0, 140.0, 158.0] {
            p.circle(75.0, y, 3.2, rgb(0x2e3440));
        }
        p.circle(67.0, 43.0, 2.8, rgb(0x2e3440));
        p.circle(83.0, 43.0, 2.8, rgb(0x2e3440));
        for (dx, dy) in [(-8.0, 55.0), (-4.0, 58.0), (0.0, 59.0), (4.0, 58.0), (8.0, 55.0)] {
            p.circle(75.0 + dx, dy, 1.7, rgb(0x2e3440).alpha(0.85));
        }
        // The carrot, and rosy cheeks.
        p.polygon(&[(75.0, 46.0), (104.0, 51.0), (75.0, 54.0)], rgb(0xe8762c));
        p.circle(58.0, 53.0, 5.0, rgb(0xffb7c5).alpha(0.75));
        p.circle(92.0, 53.0, 5.0, rgb(0xffb7c5).alpha(0.75));
        // The scarf, with its tail down the front.
        p.fill(rect(52.0, 64.0, 46.0, 11.0), 5.5, rgb(0xc94f5e));
        p.fill(rect(86.0, 70.0, 13.0, 34.0), 5.0, rgb(0xb03e4e));
        for i in 0..3 {
            p.line(88.0 + i as f32 * 4.0, 104.0, 88.0 + i as f32 * 4.0, 112.0, 2.2, rgb(0xb03e4e));
        }
        // A little snow cap of his own.
        p.ellipse(75.0, 29.0, 20.0, 8.0, snow);
        p.circle(75.0, 22.0, 6.0, snow);
    })?;
    layer.stretch()?;
    layer.visual.SetSize(Vector2 { X: sw * scale, Y: sh * scale })?;
    Ok(Some((layer, x, bottom - sh)))
}

/// Spring's butterfly: own-drawn wings, a wandering path across the
/// screen in the compositor, here for a while and then gone for a
/// while. The wings flap by scale; the whole thing is one visual.
fn butterfly(gfx: &Rc<Gfx>, w: f32, h: f32, scale: f32) -> Result<(SpriteVisual, PaintLayer)> {
    let c = &gfx.compositor;
    let layer = gfx.layer()?;
    layer.paint(56.0, 46.0, scale, |p| {
        p.ellipse(15.0, 15.0, 14.0, 10.0, rgb(0xb78ae0).alpha(0.92));
        p.ellipse(41.0, 15.0, 14.0, 10.0, rgb(0xd8a8f0).alpha(0.92));
        p.ellipse(17.0, 33.0, 11.0, 8.0, rgb(0x9c6ad0).alpha(0.92));
        p.ellipse(39.0, 33.0, 11.0, 8.0, rgb(0xb78ae0).alpha(0.92));
        p.circle(13.0, 13.0, 3.4, rgb(0xffffff).alpha(0.8));
        p.circle(43.0, 13.0, 3.4, rgb(0xffffff).alpha(0.8));
        p.line(28.0, 8.0, 28.0, 40.0, 4.0, rgb(0x4a3a5e));
        p.line(28.0, 9.0, 20.0, 2.0, 1.8, rgb(0x4a3a5e));
        p.line(28.0, 9.0, 36.0, 2.0, 1.8, rgb(0x4a3a5e));
    })?;
    layer.stretch()?;
    let v = c.CreateSpriteVisual()?;
    let (vw, vh) = (56.0 * scale, 46.0 * scale);
    v.SetSize(Vector2 { X: vw, Y: vh })?;
    v.SetCenterPoint(Vector3 { X: vw / 2.0, Y: vh / 2.0, Z: 0.0 })?;
    v.SetBrush(layer.brush())?;
    // The path: in from the left flowers, wandering, out at the
    // right, and home again while invisible. 48 seconds a round,
    // seen for about the first twenty of them.
    let path = [(0.0, 0.06, 0.78), (0.10, 0.22, 0.58), (0.20, 0.38, 0.68), (0.30, 0.55, 0.45), (0.40, 0.72, 0.60), (0.48, 0.90, 0.42), (0.56, 1.04, 0.55), (1.0, 0.06, 0.78)];
    let ease = c.CreateCubicBezierEasingFunction(Vector2 { X: 0.4, Y: 0.0 }, Vector2 { X: 0.6, Y: 1.0 })?;
    for (name, pick) in [(h!("Offset.X"), 1usize), (h!("Offset.Y"), 2usize)] {
        let a = c.CreateScalarKeyFrameAnimation()?;
        for k in &path {
            let value = if pick == 1 { k.1 * w * scale } else { k.2 * h * scale };
            a.InsertKeyFrameWithEasingFunction(k.0, value, &ease)?;
        }
        a.SetDuration(span(Duration::from_secs(48)))?;
        a.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
        v.StartAnimation(name, &a)?;
    }
    let a = c.CreateScalarKeyFrameAnimation()?;
    for (t, o) in [(0.0, 0.0), (0.04, 1.0), (0.48, 1.0), (0.54, 0.0), (1.0, 0.0)] {
        a.InsertKeyFrameWithEasingFunction(t, o, &ease)?;
    }
    a.SetDuration(span(Duration::from_secs(48)))?;
    a.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
    v.StartAnimation(h!("Opacity"), &a)?;
    // Wings: a quick squeeze and open, for ever.
    let a = c.CreateScalarKeyFrameAnimation()?;
    for (t, s) in [(0.0, 1.0), (0.5, 0.55), (1.0, 1.0)] {
        a.InsertKeyFrameWithEasingFunction(t, s, &ease)?;
    }
    a.SetDuration(span(Duration::from_millis(420)))?;
    a.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
    v.StartAnimation(h!("Scale.X"), &a)?;
    Ok((v, layer))
}
