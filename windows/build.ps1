# Builds dist\Phone-Notify-Setup.exe: one file with the widget and the phone app inside.
# Build the phone app first, with android\build.ps1.
#
#   powershell -ExecutionPolicy Bypass -File windows\build.ps1
#
#   -Apk [file]         take the phone app from somewhere else
#   -Out [file]         put the setup program somewhere else
#   -Snapshots          for tests: both programs can write what they show to a file. Never give that one to anybody.

param([string]$Apk, [string]$Out, [switch]$Snapshots)

$ErrorActionPreference = 'Stop'
$project = Split-Path $PSScriptRoot
if (-not $Apk) { $Apk = Join-Path $project 'dist\Phone-Notify.apk' }
if (-not $Out) { $Out = Join-Path $project 'dist\Phone-Notify-Setup.exe' }
if (-not (Test-Path -LiteralPath $Apk)) { throw 'The phone app is missing. Run android\build.ps1 first.' }

$target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $PSScriptRoot 'target' }
$release = Join-Path $target 'x86_64-pc-windows-gnullvm\release'
$payload = Join-Path $PSScriptRoot 'payload'

function Invoke-Cargo {
    cargo @args
    if ($LASTEXITCODE -ne 0) { throw 'cargo stopped with an error.' }
}

Push-Location $PSScriptRoot
try {
    # The widget goes inside the setup program, so it has to be finished first.
    $features = @(if ($Snapshots) { '--features', 'snapshots' })
    Invoke-Cargo build --release --locked --bin PhoneNotify @features
    New-Item -ItemType Directory -Force $payload, (Split-Path $Out) | Out-Null
    Copy-Item -LiteralPath (Join-Path $release 'PhoneNotify.exe') $payload -Force
    Copy-Item -LiteralPath $Apk (Join-Path $payload 'Phone Notify.apk') -Force

    $features = if ($Snapshots) { 'setup,snapshots' } else { 'setup' }
    Invoke-Cargo build --release --locked --bin PhoneNotifySetup --features $features
    Copy-Item -LiteralPath (Join-Path $release 'PhoneNotifySetup.exe') $Out -Force
}
finally {
    Pop-Location
    if (Test-Path -LiteralPath $payload) { Remove-Item -LiteralPath $payload -Recurse -Force }
}
"{0}  ({1:N1} MB)" -f $Out, ((Get-Item -LiteralPath $Out).Length / 1MB)
