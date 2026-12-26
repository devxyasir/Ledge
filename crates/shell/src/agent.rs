//! The assistant at work: sending, approvals, tools and the microphone.
//! The model proposes; `ledge_core::agent::decide` and the user dispose.
use crate::app::App;
use crate::jobs;
use crate::state::*;
use crate::views::topic;
use ledge_core::agent::{decide, wake_command, Decision, Reply, ToolCall, Voice, VoiceTest};
use ledge_core::edit::TextBox;
use ledge_core::i18n::tr;
use ledge_core::presence::Presence;
use ledge_core::screen::{done_text, screen_decide, Phase, ScreenRun};
use ledge_platform::{creds, mic, util, wins};

impl App {
    /// Re-read coding-agent detection and usage from local files, and
    /// stamp when. Read-only; nothing is executed to look.
    pub fn limits_refresh(&mut self) {
        crate::install::refresh_detect(&mut self.st);
        self.setup_refresh();
        self.dirty |= topic::VIEW;
    }
    pub fn agent_send(&mut self, text: String) {
        let text = text.trim().to_string();
        if text.is_empty() || self.st.agent_busy {
            return;
        }
        // Local commands work with no model and no key, in English and
        // Roman Urdu: open Chrome, Chrome kholo, desktop dikhao, volume 40.
        if let Some(call) = ledge_core::agent::local_command(&text) {
            self.st.chat.push((true, text));
            let done = self.agent_tool(call);
            self.st.chat.push((false, done));
            self.dirty |= topic::AGENT;
            return;
        }
        if !self.st.cfg.agent.enabled {
            self.st.chat.push((true, text));
            self.st.chat.push((
                false,
                tr("For chat, turn me on in Settings, under AI agent, and add your model and key, or choose a connected agent there. Local commands work now: open Chrome, Chrome kholo, desktop dikhao, volume 40, 10 minute timer.")
                    .into(),
            ));
            self.dirty |= topic::AGENT;
            return;
        }
        if self.st.cfg.agent.screen_agent {
            self.screen_start(text);
            return;
        }
        self.st.chat.push((true, text));
        self.st.agent_busy = true;
        self.st.agent_presence = Presence::Thinking;
        self.st.agent_status = if self.st.cfg.agent.provider.is_cli() { format!("{} {}…", tr("Asking"), self.st.cfg.agent.provider.label()) } else { tr("Thinking…").into() };
        self.dirty |= topic::AGENT;
        // Long chats travel as a memory summary (stated facts + recent
        // turns, secrets dropped) plus the last turns verbatim, so the
        // assistant remembers without resending everything.
        let history = if self.st.chat.len() > 8 {
            let summary = ledge_core::presence::summarize_memory(&self.st.chat, ledge_core::presence::DEFAULT_MEMORY_CHARS);
            let mut h = vec![(false, format!("Context from earlier in this conversation:\n{summary}"))];
            h.extend(self.st.chat.iter().rev().take(4).rev().cloned());
            h
        } else {
            self.st.chat.clone()
        };
        jobs::agent_chat(&self.link, self.st.cfg.agent.clone(), history);
    }

    pub fn agent_reply(&mut self, out: Result<Reply, String>) {
        self.st.agent_busy = false;
        self.st.agent_status.clear();
        self.st.agent_presence = if out.is_err() { Presence::Failed } else { Presence::Done };
        match out {
            Err(e) => self.st.chat.push((false, e)),
            Ok(reply) => {
                if !reply.text.is_empty() {
                    crate::jobs::speak(&self.st.cfg.agent, reply.text.clone());
                    self.st.chat.push((false, reply.text));
                    // Show it typing, word by word; the full text is
                    // already stored, so nothing is lost if the panel
                    // closes mid-reveal.
                    self.st.agent_reveal = Some((self.st.chat.len() - 1, std::time::Instant::now()));
                    self.after(crate::app::Tick::Typing, 50);
                }
                if let Some(call) = reply.call {
                    match decide(&self.st.cfg.agent, &call) {
                        Decision::Allow => {
                            let done = self.agent_tool(call);
                            self.st.chat.push((false, done));
                        }
                        Decision::Ask => {
                            self.st.agent_presence = Presence::WaitingApproval;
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
        if self.st.screen_run.as_ref().is_some_and(|r| r.active) {
            // A screen task was waiting on this card: yes runs the one
            // step and looks again; no is fed back as an observation so
            // the plan can go another way, inside the step limit. The
            // Stop button ends the whole task.
            if yes {
                self.screen_audit("approved", &call.describe());
                self.screen_act(call);
            } else {
                let said = format!("{}: {}", tr("You said no to"), call.describe());
                self.screen_narrate(Phase::Acting, said.clone(), Some(&call.describe()));
                self.screen_audit("denied-by-user", &call.describe());
                if let Some(run) = &mut self.st.screen_run {
                    run.observe(format!("The user denied this step: {}. Do not repeat it.", call.describe()));
                }
                self.screen_next();
            }
            self.dirty |= topic::AGENT;
            return;
        }
        if yes {
            let done = self.agent_tool(call);
            self.st.chat.push((false, done));
        } else {
            self.st.chat.push((false, tr("All right, I will not do that.").into()));
        }
        self.dirty |= topic::AGENT;
    }

    /// Start one screen task: narrate, look, plan, act, look again.
    /// Only from a message the user sent while the screen agent is on;
    /// simple local commands above never capture anything.
    fn screen_start(&mut self, text: String) {
        self.st.chat.push((true, text.clone()));
        self.st.screen_gen += 1;
        let limit = self.st.cfg.agent.screen_step_limit;
        self.st.screen_run = Some(ScreenRun::new(text.clone(), limit));
        self.st.agent_busy = true;
        self.screen_audit("start", &text);
        let seeing = if ledge_core::screen::sees_images(&self.st.cfg.agent) { tr("Looking at the screen.") } else { tr("Working from your words and the open windows.") };
        self.screen_narrate(Phase::Seeing, seeing.into(), None);
        self.open(What::Agent, None, None);
        self.screen_look();
        self.dirty |= topic::AGENT;
    }

    /// Ask the model for the next step, with a fresh look.
    fn screen_look(&mut self) {
        let Some(run) = self.st.screen_run.clone() else { return };
        if !run.active {
            return;
        }
        let windows: Vec<String> = self.st.wins.iter().map(|w| w.title.clone()).collect();
        jobs::agent_screen(&self.link, self.st.screen_gen, self.st.cfg.agent.clone(), run, windows);
    }

    /// One look answered: narrate the plan, then run, ask about, or
    /// refuse the one typed step it proposed, and look again.
    pub fn screen_reply(&mut self, generation: u64, out: Result<jobs::ScreenAnswer, String>) {
        if generation != self.st.screen_gen || !self.st.screen_run.as_ref().is_some_and(|r| r.active) {
            return; // Stopped or replaced: the late answer is dropped.
        }
        let answer = match out {
            Err(e) => {
                self.st.chat.push((false, e.clone()));
                self.screen_finish(Phase::Failed, e);
                return;
            }
            Ok(a) => a,
        };
        if answer.saw {
            self.screen_audit("screenshot", "sent to the chosen model for this step; not saved");
        }
        if let Some(note) = answer.note {
            let first = self.st.screen_run.as_ref().is_some_and(|r| r.taken == 0 && r.observations.is_empty());
            if first {
                self.screen_narrate(Phase::Seeing, tr(note).into(), None);
            }
        }
        let reply = answer.reply;
        let Some(call) = reply.call else {
            let final_words = done_text(&reply.text).unwrap_or(reply.text.trim()).to_string();
            let final_words = if final_words.is_empty() { tr("Done.").into() } else { final_words };
            self.st.chat.push((false, final_words.clone()));
            self.screen_finish(Phase::Done, final_words);
            return;
        };
        if !reply.text.trim().is_empty() {
            let plan = done_text(&reply.text).unwrap_or(reply.text.trim()).to_string();
            self.screen_narrate(Phase::Thinking, plan, None);
        }
        let within = self.st.screen_run.as_mut().is_some_and(|r| r.take_step());
        if !within {
            let limit = self.st.screen_run.as_ref().map_or(0, |r| r.limit);
            let said = format!("{} {} {}. {}", tr("I stopped at the step limit of"), limit, tr("steps"), tr("Ask me to carry on if you want more."));
            self.st.chat.push((false, said.clone()));
            self.screen_finish(Phase::Done, said);
            return;
        }
        match screen_decide(&self.st.cfg.agent, &call) {
            Decision::Allow => self.screen_act(call),
            Decision::Ask => {
                let said = format!("{}: {}", tr("Waiting for your yes"), call.describe());
                self.screen_narrate(Phase::Acting, said, Some(&call.describe()));
                self.screen_audit("ask", &call.describe());
                self.st.agent_pending = Some(call);
                self.open(What::Agent, None, None);
            }
            Decision::Deny => {
                let said = format!("{}: {}", tr("I am not allowed to do that"), call.describe());
                self.screen_narrate(Phase::Acting, said.clone(), Some(&call.describe()));
                self.screen_audit("denied", &call.describe());
                if let Some(run) = &mut self.st.screen_run {
                    run.observe(format!("Not allowed, and never will be in this task: {}. Choose another way or finish.", call.describe()));
                }
                self.screen_next();
            }
        }
        self.dirty |= topic::AGENT;
    }

    /// Run one allowed typed step, narrate what happened, look again.
    fn screen_act(&mut self, call: ToolCall) {
        let what = call.describe();
        self.screen_narrate(Phase::Acting, what.clone(), Some(&what));
        let result = self.agent_tool(call);
        self.screen_audit("tool", &what);
        // The result is shown in the panel, but only the step itself is
        // audited: a read file's words do not belong in the log.
        let shown: String = result.chars().take(240).collect();
        self.screen_narrate(Phase::Acting, shown, Some(&what));
        if let Some(run) = &mut self.st.screen_run {
            run.observe(format!("{what} -> {result}"));
        }
        self.screen_next();
    }

    fn screen_next(&mut self) {
        if !self.st.screen_run.as_ref().is_some_and(|r| r.active) {
            return;
        }
        self.screen_narrate(Phase::Seeing, tr("Looking again.").into(), None);
        self.screen_look();
        self.dirty |= topic::AGENT;
    }

    /// End the task with its final narration, in the panel, aloud when
    /// asked, and in the audit log. The plan stays on show.
    fn screen_finish(&mut self, phase: Phase, text: String) {
        if let Some(run) = &mut self.st.screen_run {
            run.finish(phase, text.clone());
        }
        self.st.agent_busy = false;
        self.st.agent_pending = None;
        self.st.agent_status = format!("{}: {}", tr(phase.label()), text);
        self.screen_audit(phase.event(), &text);
        self.screen_speak(&text);
        self.dirty |= topic::AGENT;
    }

    /// The kill switch, in the panel and from Settings. A look already
    /// in flight may still answer, but its generation no longer matches,
    /// so nothing it proposes ever runs.
    pub fn agent_stop(&mut self) {
        if !self.st.screen_run.as_ref().is_some_and(|r| r.active) {
            return;
        }
        self.st.screen_gen += 1;
        let said = tr("Stopped. Nothing more will run.").to_string();
        self.st.chat.push((false, said.clone()));
        self.screen_finish(Phase::Stopped, said);
    }

    /// One live narration line: panel, status, audit log, and aloud
    /// when the narrate setting is on. `audit` names what the log may
    /// keep when the line itself could carry private words.
    fn screen_narrate(&mut self, phase: Phase, text: String, audit: Option<&str>) {
        let added = self.st.screen_run.as_mut().is_some_and(|r| r.narrate(phase, text.clone()));
        if !added {
            return;
        }
        self.st.agent_status = format!("{}: {}", tr(phase.label()), text);
        self.screen_audit(phase.event(), audit.unwrap_or(&text));
        self.screen_speak(&text);
        self.dirty |= topic::AGENT;
    }

    fn screen_speak(&mut self, text: &str) {
        if self.st.cfg.agent.screen_narrate {
            jobs::narrate(&self.st.cfg.agent, text.to_string());
        }
    }

    /// Append one line to the screen agent's audit log, in Ledge's own
    /// data folder. Intent, decisions and steps; never the screenshot,
    /// a key, or file contents.
    fn screen_audit(&mut self, event: &str, detail: &str) {
        use std::io::Write;
        let dir = ledge_platform::util::data_dir().join("agent");
        let _ = std::fs::create_dir_all(&dir);
        let line = ledge_core::screen::audit_line(ledge_platform::util::now(), event, detail);
        if let Ok(mut f) = std::fs::OpenOptions::new().append(true).create(true).open(dir.join("screen-audit.log")) {
            let _ = writeln!(f, "{line}");
        }
    }

    /// Do the one thing that was allowed, and say plainly what happened.
    /// The caller shows the words: a chat bubble, or a screen task's
    /// narration and next observation.
    fn agent_tool(&mut self, call: ToolCall) -> String {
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
        self.dirty |= topic::AGENT;
        done
    }

    /// Preview the chosen voice in Settings: the sample in the selected
    /// language, through the chosen engine. The click is the consent, so
    /// it speaks even when spoken replies are off.
    pub fn voice_preview(&mut self, voice: Option<String>) {
        if self.st.voice_preview_busy {
            return;
        }
        self.st.voice_preview_busy = true;
        self.st.voice_preview = tr("Speaking the sample…").into();
        self.dirty |= topic::VIEW;
        jobs::preview_voice(&self.link, self.st.cfg.agent.clone(), voice);
    }

    pub fn voice_preview_done(&mut self, out: Result<String, String>) {
        self.st.voice_preview_busy = false;
        self.st.voice_preview = out.unwrap_or_else(|e| e);
        self.dirty |= topic::VIEW;
    }

    /// The speech-to-text test in Settings: record five seconds, then show
    /// what the chosen engine heard. The transcript is never sent as a
    /// command and no wake word is needed. When the microphone is not
    /// already open, the click opens it for the test alone and it closes
    /// again after, whatever the assistant settings say.
    pub fn voice_test_start(&mut self) {
        if !self.st.voice_test.start() {
            return;
        }
        if self.mic.is_none() {
            let cfg = &self.st.cfg.agent;
            self.mic = Some(mic::start(self.link.post(jobs::Msg::Voice), Voice::PushToTalk, cfg.sensitivity, cfg.silence_ms));
            self.voice_test_mic = true;
        }
        if let Some(m) = &self.mic {
            m.send(mic::Cmd::RecordFor(VoiceTest::RECORD_MS));
        }
        self.dirty |= topic::VIEW | topic::AGENT;
    }

    pub fn voice_test_cancel(&mut self) {
        self.st.voice_test.cancel();
        if let Some(m) = &self.mic {
            m.send(mic::Cmd::CancelRecording);
        }
        self.voice_test_close_mic();
        self.dirty |= topic::VIEW | topic::AGENT;
    }

    pub fn voice_test_done(&mut self, out: Result<String, String>) {
        // Silence and errors both land here as a clear failed test.
        let out = out.map_err(|e| if e == tr("I did not catch that") { tr("I did not catch that. Speak closer to the microphone and try again.").to_string() } else { e });
        self.st.voice_test.finish(out);
        self.voice_test_close_mic();
        self.dirty |= topic::VIEW;
    }

    /// Close a microphone opened only for the test, then let the settings
    /// decide again. A borrowed microphone stays as it was.
    fn voice_test_close_mic(&mut self) {
        if self.voice_test_mic {
            if let Some(m) = &self.mic {
                m.send(mic::Cmd::Stop);
            }
            self.mic = None;
            self.voice_test_mic = false;
        }
        self.sync_mic();
    }

    /// The mic button in the panel.
    pub fn agent_mic(&mut self) {
        if self.st.voice_test.busy() {
            return;
        }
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
            self.st.agent_presence = Presence::Listening;
            self.dirty |= topic::AGENT;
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
        // A test recording owns the microphone until the sample is in; a
        // settings change mid-test must not tune or close it. The test
        // calls back here when it ends, so the settings still win after.
        if self.st.voice_test == VoiceTest::Recording {
            return;
        }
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
            mic::Event::Speaking => {
                if !self.st.voice_test.busy() {
                    self.st.agent_status = tr("Listening to you…").into();
                }
            }
            mic::Event::Utterance(wav) => {
                if self.st.voice_test.recorded() {
                    // The test sample: transcribe it for Settings only.
                    jobs::transcribe_test(&self.link, self.st.cfg.agent.clone(), wav);
                    self.voice_test_close_mic();
                } else {
                    self.st.agent_status = tr("Turning speech into text…").into();
                    jobs::transcribe(&self.link, self.st.cfg.agent.clone(), wav);
                }
            }
            mic::Event::Stopped => {
                self.mic = None;
                self.voice_test_mic = false;
                if self.st.voice_test == VoiceTest::Recording {
                    self.st.voice_test.fail(tr("The microphone stopped before the sample was recorded. Try the test again.").into());
                }
                if !self.st.agent_busy {
                    self.st.agent_status.clear();
                }
            }
            mic::Event::Failed(why) => {
                self.mic = None;
                self.voice_test_mic = false;
                self.st.agent_status.clear();
                if self.st.voice_test.busy() {
                    // The test shows its own error; no chat, no panel jump.
                    self.st.voice_test.fail(why);
                } else {
                    self.st.chat.push((false, why));
                    self.open(What::Agent, None, None);
                }
            }
        }
        self.dirty |= topic::AGENT | topic::VIEW;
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
