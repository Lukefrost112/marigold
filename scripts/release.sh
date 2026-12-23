#!/bin/bash
# Build what a release has, into dist/: scripts/release.sh
# Needs Rust with the targets x86_64-unknown-linux-musl and x86_64-pc-windows-gnu, mingw-w64 (gcc) and Node.
# GitHub does exactly this for a tag (.github/workflows/release.yml).
set -euo pipefail
cd "$(dirname "$0")/.."
OUT=$PWD/dist; mkdir -p "$OUT/pack"
[ -d app/node_modules ] || (cd app && npm ci)
(cd app && npx tsc --noEmit && npx vite build)
touch app/src-tauri/build.rs   # the page is built into the program
cargo build --release --locked -p marigold-core --target x86_64-unknown-linux-musl
(cd remote && cargo build --release --locked --target x86_64-unknown-linux-musl)
(cd app/src-tauri && cargo build --release --locked --target x86_64-pc-windows-gnu --features tauri/custom-protocol)
linux=target/x86_64-unknown-linux-musl/release windows=app/src-tauri/target/x86_64-pc-windows-gnu/release
node scripts/licences.mjs > "$OUT/pack/THIRD-PARTY-LICENCES.txt"
cp LICENSE "$linux/marigold" "$linux/marigold-keeper" "remote/$linux/marigold-remote" "$windows/marigold.exe" "$windows/WebView2Loader.dll" "$OUT/pack"
cp app/src-tauri/icons/icon.ico "$OUT/pack/marigold.ico"
strip "$OUT/pack/marigold" "$OUT/pack/marigold-keeper" "$OUT/pack/marigold-remote"
texts="LICENSE THIRD-PARTY-LICENCES.txt"
tar -C "$OUT/pack" --owner=0 --group=0 -czf "$OUT/marigold-linux-x86_64.tar.gz" marigold marigold-keeper marigold-remote $texts
tar -C "$OUT/pack" --owner=0 --group=0 -czf "$OUT/marigold-windows-x86_64.tar.gz" marigold.exe WebView2Loader.dll marigold.ico $texts
cd "$OUT" && sha256sum marigold-*.tar.gz > SHA256SUMS && ls -la
