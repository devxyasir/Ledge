//! How the assistant presents itself: the state it is in, how fast its
//! words appear, what it remembers of a conversation, and the quick
//! actions it may offer for the window in front. All pure: the shell
//! feeds in text and times, and draws what comes back. Nothing here
//! reads a clock, a file or a window.

/// What the assistant is doing right now, as the pill and panel show it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Presence {
    #[default]
    Idle,
    Listening,
    Thinking,
    Working,
    /// It wants to do something it may not do by itself.
    WaitingApproval,
    Done,
    Failed,
}
impl Presence {
    pub const ALL: [Presence; 7] = [Presence::Idle, Presence::Listening, Presence::Thinking, Presence::Working, Presence::WaitingApproval, Presence::Done, Presence::Failed];
    /// The stable word for config, logs and tests. Never shown as-is.
    pub fn id(self) -> &'static str {
        match self {
            Presence::Idle => "idle",
            Presence::Listening => "listening",
            Presence::Thinking => "thinking",
            Presence::Working => "working",
            Presence::WaitingApproval => "waiting-approval",
            Presence::Done => "done",
            Presence::Failed => "failed",
        }
    }
    pub fn from_id(id: &str) -> Option<Presence> {
        Presence::ALL.into_iter().find(|p| p.id() == id)
    }
    /// The English label, which is also its i18n key (`i18n::tr`).
    pub fn label_key(self) -> &'static str {
        match self {
            Presence::Idle => "Ready",
            Presence::Listening => "Listening",
            Presence::Thinking => "Thinking",
            Presence::Working => "Working",
            Presence::WaitingApproval => "Waiting for your OK",
            Presence::Done => "Done",
            Presence::Failed => "Something went wrong",
        }
    }
    /// Busy with something of its own; a spinner or pulse belongs here.
    pub fn busy(self) -> bool {
        matches!(self, Presence::Listening | Presence::Thinking | Presence::Working)
    }
    /// Nothing moves until the user answers.
    pub fn waits(self) -> bool {
        self == Presence::WaitingApproval
    }
    /// The turn is over, one way or the other.
    pub fn finished(self) -> bool {
        matches!(self, Presence::Done | Presence::Failed)
    }
}

/// A typing speed that reads as streaming, not as a typewriter.
pub const DEFAULT_CHARS_PER_SEC: u32 = 110;

/// How much of a reply is on screen at one moment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reveal {
    /// Characters to show, counted in `char`s, not bytes.
    pub shown_chars: usize,
    /// The whole text is showing; stop the timer.
    pub done: bool,
}

/// Characters shown after `elapsed_ms` at `chars_per_sec`. Words land
/// whole: when the budget would cut a word in two, the rest of that
/// word (up to a short run, so a long link still streams) is shown
/// with it. A speed of 0 shows everything at once.
pub fn reveal(text: &str, elapsed_ms: u64, chars_per_sec: u32) -> Reveal {
    let chars: Vec<char> = text.chars().collect();
    let total = chars.len();
    if total == 0 || chars_per_sec == 0 {
        return Reveal { shown_chars: total, done: true };
    }
    let budget = (elapsed_ms as u128 * chars_per_sec as u128 / 1000) as usize;
    if budget >= total {
        return Reveal { shown_chars: total, done: true };
    }
    let mut shown = budget;
    // Mid-word: finish the word, unless it runs on like a URL or hash.
    if shown > 0 && !chars[shown - 1].is_whitespace() && !chars[shown].is_whitespace() {
        let mut end = shown;
        while end < total && !chars[end].is_whitespace() {
            end += 1;
        }
        if end - shown <= 24 {
            shown = end;
        }
    }
    Reveal { shown_chars: shown, done: shown >= total }
}

/// The slice of `text` to draw after `elapsed_ms` (see [`reveal`]).
pub fn revealed_text(text: &str, elapsed_ms: u64, chars_per_sec: u32) -> &str {
    let shown = reveal(text, elapsed_ms, chars_per_sec).shown_chars;
    match text.char_indices().nth(shown) {
        Some((byte, _)) => &text[..byte],
        None => text,
    }
}

/// How long the whole text takes to appear, for sizing a timer.
pub fn reveal_ms(text: &str, chars_per_sec: u32) -> u64 {
    if chars_per_sec == 0 {
        return 0;
    }
    (text.chars().count() as u64 * 1000).div_ceil(chars_per_sec as u64)
}

/// Does this line look like it carries a secret? Deliberately eager:
/// a dropped innocent line costs little, a remembered key costs a lot.
/// Covers the words themselves (key, token, password, …), known token
/// shapes, and any long opaque run of mixed letters and digits.
pub fn looks_like_secret(text: &str) -> bool {
    let low = text.to_lowercase();
    const WORDS: &[&str] = &[
        "password",
        "passwd",
        "api key",
        "api_key",
        "apikey",
        "secret",
        "token",
        "bearer ",
        "private key",
        "-----begin",
        "one-time code",
        "otp",
        "pin is",
        "pin:",
        "key is",
        "key:",
        "key =",
        "sk-",
        "ghp_",
        "github_pat_",
        "akia",
        "xoxb-",
        "xoxp-",
        "aiza",
    ];
    if WORDS.iter().any(|w| low.contains(w)) {
        return true;
    }
    // One long word of mixed letters and digits is a token until proven
    // otherwise. Plain long words (a compound, a name) have no digits.
    text.split_whitespace().any(|word| {
        let w = word.trim_matches(|c: char| !c.is_ascii_alphanumeric() && !matches!(c, '-' | '_' | '+' | '/' | '=' | '.'));
        w.chars().count() >= 28
            && w.chars().any(|c| c.is_ascii_digit())
            && w.chars().any(|c| c.is_ascii_alphabetic())
            && w.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '+' | '/' | '=' | '.'))
    })
}

/// Sentence shapes that state a fact about the user. Matched anywhere
/// in a user sentence, lower-case. The first three are singular: a
/// newer one replaces the older instead of piling up beside it.
const FACT_PATTERNS: &[&str] = &[
    "my name is",
    "call me",
    "i live in",
    "i work as",
    "i work at",
    "i prefer",
    "i like",
    "i don't like",
    "i do not like",
    "i hate",
    "my favourite",
    "my favorite",
    "i speak",
    "remember that",
    "remember:",
    "please always",
    "please never",
    "always answer",
    "never answer",
    "always reply",
    "never reply",
];
const SINGULAR_FACTS: usize = 3;
/// One remembered fact never needs more room than this.
const FACT_MAX_CHARS: usize = 160;

fn sentences(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in text.lines() {
        let mut start = 0;
        for (i, c) in line.char_indices() {
            if matches!(c, '.' | '!' | '?') && line[i + c.len_utf8()..].starts_with(|n: char| n.is_whitespace()) {
                out.push(line[start..i + c.len_utf8()].trim().to_string());
                start = i + c.len_utf8();
            }
        }
        out.push(line[start..].trim().to_string());
    }
    out.into_iter().filter(|s| !s.is_empty()).collect()
}

fn cap_chars(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    if max == 0 {
        return String::new();
    }
    let kept: String = text.chars().take(max - 1).collect();
    format!("{}…", kept.trim_end())
}

/// Facts the user stated about themselves, in the order first stated.
/// Only user turns count (`true` in the chat pair), questions do not,
/// and a sentence that looks like it carries a secret never lands here.
pub fn stated_facts(chat: &[(bool, String)]) -> Vec<String> {
    let mut facts: Vec<(usize, String)> = Vec::new();
    for (from_user, text) in chat {
        if !from_user {
            continue;
        }
        for sentence in sentences(text) {
            if sentence.ends_with('?') || looks_like_secret(&sentence) {
                continue;
            }
            let low = sentence.to_lowercase();
            let Some(pattern) = FACT_PATTERNS.iter().position(|p| low.contains(p)) else {
                continue;
            };
            let fact = cap_chars(sentence.trim_end_matches('.').trim(), FACT_MAX_CHARS);
            if facts.iter().any(|(_, f)| f.eq_ignore_ascii_case(&fact)) {
                continue;
            }
            if pattern < SINGULAR_FACTS {
                facts.retain(|(p, _)| *p != pattern);
            }
            facts.push((pattern, fact));
        }
    }
    facts.into_iter().map(|(_, f)| f).collect()
}

/// A sensible size for a memory summary fed back to a model.
pub const DEFAULT_MEMORY_CHARS: usize = 1200;
/// How many of the newest turns a summary keeps.
pub const MEMORY_TURNS: usize = 6;

/// What to carry into the next conversation: the facts the user
/// stated, then the last few turns, oldest first. Secret-looking
/// lines are dropped from both. The result never exceeds
/// `max_chars` characters; when room runs out the oldest turns go
/// first, then the oldest facts. Empty when there is nothing safe
/// to remember. `true` in a chat pair means the user said it.
pub fn summarize_memory(chat: &[(bool, String)], max_chars: usize) -> String {
    if max_chars == 0 {
        return String::new();
    }
    let mut facts = stated_facts(chat);
    let mut turns: Vec<String> = chat
        .iter()
        .rev()
        .take(MEMORY_TURNS)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .filter_map(|(from_user, text)| {
            let kept: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.is_empty() && !looks_like_secret(l)).collect();
            if kept.is_empty() {
                None
            } else {
                Some(format!("{}: {}", if *from_user { "User" } else { "Assistant" }, kept.join("\n")))
            }
        })
        .collect();
    let render = |facts: &[String], turns: &[String]| -> String {
        let mut sections = Vec::new();
        if !facts.is_empty() {
            let lines: Vec<String> = facts.iter().map(|f| format!("- {f}")).collect();
            sections.push(format!("Facts the user stated:\n{}", lines.join("\n")));
        }
        if !turns.is_empty() {
            sections.push(format!("Recent conversation:\n{}", turns.join("\n")));
        }
        sections.join("\n")
    };
    while render(&facts, &turns).chars().count() > max_chars {
        if turns.len() > 1 {
            turns.remove(0);
        } else if turns.len() == 1 {
            // One turn left: shorten it before giving up any fact.
            let over = render(&facts, &turns).chars().count() - max_chars;
            let room = turns[0].chars().count().saturating_sub(over);
            if room >= 24 {
                turns[0] = cap_chars(&turns[0], room);
            } else {
                turns.clear();
            }
        } else if facts.len() > 1 {
            facts.remove(0);
        } else {
            break;
        }
    }
    cap_chars(&render(&facts, &turns), max_chars)
}

/// One quick action offered for the window in front. `label` is the
/// English text and its i18n key; `prompt` is what gets sent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Suggestion {
    pub label: &'static str,
    pub prompt: String,
}

fn suggestion(label: &'static str, prompt: &str, title: &str) -> Suggestion {
    // The window title rides along as context, unless it looks like
    // it carries something that should not be sent anywhere.
    let clean: String = title.chars().filter(|c| !c.is_control() && *c != '"').collect();
    let clean = cap_chars(clean.trim(), 80);
    let prompt = if clean.is_empty() || looks_like_secret(&clean) { prompt.to_string() } else { format!("{prompt} (Window: \"{clean}\")") };
    Suggestion { label, prompt }
}

/// Quick actions for the active window, from its app name (an exe
/// name works: `Code.exe`, `chrome`) and title. Nothing at all when
/// the user has not opted in, and nothing for a window we do not
/// recognise — an unasked suggestion has to earn its place.
pub fn proactive_suggestions(app: &str, title: &str, opted_in: bool) -> Vec<Suggestion> {
    if !opted_in {
        return Vec::new();
    }
    let app = app.trim().to_lowercase();
    let app = app.rsplit(['\\', '/']).next().unwrap_or("").trim_end_matches(".exe").to_string();
    let title_low = title.to_lowercase();
    let is_app = |names: &[&str]| names.contains(&app.as_str());
    let title_has = |words: &[&str]| words.iter().any(|w| title_low.contains(w));
    let make = |items: &[(&'static str, &str)]| items.iter().map(|(label, prompt)| suggestion(label, prompt, title)).collect::<Vec<_>>();

    if title_has(&["youtube"]) {
        return make(&[("Summarize this video", "Summarize the video I am watching."), ("Key points", "List the key points of the video I am watching.")]);
    }
    if title_has(&["gmail", "outlook"]) || is_app(&["outlook", "thunderbird"]) {
        return make(&[("Summarize this email", "Summarize the email I have open."), ("Draft a reply", "Draft a reply to the email I have open.")]);
    }
    if is_app(&["code", "code - insiders", "cursor", "windsurf", "devenv", "idea64", "rustrover64", "webstorm64", "pycharm64", "sublime_text", "notepad++", "zed"])
        || title_has(&["visual studio code", " - cursor"])
    {
        return make(&[("Explain this code", "Explain the code I have open."), ("Find bugs", "Look for bugs in the code I have open."), ("Write tests", "Write tests for the code I have open.")]);
    }
    if is_app(&["windowsterminal", "wt", "powershell", "pwsh", "cmd", "conhost", "alacritty", "wezterm", "mintty"]) {
        return make(&[("Explain this output", "Explain the terminal output I am looking at."), ("Fix this error", "Help me fix the error in my terminal.")]);
    }
    if is_app(&["excel"]) || title_has(&["google sheets"]) {
        return make(&[("Explain this data", "Explain the spreadsheet data I have open."), ("Write a formula", "Help me write a formula for this spreadsheet.")]);
    }
    if is_app(&["winword", "notepad", "obsidian", "notion"]) || title_has(&["google docs"]) {
        return make(&[("Improve this text", "Improve the text I am writing."), ("Summarize this", "Summarize the document I have open.")]);
    }
    if is_app(&["whatsapp", "telegram", "discord", "slack", "teams", "ms-teams"]) {
        return make(&[("Draft a reply", "Draft a reply to the chat I have open.")]);
    }
    if is_app(&["chrome", "msedge", "firefox", "brave", "opera", "arc", "vivaldi"]) {
        return make(&[("Summarize this page", "Summarize the page I have open."), ("Explain simply", "Explain the page I have open in simple words.")]);
    }
    if is_app(&["explorer"]) && !title.trim().is_empty() {
        return make(&[("Help organize files", "Help me organize the files in this folder.")]);
    }
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chat(turns: &[(bool, &str)]) -> Vec<(bool, String)> {
        turns.iter().map(|(u, t)| (*u, t.to_string())).collect()
    }

    #[test]
    fn presence_labels_and_kinds() {
        assert_eq!(Presence::default(), Presence::Idle);
        for p in Presence::ALL {
            assert_eq!(Presence::from_id(p.id()), Some(p));
            assert!(!p.label_key().is_empty());
        }
        assert_eq!(Presence::from_id("nope"), None);
        assert!(Presence::Thinking.busy() && Presence::Working.busy() && Presence::Listening.busy());
        assert!(!Presence::Idle.busy() && !Presence::Done.busy());
        assert!(Presence::WaitingApproval.waits());
        assert!(Presence::Done.finished() && Presence::Failed.finished() && !Presence::Idle.finished());
    }

    #[test]
    fn reveal_lands_words_whole() {
        let text = "hello brave new world";
        // 100 chars/sec: at 30ms the budget is 3 chars, mid-"hello",
        // so the whole word shows.
        assert_eq!(reveal(text, 30, 100), Reveal { shown_chars: 5, done: false });
        assert_eq!(revealed_text(text, 30, 100), "hello");
        // At 110ms the budget is 11 chars: "hello brave" exactly.
        assert_eq!(revealed_text(text, 110, 100), "hello brave");
        assert_eq!(reveal(text, 0, 100).shown_chars, 0);
        assert!(reveal(text, 10_000, 100).done);
        assert_eq!(revealed_text(text, 10_000, 100), text);
        // No speed limit, and no text, both mean done.
        assert_eq!(reveal(text, 0, 0), Reveal { shown_chars: 21, done: true });
        assert_eq!(reveal("", 0, 100), Reveal { shown_chars: 0, done: true });
        assert_eq!(reveal_ms(text, 100), 210);
        assert_eq!(reveal_ms(text, 0), 0);
    }

    #[test]
    fn reveal_counts_chars_not_bytes_and_streams_long_words() {
        let text = "héllo wörld";
        assert_eq!(revealed_text(text, 50, 100), "héllo");
        // A 40-char token is not dumped at once by the word rule.
        let link = "x".repeat(40);
        assert_eq!(reveal(&link, 100, 100).shown_chars, 10);
        // Monotonic: more time never shows less.
        let mut last = 0;
        for ms in (0..=500).step_by(17) {
            let shown = reveal("one two three four five six", ms, 90).shown_chars;
            assert!(shown >= last);
            last = shown;
        }
    }

    #[test]
    fn facts_come_from_the_user_only() {
        let c = chat(&[
            (true, "Hi, my name is Yasir. I live in Dubai."),
            (false, "Nice to meet you. I prefer short answers myself."),
            (true, "I prefer simple English. Do I like tea?"),
            (true, "Actually, my name is Muhammad Yasir."),
        ]);
        let facts = stated_facts(&c);
        // The newer name replaces the older; the assistant's own
        // "preference" and the question never land.
        assert_eq!(facts, ["I live in Dubai", "I prefer simple English", "Actually, my name is Muhammad Yasir"]);
    }

    #[test]
    fn secrets_never_reach_the_summary() {
        let c = chat(&[
            (true, "Remember that my api key is sk-1234567890abcdef. I prefer dark mode."),
            (true, "the password is example-value\nI live in Dubai"),
            (false, "Your token abcdefghijklmnopqrstuvwxyz0123456789 was saved."),
            (true, "thanks"),
        ]);
        let summary = summarize_memory(&c, DEFAULT_MEMORY_CHARS);
        assert!(!summary.contains("sk-"), "{summary}");
        assert!(!summary.contains("example-value"), "{summary}");
        assert!(!summary.contains("abcdefghijklmnopqrstuvwxyz0123"), "{summary}");
        assert!(summary.contains("I prefer dark mode"), "{summary}");
        assert!(summary.contains("I live in Dubai"), "{summary}");
        assert!(looks_like_secret("my password is x"));
        assert!(looks_like_secret("Authorization: Bearer abc"));
        assert!(!looks_like_secret("I live in Dubai and like tea"));
    }

    #[test]
    fn summary_keeps_last_turns_and_fits_the_cap() {
        let mut turns: Vec<(bool, String)> = (0..20).map(|i| (i % 2 == 0, format!("turn {i} {}", "word ".repeat(30)))).collect();
        turns.insert(0, (true, "My name is Yasir.".into()));
        let summary = summarize_memory(&turns, 400);
        assert!(summary.chars().count() <= 400, "{}", summary.chars().count());
        assert!(summary.contains("My name is Yasir"), "{summary}");
        assert!(summary.contains("turn 19"), "{summary}");
        assert!(!summary.contains("turn 0"), "{summary}");
        assert_eq!(summarize_memory(&turns, 0), "");
        assert_eq!(summarize_memory(&[], 400), "");
        // Nothing safe to keep means empty, not a heading alone.
        assert_eq!(summarize_memory(&chat(&[(true, "password: example-value")]), 400), "");
    }

    #[test]
    fn suggestions_need_opt_in_and_a_known_window() {
        assert!(proactive_suggestions("Code.exe", "main.rs - Visual Studio Code", false).is_empty());
        assert!(proactive_suggestions("some-random-app", "whatever", true).is_empty());
        assert!(proactive_suggestions("", "", true).is_empty());
        let editor = proactive_suggestions(r"C:\Users\y\AppData\Local\Programs\Code.exe", "main.rs - Visual Studio Code", true);
        assert_eq!(editor.len(), 3);
        assert_eq!(editor[0].label, "Explain this code");
        assert!(editor[0].prompt.contains("main.rs"), "{}", editor[0].prompt);
        let browser = proactive_suggestions("chrome", "Rust news - YouTube", true);
        assert_eq!(browser[0].label, "Summarize this video");
        let mail = proactive_suggestions("msedge", "Inbox - Gmail", true);
        assert_eq!(mail[0].label, "Summarize this email");
        // A secret-looking title is never quoted into a prompt.
        let odd = proactive_suggestions("chrome", "password reset token abc", true);
        assert!(!odd[0].prompt.contains("password"), "{}", odd[0].prompt);
    }
}
