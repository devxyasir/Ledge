# Changes

What is under a version here becomes the text of its release, and what the program shows before it updates. So it is written for
those who use Ledge: what they will notice, in plain words.

## 0.6.0

### New

- Coding agents: OpenCode and Antigravity Connect and Disconnect with diff preview, backup and remove-only-ours. Claude Code unchanged.
- 9Router full flow: detect, version check, consent, model list, config diff, apply and restore. Off by default.
- Browser profiles: Chrome, Edge and Brave profile name and picture on preview cards, Alt+Tab and the bar icon badge.
- Settings search, grouped pages and a live bar preview.
- Calendar card from the clock: month view, events, timer, stopwatch, world clock, focus and notifications summary. Old clock configs migrate.
- Recent files grouped Today, Yesterday and Earlier.
- Signing: once a minisign public key is embedded, the updater rejects unsigned or wrongly signed releases. Steps in docs/SIGNING.md.

## 0.5.1

### Fixed

- The show-desktop corner works on press, starts COM properly, and falls back to minimising and restoring windows itself if the shell refuses.
- The agent works with no model and no key for local commands, in English and Roman Urdu: open Chrome, Chrome kholo, desktop dikhao, volume 40, 10 minute timer.
- Clear recent files button in Settings. OpenCode and Antigravity rows in the coding agents section.

## 0.5.0

### New

- Ledge is the new name. It is a under the GPL-3.0 licence.
- Window previews are clear now: bigger named cards that stay in place, the window in front is marked, minimised windows say so, and browser windows carry their browser name.
- A thin line in the far corner shows the desktop, like the Windows taskbar. Click again to bring everything back. It has a tooltip, keyboard focus and a screen reader name, hides with the bar, and can be switched off in Settings.
- An assistant inside Ledge, with a model you choose: DeepSeek, OpenAI, OpenRouter, a local Ollama, or your own endpoint. The key stays in the Windows credential store. It asks before it acts; deleting, sending, paying and installing are never allowed.
- Voice: tap to talk, wake word, or always listening, with a separate microphone switch. English, Roman Urdu, Urdu and Hindi, for listening and replies. Replies can be spoken aloud. Local whisper.cpp and Kokoro models can do the listening and speaking on this PC.
- The agent is part of Ledge itself, one program: Ask mode first, Full mode, typed tools only, file and command tools behind switches and approved folders, no free shell.
- Recent files are clear cards with their folder. Win+V is its own floating card and the bar keeps its size.
- Updates come from devxyasir/Ledge. Notify and install on click, install automatically when idle, or off. About shows the version, last check, release notes, and the developer.

## 0.4.1

### Fixed

- Maximized windows end where the bar begins. The space for the bar was not kept before, so it covered their edge.
- Pinned programs like Steam and Proton VPN have their icon back, and open with a click.
- Icons of programs in the background stay in the list. Some of them, Proton VPN for one, were gone after a moment.
- Windows of programs that run as administrator come back when you click them on the bar.
- Pins keep the order they have on the Windows taskbar, also when some of the programs are open already.
- Ledge no longer closes right after its start on some versions of Windows when there are a few notifications.
- The bar no longer waits for the Windows taskbar to answer. That could make it hang, most of all on older versions of Windows 11.
- Events that repeat every month show all their dates, and "the second Tuesday" or "the last working day" are understood.

### Better

- Win+B goes to the icons of programs in the background. The arrow keys move between them, and Shift+F10 or the menu key opens their
  menu.

Most of this comes from people who found the cause or sent the fix. Thank you @sakazux, @sh-ayu, @pyrosensei, @pabloescobar-reborn,
@sivasaiboggu and @MortezaFp!

## 0.4.0

### New

- Win+V opens what you copied: texts, links, colours, files, and pictures large enough to see. Type to search, and Enter puts it
  right where you were typing. What you need often can be kept for good.
- A screenshot flies into the pill and waits there for a few seconds. Drag it into a chat or a folder, or point at it for a closer
  look and draw on it. It goes away by itself and stays in the list. If you would rather not see it, there is a switch under
  *Settings → Notifications*.
- Everything in the list can be dragged out into any program.

### Better

- The bar no longer comes out over a game or a video in full screen when the pointer gets to the edge of the screen.

## 0.3.1

### Better

- A program started from Start, from search or from the bar has the keyboard at once. Before, you often had to click into it first,
  most of all with browsers.

## 0.3.0

### New

- The menu of an app in Start and in search opens the location of its file, and uninstalls it after a question. Apps from the Store
  also have a way to their settings there.
- The menu of an app on the bar opens the location of its file too.

### Better

- Menus over a panel are frosted, so that the text under them no longer shines through.

## 0.2.0

The first version to download, and the first that can replace itself with the next one.

### New

- Ledge looks for new versions. The pill says when there is one, a click shows what is new, and one more click brings it. If the
  new version does not start, the old one takes its place again.
- Windows can be moved by dragging their preview out of the bar, also to another screen.
- The agents of T3 Code can speak up in the pill when they need an answer. It is off until you switch it on under Notifications.
- Apps found by searching can be pinned to Start.

### Better

- Alt+Tab lays windows out wider than tall, so two or three of them are next to each other.
- A bar that hides comes back faster, and spreads out from where the pointer is.
- AI limits take less room: small rings on the bar, everything else after a click.
