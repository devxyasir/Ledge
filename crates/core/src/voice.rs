//! The voice engine layer: how a chosen engine becomes a command,
//! whether that command can run at all, and what happens when it
//! cannot. Pure, so the exact arguments sherpa-onnx and whisper.cpp
//! are handed can be tested without either program installed.
//!
//! Argument shapes verified against the official examples:
//! sherpa-onnx Kokoro (k2-fsa/sherpa-onnx, tts pretrained models):
//!   sherpa-onnx-offline-tts --kokoro-model=…/model.onnx
//!     --kokoro-voices=…/voices.bin --kokoro-tokens=…/tokens.txt
//!     --kokoro-data-dir=…/espeak-ng-data --num-threads=2 --sid=0
//!     --output-filename=out.wav "the words"
//! whisper.cpp (ggml-org/whisper.cpp, examples/cli):
//!   whisper-cli -m ggml-small-q5_1.bin -l auto -f voice.wav -nt
use crate::agent::{AgentCfg, SttEngine, TtsEngine};

/// Split a user-written local command into program and arguments,
/// honouring double quotes, so `--kokoro-model="C:\a b\model.onnx"`
/// stays one argument. No shell is involved.
pub fn split_cmd(cmd: &str) -> Vec<String> {
    let mut out = vec![];
    let mut cur = String::new();
    let mut quoted = false;
    for ch in cmd.chars() {
        match ch {
            '"' => quoted = !quoted,
            ' ' | '\t' if !quoted => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            _ => cur.push(ch),
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// Expand a command template's `{name}` places and split it into
/// program and arguments. The words are substituted after splitting,
/// so speech with spaces or quotes in it stays one argument.
pub fn expand(template: &str, places: &[(&str, &str)]) -> Vec<String> {
    split_cmd(template)
        .iter()
        .map(|a| {
            let mut a = a.clone();
            for (name, value) in places {
                a = a.replace(&format!("{{{name}}}"), value);
            }
            a
        })
        .collect()
}

/// Who speaks: the engine the user actually chose. Picking a named
/// Windows voice is choosing the Windows engine, whatever local
/// program is also installed; that is the bug where a preview with
/// David selected ran Kokoro and failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Speaker {
    Windows,
    Local,
}

pub fn speaker(cfg: &AgentCfg, named_voice: Option<&str>) -> Speaker {
    if named_voice.is_some() || cfg.tts_engine == TtsEngine::Windows || cfg.tts_cmd.trim().is_empty() {
        Speaker::Windows
    } else {
        Speaker::Local
    }
}

/// Whether listening runs on this PC or goes to the provider.
pub fn local_listener(cfg: &AgentCfg) -> bool {
    cfg.stt_engine != SttEngine::Provider && !cfg.stt_cmd.trim().is_empty()
}

/// The files a local voice command names, for the health check:
/// its program and every `--flag=path` / `-m path` model file.
/// Places like `{output}` are Ledge's to fill, not files to check.
pub fn named_files(template: &str) -> Vec<String> {
    let parts = split_cmd(template);
    let mut out = Vec::new();
    let mut it = parts.iter().peekable();
    if let Some(prog) = it.next() {
        if prog.contains(['\\', '/']) {
            out.push(prog.clone());
        }
    }
    while let Some(arg) = it.next() {
        if let Some((flag, value)) = arg.split_once('=') {
            if flag.starts_with("--") && value.contains(['\\', '/']) && !value.contains('{') {
                out.push(value.to_string());
            }
        } else if matches!(arg.as_str(), "-m" | "--model" | "-f" | "--file") {
            if let Some(value) = it.peek() {
                if value.contains(['\\', '/']) && !value.contains('{') {
                    out.push((*value).clone());
                }
            }
        }
    }
    out
}

/// Engine health, decided from which named files are missing. The
/// shell stats the files; the words and the decision live here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Health {
    Ready,
    /// The command names files that are not there: a half-finished
    /// install, a moved folder. Named so the user can repair it.
    Missing(Vec<String>),
    /// No local command at all: the Windows voice / provider speaks.
    NotLocal,
}

pub fn health(template: &str, exists: impl Fn(&str) -> bool) -> Health {
    if template.trim().is_empty() {
        return Health::NotLocal;
    }
    let missing: Vec<String> = named_files(template).into_iter().filter(|f| !exists(f)).collect();
    if missing.is_empty() {
        Health::Ready
    } else {
        Health::Missing(missing)
    }
}

/// The short reason shown when a local program fails: its last
/// non-empty stderr line, trimmed, never a wall of text. The full
/// stderr goes to the voice log.
pub fn short_reason(stderr: &str) -> String {
    stderr.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("").trim().chars().take(180).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::setup::{kokoro_command, whisper_command};

    #[test]
    fn kokoro_arguments_match_the_official_example() {
        let cmd = kokoro_command(r"C:\Ledge\voice\sherpa-onnx-offline-tts.exe", r"C:\Ledge\voice\kokoro-en-v0_19");
        let argv = expand(&cmd, &[("output", r"C:\Temp\out.wav"), ("text", "Hello there, Yasir"), ("lang", "en")]);
        assert_eq!(
            argv,
            [
                r"C:\Ledge\voice\sherpa-onnx-offline-tts.exe",
                r"--kokoro-model=C:\Ledge\voice\kokoro-en-v0_19\model.onnx",
                r"--kokoro-voices=C:\Ledge\voice\kokoro-en-v0_19\voices.bin",
                r"--kokoro-tokens=C:\Ledge\voice\kokoro-en-v0_19\tokens.txt",
                r"--kokoro-data-dir=C:\Ledge\voice\kokoro-en-v0_19\espeak-ng-data",
                "--num-threads=2",
                "--sid=0",
                r"--output-filename=C:\Temp\out.wav",
                "Hello there, Yasir",
            ]
        );
    }

    #[test]
    fn whisper_arguments_match_the_official_example() {
        let cmd = whisper_command(r"C:\Ledge\voice\whisper-cli.exe", r"C:\Ledge\voice\ggml-small-q5_1.bin");
        let argv = expand(&cmd, &[("file", r"C:\Temp\voice.wav"), ("lang", "auto")]);
        assert_eq!(argv, [r"C:\Ledge\voice\whisper-cli.exe", "-m", r"C:\Ledge\voice\ggml-small-q5_1.bin", "-l", "auto", "-f", r"C:\Temp\voice.wav", "-nt"]);
    }

    #[test]
    fn paths_with_spaces_and_words_with_quotes_stay_whole() {
        let cmd = kokoro_command(r"C:\My Programs\sherpa-onnx-offline-tts.exe", r"C:\My Models\kokoro-en-v0_19");
        let argv = expand(&cmd, &[("output", r"C:\Temp\out.wav"), ("text", "say \"hi\" now"), ("lang", "en")]);
        assert_eq!(argv[0], r"C:\My Programs\sherpa-onnx-offline-tts.exe");
        assert_eq!(argv[1], r"--kokoro-model=C:\My Models\kokoro-en-v0_19\model.onnx");
        assert_eq!(argv.last().unwrap(), "say \"hi\" now");
    }

    #[test]
    fn a_named_windows_voice_never_runs_the_local_program() {
        let mut cfg = AgentCfg { tts_engine: TtsEngine::Kokoro, ..Default::default() };
        cfg.tts_cmd = "sherpa-onnx-offline-tts --output-filename={output} {text}".into();
        // David selected for the preview: Windows speaks.
        assert_eq!(speaker(&cfg, Some("Microsoft David")), Speaker::Windows);
        assert_eq!(speaker(&cfg, Some("")), Speaker::Windows, "Auto preview is a Windows voice too");
        // No named voice: the chosen engine speaks.
        assert_eq!(speaker(&cfg, None), Speaker::Local);
        cfg.tts_engine = TtsEngine::Windows;
        assert_eq!(speaker(&cfg, None), Speaker::Windows);
        cfg.tts_engine = TtsEngine::Kokoro;
        cfg.tts_cmd.clear();
        assert_eq!(speaker(&cfg, None), Speaker::Windows, "no command, no local run");
    }

    #[test]
    fn health_names_the_missing_files() {
        let cmd = kokoro_command(r"C:\Ledge\sherpa.exe", r"C:\Ledge\kokoro-en-v0_19");
        assert_eq!(health(&cmd, |_| true), Health::Ready);
        match health(&cmd, |f| !f.ends_with("voices.bin")) {
            Health::Missing(m) => assert_eq!(m, [r"C:\Ledge\kokoro-en-v0_19\voices.bin"]),
            other => panic!("{other:?}"),
        }
        assert_eq!(health("", |_| false), Health::NotLocal);
        // A bare program name is found through PATH, not stat-ed here.
        assert_eq!(health("whisper-cli -m ggml-tiny.bin -l {lang} -f {file}", |_| false), Health::Ready);
        let cmd = whisper_command(r"C:\Ledge\whisper-cli.exe", r"C:\Ledge\ggml-tiny.bin");
        assert!(matches!(health(&cmd, |f| f.ends_with(".exe")), Health::Missing(m) if m.len() == 1));
    }

    #[test]
    fn the_short_reason_is_the_last_line() {
        assert_eq!(short_reason("loading\nError in generating audio\n"), "Error in generating audio");
        assert_eq!(short_reason(""), "");
    }
}
