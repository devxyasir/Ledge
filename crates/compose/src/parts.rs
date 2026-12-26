//! Small things that move on top of painted content. The compositor runs all of them; once
//! started they cost the program nothing. Sizes are physical pixels.
use crate::gfx::{Gfx, Layer};
use crate::glass::{fade, go, put, span, ui_color};
use crate::painter::TextStyle;
use ledge_motion::Spring;
use ledge_shapes::color::Color;
use ledge_shapes::{rect, Rect};
use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;
use windows::core::*;
use windows::UI::Composition::*;
use windows_numerics::{Vector2, Vector3};

fn v2(x: f32, y: f32) -> Vector2 {
    Vector2 { X: x, Y: y }
}
fn v3(x: f32, y: f32) -> Vector3 {
    Vector3 { X: x, Y: y, Z: 0.0 }
}

/// Move a visual to a place, on a spring or at once.
pub fn glide(v: &impl Interface, x: f32, y: f32, on: Option<Spring>) -> Result<()> {
    let v: Visual = v.cast()?;
    match on {
        Some(s) => {
            go(&v, h!("Offset.X"), None, x, Some(s), Duration::ZERO)?;
            go(&v, h!("Offset.Y"), None, y, Some(s), Duration::ZERO)
        }
        None => {
            v.SetOffset(v3(x, y))?;
            put(&v, h!("Offset.X"), x)?;
            put(&v, h!("Offset.Y"), y)
        }
    }
}

/// A rounded outline or highlight that glides from place to place.
pub struct Frame {
    pub visual: ShapeVisual,
    geo: CompositionRoundedRectangleGeometry,
    shape: CompositionSpriteShape,
    line: f32,
    at: Cell<Option<Rect>>,
}

impl Frame {
    /// `line`: thickness of the outline; 0 for a filled highlight.
    pub fn new(gfx: &Gfx, area: (f32, f32), line: f32, col: Color) -> Result<Frame> {
        let c = &gfx.compositor;
        let visual = c.CreateShapeVisual()?;
        visual.SetSize(v2(area.0, area.1))?;
        visual.SetOpacity(0.0)?;
        let geo = c.CreateRoundedRectangleGeometry()?;
        let shape = c.CreateSpriteShapeWithGeometry(&geo)?;
        if line > 0.0 {
            shape.SetStrokeThickness(line)?;
        }
        visual.Shapes()?.Append(&shape)?;
        let f = Frame { visual, geo, shape, line, at: Cell::new(None) };
        f.color(gfx, col)?;
        Ok(f)
    }
    pub fn color(&self, gfx: &Gfx, col: Color) -> Result<()> {
        let b = gfx.compositor.CreateColorBrushWithColor(ui_color(col))?;
        if self.line > 0.0 {
            self.shape.SetStrokeBrush(&b)
        } else {
            self.shape.SetFillBrush(&b)
        }
    }
    pub fn at(&self) -> Option<Rect> {
        self.at.get()
    }
    /// Glides when it is already showing, otherwise appears in place.
    pub fn go(&self, r: Rect, radius: f32, on: Option<Spring>, time: Duration) -> Result<()> {
        let was = self.at.replace(Some(r));
        if was == Some(r) {
            return Ok(());
        }
        let i = self.line / 2.0;
        let a = r.inset(i, i);
        let q = (radius - i).max(0.0).min(a.w / 2.0).min(a.h / 2.0);
        self.geo.SetCornerRadius(v2(q, q))?;
        match on.filter(|_| was.is_some()) {
            Some(k) => self.shape_to(a, k)?,
            None => {
                self.geo.SetOffset(v2(a.x, a.y))?;
                self.geo.SetSize(v2(a.w, a.h))?;
                Self::parts(a).into_iter().try_for_each(|(n, v)| put(&self.geo, n, v))?;
            }
        }
        if was.is_none() {
            fade(&self.visual, None, 1.0, time, Duration::ZERO)?;
        }
        Ok(())
    }
    fn shape_to(&self, a: Rect, on: Spring) -> Result<()> {
        Self::parts(a).into_iter().try_for_each(|(n, v)| go(&self.geo, n, None, v, Some(on), Duration::ZERO))
    }
    fn parts(a: Rect) -> [(&'static HSTRING, f32); 4] {
        [(h!("Offset.X"), a.x), (h!("Offset.Y"), a.y), (h!("Size.X"), a.w), (h!("Size.Y"), a.h)]
    }
    /// Draw in by `by` under a finger, and out again with 0.
    pub fn squeeze(&self, by: f32, on: Option<Spring>) -> Result<()> {
        let i = self.line / 2.0 + by;
        match (self.at.get(), on) {
            (Some(r), Some(s)) => self.shape_to(r.inset(i, i), s),
            _ => Ok(()),
        }
    }
    pub fn hide(&self, time: Duration) -> Result<()> {
        if self.at.take().is_some() {
            fade(&self.visual, None, 0.0, time, Duration::ZERO)?;
        }
        Ok(())
    }
}

/// Bars that dance to the music.
pub struct Wave {
    pub visual: ShapeVisual,
    props: CompositionPropertySet,
    shapes: Vec<CompositionSpriteShape>,
}
const BAR: [&HSTRING; 5] = [h!("a"), h!("b"), h!("c"), h!("d"), h!("e")];

impl Wave {
    pub fn new(gfx: &Gfx, r: Rect, col: Color) -> Result<Wave> {
        let c = &gfx.compositor;
        let visual = c.CreateShapeVisual()?;
        visual.SetSize(v2(r.w, r.h))?;
        visual.SetOffset(v3(r.x, r.y))?;
        let props = c.CreatePropertySet()?;
        let step = r.w / BAR.len() as f32;
        let w = (step * 0.62).round().max(2.0);
        let mut shapes = vec![];
        for (i, n) in BAR.iter().enumerate() {
            props.InsertScalar(n, 0.0)?;
            let geo = c.CreateRoundedRectangleGeometry()?;
            geo.SetCornerRadius(v2(w / 2.0, w / 2.0))?;
            let x = (i as f32 * step + (step - w) / 2.0).round();
            let tall = format!("({w} + ({} - {w}) * p.{n})", r.h);
            for (name, e) in [(h!("Size"), format!("Vector2({w}, {tall})")), (h!("Offset"), format!("Vector2({x}, ({} - {tall}) / 2)", r.h))] {
                let e = c.CreateExpressionAnimationWithExpression(&HSTRING::from(e))?;
                e.SetReferenceParameter(h!("p"), &props)?;
                geo.StartAnimation(name, &e)?;
            }
            let s = c.CreateSpriteShapeWithGeometry(&geo)?;
            visual.Shapes()?.Append(&s)?;
            shapes.push(s);
        }
        let w = Wave { visual, props, shapes };
        w.color(gfx, col)?;
        Ok(w)
    }
    pub fn color(&self, gfx: &Gfx, col: Color) -> Result<()> {
        let b = gfx.compositor.CreateColorBrushWithColor(ui_color(col))?;
        self.shapes.iter().try_for_each(|s| s.SetFillBrush(&b))
    }
    /// Loudness of each bar, 0–1; it is reached in `time`.
    pub fn set(&self, levels: &[f32; 5], time: Duration) -> Result<()> {
        let c = self.props.Compositor()?;
        for (n, v) in BAR.iter().zip(levels) {
            let a = c.CreateScalarKeyFrameAnimation()?;
            a.InsertKeyFrameWithEasingFunction(1.0, v.clamp(0.0, 1.0), &c.CreateLinearEasingFunction()?)?;
            a.SetDuration(span(time))?;
            self.props.StartAnimation(n, &a)?;
        }
        Ok(())
    }
}

/// A line of text too long for its place, passing by with soft edges.
pub struct Marquee {
    pub visual: SpriteVisual,
    _text: Layer,
    _mask: Layer,
}
impl Marquee {
    pub fn new(gfx: &Rc<Gfx>, r: Rect, scale: f32, text: &str, style: TextStyle) -> Result<Marquee> {
        let c = &gfx.compositor;
        // The edge on the left lies before the text, so its first letter is whole at rest.
        const SOFT: f32 = 8.0;
        let r = rect(r.x - SOFT * scale, r.y, r.w + SOFT * scale, r.h);
        let one = gfx.shared.measure(text, style.size, style.weight, None).0.ceil() + 36.0;
        let (w, h) = (r.w / scale, r.h / scale);
        let line = gfx.layer()?;
        line.paint(one + w, h, scale, |p| {
            p.text(text, rect(SOFT, 0.0, one, h), style);
            p.text(text, rect(SOFT + one, 0.0, one, h), style);
        })?;
        let mask = gfx.layer()?;
        mask.paint(w, h, scale, |p| {
            let white = Color::WHITE;
            p.fill_gradient(p.area(), 0.0, &[(0.0, white.alpha(0.0)), (SOFT / w, white), (0.9, white), (1.0, white.alpha(0.0))], true)
        })?;
        let b = c.CreateMaskBrush()?;
        b.SetSource(line.brush())?;
        b.SetMask(mask.brush())?;
        let visual = c.CreateSpriteVisual()?;
        visual.SetSize(v2(r.w, r.h))?;
        visual.SetOffset(v3(r.x, r.y))?;
        visual.SetBrush(&b)?;
        // Rest, pass by, rest again.
        let a = c.CreateScalarKeyFrameAnimation()?;
        let linear = c.CreateLinearEasingFunction()?;
        let (rest, go) = (3.0, one / 32.0);
        a.InsertKeyFrame(0.0, 0.0)?;
        a.InsertKeyFrame(rest / (rest + go), 0.0)?;
        a.InsertKeyFrameWithEasingFunction(1.0, -(one * scale).round(), &linear)?;
        a.SetDuration(span(Duration::from_secs_f32(rest + go)))?;
        a.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
        line.brush().StartAnimation(h!("Offset.X"), &a)?;
        Ok(Marquee { visual, _text: line, _mask: mask })
    }
}

/// Let a strip of scrolled content fade out at the edges of its view instead of being cut off.
/// `scroller` moves the strips, `y` is the strip's place on it, `view` and `total` are heights.
pub fn soft_edges(gfx: &Gfx, strip: &Layer, scroller: &Visual, y: f32, view: f32, total: f32, soft: f32) -> Result<()> {
    let c = &gfx.compositor;
    let g = c.CreateLinearGradientBrush()?;
    g.SetMappingMode(CompositionMappingMode::Absolute)?;
    g.SetStartPoint(v2(0.0, 0.0))?;
    g.SetEndPoint(v2(0.0, view))?;
    let expr = |e: String| -> Result<ExpressionAnimation> {
        let e = c.CreateExpressionAnimationWithExpression(&HSTRING::from(e))?;
        e.SetReferenceParameter(h!("s"), scroller)?;
        Ok(e)
    };
    // Nothing fades at an end that has been reached.
    let top = format!("Clamp(-s.Offset.Y, 0, {soft}) / {view}");
    let bottom = format!("1 - Clamp({total} - {view} + s.Offset.Y, 0, {soft}) / {view}");
    for (a, at) in [(0.0, None), (1.0, Some(top)), (1.0, Some(bottom)), (0.0, None)] {
        let last = g.ColorStops()?.Size()? == 3;
        let s = c.CreateColorGradientStopWithOffsetAndColor(last as u8 as f32, ui_color(Color::WHITE.alpha(a)))?;
        if let Some(e) = at {
            s.StartAnimation(h!("Offset"), &expr(e)?)?;
        }
        g.ColorStops()?.Append(&s)?;
    }
    g.StartAnimation(h!("Offset"), &expr(format!("Vector2(0, -s.Offset.Y - {y})"))?)?;
    let b = c.CreateMaskBrush()?;
    b.SetSource(strip.brush())?;
    b.SetMask(&g)?;
    strip.visual.SetBrush(&b)
}

/// The blinking line in a text field.
pub struct Caret {
    pub visual: SpriteVisual,
}
impl Caret {
    pub fn new(gfx: &Gfx, col: Color) -> Result<Caret> {
        let visual = gfx.compositor.CreateSpriteVisual()?;
        visual.SetBrush(&gfx.compositor.CreateColorBrushWithColor(ui_color(col))?)?;
        Ok(Caret { visual })
    }
    /// Every move starts the blink over, so it is always visible while typing.
    pub fn place(&self, r: Rect) -> Result<()> {
        self.visual.SetOffset(v3(r.x.round(), r.y.round()))?;
        self.visual.SetSize(v2(r.w.max(1.0).round(), r.h.round()))?;
        let c = self.visual.Compositor()?;
        let a = c.CreateScalarKeyFrameAnimation()?;
        let step = c.CreateStepEasingFunctionWithStepCount(1)?;
        a.InsertKeyFrame(0.0, 1.0)?;
        a.InsertKeyFrameWithEasingFunction(0.5, 0.0, &step)?;
        a.InsertKeyFrameWithEasingFunction(1.0, 1.0, &step)?;
        a.SetDuration(span(Duration::from_millis(1060)))?;
        a.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
        self.visual.StartAnimation(h!("Opacity"), &a)
    }
}

/// How far the pointer reaches: icons near it grow. One per bar.
pub struct Lens {
    pub props: CompositionPropertySet,
}
impl Lens {
    pub fn new(gfx: &Gfx) -> Result<Lens> {
        let props = gfx.compositor.CreatePropertySet()?;
        props.InsertScalar(h!("x"), 0.0)?;
        props.InsertScalar(h!("k"), 0.0)?;
        Ok(Lens { props })
    }
    /// Let a visual centred at `x` (in the lens' coordinates) grow up to `max` times.
    pub fn attach(&self, v: &Visual, reach: f32, max: f32) -> Result<()> {
        let c = v.Compositor()?;
        let near = "Max(0, 1 - Abs(this.Target.Offset.X + this.Target.Size.X / 2 - l.x) / r)";
        let e = c.CreateExpressionAnimationWithExpression(&HSTRING::from(format!("Vector3(1 + l.k * m * {near} * {near} * (3 - 2 * {near}), 1 + l.k * m * {near} * {near} * (3 - 2 * {near}), 1)")))?;
        e.SetReferenceParameter(h!("l"), &self.props)?;
        e.SetScalarParameter(h!("r"), reach)?;
        e.SetScalarParameter(h!("m"), max - 1.0)?;
        v.StartAnimation(h!("Scale"), &e)
    }
    pub fn follow(&self, x: f32) -> Result<()> {
        self.props.InsertScalar(h!("x"), x)
    }
    /// 1 while the pointer is over the bar, 0 otherwise.
    pub fn strength(&self, k: f32, time: Duration) -> Result<()> {
        let c = self.props.Compositor()?;
        let a = c.CreateScalarKeyFrameAnimation()?;
        a.InsertKeyFrame(1.0, k)?;
        a.SetDuration(span(time.max(Duration::from_millis(1))))?;
        self.props.StartAnimation(h!("k"), &a)
    }
}

/// A deterministic fraction from a small seed, so a pool of particles
/// is spread out the same way every time it is made: no random state,
/// no two runs differing, and nothing to store.
pub fn spread(seed: u32) -> f32 {
    let mut x = seed.wrapping_mul(0x9E37_79B1).rotate_left(13);
    x ^= x >> 15;
    x = x.wrapping_mul(0x85EB_CA6B);
    x ^= x >> 13;
    (x >> 8) as f32 / (1u32 << 24) as f32
}

fn linear(c: &Compositor) -> Result<CubicBezierEasingFunction> {
    // The composition API's own linear easing is a different type;
    // a bezier on the diagonal is the same line.
    c.CreateCubicBezierEasingFunction(v2(0.0, 0.0), v2(1.0, 1.0))
}

/// One particle falling for ever, moved only by the compositor: down
/// from `top` to `bottom` in `secs`, starting `phase` (0-1) of the
/// way down so a pool made at once does not fall in a sheet, swaying
/// sideways around `x`, turning if `spin` says so, and fading at both
/// ends of the fall so the jump back to the top is never seen. All
/// sizes are physical pixels. Nothing here runs again after the call.
#[allow(clippy::too_many_arguments)]
pub fn falling(v: &Visual, x: f32, top: f32, bottom: f32, secs: f32, phase: f32, sway: f32, sway_secs: f32, spin: f32, opacity: f32) -> Result<()> {
    let c = v.Compositor()?;
    let ease = linear(&c)?;
    let phase = phase.clamp(0.0, 0.999);
    // Where it is in its fall at cycle time t, and how plainly.
    let fade = 0.035f32;
    let at = |p: f32| (top + p * (bottom - top), opacity * (p / fade).min((1.0 - p) / fade).clamp(0.0, 1.0));
    let mut keys: Vec<(f32, f32, f32)> = vec![];
    let (y, o) = at(phase);
    keys.push((0.0, y, o));
    for p in [fade, 1.0 - fade, 1.0] {
        let t = (p - phase).rem_euclid(1.0);
        if t > 0.0005 && t < 0.9995 {
            let (y, o) = at(p.min(1.0));
            keys.push((t, y, o));
        }
    }
    // The teleport home, hidden by the fade: at the bottom, then at
    // the top a hair later, invisible at both.
    let home = (1.0 - phase).rem_euclid(1.0);
    if home > 0.0005 && home < 0.998 {
        keys.push((home, bottom, 0.0));
        keys.push((home + 0.001, top, 0.0));
        let (y, o) = at(fade);
        let t = (fade - phase).rem_euclid(1.0);
        if t > home {
            keys.push((t, y, o));
        }
    }
    keys.push((1.0, y, o));
    keys.sort_by(|a, b| a.0.total_cmp(&b.0));
    keys.dedup_by(|a, b| (a.0 - b.0).abs() < 0.0004);
    let dur = Duration::from_secs_f32(secs.max(0.5));
    for (name, pick) in [(h!("Offset.Y"), 1usize), (h!("Opacity"), 2usize)] {
        let a = c.CreateScalarKeyFrameAnimation()?;
        for k in &keys {
            let value = if pick == 1 { k.1 } else { k.2 };
            a.InsertKeyFrameWithEasingFunction(k.0, value, &ease)?;
        }
        a.SetDuration(span(dur))?;
        a.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
        v.StartAnimation(name, &a)?;
    }
    if sway > 0.5 {
        let a = c.CreateScalarKeyFrameAnimation()?;
        for (t, d) in [(0.0, 0.0), (0.25, sway), (0.5, 0.0), (0.75, -sway), (1.0, 0.0)] {
            a.InsertKeyFrameWithEasingFunction(t, x + d, &ease)?;
        }
        a.SetDuration(span(Duration::from_secs_f32(sway_secs.max(0.5))))?;
        a.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
        a.SetDelayTime(span(Duration::from_secs_f32(phase * sway_secs)))?;
        a.SetDelayBehavior(AnimationDelayBehavior::SetInitialValueBeforeDelay)?;
        v.StartAnimation(h!("Offset.X"), &a)?;
    } else {
        v.SetOffset(v3(x, top))?;
        // Offset.Y is animated above; Offset.X stands still.
        put(v, h!("Offset.X"), x)?;
    }
    if spin > 1.0 {
        let a = c.CreateScalarKeyFrameAnimation()?;
        for (t, d) in [(0.0, -spin), (0.5, spin), (1.0, -spin)] {
            a.InsertKeyFrameWithEasingFunction(t, d, &ease)?;
        }
        let secs = sway_secs * 1.7;
        a.SetDuration(span(Duration::from_secs_f32(secs.max(0.5))))?;
        a.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
        a.SetDelayTime(span(Duration::from_secs_f32(phase * secs)))?;
        a.SetDelayBehavior(AnimationDelayBehavior::SetInitialValueBeforeDelay)?;
        v.StartAnimation(h!("RotationAngleInDegrees"), &a)?;
    }
    Ok(())
}

/// Turn for ever, slowly: summer's light rays.
pub fn turning(v: &Visual, secs: f32) -> Result<()> {
    let c = v.Compositor()?;
    let a = c.CreateScalarKeyFrameAnimation()?;
    a.InsertKeyFrameWithEasingFunction(0.0, 0.0, &linear(&c)?)?;
    a.InsertKeyFrameWithEasingFunction(1.0, 360.0, &linear(&c)?)?;
    a.SetDuration(span(Duration::from_secs_f32(secs.max(1.0))))?;
    a.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
    v.StartAnimation(h!("RotationAngleInDegrees"), &a)
}

/// Breathe in and out for ever: a firefly, a glow.
pub fn pulsing(v: &Visual, secs: f32, low: f32, high: f32, phase: f32) -> Result<()> {
    let c = v.Compositor()?;
    let ease = c.CreateCubicBezierEasingFunction(v2(0.4, 0.0), v2(0.6, 1.0))?;
    let a = c.CreateScalarKeyFrameAnimation()?;
    for (t, o) in [(0.0, low), (0.5, high), (1.0, low)] {
        a.InsertKeyFrameWithEasingFunction(t, o, &ease)?;
    }
    a.SetDuration(span(Duration::from_secs_f32(secs.max(0.3))))?;
    a.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
    a.SetDelayTime(span(Duration::from_secs_f32(phase.clamp(0.0, 1.0) * secs)))?;
    a.SetDelayBehavior(AnimationDelayBehavior::SetInitialValueBeforeDelay)?;
    v.StartAnimation(h!("Opacity"), &a)
}

/// A little weather of its own inside a rectangle: the season card's
/// previews. A fixed pool of soft shapes in the given colours,
/// falling and swaying in the compositor, clipped to the rectangle.
/// `r` is physical pixels; `size` and `sway` are units of the
/// interface, `speed` units per second.
pub struct Fall {
    pub visual: ContainerVisual,
    _sprites: Vec<Layer>,
}
impl Fall {
    #[allow(clippy::too_many_arguments)]
    pub fn new(gfx: &Rc<Gfx>, r: Rect, scale: f32, colors: &[Color], count: usize, speed: f32, size: (f32, f32), sway: f32, spin: f32) -> Result<Fall> {
        let c = &gfx.compositor;
        let visual = c.CreateContainerVisual()?;
        visual.SetOffset(v3(r.x, r.y))?;
        visual.SetSize(v2(r.w, r.h))?;
        visual.SetClip(&c.CreateInsetClip()?)?;
        // One soft shape per colour, shared by every particle of it.
        let mut sprites = vec![];
        for col in colors {
            let l = gfx.layer()?;
            let col = *col;
            l.paint(24.0, 24.0, scale, |p| {
                p.ellipse(12.0, 12.0, 9.0, 7.0, col.alpha(0.55));
                p.ellipse(12.0, 12.0, 6.0, 4.6, col);
            })?;
            l.stretch()?;
            sprites.push(l);
        }
        if sprites.is_empty() {
            return Ok(Fall { visual, _sprites: sprites });
        }
        for i in 0..count {
            let seed = i as u32 * 7 + 11;
            let (fx, fp, fs, fv) = (spread(seed), spread(seed + 1), spread(seed + 2), spread(seed + 3));
            let d = (size.0 + (size.1 - size.0) * fs) * scale;
            let v = c.CreateSpriteVisual()?;
            v.SetSize(v2(d, d))?;
            v.SetCenterPoint(v3(d / 2.0, d / 2.0))?;
            v.SetBrush(sprites[i % sprites.len()].brush())?;
            visual.Children()?.InsertAtTop(&v)?;
            let fall = (r.h + 30.0 * scale) / (speed * scale * (0.7 + 0.6 * fv)).max(1.0);
            falling(&v.cast()?, fx * r.w, -16.0 * scale, r.h + 8.0 * scale, fall, fp, sway * scale, 2.6 + 2.2 * fs, spin, 0.55 + 0.45 * fv)?;
        }
        Ok(Fall { visual, _sprites: sprites })
    }
}
