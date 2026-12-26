//! The season card, and the little drawings every season shares: the
//! button on the bar, the decoration on an island's top edge, the
//! colours of what falls. Everything is drawn here from plain shapes;
//! no picture of anybody else's is used.
use crate::state::*;
use crate::ui::*;
use ledge_compose::Painter;
use ledge_core::color::{rgb, Color};
use ledge_core::i18n::tr;
use ledge_core::seasons::{cap_depth, cap_drips, hash01, snow_light, Mode, Quality, Reason, Season, SnowField};
use ledge_core::{rect, Rect};
use std::rc::Rc;

/// The card: six tiles in two rows, a line saying what Auto found,
/// and the way into the settings page.
pub const SIZE: (f32, f32) = (584.0, 404.0);

/// What falls in this season, in colour. The overlay paints its
/// sprites from these; the card's previews use them as they are.
pub fn particle_colors(season: Season) -> Vec<Color> {
    match season {
        Season::Winter => vec![rgb(0xffffff), rgb(0xe8f2ff), rgb(0xcfe4ff)],
        Season::Spring => vec![rgb(0xffc7dd), rgb(0xffffff), rgb(0xff9ec4), rgb(0xd8f3c5)],
        Season::Summer => vec![rgb(0xffe9a8), rgb(0xfff6d8), rgb(0xffd76e)],
        Season::Autumn => vec![rgb(0xe8762c), rgb(0xc94f1e), rgb(0xe8a33d), rgb(0x9c5a24)],
    }
}

/// The soft light at the screen's edges, and on the card's tiles.
pub fn tint_color(season: Season) -> Color {
    match season {
        Season::Winter => rgb(0x9fc8ff),
        Season::Spring => rgb(0xffb7d5),
        Season::Summer => rgb(0xffc46e),
        Season::Autumn => rgb(0xe88a3d),
    }
}

/// "Winter", "Spring" and so on, in the interface's language.
pub fn season_name(season: Season) -> &'static str {
    match season {
        Season::Spring => tr("Spring"),
        Season::Summer => tr("Summer"),
        Season::Autumn => tr("Autumn"),
        Season::Winter => tr("Winter"),
    }
}

/// Why Auto settled where it did, as one line: "Winter - snow
/// reported", "Summer - 31°C, clear", "Autumn - by date". A manual
/// pick says so too, so the card never leaves the reader guessing.
pub fn detected_line(st: &State) -> String {
    let Some(season) = st.season else {
        return tr("Normal - the plain desktop").into();
    };
    let why = match st.season_reason {
        Reason::Manual => tr("picked by hand").to_string(),
        Reason::ByDate => tr("by date").to_string(),
        Reason::SnowReported => tr("snow reported").to_string(),
        Reason::Freezing(t) => format!("{}°C, {}", t.round() as i32, tr("freezing")),
        Reason::Hot(t) => format!("{}°C, {}", t.round() as i32, tr("hot")),
        Reason::WarmClear(t) => format!("{}°C, {}", t.round() as i32, tr("clear")),
        Reason::CoolWindy => tr("cool and windy").to_string(),
        Reason::MildRain => tr("mild rain").to_string(),
        Reason::MildBright => tr("mild and bright").to_string(),
    };
    format!("{} - {why}", season_name(season))
}

/// The season button's face, drawn from shapes: a snowflake, a
/// flower, a sun, a leaf. `None` (Normal, or Auto with nothing yet)
/// wears the snowflake, the quietest invitation.
pub fn glyph(p: &Painter, r: Rect, season: Option<Season>, col: Color) {
    let (cx, cy, s) = (r.cx(), r.cy(), r.h.min(r.w) / 2.0 - 3.0);
    match season {
        Some(Season::Spring) => {
            for i in 0..5 {
                let a = i as f32 * std::f32::consts::TAU / 5.0 - std::f32::consts::FRAC_PI_2;
                p.circle(cx + s * 0.58 * a.cos(), cy + s * 0.58 * a.sin(), s * 0.42, col.alpha(0.85));
            }
            p.circle(cx, cy, s * 0.34, rgb(0xffd76e));
        }
        Some(Season::Summer) => {
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::TAU / 8.0;
                p.line(cx + s * 0.62 * a.cos(), cy + s * 0.62 * a.sin(), cx + s * a.cos(), cy + s * a.sin(), 1.8, col);
            }
            p.circle(cx, cy, s * 0.48, rgb(0xffc46e));
        }
        Some(Season::Autumn) => {
            let leaf = [(cx, cy - s), (cx + s * 0.8, cy - s * 0.2), (cx + s * 0.45, cy + s * 0.7), (cx, cy + s * 0.45), (cx - s * 0.45, cy + s * 0.7), (cx - s * 0.8, cy - s * 0.2)];
            p.polygon(&leaf, rgb(0xe8762c));
            p.line(cx, cy + s * 0.45, cx, cy + s, 1.8, rgb(0x9c5a24));
        }
        _ => {
            for i in 0..3 {
                let a = i as f32 * std::f32::consts::PI / 3.0;
                let (dx, dy) = (s * a.cos(), s * a.sin());
                p.line(cx - dx, cy - dy, cx + dx, cy + dy, 1.9, col);
                for sign in [-1.0, 1.0] {
                    let (tx, ty) = (cx + sign * dx * 0.62, cy + sign * dy * 0.62);
                    for turn in [0.7, -0.7] {
                        let b = a + turn + if sign < 0.0 { std::f32::consts::PI } else { 0.0 };
                        p.line(tx, ty, tx + s * 0.34 * b.cos(), ty + s * 0.34 * b.sin(), 1.5, col);
                    }
                }
            }
            p.circle(cx, cy, 1.8, col);
        }
    }
}

/// The decoration along the top edge of a bar island: a snow cap, a
/// row of little flowers, warm light, or fallen leaves. It lives in
/// the island's top few units only, clear of its words and buttons,
/// which stand in the middle.
pub fn cap(p: &Painter, area: Rect, season: Season, growth: f32, quality: Quality, field: Option<&SnowField>, seed: u32) {
    let w = area.w;
    if w < 36.0 {
        return;
    }
    match season {
        Season::Winter => winter_cap(p, w, growth, quality, field, seed),
        Season::Spring => {
            let n = ((w / 5.5) as usize).clamp(8, 90);
            for i in 0..n {
                let sd = seed ^ (i as u32).wrapping_mul(0x9E37);
                let x = 6.0 + (w - 12.0) * (i as f32 + hash01(sd)) / n as f32;
                let h = (3.2 + hash01(sd ^ 2) * 4.6) * growth.max(0.35);
                let lean = (hash01(sd ^ 3) - 0.5) * 4.0;
                p.line(x, 7.2, x + lean * 0.4, 7.2 - h * 0.55, 1.5, rgb(0x2e6b34));
                p.line(x + lean * 0.4, 7.2 - h * 0.55, x + lean, 7.2 - h, 1.0, rgb(0x8fd06e).mix(rgb(0xc8f0a0), hash01(sd ^ 4)));
            }
            let nf = ((w / 42.0) as usize).clamp(2, 14);
            for i in 0..nf {
                let sd = seed ^ (i as u32).wrapping_mul(0x85EB);
                let x = 12.0 + (w - 24.0) * (i as f32 + 0.5) / nf as f32;
                let col = [rgb(0xff9ec4), rgb(0xffffff), rgb(0xffd76e), rgb(0xb78ae0)][i % 4];
                let (cx, cy) = (x, 4.6 - hash01(sd) * 1.6);
                for k in 0..6 {
                    let a = k as f32 * std::f32::consts::TAU / 6.0;
                    p.ellipse(cx + 2.5 * a.cos(), cy + 2.0 * a.sin(), 2.1, 1.5, col.alpha(0.96));
                }
                p.circle(cx, cy, 1.5, rgb(0xffc46e));
                p.circle(cx - 0.4, cy - 0.4, 0.6, Color::WHITE.alpha(0.9));
            }
        }
        Season::Summer => {
            p.fill_gradient(rect(6.0, 0.0, w - 12.0, 8.0), 4.0, &[(0.0, rgb(0xffc46e).alpha(0.0)), (0.45, rgb(0xffc46e).alpha(0.5)), (1.0, rgb(0xffc46e).alpha(0.0))], true);
            p.soft_ellipse(w * 0.72, 1.5, w * 0.22, 5.0, rgb(0xffe9a8).alpha(0.65));
            p.fill(rect(16.0, 0.0, w - 32.0, 2.4), 1.2, rgb(0xfff3d0).alpha(0.85));
            if quality == Quality::Full {
                let n = ((w / 9.0) as usize).clamp(6, 60);
                for i in 0..n {
                    let sd = seed ^ (i as u32).wrapping_mul(0x51F7);
                    p.circle(8.0 + (w - 16.0) * hash01(sd), 1.2 + hash01(sd ^ 2) * 4.6, 0.7, rgb(0xfff3d0).alpha(0.8));
                }
            }
            let n = ((w / 26.0) as usize).clamp(3, 24);
            for i in 0..n {
                let sd = seed ^ (i as u32).wrapping_mul(0x27D4);
                let x = 10.0 + (w - 20.0) * (i as f32 + hash01(sd)) / n as f32;
                p.line(x, 7.0, x + 2.2, 7.0 - (3.0 + hash01(sd ^ 2) * 3.6), 1.1, rgb(0xd9b96a).alpha(0.92));
            }
        }
        Season::Autumn => {
            for layer in 0..2 {
                let n = ((w / (30.0 - layer as f32 * 8.0)) as usize).clamp(2, 26);
                for i in 0..n {
                    let sd = seed ^ (i as u32).wrapping_mul(0x9E37) ^ (layer as u32 * 0x1234);
                    let x = 12.0 + (w - 24.0) * (i as f32 + hash01(sd)) / n as f32;
                    let mut col = [rgb(0xe8762c), rgb(0xc94f1e), rgb(0xe8a33d), rgb(0x9c5a24)][i % 4];
                    if layer == 0 {
                        col = col.mix(Color::BLACK, 0.34);
                    }
                    let sz = 4.2 + hash01(sd ^ 2) * 2.6;
                    let cy = 6.4 - layer as f32 * 1.7;
                    let ang = (hash01(sd ^ 3) - 0.5) * 1.6;
                    let at = |dx: f32, dy: f32| {
                        let (sn, cs) = ang.sin_cos();
                        (x + dx * cs - dy * sn, cy + dx * sn + dy * cs)
                    };
                    let pts: Vec<(f32, f32)> = (0..=10)
                        .map(|k| {
                            let a = k as f32 / 10.0 * std::f32::consts::TAU;
                            at(sz * 0.62 * a.sin(), -sz * a.cos())
                        })
                        .collect();
                    p.polygon_gradient(&pts, &[(0.0, col.mix(Color::WHITE, 0.32).alpha(0.97)), (1.0, col.mix(Color::BLACK, 0.26).alpha(0.97))]);
                    let (tx, ty) = at(0.0, -sz * 0.9);
                    let (bx, by) = at(0.0, sz * 0.8);
                    p.line(bx, by, tx, ty, 1.0, col.mix(Color::BLACK, 0.42).alpha(0.85));
                    if quality == Quality::Full {
                        for k in 1..=2 {
                            let t = k as f32 / 3.0;
                            let (mx, my) = at(0.0, sz * (0.7 - t * 1.5));
                            for side in [-1.0f32, 1.0] {
                                let (ex, ey) = at(side * sz * 0.42, sz * (0.45 - t * 1.5));
                                p.line(mx, my, ex, ey, 0.7, col.mix(Color::BLACK, 0.34).alpha(0.7));
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Winter's cap: settled snow along the island's rounded top.
/// The surface is the core profile sampled finely — uneven mounds,
/// tapering at the corners, growing as the season settles, with
/// the cursor's cuts taken out of it. Lit white on top, soft blue
/// shading underneath, a bright rim where the light catches, and
/// sparkles at Full quality. It never reaches the island's words:
/// the profile's depth cap keeps it in the top strip.
fn winter_cap(p: &Painter, w: f32, growth: f32, quality: Quality, field: Option<&SnowField>, seed: u32) {
    let steps = ((w / 2.4) as usize).clamp(20, 220);
    let depth = |x: f32| {
        let present = field.map_or(1.0, |f| f.at(x / w));
        cap_depth(x, w, seed, growth) * present
    };
    // Layered contact shadow on the glass beneath the cap.
    for (dy, alpha) in [(4.6, 0.16), (3.0, 0.24), (1.8, 0.32)] {
        let mut shadow: Vec<(f32, f32)> = (0..=steps)
            .map(|i| {
                let x = w * i as f32 / steps as f32;
                (x, depth(x) + dy)
            })
            .collect();
        shadow.push((w, 0.0));
        shadow.push((0.0, 0.0));
        p.polygon(&shadow, rgb(0x4a74ad).alpha(alpha));
    }
    // Body in the shared grade: blue subsurface at the underside,
    // clean lit snow, warm crest. Lite keeps one pass.
    let body: Vec<(f32, f32)> = (0..=steps)
        .map(|i| {
            let x = w * i as f32 / steps as f32;
            (x, depth(x))
        })
        .chain([(w, -1.0), (0.0, -1.0)])
        .collect();
    let stops: &[(f32, Color)] = if quality == Quality::Lite {
        &[(0.0, rgb(0x8fb9ec).alpha(0.97)), (0.55, rgb(0xdcebfb)), (1.0, rgb(0xf7fbff))]
    } else {
        &[(0.0, rgb(0x5f8fc9).alpha(0.95)), (0.4, rgb(0x8fb9ec)), (0.72, rgb(0xdcebfb)), (0.92, rgb(0xf7fbff)), (1.0, rgb(0xfff6e6))]
    };
    p.polygon_gradient(&body, stops);
    if quality == Quality::Full {
        // Grain texture and light pooling inside the cap.
        let n = (w / 2.6) as usize;
        for i in 0..n {
            let x = w * hash01(seed ^ (i as u32).wrapping_mul(0x51F7));
            let d = depth(x);
            if d < 2.2 {
                continue;
            }
            let y = d * (0.25 + hash01(seed ^ (i as u32 * 7)) * 0.65);
            let light = snow_light(x, y, y / 9.0, seed);
            let col = if light.grain > 0.55 { Color::WHITE } else { rgb(0xc4dcf6) };
            p.circle(x, y, 0.55 + light.grain * 0.7, col.alpha(0.3 + light.glow * 0.45));
        }
        // Fresh powder in refilled cuts, brighter than settled.
        if let Some(f) = field {
            for i in 0..steps {
                let x = w * i as f32 / steps as f32;
                let fresh = f.fresh_at(x / w);
                if fresh > 0.05 && depth(x) > 1.2 {
                    p.soft_ellipse(x, depth(x) * 0.55, w / steps as f32 * 1.7, 3.4, Color::WHITE.alpha(fresh * 0.8));
                }
                let edge = f.edge_at(x / w);
                if edge > 0.25 && depth(x) > 0.8 {
                    for k in 0..2u32 {
                        let jx = (hash01(seed ^ (i as u32 * 13 + k)) - 0.5) * 6.0;
                        p.circle(x + jx, depth(x) + hash01(seed ^ (i as u32 * 17 + k)) * 3.0, 0.7 + edge * 0.7, Color::WHITE.alpha(0.55 + edge * 0.4));
                    }
                }
            }
        }
        // Icicle hints hanging from the underside, short enough to
        // stay clear of the island's words and buttons.
        for drip in cap_drips(seed, w, quality) {
            let x = drip.u * w;
            let d = depth(x);
            if d < 3.4 {
                continue;
            }
            let len = drip.len.min(5.8);
            p.polygon(&[(x - drip.width, d - 0.6), (x + drip.width, d - 0.6), (x, d + len)], rgb(0xb9d9f7).alpha(0.88));
            p.line(x - drip.width * 0.35, d, x, d + len - 0.8, 0.8, Color::WHITE.alpha(0.85));
            p.circle(x, d + len + 0.7, 0.85, rgb(0xdcebfb).alpha(0.9));
        }
    }
    // Warm crest ribbon following the surface, blue line beneath.
    for i in 0..steps {
        let x0 = w * i as f32 / steps as f32;
        let x1 = w * (i + 1) as f32 / steps as f32;
        let (d0, d1) = (depth(x0), depth(x1));
        if d0 > 0.5 {
            let warm = ((d0 + d1) / 16.0).clamp(0.0, 1.0);
            p.line(x0, d0 - 0.1, x1, d1 - 0.1, 1.1, rgb(0x8fb9ec).alpha(0.5));
            p.line(x0, (d0 - 1.0).max(0.2), x1, (d1 - 1.0).max(0.2), 1.6, rgb(0xf7fbff).mix(rgb(0xfff6e6), warm).alpha(0.95));
        }
    }
    if quality == Quality::Full {
        // Glints where the surface is deep enough to hold them.
        let n = (w / 15.0) as usize;
        for i in 0..n {
            let x = w * hash01(seed ^ (i as u32).wrapping_mul(0x9E37));
            let d = depth(x);
            if d > 3.0 {
                let y = d - 1.2 - hash01(seed ^ (i as u32 * 7)) * 1.8;
                let s = 1.7 + hash01(seed ^ (i as u32 * 13)) * 2.2;
                p.soft_ellipse(x, y, s * 1.7, s * 1.7, rgb(0xfff6e6).alpha(0.4));
                p.line(x - s, y, x + s, y, 0.9, Color::WHITE.alpha(0.9));
                p.line(x, y - s, x, y + s, 0.9, Color::WHITE.alpha(0.75));
                p.circle(x, y, 0.9, Color::WHITE);
            }
        }
    }
}

/// One tile's little scene, painted still; the falling part is
/// declared to the compositor separately.
fn scene(ui: &mut Ui, r: Rect, mode: Mode) {
    let c = ui.c;
    let season = match mode {
        Mode::Normal => None,
        Mode::Auto => ui.st.season,
        m => m.manual(),
    };
    let (top, bottom) = match season {
        None => (c.card, c.well),
        Some(Season::Winter) => (rgb(0x8fb6dd).alpha(0.55), rgb(0xdcecfb).alpha(0.75)),
        Some(Season::Spring) => (rgb(0xa8d8f0).alpha(0.5), rgb(0xcdeec9).alpha(0.7)),
        Some(Season::Summer) => (rgb(0x8fd0f5).alpha(0.55), rgb(0xffe3ae).alpha(0.75)),
        Some(Season::Autumn) => (rgb(0xe8c9a8).alpha(0.5), rgb(0xd9a05f).alpha(0.7)),
    };
    ui.p.fill_gradient(r, 14.0, &[(0.0, top), (1.0, bottom)], false);
    let ground = r.bottom();
    match season {
        None => {
            // The plain desktop: one quiet island, nothing falling.
            let isl = rect(r.cx() - 34.0, ground - 24.0, 68.0, 15.0);
            ui.p.fill(isl, 7.5, c.raised);
            ui.p.circle(isl.x + 12.0, isl.cy(), 3.5, c.accent);
            ui.p.fill(rect(isl.x + 21.0, isl.cy() - 2.0, 34.0, 4.0), 2.0, c.dim.alpha(0.6));
        }
        Some(Season::Winter) => {
            for (x, rx, ry) in [(r.x + 22.0, 34.0, 13.0), (r.x + 52.0, 26.0, 9.0), (r.right() - 24.0, 36.0, 14.0), (r.right() - 56.0, 24.0, 8.0)] {
                ui.p.ellipse_gradient(x, ground + 2.0, rx, ry, &[(0.0, rgb(0xffffff).alpha(0.97)), (0.7, rgb(0xd9e9fb).alpha(0.95)), (1.0, rgb(0xa9c8ee).alpha(0.95))]);
                ui.p.soft_ellipse(x - rx * 0.3, ground - ry * 0.55, rx * 0.45, ry * 0.4, Color::WHITE.alpha(0.8));
            }
            // A small snowman in the corner of the preview.
            let (x, y) = (r.x + 24.0, ground - 6.0);
            ui.p.ellipse_gradient(x, y - 8.0, 10.0, 9.5, &[(0.0, rgb(0xffffff)), (1.0, rgb(0xa9c8ee))]);
            ui.p.ellipse_gradient(x, y - 24.0, 7.0, 6.8, &[(0.0, rgb(0xffffff)), (1.0, rgb(0xb9d2ee))]);
            ui.p.polygon(&[(x + 5.0, y - 25.0), (x + 15.0, y - 23.0), (x + 5.0, y - 21.5)], rgb(0xe8762c));
            ui.p.fill(rect(x - 7.0, y - 19.0, 14.0, 4.0), 2.0, rgb(0xc94f5e));
        }
        Some(Season::Spring) => {
            for (x, rx) in [(r.x + 26.0, 40.0), (r.right() - 26.0, 42.0)] {
                ui.p.ellipse_gradient(x, ground + 3.0, rx, 13.0, &[(0.0, rgb(0x8fd06e).alpha(0.95)), (1.0, rgb(0x2e5c2e).alpha(0.95))]);
            }
            for i in 0..110u32 {
                let x = r.x + 6.0 + (r.w - 12.0) * hash01(i * 37 + 4);
                let base = ground - hash01(i * 41) * 5.0;
                let h = 7.0 + hash01(i * 43).powf(1.3) * 15.0;
                let lean = (hash01(i * 47) - 0.5) * 7.0;
                ui.p.line(x, base, x + lean * 0.4, base - h * 0.55, 1.3, rgb(0x2e6b34));
                ui.p.line(x + lean * 0.4, base - h * 0.55, x + lean, base - h, 0.9, rgb(0x8fd06e).mix(rgb(0xc8f0a0), hash01(i * 53)));
            }
            for i in 0..9 {
                let x = r.x + 14.0 + (r.w - 28.0) * hash01(i * 17 + 4);
                let y = ground - 9.0 - hash01(i * 23 + 9) * 10.0;
                let col = [rgb(0xff9ec4), rgb(0xffffff), rgb(0xffd76e), rgb(0xb78ae0)][i as usize % 4];
                ui.p.line(x, ground - 2.0, x, y + 3.0, 1.4, rgb(0x2e6b34));
                for k in 0..6 {
                    let a = k as f32 * std::f32::consts::TAU / 6.0;
                    ui.p.ellipse(x + 3.2 * a.cos(), y + 2.6 * a.sin(), 2.7, 1.9, col.alpha(0.96));
                }
                ui.p.circle(x, y, 1.9, rgb(0xffc46e));
            }
            let (x, y) = (r.right() - 34.0, r.y + 26.0);
            for side in [-1.0f32, 1.0] {
                ui.p.ellipse_gradient(x + side * 8.0, y - 3.0, 9.0, 6.0, &[(0.0, rgb(0xe4c8ff).alpha(0.95)), (1.0, rgb(0x7a4ab8).alpha(0.95))]);
                ui.p.ellipse_gradient(x + side * 7.0, y + 5.0, 7.0, 4.6, &[(0.0, rgb(0xd8a8f0).alpha(0.95)), (1.0, rgb(0x8a5ac8).alpha(0.95))]);
                ui.p.circle(x + side * 10.0, y - 4.0, 2.2, rgb(0xffc46e).alpha(0.95));
                ui.p.line(x, y, x + side * 14.0, y - 7.0, 0.9, rgb(0x4a2a6e).alpha(0.7));
            }
            ui.p.ellipse(x, y + 1.0, 2.2, 7.0, rgb(0x4a3a5e));
            ui.p.line(x, y - 5.0, x - 6.0, y - 12.0, 1.3, rgb(0x4a3a5e));
            ui.p.line(x, y - 5.0, x + 6.0, y - 12.0, 1.3, rgb(0x4a3a5e));
        }
        Some(Season::Summer) => {
            let (x, y) = (r.right() - 26.0, r.y + 24.0);
            for i in 0..10 {
                let a = i as f32 * std::f32::consts::TAU / 10.0 + 0.2;
                for (widen, alpha) in [(2.4, 0.05), (1.0, 0.12)] {
                    let half = 0.06 * widen;
                    ui.p.polygon(
                        &[
                            (x + 8.0 * (a - half).cos(), y + 8.0 * (a - half).sin()),
                            (x + 8.0 * (a + half).cos(), y + 8.0 * (a + half).sin()),
                            (x + 44.0 * (a + half * 1.8).cos(), y + 44.0 * (a + half * 1.8).sin()),
                            (x + 44.0 * (a - half * 1.8).cos(), y + 44.0 * (a - half * 1.8).sin()),
                        ],
                        rgb(0xffd76e).alpha(alpha),
                    );
                }
            }
            ui.p.soft_ellipse(x, y, 30.0, 30.0, rgb(0xffc46e).alpha(0.55));
            ui.p.soft_ellipse(x, y, 17.0, 17.0, rgb(0xffe9a8).alpha(0.85));
            ui.p.circle(x, y, 8.5, rgb(0xfff6d8));
            for (x, rx) in [(r.x + 28.0, 44.0), (r.right() - 28.0, 46.0)] {
                ui.p.ellipse_gradient(x, ground + 3.0, rx, 12.0, &[(0.0, rgb(0xffe9b8).alpha(0.97)), (1.0, rgb(0xb98d4a).alpha(0.97))]);
            }
            for i in 0..90u32 {
                let x = r.x + 6.0 + (r.w - 12.0) * hash01(i * 31);
                ui.p.circle(x, ground - hash01(i * 37) * 8.0, 0.7, if i % 2 == 0 { rgb(0xfff3d0) } else { rgb(0xc9a05a) }.alpha(0.7));
            }
            for i in 0..4 {
                let x = r.x + 18.0 + i as f32 * (r.w - 36.0) / 3.0;
                ui.p.ellipse_gradient(x, ground - 3.0, 6.5, 5.0, &[(0.0, rgb(0xfde8dc)), (1.0, rgb(0xe88a7a))]);
                for k in 0..4 {
                    let a = std::f32::consts::PI * (0.2 + 0.6 * k as f32 / 3.0);
                    ui.p.line(x, ground - 0.5, x + 6.0 * a.cos(), ground - 3.0 - 4.6 * a.sin(), 0.9, rgb(0xb85a4a).alpha(0.8));
                }
            }
            for i in 0..36u32 {
                let x = r.x + 8.0 + (r.w - 16.0) * hash01(i * 41 + 2);
                ui.p.line(x, ground - 1.0, x + 3.0, ground - 1.0 - (6.0 + hash01(i * 43) * 10.0), 1.0, rgb(0xd9b96a).alpha(0.92));
            }
        }
        Some(Season::Autumn) => {
            for (x, rx, col) in [(r.x + 24.0, 38.0, rgb(0xc94f1e)), (r.x + 54.0, 26.0, rgb(0xe8a33d)), (r.right() - 26.0, 40.0, rgb(0xe8762c)), (r.right() - 58.0, 24.0, rgb(0x9c5a24))] {
                ui.p.ellipse_gradient(x, ground + 2.0, rx, 13.0, &[(0.0, col.mix(Color::WHITE, 0.25).alpha(0.95)), (1.0, col.mix(Color::BLACK, 0.4).alpha(0.95))]);
            }
            for layer in 0..2 {
                for i in 0..26u32 {
                    let x = r.x + 10.0 + (r.w - 20.0) * hash01(i * 19 + layer * 101);
                    let y = ground - 3.0 - hash01(i * 29 + layer * 7) * 9.0 - layer as f32 * 3.0;
                    let mut col = [rgb(0xe8762c), rgb(0xc94f1e), rgb(0xe8a33d), rgb(0x9c5a24)][i as usize % 4];
                    if layer == 0 {
                        col = col.mix(Color::BLACK, 0.32);
                    }
                    let sz = 4.6 + hash01(i * 31) * 3.4;
                    let ang = hash01(i * 37) * std::f32::consts::TAU;
                    let at = |dx: f32, dy: f32| {
                        let (sn, cs) = ang.sin_cos();
                        (x + dx * cs - dy * sn, y + dx * sn + dy * cs)
                    };
                    let pts: Vec<(f32, f32)> = (0..=10)
                        .map(|k| {
                            let a = k as f32 / 10.0 * std::f32::consts::TAU;
                            at(sz * 0.62 * a.sin(), -sz * a.cos())
                        })
                        .collect();
                    ui.p.polygon_gradient(&pts, &[(0.0, col.mix(Color::WHITE, 0.3).alpha(0.97)), (1.0, col.mix(Color::BLACK, 0.28).alpha(0.97))]);
                    let (tx, ty) = at(0.0, -sz * 0.9);
                    let (bx, by) = at(0.0, sz * 0.8);
                    ui.p.line(bx, by, tx, ty, 0.9, col.mix(Color::BLACK, 0.42).alpha(0.85));
                }
            }
        }
    }
}

pub fn draw(ui: &mut Ui) {
    let c = ui.c;
    let mut a = ui.p.area().inset(20.0, 16.0);
    let mut head = a.cut_top(30.0);
    ui.icon_button(head.cut_right(30.0).center(28.0, 28.0), g::CLOSE, tr("Close"), Act::Close);
    glyph(ui.p, head.cut_left(30.0).center(24.0, 24.0), ui.st.season, c.text);
    head.cut_left(8.0);
    ui.text(tr("Seasons"), head, 17.0, 600, c.text);
    a.cut_top(4.0);
    let modes = [Mode::Normal, Mode::Spring, Mode::Summer, Mode::Autumn, Mode::Winter, Mode::Auto];
    let gap = 12.0;
    let tile_w = (a.w - gap * 2.0) / 3.0;
    let tile_h = 118.0;
    for (i, mode) in modes.iter().enumerate() {
        let (col, row) = ((i % 3) as f32, (i / 3) as f32);
        let tile = rect(a.x + col * (tile_w + gap), a.y + row * (tile_h + gap), tile_w, tile_h);
        let on = ui.st.cfg.seasons.mode == *mode;
        let view = rect(tile.x, tile.y, tile.w, tile_h - 30.0);
        scene(ui, view, *mode);
        // The preview falls, in the compositor, like the real thing.
        let season = match mode {
            Mode::Normal => None,
            Mode::Auto => ui.st.season,
            m => m.manual(),
        };
        if let Some(season) = season {
            let style = ledge_core::seasons::particle_style(season, 1);
            ui.out.falls.push(FallSpec {
                r: view.inset(2.0, 2.0),
                colors: particle_colors(season),
                count: 16,
                speed: (style.speed.0 + style.speed.1) / 2.0 * 1.6,
                size: style.size,
                sway: style.sway * 0.5,
                spin: style.spin * 0.7,
            });
        }
        if on {
            ui.p.stroke(tile, 14.0, 2.0, c.accent);
            ui.p.circle(tile.right() - 14.0, tile.y + 14.0, 9.0, c.accent);
            ui.p.icon(g::CHECK, rect(tile.right() - 23.0, tile.y + 5.0, 18.0, 18.0), 11.0, c.on_accent);
        } else {
            ui.p.stroke(tile, 14.0, 1.0, c.line);
        }
        let label = match mode {
            Mode::Normal => tr("Normal"),
            Mode::Auto => tr("Auto"),
            m => season_name(m.manual().unwrap()),
        };
        ui.center(label, rect(tile.x, tile.bottom() - 28.0, tile.w, 24.0), 13.5, if on { 600 } else { 400 }, c.text);
        let m = *mode;
        let detail = match mode {
            Mode::Normal => tr("The plain desktop, nothing falling").into(),
            Mode::Auto => detected_line(ui.st),
            _ => season_name(m.manual().unwrap()).into(),
        };
        let s = ui.spot(tile, label, 14.0, Act::Set(Rc::new(move |cfg| cfg.seasons.mode = m)));
        s.role = Role::Radio(on);
        s.detail = detail;
    }
    a.cut_top(tile_h * 2.0 + gap + 12.0);
    // What Auto found, and the way to the rest of the controls.
    let mut foot = a.cut_top(38.0);
    let w = ui.p.measure(tr("Season settings"), 13.0, 600) + 30.0;
    ui.button(foot.cut_right(w).center(w, 34.0), None, tr("Season settings"), Kind::Normal, Act::Open(What::Settings(Page::Seasons)));
    foot.cut_right(12.0);
    ui.text(&detected_line(ui.st), foot, 13.0, 600, c.text);
    let note = if ui.st.cfg.seasons.mode == Mode::Auto && ui.st.cfg.weather.town.is_none() {
        tr("Auto follows the date. Set up the weather and it follows that too")
    } else {
        tr("A season picked by hand stays until you change it")
    };
    ui.text(note, a.cut_top(22.0), 12.0, 400, c.faint);
}
