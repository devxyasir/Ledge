//! 9Router, the optional local model router (design section 6). Off by default.
//!
//! Everything decided here is pure and tested: reading a `--version` answer,
//! the consent checklist, reading the model list, the exact change applying
//! would make (to OpenCode's `opencode.json`, the design flow, and optionally
//! to Ledge's own assistant), and putting the previous provider back. Ledge
//! only ever talks to 9Router on this PC (127.0.0.1, the design's fixed port
//! 20128), only after the user consents, and never stores a provider token
//! or the router key: the key is read from the `NINEROUTER_KEY` environment
//! variable at request time and written into config only as the
//! `{env:NINEROUTER_KEY}` placeholder OpenCode resolves itself.
//! Antigravity is never routed through it, and Claude Code is untouched.
use crate::agent::{AgentCfg, Provider};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

/// The oldest 9Router Ledge will use. Older ones are shown, not used.
pub const MIN_VERSION: (u32, u32, u32) = (0, 5, 6);
/// The design's fixed port (section 6.2). A different port named in
/// 9Router's own config is not followed: the model list, the OpenCode
/// provider and the assistant endpoint all use this one, so what the user
/// consented to is exactly what happens.
pub const DEFAULT_PORT: u16 = 20128;
pub const INSTALL_URL: &str = "https://github.com/decolua/9router";
/// Shown for copying only. Ledge never runs an installer: turning 9Router
/// on when it is missing offers this command and the official repository,
/// and installing stays the user's own act in their own terminal.
pub const INSTALL_COMMAND: &str = "npm install -g 9router";
/// OpenCode's official documentation, whose first page is its install
/// guide. Offered as a link only when OpenCode is not detected.
pub const OPENCODE_INSTALL_URL: &str = "https://opencode.ai/v1/docs";
/// The environment variable holding the user's own 9Router key. Read at
/// fetch/request time only; never stored, logged or persisted by Ledge.
pub const KEY_ENV: &str = "NINEROUTER_KEY";
/// Shown when `KEY_ENV` is not set, instead of fetching without a key.
pub const KEY_MISSING: &str = "Set the NINEROUTER_KEY environment variable to your 9Router key, then try again. Ledge reads it only for this request and never stores it.";

/// The endpoint on this PC. Loopback only, by construction.
pub fn endpoint() -> String {
    format!("http://127.0.0.1:{DEFAULT_PORT}/v1")
}

/// The three things the user must confirm before Ledge talks to 9Router at
/// all (design 6.2 step 3). Agree stays disabled until all three hold.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Consent {
    /// The dashboard password was changed from the default.
    pub password_changed: bool,
    /// 9Router listens on 127.0.0.1 only.
    pub loopback_only: bool,
    /// It is not exposed by a tunnel or port forwarding.
    pub no_tunnel: bool,
}
impl Consent {
    pub fn all(self) -> bool {
        self.password_changed && self.loopback_only && self.no_tunnel
    }
    /// Flip one confirmation: 0 password, 1 loopback, 2 tunnel.
    pub fn toggle(&mut self, which: u8) {
        match which {
            0 => self.password_changed ^= true,
            1 => self.loopback_only ^= true,
            _ => self.no_tunnel ^= true,
        }
    }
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

/// The arguments Ledge starts 9Router with: this PC only, the design's
/// fixed port, and no browser window opened behind the user's back.
pub fn start_args() -> [String; 5] {
    ["--host".into(), "127.0.0.1".into(), "--port".into(), DEFAULT_PORT.to_string(), "--no-browser".into()]
}

/// What detection found, reduced to what the toggle may do next. A config
/// folder alone is not an installation: there is no program to start, so
/// it counts as missing and the install options are shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FoundState {
    Missing,
    UnknownVersion,
    TooOld,
    Ready,
}
pub fn found_state(installed: bool, version: Option<(u32, u32, u32)>) -> FoundState {
    match (installed, version) {
        (false, _) => FoundState::Missing,
        (true, None) => FoundState::UnknownVersion,
        (true, Some(v)) if version_ok(v) => FoundState::Ready,
        (true, Some(_)) => FoundState::TooOld,
    }
}

/// Where the 9Router toggle stands. Every phase is shown in Settings with
/// its next step; none of them is a dead end.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Phase {
    #[default]
    Off,
    /// Toggle turned on; looking for the program and its version.
    Checking,
    /// On, but no program to start: install link and command are shown.
    NotInstalled,
    /// On, but the version is unknown or below the minimum: shown, not used.
    Blocked,
    /// Installed and new enough; the consent checklist comes first.
    NeedsConsent,
    /// Consent given; starting the server (or finding it already running)
    /// and fetching its model list.
    Starting,
    /// The server answered and its usable models are listed.
    Ready,
    /// Starting or fetching failed; the error and a retry are shown.
    Failed,
}

/// The phase a finished check lands in. `consented` is this session's
/// earlier agreement: with it, turning on again starts straight away;
/// without it, the checklist is shown before anything is started or asked.
pub fn phase_after_check(found: FoundState, consented: bool) -> Phase {
    match found {
        FoundState::Missing => Phase::NotInstalled,
        FoundState::UnknownVersion | FoundState::TooOld => Phase::Blocked,
        FoundState::Ready if consented => Phase::Starting,
        FoundState::Ready => Phase::NeedsConsent,
    }
}

/// May Ledge start 9Router and ask it for models right now? Only a new
/// enough installation, and only after the three confirmations (given
/// just now, or earlier this session).
pub fn can_start(found: FoundState, consent: Consent, consented: bool) -> bool {
    found == FoundState::Ready && (consented || consent.all())
}

/// The phase a finished start/fetch lands in.
pub fn phase_after_start(models_ok: bool) -> Phase {
    if models_ok {
        Phase::Ready
    } else {
        Phase::Failed
    }
}

/// How one listed model stands, for its row in Settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModelState {
    /// Listed by the router and allowed: choosing it is offered.
    Usable,
    /// The one currently picked, whose apply previews are shown.
    Chosen,
    /// Already applied to OpenCode or the assistant.
    InUse,
    /// Never routed (Antigravity, or a blank id). `parse_models` already
    /// drops these, so a listed model is never in this state; it exists so
    /// the row logic stays honest if a list ever carries one.
    NotUsable,
}
pub fn model_state(id: &str, chosen: Option<&str>, applied: Option<&str>) -> ModelState {
    if id.trim().is_empty() || id.to_lowercase().contains("antigravity") {
        ModelState::NotUsable
    } else if applied == Some(id) {
        ModelState::InUse
    } else if chosen == Some(id) {
        ModelState::Chosen
    } else {
        ModelState::Usable
    }
}

/// The version in a `package.json` text, when the package is one of
/// `names`. Read-only detection uses this for OpenCode (which Ledge never
/// executes to ask) and as a fallback for 9Router. The name check keeps a
/// plugin's `package.json` in a config folder from being read as the
/// program's own version.
pub fn package_version(text: &str, names: &[&str]) -> Option<String> {
    let v: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
    let name = v.get("name")?.as_str()?;
    if !names.iter().any(|n| name.eq_ignore_ascii_case(n)) {
        return None;
    }
    let version = v.get("version")?.as_str()?.trim();
    // A version, not a range or a word: it must start with a digit.
    version.chars().next().is_some_and(|c| c.is_ascii_digit()).then(|| version.chars().take(32).collect())
}

/// What read-only OpenCode detection found: where it is, and its version
/// when a `package.json` named it. `None` in the shell means not detected.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OpenCodeInfo {
    pub path: String,
    pub version: Option<String>,
}

/// Does this model id name itself free (`:free`, `-free`, `/free`, …)?
/// Only the id's own words count; nothing is guessed from a vendor name.
pub fn is_free_model(id: &str) -> bool {
    let low = id.to_lowercase();
    low == "free" || low.contains(":free") || low.contains("-free") || low.contains("/free") || low.contains("_free") || low.contains(" free")
}

/// An OpenCode free model, when the id says both things itself
/// (for example `opencode/gpt-5-free`). Offered first (design 6.2 step 5).
pub fn is_opencode_free(id: &str) -> bool {
    id.to_lowercase().contains("opencode") && is_free_model(id)
}

/// The model list from `GET /v1/models`, OpenAI-shaped. Antigravity models
/// are dropped here, so they can never be chosen or routed. Duplicates and
/// blank ids go too. OpenCode's own free models come first when the list
/// identifies them, then other free models; the rest keep 9Router's order.
pub fn parse_models(body: &str) -> Result<Vec<String>, String> {
    let v: Value = serde_json::from_str(body).map_err(|_| "9Router sent something that is not JSON".to_string())?;
    if let Some(e) = v.get("error") {
        let msg = e.get("message").and_then(|m| m.as_str()).unwrap_or("9Router refused");
        return Err(format!("9Router said: {}", msg.chars().take(200).collect::<String>()));
    }
    let data = v.get("data").and_then(|d| d.as_array()).ok_or("9Router sent no model list")?;
    let mut out: Vec<String> = vec![];
    for m in data {
        let Some(id) = m.get("id").and_then(|i| i.as_str()).map(str::trim).filter(|s| !s.is_empty()) else { continue };
        // The owner fields can name the route even when the id does not.
        let owner = ["owned_by", "provider", "owner"].iter().filter_map(|k| m.get(k).and_then(|x| x.as_str())).collect::<Vec<_>>().join(" ");
        if id.to_lowercase().contains("antigravity") || owner.to_lowercase().contains("antigravity") {
            continue; // never routed, by design
        }
        if !out.iter().any(|x| x == id) {
            out.push(id.to_string());
        }
    }
    if out.is_empty() {
        return Err("9Router lists no models Ledge may use".into());
    }
    // Stable, so 9Router's own order survives inside each group.
    out.sort_by_key(|id| {
        if is_opencode_free(id) {
            0
        } else if is_free_model(id) {
            1
        } else {
            2
        }
    });
    Ok(out)
}

fn check_model(model: &str) -> Result<&str, String> {
    let model = model.trim();
    if model.is_empty() {
        return Err("Choose a model first".into());
    }
    if model.to_lowercase().contains("antigravity") {
        return Err("Antigravity is never routed through 9Router".into());
    }
    Ok(model)
}

// ---------------------------------------------------------------------------
// The design flow: provider.9router in OpenCode's opencode.json (6.2 step 6)
// ---------------------------------------------------------------------------

/// The exact provider block written into `opencode.json`. The key is the
/// environment placeholder, never the key itself.
pub fn opencode_provider(model: &str) -> Value {
    json!({
        "npm": "@ai-sdk/openai-compatible",
        "options": {
            "baseURL": endpoint(),
            "apiKey": format!("{{env:{KEY_ENV}}}")
        },
        "models": { model: {} }
    })
}

/// Key names whose values must never be kept by Ledge or shown in a diff.
fn secret_key(name: &str) -> bool {
    let low = name.to_lowercase().replace(['-', '_'], "");
    matches!(low.as_str(), "apikey" | "authorization" | "token" | "accesstoken" | "refreshtoken" | "password" | "secret")
}

/// The same JSON with every secret-looking value removed, recursively.
/// Used for the stored previous provider and for diff previews, so a key
/// the user had in their own config is never copied into Ledge's settings
/// or onto the screen by Ledge. (The file backup beside `opencode.json`
/// is the user's own file, kept whole, as with every config Ledge edits.)
pub fn without_secrets(v: &Value) -> Value {
    match v {
        Value::Object(m) => Value::Object(m.iter().filter(|(k, _)| !secret_key(k)).map(|(k, x)| (k.clone(), without_secrets(x))).collect()),
        Value::Array(a) => Value::Array(a.iter().map(without_secrets).collect()),
        other => other.clone(),
    }
}

/// What `provider.9router` was before Ledge applied its own, kept in
/// Ledge's settings so Restore can put it back. `value` is JSON text with
/// secrets already removed; empty when there was no such provider.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct OpenCodePrevious {
    pub present: bool,
    pub value: String,
}
impl OpenCodePrevious {
    fn of(previous: Option<&Value>) -> OpenCodePrevious {
        match previous {
            Some(v) => OpenCodePrevious { present: true, value: without_secrets(v).to_string() },
            None => OpenCodePrevious::default(),
        }
    }
    fn value(&self) -> Option<Value> {
        self.present.then(|| serde_json::from_str(&self.value).unwrap_or(Value::Null))
    }
}

/// Parse an `opencode.json` text. Missing or empty means a fresh object;
/// anything that is not a JSON object is refused, never overwritten.
fn parse_config(text: Option<&str>) -> Result<Map<String, Value>, String> {
    match text {
        None => Ok(Map::new()),
        Some(t) if t.trim().is_empty() => Ok(Map::new()),
        Some(t) => match serde_json::from_str::<Value>(t.trim_start_matches('\u{feff}')) {
            Ok(Value::Object(m)) => Ok(m),
            Ok(_) => Err("opencode.json is JSON but not an object, so Ledge will not change it".into()),
            Err(e) => Err(format!("opencode.json is not valid JSON ({e}), so Ledge will not change it")),
        },
    }
}
fn render(m: &Map<String, Value>) -> String {
    serde_json::to_string_pretty(&Value::Object(m.clone())).unwrap_or_default() + "\n"
}

/// The result of merging: the new file text, and what was there before.
pub struct OpenCodeMerge {
    pub text: String,
    pub previous: OpenCodePrevious,
}

/// Merge `provider.9router` for `model` into an `opencode.json` text,
/// preserving every other provider and key exactly. Pure: the caller backs
/// the file up and writes this text atomically.
pub fn opencode_merge(text: Option<&str>, model: &str) -> Result<OpenCodeMerge, String> {
    let model = check_model(model)?;
    let mut m = parse_config(text)?;
    let mut providers = match m.get("provider") {
        None => Map::new(),
        Some(Value::Object(p)) => p.clone(),
        Some(_) => return Err("the \"provider\" entry in opencode.json is not an object, so Ledge will not change it".into()),
    };
    let previous = OpenCodePrevious::of(providers.get("9router"));
    providers.insert("9router".into(), opencode_provider(model));
    m.insert("provider".into(), Value::Object(providers));
    Ok(OpenCodeMerge { text: render(&m), previous })
}

/// Take Ledge's provider back out: restore the previous `provider.9router`
/// when there was one, otherwise remove it (and an emptied `provider`).
/// `None` when the file holds no `provider.9router` to remove. Everything
/// else in the file, including changes made since applying, stays.
pub fn opencode_remove(text: &str, previous: Option<&OpenCodePrevious>) -> Result<Option<String>, String> {
    let mut m = parse_config(Some(text))?;
    let Some(Value::Object(mut providers)) = m.get("provider").cloned() else {
        return Ok(None);
    };
    if !providers.contains_key("9router") {
        return Ok(None);
    }
    match previous.and_then(|p| p.value()) {
        Some(v) => {
            providers.insert("9router".into(), v);
        }
        None => {
            providers.shift_remove("9router");
        }
    }
    if providers.is_empty() {
        m.shift_remove("provider");
    } else {
        m.insert("provider".into(), Value::Object(providers));
    }
    Ok(Some(render(&m)))
}

/// The diff preview for applying to OpenCode, secrets never shown. The
/// before side is rendered from the parsed file, so formatting alone does
/// not flood the diff.
pub fn opencode_diff(text: Option<&str>, model: &str) -> Result<String, String> {
    let before = parse_config(text)?;
    let merged = opencode_merge(text, model)?;
    let before = render(&without_secrets(&Value::Object(before)).as_object().cloned().unwrap_or_default());
    Ok(crate::hooks::diff_preview(&before, &merged.text))
}

/// The model OpenCode is currently routed to through Ledge's provider
/// block, when the file holds exactly that shape. A hand-written 9router
/// provider with another address or a literal key is the user's own and
/// is not claimed as Ledge's.
pub fn opencode_applied(text: Option<&str>) -> Option<String> {
    let m = parse_config(text).ok()?;
    let p = m.get("provider")?.get("9router")?;
    let options = p.get("options")?;
    if options.get("baseURL").and_then(Value::as_str) != Some(endpoint().as_str()) {
        return None;
    }
    if options.get("apiKey").and_then(Value::as_str) != Some(format!("{{env:{KEY_ENV}}}").as_str()) {
        return None;
    }
    p.get("models")?.as_object()?.keys().next().cloned()
}

// ---------------------------------------------------------------------------
// The optional extra: pointing Ledge's own assistant at 9Router. Kept only
// because it does not conflict with the design flow; labelled as its own
// thing in Settings, with its own diff, apply and restore.
// ---------------------------------------------------------------------------

/// The assistant settings as they were before 9Router, kept so Restore can
/// put them back exactly. No key lives here: keys are in the credential
/// store / environment and are never touched by applying or restoring.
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

/// The exact change applying to the assistant would make, shown first.
pub fn diff(cfg: &AgentCfg, model: &str) -> String {
    format!(
        "Assistant provider: {} -> Custom (9Router on this PC)\nEndpoint: {} -> {}\nModel: {} -> {}\nAssistant: {} -> on\n\nOnly Ledge's own settings change. The router key is read from the {KEY_ENV} environment variable when the assistant asks, and is never stored. No provider token is read or stored, Antigravity is not routed, Claude Code is untouched, and the settings file is backed up first. Restore puts the left side back.",
        cfg.provider.name(),
        if cfg.base_url.trim().is_empty() { cfg.provider.base_url() } else { cfg.base_url.trim() },
        endpoint(),
        cfg.model_name(),
        model,
        if cfg.enabled { "on" } else { "off" },
    )
}

/// Point the assistant at 9Router with the chosen model. Returns what was
/// there before, for Restore. Refuses an Antigravity model outright.
pub fn apply(cfg: &mut AgentCfg, model: &str) -> Result<Previous, String> {
    let model = check_model(model)?;
    let previous = Previous { provider: cfg.provider, base_url: cfg.base_url.clone(), model: cfg.model.clone(), enabled: cfg.enabled };
    cfg.provider = Provider::Custom;
    cfg.base_url = endpoint();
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
    fn consent_needs_all_three() {
        let mut c = Consent::default();
        assert!(!c.all());
        c.toggle(0);
        c.toggle(1);
        assert!(!c.all(), "two of three is not consent");
        c.toggle(2);
        assert!(c.all());
        c.toggle(1);
        assert!(!c.all(), "unconfirming one withdraws it");
    }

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
    fn models_are_listed_without_antigravity_free_first() {
        let body = r#"{"object":"list","data":[{"id":"claude-sonnet-4"},{"id":"antigravity/gemini"},{"id":"gpt-5"},{"id":"gpt-5"},{"id":"  "},{"name":"no id"},{"id":"some/model:free"},{"id":"opencode/big-pickle-free"},{"id":"x","owned_by":"antigravity"}]}"#;
        assert_eq!(parse_models(body).unwrap(), ["opencode/big-pickle-free", "some/model:free", "claude-sonnet-4", "gpt-5"]);
        assert!(parse_models("not json").is_err());
        assert!(parse_models(r#"{"data":[]}"#).is_err());
        assert!(parse_models(r#"{"error":{"message":"no key"}}"#).unwrap_err().contains("no key"));
        assert!(parse_models(r#"{"data":[{"id":"antigravity/x"}]}"#).is_err(), "only Antigravity means nothing usable");
        assert!(is_opencode_free("opencode/model-free") && !is_opencode_free("opencode/model"));
        assert!(is_free_model("a/b:free") && !is_free_model("freedom/model"));
    }

    #[test]
    fn opencode_merge_is_exactly_the_design_block() {
        let merged = opencode_merge(None, "gpt-5").unwrap();
        let v: Value = serde_json::from_str(&merged.text).unwrap();
        assert_eq!(
            v,
            json!({"provider":{"9router":{
                "npm":"@ai-sdk/openai-compatible",
                "options":{"baseURL":"http://127.0.0.1:20128/v1","apiKey":"{env:NINEROUTER_KEY}"},
                "models":{"gpt-5":{}}
            }}})
        );
        assert!(!merged.previous.present);
        assert_eq!(opencode_applied(Some(&merged.text)).as_deref(), Some("gpt-5"));
    }

    #[test]
    fn opencode_merge_preserves_everything_else() {
        let before = r#"{"$schema":"https://opencode.ai/config.json","model":"anthropic/claude","provider":{"anthropic":{"options":{"apiKey":"{env:ANTHROPIC_API_KEY}"}},"9router":{"npm":"old","options":{"baseURL":"http://127.0.0.1:9999/v1","apiKey":"sk-secret"}},"custom":{"models":{"m":{}}}},"plugin":["ledge.js"]}"#;
        let merged = opencode_merge(Some(before), "gpt-5").unwrap();
        let v: Value = serde_json::from_str(&merged.text).unwrap();
        assert_eq!(v["model"], "anthropic/claude");
        assert_eq!(v["provider"]["anthropic"]["options"]["apiKey"], "{env:ANTHROPIC_API_KEY}");
        assert_eq!(v["provider"]["custom"]["models"]["m"], json!({}));
        assert_eq!(v["plugin"], json!(["ledge.js"]));
        assert_eq!(v["provider"]["9router"]["options"]["baseURL"], "http://127.0.0.1:20128/v1");
        // The previous provider is kept for Restore, without its key.
        assert!(merged.previous.present);
        assert!(!merged.previous.value.contains("sk-secret"), "{}", merged.previous.value);
        assert!(merged.previous.value.contains("9999"));
        // The diff never shows the old key either.
        let d = opencode_diff(Some(before), "gpt-5").unwrap();
        assert!(!d.contains("sk-secret"), "{d}");
        assert!(d.contains("20128"), "{d}");
    }

    #[test]
    fn opencode_remove_restores_or_removes() {
        // No previous provider: removal takes the block (and empty provider) out.
        let merged = opencode_merge(Some(r#"{"model":"x"}"#), "gpt-5").unwrap();
        let after = opencode_remove(&merged.text, Some(&merged.previous)).unwrap().unwrap();
        let v: Value = serde_json::from_str(&after).unwrap();
        assert_eq!(v, json!({"model":"x"}));
        // A previous provider comes back (minus any key it held).
        let before = r#"{"provider":{"9router":{"npm":"old","options":{"apiKey":"sk-secret"}}}}"#;
        let merged = opencode_merge(Some(before), "gpt-5").unwrap();
        let after = opencode_remove(&merged.text, Some(&merged.previous)).unwrap().unwrap();
        let v: Value = serde_json::from_str(&after).unwrap();
        assert_eq!(v["provider"]["9router"]["npm"], "old");
        assert!(v["provider"]["9router"]["options"].get("apiKey").is_none());
        // Nothing of ours there: no change.
        assert_eq!(opencode_remove(r#"{"model":"x"}"#, None).unwrap(), None);
        assert_eq!(opencode_remove("{}", None).unwrap(), None);
        // Changes made after applying survive a restore.
        let merged = opencode_merge(None, "gpt-5").unwrap();
        let mut v: Value = serde_json::from_str(&merged.text).unwrap();
        v["theme"] = json!("dark");
        let after = opencode_remove(&v.to_string(), Some(&merged.previous)).unwrap().unwrap();
        assert_eq!(serde_json::from_str::<Value>(&after).unwrap()["theme"], "dark");
    }

    #[test]
    fn opencode_refuses_what_it_cannot_read() {
        assert!(opencode_merge(Some("{nope"), "gpt-5").is_err(), "invalid JSON is refused");
        assert!(opencode_merge(Some("[1,2]"), "gpt-5").is_err());
        assert!(opencode_merge(Some(r#"{"provider":"x"}"#), "gpt-5").is_err());
        assert!(opencode_merge(None, "antigravity/gemini").is_err());
        assert!(opencode_merge(None, "  ").is_err());
        assert!(opencode_remove("{nope", None).is_err());
        assert!(opencode_diff(Some("{nope"), "gpt-5").is_err());
        // Empty and missing files are a fresh config, not an error.
        assert!(opencode_merge(Some(""), "gpt-5").is_ok());
        assert!(opencode_merge(Some("\u{feff}{}"), "gpt-5").is_ok());
        // A hand-written provider is not claimed as Ledge's.
        assert_eq!(opencode_applied(Some(r#"{"provider":{"9router":{"options":{"baseURL":"http://127.0.0.1:20128/v1","apiKey":"sk-x"},"models":{"m":{}}}}}"#)), None);
        assert_eq!(opencode_applied(Some("{nope")), None);
        assert_eq!(opencode_applied(None), None);
    }

    #[test]
    fn stored_previous_survives_the_settings_file() {
        // It lives in config.toml as JSON text, so no JSON null or nested
        // table can break saving, and no key is in it.
        let merged = opencode_merge(Some(r#"{"provider":{"9router":{"npm":"old","options":{"apiKey":"sk-secret","x":null}}}}"#), "gpt-5").unwrap();
        let cfg = AgentCfg { router_opencode_prev: Some(merged.previous), router_opencode_model: "gpt-5".into(), ..Default::default() };
        let text = toml::to_string(&cfg).unwrap();
        assert!(!text.contains("sk-secret"), "{text}");
        let back: AgentCfg = toml::from_str(&text).unwrap();
        assert_eq!(back.router_opencode_prev, cfg.router_opencode_prev);
        assert_eq!(back.router_opencode_model, "gpt-5");
    }

    #[test]
    fn toggle_phases_follow_install_version_and_consent() {
        // Missing (or only a config folder): install options, never a start.
        assert_eq!(found_state(false, Some((9, 9, 9))), FoundState::Missing);
        assert_eq!(phase_after_check(FoundState::Missing, true), Phase::NotInstalled);
        // The version gate is kept: unknown and too old are shown, not used.
        assert_eq!(found_state(true, None), FoundState::UnknownVersion);
        assert_eq!(found_state(true, Some((0, 5, 5))), FoundState::TooOld);
        assert_eq!(found_state(true, Some(MIN_VERSION)), FoundState::Ready);
        assert_eq!(phase_after_check(FoundState::TooOld, true), Phase::Blocked);
        assert_eq!(phase_after_check(FoundState::UnknownVersion, true), Phase::Blocked);
        // First time on: the checklist comes before any start or fetch.
        assert_eq!(phase_after_check(FoundState::Ready, false), Phase::NeedsConsent);
        // Consented earlier this session: turning on starts straight away.
        assert_eq!(phase_after_check(FoundState::Ready, true), Phase::Starting);
        let mut consent = Consent::default();
        assert!(!can_start(FoundState::Ready, consent, false));
        consent.toggle(0);
        consent.toggle(1);
        assert!(!can_start(FoundState::Ready, consent, false), "two of three is not consent");
        consent.toggle(2);
        assert!(can_start(FoundState::Ready, consent, false));
        assert!(can_start(FoundState::Ready, Consent::default(), true), "earlier consent this session counts");
        assert!(!can_start(FoundState::TooOld, consent, true), "consent never lifts the version gate");
        assert!(!can_start(FoundState::Missing, consent, true));
        assert_eq!(phase_after_start(true), Phase::Ready);
        assert_eq!(phase_after_start(false), Phase::Failed);
        assert_eq!(Phase::default(), Phase::Off);
    }

    #[test]
    fn start_is_loopback_on_the_fixed_port() {
        assert_eq!(start_args(), ["--host", "127.0.0.1", "--port", "20128", "--no-browser"]);
        assert_eq!(INSTALL_COMMAND, "npm install -g 9router");
    }

    #[test]
    fn model_rows_say_how_each_model_stands() {
        assert_eq!(model_state("gpt-5", None, None), ModelState::Usable);
        assert_eq!(model_state("gpt-5", Some("gpt-5"), None), ModelState::Chosen);
        assert_eq!(model_state("gpt-5", Some("gpt-5"), Some("gpt-5")), ModelState::InUse);
        assert_eq!(model_state("antigravity/gemini", Some("antigravity/gemini"), None), ModelState::NotUsable);
        assert_eq!(model_state("  ", None, None), ModelState::NotUsable);
    }

    #[test]
    fn package_version_needs_the_right_package() {
        let names = ["opencode-ai", "@opencode/cli", "opencode"];
        assert_eq!(package_version(r#"{"name":"opencode-ai","version":"1.2.3"}"#, &names).as_deref(), Some("1.2.3"));
        assert_eq!(package_version(r#"{"name":"@opencode/cli","version":"2.0.0-beta.1"}"#, &names).as_deref(), Some("2.0.0-beta.1"));
        // A plugin folder's package.json is not OpenCode's version.
        assert_eq!(package_version(r#"{"name":"my-plugin","version":"9.9.9","dependencies":{"@opencode-ai/plugin":"1.0.0"}}"#, &names), None);
        assert_eq!(package_version(r#"{"name":"opencode-ai","version":"latest"}"#, &names), None);
        assert_eq!(package_version(r#"{"name":"opencode-ai"}"#, &names), None);
        assert_eq!(package_version("not json", &names), None);
        assert_eq!(package_version(r#"{"name":"9router","version":"0.5.6"}"#, &["9router"]).as_deref(), Some("0.5.6"));
    }

    #[test]
    fn apply_and_restore_round_trip() {
        let mut cfg = AgentCfg { provider: Provider::DeepSeek, model: "deepseek-reasoner".into(), enabled: false, ..Default::default() };
        let d = diff(&cfg, "claude-sonnet-4");
        assert!(d.contains("https://api.deepseek.com/v1 -> http://127.0.0.1:20128/v1"), "{d}");
        assert!(d.contains("deepseek-reasoner -> claude-sonnet-4"), "{d}");
        let prev = apply(&mut cfg, "claude-sonnet-4").unwrap();
        assert_eq!((cfg.provider, cfg.url().as_str(), cfg.model_name().as_str(), cfg.enabled, cfg.router_on), (Provider::Custom, "http://127.0.0.1:20128/v1", "claude-sonnet-4", true, true));
        assert_eq!(cfg.problem(), None, "loopback http is allowed");
        restore(&mut cfg, &prev);
        assert_eq!((cfg.provider, cfg.base_url.as_str(), cfg.model.as_str(), cfg.enabled, cfg.router_on), (Provider::DeepSeek, "", "deepseek-reasoner", false, false));
        assert!(apply(&mut cfg, "antigravity/gemini").is_err());
        assert!(apply(&mut cfg, "  ").is_err());
        assert!(is_router_endpoint("http://127.0.0.1:20128/v1"));
        assert!(!is_router_endpoint("https://api.deepseek.com/v1"));
    }
}
