//! The read and low-risk tools of 7.4. Each one does exactly what its name says;
//! the policy has already said yes before anything here runs.
use ledge_core::policy::Call;
use ledge_platform::{apps, audio, files, power, stats, util, wins};
use std::sync::Arc;
use std::time::Duration;

pub fn execute(call: &Call) -> Result<String, String> {
    match call.tool.as_str() {
        "list_windows" => {
            let list = wins::Lister::default().list();
            if list.is_empty() {
                return Ok("No open windows.".into());
            }
            Ok(list.iter().map(|w| format!("{}{}", w.title, if w.minimized { "  (minimised)" } else { "" })).collect::<Vec<_>>().join("\n"))
        }
        "system_info" => {
            let mut sampler = stats::Sampler::default();
            let _ = sampler.sample();
            std::thread::sleep(Duration::from_millis(300));
            let s = sampler.sample();
            let gb = |b: u64| b as f64 / 1e9;
            let mut out = format!("Processor {:.0}%  \u{b7}  Memory {:.1} of {:.1} GB", s.cpu * 100.0, gb(s.mem_used), gb(s.mem_total));
            for d in &s.disks {
                out.push_str(&format!("\n{}: {:.0} GB free of {:.0} GB", d.letter, gb(d.free), gb(d.total)));
            }
            if let Some(b) = power::battery() {
                out.push_str(&format!("\nBattery {}%{}", b.percent, if b.charging { ", charging" } else { "" }));
            }
            Ok(out)
        }
        "search_file_names" => {
            let hits = files::search(&call.arg, 12).map_err(|e| e.message())?;
            if hits.is_empty() {
                return Ok(format!("Nothing named like \u{201c}{}\u{201d}.", call.arg));
            }
            Ok(hits.iter().map(|h| h.path.clone()).collect::<Vec<_>>().join("\n"))
        }
        "open_app" => {
            let want = call.arg.to_lowercase();
            let all = apps::installed();
            let app = all.iter().find(|a| a.name.to_lowercase() == want).or_else(|| all.iter().find(|a| a.name.to_lowercase().contains(&want)));
            match app {
                Some(app) if apps::launch(&app.id, false) => Ok(format!("Opening {}.", app.name)),
                Some(app) => Err(format!("{} would not open", app.name)),
                None => Err(format!("no app called \u{201c}{}\u{201d}", call.arg)),
            }
        }
        "focus_window" => {
            let want = call.arg.to_lowercase();
            match wins::Lister::default().list().iter().find(|w| w.title.to_lowercase().contains(&want)) {
                Some(w) => {
                    wins::activate(w.hwnd);
                    Ok(format!("Here is \u{201c}{}\u{201d}.", w.title))
                }
                None => Err(format!("no open window matches \u{201c}{}\u{201d}", call.arg)),
            }
        }
        "open_folder" => {
            if util::open(&call.arg) {
                Ok(format!("Opening {}.", call.arg))
            } else {
                Err(format!("{} would not open", call.arg))
            }
        }
        "open_link" => {
            if util::open(&call.arg) {
                Ok(format!("Opening {}.", call.arg))
            } else {
                Err("the browser would not open it".into())
            }
        }
        "set_volume" => {
            let v: f32 = call.arg.parse::<i64>().unwrap_or(0) as f32 / 100.0;
            let tx = audio::start(Arc::new(|_| {}));
            let _ = tx.send(audio::Cmd::Volume(v));
            std::thread::sleep(Duration::from_millis(400));
            Ok(format!("Volume {}%.", call.arg))
        }
        "set_brightness" => {
            let v: f32 = call.arg.parse::<i64>().unwrap_or(0) as f32 / 100.0;
            let monitor = util::monitors().first().map_or(0, |m| m.id);
            let tx = power::brightness(Arc::new(|_| {}));
            let _ = tx.send(power::Cmd::Set(monitor, v));
            std::thread::sleep(Duration::from_millis(400));
            Ok(format!("Brightness {}%.", call.arg))
        }
        "timer" => {
            let minutes: i64 = call.arg.parse().unwrap_or(0);
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            std::process::Command::new(exe).args(["--timer", &minutes.to_string()]).spawn().map_err(|e| e.to_string())?;
            Ok(format!("Timer set for {minutes} minutes."))
        }
        "todo" => {
            let dir = util::data_dir().join("agent");
            std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            let mut f = std::fs::OpenOptions::new().append(true).create(true).open(dir.join("todos.txt")).map_err(|e| e.to_string())?;
            use std::io::Write;
            writeln!(f, "{}", call.arg).map_err(|e| e.to_string())?;
            Ok(format!("Added to your to-do list: {}", call.arg))
        }
        "read_file" => {
            let text = std::fs::read_to_string(&call.arg).map_err(|e| e.to_string())?;
            Ok(text.chars().take(8000).collect())
        }
        "write_file" => {
            // arg is the path, argv joined is the text. The policy has already
            // checked the folder and the user has approved the exact call.
            let text = call.argv.join(" ");
            std::fs::write(&call.arg, &text).map_err(|e| e.to_string())?;
            Ok(format!("Wrote {} characters to {}.", text.chars().count(), call.arg))
        }
        "move_file" => {
            let to = call.argv.first().ok_or("move_file needs a destination")?;
            std::fs::rename(&call.arg, to).map_err(|e| e.to_string())?;
            Ok(format!("Moved {} to {}.", call.arg, to))
        }
        "run_command" => {
            // Program plus argument list, never a shell string.
            let out = std::process::Command::new(&call.arg).args(&call.argv).output().map_err(|e| e.to_string())?;
            let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
            if !out.status.success() {
                text.push_str(&String::from_utf8_lossy(&out.stderr));
            }
            Ok(text.chars().take(8000).collect())
        }
        other => Err(format!("{other} is not built yet")),
    }
}

/// The detached half of `timer`: wait, then say so. Started only by `timer` above.
pub fn timer_wait(minutes: i64) -> i32 {
    if minutes <= 0 {
        return 1;
    }
    std::thread::sleep(Duration::from_secs((minutes * 60) as u64));
    unsafe {
        use windows::core::HSTRING;
        use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_OK};
        let _ = MessageBoxW(None, &HSTRING::from(format!("Your {minutes} minute timer is over.")), &HSTRING::from("Ledge"), MB_OK);
    }
    0
}
