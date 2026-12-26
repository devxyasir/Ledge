# Ledge: Engineering Design
**Scope:** overview, permissioned agent, time and date section, usability, accessibility, reliability, window previews and browser profiles, settings, floating clipboard, glass and motion polish, coding-agent hub, optional 9Router, recents, security, performance
**Base:** the original upstream project (Rust, Windows 11, GPL-3.0-only) · **Date:** 26 Dec 2026 · **Status:** Implemented in Ledge 0.6.0 except where noted; live Windows testing by the owner

---

## 1. Goals and non-goals

**Goals**
1. Win+V opens its own floating glass card. The bar pill keeps its size.
2. Detect installed coding agents automatically: Claude Code, OpenCode, Antigravity (Codex later).
3. Show in the pill who is working, who needs the user, who is done. One click goes back to that window.
4. Optionally help the user use OpenCode through 9Router, only after clear consent.
5. No regression in speed, memory, privacy or taskbar safety.
6. Every browser window shows which profile it belongs to, with picture and name.
7. Window previews and Settings that are clear and quick to use.

**Non-goals (v1)**
- An assistant built into the shell process. Ledge Agent (section 7) is a separate, optional program, for a fork; upstream leaves an assistant out until after 1.0.
- Approving or denying Claude Code, OpenCode or Antigravity actions from the pill.
- Installing agents or 9Router for the user, or signing in to any provider.
- Routing Antigravity through 9Router.

## 2. Rules that must not break
Taken from `docs/DESIGN.md`:
- The taskbar can always be brought back.
- Nothing runs when nothing happens. No frame loops, no needless polling.
- The compositor moves things.
- No code injected into other programs.
- Logic without Windows lives in `crates/core` and has tests. `platform` draws nothing. `compose` knows nothing about the shell.
- Network only after the user switches a feature on (update check is the existing exception).

## 3. Architecture

```mermaid
flowchart LR
  CC[Claude Code hooks] --> CLI
  OC[OpenCode plugin] --> CLI
  AG[Antigravity hooks] --> CLI
  CLI["ledge.exe --agent-event"] --> F[(agents/*.json)]
  F -->|folder change| CORE[core: state machine]
  T3[T3 Code database] --> CORE
  CORE --> PILL[Pill and Agent panel]
```

The hook calls a short-lived `ledge.exe`, which writes one small file and exits. The running shell watches the folder with `ReadDirectoryChangesW`. **No port is opened and no service is added.** This follows the existing `--claude-statusline` pattern.

### 3.1 Code map
| File | Change |
|---|---|
| `shell/src/overlay.rs` | clipboard leaves `grows_from`; new Agents panel |
| `shell/src/views/clips.rs` | compact card layout |
| `shell/src/views/widgets.rs` | new `app_windows` and `preview` |
| `core/src/profiles.rs` (new) | map app id to profile, parse `Local State` |
| `platform/src/browsers.rs` (new) | find user data folders, watch for changes |
| `shell/src/views/settings.rs` | grouped navigation, search, new pages |
| `shell/src/views/agents.rs` (new) | agent list and setup cards |
| `core/src/config.rs`, `shell/src/views/bar.rs` | `Island::Clock`, migration |
| `shell/src/views/clock.rs` (new) | calendar card |
| `shell/src/main.rs` | `--agent-event <source>` |
| `core/src/agents.rs` | add `source`, `cwd`, `updated`; keep `Phase` |
| `core/src/agent_event.rs` (new) | parse each tool's payload |
| `core/src/hookcfg.rs` (new) | pure JSON merge and remove |
| `platform/src/detect.rs` (new) | find installed tools |
| `platform/src/agents.rs` | keep T3 reader; add folder watcher |
| `core/src/config.rs` | new settings, all safe by default |

## 4. UI, glass and motion

### 4.1 Floating clipboard
**Step 1 (tiny):** remove `What::Clips` from `grows_from`. It then uses the existing popover path, `layout::above(..)`.

**Step 2 (card):**
- Width 480 units (now 800), list at most 6 rows, preview opens with `Space`.
- Position: above the pill (default), screen centre, or near the text caret. Caret position is not available in every app, so fall back to above the pill.
- Search focused on open. `Enter` paste, `Ctrl+Enter` copy only, `Ctrl+1..9` paste that row, `Ctrl+P` keep, `Esc` close.
- Never cross screen edges. Test top and bottom bar, auto-hide, 100–200 % scaling, two monitors.

### 4.2 Glass
Use the existing `Glass` and its three backdrops.
- Floating cards: **live** backdrop, tint from `Look.tint`, 1 px rim, soft shadow.
- Fall back to **wallpaper** or **solid** as the current code does, and always solid when Windows transparency is off.
- Text contrast at least 4.5:1 in dark and light themes.
- Radius: card 22, row 14, button 10.

### 4.3 Motion
Use the existing `Motion` methods. No new timing constants in views.
| Moment | Use |
|---|---|
| Card opens | `popover()` pop-in from the pill |
| Card resizes (preview) | `follow()` / `panel()` |
| Selection ring | existing ring movement |
| Press | `feedback()` |
| Agent needs attention | one pulse, then a steady amber dot |

Reduced motion in Windows: short fades only.

### 4.4 Window previews
**Today:** fixed 230 × 170 cards, four per row, each with only the window title and a close button. Nothing says which browser profile a window is from.

**New layout**
```
╭──────────────────────────────────────────────────────────────╮
│ [icon] Google Chrome · 3 windows               [+ New] [✕ All]│
│                                                              │
│ (◉) Work · 2                           (◉) Personal · 1      │
│ ╭────────────────╮ ╭────────────────╮  ╭────────────────╮    │
│ │ Inquiry Service│ │ Ledge ideas  ✕│  │ WhatsApp Bus.. │    │
│ │ ▓▓▓ preview ▓▓▓│ │ ▓▓▓ preview ▓▓▓│  │ ▓▓▓ preview ▓▓▓│    │
│ ╰────────────────╯ ╰────────────────╯  ╰────────────────╯    │
╰──────────────────────────────────────────────────────────────╯
```
- **Header:** app icon, name, window count, New window, Close all (asks first).
- **Groups:** one per profile, with round picture, name and count. No group headers when there is only one profile.
- **Card:** 264 wide, preview 16:10, letterboxed so nothing is stretched. Title drops the " - Google Chrome" ending, two lines at most.
- **Close:** shown on hover or keyboard focus. Middle click also closes.
- **Active window:** 2 px accent ring. Each profile also gets a stable accent colour.
- **Minimised:** app icon with a "Minimised" label.
- **Many windows:** wrap to the screen width, then scroll. Over 8, offer a compact list.
- **Keys:** arrows, `Enter` switch, `Delete` close, `1`–`9` jump, `Esc`.
- **Feel:** opens after 250 ms hover, stays while the pointer travels from icon to card, one `popover()` for the panel, `feedback()` on press. Drag to move a window keeps working.

### 4.5 Browser profiles (Chrome, Edge, Brave)
**Identify.** Each window already has `aumid` in `Win` (`platform/src/wins.rs`). Chromium builds ids like `Chrome.UserData.Profile1`, which corresponds to the folder `Profile 1`. A plain `Chrome` id usually means the default profile. Confirm both on real machines with the `probe` example.

**Describe.** Read `Local State` in the user data folder:
| Browser | Folder under `%LOCALAPPDATA%` |
|---|---|
| Chrome | `Google\Chrome\User Data` |
| Edge | `Microsoft\Edge\User Data` |
| Brave | `BraveSoftware\Brave-Browser\User Data` |

Use `profile.info_cache.<folder>.name`. Picture order: `<folder>\Google Profile Picture.png`, then the `.ico` in the profile folder, then a coloured circle with the first letter.

```rust
pub struct Profile { pub folder: String, pub name: String, pub picture: Option<PathBuf> }
pub fn profile_of<'a>(aumid: &str, all: &'a [Profile]) -> Option<&'a Profile>;
```

**Show** the profile in preview groups, Alt+Tab cards, Start results, and as a small avatar badge on the bar icon. Settings option: *One icon per browser* (default) or *One icon per profile*.

**Rules.** Read only, on a worker thread, again only when the file changes. Keep name and picture only; never store or log the email. An unknown id or unreadable file falls back to today's look. Guest and incognito windows must be tested, never guessed.

### 4.6 Tabs are not windows
The panel lists **windows**. Listing the tabs inside a window needs a browser extension with native messaging, or UI Automation (heavier and fragile). Not in v1. If added later: optional extension, off by default, titles kept in memory only.

### 4.7 Settings redesign
The 11 existing pages stay, in groups, plus two new ones.
| Group | Pages |
|---|---|
| Appearance | Look, Bar, Home |
| Windows and apps | **Windows & previews** (new), Search, Keys |
| Smart | **Agents** (new), AI limits, Feeds, Alerts |
| System | General, Privacy, About |

- Search box on top: type "profile" and jump to that row, highlighted.
- Look and Windows pages show a live preview.
- Changes apply at once, with "Reset this page" and undo.
- Every row: title, one plain sentence, control. Advanced rows are folded.
- **Windows & previews:** preview size (S/M/L), hover delay, group by profile, profile badge, icon per profile, close button, compact list limit.
- **Agents:** detected tools, Connect/Disconnect, which events alert, 9Router.
- New strings need English and Polish (`core/src/pl.txt`).

### 4.8 Time and date: its own island
**Today:** date and time share the `Status` island with weather and quick settings.

**Change:** add `Island::Clock`. `Status` keeps weather, network, sound, battery, microphone and camera.
```
[ ⛅ 24° │ 📶 🔊 🔋 ]     [ 2:14 AM  ·  Sat 26 Dec ]
```
- Draggable like other islands, on by default, can be switched off with a note that the time will then be hidden.
- Click or `Enter` opens a calendar card: large clock, month view, the day's events, quick add, timer and focus.
- Move the calendar out of the home panel into this card, so there is one place for it.
- Options: 12/24 hour (default follows Windows), date format, week start (exists), seconds (off, since it repaints every second), up to 2 extra time zones such as Pakistan.
- Right click: copy date, date and time settings, island settings.
- Update on the minute boundary, and after sleep, time-zone change or manual clock change.
- **Migration:** configs without `clock` in `bar.order` get it next to `status`. Nothing else moves.
- Check narrow screens: the date hides first, then weather text. The time never hides.

### 4.9 Usability rules for every panel
| Area | Rule |
|---|---|
| States | every panel has loading, empty, error and permission-denied states with a next step |
| Destructive actions | undo, or ask first (close all, clear clipboard) |
| Targets | at least 32 × 32 units, gaps so close is not hit by mistake |
| Hover | never the only way; keyboard and right click do the same |
| `Esc` | closes the top layer only and returns focus |
| Placement | one panel at a time, always fully on screen |
| Consistency | same card, spacing (4/8/12/18), radius and type scale everywhere |

### 4.10 Accessibility
- Every control has a name, role and state for screen readers (extend `shell/src/uia.rs`).
- Full keyboard path with a visible focus ring, in a logical order.
- Colour is never the only signal: add an icon or word to approval, error and active states.
- Contrast 4.5:1 for text, 3:1 for icons and focus rings, on any wallpaper.
- Follow Windows high contrast, text size, reduced motion and transparency settings.
- Announce important changes once, not on every tick.
- Test with Narrator, keyboard only, 200 % scaling, English and Polish. Add right-to-left text (Urdu titles) to the clipboard, preview and notification tests.

### 4.11 Worth adding next
- Input language indicator (ENG / اردو) in `Status`, click to switch.
- Brightness indicator in the pill, like volume.
- Battery: low and charging colours, saver switch.

## 5. Agent Hub

### 5.1 Detection
Read-only, on start and when the Agents page opens. Look for files and folders. **Do not execute found programs.**
| Tool | Signals |
|---|---|
| Claude Code | `claude.exe` / `claude.cmd` on `PATH`, `%USERPROFILE%\.claude\` |
| OpenCode | `opencode` on `PATH`, `%USERPROFILE%\.config\opencode\` (respect `OPENCODE_CONFIG_DIR`) |
| Antigravity | `agy` on `PATH`, `%USERPROFILE%\.gemini\antigravity-cli\` |
| 9Router | global npm package `9router` and its `package.json` version |
| T3 Code | existing detection |

States: `NotFound`, `Found`, `Connected`, `NeedsRepair` (hook points to an old path). WSL installs are out of scope for v1. Paths must be verified on a real machine per tool.

### 5.2 Connecting
"Connect" shows the exact change first. On yes: back up, merge only our entries, write to a temp file, rename. "Disconnect" removes only our entries. If the file cannot be parsed, change nothing and show the snippet to copy.

| Tool | Where | Events |
|---|---|---|
| Claude Code | `~/.claude/settings.json` | `UserPromptSubmit`, `PostToolUse`, `PermissionRequest`, `Notification`, `Stop`, `SessionEnd` |
| OpenCode | new file `~/.config/opencode/plugins/ledge.js` | `session.status`, `permission.asked`, `permission.replied`, `question.asked`, `session.error` |
| Antigravity | `~/.gemini/config/hooks.json`, under a `ledge` key | `PreInvocation`, `PostToolUse`, `Stop` |

Notes:
- Claude `PermissionRequest`: exit 0 with no output, so the normal prompt stays.
- OpenCode: `session.idle` is deprecated, prefer `session.status`. The plugin must swallow every error.
- Antigravity runs hooks synchronously. Keep them fast and return `{}`. Do not register `PreToolUse`. "Needs approval" may not be detectable, so show only Working and Done there. Verify the payload and reply shape per version.
- Hook command must quote the path to `ledge.exe` and work from the shell each tool uses on Windows.

### 5.3 Event file
`%LOCALAPPDATA%\Ledge\agents\<source>-<hash(session)>.json`
```json
{"v":1,"source":"claude","session":"…","project":"my-app",
 "cwd":"C:\\dev\\my-app","phase":"approval","since":1798236000,
 "window":123456}
```
No prompts, replies, code, commands or tool arguments are stored.

### 5.4 State
| Event | Phase |
|---|---|
| prompt sent, tool finished, busy | `Working` |
| permission asked | `Approval` |
| question asked | `Question` |
| stop, idle | `Done` |
| error | `Failed` |
| session end | remove |

`Working` with no event for 30 minutes becomes `Idle`. Parent/child sessions show as one thread, as T3 threads do now.

### 5.5 Pill and panel
- Pill, by priority: needs approval, question, failed, working (count), done (8 s).
- Panel: rows grouped by project with tool icon, state, elapsed time.
- Click: focus the recorded window. The hook process walks its parent processes to find it. For tabbed terminals this may only reach the window, not the tab.
- Respect do-not-disturb and full-screen apps.

## 6. 9Router (optional, off by default)

### 6.1 Honest limits
- "Free" tiers change and have quotas. Nothing is guaranteed.
- Your code and prompts go to whichever provider the router picks.
- Some routes reuse subscription logins. That may break a provider's terms and risk the account. Show this warning.
- 9Router has had serious security flaws in 2026, including unauthenticated access and remote code execution.

### 6.2 Flow
1. Detect 9Router. If missing, show its official repository link only.
2. Require the latest release, and never below **0.5.6**. Recheck advisories before shipping.
3. Ask the user to confirm: dashboard password changed from the default, listening on `127.0.0.1` only, not exposed by a tunnel.
4. After consent, `GET http://127.0.0.1:20128/v1/models` with the user's router key.
5. The user picks a model. Offer OpenCode's own free models first if any are available.
6. Show the diff for `opencode.json`, then apply:
```json
{"provider":{"9router":{
  "npm":"@ai-sdk/openai-compatible",
  "options":{"baseURL":"http://127.0.0.1:20128/v1",
             "apiKey":"{env:NINEROUTER_KEY}"},
  "models":{"<chosen-model>":{}}}}}
```
Ledge never stores provider tokens. The router key stays in the user's environment. Claude Code is left on its own provider. "Disconnect" restores the previous config.

## 7. Overview and Ledge Agent

### 7.1 Overview panel
One place to see what is happening. Opens from the pill or a hotkey.
| Block | Shows |
|---|---|
| Now | running task, current step, **Stop** |
| Waiting for you | approvals and questions, oldest first |
| Agents | every detected agent: state, project, time |
| Computer | CPU, memory, network, apps using microphone or camera |
| Today | next event, timers, to-dos |
| History | what the agent did, result, which rule allowed it |

Empty blocks are hidden. It reads existing state and starts no new polling.

### 7.2 Can openSkydive be merged?
**Connect it, do not merge the source.** [openSkydive](https://github.com/ThinkFlowLab/openSkydive) is a Tauri app with a Python bridge and its own computer-use driver, under Apache-2.0, still alpha. Copying it in would end Ledge's single small native program. Apache-2.0 code may be used inside GPL-3.0 with its notices kept, but there is no need.

It already has an MCP server (`openskydive --mcp`, stdio) with `run_task`, `set_mode`, `task_status`, `stop` (hand off) and `begin`, `observe`, `act`, `finish` (drive). Ledge Agent is an MCP client and uses **hand off** only. `act` takes Python code, so v1 does not expose it.

- The user installs openSkydive and turns on MCP in its privacy settings. Ledge detects it, nothing more.
- Its own overlay, Allow/Skip, mouse pause and `Esc Esc` stay.
- The mode named in `run_task` is not limited by its `set_mode` protection. So Ledge takes the mode only from the user's setting, **never from model output**.
- In Ask mode, Ledge asks before every `run_task`. Keep openSkydive's "Ask before" options on. Its per-step checks are its own, so for this tool "every command asks" means every task, not every click.
- Disconnecting ends the running task.

### 7.3 Parts
```mermaid
flowchart LR
  U[User types or speaks] --> A[ledge-agent.exe]
  M[Model: API, Ollama or 9Router] <--> A
  A --> P{Policy}
  P -->|allow| T[Typed tools]
  P -->|ask| S[Ledge shell: approval card]
  S -->|yes| T
  P -->|deny| L[Log]
  T --> O[openSkydive over MCP]
```
`core/src/policy.rs` is pure and tested: `decide(tool, args, mode, grants) -> Allow | Ask | Deny`. The model proposes; only policy and the user decide. Tasks start only from the user. There are no schedules or background triggers.

### 7.4 Tools
| Tool | Risk |
|---|---|
| list windows, system info, search file names | read |
| open an installed app, focus a window, open a folder | low |
| open an `https` link, set volume or brightness, timer, to-do | low |
| read a file or the clipboard | private |
| write or move a file (approved folders only) | change |
| `run_command`: program plus argument list, no shell string | change |
| desktop task through openSkydive | change |

Each tool has its own switch, off until enabled, except read and low ones. Unknown tools are denied.

### 7.5 Modes
| | **Ask** (default) | **Full** |
|---|---|---|
| Every tool call | asks, with the exact program, arguments and folder | runs if enabled and inside approved folders |
| Delete, send, pay, install, admin rights | asks, or denied | **still asks** |
| Duration | until changed | 30 minutes, then back to Ask |
| Sign | normal | red dot on the pill with countdown |

Approval buttons: **Allow once**, **Allow this exact command for this session**, **Deny**. No answer means deny.

"Full" is not "anything". Scripts and shells (`powershell`, `cmd`, `python`, `node`) can do anything, so they ask in both modes. Ledge Agent never runs elevated.

### 7.6 Safety
- Text from web pages, files, screen and clipboard is data, never an instruction. After reading such content, changing tools ask again, even in Full.
- An agent that controls the mouse could click its own Allow. Approval cards ignore injected input and UI Automation invoke while a desktop task runs, and openSkydive is paused while one is open. This must be tested.
- Accessibility tools also use those inputs. Offer Windows Hello as a second way to approve.
- The agent cannot change its mode, grants, policy file or log.
- Global stop: `Esc Esc` and a Stop button, which also kills child processes (Windows Job Object).
- API keys go in Windows Credential Manager. Logs redact keys and are cleared by the user.
- A program running as the same Windows user can bypass all this. The policy limits the agent, not malware.

### 7.7 Build order
1. Overview panel with existing data.
2. Policy engine and tests, no model yet.
3. Read and low-risk tools, Ask mode.
4. File and command tools, then Full mode.
5. openSkydive connection.
6. Optional: `ledge-agent --mcp`, so Claude Code and OpenCode use the same tools under the same policy.

## 8. Recents
- Start: group recent files as Today / Yesterday / Earlier, allow pin and drag out.
- "Recently closed apps": keep app ids and times in memory only; click reopens the app (not its old state).
- Agent sessions appear as recent projects, with "Open folder".
- One switch clears and disables all of it.

## 9. Security

| Threat | Control |
|---|---|
| Fake or huge event files | 16 KB cap, at most 100 files, strict parsing, no panics |
| Path traversal through session id | file name is a hash |
| Text used as a command or link | event strings are display only; strip control and bidi characters |
| Damaging a user's config | consent, diff, backup, atomic write, remove only own entries |
| Secrets leaking | store no content or keys; never log payloads |
| Fake window handle | check the handle exists and belongs to a known terminal or editor |
| Malicious binary on `PATH` | detection never runs it |
| Profile file holds personal data | read name and picture only, never log or store email; decode pictures with size limits |
| Router abuse | loopback only, minimum version, password check |
| Hook breaks the agent | always exit 0, return fast, silent on failure |

Any process running as the same user can write event files. So events are untrusted and can never trigger an action by themselves.

The update check compares a SHA-256 from GitHub but releases are not signed (upstream says so). Signing is a good separate task.

## 10. Performance budgets (targets, to be measured)
| Metric | Target |
|---|---|
| Win+V to first frame | < 50 ms |
| Hook process, start to exit | < 50 ms |
| Event to pill update | < 200 ms |
| Extra private memory | < 3 MB |
| Extra idle CPU | 0 (folder watch, no polling) |
| Animation | screen refresh rate, by compositor |

Upstream's README baseline: 25 MB private memory on one 1080p screen, 0.4–0.9 % of one core at rest. Measure before and after.

## 11. Testing
- `core`: parser fixtures for each tool, bad input, state changes, config merge/remove round trips (comments and unknown keys must survive or the file is left alone).
- `core`: app id to profile mapping (default, numbered, unknown), broken `Local State`.
- Manual: Chrome, Edge and Brave with 1, 2 and 5 profiles; rename a profile while running.
- `shell`: `ledge --render clips out.png` in dark, light, Polish; add `agents` view.
- Manual: two monitors, top/bottom bar, auto-hide, full screen, `--try` mode, uninstall leaves no hooks behind.
- `cargo fmt`, `cargo clippy`, `cargo test` on every change.

### 11.1 Structure that keeps bugs contained
- One direction of flow, as now: event → state → repaint. Views never read files or call Windows.
- Each new source (profiles, agents, clock zones) is its own module returning `Option`; failure hides that part only.
- Slow work stays on worker threads. No blocking call on the UI loop.
- Parsers accept any bytes without panic; extend `core/tests/garbage.rs`.
- No `unwrap` on outside data.
- Config has defaults for every new key, so old and new versions can read each other's file.
- Each new feature has its own switch.
- Crashes keep using the guard: the taskbar returns.

### 11.2 Definition of done for each PR
1. `cargo fmt`, `clippy -D warnings`, `cargo test` pass.
2. Rendered in dark and light, 100 % and 200 %.
3. Keyboard only and Narrator checked.
4. Two monitors, auto-hide, full-screen app, sleep and resume, Explorer restart checked.
5. Memory and idle CPU measured against the last release.
6. Run for a full working day with no crash or leak.

No plan can promise zero bugs. These gates are how they get caught before release.

## 12. Delivery plan
| PR | Content | Done when |
|---|---|---|
| 1 | Floating clipboard (4.1 step 1) | pill size unchanged on Win+V |
| 2 | Browser profile name and picture (4.5) | every window shows the right profile |
| 3 | New window previews (4.4) | mouse and keys work, two monitors |
| 4 | Compact clipboard card | all keys work at every scale |
| 5 | Settings redesign (4.7) | every old setting still reachable |
| 6 | Event model, `--agent-event`, watcher | fixture events show in the pill |
| 7 | Claude Code connect/disconnect | Working, Approval, Done |
| 8 | OpenCode plugin | same on OpenCode |
| 9 | Antigravity | Working and Done |
| 10 | 9Router helper | consent, config, restore work |
| 11 | Recents | switch clears everything |
| 12 | Clock island and calendar card (4.8), after PR 3 | old configs migrate, time stays right after sleep |
| 13 | Language, brightness, battery (4.11) | each passes 11.2 |
| 14 | Overview panel (7.1) | states match reality |
| 15 | Policy engine and Ask mode (7.3 to 7.5) | nothing runs without approval in tests |
| 16 | Full mode and safety tests (7.6) | injected clicks cannot approve |
| 17 | openSkydive connection (7.2) | run, status, stop work |

Accessibility and usability rules (4.9, 4.10) apply to every PR, not a later one.

Keep PRs small. Discuss PR 3, 5 and 6 onwards with the maintainer in an issue first. A distributed fork must stay GPL-3.0.

## 13. Open questions
1. Upstream contribution or your own fork?
2. Is 9Router wanted upstream? It could stay fork-only.
3. Do you need WSL agents in v1?

## 14. Sources to recheck while building
- Claude Code hooks: https://code.claude.com/docs/en/hooks-guide
- OpenCode plugins: https://opencode.ai/en/docs/plugins
- Antigravity hooks (third-party summary): https://github.com/Ar9av/agent-manual/tree/main/tools/google-antigravity
- 9Router: https://github.com/decolua/9router
- openSkydive MCP: https://github.com/ThinkFlowLab/openSkydive/blob/main/docs/mcp.md
- 9Router advisories: https://github.com/advisories/GHSA-7f4f-856q-69wc , https://advisories.gitlab.com/npm/9router/CVE-2026-46339/
