#!/usr/bin/env bash
# Compile le client Leptos en WebAssembly et génère les fichiers dans dist/.
# Prérequis : cible wasm32-unknown-unknown et wasm-bindgen-cli (même version
# que la crate wasm-bindgen du Cargo.lock).
set -euo pipefail

cd "$(dirname "$0")"

cargo build --release -p veloinfo-client --target wasm32-unknown-unknown

mkdir -p dist
wasm-bindgen \
  --target web \
  --no-typescript \
  --out-dir dist \
  --out-name veloinfo-client \
  target/wasm32-unknown-unknown/release/veloinfo_client.wasm

echo "Client Leptos généré dans dist/ (veloinfo-client.js + veloinfo-client_bg.wasm)"
