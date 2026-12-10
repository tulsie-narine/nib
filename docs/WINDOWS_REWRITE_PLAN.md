# Grammar.lol → Windows rewrite plan

Goal: a Windows system-tray app that checks spelling and grammar as you type in any app, like Grammarly, with AI rewrites from Claude or ChatGPT on demand. A Chrome/Edge extension follows in phase 2.

## Decisions (agreed)

| Topic | Decision |
|---|---|
| Platform | **Windows only.** Remove all macOS code (Apple Intelligence, TCC permissions, osascript, `macos-private-api`). |
| Live checking engine | **Harper** (`harper-core`, an offline Rust grammar checker under Apache-2.0) for instant, free underlines. No text leaves the machine for live checks. |
| AI engine | **Claude** (Anthropic API key) or **ChatGPT** (OpenAI API key), used only for on-demand fixes and rewrites. |
| Removed | SuperGrok/xAI, ChatGPT Codex OAuth, the localhost OAuth callback server and the deep-link scheme. |
| First target | **Desktop app first**: live checking in Windows apps through UI Automation. Browser extension in phase 2. |
| Stack | Keep **Tauri 2 + React + Tailwind** and reuse what ports cleanly (tray, SQLite history, hotkey, diff UI). |

## Architecture

```
┌──────────────── Tauri app (tray, no taskbar) ────────────────┐
│                                                              │
│  focus.rs      UI Automation: watch the focused element,     │
│                read text via TextPattern / ValuePattern,     │
│                skip password fields + disabled apps          │
│        │ text + caret (debounced ~300ms)                     │
│        ▼                                                     │
│  checker.rs    harper-core lint → spans, kind, suggestions   │
│        │                                                     │
│        ▼                                                     │
│  overlay       transparent, click-through, topmost window    │
│                that draws squiggles at the rects from        │
│                TextRange.GetBoundingRectangles               │
│        │ hover/click on a squiggle (low-level mouse hook)    │
│        ▼                                                     │
│  card window   small popup: suggestion, "Apply", "Ignore",   │
│                "Add to dictionary", "Rewrite with AI"        │
│        │ apply → TextRange.Select() + paste replacement      │
│                                                              │
│  hotkey.rs     double-tap Right Shift → AI fix of selection  │
│                (existing flow: Ctrl+C → model → Ctrl+V)      │
│  ai.rs         Anthropic Messages API / OpenAI Responses API │
│  keys          API keys in Windows Credential Manager        │
│                (`keyring` crate), never on disk in plain text│
│  db            SQLite history (existing `proofs` table)      │
└──────────────────────────────────────────────────────────────┘
```

**Fallback for apps without TextPattern** (some Electron apps, custom editors): show a small floating badge near the caret with the issue count. Clicking it opens a panel with the text and its suggestions, and "Apply all" uses select-all + paste.

## Milestones

### M0 · Toolchain
- Install Rust (`rustup`, MSVC target) and the Visual Studio 2022 Build Tools (C++ workload). WebView2 is already on Windows 11.
- Confirm that `bun run tauri dev` builds and runs as-is on Windows before any changes.

### M1 · Strip & port (app is usable with the hotkey)
- Delete `apple_intelligence.rs`, the macOS blocks in `lib.rs`/`doubletap.rs`, xAI and OAuth in `auth.rs`, and `plugins/oauth-bridge.ts`.
- New `ai.rs`: `proofread(text, provider, model)` for Anthropic and OpenAI, plus `rewrite(text, style)`.
- API key entry and storage in Credential Manager, with a "Test key" button.
- Detect the foreground app name on Windows (`GetForegroundWindow` → process exe name) for history.
- Tray-first behavior: closing the window hides it to the tray. Tray menu: Open, Pause checking, Quit.
- Update `tauri.conf.json` and capabilities: remove the macOS-only settings and enable the NSIS/MSI bundle.

### M2 · UI redesign
Windows 11-native feel: Mica/acrylic sidebar, Segoe UI Variable type, one accent colour, Fluent-style controls.
- **Home**: recent fixes, using the existing diff view.
- **Insights**: the stats and repeat mistakes now on the Account page.
- **Settings**: AI provider and key, model, shortcut, live checking on/off, per-app allow/deny list, custom dictionary (saved and fed to Harper), launch at login.
- **Onboarding**: welcome → choose AI provider and paste key → try it in a sample box. The macOS permission step is removed.

### M3 · Live checking (the Grammarly part)
1. `checker.rs`: wrap `harper-core` and feed the custom dictionary into it. Unit tests with sample sentences.
2. `focus.rs`: subscribe to UIA focus-changed events and read text from the focused edit control. Log what is captured, per app, to measure coverage.
3. Overlay window with squiggles, re-positioned on text change, scroll and window move. Handle per-monitor DPI.
4. Suggestion card and apply/ignore/add-to-dictionary actions.
5. "Rewrite with AI" from the card sends the sentence or paragraph to Claude/ChatGPT.
6. Per-app allow/deny list. Never read password fields.

### M4 · Browser extension (Chrome/Edge, MV3)
- Content script underlines text in `textarea`/`contenteditable` fields, with Harper compiled to WASM (`harper.js`) so it works without the desktop app.
- Optionally pair with the desktop app over native messaging, to share the dictionary and route AI rewrites through the stored keys.

### M5 · Packaging
- NSIS installer, autostart on install, auto-update (`tauri-plugin-updater`).
- Code signing, so SmartScreen and antivirus don't flag a keyboard-hooking app.

## Risks
- **UI Automation coverage varies.** Notepad, WordPad, Office, Outlook and most WinUI/WPF apps work well. Chrome/Edge expose web fields only partly, which is why the extension exists. Some Electron apps expose nothing, which is what the badge fallback is for.
- **Overlay alignment** with DPI scaling, scrolling and multi-line wrap is the hardest UI problem and needs iteration per app.
- **Antivirus and SmartScreen** may flag a global keyboard and mouse hook. Signing the app reduces this.
- **Licence:** the upstream repo is GPL-3.0, so a distributed fork must stay GPL-3.0. Harper (Apache-2.0) is compatible.
