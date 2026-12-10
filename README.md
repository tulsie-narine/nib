<p align="center">
  <img src="public/nib.svg" width="88" alt="Nib">
</p>

<h1 align="center">Nib</h1>

<p align="center">
  Quiet spelling and grammar checks in any Windows app.<br>
  Checks run on your PC. AI rewrites are optional.
</p>

<p align="center">
  <a href="https://github.com/tulsie-narine/nib/releases/latest"><b>Download for Windows</b></a>
  ·
  <a href="#how-it-works">How it works</a>
  ·
  <a href="#build-from-source">Build from source</a>
</p>

<p align="center">
  <img src="docs/images/home.png" width="720" alt="Nib's main window: today's fixes">
</p>

---

Nib sits in your system tray and reads along while you type: emails, Slack messages, Notepad, comment boxes. When it spots something, a small count appears in the corner of the field. Click it to see your text marked up like a proof, with each correction written above the word, and fix it in place.

Spelling and grammar are checked **on your PC** by [Harper](https://github.com/Automattic/harper). Nothing you type leaves your machine unless you ask for an AI rewrite.

## Install

1. Download **`Nib_x.y.z_x64-setup.exe`** from the [latest release](https://github.com/tulsie-narine/nib/releases/latest). There's an `.msi` too, if you deploy with Intune or Group Policy.
2. Run it. Nib installs for your user account and doesn't need admin rights.
3. Nib starts in the tray. Click into any text field and start typing.

> **Windows SmartScreen** may warn that the installer is from an unknown publisher, because it isn't code-signed yet. Choose **More info → Run anyway**.

Requires Windows 10 or 11 (x64). WebView2 comes with Windows 11; the installer adds it on Windows 10 if it's missing.

## How it works

**A count in the corner.** Nib watches the text field you're typing in, through Windows UI Automation, and checks it a moment after you pause. When something's off, a small coral count appears at the field's corner. It's 70% transparent and stays out of the way.

<p align="center">
  <img src="docs/images/badge.png" width="640" alt="Nib's count badge in the corner of a Notepad window">
</p>

**Your text, marked up like a proof.** Click the count to open the panel. Wrong words are struck through, with the correction written above them. Coral marks are correctness (spelling, grammar, punctuation); blue marks are clarity (wordiness, style). Click a mark, then click the fix, and Nib replaces just that word in the app.

<p align="center">
  <img src="docs/images/panel.png" width="340" alt="The suggestions panel">
</p>

**Only where you write.** Nib checks fields you can type into: message boxes, email bodies, documents. It skips web pages you're reading, address and search bars, password fields, code editors, terminals and spreadsheets.

**Optional AI rewrite.** Connect Claude, an OpenAI API key, or your ChatGPT plan to rewrite a whole field in one click. Keys are kept in Windows Credential Manager.

<p align="center">
  <img src="docs/images/settings.png" width="640" alt="Nib settings">
</p>

## Privacy

- Spelling and grammar checks run locally. No account, no Nib server.
- Text goes to an AI provider only when you click **Rewrite with AI**, and only to the provider you connected.
- API keys and the ChatGPT sign-in are stored in Windows Credential Manager. Your fix history is a SQLite file in your app data folder.
- Words you add to the dictionary stay on your PC.

> The ChatGPT plan sign-in borrows the sign-in flow from OpenAI's Codex tool. It isn't an official integration and could stop working.

## Build from source

You need [Rust](https://rustup.rs), [Bun](https://bun.sh), and the Visual Studio C++ build tools.

```powershell
bun install
bun run tauri dev     # run with hot reload
bun run tauri build   # installer in src-tauri\target\release\bundle\
```

Rust tests: `cd src-tauri; cargo test`.

**Stack:** Tauri 2 (Rust) · React 19 · TypeScript · Tailwind 4 · Harper for checking · `uiautomation` for reading and fixing fields.

## Credits

Nib started as a Windows rewrite of [grammar-lol](https://github.com/qKitNp/grammar-lol) by qKitNp. It's released under the same [GPL-3.0 license](LICENSE).
