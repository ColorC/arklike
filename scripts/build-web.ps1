# Builds td_wasm (starter core + live rule-mod mini demo) and bundles packs/starter into web/.
$ErrorActionPreference = "Stop"
$RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
Set-Location $RepoRoot
New-Item -ItemType Directory -Force web/dist | Out-Null
$CargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $HOME ".cargo" }
$BaseFlags = "--remap-path-prefix=$RepoRoot=/arklike --remap-path-prefix=$CargoHome=/cargo -C strip=debuginfo -C debuginfo=0"
$env:RUSTFLAGS = $BaseFlags
cargo build -p arklike-wasm --target wasm32-unknown-unknown --release
if ($LASTEXITCODE -ne 0) { exit 1 }
Copy-Item target/wasm32-unknown-unknown/release/td_wasm.wasm web/dist/td_wasm.wasm -Force
$env:RUSTFLAGS = "$BaseFlags -C link-arg=-zstack-size=8388608"
cargo build -p arklike-wasm --features arknights --target wasm32-unknown-unknown --profile fastrel
if ($LASTEXITCODE -ne 0) { exit 1 }
Remove-Item Env:RUSTFLAGS -ErrorAction SilentlyContinue
Copy-Item target/wasm32-unknown-unknown/fastrel/td_wasm.wasm web/dist/td_wasm_rules.wasm -Force
cargo run -q -p arklike-cli --release -- bundle packs/starter web/starter.bundle.json
if ($LASTEXITCODE -ne 0) { exit 1 }
Write-Host "web/ is ready: serve over HTTP (e.g. python -m http.server -d web 8080)"
