# Glance manual test checklist

Run this on each OS before a release. Fill in `Result` with pass / fail and a note.

## How to use

Install the build for the OS, launch Glance, and work down the table.
"Hotkey" means the configured shortcut (default `Cmd+Shift+2` on macOS,
`Ctrl+Shift+2` elsewhere).

## macOS

| # | Check | Expected | Result |
|---|-------|----------|--------|
| 1 | Launch | Menu-bar icon appears, no Dock icon. Quit from the menu works. | |
| 2 | First run, no key saved | Settings opens by itself. | |
| 3 | Hotkey on the normal desktop | Screen freezes and dims in well under half a second. Esc clears it. | |
| 4 | Hotkey over a native fullscreen app | That view dims without switching Spaces. Esc leaves the app frontmost. | |
| 5 | Hotkey with the cursor on a second monitor | Overlay appears on that monitor. | |
| 6 | Hotkey while a video plays | The frame under the overlay is still. | |
| 7 | Drag in all four directions | Selection is undimmed with a white border; the size label matches the area. | |
| 8 | Esc, right-click, and a 2 px drag | Each dismisses the overlay; nothing is copied. | |
| 9 | Save a real key | Key appears in Keychain Access under `com.gluontechnologies.glance`; `settings.json` contains no key. | |
| 10 | Test with a good key, then a bad one | "Key works", then "API key was rejected". | |
| 11 | Change the shortcut | Old one stops working, new one works, and it survives a restart. | |
| 12 | Set a shortcut another app holds | "That shortcut is unavailable"; the previous shortcut still works. | |
| 13 | Start Glance while another app holds its shortcut | Glance starts, tray works, Settings shows the "in use" message. | |
| 14 | Select a paragraph of text | "Reading…" then "Copied to clipboard"; paste matches, line breaks kept. | |
| 15 | Select a photo with no text | A one- or two-sentence description is pasted. | |
| 16 | Press the hotkey twice quickly, and again during "Reading…" | One overlay, one request. | |
| 17 | Remove the key, press the hotkey; restart | Settings opens both times. | |
| 18 | Screen Recording permission revoked | A dialog explains the permission; no overlay appears. | |
| 19 | Capture over a fullscreen video | Same as 14; the pill appears over the fullscreen view. | |
| 20 | Anthropic end to end | Text copied. | |
| 21 | OpenAI end to end | Text copied. | |
| 22 | Gemini end to end | Text copied. | |
| 23 | Error: bad key | "API key was rejected"; clipboard unchanged. | |
| 24 | Error: network off | "Couldn't reach <provider>" within 30 s; clipboard unchanged. | |
| 25 | Error: rate limit or no credit | "<provider> limit reached". | |
| 26 | Error: blank region the model cannot read | "Couldn't read that region" or a description. | |

## Windows — UNTESTED

Nobody has run this table yet. Same checks as macOS, with these differences:

- 1: tray icon in the notification area; no taskbar button.
- 4: works over borderless or windowed fullscreen. Exclusive-fullscreen games are not supported.
- 9: key appears in Credential Manager.
- 18: does not apply (no permission needed).

| # | Check | Result |
|---|-------|--------|
| 1–17, 19–26 | As macOS | |

## Linux (X11) — UNTESTED

Nobody has run this table yet. Wayland is not supported. Same checks as
macOS, with these differences:

- 1: tray icon needs a desktop with AppIndicator / StatusNotifier support.
- 9: key is stored through the Secret Service (GNOME Keyring, KWallet).
- 18: does not apply.

| # | Check | Result |
|---|-------|--------|
| 1–17, 19–26 | As macOS | |
