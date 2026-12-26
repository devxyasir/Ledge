//! Installing the local voice models and the coding tools, from Settings.
//! The catalogue here is the whole truth about what Ledge may fetch or run:
//! official download addresses, exact sizes and checksums where the source
//! publishes them, and the one fixed command per tool. Nothing here runs
//! by itself; the shell starts an install only after the user reads the
//! consent row and presses Install now.
use crate::agent::{AgentCfg, SttEngine, TtsEngine};

/// One thing Settings can install or detect.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Item {
    WhisperTiny,
    WhisperBase,
    WhisperSmall,
    Kokoro,
    Router,
    OpenCode,
    Codex,
    Claude,
    Node,
    Python,
}
impl Item {
    pub const VOICE: [Item; 4] = [Item::WhisperTiny, Item::WhisperBase, Item::WhisperSmall, Item::Kokoro];
    pub const TOOLS: [Item; 4] = [Item::Router, Item::OpenCode, Item::Codex, Item::Claude];
    pub const RUNTIMES: [Item; 2] = [Item::Node, Item::Python];
    pub fn id(self) -> &'static str {
        match self {
            Item::WhisperTiny => "whisper-tiny",
            Item::WhisperBase => "whisper-base",
            Item::WhisperSmall => "whisper-small",
            Item::Kokoro => "kokoro",
            Item::Router => "9router",
            Item::OpenCode => "opencode",
            Item::Codex => "codex",
            Item::Claude => "claude",
            Item::Node => "node",
            Item::Python => "python",
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Item::WhisperTiny => "Whisper tiny model",
            Item::WhisperBase => "Whisper base model",
            Item::WhisperSmall => "Whisper small model",
            Item::Kokoro => "Kokoro-82M voice",
            Item::Router => "9Router",
            Item::OpenCode => "OpenCode",
            Item::Codex => "Codex",
            Item::Claude => "Claude Code",
            Item::Node => "Node.js LTS",
            Item::Python => "Python 3.12",
        }
    }
    /// The whisper model file this item installs, if it is one.
    pub fn model_file(self) -> Option<&'static str> {
        match self {
            Item::WhisperTiny => Some("ggml-tiny.bin"),
            Item::WhisperBase => Some("ggml-base.bin"),
            Item::WhisperSmall => Some("ggml-small-q5_1.bin"),
            _ => None,
        }
    }
    pub fn stt_engine(self) -> Option<SttEngine> {
        match self {
            Item::WhisperTiny => Some(SttEngine::WhisperTiny),
            Item::WhisperBase => Some(SttEngine::WhisperBase),
            Item::WhisperSmall => Some(SttEngine::WhisperSmall),
            _ => None,
        }
    }
    /// The fixed command an install runs, for the npm tools. Shown word
    /// for word on the consent row; the shell runs exactly this, as fixed
    /// arguments, never through a shell string the user typed.
    pub fn command(self) -> Option<&'static str> {
        match self {
            Item::Router => Some(crate::router::INSTALL_COMMAND),
            Item::OpenCode => Some("npm install -g opencode-ai"),
            Item::Codex => Some("npm install -g @openai/codex"),
            Item::Claude => Some("npm install -g @anthropic-ai/claude-code"),
            Item::Node => Some("winget install --id OpenJS.NodeJS.LTS -e"),
            Item::Python => Some("winget install --id Python.Python.3.12 -e"),
            _ => None,
        }
    }
    /// The npm package name, for reading its installed version back.
    pub fn package(self) -> Option<&'static str> {
        match self {
            Item::Router => Some("9router"),
            Item::OpenCode => Some("opencode-ai"),
            Item::Codex => Some("@openai/codex"),
            Item::Claude => Some("@anthropic-ai/claude-code"),
            _ => None,
        }
    }
    /// Program names that prove the tool is here, looked for on PATH and
    /// in the npm folder. Detection never runs the program.
    pub fn programs(self) -> &'static [&'static str] {
        match self {
            Item::Router => &["9router.cmd", "9router.exe", "9router"],
            Item::OpenCode => &["opencode.exe", "opencode.cmd", "opencode.bat", "opencode"],
            Item::Codex => &["codex.exe", "codex.cmd", "codex.bat", "codex"],
            Item::Claude => &["claude.exe", "claude.cmd", "claude.bat", "claude"],
            Item::Node => &["node.exe"],
            Item::Python => &["python.exe", "python3.exe"],
            _ => &[],
        }
    }
    /// Where to read about it, and the manual way in.
    pub fn official_url(self) -> &'static str {
        match self {
            Item::WhisperTiny | Item::WhisperBase | Item::WhisperSmall => "https://github.com/ggml-org/whisper.cpp",
            Item::Kokoro => "https://github.com/k2-fsa/sherpa-onnx",
            Item::Router => crate::router::INSTALL_URL,
            Item::OpenCode => crate::router::OPENCODE_INSTALL_URL,
            Item::Codex => "https://github.com/openai/codex",
            Item::Claude => "https://code.claude.com/docs/en/setup",
            Item::Node => "https://nodejs.org/en/download",
            Item::Python => "https://www.python.org/downloads/",
        }
    }
    /// Downloads this item needs, in order. The runtime program comes
    /// first, so a model never lands without the program that runs it.
    pub fn downloads(self) -> &'static [Download] {
        match self {
            Item::WhisperTiny => &[WHISPER_RUNTIME, WHISPER_TINY],
            Item::WhisperBase => &[WHISPER_RUNTIME, WHISPER_BASE],
            Item::WhisperSmall => &[WHISPER_RUNTIME, WHISPER_SMALL],
            Item::Kokoro => &[SHERPA_RUNTIME, KOKORO_MODEL],
            Item::Node => &[NODE_PORTABLE],
            Item::Python => &[PYTHON_PORTABLE],
            _ => &[],
        }
    }
    /// The winget package id for a runtime, when winget is present.
    pub fn winget_id(self) -> Option<&'static str> {
        match self {
            Item::Node => Some("OpenJS.NodeJS.LTS"),
            Item::Python => Some("Python.Python.3.12"),
            _ => None,
        }
    }
    pub fn is_runtime(self) -> bool {
        matches!(self, Item::Node | Item::Python)
    }
    /// About how much an install fetches, for the consent row.
    pub fn approx_bytes(self) -> u64 {
        self.downloads().iter().map(|d| d.bytes.unwrap_or(d.approx)).sum()
    }
}

/// One file fetched from its official home.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Download {
    /// Short label for progress and the log, like "ggml-tiny.bin".
    pub label: &'static str,
    pub url: &'static str,
    /// Exact size, when the source states it; checked after download.
    pub bytes: Option<u64>,
    /// About the size, for the consent row when no exact size is pinned.
    pub approx: u64,
    /// Exact SHA-256, when the source publishes one we could verify.
    pub sha256: Option<&'static str>,
    pub kind: Kind,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A whisper model file, moved into place as it is.
    Model,
    /// The whisper.cpp Windows program archive (whisper-cli and DLLs).
    WhisperRuntime,
    /// The sherpa-onnx Windows program archive.
    SherpaRuntime,
    /// The Kokoro model archive (model, voices, tokens, espeak data).
    KokoroModel,
    NodeRuntime,
    PythonRuntime,
}

/// whisper.cpp Windows x64 program, pinned to one official release so the
/// address cannot drift. The archive holds Release/whisper-cli.exe with
/// its DLLs; no checksum is published for it that we could verify, so the
/// extracted program is checked by name instead.
pub const WHISPER_RUNTIME: Download = Download {
    label: "whisper.cpp program",
    url: "https://github.com/ggml-org/whisper.cpp/releases/download/b5907/whisper-bin-x64.zip",
    bytes: None,
    approx: 9_000_000,
    sha256: None,
    kind: Kind::WhisperRuntime,
};
/// The models, from the official ggerganov/whisper.cpp Hugging Face repo,
/// with the exact sizes and SHA-256 sums that repo publishes.
pub const WHISPER_TINY: Download = Download {
    label: "ggml-tiny.bin",
    url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-tiny.bin",
    bytes: Some(77_691_713),
    approx: 77_691_713,
    sha256: Some("be07e048e1e599ad46341c8d2a135645097a538221678b7acdd1b1919c6e1b21"),
    kind: Kind::Model,
};
pub const WHISPER_BASE: Download = Download {
    label: "ggml-base.bin",
    url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-base.bin",
    bytes: Some(147_951_465),
    approx: 147_951_465,
    sha256: Some("60ed5bc3dd14eea856493d334349b405782ddcaf0028d4b5df4088345fba2efe"),
    kind: Kind::Model,
};
pub const WHISPER_SMALL: Download = Download {
    label: "ggml-small-q5_1.bin",
    url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-small-q5_1.bin",
    bytes: Some(190_085_487),
    approx: 190_085_487,
    sha256: Some("ae85e4a935d7a567bd102fe55afc16bb595bdb618e11b2fc7591bc08120411bb"),
    kind: Kind::Model,
};
/// sherpa-onnx Windows x64 program with text-to-speech, pinned to one
/// official release. Shared libraries, static C runtime (MT), so nothing
/// else has to be installed for it to run.
pub const SHERPA_RUNTIME: Download = Download {
    label: "sherpa-onnx program",
    url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/v2.0.4/sherpa-onnx-v2.0.4-win-x64-shared-MT-Release.tar.bz2",
    bytes: None,
    approx: 25_000_000,
    sha256: None,
    kind: Kind::SherpaRuntime,
};
/// Kokoro-82M English model pack from the official sherpa-onnx model
/// release. English only, and Settings says so. Sources disagree on its
/// checksum, so none is pinned; the extracted files are checked by name
/// and the archive size is shown while it downloads.
pub const KOKORO_MODEL: Download = Download {
    label: "Kokoro-82M English model",
    url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/tts-models/kokoro-en-v0_19.tar.bz2",
    bytes: None,
    approx: 320_000_000,
    sha256: None,
    kind: Kind::KokoroModel,
};

/// Portable Node.js LTS for when winget is missing: official nodejs.org
/// zip, unpacked into Ledge's own tools folder. Ledge adds it to PATH
/// only for programs Ledge itself starts; the system PATH is untouched.
pub const NODE_PORTABLE: Download =
    Download { label: "Node.js portable", url: "https://nodejs.org/dist/v22.14.0/node-v22.14.0-win-x64.zip", bytes: None, approx: 32_000_000, sha256: None, kind: Kind::NodeRuntime };
/// Portable Python embeddable package from python.org, same rules.
pub const PYTHON_PORTABLE: Download =
    Download { label: "Python portable", url: "https://www.python.org/ftp/python/3.12.8/python-3.12.8-embed-amd64.zip", bytes: None, approx: 11_000_000, sha256: None, kind: Kind::PythonRuntime };

/// A version number out of `node --version` / `python --version` output
/// (`v22.14.0`, `Python 3.12.8`), or None when it says nothing usable.
pub fn runtime_version(text: &str) -> Option<String> {
    text.split_whitespace().find_map(|w| {
        let v = w.trim_start_matches('v');
        let parts: Vec<&str> = v.split('.').collect();
        (parts.len() >= 2 && parts.iter().all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))).then(|| v.to_string())
    })
}

/// Where one install stands. The shell holds one per item; this machine
/// keeps the moves honest, so a late progress message cannot revive a
/// cancelled install and Retry only follows a failure or a cancel.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Phase {
    #[default]
    Unknown,
    Missing,
    Installed(String),
    /// The consent row is open: exact command or downloads shown, nothing
    /// has run yet.
    Consent,
    Working {
        stage: String,
        done: u64,
        total: Option<u64>,
    },
    Failed {
        error: String,
        next: String,
    },
    Cancelled,
}
impl Phase {
    pub fn working(&self) -> bool {
        matches!(self, Phase::Working { .. })
    }
    pub fn can_install(&self) -> bool {
        matches!(self, Phase::Missing | Phase::Failed { .. } | Phase::Cancelled | Phase::Unknown)
    }
    /// Pressing Install opens the consent row first. From Installed it
    /// does nothing: there is a separate Repair path for that.
    pub fn ask(&mut self) -> bool {
        if self.can_install() {
            *self = Phase::Consent;
            true
        } else {
            false
        }
    }
    /// Repair of an installed item goes through the same consent row.
    pub fn ask_repair(&mut self) -> bool {
        if matches!(self, Phase::Installed(_)) {
            *self = Phase::Consent;
            true
        } else {
            self.ask()
        }
    }
    pub fn consent_back(&mut self, was_installed: bool) {
        if *self == Phase::Consent {
            *self = if was_installed { Phase::Installed(String::new()) } else { Phase::Missing };
        }
    }
    pub fn begin(&mut self, stage: String) -> bool {
        if *self != Phase::Consent && !self.working() {
            return false;
        }
        *self = Phase::Working { stage, done: 0, total: None };
        true
    }
    pub fn progress(&mut self, stage: String, done: u64, total: Option<u64>) {
        if self.working() {
            *self = Phase::Working { stage, done, total };
        }
    }
    pub fn finish(&mut self, detail: String) {
        if self.working() {
            *self = Phase::Installed(detail);
        }
    }
    pub fn fail(&mut self, error: String, next: String) {
        if self.working() || *self == Phase::Consent {
            *self = Phase::Failed { error, next };
        }
    }
    pub fn cancel(&mut self) {
        if self.working() {
            *self = Phase::Cancelled;
        }
    }
    /// Percent done, when a total is known. Never above 100, never a
    /// made-up number for a command install.
    pub fn percent(&self) -> Option<u32> {
        match self {
            Phase::Working { done, total: Some(total), .. } if *total > 0 => Some(((done.saturating_mul(100)) / total).min(100) as u32),
            _ => None,
        }
    }
}

/// Bytes in plain words: 78 MB, 1.2 GB. For consent rows and progress.
pub fn human_bytes(n: u64) -> String {
    const UNITS: [&str; 4] = ["B", "KB", "MB", "GB"];
    let mut v = n as f64;
    let mut u = 0;
    while v >= 1000.0 && u < UNITS.len() - 1 {
        v /= 1000.0;
        u += 1;
    }
    if u == 0 || v >= 100.0 {
        format!("{v:.0} {}", UNITS[u])
    } else {
        format!("{v:.1} {}", UNITS[u])
    }
}

/// May this archive entry be extracted under a staging folder? Absolute
/// paths, drive letters and `..` steps are refused before anything is
/// unpacked, so a hostile or broken archive cannot write outside it.
pub fn safe_entry(entry: &str) -> bool {
    let e = entry.replace('\\', "/");
    if e.is_empty() || e.starts_with('/') || e.contains(':') {
        return false;
    }
    e.split('/').all(|part| part != "..")
}

/// Quote one path for a local command field. The shell splits commands
/// honouring double quotes, so a path with spaces stays one argument.
pub fn quote(path: &str) -> String {
    format!("\"{}\"", path.replace('"', ""))
}

/// The speech-to-text command an installed whisper model is configured
/// with: the managed program, the managed model, no timestamps in the
/// output so the transcript is just the words.
pub fn whisper_command(program: &str, model: &str) -> String {
    format!("{} -m {} -l {{lang}} -f {{file}} -nt", quote(program), quote(model))
}

/// The text-to-speech command an installed Kokoro is configured with.
/// `{output}` is the WAV path Ledge hands over and then plays; `{text}`
/// is the words, one argument however many spaces they hold.
pub fn kokoro_command(program: &str, model_dir: &str) -> String {
    let d = model_dir.trim_end_matches(['\\', '/']);
    format!(
        "{} --kokoro-model={} --kokoro-voices={} --kokoro-tokens={} --kokoro-data-dir={} --num-threads=2 --sid=0 --output-filename={{output}} {{text}}",
        quote(program),
        quote(&format!("{d}\\model.onnx")),
        quote(&format!("{d}\\voices.bin")),
        quote(&format!("{d}\\tokens.txt")),
        quote(&format!("{d}\\espeak-ng-data")),
    )
}

/// Point the agent settings at a freshly installed voice item, returning
/// the settings as they were. If anything after this fails, the caller
/// puts the returned settings back: that is the config rollback, and no
/// user file is touched either way.
pub fn configure(cfg: &mut AgentCfg, item: Item, command: String) -> AgentCfg {
    let before = cfg.clone();
    match item {
        Item::WhisperTiny | Item::WhisperBase | Item::WhisperSmall => {
            if let Some(engine) = item.stt_engine() {
                cfg.stt_engine = engine;
            }
            cfg.stt_cmd = command;
        }
        Item::Kokoro => {
            cfg.tts_engine = TtsEngine::Kokoro;
            cfg.tts_cmd = command;
        }
        _ => {}
    }
    before
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_catalogue_points_at_official_sources_only() {
        for item in Item::VOICE.iter().chain(Item::TOOLS.iter()).chain(Item::RUNTIMES.iter()) {
            assert!(item.official_url().starts_with("https://"), "{}", item.id());
            for d in item.downloads() {
                assert!(
                    d.url.starts_with("https://github.com/")
                        || d.url.starts_with("https://huggingface.co/ggerganov/whisper.cpp/")
                        || d.url.starts_with("https://nodejs.org/dist/")
                        || d.url.starts_with("https://www.python.org/ftp/"),
                    "{} {}",
                    item.id(),
                    d.url
                );
                if let Some(sum) = d.sha256 {
                    assert_eq!(sum.len(), 64);
                    assert!(sum.chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()));
                    assert!(d.bytes.is_some(), "a checksum without an exact size");
                }
            }
        }
        // The model files keep the names the engine presets already use.
        assert_eq!(WHISPER_TINY.label, Item::WhisperTiny.model_file().unwrap());
        assert_eq!(WHISPER_BASE.label, Item::WhisperBase.model_file().unwrap());
        assert_eq!(WHISPER_SMALL.label, Item::WhisperSmall.model_file().unwrap());
        assert!(WHISPER_TINY.url.ends_with("ggml-tiny.bin"));
        assert!(WHISPER_SMALL.url.ends_with("ggml-small-q5_1.bin"));
        assert!(KOKORO_MODEL.url.contains("kokoro-en-v0_19"), "English pack, said plainly in Settings");
    }

    #[test]
    fn tool_commands_are_the_fixed_official_ones() {
        assert_eq!(Item::Router.command(), Some("npm install -g 9router"));
        assert_eq!(Item::OpenCode.command(), Some("npm install -g opencode-ai"), "OpenCode 1, the line Ledge connects to");
        assert_eq!(Item::Codex.command(), Some("npm install -g @openai/codex"));
        assert_eq!(Item::Claude.command(), Some("npm install -g @anthropic-ai/claude-code"));
        for item in Item::VOICE {
            assert_eq!(item.command(), None);
            assert_eq!(item.downloads().len(), 2, "program first, then the model");
        }
    }

    #[test]
    fn an_install_asks_first_and_only_moves_forward() {
        let mut p = Phase::Missing;
        assert!(!p.begin("x".into()), "no consent, no install");
        assert!(p.ask());
        assert!(p.begin("Downloading".into()));
        p.progress("Downloading".into(), 50, Some(200));
        assert_eq!(p.percent(), Some(25));
        p.progress("Downloading".into(), 500, Some(200));
        assert_eq!(p.percent(), Some(100), "never above 100");
        p.cancel();
        p.progress("Downloading".into(), 1, Some(2));
        assert_eq!(p, Phase::Cancelled, "late progress cannot revive a cancel");
        assert!(p.ask(), "retry asks again");
        assert!(p.begin("Downloading".into()));
        p.fail("no network".into(), "check the connection".into());
        assert!(p.ask());
        assert!(p.begin("Downloading".into()));
        p.finish("installed".into());
        assert!(!p.ask(), "installed items do not reinstall by accident");
        assert!(p.ask_repair(), "repair still asks first");
        p.consent_back(true);
        assert!(matches!(p, Phase::Installed(_)));
        // A command install has no honest percent.
        let mut q = Phase::Missing;
        q.ask();
        q.begin("Running npm".into());
        assert_eq!(q.percent(), None);
    }

    #[test]
    fn sizes_read_in_plain_words() {
        assert_eq!(human_bytes(0), "0 B");
        assert_eq!(human_bytes(77_691_713), "77.7 MB");
        assert_eq!(human_bytes(190_085_487), "190 MB");
        assert_eq!(human_bytes(1_500_000_000), "1.5 GB");
        assert!(Item::Kokoro.approx_bytes() > 300_000_000);
    }

    #[test]
    fn archive_entries_cannot_escape_the_staging_folder() {
        for good in ["Release/whisper-cli.exe", "kokoro-en-v0_19/model.onnx", "a/b/c.dll", "./x.txt"] {
            assert!(safe_entry(good), "{good}");
        }
        for bad in ["../evil.exe", "a/../../evil.exe", "/etc/passwd", "C:\\Windows\\evil.exe", "C:/evil.exe", "..\\evil.exe", ""] {
            assert!(!safe_entry(bad), "{bad}");
        }
    }

    #[test]
    fn configured_commands_quote_paths_with_spaces() {
        let cmd = whisper_command(r"C:\Users\A B\Ledge\tools\whisper\whisper-cli.exe", r"C:\Users\A B\Ledge\models\ggml-tiny.bin");
        assert_eq!(cmd, r#""C:\Users\A B\Ledge\tools\whisper\whisper-cli.exe" -m "C:\Users\A B\Ledge\models\ggml-tiny.bin" -l {lang} -f {file} -nt"#);
        let cmd = kokoro_command(r"C:\Ledge\sherpa\sherpa-onnx-offline-tts.exe", r"C:\Ledge\models\kokoro-en-v0_19");
        assert!(cmd.contains(r#"--kokoro-model="C:\Ledge\models\kokoro-en-v0_19\model.onnx""#));
        assert!(cmd.contains("--output-filename={output} {text}"));
        assert!(!cmd.contains("--text="), "sherpa takes the words as the last argument");
    }

    #[test]
    fn configure_can_be_rolled_back() {
        let mut cfg = AgentCfg { stt_cmd: "my own command".into(), ..Default::default() };
        let before = configure(&mut cfg, Item::WhisperBase, "managed".into());
        assert_eq!(cfg.stt_engine, SttEngine::WhisperBase);
        assert_eq!(cfg.stt_cmd, "managed");
        cfg = before;
        assert_eq!(cfg.stt_cmd, "my own command", "rollback restores the user's command");
        let before = configure(&mut cfg, Item::Kokoro, "kokoro cmd".into());
        assert_eq!(cfg.tts_engine, TtsEngine::Kokoro);
        cfg = before;
        assert_eq!(cfg.tts_engine, TtsEngine::Windows);
        // Tool installs never touch the voice fields.
        let before = configure(&mut cfg, Item::Codex, "ignored".into());
        assert_eq!(cfg.stt_cmd, before.stt_cmd);
        assert_eq!(cfg.tts_cmd, before.tts_cmd);
    }

    #[test]
    fn runtimes_install_by_winget_or_portable() {
        assert_eq!(Item::Node.winget_id(), Some("OpenJS.NodeJS.LTS"));
        assert_eq!(Item::Python.winget_id(), Some("Python.Python.3.12"));
        assert!(Item::Node.is_runtime() && Item::Python.is_runtime());
        assert_eq!(Item::Node.downloads()[0].kind, Kind::NodeRuntime);
        assert_eq!(Item::Python.downloads()[0].kind, Kind::PythonRuntime);
        assert_eq!(runtime_version("v22.14.0\n").as_deref(), Some("22.14.0"));
        assert_eq!(runtime_version("Python 3.12.8").as_deref(), Some("3.12.8"));
        assert_eq!(runtime_version("not a version"), None);
    }
}
