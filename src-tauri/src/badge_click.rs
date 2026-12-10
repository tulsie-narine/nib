//! Opens the suggestions panel when the badge is clicked.
//!
//! The badge window never takes focus (so typing isn't interrupted), and
//! WebView2 drops the first click on such a window. A low-level mouse hook
//! sees the click instead: a left-button press inside the badge's rectangle
//! toggles the panel and is swallowed so nothing underneath gets it.

use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::OnceLock;
use tauri::AppHandle;
use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GetMessageW, SetWindowsHookExW, HC_ACTION, MSG, MSLLHOOKSTRUCT, WH_MOUSE_LL,
    WM_LBUTTONDOWN, WM_LBUTTONUP,
};

static APP: OnceLock<AppHandle> = OnceLock::new();
static VISIBLE: AtomicBool = AtomicBool::new(false);
static SWALLOW_UP: AtomicBool = AtomicBool::new(false);
static LEFT: AtomicI32 = AtomicI32::new(0);
static TOP: AtomicI32 = AtomicI32::new(0);
static RIGHT: AtomicI32 = AtomicI32::new(0);
static BOTTOM: AtomicI32 = AtomicI32::new(0);

/// Where the badge is on screen, in physical pixels; `None` when hidden.
pub fn set_rect(rect: Option<(i32, i32, i32, i32)>) {
    if let Some((l, t, r, b)) = rect {
        LEFT.store(l, Ordering::Relaxed);
        TOP.store(t, Ordering::Relaxed);
        RIGHT.store(r, Ordering::Relaxed);
        BOTTOM.store(b, Ordering::Relaxed);
    }
    VISIBLE.store(rect.is_some(), Ordering::Relaxed);
}

fn inside(x: i32, y: i32) -> bool {
    x >= LEFT.load(Ordering::Relaxed)
        && x < RIGHT.load(Ordering::Relaxed)
        && y >= TOP.load(Ordering::Relaxed)
        && y < BOTTOM.load(Ordering::Relaxed)
}

unsafe extern "system" fn hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 && VISIBLE.load(Ordering::Relaxed) {
        let info = &*(lparam.0 as *const MSLLHOOKSTRUCT);
        let msg = wparam.0 as u32;
        if msg == WM_LBUTTONDOWN && inside(info.pt.x, info.pt.y) {
            SWALLOW_UP.store(true, Ordering::Relaxed);
            if let Some(app) = APP.get() {
                let app = app.clone();
                // Keep the hook fast: do the window work on another thread.
                std::thread::spawn(move || {
                    let _ = crate::watcher::toggle_panel(app, None);
                });
            }
            return LRESULT(1);
        }
        if msg == WM_LBUTTONUP && SWALLOW_UP.swap(false, Ordering::Relaxed) {
            return LRESULT(1);
        }
    }
    CallNextHookEx(None, code, wparam, lparam)
}

pub fn start(app: AppHandle) {
    let _ = APP.set(app);
    std::thread::Builder::new()
        .name("badge-click".into())
        .spawn(|| unsafe {
            if let Err(e) = SetWindowsHookExW(WH_MOUSE_LL, Some(hook), None, 0) {
                eprintln!("[badge] mouse hook failed: {e}");
                return;
            }
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {}
        })
        .expect("spawn badge-click thread");
}
