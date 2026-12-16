#!/usr/bin/env bash
# Builds dist/NexusWorks.apk with cargo-quad-apk (inside the notfl3/cargo-apk Docker image,
# which provides the Android SDK/NDK). The host's Rust toolchain is mounted into the
# container because macroquad needs a newer compiler than the image ships.
set -euo pipefail
cd "$(dirname "$0")/.."
rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android
RUSTUP_DIR="${RUSTUP_HOME:-$HOME/.rustup}"
TOOLCHAIN="$(rustup show active-toolchain | cut -d' ' -f1)"
docker run --rm \
  -v "$RUSTUP_DIR":/usr/local/rustup:ro \
  -e RUSTUP_TOOLCHAIN="$TOOLCHAIN" \
  -v "$PWD":/root/src -w /root/src \
  notfl3/cargo-apk cargo quad-apk build --release
mkdir -p dist
cp target/android-artifacts/release/apk/nexusworks.apk dist/NexusWorks.apk
# The Java side loads lib<last part of package_name>.so: make sure that's what the APK holds,
# or the app closes the moment it opens.
LIB="$(grep -m1 '^package_name' Cargo.toml | sed -E 's/.*"([^"]+)".*/\1/' | awk -F. '{print $NF}')"
unzip -l dist/NexusWorks.apk | grep -q "lib/arm64-v8a/lib${LIB}.so" || { echo "APK has no lib${LIB}.so - fix package_name in Cargo.toml"; exit 1; }
echo "Built dist/NexusWorks.apk"
