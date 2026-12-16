#!/usr/bin/env bash
# Build the WebAssembly module and copy it into the web app.
set -euo pipefail
cd "$(dirname "$0")"

echo "==> building foilsim-wasm (release)"
cargo build --release --target wasm32-unknown-unknown -p foilsim-wasm

cp target/wasm32-unknown-unknown/release/foilsim_wasm.wasm web/foilsim.wasm
echo "==> wrote web/foilsim.wasm ($(du -h web/foilsim.wasm | cut -f1))"

if [[ "${1:-}" != "--no-serve" ]]; then
  echo "==> serve with: cargo run --release -p foilsim-cli -- serve --dir web --port 8080"
fi
