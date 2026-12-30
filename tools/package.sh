#!/bin/zsh
# Builds dist/Skarnfall.app for Apple silicon and signs it for local use.
set -e
cd "$(dirname "$0")/.."
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
# The same texts as in the game's About dialog.
about() { sed -n "s/^pub const $1: &str = \"\(.*\)\";/\1/p" src/about.rs }
python3 tools/check_assets.py
# Encoded flags preserve spaces in Mac volume and checkout names.
sep=$'\x1f'
flags=${CARGO_ENCODED_RUSTFLAGS:-${RUSTFLAGS// /$sep}}
export CARGO_ENCODED_RUSTFLAGS="${flags:+$flags$sep}--remap-path-prefix=$HOME=home"$sep\
"--remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=cargo"$sep\
"--remap-path-prefix=$PWD=skarnfall"
cargo build --release --locked --no-default-features
app=dist/Skarnfall.app
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp -f "${CARGO_TARGET_DIR:-target}/release/skarnfall" "$app/Contents/MacOS/Skarnfall"
python3 tools/release.py prepare

scratch=$(mktemp -d)
trap 'rm -rf "$scratch"' EXIT
set=$scratch/Skarnfall.iconset
mkdir -p "$set"
for s in 16 32 128 256 512; do
  sips -z $s $s tools/icon.png --out "$set/icon_${s}x${s}.png" >/dev/null
  sips -z $((s * 2)) $((s * 2)) tools/icon.png --out "$set/icon_${s}x${s}@2x.png" >/dev/null
done
iconutil -c icns "$set" -o "$app/Contents/Resources/Skarnfall.icns"

cat > "$app/Contents/Info.plist" <<P
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleName</key><string>Skarnfall</string>
  <key>CFBundleDisplayName</key><string>Skarnfall</string>
  <key>CFBundleIdentifier</key><string>local.skarnfall.game</string>
  <key>CFBundleExecutable</key><string>Skarnfall</string>
  <key>CFBundleIconFile</key><string>Skarnfall</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>CFBundleVersion</key><string>$version</string>
  <key>NSHumanReadableCopyright</key><string>$(about COPYRIGHT)</string>
  <key>LSMinimumSystemVersion</key><string>13.0</string>
  <key>LSApplicationCategoryType</key><string>public.app-category.strategy-games</string>
  <key>LSArchitecturePriority</key><array><string>arm64</string></array>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSSupportsAutomaticGraphicsSwitching</key><true/>
</dict></plist>
P
# macOS shows this file in "About Skarnfall", between the version and the copyright.
cat > "$app/Contents/Resources/Credits.html" <<P
<meta charset="utf-8">
<div style="font: 11px -apple-system; text-align: center">
<p>$(about TAGLINE)</p>
<p>$(about LICENCE)</p>
<p>Library notices in Contents/Resources/THIRD-PARTY.txt</p>
<p>$(about ENGINE)<br>$(about THANKS)</p>
<p><a href="https://hendrikreh.github.io/Skarnfall/">hendrikreh.github.io/Skarnfall</a></p>
</div>
P
codesign --force --deep --sign - "$app"
python3 tools/release.py verify
echo "Built $app ($(du -sh "$app" | cut -f1 | tr -d ' '))"
