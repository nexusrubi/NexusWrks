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
echo "Built dist/NexusWorks.apk"
