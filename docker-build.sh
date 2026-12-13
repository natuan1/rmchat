#!/bin/bash
# Build bản Linux trong ubuntu:22.04 (glibc 2.35 → chạy được trên hầu hết
# distro mới hơn) khi máy host không có dev headers GTK/WebKitGTK.
# Dùng lại toolchain Rust + registry của host qua volume; image dev được
# cache thành rmchat-build:22.04 cho lần sau.
#   ./docker-build.sh            → target/docker/release/rmchat
#   ./docker-build.sh check      → cargo check
set -euo pipefail
cd "$(dirname "$0")"
IMG=rmchat-build:22.04
if ! docker image inspect "$IMG" >/dev/null 2>&1; then
	docker build -t "$IMG" - <<'DOCKERFILE'
FROM ubuntu:22.04
ENV DEBIAN_FRONTEND=noninteractive
RUN apt-get update && apt-get install -y --no-install-recommends \
    build-essential pkg-config ca-certificates \
    libglib2.0-dev libgtk-3-dev libwebkit2gtk-4.1-dev libxdo-dev \
    libayatana-appindicator3-dev libssl-dev \
 && rm -rf /var/lib/apt/lists/*
DOCKERFILE
fi
CMD=${1:-build}
ARGS=(--release)
[ "$CMD" = check ] && ARGS=()
docker run --rm \
	-u "$(id -u):$(id -g)" \
	-v "$HOME/.cargo:/cargo" -v "$HOME/.rustup:/rustup" \
	-e CARGO_HOME=/cargo -e RUSTUP_HOME=/rustup \
	-e CARGO_TARGET_DIR=/src/target/docker \
	-v "$PWD:/src" -w /src \
	"$IMG" /cargo/bin/cargo "$CMD" "${ARGS[@]}"
