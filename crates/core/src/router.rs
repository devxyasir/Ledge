//! 9Router, the optional local model router (design section 6). Off by default.
//!
//! Everything decided here is pure and tested: reading a `--version` answer,
//! reading the model list, the exact change applying would make, and putting
//! the previous provider back. Ledge only ever talks to 9Router on this PC
//! (127.0.0.1), only after the user consents, and never stores a provider
//! token: whatever keys 9Router holds stay inside 9Router. Antigravity is
//! never routed through it.
use crate::agent::{AgentCfg, Provider};
use serde::{Deserialize, Serialize};

/// The oldest 9Router Ledge will use. Older ones are shown, not used.
pub const MIN_VERSION: (u32, u32, u32) = (0, 5, 6);
/// Where 9Router listens when its own config does not say otherwise.
pub const DEFAULT_PORT: u16 = 20128;
pub const INSTALL_URL: &str = "https://github.com/decolua/9router";

/// The endpoint the assistant would use. Loopback only, by construction.
pub fn endpoint(port: u16) -> String {
    format!("http://127.0.0.1:{port}/v1")
}

/// Read a version out of whatever `9router --version` prints. The format is
/// not promised, so this takes the first `x.y` or `x.y.z` number in the text
/// and ignores the rest: "9router 0.5.6", "v0.5.6", "Version: 0.5.6-beta".
pub fn parse_version(text: &str) -> Option<(u32, u32, u32)> {
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i].is_ascii_digit() {
            // A number only counts when it starts a dotted version, so the 9
            // in "9router" and a port number never read as a version.
            let start = i;
            let mut parts: Vec<u32> = vec![];
            let mut n: Option<u32> = None;
            while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'.') {
                if bytes[i] == b'.' {
                    match n.take() {
                        Some(v) => parts.push(v),
                        None => break,
                    }
                } else {
                    n = Some(n.unwrap_or(0).saturating_mul(10).saturating_add((bytes[i] - b'0') as u32));
                }
                i += 1;
            }
            if let Some(v) = n {
                parts.push(v);
            }
            if parts.len() >= 2 && start > 0 {
                return Some((parts[0], parts[1], parts.get(2).copied().unwrap_or(0)));
            }
            continue;
        }
        i += 1;
    }
    None
}

pub fn version_ok(v: (u32, u32, u32)) -> bool {
    v >= MIN_VERSION
}

pub fn version_text(v: (u32, u32, u32)) -> String {
    format!("{}.{}.{}", v.0, v.1, v.2)
}

/// Read the port out of a 9Router config file's text, if it names one.
/// Accepts JSON (`"port": 20128`) and plain `port=20128` / `PORT: 20128`.
pub fn parse_port(text: &str) -> Option<u16> {
    for line in text.lines() {
        let low = line.to_lowercase();
        let Some(at) = low.find("port") else { continue };
        let rest = &low[at + 4..];
        let digits: String = rest.chars().skip_while(|c| !c.is_ascii_digit()).take_while(|c| c.is_ascii_digit()).collect();
        if let Ok(p) = digits.parse::<u16>() {
            if p > 0 {
                return Some(p);
            }
        }
    }
    None
}

/// The model list from `GET /v1/models`, OpenAI-shaped. Antigravity models
/// are dropped here, so they can never be chosen or routed. Duplicates and
/// blank ids go too; order is kept.
pub fn parse_models(body: &str) -> Result<Vec<String>, String> {
    let v: serde_json::Value = serde_json::from_str(body).map_err(|_| "9Router sent something that is not JSON".to_string())?;
    if let Some(e) = v.get("error") {
        let msg = e.get("message").and_then(|m| m.as_str()).unwrap_or("9Router refused");
        return Err(format!("9Router said: {}", msg.chars().take(200).collect::<String>()));
    }
    let data = v.get("data").and_then(|d| d.as_array()).ok_or("9Router sent no model list")?;
    let mut out: Vec<String> = vec![];
    for m in data {
        let Some(id) = m.get("id").and_then(|i| i.as_str()).map(str::trim).filter(|s| !s.is_empty()) else { continue };
        if id.to_lowercase().contains("antigravity") {
            continue; // never routed, by design
        }
        if !out.iter().any(|x| x == id) {
            out.push(id.to_string());
        }
    }
    if out.is_empty() {
        return Err("9Router lists no models Ledge may use".into());
    }
    Ok(out)
}

/// The assistant settings as they were before 9Router, kept so Restore can
/// put them back exactly. No key lives here: keys are in the credential
/// store and are never touched by applying or restoring.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Previous {
    pub provider: Provider,
    pub base_url: String,
    pub model: String,
    pub enabled: bool,
}
impl Default for Previous {
    fn default() -> Self {
        Previous { provider: Provider::DeepSeek, base_url: String::new(), model: String::new(), enabled: false }
    }
}

/// The exact change Apply would make, shown before anything is applied.
pub fn diff(cfg: &AgentCfg, port: u16, model: &str) -> String {
    format!(
        "Assistant provider: {} -> Custom (9Router on this PC)\nEndpoint: {} -> {}\nModel: {} -> {}\nAssistant: {} -> on\n\nOnly Ledge's own settings change. No provider token is read or stored, Antigravity is not routed, and the settings file is backed up first. Restore puts the left side back.",
        cfg.provider.name(),
        if cfg.base_url.trim().is_empty() { cfg.provider.base_url() } else { cfg.base_url.trim() },
        endpoint(port),
        cfg.model_name(),
        model,
        if cfg.enabled { "on" } else { "off" },
    )
}

/// Point the assistant at 9Router with the chosen model. Returns what was
/// there before, for Restore. Refuses an Antigravity model outright.
pub fn apply(cfg: &mut AgentCfg, port: u16, model: &str) -> Result<Previous, String> {
    let model = model.trim();
    if model.is_empty() {
        return Err("Choose a model first".into());
    }
    if model.to_lowercase().contains("antigravity") {
        return Err("Antigravity is never routed through 9Router".into());
    }
    let previous = Previous { provider: cfg.provider, base_url: cfg.base_url.clone(), model: cfg.model.clone(), enabled: cfg.enabled };
    cfg.provider = Provider::Custom;
    cfg.base_url = endpoint(port);
    cfg.model = model.to_string();
    cfg.enabled = true;
    cfg.router_on = true;
    Ok(previous)
}

/// Put the previous provider settings back, exactly as they were.
pub fn restore(cfg: &mut AgentCfg, previous: &Previous) {
    cfg.provider = previous.provider;
    cfg.base_url = previous.base_url.clone();
    cfg.model = previous.model.clone();
    cfg.enabled = previous.enabled;
    cfg.router_on = false;
}

/// Is the assistant currently pointed at a 9Router endpoint on this PC?
pub fn is_router_endpoint(url: &str) -> bool {
    let u = url.trim().trim_end_matches('/');
    u.starts_with("http://127.0.0.1:") && u.ends_with("/v1")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_are_read_defensively() {
        assert_eq!(parse_version("9router 0.5.6"), Some((0, 5, 6)));
        assert_eq!(parse_version("v1.2.3\n"), Some((1, 2, 3)));
        assert_eq!(parse_version("Version: 0.5.6-beta.1"), Some((0, 5, 6)));
        assert_eq!(parse_version("9router version 0.6"), Some((0, 6, 0)));
        assert_eq!(parse_version("9router"), None, "the 9 in the name is not a version");
        assert_eq!(parse_version("listening on 20128"), None, "a port is not a version");
        assert_eq!(parse_version(""), None);
        assert!(version_ok((0, 5, 6)) && version_ok((1, 0, 0)));
        assert!(!version_ok((0, 5, 5)) && !version_ok((0, 4, 9)));
    }

    #[test]
    fn ports_are_read_from_config_text() {
        assert_eq!(parse_port("{\"port\": 20129}"), Some(20129));
        assert_eq!(parse_port("port=8080\n"), Some(8080));
        assert_eq!(parse_port("PORT: 3000"), Some(3000));
        assert_eq!(parse_port("{\"host\": \"127.0.0.1\"}"), None);
        assert_eq!(parse_port("\"port\": 0"), None);
    }

    #[test]
    fn models_are_listed_without_antigravity() {
        let body = r#"{"object":"list","data":[{"id":"claude-sonnet-4"},{"id":"antigravity/gemini"},{"id":"gpt-5"},{"id":"gpt-5"},{"id":"  "},{"name":"no id"}]}"#;
        assert_eq!(parse_models(body).unwrap(), ["claude-sonnet-4", "gpt-5"]);
        assert!(parse_models("not json").is_err());
        assert!(parse_models(r#"{"data":[]}"#).is_err());
        assert!(parse_models(r#"{"error":{"message":"no key"}}"#).unwrap_err().contains("no key"));
        assert!(parse_models(r#"{"data":[{"id":"antigravity/x"}]}"#).is_err(), "only Antigravity means nothing usable");
    }

    #[test]
    fn apply_and_restore_round_trip() {
        let mut cfg = AgentCfg { provider: Provider::DeepSeek, model: "deepseek-reasoner".into(), enabled: false, ..Default::default() };
        let d = diff(&cfg, 20128, "claude-sonnet-4");
        assert!(d.contains("https://api.deepseek.com/v1 -> http://127.0.0.1:20128/v1"), "{d}");
        assert!(d.contains("deepseek-reasoner -> claude-sonnet-4"), "{d}");
        let prev = apply(&mut cfg, 20128, "claude-sonnet-4").unwrap();
        assert_eq!((cfg.provider, cfg.url().as_str(), cfg.model_name().as_str(), cfg.enabled, cfg.router_on), (Provider::Custom, "http://127.0.0.1:20128/v1", "claude-sonnet-4", true, true));
        assert_eq!(cfg.problem(), None, "loopback http is allowed");
        restore(&mut cfg, &prev);
        assert_eq!((cfg.provider, cfg.base_url.as_str(), cfg.model.as_str(), cfg.enabled, cfg.router_on), (Provider::DeepSeek, "", "deepseek-reasoner", false, false));
        assert!(apply(&mut cfg, 20128, "antigravity/gemini").is_err());
        assert!(apply(&mut cfg, 20128, "  ").is_err());
        assert!(is_router_endpoint("http://127.0.0.1:20128/v1"));
        assert!(!is_router_endpoint("https://api.deepseek.com/v1"));
    }
}
