//! The assistant panel: one friendly card for chat, voice and approvals.
//! Classy glass, clear words, nothing hidden: the model, the mic state and the
//! permission mode are always on show.
use super::bar::doing;
use crate::state::*;
use crate::ui::*;
use ledge_core::agent::{Mode, Voice};
use ledge_core::agents::Phase;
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
    let model = if !cfg.enabled {
        tr("Off — switch it on in settings").to_string()
    } else if cfg.provider.is_cli() && cfg.model.trim().is_empty() {
        format!("{} \u{b7} {}", cfg.provider.name(), tr("its own model"))
    } else {
        format!("{} \u{b7} {}", cfg.provider.name(), cfg.model_name())
    };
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
    let screen = if cfg.screen_agent { format!("  \u{b7}  {}", tr("Screen agent on")) } else { String::new() };
    ui.text(&format!("{}  \u{b7}  {mic}  \u{b7}  {mode}{screen}", tr(st.agent_presence.label_key())), rect(status.x + 30.0, status.y, status.w - 40.0, status.h), 12.5, 600, c.text);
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
                Some(v) if v.iter().any(|a| a.phase.waits()) => {
                    format!("{} {}", v.iter().filter(|a| a.phase.waits()).count(), tr("needs you"))
                }
                Some(v) if v.iter().any(|a| a.phase == Phase::Working) => {
                    format!("{} {}", v.iter().filter(|a| a.phase == Phase::Working).count(), tr("working"))
                }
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
    // Coding agents, grouped by project: state, how long, and a click back
    // to the window they recorded. No recorded window is said plainly and
    // the row does nothing, rather than guessing a window.
    {
        let now = ledge_platform::util::now();
        let groups = st.agents.as_deref().map(|v| ledge_core::agents::grouped(v, now)).unwrap_or_default();
        let total: usize = groups.iter().map(|(_, rows)| rows.len()).sum();
        if total > 0 {
            a.cut_top(10.0);
            let head = a.cut_top(20.0);
            ui.text(tr("Coding agents"), head, 12.5, 600, c.dim);
            let mut shown = 0;
            for (project, rows) in &groups {
                if shown >= 4 {
                    break;
                }
                let g = a.cut_top(18.0);
                ui.text(project, rect(g.x + 2.0, g.y, g.w - 4.0, g.h), 11.5, 600, c.faint);
                for agent in rows {
                    if shown >= 4 {
                        break;
                    }
                    shown += 1;
                    let row = a.cut_top(40.0).inset(0.0, 2.0);
                    ui.p.fill(row, 12.0, c.card);
                    let phase = agent.phase_now(now);
                    let dot = match phase {
                        Phase::Approval | Phase::Question | Phase::Failed => c.warn,
                        Phase::Working => c.accent,
                        Phase::Done => c.good,
                        Phase::Idle => c.faint,
                    };
                    ui.p.circle(row.x + 16.0, row.cy(), 4.5, dot);
                    let known = agent.window != 0 && st.wins.iter().any(|w| w.hwnd == agent.window as isize);
                    let go = if agent.source == "t3" {
                        tr("Click to open the thread")
                    } else if known {
                        tr("Click to open its window")
                    } else {
                        tr("No window recorded")
                    };
                    let elapsed = if agent.since > 0 { format!(" · {}", ledge_core::date::span(now - agent.since)) } else { String::new() };
                    let title = format!("{} · {}", agent.source_name(), agent.title);
                    let sub = format!("{}{elapsed} · {go}", doing(phase));
                    ui.text(&title, rect(row.x + 30.0, row.y + 3.0, row.w - 42.0, 18.0), 12.5, 600, c.text);
                    ui.text(&sub, rect(row.x + 30.0, row.y + 20.0, row.w - 42.0, 16.0), 11.5, 400, c.dim);
                    let act = if agent.source == "t3" || known { Act::Agent(agent.id.clone()) } else { Act::None };
                    ui.spot(row, &format!("{title}: {sub}"), 12.0, act);
                }
            }
            if total > shown {
                let more = a.cut_top(18.0);
                ui.text(&format!("+{} {}", total - shown, tr("more in Settings")), rect(more.x + 2.0, more.y, more.w - 4.0, more.h), 11.5, 400, c.faint);
            }
        }
    }
    // The screen agent's plan, live: seeing, thinking, acting, done.
    // The last lines stay on show after it finishes; Stop is the kill
    // switch while it works.
    if let Some(run) = &st.screen_run {
        a.cut_top(10.0);
        let shown: Vec<_> = run.steps.iter().rev().take(5).collect();
        let card_h = 34.0 + shown.len() as f32 * 19.0;
        let mut card = a.cut_top(card_h);
        ui.p.fill(card, 14.0, c.card);
        if run.active {
            ui.p.stroke(card, 14.0, 1.0, c.accent.alpha(0.55));
        }
        card = card.inset(12.0, 6.0);
        let mut head = card.cut_top(24.0);
        if run.active {
            let stop = head.cut_right(86.0).center(82.0, 24.0);
            ui.button(stop, Some(g::STOP), tr("Stop"), Kind::Normal, Act::AgentStop);
            head.cut_right(6.0);
        }
        ui.p.icon(g::SCREEN, head.cut_left(22.0), 14.0, c.accent);
        ui.text(&format!("{}  \u{b7}  {} {}/{}", tr("Screen agent"), tr("step"), run.taken, run.limit), rect(head.x, head.y, head.w, head.h), 12.5, 600, c.text);
        for step in shown.iter().rev() {
            let row = card.cut_top(19.0);
            let dot = match step.phase {
                ledge_core::screen::Phase::Seeing => c.accent,
                ledge_core::screen::Phase::Thinking => c.dim,
                ledge_core::screen::Phase::Acting => c.warn,
                ledge_core::screen::Phase::Done => c.good,
                ledge_core::screen::Phase::Stopped | ledge_core::screen::Phase::Failed => c.bad,
            };
            ui.p.circle(row.x + 5.0, row.cy(), 3.5, dot);
            ui.text(&format!("{}: {}", tr(step.phase.label()), step.text), rect(row.x + 16.0, row.y, row.w - 16.0, row.h), 12.0, 400, c.text);
        }
    }
    if st.agent_pending.is_some() {
        a.cut_top(6.0);
        let wait = a.cut_top(22.0);
        ui.text(tr("Waiting for your yes below"), wait, 12.0, 600, c.accent);
    }
    a.cut_top(8.0);
    // Conversation.
    let suggestions = if cfg.proactive && !st.agent_busy {
        st.wins.iter().find(|w| w.hwnd == st.active).map(|w| ledge_core::presence::proactive_suggestions(&w.exe, &w.title, true)).unwrap_or_default()
    } else {
        vec![]
    };
    let foot_h = (if st.agent_pending.is_some() { 118.0 } else { 62.0 }) + if suggestions.is_empty() { 0.0 } else { 42.0 };
    let mut foot = a.cut_bottom(foot_h);
    if st.chat.is_empty() && st.agent_status.is_empty() && st.screen_run.is_none() {
        ui.empty(a, g::BOLT, tr("Ask me anything"), tr("Try: open Chrome, Chrome kholo, desktop dikhao, volume 40"));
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
    if !suggestions.is_empty() {
        let mut chips = foot.cut_top(42.0);
        for sug in &suggestions {
            let w = (ui.p.measure(tr(sug.label), 12.5, 600) + 28.0).min(chips.w);
            if w < 60.0 {
                break;
            }
            let chip = chips.cut_left(w).center(w, 34.0);
            ui.p.fill(chip, 17.0, c.card);
            ui.p.stroke(chip, 17.0, 1.0, c.accent.alpha(0.5));
            ui.center(tr(sug.label), chip, 12.5, 600, c.text);
            ui.spot(chip, tr(sug.label), 17.0, Act::AgentQuick(sug.prompt.clone()));
            chips.cut_left(8.0);
        }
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
    for (i, (user, full)) in st.chat.iter().enumerate() {
        let text: &str = match st.agent_reveal {
            Some((at, started)) if at == i => ledge_core::presence::revealed_text(full, started.elapsed().as_millis() as u64, ledge_core::presence::DEFAULT_CHARS_PER_SEC),
            _ => full,
        };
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
