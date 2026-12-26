//! The season card, and the little drawings every season shares: the
//! button on the bar, the decoration on an island's top edge, the
//! colours of what falls. Everything is drawn here from plain shapes;
//! no picture of anybody else's is used.
use crate::state::*;
use crate::ui::*;
use ledge_compose::Painter;
use ledge_core::color::{rgb, Color};
use ledge_core::i18n::tr;
use ledge_core::seasons::{Mode, Reason, Season};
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
pub fn cap(p: &Painter, area: Rect, season: Season) {
    let w = area.w;
    if w < 36.0 {
        return;
    }
    match season {
        Season::Winter => {
            // An uneven cap: a soft strip with mounds along it,
            // lower at the ends where the island curves away.
            let snow = rgb(0xffffff);
            p.fill(rect(6.0, 0.0, w - 12.0, 4.5), 2.2, snow.alpha(0.92));
            let n = (w / 26.0).floor().max(2.0) as usize;
            for i in 0..n {
                let x = 14.0 + (w - 28.0) * (i as f32 + 0.5) / n as f32;
                let r = 4.5 + ledge_compose::parts::spread(i as u32 * 13 + 5) * 3.0;
                p.ellipse(x, 3.6, r, r * 0.52, snow.alpha(0.95));
            }
        }
        Season::Spring => {
            // Grass ticks and tiny flowers along the edge.
            let n = (w / 18.0).floor().max(3.0) as usize;
            for i in 0..n {
                let x = 10.0 + (w - 20.0) * (i as f32 + 0.5) / n as f32;
                let h = 4.0 + ledge_compose::parts::spread(i as u32 * 7 + 2) * 3.5;
                p.line(x, 6.5, x - 1.6, 6.5 - h, 1.4, rgb(0x5da85a));
                p.line(x + 2.4, 6.5, x + 3.8, 6.5 - h * 0.8, 1.4, rgb(0x74c06e));
                if i % 2 == 0 {
                    let col = [rgb(0xff9ec4), rgb(0xffffff), rgb(0xffd76e)][i / 2 % 3];
                    for k in 0..5 {
                        let a = k as f32 * std::f32::consts::TAU / 5.0;
                        p.circle(x + 1.2 + 2.1 * a.cos(), 6.5 - h + 2.1 * a.sin(), 1.7, col);
                    }
                    p.circle(x + 1.2, 6.5 - h, 1.3, rgb(0xffc46e));
                }
            }
        }
        Season::Summer => {
            // Warm light lying on the top edge, strongest in the middle.
            p.fill_gradient(rect(8.0, 0.0, w - 16.0, 7.0), 3.5, &[(0.0, rgb(0xffc46e).alpha(0.0)), (0.5, rgb(0xffc46e).alpha(0.55)), (1.0, rgb(0xffc46e).alpha(0.0))], true);
            p.fill(rect(14.0, 0.0, w - 28.0, 2.6), 1.3, rgb(0xffe9a8).alpha(0.8));
        }
        Season::Autumn => {
            // A few leaves resting on the edge.
            let n = (w / 34.0).floor().max(2.0) as usize;
            for i in 0..n {
                let x = 14.0 + (w - 28.0) * (i as f32 + 0.5) / n as f32;
                let col = [rgb(0xe8762c), rgb(0xc94f1e), rgb(0xe8a33d)][i % 3];
                let s = 4.6 + ledge_compose::parts::spread(i as u32 * 11 + 3) * 2.0;
                p.polygon(&[(x, 6.5 - s), (x + s * 0.8, 6.5 - s * 0.2), (x + s * 0.4, 6.5), (x - s * 0.4, 6.5), (x - s * 0.8, 6.5 - s * 0.2)], col.alpha(0.95));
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
                ui.p.ellipse(x, ground + 2.0, rx, ry, rgb(0xffffff).alpha(0.95));
            }
            // A small snowman in the corner of the preview.
            let (x, y) = (r.x + 24.0, ground - 6.0);
            ui.p.circle(x, y - 8.0, 10.0, rgb(0xffffff));
            ui.p.circle(x, y - 24.0, 7.0, rgb(0xffffff));
            ui.p.polygon(&[(x + 5.0, y - 25.0), (x + 15.0, y - 23.0), (x + 5.0, y - 21.5)], rgb(0xe8762c));
            ui.p.fill(rect(x - 7.0, y - 19.0, 14.0, 4.0), 2.0, rgb(0xc94f5e));
        }
        Some(Season::Spring) => {
            for (x, rx) in [(r.x + 26.0, 40.0), (r.right() - 26.0, 42.0)] {
                ui.p.ellipse(x, ground + 3.0, rx, 12.0, rgb(0x6db85f).alpha(0.9));
            }
            for i in 0..9 {
                let x = r.x + 12.0 + (r.w - 24.0) * ledge_compose::parts::spread(i * 17 + 4);
                let y = ground - 4.0 - ledge_compose::parts::spread(i * 23 + 9) * 7.0;
                let col = [rgb(0xff9ec4), rgb(0xffffff), rgb(0xffd76e)][i as usize % 3];
                for k in 0..5 {
                    let a = k as f32 * std::f32::consts::TAU / 5.0;
                    ui.p.circle(x + 2.6 * a.cos(), y + 2.6 * a.sin(), 2.2, col);
                }
                ui.p.circle(x, y, 1.6, rgb(0xffc46e));
            }
            // The butterfly, at rest in the preview; on the desktop
            // it crosses the screen now and then.
            let (x, y) = (r.right() - 34.0, r.y + 26.0);
            ui.p.ellipse(x - 7.0, y - 3.0, 8.0, 5.5, rgb(0xb78ae0).alpha(0.9));
            ui.p.ellipse(x + 7.0, y - 3.0, 8.0, 5.5, rgb(0xd8a8f0).alpha(0.9));
            ui.p.ellipse(x - 6.0, y + 5.0, 6.0, 4.0, rgb(0x9c6ad0).alpha(0.9));
            ui.p.ellipse(x + 6.0, y + 5.0, 6.0, 4.0, rgb(0xb78ae0).alpha(0.9));
            ui.p.line(x, y - 6.0, x, y + 8.0, 2.4, rgb(0x4a3a5e));
        }
        Some(Season::Summer) => {
            // Sun in the corner, sand and shells below.
            let (x, y) = (r.right() - 26.0, r.y + 24.0);
            ui.p.circle(x, y, 26.0, rgb(0xffd76e).alpha(0.35));
            ui.p.circle(x, y, 15.0, rgb(0xffc46e).alpha(0.9));
            for (x, rx) in [(r.x + 28.0, 44.0), (r.right() - 28.0, 46.0)] {
                ui.p.ellipse(x, ground + 3.0, rx, 11.0, rgb(0xf2d492).alpha(0.95));
            }
            for i in 0..4 {
                let x = r.x + 18.0 + i as f32 * (r.w - 36.0) / 3.0;
                ui.p.arc(x, ground - 3.0, 6.0, 2.0, 0.25, 0.75, rgb(0xf5b8a0));
                ui.p.arc(x, ground - 3.0, 3.4, 1.6, 0.25, 0.75, rgb(0xe88a7a));
            }
        }
        Some(Season::Autumn) => {
            for (x, rx, col) in [(r.x + 24.0, 38.0, rgb(0xc94f1e)), (r.x + 54.0, 26.0, rgb(0xe8a33d)), (r.right() - 26.0, 40.0, rgb(0xe8762c)), (r.right() - 58.0, 24.0, rgb(0x9c5a24))] {
                ui.p.ellipse(x, ground + 2.0, rx, 12.0, col.alpha(0.9));
            }
            for i in 0..7 {
                let x = r.x + 14.0 + (r.w - 28.0) * ledge_compose::parts::spread(i * 19 + 6);
                let y = ground - 6.0 - ledge_compose::parts::spread(i * 29 + 1) * 6.0;
                let col = [rgb(0xe8762c), rgb(0xc94f1e), rgb(0xe8a33d)][i as usize % 3];
                ui.p.polygon(&[(x, y - 5.0), (x + 4.5, y), (x + 2.0, y + 4.0), (x - 2.0, y + 4.0), (x - 4.5, y)], col);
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
