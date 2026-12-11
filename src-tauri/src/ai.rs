//! AI proofreading via Claude (Anthropic API) or ChatGPT (OpenAI API).
//!
//! The user pastes their own API key. Keys are stored in Windows Credential
//! Manager through `keyring`. Only the non-secret settings (active provider,
//! chosen model) go to `prefs.json` in the app config dir.
//!
//! All HTTP runs here in the backend, so the webview never sees a key.

use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::{fs, path::PathBuf, time::Duration};
use tauri::{AppHandle, Manager};

use crate::style::{self, Mode, Style};

/// Credential Manager service that keys and the ChatGPT session are saved under.
pub(crate) const KEYRING_SERVICE: &str = "nib";

const ANTHROPIC_MESSAGES_URL: &str = "https://api.anthropic.com/v1/messages";
const ANTHROPIC_MODELS_URL: &str = "https://api.anthropic.com/v1/models";
const ANTHROPIC_VERSION: &str = "2026-10-21";
const ANTHROPIC_FALLBACK_BETA: &str = "server-side-fallback-2026-07-01";

const OPENAI_RESPONSES_URL: &str = "https://api.openai.com/v1/responses";
const OPENAI_MODELS_URL: &str = "https://api.openai.com/v1/models";

const ANTHROPIC_MODELS: &[(&str, &str)] = &[
    ("claude-opus-5-5", "Claude Opus 5.5 · most accurate"),
    ("claude-sonnet-5-5", "Claude Sonnet 5.5 · balanced"),
    ("claude-haiku-5-5", "Claude Haiku 5.5 · fastest, cheapest"),
];
const ANTHROPIC_DEFAULT_MODEL: &str = "claude-opus-5-5";

/// Tried in order when picking a default OpenAI model from the live list.
const OPENAI_PREFERRED: &[&str] = &["gpt-5.5-mini", "gpt-5-mini", "gpt-5.5", "gpt-5", "gpt-4.1-mini"];


// ─── Types ───────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ProviderId {
    Anthropic,
    Openai,
    /// Signed in with a ChatGPT account; billed to the plan, not an API key.
    ChatgptPlan,
}

impl ProviderId {
    fn label(self) -> &'static str {
        match self {
            ProviderId::Anthropic => "Claude",
            ProviderId::Openai => "OpenAI API",
            ProviderId::ChatgptPlan => "ChatGPT plan",
        }
    }
    fn keyring_user(self) -> &'static str {
        match self {
            ProviderId::Anthropic => "anthropic-api-key",
            ProviderId::Openai => "openai-api-key",
            ProviderId::ChatgptPlan => "chatgpt-plan-session",
        }
    }
}

const ALL_PROVIDERS: [ProviderId; 3] =
    [ProviderId::Anthropic, ProviderId::Openai, ProviderId::ChatgptPlan];

/// Whether the provider has a stored key (or, for the plan, a sign-in).
fn has_credentials(provider: ProviderId) -> bool {
    match provider {
        ProviderId::ChatgptPlan => crate::chatgpt_plan::load().is_some(),
        p => load_key(p).is_some(),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct Prefs {
    #[serde(default)]
    provider: Option<ProviderId>,
    #[serde(default)]
    anthropic_model: Option<String>,
    #[serde(default)]
    openai_model: Option<String>,
    #[serde(default)]
    chatgpt_plan_model: Option<String>,
    /// How rewrites should sound.
    #[serde(default)]
    style: Style,
}

#[derive(Debug, Clone, Serialize)]
pub struct AiStatus {
    pub configured: bool,
    pub provider: Option<ProviderId>,
    pub provider_label: Option<String>,
    pub model: Option<String>,
    /// Last four characters of the stored key (or the plan account email), for display only.
    pub key_hint: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ModelOption {
    pub id: String,
    pub label: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ModelSettings {
    pub provider: Option<ProviderId>,
    pub selected: String,
    pub models: Vec<ModelOption>,
}

/// Cached OpenAI model list (fetching it on every Settings open is slow).
#[derive(Default)]
pub struct AiState {
    openai_models: Mutex<Option<Vec<String>>>,
}

// ─── Storage ─────────────────────────────────────────────────────────────────

fn prefs_path(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app
        .path()
        .app_config_dir()
        .map_err(|e| format!("config dir: {e}"))?;
    fs::create_dir_all(&dir).map_err(|e| format!("mkdir: {e}"))?;
    Ok(dir.join("prefs.json"))
}

fn load_prefs(app: &AppHandle) -> Prefs {
    prefs_path(app)
        .ok()
        .and_then(|p| fs::read_to_string(p).ok())
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

fn save_prefs(app: &AppHandle, prefs: &Prefs) -> Result<(), String> {
    let path = prefs_path(app)?;
    let raw = serde_json::to_string_pretty(prefs).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, raw).map_err(|e| format!("write prefs: {e}"))?;
    fs::rename(&tmp, &path).map_err(|e| format!("save prefs: {e}"))
}

fn key_entry(provider: ProviderId) -> Result<keyring::Entry, String> {
    keyring::Entry::new(KEYRING_SERVICE, provider.keyring_user())
        .map_err(|e| format!("Credential Manager: {e}"))
}

fn load_key(provider: ProviderId) -> Option<String> {
    key_entry(provider).ok()?.get_password().ok()
}

fn key_hint(key: &str) -> String {
    let tail: String = key.chars().rev().take(4).collect::<Vec<_>>().into_iter().rev().collect();
    format!("…{tail}")
}

fn http() -> Result<reqwest::blocking::Client, String> {
    reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(90))
        .build()
        .map_err(|e| e.to_string())
}

// ─── Model selection ─────────────────────────────────────────────────────────

fn fetch_openai_models(key: &str) -> Result<Vec<String>, String> {
    let res = http()?
        .get(OPENAI_MODELS_URL)
        .bearer_auth(key)
        .send()
        .map_err(|e| format!("OpenAI network error: {e}"))?;
    let status = res.status();
    if status.as_u16() == 401 {
        return Err("OpenAI rejected this API key.".into());
    }
    let json: serde_json::Value = res.json().map_err(|e| format!("OpenAI: {e}"))?;
    if !status.is_success() {
        return Err(api_error("OpenAI", status, &json));
    }
    let skip = ["audio", "realtime", "image", "tts", "transcribe", "search", "embedding", "codex"];
    let mut ids: Vec<String> = json["data"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|m| m["id"].as_str())
        .filter(|id| id.starts_with("gpt-") && !skip.iter().any(|s| id.contains(s)))
        .map(String::from)
        .collect();
    ids.sort();
    ids.reverse();
    Ok(ids)
}

fn validate_anthropic_key(key: &str) -> Result<(), String> {
    let res = http()?
        .get(ANTHROPIC_MODELS_URL)
        .header("x-api-key", key)
        .header("anthropic-version", ANTHROPIC_VERSION)
        .send()
        .map_err(|e| format!("Anthropic network error: {e}"))?;
    let status = res.status();
    if status.is_success() {
        return Ok(());
    }
    if status.as_u16() == 401 {
        return Err("Anthropic rejected this API key.".into());
    }
    let json: serde_json::Value = res.json().unwrap_or_default();
    Err(api_error("Claude", status, &json))
}

fn openai_models(app: &AppHandle, key: &str) -> Result<Vec<String>, String> {
    let state = app.state::<AiState>();
    if let Some(cached) = state.openai_models.lock().clone() {
        return Ok(cached);
    }
    let ids = fetch_openai_models(key)?;
    *state.openai_models.lock() = Some(ids.clone());
    Ok(ids)
}

fn default_openai_model(ids: &[String]) -> String {
    OPENAI_PREFERRED
        .iter()
        .find(|p| ids.iter().any(|id| id == *p))
        .map(|s| s.to_string())
        .or_else(|| ids.first().cloned())
        .unwrap_or_else(|| "gpt-5-mini".into())
}

fn selected_model(app: &AppHandle, prefs: &Prefs, provider: ProviderId) -> String {
    match provider {
        ProviderId::Anthropic => prefs
            .anthropic_model
            .clone()
            .filter(|m| ANTHROPIC_MODELS.iter().any(|(id, _)| id == m))
            .unwrap_or_else(|| ANTHROPIC_DEFAULT_MODEL.into()),
        ProviderId::Openai => prefs.openai_model.clone().unwrap_or_else(|| {
            load_key(provider)
                .and_then(|k| openai_models(app, &k).ok())
                .map(|ids| default_openai_model(&ids))
                .unwrap_or_else(|| "gpt-5-mini".into())
        }),
        ProviderId::ChatgptPlan => prefs
            .chatgpt_plan_model
            .clone()
            .filter(|m| crate::chatgpt_plan::MODELS.iter().any(|(id, _)| id == m))
            .unwrap_or_else(|| crate::chatgpt_plan::DEFAULT_MODEL.into()),
    }
}

fn status_inner(app: &AppHandle) -> AiStatus {
    let prefs = load_prefs(app);
    let Some(provider) = prefs.provider else {
        return AiStatus {
            configured: false,
            provider: None,
            provider_label: None,
            model: None,
            key_hint: None,
        };
    };
    let (configured, hint) = match provider {
        ProviderId::ChatgptPlan => match crate::chatgpt_plan::load() {
            Some(s) => (true, Some(s.email.unwrap_or_else(|| "signed in".into()))),
            None => (false, None),
        },
        p => {
            let key = load_key(p);
            (key.is_some(), key.as_deref().map(key_hint))
        }
    };
    AiStatus {
        configured,
        provider: Some(provider),
        provider_label: Some(provider.label().into()),
        model: configured.then(|| selected_model(app, &prefs, provider)),
        key_hint: hint,
    }
}

// ─── Inference ───────────────────────────────────────────────────────────────

fn api_error(who: &str, status: reqwest::StatusCode, json: &serde_json::Value) -> String {
    match json.pointer("/error/message").and_then(|v| v.as_str()) {
        Some(m) => format!("{who}: {m}"),
        None => format!("{who} error {status}"),
    }
}

fn call_anthropic(key: &str, model: &str, system: &str, text: &str) -> Result<String, String> {
    // Haiku has no server-side refusal fallback; the others take "default".
    let with_fallback = !model.starts_with("claude-haiku");
    let mut body = serde_json::json!({
        "model": model,
        "max_tokens": 16000,
        "system": system,
        // Proofreading is simple; low effort keeps it fast and cheap.
        "output_config": { "effort": "low" },
        "messages": [{ "role": "user", "content": text }],
    });
    let mut req = http()?
        .post(ANTHROPIC_MESSAGES_URL)
        .header("x-api-key", key)
        .header("anthropic-version", ANTHROPIC_VERSION)
        .header("content-type", "application/json");
    if with_fallback {
        body["fallbacks"] = serde_json::json!("default");
        req = req.header("anthropic-beta", ANTHROPIC_FALLBACK_BETA);
    }

    let res = req
        .json(&body)
        .send()
        .map_err(|e| format!("Claude network error: {e}"))?;
    let status = res.status();
    let json: serde_json::Value = res.json().map_err(|e| format!("Claude: {e}"))?;
    match status.as_u16() {
        200 => {}
        401 => return Err("Claude rejected the API key. Update it in Settings.".into()),
        429 => return Err(api_error("Claude", status, &json)),
        _ => return Err(api_error("Claude", status, &json)),
    }
    if json["stop_reason"] == "refusal" {
        return Err("Claude declined to proofread this text.".into());
    }
    let out: String = json["content"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|b| b["type"] == "text")
        .filter_map(|b| b["text"].as_str())
        .collect();
    if out.trim().is_empty() {
        return Err("Claude returned an empty response.".into());
    }
    Ok(out)
}

fn call_openai(key: &str, model: &str, system: &str, text: &str) -> Result<String, String> {
    let body = serde_json::json!({
        "model": model,
        "instructions": system,
        "input": text,
        "store": false,
    });
    let res = http()?
        .post(OPENAI_RESPONSES_URL)
        .bearer_auth(key)
        .json(&body)
        .send()
        .map_err(|e| format!("ChatGPT network error: {e}"))?;
    let status = res.status();
    let json: serde_json::Value = res.json().map_err(|e| format!("ChatGPT: {e}"))?;
    match status.as_u16() {
        200 => {}
        401 => return Err("OpenAI rejected the API key. Update it in Settings.".into()),
        429 if json.pointer("/error/code").and_then(|v| v.as_str()) == Some("insufficient_quota") => {
            return Err("Your OpenAI API account has no credit. API usage is billed separately from a ChatGPT subscription: add credit at platform.openai.com → Settings → Billing, or switch to Claude.".into())
        }
        429 => return Err(api_error("ChatGPT", status, &json)),
        _ => return Err(api_error("ChatGPT", status, &json)),
    }
    if let Some(t) = json["output_text"].as_str() {
        return Ok(t.to_string());
    }
    let out: String = json["output"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|item| item["type"] == "message")
        .flat_map(|item| item["content"].as_array().cloned().unwrap_or_default())
        .filter(|part| part["type"] == "output_text")
        .filter_map(|part| part["text"].as_str().map(String::from))
        .collect();
    if out.trim().is_empty() {
        return Err("ChatGPT returned an empty response.".into());
    }
    Ok(out)
}

// ─── Commands ────────────────────────────────────────────────────────────────

#[tauri::command]
pub async fn ai_status(app: AppHandle) -> AiStatus {
    tauri::async_runtime::spawn_blocking(move || status_inner(&app))
        .await
        .unwrap_or(AiStatus {
            configured: false,
            provider: None,
            provider_label: None,
            model: None,
            key_hint: None,
        })
}

/// Checks the key against the provider (a free models-list call), stores it in
/// Credential Manager, and makes that provider active.
#[tauri::command]
pub async fn set_api_key(
    app: AppHandle,
    provider: ProviderId,
    key: String,
) -> Result<AiStatus, String> {
    let key = key.trim().to_string();
    if key.is_empty() {
        return Err("Paste an API key first.".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        match provider {
            ProviderId::Anthropic => validate_anthropic_key(&key)?,
            ProviderId::ChatgptPlan => return Err("Use Sign in with ChatGPT for a ChatGPT plan.".into()),
            ProviderId::Openai => {
                let ids = fetch_openai_models(&key)?;
                *app.state::<AiState>().openai_models.lock() = Some(ids);
            }
        }
        key_entry(provider)?
            .set_password(&key)
            .map_err(|e| format!("Couldn't save the key: {e}"))?;
        let mut prefs = load_prefs(&app);
        prefs.provider = Some(provider);
        save_prefs(&app, &prefs)?;
        Ok(status_inner(&app))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Switch the active provider to one whose key is already stored.
#[tauri::command]
pub fn set_provider(app: AppHandle, provider: ProviderId) -> Result<AiStatus, String> {
    if !has_credentials(provider) {
        return Err(match provider {
            ProviderId::ChatgptPlan => "Sign in with ChatGPT first.".into(),
            p => format!("Add a {} API key first.", p.label()),
        });
    }
    activate(&app, provider)
}

/// Make `provider` the active one and return the new status.
pub(crate) fn activate(app: &AppHandle, provider: ProviderId) -> Result<AiStatus, String> {
    let mut prefs = load_prefs(app);
    prefs.provider = Some(provider);
    save_prefs(app, &prefs)?;
    Ok(status_inner(app))
}

/// Which providers have a stored key.
#[tauri::command]
pub fn stored_providers() -> Vec<ProviderId> {
    ALL_PROVIDERS.into_iter().filter(|p| has_credentials(*p)).collect()
}

#[tauri::command]
pub fn remove_api_key(app: AppHandle, provider: ProviderId) -> Result<AiStatus, String> {
    if provider == ProviderId::ChatgptPlan {
        crate::chatgpt_plan::sign_out();
    } else if let Ok(entry) = key_entry(provider) {
        let _ = entry.delete_credential();
    }
    let mut prefs = load_prefs(&app);
    if prefs.provider == Some(provider) {
        prefs.provider = stored_providers().into_iter().next();
    }
    save_prefs(&app, &prefs)?;
    if provider == ProviderId::Openai {
        *app.state::<AiState>().openai_models.lock() = None;
    }
    Ok(status_inner(&app))
}

#[tauri::command]
pub async fn get_model_settings(app: AppHandle) -> Result<ModelSettings, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let prefs = load_prefs(&app);
        let Some(provider) = prefs.provider else {
            return Ok(ModelSettings {
                provider: None,
                selected: String::new(),
                models: vec![],
            });
        };
        let models = match provider {
            ProviderId::Anthropic => ANTHROPIC_MODELS
                .iter()
                .map(|(id, label)| ModelOption {
                    id: id.to_string(),
                    label: label.to_string(),
                })
                .collect(),
            ProviderId::Openai => {
                let key = load_key(provider).ok_or("No OpenAI key stored.")?;
                openai_models(&app, &key)?
                    .into_iter()
                    .map(|id| ModelOption { label: id.clone(), id })
                    .collect()
            }
            ProviderId::ChatgptPlan => crate::chatgpt_plan::MODELS
                .iter()
                .map(|(id, label)| ModelOption {
                    id: id.to_string(),
                    label: label.to_string(),
                })
                .collect(),
        };
        Ok(ModelSettings {
            provider: Some(provider),
            selected: selected_model(&app, &prefs, provider),
            models,
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn set_model(app: AppHandle, model: String) -> Result<(), String> {
    let mut prefs = load_prefs(&app);
    match prefs.provider {
        Some(ProviderId::Anthropic) => prefs.anthropic_model = Some(model),
        Some(ProviderId::Openai) => prefs.openai_model = Some(model),
        Some(ProviderId::ChatgptPlan) => prefs.chatgpt_plan_model = Some(model),
        None => return Err("Choose a provider first.".into()),
    }
    save_prefs(&app, &prefs)
}

#[tauri::command]
pub fn get_style(app: AppHandle) -> Style {
    load_prefs(&app).style
}

#[tauri::command]
pub fn set_style(app: AppHandle, style: Style) -> Result<(), String> {
    let mut prefs = load_prefs(&app);
    prefs.style = Style {
        notes: style.notes.chars().take(style::MAX_NOTES).collect(),
        ..style
    };
    save_prefs(&app, &prefs)
}

/// Rewrite `text`, typed in `app_name`, in the user's style (or fix it only).
/// Returns the new text without touching the field: the panel previews it
/// and replaces the field only when the user accepts.
#[tauri::command]
pub async fn rewrite_text(
    app: AppHandle,
    text: String,
    app_name: String,
    mode: Mode,
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let prefs = load_prefs(&app);
        let provider = prefs
            .provider
            .ok_or("No AI provider set. Open Settings and connect Claude or ChatGPT.")?;
        let model = selected_model(&app, &prefs, provider);
        let system = style::system_prompt(mode, &prefs.style, &app_name);
        eprintln!("[ai] {mode:?} {} chars from {app_name} with {model}", text.len());
        let key = || {
            load_key(provider)
                .ok_or_else(|| format!("No {} API key stored. Add one in Settings.", provider.label()))
        };
        let out = match provider {
            ProviderId::Anthropic => call_anthropic(&key()?, &model, &system, &text),
            ProviderId::Openai => call_openai(&key()?, &model, &system, &text),
            ProviderId::ChatgptPlan => crate::chatgpt_plan::proofread(&system, &model, &text),
        }
        .inspect_err(|e| eprintln!("[ai] error: {e}"))?;
        Ok(out.trim().to_string())
    })
    .await
    .map_err(|e| format!("rewrite task: {e}"))?
}
