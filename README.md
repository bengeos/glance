# Glance

**Press a hotkey, drag a box over anything on your screen, and paste the text.**

Glance reads what is inside the box with an AI vision model and puts the
result on your clipboard. It works on things you cannot normally select:
images, videos, scanned PDFs, remote desktops, error dialogs, app windows.
If the box contains no text, you get a short description of what it shows.

It lives in the menu bar (macOS) or system tray (Windows, Linux) and stays out
of the way until you call it.

## How it works

1. Press `Cmd+Shift+2` on macOS, or `Ctrl+Shift+2` on Windows and Linux.
2. The screen freezes and dims. Crosshair lines follow your pointer.
3. Drag a box around what you want. `Esc` or a right-click cancels.
4. A small pill shows **Reading…**, then **Copied to clipboard**.
5. Paste anywhere.

Because the screen is frozen the moment you press the hotkey, you can grab
things that would otherwise move or vanish: a video frame, a tooltip, a menu.
On macOS it also works on top of fullscreen apps.

## Platform status

| OS | Status |
|----|--------|
| macOS | Developed and tested by hand |
| Windows | Builds and passes automated tests in CI. **Not yet tested by a person** |
| Linux (X11) | Builds and passes automated tests in CI. **Not yet tested by a person** |
| Linux (Wayland) | Not supported: Wayland restricts global hotkeys and screen capture |

If you try Glance on Windows or Linux, `docs/manual-test-checklist.md` lists
what to check. Reports are welcome.

Builds are not code-signed yet, so your OS will warn you the first time you
open the app (see Install).

## Install

**From a terminal**

macOS and Linux:

```sh
curl -fsSL https://raw.githubusercontent.com/bengeos/glance/main/install.sh | sh
```

Windows (PowerShell):

```powershell
irm https://raw.githubusercontent.com/bengeos/glance/main/install.ps1 | iex
```

Debian and Ubuntu, from the apt repository (updates come with `apt upgrade`):

```sh
curl -fsSL https://bengeos.github.io/glance/bengeos-glance.gpg \
  | sudo tee /usr/share/keyrings/bengeos-glance.gpg >/dev/null
echo "deb [signed-by=/usr/share/keyrings/bengeos-glance.gpg] https://bengeos.github.io/glance/deb ./" \
  | sudo tee /etc/apt/sources.list.d/bengeos-glance.list
sudo apt update && sudo apt install bengeos-glance
```

On Linux the package and command are called `bengeos-glance`, because Debian
and Ubuntu already have an unrelated package named `glance`.

**Or download an installer** for your OS from the
[Releases page](https://github.com/bengeos/glance/releases/latest).

**macOS** (`.dmg`)

1. Drag Glance into Applications.
2. The first time, right-click the app and choose **Open**. If macOS still
   refuses, go to System Settings → Privacy & Security and click
   **Open Anyway**.

**Windows** (`.msi` or `.exe`)

Run the installer. If SmartScreen appears, click **More info** → **Run anyway**.

**Linux** (`.AppImage` or `.deb`)

Built on Ubuntu 24.04, so it needs a distribution of that age or newer
(glibc 2.39+). Use an X11 session. The tray icon needs a desktop with AppIndicator support,
and saving your API key needs a Secret Service provider such as GNOME Keyring
or KWallet.

## Set up

Glance uses your own API key from one of three providers.

1. Settings opens by itself on first launch. Later, open it from the tray
   icon → **Settings…**.
2. Choose a **provider** and a **model**:

   | Provider | Models offered (default first) |
   |----------|--------------------------------|
   | Anthropic Claude | Claude Opus 5.5, Sonnet 5.5, Haiku 5.5, Fable 5.2 |
   | OpenAI | GPT-6.3 Astra, GPT-6.2 Sol, GPT-6.1 Terra, GPT-6 Luna |
   | Google Gemini | Gemini 4 Hydrogen, Gemini 4 Neon, Gemini 4 Carbon |

3. Paste your **API key**, click **Test**, then **Save**.
4. To change the **shortcut**, click the shortcut box and press the keys you
   want.

**macOS only:** the first capture asks for the Screen Recording permission.
Turn Glance on under System Settings → Privacy & Security → Screen Recording,
then quit and reopen Glance. macOS only applies the change after a restart,
and may ask again after an update while builds are unsigned.

## Privacy

- Nothing is captured until you press the hotkey, and nothing is sent until
  you finish a drag.
- Only the region you select is sent, and only to the provider you chose.
- Screenshots stay in memory for the length of the request. They are never
  written to disk.
- Your API key is stored in the OS secure store (Keychain on macOS,
  Credential Manager on Windows, Secret Service on Linux), never in a file.

## Troubleshooting

| Problem | What to do |
|---------|------------|
| The hotkey does nothing | Another app may own the shortcut. Open Settings; it says so if that is the case. Pick another shortcut. |
| macOS keeps asking for Screen Recording | Remove the old Glance entry under Screen Recording with the **–** button, turn the new one on, then quit and reopen Glance. |
| "API key was rejected" | The key is wrong or revoked. Paste it again in Settings and click **Test**. |
| "Couldn't reach …" | No network, or the provider is down. Requests time out after 30 seconds. |
| "… limit reached" | You hit the provider's rate limit or ran out of credit. |
| "Couldn't read that region" | The model returned nothing or declined. Try a larger or clearer selection. |
| Something else | The log has details: `~/Library/Logs/com.gluontechnologies.glance/` on macOS, `%LOCALAPPDATA%\com.gluontechnologies.glance\logs` on Windows, `~/.local/share/com.gluontechnologies.glance/logs` on Linux. |

## Not in this version

- Output formats other than plain text (Markdown, tables, JSON)
- A history of captures
- A hosted Glance service, so users need no API key of their own
- Auto-update, start at login, signed installers
- Wayland

## Development

Glance is a [Tauri 2](https://tauri.app) app: a Rust core with three small
web windows (overlay, status pill, settings) written in plain TypeScript.

You need [Rust](https://rustup.rs), Node.js, pnpm and the
[Tauri prerequisites](https://tauri.app/start/prerequisites/) for your OS.

```sh
pnpm install
pnpm tauri dev                                           # run with live reload
pnpm tauri build                                         # build an installer
cargo test --manifest-path src-tauri/Cargo.toml --lib    # run the tests
```

**macOS development builds.** macOS ties the Screen Recording permission to
an app's code signature, and an unsigned build gets a new one every time, so
the permission is lost on each rebuild. `scripts/dev-app.sh` builds a debug
app, signs it with a local self-signed certificate named "Glance Dev", and
relaunches it. The comments at the top of the script say how that
certificate is set up and removed.

### Layout

| Path | What it holds |
|------|---------------|
| `src-tauri/src/flow.rs` | The capture pipeline: hotkey → screenshot → selection → AI → clipboard |
| `src-tauri/src/capture.rs`, `geometry.rs` | Screenshot, crop and scaling maths |
| `src-tauri/src/providers/` | One file per AI provider behind a shared interface |
| `src-tauri/src/settings.rs` | Saved settings and secure key storage |
| `src-tauri/src/windows.rs`, `tray.rs`, `hotkey.rs`, `permissions.rs` | Windows, tray menu, global shortcut, macOS permission |
| `src/`, `*.html` | The overlay, pill and settings pages |
| `docs/design.md` | The design document |
| `docs/manual-test-checklist.md` | What to check by hand on each OS before a release |

### Releases

Pushing a tag such as `v0.1.0` runs `.github/workflows/release.yml`, which
builds installers for all three platforms and attaches them to a draft
GitHub release. Every other push runs `.github/workflows/ci.yml`, which
builds and tests on Windows and Linux.

## License

[MIT](LICENSE)
