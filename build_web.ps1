# Compila a WebAssembly y arma el sitio en dist/ (igual que GitHub Actions).
# Uso:  .\build_web.ps1        luego:  python -m http.server 8000 -d dist
Set-Location $PSScriptRoot
# Si cargo no está en el PATH de esta terminal, usar la instalación de rustup.
if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    $env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
}
cargo build --release --target wasm32-unknown-unknown
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
python armar_sitio.py
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
Write-Host "Prueba local: python -m http.server 8000 -d dist  ->  http://localhost:8000"
