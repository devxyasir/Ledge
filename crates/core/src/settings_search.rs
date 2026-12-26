//! Searching the settings: a catalogue of every setting's label and the page
//! it lives on, and the pure filter the settings search box uses. Labels are
//! the English source strings, so the shell can show them through `tr` and a
//! Polish query matches the Polish label too.
use crate::i18n::tr;

/// One setting that search can find. `page` is the shell's page key:
/// look, bar, seasons, home, windows, search, keys, agents, ai, feeds, alerts,
/// general, privacy, about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entry {
    pub label: &'static str,
    pub page: &'static str,
    /// Extra words a person might type instead of the label.
    pub keywords: &'static str,
}

const fn e(label: &'static str, page: &'static str, keywords: &'static str) -> Entry {
    Entry { label, page, keywords }
}

/// Every page, in the order the grouped navigation shows them.
pub const PAGES: [&str; 14] = ["look", "bar", "seasons", "home", "windows", "search", "keys", "agents", "ai", "feeds", "alerts", "general", "privacy", "about"];

pub const CATALOGUE: &[Entry] = &[
    // General
    e("Language", "general", "polish english translation locale language"),
    e("What to call you", "general", "name greeting"),
    e("Size", "general", "scale bigger smaller interface"),
    e("Clock", "general", "time 12 24 hour format"),
    e("Date format", "general", "date format weekday day month iso off calendar clock island"),
    e("Show seconds", "general", "seconds clock time"),
    e("World clock cities", "general", "world clock cities time zones extra karachi london"),
    e("Stopwatch", "general", "stopwatch calendar card timer"),
    e("Notifications summary", "general", "notifications summary calendar card"),
    e("Week starts on Monday", "general", "calendar week"),
    e("Start with Windows", "general", "autostart boot login"),
    e("Replace the taskbar", "general", "windows taskbar hide"),
    e("Step aside for games", "general", "fullscreen game hide"),
    // Appearance
    e("Theme", "look", "dark light mode colour color brightness appearance night dim"),
    e("Background", "look", "glass blur wallpaper solid transparency"),
    e("Tint", "look", "glass colour strength"),
    e("Accent", "look", "colour color highlight windows wallpaper automatic"),
    e("Typeface", "look", "font text"),
    e("Character", "look", "motion animation springy calm"),
    e("Speed", "look", "motion animation fast slow"),
    e("Scroll long titles", "look", "marquee titles scrollbar scroll scrolling"),
    e("Colour from the album cover", "look", "music album colour"),
    // Bar
    e("Place on the screen", "bar", "top bottom edge position"),
    e("On every screen", "bar", "monitor display multi"),
    e("Hide by itself", "bar", "auto hide autohide"),
    e("Keep space for the bar", "bar", "reserve space maximised"),
    e("Status", "bar", "island status weather network wifi sound volume audio battery power bluetooth camera"),
    e("Clock island", "bar", "island clock time date hide show calendar"),
    e("Pill", "bar", "island pill"),
    e("Apps", "bar", "island apps taskbar"),
    e("Memory", "bar", "island ram"),
    e("Processor", "bar", "island cpu"),
    e("Disks", "bar", "island disk storage"),
    e("Network", "bar", "island wifi internet ethernet network connection online"),
    e("AI limits", "bar", "island limits usage"),
    e("Screen time", "bar", "island screen time"),
    e("Wallpaper", "bar", "island wallpaper"),
    e("Magnify icons", "bar", "zoom icons hover"),
    e("App icon size", "bar", "icon size bigger smaller 16 32 apps"),
    e("Middle click closes the app", "bar", "middle click close app windows new window"),
    e("Disk island shows", "bar", "disk island free space busy percent storage"),
    e("Show names while pointing", "bar", "labels names hover"),
    e("Show desktop corner", "bar", "desktop corner line minimise minimize home show"),
    e("Test show desktop", "bar", "desktop corner test try minimise minimize"),
    e("Floating panels", "bar", "floating panels beside bar islands move grow popover"),
    e("Only open apps on this screen", "bar", "per screen monitor display open apps windows each bar"),
    e("Tray icons", "bar", "tray background icons pin pinned notification area"),
    e("Pin icons", "bar", "tray background icons pin pinned quick settings"),
    e("Hidden from the bar", "bar", "hidden apps show again"),
    // Seasons
    e("Season", "seasons", "season seasons spring summer autumn fall winter snow petals leaves fireflies auto weather normal"),
    e("How much falls", "seasons", "season intensity light medium heavy snow rain amount particles"),
    e("Quality", "seasons", "season quality lite full weak pc performance snow detail"),
    e("Where it stands", "seasons", "season desktop above windows overlay place"),
    e("Hemisphere", "seasons", "season hemisphere north south auto date"),
    e("Falling things", "seasons", "season particles snow petals leaves fireflies falling"),
    e("Corner decorations", "seasons", "season corners piles snow grass flowers shells leaves"),
    e("Bar decorations", "seasons", "season bar islands snow cap caps decoration"),
    e("Edge tint", "seasons", "season tint edges glow colour color light"),
    e("Snowman", "seasons", "season winter snowman corner"),
    e("Butterfly", "seasons", "season spring butterfly"),
    // Windows & previews
    e("Preview size", "windows", "preview size small medium large card windows hover"),
    e("Hover delay", "windows", "hover delay wait preview open pointing ms"),
    e("Compact list limit", "windows", "compact list limit many windows rows preview"),
    e("Group by profile", "windows", "group profile profiles browser preview cards chrome edge brave firefox"),
    e("Profile badge", "windows", "profile badge picture avatar browser chrome preview"),
    e("Browser icons", "windows", "browser profile profiles chrome edge brave firefox one icon per browser per profile"),
    e("Close button", "windows", "close button preview card window middle click"),
    // Home panel
    e("Music", "home", "media player pill"),
    e("Timer and focus", "home", "timer focus pomodoro"),
    e("Stash", "home", "copied clipboard stash"),
    e("To do", "home", "todo tasks list"),
    e("Notifications", "home", "alerts pill"),
    e("Calendar", "home", "events agenda"),
    e("Length", "home", "focus minutes pomodoro"),
    // Start and search
    e("Search the web with", "search", "engine google duckduckgo bing brave"),
    e("Find files", "search", "files index"),
    e("Recent files, apps and projects", "search", "show recent files apps projects history closed pinned start"),
    e("Clear recent files", "search", "recent clear history delete pinned"),
    e("Show all apps", "search", "all apps pinned start"),
    // Notifications
    e("Do not disturb", "alerts", "quiet mute notifications"),
    e("Show in the pill", "alerts", "notifications pill banner"),
    e("For how long", "alerts", "notifications seconds duration"),
    e("Offer login codes", "alerts", "codes otp clipboard"),
    e("Screenshots", "alerts", "screenshot pill drag"),
    e("Agents", "alerts", "t3 code agents"),
    e("Muted", "alerts", "mute unmute app"),
    // Shortcuts
    e("Windows key", "keys", "win start shortcut"),
    e("Volume keys", "keys", "media keys volume sound audio speaker mute"),
    e("Alt+Tab", "keys", "alt tab switch windows switcher"),
    e("Win+V", "keys", "win v clipboard paste copied history"),
    e("All shortcuts", "keys", "keyboard hotkeys win alt tab"),
    // Agents
    e("Coding agents", "agents", "claude code codex opencode antigravity hooks connect disconnect detected tools stats usage tokens"),
    e("Needs approval", "agents", "alert toast approval permission agent notify"),
    e("Has a question", "agents", "alert toast question agent notify"),
    e("Stops with an error", "agents", "alert toast failed error agent notify"),
    e("Finished", "agents", "alert toast done finished agent notify"),
    e("Claude Code", "agents", "claude code coding agent connect limits install npm"),
    e("OpenCode", "agents", "opencode coding agent connect detected install npm"),
    e("Install coding tools", "agents", "install npm opencode codex claude 9router setup download"),
    e("Codex", "agents", "codex openai coding agent install npm detected hooks read only limits"),
    e("Antigravity", "agents", "antigravity coding agent connect"),
    e("9Router", "agents", "9router router routing opencode models local agent assistant install npm"),
    // AI agent
    e("Assistant", "ai", "agent chat ai llm assistant"),
    e("Open the assistant", "ai", "agent chat open"),
    e("Model provider", "ai", "deepseek openai openrouter ollama model claude code codex opencode connected agent brain cli"),
    e("Ask it as the assistant", "ai", "consent connected agent claude code codex opencode brain headless cli assistant"),
    e("Endpoint", "ai", "api url address provider"),
    e("Model", "ai", "model name deepseek"),
    e("API key", "ai", "key token secret"),
    e("Saved API key", "ai", "key remove delete"),
    e("Voice and microphone", "ai", "voice mic microphone speech listen"),
    e("When to listen", "ai", "voice wake word always tap talk"),
    e("Microphone", "ai", "mic voice listen audio input speech"),
    e("Wake word", "ai", "voice wake"),
    e("Voice sensitivity", "ai", "voice mic sensitivity"),
    e("End of a command", "ai", "voice pause silence"),
    e("Language", "ai", "auto english roman urdu hindi detect listening replies language locale"),
    e("Speak replies aloud", "ai", "voice tts speak aloud audio"),
    e("Speech-to-text engine", "ai", "whisper tiny base small provider custom stt voice model"),
    e("Local speech-to-text", "ai", "whisper stt local voice urdu hindi english transcribe"),
    e("Test speech-to-text", "ai", "test stt record sample check hear microphone transcribe"),
    e("Text-to-speech engine", "ai", "kokoro windows custom tts voice model"),
    e("Local text-to-speech", "ai", "kokoro tts local voice english speak sherpa"),
    e("Voice", "ai", "windows voice zira david kalpana hemant asma tts speak"),
    e("Preview voice", "ai", "preview hear sample speak voice tts kokoro windows test"),
    e("Preview a Windows voice", "ai", "preview hear sample zira david kalpana hemant asma windows voice"),
    e("Permissions", "ai", "permissions approval allow access agent"),
    e("Mode", "ai", "ask full permissions approval"),
    e("May open apps", "ai", "permissions tools open"),
    e("May bring windows to the front", "ai", "permissions focus windows"),
    e("May open https links", "ai", "permissions links"),
    e("May start timers", "ai", "permissions timer"),
    e("May use files", "ai", "permissions files read write"),
    e("Approved folders", "ai", "files folders documents"),
    e("May run commands", "ai", "permissions commands shell"),
    e("Screen agent", "ai", "screen screenshot vision see look plan steps orchestration desktop"),
    e("Narrate aloud", "ai", "screen narrate speak aloud steps voice"),
    e("Step limit", "ai", "screen steps limit maximum stop"),
    e("Audit log", "ai", "screen audit log history record steps"),
    e("AI limits", "ai", "limits usage accounts"),
    e("Tell me about my limits", "ai", "limits warn notifications"),
    e("How much to show", "ai", "limits rings numbers detail"),
    e("Numbers and rings show", "ai", "limits numbers rings left used"),
    e("Which limit", "ai", "limits session week used"),
    e("Show this island", "ai", "limits island"),
    e("Something else", "ai", "limits json file address source accounts"),
    e("T3 Code", "ai", "limits accounts t3"),
    e("Codex", "ai", "limits accounts codex"),
    e("whisper.cpp", "ai", "whisper stt speech local model transcribe"),
    e("Kokoro-82M", "ai", "kokoro tts speech voice local model speak"),
    e("Install local voice", "ai", "install download whisper kokoro model local voice setup"),
    e("Whisper tiny model", "ai", "install download whisper tiny ggml stt model"),
    e("Whisper base model", "ai", "install download whisper base ggml stt model"),
    e("Whisper small model", "ai", "install download whisper small ggml stt model"),
    e("Kokoro-82M voice", "ai", "install download kokoro sherpa tts voice model"),
    e("Install log", "ai", "install log download error setup"),
    // Weather and accounts
    e("Town", "feeds", "weather town city"),
    e("Units", "feeds", "weather celsius fahrenheit"),
    e("Add a calendar", "feeds", "calendar ics google outlook apple"),
    e("GitHub", "feeds", "github contributions user"),
    // Privacy
    e("Remember what I copy", "privacy", "clipboard copy history"),
    e("Your data", "privacy", "data folder privacy"),
    // About
    e("Version", "about", "version update upgrade new release"),
    e("Check for updates", "about", "update upgrade check now look for new version"),
    e("Install update", "about", "update upgrade install download new version"),
    e("Auto-detect updates", "about", "update upgrade automatic detect check by itself off version"),
    e("Updates", "about", "update upgrade automatic notify off version"),
    e("Release notes", "about", "update upgrade whats new version release"),
    e("All releases", "about", "releases github update upgrade version"),
    e("Developer", "about", "yasir devxyasir github portfolio contact"),
    e("Source code", "about", "github source code"),
    e("Quit", "about", "quit exit close taskbar"),
];

/// Words that mean the same thing here, so typing any one of them finds
/// settings labelled or tagged with another: "chrome" finds the profile
/// rows, "upgrade" the update rows, "scrollbar" the scrolling row.
/// Expansion is one group deep, never chained, so "mic" does not wander
/// through "audio" into the volume rows.
const SYNONYMS: &[&[&str]] = &[
    &["mic", "microphone", "voice", "listen", "listening", "speech", "speak", "speaking", "talk", "dictation"],
    &["stt", "transcribe", "transcription", "whisper", "dictation"],
    &["tts", "kokoro", "speak", "aloud", "voiceover"],
    &["ai", "agent", "assistant", "chat", "chatbot", "llm"],
    &["router", "9router", "routing", "route"],
    &["update", "upgrade", "version", "release", "newer", "patch"],
    &["desktop", "corner", "minimise", "minimize"],
    &["profile", "browser", "chrome", "edge", "brave", "firefox", "avatar"],
    &["scrollbar", "scroll", "scrolling", "marquee"],
    &["urdu", "hindi", "roman", "multilingual"],
    &["volume", "sound", "audio", "speaker", "mute", "muted", "loud"],
    &["brightness", "light", "dark", "theme", "dim", "night"],
    &["wifi", "network", "internet", "ethernet", "online", "connection"],
    &["battery", "power", "charge", "charging", "energy"],
    &["language", "locale", "translation", "translate", "polish", "english"],
    &["colour", "color", "accent", "tint", "hue"],
    &["font", "typeface", "typography"],
    &["wallpaper", "background", "glass", "blur", "transparency", "transparent"],
    &["notification", "alert", "banner", "toast", "quiet"],
    &["shortcut", "hotkey", "keyboard"],
    &["calendar", "event", "agenda", "schedule"],
    &["weather", "town", "city", "temperature", "forecast"],
    &["clipboard", "copy", "copied", "paste", "stash"],
    &["privacy", "data", "tracking", "private"],
    &["quit", "exit", "close"],
    &["autostart", "startup", "boot", "login"],
    &["taskbar", "dock"],
    &["icon", "tray", "pin", "pinned"],
    &["preview", "thumbnail", "hover"],
    &["timer", "focus", "pomodoro", "stopwatch", "countdown"],
    &["music", "media", "album", "song", "player"],
    &["search", "engine", "google", "duckduckgo", "bing", "find"],
    &["file", "folder", "document", "recent"],
    &["github", "source", "repository", "repo"],
    &["permission", "approval", "approve", "allow", "allowed", "access"],
    &["wake", "wakeword"],
    &["cpu", "processor", "performance"],
    &["ram", "memory"],
    &["disk", "storage", "drive"],
    &["screen", "monitor", "display"],
    &["clock", "time", "date", "hour"],
    &["size", "scale", "bigger", "smaller", "zoom", "magnify"],
    &["speed", "fast", "slow", "motion", "animation"],
    &["screenshot", "capture", "shot"],
    &["otp", "code", "login"],
    &["model", "provider", "endpoint", "deepseek", "openai", "openrouter", "ollama"],
    &["key", "token", "secret", "credential", "password"],
    &["game", "fullscreen", "gaming"],
    &["developer", "yasir", "devxyasir", "portfolio", "contact", "author"],
    &["limit", "usage", "quota"],
    &["hidden", "hide", "autohide"],
    &["name", "greeting"],
    &["windows", "window", "win", "pc", "computer"],
];

/// Acronyms and what they stand for, matched both ways: "stt" finds
/// Speech-to-text, "artificial intelligence" finds the AI rows, "cpu"
/// finds Processor. A label's own initials count too (see `initials`),
/// so this list only carries what the labels do not spell out.
const ACRONYMS: &[(&str, &[&str])] = &[
    ("stt", &["speech", "to", "text"]),
    ("tts", &["text", "to", "speech"]),
    ("ai", &["artificial", "intelligence"]),
    ("cpu", &["processor"]),
    ("ram", &["memory"]),
    ("otp", &["login", "code"]),
    ("ics", &["calendar"]),
    ("url", &["endpoint"]),
    ("win", &["windows"]),
];

/// The words a page answers to besides its key, so "appearance" finds
/// the Look rows and "notifications" the alerts rows.
fn page_words(page: &str) -> &'static str {
    match page {
        "look" => "look appearance theme",
        "bar" => "bar taskbar dock",
        "home" => "home panel pill",
        "windows" => "windows previews profiles",
        "search" => "search start find",
        "keys" => "keys shortcuts keyboard",
        "agents" => "agents coding tools",
        "ai" => "ai agent assistant voice",
        "feeds" => "feeds weather accounts calendar",
        "alerts" => "alerts notifications",
        "general" => "general basics system",
        "privacy" => "privacy data",
        "about" => "about version update developer",
        _ => "",
    }
}

/// Lowercase, with accents folded away, so a Polish label matches typed
/// without its diacritics ("glos" finds "Głos").
fn fold(s: &str) -> String {
    s.chars()
        .flat_map(|c| c.to_lowercase())
        .map(|c| match c {
            'ą' | 'à' | 'á' | 'â' | 'ä' => 'a',
            'ć' | 'ç' => 'c',
            'ę' | 'è' | 'é' | 'ê' | 'ë' => 'e',
            'ł' => 'l',
            'ń' | 'ñ' => 'n',
            'ó' | 'ò' | 'ô' | 'ö' => 'o',
            'ś' | 'ß' => 's',
            'ź' | 'ż' => 'z',
            'ù' | 'ú' | 'û' | 'ü' => 'u',
            'ý' | 'ÿ' => 'y',
            'ı' => 'i',
            _ => c,
        })
        .collect()
}

/// A light stem, so plurals and verb forms meet: agents/agent,
/// updates/update, listening/listen, cities/city.
fn stem(w: &str) -> String {
    let w = if w.len() > 4 && w.ends_with("ies") {
        format!("{}y", &w[..w.len() - 3])
    } else if w.len() > 6 && w.ends_with("ing") {
        w[..w.len() - 3].to_string()
    } else {
        w.to_string()
    };
    if w.len() > 3 && w.ends_with('s') && !w.ends_with("ss") && !w.ends_with("us") && !w.ends_with("is") {
        w[..w.len() - 1].to_string()
    } else {
        w
    }
}

/// The stemmed words of a label, keyword list or query. Compounds typed
/// either way meet in the middle: wi-fi/wifi, 9-router/9router,
/// scroll-bar/scrollbar.
fn tokens(s: &str) -> Vec<String> {
    let folded = fold(s).replace("wi-fi", "wifi").replace("9-router", "9router").replace("scroll-bar", "scrollbar");
    let mut out: Vec<String> = Vec::new();
    for w in folded.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()) {
        let w = stem(w);
        // "wi fi" and "scroll bar" typed with a space are one word too.
        match (out.last().map(String::as_str), w.as_str()) {
            (Some("wi"), "fi") => *out.last_mut().unwrap() = "wifi".into(),
            (Some("scroll"), "bar") => *out.last_mut().unwrap() = "scrollbar".into(),
            (Some("9"), "router") => *out.last_mut().unwrap() = "9router".into(),
            _ => out.push(w),
        }
    }
    out
}

/// The initials of a label's words: speech-to-text is "stt".
fn initials(label: &str) -> String {
    tokens(label).iter().filter_map(|w| w.chars().next()).collect()
}

/// Every synonym a query word expands to: its groups' other words.
/// A partial word expands too ("agen", "micr", "upgr", "chro"), so
/// results are already right half-typed; one letter does not, or "a"
/// would mean agent, audio and assistant at once.
fn expanded(q: &str) -> Vec<&'static str> {
    let mut out = Vec::new();
    for group in SYNONYMS {
        let hit = group.iter().any(|t| stem(t) == q || (q.chars().count() >= 2 && stem(t).starts_with(q)));
        if hit {
            out.extend(group.iter().copied());
        }
    }
    out
}

/// Whether `q` is a subsequence of `w`, and how wide it spreads there:
/// "mcrphn" in "microphone" spreads over the whole word.
fn subsequence(q: &str, w: &str) -> Option<usize> {
    let mut chars = w.char_indices();
    let (mut first, mut last) = (None, 0);
    for qc in q.chars() {
        let (i, _) = chars.find(|(_, c)| *c == qc)?;
        first.get_or_insert(i);
        last = i;
    }
    Some(last - first.unwrap_or(0) + 1)
}

/// One edit away (a swapped, dropped, added or wrong letter), for the
/// typos a subsequence cannot forgive: "agnet", "assitant" is a
/// subsequence, "microphne" too, "updtae" is one swap from update.
fn one_edit(q: &str, w: &str) -> bool {
    let (q, w): (Vec<char>, Vec<char>) = (q.chars().collect(), w.chars().collect());
    if q.len().abs_diff(w.len()) > 1 {
        return false;
    }
    if q.len() == w.len() {
        let diff: Vec<usize> = (0..q.len()).filter(|&i| q[i] != w[i]).collect();
        return diff.len() == 1 || (diff.len() == 2 && diff[1] == diff[0] + 1 && q[diff[0]] == w[diff[1]] && q[diff[1]] == w[diff[0]]);
    }
    let (short, long) = if q.len() < w.len() { (&q, &w) } else { (&w, &q) };
    let mut i = 0;
    while i < short.len() && short[i] == long[i] {
        i += 1;
    }
    short[i..] == long[i + 1..]
}

/// How one query word matches one entry: (tier, sub-score), lower is
/// better, plus whether a synonym of the word stands in the label
/// itself (Assistant for "agent") and how many separate ways it
/// matched, which break ties in its favour. Tiers, best first:
/// 0 prefix of a label word, 1 acronym, 2 synonym, keyword or inside
/// a label word, 3 fuzzy.
fn word_score(q: &str, label: &[String], shown: &[String], keywords: &[String], page: &[String], entry: &Entry) -> Option<(u8, usize, bool, usize)> {
    let mut best: Option<(u8, usize, bool)> = None;
    let mut evidence = 0usize;
    let mut offer = |tier: u8, sub: usize, in_label: bool| {
        // A page word alone is not evidence; everything else is, so
        // Assistant (keyword "agent" and a synonym for a label) beats
        // AI limits (only the "ai" synonym) for "age".
        if sub < 12 {
            evidence += 1;
        }
        let cand = (tier, sub, in_label);
        if best.is_none_or(|b| (cand.0, cand.1, !cand.2) < (b.0, b.1, !b.2)) {
            best = Some(cand);
        }
    };
    // Prefix: the word starts a label word ("age" in Agents, "mic" in
    // Microphone, "9r" in 9Router), in English or as shown in Polish.
    for words in [label, shown] {
        for (i, w) in words.iter().enumerate() {
            if w.starts_with(q) {
                // A one-word label beats the same word in a longer
                // label: Voice before Voice and microphone.
                offer(0, (w.len() - q.len()) * 4 + i + (words.len() - 1) * 2, true);
            } else if q.chars().count() >= 3 && w.contains(q) {
                // Inside a label word ("age" in Language) is a real
                // match, but not a prefix, so it ranks with synonyms.
                offer(2, 1 + i, true);
            }
        }
    }
    // Acronym: the word is (or starts) the label's initials, stands for
    // words in the label or keywords, or is what a label word stands for.
    let ini = initials(entry.label);
    // Exact initials at any length, but a mere start or middle only
    // from three letters: "ai" is not App icon size (ais).
    if ini.chars().count() >= 2 && (ini == q || (q.chars().count() >= 3 && ini.starts_with(q))) {
        offer(1, if ini == q { 0 } else { 2 }, true);
    } else if q.chars().count() >= 3 && ini.contains(q) {
        // "stt" inside "lstt" (Local speech-to-text), just behind the
        // entry whose initials it is exactly.
        offer(1, 8 + ini.find(q).unwrap_or(0), true);
    }
    for (acro, words) in ACRONYMS {
        if *acro == q {
            // The expansion in order in the label: speech, to, text
            // is in Speech-to-text and Local speech-to-text, but not
            // in Text-to-speech, and never in To do.
            let phrase: Vec<String> = words.iter().map(|w| stem(w)).collect();
            for words in [label, shown] {
                let mut at = 0;
                let mut first = None;
                for w in &phrase {
                    match words[at..].iter().position(|x| x == w) {
                        Some(i) => {
                            first.get_or_insert(at + i);
                            at += i + 1;
                        }
                        None => {
                            first = None;
                            break;
                        }
                    }
                }
                if let Some(i) = first {
                    offer(1, 1 + i.min(3), true);
                }
            }
            if phrase.iter().all(|w| keywords.contains(w)) {
                offer(1, 5, false);
            }
        } else if !matches!(q, "to" | "a" | "the" | "and" | "of") && words.iter().any(|w| stem(w) == q) {
            if let Some(i) = label.iter().chain(shown).position(|w| w == acro) {
                offer(1, 1 + i.min(3), true);
            } else if keywords.iter().any(|w| w == acro) {
                offer(1, 5, false);
            }
        }
    }
    // Synonym: the word itself is a keyword or page word, or a word it
    // expands to stands in the label, the keywords or the page. A page
    // word alone scores last in the tier, so "ai" shows the assistant
    // and 9Router before every other row that merely lives on the page.
    for w in keywords {
        if w == q {
            offer(2, 0, false);
        } else if w.starts_with(q) && q.chars().count() >= 2 {
            offer(2, 10 + (w.len() - q.len()).min(9), false);
        }
    }
    for w in page {
        if w == q {
            offer(2, 12, false);
        } else if w.starts_with(q) && q.chars().count() >= 2 {
            offer(2, 16 + (w.len() - q.len()).min(9), false);
        }
    }
    let mut synonym_in_label = false;
    for term in expanded(q) {
        let term = stem(term);
        if term == q {
            continue;
        }
        // Whole stemmed words only: an expanded "speak" must not
        // prefix-match the "speaker" in Volume keys.
        if label.iter().chain(shown).any(|w| *w == term) {
            synonym_in_label = true;
            offer(2, 2, true);
        } else if keywords.contains(&term) {
            offer(2, 4, false);
        }
    }
    // Fuzzy: a subsequence or one typo away from a label or keyword
    // word starting with the same letter, so "age" does not fuzzy-match
    // "language". Three letters are too short to fuzz ("mic" is a
    // subsequence of "music"); prefix and synonyms cover those.
    if q.chars().count() >= 4 {
        let first = q.chars().next().unwrap();
        for (words, base) in [(label, 0usize), (shown, 0), (keywords, 40)] {
            for w in words {
                if !w.starts_with(first) || w == q {
                    continue;
                }
                if let Some(span) = subsequence(q, w) {
                    offer(3, base + span + (words.len() - 1) * 2, base == 0);
                } else if q.chars().count() >= 4 && one_edit(q, w) {
                    offer(3, base + 20 + w.len() + (words.len() - 1) * 2, base == 0);
                }
            }
        }
    }
    best.map(|(tier, sub, in_label)| (tier, sub, in_label || synonym_in_label, evidence))
}

/// The settings matching `query`, best first. The search box calls this
/// on every keystroke, so a half-typed word already counts: "a", "ag"
/// and "age" all show the agent rows, ranked prefix above acronym
/// above synonym above fuzzy. Every word of a multi-word query must
/// match somewhere in the entry. An empty query matches nothing: the
/// navigation itself is the list then.
pub fn search(query: &str) -> Vec<&'static Entry> {
    let words = tokens(query);
    if words.is_empty() {
        return Vec::new();
    }
    // (worst tier, tier sum, sub-score sum, label hits, evidence, order)
    type Score = (u8, usize, usize, usize, usize, usize);
    let mut hits: Vec<(Score, &Entry)> = Vec::new();
    for (i, entry) in CATALOGUE.iter().enumerate() {
        let label = tokens(entry.label);
        let shown = tokens(tr(entry.label));
        let keywords = tokens(entry.keywords);
        let page = tokens(page_words(entry.page));
        let (mut worst, mut tiers, mut subs, mut in_label, mut evidence) = (0u8, 0usize, 0usize, 0usize, 0usize);
        let mut matched = true;
        for q in &words {
            match word_score(q, &label, &shown, &keywords, &page, entry) {
                Some((tier, sub, label_hit, ways)) => {
                    worst = worst.max(tier);
                    tiers += tier as usize;
                    subs += sub;
                    in_label += label_hit as usize;
                    evidence += ways;
                }
                None => {
                    matched = false;
                    break;
                }
            }
        }
        if matched {
            hits.push(((worst, tiers, subs, usize::MAX - in_label, usize::MAX - evidence, i), entry));
        }
    }
    hits.sort_by_key(|(score, _)| *score);
    hits.into_iter().map(|(_, e)| e).collect()
}

/// The same hits, grouped under their page so a filtered list reads as
/// sections instead of one long run. Rank order is kept: a page stands
/// where its best hit stood, and its hits keep their order inside it.
/// At most `limit` hits are grouped; the caller says how many there were.
pub fn grouped(query: &str, limit: usize) -> Vec<(&'static str, Vec<&'static Entry>)> {
    let mut groups: Vec<(&'static str, Vec<&'static Entry>)> = vec![];
    for hit in search(query).into_iter().take(limit) {
        match groups.iter_mut().find(|(page, _)| *page == hit.page) {
            Some((_, entries)) => entries.push(hit),
            None => groups.push((hit.page, vec![hit])),
        }
    }
    groups
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_page_is_in_the_catalogue() {
        for page in PAGES {
            assert!(CATALOGUE.iter().any(|e| e.page == page), "no settings indexed for {page}");
        }
        assert!(CATALOGUE.iter().all(|e| PAGES.contains(&e.page)));
    }

    #[test]
    fn labels_are_unique_per_page() {
        for (i, a) in CATALOGUE.iter().enumerate() {
            assert!(!CATALOGUE[i + 1..].iter().any(|b| b.label == a.label && b.page == a.page), "duplicate {} on {}", a.label, a.page);
        }
    }

    #[test]
    fn filtered_hits_group_under_their_page() {
        let groups = grouped("voice", 12);
        assert!(!groups.is_empty());
        // Every hit sits under its own page, once.
        let mut seen = vec![];
        for (page, entries) in &groups {
            assert!(entries.iter().all(|e| e.page == *page));
            seen.extend(entries.iter().map(|e| e.label));
        }
        let flat: Vec<&str> = search("voice").iter().take(12).map(|e| e.label).collect();
        assert_eq!(seen.len(), flat.len());
        assert!(flat.iter().all(|label| seen.contains(label)));
        // The best hit's page leads, and the limit is honoured.
        assert_eq!(groups[0].1[0].label, search("voice")[0].label);
        assert_eq!(grouped("voice", 3).iter().map(|(_, e)| e.len()).sum::<usize>(), 3);
        assert!(grouped("", 12).is_empty());
        assert!(grouped("zzzzqq", 12).is_empty());
    }

    #[test]
    fn empty_query_finds_nothing() {
        assert!(search("").is_empty());
        assert!(search("   ").is_empty());
    }

    #[test]
    fn label_prefix_beats_keyword_match() {
        let hits = search("mic");
        assert_eq!(hits.first().map(|e| e.label), Some("Microphone"));
        assert!(hits.iter().all(|e| e.page == "ai"));
    }

    #[test]
    fn synonyms_and_multi_word_queries_work() {
        assert!(search("autostart").iter().any(|e| e.label == "Start with Windows"));
        assert!(search("dark mode").iter().any(|e| e.label == "Theme"));
        assert!(search("recent clear").iter().any(|e| e.label == "Clear recent files"));
        assert!(search("desktop corner").iter().any(|e| e.label == "Show desktop corner" && e.page == "bar"));
        for (query, label) in [
            ("floating panels", "Floating panels"),
            ("per screen", "Only open apps on this screen"),
            ("tray icons", "Tray icons"),
            ("pin icons", "Pin icons"),
            ("icon size", "App icon size"),
            ("middle click", "Middle click closes the app"),
            ("disk busy", "Disk island shows"),
            ("clock island", "Clock island"),
            ("status", "Status"),
        ] {
            assert!(search(query).iter().any(|e| e.label == label && e.page == "bar"), "{query}");
        }
        for (query, label) in [("date format", "Date format"), ("seconds", "Show seconds"), ("world clock", "World clock cities"), ("time zones", "World clock cities")] {
            assert!(search(query).iter().any(|e| e.label == label && e.page == "general"), "{query}");
        }
        assert!(search("test desktop").iter().any(|e| e.label == "Test show desktop" && e.page == "bar"));
        assert!(search("api key").iter().any(|e| e.label == "API key"));
        // The update controls are findable by what they say.
        for (query, label) in [("check for updates", "Check for updates"), ("install update", "Install update"), ("auto-detect", "Auto-detect updates")] {
            assert!(search(query).iter().any(|e| e.label == label && e.page == "about"), "{query}");
        }
    }

    #[test]
    fn the_new_pages_are_findable_by_what_they_hold() {
        for (query, label, page) in [
            ("profile", "Group by profile", "windows"),
            ("preview size", "Preview size", "windows"),
            ("hover delay", "Hover delay", "windows"),
            ("compact list", "Compact list limit", "windows"),
            ("browser icons", "Browser icons", "windows"),
            ("close button", "Close button", "windows"),
            ("coding agents", "Coding agents", "agents"),
            ("approval", "Needs approval", "agents"),
            ("9router", "9Router", "agents"),
        ] {
            assert!(search(query).iter().any(|e| e.label == label && e.page == page), "{query}");
        }
        // What moved no longer points at its old page.
        assert!(!search("browser icons").iter().any(|e| e.page == "bar"));
        assert!(!search("9router").iter().any(|e| e.page == "ai"));
    }

    #[test]
    fn partial_prefixes_already_show_the_agent() {
        // Typed letter by letter, the agent rows are there from "ag" on
        // and stay at the top through "age". The screen agent's own
        // label matches "age" outright, so Assistant sits just below it.
        for query in ["ag", "age", "agen", "agent"] {
            let hits = search(query);
            assert!(hits.iter().take(8).any(|e| e.label == "Assistant" && e.page == "ai"), "{query}: {:?}", hits.iter().take(8).map(|e| e.label).collect::<Vec<_>>());
            assert!(hits.iter().take(5).any(|e| e.label == "Screen agent" && e.page == "ai"), "{query}");
            assert!(hits.iter().take(5).any(|e| e.label.contains("gent")), "{query}");
        }
        assert_eq!(search("age").first().map(|e| e.label), Some("Agents"));
        assert!(search("a").iter().take(10).any(|e| e.label == "Agents" || e.label == "Assistant" || e.label == "AI limits"));
    }

    #[test]
    fn mic_stt_and_9r_land_on_their_rows() {
        assert_eq!(search("mic").first().map(|e| e.label), Some("Microphone"));
        assert_eq!(search("microphone").first().map(|e| e.label), Some("Microphone"));
        assert_eq!(search("voice").first().map(|e| e.label), Some("Voice"));
        // Acronyms, and the words they stand for, both ways.
        assert_eq!(search("stt").first().map(|e| e.label), Some("Speech-to-text engine"));
        assert_eq!(search("tts").first().map(|e| e.label), Some("Text-to-speech engine"));
        assert_eq!(search("speech").first().map(|e| e.label), Some("Speech-to-text engine"));
        assert!(search("artificial intelligence").iter().any(|e| e.label == "Assistant" && e.page == "ai"));
        assert_eq!(search("cpu").first().map(|e| e.label), Some("Processor"));
        assert_eq!(search("ram").first().map(|e| e.label), Some("Memory"));
        assert_eq!(search("9r").first().map(|e| e.label), Some("9Router"));
        assert_eq!(search("9ro").first().map(|e| e.label), Some("9Router"));
        assert_eq!(search("router").first().map(|e| e.label), Some("9Router"));
        // The whole cluster finds each other, ranked, inside the rows
        // the search box actually shows.
        for query in ["ai", "agent", "assistant"] {
            assert!(search(query).iter().take(10).any(|e| e.label == "9Router"), "{query}");
            assert!(search(query).iter().take(10).any(|e| e.label == "Assistant"), "{query}");
        }
    }

    #[test]
    fn synonyms_find_the_row_by_another_name() {
        for (query, label, page) in [
            ("upgrade", "Updates", "about"),
            ("version", "Version", "about"),
            ("desktop", "Show desktop corner", "bar"),
            ("home", "Show desktop corner", "bar"),
            ("chrome", "Browser icons", "windows"),
            ("chrome", "Group by profile", "windows"),
            ("profile", "Group by profile", "windows"),
            ("browser", "Browser icons", "windows"),
            ("scrollbar", "Scroll long titles", "look"),
            ("scroll", "Scroll long titles", "look"),
            ("urdu", "Language", "ai"),
            ("hindi", "Language", "ai"),
            ("volume", "Volume keys", "keys"),
            ("sound", "Volume keys", "keys"),
            ("audio", "Volume keys", "keys"),
            ("brightness", "Theme", "look"),
            ("light", "Theme", "look"),
            ("wifi", "Network", "bar"),
            ("wi-fi", "Network", "bar"),
            ("network", "Network", "bar"),
            ("battery", "Status", "bar"),
            ("power", "Status", "bar"),
            ("appearance", "Theme", "look"),
            ("notifications", "Do not disturb", "alerts"),
        ] {
            assert!(search(query).iter().take(10).any(|e| e.label == label && e.page == page), "{query} -> {label}");
        }
        // The obvious row is first, not merely present.
        for (query, label) in [
            ("version", "Version"),
            ("desktop", "Show desktop corner"),
            ("scrollbar", "Scroll long titles"),
            ("volume", "Volume keys"),
            ("brightness", "Theme"),
            ("wifi", "Network"),
            ("battery", "Status"),
            ("urdu", "Language"),
        ] {
            assert_eq!(search(query).first().map(|e| e.label), Some(label), "{query}");
        }
        assert_eq!(search("urdu").first().map(|e| e.page), Some("ai"));
    }

    #[test]
    fn fuzzy_and_multi_word_queries_work() {
        for (query, label) in [("mcrphn", "Microphone"), ("agnt", "Agents"), ("updte", "Updates"), ("assitant", "Assistant"), ("microphne", "Microphone"), ("updtae", "Updates")] {
            assert!(search(query).iter().take(10).any(|e| e.label == label), "{query} -> {label}: {:?}", search(query).iter().take(5).map(|e| e.label).collect::<Vec<_>>());
        }
        for (query, label, page) in [
            ("voice urdu", "Language", "ai"),
            ("mic sensitivity", "Voice sensitivity", "ai"),
            ("chrome profile", "Group by profile", "windows"),
            ("wifi network", "Network", "bar"),
            ("update version", "Version", "about"),
            ("speech text", "Speech-to-text engine", "ai"),
            ("agent router", "9Router", "agents"),
            ("desktop home", "Show desktop corner", "bar"),
        ] {
            assert!(search(query).iter().take(10).any(|e| e.label == label && e.page == page), "{query} -> {label}");
        }
        // Every word must match: no row is both.
        assert!(search("microphone scrollbar").is_empty());
    }

    #[test]
    fn ranking_is_prefix_then_acronym_then_synonym_then_fuzzy() {
        let tier = |q: &str, label: &'static str, keywords: &'static str| {
            let entry = Entry { label, page: "general", keywords };
            word_score(q, &tokens(entry.label), &tokens(entry.label), &tokens(keywords), &[], &entry).map(|(tier, _, _, _)| tier)
        };
        assert_eq!(tier("mic", "Microphone", ""), Some(0));
        assert_eq!(tier("stt", "Speech-to-text engine", ""), Some(1));
        assert_eq!(tier("stt", "Zebra", "stt"), Some(2));
        assert_eq!(tier("chrome", "Group by profile", ""), Some(2));
        assert_eq!(tier("mcrphn", "Microphone", ""), Some(3));
        // And in the real catalogue, in that order.
        let hits = search("mic");
        let at = |label: &str| hits.iter().position(|e| e.label == label).unwrap();
        assert!(at("Microphone") < at("Voice sensitivity"));
        let hits = search("stt");
        let at = |label: &str| hits.iter().position(|e| e.label == label).unwrap();
        assert!(at("Speech-to-text engine") < at("Local speech-to-text"));
    }

    #[test]
    fn case_does_not_matter_and_misses_are_empty() {
        assert!(!search("THEME").is_empty());
        assert!(search("zzzzqq").is_empty());
    }
}
