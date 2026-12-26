//! The microphone, only while the user has switched it on. Sound is held in memory
//! for one utterance at a time and handed to the shell as a small WAV; nothing is
//! written to disk here, and nothing leaves the computer from this module.
use crate::Post;
use ledge_core::agent::{Voice, VoiceEvent, VoiceGate};
use std::collections::VecDeque;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::*;

#[derive(Clone, Debug)]
pub enum Event {
    /// The microphone is open and waiting.
    Listening,
    /// Speech has started.
    Speaking,
    /// One finished utterance, as a 16 kHz mono WAV.
    Utterance(Vec<u8>),
    Stopped,
    Failed(String),
}

#[derive(Clone, Copy, Debug)]
pub enum Cmd {
    /// Follow these settings from now on.
    Tune {
        voice: Voice,
        sensitivity: f32,
        silence_ms: u32,
    },
    /// Push-to-talk: start recording, or stop and send what was said.
    Record,
    /// Record for this long, then hand the sample over: the speech-to-text
    /// test in Settings, which must not wait for a second press. Even a
    /// short or quiet sample is handed over, so the test shows exactly what
    /// the chosen engine made of it.
    RecordFor(u32),
    /// Throw the current manual recording away without an utterance.
    CancelRecording,
    Stop,
}

pub struct Mic(Sender<Cmd>);
impl Mic {
    pub fn send(&self, c: Cmd) {
        let _ = self.0.send(c);
    }
}

/// Start listening. The caller stops it the moment the user switches the mic off,
/// changes the mode to off, or quits; the thread then closes the device.
pub fn start(post: Post<Event>, voice: Voice, sensitivity: f32, silence_ms: u32) -> Mic {
    let (tx, rx) = channel::<Cmd>();
    crate::util::thread("microphone", move || {
        if let Err(e) = run(&rx, &post, voice, sensitivity, silence_ms) {
            post(Event::Failed(format!("The microphone could not be opened ({e}). Check Windows privacy settings for the microphone.")));
        }
        post(Event::Stopped);
    });
    Mic(tx)
}

const MAX_SECONDS: usize = 30;

fn run(rx: &Receiver<Cmd>, post: &Post<Event>, mut voice: Voice, sensitivity: f32, silence_ms: u32) -> Result<()> {
    unsafe {
        let e: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let d = e.GetDefaultAudioEndpoint(eCapture, eConsole)?;
        let c: IAudioClient = d.Activate(CLSCTX_ALL, None)?;
        let f = c.GetMixFormat()?;
        let (channels, rate, bits) = ((*f).nChannels as usize, (*f).nSamplesPerSec, (*f).wBitsPerSample);
        let r = c.Initialize(AUDCLNT_SHAREMODE_SHARED, 0, 2_000_000, 0, f, None);
        CoTaskMemFree(Some(f as _));
        r?;
        if bits != 32 || channels == 0 || rate == 0 {
            return Err(Error::new(HRESULT(0x80004005u32 as i32), "unsupported microphone format"));
        }
        let cap: IAudioCaptureClient = c.GetService()?;
        c.Start()?;
        post(Event::Listening);
        let mut gate = VoiceGate::new(sensitivity, silence_ms);
        let started = Instant::now();
        // A little sound from just before speech was noticed, so the first word is whole.
        let mut ring: VecDeque<f32> = VecDeque::new();
        let preroll = (rate as usize) * 3 / 10;
        let mut take: Vec<f32> = vec![];
        let mut manual = false;
        // A timed test recording ends at this moment, second press or not.
        let mut timed_until: Option<Instant> = None;
        let result = 'outer: loop {
            while let Ok(cmd) = rx.try_recv() {
                match cmd {
                    Cmd::Stop => break 'outer Ok(()),
                    Cmd::Tune { voice: v, sensitivity, silence_ms } => {
                        voice = v;
                        gate = VoiceGate::new(sensitivity, silence_ms);
                        manual = false;
                        timed_until = None;
                        take.clear();
                    }
                    Cmd::RecordFor(ms) => {
                        manual = true;
                        timed_until = Some(Instant::now() + Duration::from_millis(u64::from(ms)));
                        take.clear();
                        post(Event::Speaking);
                    }
                    Cmd::CancelRecording => {
                        manual = false;
                        timed_until = None;
                        take.clear();
                        post(Event::Listening);
                    }
                    Cmd::Record => {
                        timed_until = None;
                        if manual {
                            manual = false;
                            if take.len() > rate as usize / 4 {
                                post(Event::Utterance(wav(&take, rate)));
                            }
                            take.clear();
                            post(Event::Listening);
                        } else if voice == Voice::PushToTalk {
                            manual = true;
                            take.clear();
                            post(Event::Speaking);
                        }
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(30));
            let mut level = 0.0f32;
            let mut heard = 0usize;
            while cap.GetNextPacketSize()? > 0 {
                let (mut p, mut n, mut flags) = (std::ptr::null_mut(), 0u32, 0u32);
                cap.GetBuffer(&mut p, &mut n, &mut flags, None, None)?;
                let silent = flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || p.is_null();
                for i in 0..n as usize {
                    let s = if silent { 0.0 } else { (0..channels).map(|k| *(p as *const f32).add(i * channels + k)).sum::<f32>() / channels as f32 };
                    level += s * s;
                    heard += 1;
                    ring.push_back(s);
                    if ring.len() > preroll {
                        ring.pop_front();
                    }
                    if manual || gate.speaking() {
                        take.push(s);
                    }
                }
                cap.ReleaseBuffer(n)?;
            }
            if heard > 0 {
                level = (level / heard as f32).sqrt();
            }
            if manual {
                let timed_out = timed_until.is_some_and(|t| Instant::now() >= t);
                if timed_out || take.len() > rate as usize * MAX_SECONDS {
                    manual = false;
                    timed_until = None;
                    post(Event::Utterance(wav(&take, rate)));
                    take.clear();
                    post(Event::Listening);
                }
                continue;
            }
            if matches!(voice, Voice::WakeWord | Voice::Always) {
                let now = started.elapsed().as_millis() as u64;
                match gate.feed(level, now) {
                    Some(VoiceEvent::Started) => {
                        take = ring.iter().copied().collect();
                        post(Event::Speaking);
                    }
                    Some(VoiceEvent::Ended(_)) => {
                        if !take.is_empty() {
                            post(Event::Utterance(wav(&take, rate)));
                        }
                        take.clear();
                        post(Event::Listening);
                    }
                    None => {
                        if gate.speaking() && take.len() > rate as usize * MAX_SECONDS {
                            gate.reset();
                            post(Event::Utterance(wav(&take, rate)));
                            take.clear();
                            post(Event::Listening);
                        }
                    }
                }
            }
        };
        let _ = c.Stop();
        result
    }
}

/// Mono samples at `rate` as a 16 kHz 16-bit WAV, the shape transcription endpoints take.
fn wav(samples: &[f32], rate: u32) -> Vec<u8> {
    let out_rate = 16_000u32;
    let n = samples.len() * out_rate as usize / rate.max(1) as usize;
    let mut data = Vec::with_capacity(44 + n * 2);
    let bytes = (n * 2) as u32;
    data.extend_from_slice(b"RIFF");
    data.extend_from_slice(&(36 + bytes).to_le_bytes());
    data.extend_from_slice(b"WAVEfmt ");
    data.extend_from_slice(&16u32.to_le_bytes());
    data.extend_from_slice(&1u16.to_le_bytes()); // PCM
    data.extend_from_slice(&1u16.to_le_bytes()); // mono
    data.extend_from_slice(&out_rate.to_le_bytes());
    data.extend_from_slice(&(out_rate * 2).to_le_bytes());
    data.extend_from_slice(&2u16.to_le_bytes());
    data.extend_from_slice(&16u16.to_le_bytes());
    data.extend_from_slice(b"data");
    data.extend_from_slice(&bytes.to_le_bytes());
    for i in 0..n {
        let at = i * rate as usize / out_rate as usize;
        let s = samples.get(at).copied().unwrap_or(0.0).clamp(-1.0, 1.0);
        data.extend_from_slice(&((s * i16::MAX as f32) as i16).to_le_bytes());
    }
    data
}
