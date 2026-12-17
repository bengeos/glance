#!/bin/sh
# Installs the latest Glance release on macOS or Linux.
#   curl -fsSL https://raw.githubusercontent.com/bengeos/glance/main/install.sh | sh
set -eu

REPO="bengeos/glance"

say() { printf '%s\n' "$*"; }
fail() { say "glance: $*" >&2; exit 1; }

command -v curl >/dev/null 2>&1 || fail "curl is required"

# The latest release's tag, read from where the releases/latest page
# redirects. The GitHub API is not used: it allows only 60 requests an hour
# per IP address, which shared networks run out of.
TAG=$(curl -fsSLI -o /dev/null -w '%{url_effective}' "https://github.com/$REPO/releases/latest" | sed 's|.*/tag/||')
case "$TAG" in
  v*) ;;
  *) fail "no published release found" ;;
esac
RELEASE="https://github.com/$REPO/releases/download/$TAG"
VERSION=${TAG#v}

TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT

case "$(uname -s)" in
  Darwin)
    URL="$RELEASE/Glance_${VERSION}_universal.dmg"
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
    # macOS matches the Screen Recording permission to the app's signature.
    # Give the app a complete ad-hoc signature (releases up to 0.1.1 shipped
    # without one, so a grant never took effect), and drop any grant left by
    # an earlier install: it would show as on but not match this build.
    codesign --force --deep -s - /Applications/Glance.app 2>/dev/null || true
    tccutil reset ScreenCapture com.gluontechnologies.glance >/dev/null 2>&1 || true
    say "Installed /Applications/Glance.app"
    say "Start it with: open -a Glance"
    ;;
  Linux)
    # Named bengeos-glance on Linux: Debian and Ubuntu already have a package
    # and a command called glance.
    # The .deb and the AppImage name the same architecture differently.
    case "$(uname -m)" in
      x86_64 | amd64) DEB_ARCH=amd64 APPIMAGE_ARCH=amd64 ;;
      aarch64 | arm64) DEB_ARCH=arm64 APPIMAGE_ARCH=aarch64 ;;
      *) fail "only x86_64 and arm64 Linux builds are published" ;;
    esac
    if command -v apt-get >/dev/null 2>&1; then
      URL="$RELEASE/bengeos-glance_${VERSION}_${DEB_ARCH}.deb"
      say "Downloading $URL"
      curl -fL --progress-bar -o "$TMP/bengeos-glance.deb" "$URL"
      say "Installing (needs sudo)"
      sudo apt-get install -y "$TMP/bengeos-glance.deb"
      say "Installed. Start it from your app menu, or run: bengeos-glance"
    else
      URL="$RELEASE/bengeos-glance_${VERSION}_${APPIMAGE_ARCH}.AppImage"
      mkdir -p "$HOME/.local/bin"
      say "Downloading $URL"
      curl -fL --progress-bar -o "$HOME/.local/bin/bengeos-glance" "$URL"
      chmod +x "$HOME/.local/bin/bengeos-glance"
      say "Installed $HOME/.local/bin/bengeos-glance"
      say "Make sure $HOME/.local/bin is on your PATH, then run: bengeos-glance"
    fi
    say "Glance needs an X11 session; Wayland is not supported."
    ;;
  *)
    fail "unsupported OS. On Windows, use install.ps1"
    ;;
esac
