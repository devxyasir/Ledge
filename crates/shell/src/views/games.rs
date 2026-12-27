//! The game hub: a glass window over the desktop with the games in
//! it. Layout bands come from `ledge_games::layout`, so text rows and
//! actions can never overlap and thumbnail art is clipped to its
//! box. All art is our own procedural drawing: bevelled, lit and
//! shaded shapes with soft shadows, no flat blobs. Rules live in
//! `ledge-games`. Tic Tac Toe and Sudoku are playable; the rest
//! stand as honest coming-soon cards.
use crate::state::*;
use crate::ui::*;
use ledge_compose::Painter;
use ledge_core::color::{rgb, Color};
use ledge_core::i18n::tr;
use ledge_core::{rect, Rect};
use ledge_games::layout;
use ledge_games::{Difficulty, Mark, Mode, Outcome, SudokuDifficulty, SudokuState};

pub fn size(st: &State, ctx: Ctx) -> (f32, f32) {
    if st.games.fullscreen {
        ((ctx.w - 24.0).max(320.0), (ctx.h - 24.0).max(320.0))
    } else {
        let (w, h) = st.games.win_size;
        (w.min(ctx.w - 16.0).max(320.0), h.min(ctx.h - 16.0).max(320.0))
    }
}

fn lite(ui: &Ui) -> bool {
    ui.st.games.save.lite
}
fn reduced(ui: &Ui) -> bool {
    !ui.st.look.animations
}

/// Text that shrinks to fit its band, measured with the real font,
/// so English and Polish both fit at every scaling.
fn fit(ui: &Ui, text: &str, r: Rect, base: f32, weight: u16, col: Color, center: bool) {
    let measured = ui.p.measure(text, base, weight);
    let size = if measured > r.w && measured > 0.0 { (base * r.w / measured).max(9.5) } else { base };
    if center {
        ui.center(text, r, size, weight, col);
    } else {
        ui.text(text, r, size, weight, col);
    }
}

/// A bevelled, lit panel: soft shadow under it, gradient body,
/// bright top edge, dark bottom edge. The shared 3D language.
fn bevel(p: &Painter, r: Rect, radius: f32, base: Color, is_lite: bool) {
    if !is_lite {
        p.fill(rect(r.x + 2.0, r.y + 5.0, r.w, r.h), radius, Color::BLACK.alpha(0.28));
        p.fill(rect(r.x + 1.0, r.y + 2.0, r.w, r.h), radius, Color::BLACK.alpha(0.18));
    }
    let light = base.mix(Color::WHITE, 0.38);
    let dark = base.mix(Color::BLACK, 0.34);
    p.fill_gradient(r, radius, &[(0.0, light), (0.45, base), (1.0, dark)], false);
    // Top highlight and bottom shade sell the bevel.
    p.line(r.x + radius * 0.7, r.y + 1.2, r.right() - radius * 0.7, r.y + 1.2, 1.6, Color::WHITE.alpha(0.55));
    p.line(r.x + radius * 0.7, r.bottom() - 1.2, r.right() - radius * 0.7, r.bottom() - 1.2, 1.6, Color::BLACK.alpha(0.30));
    p.stroke(r, radius, 1.0, Color::BLACK.alpha(0.22));
}

/// A glossy glass bubble: shaded sphere, specular highlight, rim.
fn bubble(p: &Painter, cx: f32, cy: f32, r: f32, col: Color, is_lite: bool) {
    if !is_lite {
        p.soft_ellipse(cx, cy + r * 0.92, r * 0.95, r * 0.30, Color::BLACK.alpha(0.30));
    }
    p.ellipse_gradient(cx, cy, r, r, &[(0.0, col.mix(Color::WHITE, 0.75)), (0.38, col.mix(Color::WHITE, 0.18)), (0.78, col), (1.0, col.mix(Color::BLACK, 0.38))]);
    p.ellipse(cx - r * 0.38, cy - r * 0.44, r * 0.30, r * 0.18, Color::WHITE.alpha(0.85));
    p.arc(cx, cy, r * 0.86, r * 0.10, 0.68, 0.97, Color::WHITE.alpha(0.35));
}

/// A faceted gem: crown facets catch the light, pavilion goes deep.
fn gem(p: &Painter, r: Rect, col: Color, is_lite: bool) {
    let (cx, cy) = (r.cx(), r.cy());
    let (w, h) = (r.w / 2.0, r.h / 2.0);
    if !is_lite {
        p.soft_ellipse(cx, cy + h * 0.95, w * 0.9, h * 0.26, Color::BLACK.alpha(0.30));
    }
    let top = (cx - w * 0.62, cy - h * 0.72);
    let top_r = (cx + w * 0.62, cy - h * 0.72);
    let mid_l = (cx - w, cy - h * 0.08);
    let mid_r = (cx + w, cy - h * 0.08);
    let tip = (cx, cy + h);
    p.polygon(&[top, top_r, mid_r, mid_l], col.mix(Color::WHITE, 0.42));
    p.polygon(&[mid_l, (cx - w * 0.34, cy - h * 0.08), tip], col.mix(Color::BLACK, 0.18));
    p.polygon(&[(cx - w * 0.34, cy - h * 0.08), (cx + w * 0.34, cy - h * 0.08), tip], col);
    p.polygon(&[(cx + w * 0.34, cy - h * 0.08), mid_r, tip], col.mix(Color::BLACK, 0.34));
    p.polygon(&[top, (cx, cy - h * 0.72), (cx - w * 0.34, cy - h * 0.08), mid_l], col.mix(Color::WHITE, 0.58));
    p.line(top.0, top.1, top_r.0, top_r.1, 1.6, Color::WHITE.alpha(0.8));
    p.circle(cx - w * 0.42, cy - h * 0.52, (w * 0.10).max(1.4), Color::WHITE.alpha(0.9));
}

/// Carved wood: warm gradient, grain that follows a sine, knots.
fn wood(p: &Painter, r: Rect, radius: f32, is_lite: bool) {
    p.fill_gradient(r, radius, &[(0.0, rgb(0x9a6a42)), (0.5, rgb(0x7c5233)), (1.0, rgb(0x5d3c24))], false);
    if is_lite {
        return;
    }
    let rows = (r.h / 13.0) as usize;
    for i in 0..rows {
        let y = r.y + 7.0 + i as f32 * 13.0;
        let mut prev = (r.x + 4.0, y);
        let steps = 14;
        for s in 1..=steps {
            let x = r.x + 4.0 + (r.w - 8.0) * s as f32 / steps as f32;
            let yy = y + ((x * 0.045) + i as f32 * 1.7).sin() * 1.8;
            p.line(prev.0, prev.1, x, yy, 1.1, Color::BLACK.alpha(0.13));
            prev = (x, yy);
        }
    }
    p.ring(r.x + r.w * 0.18, r.y + r.h * 0.30, 5.0, 1.4, 1.0, Color::BLACK.alpha(0.20), Color::BLACK.alpha(0.0));
    p.ring(r.right() - r.w * 0.14, r.bottom() - r.h * 0.24, 4.0, 1.2, 1.0, Color::BLACK.alpha(0.18), Color::BLACK.alpha(0.0));
    p.line(r.x + radius * 0.7, r.y + 1.2, r.right() - radius * 0.7, r.y + 1.2, 1.8, Color::WHITE.alpha(0.35));
}

/// The bar button's face: a little game controller of our own drawing.
pub fn glyph(p: &Painter, r: Rect, col: Color) {
    let body = rect(r.x + 1.0, r.cy() - r.h * 0.30, r.w - 2.0, r.h * 0.60);
    p.fill(body, body.h / 2.0, col.alpha(0.22));
    p.stroke(body, body.h / 2.0, 1.6, col);
    let (cx, cy) = (body.x + body.w * 0.30, body.cy());
    p.line(cx - 4.5, cy, cx + 4.5, cy, 2.2, col);
    p.line(cx, cy - 4.5, cx, cy + 4.5, 2.2, col);
    bubble(p, body.x + body.w * 0.68, cy - 3.2, 2.4, rgb(0xf87171), true);
    bubble(p, body.x + body.w * 0.82, cy + 2.6, 2.4, rgb(0x4ade80), true);
}

fn heart(p: &Painter, cx: f32, cy: f32, s: f32, col: Color) {
    p.circle(cx - s * 0.42, cy - s * 0.28, s * 0.52, col);
    p.circle(cx + s * 0.42, cy - s * 0.28, s * 0.52, col);
    p.polygon(&[(cx - s * 0.88, cy - s * 0.05), (cx + s * 0.88, cy - s * 0.05), (cx, cy + s)], col);
    p.circle(cx - s * 0.45, cy - s * 0.42, s * 0.16, Color::WHITE.alpha(0.75));
}

fn lives_line(ui: &mut Ui, r: Rect) {
    let g = &ui.st.games;
    let mut x = r.x;
    if g.save.lives.unlimited {
        heart(ui.p, x + 8.0, r.cy(), 7.0, rgb(0xf87171));
        fit(ui, tr("Unlimited lives"), rect(x + 20.0, r.y, (r.w - 20.0).max(40.0), r.h), 12.5, 600, ui.c.text, false);
        return;
    }
    for i in 0..ledge_games::MAX_LIVES {
        let col = if i < g.save.lives.count { rgb(0xf87171) } else { ui.c.track };
        heart(ui.p, x + 8.0, r.cy(), 7.0, col);
        x += 19.0;
    }
    if let Some(secs) = g.save.lives.next_in(ui.st.now) {
        let text = format!("{} {}:{:02}", tr("Next life in"), secs / 60, secs % 60);
        fit(ui, &text, rect(x + 4.0, r.y, (r.right() - x - 4.0).max(40.0), r.h), 12.0, 400, ui.c.dim, false);
    }
}

pub fn draw(ui: &mut Ui) {
    let area = ui.p.area();
    let mut a = area.inset(22.0, 18.0);
    let header = a.cut_top(46.0);
    let drag = ui.spot(rect(header.x, header.y, (header.w - 210.0).max(60.0), header.h), tr("Games"), 14.0, Act::None);
    drag.drag = Some("games".into());
    drag.glow = None;
    glyph(ui.p, rect(header.x, header.cy() - 13.0, 34.0, 26.0), ui.c.text);
    let title = match ui.st.games.screen {
        GameScreen::Hub => tr("Games"),
        GameScreen::TicTacToe => tr("Tic Tac Toe"),
        GameScreen::Sudoku => tr("Sudoku"),
        GameScreen::Help => tr("How to play"),
    };
    fit(ui, title, rect(header.x + 44.0, header.y + 2.0, (header.w - 254.0).max(80.0), 26.0), 20.0, 700, ui.c.text, false);
    lives_line(ui, rect(header.x + 44.0, header.y + 27.0, (header.w - 254.0).max(80.0), 18.0));
    let mut bx = header.right();
    for (glyph_ch, label, act) in [
        (g::CLOSE, tr("Close"), Act::Close),
        (if ui.st.games.fullscreen { g::WINDOW } else { g::SCREEN }, tr("Full screen"), Act::Game(GameAct::Fullscreen)),
        (if ui.st.games.save.sound_on { g::SPEAKER } else { g::MUTE }, tr("Sound"), Act::Game(GameAct::Sound)),
        (g::INFO, tr("How to play"), Act::Game(GameAct::Help)),
    ] {
        bx -= 40.0;
        let sound_on = ui.st.games.save.sound_on;
        let s = ui.icon_button(rect(bx, header.cy() - 17.0, 34.0, 34.0), glyph_ch, label, act);
        if label == tr("Sound") {
            s.role = Role::Toggle(sound_on);
        }
    }
    a.cut_top(8.0);
    match ui.st.games.screen {
        GameScreen::Hub => hub(ui, a),
        GameScreen::TicTacToe => tic_tac_toe(ui, a),
        GameScreen::Sudoku => sudoku(ui, a),
        GameScreen::Help => help(ui, a),
    }
    if ui.st.games.paused && matches!(ui.st.games.screen, GameScreen::TicTacToe | GameScreen::Sudoku) {
        paused(ui, area);
    }
    // Resize grip, bottom-right corner.
    if !ui.st.games.fullscreen {
        let grip = rect(area.right() - 26.0, area.bottom() - 26.0, 26.0, 26.0);
        for i in 0..3 {
            let o = 6.0 + i as f32 * 5.0;
            ui.p.line(grip.right() - o, grip.bottom() - 4.0, grip.right() - 4.0, grip.bottom() - o, 1.6, ui.c.dim.alpha(0.7));
        }
        let s = ui.spot(grip, tr("Resize"), 8.0, Act::None);
        s.drag = Some("games-resize".into());
        s.glow = None;
    }
}

fn paused(ui: &mut Ui, area: Rect) {
    ui.p.fill(area, 28.0, Color::BLACK.alpha(0.45));
    let card = area.center(320.0, 210.0);
    bevel(ui.p, card, 22.0, ui.c.solid, lite(ui));
    fit(ui, tr("Paused"), rect(card.x + 16.0, card.y + 28.0, card.w - 32.0, 30.0), 22.0, 700, ui.c.text, true);
    fit(ui, tr("Your progress is kept."), rect(card.x + 16.0, card.y + 62.0, card.w - 32.0, 20.0), 12.5, 400, ui.c.dim, true);
    ui.button(rect(card.cx() - 110.0, card.y + 96.0, 220.0, 40.0), Some(g::PLAY), tr("Resume"), Kind::Primary, Act::Game(GameAct::Resume));
    ui.button(rect(card.cx() - 110.0, card.y + 146.0, 220.0, 36.0), Some(g::RESTART), tr("Restart"), Kind::Normal, Act::Game(GameAct::Restart));
}

/// Thumbnail art, clipped to its band and scaled to fit inside it,
/// so nothing can spill outside the box at any card size.
fn card_art(ui: &mut Ui, r: Rect, kind: usize) {
    let is_lite = lite(ui);
    let palettes = [(rgb(0x3b5bdb), rgb(0x2f9e6e)), (rgb(0xd97706), rgb(0xdc2626)), (rgb(0x2f9e6e), rgb(0xd97706)), (rgb(0xdb2777), rgb(0x3b5bdb)), (rgb(0x7c3aed), rgb(0xdb2777))];
    let (a, b) = palettes[kind % palettes.len()];
    ui.p.clip(r);
    ui.p.fill_gradient(r, 16.0, &[(0.0, a.mix(Color::WHITE, 0.22)), (0.55, a), (1.0, b.mix(Color::BLACK, 0.18))], false);
    // Soft light from the top-left, shade at the bottom: depth.
    ui.p.soft_ellipse(r.x + r.w * 0.24, r.y + r.h * 0.10, r.w * 0.55, r.h * 0.55, Color::WHITE.alpha(0.20));
    ui.p.fill(rect(r.x, r.bottom() - r.h * 0.30, r.w, r.h * 0.30), 0.0, Color::BLACK.alpha(0.14));
    let u = r.w.min(r.h);
    match kind {
        0 => {
            let board = r.center(u * 0.86, u * 0.86);
            wood(ui.p, board.inset(-5.0, -5.0), 12.0, is_lite);
            let cell = board.w / 3.0;
            for i in 0..9 {
                let c = rect(board.x + (i % 3) as f32 * cell, board.y + (i / 3) as f32 * cell, cell, cell).inset(2.5, 2.5);
                bevel(ui.p, c, 7.0, rgb(0xf3e5cf), is_lite);
            }
            draw_x(ui.p, rect(board.x, board.y, cell, cell), rgb(0x2563eb), 1.0, is_lite);
            draw_o(ui.p, rect(board.x + cell, board.y + cell, cell, cell), rgb(0xdb2777), 1.0, is_lite);
            draw_x(ui.p, rect(board.x + cell * 2.0, board.y + cell * 2.0, cell, cell), rgb(0x2563eb), 1.0, is_lite);
        }
        1 => {
            // A real little Sudoku board: paper, boxes, digits.
            let board = r.center(u * 0.88, u * 0.88);
            bevel(ui.p, board.inset(-4.0, -4.0), 10.0, rgb(0xf8f4e8), is_lite);
            let cell = board.w / 9.0;
            for i in 0..=9 {
                let strong = i % 3 == 0;
                let col = rgb(0x334155).alpha(if strong { 0.85 } else { 0.30 });
                let wdt = if strong { 1.8 } else { 0.8 };
                ui.p.line(board.x + i as f32 * cell, board.y, board.x + i as f32 * cell, board.bottom(), wdt, col);
                ui.p.line(board.x, board.y + i as f32 * cell, board.right(), board.y + i as f32 * cell, wdt, col);
            }
            let digits = [(0, "5"), (2, "3"), (4, "7"), (10, "6"), (13, "1"), (20, "9"), (30, "8"), (40, "4"), (50, "2"), (62, "5"), (72, "9"), (80, "1")];
            for (i, n) in digits {
                let c = rect(board.x + (i % 9) as f32 * cell, board.y + (i / 9) as f32 * cell, cell, cell);
                ui.center(n, c, (cell * 0.72).max(7.0), 700, rgb(0x1e293b));
            }
            let sel = rect(board.x + 4.0 * cell, board.y + 4.0 * cell, cell, cell);
            ui.p.fill(sel.inset(1.0, 1.0), 3.0, rgb(0x3b82f6).alpha(0.35));
        }
        2 => {
            // Our own runner: a round fox-like friend with a scarf,
            // ground shadow, sun and hills. Drawn, not copied.
            let ground = r.bottom() - u * 0.16;
            ui.p.soft_ellipse(r.cx(), ground + 6.0, r.w * 0.52, u * 0.10, Color::BLACK.alpha(0.22));
            ui.p.ellipse(r.x + r.w * 0.16, ground + 4.0, r.w * 0.34, u * 0.20, rgb(0x2f9e6e).mix(Color::BLACK, 0.12));
            ui.p.ellipse(r.right() - r.w * 0.14, ground + 6.0, r.w * 0.36, u * 0.24, rgb(0x2f9e6e).mix(Color::BLACK, 0.24));
            ui.p.line(r.x + 8.0, ground, r.right() - 8.0, ground, 2.6, Color::WHITE.alpha(0.85));
            for i in 0..6 {
                let x = r.x + 14.0 + i as f32 * (r.w - 28.0) / 5.0;
                ui.p.line(x, ground + 7.0, x - 9.0, ground + 7.0, 2.0, Color::WHITE.alpha(0.45));
            }
            bubble(ui.p, r.right() - u * 0.20, r.y + u * 0.22, u * 0.13, rgb(0xfbbf24), is_lite);
            let (cx, cy) = (r.cx() - u * 0.08, ground - u * 0.34);
            let rad = u * 0.24;
            // Ears, body with shading, muzzle, eye, scarf, legs, tail.
            ui.p.polygon(&[(cx - rad * 0.78, cy - rad * 0.55), (cx - rad * 0.95, cy - rad * 1.35), (cx - rad * 0.18, cy - rad * 0.88)], rgb(0xea7a2e));
            ui.p.polygon(&[(cx + rad * 0.30, cy - rad * 0.88), (cx + rad * 0.72, cy - rad * 1.38), (cx + rad * 0.82, cy - rad * 0.50)], rgb(0xea7a2e));
            ui.p.ellipse_gradient(cx, cy, rad, rad * 0.92, &[(0.0, rgb(0xffb066)), (0.6, rgb(0xf08a3c)), (1.0, rgb(0xc25e1e))]);
            ui.p.ellipse(cx + rad * 0.42, cy + rad * 0.34, rad * 0.52, rad * 0.36, rgb(0xfff1e0));
            ui.p.circle(cx + rad * 0.86, cy + rad * 0.22, rad * 0.13, rgb(0x1e293b));
            ui.p.circle(cx + rad * 0.34, cy - rad * 0.28, rad * 0.14, rgb(0x1e293b));
            ui.p.circle(cx + rad * 0.38, cy - rad * 0.34, rad * 0.05, Color::WHITE);
            ui.p.fill(rect(cx - rad * 1.02, cy + rad * 0.42, rad * 1.7, rad * 0.42), rad * 0.2, rgb(0xdc2626));
            ui.p.polygon(&[(cx - rad * 0.95, cy + rad * 0.55), (cx - rad * 1.75, cy + rad * 0.30), (cx - rad * 1.55, cy + rad * 0.85)], rgb(0xb91c1c));
            ui.p.line(cx - rad * 0.35, cy + rad * 0.85, cx - rad * 0.75, ground, 4.2, rgb(0xc25e1e));
            ui.p.line(cx + rad * 0.45, cy + rad * 0.85, cx + rad * 0.95, ground - u * 0.07, 4.2, rgb(0xc25e1e));
            // A little obstacle ahead.
            let ox = r.right() - u * 0.34;
            bevel(ui.p, rect(ox, ground - u * 0.30, u * 0.13, u * 0.30), 4.0, rgb(0x2f9e6e), is_lite);
        }
        3 => {
            let cols = [rgb(0xef4444), rgb(0x3b82f6), rgb(0x22c55e), rgb(0xf59e0b), rgb(0xa855f7)];
            let rad = (u * 0.115).clamp(8.0, 17.0);
            for row in 0..3 {
                for col in 0..5 {
                    let x = r.cx() + (col as f32 - 2.0) * rad * 2.05 + if row % 2 == 1 { rad } else { 0.0 };
                    let y = r.y + rad * 1.5 + row as f32 * rad * 1.78;
                    if x - rad > r.x && x + rad < r.right() && y + rad < r.bottom() {
                        bubble(ui.p, x, y, rad, cols[(row * 2 + col) % 5], is_lite);
                    }
                }
            }
            // The shooter bubble waiting below.
            bubble(ui.p, r.cx(), r.bottom() - rad * 1.15, rad * 0.92, rgb(0xef4444), is_lite);
        }
        _ => {
            let cols = [rgb(0xef4444), rgb(0xf59e0b), rgb(0x22c55e), rgb(0x3b82f6), rgb(0xa855f7), rgb(0xec4899)];
            let cell = (u * 0.30).clamp(22.0, 40.0);
            for row in 0..3 {
                for col in 0..4 {
                    let c = rect(r.cx() + (col as f32 - 2.0) * cell + cell * 0.08, r.cy() + (row as f32 - 1.5) * cell + cell * 0.08, cell * 0.84, cell * 0.84);
                    if c.x > r.x && c.right() < r.right() && c.y > r.y && c.bottom() < r.bottom() {
                        gem(ui.p, c, cols[(row * 3 + col) % 6], is_lite);
                    }
                }
            }
        }
    }
    ui.p.unclip();
    ui.p.stroke(r, 16.0, 1.0, Color::WHITE.alpha(0.28));
}

fn hub(ui: &mut Ui, a: Rect) {
    let games: [(&str, &str, bool); 5] = [
        (tr("Tic Tac Toe"), tr("Vs computer or two players"), true),
        (tr("Sudoku"), tr("Four difficulties"), true),
        (tr("Runner"), tr("Jump and duck"), false),
        (tr("Bubble Shooter"), tr("Pop three or more"), false),
        (tr("Gem Match"), tr("Swap, match, cascade"), false),
    ];
    let layout = layout::hub(a.w, a.h, games.len());
    for (i, (name, sub, ready)) in games.iter().enumerate() {
        let c = layout.cards[i];
        let card = rect(a.x + c.card.x, a.y + c.card.y, c.card.w, c.card.h);
        bevel(ui.p, card, 20.0, ui.c.raised, lite(ui));
        card_art(ui, rect(a.x + c.art.x, a.y + c.art.y, c.art.w, c.art.h), i);
        fit(ui, name, rect(a.x + c.name.x, a.y + c.name.y, c.name.w, c.name.h), 16.0, 700, ui.c.text, false);
        let detail = if i == 0 {
            let s = &ui.st.games.save.ttt;
            format!("{} {} · {} {} · {} {}", tr("Won"), s.wins, tr("Lost"), s.losses, tr("Drawn"), s.draws)
        } else if i == 1 {
            let stats = &ui.st.games.save.sudoku_stats;
            let won: u32 = stats.won.iter().sum();
            if won > 0 {
                format!("{} {} · {}", tr("Won"), won, sub)
            } else {
                sub.to_string()
            }
        } else {
            sub.to_string()
        };
        // Two wrapped lines in their own band: never under the button.
        ui.para(&detail, rect(a.x + c.detail.x, a.y + c.detail.y, c.detail.w, c.detail.h), 12.0, ui.c.dim);
        let action = rect(a.x + c.action.x, a.y + c.action.y, c.action.w, c.action.h);
        if *ready {
            let open = if i == 1 { GameAct::Sudoku } else { GameAct::TicTacToe };
            ui.button(action, Some(g::PLAY), tr("Play now"), Kind::Primary, Act::Game(open));
            let s = ui.spot(card, name, 20.0, Act::Game(open));
            s.detail = sub.to_string();
        } else {
            // Coming soon sits in the action band, below the name
            // and stats: it cannot overlap either.
            bevel(ui.p, action, action.h / 2.0, ui.c.track, true);
            fit(ui, tr("Coming soon"), action.inset(10.0, 0.0), 12.5, 600, ui.c.dim, true);
        }
    }
    let footer = rect(a.x + layout.footer.x, a.y + layout.footer.y, layout.footer.w, layout.footer.h);
    let half = (footer.w - 16.0) / 2.0;
    for (col, (title, sub, on, act)) in [
        (tr("Unlimited lives"), tr("No payments, no ads. A failed level costs one life."), ui.st.games.save.lives.unlimited, GameAct::Unlimited),
        (tr("Lite quality"), tr("Fewer particles, simpler shading."), ui.st.games.save.lite, GameAct::Lite),
    ]
    .iter()
    .enumerate()
    {
        let r = rect(footer.x + col as f32 * (half + 16.0), footer.y, half, footer.h);
        fit(ui, title, rect(r.x, r.y, r.w - 64.0, 20.0), 13.0, 600, ui.c.text, false);
        ui.para(sub, rect(r.x, r.y + 21.0, r.w - 64.0, 32.0), 11.5, ui.c.dim);
        ui.toggle(rect(r.right() - 56.0, r.y + 4.0, 56.0, 32.0), 0.0, 14.0, *on, title, Act::Game(*act));
    }
}

/// A glossy glass X: shadow, deep body, bright core, top highlight.
fn draw_x(p: &Painter, r: Rect, col: Color, pop: f32, is_lite: bool) {
    let q = r.center(r.w * 0.60 * pop, r.h * 0.60 * pop);
    let w = (r.w * 0.13).max(3.5);
    if !is_lite {
        p.line(q.x + 2.0, q.y + 4.0, q.right() + 2.0, q.bottom() + 4.0, w, Color::BLACK.alpha(0.28));
        p.line(q.right() + 2.0, q.y + 4.0, q.x + 2.0, q.bottom() + 4.0, w, Color::BLACK.alpha(0.28));
    }
    let deep = col.mix(Color::BLACK, 0.30);
    p.line(q.x, q.y, q.right(), q.bottom(), w, deep);
    p.line(q.right(), q.y, q.x, q.bottom(), w, deep);
    p.line(q.x, q.y, q.right(), q.bottom(), w * 0.68, col);
    p.line(q.right(), q.y, q.x, q.bottom(), w * 0.68, col);
    if !is_lite {
        p.line(q.x, q.y - w * 0.16, q.right(), q.bottom() - w * 0.16, w * 0.22, Color::WHITE.alpha(0.75));
        p.line(q.right(), q.y - w * 0.16, q.x, q.bottom() - w * 0.16, w * 0.22, Color::WHITE.alpha(0.75));
    }
}

/// A glossy glass O: torus shading with a specular arc.
fn draw_o(p: &Painter, r: Rect, col: Color, pop: f32, is_lite: bool) {
    let radius = r.w.min(r.h) * 0.30 * pop;
    let w = (r.w * 0.13).max(3.5);
    if !is_lite {
        p.ring(r.cx() + 2.0, r.cy() + 4.0, radius, w, 1.0, Color::BLACK.alpha(0.28), Color::BLACK.alpha(0.0));
    }
    p.ring(r.cx(), r.cy(), radius, w, 1.0, col.mix(Color::BLACK, 0.30), Color::BLACK.alpha(0.0));
    p.ring(r.cx(), r.cy(), radius, w * 0.68, 1.0, col, Color::BLACK.alpha(0.0));
    if !is_lite {
        p.arc(r.cx(), r.cy(), radius + w * 0.10, w * 0.24, 0.68, 0.97, Color::WHITE.alpha(0.85));
        p.arc(r.cx(), r.cy(), radius - w * 0.12, w * 0.18, 0.18, 0.42, Color::BLACK.alpha(0.22));
    }
}

fn status_line(ui: &Ui) -> String {
    let g = &ui.st.games;
    if g.thinking {
        return tr("Computer is thinking…").into();
    }
    match g.round.outcome() {
        Some(Outcome::Won) if g.round.mode == Mode::Computer => tr("You win!").into(),
        Some(Outcome::Lost) if g.round.mode == Mode::Computer => tr("Computer wins").into(),
        Some(Outcome::Won) => tr("X wins!").into(),
        Some(Outcome::Lost) => tr("O wins!").into(),
        Some(Outcome::Draw) => tr("A draw").into(),
        None => match (g.round.mode, g.round.turn()) {
            (Mode::Computer, Mark::X) => tr("Your turn").into(),
            (Mode::Computer, Mark::O) => tr("Computer's turn").into(),
            (_, Mark::X) => tr("X to play").into(),
            (_, Mark::O) => tr("O to play").into(),
        },
    }
}

fn tic_tac_toe(ui: &mut Ui, a: Rect) {
    let lay = layout::board(a.w, a.h);
    let board = rect(a.x + lay.board.x, a.y + lay.board.y, lay.board.w, lay.board.h);
    // Status pill centred exactly on the board.
    let status = status_line(ui);
    let pill_w = (ui.p.measure(&status, 18.0, 700) + 44.0).min(lay.status.w);
    let pill = rect(a.x + lay.status.cx() - pill_w / 2.0, a.y + lay.status.y + 2.0, pill_w, 36.0);
    bevel(ui.p, pill, 18.0, ui.c.raised, lite(ui));
    fit(ui, &status, pill.inset(12.0, 0.0), 18.0, 700, ui.c.text, true);
    // Carved wooden frame, glass-felt inset, bevelled wells.
    wood(ui.p, board.inset(-14.0, -14.0), 26.0, lite(ui));
    bevel(ui.p, board.inset(-5.0, -5.0), 20.0, if ui.c.dark { rgb(0x1d2b3a) } else { rgb(0xe8dfca) }, lite(ui));
    let pop = if reduced(ui) {
        1.0
    } else {
        ui.st.games.landed.map_or(1.0, |at| {
            let t = (at.elapsed().as_secs_f32() / 0.34).clamp(0.0, 1.0);
            // Squash and bounce: overshoot, settle.
            let ease = 1.0 - (1.0 - t).powi(3);
            0.35 + 0.65 * ease + (t * std::f32::consts::PI * 1.6).sin() * 0.10 * (1.0 - t)
        })
    };
    let win_line = ui.st.games.round.winner().map(|(_, line)| line);
    for i in 0..9 {
        let r = rect(a.x + lay.cell_box(i).x, a.y + lay.cell_box(i).y, lay.cell, lay.cell);
        let in_line = win_line.is_some_and(|line| line.contains(&i));
        let base = if in_line {
            ui.c.accent.mix(Color::WHITE, 0.15)
        } else if ui.c.dark {
            rgb(0x2a3d52)
        } else {
            rgb(0xf6efdd)
        };
        bevel(ui.p, r, 18.0, base, lite(ui));
        // Inner shade at the top of the well: carved, not flat.
        ui.p.fill(rect(r.x + 6.0, r.y + 3.0, r.w - 12.0, 7.0), 4.0, Color::BLACK.alpha(0.16));
        let this_pop = if ui.st.games.round.last_move() == Some(i) { pop } else { 1.0 };
        match ui.st.games.round.board[i] {
            Some(Mark::X) => draw_x(ui.p, r, rgb(0x3b82f6), this_pop, lite(ui)),
            Some(Mark::O) => draw_o(ui.p, r, rgb(0xec4899), this_pop, lite(ui)),
            None => {}
        }
        let label = format!("{} {}", tr("Cell"), i + 1);
        let mark = ui.st.games.round.board[i];
        let s = ui.spot(r, &label, 18.0, Act::Game(GameAct::Cell(i)));
        s.detail = match mark {
            Some(Mark::X) => "X".into(),
            Some(Mark::O) => "O".into(),
            None => tr("Empty").into(),
        };
    }
    if let Some(line) = win_line {
        let center = |i: usize| {
            let c = lay.cell_box(i);
            (a.x + c.cx(), a.y + c.cy())
        };
        let (x1, y1) = center(line[0]);
        let (x2, y2) = center(line[2]);
        ui.p.line(x1, y1 + 3.0, x2, y2 + 3.0, 9.0, Color::BLACK.alpha(0.25));
        ui.p.line(x1, y1, x2, y2, 7.0, ui.c.accent.alpha(0.40));
        ui.p.line(x1, y1, x2, y2, 3.6, ui.c.accent.mix(Color::WHITE, 0.25));
        let count = layout::particles(lite(ui), reduced(ui));
        if count > 0 {
            ui.out.falls.push(FallSpec {
                r: board.inset(-16.0, -16.0),
                colors: vec![rgb(0x3b82f6), rgb(0xec4899), rgb(0xf59e0b), rgb(0x22c55e)],
                count,
                speed: 0.55,
                size: (4.0, 7.0),
                sway: 16.0,
                spin: 1.6,
            });
            // Shatter burst from the winning cells, first moments.
            if let Some(at) = ui.st.games.landed {
                let t = at.elapsed().as_secs_f32();
                if t < 0.6 {
                    let cols = [rgb(0x3b82f6), rgb(0xec4899), rgb(0xf59e0b), rgb(0x22c55e)];
                    for (k, cell_i) in line.iter().enumerate() {
                        let (cx, cy) = center(*cell_i);
                        for j in 0..10 {
                            let ang = (j as f32 * 2.399 + k as f32 * 1.3) % std::f32::consts::TAU;
                            let dist = t * (90.0 + (j % 4) as f32 * 34.0);
                            let px = cx + ang.cos() * dist;
                            let py = cy + ang.sin() * dist + t * t * 190.0;
                            let rad = (4.5 - t * 5.0).max(1.0);
                            ui.p.circle(px, py, rad, cols[(j + k) % 4].alpha(1.0 - t / 0.6));
                        }
                    }
                }
            }
        }
    }
    // Side panel: mode, difficulty, score, controls.
    let mut s = rect(a.x + lay.side.x, a.y + lay.side.y, lay.side.w, lay.side.h);
    let half = (s.w - 10.0) / 2.0;
    ui.button(rect(s.x, s.y, half, 38.0), Some(g::BACK), tr("Hub"), Kind::Normal, Act::Game(GameAct::Hub));
    ui.button(rect(s.right() - half, s.y, half, 38.0), Some(g::PAUSE), tr("Pause"), Kind::Normal, Act::Game(GameAct::Pause));
    s.cut_top(54.0);
    fit(ui, tr("Players"), rect(s.x, s.y, s.w, 18.0), 12.0, 600, ui.c.dim, false);
    s.cut_top(22.0);
    ui.segments(
        rect(s.x, s.y, s.w, 40.0),
        &[
            (tr("Computer").into(), ui.st.games.round.mode == Mode::Computer, Act::Game(GameAct::Mode(Mode::Computer))),
            (tr("Two players").into(), ui.st.games.round.mode == Mode::TwoPlayers, Act::Game(GameAct::Mode(Mode::TwoPlayers))),
        ],
    );
    s.cut_top(54.0);
    if ui.st.games.round.mode == Mode::Computer {
        fit(ui, tr("Difficulty"), rect(s.x, s.y, s.w, 18.0), 12.0, 600, ui.c.dim, false);
        s.cut_top(22.0);
        ui.segments(
            rect(s.x, s.y, s.w, 40.0),
            &[
                (tr("Easy").into(), ui.st.games.round.difficulty == Difficulty::Easy, Act::Game(GameAct::Difficulty(Difficulty::Easy))),
                (tr("Medium").into(), ui.st.games.round.difficulty == Difficulty::Medium, Act::Game(GameAct::Difficulty(Difficulty::Medium))),
                (tr("Unbeatable").into(), ui.st.games.round.difficulty == Difficulty::Unbeatable, Act::Game(GameAct::Difficulty(Difficulty::Unbeatable))),
            ],
        );
        s.cut_top(54.0);
    }
    let (x, d, o) = ui.st.games.score;
    let stats = &ui.st.games.save.ttt;
    let rows = [
        (tr("Score"), format!("X {x} · {d} · O {o}")),
        (tr("All time"), format!("{} {} · {} {} · {} {}", tr("Won"), stats.wins, tr("Lost"), stats.losses, tr("Drawn"), stats.draws)),
        (tr("Best streak"), format!("{}", stats.best_streak)),
    ];
    for (label, value) in rows {
        let row = rect(s.x, s.y, s.w, 42.0);
        bevel(ui.p, row, 13.0, ui.c.raised, true);
        fit(ui, label, rect(row.x + 14.0, row.y, 92.0, row.h), 12.5, 400, ui.c.dim, false);
        let vw = ui.p.measure(&value, 12.5, 700);
        fit(ui, &value, rect(row.right() - 14.0 - vw.min(row.w - 120.0), row.y, vw.min(row.w - 120.0), row.h), 12.5, 700, ui.c.text, true);
        s.cut_top(50.0);
    }
    s.cut_top(6.0);
    ui.button(rect(s.x, s.y, s.w, 44.0), Some(g::PLAY), tr("New round"), Kind::Primary, Act::Game(GameAct::NewRound));
    s.cut_top(54.0);
    ui.button(rect(s.x, s.y, s.w, 40.0), Some(g::RESTART), tr("Restart"), Kind::Normal, Act::Game(GameAct::Restart));
}

fn help(ui: &mut Ui, mut a: Rect) {
    let lines: [(&str, &str); 7] = [
        (tr("Tic Tac Toe"), tr("Take turns placing X and O. Three in a row wins. Play the computer on Easy, Medium or Unbeatable, or share the board with a friend.")),
        (tr("Sudoku"), tr("Fill every row, column and box with 1 to 9. Every puzzle has exactly one solution. Notes, undo and hints help; three mistakes end the game.")),
        (tr("Keyboard"), tr("Tab and arrow keys move, Enter plays. Number keys 1 to 9 play a cell. In Sudoku, arrows choose a cell, N is notes, H is a hint, U undoes. Esc pauses, Esc again closes and keeps your progress.")),
        (tr("Lives"), tr("Level games cost one life when a level fails. One life comes back every 20 minutes. Unlimited lives can be switched on in the hub. No payments, no ads.")),
        (
            tr("Window"),
            tr("Drag the title bar to move the games window. The full screen button fills the screen. Everything outside the window stays usable, and the game pauses when it loses focus."),
        ),
        (tr("Sound"), tr("Sound is off unless you switch it on with the speaker button.")),
        (tr("Coming soon"), tr("Runner, Bubble Shooter and Gem Match arrive one at a time.")),
    ];
    for (title, body) in lines {
        let h = ui.p.height(body, 13.0, 400, a.w - 32.0) + 44.0;
        let r = a.cut_top(h);
        ui.p.fill(r, 16.0, ui.c.card);
        ui.text(title, rect(r.x + 16.0, r.y + 10.0, r.w - 32.0, 20.0), 14.5, 700, ui.c.text);
        ui.para(body, rect(r.x + 16.0, r.y + 32.0, r.w - 32.0, r.h - 38.0), 13.0, ui.c.dim);
        a.cut_top(10.0);
    }
    ui.button(rect(a.x, a.bottom() - 42.0, 150.0, 40.0), Some(g::BACK), tr("Back"), Kind::Primary, Act::Game(GameAct::Hub));
}

fn fmt_time(secs: u64) -> String {
    format!("{}:{:02}", secs / 60, secs % 60)
}

fn sudoku(ui: &mut Ui, a: Rect) {
    let Some(game) = ui.st.games.sudoku.clone() else {
        ui.center(tr("Making a puzzle…"), a, 16.0, 600, ui.c.dim);
        return;
    };
    let side_w = 248.0f32.min(a.w * 0.38);
    let board_side = (a.h - 54.0).min(a.w - side_w - 30.0).max(180.0);
    let board = rect(a.x + ((a.w - side_w - 24.0 - board_side) / 2.0).max(0.0), a.y + 44.0, board_side, board_side);
    let status = match game.state {
        SudokuState::Won => format!("{} · {}", tr("You win!"), fmt_time(game.elapsed_secs)),
        SudokuState::Failed => tr("Three mistakes. Try again.").into(),
        SudokuState::Playing if game.notes_mode => tr("Notes on").into(),
        SudokuState::Playing => tr("Fill 1 to 9 in every row, column and box").into(),
    };
    ui.center(&status, rect(board.x, a.y, board.w, 34.0), 17.0, 700, ui.c.text);
    ui.p.fill(board.inset(-10.0, -10.0), 24.0, ui.c.card);
    let cell = board.w / 9.0;
    let selected = ui.st.games.sudoku_selected.min(80);
    let (sel_row, sel_col) = (selected / 9, selected % 9);
    let sel_digit = game.entries[selected];
    let flash = ui.st.games.sudoku_flash;
    for i in 0..81 {
        let (row, col) = (i / 9, i % 9);
        let mut r = rect(board.x + col as f32 * cell, board.y + row as f32 * cell, cell, cell);
        // A mistake shakes its cell for a moment.
        if let Some((flash_cell, at, true)) = flash {
            if flash_cell == i && at.elapsed().as_millis() < 450 {
                let t = at.elapsed().as_secs_f32();
                r.x += (t * 55.0).sin() * 3.0 * (1.0 - t / 0.45);
            }
        }
        let same_unit = row == sel_row || col == sel_col || (row / 3 == sel_row / 3 && col / 3 == sel_col / 3);
        let same_digit = sel_digit != 0 && game.entries[i] == sel_digit;
        let hint_glow = matches!(flash, Some((c, at, false)) if c == i && at.elapsed().as_millis() < 600);
        let bg = if i == selected {
            ui.c.accent.alpha(0.42)
        } else if hint_glow {
            rgb(0x4ade80).alpha(0.45)
        } else if same_digit {
            ui.c.accent.alpha(0.28)
        } else if same_unit {
            ui.c.accent.alpha(0.13)
        } else {
            ui.c.well
        };
        ui.p.fill(r.inset(1.0, 1.0), 6.0, bg);
        let digit = game.entries[i];
        if digit != 0 {
            let col = if game.wrong(i) {
                rgb(0xf87171)
            } else if game.given(i) {
                ui.c.text
            } else {
                rgb(0x60a5fa)
            };
            let weight = if game.given(i) { 750 } else { 650 };
            ui.center(&digit.to_string(), r, (cell * 0.52).clamp(14.0, 30.0), weight, col);
        } else if game.notes[i] != 0 {
            for d in 1..=9u8 {
                if game.notes[i] & (1 << d) != 0 {
                    let nr = rect(r.x + ((d - 1) % 3) as f32 * cell / 3.0, r.y + ((d - 1) / 3) as f32 * cell / 3.0, cell / 3.0, cell / 3.0);
                    ui.center(&d.to_string(), nr, (cell * 0.24).clamp(8.0, 13.0), 600, ui.c.dim);
                }
            }
        }
        let label = format!("{} {} {}", tr("Cell"), row + 1, col + 1);
        let s = ui.spot(r, &label, 6.0, Act::Game(GameAct::SudokuCell(i)));
        s.detail = if digit != 0 { digit.to_string() } else { tr("Empty").into() };
    }
    // Box borders stand stronger than cell lines.
    for i in 0..=3 {
        let t = board.x + i as f32 * cell * 3.0;
        ui.p.line(t, board.y, t, board.bottom(), 2.2, ui.c.dim.alpha(0.55));
        let t = board.y + i as f32 * cell * 3.0;
        ui.p.line(board.x, t, board.right(), t, 2.2, ui.c.dim.alpha(0.55));
    }
    if game.state == SudokuState::Won {
        ui.out.falls.push(FallSpec {
            r: board.inset(-16.0, -16.0),
            colors: vec![rgb(0xfbbf24), rgb(0x4ade80), rgb(0x60a5fa), rgb(0xf472b6)],
            count: 42,
            speed: 0.55,
            size: (4.0, 7.0),
            sway: 16.0,
            spin: 1.6,
        });
    }
    // Side panel: difficulty, stats, tools, number pad.
    let mut s = rect(a.right() - side_w, a.y, side_w, a.h);
    ui.button(rect(s.x, s.y, 104.0, 36.0), Some(g::BACK), tr("Hub"), Kind::Normal, Act::Game(GameAct::Hub));
    ui.button(rect(s.right() - 104.0, s.y, 104.0, 36.0), Some(g::PAUSE), tr("Pause"), Kind::Normal, Act::Game(GameAct::Pause));
    s.cut_top(48.0);
    ui.text(tr("Difficulty"), rect(s.x, s.y, s.w, 18.0), 12.0, 600, ui.c.dim);
    s.cut_top(22.0);
    let labels = [tr("Easy"), tr("Medium"), tr("Hard"), tr("Expert")];
    let items: Vec<(String, bool, Act)> = SudokuDifficulty::ALL.iter().map(|d| (labels[d.index()].into(), game.difficulty == *d, Act::Game(GameAct::SudokuNew(*d)))).collect();
    ui.segments(rect(s.x, s.y, s.w, 38.0), &items);
    s.cut_top(48.0);
    let best = ui.st.games.save.sudoku_stats.best_secs[game.difficulty.index()];
    let rows = [
        (tr("Time"), fmt_time(game.elapsed_secs)),
        (tr("Mistakes"), format!("{} / 3", game.mistakes)),
        (tr("Hints"), format!("{}", game.hints)),
        (tr("Best time"), best.map(fmt_time).unwrap_or_else(|| "—".into())),
    ];
    for (label, value) in rows {
        ui.p.fill(rect(s.x, s.y, s.w, 34.0), 12.0, ui.c.card);
        ui.text(label, rect(s.x + 14.0, s.y, 120.0, 34.0), 12.5, 400, ui.c.dim);
        ui.right(&value, rect(s.x + 90.0, s.y, s.w - 104.0, 34.0), 13.0, 700, if label == tr("Mistakes") && game.mistakes > 0 { rgb(0xf87171) } else { ui.c.text });
        s.cut_top(40.0);
    }
    s.cut_top(2.0);
    let half = (s.w - 8.0) / 2.0;
    let tools =
        [(if game.notes_mode { tr("Notes on") } else { tr("Notes") }, GameAct::SudokuNotes), (tr("Erase"), GameAct::SudokuErase), (tr("Undo"), GameAct::SudokuUndo), (tr("Hint"), GameAct::SudokuHint)];
    for (i, (label, act)) in tools.iter().enumerate() {
        let r = rect(s.x + (i % 2) as f32 * (half + 8.0), s.y + (i / 2) as f32 * 44.0, half, 38.0);
        let kind = if i == 0 && game.notes_mode { Kind::Primary } else { Kind::Normal };
        ui.button(r, None, label, kind, Act::Game(*act));
    }
    s.cut_top(96.0);
    // Number pad with how many of each digit are left.
    let pad = (s.w - 16.0) / 3.0;
    for d in 1..=9u8 {
        let placed = game.entries.iter().filter(|e| **e == d).count();
        let r = rect(s.x + ((d - 1) % 3) as f32 * (pad + 8.0), s.y + ((d - 1) / 3) as f32 * 48.0, pad, 42.0);
        let kind = if sel_digit == d { Kind::Primary } else { Kind::Normal };
        let spot = ui.button(r, None, &d.to_string(), kind, Act::Game(GameAct::SudokuDigit(d)));
        spot.detail = format!("{} {}", 9usize.saturating_sub(placed), tr("left"));
    }
    s.cut_top(152.0);
    ui.button(rect(s.x, s.y, s.w, 40.0), Some(g::PLAY), tr("New game"), Kind::Primary, Act::Game(GameAct::SudokuNew(game.difficulty)));
    s.cut_top(48.0);
    ui.button(rect(s.x, s.y, s.w, 36.0), Some(g::RESTART), tr("Restart"), Kind::Normal, Act::Game(GameAct::Restart));
}
