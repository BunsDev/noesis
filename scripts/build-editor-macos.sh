#!/bin/sh
# Package an optimized local WebView build without a distribution identity.
set -eu
cd "$(dirname "$0")/../apps/editor/src-tauri"
cargo build --locked --release --features tauri/custom-protocol --bin noesis-editor
app="$PWD/target/release/bundle/macos/Noesis Projects.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp target/release/noesis-editor "$app/Contents/MacOS/noesis-editor"
cp icons/icon.icns "$app/Contents/Resources/"
python3 - "$app" <<'PY'
import json, plistlib, sys
from pathlib import Path
config = json.loads(Path("tauri.conf.json").read_text())
info = dict(CFBundleExecutable="noesis-editor", CFBundleIdentifier=config["identifier"],
    CFBundleName=config["productName"], CFBundlePackageType="APPL",
    CFBundleShortVersionString=config["version"], CFBundleVersion="1",
    CFBundleIconFile="icon.icns", NSHighResolutionCapable=True,
    LSEnvironment={"PATH":"/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin"})
(Path(sys.argv[1]) / "Contents/Info.plist").write_bytes(plistlib.dumps(info))
PY
codesign --force --sign - "$app"
codesign --verify --strict "$app"
printf '%s\n' "$app"
