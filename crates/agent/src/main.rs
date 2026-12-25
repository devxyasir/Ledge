//! ledge-agent: Ledge's own assistant, a separate optional program.
//!
//! Step 2 of the design: Ask mode with the read and low-risk tools of 7.4.
//! Every call goes through `ledge_core::policy::decide` first; in Ask mode
//! nothing runs until the user says yes to the exact thing. Full mode, file
//! and command tools, and the overview panel come in later steps.
//!
//! Usage:
//!   ledge-agent tools                  list the tools and their risk
//!   ledge-agent ask <tool> [arg...]    propose one call; you approve or deny
//!   ledge-agent run                    a small session; grants live here
mod tools;

use ledge_core::policy::{decide, Call, Decision, Grants, Mode, Policy, TOOLS};
use std::io::{BufRead, Write};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let code = match args.first().map(|s| s.as_str()) {
        Some("tools") => {
            let policy = Policy::default();
            for (name, risk) in TOOLS {
                println!("{name:<18} {risk:?}{}", if policy.is_enabled(name) { "" } else { "  (off)" });
            }
            0
        }
        Some("ask") if args.len() >= 2 => {
            let call = parse_call(&args[1..]);
            let mut grants = Grants::default();
            one(&call, &mut grants, Mode::Ask)
        }
        Some("run") => run(args.iter().any(|a| a == "--full")),
        Some("--timer") => tools::timer_wait(args.get(1).and_then(|s| s.parse().ok()).unwrap_or(0)),
        _ => {
            println!("ledge-agent: Ledge's optional assistant (Ask mode)\n\n  ledge-agent tools\n  ledge-agent ask <tool> [arg...]\n  ledge-agent run\n\nExample: ledge-agent ask open_app Chrome");
            0
        }
    };
    std::process::exit(code);
}

/// `open_app Chrome`, `timer 10`, `run_command git status` (denied in this step:
/// command tools are a later step, and the policy keeps them off until then).
fn parse_call(words: &[String]) -> Call {
    let tool = words.first().cloned().unwrap_or_default();
    if tool == "run_command" {
        return Call { tool, arg: words.get(1).cloned().unwrap_or_default(), argv: words.iter().skip(2).cloned().collect() };
    }
    Call { tool, arg: words.iter().skip(1).cloned().collect::<Vec<_>>().join(" "), argv: vec![] }
}

fn run(full: bool) -> i32 {
    let mode = if full { Mode::full_from(ledge_platform::util::now()) } else { Mode::Ask };
    if full {
        println!("ledge-agent session. FULL mode for 30 minutes: enabled tools run inside approved folders. Shells still ask.");
    } else {
        println!("ledge-agent session. Ask mode: every action waits for your yes.");
    }
    println!("Type a tool and its argument, `tools`, or `quit`. Example: list_windows");
    let stdin = std::io::stdin();
    let mut grants = Grants::default();
    loop {
        print!("> ");
        let _ = std::io::stdout().flush();
        let mut line = String::new();
        if stdin.lock().read_line(&mut line).unwrap_or(0) == 0 {
            return 0;
        }
        let words: Vec<String> = line.split_whitespace().map(|s| s.to_string()).collect();
        match words.first().map(|s| s.as_str()) {
            None => continue,
            Some("quit" | "exit") => return 0,
            Some("tools") => {
                for (name, risk) in TOOLS {
                    println!("{name:<18} {risk:?}");
                }
            }
            Some(_) => {
                one(&parse_call(&words), &mut grants, mode);
            }
        }
    }
}

/// Propose one call, ask if the policy says ask, run it if allowed, log it.
/// Switches and approved folders. Private and change tools stay off unless
/// named in LEDGE_AGENT_TOOLS; folders come from LEDGE_AGENT_FOLDERS, else
/// Documents, Desktop and Downloads.
fn policy() -> Policy {
    let mut policy = Policy::default();
    if let Ok(tools) = std::env::var("LEDGE_AGENT_TOOLS") {
        for t in tools.split(',').map(|t| t.trim()).filter(|t| !t.is_empty()) {
            policy.enabled.insert(t.to_string(), true);
        }
    }
    policy.approved_folders = match std::env::var("LEDGE_AGENT_FOLDERS") {
        Ok(f) => f.split(';').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect(),
        Err(_) => {
            let home = std::env::var("USERPROFILE").unwrap_or_default();
            ["Documents", "Desktop", "Downloads"].iter().map(|d| format!("{home}\\{d}")).collect()
        }
    };
    policy
}

fn one(call: &Call, grants: &mut Grants, mode: Mode) -> i32 {
    let policy = policy();
    let now = ledge_platform::util::now();
    let (decision, why) = decide(call, mode, &policy, grants, now, false);
    let (allowed, rule) = match decision {
        Decision::Allow => (true, why.to_string()),
        Decision::Deny => {
            println!("Denied: {} ({why})", call.exact());
            log(call, "deny", why, "");
            return 2;
        }
        Decision::Ask => match approve(call, why) {
            Answer::Once => (true, "you allowed it once".to_string()),
            Answer::Session => {
                grants.allow_exact(call);
                (true, "you allowed this exact command for this session".to_string())
            }
            Answer::No => (false, "you said no".to_string()),
        },
    };
    if !allowed {
        println!("Not done.");
        log(call, "ask", &rule, "");
        return 1;
    }
    match tools::execute(call) {
        Ok(out) => {
            if !out.is_empty() {
                println!("{out}");
            }
            log(call, "allow", &rule, &out);
            0
        }
        Err(e) => {
            println!("That did not work: {e}");
            log(call, "allow", &rule, &e);
            1
        }
    }
}

enum Answer {
    Once,
    Session,
    No,
}

/// The approval card, in a terminal for now: the exact thing, then
/// Allow once / Allow this exact command for this session / Deny.
/// No answer means deny.
fn approve(call: &Call, why: &str) -> Answer {
    println!("\nThe agent wants to: {}", call.exact());
    println!("({why})");
    print!("[y] Allow once   [a] Allow this exact command for this session   [n] Deny: ");
    let _ = std::io::stdout().flush();
    let mut line = String::new();
    if std::io::stdin().lock().read_line(&mut line).unwrap_or(0) == 0 {
        return Answer::No;
    }
    match line.trim().to_lowercase().as_str() {
        "y" | "yes" => Answer::Once,
        "a" | "always" => Answer::Session,
        _ => Answer::No,
    }
}

/// History for the overview panel: what was proposed, what decided it, the result.
/// Local only, one JSON line per call. Keys and file contents are never in here.
fn log(call: &Call, decision: &str, rule: &str, result: &str) {
    let dir = ledge_platform::util::data_dir().join("agent");
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    let line = serde_json::json!({
        "at": ledge_platform::util::now(),
        "tool": call.tool,
        "exact": call.exact(),
        "decision": decision,
        "rule": rule,
        "result": result.chars().take(300).collect::<String>(),
    });
    if let Ok(mut f) = std::fs::OpenOptions::new().append(true).create(true).open(dir.join("history.jsonl")) {
        let _ = writeln!(f, "{line}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn calls_are_parsed_as_typed_tools() {
        let w = |s: &str| s.split_whitespace().map(|x| x.to_string()).collect::<Vec<_>>();
        assert_eq!(parse_call(&w("open_app Google Chrome")), Call::new("open_app", "Google Chrome"));
        assert_eq!(parse_call(&w("timer 10")), Call::new("timer", "10"));
        assert_eq!(parse_call(&w("run_command git status")), Call::command("git", &["status"]));
        assert_eq!(parse_call(&w("list_windows")), Call::new("list_windows", ""));
    }
}
