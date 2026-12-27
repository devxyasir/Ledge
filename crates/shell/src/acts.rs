//! Doing what was asked for.
use crate::app::{App, Tick};
use crate::jobs;
use crate::overlay::{grows_from, Slot};
use crate::state::*;
use crate::surface::{Poke, STEP};
use crate::views::topic;
use ledge_core::edit::TextBox;
use ledge_core::i18n::tr;
use ledge_core::removal::Remove;
use ledge_core::stash::StashKind;
use ledge_core::store::{OwnEvent, Todo};
use ledge_core::{quickadd, Rect};
use ledge_platform::{apps, audio, clipboard, media, net, notify, power, taskbar, tray, util, wallpaper, wins};
use std::time::{Duration, Instant};

/// Where an action was started.
#[derive(Clone, Copy)]
pub struct At {
    pub monitor: isize,
    pub slot: Slot,
    pub from: Rect,
    pub x: f32,
    pub y: f32,
}

impl App {
    pub fn act(&mut self, a: Act, at: At) {
        // A menu is gone once something was chosen from it.
        if at.slot == Slot::Menu {
            self.close_menu();
        }
        match a {
            Act::None | Act::Slide(_) => {}
            // From the keyboard or a screen reader; a press with the
            // pointer is handled where it lands, so it can repeat.
            Act::ScrollStep(dir) => {
                if let Some(n) = self.screens.iter().position(|s| s.m.id == at.monitor) {
                    let _ = self.screens[n].with(&self.st, self.motion, at.slot, |cx, s| s.page.scroll_step(cx, &s.what.clone(), dir));
                }
            }
            Act::Open(What::Menu(m)) => {
                // A menu of the bar has nothing to do with the panel that is open next to it.
                if matches!(at.slot, Slot::Bar(i) if self.panel().is_some_and(|p| grows_from(p) != Some(i))) {
                    self.close(false);
                }
                self.open_menu(What::Menu(m), at.monitor, at.x, at.y)
            }
            // It must not take the keyboard from whatever the screenshot is for.
            Act::Open(What::Shot) => self.open_soft(What::Shot, at.monitor, at.from),
            Act::Open(w) => {
                if matches!(w, What::Settings(_)) {
                    self.st.settings_highlight = None;
                }
                let from = matches!(w, What::Windows(_)).then_some(at.from);
                self.open(w, Some(at.monitor), from)
            }
            Act::SettingsJump(page, label) => {
                self.st.settings_highlight = Some(label);
                self.open(What::Settings(page), Some(at.monitor), None);
                // Bring the highlighted row into view once it is drawn.
                self.reveal = true;
                self.dirty |= topic::VIEW;
            }
            Act::SettingsReset(page) => {
                self.set(|c| c.reset_page(page.key()));
                // The fields on the page show the reset values, not
                // the drafts from before it.
                self.prepare(&What::Settings(page));
                self.dirty |= topic::VIEW;
            }
            Act::SettingsUndo => {
                if let Some((page, snapshot)) = self.st.settings_snapshot.clone() {
                    self.set(|c| *c = snapshot);
                    self.prepare(&What::Settings(page));
                }
                self.dirty |= topic::VIEW;
            }
            Act::Toggle(w) => {
                if self.is_open(&w, at.monitor) && !self.soft {
                    self.close(true)
                } else {
                    let from = matches!(w, What::Widget(ledge_core::config::Island::Apps)).then_some(at.from);
                    self.open(w, Some(at.monitor), from)
                }
            }
            Act::Close => self.close(true),
            Act::Game(act) => self.game_act(act),

            Act::App(id) => self.app(&id),
            Act::Windows(id) => self.open(What::Windows(id), Some(at.monitor), Some(at.from)),
            // Launching, pinning, hiding and icons name the app, even
            // when the click came from one profile's icon.
            Act::Launch(id) => self.launch(ledge_core::profiles::app_of_group(&id).into(), false),
            Act::Admin(id) => self.launch(ledge_core::profiles::app_of_group(&id).into(), true),
            Act::NewWindow(id) => self.launch(ledge_core::profiles::app_of_group(&id).into(), false),
            Act::Pin(id) => {
                let id = ledge_core::profiles::app_of_group(&id).to_string();
                let mut v = self.st.pins().to_vec();
                if !v.contains(&id) {
                    v.push(id);
                }
                self.set(|c| c.bar.pins = Some(v));
            }
            Act::Unpin(id) => {
                let id = ledge_core::profiles::app_of_group(&id).to_string();
                let mut v = self.st.pins().to_vec();
                v.retain(|p| *p != id);
                self.set(|c| c.bar.pins = Some(v));
            }
            Act::StartPin(id, on) => {
                let mut v = crate::views::start::pinned(&self.st);
                v.retain(|p| *p != id);
                if on {
                    v.push(id);
                }
                self.set(|c| c.bar.start_pins = Some(v));
            }
            Act::Uninstall(id) => {
                self.expect();
                self.close(false);
                if let Some(a) = self.st.app(&id).cloned() {
                    if matches!(a.remove, Remove::Package(_)) {
                        self.say(&tr("Uninstalling {}").replace("{}", &a.name), "");
                    }
                    jobs::uninstall(&self.link, a);
                }
            }
            Act::HideApp(id) => {
                let id = ledge_core::profiles::app_of_group(&id).to_string();
                self.set(|c| c.bar.hidden_apps.push(id))
            }
            Act::ChooseIcon(id) => {
                self.close(false);
                jobs::choose_icon(&self.link, ledge_core::profiles::app_of_group(&id).into());
            }
            Act::ResetIcon(id) => {
                let id = ledge_core::profiles::app_of_group(&id).to_string();
                self.set(|c| {
                    c.bar.icons.remove(&id);
                })
            }
            Act::CloseApp(id) => {
                for h in self.windows_of(&id) {
                    wins::close(h);
                }
            }
            Act::EndTask(id) => {
                let windows = self.windows_of(&id);
                let mut pids: Vec<u32> = self.st.wins.iter().filter(|w| windows.contains(&w.hwnd)).map(|w| w.pid).collect();
                pids.sort_unstable();
                pids.dedup();
                let failed = pids.into_iter().filter(|p| !wins::end_task(*p)).count();
                if failed > 0 {
                    self.say(tr("Windows did not allow it"), &self.st.app_name(ledge_core::profiles::app_of_group(&id)));
                }
            }
            Act::EndProcess(pid) => {
                if !wins::end_task(pid) {
                    self.say(tr("Windows did not allow it"), "");
                }
            }
            Act::Window(h) => {
                self.close(false);
                wins::activate(h);
            }
            Act::CloseWindow(h) => {
                wins::close(h);
                self.after(Tick::Windows, 200);
            }
            Act::ClearRecent => {
                // The unpinned shortcuts go; pinned files stay pinned,
                // and their cards stand from the settings alone.
                apps::clear_recent(&self.st.cfg.search.pinned_files);
                self.st.recent.clear();
                self.say(tr("Recent files cleared"), tr("Pinned files stay"));
                self.dirty |= topic::VIEW;
            }
            Act::PinRecent(path) => {
                let mut pins = self.st.cfg.search.pinned_files.clone();
                match ledge_core::recents::toggle_pin(&mut pins, &path) {
                    Some(_) => self.set(|c| c.search.pinned_files = pins),
                    None => self.say(tr("The pinned files are full"), tr("Unpin one first")),
                }
                self.dirty |= topic::VIEW;
            }
            Act::ReopenClosed(id) => {
                self.st.closed_apps.retain(|(a, _)| *a != id);
                self.launch(id, false);
            }
            Act::OpenFolder(path) => {
                // The folder came from an agent's event file: open it
                // only when it really is a folder, never as a program
                // or a link.
                if std::path::Path::new(&path).is_dir() {
                    self.expect();
                    self.close(false);
                    util::thread("open", move || {
                        util::open(&path);
                    });
                } else {
                    self.say(tr("That folder is not there"), &path);
                }
            }
            Act::ShowDesktop => {
                // close(false) only puts our own panel/menu away; it does
                // not touch the corner, its mask or the windows below.
                self.close(false);
                // By hand first, verified window by window: the shell's
                // ToggleDesktop reports success and does nothing while
                // the Windows taskbar is hidden, so it is only asked
                // when there is nothing to move by hand. The next click
                // brings back what was put away. The bar stays.
                let done = wins::toggle_desktop();
                // Where it came from, so the Settings test button's
                // result can be told from a corner press: the corner
                // sends a zero-size `from` at the press point, the test
                // button its own rect, the menu and agent theirs.
                let screen = self.screens.iter().find(|s| s.m.id == at.monitor);
                let (visible, rect, mask) = match screen {
                    Some(s) => (s.corner_visible(&self.st), s.corner_rect(&self.st), s.corner_mask(&self.st)),
                    None => (false, ledge_core::rect(0.0, 0.0, 0.0, 0.0), (0, 0, 0, 0)),
                };
                crate::corner_log::trace(format!(
                    "act show_desktop edge={:?} trial={} ok={} method={} com_stage={} com_code=0x{:08x} manual={} candidates={} remaining={} verified={} restored={} debounced={} at=({:.1},{:.1}) from=({:.1},{:.1},{:.1}x{:.1}) slot={:?} corner_visible={visible} corner_rect=({:.1},{:.1},{:.1}x{:.1}) mask_px=({},{},{},{})",
                    self.st.cfg.bar.edge,
                    self.run.trial,
                    done.ok,
                    done.method,
                    done.com_stage,
                    done.com_code as u32,
                    done.manual,
                    done.candidates,
                    done.remaining,
                    done.verified,
                    done.restored,
                    done.debounced,
                    at.x,
                    at.y,
                    at.from.x,
                    at.from.y,
                    at.from.w,
                    at.from.h,
                    at.slot,
                    rect.x,
                    rect.y,
                    rect.w,
                    rect.h,
                    mask.0,
                    mask.1,
                    mask.2,
                    mask.3
                ));
                if !done.ok {
                    self.say(tr("Show desktop did not work"), "");
                }
                self.after(Tick::Windows, 200);
            }

            Act::Media(c) => {
                // Do not wait for the player to answer.
                let flip = |t: &mut media::Track| (t.position, t.at, t.playing) = (t.now(), Instant::now(), !t.playing);
                match &c {
                    media::Cmd::Toggle => {
                        if let Some(t) = &mut self.st.track {
                            flip(t);
                        }
                        if let Some(t) = self.st.players.iter_mut().find(|t| self.st.track.as_ref().is_some_and(|c| c.app == t.app && c.nth == t.nth)) {
                            flip(t);
                        }
                        self.dirty |= topic::MEDIA;
                    }
                    media::Cmd::For(app, nth, media::Control::Toggle) => {
                        for t in self.st.players.iter_mut().filter(|t| &t.app == app && t.nth == *nth) {
                            flip(t);
                        }
                        if let Some(t) = &mut self.st.track {
                            if &t.app == app && t.nth == *nth {
                                flip(t);
                            }
                        }
                        self.dirty |= topic::MEDIA;
                    }
                    _ => {}
                }
                let _ = self.to.media.send(c);
            }
            Act::Timer(s) => self.timer(s, false),
            Act::Focus => self.timer(self.st.cfg.home.focus_minutes * 60, true),
            Act::TimerPause => {
                if let Some(t) = &mut self.st.timer {
                    match t.paused.take() {
                        Some(left) => t.ends = Instant::now() + left,
                        None => t.paused = Some(t.left()),
                    }
                }
                self.cancel(Tick::Second);
                self.dirty |= topic::TIMER;
            }
            Act::StopwatchToggle => {
                let sw = &mut self.st.stopwatch;
                match sw.started.take() {
                    Some(t) => sw.banked += t.elapsed(),
                    None => sw.started = Some(Instant::now()),
                }
                self.dirty |= topic::TIMER;
            }
            Act::StopwatchLap => {
                let e = self.st.stopwatch.elapsed();
                self.st.stopwatch.laps.push(e);
                self.dirty |= topic::TIMER | topic::VIEW;
            }
            Act::StopwatchReset => {
                self.st.stopwatch = Default::default();
                self.dirty |= topic::TIMER | topic::VIEW;
            }
            Act::TimerStop => {
                self.st.timer = None;
                self.cancel(Tick::Second);
                self.dirty |= topic::TIMER;
            }

            Act::Tab(t) => {
                self.set_field(None);
                self.st.tab = t;
                self.dirty |= topic::VIEW;
            }
            Act::Paste(id) => self.paste(id),
            Act::StashCopy(id) => self.copy_item(id),
            Act::Sort(s) => self.sort_clips(s),
            Act::Edit(p) => self.draw_on(p),
            Act::StashPin(id) => {
                if let Some(i) = self.st.stash.items.iter_mut().find(|i| i.id == id) {
                    i.pinned ^= true;
                }
                self.forget_pictures(vec![]);
            }
            Act::StashDelete(id) => {
                let gone = self.st.stash.remove(id);
                self.forget_pictures(gone);
            }
            Act::StashClear => {
                let gone = self.st.stash.clear();
                self.forget_pictures(gone);
            }
            Act::TodoDone(i) => {
                if let Some(t) = self.st.todos.get_mut(i) {
                    t.done ^= true;
                }
                self.todos_changed();
            }
            Act::TodoDelete(i) => {
                if i < self.st.todos.len() {
                    self.st.todos.remove(i);
                }
                self.todos_changed();
            }
            Act::Agent(id) => {
                if self.st.toast.as_ref().is_some_and(|t| t.to == To::Thread(id.clone())) {
                    self.st.toast = None;
                    self.dirty |= topic::NOTES;
                }
                let agent = self.st.agents.iter().flatten().find(|a| a.id == id).cloned();
                match agent {
                    // A hook agent: back to the window it recorded, when
                    // that window is still a known one. A stale or foreign
                    // handle from an event file is never activated.
                    Some(a) if a.source != "t3" => {
                        if a.window != 0 && self.st.wins.iter().any(|w| w.hwnd == a.window as isize) {
                            ledge_platform::wins::activate(a.window as isize);
                        }
                    }
                    _ => {
                        if let Some(link) = ledge_platform::agents::root().and_then(|r| ledge_platform::agents::link(&r, &id)) {
                            self.act(Act::Url(link), at);
                        }
                    }
                }
            }
            Act::NoteOpen(id) => {
                let note = self.st.notes.iter().find(|n| n.id == id).or(self.st.toast.as_ref().map(|t| &t.note)).cloned();
                self.dismiss(id);
                match note {
                    Some(notify::Note { link: Some(l), .. }) => self.act(Act::Url(l), at),
                    Some(n) if !n.aumid.is_empty() => self.show(&self.st.sender(&n)),
                    _ => {}
                }
            }
            Act::NoteDismiss(id) => self.dismiss(id),
            Act::NotesClear => {
                let _ = self.to.notes.send(notify::Cmd::Clear);
                self.st.notes.clear();
                self.st.toast = None;
                self.dirty |= topic::NOTES;
            }
            Act::CopyCode => {
                if let Some(c) = self.st.code.clone() {
                    if self.copy(&c.digits) {
                        self.st.code = Some(Code { copied: true, until: Instant::now() + Duration::from_millis(1800), ..c });
                        self.dirty |= topic::PILL;
                    }
                }
            }

            Act::Day(d) => {
                self.st.day = d;
                self.dirty |= topic::VIEW;
            }
            Act::Month => {
                self.st.month ^= true;
                self.dirty |= topic::VIEW;
            }
            Act::EventDelete(i) => {
                if i < self.st.own.len() {
                    self.st.own.remove(i);
                }
                self.events_changed();
            }
            Act::AgentSend => self.submit(Field::Agent),
            Act::AgentMic => self.agent_mic(),
            Act::VoicePreview(voice) => self.voice_preview(voice),
            Act::VoiceTestStart => self.voice_test_start(),
            Act::VoiceTestCancel => self.voice_test_cancel(),
            Act::SetupAsk(item) => self.setup_ask(item, false),
            Act::SetupRepair(item) => self.setup_ask(item, true),
            Act::SetupBack => self.setup_back(),
            Act::SetupStart(item) => self.setup_start(item),
            Act::SetupCancel => self.setup_cancel(),
            Act::SetupUse(item) => self.setup_use(item),
            Act::SetupCheck => self.setup_check(),
            Act::SetupOpenLog => self.setup_open_log(),
            Act::SettingsSearchClear => {
                self.st.drafts.insert(Field::SettingsSearch, ledge_core::edit::TextBox::default());
                self.dirty |= topic::VIEW | topic::EDIT;
            }
            Act::AgentApprove(yes) => self.agent_approve(yes),
            Act::AgentQuick(prompt) => self.agent_send(prompt),
            Act::LimitsRefresh => self.limits_refresh(),
            Act::AgentStop => self.agent_stop(),
            Act::AgentClear => {
                self.agent_stop();
                self.st.chat.clear();
                self.st.agent_pending = None;
                self.st.screen_run = None;
                self.dirty |= topic::AGENT;
            }
            Act::AgentKeyDelete => {
                let _ = ledge_platform::creds::delete_key();
                self.st.agent_key_saved = false;
                self.dirty |= topic::VIEW;
            }
            Act::Field(f) => self.set_field(Some(f)),
            Act::Submit(f) => self.submit(f),
            Act::Result(i) => {
                if let Some(h) = self.st.results.get(i).cloned() {
                    self.act(h.act, at);
                }
            }

            Act::Session(s) => {
                self.close(false);
                self.save();
                match s {
                    Session::Lock => util::session::lock(),
                    Session::Sleep => util::session::sleep(),
                    Session::SignOut => util::session::sign_out(),
                    Session::Restart => util::session::restart(),
                    Session::ShutDown => util::session::shut_down(),
                }
            }

            Act::Wifi(on) => {
                self.st.net.wifi = Some(on);
                let _ = self.to.net.send(net::Cmd::WifiPower(on));
                self.dirty |= topic::NET;
            }
            Act::Bluetooth(on) => {
                self.st.net.bluetooth = Some(on);
                let _ = self.to.net.send(net::Cmd::BluetoothPower(on));
                self.dirty |= topic::NET;
            }
            Act::WifiOpen(ssid) => {
                if self.st.wifi_ask.as_deref() == Some(&ssid) {
                    self.forget_password();
                } else {
                    self.st.drafts.insert(Field::WifiPassword, TextBox::default());
                    self.st.wifi_show_password = false;
                    self.st.wifi_properties = false;
                    self.st.wifi_error = None;
                    if let Some(w) = self.st.net.networks.iter().find(|w| w.ssid == ssid) {
                        self.st.wifi_auto = if w.known { w.auto } else { true };
                    }
                    self.st.wifi_ask = Some(ssid);
                }
                self.dirty |= topic::VIEW;
            }
            Act::WifiConnect(ssid) => {
                let w = self.st.net.networks.iter().find(|w| w.ssid == ssid).cloned();
                match w {
                    Some(w) if w.needs_password() => {
                        let password = self.st.draft(Field::WifiPassword).to_string();
                        match ledge_core::wifi::check_password(&password, w.security) {
                            Ok(()) => {
                                self.st.wifi_error = None;
                                let _ = self.to.net.send(net::Cmd::Connect(ssid, Some(password), self.st.wifi_auto));
                                self.st.drafts.remove(&Field::WifiPassword);
                                self.st.wifi_show_password = false;
                                self.set_field(None);
                            }
                            Err(key) => {
                                self.st.wifi_error = Some(key.into());
                                self.set_field(Some(Field::WifiPassword));
                            }
                        }
                    }
                    Some(_) => {
                        self.st.wifi_error = None;
                        let _ = self.to.net.send(net::Cmd::Connect(ssid, None, self.st.wifi_auto));
                    }
                    None => self.st.wifi_error = Some("That network is no longer there".into()),
                }
                self.dirty |= topic::VIEW | topic::NET;
            }
            Act::WifiAuto(on) => {
                self.st.wifi_auto = on;
                self.dirty |= topic::VIEW;
            }
            Act::WifiShowPassword => {
                self.st.wifi_show_password = !self.st.wifi_show_password;
                self.dirty |= topic::VIEW;
            }
            Act::WifiProperties(ssid) => {
                self.st.wifi_ask = Some(ssid);
                self.st.wifi_properties = true;
                self.open(What::Quick(Quick::Wifi), Some(at.monitor), None);
                self.dirty |= topic::VIEW;
            }
            Act::WifiForget(ssid) => {
                if let Some(w) = self.st.net.networks.iter().find(|w| w.ssid == ssid) {
                    if w.can_forget() {
                        let _ = self.to.net.send(net::Cmd::Forget(w.profile.clone()));
                        self.say(tr("Network forgotten"), &ssid);
                    }
                }
                self.forget_password();
                self.dirty |= topic::VIEW | topic::NET;
            }
            Act::WifiRefresh => {
                let _ = self.to.net.send(net::Cmd::Scan);
                self.dirty |= topic::NET;
            }
            Act::BtOpen(id) => {
                self.st.bt_open = if self.st.bt_open.as_deref() == Some(&id) { None } else { Some(id) };
                self.dirty |= topic::VIEW;
            }
            Act::BtPair(id) => {
                let _ = self.to.net.send(net::Cmd::BtPair(id));
                self.dirty |= topic::NET;
            }
            Act::BtConnect(id) => {
                let le = self.st.net.devices.iter().find(|d| d.id == id).is_some_and(|d| d.le);
                let _ = self.to.net.send(net::Cmd::BtConnect(id, le));
                self.dirty |= topic::NET;
            }
            Act::BtRemove(id) => {
                let _ = self.to.net.send(net::Cmd::BtRemove(id));
                self.st.bt_open = None;
                self.dirty |= topic::VIEW | topic::NET;
            }
            Act::Airplane => {
                // No single airplane radio in the public API: both radios
                // go off together, and back on together.
                self.st.airplane = !self.st.airplane;
                let on = !self.st.airplane;
                self.st.net.wifi = Some(on);
                self.st.net.bluetooth = Some(on);
                let _ = self.to.net.send(net::Cmd::WifiPower(on));
                let _ = self.to.net.send(net::Cmd::BluetoothPower(on));
                self.dirty |= topic::NET | topic::VIEW;
            }
            Act::Hotspot => {
                let on = self.st.net.hotspot != Some(true);
                self.st.net.hotspot = Some(on);
                let _ = self.to.net.send(net::Cmd::Hotspot(on));
                self.dirty |= topic::NET | topic::VIEW;
            }
            Act::Disconnect => {
                let _ = self.to.net.send(net::Cmd::Disconnect);
                self.dirty |= topic::NET;
            }
            Act::Output(id) => {
                self.st.sound.device.clone_from(&id);
                let _ = self.to.audio.send(audio::Cmd::Device(id));
                self.dirty |= topic::SOUND;
            }
            Act::Mute => {
                self.st.sound.muted ^= true;
                let _ = self.to.audio.send(audio::Cmd::ToggleMute);
                self.dirty |= topic::SOUND;
            }
            Act::MuteApp(exe, on) => {
                for s in self.st.sound.sessions.iter_mut().filter(|s| s.exe == exe) {
                    s.muted = on;
                }
                let _ = self.to.audio.send(audio::Cmd::SessionMute(exe, on));
                self.dirty |= topic::SOUND;
            }
            Act::Mode(m) => {
                power::set_mode(m);
                self.st.mode = power::mode();
                self.dirty |= topic::POWER;
            }
            Act::Plan(id) => {
                power::set_plan(id);
                self.st.plans = power::plans();
                self.st.mode = power::mode();
                self.dirty |= topic::POWER;
            }

            Act::Tray(i) => {
                let again = self.tray_click.take().is_some_and(|(k, t)| k == i && t.elapsed() < tray::double_click_time());
                if !again {
                    self.tray_click = Some((i, Instant::now()));
                    self.later(Tick::TrayClick, tray::double_click_time().as_millis() as u64);
                }
                self.tray_icon(i, at, if again { tray::Click::Double } else { tray::Click::Left });
            }
            Act::TrayMenu(i) => self.tray_icon(i, at, tray::Click::Right),
            Act::TrayPin(i) => {
                if let Some(key) = self.st.tray.get(i).map(|t| t.key()) {
                    let was = self.st.tray_pinned(i);
                    let mut pins = self.st.cfg.bar.tray_pins.clone();
                    if !ledge_core::tray_pins::toggle(&mut pins, &key) && !was {
                        self.say(tr("The bar is full of pinned icons"), tr("Unpin one first"));
                    }
                    self.set(|c| c.bar.tray_pins = pins);
                    self.dirty |= topic::TRAY | topic::VIEW;
                }
            }
            Act::TrayPinMode => {
                self.st.tray_pin_mode ^= true;
                self.dirty |= topic::VIEW;
            }

            Act::Wallpaper(p) => util::thread("set wallpaper", move || {
                wallpaper::set(&p);
            }),
            Act::ScreenDay(d) => {
                self.st.screen_day = d.clamp(-59, 0);
                self.dirty |= topic::VIEW | topic::SCREEN;
            }
            Act::Url(u) => {
                self.expect();
                self.close(false);
                let shot = u.starts_with("ms-screenclip:");
                util::thread("open", move || {
                    if shot {
                        // Our own panel should not be in the picture.
                        std::thread::sleep(Duration::from_millis(350));
                    }
                    util::open(&u);
                });
            }
            Act::Reveal(p) => {
                self.expect();
                self.close(false);
                util::thread("open", move || util::reveal(&p));
            }
            Act::Copy(t) => {
                if self.copy(&t) {
                    self.close(true);
                    self.say(tr("Copied"), &t);
                }
            }
            Act::Town(t) => {
                self.st.drafts.insert(Field::Town, TextBox::default());
                self.set_field(None);
                self.set(|c| c.weather.town = Some(t));
            }
            Act::Set(f) => self.set(|c| f(c)),
            Act::Autostart(on) => {
                if let Err(e) = crate::install::set_autostart(on) {
                    self.say(tr("That did not work"), &e.message());
                }
                self.st.autostart = crate::install::autostart();
                self.dirty |= topic::VIEW;
            }
            Act::ClaudeSetup => {
                match crate::install::claude_setup() {
                    Ok(()) => self.say("Claude Code", tr("Connected. The limits appear after its next answer.")),
                    Err(e) => self.say(tr("That did not work"), &e),
                }
                crate::install::refresh_detect(&mut self.st);
                self.dirty |= topic::VIEW | topic::LIMITS;
            }
            Act::HookPreview(id, connect) => {
                if let Some(tool) = ledge_core::hooks::Tool::from_id(id) {
                    match crate::install::hook_preview(tool, connect) {
                        Ok(diff) => self.st.hook_preview = Some((id, connect, diff)),
                        Err(e) => self.say(tr("That did not work"), &e),
                    }
                }
                self.dirty |= topic::VIEW;
            }
            Act::HookApply(id, connect) => {
                self.st.hook_preview = None;
                if let Some(tool) = ledge_core::hooks::Tool::from_id(id) {
                    match crate::install::hook_apply(tool, connect) {
                        Ok(()) => self.say(tool.name(), if connect { tr("Connected. It reports here while it works.") } else { tr("Disconnected. Only Ledge's entry was removed.") }),
                        Err(e) => self.say(tr("That did not work"), &e),
                    }
                    crate::install::refresh_detect(&mut self.st);
                    // Its event files may have just been removed.
                    self.after(crate::app::Tick::Agents, 0);
                }
                self.dirty |= topic::VIEW;
            }
            Act::HookCancel => {
                self.st.hook_preview = None;
                self.dirty |= topic::VIEW;
            }
            Act::RouterToggle => {
                if self.st.router.on {
                    self.router_turn_off();
                } else {
                    // On: look first. Missing shows the install options,
                    // a first run shows the consent checklist, and only
                    // then does Ledge start it and fetch the models.
                    self.st.router.on = true;
                    self.st.router.phase = ledge_core::router::Phase::Checking;
                    self.st.router.busy = true;
                    self.st.router.error.clear();
                    self.st.router.copied_install = false;
                    jobs::router_detect(&self.link);
                }
                self.dirty |= topic::VIEW;
            }
            Act::RouterCheck => {
                // Look again while on, after installing or updating by
                // hand. The answer lands in the same phase logic, so a
                // now-good install goes to consent or straight to start.
                if self.st.router.on && !self.st.router.busy {
                    self.st.router.phase = ledge_core::router::Phase::Checking;
                    self.st.router.busy = true;
                    self.st.router.error.clear();
                    self.st.router.copied_install = false;
                    jobs::router_detect(&self.link);
                }
                self.dirty |= topic::VIEW;
            }
            Act::RouterConfirm(which) => {
                self.st.router.consent.toggle(which);
                self.dirty |= topic::VIEW;
            }
            Act::RouterConsent => {
                // The one consent that matters: all three confirmations
                // and a new enough 9Router, and only now may Ledge start
                // it on 127.0.0.1 and ask it for its model list.
                self.router_start_now();
                self.dirty |= topic::VIEW;
            }
            Act::RouterRetry => {
                if self.st.router.on && !self.st.router.busy {
                    if self.st.router.server_running {
                        // The server is up; only the list failed (for
                        // example the key was not set yet). Fetch again.
                        self.st.router.phase = ledge_core::router::Phase::Starting;
                        self.st.router.busy = true;
                        self.st.router.error.clear();
                        jobs::router_models(&self.link);
                    } else {
                        self.router_start_now();
                    }
                }
                self.dirty |= topic::VIEW;
            }
            Act::RouterCopyInstall => {
                // Copy only, staying in Settings: installing is the
                // user's own act, never a silent one by Ledge.
                if self.copy(ledge_core::router::INSTALL_COMMAND) {
                    self.st.router.copied_install = true;
                    self.say("9Router", tr("Install command copied. Paste it in your own terminal; Ledge does not install it for you."));
                }
                self.dirty |= topic::VIEW;
            }
            Act::RouterModel(model) => {
                self.st.router.opencode_preview = crate::install::router_opencode_preview(&model);
                self.st.router.chosen = Some(model);
                self.dirty |= topic::VIEW;
            }
            Act::RouterApplyOpenCode => {
                // The design flow: provider.9router into opencode.json,
                // exactly as previewed, backed up first, written atomically.
                if self.st.router.consented {
                    if let Some(model) = self.st.router.chosen.clone() {
                        match crate::install::router_opencode_apply(&model) {
                            Ok(previous) => {
                                let already = self.st.cfg.agent.router_opencode_prev.is_some();
                                self.set(|c| {
                                    if !already {
                                        c.agent.router_opencode_prev = Some(previous);
                                    }
                                    c.agent.router_opencode_model = model.clone();
                                });
                                self.st.router.opencode_model = crate::install::router_opencode_model();
                                self.st.router.opencode_preview = crate::install::router_opencode_preview(&model);
                                self.say("9Router", tr("OpenCode now uses 9Router on this PC. Restore in Settings puts the previous provider back."));
                            }
                            Err(e) => self.say(tr("That did not work"), &e),
                        }
                    }
                }
                self.dirty |= topic::VIEW;
            }
            Act::RouterRestoreOpenCode => {
                let previous = self.st.cfg.agent.router_opencode_prev.clone();
                match crate::install::router_opencode_restore(previous.as_ref()) {
                    Ok(()) => {
                        self.set(|c| {
                            c.agent.router_opencode_prev = None;
                            c.agent.router_opencode_model.clear();
                        });
                        self.st.router.opencode_model = crate::install::router_opencode_model();
                        if let Some(model) = self.st.router.chosen.clone() {
                            self.st.router.opencode_preview = crate::install::router_opencode_preview(&model);
                        }
                        self.say("9Router", tr("OpenCode's previous provider settings are back."));
                    }
                    Err(e) => self.say(tr("That did not work"), &e),
                }
                self.dirty |= topic::VIEW;
            }
            Act::RouterApplyAssistant => {
                // The optional extra: Ledge's own assistant, labelled as
                // such. It does not touch OpenCode or Claude Code.
                let model = match &self.st.router.chosen {
                    Some(m) if self.st.router.consented => m.clone(),
                    _ => String::new(),
                };
                if !model.is_empty() {
                    // Back up the settings file first, then apply. The
                    // previous provider is kept in the settings for Restore.
                    let dir = util::data_dir();
                    let _ = std::fs::copy(dir.join("config.toml"), dir.join("config.before-9router.toml"));
                    let already = self.st.cfg.agent.router_on;
                    let mut outcome = Ok(());
                    self.set(|c| match ledge_core::router::apply(&mut c.agent, &model) {
                        Ok(prev) => {
                            if !already {
                                c.agent.router_prev = Some(prev);
                            }
                        }
                        Err(e) => outcome = Err(e),
                    });
                    match outcome {
                        Ok(()) => self.say("9Router", tr("The assistant now uses 9Router on this PC. Restore in Settings puts the old provider back.")),
                        Err(e) => self.say(tr("That did not work"), &e),
                    }
                }
                self.dirty |= topic::VIEW;
            }
            Act::RouterRestoreAssistant => {
                if let Some(prev) = self.st.cfg.agent.router_prev.clone() {
                    self.set(|c| {
                        ledge_core::router::restore(&mut c.agent, &prev);
                        c.agent.router_prev = None;
                    });
                    self.say("9Router", tr("Your previous provider settings are back."));
                }
                self.dirty |= topic::VIEW;
            }
            Act::LookForUpdate => self.look_for_update(),
            // "Install update": the existing updater, signature gate and
            // all. Not while a check or another install is running.
            Act::Update => {
                if self.st.update.can_install() {
                    if let Some(r) = self.st.update.newer().cloned() {
                        self.st.update.stage = Stage::Fetching(0.0);
                        self.dirty |= topic::UPDATE;
                        crate::update::fetch(&self.link, r, self.run.trial);
                    }
                }
            }
            Act::ColorPicker => {
                self.close(false);
                crate::pick::colour(&self.link);
            }
            Act::Quit => self.quit(),
            Act::RestartExplorer => util::thread("explorer", || {
                let mut pids: Vec<u32> = taskbar::explorer_bars().into_iter().map(wins::pid).collect();
                pids.dedup();
                for p in pids {
                    wins::end(p);
                }
                // Windows usually starts it again by itself.
                std::thread::sleep(Duration::from_secs(3));
                if taskbar::explorer_bars().is_empty() {
                    util::run("explorer.exe", "", false);
                }
            }),
        }
    }

    /// The windows of one bar icon. A group key gives only that profile's
    /// windows; an app id with no icon of its own (its icons are split
    /// per profile) gives all of the app's.
    fn windows_of(&self, id: &str) -> Vec<isize> {
        match self.st.tasks.iter().find(|t| t.id == id) {
            Some(t) => t.windows.clone(),
            None => self.st.tasks.iter().filter(|t| t.app == id).flat_map(|t| t.windows.iter().copied()).collect(),
        }
    }
    /// A click on an app: start it, bring it forward, put it away, or go to its next window.
    fn app(&mut self, id: &str) {
        let w = self.windows_of(id);
        let front = w.iter().position(|h| *h == self.st.active);
        let away = front.is_some_and(|i| self.st.wins.iter().any(|x| x.hwnd == w[i] && x.minimized));
        let Some(first) = w.first().copied() else {
            return self.launch(ledge_core::profiles::app_of_group(id).into(), false);
        };
        match front.filter(|_| !away) {
            Some(i) if w.len() == 1 => {
                self.close(false);
                self.poke(id, Poke::Dip);
                wins::minimize(w[i]);
            }
            Some(_) => {
                self.close(false);
                self.poke(id, Poke::Hop(STEP));
                // The one at the very back comes next, so clicking again goes through all of them.
                wins::activate(*w.last().unwrap());
            }
            None => {
                self.close(false);
                self.poke(id, Poke::Hop(STEP));
                wins::activate(first);
            }
        }
    }
    /// A click on something an app said: bring it forward. Unlike a click on its icon, this never puts it away.
    fn show(&mut self, id: &str) {
        let Some(w) = ledge_core::tasks::to_show(&self.windows_of(id), self.st.active) else {
            return self.launch(id.to_string(), false);
        };
        self.close(false);
        self.poke(id, Poke::Hop(STEP));
        wins::activate(w);
    }
    fn launch(&mut self, id: String, admin: bool) {
        self.expect();
        self.close(false);
        self.starts(&id);
        util::thread("launch", move || {
            apps::launch(&id, admin);
        });
    }
    fn timer(&mut self, secs: i64, focus: bool) {
        self.st.timer = Some(Timer { total: secs, ends: Instant::now() + Duration::from_secs(secs.max(1) as u64), paused: None, focus });
        self.cancel(Tick::Second);
        self.dirty |= topic::TIMER;
        if self.panel() == Some(&What::Start) {
            self.close(true);
        }
    }
    fn dismiss(&mut self, id: u32) {
        if id != 0 {
            let _ = self.to.notes.send(notify::Cmd::Remove(id));
            self.st.notes.retain(|n| n.id != id);
        }
        if self.st.toast.as_ref().is_some_and(|t| t.note.id == id) {
            self.st.toast = None;
        }
        self.dirty |= topic::NOTES;
    }
    fn tray_icon(&mut self, i: usize, at: At, c: tray::Click) {
        // Keyboard users can have their pointer on an entirely different monitor.
        if let (Some(t), Some(screen)) = (self.st.tray.get(i).cloned(), self.screen(at.monitor)) {
            let x = screen.m.x + (at.x * screen.scale).round() as i32;
            let y = screen.m.y + (at.y * screen.scale).round() as i32;
            if c == tray::Click::Right && matches!(self.panel(), None | Some(What::Quick(Quick::Main))) {
                // From quick settings, or from a pinned icon on the bar:
                // either way the program's menu needs the foreground.
                self.begin_tray_menu(screen.input, t.hwnd, tray::owner_pid(&t));
            }
            tray::click(&t, c, x, y);
        }
    }
    /// What 9Router detection last found, as the core state logic sees it.
    pub fn router_found_state(&self) -> ledge_core::router::FoundState {
        match &self.st.router.found {
            Some(found) => ledge_core::router::found_state(found.installed, found.version),
            None => ledge_core::router::FoundState::Missing,
        }
    }
    /// Start 9Router and fetch its models, when the toggle is on, the
    /// version gate passes and consent was given. Anything else is a
    /// no-op: the phase on screen already says what is missing.
    pub fn router_start_now(&mut self) {
        let r = &self.st.router;
        if !r.on || !ledge_core::router::can_start(self.router_found_state(), r.consent, r.consented) {
            return;
        }
        let Some(program) = r.found.as_ref().map(|f| f.path.clone()) else { return };
        self.st.router.consented = true;
        self.st.router.phase = ledge_core::router::Phase::Starting;
        self.st.router.busy = true;
        self.st.router.error.clear();
        jobs::router_start(&self.link, program);
    }
    /// Turning 9Router off: put back the previous OpenCode/assistant
    /// config first (only what Ledge applied), then stop the server
    /// Ledge started. A restore that fails keeps the toggle on with the
    /// error shown, so nothing is left half-undone behind a dead switch.
    /// A server the user started themselves is never stopped.
    pub fn router_turn_off(&mut self) {
        if self.st.router.opencode_model.is_some() {
            let previous = self.st.cfg.agent.router_opencode_prev.clone();
            match crate::install::router_opencode_restore(previous.as_ref()) {
                Ok(()) => {
                    self.set(|c| {
                        c.agent.router_opencode_prev = None;
                        c.agent.router_opencode_model.clear();
                    });
                    self.st.router.opencode_model = crate::install::router_opencode_model();
                }
                Err(e) => {
                    self.st.router.phase = ledge_core::router::Phase::Failed;
                    self.st.router.error = e;
                    self.say(tr("That did not work"), tr("OpenCode's previous provider could not be put back, so 9Router stays on."));
                    return;
                }
            }
        }
        if self.st.cfg.agent.router_on {
            if let Some(prev) = self.st.cfg.agent.router_prev.clone() {
                self.set(|c| {
                    ledge_core::router::restore(&mut c.agent, &prev);
                    c.agent.router_prev = None;
                });
            } else {
                // Applied without a kept previous (an older settings
                // file): at least stop claiming the router.
                self.set(|c| c.agent.router_on = false);
            }
        }
        // The tracked pid is Ledge's own by construction; asking the
        // platform too covers turning off while it is still starting,
        // before the start job has reported the pid back.
        let pid = self.st.router.server_pid.take().or_else(ledge_platform::router::server_pid);
        let stopped = ledge_platform::router::stop_ours(pid);
        let was_running = self.st.router.server_running;
        let found = self.st.router.found.take();
        let consent = self.st.router.consent;
        let consented = self.st.router.consented;
        let opencode_model = self.st.router.opencode_model.take();
        self.st.router = crate::state::RouterUi { checked: true, found, consent, consented, opencode_model, ..Default::default() };
        if stopped {
            self.say("9Router", tr("9Router is off. The server Ledge started was stopped and the previous config is back."));
        } else if was_running {
            self.say("9Router", tr("9Router is off in Ledge and the previous config is back. The server you started yourself is still running."));
        }
    }
    pub fn copy(&self, t: &str) -> bool {
        // Automatic checks leave the user's clipboard alone.
        if self.run.hands_off {
            return true;
        }
        clipboard::write(self.link_host(), &clipboard::Clip::Text(t.into()))
    }
    fn todos_changed(&mut self) {
        self.unsaved.todos = true;
        self.after(Tick::Save, 500);
        self.dirty |= topic::LISTS;
    }
    fn events_changed(&mut self) {
        self.unsaved.own = true;
        self.after(Tick::Save, 500);
        self.dirty |= topic::AGENDA;
    }

    /// Enter in a field, or the button next to it.
    pub fn submit(&mut self, f: Field) {
        let text = self.st.draft(f).trim().to_string();
        let clear = |a: &mut App| {
            a.st.drafts.insert(f, TextBox::default());
            a.dirty |= topic::EDIT;
        };
        match f {
            Field::Search | Field::Filter | Field::Clips => {}
            Field::SettingsSearch => {
                if let Some(hit) = ledge_core::settings_search::search(&text).first() {
                    let page = crate::views::settings::page_of(hit.page);
                    self.st.settings_highlight = Some(hit.label);
                    self.open(What::Settings(page), None, None);
                    self.reveal = true;
                }
            }
            Field::Todo | Field::Agenda => {
                let today = self.st.today();
                let Some(e) = quickadd::parse(&text, today) else { return };
                // On another day's page a day has to be named only to mean a different one.
                let day = if f == Field::Agenda && e.day == today { self.st.day } else { e.day };
                match (f, e.minutes) {
                    (Field::Todo, None) => {
                        self.st.todos.push(Todo { text: e.title, done: false, day });
                        self.todos_changed();
                    }
                    (_, m) => {
                        self.st.own.push(OwnEvent { title: e.title, start: day.at(m.unwrap_or(0)) });
                        self.events_changed();
                        if f == Field::Todo {
                            self.st.day = day;
                        }
                    }
                }
                clear(self);
            }
            Field::Timer => {
                if let Some(s) = quickadd::duration(&text) {
                    clear(self);
                    self.set_field(None);
                    self.timer(s, false);
                }
            }
            Field::WifiPassword => {
                if let Some(ssid) = self.st.wifi_ask.clone() {
                    // Enter in the password field is the Connect button.
                    self.act(Act::WifiConnect(ssid), At { monitor: 0, slot: crate::overlay::Slot::Sheet, from: Rect::default(), x: 0.0, y: 0.0 });
                }
                if self.st.wifi_error.is_none() {
                    clear(self);
                    self.set_field(None);
                }
                self.dirty |= topic::VIEW;
            }
            Field::Town => {
                if let Some(t) = self.st.towns.first().cloned() {
                    clear(self);
                    self.set_field(None);
                    self.set(|c| c.weather.town = Some(t));
                }
            }
            Field::Calendar => {
                let url = text.replacen("webcal://", "https://", 1);
                if url.starts_with("http://") {
                    self.say(tr("Only addresses that start with https:// work"), "");
                } else if url.starts_with("https://") {
                    clear(self);
                    self.set_field(None);
                    self.set(|c| {
                        if !c.feeds.calendars.contains(&url) {
                            c.feeds.calendars.push(url)
                        }
                    });
                }
            }
            Field::Limits => {
                // Explorer copies paths in quotes.
                let from = text.trim().trim_matches('"').to_string();
                if from.starts_with("http://") {
                    self.say(tr("Only addresses that start with https:// work"), "");
                } else if from.starts_with("https://") || std::path::Path::new(&from).is_file() {
                    clear(self);
                    self.set_field(None);
                    self.set(|c| {
                        if !c.ai.sources.contains(&from) {
                            c.ai.sources.push(from)
                        }
                    });
                } else if !from.is_empty() {
                    self.say(tr("There is no such file"), &from);
                }
            }
            Field::Agent => {
                let text = text.clone();
                clear(self);
                self.agent_send(text);
            }
            Field::AgentUrl | Field::AgentModel | Field::AgentWake | Field::AgentKey | Field::AgentStt | Field::AgentTts | Field::AgentFolders => {
                self.agent_commit(f);
                self.set_field(None);
            }
            Field::Name | Field::Font | Field::Github | Field::World => self.set_field(None),
        }
    }
    /// Fields that hold a setting take effect when they are left.
    pub fn commit_field(&mut self) {
        let Some(f) = self.st.field else { return };
        let t = self.st.draft(f).trim().to_string();
        match f {
            Field::Name => self.set(|c| c.general.name = t),
            Field::World => {
                let cities = ledge_core::clock::parse_cities(&[t]);
                self.set(|c| c.clock.world = cities.iter().map(ledge_core::clock::format_city).collect());
            }
            Field::Font => self.set(|c| c.look.font = t),
            Field::Github => {
                // A pasted address of the profile is fine too.
                let name = t.trim_end_matches('/').rsplit(['/', '@']).next().unwrap_or("").to_string();
                self.set(|c| c.feeds.github = name)
            }
            Field::AgentUrl | Field::AgentModel | Field::AgentWake | Field::AgentKey | Field::AgentStt | Field::AgentTts | Field::AgentFolders => self.agent_commit(f),
            _ => {}
        }
    }

    /// The colour under the pointer, and the click that takes it.
    pub fn picked(&mut self, p: Option<(ledge_core::color::Color, i32, i32, bool)>) {
        self.shown.picker = None;
        self.dirty |= topic::VIEW;
        let Some((c, x, y, taken)) = p else { return };
        let hex = c.hex();
        if taken {
            self.copy(&hex);
            self.keep(StashKind::Text(hex.clone()));
            self.say(tr("Copied"), &hex);
        } else {
            self.cursor_tip(hex, x, y);
        }
    }

    /// To-dos ticked off before today have done their duty.
    pub fn tidy(&mut self) {
        let today = self.st.today();
        self.st.todos.retain(|t| !(t.done && t.day < today));
        let old = self.st.now - 90 * 86400;
        self.st.own.retain(|e| e.start > old);
    }
}
