//! The assistant panel: one friendly card for chat, voice and approvals.
//! Classy glass, clear words, nothing hidden: the model, the mic state and the
//! permission mode are always on show.
use crate::state::*;
use crate::ui::*;
use ledge_core::agent::{Mode, Voice};
use ledge_core::i18n::tr;
use ledge_core::rect;

pub fn size(ctx: Ctx) -> (f32, f32) {
    (520.0f32.min(ctx.w - 24.0), 600.0f32.min(ctx.h - 90.0))
}

pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let cfg = &st.cfg.agent;
    let mut a = ui.p.area().inset(18.0, 16.0);
    // Head: who this is, which model, and the way to its settings.
    let mut head = a.cut_top(44.0);
    ui.icon_button(head.cut_right(34.0).center(32.0, 32.0), g::SETTINGS, tr("Agent settings"), Act::Open(What::Settings(Page::Ai)));
    if !st.chat.is_empty() {
        ui.icon_button(head.cut_right(34.0).center(32.0, 32.0), g::DELETE, tr("Clear chat"), Act::AgentClear);
    }
    let orb = head.cut_left(40.0).center(36.0, 36.0);
    ui.p.fill(orb, 18.0, c.accent);
    ui.p.icon(g::BOLT, orb, 17.0, c.on_accent);
    head.cut_left(12.0);
    ui.text(tr("Assistant"), rect(head.x, head.y + 1.0, head.w, 22.0), 16.0, 600, c.text);
    let model = if cfg.enabled { format!("{} \u{b7} {}", cfg.provider.name(), cfg.model_name()) } else { tr("Off — switch it on in settings").to_string() };
    ui.text(&model, rect(head.x, head.y + 23.0, head.w, 18.0), 12.0, 400, c.dim);
    a.cut_top(10.0);
    // Status line: mic, voice mode and permission mode, always visible.
    let mut status = a.cut_top(34.0);
    ui.p.fill(status, 17.0, c.card);
    let mic = if !cfg.mic_on || cfg.voice == Voice::Off {
        tr("Mic off")
    } else {
        match cfg.voice {
            Voice::PushToTalk => tr("Mic: tap to talk"),
            Voice::WakeWord => tr("Listening for the wake word"),
            Voice::Always => tr("Listening"),
            Voice::Off => tr("Mic off"),
        }
    };
    let mode = if cfg.mode == Mode::Ask { tr("Asks first") } else { tr("Full mode") };
    let dot = if cfg.mic_on && cfg.voice != Voice::Off { c.good } else { c.faint };
    ui.p.circle(status.x + 18.0, status.cy(), 4.5, dot);
    ui.text(&format!("{mic}  \u{b7}  {mode}"), rect(status.x + 30.0, status.y, status.w - 40.0, status.h), 12.5, 600, c.text);
    if cfg.mode == Mode::Full {
        ui.p.circle(status.right() - 18.0, status.cy(), 4.5, c.bad);
    }
    status = a.cut_top(8.0);
    let _ = status;
    // Overview: the computer, the coding agents, and today, at a glance.
    let over = a.cut_top(58.0);
    let cards = [
        (tr("Computer"), format!("{:.0}% {} · {:.1}/{:.1} GB", st.stats.cpu * 100.0, tr("processor"), st.stats.mem_used as f64 / 1e9, st.stats.mem_total as f64 / 1e9)),
        (
            tr("Agents"),
            match &st.agents {
                Some(v) if !v.is_empty() => format!("{} {}", v.len(), tr("working")),
                _ => tr("None working").into(),
            },
        ),
        (tr("Today"), format!("{} {} · {} {}", st.todos.iter().filter(|t| !t.done).count(), tr("to do"), st.events.len(), tr("events"))),
    ];
    let w = (over.w - 16.0) / 3.0;
    for (i, (title, body)) in cards.iter().enumerate() {
        let card = rect(over.x + i as f32 * (w + 8.0), over.y, w, over.h);
        ui.p.fill(card, 14.0, c.card);
        ui.text(title, rect(card.x + 12.0, card.y + 7.0, card.w - 24.0, 16.0), 11.0, 600, c.dim);
        ui.text(body, rect(card.x + 12.0, card.y + 26.0, card.w - 24.0, 20.0), 12.5, 600, c.text);
    }
    if st.agent_pending.is_some() {
        a.cut_top(6.0);
        let wait = a.cut_top(22.0);
        ui.text(tr("Waiting for your yes below"), wait, 12.0, 600, c.accent);
    }
    a.cut_top(8.0);
    // Conversation.
    let foot_h = if st.agent_pending.is_some() { 118.0 } else { 62.0 };
    let mut foot = a.cut_bottom(foot_h);
    if st.chat.is_empty() && st.agent_status.is_empty() {
        ui.empty(a, g::BOLT, tr("Ask me anything"), tr("Try: open Chrome, start a 10 minute timer, show the desktop"));
    } else {
        ui.out.body = Some((a, chat_height(ui, a.w)));
    }
    if let Some(call) = &st.agent_pending {
        let mut card = foot.cut_top(52.0);
        ui.p.fill(card, 14.0, c.warn.alpha(0.16));
        ui.p.stroke(card, 14.0, 1.0, c.warn);
        ui.p.icon(g::SHIELD, card.cut_left(38.0), 16.0, c.warn);
        ui.text(&call.describe(), card.inset(0.0, 0.0), 13.5, 600, c.text);
        let row = foot.cut_top(44.0).columns(2, 8.0);
        ui.button(row[0], None, tr("Allow once"), Kind::Primary, Act::AgentApprove(true));
        ui.button(row[1], None, tr("Deny"), Kind::Normal, Act::AgentApprove(false));
        foot.cut_top(6.0);
    }
    // Composer: mic, words, send.
    let mut row = foot.cut_top(48.0);
    let mic_on = cfg.mic_on && cfg.voice != Voice::Off;
    let mic_btn = row.cut_left(48.0).center(44.0, 44.0);
    ui.p.fill(mic_btn, 22.0, if mic_on { c.accent } else { c.track });
    ui.icon_button(mic_btn, g::MIC, tr("Microphone"), Act::AgentMic);
    row.cut_left(8.0);
    let send = row.cut_right(48.0).center(44.0, 44.0);
    ui.p.fill(send, 22.0, c.accent);
    ui.icon_button(send, g::RIGHT, tr("Send"), Act::AgentSend);
    row.cut_right(8.0);
    ui.field(row, Field::Agent, tr("Type or speak…"), None, 14.0);
}

fn chat_height(ui: &Ui, w: f32) -> f32 {
    let mut h = 8.0;
    for (_, text) in &ui.st.chat {
        h += bubble_h(ui, text, w) + 8.0;
    }
    if !ui.st.agent_status.is_empty() {
        h += 30.0;
    }
    h
}
fn bubble_h(ui: &Ui, text: &str, w: f32) -> f32 {
    ui.p.shared().measure(text, 13.5, 400, Some(w * 0.78 - 28.0)).1 + 22.0
}

pub fn body(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area();
    a.cut_top(4.0);
    for (user, text) in &st.chat {
        let h = bubble_h(ui, text, a.w);
        let w = (a.w * 0.82).min(ui.p.measure(text, 13.5, 400) + 30.0).max(90.0);
        let mut row = a.cut_top(h + 8.0);
        let bubble = if *user { row.cut_right(w) } else { row.cut_left(w) };
        let bubble = rect(bubble.x, bubble.y, bubble.w, h);
        ui.p.fill(bubble, 16.0, if *user { c.accent } else { c.card });
        ui.para(text, bubble.inset(14.0, 9.0), 13.5, if *user { c.on_accent } else { c.text });
    }
    if !st.agent_status.is_empty() {
        let r = a.cut_top(28.0);
        ui.p.circle(r.x + 8.0, r.cy(), 4.0, c.accent);
        ui.text(&st.agent_status, rect(r.x + 20.0, r.y, r.w - 24.0, r.h), 12.5, 400, c.dim);
    }
}
