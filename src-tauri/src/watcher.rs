//! Watches the text field that has keyboard focus in any app (through Windows
//! UI Automation), checks it with Harper after typing pauses, and drives the
//! floating badge and the suggestions panel.
//!
//! Everything that touches UI Automation runs on one thread. Commands from
//! the webviews (apply a fix, ignore, replace all) reach it over a channel.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize};
use uiautomation::patterns::{UITextPattern, UITextRange, UIValuePattern};
use uiautomation::types::{ControlType, TextAttribute, TextPatternRangeEndpoint as Endpoint, TextUnit};
use uiautomation::{UIAutomation, UIElement};

use crate::checker::{self, Checker, Issue};
use crate::foreground;

const POLL: Duration = Duration::from_millis(250);
/// Check this long after the text stops changing.
const SETTLE: Duration = Duration::from_millis(500);
const BADGE_SIZE: f64 = 24.0;
const PANEL_SIZE: (f64, f64) = (340.0, 440.0);

/// What the badge and panel show. Sent with the "check-update" event.
#[derive(Debug, Clone, Serialize)]
pub struct Snapshot {
    pub id: u64,
    pub app: String,
    pub text: String,
    pub issues: Vec<Issue>,
    #[serde(skip)]
    hwnd: isize,
}

enum Cmd {
    Apply {
        id: u64,
        issue_id: u32,
        replacement: String,
        reply: Sender<Result<(), String>>,
    },
    Ignore {
        id: u64,
        issue_id: u32,
    },
    ReplaceAll {
        id: u64,
        text: String,
        reply: Sender<Result<(), String>>,
    },
    SetDictionary(Vec<String>),
}

pub struct WatcherState {
    tx: Mutex<Option<Sender<Cmd>>>,
    snapshot: Mutex<Option<Snapshot>>,
    next_id: AtomicU64,
    enabled: AtomicBool,
}

impl Default for WatcherState {
    fn default() -> Self {
        Self {
            tx: Mutex::new(None),
            snapshot: Mutex::new(None),
            next_id: AtomicU64::new(1),
            enabled: AtomicBool::new(true),
        }
    }
}

pub fn start(app: AppHandle) {
    let (tx, rx) = channel();
    let state = app.state::<WatcherState>();
    *state.tx.lock() = Some(tx);
    state
        .enabled
        .store(checker::load_prefs(&app).enabled, Ordering::Relaxed);
    std::thread::Builder::new()
        .name("field-watcher".into())
        .spawn(move || {
            if let Err(e) = Watcher::new(app).and_then(|mut w| w.run(rx)) {
                eprintln!("[watcher] stopped: {e}");
            }
        })
        .expect("failed to spawn watcher thread");
}

struct Field {
    element: UIElement,
    text: String,
    rect: (i32, i32, i32, i32),
}

struct Watcher {
    app: AppHandle,
    automation: UIAutomation,
    checker: Checker,
    own_pid: u32,
    /// Last text read, and when it last changed.
    seen: Option<(String, Instant)>,
    /// Text the current snapshot was computed from.
    checked: Option<String>,
    badge_rect: Option<(i32, i32, i32, i32)>,
    active: bool,
}

impl Watcher {
    fn new(app: AppHandle) -> Result<Self, String> {
        let automation = UIAutomation::new().map_err(|e| e.to_string())?;
        let prefs = checker::load_prefs(&app);
        Ok(Self {
            app,
            automation,
            checker: Checker::new(&prefs.dictionary),
            own_pid: std::process::id(),
            seen: None,
            checked: None,
            badge_rect: None,
            active: false,
        })
    }

    fn run(&mut self, rx: Receiver<Cmd>) -> Result<(), String> {
        eprintln!("[watcher] watching focused text fields");
        loop {
            match rx.recv_timeout(POLL) {
                Ok(cmd) => self.handle(cmd),
                Err(RecvTimeoutError::Timeout) => self.poll(),
                Err(RecvTimeoutError::Disconnected) => return Ok(()),
            }
        }
    }

    // ── Polling ──────────────────────────────────────────────────────────

    fn poll(&mut self) {
        if !self.app.state::<WatcherState>().enabled.load(Ordering::Relaxed) {
            return self.clear();
        }
        let Some((_, fg_pid)) = foreground::window() else {
            return self.clear();
        };
        // While the user works in our own windows (badge, panel, main), keep
        // the last result showing.
        if fg_pid == self.own_pid {
            return;
        }
        let Some(field) = self.focused_field() else {
            return self.clear();
        };

        if self.badge_rect != Some(field.rect) && self.active {
            self.place_badge(field.rect);
        }

        let now = Instant::now();
        match &self.seen {
            Some((t, _)) if *t == field.text => {}
            _ => {
                self.seen = Some((field.text.clone(), now));
                return;
            }
        }
        let settled = self
            .seen
            .as_ref()
            .is_some_and(|(_, at)| now.duration_since(*at) >= SETTLE);
        if settled && self.checked.as_deref() != Some(field.text.as_str()) {
            self.check(field);
        }
    }

    fn focused_field(&self) -> Option<Field> {
        let el = self.automation.get_focused_element().ok()?;
        if el.get_process_id().ok()? == self.own_pid || el.is_password().unwrap_or(true) {
            return None;
        }
        match el.get_control_type().ok()? {
            ControlType::Edit | ControlType::Document => {}
            _ => return None,
        }
        // Like Grammarly: only places you write (message boxes, email bodies,
        // documents), never web pages, address bars, search boxes or code.
        if skipped_app() || !is_editable(&el) || is_search_or_address(&el) {
            return None;
        }
        let text = read_text(&el)?;
        let len = text.chars().count();
        if len > checker::MAX_CHARS || !looks_like_prose(&text) {
            return None;
        }
        let r = el.get_bounding_rectangle().ok()?;
        Some(Field {
            element: el,
            text,
            rect: (r.get_left(), r.get_top(), r.get_right(), r.get_bottom()),
        })
    }

    fn check(&mut self, field: Field) {
        let started = Instant::now();
        let issues = self.checker.check(&field.text);
        eprintln!(
            "[watcher] {} issue(s) in {} chars ({} ms)",
            issues.len(),
            field.text.chars().count(),
            started.elapsed().as_millis()
        );
        let hwnd = foreground::window().map(|w| w.0).unwrap_or_default();
        let snapshot = Snapshot {
            id: self.app.state::<WatcherState>().next_id.fetch_add(1, Ordering::Relaxed),
            app: foreground::app_name(),
            text: field.text.clone(),
            issues,
            hwnd,
        };
        self.checked = Some(field.text);
        *self.app.state::<WatcherState>().snapshot.lock() = Some(snapshot.clone());
        let _ = self.app.emit("check-update", &snapshot);
        drop(field.element);
        if !self.active || self.badge_rect.is_none() {
            self.active = true;
            self.place_badge(field.rect);
        }
    }

    fn clear(&mut self) {
        self.seen = None;
        self.checked = None;
        if !self.active {
            return;
        }
        self.active = false;
        self.badge_rect = None;
        crate::badge_click::set_rect(None);
        *self.app.state::<WatcherState>().snapshot.lock() = None;
        for label in ["badge", "panel"] {
            if let Some(w) = self.app.get_webview_window(label) {
                let _ = w.hide();
            }
        }
        let _ = self.app.emit("check-clear", ());
    }

    fn place_badge(&mut self, rect: (i32, i32, i32, i32)) {
        self.badge_rect = Some(rect);
        let Some(w) = self.app.get_webview_window("badge") else {
            return;
        };
        let (l, t, r, b) = rect;
        let monitor = self
            .app
            .monitor_from_point(((l + r) / 2) as f64, ((t + b) / 2) as f64)
            .ok()
            .flatten();
        let scale = monitor.as_ref().map_or(1.0, |m| m.scale_factor());
        let size = (BADGE_SIZE * scale) as i32;
        let margin = (6.0 * scale) as i32;
        // Bottom-right inside the field; vertically centred in short fields.
        let mut x = r - size - margin;
        let mut y = if b - t < size + 2 * margin {
            t + (b - t - size) / 2
        } else {
            b - size - margin
        };
        if let Some(m) = monitor {
            let wa = m.work_area();
            x = x.clamp(wa.position.x, wa.position.x + wa.size.width as i32 - size);
            y = y.clamp(wa.position.y, wa.position.y + wa.size.height as i32 - size);
        }
        let _ = w.set_size(PhysicalSize::new(size as u32, size as u32));
        let _ = w.set_position(PhysicalPosition::new(x, y));
        let _ = w.show();
        crate::badge_click::set_rect(Some((x, y, x + size, y + size)));
    }

    // ── Commands ─────────────────────────────────────────────────────────

    fn handle(&mut self, cmd: Cmd) {
        match cmd {
            Cmd::Apply {
                id,
                issue_id,
                replacement,
                reply,
            } => {
                let res = self.apply(id, issue_id, &replacement);
                self.force_recheck();
                let _ = reply.send(res);
            }
            Cmd::Ignore { id, issue_id } => {
                let snap = self.app.state::<WatcherState>().snapshot.lock().clone();
                if let Some(issue) = snap
                    .filter(|s| s.id == id)
                    .and_then(|s| s.issues.into_iter().find(|i| i.id == issue_id))
                {
                    self.checker.ignore(&issue);
                }
                self.force_recheck();
            }
            Cmd::ReplaceAll { id, text, reply } => {
                let res = self.replace_all(id, &text);
                self.force_recheck();
                let _ = reply.send(res);
            }
            Cmd::SetDictionary(words) => {
                self.checker.set_dictionary(&words);
                self.force_recheck();
            }
        }
    }

    /// Re-check on the next poll without waiting for the settle delay.
    fn force_recheck(&mut self) {
        self.checked = None;
        if let Some((_, at)) = &mut self.seen {
            *at = Instant::now() - SETTLE;
        }
    }

    /// Return focus to the field the snapshot came from and confirm its text
    /// hasn't changed since it was checked.
    fn target(&self, id: u64) -> Result<(Snapshot, Field), String> {
        let snap = self
            .app
            .state::<WatcherState>()
            .snapshot
            .lock()
            .clone()
            .filter(|s| s.id == id)
            .ok_or("The text changed. Suggestions were refreshed.")?;
        foreground::activate(snap.hwnd);
        std::thread::sleep(Duration::from_millis(60));
        let field = self
            .focused_field()
            .ok_or("Couldn't find the text field. Click back into it and try again.")?;
        if field.text != snap.text {
            return Err("The text changed. Suggestions were refreshed.".into());
        }
        Ok((snap, field))
    }

    fn apply(&mut self, id: u64, issue_id: u32, replacement: &str) -> Result<(), String> {
        let (snap, field) = self.target(id)?;
        let issue = snap
            .issues
            .iter()
            .find(|i| i.id == issue_id)
            .ok_or("That suggestion is no longer available.")?;

        if let Ok(tp) = field.element.get_pattern::<UITextPattern>() {
            let range = locate(&tp, &snap.text, issue)?;
            range.select().map_err(|e| e.to_string())?;
            std::thread::sleep(Duration::from_millis(40));
            return crate::paste_text(&self.app, replacement);
        }
        if let Ok(vp) = field.element.get_pattern::<UIValuePattern>() {
            let chars: Vec<char> = snap.text.chars().collect();
            let new_text: String = chars[..issue.start]
                .iter()
                .copied()
                .chain(replacement.chars())
                .chain(chars[issue.end..].iter().copied())
                .collect();
            return vp.set_value(&new_text).map_err(|e| e.to_string());
        }
        Err("This app doesn't allow editing its text from outside.".into())
    }

    fn replace_all(&mut self, id: u64, text: &str) -> Result<(), String> {
        let (_, field) = self.target(id)?;
        if let Ok(tp) = field.element.get_pattern::<UITextPattern>() {
            let range = tp.get_document_range().map_err(|e| e.to_string())?;
            range.select().map_err(|e| e.to_string())?;
            std::thread::sleep(Duration::from_millis(40));
            return crate::paste_text(&self.app, text);
        }
        if let Ok(vp) = field.element.get_pattern::<UIValuePattern>() {
            return vp.set_value(text).map_err(|e| e.to_string());
        }
        Err("This app doesn't allow editing its text from outside.".into())
    }
}

/// Apps where text fields hold code, commands, paths or cell values.
const SKIPPED_APPS: &[&str] = &[
    "code", "code - insiders", "cursor", "windsurf", "devenv", "rider64", "idea64", "pycharm64",
    "webstorm64", "clion64", "goland64", "sublime_text", "windowsterminal", "cmd", "powershell",
    "pwsh", "conhost", "wt", "explorer", "excel", "mstsc", "keepass", "1password", "bitwarden",
];

fn skipped_app() -> bool {
    let app = foreground::app_name().to_lowercase();
    SKIPPED_APPS.contains(&app.as_str())
}

/// Whether the user can type into this element. Web pages show up as
/// documents too; their text reads as read-only (or mixed, when the page holds
/// an editable box), so they're skipped while the box itself still counts.
fn is_editable(el: &UIElement) -> bool {
    if let Ok(vp) = el.get_pattern::<UIValuePattern>() {
        if let Ok(readonly) = vp.is_readonly() {
            return !readonly;
        }
    }
    let Ok(tp) = el.get_pattern::<UITextPattern>() else {
        return false;
    };
    let Ok(range) = tp.get_document_range() else {
        return false;
    };
    match range.get_attribute_value(TextAttribute::IsReadOnly) {
        Ok(v) => matches!(TryInto::<bool>::try_into(&v), Ok(false)),
        Err(_) => false,
    }
}

/// Address bars, search and find boxes: never prose.
fn is_search_or_address(el: &UIElement) -> bool {
    let label = format!(
        "{} {}",
        el.get_name().unwrap_or_default(),
        el.get_automation_id().unwrap_or_default()
    )
    .to_lowercase();
    ["address", "search", "find", "url", "omnibox", "filter"]
        .iter()
        .any(|w| label.contains(w))
}

/// At least two words of letters, and not just a URL or a path.
fn looks_like_prose(text: &str) -> bool {
    let t = text.trim();
    if t.contains("://") || t.starts_with("www.") || (t.contains('\\') && !t.contains(' ')) {
        return false;
    }
    t.split_whitespace()
        .filter(|w| w.chars().any(|c| c.is_alphabetic()))
        .take(2)
        .count()
        >= 2
}

fn read_text(el: &UIElement) -> Option<String> {
    if let Ok(tp) = el.get_pattern::<UITextPattern>() {
        if let Ok(text) = tp.get_document_range().and_then(|r| r.get_text(-1)) {
            return Some(text);
        }
    }
    let vp = el.get_pattern::<UIValuePattern>().ok()?;
    if vp.is_readonly().unwrap_or(true) {
        return None;
    }
    vp.get_value().ok()
}

/// Find the issue's text as a UI Automation range. Apps count "characters"
/// differently (Unicode chars, UTF-16 units, or CRLF as one), so try each and
/// keep the one whose text matches.
fn locate(tp: &UITextPattern, text: &str, issue: &Issue) -> Result<UITextRange, String> {
    let chars: Vec<char> = text.chars().collect();
    let utf16 = |n: usize| chars[..n].iter().map(|c| c.len_utf16()).sum::<usize>();
    let crlf = |n: usize| n - chars[..n].windows(2).filter(|w| w == &['\r', '\n']).count();
    let candidates = [
        (issue.start, issue.end),
        (utf16(issue.start), utf16(issue.end)),
        (crlf(issue.start), crlf(issue.end)),
    ];
    for (start, end) in candidates {
        let Ok(range) = tp.get_document_range() else {
            continue;
        };
        let ok = range
            .move_endpoint_by_range(Endpoint::End, &range, Endpoint::Start)
            .and_then(|_| range.move_endpoint_by_unit(Endpoint::End, TextUnit::Character, end as i32))
            .and_then(|_| range.move_endpoint_by_unit(Endpoint::Start, TextUnit::Character, start as i32))
            .is_ok();
        if ok && range.get_text(-1).is_ok_and(|t| t == issue.original) {
            return Ok(range);
        }
    }
    Err("Couldn't find that text in the field. It may have changed.".into())
}

// ── Commands for the webviews ────────────────────────────────────────────────

fn send(app: &AppHandle, cmd: Cmd) -> Result<(), String> {
    app.state::<WatcherState>()
        .tx
        .lock()
        .as_ref()
        .ok_or("Checking isn't running.")?
        .send(cmd)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_check_state(state: tauri::State<'_, WatcherState>) -> Option<Snapshot> {
    state.snapshot.lock().clone()
}

#[tauri::command]
pub async fn apply_fix(
    app: AppHandle,
    id: u64,
    issue_id: u32,
    replacement: String,
) -> Result<(), String> {
    let (reply, rx) = channel();
    send(&app, Cmd::Apply { id, issue_id, replacement, reply })?;
    tauri::async_runtime::spawn_blocking(move || rx.recv().map_err(|e| e.to_string())?)
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn ignore_issue(app: AppHandle, id: u64, issue_id: u32) -> Result<(), String> {
    send(&app, Cmd::Ignore { id, issue_id })
}

#[tauri::command]
pub async fn replace_field_text(app: AppHandle, id: u64, text: String) -> Result<(), String> {
    let (reply, rx) = channel();
    send(&app, Cmd::ReplaceAll { id, text, reply })?;
    tauri::async_runtime::spawn_blocking(move || rx.recv().map_err(|e| e.to_string())?)
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn get_checker_prefs(app: AppHandle) -> checker::CheckerPrefs {
    checker::load_prefs(&app)
}

#[tauri::command]
pub fn set_checking_enabled(app: AppHandle, enabled: bool) -> Result<(), String> {
    let mut prefs = checker::load_prefs(&app);
    prefs.enabled = enabled;
    checker::save_prefs(&app, &prefs)?;
    app.state::<WatcherState>()
        .enabled
        .store(enabled, Ordering::Relaxed);
    if let Some(item) = app.try_state::<crate::TrayCheck>() {
        let _ = item.0.set_checked(enabled);
    }
    let _ = app.emit("checking-enabled", enabled);
    Ok(())
}

#[tauri::command]
pub fn set_dictionary(app: AppHandle, words: Vec<String>) -> Result<(), String> {
    let mut prefs = checker::load_prefs(&app);
    prefs.dictionary = words.clone();
    checker::save_prefs(&app, &prefs)?;
    send(&app, Cmd::SetDictionary(words))
}

/// Show or hide the suggestions panel next to the badge.
#[tauri::command]
pub fn toggle_panel(app: AppHandle, open: Option<bool>) -> Result<(), String> {
    let panel = app.get_webview_window("panel").ok_or("no panel window")?;
    let visible = panel.is_visible().unwrap_or(false);
    let open = open.unwrap_or(!visible);
    if !open {
        return panel.hide().map_err(|e| e.to_string());
    }
    let badge = app.get_webview_window("badge").ok_or("no badge window")?;
    let bpos = badge.outer_position().map_err(|e| e.to_string())?;
    let bsize = badge.outer_size().map_err(|e| e.to_string())?;
    let monitor = badge.current_monitor().ok().flatten();
    let scale = monitor.as_ref().map_or(1.0, |m| m.scale_factor());
    let (w, h) = ((PANEL_SIZE.0 * scale) as i32, (PANEL_SIZE.1 * scale) as i32);
    let gap = (8.0 * scale) as i32;

    // Right-aligned with the badge; above it if there's room, else below.
    let mut x = bpos.x + bsize.width as i32 - w;
    let mut y = bpos.y - h - gap;
    if let Some(m) = &monitor {
        let wa = m.work_area();
        if y < wa.position.y {
            y = bpos.y + bsize.height as i32 + gap;
        }
        x = x.clamp(wa.position.x, wa.position.x + wa.size.width as i32 - w);
        y = y.clamp(wa.position.y, wa.position.y + wa.size.height as i32 - h);
    }
    panel
        .set_size(PhysicalSize::new(w as u32, h as u32))
        .and_then(|_| panel.set_position(PhysicalPosition::new(x, y)))
        .and_then(|_| panel.show())
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::looks_like_prose;

    #[test]
    fn prose_needs_two_words_and_no_urls() {
        assert!(looks_like_prose("Their going too the store"));
        assert!(looks_like_prose("hi there"));
        assert!(!looks_like_prose("helo"));
        assert!(!looks_like_prose("https://example.com/a page"));
        assert!(!looks_like_prose("www.example.com"));
        assert!(!looks_like_prose(r"C:\Users\tulsi\dev"));
        assert!(!looks_like_prose("12 34"));
    }
}
