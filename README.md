<p align="center"><img src="docs/images/banner.webp" width="100%" alt="The Ledge bar over three wallpapers: its glass takes their colours while the pill shows music, a message and the volume"></p>
<h1 align="center">Ledge</h1>
<p align="center">A shell for Windows 11: a floating bar of glass islands, one pill that grows into whatever you need, and an assistant you control.</p>

![Dark theme: quick settings, home panel and Start above the bar](docs/images/dark.jpg)

Ledge stands in for the taskbar, the Start menu, Alt+Tab and the quick settings. It is a single native program
written in Rust and drawn by the same compositor Windows itself uses. There is no browser engine inside it, no
background service and no account to make.

> **State: early.** Ledge is a young fork and has been used on very few computers so far. `ledge.exe --try`
> starts it next to the normal taskbar and changes nothing, which is the safe way to look at it first.

## What it does

**The bar** is a row of glass islands, one per thing: your apps, the clock and date, weather and status, memory, processor, disks,
network, AI plan limits, GitHub activity, screen time and the wallpaper. Islands and apps can be dragged into a
different order. Icons grow as the pointer nears them, a program that wants your attention turns amber, and the
whole bar sits in the middle of every screen, at the bottom or the top. It can also hide itself, either always or
only while a window reaches it; touching the edge of the screen brings it out from under the pointer.

**Window previews you can tell apart.** Pointing at an app shows its windows as larger named cards. The cards keep
the order the windows were opened in, so they do not swap places while you look. Each card is named by the part of
the title that differs — “Inbox (3)”, not “Inbox (3) – Google Chrome” four times over — and carries the app icon.
The window in front is ringed and labelled, and minimised windows say so instead of showing identical icons. A
preview can be dragged to where its window should go, even onto another screen. Alt+Tab uses the same clear names.

**Show desktop corner.** At the far right of the bar's edge, on every screen, sits a thin line like the one on the
Windows taskbar: about 2 px to see, about 8 px to click, reaching into the very corner. A click shows the
desktop through the Windows shell's own call; a second click brings everything back. It brightens under the
pointer, has a tooltip, can be reached with the keyboard, is named for screen readers, and stays in the corner
even when the bar hides itself. Only a full-screen app takes it away, and it can be switched off in
*Settings → Bar*, where a Test show desktop button does the same thing.

**It answers to the touch.** Icons give way when pressed and hop when they open something, until its window is
there. Buttons light up from the point of the click and islands rise to meet the pointer. There is a calm style
without the bounces, and three speeds.

**The pill** in the middle shows what matters right now: the music with a live sound wave, a running timer, the
next event, a notification, a volume change, a microphone or camera in use, a login code to copy. Clicking it
opens the home panel:

- player with seeking, timer and focus mode;
- stash: the last things you copied, and files you dropped on the pill, ready to be dragged out again into any program;
- to-do list, notifications and calendar. “Dentist at 3 pm tomorrow” is enough to add an event.

**What you copied** opens with <kbd>Win</kbd>+<kbd>V</kbd>: texts, links, colours, files, and pictures you can
actually see. Type to search, use the arrows to choose, and <kbd>Enter</kbd> puts it right where you were typing.
Things you use often can be kept for good.

**A screenshot** flies into the pill and waits there for a few seconds. Drag it straight into a chat or a folder,
or point at it for a closer look and draw on it. If you do nothing, it goes away by itself, and stays in the list
if you need it later.

![The clipboard list and a screenshot in the pill](docs/images/clipboard.jpg)

**Start and search** open with the Windows key: apps, Steam games, settings, files, sums, a few words with a
meaning of their own (`timer 10`, `yt lo-fi`, `gh rust`), and the web. Below them, your **recent files** are shown
as clear cards — name, the folder each one lives in, and its icon — grouped Today, Yesterday and Earlier, so the
file you want is easy to spot. Right-click a card to pin it (pinned files stand first and survive clearing the
list), or drag it out to the desktop or another program. Recently closed apps and the projects your coding
agents work in stand below, with an Open folder button; one switch in Settings clears and stops all of it. A right
click on an app pins it, runs it as administrator, shows where its file is, or uninstalls it.

**Alt+Tab** shows live windows. Type to filter, press a number to jump, Delete to close.

**AI plan limits** of all your accounts are one small mark on the bar, a ring for each that empties as the plan is
used, quiet until little is left. A click shows how much of every limit is left, when it starts over, and whether
it will last at this pace. The numbers come from what other programs keep on your computer: T3 Code (every
account you use in it), Claude Code, Codex, or [any file or address of your own](#limits-from-anywhere).

**Agents.** If you let several of them work in T3 Code, the pill can tell you when one is done, has a question or
needs your permission, and a click opens that thread. Off until you switch it on under *Notifications*.

**Quick settings** hold Wi-Fi, Bluetooth, sound output, a volume for every app, brightness (external monitors
too), power mode, colour picker, night light, and the icons other programs keep in the notification area.

![Light theme: weather, home panel and Start](docs/images/light.jpg)

Colours follow the wallpaper. There is a dark and a light theme, English and Polish, keyboard control everywhere,
names and values for screen readers, and no movement when Windows is told to show no animations.

| Keys | |
|---|---|
| <kbd>Win</kbd> | Start and search |
| <kbd>Win</kbd>+<kbd>1</kbd>…<kbd>9</kbd> | that app on the bar; with <kbd>Shift</kbd> a new window |
| <kbd>Win</kbd>+<kbd>A</kbd> | quick settings |
| <kbd>Win</kbd>+<kbd>B</kbd> | focus the first notification-area icon in quick settings. Use the arrows to choose one and <kbd>Shift</kbd>+<kbd>F10</kbd> or the Menu key to open its menu |
| <kbd>Win</kbd>+<kbd>V</kbd> | what you copied; <kbd>Ctrl</kbd>+<kbd>Enter</kbd> copies it without pasting, <kbd>Ctrl</kbd>+<kbd>P</kbd> keeps it, <kbd>Ctrl</kbd>+<kbd>Tab</kbd> shows only pictures, texts or files |
| <kbd>Alt</kbd>+<kbd>Tab</kbd> | windows |
| middle click on an app | new window; in Settings → Bar it can close the app instead |
| drag a window's preview | move the window there, also to another screen; <kbd>Esc</kbd> puts it back |
| right click | menu; <kbd>Shift</kbd>+right click on a notification-area icon ends its program |
| <kbd>PageUp</kbd> / <kbd>PageDown</kbd>, <kbd>Home</kbd> / <kbd>End</kbd> | page through a long panel, or jump to its top or bottom (Home/End while writing need <kbd>Ctrl</kbd> too). The scrollbar on its right edge drags, pages on a track click, and steps on its end arrows |

Each of these can be handed back to Windows in the settings.

To show the bar on the main monitor alone, turn off *Settings → Bar → On every screen*.

## The assistant

Ledge has a built-in assistant, and it is off until you switch it on. Nothing is sent anywhere while it is off.

**Your model, your key.** In *Settings → AI agent* you choose the provider: DeepSeek, OpenAI, OpenRouter, a local
Ollama, or your own endpoint with your own model name. The API key is kept in the Windows credential store, never
in the settings file, and a named environment variable can stand in for it. Endpoints must be `https://`, or
`http://` on this PC only, so a key is never sent in the clear.

**Chat with approvals.** The assistant panel is a friendly chat with a clear status line: whether the microphone
is listening, and whether it asks first or runs in full mode. When the model wants to do something — open an app,
bring a window to the front, open an https link, start a timer, show the desktop — an approval card shows the
exact action and waits for your yes in Ask mode. Deleting, sending, paying, installing and running commands are
never allowed, in either mode. Text the model reads from windows, files or the web is treated as data, never as
instructions.

**Voice, your way.** Listening is a setting, not a surprise: off, tap to talk, a wake word, or always listening,
with a separate microphone switch that closes the mic at once whatever the mode says. Sensitivity and the pause
that ends a command are adjustable. Speech is turned into text by your provider, so voice needs a provider that
offers that (OpenAI or a custom endpoint; DeepSeek, for example, does not). In wake-word and always modes, speech
is sent to that provider to be written down; tap-to-talk sends only what you record. Nothing is stored on this PC.

**One program, agent inside.** The agent is part of Ledge itself, built around a policy engine: typed tools
only, no free shell. It can list windows, show system information, search file names, open apps and folders,
set volume and brightness, keep a list, and, only when you switch them on, use files inside approved folders
and run one program with arguments. In **Ask mode** (the default) every tool call waits for your yes to the
exact action. In **Full mode** enabled tools run; shells and scripts still ask. Deleting, sending, paying
and installing are denied outright.

**Voice in your language.** English, Roman Urdu, Urdu and Hindi, for listening and replies, and replies can
be spoken aloud. Small fast local models can do it all on this PC: whisper.cpp small multilingual for
listening and Kokoro-82M for speaking; without them, the provider listens and the Windows voice speaks.

## Your taskbar always comes back

Replacing a part of the system is only acceptable if it can never leave you without one.

- What the taskbar was like is written down **before** it is hidden.
- A second, tiny process waits for the first. When Ledge quits, crashes or is killed, even together with its
  process tree, that one puts the taskbar back. After a crash it also starts Ledge again, unless it had been
  running for less than a minute.
- No system file is touched, nothing is injected into other programs, no administrator rights are needed.
- If all else fails: `ledge.exe --restore`.

## Getting it

Download `ledge.exe` from the [latest release](https://github.com/devxyasir/Ledge/releases/latest). It is one file:

```
ledge.exe --try        beside the Windows taskbar, no keys taken
ledge.exe              the real thing
ledge.exe --install    copies it to your programs, with a shortcut
```

The file is not signed yet, so Windows may warn about it the first time. To build it yourself, get
[Rust](https://rustup.rs) and the Visual Studio C++ build tools, and run `cargo build --release`; the program is
then in `target\release`.

`--quit` ends it, and `--uninstall` (or *Installed apps* in Windows) removes it. Settings, to-dos and the rest
live in a folder under `%LOCALAPPDATA%`; `config.toml` there can be edited by hand.

Needs Windows 11 on x64.

**Updates** come from inside, from this repository. When there is a new version, the pill says so; a click shows
what is new, and *Update now* brings it. The downloaded file must match the SHA-256 sum GitHub keeps for it and
must answer `--version` with the version it was announced as before anything is replaced. Ledge is back within a
second or two, with a running timer still running. If the new version does not start, the old one takes its place
again and says what happened. Nothing is installed without that click, and *Settings → About* has a switch to stop
looking.

## What it costs

The interface sleeps between events, and the compositor moves things at the refresh rate of each screen without
it. Processor time at rest comes from reading the load for the islands every two seconds, and from the sound wave
while music plays. The assistant costs nothing while it is off: no model is contacted and the microphone stays
closed.

## Privacy

There is no telemetry and no account. One thing is on from the start, and can be switched off under
*Settings → About*: a few times a day Ledge asks GitHub whether there is a new version. GitHub sees what it sees
of every visitor, an address and the name of the program. Everything else talks to the network only once you
switch it on:

| | |
|---|---|
| New versions | nothing about you or your computer, to [GitHub](https://github.com/devxyasir/Ledge/releases) |
| Weather | what you type to find your town, then its coordinates, to [Open-Meteo](https://open-meteo.com) |
| GitHub activity | your public contributions page, once you enter a user name |
| Calendars | the `.ics` addresses you add |
| AI plan limits | the `https://` addresses you add, if any |
| Assistant | only what you type or say to it, only to the provider and endpoint you chose, only while it is switched on |

Login codes are found by looking at notifications on your computer, and stay there. The clipboard list, pictures
included, is a folder on your computer and nothing else. It can be switched off, and leaves out what password
managers mark as private. AI plan limits come from files T3 Code and Codex keep on your computer and from the
status line of Claude Code, which you can connect in the settings; Ledge never signs in anywhere for them. The
pictures of people in notifications come from the list of notifications Windows keeps. Your assistant API key
lives in the Windows credential store, and the conversation itself is kept in memory only.

## Limits from anywhere

*Settings → AI agent → Something else* takes the path of a JSON file or an `https://` address. Whatever can write
this can put a limit on the bar:

```json
{
  "name": "Budget",
  "windows": [{ "label": "Tokens", "used": 40, "of": 200, "resets_at": "2027-02-01", "minutes": 43200 }]
}
```

`used` is a percentage unless there is an `of`. `resets_at` is a date or Unix seconds, `minutes` is how long the
limit runs; both may be left out. For several accounts, give a list of these, or `{"accounts": [...]}`. The file
is read again every few minutes.

## Known limits

- Virtual desktops and Win+Tab stay with Windows.
- Night light and casting have no public interface, so those tiles open the page Windows has for them.
- While a program that runs as administrator is in front, Windows keeps its keys from normal programs, so the
  Windows key and Alt+Tab behave as usual there.
- The assistant and voice are new and experimental. Voice needs a provider that turns speech into text, and the
  separate agent program is being built in steps: Ask mode with read and low-risk tools first.
- Some parts have only been tested with made-up data, because the computer they were written on does not have the
  hardware: battery, laptop brightness, joining a Wi-Fi network.
- Not tried at all: touch screens, input method editors, games in exclusive full screen, ARM64.

## The code

| | |
|---|---|
| [`crates/motion`](crates/motion) | springs that can be interrupted at any moment |
| [`crates/shapes`](crates/shapes) | colours, palettes from a wallpaper, rectangles |
| [`crates/compose`](crates/compose) | glass, shadows, text and springs on the Windows compositor |
| [`crates/core`](crates/core) | everything decided without asking Windows, including the agent policy; fully unit-tested |
| [`crates/platform`](crates/platform) | windows, sound, media, notifications, network, taskbar, microphone, credential store |
| [`crates/shell`](crates/shell) | the program |
| [`crates/agent`](crates/agent) | the separate, optional agent program |

[docs/DESIGN.md](docs/DESIGN.md) explains how it works and why. [CONTRIBUTING.md](CONTRIBUTING.md) says how to
change it.

## Developer

Ledge is developed by **Yasir** ([devxyasir](https://github.com/devxyasir)) — AI engineer working on agent systems
and AI security.

- GitHub: [github.com/devxyasir](https://github.com/devxyasir)
- Portfolio: [devxyasir.com](https://devxyasir.com)
- This project: [github.com/devxyasir/Ledge](https://github.com/devxyasir/Ledge)

## Licence

The program is free software under the [GNU GPL, version 3](LICENSE). `motion`, `shapes` and `compose`
can be used in anything, under MIT or Apache 2.0. Weather data by [Open-Meteo](https://open-meteo.com), CC BY 4.0.

Ledge is an independent project, not affiliated with or endorsed by Microsoft. Windows is a trademark of Microsoft.
