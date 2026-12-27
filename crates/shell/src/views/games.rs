//! The game hub: a glass window over the desktop with the games in
//! it. Layout bands come from `ledge_games::layout`, so text rows and
//! actions can never overlap and thumbnail art is clipped to its
//! box. All art is our own procedural drawing: bevelled, lit and
//! shaded shapes with soft shadows, no flat blobs. Rules live in
//! `ledge-games`. Tic Tac Toe, Sudoku, Runner and Bubble Shooter
//! are playable; Gem Match stands as an honest coming-soon card.
use crate::state::*;
use crate::ui::*;
use ledge_compose::Painter;
use ledge_core::color::{rgb, Color};
use ledge_core::i18n::tr;
use ledge_core::{rect, Rect};
use ledge_games::bubble::{self, BubbleState, FailReason};
use ledge_games::layout;
use ledge_games::runner::{FOX_H, FOX_W, FOX_X, WORLD_W};
use ledge_games::{Difficulty, Mark, Mode, ObstacleKind, Outcome, RunnerState, SudokuDifficulty, SudokuState};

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
    p.circle(cx - r * 0.52, cy - r * 0.58, r * 0.10, Color::WHITE.alpha(0.95));
    p.arc(cx, cy, r * 0.86, r * 0.10, 0.68, 0.97, Color::WHITE.alpha(0.35));
    // Rim light all round and a bounce of light underneath: glass.
    p.ring(cx, cy, r * 0.96, (r * 0.07).max(1.0), 1.0, Color::WHITE.alpha(0.38), Color::BLACK.alpha(0.0));
    p.arc(cx, cy, r * 0.78, r * 0.09, 0.16, 0.40, col.mix(Color::WHITE, 0.55).alpha(0.55));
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
        GameScreen::Runner => tr("Runner"),
        GameScreen::Bubble | GameScreen::BubblePlay => tr("Bubble Shooter"),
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
        GameScreen::Runner => runner(ui, a),
        GameScreen::Bubble => bubble_levels(ui, a),
        GameScreen::BubblePlay => bubble_play(ui, a),
        GameScreen::Help => help(ui, a),
    }
    if ui.st.games.paused && matches!(ui.st.games.screen, GameScreen::TicTacToe | GameScreen::Sudoku | GameScreen::Runner | GameScreen::BubblePlay) {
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
        (tr("Runner"), tr("Jump and duck"), true),
        (tr("Bubble Shooter"), tr("Pop three or more"), true),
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
        } else if i == 2 {
            let best = ui.st.games.save.runner_stats.best;
            if best > 0 {
                format!("{} {} · {}", tr("Best score"), best, sub)
            } else {
                sub.to_string()
            }
        } else if i == 3 {
            let progress = ui.st.games.save.progress.get("bubble");
            let stars = progress.map_or(0, |p| p.total_stars());
            if stars > 0 {
                format!("{} {} / {} · {}", tr("Stars"), stars, bubble::LEVELS.len() * 3, sub)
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
            let open = match i {
                1 => GameAct::Sudoku,
                2 => GameAct::Runner,
                3 => GameAct::Bubble,
                _ => GameAct::TicTacToe,
            };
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

fn help(ui: &mut Ui, a: Rect) {
    let lines: [(&str, &str); 9] = [
        (tr("Tic Tac Toe"), tr("Take turns placing X and O. Three in a row wins. Play the computer on Easy, Medium or Unbeatable, or share the board with a friend.")),
        (tr("Sudoku"), tr("Fill every row, column and box with 1 to 9. Every puzzle has exactly one solution. Notes, undo and hints help; three mistakes end the game.")),
        (tr("Runner"), tr("Space, Up or click to jump. Hold Down to duck under birds, or to fall fast. The fox runs faster the further it gets, and day turns to night. One touch ends the run.")),
        (
            tr("Bubble Shooter"),
            tr("Aim with the mouse, click to shoot. The dotted line bounces off the walls. Three or more bubbles of one colour pop, and bubbles left hanging fall. Click the next bubble, or press S, to swap. Clear the board before your shots run out, and do not let bubbles cross the line. Twenty levels, three stars each."),
        ),
        (
            tr("Keyboard"),
            tr("Tab and arrow keys move, Enter plays. Number keys 1 to 9 play a cell. In Sudoku, arrows choose a cell, N is notes, H is a hint, U undoes. In Bubble Shooter, Left and Right aim, Space shoots, S or Tab swaps. Esc pauses, Esc again closes and keeps your progress."),
        ),
        (tr("Lives"), tr("Level games cost one life when a level fails. One life comes back every 20 minutes. Unlimited lives can be switched on in the hub. No payments, no ads.")),
        (
            tr("Window"),
            tr("Drag the title bar to move the games window. The full screen button fills the screen. Everything outside the window stays usable, and the game pauses when it loses focus."),
        ),
        (tr("Sound"), tr("Sound is off unless you switch it on with the speaker button.")),
        (tr("Coming soon"), tr("Gem Match arrives next.")),
    ];
    // Two columns when there is room, so every card fits above the
    // Back button at the default window size too.
    let cols = if a.w >= 640.0 { 2 } else { 1 };
    let col_w = (a.w - (cols - 1) as f32 * 12.0) / cols as f32;
    let mut tops = vec![a.y; cols];
    for (i, (title, body)) in lines.iter().enumerate() {
        let col = if cols == 2 && i >= 5 { 1 } else { 0 };
        let h = ui.p.height(body, 12.5, 400, col_w - 28.0) + 42.0;
        let r = rect(a.x + col as f32 * (col_w + 12.0), tops[col], col_w, h);
        tops[col] += h + 10.0;
        ui.p.fill(r, 16.0, ui.c.card);
        ui.text(title, rect(r.x + 14.0, r.y + 9.0, r.w - 28.0, 20.0), 14.0, 700, ui.c.text);
        ui.para(body, rect(r.x + 14.0, r.y + 30.0, r.w - 28.0, r.h - 36.0), 12.5, ui.c.dim);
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

/// Runner: our fox over parallax hills, day turning to night.
/// Rules and physics live in `ledge-games`; this only paints.
fn runner(ui: &mut Ui, a: Rect) {
    let is_lite = lite(ui);
    let calm = reduced(ui);
    let game = ui.st.games.runner.clone();
    // Controls row, then the scene fills the rest.
    let mut top = a;
    let controls = top.cut_top(44.0);
    ui.button(rect(controls.x, controls.y, 104.0, 38.0), Some(g::BACK), tr("Hub"), Kind::Normal, Act::Game(GameAct::Hub));
    ui.button(rect(controls.x + 112.0, controls.y, 104.0, 38.0), Some(g::PAUSE), tr("Pause"), Kind::Normal, Act::Game(GameAct::Pause));
    ui.button(rect(controls.right() - 128.0, controls.y, 128.0, 38.0), Some(g::RESTART), tr("Restart"), Kind::Normal, Act::Game(GameAct::Restart));
    let best = ui.st.games.save.runner_stats.best.max(game.score());
    let hud = format!("{} {}   ·   {} {}", tr("Score"), game.score(), tr("Best score"), best);
    fit(ui, &hud, rect(controls.x + 228.0, controls.y, (controls.w - 368.0).max(60.0), 38.0), 16.0, 700, ui.c.text, true);
    top.cut_top(10.0);
    let scene = top;
    let spot = ui.spot(scene, tr("Jump"), 24.0, Act::Game(GameAct::RunnerJump));
    spot.detail = tr("Space, Up or click to jump. Hold Down to duck.").into();
    let dark = game.darkness();
    let mix = |day: Color, night: Color| day.mix(night, dark);
    ui.p.clip(scene);
    // Sky, with a soft light pool around the sun or moon.
    let sky_top = mix(rgb(0x7ec8f7), rgb(0x0b1026));
    let sky_low = mix(rgb(0xe8f7ff), rgb(0x27335e));
    ui.p.fill_gradient(scene, 24.0, &[(0.0, sky_top), (0.62, sky_low), (1.0, mix(rgb(0xfde9c8), rgb(0x1c2447)))], false);
    let u = (scene.w / WORLD_W).min(scene.h / 330.0);
    let ox = scene.x + (scene.w - WORLD_W * u) / 2.0;
    let ground = scene.bottom() - 52.0 * u.max(0.6);
    let wx = |x: f32| ox + x * u;
    let wy = |y: f32| ground - y * u;
    // Sun by day, moon by night, both travelling their arc.
    let phase = game.day_phase();
    let sun_t = (phase / 0.52).clamp(0.0, 1.0);
    let moon_t = ((phase - 0.52) / 0.48).clamp(0.0, 1.0);
    if dark < 0.92 {
        let sx = scene.x + scene.w * (0.12 + sun_t * 0.76);
        let sy = scene.y + scene.h * (0.42 - (sun_t * std::f32::consts::PI).sin() * 0.30);
        if !is_lite {
            ui.p.soft_ellipse(sx, sy, 74.0 * u, 74.0 * u, rgb(0xffdf8a).alpha(0.45 * (1.0 - dark)));
        }
        bubble(ui.p, sx, sy, 26.0 * u, rgb(0xffc93c), is_lite);
    }
    if dark > 0.08 {
        let mx = scene.x + scene.w * (0.14 + moon_t * 0.72);
        let my = scene.y + scene.h * (0.40 - (moon_t * std::f32::consts::PI).sin() * 0.28);
        if !is_lite {
            ui.p.soft_ellipse(mx, my, 54.0 * u, 54.0 * u, rgb(0xcdd8ff).alpha(0.30 * dark));
        }
        ui.p.ellipse_gradient(mx, my, 20.0 * u, 20.0 * u, &[(0.0, rgb(0xffffff)), (0.7, rgb(0xe6ebf7)), (1.0, rgb(0xb9c4dd))]);
        ui.p.circle(mx + 8.0 * u, my - 5.0 * u, 16.0 * u, sky_top.mix(sky_low, 0.35).alpha(0.92));
        // Stars fade in with the dark.
        let stars = if is_lite { 26 } else { 64 };
        for i in 0..stars {
            let fx = ((i * 137 + 41) % 997) as f32 / 997.0;
            let fy = ((i * 89 + 17) % 613) as f32 / 613.0;
            let tw = if calm { 0.8 } else { 0.55 + 0.45 * (game.t * 2.2 + i as f32 * 1.7).sin().abs() };
            ui.p.circle(scene.x + fx * scene.w, scene.y + fy * scene.h * 0.55, (1.1 + (i % 3) as f32 * 0.5) * u, Color::WHITE.alpha(dark * tw * 0.9));
        }
    }
    // Clouds drift slower than the world: parallax.
    if !calm || true {
        let cloud_col = mix(Color::WHITE, rgb(0x39466e)).alpha(0.85);
        for i in 0..if is_lite { 3 } else { 5 } {
            let span = scene.w + 260.0;
            let cx = scene.x - 130.0 + (i as f32 * 271.0 - game.dist * 0.06).rem_euclid(span);
            let cy = scene.y + scene.h * (0.14 + (i % 3) as f32 * 0.09);
            let s = (0.8 + (i % 3) as f32 * 0.22) * u;
            ui.p.ellipse(cx, cy, 44.0 * s, 15.0 * s, cloud_col);
            ui.p.ellipse(cx - 26.0 * s, cy + 5.0 * s, 30.0 * s, 11.0 * s, cloud_col);
            ui.p.ellipse(cx + 28.0 * s, cy + 5.0 * s, 32.0 * s, 12.0 * s, cloud_col);
            ui.p.ellipse(cx - 6.0 * s, cy - 9.0 * s, 28.0 * s, 13.0 * s, cloud_col.mix(Color::WHITE, 0.25));
        }
    }
    // Two hill layers, the far one paler and slower.
    for (layer, (speed, lift, day, night)) in [(0.18, 118.0, rgb(0x9fd8a8), rgb(0x1d2c4a)), (0.38, 74.0, rgb(0x5cb877), rgb(0x16263f))].iter().enumerate() {
        let col = mix(*day, *night);
        let step = 190.0 * u;
        let off = (game.dist * speed * u).rem_euclid(step);
        let mut x = scene.x - step - off;
        let mut k = 0;
        while x < scene.right() + step {
            let h = lift * u * (0.82 + ((k + layer * 3) % 3) as f32 * 0.14);
            ui.p.ellipse(x + step / 2.0, ground + h * 0.32, step * 0.62, h, col);
            if !is_lite {
                ui.p.ellipse(x + step * 0.36, ground - h * 0.42, step * 0.30, h * 0.42, col.mix(Color::WHITE, 0.16));
            }
            x += step;
            k += 1;
        }
    }
    // Ground: shaded band, moving dashes, stones and grass tufts.
    let soil = mix(rgb(0x8a6844), rgb(0x2c2a3e));
    ui.p.fill_gradient(
        rect(scene.x, ground, scene.w, scene.bottom() - ground),
        0.0,
        &[(0.0, mix(rgb(0x6fbf73), rgb(0x24402f))), (0.16, soil.mix(Color::WHITE, 0.10)), (1.0, soil.mix(Color::BLACK, 0.30))],
        false,
    );
    ui.p.line(scene.x, ground, scene.right(), ground, 2.6, mix(rgb(0xbff0c2), rgb(0x3d5c46)).alpha(0.9));
    let dash = 64.0 * u;
    let off = (game.dist * u).rem_euclid(dash);
    let mut x = scene.x - dash - off;
    let mut k = 0;
    while x < scene.right() + dash {
        ui.p.line(x, ground + 15.0 * u, x + 26.0 * u, ground + 15.0 * u, 2.4, Color::WHITE.alpha(0.28));
        if k % 2 == 0 {
            ui.p.ellipse(x + 44.0 * u, ground + 26.0 * u, 7.0 * u, 3.6 * u, soil.mix(Color::WHITE, 0.22));
        } else if !is_lite {
            for b in -1..=1 {
                ui.p.line(x + 44.0 * u + b as f32 * 3.0 * u, ground + 2.0, x + 44.0 * u + b as f32 * 5.0 * u, ground - 8.0 * u, 1.6, mix(rgb(0x3f9e57), rgb(0x2c5c40)));
            }
        }
        x += dash;
        k += 1;
    }
    // Obstacles, each shaded like the thumbnail art.
    for obstacle in &game.obstacles {
        let r = rect(wx(obstacle.x), wy(obstacle.alt + obstacle.h), obstacle.w * u, obstacle.h * u);
        if r.right() < scene.x || r.x > scene.right() {
            continue;
        }
        if obstacle.alt == 0.0 {
            ui.p.soft_ellipse(r.cx(), ground + 4.0 * u, r.w * 0.55, 5.0 * u, Color::BLACK.alpha(0.25));
        }
        match obstacle.kind {
            ObstacleKind::Rock => {
                let grey = mix(rgb(0x9aa5b5), rgb(0x4a5468));
                ui.p.polygon_gradient(
                    &[(r.x, r.bottom()), (r.x + r.w * 0.16, r.y + r.h * 0.34), (r.x + r.w * 0.48, r.y), (r.x + r.w * 0.86, r.y + r.h * 0.26), (r.right(), r.bottom())],
                    &[(0.0, grey.mix(Color::WHITE, 0.42)), (0.55, grey), (1.0, grey.mix(Color::BLACK, 0.34))],
                );
                ui.p.polygon(&[(r.x + r.w * 0.48, r.y), (r.x + r.w * 0.86, r.y + r.h * 0.26), (r.cx(), r.bottom()), (r.x + r.w * 0.30, r.y + r.h * 0.55)], grey.mix(Color::BLACK, 0.16));
                ui.p.line(r.x + r.w * 0.20, r.y + r.h * 0.36, r.x + r.w * 0.46, r.y + r.h * 0.08, 1.8, Color::WHITE.alpha(0.55));
                if !is_lite {
                    ui.p.circle(r.x + r.w * 0.66, r.y + r.h * 0.52, 2.2 * u, Color::BLACK.alpha(0.18));
                    ui.p.circle(r.x + r.w * 0.34, r.y + r.h * 0.72, 1.8 * u, Color::WHITE.alpha(0.35));
                }
            }
            ObstacleKind::Stump => {
                wood(ui.p, rect(r.x + r.w * 0.14, r.y + r.h * 0.16, r.w * 0.72, r.h * 0.84), 6.0 * u, is_lite);
                ui.p.ellipse(r.cx(), r.y + r.h * 0.16, r.w * 0.40, r.h * 0.17, rgb(0xe8c491));
                ui.p.ring(r.cx(), r.y + r.h * 0.16, r.w * 0.26, 1.6, 1.0, rgb(0xb98a56), Color::BLACK.alpha(0.0));
                ui.p.ring(r.cx(), r.y + r.h * 0.16, r.w * 0.13, 1.4, 1.0, rgb(0xa87a4a), Color::BLACK.alpha(0.0));
                ui.p.polygon(&[(r.x + r.w * 0.14, r.bottom()), (r.x - r.w * 0.08, r.bottom()), (r.x + r.w * 0.22, r.bottom() - r.h * 0.20)], rgb(0x6d4a2c));
                ui.p.polygon(&[(r.right() - r.w * 0.14, r.bottom()), (r.right() + r.w * 0.08, r.bottom()), (r.right() - r.w * 0.22, r.bottom() - r.h * 0.20)], rgb(0x6d4a2c));
            }
            ObstacleKind::Bush => {
                let leaf = mix(rgb(0x2f9e57), rgb(0x1d4630));
                for (fx, fy, fr) in [(0.24, 0.62, 0.30), (0.50, 0.40, 0.36), (0.76, 0.62, 0.30), (0.38, 0.72, 0.28), (0.64, 0.74, 0.27)] {
                    ui.p.ellipse_gradient(r.x + r.w * fx, r.y + r.h * fy, r.w * fr, r.h * fr, &[(0.0, leaf.mix(Color::WHITE, 0.38)), (0.6, leaf), (1.0, leaf.mix(Color::BLACK, 0.32))]);
                }
                if !is_lite {
                    for (fx, fy) in [(0.34, 0.48), (0.58, 0.34), (0.72, 0.60), (0.46, 0.68)] {
                        bubble(ui.p, r.x + r.w * fx, r.y + r.h * fy, 3.4 * u, rgb(0xe5484d), true);
                    }
                }
            }
            ObstacleKind::Bird => {
                let body = mix(rgb(0x5b8def), rgb(0x35507e));
                let flap = if calm { 0.3 } else { (game.t * 16.0 + obstacle.x * 0.05).sin() };
                // Far wing, body, near wing, tail, beak, eye.
                ui.p.polygon(&[(r.cx(), r.cy()), (r.x + r.w * 0.06, r.cy() - r.h * (0.55 + flap * 0.38)), (r.x + r.w * 0.34, r.cy() + r.h * 0.08)], body.mix(Color::BLACK, 0.24));
                ui.p.ellipse_gradient(r.cx(), r.cy(), r.w * 0.42, r.h * 0.40, &[(0.0, body.mix(Color::WHITE, 0.45)), (0.6, body), (1.0, body.mix(Color::BLACK, 0.30))]);
                ui.p.ellipse(r.cx() + r.w * 0.10, r.cy() + r.h * 0.16, r.w * 0.26, r.h * 0.22, Color::WHITE.alpha(0.85));
                ui.p.polygon(
                    &[(r.cx() - r.w * 0.05, r.cy() - r.h * 0.10), (r.x + r.w * 0.22, r.cy() - r.h * (0.85 + flap * 0.45)), (r.x + r.w * 0.46, r.cy() + r.h * 0.02)],
                    body.mix(Color::WHITE, 0.14),
                );
                ui.p.polygon(&[(r.x + r.w * 0.10, r.cy()), (r.x - r.w * 0.16, r.cy() - r.h * 0.28), (r.x - r.w * 0.10, r.cy() + r.h * 0.26)], body.mix(Color::BLACK, 0.14));
                ui.p.polygon(&[(r.right() - r.w * 0.04, r.cy() - r.h * 0.10), (r.right() + r.w * 0.20, r.cy() + r.h * 0.02), (r.right() - r.w * 0.06, r.cy() + r.h * 0.16)], rgb(0xf59e0b));
                ui.p.circle(r.right() - r.w * 0.20, r.cy() - r.h * 0.16, 2.6 * u, rgb(0x14213d));
                ui.p.circle(r.right() - r.w * 0.18, r.cy() - r.h * 0.22, 0.9 * u, Color::WHITE);
            }
        }
    }
    draw_fox(ui, &game, wx(FOX_X), ground, u, is_lite, calm);
    // Dust kicked up behind the fox while it runs on the ground.
    if game.state == RunnerState::Running && !game.airborne() && !calm {
        let count = if is_lite { 4 } else { 9 };
        for i in 0..count {
            let age = ((game.t * 2.6 + i as f32 / count as f32) % 1.0).max(0.0);
            let px = wx(FOX_X) - age * 58.0 * u;
            let py = ground - (4.0 + age * 15.0) * u;
            ui.p.soft_ellipse(px, py, (3.0 + age * 8.0) * u, (2.0 + age * 4.5) * u, mix(rgb(0xd9c4a3), rgb(0x5a5f7a)).alpha(0.38 * (1.0 - age)));
        }
    }
    ui.p.unclip();
    ui.p.stroke(scene, 24.0, 1.0, Color::WHITE.alpha(0.25));
    match game.state {
        RunnerState::Ready => {
            let card = scene.center(360.0, 118.0);
            bevel(ui.p, card, 20.0, ui.c.solid.alpha(0.94), is_lite);
            fit(ui, tr("Ready?"), rect(card.x + 16.0, card.y + 16.0, card.w - 32.0, 30.0), 21.0, 700, ui.c.text, true);
            ui.para(tr("Space, Up or click to jump. Hold Down to duck."), rect(card.x + 22.0, card.y + 52.0, card.w - 44.0, 44.0), 13.0, ui.c.dim);
        }
        RunnerState::Dead => {
            let card = scene.center(360.0, 196.0);
            bevel(ui.p, card, 22.0, ui.c.solid.alpha(0.95), is_lite);
            fit(ui, tr("Run over"), rect(card.x + 16.0, card.y + 18.0, card.w - 32.0, 30.0), 22.0, 700, ui.c.text, true);
            let line = if ui.st.games.runner_new_best {
                format!("{} {} · {}", tr("Score"), game.score(), tr("New best!"))
            } else {
                format!("{} {} · {} {}", tr("Score"), game.score(), tr("Best score"), best)
            };
            fit(ui, &line, rect(card.x + 16.0, card.y + 56.0, card.w - 32.0, 24.0), 15.0, 600, ui.c.dim, true);
            ui.button(rect(card.cx() - 110.0, card.y + 96.0, 220.0, 44.0), Some(g::PLAY), tr("Run again"), Kind::Primary, Act::Game(GameAct::Restart));
            fit(ui, tr("or press Space"), rect(card.x + 16.0, card.y + 150.0, card.w - 32.0, 20.0), 12.0, 400, ui.c.dim, true);
        }
        RunnerState::Running => {}
    }
}

/// Our fox: shaded body, ears, muzzle, flowing scarf, bushy tail,
/// running legs, squash and stretch. Same friend as the thumbnail.
fn draw_fox(ui: &mut Ui, game: &ledge_games::RunnerGame, left: f32, ground: f32, u: f32, is_lite: bool, calm: bool) {
    let squash = if calm { 1.0 } else { game.squash() };
    let w = FOX_W * u * (2.0 - squash).clamp(0.82, 1.18);
    let h = FOX_H * u * squash;
    let feet = ground - game.y * u;
    let cx = left + FOX_W * u / 2.0;
    let cy = feet - h * 0.52;
    // Shadow shrinks and fades as the fox rises.
    let lift = (game.y / 190.0).clamp(0.0, 1.0);
    ui.p.soft_ellipse(cx, ground + 5.0 * u, w * 0.52 * (1.0 - lift * 0.45), 6.0 * u * (1.0 - lift * 0.4), Color::BLACK.alpha(0.30 * (1.0 - lift * 0.55)));
    let orange = rgb(0xf08a3c);
    let deep = rgb(0xc25e1e);
    let cream = rgb(0xfff1e0);
    let run = if game.state == RunnerState::Running && !game.airborne() && !calm { (game.dist * 0.055).sin() } else { 0.0 };
    // Bushy tail behind, white tip, waving with the run.
    let tail_wave = if calm { 0.0 } else { (game.t * 7.0).sin() * 0.10 };
    ui.p.polygon_gradient(
        &[(cx - w * 0.34, cy + h * 0.10), (cx - w * 1.02, cy - h * (0.28 + tail_wave)), (cx - w * 1.14, cy + h * 0.22), (cx - w * 0.40, cy + h * 0.42)],
        &[(0.0, orange.mix(Color::WHITE, 0.25)), (0.6, orange), (1.0, deep)],
    );
    ui.p.polygon(&[(cx - w * 0.92, cy - h * (0.20 + tail_wave)), (cx - w * 1.14, cy + h * 0.22), (cx - w * 0.78, cy + h * 0.26)], cream);
    // Legs: two pairs swinging opposite, tucked in the air.
    let leg = |ui: &mut Ui, hip_x: f32, swing: f32, col: Color| {
        let foot_x = if game.airborne() { hip_x + swing * w * 0.16 } else { hip_x + swing * w * 0.34 };
        let foot_y = if game.airborne() { feet - h * 0.16 } else { feet - (swing.abs() * h * 0.10) };
        ui.p.line(hip_x, cy + h * 0.34, foot_x, foot_y, 5.2 * u, col);
        ui.p.ellipse(foot_x + 3.0 * u, foot_y, 5.0 * u, 3.0 * u, col.mix(Color::BLACK, 0.18));
    };
    leg(ui, cx - w * 0.26, -run, deep);
    leg(ui, cx + w * 0.28, run, deep);
    // Ears with inner shade.
    for (ex, tilt) in [(cx - w * 0.30, -0.16), (cx + w * 0.24, 0.10)] {
        ui.p.polygon(&[(ex - w * 0.16, cy - h * 0.38), (ex + tilt * w, cy - h * 0.96), (ex + w * 0.20, cy - h * 0.42)], deep);
        ui.p.polygon(&[(ex - w * 0.07, cy - h * 0.46), (ex + tilt * w * 0.9, cy - h * 0.80), (ex + w * 0.11, cy - h * 0.48)], rgb(0xffd9c2));
    }
    // Body and head as one shaded round friend, like the thumbnail.
    ui.p.ellipse_gradient(cx, cy, w * 0.52, h * 0.52, &[(0.0, rgb(0xffb066)), (0.55, orange), (1.0, deep)]);
    if !is_lite {
        ui.p.ellipse(cx - w * 0.18, cy - h * 0.30, w * 0.26, h * 0.16, Color::WHITE.alpha(0.28));
        ui.p.arc(cx, cy, w * 0.46, 2.2 * u, 0.10, 0.40, deep.alpha(0.55));
    }
    // Cheek fluff and muzzle.
    ui.p.polygon(&[(cx + w * 0.10, cy + h * 0.34), (cx + w * 0.52, cy + h * 0.10), (cx + w * 0.58, cy + h * 0.44)], cream);
    ui.p.ellipse(cx + w * 0.36, cy + h * 0.20, w * 0.30, h * 0.24, cream);
    ui.p.ellipse(cx + w * 0.62, cy + h * 0.10, w * 0.09, h * 0.08, rgb(0x1e293b));
    ui.p.circle(cx + w * 0.59, cy + h * 0.07, 1.6 * u, Color::WHITE.alpha(0.8));
    // Eye, blinking now and then; closed swirl of effort when dead.
    let blink = !calm && (game.t % 3.7) > 3.58;
    if game.state == RunnerState::Dead {
        ui.p.line(cx + w * 0.20, cy - h * 0.22, cx + w * 0.34, cy - h * 0.08, 2.4 * u, rgb(0x1e293b));
        ui.p.line(cx + w * 0.34, cy - h * 0.22, cx + w * 0.20, cy - h * 0.08, 2.4 * u, rgb(0x1e293b));
    } else if blink {
        ui.p.line(cx + w * 0.19, cy - h * 0.15, cx + w * 0.35, cy - h * 0.15, 2.4 * u, rgb(0x1e293b));
    } else {
        ui.p.circle(cx + w * 0.27, cy - h * 0.15, 3.6 * u, rgb(0x1e293b));
        ui.p.circle(cx + w * 0.30, cy - h * 0.20, 1.2 * u, Color::WHITE);
    }
    if !is_lite {
        ui.p.ellipse(cx + w * 0.08, cy + h * 0.08, w * 0.11, h * 0.07, rgb(0xf59e8c).alpha(0.55));
    }
    // Scarf: band round the neck, tail streaming behind.
    let stream = if calm { 0.0 } else { (game.t * 9.0).sin() * 0.08 };
    ui.p.polygon_gradient(
        &[(cx - w * 0.30, cy + h * 0.30), (cx - w * 1.06, cy + h * (0.12 + stream)), (cx - w * 1.00, cy + h * (0.44 + stream)), (cx - w * 0.24, cy + h * 0.52)],
        &[(0.0, rgb(0xef4444)), (1.0, rgb(0xb91c1c))],
    );
    for i in 0..3 {
        let fx = cx - w * (0.98 - i as f32 * 0.02);
        ui.p.line(fx, cy + h * (0.40 + stream), fx - 3.0 * u, cy + h * (0.54 + stream), 1.8 * u, rgb(0xb91c1c));
    }
    ui.p.fill(rect(cx - w * 0.44, cy + h * 0.26, w * 0.86, h * 0.24), h * 0.12, rgb(0xdc2626));
    ui.p.fill(rect(cx - w * 0.44, cy + h * 0.26, w * 0.86, h * 0.09), h * 0.05, rgb(0xf87171).alpha(0.8));
    // Front legs over the scarf line.
    leg(ui, cx - w * 0.16, run, orange.mix(Color::BLACK, 0.08));
    leg(ui, cx + w * 0.38, -run, orange.mix(Color::BLACK, 0.08));
}

/// Bubble colours, in rule order. Each also carries a small white
/// mark, so colour is never the only way to tell bubbles apart.
const BUBBLE_COLOURS: [u32; 6] = [0xef4444, 0x3b82f6, 0x22c55e, 0xf59e0b, 0xa855f7, 0xec4899];

fn bubble_colour(colour: u8) -> Color {
    rgb(BUBBLE_COLOURS[(colour as usize) % BUBBLE_COLOURS.len()])
}

fn draw_bubble(ui: &Ui, cx: f32, cy: f32, r: f32, colour: u8, alpha: f32) {
    let col = bubble_colour(colour);
    bubble(ui.p, cx, cy, r, col.alpha(alpha), lite(ui));
    // The distinguishing mark, soft under the glass.
    let mark = Color::WHITE.alpha(0.55 * alpha);
    let s = r * 0.34;
    match colour % 6 {
        0 => ui.p.circle(cx, cy + r * 0.08, s * 0.55, mark),
        1 => ui.p.polygon(&[(cx, cy - s * 0.7), (cx - s * 0.75, cy + s * 0.6), (cx + s * 0.75, cy + s * 0.6)], mark),
        2 => ui.p.fill(rect(cx - s * 0.55, cy - s * 0.45, s * 1.1, s * 1.1), 2.0, mark),
        3 => ui.p.polygon(&[(cx, cy - s * 0.8), (cx + s * 0.7, cy), (cx, cy + s * 0.8), (cx - s * 0.7, cy)], mark),
        4 => {
            ui.p.line(cx - s * 0.6, cy - s * 0.5, cx + s * 0.6, cy + s * 0.7, r * 0.13, mark);
            ui.p.line(cx + s * 0.6, cy - s * 0.5, cx - s * 0.6, cy + s * 0.7, r * 0.13, mark);
        }
        _ => draw_star(ui.p, cx, cy + r * 0.06, s * 0.95, mark),
    }
}

fn draw_star(p: &Painter, cx: f32, cy: f32, r: f32, col: Color) {
    let mut points = Vec::with_capacity(10);
    for i in 0..10 {
        let ang = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::PI / 5.0;
        let rad = if i % 2 == 0 { r } else { r * 0.46 };
        points.push((cx + ang.cos() * rad, cy + ang.sin() * rad));
    }
    p.polygon(&points, col);
}

fn draw_lock(p: &Painter, cx: f32, cy: f32, s: f32, col: Color) {
    p.arc(cx, cy - s * 0.28, s * 0.52, s * 0.20, 0.5, 1.0, col);
    p.fill(rect(cx - s * 0.62, cy - s * 0.30, s * 1.24, s * 1.05), s * 0.22, col);
    p.circle(cx, cy + s * 0.18, s * 0.20, Color::BLACK.alpha(0.35));
}

/// Where the Bubble board sits inside the content area. Shared with
/// the pointer aim, so the mouse and the painting always agree.
pub(crate) fn bubble_board(a: Rect) -> Rect {
    let area = rect(a.x, a.y + 54.0, (a.w - bubble_side_w(a) - 16.0).max(200.0), (a.h - 54.0).max(200.0));
    let scale = (area.w / bubble::BOARD_W).min(area.h / bubble::BOARD_H);
    rect(area.cx() - bubble::BOARD_W * scale / 2.0, area.y + (area.h - bubble::BOARD_H * scale) / 2.0, bubble::BOARD_W * scale, bubble::BOARD_H * scale)
}
fn bubble_side_w(a: Rect) -> f32 {
    232.0f32.min(a.w * 0.34).max(168.0)
}

/// Level select: twenty levels, stars earned, locks ahead, and the
/// refill countdown when the lives pool is empty.
fn bubble_levels(ui: &mut Ui, a: Rect) {
    let progress = ui.st.games.save.progress.get("bubble").cloned().unwrap_or_default();
    let unlocked = progress.level.max(1).min(bubble::LEVELS.len() as u32);
    let can_play = ui.st.games.save.lives.unlimited || ui.st.games.save.lives.count > 0;
    let mut top = a;
    let controls = top.cut_top(44.0);
    ui.button(rect(controls.x, controls.y, 104.0, 38.0), Some(g::BACK), tr("Hub"), Kind::Normal, Act::Game(GameAct::Hub));
    let total = format!("{} {} / {}", tr("Stars"), progress.total_stars(), bubble::LEVELS.len() * 3);
    fit(ui, &total, rect(controls.x + 116.0, controls.y, 220.0, 38.0), 16.0, 700, ui.c.text, false);
    if ui.st.games.bubble.as_ref().is_some_and(|g| g.state == BubbleState::Playing) {
        let level = ui.st.games.bubble.as_ref().map_or(1, |g| g.level);
        let label = format!("{} · {} {}", tr("Continue"), tr("Level"), level);
        ui.button(rect(controls.right() - 210.0, controls.y, 210.0, 38.0), Some(g::PLAY), &label, Kind::Primary, Act::Game(GameAct::BubbleContinue));
    }
    top.cut_top(6.0);
    if !can_play {
        let secs = ui.st.games.save.lives.next_in(ui.st.now).unwrap_or(0);
        let note = format!("{} · {} {}:{:02}", tr("Out of lives"), tr("Next life in"), secs / 60, secs % 60);
        let banner = top.cut_top(40.0);
        bevel(ui.p, banner, 14.0, rgb(0x7f1d1d), lite(ui));
        heart(ui.p, banner.x + 24.0, banner.cy(), 8.0, rgb(0xf87171));
        fit(ui, &note, rect(banner.x + 42.0, banner.y, banner.w - 58.0, banner.h), 14.0, 700, Color::WHITE, false);
        top.cut_top(8.0);
    }
    let cols = 5usize;
    let rows = bubble::LEVELS.len().div_ceil(cols);
    let gap = 12.0;
    let card_w = (top.w - gap * (cols - 1) as f32) / cols as f32;
    let card_h = ((top.h - gap * (rows - 1) as f32) / rows as f32).min(118.0);
    for i in 0..bubble::LEVELS.len() {
        let number = i as u32 + 1;
        let r = rect(top.x + (i % cols) as f32 * (card_w + gap), top.y + (i / cols) as f32 * (card_h + gap), card_w, card_h);
        let locked = number > unlocked;
        let stars = progress.stars.get(&number).copied().unwrap_or(0);
        let base = if locked {
            ui.c.track
        } else if stars > 0 {
            ui.c.accent.mix(ui.c.raised, 0.45)
        } else {
            ui.c.raised
        };
        bevel(ui.p, r, 18.0, base, lite(ui));
        if locked {
            draw_lock(ui.p, r.cx(), r.y + card_h * 0.40, 15.0, ui.c.dim);
            fit(ui, &number.to_string(), rect(r.x + 8.0, r.bottom() - 34.0, r.w - 16.0, 24.0), 16.0, 700, ui.c.dim, true);
        } else {
            // A few of the level's own bubbles along the top.
            let spec = &bubble::LEVELS[i];
            let mut shown = 0;
            for ch in spec.rows[0].chars() {
                if let Some(d) = ch.to_digit(10) {
                    if shown < 4 {
                        draw_bubble(ui, r.cx() + (shown as f32 - 1.5) * 21.0, r.y + card_h * 0.19, 9.5, d as u8, if can_play { 1.0 } else { 0.45 });
                        shown += 1;
                    }
                }
            }
            fit(ui, &number.to_string(), rect(r.x + 8.0, r.y + card_h * 0.32, r.w - 16.0, 30.0), 22.0, 750, if can_play { ui.c.text } else { ui.c.dim }, true);
            for k in 0..3u8 {
                let col = if k < stars { rgb(0xfbbf24) } else { ui.c.track };
                draw_star(ui.p, r.cx() + (k as f32 - 1.0) * 24.0, r.bottom() - card_h * 0.17, 9.0, col);
            }
        }
        let label = format!("{} {}", tr("Level"), number);
        let s = ui.spot(r, &label, 18.0, Act::Game(GameAct::BubbleLevel(number)));
        s.detail = if locked {
            tr("Locked. Finish the level before it.").into()
        } else if !can_play {
            tr("Out of lives").into()
        } else if stars > 0 {
            format!("{} {}", stars, tr("stars"))
        } else {
            tr("Play now").into()
        };
    }
}

/// One Bubble level: glossy board, dotted bouncing aim, shooter,
/// side panel, effects, and the win/fail card.
fn bubble_play(ui: &mut Ui, a: Rect) {
    let Some(game) = ui.st.games.bubble.clone() else {
        ui.center(tr("Choose a level"), a, 16.0, 600, ui.c.dim);
        ui.button(rect(a.cx() - 90.0, a.cy() + 24.0, 180.0, 40.0), Some(g::PLAY), tr("Levels"), Kind::Primary, Act::Game(GameAct::BubbleLevels));
        return;
    };
    let is_lite = lite(ui);
    let calm = reduced(ui);
    let mut top = a;
    let controls = top.cut_top(44.0);
    ui.button(rect(controls.x, controls.y, 96.0, 38.0), Some(g::BACK), tr("Hub"), Kind::Normal, Act::Game(GameAct::Hub));
    ui.button(rect(controls.x + 104.0, controls.y, 104.0, 38.0), Some(g::APPS), tr("Levels"), Kind::Normal, Act::Game(GameAct::BubbleLevels));
    ui.button(rect(controls.x + 216.0, controls.y, 104.0, 38.0), Some(g::PAUSE), tr("Pause"), Kind::Normal, Act::Game(GameAct::Pause));
    let hud = format!("{} {}   ·   {} {}   ·   {} {}", tr("Level"), game.level, tr("Score"), game.score, tr("Shots"), game.shots_left);
    fit(ui, &hud, rect(controls.x + 332.0, controls.y, (controls.right() - controls.x - 340.0).max(80.0), 38.0), 16.0, 700, ui.c.text, true);
    let board = bubble_board(a);
    let scale = board.w / bubble::BOARD_W;
    let bx = |x: f32| board.x + x * scale;
    let by = |y: f32| board.y + y * scale;
    // The cabinet: deep glass, soft light, ceiling bar, dead line.
    ui.p.clip(board);
    ui.p.fill_gradient(board, 22.0, &[(0.0, rgb(0x1e3a5f)), (0.55, rgb(0x16283f)), (1.0, rgb(0x0e1a2b))], false);
    if !is_lite {
        ui.p.soft_ellipse(board.cx(), board.y + board.h * 0.16, board.w * 0.62, board.h * 0.34, rgb(0x7dd3fc).alpha(0.16));
        ui.p.soft_ellipse(board.cx(), board.bottom() - 30.0 * scale, board.w * 0.5, 60.0 * scale, rgb(0xf59e0b).alpha(0.10));
    }
    // Faint hex guides where bubbles can settle.
    if !is_lite {
        for row in 0..bubble::FAIL_ROW {
            for col in 0..bubble::cols_in_row(row) {
                if game.get(row, col).is_none() {
                    let (x, y) = bubble::center(row, col);
                    ui.p.ring(bx(x), by(y), bubble::RADIUS * scale * 0.92, 1.0, 1.0, Color::WHITE.alpha(0.05), Color::BLACK.alpha(0.0));
                }
            }
        }
    }
    bevel(ui.p, rect(board.x + 6.0, board.y + 2.0, board.w - 12.0, 10.0 * scale.max(0.7)), 5.0, rgb(0x8a6844), is_lite);
    // The line bubbles must not cross.
    let dead = by(bubble::DEAD_Y);
    let mut dash_x = board.x + 10.0;
    while dash_x < board.right() - 16.0 {
        ui.p.line(dash_x, dead, dash_x + 14.0, dead, 2.4, rgb(0xf87171).alpha(0.85));
        dash_x += 24.0;
    }
    // Aim: dotted path with its wall bounce, ghost where it lands.
    let aiming = game.state == BubbleState::Playing && game.flying.is_none() && !ui.st.games.paused;
    if aiming {
        let points = game.trajectory(ui.st.games.bubble_aim);
        let total = points.len().max(1) as f32;
        for (i, (x, y)) in points.iter().enumerate() {
            let fade = 1.0 - i as f32 / total * 0.55;
            ui.p.circle(bx(*x), by(*y), (3.4 * scale).max(1.8), Color::WHITE.alpha(0.85 * fade));
            ui.p.circle(bx(*x), by(*y), (1.6 * scale).max(1.0), bubble_colour(game.current).alpha(0.9 * fade));
        }
        if let Some((row, col)) = game.aim_cell(ui.st.games.bubble_aim) {
            let (x, y) = bubble::center(row, col);
            ui.p.ring(bx(x), by(y), bubble::RADIUS * scale * 0.98, 2.0, 1.0, Color::WHITE.alpha(0.65), Color::BLACK.alpha(0.0));
            draw_bubble(ui, bx(x), by(y), bubble::RADIUS * scale * 0.94, game.current, 0.35);
        }
    }
    // Settled bubbles.
    for row in 0..bubble::MAX_ROWS {
        for col in 0..bubble::cols_in_row(row) {
            if let Some(colour) = game.get(row, col) {
                let (x, y) = bubble::center(row, col);
                draw_bubble(ui, bx(x), by(y), bubble::RADIUS * scale * 0.97, colour, 1.0);
            }
        }
    }
    // Effects: shatter shards and falling bubbles, from their age.
    if !calm {
        for fx in &ui.st.games.bubble_fx {
            let t = fx.born.elapsed().as_secs_f32();
            if fx.falling {
                if t > 1.15 {
                    continue;
                }
                let y = fx.y + fx.vy * t + 620.0 * t * t;
                let alpha = (1.0 - (t / 1.15).powi(2)).clamp(0.0, 1.0);
                draw_bubble(ui, bx(fx.x), by(y), bubble::RADIUS * scale * 0.97, fx.colour, alpha);
            } else {
                if t > 0.55 {
                    continue;
                }
                let x = fx.x + fx.vx * t;
                let y = fx.y + fx.vy * t + 420.0 * t * t;
                let alpha = 1.0 - t / 0.55;
                ui.p.circle(bx(x), by(y), (4.2 - t * 5.0).max(1.2) * scale, bubble_colour(fx.colour).alpha(alpha));
                ui.p.circle(bx(x) - 1.0, by(y) - 1.0, 1.2 * scale, Color::WHITE.alpha(0.8 * alpha));
            }
        }
    }
    // The shooter: our own pedestal, barrel along the aim, loaded
    // bubble, and the next bubble waiting in its cradle.
    let (sx, sy) = (bx(bubble::SHOOTER_X), by(bubble::SHOOTER_Y));
    let aim = ui.st.games.bubble_aim;
    let (dx, dy) = (aim.sin(), -aim.cos());
    ui.p.soft_ellipse(sx, board.bottom() - 8.0 * scale, 74.0 * scale, 13.0 * scale, Color::BLACK.alpha(0.4));
    ui.p.polygon_gradient(
        &[(sx - 46.0 * scale, board.bottom() - 6.0 * scale), (sx - 22.0 * scale, sy + 16.0 * scale), (sx + 22.0 * scale, sy + 16.0 * scale), (sx + 46.0 * scale, board.bottom() - 6.0 * scale)],
        &[(0.0, rgb(0xb98a56)), (0.55, rgb(0x8a6844)), (1.0, rgb(0x5d3c24))],
    );
    ui.p.line(sx - 40.0 * scale, board.bottom() - 8.0 * scale, sx + 40.0 * scale, board.bottom() - 8.0 * scale, 2.0, Color::WHITE.alpha(0.35));
    // Barrel: a tapered tube from the pivot toward the aim.
    let (px, py) = (sx + dx * 34.0 * scale, sy + dy * 34.0 * scale);
    let (nx, ny) = (-dy, dx);
    ui.p.polygon(
        &[
            (sx + nx * 11.0 * scale, sy + ny * 11.0 * scale),
            (px + nx * 7.0 * scale, py + ny * 7.0 * scale),
            (px - nx * 7.0 * scale, py - ny * 7.0 * scale),
            (sx - nx * 11.0 * scale, sy - ny * 11.0 * scale),
        ],
        rgb(0x475569),
    );
    ui.p.line(sx + nx * 6.0 * scale, sy + ny * 6.0 * scale, px + nx * 3.5 * scale, py + ny * 3.5 * scale, 2.2 * scale, Color::WHITE.alpha(0.5));
    ui.p.ring(px, py, 8.5 * scale, 3.0 * scale, 1.0, rgb(0x94a3b8), Color::BLACK.alpha(0.0));
    bubble(ui.p, sx, sy, 15.0 * scale, rgb(0x64748b), is_lite);
    if game.state == BubbleState::Playing && game.flying.is_none() {
        draw_bubble(ui, sx, sy, bubble::RADIUS * scale * 0.97, game.current, 1.0);
    }
    if let Some(fly) = game.flying {
        draw_bubble(ui, bx(fly.x), by(fly.y), bubble::RADIUS * scale * 0.97, fly.colour, 1.0);
    }
    // Next bubble cradle, bottom-left of the cabinet.
    let (crx, cry) = (bx(52.0), by(bubble::SHOOTER_Y + 6.0));
    ui.p.soft_ellipse(crx, cry + 20.0 * scale, 26.0 * scale, 7.0 * scale, Color::BLACK.alpha(0.4));
    ui.p.arc(crx, cry + 4.0 * scale, 21.0 * scale, 4.0 * scale, 0.08, 0.46, rgb(0x94a3b8));
    draw_bubble(ui, crx, cry, bubble::RADIUS * scale * 0.82, game.next, 1.0);
    fit(ui, tr("Next"), rect(crx - 30.0, cry + 22.0 * scale, 60.0, 16.0), 11.0, 600, Color::WHITE.alpha(0.75), true);
    ui.p.unclip();
    ui.p.stroke(board, 22.0, 1.0, Color::WHITE.alpha(0.28));
    // Clicking the cabinet shoots; the cradle and buttons are
    // declared after it, so they win their own clicks.
    let spot = ui.spot(board, tr("Shoot"), 22.0, Act::Game(GameAct::BubbleShoot));
    spot.detail = tr("Aim with the mouse, click to shoot. S swaps.").into();
    spot.glow = None;
    let swap_r = rect(crx - 30.0 * scale, cry - 30.0 * scale, 60.0 * scale, 66.0 * scale);
    let s = ui.spot(swap_r, tr("Swap"), 16.0, Act::Game(GameAct::BubbleSwap));
    s.detail = tr("Swap the loaded and next bubble").into();
    // Side panel: score, shots, star targets, swap, hint.
    let side_w = bubble_side_w(a);
    let mut side = rect(a.right() - side_w, board.y, side_w, board.h);
    let (two, three) = game.spec().star_thresholds();
    let rows = [
        (tr("Level"), format!("{} / {}", game.level, bubble::LEVELS.len())),
        (tr("Score"), format!("{}", game.score)),
        (tr("Shots left"), format!("{}", game.shots_left)),
        (tr("Bubbles left"), format!("{}", game.bubbles_left())),
        (tr("Two stars"), format!("{}", two)),
        (tr("Three stars"), format!("{}", three)),
    ];
    let k = (board.h / 440.0).min(1.0);
    for (label, value) in rows {
        let row = rect(side.x, side.y, side.w, 38.0 * k);
        bevel(ui.p, row, 13.0, ui.c.raised, true);
        fit(ui, label, rect(row.x + 14.0, row.y, row.w - 90.0, row.h), 12.5, 400, ui.c.dim, false);
        fit(ui, &value, rect(row.right() - 86.0, row.y, 72.0, row.h), 13.5, 700, ui.c.text, true);
        side.cut_top(45.0 * k);
    }
    side.cut_top(4.0 * k);
    ui.button(rect(side.x, side.y, side.w, 42.0 * k), None, tr("Swap"), Kind::Normal, Act::Game(GameAct::BubbleSwap));
    side.cut_top(52.0 * k);
    ui.para(tr("Aim with the mouse, click to shoot. Left and Right aim, Space shoots, S swaps."), rect(side.x, side.y, side.w, 64.0 * k), 12.0, ui.c.dim);
    side.cut_top(70.0 * k);
    ui.button(rect(side.x, side.y, side.w, 40.0 * k), Some(g::RESTART), tr("Restart"), Kind::Normal, Act::Game(GameAct::Restart));
    // Win / fail card over the cabinet.
    if game.state != BubbleState::Playing {
        ui.p.fill(board, 22.0, Color::BLACK.alpha(0.45));
        let card = board.center(340.0f32.min(board.w - 32.0), 300.0f32.min(board.h - 32.0));
        bevel(ui.p, card, 22.0, ui.c.solid.alpha(0.97), is_lite);
        let won = game.state == BubbleState::Won;
        fit(ui, if won { tr("Level clear!") } else { tr("Level failed") }, rect(card.x + 16.0, card.y + 20.0, card.w - 32.0, 32.0), 23.0, 750, ui.c.text, true);
        if won {
            for k in 0..3u8 {
                let col = if k < game.stars() { rgb(0xfbbf24) } else { ui.c.track };
                draw_star(ui.p, card.cx() + (k as f32 - 1.0) * 52.0, card.y + 82.0, 21.0, col);
            }
        } else {
            let reason = match game.fail_reason {
                Some(FailReason::CrossedLine) => tr("Bubbles crossed the line."),
                _ => tr("Out of shots."),
            };
            fit(ui, reason, rect(card.x + 16.0, card.y + 62.0, card.w - 32.0, 24.0), 15.0, 600, ui.c.dim, true);
            let life_note = if ui.st.games.save.lives.unlimited {
                tr("Unlimited lives").to_string()
            } else if ui.st.games.save.lives.count > 0 {
                format!("{} · {} {}", tr("One life lost"), ui.st.games.save.lives.count, tr("left"))
            } else {
                let secs = ui.st.games.save.lives.next_in(ui.st.now).unwrap_or(0);
                format!("{} · {} {}:{:02}", tr("Out of lives"), tr("Next life in"), secs / 60, secs % 60)
            };
            fit(ui, &life_note, rect(card.x + 16.0, card.y + 90.0, card.w - 32.0, 22.0), 13.0, 600, rgb(0xf87171), true);
        }
        let score_line = format!("{} {}", tr("Score"), game.score);
        fit(ui, &score_line, rect(card.x + 16.0, card.y + 118.0, card.w - 32.0, 24.0), 16.0, 700, ui.c.text, true);
        let bw = card.w - 56.0;
        let mut byy = card.y + 152.0;
        if won && game.level < bubble::LEVELS.len() as u32 {
            ui.button(rect(card.cx() - bw / 2.0, byy, bw, 42.0), Some(g::NEXT), tr("Next level"), Kind::Primary, Act::Game(GameAct::BubbleLevel(game.level + 1)));
            byy += 50.0;
        }
        let can_play = ui.st.games.save.lives.unlimited || ui.st.games.save.lives.count > 0;
        if can_play {
            ui.button(rect(card.cx() - bw / 2.0, byy, bw, 40.0), Some(g::RESTART), tr("Replay"), Kind::Normal, Act::Game(GameAct::Restart));
        } else {
            ui.button(rect(card.cx() - bw / 2.0, byy, bw, 40.0), Some(g::APPS), tr("Levels"), Kind::Normal, Act::Game(GameAct::BubbleLevels));
        }
        byy += 48.0;
        ui.button(rect(card.cx() - bw / 2.0, byy, bw, 40.0), Some(g::BACK), tr("Hub"), Kind::Normal, Act::Game(GameAct::Hub));
    }
}
