//! Right-click menus.
use crate::search;
use crate::state::*;
use crate::ui::*;
use ledge_compose::painter::Shared;
use ledge_core::date::Date;
use ledge_core::i18n::{long_date, tr};
use ledge_core::rect;
use ledge_core::removal::{self, Remove};
use ledge_core::stash::StashKind;

struct Item {
    glyph: char,
    label: String,
    act: Act,
    bad: bool,
}
const ROW: f32 = 34.0;
const GAP: f32 = 9.0;
/// Marks a line that only says something.
const QUESTION: char = ' ';

/// Names what the uninstaller belongs to, which may be more than the app that was clicked.
pub fn question(st: &State, id: &str) -> String {
    let name = match st.app(id).map(|a| &a.remove) {
        Some(Remove::Entry(e)) => removal::title(&st.app_name(id), e),
        _ => st.app_name(id),
    };
    tr("Uninstall {}?").replace("{}", &name)
}
fn items(st: &State, m: &Menu) -> Vec<Option<Item>> {
    let i = |glyph, label: &str, act| Some(Item { glyph, label: label.into(), act, bad: false });
    let bad = |glyph, label: &str, act| Some(Item { glyph, label: label.into(), act, bad: true });
    match m {
        Menu::App(id) => {
            // `id` is the bar group: one profile's icon when icons split.
            // Windows and closing are that group's; pinning, hiding, the
            // icon and launching belong to the app behind it.
            let t = st.tasks.iter().find(|t| t.id == *id);
            let app = t.map_or_else(|| ledge_core::profiles::app_of_group(id).to_string(), |t| t.app.clone());
            let open = t.is_some_and(|t| !t.windows.is_empty());
            let game = app.starts_with("steam:");
            let mut v = vec![];
            if open && !game {
                v.push(i(g::ADD, tr("New window"), Act::NewWindow(app.clone())));
            } else if !open {
                v.push(i(g::WINDOW, tr("Open"), Act::Launch(app.clone())));
            }
            if !game {
                v.push(i(g::SHIELD, tr("Run as administrator"), Act::Admin(app.clone())));
            }
            v.extend(search::place(st, &app).map(|(glyph, label, act)| i(glyph, label, act)));
            if t.is_some_and(|t| t.windows.len() > 1) {
                // The way to them without a mouse to hover with.
                v.push(i(g::APPS, tr("All windows"), Act::Windows(id.clone())));
            }
            v.push(None);
            v.push(if t.is_some_and(|t| t.pinned) { i(g::UNPIN, tr("Unpin from the bar"), Act::Unpin(app.clone())) } else { i(g::PIN, tr("Pin to the bar"), Act::Pin(app.clone())) });
            v.push(if st.cfg.bar.icons.contains_key(&app) {
                i(g::RESTART, tr("Original icon"), Act::ResetIcon(app.clone()))
            } else {
                i(g::PICTURE, tr("Change icon…"), Act::ChooseIcon(app.clone()))
            });
            v.push(i(g::HIDE, tr("Hide from the bar"), Act::HideApp(app.clone())));
            if open {
                v.push(None);
                let many = t.is_some_and(|t| t.windows.len() > 1);
                v.push(i(g::CLOSE, if many { tr("Close all windows") } else { tr("Close") }, Act::CloseApp(id.clone())));
                // Explorer is also the desktop. Ending the task of one
                // profile would end the whole browser, every profile
                // with it, so a split icon does not offer it.
                if t.is_some_and(|t| t.profile.is_none()) && !app.eq_ignore_ascii_case(ledge_core::tasks::EXPLORER) {
                    v.push(bad(g::STOP, tr("End task"), Act::EndTask(id.clone())));
                }
            }
            v
        }
        Menu::StartApp(id) => {
            let [run, pins, gone] = search::with_app(st, id);
            let mut v = vec![i(g::WINDOW, tr("Open"), Act::Launch(id.clone()))];
            v.extend(run.into_iter().map(|(glyph, label, act)| i(glyph, label, act)));
            v.push(None);
            v.extend(pins.into_iter().map(|(glyph, label, act)| i(glyph, label, act)));
            if !gone.is_empty() {
                v.push(None);
                v.extend(gone.into_iter().map(|(glyph, label, act)| bad(glyph, label, act)));
            }
            v
        }
        Menu::Uninstall(id) => {
            // The question comes first, right under the pointer, so a second click hits nothing.
            let first = Item { glyph: QUESTION, label: question(st, id), act: Act::None, bad: false };
            vec![Some(first), None, bad(g::DELETE, tr("Uninstall"), Act::Uninstall(id.clone())), i(g::CLOSE, tr("Cancel"), Act::None)]
        }
        Menu::File(path) => {
            let mut v = vec![i(g::WINDOW, tr("Open"), Act::Url(path.clone())), i(g::FOLDER, tr("Show in folder"), Act::Reveal(path.clone())), i(g::COPY, tr("Copy the path"), Act::Copy(path.clone()))];
            // Pinning belongs to recents: while the master switch is
            // off, nothing new is collected, pins included.
            if st.cfg.search.recent {
                let pinned = ledge_core::recents::is_pinned(&st.cfg.search.pinned_files, path);
                v.push(None);
                v.push(i(if pinned { g::UNPIN } else { g::PIN }, if pinned { tr("Unpin file") } else { tr("Pin file") }, Act::PinRecent(path.clone())));
            }
            v
        }
        Menu::Bar => {
            let mut v = vec![];
            if st.update.newer().is_some() {
                v = vec![i(g::DOWNLOAD, tr("Update Ledge"), Act::Open(What::Update)), None];
            }
            v.extend([
                i(g::BOLT, tr("Assistant"), Act::Open(What::Agent)),
                i(g::WINDOW, tr("Show desktop"), Act::ShowDesktop),
                None,
                i(g::SETTINGS, tr("Settings"), Act::Open(What::Settings(Page::General))),
                i(g::APPS, tr("What is on the bar"), Act::Open(What::Settings(Page::Bar))),
                None,
                i(g::SPEED, tr("Task Manager"), Act::Url("taskmgr.exe".into())),
                i(g::RESTART, tr("Restart Explorer"), Act::RestartExplorer),
                None,
                i(g::CLOSE, tr("Quit"), Act::Quit),
            ]);
            v
        }
        Menu::Clock => {
            let day = Date::of(st.now);
            vec![
                i(g::COPY, tr("Copy date"), Act::Copy(format!("{}, {}", long_date(day), day.y))),
                None,
                i(g::CLOCK, tr("Date and time settings"), Act::Url("ms-settings:dateandtime".into())),
                i(g::SETTINGS, tr("Island settings"), Act::Open(What::Settings(Page::Bar))),
            ]
        }
        Menu::Power => vec![
            i(g::LOCK, tr("Lock"), Act::Session(Session::Lock)),
            i(g::MOON, tr("Sleep"), Act::Session(Session::Sleep)),
            i(g::SIGN_OUT, tr("Sign out"), Act::Session(Session::SignOut)),
            None,
            i(g::RESTART, tr("Restart"), Act::Session(Session::Restart)),
            i(g::POWER, tr("Shut down"), Act::Session(Session::ShutDown)),
        ],
        Menu::Tray(pid) => vec![bad(g::STOP, tr("End task"), Act::EndProcess(*pid))],
        Menu::Wifi(ssid) => {
            let w = st.net.networks.iter().find(|w| &w.ssid == ssid);
            let mut v = vec![];
            match w {
                Some(w) if w.connected => v.push(i(g::CLOSE, tr("Disconnect"), Act::Disconnect)),
                Some(_) => v.push(i(g::WIFI[4], tr("Connect"), Act::WifiConnect(ssid.clone()))),
                None => {}
            }
            v.push(i(g::INFO, tr("Properties"), Act::WifiProperties(ssid.clone())));
            if w.is_some_and(|w| w.can_forget()) {
                v.push(bad(g::DELETE, tr("Forget network"), Act::WifiForget(ssid.clone())));
            }
            v.push(None);
            v.push(i(g::RESTART, tr("Refresh"), Act::WifiRefresh));
            v.push(i(g::SETTINGS, tr("Network settings"), Act::Url("ms-settings:network-wifi".into())));
            v
        }
        Menu::Bluetooth(id) => {
            let d = st.net.devices.iter().find(|d| &d.id == id);
            let mut v = vec![];
            match d {
                Some(d) if d.connected => v.push(i(g::SETTINGS, tr("Bluetooth settings"), Act::Url("ms-settings:bluetooth".into()))),
                Some(d) if d.can_pair() => v.push(i(g::ADD, tr("Pair"), Act::BtPair(id.clone()))),
                Some(_) => v.push(i(g::BLUETOOTH, tr("Connect"), Act::BtConnect(id.clone()))),
                None => {}
            }
            if d.is_some_and(|d| d.can_remove()) {
                v.push(bad(g::DELETE, tr("Remove device"), Act::BtRemove(id.clone())));
            }
            v.push(None);
            v.push(i(g::RESTART, tr("Refresh"), Act::WifiRefresh));
            v
        }
        Menu::Stash(id) => {
            let Some(x) = st.stash.items.iter().find(|i| i.id == *id) else { return vec![] };
            let mut v = vec![
                i(g::PASTE, tr("Paste"), Act::Paste(*id)),
                i(g::COPY, tr("Copy"), Act::StashCopy(*id)),
                i(if x.pinned { g::UNPIN } else { g::PIN }, if x.pinned { tr("Unpin") } else { tr("Keep") }, Act::StashPin(*id)),
                None,
            ];
            match &x.kind {
                StashKind::Files(f) => {
                    if let Some(f) = f.first() {
                        v.push(i(g::WINDOW, tr("Open"), Act::Url(f.clone())));
                        v.push(i(g::FOLDER, tr("Show in folder"), Act::Reveal(f.clone())));
                    }
                }
                StashKind::Text(_) if x.link().is_some() => v.extend(x.link().map(|l| i(g::GLOBE, tr("Open link"), Act::Url(l.into())))),
                StashKind::Image(p) => {
                    v.extend([i(g::WINDOW, tr("Open"), Act::Url(p.clone())), i(g::EDIT, tr("Draw on it"), Act::Edit(p.clone())), i(g::FOLDER, tr("Show in folder"), Act::Reveal(p.clone()))])
                }
                _ => {}
            }
            if v.last().is_some_and(|l| l.is_some()) {
                v.push(None);
            }
            v.push(bad(g::DELETE, tr("Delete"), Act::StashDelete(*id)));
            v
        }
    }
}

pub fn size(st: &State, sh: &Shared, m: &Menu) -> (f32, f32) {
    let v = items(st, m);
    let w = v.iter().flatten().map(|i| sh.measure(&i.label, 13.0, if i.glyph == QUESTION { 600 } else { 400 }, None).0 - if i.glyph == QUESTION { 28.0 } else { 0.0 });
    let w = w.fold(120.0, f32::max).min(320.0);
    (w.ceil() + 68.0, v.iter().map(|i| if i.is_some() { ROW } else { GAP }).sum::<f32>() + 14.0)
}

pub fn draw(ui: &mut Ui, m: &Menu) {
    let c = ui.c;
    let mut a = ui.p.area().inset(7.0, 7.0);
    for i in items(ui.st, m) {
        let Some(i) = i else {
            let r = a.cut_top(GAP);
            ui.p.fill(rect(r.x + 8.0, r.cy() - 0.5, r.w - 16.0, 1.0), 0.0, c.line);
            continue;
        };
        let r = a.cut_top(ROW);
        if i.glyph == QUESTION {
            ui.text(&i.label, r.inset(11.0, 0.0), 13.0, 600, c.text);
            continue;
        }
        ui.spot(r, &i.label, 11.0, i.act);
        let mut q = r.inset(11.0, 0.0);
        let col = if i.bad { c.bad } else { c.text };
        ui.p.icon(i.glyph, q.cut_left(16.0), 14.0, if i.bad { c.bad } else { c.dim });
        q.cut_left(12.0);
        ui.text(&i.label, q, 13.0, 400, col);
    }
}
