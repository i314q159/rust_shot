param(
    [switch]$NoInstall
)

$ErrorActionPreference = 'Stop'

$root = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$outputs = Join-Path $root 'outputs'

$manifest = Get-Content -LiteralPath (Join-Path $root 'Cargo.toml') -Raw
$version = [regex]::Match($manifest, '(?m)^version\s*=\s*"([^"]+)"').Groups[1].Value
Write-Host "RustShot $version"

& cargo build --release --manifest-path (Join-Path $root 'Cargo.toml')
if ($LASTEXITCODE -ne 0) {
    throw 'cargo build --release 失败'
}

New-Item -ItemType Directory -Force -Path $outputs | Out-Null
Copy-Item -LiteralPath (Join-Path $root 'target\release\rust_shot.exe') -Destination (Join-Path $outputs 'rust_shot.exe') -Force
Write-Host "已复制 $(Join-Path $outputs 'rust_shot.exe')"

$iscc = (Get-Command 'ISCC.exe' -ErrorAction SilentlyContinue).Source
if (-not $iscc) {
    $iscc = Join-Path ${env:ProgramFiles(x86)} 'Inno Setup 6\ISCC.exe'
}
if (-not (Test-Path -LiteralPath $iscc)) {
    $iscc = Join-Path $env:LOCALAPPDATA 'Programs\Inno Setup 6\ISCC.exe'
}
if (-not (Test-Path -LiteralPath $iscc)) {
    throw '找不到 Inno Setup 6 的 ISCC.exe。请安装 Inno Setup 6，或把 ISCC.exe 所在目录加入 PATH。'
}

& $iscc (Join-Path $PSScriptRoot 'rust_shot.iss') "/DMyAppVersion=$version"
if ($LASTEXITCODE -ne 0) {
    throw 'ISCC 编译失败'
}

$setup = Join-Path $outputs "RustShot-Setup-$version.exe"
Write-Host "安装包：$setup"

if ($NoInstall) {
    return
}

Get-Process rust_shot -ErrorAction SilentlyContinue | Stop-Process -Force
Start-Process $setup -Verb RunAs -Wait -ArgumentList '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART'
Start-Process (Join-Path $env:ProgramFiles 'RustShot\rust_shot.exe') -ArgumentList '--panel'
Write-Host "已安装 RustShot $version"
