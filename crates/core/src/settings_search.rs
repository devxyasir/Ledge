//! Searching the settings: a catalogue of every setting's label and the page
//! it lives on, and the pure filter the settings search box uses. Labels are
//! the English source strings, so the shell can show them through `tr` and a
//! Polish query matches the Polish label too.
use crate::i18n::tr;

/// One setting that search can find. `page` is the shell's page key:
/// general, look, bar, home, search, alerts, keys, ai, feeds, privacy, about.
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
pub const PAGES: [&str; 11] = ["general", "look", "bar", "home", "search", "alerts", "keys", "ai", "feeds", "privacy", "about"];

pub const CATALOGUE: &[Entry] = &[
    // General
    e("Language", "general", "polish english translation"),
    e("What to call you", "general", "name greeting"),
    e("Size", "general", "scale bigger smaller interface"),
    e("Clock", "general", "time 12 24 hour format date seconds world cities stopwatch calendar"),
    e("Week starts on Monday", "general", "calendar week"),
    e("Start with Windows", "general", "autostart boot login"),
    e("Replace the taskbar", "general", "windows taskbar hide"),
    e("Step aside for games", "general", "fullscreen game hide"),
    // Appearance
    e("Theme", "look", "dark light mode colour color"),
    e("Background", "look", "glass blur wallpaper solid transparency"),
    e("Tint", "look", "glass colour strength"),
    e("Accent", "look", "colour color highlight"),
    e("Typeface", "look", "font text"),
    e("Character", "look", "motion animation springy calm"),
    e("Speed", "look", "motion animation fast slow"),
    e("Scroll long titles", "look", "marquee titles"),
    e("Colour from the album cover", "look", "music album colour"),
    // Bar
    e("Place on the screen", "bar", "top bottom edge position"),
    e("On every screen", "bar", "monitor display multi"),
    e("Hide by itself", "bar", "auto hide autohide"),
    e("Keep space for the bar", "bar", "reserve space maximised"),
    e("Clock and status", "bar", "island clock status"),
    e("Pill", "bar", "island pill"),
    e("Apps", "bar", "island apps taskbar"),
    e("Memory", "bar", "island ram"),
    e("Processor", "bar", "island cpu"),
    e("Disks", "bar", "island disk storage"),
    e("Network", "bar", "island wifi internet"),
    e("AI limits", "bar", "island limits usage"),
    e("Screen time", "bar", "island screen time"),
    e("Wallpaper", "bar", "island wallpaper"),
    e("Magnify icons", "bar", "zoom icons hover"),
    e("Show names while pointing", "bar", "labels names hover"),
    e("Show desktop corner", "bar", "desktop corner line minimise minimize home"),
    e("Hidden from the bar", "bar", "hidden apps show again"),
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
    e("Show recent files", "search", "recent files history"),
    e("Clear recent files", "search", "recent clear history delete"),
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
    e("Volume keys", "keys", "media keys volume"),
    e("All shortcuts", "keys", "keyboard hotkeys win alt tab"),
    // AI agent
    e("Assistant", "ai", "agent chat ai"),
    e("Open the assistant", "ai", "agent chat open"),
    e("Model provider", "ai", "deepseek openai openrouter ollama model"),
    e("Endpoint", "ai", "api url address provider"),
    e("Model", "ai", "model name deepseek"),
    e("API key", "ai", "key token secret"),
    e("Saved API key", "ai", "key remove delete"),
    e("When to listen", "ai", "voice wake word always tap talk"),
    e("Microphone", "ai", "mic voice listen"),
    e("Wake word", "ai", "voice wake"),
    e("Voice sensitivity", "ai", "voice mic sensitivity"),
    e("End of a command", "ai", "voice pause silence"),
    e("Speak replies aloud", "ai", "voice tts speak"),
    e("Local speech-to-text", "ai", "whisper stt local voice"),
    e("Local text-to-speech", "ai", "kokoro tts local voice"),
    e("Mode", "ai", "ask full permissions approval"),
    e("May open apps", "ai", "permissions tools open"),
    e("May bring windows to the front", "ai", "permissions focus windows"),
    e("May open https links", "ai", "permissions links"),
    e("May start timers", "ai", "permissions timer"),
    e("May use files", "ai", "permissions files read write"),
    e("Approved folders", "ai", "files folders documents"),
    e("May run commands", "ai", "permissions commands shell"),
    e("Coding agents", "ai", "claude code opencode antigravity hooks connect"),
    e("AI limits", "ai", "limits usage accounts"),
    e("Tell me about my limits", "ai", "limits warn notifications"),
    // Weather and accounts
    e("Town", "feeds", "weather town city"),
    e("Units", "feeds", "weather celsius fahrenheit"),
    e("Add a calendar", "feeds", "calendar ics google outlook apple"),
    e("GitHub", "feeds", "github contributions user"),
    // Privacy
    e("Remember what I copy", "privacy", "clipboard copy history"),
    e("Your data", "privacy", "data folder privacy"),
    // About
    e("Version", "about", "version update new"),
    e("Updates", "about", "update automatic notify off"),
    e("Release notes", "about", "update whats new"),
    e("All releases", "about", "releases github update"),
    e("Developer", "about", "yasir devxyasir github portfolio contact"),
    e("Source code", "about", "github source code"),
    e("Quit", "about", "quit exit close taskbar"),
];

/// The settings matching `query`, best first: a label starting with the query,
/// then a label containing it, then a keyword or page match. Every word of a
/// multi-word query must match somewhere. An empty query matches nothing:
/// the navigation itself is the list then.
pub fn search(query: &str) -> Vec<&'static Entry> {
    let words: Vec<String> = query.split_whitespace().map(|w| w.to_lowercase()).collect();
    if words.is_empty() {
        return Vec::new();
    }
    let mut hits: Vec<(u8, usize, &Entry)> = Vec::new();
    for (i, entry) in CATALOGUE.iter().enumerate() {
        let label = entry.label.to_lowercase();
        let shown = tr(entry.label).to_lowercase();
        let hay = format!("{label} {shown} {} {}", entry.keywords, entry.page);
        if !words.iter().all(|w| hay.contains(w.as_str())) {
            continue;
        }
        let first = &words[0];
        let rank = if label.starts_with(first.as_str()) || shown.starts_with(first.as_str()) {
            0
        } else if label.contains(first.as_str()) || shown.contains(first.as_str()) {
            1
        } else {
            2
        };
        hits.push((rank, i, entry));
    }
    hits.sort_by_key(|(rank, i, _)| (*rank, *i));
    hits.into_iter().map(|(_, _, e)| e).collect()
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
        assert!(search("api key").iter().any(|e| e.label == "API key"));
    }

    #[test]
    fn case_does_not_matter_and_misses_are_empty() {
        assert!(!search("THEME").is_empty());
        assert!(search("zzzzqq").is_empty());
    }
}
