//! The assistant at work: sending, approvals, tools and the microphone.
//! The model proposes; `ledge_core::agent::decide` and the user dispose.
use crate::app::App;
use crate::jobs;
use crate::state::*;
use crate::views::topic;
use ledge_core::agent::{decide, wake_command, Decision, Reply, ToolCall, Voice};
use ledge_core::edit::TextBox;
use ledge_core::i18n::tr;
use ledge_platform::{creds, mic, util, wins};

impl App {
    pub fn agent_send(&mut self, text: String) {
        let text = text.trim().to_string();
        if text.is_empty() || self.st.agent_busy {
            return;
        }
        // Local commands work with no model and no key, in English and
        // Roman Urdu: open Chrome, Chrome kholo, desktop dikhao, volume 40.
        if let Some(call) = ledge_core::agent::local_command(&text) {
            self.st.chat.push((true, text));
            self.agent_tool(call);
            return;
        }
        if !self.st.cfg.agent.enabled {
            self.st.chat.push((true, text));
            self.st.chat.push((
                false,
                tr("For chat, turn me on in Settings, under AI agent, and add your model and key. Local commands work now: open Chrome, Chrome kholo, desktop dikhao, volume 40, 10 minute timer.")
                    .into(),
            ));
            self.dirty |= topic::AGENT;
            return;
        }
        self.st.chat.push((true, text));
        self.st.agent_busy = true;
        self.st.agent_status = tr("Thinking…").into();
        self.dirty |= topic::AGENT;
        jobs::agent_chat(&self.link, self.st.cfg.agent.clone(), self.st.chat.clone());
    }

    pub fn agent_reply(&mut self, out: Result<Reply, String>) {
        self.st.agent_busy = false;
        self.st.agent_status.clear();
        match out {
            Err(e) => self.st.chat.push((false, e)),
            Ok(reply) => {
                if !reply.text.is_empty() {
                    crate::jobs::speak(&self.st.cfg.agent, reply.text.clone());
                    self.st.chat.push((false, reply.text));
                }
                if let Some(call) = reply.call {
                    match decide(&self.st.cfg.agent, &call) {
                        Decision::Allow => self.agent_tool(call),
                        Decision::Ask => {
                            self.st.agent_pending = Some(call);
                            self.open(What::Agent, None, None);
                        }
                        Decision::Deny => {
                            self.st.chat.push((false, format!("{}: {}", tr("I am not allowed to do that"), call.describe())));
                        }
                    }
                }
            }
        }
        self.dirty |= topic::AGENT;
    }

    pub fn agent_approve(&mut self, yes: bool) {
        let Some(call) = self.st.agent_pending.take() else { return };
        if yes {
            self.agent_tool(call);
        } else {
            self.st.chat.push((false, tr("All right, I will not do that.").into()));
        }
        self.dirty |= topic::AGENT;
    }

    /// Do the one thing that was allowed, and say plainly what happened.
    fn agent_tool(&mut self, call: ToolCall) {
        let done = match call.name.as_str() {
            "open_app" => {
                let want = call.arg.to_lowercase();
                match self.st.apps.iter().find(|a| a.name.to_lowercase() == want).or_else(|| self.st.apps.iter().find(|a| a.name.to_lowercase().contains(&want))) {
                    Some(app) => {
                        let (id, name) = (app.id.clone(), app.name.clone());
                        self.expect();
                        util::thread("launch", move || {
                            ledge_platform::apps::launch(&id, false);
                        });
                        format!("{} {name}.", tr("Opening"))
                    }
                    None => format!("{} \u{201c}{}\u{201d}.", tr("I cannot find an app called"), call.arg),
                }
            }
            "focus_window" => {
                let want = call.arg.to_lowercase();
                match self.st.wins.iter().find(|w| w.title.to_lowercase().contains(&want)) {
                    Some(w) => {
                        wins::activate(w.hwnd);
                        format!("{} \u{201c}{}\u{201d}.", tr("Here is"), w.title)
                    }
                    None => format!("{} \u{201c}{}\u{201d}.", tr("No open window matches"), call.arg),
                }
            }
            "open_link" => {
                util::open(&call.arg);
                format!("{} {}", tr("Opening"), call.arg)
            }
            "show_desktop" => {
                self.act(Act::ShowDesktop, crate::acts::At { monitor: self.st.monitor, slot: crate::overlay::Slot::Pop, from: ledge_core::rect(0.0, 0.0, 0.0, 0.0), x: 0.0, y: 0.0 });
                tr("Desktop shown. Ask again to bring everything back.").into()
            }
            "timer" => {
                let minutes: i64 = call.arg.parse().unwrap_or(0);
                self.st.timer = Some(Timer { total: minutes * 60, ends: std::time::Instant::now() + std::time::Duration::from_secs((minutes * 60) as u64), paused: None, focus: false });
                self.dirty |= topic::TIMER;
                format!("{} {} {}.", tr("Timer set for"), minutes, tr("minutes"))
            }
            "list_windows" => {
                let names: Vec<String> = self.st.wins.iter().map(|w| w.title.clone()).collect();
                if names.is_empty() {
                    tr("No windows are open.").into()
                } else {
                    names.join("\n")
                }
            }
            "system_info" => format!("{:.0}% {} · {:.1}/{:.1} GB", self.st.stats.cpu * 100.0, tr("processor"), self.st.stats.mem_used as f64 / 1e9, self.st.stats.mem_total as f64 / 1e9),
            "search_file_names" => {
                let home = std::env::var("USERPROFILE").unwrap_or_default();
                let want = call.arg.to_lowercase();
                let mut found = vec![];
                for dir in ["Documents", "Desktop", "Downloads"] {
                    walk_names(std::path::Path::new(&format!("{home}\\{dir}")), &want, 0, &mut found);
                }
                if found.is_empty() {
                    tr("Nothing with that name.").into()
                } else {
                    found.join("\n")
                }
            }
            "open_folder" => {
                util::open(&call.arg);
                format!("{} {}", tr("Opening"), call.arg)
            }
            "set_volume" => {
                let level: f32 = call.arg.parse::<f32>().unwrap_or(0.0) / 100.0;
                let _ = self.to.audio.send(ledge_platform::audio::Cmd::Volume(level));
                format!("{} {}%", tr("Volume"), call.arg)
            }
            "set_brightness" => {
                let level: f32 = call.arg.parse::<f32>().unwrap_or(0.0) / 100.0;
                for screen in &self.st.screens {
                    let _ = self.to.light.send(ledge_platform::power::Cmd::Set(screen.monitor, level));
                }
                format!("{} {}%", tr("Brightness"), call.arg)
            }
            "todo" => {
                let file = ledge_platform::util::data_dir().join("agent").join("todos.txt");
                let _ = std::fs::create_dir_all(file.parent().unwrap());
                use std::io::Write;
                let _ = std::fs::OpenOptions::new().append(true).create(true).open(&file).and_then(|mut f| writeln!(f, "{}", call.arg));
                format!("{}: {}", tr("Added to your list"), call.arg)
            }
            "read_file" => match std::fs::read_to_string(&call.arg) {
                Ok(text) => text.chars().take(4000).collect(),
                Err(e) => format!("{}: {e}", tr("That did not work")),
            },
            "write_file" => {
                let text = call.argv.join(" ");
                match std::fs::write(&call.arg, &text) {
                    Ok(()) => format!("{} {}", tr("Wrote"), call.arg),
                    Err(e) => format!("{}: {e}", tr("That did not work")),
                }
            }
            "move_file" => {
                let to = call.argv.first().cloned().unwrap_or_default();
                match std::fs::rename(&call.arg, &to) {
                    Ok(()) => format!("{} {to}", tr("Moved to")),
                    Err(e) => format!("{}: {e}", tr("That did not work")),
                }
            }
            "run_command" => {
                let (prog, args) = (call.arg.clone(), call.argv.clone());
                util::thread("agent-cmd", move || {
                    let _ = std::process::Command::new(&prog).args(&args).output();
                });
                format!("{} {} {}", tr("Running"), call.arg, call.argv.join(" "))
            }
            _ => tr("I am not allowed to do that").into(),
        };
        self.st.chat.push((false, done));
        self.dirty |= topic::AGENT;
    }

    /// The mic button in the panel.
    pub fn agent_mic(&mut self) {
        let cfg = self.st.cfg.agent.clone();
        if cfg.voice == Voice::Off {
            self.st.chat.push((false, tr("Voice is off. Choose how I should listen in Settings, under AI agent.").into()));
            self.dirty |= topic::AGENT;
            return;
        }
        if !cfg.mic_on {
            self.set(|c| c.agent.mic_on = true);
            return;
        }
        if cfg.voice == Voice::PushToTalk {
            self.sync_mic();
            if let Some(m) = &self.mic {
                m.send(mic::Cmd::Record);
            }
        } else {
            // Listening modes: the button is the off switch, always within reach.
            self.set(|c| c.agent.mic_on = false);
        }
    }

    /// Start or stop the microphone so it matches the settings exactly. Called after
    /// every settings change; off means the device is closed, not just ignored.
    pub fn sync_mic(&mut self) {
        let cfg = &self.st.cfg.agent;
        let want = cfg.enabled && cfg.mic_on && cfg.voice != Voice::Off;
        match (&self.mic, want) {
            (None, true) => {
                self.mic = Some(mic::start(self.link.post(jobs::Msg::Voice), cfg.voice, cfg.sensitivity, cfg.silence_ms));
            }
            (Some(m), true) => m.send(mic::Cmd::Tune { voice: cfg.voice, sensitivity: cfg.sensitivity, silence_ms: cfg.silence_ms }),
            (Some(m), false) => {
                m.send(mic::Cmd::Stop);
                self.mic = None;
                self.st.agent_status.clear();
                self.dirty |= topic::AGENT;
            }
            (None, false) => {}
        }
    }

    pub fn voice_event(&mut self, e: mic::Event) {
        match e {
            mic::Event::Listening => {
                self.st.agent_status = match self.st.cfg.agent.voice {
                    Voice::WakeWord => format!("{} \u{201c}{}\u{201d}\u{2026}", tr("Listening for"), self.st.cfg.agent.wake_word),
                    Voice::Always => tr("Listening…").into(),
                    _ => String::new(),
                };
            }
            mic::Event::Speaking => self.st.agent_status = tr("Listening to you…").into(),
            mic::Event::Utterance(wav) => {
                self.st.agent_status = tr("Turning speech into text…").into();
                jobs::transcribe(&self.link, self.st.cfg.agent.clone(), wav);
            }
            mic::Event::Stopped => {
                self.mic = None;
                if !self.st.agent_busy {
                    self.st.agent_status.clear();
                }
            }
            mic::Event::Failed(why) => {
                self.mic = None;
                self.st.agent_status.clear();
                self.st.chat.push((false, why));
                self.open(What::Agent, None, None);
            }
        }
        self.dirty |= topic::AGENT;
    }

    pub fn transcript(&mut self, out: Result<String, String>) {
        self.st.agent_status.clear();
        match out {
            Err(e) => {
                self.st.chat.push((false, e));
                self.dirty |= topic::AGENT;
            }
            Ok(text) => {
                let cfg = self.st.cfg.agent.clone();
                let command = match cfg.voice {
                    Voice::WakeWord => wake_command(&cfg.wake_word, &text).map(|c| c.to_string()),
                    _ => Some(text),
                };
                match command {
                    Some(c) if !c.is_empty() => {
                        self.open(What::Agent, None, None);
                        self.agent_send(c);
                    }
                    _ => {
                        // Not called by name: it was not for us, and nothing is kept.
                        self.st.agent_status = format!("{} \u{201c}{}\u{201d}\u{2026}", tr("Listening for"), cfg.wake_word);
                        self.dirty |= topic::AGENT;
                    }
                }
            }
        }
    }

    /// Save what was typed in the agent settings fields. The key goes to the Windows
    /// credential store and the field is emptied at once.
    pub fn agent_commit(&mut self, f: Field) {
        let t = self.st.draft(f).trim().to_string();
        match f {
            Field::AgentUrl => self.set(|c| c.agent.base_url = t),
            Field::AgentModel => self.set(|c| c.agent.model = t),
            Field::AgentWake => self.set(|c| c.agent.wake_word = t),
            // A command edited by hand names its own engine, so the
            // picker above the field shows what will actually run.
            Field::AgentStt => self.set(|c| c.agent.edit_stt_cmd(t)),
            Field::AgentTts => self.set(|c| c.agent.edit_tts_cmd(t)),
            Field::AgentFolders => self.set(|c| c.agent.folders = t),
            Field::AgentKey if !t.is_empty() => {
                match creds::save_key(&t) {
                    Ok(()) => {
                        self.st.agent_key_saved = true;
                        self.say(tr("API key saved"), tr("It is in the Windows credential store, not in the settings file."));
                    }
                    Err(e) => self.say(tr("The key could not be saved"), &e.message()),
                }
                self.st.drafts.insert(Field::AgentKey, TextBox::default());
            }
            _ => {}
        }
        self.dirty |= topic::VIEW;
    }
}

/// File names under a folder, three levels deep, at most twenty.
fn walk_names(dir: &std::path::Path, want: &str, depth: u32, found: &mut Vec<String>) {
    if depth > 3 || found.len() >= 20 {
        return;
    }
    if let Ok(entries) = std::fs::read_dir(dir) {
        for e in entries.flatten() {
            let path = e.path();
            if path.file_name().map(|n| n.to_string_lossy().to_lowercase().contains(want)).unwrap_or(false) {
                found.push(path.to_string_lossy().into_owned());
            }
            if path.is_dir() {
                walk_names(&path, want, depth + 1, found);
            }
        }
    }
}
