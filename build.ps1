$ErrorActionPreference = 'Stop'
& (Join-Path $PSScriptRoot 'installer\windows\build.ps1') @args
