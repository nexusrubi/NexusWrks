#!/usr/bin/env bash
# Runs inside the notfl3/cargo-apk container.
# cargo-quad-apk writes android:configChanges="orientation|keyboardHidden|screenSize" into the
# manifest, so Android restarts the activity on split screen, pop-up view or window resize, and
# the native app closes. Make a copy of the tool whose manifest text also lists the multi-window
# changes. The new text is exactly as long as the old (the indent before it is reused), so the
# binary stays valid; the activity attributes from Cargo.toml start on a new line after it.
set -euo pipefail
ORIG="$(command -v cargo-quad-apk)"
TOOL=/tmp/quad-apk-patched/bin
mkdir -p "$TOOL"
OLD='"\n                android:configChanges="orientation|keyboardHidden|screenSize" '
NEW='" android:configChanges="orientation|screenSize|smallestScreenSize|screenLayout"'
[ "${#OLD}" -eq $(( ${#NEW} + 1 )) ] || { echo "patch length mismatch"; exit 1; }
# (Neither string holds a character that sed would read specially; -z lets \n match the newline.)
sed -z "s/$OLD/$NEW/" "$ORIG" > "$TOOL/cargo-quad-apk"
chmod +x "$TOOL/cargo-quad-apk"
if [ "$(stat -c %s "$ORIG")" != "$(stat -c %s "$TOOL/cargo-quad-apk")" ] || ! grep -q smallestScreenSize "$TOOL/cargo-quad-apk"; then
  echo "Could not patch cargo-quad-apk (split screen would restart the app)"; exit 1
fi
export PATH="$TOOL:$PATH"
cargo quad-apk build --release
M="$(ls target/android-artifacts/release/bin/*/AndroidManifest.xml | head -1)"
grep -q 'smallestScreenSize' "$M" || { echo "Manifest lacks the split-screen fix: $M"; exit 1; }
echo "Manifest handles split screen"
grep -q 'NexusBuildService' "$M" || { echo "Manifest lacks the background AI service (quad.toml java_services): $M"; exit 1; }
echo "Manifest has the background AI service"
