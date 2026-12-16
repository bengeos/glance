# Glance v1 design

Date: 2026-12-16

## Intent

Glance does for the screen what Wispr Flow does for the voice. It sits in the
background. The user presses a hotkey, drags a box over any part of the screen,
and an AI vision model turns what is in the box into text. The text lands on
the clipboard, ready to paste into a doc or a chat.

Why: copying information that is visible but not selectable (images, videos,
PDFs, remote desktops, app UIs) is slow today. Glance makes it one hotkey and
one drag.

## Goals

- One hotkey → drag → text on the clipboard, in a few seconds.
- Runs on macOS and Windows from one codebase; Linux best effort.
- The user picks the AI provider and supplies their own API key.
- Small and light: it runs all day, so idle cost must be near zero.

## Non-goals (v1)

- Output formats other than plain text (Markdown, tables, JSON, …). Planned
  next; how the user reaches them is not designed yet.
- Capture history.
- The hosted Glance server (accounts, billing). Separate later project.
- Auto-update, start-at-login, code signing / notarization.
- Selecting across more than one monitor in a single drag.
- Window-snap or full-screen capture modes. Drag-a-box only.

## Anti-goals

- Never capture or send anything without an explicit hotkey + drag.
- Never write API keys to disk in plain text.
- Never keep screenshots after the request finishes (memory only, no files).
- The overlay must not feel slow: it should appear well under half a second
  after the hotkey.

## Constraints

- macOS needs the Screen Recording permission. Without it, captures are blank
  or fail.
- Linux on Wayland restricts global hotkeys and screen capture. v1 targets
  X11 for Linux and does not promise Wayland.
- No project code exists yet. The repo holds only a README.

## Approaches considered

1. **Tauri (Rust core + web UI)** — chosen. ~10 MB installers,
   low idle memory, one codebase, plugins for hotkey / clipboard / tray.
   Cost: core logic is in Rust.
2. **Electron** — easiest to write, everything built in. Rejected: 100+ MB
   installers and high idle memory for an always-on utility.
3. **Native per OS (Swift, C#)** — best feel. Rejected: multiple codebases.
4. **Python** — rejected: unreliable packaging across OSes.

AI access: **bring-your-own-key is the default**, with the
hosted server added later as one more provider.

## Product decisions

- Name: Glance. Repo: `bengeos/glance` (private).
- Tauri.
- Trigger: global hotkey, Wispr-style. Then click-and-drag a region.
- Result goes straight to the clipboard.
- Default access is the user's own API key. A hosted server comes later.
- Multiple AI providers are supported.
- v1 is used by the author only. It will be released to other people later,
  so code signing and notarization are deferred, not dropped: the build
  workflow is laid out so signing can be switched on by adding secrets,
  without restructuring. Until then, a macOS update may ask for the Screen
  Recording permission again.
- Capture must work on top of fullscreen apps (fullscreen video, remote
  desktop, games in borderless fullscreen) in v1.

## How it works

### Shape of the app

- Tauri v2. No main window. A tray / menu-bar icon with: Capture, Settings,
  Quit.
- Three small windows. The overlay is created hidden at startup and reused,
  so it appears fast; speed wins over the extra idle memory. The pill and
  settings windows are created on demand. "Idle cost near zero" means no CPU
  use while waiting. The half-second overlay target is checked by hand, not
  by an automated test.
  - **Overlay** — full-screen, borderless, always on top, on the monitor
    under the cursor.
  - **Pill** — tiny borderless status window near where the drag ended.
  - **Settings** — ordinary window.

### Fullscreen apps

The overlay and pill must appear over another app's fullscreen view.

- macOS: Glance runs as a menu-bar-only app (no Dock icon) and the overlay
  and pill are native panels that can join a fullscreen Space. This is the
  riskiest piece of the build, so it is proven first with a small spike
  before the rest is built on it.
- Windows: works over borderless / windowed fullscreen. Exclusive-fullscreen
  games are not supported.

### Capture flow

1. Hotkey fires (default `Cmd+Shift+2` on macOS, `Ctrl+Shift+2` elsewhere).
2. The Rust core takes a screenshot of the monitor under the cursor
   **before** showing anything.
3. The overlay shows that frozen screenshot, dimmed. The user drags a box;
   the box area shows undimmed with its pixel size beside it. Esc or a
   right-click cancels. A drag smaller than ~5×5 px counts as a cancel.
4. On mouse release the overlay closes. The core crops the frozen screenshot
   to the box (in physical pixels, so HiDPI screens stay sharp).
5. The pill shows "Reading…". The core sends the crop to the chosen provider.
6. The returned text is written to the clipboard. The pill shows
   "Copied to clipboard" for 2 seconds, then closes.
7. On failure the pill shows a short error for ~4 seconds (see Errors).

Freezing the screen first (step 2) is deliberate: it avoids transparent-window
quirks across OSes, keeps the overlay out of the capture, and lets the user
grab things that would otherwise change or disappear (tooltips, video frames).

A second hotkey press while a capture is in progress is ignored.

### AI providers

One internal interface: *given a PNG, a model name, and a key, return text or
an error.* Each provider is one implementation of it. The API key never
leaves the Rust core; the web UI never sees it after it is saved.

v1 providers:

| Provider | Default model | Notes |
|----------|---------------|-------|
| Anthropic Claude | `claude-opus-5-5` | Raw HTTP to `POST /v1/messages` (no official Rust SDK). Image sent as a base64 image block. Effort set to `low` for speed. Refusal fallback enabled (`fallbacks: "default"`); a `refusal` stop reason is shown as an error. |
| OpenAI | `gpt-6.3-astra` | Responses API (`POST /v1/responses`). |
| Google Gemini | `gemini-4-hydrogen` | Interactions API (`POST /v1beta/interactions`). |

The model is chosen from a dropdown of each provider's current
vision-capable models, with the provider's recommended model first and
selected by default. New models need an app update.

All three get the same instruction: transcribe the text in the image exactly,
keep line breaks and reading order, lay tables out as aligned plain-text
rows, add no commentary. If the image contains no text, return a one- or
two-sentence description of what it shows.

### Settings

- Provider (dropdown), model (dropdown), API key (password field, with a "Test"
  button that makes a tiny request and reports success or the error).
- Hotkey: click the shortcut box, then press the keys. The current shortcut
  is switched off while recording. Rejects a combination the OS refuses to
  register and keeps the old one.
- API keys are stored in the OS secure store (Keychain / Credential Manager /
  Secret Service), one entry per provider. Everything else goes in a plain
  settings file in the app's config directory.

### First run

- No key saved → the settings window opens by itself.
- macOS without Screen Recording permission → on the first hotkey press, a
  dialog explains why it is needed and offers a button that opens the right
  System Settings pane. No capture is attempted until permission is granted.
  The dialog tells the user to quit and reopen Glance afterwards: macOS only
  applies the grant to a newly started process.

### Errors (shown in the pill)

| Situation | Message |
|-----------|---------|
| No API key | "Add an API key in Settings" (click opens Settings) |
| Key rejected (401/403) | "API key was rejected" |
| No network / timeout (30 s) | "Couldn't reach <provider>" |
| Rate limit or out of credit | "<provider> limit reached" |
| Model refused or returned nothing | "Couldn't read that region" |
| Anything else | "Something went wrong" + detail in the log file |

The clipboard is left untouched on any error.

### Builds

A GitHub Actions workflow builds installers for macOS (`.dmg`), Windows
(`.msi`/`.exe`) and Linux (`.AppImage`, `.deb`) on a version tag and attaches
them to a draft GitHub release. Unsigned in v1: macOS and Windows will show
"unknown developer" warnings.

### Testing

- Automated: crop geometry (including HiDPI scale factors and drags in every
  direction), each provider's request building and response/error parsing
  against recorded responses, settings load/save.
- Manual checklist per OS: hotkey, overlay, cancel paths, permission prompt,
  each provider end to end, every error row above.

## Other decisions

- Default hotkey `Cmd/Ctrl+Shift+2`.
- Freeze-then-select capture instead of a live transparent overlay.
- One monitor per capture (the one under the cursor).
- Plain text output; image with no text → short description.
- Three providers in v1: Anthropic, OpenAI, Gemini; model name editable.
- Claude default `claude-opus-5-5` at low effort.
- "Test" button for the key.
- Web UI in plain TypeScript with Vite, no UI framework — three tiny windows
  do not need one.
- CI builds for all three OSes; unsigned.
- Linux = X11 only.
- Overlay window kept pre-created and hidden (speed over idle memory).
- Built and verified on macOS first. Windows and Linux installers are
  produced by CI but labelled untested until someone runs the manual
  checklist on them.

## Open implementation details

- Exact crates and plugins (screen capture, secure storage, HTTP).
- Current default model names for OpenAI and Gemini.
- Whether very large crops are downscaled before sending, and to what size.
- Visual styling of the overlay, pill and settings window.
- Log file location and format.
