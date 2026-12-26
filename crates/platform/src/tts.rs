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
        let _ = say(&text, lang, &voice_name);
    });
}

fn say(text: &str, lang: &str, voice_name: &str) -> Result<()> {
    let synth = SpeechSynthesizer::new()?;
    if let Ok(voices) = SpeechSynthesizer::AllVoices() {
        let all: Vec<_> = (0..voices.Size().unwrap_or(0)).filter_map(|i| voices.GetAt(i).ok()).collect();
        // By name first: "Microsoft Zira" also matches a display name like
        // "Microsoft Zira - English (United States)".
        let wanted = voice_name.trim().to_lowercase();
        let named = (!wanted.is_empty()).then(|| all.iter().find(|v| v.DisplayName().map(|n| n.to_string().to_lowercase().contains(&wanted)).unwrap_or(false))).flatten();
        match named {
            Some(voice) => {
                let _ = synth.SetVoice(voice);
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
    Ok(())
}
