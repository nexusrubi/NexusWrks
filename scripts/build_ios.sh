#!/usr/bin/env bash
# Builds dist/NexusWorks.ipa (unsigned) on macOS with Xcode installed.
# Sign it with your own Apple ID / certificate (e.g. Sideloadly, AltStore, or
# `codesign` + a provisioning profile) before installing on a device.
set -euo pipefail
cd "$(dirname "$0")/.."
rustup target add aarch64-apple-ios
cargo build --release --target aarch64-apple-ios

APP=build/Payload/NexusWorks.app
rm -rf build && mkdir -p "$APP"
cp target/aarch64-apple-ios/release/nexusworks "$APP/nexusworks"
cp ios/Info.plist "$APP/Info.plist"

# Compile the app icon asset catalog (generated from assets/logo.png).
xcrun actool ios/Assets.xcassets \
  --compile "$APP" \
  --platform iphoneos \
  --minimum-deployment-target 13.0 \
  --target-device iphone --target-device ipad \
  --app-icon AppIcon \
  --output-partial-info-plist build/partial.plist
/usr/libexec/PlistBuddy -c "Merge build/partial.plist" "$APP/Info.plist"
plutil -convert binary1 "$APP/Info.plist"

# PkgInfo, as Xcode writes it (some signing apps look for it).
printf 'APPL????' > "$APP/PkgInfo"
chmod 755 "$APP/nexusworks"

# Zip it the way Xcode's export does (ditto, deflated, no macOS extras), so
# signing apps such as ESign, Feather and Sideloadly all accept it.
mkdir -p dist
rm -f dist/NexusWorks.ipa
(cd build && ditto -c -k --norsrc --noextattr --keepParent Payload ../dist/NexusWorks.ipa)
unzip -tq dist/NexusWorks.ipa
unzip -l dist/NexusWorks.ipa | grep -q "Payload/NexusWorks.app/nexusworks"
echo "Built dist/NexusWorks.ipa"
