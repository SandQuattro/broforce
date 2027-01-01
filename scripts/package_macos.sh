#!/usr/bin/env bash
set -euo pipefail

# Package broforce-rs into a macOS .app bundle + compressed .dmg installer.
#
# Usage:
#   bash scripts/package_macos.sh                 # thin online bundle (~15 MB .dmg; downloads assets on first run)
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

rm -rf "$APP_DIR" "$DMG_PATH"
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

# Create a drag-and-drop compressed .dmg with an Applications shortcut.
STAGE_DIR="$(mktemp -d)"
trap 'rm -rf "$STAGE_DIR"' EXIT
cp -R "$APP_DIR" "$STAGE_DIR/$APP_NAME"
ln -s /Applications "$STAGE_DIR/Applications"
if [[ -f "$DIST_DIR/README.txt" ]]; then
  cp "$DIST_DIR/README.txt" "$STAGE_DIR/README.txt"
fi
if [[ -f "$DIST_DIR/Install.command" ]]; then
  cp "$DIST_DIR/Install.command" "$STAGE_DIR/Install.command"
  chmod +x "$STAGE_DIR/Install.command"
fi

hdiutil create \
  -volname "Broforce" \
  -srcfolder "$STAGE_DIR" \
  -ov \
  -format UDZO \
  -imagekey zlib-level=9 \
  "$DMG_PATH" >/dev/null

echo "Created:"
ls -lh "$DMG_PATH"
du -sh "$APP_DIR"
