$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
. "$root/apps/cad/source/tools/env.ps1"
Push-Location "$root/apps/dashboard/shell"
try {
    cargo build --release --locked --target wasm32-unknown-unknown --target-dir dist/target
    if ($LASTEXITCODE) { throw 'Workspace build failed.' }
    wasm-bindgen --target web --no-typescript --out-dir dist/pkg dist/target/wasm32-unknown-unknown/release/makerworkbox_shell.wasm
    if ($LASTEXITCODE) { throw 'Workspace bindings failed.' }
} finally {
    Pop-Location
}
