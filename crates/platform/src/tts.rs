//! Speaking replies aloud. The Windows voice by default, in the language asked
//! for when Windows has a voice for it; a local model such as Kokoro-82M can
//! be put in its place from Settings.
use windows::core::*;
use windows::Media::Playback::MediaPlayer;
use windows::Media::SpeechSynthesis::SpeechSynthesizer;

/// Speak `text` now, on its own thread. `lang` is a Whisper-style code:
/// "en", "ur" or "hi". Roman Urdu is spoken with the Urdu voice if present,
/// else the Hindi voice, else the default voice. A non-empty `voice_name`
/// (like "Microsoft Asma") wins when Windows has a voice by that name;
/// when it does not, the language decides as above.
pub fn speak(text: String, lang: &'static str, voice_name: String) {
    crate::util::thread("speak", move || {
        let _ = say(&text, lang, &voice_name, false);
    });
}

/// Speak now on this thread and say what happened: the display name of the
/// voice that spoke, or why nothing spoke. With `exact`, a named voice
/// Windows does not have is an error, never a silent swap for another
/// voice: the preview in Settings must prove the voice it names.
pub fn speak_now(text: &str, lang: &str, voice_name: &str, exact: bool) -> std::result::Result<String, String> {
    say(text, lang, voice_name, exact).map_err(|e| format!("Windows could not speak ({e}). Check the sound output, then try again."))
}

/// Play a WAV file now on this thread, for a local voice that writes one
/// (Kokoro through sherpa-onnx). Errors are plain words for Settings.
pub fn play_file_now(path: &std::path::Path) -> std::result::Result<(), String> {
    use windows::Win32::Media::Audio::{PlaySoundW, SND_FILENAME, SND_NODEFAULT, SND_SYNC};
    let wide: Vec<u16> = path.to_string_lossy().encode_utf16().chain([0]).collect();
    let ok = unsafe { PlaySoundW(PCWSTR(wide.as_ptr()), None, SND_FILENAME | SND_SYNC | SND_NODEFAULT) };
    if ok.as_bool() {
        Ok(())
    } else {
        Err(format!("The voice file {} could not be played. Check the sound output, then try again.", path.display()))
    }
}

fn say(text: &str, lang: &str, voice_name: &str, exact: bool) -> Result<String> {
    let synth = SpeechSynthesizer::new()?;
    let mut used = String::new();
    if let Ok(voices) = SpeechSynthesizer::AllVoices() {
        let all: Vec<_> = (0..voices.Size().unwrap_or(0)).filter_map(|i| voices.GetAt(i).ok()).collect();
        // By name first: "Microsoft Zira" also matches a display name like
        // "Microsoft Zira - English (United States)".
        let wanted = voice_name.trim().to_lowercase();
        let named = (!wanted.is_empty()).then(|| all.iter().find(|v| v.DisplayName().map(|n| n.to_string().to_lowercase().contains(&wanted)).unwrap_or(false))).flatten();
        match named {
            Some(voice) => {
                let _ = synth.SetVoice(voice);
                used = voice.DisplayName().map(|n| n.to_string()).unwrap_or_default();
            }
            None if exact && !wanted.is_empty() => {
                return Err(Error::new(HRESULT(0x80004005u32 as i32), format!("{voice_name} is not installed in Windows. Add it in Windows Settings, Time & language, Speech, or pick Auto.")));
            }
            None => {
                let want: &[&str] = match lang {
                    "ur" => &["ur", "hi"],
                    "hi" => &["hi", "ur"],
                    _ => &["en"],
                };
                for prefix in want {
                    let found = all.iter().find(|v| v.Language().map(|l| l.to_string().to_lowercase().starts_with(prefix)).unwrap_or(false));
                    if let Some(voice) = found {
                        let _ = synth.SetVoice(voice);
                        used = voice.DisplayName().map(|n| n.to_string()).unwrap_or_default();
                        break;
                    }
                }
            }
        }
    }
    let stream = synth.SynthesizeTextToStreamAsync(&HSTRING::from(text))?.join()?;
    let player = MediaPlayer::new()?;
    player.SetStreamSource(&stream)?;
    player.Play()?;
    // Keep the player alive while it speaks: about 14 characters a second.
    let seconds = (text.chars().count() as f64 / 14.0).clamp(1.0, 120.0);
    std::thread::sleep(std::time::Duration::from_secs_f64(seconds));
    if used.is_empty() {
        used = synth.Voice().and_then(|v| v.DisplayName()).map(|n| n.to_string()).unwrap_or_default();
    }
    Ok(used)
}
