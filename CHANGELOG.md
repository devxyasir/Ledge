# Changes

What is under a version here becomes the text of its release, and what the program shows before it updates. So it is written for
those who use Ledge: what they will notice, in plain words.

## 0.13.0

### New

- Runner game with our fox, day and night, high score.
- Bubble Shooter with 20 levels, wall bounce aim, swap, 3 stars and lives.

## 0.12.0

### New

- Games hub with Tic Tac Toe and Sudoku, shared lives, safe saves, glass window with desktop blur, Lite quality.
- Wi-Fi panel like the original menu: connect, password, auto-connect, forget, properties, right-click menu.
- Bluetooth pair, connect, remove and battery. Airplane, Hotspot, VPN and Project tiles.

## 0.11.1

### Changed

- Seasons optimized for CPU and memory with the same art: fewer wakeups and repaints, wind on layers, particle counts by logical area, capped paint scale, reused debris.

## 0.11.0

### Changed

- Seasons art upgraded to semi-realistic: shaded snow with cursor trail and refill, thousands of grass blades bending from the cursor, real-petal flowers and flapping butterfly, soft sun bloom, glowing fireflies, sand and pebbles, veined tumbling leaves and scattering piles. Lite quality option for weak PCs.

## 0.10.0

### New

- Seasons: Normal, Spring, Summer, Autumn, Winter and Auto by weather and date with hemisphere. Falling snow, petals, sun glow and fireflies, autumn leaves, corner piles, bar island caps and soft tints. Click-through overlay per monitor, compositor animation, pauses on fullscreen, battery saver, lock and display off.

## 0.9.0

### New

- Preview thumbnails stay synced: minimised windows show their last real frame, hover shows instantly.
- Assistant presence states, streaming replies, conversation memory and opt-in quick actions.
- AI limits proper detection for Claude Code, Codex, OpenCode and Antigravity with refresh.
- Built-in Node.js and Python install through winget or portable download, with fail protection.

## 0.8.1

### Fixed

- Windows screenshot toolbar is no longer hidden under the bar; Ledge ducks while snipping.
- Recent file cards use proper theme colours instead of full white.
- Model provider and voice pickers show full names, wrapped, never cut off.
- Voice preview uses the selected voice and engine, with health checks, error log and Windows voice fallback.

## 0.8.0

### New

- Voice preview and speech test. Install buttons with download progress, cancel, retry and rollback for whisper models, Kokoro, 9Router and coding agents.
- AI limits shows Claude Code, Codex and OpenCode stats on hover. Connected agent CLIs can be the assistant brain.
- Screen agent: live Seeing, Thinking, Acting narration, approval cards, stop switch and audit log.
- Show-desktop corner fixed from real logs: manual minimise and restore is primary. Profile name chips fit inside preview cards.
- Settings scrollbar spacing and section polish.

## 0.7.0

### New

- Everything in 0.6.0, finished against the engineering design: agent hub with per-session events and pill priority, 9Router toggle that starts its server and fetches models, browser profile names with drag-to-reorder previews that stay open, Settings Windows & previews and Agents pages with search synonyms, scrollbar and update buttons, clock as its own island, recents pin/closed apps/agent projects.
- Language Auto detect with STT, TTS and voice pickers.
- Show-desktop corner works in try mode above the Windows taskbar, smaller line, test button and click log.
- Tray pin icons, per-screen apps, floating panels, per-player media controls, per-app volume, icon size, middle-click close, disk busy, Windows accent, HDR brightness.
- New banner. No black band behind the bar.
- Show-desktop corner: windows are now put away and brought back by Ledge itself and verified one by one, because the Windows shell call reported success and did nothing while the taskbar was hidden. A double press inside 600 ms no longer undoes itself.
- Browser profile chips on preview cards fit their header: a long name ellipsises inside its pill on a small card instead of covering the icon, the title or the close button, and the chip always shows when the profile is known.
- Screen agent (Settings, AI agent, off by default): a task looks at the screen when the chosen model can see images, narrates seeing, thinking, acting and done live in the assistant panel (aloud if asked), and acts one typed step at a time through the same Ask/Full permissions, with a step limit, a Stop button and an audit log. Deleting, sending, paying and installing are never allowed; a model that cannot see images plans from your words and the open windows and says so.

## 0.6.0

### New

- Coding agents: OpenCode and Antigravity Connect and Disconnect with diff preview, backup and remove-only-ours. Claude Code unchanged.
- 9Router is a toggle in Settings, Agents: on shows install options when it is missing (official link and a copyable command; Ledge never installs it), asks the consent checklist the first time, then starts it on 127.0.0.1 and lists its usable models for the config diff, apply and restore. Off stops only the server Ledge started and puts back the previous config. Off by default. OpenCode shows detected or not, with its version and path, or the official install page.
- Browser profiles: Chrome, Edge and Brave profile name and picture on preview cards, Alt+Tab and the bar icon badge.
- Settings search, grouped pages and a live bar preview.
- Calendar card from the clock: month view, events, timer, stopwatch, world clock, focus and notifications summary. Old clock configs migrate.
- The clock is its own island, next to the status island: drag it where you like, or switch it off in Settings, Bar (the time then hides). A click opens the calendar card; right-click copies the date or opens date and time settings. Settings, General has the date format and up to 2 extra time zones. On a narrow screen the date hides first, then the weather degrees; the time stays.
- Recent files grouped Today, Yesterday and Earlier. Right-click a card to pin it: pinned files stand first and survive clearing the list. Drag a card out to the desktop or another program to copy the file there. Recently closed apps and agent projects stand below them in Start, and one switch in Settings, Search clears and stops all of it.
- Signing: once a minisign public key is embedded, the updater rejects unsigned or wrongly signed releases. Steps in docs/SIGNING.md.
- Assistant language can be Auto (the new default): it follows how you write and speak, in English, Roman Urdu, Urdu or Hindi. Settings also has pickers for the speech-to-text engine (provider or whisper.cpp tiny, base or small), the text-to-speech engine (Windows voice or Kokoro-82M) and the Windows voice by name; the command fields under them stay editable.
- The show-desktop corner is smaller, and it stays in the corner, clickable, even when the bar hides itself. Settings, under Bar, has a Test show desktop button.
- Background icons can be pinned to the bar: Pin icons in quick settings, or Settings, Bar, Tray icons. Pinned icons stand in the status island and a click or right-click goes to the program.
- Settings, Bar: only open apps on this screen (each bar shows the apps with windows on its screen; pinned apps stay everywhere), and floating panels that stand beside the bar while the islands keep their place.
- Every music player keeps its own previous, pause and next: in quick settings, and for the other players in the home panel. Quick settings also shows each app's volume slider.
- Long panels have a visible scrollbar on the right edge: drag the thumb, click the track to turn a page, or hold the small arrows at the ends. PageUp, PageDown, Home and End work there too.

### Fixed

- No black band behind the bar when installed: the overlay is transparent glass islands only, the space for the bar is reserved by its own invisible strip on the chosen edge, and the islands' shadow no longer merges into a dark strip along the edge. In trial mode the bar stands on the chosen edge only.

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
