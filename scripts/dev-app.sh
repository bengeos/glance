#!/bin/sh
# Builds a debug Glance.app, signs it with the local "Glance Dev" certificate
# and relaunches it.
#
# macOS ties the Screen Recording permission to an app's signature. An
# unsigned build gets a new signature every time, so the permission is lost on
# each rebuild; signing with a fixed local certificate keeps it.
#
# The certificate is a self-signed one in its own keychain
# (~/Library/Keychains/glance-dev.keychain-db, password "glance-dev"). It
# protects nothing: it only gives local builds a stable identity. To remove
# it: security delete-keychain ~/Library/Keychains/glance-dev.keychain-db
# (that also takes it off the keychain search list, where codesign needs it).
set -e
cd "$(dirname "$0")/.."
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"

KEYCHAIN="$HOME/Library/Keychains/glance-dev.keychain-db"
APP="src-tauri/target/debug/bundle/macos/Glance.app"

pkill -x glance || true
pnpm tauri build --debug --bundles app
security unlock-keychain -p glance-dev "$KEYCHAIN"
codesign --force --deep -s "Glance Dev" --identifier com.gluontechnologies.glance "$APP"
open "$APP"
