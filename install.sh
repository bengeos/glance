#!/bin/sh
# Installs the latest Glance release on macOS or Linux.
#   curl -fsSL https://raw.githubusercontent.com/bengeos/glance/main/install.sh | sh
set -eu

REPO="bengeos/glance"
API="https://api.github.com/repos/$REPO/releases/latest"

say() { printf '%s\n' "$*"; }
fail() { say "glance: $*" >&2; exit 1; }

command -v curl >/dev/null 2>&1 || fail "curl is required"

# Prints the download URL of the first release asset whose name matches $1.
asset_url() {
  curl -fsSL "$API" |
    grep -o '"browser_download_url": *"[^"]*"' |
    cut -d'"' -f4 |
    grep -E "$1" |
    head -n 1
}

TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT

case "$(uname -s)" in
  Darwin)
    URL=$(asset_url '\.dmg$') || true
    [ -n "${URL:-}" ] || fail "no macOS download found in the latest release"
    say "Downloading $URL"
    curl -fL --progress-bar -o "$TMP/Glance.dmg" "$URL"
    MOUNT=$(hdiutil attach -nobrowse -readonly "$TMP/Glance.dmg" | tail -n 1 | cut -f3-)
    pkill -x glance 2>/dev/null || true
    rm -rf /Applications/Glance.app
    cp -R "$MOUNT/Glance.app" /Applications/
    hdiutil detach -quiet "$MOUNT"
    # Glance is not code-signed yet. Without this, macOS refuses to open an
    # app downloaded by a script.
    xattr -dr com.apple.quarantine /Applications/Glance.app 2>/dev/null || true
    say "Installed /Applications/Glance.app"
    say "Start it with: open -a Glance"
    ;;
  Linux)
    case "$(uname -m)" in
      x86_64 | amd64) ;;
      *) fail "only x86_64 Linux builds are published" ;;
    esac
    if command -v apt-get >/dev/null 2>&1; then
      URL=$(asset_url '_amd64\.deb$') || true
      [ -n "${URL:-}" ] || fail "no .deb found in the latest release"
      say "Downloading $URL"
      curl -fL --progress-bar -o "$TMP/glance.deb" "$URL"
      say "Installing (needs sudo)"
      sudo apt-get install -y "$TMP/glance.deb"
      say "Installed. Start it from your app menu, or run: glance"
    else
      URL=$(asset_url '\.AppImage$') || true
      [ -n "${URL:-}" ] || fail "no AppImage found in the latest release"
      mkdir -p "$HOME/.local/bin"
      say "Downloading $URL"
      curl -fL --progress-bar -o "$HOME/.local/bin/glance" "$URL"
      chmod +x "$HOME/.local/bin/glance"
      say "Installed $HOME/.local/bin/glance"
      say "Make sure $HOME/.local/bin is on your PATH, then run: glance"
    fi
    say "Glance needs an X11 session; Wayland is not supported."
    ;;
  *)
    fail "unsupported OS. On Windows, use install.ps1"
    ;;
esac
