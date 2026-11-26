#!/usr/bin/env sh
set -eu
REPO_ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$REPO_ROOT"
mkdir -p web/dist
CARGO_HOME_DIR="${CARGO_HOME:-$HOME/.cargo}"
BASE_FLAGS="--remap-path-prefix=$REPO_ROOT=/arklike --remap-path-prefix=$CARGO_HOME_DIR=/cargo -C strip=debuginfo -C debuginfo=0"
RUSTFLAGS="$BASE_FLAGS" cargo build -p arklike-wasm --target wasm32-unknown-unknown --release
cp target/wasm32-unknown-unknown/release/td_wasm.wasm web/dist/td_wasm.wasm
RUSTFLAGS="$BASE_FLAGS -C link-arg=-zstack-size=8388608" cargo build -p arklike-wasm --features arknights --target wasm32-unknown-unknown --profile fastrel
cp target/wasm32-unknown-unknown/fastrel/td_wasm.wasm web/dist/td_wasm_rules.wasm
cargo run -q -p arklike-cli --release -- bundle packs/starter web/starter.bundle.json
echo "web/ is ready: serve over HTTP (e.g. python3 -m http.server -d web 8080)"
