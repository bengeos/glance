# Glance

Press a hotkey, drag over any part of your screen, and Glance puts the text
it sees on your clipboard. It works on things you cannot select: images,
videos, PDFs, remote desktops, app windows. If the region has no text, you
get a short description of what it shows.

Glance runs in the menu bar / system tray and uses an AI vision model from a
provider you choose, with your own API key.

## Status

| OS | State |
|----|-------|
| macOS | Verified by hand |
| Windows | Builds in CI, **untested** |
| Linux | Builds in CI, **untested**. X11 only; Wayland is not supported |

Builds are not code-signed yet.

## Install

Download the installer for your OS from the repository's Releases page.

- **macOS** (`.dmg`): drag Glance to Applications. The first time, right-click
  the app and choose **Open**, or go to System Settings → Privacy & Security
  and click **Open Anyway**. After an update, macOS may ask for the Screen
  Recording permission again.
- **Windows** (`.msi` / `.exe`): if SmartScreen appears, click **More info** →
  **Run anyway**.
- **Linux** (`.AppImage` / `.deb`): X11 sessions only.

## First run

1. Settings opens by itself. Pick a provider (Anthropic Claude, OpenAI or
   Google Gemini), paste your API key, click **Test**, then **Save**. The key
   is stored in your OS's secure store (Keychain, Credential Manager or Secret
   Service), never in a file.
2. On macOS, the first capture asks for the Screen Recording permission.
   Turn Glance on under Privacy & Security → Screen Recording, then restart
   Glance.

## Use

Press `Cmd+Shift+2` (macOS) or `Ctrl+Shift+2` (Windows, Linux). The screen
freezes and dims. Drag a box over what you want. When the pill says
"Copied to clipboard", paste anywhere.

`Esc` or a right-click cancels. The shortcut, provider and model can be
changed in Settings (tray icon → Settings).

Your selection is sent only to the provider you chose. Screenshots are kept
in memory for the duration of the request and never written to disk.

## Build from source

Needs [Rust](https://rustup.rs), Node.js and pnpm, plus the
[Tauri prerequisites](https://tauri.app/start/prerequisites/) for your OS.

```
pnpm install
pnpm tauri dev      # run in development
pnpm tauri build    # build an installer
cargo test --manifest-path src-tauri/Cargo.toml --lib
```

Design notes are in `docs/superpowers/specs/`. The release checklist is
`docs/manual-test-checklist.md`.
