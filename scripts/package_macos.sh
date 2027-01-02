#!/usr/bin/env bash
set -euo pipefail

# Package broforce-rs into a macOS .app bundle + .dmg installer + .zip archive
# + Install.command + README.txt launch guide inside dist/.
#
# Usage:
#   make dist                                     # thin online bundle (~15 MB .dmg/.zip; downloads assets on first run)
#   bash scripts/package_macos.sh --offline       # self-contained offline bundle (embeds runtime assets from assets/local/)
#   bash scripts/package_macos.sh --assets-url <url> --assets-token <token>
#                                                 # pre-configure LSEnvironment in Info.plist (never commit dist/)
#   bash scripts/package_macos.sh --sign "<id>"   # sign with a specific codesigning identity (default: ad-hoc "-")

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
DIST_DIR="$ROOT/dist"
APP_NAME="Broforce.app"
APP_DIR="$DIST_DIR/$APP_NAME"
BIN_PATH="$ROOT/target/release/broforce-rs"
OFFLINE=0
SIGN_ID="-"
ASSETS_URL="${BROFORCE_ASSETS_URL:-}"
ASSETS_TOKEN="${BROFORCE_ASSETS_TOKEN:-}"

# Preserve previously configured URL/token from an existing local dist/Broforce.app
# when re-packaging via `make dist` without re-exporting env vars.
EXISTING_PLIST="$APP_DIR/Contents/Info.plist"
if [[ -f "$EXISTING_PLIST" ]]; then
  if [[ -z "$ASSETS_URL" ]]; then
    ASSETS_URL="$(/usr/libexec/PlistBuddy -c 'Print :LSEnvironment:BROFORCE_ASSETS_URL' "$EXISTING_PLIST" 2>/dev/null || true)"
  fi
  if [[ -z "$ASSETS_TOKEN" ]]; then
    ASSETS_TOKEN="$(/usr/libexec/PlistBuddy -c 'Print :LSEnvironment:BROFORCE_ASSETS_TOKEN' "$EXISTING_PLIST" 2>/dev/null || true)"
  fi
fi

while [[ $# -gt 0 ]]; do
  case "$1" in
    --offline)
      OFFLINE=1
      shift
      ;;
    --assets-url)
      ASSETS_URL="$2"
      shift 2
      ;;
    --assets-token)
      ASSETS_TOKEN="$2"
      shift 2
      ;;
    --sign)
      SIGN_ID="$2"
      shift 2
      ;;
    *)
      echo "Unknown option: $1" >&2
      exit 1
      ;;
  esac
done

if [[ ! -x "$BIN_PATH" ]]; then
  echo "Release binary missing at $BIN_PATH — run 'make build' first." >&2
  exit 1
fi

ARCH="$(file "$BIN_PATH" | awk '{print $NF}')"
VERSION="$(grep -m1 '^version = ' "$ROOT/Cargo.toml" | sed -E 's/version = "(.*)"/\1/')"
DMG_SUFFIX=""
if [[ "$OFFLINE" -eq 1 ]]; then
  DMG_SUFFIX="-offline"
fi
DMG_PATH="$DIST_DIR/Broforce-macOS-${ARCH}${DMG_SUFFIX}.dmg"
ZIP_PATH="$DIST_DIR/Broforce-macOS-${ARCH}${DMG_SUFFIX}.zip"
README_PATH="$DIST_DIR/README.txt"
INSTALL_PATH="$DIST_DIR/Install.command"

rm -rf "$APP_DIR" "$DMG_PATH" "$ZIP_PATH"
mkdir -p "$APP_DIR/Contents/MacOS" "$APP_DIR/Contents/Resources/assets"

cp "$BIN_PATH" "$APP_DIR/Contents/MacOS/broforce-rs"
chmod +x "$APP_DIR/Contents/MacOS/broforce-rs"

# Copy runtime WGSL/WESL shaders.
cp -R "$ROOT/assets/shaders" "$APP_DIR/Contents/Resources/assets/shaders"

# Optional app icon from a locally installed Broforce.app (never committed to git).
ICON_SRC="/Applications/Broforce.app/Contents/Resources/PlayerIcon.icns"
ICON_PLIST=""
if [[ -f "$ICON_SRC" ]]; then
  cp "$ICON_SRC" "$APP_DIR/Contents/Resources/AppIcon.icns"
  ICON_PLIST=$'  <key>CFBundleIconFile</key>\n  <string>AppIcon</string>'
fi

# Optionally embed runtime assets for an offline self-contained build.
if [[ "$OFFLINE" -eq 1 ]]; then
  LOCAL_ASSETS="$ROOT/assets/local"
  if [[ ! -f "$LOCAL_ASSETS/levels/level1a.full" ]]; then
    echo "Missing extracted assets in $LOCAL_ASSETS — run 'make extract-assets' first." >&2
    exit 1
  fi
  mkdir -p "$APP_DIR/Contents/Resources/broforce"
  for dir in audio biomes bros credits cutscenes decor enemies env hanging levels map proj props special vfx weather; do
    if [[ -d "$LOCAL_ASSETS/$dir" ]]; then
      cp -R "$LOCAL_ASSETS/$dir" "$APP_DIR/Contents/Resources/broforce/$dir"
    fi
  done
fi

LS_ENV_PLIST=""
if [[ -n "$ASSETS_URL" ]]; then
  LS_ENV_PLIST=$'  <key>LSEnvironment</key>\n  <dict>\n    <key>BROFORCE_ASSETS_URL</key>\n    <string>'"$ASSETS_URL"$'</string>'
  if [[ -n "$ASSETS_TOKEN" ]]; then
    LS_ENV_PLIST+=$'\n    <key>BROFORCE_ASSETS_TOKEN</key>\n    <string>'"$ASSETS_TOKEN"$'</string>'
  fi
  LS_ENV_PLIST+=$'\n  </dict>'
fi

cat > "$APP_DIR/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDevelopmentRegion</key>
  <string>en</string>
  <key>CFBundleDisplayName</key>
  <string>Broforce</string>
  <key>CFBundleExecutable</key>
  <string>broforce-rs</string>
  <key>CFBundleIdentifier</key>
  <string>com.broforce-rs.app</string>
  <key>CFBundleInfoDictionaryVersion</key>
  <string>6.0</string>
  <key>CFBundleName</key>
  <string>Broforce</string>
  <key>CFBundlePackageType</key>
  <string>APPL</string>
  <key>CFBundleShortVersionString</key>
  <string>${VERSION}</string>
  <key>CFBundleVersion</key>
  <string>${VERSION}</string>
${ICON_PLIST}
${LS_ENV_PLIST}
  <key>LSApplicationCategoryType</key>
  <string>public.app-category.action-games</string>
  <key>LSMinimumSystemVersion</key>
  <string>13.0</string>
  <key>NSHighResolutionCapable</key>
  <true/>
  <key>NSSupportsAutomaticGraphicsSwitching</key>
  <true/>
</dict>
</plist>
EOF

# Sign the bundle (ad-hoc by default so macOS arm64 accepts the executable).
codesign --force --deep --sign "$SIGN_ID" "$APP_DIR"
codesign --verify --deep --strict "$APP_DIR"

# Generate fresh Install.command helper (dynamically populated from env/existing plist).
cat > "$INSTALL_PATH" <<'EOF_HEAD'
#!/usr/bin/env bash
set -euo pipefail

DIR="$(cd "$(dirname "$0")" && pwd)"
SRC_APP="$DIR/Broforce.app"
DST_APP="/Applications/Broforce.app"
SUPPORT_DIR="$HOME/Library/Application Support/broforce-rs"
SOURCE_JSON="$SUPPORT_DIR/asset_source.json"

if [[ ! -d "$SRC_APP" ]]; then
  echo "Broforce.app not found next to Install.command ($DIR)."
  exit 1
fi

echo "==> Copying Broforce.app to /Applications..."
rm -rf "$DST_APP"
cp -R "$SRC_APP" "$DST_APP"

echo "==> Removing macOS Gatekeeper quarantine..."
xattr -cr "$DST_APP" || true
EOF_HEAD

if [[ -n "$ASSETS_URL" ]]; then
  cat >> "$INSTALL_PATH" <<EOF_CFG

echo "==> Saving asset server config..."
mkdir -p "\$SUPPORT_DIR"
cat > "\$SOURCE_JSON" <<'JSON'
{
  "base_url": "${ASSETS_URL}",
  "auth_token": "${ASSETS_TOKEN}",
  "auth_header": ""
}
JSON
chmod 600 "\$SOURCE_JSON"
EOF_CFG
fi

cat >> "$INSTALL_PATH" <<'EOF_TAIL'

echo "==> Launching Broforce!"
open "$DST_APP"
EOF_TAIL
chmod +x "$INSTALL_PATH"

# Generate README.txt with launch, asset bootstrap, and online multiplayer instructions.
MANUAL_CREDS=""
if [[ -n "$ASSETS_URL" ]]; then
  MANUAL_CREDS="
Manual asset server details (already embedded in Broforce.app):
- URL:   ${ASSETS_URL}"
  if [[ -n "$ASSETS_TOKEN" ]]; then
    MANUAL_CREDS="${MANUAL_CREDS}
- Token: ${ASSETS_TOKEN}"
  fi
fi

cat > "$README_PATH" <<EOF
Broforce (Rust + Bevy) — macOS ${ARCH} (v${VERSION})
========================================================================

Requirements:
- macOS 13+ (${ARCH})
- Internet on first launch to download game assets (~626 MB, 4-thread
  resumable download). Subsequent launches work completely offline.

Quick Install (Option 1 — 1 click):
1. Unzip the archive or open the .dmg.
2. Right-click -> "Open" on \`Install.command\` (copies Broforce.app to
   /Applications, clears macOS Gatekeeper quarantine, and launches the game).

Manual Install (Option 2):
1. Copy \`Broforce.app\` into \`/Applications\`.
2. Clear macOS Gatekeeper quarantine once in Terminal:
     xattr -cr /Applications/Broforce.app
3. Launch \`Broforce.app\` from Applications.
${MANUAL_CREDS}

Online Multiplayer (Desktop <-> Desktop & Desktop <-> Browser):
- Main Menu -> ONLINE MULTIPLAYER -> HOST CLOUD ROOM (gives a 4-char code
  like K7Q2; friends on macOS or in Chrome/Safari join with that 4-char code).
- LAN / Tailscale / Public Funnel (wss://) are also available in the same menu.

Assets & Save Location:
  ~/Library/Application Support/broforce-rs/

Default Controls (gamepads supported):
- Move:        Arrow keys or WASD
- Jump:        Z / Up / W / Space
- Fire:        X / J
- Special:     C / K
- Melee:       V / L
- Flex / Menu: Enter / Esc
- Fullscreen:  Cmd+Ctrl+F (or F11)
EOF

# Create a drag-and-drop compressed .dmg and a ready-to-share .zip archive.
STAGE_DIR="$(mktemp -d)"
trap 'rm -rf "$STAGE_DIR"' EXIT
cp -R "$APP_DIR" "$STAGE_DIR/$APP_NAME"
cp "$README_PATH" "$STAGE_DIR/README.txt"
cp "$INSTALL_PATH" "$STAGE_DIR/Install.command"
chmod +x "$STAGE_DIR/Install.command"

# Create .zip containing Broforce.app + Install.command + README.txt (without Applications symlink).
(
  cd "$STAGE_DIR"
  ditto -c -k --sequesterRsrc . "$ZIP_PATH"
)

# Add Applications symlink for the drag-and-drop .dmg image.
ln -s /Applications "$STAGE_DIR/Applications"

hdiutil create \
  -volname "Broforce" \
  -srcfolder "$STAGE_DIR" \
  -ov \
  -format UDZO \
  -imagekey zlib-level=9 \
  "$DMG_PATH" >/dev/null

echo "Created:"
ls -lh "$DMG_PATH" "$ZIP_PATH" "$README_PATH" "$INSTALL_PATH"
du -sh "$APP_DIR"
