//! "Sign in with ChatGPT": fixes are billed to the user's ChatGPT plan
//! credits instead of an API balance.
//!
//! This reuses the Codex CLI's OAuth client and the Codex responses endpoint.
//! It is NOT an official third-party integration, so OpenAI can change or
//! block it at any time.
//!
//! Tokens are kept in Windows Credential Manager. One credential holds at most
//! 2560 bytes, which the tokens exceed, so the JSON is split across several.

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, State};
use tauri_plugin_opener::OpenerExt;

const CLIENT_ID: &str = "app_EMoamEEZ73f0CkXaXp7hrann";
const AUTHORIZE_URL: &str = "https://auth.openai.com/oauth/authorize";
const TOKEN_URL: &str = "https://auth.openai.com/oauth/token";
const REDIRECT_URI: &str = "http://localhost:1455/auth/callback";
const SCOPE: &str = "openid profile email offline_access api.connectors.read api.connectors.invoke";
const RESPONSES_URL: &str = "https://chatgpt.com/backend-api/codex/responses";

use crate::ai::KEYRING_SERVICE;
const KEYRING_USER: &str = "chatgpt-plan-session";

/// Models offered on the ChatGPT plan (Codex) surface. Availability depends on
/// the plan; the server rejects ones it doesn't allow.
pub const MODELS: &[(&str, &str)] = &[
    ("gpt-5.6-luna", "GPT-5.6 Luna"),
    ("gpt-5.5", "GPT-5.5"),
    ("gpt-5.4", "GPT-5.4"),
    ("gpt-5.2", "GPT-5.2"),
    ("gpt-4.1", "GPT-4.1"),
    ("o4-mini", "o4-mini"),
];
pub const DEFAULT_MODEL: &str = "gpt-5.6-luna";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Session {
    access_token: String,
    refresh_token: String,
    /// Only needed during sign-in (for the email); not stored, to save space.
    #[serde(skip)]
    id_token: Option<String>,
    #[serde(default)]
    account_id: Option<String>,
    /// Email, for display.
    #[serde(default)]
    pub email: Option<String>,
    /// Unix seconds.
    #[serde(default)]
    expires_at: i64,
}

/// Lets the UI cancel a sign-in that is waiting for the browser.
#[derive(Default)]
pub struct LoginState {
    cancel: Arc<AtomicBool>,
}

// ─── Storage ─────────────────────────────────────────────────────────────────

fn entry() -> Result<keyring::Entry, String> {
    keyring::Entry::new(KEYRING_SERVICE, KEYRING_USER).map_err(|e| format!("Credential Manager: {e}"))
}

/// Characters per credential; stored as UTF-16, so 1200 chars = 2400 bytes.
const CHUNK_CHARS: usize = 1200;
const CHUNK_PREFIX: &str = "chunks:";

fn chunk_entry(i: usize) -> Result<keyring::Entry, String> {
    keyring::Entry::new(KEYRING_SERVICE, &format!("{KEYRING_USER}-{i}"))
        .map_err(|e| format!("Credential Manager: {e}"))
}

fn chunk_count() -> usize {
    entry()
        .ok()
        .and_then(|e| e.get_password().ok())
        .and_then(|head| head.strip_prefix(CHUNK_PREFIX)?.parse().ok())
        .unwrap_or(0)
}

pub fn load() -> Option<Session> {
    let head = entry().ok()?.get_password().ok()?;
    let raw = match head.strip_prefix(CHUNK_PREFIX) {
        Some(n) => (0..n.parse::<usize>().ok()?)
            .map(|i| chunk_entry(i).ok()?.get_password().ok())
            .collect::<Option<String>>()?,
        None => head,
    };
    serde_json::from_str(&raw).ok()
}

fn save(session: &Session) -> Result<(), String> {
    let raw = serde_json::to_string(session).map_err(|e| e.to_string())?;
    let chars: Vec<char> = raw.chars().collect();
    let chunks: Vec<String> = chars.chunks(CHUNK_CHARS).map(|c| c.iter().collect()).collect();
    let err = |e: keyring::Error| format!("Couldn't save the ChatGPT sign-in: {e}");
    let old = chunk_count();
    for (i, chunk) in chunks.iter().enumerate() {
        chunk_entry(i)?.set_password(chunk).map_err(err)?;
    }
    for i in chunks.len()..old {
        if let Ok(e) = chunk_entry(i) {
            let _ = e.delete_credential();
        }
    }
    entry()?
        .set_password(&format!("{CHUNK_PREFIX}{}", chunks.len()))
        .map_err(err)
}

pub fn sign_out() {
    for i in 0..chunk_count() {
        if let Ok(e) = chunk_entry(i) {
            let _ = e.delete_credential();
        }
    }
    if let Ok(e) = entry() {
        let _ = e.delete_credential();
    }
}

// ─── Tokens ──────────────────────────────────────────────────────────────────

fn jwt_payload(token: &str) -> Option<serde_json::Value> {
    let part = token.split('.').nth(1)?;
    serde_json::from_slice(&URL_SAFE_NO_PAD.decode(part).ok()?).ok()
}

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn http() -> Result<reqwest::blocking::Client, String> {
    reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(90))
        .build()
        .map_err(|e| e.to_string())
}

fn token_request(form: &[(&str, &str)]) -> Result<serde_json::Value, String> {
    let res = http()?
        .post(TOKEN_URL)
        .header("Accept", "application/json")
        .form(form)
        .send()
        .map_err(|e| format!("ChatGPT sign-in network error: {e}"))?;
    let status = res.status();
    let body = res.text().map_err(|e| e.to_string())?;
    if !status.is_success() {
        return Err(format!("ChatGPT sign-in failed ({status}). Sign in again."));
    }
    serde_json::from_str(&body).map_err(|e| format!("ChatGPT sign-in: {e}"))
}

fn session_from(json: &serde_json::Value, prev: Option<&Session>) -> Result<Session, String> {
    let access = json["access_token"]
        .as_str()
        .ok_or("ChatGPT sign-in returned no access token")?
        .to_string();
    let refresh = json["refresh_token"]
        .as_str()
        .map(String::from)
        .or_else(|| prev.map(|p| p.refresh_token.clone()))
        .ok_or("ChatGPT sign-in returned no refresh token")?;
    let id_token = json["id_token"]
        .as_str()
        .map(String::from)
        .or_else(|| prev.and_then(|p| p.id_token.clone()));
    let claims = jwt_payload(&access);
    let account_id = claims
        .as_ref()
        .and_then(|c| c.pointer("/https:~1~1api.openai.com~1auth/chatgpt_account_id"))
        .or_else(|| claims.as_ref().and_then(|c| c.get("chatgpt_account_id")))
        .and_then(|v| v.as_str())
        .map(String::from)
        .or_else(|| prev.and_then(|p| p.account_id.clone()));
    let email = id_token
        .as_deref()
        .and_then(jwt_payload)
        .and_then(|c| c["email"].as_str().map(String::from))
        .or_else(|| prev.and_then(|p| p.email.clone()));
    let expires_at = match json["expires_in"].as_i64() {
        Some(secs) if secs > 0 => now() + secs,
        _ => claims.and_then(|c| c["exp"].as_i64()).unwrap_or(0),
    };
    Ok(Session {
        access_token: access,
        refresh_token: refresh,
        id_token,
        account_id,
        email,
        expires_at,
    })
}

fn refresh(session: &Session) -> Result<Session, String> {
    let json = token_request(&[
        ("grant_type", "refresh_token"),
        ("refresh_token", &session.refresh_token),
        ("client_id", CLIENT_ID),
    ])?;
    let next = session_from(&json, Some(session))?;
    save(&next)?;
    Ok(next)
}

/// A usable session, refreshed if it expires within five minutes.
fn fresh_session() -> Result<Session, String> {
    let session = load().ok_or("Not signed in to ChatGPT. Sign in again in Settings.")?;
    if session.expires_at > 0 && now() >= session.expires_at - 300 {
        return refresh(&session);
    }
    Ok(session)
}

// ─── Sign-in (OAuth with PKCE + loopback callback) ───────────────────────────

fn random_b64(len: usize) -> String {
    let mut bytes = vec![0u8; len];
    rand::thread_rng().fill_bytes(&mut bytes);
    URL_SAFE_NO_PAD.encode(bytes)
}

fn authorize_url(challenge: &str, state: &str) -> String {
    let enc = |s: &str| urlencoding::encode(s).into_owned();
    format!(
        "{AUTHORIZE_URL}?response_type=code&client_id={}&redirect_uri={}&scope={}&code_challenge={}&code_challenge_method=S256&state={}&id_token_add_organizations=true&codex_cli_simplified_flow=true&originator=codex_cli_rs",
        enc(CLIENT_ID),
        enc(REDIRECT_URI),
        enc(SCOPE),
        enc(challenge),
        enc(state),
    )
}

fn html(body: &str, status: u16) -> tiny_http::Response<std::io::Cursor<Vec<u8>>> {
    let page = format!(
        "<!doctype html><html><head><meta charset='utf-8'><title>Nib</title></head>\
         <body style='margin:0;min-height:100vh;display:grid;place-items:center;background:#f4f5f8;\
         font-family:system-ui,sans-serif;color:#1b1f29'>\
         <main style='background:#fff;border:1px solid #e2e5eb;border-radius:20px;padding:40px 48px;\
         text-align:center;box-shadow:0 12px 32px rgb(16 24 40/.08)'>\
         <svg width='48' height='48' viewBox='0 0 1024 1024' aria-hidden='true'>\
         <rect width='1024' height='1024' rx='240' fill='#3352ff'/>\
         <path d='M276 744V520c0-128 84-204 192-204s192 76 192 204v224' fill='none' stroke='#fff' \
         stroke-width='128' stroke-linecap='round'/><circle cx='812' cy='744' r='68' fill='#ff6b5b'/></svg>\
         {body}</main></body></html>"
    );
    tiny_http::Response::from_string(page)
        .with_header(tiny_http::Header::from_bytes(&b"Content-Type"[..], &b"text/html"[..]).unwrap())
        .with_status_code(status)
}

/// Wait on localhost:1455 for the browser redirect and return the auth code.
fn wait_for_code(expected_state: &str, cancel: &AtomicBool) -> Result<String, String> {
    let server = tiny_http::Server::http("127.0.0.1:1455").map_err(|e| {
        format!("Couldn't listen on localhost:1455 for the ChatGPT sign-in (is Codex signing in at the same time?): {e}")
    })?;
    let deadline = Instant::now() + Duration::from_secs(180);
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err("Sign-in cancelled.".into());
        }
        if Instant::now() > deadline {
            return Err("ChatGPT sign-in timed out. Try again.".into());
        }
        let Ok(Some(req)) = server.recv_timeout(Duration::from_millis(400)) else {
            continue;
        };
        let url = req.url().to_string();
        if !url.starts_with("/auth/callback") {
            let _ = req.respond(html("Not found", 404));
            continue;
        }
        let params: HashMap<String, String> = url
            .split_once('?')
            .map(|(_, q)| q)
            .unwrap_or("")
            .split('&')
            .filter_map(|pair| {
                let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
                Some((
                    urlencoding::decode(k).ok()?.into_owned(),
                    urlencoding::decode(&v.replace('+', " ")).ok()?.into_owned(),
                ))
            })
            .collect();
        if let Some(err) = params.get("error") {
            let _ = req.respond(html("<h2 style='margin:20px 0 6px'>Sign-in failed</h2><p style='margin:0;color:#565d6d'>Close this tab and try again from Nib.</p>", 400));
            let desc = params.get("error_description").cloned().unwrap_or_default();
            return Err(format!("ChatGPT sign-in was refused: {err} {desc}"));
        }
        if params.get("state").map(String::as_str) != Some(expected_state) {
            let _ = req.respond(html("<h2 style='margin:20px 0 6px'>Sign-in failed</h2><p style='margin:0;color:#565d6d'>Close this tab and try again from Nib.</p>", 400));
            return Err("ChatGPT sign-in didn't match this request. Try again.".into());
        }
        let code = params.get("code").cloned().ok_or("ChatGPT sign-in returned no code")?;
        let _ = req.respond(html(
            "<h2 style='margin:20px 0 6px'>Signed in to Nib</h2>\
             <p style='margin:0;color:#565d6d'>You can close this tab and go back to Nib.</p>\
             <script>setTimeout(()=>window.close(),800)</script>",
            200,
        ));
        return Ok(code);
    }
}

/// Open the browser, wait for the user to approve, and store the session.
pub fn login(app: &AppHandle, cancel: &AtomicBool) -> Result<Session, String> {
    let verifier = random_b64(32);
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    let state = random_b64(16);
    app.opener()
        .open_url(authorize_url(&challenge, &state), None::<&str>)
        .map_err(|e| format!("Couldn't open the browser: {e}"))?;
    let code = wait_for_code(&state, cancel)?;
    let json = token_request(&[
        ("grant_type", "authorization_code"),
        ("client_id", CLIENT_ID),
        ("code", &code),
        ("code_verifier", &verifier),
        ("redirect_uri", REDIRECT_URI),
    ])?;
    let session = session_from(&json, None)?;
    save(&session)?;
    Ok(session)
}

// ─── Proofreading ────────────────────────────────────────────────────────────

pub fn proofread(system_prompt: &str, model: &str, text: &str) -> Result<String, String> {
    let session = fresh_session()?;
    match call(&session, system_prompt, model, text) {
        Err(e) if e == "AUTH_EXPIRED" => call(&refresh(&session)?, system_prompt, model, text),
        other => other,
    }
}

fn call(session: &Session, system_prompt: &str, model: &str, text: &str) -> Result<String, String> {
    let account_id = session
        .account_id
        .as_deref()
        .ok_or("ChatGPT account id missing. Sign out and sign in again.")?;
    // This endpoint only answers with a stream.
    let body = serde_json::json!({
        "model": model,
        "stream": true,
        "store": false,
        "instructions": system_prompt,
        "input": [{ "role": "user", "content": [{ "type": "input_text", "text": text }] }],
    });
    let res = http()?
        .post(RESPONSES_URL)
        .bearer_auth(&session.access_token)
        .header("chatgpt-account-id", account_id)
        .header("OpenAI-Beta", "responses=experimental")
        .header("originator", "codex_cli_rs")
        .header("Accept", "text/event-stream")
        .json(&body)
        .send()
        .map_err(|e| format!("ChatGPT network error: {e}"))?;
    let status = res.status();
    let raw = res.text().map_err(|e| e.to_string())?;
    match status.as_u16() {
        401 => return Err("AUTH_EXPIRED".into()),
        429 => return Err("You've hit your ChatGPT plan's usage limit. Try again later.".into()),
        s if !(200..300).contains(&s) => {
            let detail = serde_json::from_str::<serde_json::Value>(&raw).ok().and_then(|j| {
                j["detail"]
                    .as_str()
                    .or_else(|| j.pointer("/error/message").and_then(|v| v.as_str()))
                    .map(String::from)
            });
            return Err(format!("ChatGPT: {}", detail.unwrap_or_else(|| status.to_string())));
        }
        _ => {}
    }
    parse_stream(&raw)
}

/// Collect the output text from a Responses API event stream.
fn parse_stream(raw: &str) -> Result<String, String> {
    let mut deltas = String::new();
    let mut done_text: Option<String> = None;
    let mut error: Option<String> = None;
    for line in raw.lines() {
        let Some(data) = line.trim().strip_prefix("data:").map(str::trim) else {
            continue;
        };
        let Ok(event) = serde_json::from_str::<serde_json::Value>(data) else {
            continue;
        };
        match event["type"].as_str().unwrap_or("") {
            "response.output_text.delta" => {
                deltas.push_str(event["delta"].as_str().unwrap_or(""));
            }
            "response.output_text.done" => done_text = event["text"].as_str().map(String::from),
            "error" | "response.failed" => {
                error = event
                    .pointer("/error/message")
                    .or_else(|| event.pointer("/response/error/message"))
                    .or_else(|| event.get("message"))
                    .and_then(|v| v.as_str())
                    .map(String::from)
                    .or(Some("the request failed".into()));
            }
            _ => {}
        }
    }
    let text = done_text.unwrap_or(deltas);
    if !text.trim().is_empty() {
        return Ok(text);
    }
    Err(format!("ChatGPT: {}", error.unwrap_or_else(|| "empty response".into())))
}

// ─── Commands ────────────────────────────────────────────────────────────────

#[tauri::command]
pub async fn chatgpt_login(
    app: AppHandle,
    state: State<'_, LoginState>,
) -> Result<crate::ai::AiStatus, String> {
    state.cancel.store(false, Ordering::Relaxed);
    let cancel = Arc::clone(&state.cancel);
    tauri::async_runtime::spawn_blocking(move || {
        login(&app, &cancel)?;
        crate::ai::activate(&app, crate::ai::ProviderId::ChatgptPlan)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn chatgpt_cancel_login(state: State<'_, LoginState>) {
    state.cancel.store(true, Ordering::Relaxed);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stores_sessions_larger_than_one_credential() {
        let session = Session {
            access_token: "a".repeat(3000),
            refresh_token: "r".repeat(500),
            id_token: None,
            account_id: Some("acct".into()),
            email: Some("x@example.com".into()),
            expires_at: 42,
        };
        save(&session).unwrap();
        let back = load().expect("load");
        assert_eq!(back.access_token, session.access_token);
        assert_eq!(back.email.as_deref(), Some("x@example.com"));
        sign_out();
        assert!(load().is_none());
    }

    #[test]
    fn parses_stream_deltas() {
        let raw = "event: x\ndata: {\"type\":\"response.output_text.delta\",\"delta\":\"Hel\"}\n\ndata: {\"type\":\"response.output_text.delta\",\"delta\":\"lo.\"}\n\ndata: [DONE]\n";
        assert_eq!(parse_stream(raw).unwrap(), "Hello.");
    }

    #[test]
    fn reports_stream_errors() {
        let raw = "data: {\"type\":\"error\",\"error\":{\"message\":\"model not allowed\"}}\n";
        assert!(parse_stream(raw).unwrap_err().contains("model not allowed"));
    }
}
